//! `kuma backup`: reach the offsite copies the timer makes.
//!
//! [snapshots] answers a mistake and this answers the disk, but the
//! shape of the two commands is deliberately the same: list what exists,
//! then bring one path back, dry run first. What differs is where the
//! copies live and that reaching them costs a credential, which is why
//! everything here goes through sudo and `kuma snapshot` does not.
//!
//! Seeding is a verb rather than something the timer does. The first
//! copy of a home directory is tens of gigabytes, and a background job
//! that decides to start sending those while somebody is tethered on a
//! train is a tool that gets uninstalled. Every later copy is the
//! difference since the last one, which is what a timer is for.

use crate::config::Config;
use crate::host::{host_output, run_host, run_host_heard};
use crate::response;
use crate::say;
use crate::state::{edit_action, shell_quote, Action};
use anyhow::{bail, Result};
use std::path::Path;

/// Where the credential the declaration names lives on this machine.
///
/// The declaration names it and never holds it: a file written to be
/// committed, and baked world-readable into every image built from it,
/// is the wrong place for a secret. What the declaration does carry is
/// that a credential exists and what it is called, which is what makes
/// this path computable and therefore checkable.
pub fn secret_path(config: &Config) -> String {
    format!("{SECRETS_DIR}/{}.env", config.backup.secret)
}

/// Where a credential the declaration names lives, and the one command
/// that makes one. Both are printed to people by two different surfaces
/// (`kuma backup` and `kuma doctor`), so they are written once: an
/// instruction that differs between the two places somebody meets it is
/// worse than either version alone.
pub const SECRETS_DIR: &str = "/var/lib/kuma/secrets";

/// Both halves, because no machine has the directory. The image does not
/// ship it, and bootc fills /var once at install, so an image that gains
/// [backup] later would not add it either. `install -m 0600 <file>` on
/// its own fails with "No such file or directory" everywhere this is
/// printed.
pub fn provision_command(secret: &str) -> String {
    format!("sudo install -d -m 0700 {SECRETS_DIR} && sudo install -m 0600 /dev/null {secret}")
}

/// Written only by a run that copied something, which is what lets
/// doctor tell a machine backing up nightly from one whose unit exits 0
/// every night having found nothing to do.
pub const STAMP: &str = "/var/lib/kuma/backup-last";

/// One door to restic, and it is `sudo sh -c` rather than a helper baked
/// into the image on purpose: `kuma install --restore` runs from live
/// media, where no image of the target machine exists yet, so a helper
/// in an image is precisely the thing that is absent when it matters
/// most. This is the same three lines wherever it runs.
///
/// Everything after `_` becomes `"$@"`, so a path with a space in it
/// stays one argument and nothing is ever handed back to a shell to
/// re-parse. The secret arrives as a path rather than as a value, so it
/// is never in argv, which `ps` shows to everybody on the machine.
fn restic_argv(secret: &str, repo: &str, args: &[&str]) -> Vec<String> {
    restic_argv_within(secret, repo, None, args)
}

/// The same door with a clock on it, for the one call that has to answer
/// rather than succeed.
///
/// restic treats a missing bucket as a transient error and retries it
/// with exponential backoff, so asking "is there a repository here" of a
/// machine nobody has seeded takes minutes to answer "no". There is no
/// flag for it: `--retry-lock` is about locks and
/// `--stuck-request-timeout` defaults to five minutes. Only the probe
/// gets a deadline; a backup or a restore is allowed to take as long as
/// it takes.
fn restic_argv_within(
    secret: &str,
    repo: &str,
    seconds: Option<u32>,
    args: &[&str],
) -> Vec<String> {
    // RESTIC_CACHE_DIR for the same reason the units set it: restic
    // treats an unopenable cache as fatal, and neither a systemd service
    // nor `sudo` can be relied on to leave a usable HOME behind. Naming
    // it also means the verb and the timer share one cache rather than
    // filling two.
    // READ AND EXPORT, never source. `. file` runs whatever is on a
    // right-hand side, so a repository password of `$(curl ...|sh)`
    // executed as root here. `export "$line"` does not: the result of a
    // parameter expansion is not rescanned, so the value arrives
    // literally. Measured both ways, and the same change went into the
    // first-boot restore unit, which uses systemd's EnvironmentFile= for
    // the same reason.
    //
    // The two now agree because `usable` below refuses every value they
    // could read differently, so this loop and systemd's parser see one
    // file one way.
    let open = format!(
        // `|| [ -n \"$line\" ]` because a file whose last line carries no
        // newline otherwise loses that variable, and systemd's parser does
        // not. Measured: without it, a one-line restore.env written by
        // `printf` reached restic with no password at all.
        //
        // The KEY is vetted here as well as by `ambiguous_values` above,
        // because the two halves of this verb read the file at different
        // privileges: this loop runs as root, and a file this half reads
        // is one the verb's own check may not have been able to open.
        // `PATH=`, `LD_PRELOAD=` or `RESTIC_PASSWORD_COMMAND=` in the
        // credential file rewrites the environment the backup executes
        // under — a different attack than a wrong password, and refused
        // by name rather than trusted to be absent.
        //
        // The whole line is the input, not just what follows the `=`:
        // a line without one, an empty key (`=value` matches zero
        // characters of a complement class), a digit-led key (no
        // shell's valid identifier), and lowercase (the alphabet the
        // three readers share is uppercase) all refuse before the
        // export rather than after meaning something. The character
        // class spells its letters out, because a locale whose
        // collation widens [A-Z] would otherwise widen the gate. The
        // dangerous names render from DANGEROUS_KEYS — the same table
        // ambiguous_values and the test read.
        "while IFS= read -r line || [ -n \"$line\" ]; do \
           case \"$line\" in \"\"|\\#*) continue ;; esac; \
           case \"$line\" in *=*) ;; *) \
             echo \"kuma: refusing malformed line in $1\" >&2; exit 1 ;; esac; \
           key=${{line%%=*}}; \
           case \"$key\" in \
             \"\"|[0-9]*|{}|*[!ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_]*) \
               echo \"kuma: refusing unsafe key in $1\" >&2; exit 1 ;; \
           esac; \
           export \"$line\"; \
         done < \"$1\"; export RESTIC_REPOSITORY=\"$2\"; \
         export RESTIC_CACHE_DIR=/var/cache/restic; install -d -m 0700 /var/cache/restic; \
         shift 2; exec {}restic \"$@\"",
        dangerous_key_pattern(),
        seconds.map(|s| format!("timeout {s} ")).unwrap_or_default()
    );
    let mut argv: Vec<String> =
        ["sudo", "sh", "-c", &open, "_", secret, repo].iter().map(|s| s.to_string()).collect();
    argv.extend(args.iter().map(|a| a.to_string()));
    argv
}

/// The env keys a credential file must not carry: the names that
/// change what executes (or what the shell is) rather than what is
/// read. One table, three readers — `ambiguous_values`' scan, the
/// root loop's case pattern, and the test that pins both — so a name
/// added lands everywhere at once instead of in whichever copy the
/// author remembered.
const DANGEROUS_KEYS: &[&str] = &[
    "PATH",
    "HOME",
    "SHELL",
    "IFS",
    "USER",
    "LOGNAME",
    "BASH_ENV",
    "ENV",
    "RESTIC_PASSWORD_COMMAND",
];

/// The case pattern for those names, plus the `LD_` prefix class: the
/// loader's keys are a family, not a name.
fn dangerous_key_pattern() -> String {
    let mut pattern = String::new();
    for key in DANGEROUS_KEYS {
        pattern.push_str(key);
        pattern.push('|');
    }
    pattern.push_str("LD_*");
    pattern
}

/// Keys whose values three different readers would not agree about.
///
/// This file has three readers and they never had one meaning. Until
/// 0.17 the verb SOURCED it, which expands `$(...)`, backticks and
/// `$VAR` and removes quotes; systemd's `EnvironmentFile=` in the timer
/// and the restore unit PARSES it, which does none of that but does
/// strip one pair of surrounding quotes; and the verb's loop now takes
/// the value literally. A password of `$(id -u)` was therefore three
/// different passwords depending on which one opened the repository, and
/// nothing said so.
///
/// The narrow subset all three agree about is a value with no `$`, no
/// backtick, no quote and no backslash. Anything else is refused rather
/// than guessed, because guessing here means either opening the wrong
/// repository or being unable to open the right one.
///
/// **This is a real migration, not a lint.** A machine whose repository
/// was initialised through the old sourcing path encrypted it with the
/// EXPANDED value, so its password is not what is written in the file.
/// `restic passwd` is the way out, and the message says so.
pub fn ambiguous_values(text: &str) -> Vec<String> {
    // split('\n') rather than lines(): lines() strips a trailing \r,
    // which is exactly the byte a CRLF file hides from this check while
    // the shell reader keeps it.
    text.split('\n')
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let (key, value) = trimmed.split_once('=')?;
            // A line that changes under trim reads differently through
            // the parsers that consume this file: the shell loop keeps
            // the whitespace (`IFS= read -r`) and the env-file reader
            // does not, so the trim difference is refused on the same
            // terms as a metacharacter. Edge whitespace on the key or
            // the value (`KEY =v`, `KEY= v`) is the same disagreement
            // with the `=` in the middle, where a whole-line trim
            // cannot see it.
            //
            // The key is an input the same way the value is. It rides
            // `export` inside a root shell, so `PATH=`, `LD_PRELOAD=`,
            // `IFS=` or `RESTIC_PASSWORD_COMMAND=` in the credential
            // file rewrites the environment the backup runs under.
            // Uppercase `[A-Z0-9_]` is the alphabet every backend's
            // variables already spell (RESTIC_, AWS_, B2_, RCLONE_),
            // and the named refusals are the ones that change what
            // executes rather than what is read.
            let k = key.trim();
            let dangerous_key = k.is_empty()
                || !k.starts_with(|c: char| c.is_ascii_uppercase())
                || !k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                || DANGEROUS_KEYS.contains(&k)
                || k.starts_with("LD_");
            if trimmed != line
                || key != k
                || value != value.trim()
                || dangerous_key
                || value.contains(['$', '`', '"', '\'', '\\'])
            {
                Some(k.to_string())
            } else {
                None
            }
        })
        .collect()
}

fn ready(config: &Config) -> Result<(String, String)> {
    if !config.backup.enable {
        bail!(
            "backups are off in kuma.toml. Add a [backup] section, then run \
             kuma build and kuma switch."
        );
    }
    let secret = secret_path(config);
    // Read before use, so a file three readers disagree about is refused
    // here rather than silently meaning something different in the timer.
    let text = match std::fs::read_to_string(&secret) {
        Ok(text) => Some(text),
        // Absent is the message below.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // Present but unreadable is an authority error, not an absence:
        // the ambiguity and key checks run on this half's reading, and
        // skipping them because the file refused to open would let the
        // root half export what this half could not vouch for. The one
        // error that is not a misconfiguration is PermissionDenied on
        // a CORRECTLY configured file — 0600 root is the mode the
        // message beside the secret asks for, and an unprivileged verb
        // running into it is the documented `sudo` flow announcing
        // itself — so that case says run sudo instead of saying fix a
        // mode that is already right.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => bail!(
            "couldn't read {secret}: {e}. Only root can read the backup password file, \
             which is correct, so run this as sudo kuma backup."
        ),
        Err(e) => bail!(
            "couldn't read {secret}: {e}. The file exists, so check that root owns it \
             with mode 0600; kuma has to read it to check what the backup timer will use."
        ),
    };
    if let Some(text) = text {
        let ambiguous = ambiguous_values(&text);
        if !ambiguous.is_empty() {
            bail!(
                "{secret} sets {} to a value with a quote, a backslash, `$` or a backtick. \
                 kuma backup, the backup timer and the first-boot restore read such values \
                 differently, so they wouldn't agree on the password. Write the value as \
                 plain text. If the repository was made before kuma 0.17, it was encrypted \
                 with the expanded value, so change the password with restic passwd first, \
                 or the repository won't open.",
                ambiguous.join(", ")
            );
        }
    }
    if !Path::new(&secret).exists() {
        bail!(
            "there's no backup password file at {secret}. kuma.toml names it, but this \
             computer doesn't have it yet. Create it, owned by root with mode 0600, with \
             the repository's keys in it (RESTIC_PASSWORD and your storage's own \
             variables), then try again."
        );
    }
    Ok((secret, config.backup.repo.clone()))
}

/// What was asked for, in one value.
///
/// Same shape as `install::Request` and for the same reason: threading
/// the resolved declaration path through pushed this past the argument
/// count clippy allows, and a pile of bools at a call site is where
/// `yes` and `json` get swapped by somebody editing in a hurry.
pub struct Request<'a> {
    pub init: bool,
    pub list: bool,
    pub restore: Option<&'a str>,
    pub from: Option<&'a str>,
    pub yes: bool,
    pub json: bool,
}

pub fn backup(config: &Config, config_path: &Path, ask: Request<'_>) -> Result<()> {
    if ask.init {
        return seed(config, ask.json);
    }
    if let Some(path) = ask.restore {
        return restore_path(config, path, ask.from, ask.yes, ask.json);
    }
    if ask.list {
        return list_snapshots(config, ask.json);
    }
    status(config, config_path, ask.json)
}

/// Create the repository, then hand the first copy to the unit that
/// already knows how to make one.
///
/// Deliberately not a second implementation of the backup itself. The
/// converger knows the excludes, the snapshot to read from, the bind
/// mount that keeps restic incremental, and the stamp; a `--init` that
/// copied files itself would be a second answer to all four, free to
/// drift from the first.
fn seed(config: &Config, json: bool) -> Result<()> {
    let (secret, repo) = ready(config)?;

    // No "is there one yet" probe first, deliberately. Asking costs a
    // round of restic's retry backoff on exactly the machine that has
    // never been seeded, and `restic init` gives the answer for free: it
    // creates the bucket when there is none and refuses when there is
    // already a repository, which are the only two answers the question
    // had.
    //
    // The first version did ask, and classified the reply by matching
    // restic's words in the error. It failed on a real machine, because
    // host_output keeps the last two lines of stderr and restic's last
    // two are its shutdown rather than its reason: an ordinary unseeded
    // repository read as unreachable and seeding refused itself.
    // Prose on stdout would land in the middle of the document a caller
    // asked for, and this is the verb that runs longest, so an agent
    // driving it is exactly who notices. Same bargain the mutating verbs
    // make: one document, or none of it.
    let tell = |line: &str| {
        if !json {
            println!("{line}");
        }
    };

    tell(&format!("Creating a backup repository at {repo}..."));
    let mut said = String::new();
    if let Err(e) = run_host_heard(&restic_argv(&secret, &repo, &["init"]), &mut said) {
        if already_a_repository(&said) {
            if json {
                response::Response::new()
                    .field("repo", repo.as_str())
                    .field("seeded", false)
                    .field("why", "the repository already exists")
                    .print(true, "");
            } else {
                tell(&format!(
                    "{repo} already holds a backup repository, so there's no first copy to make."
                ));
                tell(
                    "Each scheduled backup copies what changed. \
                     kuma backup --list shows what's in it.",
                );
            }
            return Ok(());
        }
        return Err(e);
    }
    tell("");
    tell("Making the first copy. It copies all of your files, not just what changed, so it can take a while.");
    // The stamp is the verdict, not the exit status: the service unit
    // exits 0 on three not-ready states (no credential loaded, no
    // snapshot yet, repository unreachable — the probe's own
    // classification), so a start job that succeeded is none of
    // those things' proof. A seed that prints "Done" over an empty
    // repository is the worst-day command lying; the stamp is written
    // only when a copy actually completed (#83's backup lane).
    let stamp_before = std::fs::metadata(STAMP).ok().map(|m| m.modified().ok());
    run_host(&["sudo", "systemctl", "start", "kuma-backup.service"])?;
    let seeded = std::fs::metadata(STAMP).ok().map(|m| m.modified().ok()) != stamp_before;
    if !seeded {
        bail!(
            "the backup service ran but made no copy. The password file may not have \
             loaded, there may be no snapshot yet, or the repository may be unreachable; \
             kuma backup --list and kuma doctor say which."
        );
    }
    if json {
        response::Response::new()
            .field("repo", repo.as_str())
            .field("seeded", seeded)
            .field("stamp", STAMP)
            .print(true, "");
    } else {
        tell("");
        tell("Done. kuma doctor warns you if backups stop happening.");
    }
    Ok(())
}

/// Whether `restic init` refused because there is a repository already.
/// All of its stderr is the input, because its last lines need not be
/// the reason. The whole phrase is matched: a bucket name somebody else
/// holds "already exists" too, and there is no repository in it.
fn already_a_repository(said: &str) -> bool {
    said.contains("config file already exists") || said.contains("config already initialized")
}

/// What this machine knows without asking the network, which is the
/// same discipline doctor keeps: a status command that hangs on a train
/// is one people stop running.
fn status(config: &Config, config_path: &Path, json: bool) -> Result<()> {
    let secret = secret_path(config);
    let provisioned = Path::new(&secret).exists();
    let stamp = std::fs::read_to_string(STAMP).ok();
    let last = stamp.as_ref().and_then(|t| t.split_whitespace().nth(1).map(str::to_string));

    let mut actions: Vec<Action> = Vec::new();
    if !config.backup.enable {
        actions.push(edit_action(
            config_path,
            "turn on backups with a [backup] section, then run kuma build and kuma switch",
        ));
    } else if !provisioned {
        actions.push(Action::new(
            "provision",
            provision_command(&secret),
            "makes the password file kuma.toml names; then put the repository's keys in it",
        ));
    } else if last.is_none() {
        actions.push(Action::new(
            "seed",
            "sudo kuma backup --init",
            "makes the first copy; best done while plugged in",
        ));
    } else {
        actions.push(Action::new(
            "list",
            "kuma backup --list",
            "shows the backups in the repository",
        ));
    }

    if json {
        response::Response::new()
            .field("declared", config.backup.enable)
            .field("repo", config.backup.repo.clone())
            .field("secret", config.backup.secret.clone())
            .field("secret_path", secret.as_str())
            .field("provisioned", provisioned)
            .field("interval", config.backup.interval.clone())
            .field("last_completed", last)
            .field("covers", config.snapshots.target.clone())
            .field("network_connections", config.backup.network_connections)
            .actions(&actions)
            .print(true, "");
        return Ok(());
    }

    if !config.backup.enable {
        println!("Backups are off in kuma.toml.");
        println!();
        print!("{}", say::next("Next", &actions, say::Style::for_stdout()));
        return Ok(());
    }
    println!("Repository   {}", config.backup.repo);
    println!("Password     {secret}{}", if provisioned { "" } else { " (missing)" });
    println!(
        "Backs up     {}, {}",
        config.snapshots.target,
        if config.backup.network_connections {
            "and network connections"
        } else {
            "but not network connections, so their passwords need typing again after a restore"
        }
    );
    match &last {
        Some(when) => println!("Last copy    {when}"),
        None => println!("Last copy    never"),
    }
    println!();
    print!("{}", say::next("Next", &actions, say::Style::for_stdout()));
    Ok(())
}

fn list_snapshots(config: &Config, json: bool) -> Result<()> {
    let (secret, repo) = ready(config)?;
    // Bounded, because a repository that is not there answers this the
    // slow way: restic treats a missing bucket as transient and retries
    // with backoff, so `--list` on an unseeded machine sits silent for
    // minutes. A minute is long enough for a slow link and short enough
    // to be an answer.
    let raw = host_output(&restic_argv_within(
        &secret,
        &repo,
        Some(60),
        &["snapshots", "--tag", "kuma", "--json"],
    ))?;
    if json {
        println!("{raw}");
        return Ok(());
    }
    let parsed: serde_json::Value = serde_json::from_str(&raw)?;
    let items = kept(&parsed);
    if items.is_empty() {
        println!("{repo} has no backups from kuma yet.");
        return Ok(());
    }
    println!("{} in {repo}:", say::counted(items.len(), "backup", "backups"));
    for copy in &items {
        println!("  {}  {}  {}", copy.id, copy.when, copy.host);
    }
    // Not an action: those run as they are, and this needs a path.
    println!(
        "\nsudo kuma backup --restore PATH shows how a file or folder would come back \
         from this computer's newest backup."
    );
    Ok(())
}

/// One backup, as far as choosing between them needs.
#[derive(Debug, PartialEq)]
struct Kept {
    id: String,
    when: String,
    host: String,
}

/// What `restic snapshots --json` listed, oldest first as restic sorts it.
fn kept(listing: &serde_json::Value) -> Vec<Kept> {
    let text = |item: &serde_json::Value, key: &str| {
        item[key].as_str().unwrap_or("?").chars().filter(|c| !c.is_control()).collect::<String>()
    };
    listing
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let time = text(item, "time");
            Kept {
                id: text(item, "short_id"),
                // restic's timestamp is RFC3339 with fractional seconds;
                // the date and the minute are what anybody reads.
                when: time.get(..16).unwrap_or(&time).replace('T', " "),
                host: text(item, "hostname"),
            }
        })
        .collect()
}

/// This computer's newest backup. Several can share a repository, so the
/// newest one in it can be another computer's. Not finding one stops
/// here, naming what there is, because the next step replaces files.
fn newest_from(kept: Vec<Kept>, host: &str) -> Result<Kept> {
    let mut newest: std::collections::BTreeMap<String, Kept> = Default::default();
    for copy in kept {
        newest.insert(copy.host.clone(), copy);
    }
    if let Some(found) = newest.remove(host) {
        return Ok(found);
    }
    if newest.is_empty() {
        bail!("there are no kuma backups there yet");
    }
    let others: Vec<String> =
        newest.values().map(|k| format!("  {}  {}  {}", k.id, k.when, k.host)).collect();
    bail!(
        "there's no backup from this computer ({host}). The newest from each other computer:\n{}\n\
         To restore from one of those, add --from and its ID. sudo kuma backup --list shows \
         them all.",
        others.join("\n")
    )
}

/// The name this computer's backups are kept under: its hostname, unless
/// the credential file tells restic to use another.
fn backup_host(secret: &str) -> Result<String> {
    let named = std::fs::read_to_string(secret).ok().and_then(|text| restic_host(&text));
    match named {
        Some(host) => Ok(host),
        None => Ok(host_output(&["uname", "-n"])?.trim().to_string()),
    }
}

fn restic_host(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("RESTIC_HOST="))
        .rfind(|host| !host.is_empty())
        .map(str::to_string)
}

/// File-level, and in place.
///
/// The converger mounts the snapshot over the live path before it
/// copies, so what the repository records is where the files actually
/// live. That is what makes an in-place restore possible at all: the
/// path you name is the path restic knows, and `--target /` puts it
/// back where it was rather than under a staging directory somebody then
/// has to move things out of.
///
/// Dry run by default, the same bargain `kuma snapshot --restore` makes.
/// Writing over a file that is there is the one outcome nobody can undo
/// from here, so it takes a second word.
fn restore_path(
    config: &Config,
    path: &str,
    from: Option<&str>,
    yes: bool,
    json: bool,
) -> Result<()> {
    // Before `ready`, deliberately. A path this command cannot vouch for
    // is wrong whether or not the machine has a credential, and saying
    // "provision a secret first" to somebody who typed a relative path
    // sends them to fix the wrong thing.
    if !Path::new(path).is_absolute() {
        bail!("{path} isn't an absolute path; give the file's full path on this computer");
    }
    if Path::new(path).components().any(|c| c.as_os_str() == "..") {
        bail!("{path} contains `..`; give the path without it");
    }
    // restic's `--include` value is a glob pattern, not a literal: a
    // path carrying `*`, `?` or `[` would match whatever the pattern
    // finds and restore files nobody named — a bracketed filename is
    // a character class to restic and a filename to the person. The
    // verb restores one named path; anything a glob would widen into
    // is refused the way the `..` walk is.
    if path.contains(['*', '?', '[']) {
        bail!(
            "{path} has a glob character (`*`, `?` or `[`), and restic would restore \
               everything that matches it. Give the one path to restore."
        );
    }
    let (secret, repo) = ready(config)?;
    // Settled before anything else, and then used by name, so what gets
    // written is the backup that was previewed even if another finishes
    // in between.
    let (snapshot, host, described) = match from.filter(|id| *id != "latest") {
        Some(id) => (id.to_string(), None, id.to_string()),
        None => {
            let raw = host_output(&restic_argv_within(
                &secret,
                &repo,
                Some(60),
                &["snapshots", "--tag", "kuma", "--json"],
            ))?;
            let found = newest_from(kept(&serde_json::from_str(&raw)?), &backup_host(&secret)?)?;
            let described = format!("{} ({}, {})", found.id, found.when, found.host);
            (found.id, Some(found.host), described)
        }
    };
    let snapshot = snapshot.as_str();
    let live = Path::new(path).exists();

    let args = restore_args(path, snapshot, yes);
    // A dry run is a question and has to answer: unbounded, an absent or
    // unreachable repository makes it sit silent through restic's retry
    // backoff, which is the same shape as the probe that was already
    // fixed. Writing keeps no clock, because a restore of a home
    // directory over a slow link takes as long as it takes.
    let argv = if yes {
        restic_argv(&secret, &repo, &args)
    } else {
        restic_argv_within(&secret, &repo, Some(60), &args)
    };
    let write = || Action::new("write", restore_command(path, snapshot), "restores it for real");

    if json {
        let mut document = response::Response::new()
            .field("repo", repo.as_str())
            .field("snapshot", snapshot)
            .field("host", host)
            .field("path", path)
            .field("replaces_live_copy", live);
        if !yes {
            // An agent needs the way to apply it as much as a person.
            document = document.dry_run().action(write());
        }
        // After restic, so its failure is the only document.
        run_host(&argv)?;
        document.print(true, "");
        return Ok(());
    } else if yes {
        // Present tense for something about to happen. The dry run says
        // "would" because it means it; saying "would" while writing is
        // how somebody reads a finished restore as a preview.
        println!(
            "Restoring {path} from {described}{}...",
            if live { ", replacing the copy that's there" } else { "" }
        );
    } else if live {
        println!("kuma would replace {path} with the copy in backup {described}. Here's what restic would do:");
    } else {
        println!("kuma would restore {path} from backup {described}. Here's what restic would do:");
    }

    run_host(&argv)?;
    if !yes {
        println!();
        print!("{}", say::next("Next", &[write()], say::Style::for_stdout()));
    }
    Ok(())
}

fn restore_args<'a>(path: &'a str, snapshot: &'a str, yes: bool) -> Vec<&'a str> {
    let mut args = vec!["restore", snapshot, "--target", "/", "--include", path];
    if !yes {
        args.push("--dry-run");
    }
    args
}

/// The command a preview offers. It always names the backup, or it would
/// restore whichever is newest by then instead of the one previewed.
fn restore_command(path: &str, snapshot: &str) -> String {
    format!(
        "sudo kuma backup --restore {} --from {} --yes",
        shell_quote(path),
        shell_quote(snapshot)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(toml: &str) -> Config {
        toml::from_str(toml).expect("valid declaration")
    }

    #[test]
    fn only_an_existing_repository_reads_as_one() {
        // restic 0.20.0's own words, then lines after them.
        assert!(already_a_repository(
            "Fatal: Fatal: create repository at ./repo failed: config file already exists\n\
             one more line\nand another\n"
        ));
        assert!(already_a_repository("repository master key and config already initialized"));
        assert!(!already_a_repository("Fatal: the requested bucket name already exists"));
        assert!(!already_a_repository("sudo: a password is required"));
        assert!(!already_a_repository(""));
    }

    /// The secret is passed as a path and read inside the shell, never
    /// as a value in argv, because `ps` shows any process's arguments to
    /// every user on the machine for as long as it runs.
    /// The verb reads the credential and never runs it.
    ///
    /// `. file` expands `$(...)` as root; the loop does not. Both were
    /// measured before this was written: sourcing `A=$(id -u)` yields
    /// `1000`, exporting the read line yields the literal `$(id -u)`.
    #[test]
    fn the_credential_is_read_and_never_sourced() {
        let argv = restic_argv("/s.env", "b2:kuma", &["snapshots"]);
        let script = argv.iter().find(|a| a.contains("restic \"$@\"")).expect("the sh -c body");
        assert!(!script.contains(". \"$1\""), "still sourcing: {script}");
        assert!(script.contains("export \"$line\""), "{script}");
        // A last line with no newline is a variable systemd would read
        // and this loop would drop without it.
        assert!(script.contains("|| [ -n \"$line\" ]"), "{script}");
        // And the secret is still a path, never a value: ps shows argv.
        assert!(argv.iter().any(|a| a == "/s.env"));
        // An assignment, not the bare name: the loop's own key guard
        // names RESTIC_PASSWORD_COMMAND, which is the refusal, not a
        // credential in argv.
        assert!(!argv.iter().any(|a| a.contains("RESTIC_PASSWORD=")));
    }

    /// Every value three readers would read differently is refused.
    #[test]
    fn a_value_the_readers_disagree_about_is_named() {
        let hostile = "RESTIC_PASSWORD=$(id -u)\nB2_ACCOUNT_ID=plain\n";
        assert_eq!(ambiguous_values(hostile), vec!["RESTIC_PASSWORD"]);
        for bad in ["`id`", "\"quoted\"", "'single'", "back\\slash", "$VAR"] {
            let text = format!("RESTIC_PASSWORD={bad}\n");
            assert_eq!(ambiguous_values(&text), vec!["RESTIC_PASSWORD"], "{bad} slipped through");
        }
        // The ordinary case stays ordinary: comments, blanks, plain
        // values, and punctuation no reader treats specially.
        let fine = "# a comment\n\nRESTIC_PASSWORD=hunter2-with.punct_and/slash\nB2_KEY=abc123\n";
        assert!(ambiguous_values(fine).is_empty());
    }

    /// The key is an input the same way the value is: it rides `export`
    /// in a root shell, so a credential file carrying `PATH=` or
    /// `RESTIC_PASSWORD_COMMAND=` rewrites the environment the backup
    /// executes under — a different attack than a wrong password.
    #[test]
    fn a_key_that_rewrites_the_environment_is_refused() {
        for line in [
            "PATH=/tmp/evil",
            "LD_PRELOAD=/x",
            "LD_LIBRARY_PATH=/x",
            "RESTIC_PASSWORD_COMMAND=/x",
            "IFS=x",
            "HOME=/x",
            // Lowercase is not the alphabet the three readers share:
            // systemd's reader is case-sensitive and every backend's
            // variables spell in uppercase.
            "restic_password=hunter2",
            "RESTIC-KEY=x",
            // A digit-led name is no shell's valid identifier: export
            // would refuse it, and a line the loop cannot export is a
            // line whose meaning depends on which reader got there.
            "1FOO=bar",
            "BASH_ENV=/x",
            "ENV=/x",
        ] {
            let text = format!("{line}\n");
            assert_eq!(ambiguous_values(&text).len(), 1, "{line} slipped through");
        }
        // The backends' ordinary variables stay ordinary.
        let fine = "RESTIC_PASSWORD=hunter2\nAWS_ACCESS_KEY_ID=abcd\nB2_APPLICATION_KEY=xyz\nRCLONE_CONFIG_REMOTE_TYPE=s3\n";
        assert!(ambiguous_values(fine).is_empty(), "backend variables are the ordinary case");
    }

    #[test]
    fn the_root_loop_refuses_environment_rewriting_keys_by_name() {
        // The verb's own check can be locked out of the file (0600 root,
        // verb run unprivileged), so the loop that runs as root holds
        // the same line on its own authority: the dangerous names, and
        // anything outside the uppercase alphabet, refuse in the shell
        // where the export would have happened. The line itself is the
        // input too: no `=`, an empty key, a digit-led key, and
        // lowercase all refuse before the export, and the complement
        // class spells its letters out so a locale's collation cannot
        // widen the gate.
        let argv = restic_argv("/s.env", "b2:kuma", &["snapshots"]);
        let script = argv.iter().find(|a| a.contains("restic \"$@\"")).expect("the sh -c body");
        assert!(script.contains("refusing unsafe key"), "{script}");
        assert!(script.contains("refusing malformed line"), "{script}");
        assert!(script.contains("*=*)"), "a line without = refuses: {script}");
        assert!(script.contains("\"\"|[0-9]*"), "empty and digit-led keys refuse: {script}");
        // The test reads DANGEROUS_KEYS itself — a hand-copied list
        // here was a third copy of the names, exactly the drift the
        // table exists to prevent. The prefix class and the alphabet
        // stay spelled out: they are pattern shapes, not names.
        for key in DANGEROUS_KEYS {
            assert!(script.contains(key), "the loop must refuse {key}: {script}");
        }
        assert!(script.contains("|LD_*|"), "the loader prefix class refuses: {script}");
    }

    /// A line that changes under trim is its own refusal, and a CRLF
    /// file is the ordinary way to get one: the file a person edits on
    /// the stick may carry \r endings, `str::lines` would eat them, and
    /// the shell reader keeps them — so the check reads the raw text.
    #[test]
    fn a_line_that_changes_under_trim_is_refused() {
        let crlf = "RESTIC_PASSWORD=hunter2\r\nB2_ACCOUNT_ID=plain\r\n";
        assert_eq!(ambiguous_values(crlf), vec!["RESTIC_PASSWORD", "B2_ACCOUNT_ID"]);
        for hostile in [
            "RESTIC_PASSWORD=hunter2\r\n", // trailing \r: the CRLF case
            "RESTIC_PASSWORD=hunter2 \n",  // trailing space
            " RESTIC_PASSWORD=hunter2\n",  // leading whitespace on the key
            "RESTIC_PASSWORD =hunter2\n",  // space before the equals sign
        ] {
            assert_eq!(
                ambiguous_values(hostile),
                vec!["RESTIC_PASSWORD"],
                "{hostile:?} slipped through"
            );
        }
    }

    #[test]
    fn the_credential_is_never_an_argument() {
        let argv = restic_argv("/var/lib/kuma/secrets/backup.env", "b2:kuma", &["snapshots"]);
        assert!(argv.iter().any(|a| a == "/var/lib/kuma/secrets/backup.env"));
        assert!(
            argv.iter().any(|a| a.contains("RESTIC_CACHE_DIR=/var/cache/restic")),
            "restic dies without somewhere to cache, and sudo's HOME is not it: {argv:?}"
        );
        assert!(
            argv.iter().all(|a| !a.contains("RESTIC_PASSWORD=")),
            "a value, not a path, would be readable by everybody: {argv:?}"
        );
        // Everything the caller asked for lands after the separator, so
        // a path with a space in it stays one argument.
        let with_space =
            restic_argv("/s.env", "b2:kuma", &["restore", "latest", "--include", "/var/home/a b"]);
        assert_eq!(with_space.last().unwrap(), "/var/home/a b");
    }

    /// Only a question gets a clock. A backup or a restore is allowed to
    /// take as long as it takes, and a deadline on those would kill a
    /// first copy of a home directory over a slow link.
    #[test]
    fn only_the_question_has_a_deadline() {
        let listing = restic_argv_within("/s.env", "b2:kuma", Some(60), &["snapshots"]);
        assert!(
            listing.iter().any(|a| a.contains("timeout 60 restic")),
            "listing an absent repository must not wait out the retry storm: {listing:?}"
        );
        // And the writing paths keep no clock at all.
        let work = restic_argv("/s.env", "b2:kuma", &["backup", "/var/home"]);
        assert!(
            work.iter().all(|a| !a.contains("timeout")),
            "a copy must not be killed by a clock: {work:?}"
        );
    }

    /// A path outside the machine's own naming, or one that climbs, is
    /// refused rather than resolved: this feeds a restore that runs as
    /// root and writes at `/`.
    #[test]
    fn the_offered_restore_is_the_one_that_was_previewed() {
        assert_eq!(
            restore_command("/var/home/a b", "1a2b3c4d"),
            "sudo kuma backup --restore '/var/home/a b' --from 1a2b3c4d --yes"
        );
    }

    /// Two computers in one repository: the newest backup there is not
    /// this computer's, and restoring it would be somebody else's files.
    #[test]
    fn the_newest_backup_is_this_computers_own() {
        let listing = || {
            kept(&serde_json::json!([
                {"short_id": "aaaa1111", "time": "2026-01-01T09:00:00.5-07:00", "hostname": "den"},
                {"short_id": "bbbb2222", "time": "2026-01-02T09:00:00.5-07:00", "hostname": "den"},
                {"short_id": "cccc3333", "time": "2026-01-03T09:00:00.5-07:00", "hostname": "office"},
            ]))
        };
        let found = newest_from(listing(), "den").unwrap();
        assert_eq!((found.id.as_str(), found.when.as_str()), ("bbbb2222", "2026-01-02 09:00"));

        let err = newest_from(listing(), "new").unwrap_err().to_string();
        assert!(err.contains("bbbb2222") && err.contains("cccc3333"), "{err}");
        assert!(err.contains("--from") && !err.contains("aaaa1111"), "{err}");
        assert!(newest_from(kept(&serde_json::Value::Null), "den").is_err());

        assert_eq!(restic_host("RESTIC_PASSWORD=x\nRESTIC_HOST=den\n").as_deref(), Some("den"));
        assert_eq!(restic_host("RESTIC_PASSWORD=x\nRESTIC_HOST=\n"), None);

        let args = restore_args("/etc/x", "bbbb2222", false);
        assert_eq!(args[..2], ["restore", "bbbb2222"]);
        assert_eq!(args.last(), Some(&"--dry-run"));
    }

    #[test]
    fn a_restore_refuses_a_path_it_cannot_vouch_for() {
        let declared = config(
            "schema_version = 1\n[snapshots]\nenable = true\n\
             [backup]\nenable = true\nrepo = \"b2:kuma\"\n",
        );
        for bad in ["notes.md", "/var/home/../etc/shadow"] {
            let err = restore_path(&declared, bad, None, false, false).unwrap_err().to_string();
            assert!(
                err.contains("absolute") || err.contains(".."),
                "{bad} should be refused before anything runs: {err}"
            );
        }
        // restic's --include is a pattern: a glob character in the
        // named path would restore whatever matches, not what the
        // person named. Refused with the same teeth.
        for glob in ["/var/home/me/[notes]", "/var/*/etc", "/etc/passwo?"] {
            let err = restore_path(&declared, glob, None, false, false).unwrap_err().to_string();
            assert!(
                err.contains("glob"),
                "{glob} should be refused as a pattern, not resolved: {err}"
            );
        }
    }

    /// Every subcommand needs the same two things, and the message for
    /// each has to say what to do rather than what went wrong.
    #[test]
    fn an_unprovisioned_machine_is_told_what_is_missing() {
        let off = config("schema_version = 1\n");
        let err = ready(&off).unwrap_err().to_string();
        assert!(err.contains("backups are off"), "{err}");

        let on = config(
            "schema_version = 1\n[snapshots]\nenable = true\n\
             [backup]\nenable = true\nrepo = \"b2:kuma\"\nsecret = \"nowhere-at-all\"\n",
        );
        let err = ready(&on).unwrap_err().to_string();
        assert!(err.contains("/var/lib/kuma/secrets/nowhere-at-all.env"), "{err}");
        assert!(err.contains("0600"), "the message says how to make it: {err}");
    }
}
