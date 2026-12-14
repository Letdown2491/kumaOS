//! The hypermedia layer: kuma's outputs tell you which state this
//! machine-plus-workspace is in and which transitions are legal out of
//! it, as runnable commands. Bare `kuma` is the root resource; `--json`
//! serves the same map to scripts and agents. Affordances derive from
//! observed state through one classifier, so a hint that appears was
//! computed, not hand-written at some call site that later went stale.
//!
//! Everything here is passwordless on purpose — the root resource must
//! never cost a sudo prompt. A staged deployment shows in
//! /run/ostree/staged-deployment, brew installs in the Cellar directory;
//! the checks that genuinely need root stay in `kuma doctor`.

use crate::config::{parse_toml, Config};
use crate::host::{host_output, host_output_any};
use crate::inventory::{short, List, Machine};
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

/// Written (as root) whenever `kuma switch`/`update` stage an image, and
/// refreshed by doctor, which holds root and the truth. It exists so the
/// passwordless probe can see the one state that otherwise needs root:
/// a build newer than the deployment. A hint, not an authority — raw
/// bootc paths (`bootc rollback`, `bootc switch`) go stale until the
/// next doctor run; `kuma rollback` drops the stamp instead, since the
/// rollback target's image ID is unknowable from podman storage.
pub const DEPLOYED_ID_FILE: &str = "/var/lib/kuma/deployed-image-id";

/// Every kuma image carries the declaration it was built from — the
/// machine is self-describing even when no working copy is around. The
/// probe falls back to it, and `kuma init` seeds from it.
pub const BAKED_CONFIG: &str = "/usr/lib/kuma/kuma.toml";

/// The lists the image bakes, which the convergers read on the machine
/// and four other places decide things from.
///
/// One definition each, because every reader treats absence as "nothing
/// to do": `baked_is_behind` answers false, `kuma sync` starts fewer
/// units and reports nothing to converge, and doctor stops grading the
/// converger entirely. A path that drifts here does not fail anywhere.
/// It makes a machine that looks converged and is not, which is the
/// failure this project has already shipped once.
pub const BAKED_FLATPAKS: &str = "/usr/lib/kuma/flatpaks";
pub const BAKED_BREWS: &str = "/usr/lib/kuma/brews";
pub const BAKED_OVERRIDES: &str = "/usr/lib/kuma/overrides";
/// The nostr layer's enablement as baked: the boot converger's input,
/// `kuma sync`'s marker that the converger has work, doctor's marker
/// that it does not.
pub const BAKED_NOSTR_PRESET: &str = "/usr/lib/systemd/user-preset/50-kuma-nostr.preset";

/// A convergent axis whose list a declaration can name: the two the
/// daily convergers install and remove until the machine matches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    Flatpak,
    Brew,
}

impl Axis {
    /// The baked list this axis reads when no declaration governs.
    pub fn baked_list(self) -> &'static str {
        match self {
            Axis::Flatpak => BAKED_FLATPAKS,
            Axis::Brew => BAKED_BREWS,
        }
    }

    /// The `[packages]` key that names this axis.
    pub fn key(self) -> &'static str {
        match self {
            Axis::Flatpak => "flatpak",
            Axis::Brew => "brew",
        }
    }
}

/// Which declaration a governing list came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// The machine's own declaration named this axis: its list governs,
    /// empty included. Empty is an opinion — converge away.
    Local,
    /// No local opinion for this axis: the image's baked list governs,
    /// exactly as every image before the local-declaration road did.
    Baked,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Local => "local",
            Source::Baked => "baked",
        }
    }
}

/// The list a convergent axis follows on this machine, and the
/// declaration it came from.
#[derive(Clone, Debug)]
pub struct Governs {
    pub source: Source,
    /// The file the list was read from — the local declaration or the
    /// baked list — so a report can name it.
    pub path: std::path::PathBuf,
    pub list: Vec<String>,
}

/// The Flatpak stores besides Flathub and Orchard that the system was
/// built with: `[packages.flatpak_remotes]` in the baked declaration.
/// The build writes them to /etc/flatpak/remotes.d, so only these are
/// set up, never ones the account's own kuma.toml names first. That
/// file is the account's to write, and so is any program the account
/// runs, so a store it adds waits for an update, which asks for a
/// password, rather than for the next boot.
pub fn baked_remotes() -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(BAKED_CONFIG)
        .ok()
        .and_then(|text| parse_toml::<Config>(&text).ok())
        .map(|c| c.packages.flatpak_remotes)
        .unwrap_or_default()
}

/// Whether a convergent axis is governed by the machine's own local
/// declaration — the question `baked_is_behind` asks per axis, because
/// a locally governed axis reaches the converger without a build.
pub fn locally_governed(axis: Axis) -> bool {
    governing(axis).map(|g| g.source == Source::Local).unwrap_or(false)
}

/// Which declaration governs a convergent axis on this machine.
///
/// The ruling the nano incident produced: the machine converges to its
/// declaration, wherever that declaration lives. A local declaration
/// naming this axis IS the convergence target — silence is not a zero,
/// but a named key is, `= []` included. The image's baked list is the
/// declaration of last resort, for a machine that never spoke.
///
/// The local declaration lives in the declared primary account's
/// config directory, because the converger runs as root on a schedule:
/// resolving the caller's own home would make the answer depend on who
/// happened to run the verb, and a systemd unit has no caller. The
/// primary account comes from the baked declaration — the machine's
/// own self-description — and its home from the passwd entry, so the
/// answer is the same whoever asks and whenever the timer fires.
///
/// A local declaration that exists but does not parse is an error, not
/// a fallback: converging silently to the baked list because the
/// owner's file has a typo is the nano incident wearing a disguise.
/// The same ruling, one step earlier: a declaration that exists but
/// cannot be read is an error, not an absence — `.ok()` used to make
/// "unreadable" and "not there" the same answer, and the fallback that
/// followed was silent convergence to a list the owner never named.
pub fn governing(axis: Axis) -> anyhow::Result<Governs> {
    // A machine that cannot describe itself cannot answer the
    // authority question at all: the baked declaration is what names
    // the primary account to ask, and without it "baked governs" would
    // be a guess dressed as an answer.
    let baked_text = std::fs::read_to_string(BAKED_CONFIG).map_err(|_| {
        anyhow::anyhow!("{BAKED_CONFIG} is missing, so this doesn't look like a kumaOS system")
    })?;
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let local = primary_record(&Some(baked_text), installed_account().as_deref(), &passwd);
    match local {
        Some((primary_uid, home)) => {
            let path = home.join(".config/kuma/kuma.toml");
            // One open, and everything about the file is judged on the
            // handle: the metadata is fstat of the very fd the text is
            // read from, so the mode-and-ownership verdict and the
            // opinion it vouches for cannot disagree about which file
            // they are talking about. Reading by path and stating by
            // path left a gap a rename could drive a converger
            // through — vet one file, converge another.
            // Root opens a path the account controls, and the path may
            // be a symlink, which a dotfiles setup makes it, so it is
            // followed. A symlink to a FIFO would hang the converger on
            // the open, and one to a device would open it as root, so
            // anything but a regular file is refused before the open,
            // the open never blocks, and the handle is checked again.
            if let Ok(meta) = std::fs::metadata(&path) {
                if !meta.is_file() {
                    return Err(anyhow::anyhow!(
                        "the local declaration {} is not a regular file",
                        path.display()
                    ));
                }
            }
            let opened = {
                use std::os::unix::fs::OpenOptionsExt as _;
                std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
                    .open(&path)
            };
            let text = match opened {
                Ok(mut file) => {
                    // The opinion is about to be executed by a root
                    // converger, so the file speaking for the primary
                    // account must be the primary account's own, and
                    // writable by no one else. Another local account's
                    // file — or a group/world-writable one, which any
                    // local account can rewrite — is not the owner's
                    // opinion, and treating it as such would let one
                    // account author what root converges for another.
                    let meta = file.metadata().map_err(|e| {
                        anyhow::anyhow!(
                            "the local declaration {} cannot be stated: {e}",
                            path.display()
                        )
                    })?;
                    refuse_foreign_opinion(&path, &meta, primary_uid)?;
                    use std::io::Read as _;
                    let mut buf = String::new();
                    file.read_to_string(&mut buf).map_err(|e| {
                        anyhow::anyhow!(
                            "the local declaration {} cannot be read: {e}",
                            path.display()
                        )
                    })?;
                    Some(buf)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    return Err(anyhow::anyhow!(
                        "the local declaration {} cannot be read: {e}",
                        path.display()
                    ))
                }
            };
            governing_core(axis, text.as_deref(), &path, Path::new(axis.baked_list()))
        }
        None => governing_core(axis, None, Path::new(""), Path::new(axis.baked_list())),
    }
}

/// The declaration's mode and ownership, checked before its text is
/// read as an opinion: group- or world-writable, or owned by anyone
/// but the primary account, is refused as an authority error — loud,
/// like every other way the local declaration can be wrong.
fn refuse_foreign_opinion(
    path: &Path,
    meta: &std::fs::Metadata,
    primary_uid: u32,
) -> anyhow::Result<()> {
    // The metadata rides in from the caller's open handle (fstat), so
    // the verdict and the text that follows it answer for the same
    // inode.
    use std::os::unix::fs::MetadataExt;
    if !meta.is_file() {
        return Err(anyhow::anyhow!(
            "the local declaration {} is not a regular file",
            path.display()
        ));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(anyhow::anyhow!(
            "the local declaration {} is group- or world-writable (mode {:o}); refusing it as an opinion any local account could rewrite",
            path.display(),
            meta.mode() & 0o777
        ));
    }
    if meta.uid() != primary_uid {
        return Err(anyhow::anyhow!(
            "the local declaration {} is owned by uid {}, not the primary account's {}; refusing it as another account's opinion",
            path.display(),
            meta.uid(),
            primary_uid
        ));
    }
    Ok(())
}

/// The declared primary account's home on this machine, or None when
/// the baked declaration and the passwd entry cannot name one. Shared
/// by the doctor checks that grade one account's state.
pub(crate) fn primary_home() -> Option<std::path::PathBuf> {
    let baked_text = std::fs::read_to_string(BAKED_CONFIG).ok();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    primary_record(&baked_text, installed_account().as_deref(), &passwd).map(|(_, home)| home)
}

/// Where `kuma install` records the account it made (#176), readable by
/// everyone because it holds only the name. The password hash beside it
/// in /var/lib/kuma/user is root's alone, and the Homebrew converger and
/// `kuma doctor` don't run as root.
pub const INSTALLED_ACCOUNT: &str = "/var/lib/kuma/account";

/// The account `kuma install` made, when it recorded one. Machines
/// installed before 45.16.0 have no record, and keep the older rule: their
/// own kuma.toml counts once a system has been built from it.
fn installed_account() -> Option<String> {
    let text = std::fs::read_to_string(INSTALLED_ACCOUNT).ok()?;
    let name = text.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The declared primary account's uid and home directory, from the
/// baked declaration's `[user].name` and the passwd entry. None when
/// either is missing — a machine that cannot say who its primary
/// account is has no local declaration to look for. The uid rides
/// beside the home because the declaration's ownership is checked
/// against it: the account the declaration speaks for is the account
/// whose file it must be.
///
/// A published image names no `[user]`, so a machine installed from one
/// falls back to the account `kuma install` recorded (#176). That file
/// is the installer's, written once into /var at install like the
/// account itself, so it is no more a stray file than the image is: the
/// home's kuma.toml it points at still has to be that account's own and
/// writable by nobody else. The same fallback covers an image built from
/// someone's own declaration: the installer makes its own account in
/// place of the image's `[user]`, so that name has no passwd entry.
fn primary_record(
    baked_text: &Option<String>,
    installed: Option<&str>,
    passwd: &str,
) -> Option<(u32, std::path::PathBuf)> {
    let text = baked_text.as_deref()?;
    let config: Config = toml::from_str(text).ok()?;
    let record = |name: &str| {
        passwd.lines().find(|line| line.split(':').next() == Some(name)).and_then(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let uid = fields.get(2)?.parse::<u32>().ok()?;
            let home = fields.get(5)?;
            Some((uid, std::path::PathBuf::from(home)))
        })
    };
    config.user.and_then(|user| record(&user.name)).or_else(|| record(installed?))
}

/// One entry of a baked list: trimmed, non-empty.
fn entries(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// The axis opinion a declaration text carries: None when the axis key
/// is absent — no opinion, the baked list's question to answer — and
/// Some(list) when named, empty included. The whole local-declaration
/// ruling lives in this distinction, so it is one function.
pub fn axis_opinion(text: &str, axis: Axis) -> anyhow::Result<Option<Vec<String>>> {
    let value: toml::Value = parse_toml(text)?;
    match value.get("packages").and_then(|p| p.get(axis.key())) {
        None => Ok(None),
        Some(list) => Ok(Some(
            list.as_array()
                .ok_or_else(|| anyhow::anyhow!("[packages].{} is not a list", axis.key()))?
                .iter()
                .map(|item| {
                    item.as_str().map(String::from).ok_or_else(|| {
                        anyhow::anyhow!("[packages].{} holds a non-string", axis.key())
                    })
                })
                .collect::<anyhow::Result<Vec<String>>>()?,
        )),
    }
}

/// The resolution, pure: local declaration text in (None when there is
/// no file to read) with its path, and the baked list's path for the
/// last-resort answer. Everything live about the machine sits in the
/// text, so the decision table is testable without one.
fn governing_core(
    axis: Axis,
    local_text: Option<&str>,
    local_path: &Path,
    baked_list_path: &Path,
) -> anyhow::Result<Governs> {
    let local = match local_text {
        None => None,
        Some(text) => {
            // The file parses and validates first — a typo must stop the
            // machine, not send convergence somewhere else — and then
            // the axis question is presence, because absent and empty
            // mean different things here.
            let parsed: Config = parse_toml(text).map_err(|e| {
                anyhow::anyhow!(
                    "the local declaration {} does not parse: {e}",
                    local_path.display()
                )
            })?;
            parsed.validate().map_err(|e| {
                anyhow::anyhow!(
                    "the local declaration {} does not validate: {e}",
                    local_path.display()
                )
            })?;
            axis_opinion(text, axis)
                .map_err(|e| anyhow::anyhow!("{}: {e}", local_path.display()))?
        }
    };
    Ok(match local {
        Some(list) => Governs { source: Source::Local, path: local_path.to_path_buf(), list },
        None => Governs {
            source: Source::Baked,
            path: baked_list_path.to_path_buf(),
            list: std::fs::read_to_string(baked_list_path)
                .map_or_else(|_| Vec::new(), |t| entries(&t)),
        },
    })
}

#[derive(Clone)]
pub struct Action {
    pub rel: &'static str,
    pub cmd: String,
    pub why: String,
}

impl Action {
    pub fn new(rel: &'static str, cmd: impl Into<String>, why: impl Into<String>) -> Self {
        let cmd = apply_config_flag(cmd.into(), CONFIG_FLAG.get().and_then(Option::as_deref));
        Self { rel, cmd, why: why.into() }
    }
}

/// The `--config` this invocation carried, already rendered as the flag
/// to append to printed commands; None when the declaration was
/// discovered rather than named. Set once in main, before any affordance
/// exists to carry it.
///
/// Affordances are promises that a command is runnable, and a hint that
/// drops `--config` names a different file than the command that printed
/// it. From a directory with no kuma.toml that's a loud error; from one
/// with an unrelated kuma.toml it's a silent write into the wrong
/// declaration. Discovered paths deliberately stay off the printed
/// command: they'd resolve the same way for the reader, and every write
/// this suggests already names its target in the line above.
static CONFIG_FLAG: OnceLock<Option<String>> = OnceLock::new();

/// The verbs that use the declaration, or the lock beside it. The rest
/// accept `--config`, because it is global, and ignore it. Adding it to
/// one of those would claim it does something.
const CONFIG_VERBS: &[&str] = &[
    "add", "backup", "build", "capture", "check", "clean", "diff", "doctor", "edit", "generate",
    "init", "install", "iso", "remove", "snapshot", "switch", "sync", "update", "upgrade",
];

/// Called once from main with the `--config` path, or None when discovery
/// found the declaration on its own.
pub fn set_config_flag(explicit: Option<&Path>) {
    let _ = CONFIG_FLAG.set(
        explicit.map(|path| format!(" --config {}", shell_quote(&path.display().to_string()))),
    );
}

/// The pure half of the flag logic, so tests can exercise it without
/// touching the process-wide cell (which, once set, would leak into every
/// other test's affordances).
fn apply_config_flag(cmd: String, flag: Option<&str>) -> String {
    let Some(flag) = flag else { return cmd };
    let kuma = cmd.strip_prefix("sudo ").unwrap_or(&cmd);
    match kuma.strip_prefix("kuma ").and_then(|rest| rest.split_whitespace().next()) {
        Some(verb) if CONFIG_VERBS.contains(&verb) => format!("{cmd}{flag}"),
        _ => cmd,
    }
}

/// Single-quote anything that isn't a bare word, so a declaration under a
/// directory with a space in it survives the copy-paste it was printed
/// for. Every place a kuma-controlled string lands in one shell word —
/// the printed affordances, the generated dnf script, the VM apply —
/// quotes through this one function.
pub(crate) fn shell_quote(text: &str) -> String {
    let bare = !text.is_empty()
        && text.chars().all(|c| c.is_ascii_alphanumeric() || "._/-@+:,=".contains(c));
    if bare {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// How to change the declaration at `path`. Not `$EDITOR <path>`, which
/// runs the file itself when EDITOR is unset. The copy in the image is
/// read-only, so there the first step is `kuma init`.
pub fn edit_action(path: &Path, why: impl Into<String>) -> Action {
    if path == Path::new(BAKED_CONFIG) {
        return Action::new("init", "kuma init", "copy this machine's declaration here to edit it");
    }
    Action::new("edit", "kuma edit", why)
}

/// ` --tag <tag>` for a suggested command, or nothing for the default.
/// Without it the command would act on a different image.
pub fn tag_flag(tag: &str) -> String {
    if tag == crate::DEFAULT_TAG {
        String::new()
    } else {
        format!(" --tag {}", shell_quote(tag))
    }
}

/// The one edge out of "staged" — shared by everything that stages
/// (switch, update, the bare-kuma classifier), so the promise it makes
/// about rollback can never fork.
pub fn reboot_action() -> Action {
    Action::new(
        "reboot",
        "sudo systemctl reboot",
        "restarts into the new system; kuma rollback goes back to the previous one",
    )
}

/// The JSON twin of say::next: one shape for affordances everywhere
/// --json is spoken (bare kuma, doctor, diff).
pub fn action_json(action: &Action) -> serde_json::Value {
    serde_json::json!({ "rel": action.rel, "cmd": action.cmd, "why": action.why })
}

enum ConfigFact {
    Missing,
    Invalid(String),
    Loaded {
        rpm: usize,
        flatpak: usize,
        brew: usize,
    },
    /// No working copy around; the machine's own baked declaration
    /// (BAKED_CONFIG) speaks for it.
    Baked {
        rpm: usize,
        flatpak: usize,
        brew: usize,
    },
}

struct ImageFact {
    id: String,
    age_secs: u64,
    /// kuma.toml was modified after this image was built.
    edited_after: bool,
    /// `io.kuma.builder`: which kuma generated this image. None for images
    /// built before the label existed, which is itself the answer — those
    /// were built by a kuma older than this one.
    builder: Option<String>,
    /// `io.kuma.delta`: the kuma that delta-compiled this image onto a
    /// release, when a delta compiled it. Under a delta the builder
    /// label is always the older compiler — that is not staleness — so
    /// the stale-build question switches to the version label.
    delta: Option<String>,
    /// `org.opencontainers.image.version`: the release the image
    /// reports. The version the machine runs after it boots this
    /// image, whatever compiled it.
    version_label: Option<String>,
}

enum MachineFact {
    /// No ostree/bootc underneath — a build/test workspace.
    NotBootc,
    /// A bootc machine that isn't running a kuma image (yet).
    BootcForeign,
    Kuma {
        staged: bool,
        drift: Vec<String>,
        /// Image ID from DEPLOYED_ID_FILE; None until the first `kuma
        /// switch` on this machine (ISO installs start without it).
        deployed_id: Option<String>,
    },
}

struct Observed {
    config_path: String,
    config: ConfigFact,
    image: Option<ImageFact>,
    machine: MachineFact,
    /// Running from installer media. A field rather than a probe inside
    /// `classify`, so the classifier stays a pure function of what was
    /// observed and this state is testable without an ISO.
    live: bool,
    /// The image that media was built from, when it recorded one. Read
    /// here for the same reason `live` is: the fact a live session shows
    /// names the image `kuma install` would write, and that answer is
    /// this media's own when it can be pulled.
    live_source: Option<String>,
    /// Whether this media carries its image, so installing needs no network.
    carried: bool,
    /// The machine runs an image straight from a registry, and a release
    /// exists for its desktop: the case `kuma upgrade` fetches for.
    /// `kuma update` would move it to a local build.
    fetches_releases: bool,
    /// Convergence units running right now, by the name a person would
    /// recognise ("flatpak", "brew", "user").
    ///
    /// A first boot spends minutes installing declared apps, and for all
    /// of it the machine genuinely does not match its declaration. Read
    /// as a snapshot it is drift; read in time it is progress, and
    /// telling somebody to `kuma sync` while a sync is running is
    /// offering them work already underway.
    converging: Vec<&'static str>,
}

struct Snapshot {
    state: &'static str,
    headline: String,
    facts: [(&'static str, String); 3],
    actions: Vec<Action>,
}

/// Entry point for bare `kuma`.
pub fn root(config_path: &Path, json: bool) -> Result<()> {
    let snapshot = classify(&observe(config_path));
    if json {
        println!("{}", serde_json::to_string_pretty(&json_of(&snapshot))?);
        return Ok(());
    }
    print!("{}", render_root(&snapshot, crate::say::Style::for_stdout()));
    Ok(())
}

/// Bare `kuma` for people: the headline, the three facts under plain
/// labels, then what to do next. The JSON keeps its own keys.
fn render_root(snapshot: &Snapshot, style: crate::say::Style) -> String {
    // Green when nothing is waiting, yellow when something is.
    let calm = matches!(snapshot.state, "in-sync" | "live");
    let mut out =
        format!("{}\n\n", style.paint(if calm { "32" } else { "33" }, &snapshot.headline));
    for (key, detail) in &snapshot.facts {
        let label = match *key {
            "config" => "kuma.toml",
            "image" => "System",
            "machine" => "Computer",
            other => other,
        };
        out.push_str(&format!("{label:<11} {detail}\n"));
    }
    if !snapshot.actions.is_empty() {
        out.push('\n');
        out.push_str(&crate::say::next("Next", &snapshot.actions, style));
    }
    out.push_str(&format!("\n{}\n", style.paint("2", "Run kuma --help to see every command.")));
    out
}

fn json_of(snapshot: &Snapshot) -> serde_json::Value {
    serde_json::json!({
        "state": snapshot.state,
        "headline": snapshot.headline,
        "facts": {
            "config": snapshot.facts[0].1,
            "image": snapshot.facts[1].1,
            "machine": snapshot.facts[2].1,
        },
        "actions": snapshot.actions.iter().map(action_json).collect::<Vec<_>>(),
    })
}

fn observe(config_path: &Path) -> Observed {
    let config = if config_path.exists() {
        match Config::load(config_path) {
            Ok(config) => ConfigFact::Loaded {
                rpm: config.packages.rpm.len(),
                flatpak: config.packages.flatpak.len(),
                brew: config.packages.brew.len(),
            },
            Err(e) => ConfigFact::Invalid(format!("{e:#}")),
        }
    } else if let Ok(config) = Config::load(Path::new(BAKED_CONFIG)) {
        ConfigFact::Baked {
            rpm: config.packages.rpm.len(),
            flatpak: config.packages.flatpak.len(),
            brew: config.packages.brew.len(),
        }
    } else {
        ConfigFact::Missing
    };

    // The builder label rides along with the id and the timestamp rather
    // than costing a second call. It is last because it is the only field
    // that can contain spaces, so a splitn leaves it whole.
    // The labels ride along with the id and the timestamp rather than
    // costing a second call. io.kuma.delta and the version label have
    // no spaces (the plain version number), so builder — the only field
    // that can contain spaces — stays last, and a splitn leaves it whole.
    let image = host_output(&[
        "podman",
        "image",
        "inspect",
        "--format",
        "{{.Id}} {{.Created.Unix}} {{index .Config.Labels \"io.kuma.delta\"}} \
         {{index .Config.Labels \"org.opencontainers.image.version\"}} \
         {{index .Config.Labels \"io.kuma.builder\"}}",
        crate::DEFAULT_TAG,
    ])
    .ok()
    .and_then(|out| {
        let mut parts = out.trim().splitn(5, ' ');
        let id = parts.next()?;
        let created = parts.next()?;
        // podman prints "<no value>" for a label the image does not carry.
        let label = |raw: Option<&str>| {
            raw.map(str::trim).filter(|b| !b.is_empty() && *b != "<no value>").map(str::to_string)
        };
        let delta = label(parts.next());
        let version_label = label(parts.next());
        let builder = label(parts.next());
        let created: i64 = created.parse().ok()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(created);
        let edited = std::fs::metadata(config_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        Some(ImageFact {
            id: id.to_string(),
            age_secs: now.saturating_sub(created).max(0) as u64,
            edited_after: edited.is_some_and(|mtime| mtime > created),
            builder,
            delta,
            version_label,
        })
    });

    // Asked only of a machine that has those units. On a workspace
    // there is nothing to converge and no unit to ask about, and a probe
    // that runs `systemctl` to learn nothing is a probe that costs
    // something for it.
    let machine = observe_machine();
    let desktop = [config_path, Path::new(BAKED_CONFIG)]
        .into_iter()
        .find(|path| path.exists())
        .and_then(|path| Config::load(path).ok())
        .map(|config| config.system.desktop);
    let fetches_releases = matches!(machine, MachineFact::Kuma { .. })
        && desktop.is_some_and(|desktop| desktop.release_tag().is_some())
        && booted_origin().is_some_and(|origin| origin_is_registry(&origin));
    let converging =
        if matches!(machine, MachineFact::Kuma { .. }) { observe_converging() } else { Vec::new() };

    Observed {
        config_path: config_path.display().to_string(),
        config,
        image,
        machine,
        live: Path::new(crate::liveiso::LIVE_MARKER).exists(),
        live_source: crate::inspect::live_source(),
        carried: crate::liveiso::restore_pack().is_some(),
        fetches_releases,
        converging,
    }
}

/// The booted deployment's origin file. `bootc status` says the same and
/// needs root, which bare `kuma` never asks for. None wherever it cannot
/// be read, a container included.
fn booted_origin() -> Option<String> {
    let cmdline = std::fs::read_to_string("/proc/cmdline").ok()?;
    let link = cmdline.split_whitespace().find_map(|arg| arg.strip_prefix("ostree="))?;
    let deployment = std::fs::canonicalize(format!("/sysroot{link}")).ok()?;
    std::fs::read_to_string(format!("{}.origin", deployment.display())).ok()
}

/// Whether an origin file names an image in a registry. The question
/// `upgrade_lane` asks of bootc, asked of the file bootc reads.
fn origin_is_registry(origin: &str) -> bool {
    let Some(reference) =
        origin.lines().find_map(|line| line.trim().strip_prefix("container-image-reference="))
    else {
        return false;
    };
    // The signature policy comes first, and one kind names a remote:
    // `ostree-unverified-image:docker://ghcr.io/...`, or
    // `ostree-unverified-registry:ghcr.io/...`.
    let image = match reference.split_once("docker://") {
        Some((_, image)) => image,
        None => match reference.split_once("-registry:") {
            Some((_, image)) => image,
            None => return false,
        },
    };
    !image.is_empty() && !image.starts_with("localhost/")
}

/// Which convergence units are running, asked passwordlessly like every
/// other probe here. One call for all three: `systemctl is-active` prints
/// a line per unit in the order given, and exits non-zero when any of
/// them is inactive, which is the normal case and not an error.
fn observe_converging() -> Vec<&'static str> {
    const UNITS: [(&str, &str); 3] = [
        ("kuma-flatpak-sync.service", "flatpak"),
        ("kuma-brew-sync.service", "brew"),
        ("kuma-user-sync.service", "user"),
    ];
    let names: Vec<&str> = UNITS.iter().map(|(unit, _)| *unit).collect();
    let mut args = vec!["systemctl", "is-active"];
    args.extend(&names);
    let Ok(out) = host_output_any(&args) else {
        return Vec::new();
    };
    out.lines()
        .map(str::trim)
        .zip(UNITS)
        .filter(|(state, _)| *state == "activating" || *state == "active")
        .map(|(_, (_, label))| label)
        .collect()
}

fn observe_machine() -> MachineFact {
    if !Path::new("/run/ostree-booted").exists() {
        return MachineFact::NotBootc;
    }
    if !Path::new("/usr/lib/kuma").is_dir() {
        return MachineFact::BootcForeign;
    }
    let staged = Path::new("/run/ostree/staged-deployment").exists();
    let machine = Machine::drift();
    let mut drift = Vec::new();

    // Drift is measured against the authority convergence actually
    // follows: `governing` — the machine's own declaration where it
    // names the axis, the image's baked list otherwise. This probe read
    // the baked list file directly, on the strength of "the baked lists
    // are what convergence follows" — true once, false since the
    // convergers moved to the CLI's authority answer (the nano
    // incident's ruling). A machine whose declaration dropped an app
    // the release still bakes then read as drifted by an app no sync
    // would ever touch: the summary promised work the actor had stopped
    // meaning to do. The same authority split — summary reads one
    // source, actor another — is recorded in inventory.rs from the brew
    // half; this was its flatpak twin.
    //
    // A governing answer that ERRORS (an unreadable or foreign local
    // declaration) stays quiet here: an authority that cannot answer is
    // sync's loud refusal, not a baseline to guess around — inventing
    // one is the bug this fixes.
    for (axis, installed) in [
        (Axis::Flatpak, machine.flatpak_system.as_ref()),
        (Axis::Brew, machine.brew_installed.as_ref()),
    ] {
        let Ok(governs) = governing(axis) else {
            continue;
        };
        let Some(installed) = installed else {
            continue;
        };
        let declared: BTreeSet<&str> = governs.list.iter().map(|f| short(f)).collect();
        count(
            &mut drift,
            declared.iter().filter(|app| !installed.contains(**app)).count(),
            match axis {
                Axis::Flatpak => ("Flatpak app to install", "Flatpak apps to install"),
                Axis::Brew => ("Homebrew tool to install", "Homebrew tools to install"),
            },
        );
        count(
            &mut drift,
            installed
                .iter()
                .filter(|app| {
                    let list = match axis {
                        Axis::Flatpak => List::Flatpak,
                        Axis::Brew => List::Brew,
                    };
                    machine.convergence_removes(list, app, &declared)
                })
                .count(),
            match axis {
                Axis::Flatpak => ("Flatpak app to remove", "Flatpak apps to remove"),
                Axis::Brew => ("Homebrew tool to remove", "Homebrew tools to remove"),
            },
        );
    }
    let deployed_id = std::fs::read_to_string(DEPLOYED_ID_FILE)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    MachineFact::Kuma { staged, drift, deployed_id }
}

fn count(drift: &mut Vec<String>, n: usize, (one, many): (&str, &str)) {
    if n > 0 {
        drift.push(crate::say::counted(n, one, many));
    }
}

/// The state machine, in one place: conditions are checked in priority
/// order; the first that holds names the state, and every condition that
/// holds contributes its edges. Pure, so it's testable without a machine.
fn classify(obs: &Observed) -> Snapshot {
    // Live media returns before anything else is considered, rather than
    // claiming first and letting the rest contribute edges like every
    // other state does.
    //
    // The reason is that the other branches read this session as a
    // developer's workstation and are each individually right about it:
    // there is no bootc deployment, `localhost/kuma:latest` is genuinely
    // not in podman storage, and the declaration genuinely has not been
    // built here. Together they produced `state: in-sync - nothing
    // pending` with a single `kuma init` edge, on the one medium where
    // the person reading is most likely to be a stranger and the answer
    // "nothing pending" is most wrong. Nothing else is worth saying here,
    // so nothing else is said.
    if obs.live {
        return Snapshot {
            state: "live",
            headline: "You're running from installer media. Nothing here is kept.".into(),
            facts: live_facts(obs),
            // One edge, and it exists only because there is now a
            // published image to pull. While there was not, an empty
            // list was the honest answer: an affordance that fails is
            // worse than an absence that is stated.
            //
            // Bare `kuma install`, with no device path, because that is
            // the form a stranger can act on: it lists the disks it
            // found and asks. It is safe to follow: a person has to type
            // `erase` first, and anything else only gets the plan.
            actions: vec![Action::new(
                "install",
                "kuma install",
                "installs kumaOS onto a disk; it asks a few questions, then checks with you before erasing anything",
            )],
        };
    }
    let mut state: Option<(&'static str, String)> = None;
    let mut actions: Vec<Action> = Vec::new();
    let mut claim = |s: &'static str, headline: String| {
        state.get_or_insert((s, headline));
    };

    if let ConfigFact::Invalid(err) = &obs.config {
        claim(
            "config-invalid",
            format!("{} has a mistake, so nothing can be built from it.", shown(&obs.config_path)),
        );
        actions.push(edit_action(Path::new(&obs.config_path), err.clone()));
    }
    if let MachineFact::Kuma { staged: true, .. } = &obs.machine {
        claim("staged", "A new system is ready. Restart to start using it.".into());
        actions.push(reboot_action());
    }
    if let (ConfigFact::Loaded { .. }, None) = (&obs.config, &obs.image) {
        claim(
            "not-built",
            format!("{} hasn't been built on this computer yet.", shown(&obs.config_path)),
        );
        actions.push(Action::new("build", "kuma build", "builds a system from kuma.toml"));
    }
    if matches!(&obs.config, ConfigFact::Loaded { .. })
        && obs.image.as_ref().is_some_and(|i| i.edited_after)
    {
        claim("edited", "You've changed kuma.toml since the last build.".into());
        actions.push(Action::new("build", "kuma build", "builds a new system with your changes"));
    }
    // Below `edited` on purpose: when the declaration changed too, that is
    // the more familiar reason and both edges are the same `kuma build`.
    // The claim is "a different kuma", never "an older" one. Ordering two
    // of these strings would mean ranking a commit sha against another,
    // and running a deliberately older binary is a real thing to do.
    // Under a delta build the question changes shape: the image's
    // builder label is the compiler that delta-built it — always older
    // than the release the machine runs after rebooting — so the
    // in-sync question becomes "is the machine running the release it
    // reports": the image's version label against the running kuma's
    // number. In sync, quiet; out of sync, the honest claim.
    if obs.image.as_ref().is_some_and(|i| i.builder.as_deref() != Some(crate::VERSION)) {
        match obs.image.as_ref().and_then(|i| i.delta.clone()) {
            Some(_compiler) => {
                // In sync (the image reports the release the machine
                // runs after rebooting into it — the delta's normal
                // state), quiet. Out of sync, the discrepancy names
                // itself; the edges are already on the list — reboot
                // when staged, `kuma switch` when the delta never
                // staged — and `kuma update` would be the wrong one of
                // the three to offer here.
                let reports = obs
                    .image
                    .as_ref()
                    .and_then(|i| i.version_label.clone())
                    .unwrap_or_else(|| "an unlabeled image".to_string());
                if reports != crate::KUMA_VERSION {
                    claim(
                        "stale-build",
                        format!(
                            "Your system says it's kumaOS {reports}, but kuma {} is running. \
                             Restart to use the new release.",
                            crate::KUMA_VERSION
                        ),
                    );
                }
            }
            None => {
                let built_by = match obs.image.as_ref().and_then(|i| i.builder.as_deref()) {
                    Some(other) => format!("kuma {other}"),
                    None => "an older kuma".into(),
                };
                claim(
                    "stale-build",
                    format!("Your system was built with {built_by}, not the kuma that's running."),
                );
                actions.push(Action::new(
                    "build",
                    "kuma build",
                    "builds it again with the kuma you're running",
                ));
            }
        }
    }
    if let (Some(image), MachineFact::Kuma { deployed_id: Some(deployed), .. }) =
        (&obs.image, &obs.machine)
    {
        if *deployed != image.id {
            claim("built-ahead", "You've built a newer system than the one running.".into());
            actions.push(Action::new(
                "switch",
                "kuma switch",
                "sets it to start on the next restart",
            ));
        }
    }
    // Above drift, because during a first boot both are true and only
    // one of them is the answer: the declared apps are not installed
    // *yet*. A machine that spends three minutes downloading a gigabyte
    // of flatpaks reported drift for all of it and offered a sync that
    // was already running.
    if !obs.converging.is_empty() {
        claim("converging", {
            let syncing: Vec<&str> = obs
                .converging
                .iter()
                .map(|name| match *name {
                    "flatpak" => "Flatpak apps",
                    "brew" => "Homebrew tools",
                    "user" => "your account settings",
                    other => other,
                })
                .collect();
            format!("{} are syncing now.", crate::say::upper_first(&crate::say::and_list(&syncing)))
        });
        actions.push(Action::new(
            "watch",
            "journalctl -fu kuma-flatpak-sync",
            "shows the Flatpak sync as it happens",
        ));
    }
    if let MachineFact::Kuma { drift, .. } = &obs.machine {
        if !drift.is_empty() {
            claim(
                "drifted",
                format!(
                    "This computer doesn't match kuma.toml yet: {}.",
                    crate::say::and_list(drift)
                ),
            );
            // No sync edge while one is running: it starts the same
            // units, and telling somebody to start what is already
            // started is how an interface loses their trust. diff still
            // reads, and reading is always safe.
            if obs.converging.is_empty() {
                actions.push(Action::new(
                    "sync",
                    "kuma sync",
                    "installs and removes what's needed now; this also happens at startup and daily",
                ));
            }
            actions.push(Action::new("diff", "kuma diff", "shows exactly what's different"));
        }
    }
    if obs.image.is_some() && actions.is_empty() {
        match &obs.machine {
            MachineFact::BootcForeign => {
                claim(
                    "built",
                    "Your system is built, and this computer could switch to it.".into(),
                );
                actions.push(Action::new(
                    "switch",
                    "kuma switch",
                    "sets this computer to start it on the next restart",
                ));
                actions.push(Action::new(
                    "vm",
                    "kuma vm",
                    "tries it in a throwaway virtual machine instead",
                ));
            }
            MachineFact::NotBootc => {
                claim(
                    "built",
                    "Your system is built, but this computer can't run it directly.".into(),
                );
                actions.push(Action::new("vm", "kuma vm", "tries it in a virtual machine"));
                actions.push(Action::new(
                    "iso",
                    "kuma iso",
                    "makes installer media for a real computer",
                ));
            }
            MachineFact::Kuma { .. } => {}
        }
    }
    if matches!(&obs.machine, MachineFact::Kuma { .. }) && actions.is_empty() {
        claim("in-sync", "This computer matches kuma.toml. Nothing is waiting.".into());
        actions.push(if obs.fetches_releases {
            Action::new("upgrade", "kuma upgrade", "moves to the newest kumaOS release")
        } else {
            Action::new(
                "update",
                "kuma update",
                "builds your system again with the latest Fedora packages",
            )
        });
        actions.push(Action::new(
            "doctor",
            "kuma doctor",
            "checks this computer's health in detail",
        ));
    }
    match &obs.config {
        ConfigFact::Missing => {
            claim("no-config", "There's no kuma.toml yet.".into());
            actions.push(Action::new("init", "kuma init", "writes a kuma.toml to start from"));
        }
        ConfigFact::Baked { .. } => {
            actions.push(Action::new(
                "init",
                "kuma init",
                "copies the kuma.toml this system was built from, so you can edit it",
            ));
        }
        _ => {}
    }

    let (state, headline) = state.unwrap_or(("in-sync", "Nothing is waiting.".into()));
    Snapshot { state, headline, facts: facts_of(obs), actions }
}

/// The three facts that mean something on installer media.
///
/// The ordinary `machine` line would say "not a bootc machine
/// (build/test workspace)", which is true of the mechanism and wrong
/// about the situation.
fn live_facts(obs: &Observed) -> [(&'static str, String); 3] {
    let config = match &obs.config {
        ConfigFact::Loaded { rpm, flatpak, brew } | ConfigFact::Baked { rpm, flatpak, brew } => {
            format!("{}; what this media would install", package_counts(*rpm, *flatpak, *brew))
        }
        _ => "none on this media".to_string(),
    };
    // The same three names the other states use, because `json_of` maps
    // them by position and docs/agents.md promises those keys. Only what
    // they say changes.
    [
        ("config", config),
        ("image", "this media's own system, read-only; changes last until you shut down".into()),
        // The image install would actually write, which on media built
        // from a registry reference is that reference rather than the
        // published one. Resolved by the same function install uses, so
        // the fact and the verb cannot say different things.
        (
            "machine",
            format!(
                "nothing installed yet; kuma install installs {}",
                crate::install::image_for_media(obs.live_source.as_deref(), obs.carried).0
            ),
        ),
    ]
}

fn facts_of(obs: &Observed) -> [(&'static str, String); 3] {
    let config = match &obs.config {
        ConfigFact::Missing => format!("none ({} doesn't exist)", shown(&obs.config_path)),
        ConfigFact::Invalid(_) => format!("{} (has a mistake)", shown(&obs.config_path)),
        ConfigFact::Loaded { rpm, flatpak, brew } => {
            format!("{}: {}", shown(&obs.config_path), package_counts(*rpm, *flatpak, *brew))
        }
        ConfigFact::Baked { rpm, flatpak, brew } => format!(
            "{BAKED_CONFIG} (the copy built into this system): {}",
            package_counts(*rpm, *flatpak, *brew)
        ),
    };
    let image = match &obs.image {
        None => format!("none built yet ({})", crate::DEFAULT_TAG),
        Some(image) => {
            let edited =
                if image.edited_after { ", before your last change to kuma.toml" } else { "" };
            // Named only when it is not this kuma. Stamping every line with
            // the version you are already running says nothing.
            let by = match image.builder.as_deref() {
                Some(b) if b == crate::VERSION => String::new(),
                Some(other) => format!(" with kuma {other}"),
                None => " with an older kuma".into(),
            };
            format!(
                "{}, built {} ago{by}{edited}",
                crate::DEFAULT_TAG,
                crate::say::human_age(image.age_secs)
            )
        }
    };
    let machine = match &obs.machine {
        MachineFact::NotBootc => "not running kumaOS; this is a computer kuma builds on".into(),
        MachineFact::BootcForeign => "a bootc system, but not running kumaOS".into(),
        MachineFact::Kuma { staged, drift, .. } => {
            let mut said = "running kumaOS".to_string();
            if *staged {
                said.push_str(", with a new system ready for the next restart");
            }
            if drift.is_empty() {
                said.push_str(", and up to date with kuma.toml");
            } else {
                said.push_str(&format!(", with {}", crate::say::and_list(drift)));
            }
            said
        }
    };
    [("config", config), ("image", image), ("machine", machine)]
}

/// "5 system packages, 1 Flatpak app, 6 Homebrew tools".
fn package_counts(rpm: usize, flatpak: usize, brew: usize) -> String {
    use crate::say::counted;
    format!(
        "{}, {}, {}",
        counted(rpm, "system package", "system packages"),
        counted(flatpak, "Flatpak app", "Flatpak apps"),
        counted(brew, "Homebrew tool", "Homebrew tools")
    )
}

/// A path from the observation, as people read it.
fn shown(path: &str) -> String {
    crate::say::tilde(Path::new(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_kuma_reads_as_plain_words() {
        let snapshot = Snapshot {
            state: "in-sync",
            headline: "This computer matches kuma.toml. Nothing is waiting.".into(),
            facts: [
                (
                    "config",
                    "~/.config/kuma/kuma.toml: 1 system package, 2 Flatpak apps, 0 Homebrew tools"
                        .into(),
                ),
                ("image", "localhost/kuma:latest, built 4 hours ago".into()),
                ("machine", "running kumaOS, and up to date with kuma.toml".into()),
            ],
            actions: vec![Action::new(
                "doctor",
                "kuma doctor",
                "checks this computer's health in detail",
            )],
        };
        assert_eq!(
            render_root(&snapshot, crate::say::Style { color: false }),
            "This computer matches kuma.toml. Nothing is waiting.\n\n\
             kuma.toml   ~/.config/kuma/kuma.toml: 1 system package, 2 Flatpak apps, 0 Homebrew tools\n\
             System      localhost/kuma:latest, built 4 hours ago\n\
             Computer    running kumaOS, and up to date with kuma.toml\n\n\
             Next\n  kuma doctor   Checks this computer's health in detail.\n\n\
             Run kuma --help to see every command.\n"
        );
        assert_eq!(crate::say::human_age(4 * 3600 + 5), "4 hours");
        assert_eq!(package_counts(1, 1, 2), "1 system package, 1 Flatpak app, 2 Homebrew tools");
    }

    fn workspace(config: ConfigFact, image: Option<ImageFact>, machine: MachineFact) -> Observed {
        Observed {
            config_path: "kuma.toml".into(),
            config,
            image,
            machine,
            live: false,
            live_source: None,
            carried: false,
            fetches_releases: false,
            converging: Vec::new(),
        }
    }

    /// Convergence takes back only what it installed, and this is the
    /// count that says so before anything runs. It got this wrong for
    /// flatpaks while getting it right for brew: an app installed from a
    /// store counted as one to remove, so bare `kuma` reported drift on a
    /// machine `kuma diff` called clean, and the two disagreed in the
    /// direction that makes somebody think their apps are about to go.
    ///
    /// Asked through the one rule now, the way the probe and the diff
    /// both ask it, so the test pins the rule rather than a private
    /// copy of it.
    #[test]
    fn only_what_kuma_installed_can_be_taken_back() {
        use crate::inventory::{List, Machine};
        let declared: BTreeSet<&str> = BTreeSet::from(["org.mozilla.firefox"]);
        let machine_of = |ours: &[&str]| Machine {
            rpm: None,
            flatpak_system: None,
            flatpak_origins: Default::default(),
            flatpak_user: BTreeSet::new(),
            flatpak_state: ours.iter().map(|s| s.to_string()).collect(),
            brew_installed: None,
            brew_leaves: BTreeSet::new(),
            brew_state: BTreeSet::new(),
        };
        // Firefox and mpv arrived through kuma; Boxes is the owner's.
        let machine = machine_of(&["org.mozilla.firefox", "io.mpv.Mpv"]);
        assert!(machine.convergence_removes(List::Flatpak, "io.mpv.Mpv", &declared));
        assert!(
            !machine.convergence_removes(List::Flatpak, "org.gnome.Boxes", &declared),
            "Boxes is not kuma's to take"
        );
        assert!(!machine.convergence_removes(List::Flatpak, "org.mozilla.firefox", &declared));

        // Nothing kuma installed is undeclared, so nothing is pending
        // however much else is on the machine.
        let machine = machine_of(&["org.mozilla.firefox"]);
        assert!(!machine.convergence_removes(List::Flatpak, "io.mpv.Mpv", &declared));

        // And the record being absent (a machine that has never converged)
        // is not a licence to remove everything.
        let machine = machine_of(&[]);
        assert!(!machine.convergence_removes(List::Flatpak, "io.mpv.Mpv", &declared));
    }

    /// What a stranger sees. Every fact a live session presents to the
    /// ordinary classifier is individually true and collectively says
    /// "developer's laptop, nothing to do": no bootc deployment, no
    /// image in podman storage, a declaration never built here. That
    /// combination used to render as `in-sync - nothing pending` with a
    /// `kuma init` edge, on the one medium whose whole purpose is that
    /// something is pending.
    #[test]
    fn live_media_outranks_every_reading_of_a_workspace() {
        let mut obs = workspace(
            ConfigFact::Baked { rpm: 6, flatpak: 7, brew: 7 },
            None,
            MachineFact::NotBootc,
        );
        assert_eq!(classify(&obs).state, "in-sync");

        obs.live = true;
        let snap = classify(&obs);
        assert_eq!(snap.state, "live");
        assert!(snap.headline.contains("Nothing here is kept"), "{}", snap.headline);
        // The one move a live session has. It was deliberately absent
        // while kuma published nothing to install; now that it does, the
        // medium whose whole purpose is that something is pending has to
        // name it. Bare, because a stranger cannot be expected to know a
        // device path, and `kuma install --disk /dev/???` is not a move
        // anyone can take.
        assert_eq!(snap.actions.len(), 1);
        assert_eq!(snap.actions[0].cmd, "kuma install");
        assert!(!snap.facts.iter().any(|(_, d)| d.contains("build/test workspace")));
        // The keys docs/agents.md promises, whatever the state.
        assert_eq!(snap.facts.map(|(name, _)| name), ["config", "image", "machine"]);
    }

    /// A live session says which image installing would write, and the
    /// answer is not always kuma's published one. Media built from a
    /// registry reference installs that reference, and saying otherwise
    /// would promise a stranger the wrong system.
    #[test]
    fn a_live_session_names_the_image_its_install_would_write() {
        let mut obs = workspace(
            ConfigFact::Baked { rpm: 6, flatpak: 7, brew: 7 },
            None,
            MachineFact::NotBootc,
        );
        obs.live = true;

        let machine = |obs: &Observed| classify(obs).facts[2].1.clone();
        // Nothing recorded: media from before kuma wrote this down.
        assert!(machine(&obs).contains(crate::PUBLISHED_IMAGE));

        // A registry reference is what the media is, so it is what an
        // install writes.
        obs.live_source = Some("ghcr.io/someone/kuma:cosmic".into());
        assert!(machine(&obs).contains("ghcr.io/someone/kuma:cosmic"));

        // A local build cannot be pulled from anywhere, so the fact has
        // to name the image that actually gets installed.
        obs.live_source = Some("localhost/kuma:latest".into());
        let said = machine(&obs);
        assert!(said.contains(crate::PUBLISHED_IMAGE));
        assert!(!said.contains("localhost/"));

        // Unless the media carries it, and then it is what gets installed.
        obs.carried = true;
        assert!(machine(&obs).contains("localhost/kuma:latest"));
    }

    /// The bug this exists to prevent: capture's dry run printed `kuma
    /// capture --yes` after being pointed at a declaration with --config,
    /// and running it either failed from a directory with no kuma.toml or
    /// wrote into an unrelated one.
    #[test]
    fn config_flag_rides_along_on_verbs_that_read_the_declaration() {
        let flag = Some(" --config /home/x/kuma.toml");
        assert_eq!(
            apply_config_flag("kuma capture --yes".into(), flag),
            "kuma capture --yes --config /home/x/kuma.toml"
        );
        assert_eq!(
            apply_config_flag("kuma build".into(), flag),
            "kuma build --config /home/x/kuma.toml"
        );
    }

    /// `switch` reads the lock beside the declaration and `diff` reads
    /// the declaration. Both used to lose the flag.
    #[test]
    fn config_flag_is_kept_by_every_verb_that_uses_the_declaration() {
        let flag = " --config /home/x/kuma.toml";
        for cmd in [
            "kuma diff",
            "kuma doctor",
            "kuma edit",
            "kuma init",
            "kuma switch --yes",
            "kuma sync",
            "kuma upgrade --yes",
            "sudo kuma backup --init",
        ] {
            assert_eq!(apply_config_flag(cmd.into(), Some(flag)), format!("{cmd}{flag}"));
        }
    }

    #[test]
    fn the_read_only_declaration_is_copied_rather_than_edited() {
        assert_eq!(edit_action(Path::new("/home/x/kuma.toml"), "fix it").cmd, "kuma edit");
        assert_eq!(edit_action(Path::new(BAKED_CONFIG), "fix it").cmd, "kuma init");
    }

    #[test]
    fn a_suggested_command_keeps_the_tag() {
        assert_eq!(tag_flag(crate::DEFAULT_TAG), "");
        assert_eq!(tag_flag("localhost/test:a"), " --tag localhost/test:a");
    }

    /// Verbs that never use a declaration stay bare.
    #[test]
    fn config_flag_stays_off_verbs_that_ignore_it() {
        let flag = Some(" --config /home/x/kuma.toml");
        for cmd in ["kuma vm", "kuma rollback", "kuma hibernate --yes", "sudo kuma keymap apply de"]
        {
            assert_eq!(apply_config_flag(cmd.into(), flag), cmd, "{cmd} should not carry --config");
        }
    }

    /// Not every affordance is a kuma command, and the ones that aren't
    /// take no such flag.
    #[test]
    fn config_flag_stays_off_foreign_commands() {
        let flag = Some(" --config /home/x/kuma.toml");
        for cmd in ["sudo systemctl reboot", "sudo kumactl build", "kumactl build"] {
            assert_eq!(apply_config_flag(cmd.into(), flag), cmd);
        }
    }

    /// A discovered declaration resolves the same way for whoever runs the
    /// hint, so it stays off the line.
    #[test]
    fn discovered_declaration_prints_no_flag() {
        assert_eq!(apply_config_flag("kuma build".into(), None), "kuma build");
    }

    #[test]
    fn awkward_paths_survive_the_copy_paste() {
        assert_eq!(shell_quote("/home/x/kuma.toml"), "/home/x/kuma.toml");
        assert_eq!(shell_quote("/home/my box/kuma.toml"), "'/home/my box/kuma.toml'");
        assert_eq!(shell_quote("/tmp/it's.toml"), r"'/tmp/it'\''s.toml'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(
            shell_quote("localhost/kuma-base:m0123456789a"),
            "localhost/kuma-base:m0123456789a"
        );
    }

    fn loaded() -> ConfigFact {
        ConfigFact::Loaded { rpm: 2, flatpak: 1, brew: 0 }
    }
    /// Built by the running kuma unless a test says otherwise, so the
    /// existing cases keep testing what they were written to test.
    fn image(edited_after: bool) -> Option<ImageFact> {
        Some(ImageFact {
            id: "sha256:aaa".into(),
            age_secs: 60,
            edited_after,
            builder: Some(crate::VERSION.to_string()),
            ..image_delta(None, None)
        })
    }

    /// A delta-built image's facts: the builder label names the older
    /// compiler, the version label names the release it reports. The
    /// in-sync pair (compiler older, release == running kuma) must read
    /// quiet; an out-of-pair one must not.
    fn image_delta(delta: Option<&str>, version_label: Option<&str>) -> ImageFact {
        ImageFact {
            id: "sha256:aaa".into(),
            age_secs: 60,
            edited_after: false,
            builder: Some("44.9.0 (deadbee 2026-10-01)".into()),
            delta: delta.map(str::to_string),
            version_label: version_label.map(str::to_string),
        }
    }

    fn image_built_by(builder: Option<&str>) -> Option<ImageFact> {
        Some(ImageFact {
            id: "sha256:aaa".into(),
            age_secs: 60,
            edited_after: false,
            builder: builder.map(str::to_string),
            delta: None,
            version_label: None,
        })
    }
    fn kuma_machine(staged: bool, drift: Vec<String>, deployed_id: Option<&str>) -> MachineFact {
        MachineFact::Kuma { staged, drift, deployed_id: deployed_id.map(str::to_string) }
    }

    /// The gap this closes: an unchanged declaration built by a different
    /// binary produced an image the probe called in-sync, correctly by its
    /// own definition and uselessly in practice. Cost real time twice in
    /// one day before the image carried the answer.
    #[test]
    fn an_image_built_by_another_kuma_is_not_in_sync() {
        let snap = classify(&workspace(
            loaded(),
            image_built_by(Some("0.3.0 (deadbee 2026-08-01)")),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "stale-build");
        assert!(snap.headline.contains("0.3.0"), "name what built it: {}", snap.headline);
        assert!(snap.actions.iter().any(|a| a.cmd == "kuma build"));
    }

    /// Images predating the label are the common case on any machine that
    /// existed before it, and "unknown" is the answer, not an exemption:
    /// whatever built them was not this kuma.
    #[test]
    fn an_unlabelled_image_counts_as_built_by_another_kuma() {
        let snap = classify(&workspace(
            loaded(),
            image_built_by(None),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "stale-build");
        assert!(snap.actions.iter().any(|a| a.cmd == "kuma build"));
    }

    /// The half that matters more, since a check that always fires is one
    /// people learn to ignore.
    #[test]
    fn an_image_this_kuma_built_stays_quiet() {
        let snap = classify(&workspace(
            loaded(),
            image_built_by(Some(crate::VERSION)),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "in-sync");
        assert!(!snap.facts.iter().any(|(_, d)| d.contains("by kuma")), "{:?}", snap.facts);
    }

    /// A delta-built image names an older compiler in its builder label
    /// FOREVER — that is not staleness. In sync (the image reports the
    /// release the running kuma is), the probe stays quiet.
    #[test]
    fn a_delta_built_image_in_sync_stays_quiet() {
        let snap = classify(&workspace(
            loaded(),
            Some(image_delta(Some("44.9.0"), Some(crate::KUMA_VERSION))),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "in-sync", "{:?}", snap.state);
    }

    /// Out of sync — the image reports a release the running kuma is
    /// not — the probe says so, and names the delta for what it is.
    /// The version is hardcoded one past the tree's on purpose: it
    /// moves with every release bump, and the break is the review.
    #[test]
    fn a_delta_built_image_out_of_sync_says_what_it_reports() {
        let snap = classify(&workspace(
            loaded(),
            Some(image_delta(Some("44.9.0"), Some("44.16.0"))),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "stale-build");
        assert!(snap.headline.contains("Restart to use the new release"), "{}", snap.headline);
        assert!(snap.headline.contains("44.16.0"), "{}", snap.headline);
    }

    /// An edit is the more familiar reason to rebuild and the edge is the
    /// same, so it names the state. Pinned because the ordering reads like
    /// an accident and is not one.
    #[test]
    fn an_edit_outranks_the_builder_check() {
        let mut img = image(true).unwrap();
        img.builder = Some("0.3.0 (deadbee 2026-08-01)".into());
        let snap = classify(&workspace(loaded(), Some(img), kuma_machine(false, vec![], None)));
        assert_eq!(snap.state, "edited");
    }

    #[test]
    fn staged_outranks_edits_and_both_edges_appear() {
        let snap = classify(&workspace(loaded(), image(true), kuma_machine(true, vec![], None)));
        assert_eq!(snap.state, "staged");
        assert_eq!(snap.actions[0].rel, "reboot");
        assert!(snap.actions.iter().any(|a| a.rel == "build"));
    }

    #[test]
    fn fresh_directory_offers_init() {
        let snap = classify(&workspace(ConfigFact::Missing, None, MachineFact::NotBootc));
        assert_eq!(snap.state, "no-config");
        assert_eq!(snap.actions[0].cmd, "kuma init");
    }

    #[test]
    fn drift_offers_sync_then_diff() {
        let snap = classify(&workspace(
            loaded(),
            image(false),
            kuma_machine(false, vec!["1 flatpak(s) to install".into()], None),
        ));
        assert_eq!(snap.state, "drifted");
        assert_eq!(snap.actions[0].rel, "sync");
        assert_eq!(snap.actions[1].rel, "diff");
    }

    /// A first boot is not a drifted machine. It spends minutes
    /// installing declared apps, and for every one of them the machine
    /// genuinely does not match its declaration, which read as drift and
    /// offered a `kuma sync` that was already running.
    #[test]
    fn a_machine_mid_convergence_says_so_instead_of_claiming_drift() {
        let mut obs = workspace(
            loaded(),
            image(false),
            kuma_machine(false, vec!["6 flatpak(s) to install".into()], Some("sha256:aaa")),
        );
        obs.converging = vec!["flatpak"];
        let snap = classify(&obs);
        assert_eq!(snap.state, "converging");
        assert_eq!(snap.headline, "Flatpak apps are syncing now.");
        // No sync edge: it starts the unit that is already running.
        assert!(snap.actions.iter().all(|a| a.rel != "sync"));
        // Reading is still offered, because reading is always safe.
        assert!(snap.actions.iter().any(|a| a.rel == "diff"));
        assert_eq!(snap.actions[0].rel, "watch");

        // And when nothing is converging, the same machine is drifted
        // and gets its sync back.
        obs.converging = Vec::new();
        let snap = classify(&obs);
        assert_eq!(snap.state, "drifted");
        assert_eq!(snap.actions[0].rel, "sync");
    }

    #[test]
    fn converged_kuma_machine_is_in_sync() {
        let snap = classify(&workspace(
            loaded(),
            image(false),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "in-sync");
        assert!(snap.actions.iter().any(|a| a.rel == "update"));
    }

    /// `kuma update --yes` on one of these is a full local build that
    /// also takes the machine off the published image.
    #[test]
    fn a_machine_on_a_registry_image_is_offered_upgrade() {
        let mut obs =
            workspace(loaded(), image(false), kuma_machine(false, vec![], Some("sha256:aaa")));
        obs.fetches_releases = true;
        let snap = classify(&obs);
        assert_eq!(snap.state, "in-sync");
        assert!(snap.actions.iter().any(|a| a.cmd == "kuma upgrade"));
        assert!(!snap.actions.iter().any(|a| a.rel == "update"));
    }

    #[test]
    fn the_origin_file_says_whether_the_image_came_from_a_registry() {
        let from = |reference: &str| {
            origin_is_registry(&format!("[origin]\ncontainer-image-reference={reference}\n"))
        };
        assert!(from("ostree-unverified-image:docker://ghcr.io/o/kuma:niri"));
        assert!(from("ostree-unverified-registry:ghcr.io/o/kuma:niri"));
        assert!(from("ostree-image-signed:docker://ghcr.io/o/kuma:niri"));
        assert!(!from("ostree-unverified-image:containers-storage:localhost/kuma:latest"));
        assert!(!from("ostree-unverified-registry:localhost/kuma:latest"));
        assert!(!origin_is_registry("[origin]\nrefspec=fedora:x\n"));
    }

    #[test]
    fn newer_build_than_deployment_offers_switch() {
        let snap = classify(&workspace(
            loaded(),
            image(false),
            kuma_machine(false, vec![], Some("sha256:bbb")),
        ));
        assert_eq!(snap.state, "built-ahead");
        assert_eq!(snap.actions[0].rel, "switch");
    }

    #[test]
    fn missing_deployed_cache_skips_the_freshness_check() {
        let snap = classify(&workspace(loaded(), image(false), kuma_machine(false, vec![], None)));
        assert_eq!(snap.state, "in-sync");
    }

    #[test]
    fn baked_declaration_offers_seeded_init_not_build() {
        let snap = classify(&workspace(
            ConfigFact::Baked { rpm: 2, flatpak: 1, brew: 0 },
            image(false),
            kuma_machine(false, vec![], Some("sha256:aaa")),
        ));
        assert_eq!(snap.state, "in-sync");
        let init = snap.actions.iter().find(|a| a.rel == "init").unwrap();
        assert!(init.why.contains("this system was built from"));
        assert!(!snap.actions.iter().any(|a| a.rel == "build"));
    }

    #[test]
    fn foreign_bootc_machine_gets_the_adoption_edge() {
        let snap = classify(&workspace(loaded(), image(false), MachineFact::BootcForeign));
        assert_eq!(snap.state, "built");
        assert_eq!(snap.actions[0].rel, "switch");
    }

    #[test]
    fn json_shape_is_stable_for_agents() {
        let snap = classify(&workspace(loaded(), None, MachineFact::NotBootc));
        let json = json_of(&snap);
        assert_eq!(json["state"], "not-built");
        assert!(json["facts"]["machine"].is_string());
        assert_eq!(json["actions"][0]["cmd"], "kuma build");
        assert!(json["actions"][0]["why"].is_string());
    }

    /// The authority decision table. The nano incident is the case the
    /// whole gate exists for: a machine whose own declaration says one
    /// thing while the image baked another converged faithfully to the
    /// wrong authority. These pin which one wins, per shape of local
    /// declaration — named axis governs, absent key does not, empty
    /// list is an opinion, a broken file stops the machine rather than
    /// silently re-bending it to the baked list.
    #[test]
    fn the_machine_converges_to_its_declaration_wherever_it_lives() {
        let baked_cfg = "schema_version = 1\n[user]\nname = \"me\"\n";
        let dir = tempfile::tempdir().unwrap();
        let flatpak_list = dir.path().join("flatpaks");
        std::fs::write(&flatpak_list, "org.mozilla.firefox\n").unwrap();
        let brew_list = dir.path().join("brews");
        std::fs::write(&brew_list, "ripgrep\n").unwrap();

        // No local file at all: the baked list governs, the fetch lane's
        // old behavior, which is the right behavior for a machine that
        // never spoke.
        let g = governing_core(Axis::Flatpak, None, Path::new(""), &flatpak_list)
            .expect("resolves without a local declaration");
        assert_eq!(g.source, Source::Baked);
        assert_eq!(g.path, flatpak_list);
        assert_eq!(g.list, ["org.mozilla.firefox"]);

        // The local file names the axis: it governs, even against the
        // baked list, and the report names whose file won.
        let local = "schema_version = 1\n[packages]\nflatpak = [\"org.gnome.Loupe\"]\n";
        let g = governing_core(
            Axis::Flatpak,
            Some(local),
            Path::new("/var/home/me/.config/kuma/kuma.toml"),
            &flatpak_list,
        )
        .expect("a valid local declaration resolves");
        assert_eq!(g.source, Source::Local);
        assert_eq!(g.list, ["org.gnome.Loupe"]);
        assert_eq!(g.path, Path::new("/var/home/me/.config/kuma/kuma.toml"));

        // Empty is an opinion: the owner said none, and convergence
        // takes away what it installed. This is the case the old
        // scripts could not even express, because silence and zero
        // were the same empty file.
        let local = "schema_version = 1\n[packages]\nflatpak = []\n";
        let g = governing_core(Axis::Flatpak, Some(local), Path::new("/l"), &flatpak_list)
            .expect("an empty list is a valid opinion");
        assert_eq!(g.source, Source::Local);
        assert!(g.list.is_empty(), "an empty list governs as empty");

        // The axis this file does not name is not an opinion on it:
        // brew is baked's, even though this local file governs flatpak.
        let local = "schema_version = 1\n[packages]\nflatpak = []\n";
        let g = governing_core(Axis::Brew, Some(local), Path::new("/l"), &brew_list)
            .expect("an unnamed axis falls through");
        assert_eq!(g.source, Source::Baked);
        assert_eq!(g.path, brew_list);
        assert_eq!(g.list, ["ripgrep"], "the baked list is the last resort's answer");

        // A broken local declaration stops the machine loudly. Falling
        // back to the baked list here would converge away the owner's
        // formulae because of a typo — the incident again, one level
        // deeper.
        let local = "schema_version = 1\n[packages]\nflatpak = [\"no closing\n";
        let err = governing_core(Axis::Flatpak, Some(local), Path::new("/l"), &flatpak_list)
            .expect_err("a broken local declaration is a refusal");
        assert!(err.to_string().contains("does not parse"), "{err}");
        // Root's sync services put these errors in the journal.
        for local in [
            "schema_version = 1\n[user]\nname = \"me\"\npassword_hash = \"hunter2\n",
            "schema_version = 1\n[user]\nname = \"me\"\npassword_hash = \"hunter2!\"\n",
        ] {
            let err = governing_core(Axis::Flatpak, Some(local), Path::new("/l"), &flatpak_list)
                .expect_err("a broken local declaration is a refusal");
            assert!(!format!("{err:#}").contains("hunter2"), "{err:#}");
        }

        // A declaration with no primary account has no local file to
        // look for: the live wrapper only reads one when the baked
        // declaration names its primary account and passwd places it.
        // The record now carries the uid beside the home — the
        // declaration's ownership is checked against it.
        assert_eq!(
            primary_record(
                &Some("schema_version = 1\n".into()),
                None,
                "me:x:1000:1000:me:/var/home/me:/bin/bash"
            ),
            None,
            "no [user], no primary account"
        );
        assert_eq!(
            primary_record(
                &Some("schema_version = 1\n".into()),
                Some("me"),
                "me:x:1000:1000:me:/var/home/me:/bin/bash"
            ),
            Some((1000, std::path::PathBuf::from("/var/home/me"))),
            "no [user], but the installer recorded the account"
        );
        assert_eq!(
            primary_record(
                &Some(baked_cfg.into()),
                Some("someone"),
                "me:x:1000:1000::/var/home/me:/bin/bash\nsomeone:x:1001:1001::/var/home/someone:/bin/sh"
            ),
            Some((1000, std::path::PathBuf::from("/var/home/me"))),
            "the image's [user] outranks the installer's record"
        );
        assert_eq!(
            primary_record(
                &Some(baked_cfg.into()),
                None,
                "other:x:1000:1000::/var/home/other:/bin/sh"
            ),
            None,
            "an account the passwd entry lacks has no home"
        );
        assert_eq!(
            primary_record(
                &Some(baked_cfg.into()),
                Some("other"),
                "other:x:1000:1000::/var/home/other:/bin/sh"
            ),
            Some((1000, std::path::PathBuf::from("/var/home/other"))),
            "installed from an image whose [user] the installer replaced"
        );
        assert_eq!(
            primary_record(
                &Some(baked_cfg.into()),
                None,
                "root:x:0:0::/root:/bin/bash\nme:x:1000:1000::/var/home/me:/bin/bash"
            ),
            Some((1000, std::path::PathBuf::from("/var/home/me"))),
            "the primary account's home is the passwd entry's"
        );
    }
}
