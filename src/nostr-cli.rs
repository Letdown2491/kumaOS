//! `kuma-nostr` — the nostr layer's CLI.
//!
//! The human interface and the shell signer plugin's transport, in one
//! binary: every verb is one request line to the daemon's socket and one
//! answer rendered. The CLI reads no keys and holds no state — the vault
//! is the daemon's, and that separation is what lets the panel shell
//! this binary without widening the trust boundary.
//!
//! The verbs the layer has so far: `setup` (which asks rather than
//! guesses), `generate`, `import`, `export` (the backup that makes
//! `destroy` survivable on purpose), `unlock`, `lock`, `status`,
//! `destroy`. Pairing, prompts and the bunker ride the same socket.

use anyhow::{Context, Result};
use clap::Parser;

#[derive(Parser)]
#[command(name = "kuma-nostr", about = "Manage kumaOS's nostr signer", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// The daemon's socket [default: $XDG_RUNTIME_DIR/kuma-nostr.sock]
    #[arg(long, global = true)]
    socket: Option<std::path::PathBuf>,
    /// Report as JSON
    #[arg(long, global = true)]
    json: bool,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Set up a key: asks whether to make a new one or import yours
    ///
    /// This needs a terminal. In a script, use `generate` or `import`.
    Setup,
    /// Make a new key and store it
    Generate,
    /// Import a key you already have
    ///
    /// Takes an nsec, a hex key, a NIP-06 mnemonic or an ncryptsec. It
    /// asks for the key, or reads it from a pipe, so it never shows up
    /// in `ps` or your shell history. An ncryptsec also needs its
    /// passphrase, which is the second line on a pipe.
    Import,
    /// Unlock the signer with the key in your keyring
    Unlock,
    /// Lock the signer, and keep the stored key
    Lock,
    /// Restart the inactivity timer, without unlocking
    Touch,
    /// Pair an app using its nostrconnect:// URI
    ///
    /// Running this approves the pairing. Quote the URI, because it
    /// contains `&`.
    Connect {
        /// The whole nostrconnect:// URI, in quotes
        #[arg(required = true, allow_hyphen_values = true, num_args = 1..)]
        uri: Vec<String>,
    },
    /// Show whether there is a key and whether it is unlocked
    Status,
    /// Make a one-time bunker:// URI to pair an app with
    Bunker {
        /// Show a QR code as well
        #[arg(long)]
        qr: bool,
        /// What to call the app that pairs with it
        #[arg(long = "for")]
        for_app: Option<String>,
    },
    /// Delete the key and unpair every app (a preview without --yes)
    ///
    /// The key cannot be recovered, so run `export` first to keep a
    /// copy.
    Destroy {
        /// Delete it
        #[arg(long)]
        yes: bool,
    },
    /// Save the key to a file, encrypted with a passphrase
    ///
    /// `kuma-nostr import < FILE` reads it back. An existing file is
    /// never overwritten.
    Export {
        /// The file to write. With `--json` the encrypted key is
        /// printed and no file is written
        #[arg(long, required_unless_present = "json")]
        output: Option<std::path::PathBuf>,
    },
    /// List the requests waiting for your answer, newest last
    Prompts,
    /// Show the last 500 log entries, oldest first
    Log,
    /// Approve a request
    Approve {
        /// The request's ID, from `prompts`
        id: String,
        /// Also approve the same kind of request for this many hours (at
        /// most 1)
        #[arg(long)]
        remember: Option<u64>,
    },
    /// Refuse a request
    Deny {
        /// The request's ID, from `prompts`
        id: String,
    },
    /// List the paired apps, with their levels and public keys
    Apps,
    /// Block an app until you run `unrevoke`
    Revoke {
        /// The app's public key, from `apps`
        app: String,
    },
    /// Let a revoked app pair again
    ///
    /// The app still needs to pair again, with a new URI from `kuma-nostr
    /// bunker` or its own nostrconnect:// URI.
    Unrevoke {
        /// The app's public key, from `apps`
        app: String,
    },
    /// Forget an app, so that a new URI can pair it again
    ///
    /// To keep an app out, use `revoke`.
    Delete {
        /// The app's public key, from `apps`
        app: String,
    },
    /// Set how much an app can do without asking you
    Level {
        /// The app's public key, from `apps`
        app: String,
        /// `ask` asks you, `basic` signs everyday posts without asking,
        /// and `trust` signs everything
        #[arg(default_value = "ask", value_parser = ["ask", "basic", "trust"])]
        level: String,
    },
    /// Rename a paired app
    Label {
        /// The app's public key, from `apps`
        app: String,
        /// The new name
        name: String,
    },
    /// Cancel every unused pairing URI and make a new one
    ///
    /// Apps that are already paired are not affected.
    Rotate,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.socket.map(Ok).unwrap_or_else(kuma::nostr::socket::default_socket_path)?;

    let bunker_verb = matches!(cli.command, Command::Bunker { .. });
    let bunker_qr = matches!(cli.command, Command::Bunker { qr: true, .. });
    let export_path = match &cli.command {
        Command::Export { output } => output.as_deref(),
        _ => None,
    };

    // The identity verbs share one pre-check, because the worst order is
    // ask-then-refuse: the person pastes their secret key and only then
    // hears that the daemon refuses it. Status first; the refusal, if
    // there is one, costs nothing and names the verb that moves past it.
    let mut client = kuma::nostr::client::connect(Some(&path))?;
    let creates_identity =
        matches!(cli.command, Command::Setup | Command::Generate | Command::Import);
    if creates_identity {
        let status = client.status()?;
        if status["vault"]["exists"].as_bool() == Some(true) {
            anyhow::bail!(
                "there's already a key. Back it up first with kuma-nostr export --output \
                 FILE, then delete it with kuma-nostr destroy --yes and try again"
            );
        }
    }

    // The export reads the key, so its worst order is ask-then-refuse
    // too: a passphrase typed twice and only then a locked gate. Status
    // first, by the same logic as the identity verbs above.
    if matches!(cli.command, Command::Export { .. }) {
        let status = client.status()?;
        let vault = &status["vault"];
        if vault["exists"].as_bool() != Some(true) {
            anyhow::bail!("there's no key to export. Make or import one with kuma-nostr setup");
        }
        if vault["unlocked"].as_bool() != Some(true) {
            anyhow::bail!("the signer is locked; unlock it first with kuma-nostr unlock");
        }
    }

    let request = match &cli.command {
        Command::Setup => {
            // The umbrella stops being the decision. On a terminal it
            // asks; in a pipe there is nobody to ask, and guessing
            // "generate" would mint identities nobody chose — so it
            // refuses and names the two verbs that do the work.
            match ask_road()? {
                Road::Generate => r#"{"cmd":"setup","mode":{"how":"generate"}}"#.to_string(),
                Road::Import => import_request()?,
            }
        }
        Command::Generate => r#"{"cmd":"setup","mode":{"how":"generate"}}"#.to_string(),
        Command::Import => import_request()?,
        Command::Unlock => r#"{"cmd":"unlock"}"#.to_string(),
        Command::Lock => r#"{"cmd":"lock"}"#.to_string(),
        Command::Touch => r#"{"cmd":"touch"}"#.to_string(),
        Command::Connect { uri } => {
            // A pasted URI is one argument in shells that keep their
            // spaces and several in shells that do not — rejoin
            // without guessing which.
            let uri = uri.join(" ");
            serde_json::json!({ "cmd": "connect", "uri": uri }).to_string()
        }
        Command::Status => r#"{"cmd":"status"}"#.to_string(),
        Command::Bunker { for_app, .. } => {
            let label = for_app
                .as_deref()
                .map(|name| format!(r#","label":{}"#, json_string(name)))
                .unwrap_or_default();
            format!(r#"{{"cmd":"mint"{label}}}"#)
        }
        Command::Destroy { yes } => format!(r#"{{"cmd":"destroy","confirm":{yes}}}"#),
        Command::Export { .. } => {
            let passphrase = read_new_passphrase()?;
            format!(r#"{{"cmd":"export","passphrase":{}}}"#, json_string(&passphrase))
        }
        Command::Prompts => r#"{"cmd":"prompts"}"#.to_string(),
        Command::Log => r#"{"cmd":"log"}"#.to_string(),
        Command::Approve { id, remember } => {
            format!(
                r#"{{"cmd":"approve","id":{},"remember_hours":{}}}"#,
                json_string(id),
                remember.map_or("null".into(), |h| h.to_string())
            )
        }
        Command::Deny { id } => format!(r#"{{"cmd":"deny","id":{}}}"#, json_string(id)),
        Command::Apps => r#"{"cmd":"apps"}"#.to_string(),
        Command::Revoke { app } => format!(r#"{{"cmd":"revoke","app":{}}}"#, json_string(app)),
        Command::Unrevoke { app } => {
            format!(r#"{{"cmd":"unrevoke","app":{}}}"#, json_string(app))
        }
        Command::Delete { app } => format!(r#"{{"cmd":"delete","app":{}}}"#, json_string(app)),
        Command::Level { app, level } => format!(
            r#"{{"cmd":"level","app":{},"level":{}}}"#,
            json_string(app),
            json_string(level)
        ),
        Command::Label { app, name } => {
            format!(r#"{{"cmd":"label","app":{},"name":{}}}"#, json_string(app), json_string(name))
        }
        Command::Rotate => r#"{"cmd":"rotate"}"#.to_string(),
    };

    let value = client.ask(&request)?;

    if cli.json {
        println!("{value}");
        // Printed either way, but a refusal is not a success.
        return refusal(&value).map_or(Ok(()), |why| Err(anyhow::anyhow!(why)));
    }

    if bunker_verb {
        return bunker_verb_render(&value, bunker_qr);
    }

    if let Some(path) = export_path.filter(|_| !cli.json) {
        return export_write(&value, path);
    }

    render(&value)
}

/// The one place the CLI formats a secret into a request line. Values
/// are JSON strings through and through — never pasted, never echoed.
fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("a string serializes")
}

/// The secret's one road in: stdin. A terminal prompts with echo off
/// (rpassword); a pipe is read as one line, so the setup a script runs
/// is the same setup a person runs. The trimmed value is what the
/// parsers accept — a trailing newline is an editor's, not the key's.
fn read_secret() -> Result<String> {
    use std::io::IsTerminal;
    let secret = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("paste the nsec, hex key, or mnemonic: ")?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line
    };
    let trimmed = secret.trim().to_string();
    if trimmed.is_empty() {
        anyhow::bail!("no key arrived on standard input");
    }
    Ok(trimmed)
}

/// The ncryptsec's other half. A terminal prompts with echo off, and a
/// pipe is read as one line. An exported file holds only the key, so
/// `import < FILE` ends before the passphrase: that asks on the
/// controlling terminal, which `prompt_password` opens itself.
fn read_passphrase() -> Result<String> {
    use std::io::IsTerminal;
    const PROMPT: &str = "the passphrase the ncryptsec was wrapped with: ";
    let mut line = String::new();
    let passphrase = if std::io::stdin().is_terminal() {
        rpassword::prompt_password(PROMPT)?
    } else if std::io::stdin().read_line(&mut line)? > 0 {
        line
    } else {
        rpassword::prompt_password(PROMPT).context(
            "an ncryptsec needs its passphrase: run this in a terminal, or send the passphrase \
             as the second line",
        )?
    };
    let trimmed = passphrase.trim().to_string();
    if trimmed.is_empty() {
        anyhow::bail!("an ncryptsec key needs the passphrase it was encrypted with");
    }
    Ok(trimmed)
}

/// The export's passphrase is chosen, not pasted: a terminal asks twice
/// and refuses a mismatch; a pipe reads one line and trusts the
/// script's own care. The daemon refuses weak ones either way — the
/// file is a nostr identity in transit, and the bar is the vault
/// mode's own.
fn read_new_passphrase() -> Result<String> {
    use std::io::IsTerminal;
    let first = if std::io::stdin().is_terminal() {
        let a = rpassword::prompt_password(
            "a passphrase for the exported file (16+ characters, letters and digits): ",
        )?;
        let b = rpassword::prompt_password("again: ")?;
        if a.trim() != b.trim() {
            anyhow::bail!("the two passphrases don't match");
        }
        a
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line
    };
    let trimmed = first.trim().to_string();
    if trimmed.is_empty() {
        anyhow::bail!("no passphrase arrived on standard input");
    }
    Ok(trimmed)
}

/// The two roads `setup` offers a person at a terminal. Enter alone is
/// the default road — most setups have no key to bring.
fn ask_road() -> Result<Road> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        anyhow::bail!(
            "say which: kuma-nostr generate makes a new key, and \
             kuma-nostr import brings in one you already have"
        );
    }
    print!("generate a new identity, or import one you already hold? [G/i] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    match line.trim().to_ascii_lowercase().as_str() {
        "" | "g" | "generate" => Ok(Road::Generate),
        "i" | "import" => Ok(Road::Import),
        other => anyhow::bail!("{other:?} isn't one of the choices"),
    }
}

enum Road {
    Generate,
    Import,
}

/// The import request line, shared by `import` and the `setup` umbrella.
/// The secret's one road is stdin; an `ncryptsec` takes a second.
fn import_request() -> Result<String> {
    let secret = read_secret()?;
    let passphrase = secret.starts_with("ncryptsec1").then(read_passphrase).transpose()?;
    Ok(import_line(&secret, passphrase.as_deref()))
}

/// The passphrase goes inside `mode`. Beside it, the daemon's parser
/// skips it, so no ncryptsec could be imported before 45.9.0.
fn import_line(secret: &str, passphrase: Option<&str>) -> String {
    let mut mode = serde_json::json!({"how": "import", "secret": secret});
    if let Some(passphrase) = passphrase {
        mode["passphrase"] = passphrase.into();
    }
    serde_json::json!({"cmd": "setup", "mode": mode}).to_string()
}

/// Text that may have come from an app, without the control codes that
/// could change what else the terminal shows.
fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// Why the daemon refused, if it did.
fn refusal(value: &serde_json::Value) -> Option<String> {
    (value["ok"].as_bool() != Some(true)).then(|| {
        value["error"].as_str().unwrap_or("the signer refused without saying why").to_string()
    })
}

/// One app, in two lines. The second is the public key, which is what
/// `revoke`, `level`, `label` and `delete` need. The name is the app's
/// own choice, so control characters are taken out: a line break in it
/// could pass for another app's key.
fn app_lines(app: &serde_json::Value) -> String {
    let pubkey = app["pubkey"].as_str().unwrap_or("?");
    let name = app["name"]
        .as_str()
        .map(str::to_string)
        .or_else(|| app["url"].as_str().and_then(kuma::nostr::bunker::name_from_url))
        .unwrap_or_else(|| "unnamed app".into());
    let name = printable(&name);
    let state = if !app["revoked_at"].is_null() {
        "revoked"
    } else if app["needs_uri"].as_bool() == Some(true) {
        "needs a new pairing URI"
    } else {
        app["level"].as_str().unwrap_or("?")
    };
    format!("{name}  {state}\n    {pubkey}")
}

fn render(value: &serde_json::Value) -> Result<()> {
    if let Some(error) = refusal(value) {
        anyhow::bail!("{error}");
    }
    match value.get("verb").and_then(serde_json::Value::as_str) {
        Some("ping") => println!("The signer is running and answering."),
        Some("status") => {
            let vault = &value["vault"];
            let exists = vault["exists"].as_bool().unwrap_or(false);
            let unlocked = vault["unlocked"].as_bool().unwrap_or(false);
            let pubkey = vault["pubkey"].as_str();
            match (exists, unlocked, pubkey) {
                (false, _, _) => {
                    println!("There's no key yet. kuma-nostr setup makes or imports one.")
                }
                (true, false, Some(npub)) => println!("The signer is locked. Its key is {npub}."),
                (true, false, None) => println!("The signer is locked."),
                (true, true, Some(npub)) => println!("The signer is unlocked, signing as {npub}."),
                (true, true, None) => println!("The signer is unlocked."),
            }
            if let Some(fault) = value["pairings_unreadable"].as_str() {
                println!("{fault}, so no app is paired or can pair (docs/nostr.md explains this).");
            }
            if let Some(switch) = vault["inactivity"].as_object() {
                println!(
                    "It locks itself after {1} seconds without use; {0} seconds are left.",
                    switch["remaining_secs"].as_u64().unwrap_or(0),
                    switch["window_secs"].as_u64().unwrap_or(0)
                );
            }
        }
        Some("setup") => println!(
            "Your key is stored, and the signer is unlocked, signing as {}.",
            value["pubkey"].as_str().unwrap_or("(an unreadable npub)")
        ),
        Some("unlock") => {
            println!(
                "The signer is unlocked, signing as {}.",
                value["pubkey"].as_str().unwrap_or("(an unreadable npub)")
            )
        }
        Some("lock") => println!("The signer is locked. Your key is still stored."),
        Some("touch") => println!("The inactivity timer started again."),
        Some("connect") => println!(
            "Sent the pairing request{}. The app is paired once it answers.",
            value["name"].as_str().map(|n| format!(" to {n}")).unwrap_or_default()
        ),
        Some("destroy_dry_run") => println!(
            "kuma-nostr destroy --yes would {}.\n\nNothing was deleted.",
            value["would"].as_str().unwrap_or("delete the key")
        ),
        Some("destroy") => println!("The key is deleted, and every app is unpaired."),
        Some("prompts") => {
            let prompts = value["prompts"].as_array().cloned().unwrap_or_default();
            if prompts.is_empty() {
                println!("Nothing is waiting for your answer.");
            }
            for prompt in prompts {
                println!(
                    "{}  {}  {}  {}",
                    prompt["id"].as_str().unwrap_or("?"),
                    prompt["app"].as_str().unwrap_or("?"),
                    prompt["method"].as_str().unwrap_or("?"),
                    printable(prompt["summary"].as_str().unwrap_or(""))
                );
                if let Some(detail) = prompt["detail"].as_str() {
                    println!("    {}", printable(detail));
                }
            }
        }
        Some("log") => {
            let log = value["log"].as_array().cloned().unwrap_or_default();
            if log.is_empty() {
                println!("The log is empty.");
            }
            for entry in log {
                println!(
                    "{}  {}  {}  {}",
                    kuma::rfc3339(entry["at"].as_u64().unwrap_or(0)),
                    // Char-boundary truncation: `get(..16)` on a
                    // multi-byte value never failed, but the fallback
                    // traded the whole field for a bare "?" — take
                    // chars instead, ellipsis only when something was
                    // cut.
                    {
                        let app = entry["app"].as_str().unwrap_or("?");
                        let short: String = app.chars().take(16).collect();
                        if app.chars().count() > 16 {
                            format!("{short}…")
                        } else {
                            short
                        }
                    },
                    entry["summary"].as_str().unwrap_or("?"),
                    entry["verdict"].as_str().unwrap_or("?")
                );
            }
        }
        Some("approve") => println!("Approved."),
        Some("deny") => println!("Refused."),
        Some("apps") => {
            let apps = value["apps"].as_array().cloned().unwrap_or_default();
            if apps.is_empty() {
                println!("No apps are paired.");
            }
            for app in apps {
                println!("{}", app_lines(&app));
            }
        }
        Some("revoke") => {
            if value["removed"].as_bool() == Some(true) {
                println!("Revoked. The app is blocked until you run kuma-nostr unrevoke.");
            } else {
                println!("There's no paired app with that public key.");
            }
        }
        Some("unrevoke") => {
            if value["cleared"].as_bool() == Some(true) {
                println!("The app is no longer blocked. Pair it again with a new URI from kuma-nostr bunker.");
            } else {
                println!("There's no revoked app with that public key.");
            }
        }
        Some("delete") => {
            if value["removed"].as_bool() == Some(true) {
                println!("Forgotten. A new pairing URI can pair the app again.");
            } else {
                println!("There's no paired app with that public key.");
            }
        }
        Some("level") => println!("The app's level is set."),
        Some("label") => {
            if value["named"].as_bool() == Some(true) {
                println!("Renamed.");
            } else {
                println!("There's no paired app with that public key.");
            }
        }
        Some("rotate") => println!(
            "Every unused pairing URI is cancelled. The new one is:\n{}",
            value["uri"].as_str().unwrap_or("(the URI didn't come back)")
        ),
        _ => println!("{value}"),
    }
    Ok(())
}

/// The export's landing: the daemon's `ncryptsec1` string, written 0600
/// at creation and again after — the ssh key's lesson, that a mode
/// promised at write is a mode you check at the use site — and never
/// over an existing file. The person deletes the old backup on purpose
/// or picks a new name; a silent overwrite is how a good backup
/// becomes a missing one. The confirmation names the file and the road
/// back in.
fn export_write(value: &serde_json::Value, path: &std::path::Path) -> Result<()> {
    if value.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        anyhow::bail!(
            "the signer refused: {}",
            value["error"].as_str().unwrap_or("it gave no reason")
        );
    }
    let ncryptsec = value["ncryptsec"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("the signer answered without the encrypted key"))?;
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file =
            std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
        file.write_all(ncryptsec.as_bytes())?;
        file.write_all(b"\n")?;
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    println!("Saved your encrypted key to {}. kuma-nostr import brings it back.", path.display());
    Ok(())
}

/// The `bunker` verb: the pairing URI a phone's nostr app scans. The
/// URI is the copyable answer; the QR is the scannable one — both carry
/// the bunker pubkey and the relay set, because a QR that only renders
/// when the URI is not also printed is a URI nobody can paste into a
/// support question. The `--json` document is main()'s, before this
/// render is reached.
fn bunker_verb_render(value: &serde_json::Value, qr: bool) -> Result<()> {
    if value.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        anyhow::bail!(
            "the signer refused: {}",
            value["error"].as_str().unwrap_or("it gave no reason")
        );
    }
    // The mint verb refused, or the URI is the answer.
    let uri = value["uri"].as_str().ok_or_else(|| {
        anyhow::anyhow!("the signer has no pairing URI yet; kuma-nostr setup makes one")
    })?;

    if qr {
        // One quiet-zone module on each side is the minimum a scanner
        // wants; the debug render is the matrix alone, so the padding
        // is printed here.
        let code = qrencode::QrCode::new(uri.as_bytes())?;
        println!();
        println!("{}", " ".repeat(code.width() + 8));
        for line in code.to_debug_str('#', ' ').lines() {
            println!("    {line}    ");
        }
        println!("{}", " ".repeat(code.width() + 8));
    }
    println!("{uri}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same check main.rs makes of `kuma`'s commands, for these.
    #[test]
    fn every_documented_nostr_command_parses() {
        let page = include_str!("../docs/nostr.md");
        let mut checked = 0;
        for cmd in page.lines().filter_map(|line| line.trim().strip_prefix("$ kuma-nostr")) {
            let args = cmd.split_whitespace().take_while(|w| !["|", ">", "<"].contains(w));
            if let Err(e) = Cli::try_parse_from(std::iter::once("kuma-nostr").chain(args)) {
                panic!("docs/nostr.md has `kuma-nostr{cmd}`, which is refused:\n{e}");
            }
            checked += 1;
        }
        assert!(checked > 10, "expected more commands in docs/nostr.md, found {checked}");
    }

    /// Read by the daemon's own parser, because it skips a field it
    /// doesn't expect: a passphrase in the wrong place just vanished.
    #[test]
    fn the_daemon_gets_the_passphrase_an_import_sends() {
        use kuma::nostr::protocol::{decode, Request, SetupMode};
        let read = |line: &str| match decode(line).unwrap() {
            Request::Setup { mode: SetupMode::Import { secret, passphrase } } => {
                (secret, passphrase)
            }
            other => panic!("not an import: {other:?}"),
        };
        assert_eq!(
            read(&import_line("ncryptsec1abc", Some("it's \"16\" characters"))),
            ("ncryptsec1abc".to_string(), Some("it's \"16\" characters".to_string()))
        );
        assert_eq!(read(&import_line("nsec1abc", None)), ("nsec1abc".to_string(), None));
    }

    #[test]
    fn an_app_is_listed_with_the_key_its_verbs_need() {
        let mut app = serde_json::json!({
            "pubkey": "ab".repeat(32), "name": "Notes", "level": "trust", "revoked_at": null,
        });
        assert_eq!(app_lines(&app), format!("Notes  trust\n    {}", "ab".repeat(32)));
        app["needs_uri"] = true.into();
        assert!(app_lines(&app).starts_with("Notes  needs a new pairing URI\n"));
        app["revoked_at"] = 1.into();
        assert!(app_lines(&app).starts_with("Notes  revoked\n"));
    }

    #[test]
    fn a_name_cannot_pass_for_another_line() {
        let app =
            serde_json::json!({ "pubkey": "ab", "name": "a\n    cd\u{1b}[2K", "level": "ask" });
        assert_eq!(app_lines(&app).lines().count(), 2);
        assert!(!app_lines(&app).contains('\u{1b}'));
    }

    #[test]
    fn a_refusal_is_an_error_with_json_too() {
        assert_eq!(refusal(&serde_json::json!({ "ok": true })), None);
        let refused = serde_json::json!({ "ok": false, "error": "locked" });
        assert_eq!(refusal(&refused).as_deref(), Some("locked"));
    }

    #[test]
    fn the_help_is_short_and_plain() {
        use clap::CommandFactory;
        let mut cli = Cli::command();
        // The shared options reach the commands only once it is built.
        cli.build();
        for sub in cli.get_subcommands_mut().filter(|sub| sub.get_name() != "help") {
            let about = sub.get_about().map(ToString::to_string).unwrap_or_default();
            assert!((1..=72).contains(&about.chars().count()), "{}: {about}", sub.get_name());
            let long = sub.render_long_help().to_string();
            assert!(!long.contains('\u{2014}'), "{} has an em-dash", sub.get_name());
        }
    }
}
