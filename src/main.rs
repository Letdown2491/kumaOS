mod accounts;
mod backup;
mod bootentries;
mod capture;
mod compose;
mod config;
mod containerfile;
mod deployment;
mod dev;
mod edit;
mod hibernate;
mod host;
mod inspect;
mod install;
mod inventory;
mod keymap;
mod leftovers;
mod liveiso;
mod lock;
mod overrides;
mod partition;
mod response;
mod sandbox;
mod say;
mod seam;
mod snapshot;
mod state;
mod timezone;
mod updates;
mod waiting;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use config::Config;
use host::{host_output, host_output_any, note, run_host};
use serde_json::Value;
use state::{action_json, reboot_action, shell_quote, Action};
use std::path::{Path, PathBuf};

pub(crate) const DEFAULT_TAG: &str = "localhost/kuma:latest";

/// What `kuma install` writes when nobody names an image.
///
/// A required `--image` made the whole verb unusable from the place it
/// exists for: somebody on live media has no way to know a registry path,
/// and `kuma install` on its own answered with a clap error. Defaulting
/// costs the honesty of naming an image that may not be published yet,
/// which the dry run states rather than hides, and which fails at the
/// pull rather than silently.
///
/// Bound to what publish.yml actually pushes by a test, because the two
/// are written in different languages and nothing else compares them: get
/// the owner, the package name or the tag scheme out of step and the
/// installer's default points at nothing, which is only discovered by
/// somebody trying to install.
pub(crate) const PUBLISHED_IMAGE: &str = "ghcr.io/letdown2491/kuma:niri";

/// The same image without its tag, which is the name the signature
/// machinery works in: cosign records the signed identity as the bare
/// repository, the policy stanza is keyed by it, and the registries.d
/// entry that says where signatures live is keyed by it again.
///
/// Derived once rather than at each site. Three copies of one
/// `rsplit_once` is three chances for the policy to require a signature
/// for a name the grader does not look under, which is the shape of a bug
/// this feature has already produced once.
pub(crate) fn published_repo() -> &'static str {
    PUBLISHED_IMAGE.rsplit_once(':').map_or(PUBLISHED_IMAGE, |(repo, _)| repo)
}

/// What `--version` prints. The number alone cannot answer "is this
/// binary the one that has my last change in it", which is the question
/// that has actually cost time here. See build.rs for where the stamp
/// comes from and why a dirty tree is called out.
pub(crate) const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("KUMA_BUILD_SHA"),
    " ",
    env!("KUMA_BUILD_DATE"),
    ")"
);

/// The version number alone, no stamp: what the OCI version label
/// carries, what os-release's VERSION opens with, and what a delta's
/// `io.kuma.delta` records. No spaces, so an inspect template can slot
/// it between other fields and a splitn keeps it whole.
pub(crate) const KUMA_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(name = "kuma", version = VERSION, about = "Your system is one file.")]
struct Cli {
    /// Which kuma.toml to use [default: ~/.config/kuma/kuma.toml, else
    /// ./kuma.toml; when both exist, the one in your home wins and kuma
    /// says so]
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Report as JSON, for scripts and agents. Put it before the command,
    /// or after one that lists it. Commands that make a file or a stream
    /// have no report
    #[arg(long)]
    json: bool,

    /// With no command, kuma reports where this machine is in its
    /// lifecycle and what the sensible next commands are.
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
// Parsed once per process and then taken apart; the size difference
// between this variant and the rest is memory that is allocated either
// way, and boxing a field to satisfy the lint would put a `Box` between
// a person and the flag they named for no gain at runtime.
#[allow(clippy::large_enum_variant)]
enum Cmd {
    /// Write a kuma.toml to start from
    ///
    /// On a kumaOS computer this is a copy of the kuma.toml its system
    /// was built from. It goes in the current directory, or wherever
    /// `--config` says.
    Init {
        /// Overwrite an existing kuma.toml
        #[arg(long)]
        force: bool,
        /// Use the generic starter, even on a kumaOS computer
        #[arg(long)]
        starter: bool,
    },
    /// Print the Containerfile kuma makes from kuma.toml
    Generate,
    /// Build your system from kuma.toml, on this computer
    Build {
        /// Name to give the built system
        #[arg(long, default_value = DEFAULT_TAG)]
        tag: String,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Start the system you built on the next restart (a preview without --yes)
    Switch {
        /// Name of the built system to switch to
        #[arg(long, default_value = DEFAULT_TAG)]
        tag: String,
        /// Do it. Asks for sudo, and starts on the next restart
        #[arg(long)]
        yes: bool,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Try the system you built in a virtual machine
    Vm {
        /// Name of the built system to try
        #[arg(long, default_value = DEFAULT_TAG)]
        tag: String,
        /// Directory for the generated disk image
        #[arg(long, default_value = "vm")]
        output: PathBuf,
        /// Build the disk image but don't launch QEMU
        #[arg(long)]
        no_run: bool,
        /// Rebuild the disk image even if one already exists
        #[arg(long)]
        rebuild: bool,
        /// Put a newer build on the virtual machine that's already running,
        /// and restart it. Apps, Homebrew tools and home folders are kept
        #[arg(long, conflicts_with_all = ["no_run", "rebuild"])]
        apply: bool,
    },
    /// Install kumaOS onto a disk, erasing everything on it
    Install {
        /// Disk to install onto. Everything on it is erased. Leave it out
        /// and kuma lists the disks it found and asks.
        #[arg(long)]
        disk: Option<PathBuf>,
        /// System image to install, and to get updates from afterwards.
        /// Defaults to the one this installer was made from when it can be
        /// downloaded, and to kumaOS's published one otherwise.
        #[arg(long)]
        image: Option<String>,
        /// Where the installed computer gets updates from, if not from the
        /// image being installed. Use it to install your own build but get
        /// published releases afterwards.
        #[arg(long)]
        update_from: Option<String>,
        /// Account to create the first time the installed computer starts
        #[arg(long)]
        user: Option<String>,
        /// Groups for that account
        #[arg(long, default_value = "wheel")]
        groups: String,
        /// Login shell for that account, such as fish. It has to be a shell
        /// the system includes; without it, the account gets the default.
        #[arg(long)]
        shell: Option<String>,
        /// Name for the installed computer on the network
        #[arg(long)]
        hostname: Option<String>,
        /// Encrypt the disk. Left off, kuma asks in a terminal, and doesn't
        /// encrypt when nobody is there to ask. The passphrase is read from
        /// standard input, before the account password, never from a flag.
        #[arg(long)]
        encrypt: bool,
        /// Make a swap file of this size, such as 16G, so the computer can
        /// hibernate. Left off, kuma asks in a terminal, and makes none
        /// when nobody is there to ask. `--swap none` says no without asking.
        #[arg(long, value_name = "SIZE")]
        swap: Option<String>,
        /// Size of the EFI system partition the firmware reads, such as 1G.
        /// 600M when left off, and at least 256M.
        #[arg(long, value_name = "SIZE")]
        esp: Option<String>,
        /// Size of /boot, which holds a kernel for each system kept, such
        /// as 4G. 2G when left off, and at least 1G.
        #[arg(long, value_name = "SIZE")]
        boot: Option<String>,
        /// Keyboard layout, such as us or de, for the disk passphrase, the
        /// login screen and the desktop. Left off, kuma asks in a terminal,
        /// and uses the system's own when nobody is there to ask.
        #[arg(long, value_name = "LAYOUT")]
        keymap: Option<String>,
        /// Time zone, such as Europe/Berlin. Left off, kuma asks in a
        /// terminal, and uses the system's own when nobody is there to ask.
        #[arg(long, value_name = "ZONE")]
        timezone: Option<String>,
        /// Language, as a locale such as de_DE or pt_BR. Left off, kuma
        /// asks in a terminal, and uses English (US) when nobody is there
        /// to ask. The first update after the install builds it in.
        #[arg(long, value_name = "LOCALE")]
        language: Option<String>,
        /// Languages to type besides the keyboard's own: none, or any of
        /// chinese, japanese and korean, separated by spaces or commas.
        /// Left off, kuma asks in a terminal, and keeps the image's when
        /// nobody is there.
        #[arg(long, value_name = "LIST")]
        input_methods: Option<String>,
        /// Web browser: zen, firefox or chromium. Left off, kuma asks in a
        /// terminal, and keeps the image's when nobody is there to ask.
        #[arg(long, value_name = "NAME")]
        browser: Option<String>,
        /// Bring your home folder back from an offsite backup the first time
        /// the computer starts. Takes a file that sets RESTIC_REPOSITORY
        /// and the repository's keys, because the new computer has no
        /// kuma.toml of its own yet to say where the backup is.
        #[arg(long, value_name = "FILE")]
        restore: Option<PathBuf>,
        /// Which computer's backup to restore, by name, when more than one
        /// backs up to that repository. Left off, kuma asks in a terminal;
        /// otherwise it uses the only one there, or the one with the new
        /// computer's name, or stops and says so.
        #[arg(long, value_name = "NAME", requires = "restore")]
        restore_host: Option<String>,
        /// Install without a terminal to ask on. Without this, a script or
        /// `--json` only gets the plan. In a terminal kuma asks its
        /// questions with or without this, and erases nothing until you
        /// type `erase`.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Make installer media (an ISO) from the system you built
    ///
    /// The ISO starts a desktop you can try, and `kuma install` there
    /// installs the system, even with no network. A computer installed
    /// from your own build updates from its own kuma.toml.
    Iso {
        /// Name of the built system to make the installer from
        #[arg(long, default_value = DEFAULT_TAG)]
        tag: String,
        /// Directory for the generated ISO
        #[arg(long, default_value = "iso")]
        output: PathBuf,
        /// Accepted and ignored: live media is the only kind since
        /// 45.10.0, which removed the Anaconda installer.
        #[arg(long, hide = true)]
        live: bool,
    },
    /// Build your system again with Fedora's newest packages
    ///
    /// Without `--yes` this still builds and shows what changed, but
    /// keeps running the system you have. To move to a newer kumaOS
    /// release, use `kuma upgrade`.
    Update {
        /// Name to give the built system
        #[arg(long, default_value = DEFAULT_TAG)]
        tag: String,
        /// Check whether there are newer packages, and change nothing.
        /// Nothing is downloaded or built.
        // --tag too: a check builds nothing, so there is no image for a
        // tag to name, and silently ignoring one is how a flag comes to
        // mean nothing.
        #[arg(long, conflicts_with_all = ["yes", "tag"])]
        check: bool,
        /// Switch to the new build. Asks for sudo, and starts on the next
        /// restart
        #[arg(long)]
        yes: bool,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Move to the newest kumaOS release (a preview without --yes)
    ///
    /// A computer running the published system downloads the new one. A
    /// computer running its own build builds its kuma.toml on the new
    /// release instead. To build again with Fedora's newest packages, use
    /// `kuma update`.
    Upgrade {
        /// Check whether there's a newer release, and change nothing.
        /// Nothing is downloaded or built.
        #[arg(long, conflicts_with_all = ["yes"])]
        check: bool,
        /// Do it. Asks for sudo, and starts on the next restart
        #[arg(long)]
        yes: bool,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Go back to the previous system (a preview without --yes)
    Rollback {
        /// Do it. Asks for sudo, and starts on the next restart
        #[arg(long)]
        yes: bool,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Install and update kuma.toml's Flatpak apps and Homebrew tools now
    ///
    /// This also runs at startup and once a day. It removes apps it
    /// installed that kuma.toml no longer lists; `kuma capture` keeps them.
    Sync {
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
        /// Print the Homebrew tools kuma installs, one per line, and change
        /// nothing
        #[arg(long, conflicts_with = "print_flatpaks")]
        print_brews: bool,
        /// Print the Flatpak apps kuma installs, one per line, and change
        /// nothing. An app from a store besides Flathub is `remote:app.id`.
        #[arg(long, conflicts_with = "print_brews")]
        print_flatpaks: bool,
    },
    /// Delete what builds leave behind
    ///
    /// Removes unused images, abandoned build containers, old system
    /// bases and the image left from making installer media. It removes
    /// every unused (untagged) image podman has, including ones kuma
    /// didn't build, and on kumaOS also root's. It doesn't ask first.
    Clean {
        /// Report what was removed as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Run a command in a sandbox, away from your home directory
    ///
    /// The command gets an empty home and a read-only system. It can
    /// change files in the current directory, and gets a temporary
    /// /tmp. This is for the scripts npm and pip run during an install:
    /// `kuma run no-home -- npm install`.
    // Not a mutating verb and not a JSON verb: the child's output is
    // the product and its exit code is the verb's. A sandbox is
    // per-invocation state, so there is no declaration key and nothing
    // for the state map to offer.
    Run {
        /// How much the command can reach: `no-home` (an empty home, with
        /// network) or `airlock` (an empty home, no network)
        #[arg(value_enum)]
        mode: RunMode,
        /// The command and its arguments, after a `--`
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Open kuma.toml in your editor ($EDITOR, else nano/vim/vi)
    // Not an editor kuma wrote: it resolves which declaration this
    // machine is actually using and hands that path to the person's own
    // editor. The resolution is the whole value: ~/.config/kuma/kuma.toml
    // outranks a local ./kuma.toml, and editing the wrong one of
    // those and wondering why nothing changed is the trap this closes.
    Edit {
        /// Print the path instead of opening it
        #[arg(long)]
        print: bool,
    },
    /// Add packages to kuma.toml (pick --rpm, --flatpak or --brew)
    // The list is required and exclusive, expressed to clap rather than
    // checked at runtime: `kuma add --help` now says so, and a call with
    // no list fails before anything reads the declaration.
    #[command(group(clap::ArgGroup::new("list").required(true).args(["rpm", "flatpak", "brew"])))]
    Add {
        /// Package names, Flathub app IDs, or brew formulae
        #[arg(required = true)]
        names: Vec<String>,
        /// Add to [packages].rpm (system packages, built into the system)
        #[arg(long)]
        rpm: bool,
        /// Add to [packages].flatpak (Flatpak apps from Flathub)
        #[arg(long)]
        flatpak: bool,
        /// Add to [packages].brew (Homebrew tools)
        #[arg(long)]
        brew: bool,
        /// Report the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Add what is already installed to kuma.toml (a preview without --yes)
    ///
    /// Covers Flatpak apps, their permissions, and Homebrew tools. It
    /// changes the file, never the computer.
    Capture {
        /// Add only these. Without names, it adds what the next sync would
        /// remove, Homebrew tools you installed yourself, and changed
        /// permissions. A Flatpak app installed for one user must be named.
        names: Vec<String>,
        /// Write them into kuma.toml
        #[arg(long)]
        yes: bool,
        /// Report the proposal or the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Remove packages from every list in kuma.toml
    Remove {
        /// Package names, Flathub app IDs, or brew formulae
        #[arg(required = true)]
        names: Vec<String>,
        /// Report the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show how this computer differs from kuma.toml
    Diff {
        /// Report the differences as JSON
        #[arg(long)]
        json: bool,
    },
    /// Check this computer's health and suggest fixes
    ///
    /// Run it with sudo for a full answer. Some checks need root, and
    /// warn when they can't look.
    Doctor {
        /// Report the checks as JSON
        #[arg(long)]
        json: bool,
        /// Print a report to attach to a bug report: the checks, plus which
        /// kuma, which system, and the kuma.toml this computer was built
        /// from, without password hashes or apps' environment variables.
        /// Read it first, because it can still have private details.
        #[arg(long)]
        report: bool,
        /// List every check by group, instead of problems first and one
        /// line for each group that's fine
        #[arg(long, conflicts_with_all = ["json", "report"])]
        all: bool,
    },
    /// Check kuma.toml for mistakes
    ///
    /// Also says which kuma.toml decides this computer's Flatpak apps and
    /// Homebrew tools.
    Check {
        /// Report the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// List snapshots on this computer, or restore a file or folder from one
    Snapshot {
        /// Restore this file or folder (its full path, inside the folder
        /// snapshots are taken of)
        #[arg(long, value_name = "PATH")]
        restore: Option<String>,
        /// Take it from this snapshot, not the newest one that has it
        #[arg(long, value_name = "ID", requires = "restore")]
        from: Option<String>,
        /// Do the restore. Without this, kuma only shows what it would do
        #[arg(long, requires = "restore")]
        yes: bool,
        /// Report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show the offsite backup, start it, or restore from it
    ///
    /// Without options, this shows the setup and the last backup, and
    /// doesn't use the network. `--init`, `--list` and `--restore` need
    /// sudo.
    Backup {
        /// Create the repository and make the first backup
        #[arg(long, conflicts_with_all = ["list", "restore"])]
        init: bool,
        /// List the backups in the repository
        #[arg(long)]
        list: bool,
        /// Restore this file or folder (its full path on this computer)
        #[arg(long, value_name = "PATH")]
        restore: Option<String>,
        /// Take it from this backup, not the newest one
        #[arg(long, value_name = "ID", requires = "restore")]
        from: Option<String>,
        /// Do the restore. Without this, kuma only shows what it would do
        #[arg(long, requires = "restore")]
        yes: bool,
        /// Report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Set up hibernation, or repair it (a preview without --yes)
    ///
    /// This makes a swap file, sets the kernel arguments that resume from
    /// it, and makes closing the lid suspend, then hibernate. The
    /// installer offers the same thing; this is for a computer that's
    /// already installed, and for repairing one whose swap file and
    /// kernel arguments no longer match.
    Hibernate {
        /// Size of the swap file, such as 16G. Defaults to this computer's
        /// memory, which is the most it can ever have to save.
        #[arg(long, value_name = "SIZE", conflicts_with = "off")]
        size: Option<String>,
        /// Remove hibernation: swap turned off, the file deleted, and the
        /// kernel arguments removed
        #[arg(long)]
        off: bool,
        /// Do it. Without this, kuma shows what it would do and changes
        /// nothing.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Print the JSON Schema for kuma.toml
    Schema,
    /// Hash a password to paste into kuma.toml
    ///
    /// The hash is used only when the account is first created. It does
    /// not change the password of an account that exists.
    Passwd {
        /// An account in [other_users]. Without it, the hash is for the
        /// [user] account.
        #[arg(value_name = "ACCOUNT")]
        account: Option<String>,
    },
    /// Set or show the keyboard layout
    ///
    /// The disk passphrase prompt is part of the system itself, so this
    /// can't change its layout. For that, set `keymap` under [system] in
    /// kuma.toml and run `kuma update --yes`.
    Keymap {
        #[command(subcommand)]
        cmd: KeymapCmd,
    },
    /// Install a development build of kuma on this computer
    ///
    /// Copies a checkout's release programs to ~/.local/bin and records
    /// them in ~/.local/share/kuma/dev-install.json. If kuma itself was
    /// one of them, the first `kuma update --yes` or `kuma upgrade --yes`
    /// once the system reaches that version removes them.
    /// kuma runs each program with `--version` to check it, so it only
    /// takes builds your own account made.
    Dev {
        #[command(subcommand)]
        cmd: DevCmd,
    },
    /// Print shell completions (such as `kuma completions fish | source`)
    Completions {
        /// Shell to generate for
        shell: clap_complete::Shell,
    },
    /// Rewrite the boot menu's titles to name the deployments they boot
    ///
    /// Hidden because nothing asks a person to run it:
    /// kuma-boot-titles.service runs it at boot and again after ostree
    /// rotates the deployments at shutdown. It is a verb rather than a
    /// libexec script so the logic that writes into /boot can be tested
    /// against a directory tree instead of asserted about a heredoc.
    #[command(hide = true)]
    BootTitles,
    /// Fill account holes the ride names and no dropin carries
    ///
    /// Hidden for the same reason as boot-titles: nothing asks a person
    /// to run it. kuma-user-sync.service's ExecStartPre runs it on every
    /// boot (#60): the delta is compiled by the machine's own binary,
    /// and one whose vintage predates the account emission stages a
    /// deployment whose users.d carries no dropin while the re-baked
    /// ride still names the accounts. The heal bridges the ride into
    /// machine state, where the converger's second loop reads it. A verb
    /// rather than a shell script because the ride is TOML and the
    /// ownership rule (a dropin takes the account back) is worth testing
    /// against a directory tree.
    #[command(hide = true)]
    AccountsHeal,
    /// Print a new machine's kuma.toml: the image's own, with the
    /// installer's answers (#176)
    ///
    /// Hidden because only `kuma install` runs it, inside the build that
    /// makes the installed system, where the image's declaration is. A
    /// verb rather than a script because the result is TOML.
    #[command(hide = true)]
    FirstDeclaration {
        /// The answers, as `kuma install` wrote them
        answers: PathBuf,
        /// The image's own kuma.toml
        baked: PathBuf,
    },
    /// Converge one store's Flatpak permission overrides to the declaration
    ///
    /// Hidden for the same reason as boot-titles: two units run it,
    /// nothing asks a person to. A verb rather than a shell script
    /// because the merge is per key inside a file kuma does not own, and
    /// that is worth testing against a directory tree.
    #[command(hide = true)]
    FlatpakOverrides {
        /// Which store to converge
        #[arg(long, value_enum)]
        scope: config::Scope,
    },
}

/// The keymap verb's two halves: the write (`apply`, root's job, three
/// layers plus an honest line about the fourth) and the read (`status`,
/// every layer including the image's baked one).
/// The two sandboxes `kuma run` can build. Kebab-cased by clap into
/// the CLI values: `no-home` and `airlock`.
#[derive(Clone, Copy, ValueEnum)]
enum RunMode {
    /// Empty home, network up
    NoHome,
    /// Empty home, and the network is loopback only
    Airlock,
}

#[derive(Debug, Subcommand)]
enum KeymapCmd {
    /// Set the layout for the desktop, the login screen and text consoles
    ///
    /// Run it with sudo.
    Apply {
        /// A name from `localectl list-keymaps`, such as de or us. It
        /// has to work as a desktop layout too.
        layout: String,
        /// Report the result as JSON (progress moves to stderr)
        #[arg(long)]
        json: bool,
    },
    /// Show the layout each part of the computer uses
    Status {
        /// Report as JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum DevCmd {
    /// Copy a checkout's release programs to ~/.local/bin
    Install {
        /// The checkouts to use (default: the current directory). Each must
        /// have everything committed and be built from its latest commit.
        checkouts: Vec<std::path::PathBuf>,
        /// Report the result as JSON
        #[arg(long)]
        json: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let explicit = cli.config.is_some();
    let root_json = cli.json;
    let config_path = resolve_config(cli.config);
    // Before the first affordance is built: every command kuma goes on to
    // print has to address the declaration this run is actually using.
    state::set_config_flag(explicit.then_some(config_path.as_path()));
    let Some(command) = cli.command else {
        return state::root(&config_path, root_json);
    };
    // Mutating verbs in JSON mode promise exactly one JSON document on
    // stdout — success or failure. Progress and subprocess output move to
    // stderr (host::note / run_host handle the routing). The read verbs
    // (diff, doctor, check) manage their own JSON and stay out of this.
    //
    // ONE list, in ONE or-pattern, answering both questions: a verb is
    // mutating because it appears here, and its --json flag is the one
    // this pattern binds. Before, the two were spelled as two matches,
    // and Install was in one and not the other — so the one verb that
    // cannot be undone printed progress into the middle of its document.
    // The pattern cannot list a variant without a json field, so the
    // list checks itself; the test that grepped this file's own source
    // is retired.
    let mutating_json = |command: &Cmd| -> Option<bool> {
        match command {
            Cmd::Build { json, .. }
            | Cmd::Switch { json, .. }
            | Cmd::Update { json, .. }
            | Cmd::Upgrade { json, .. }
            | Cmd::Rollback { json, .. }
            | Cmd::Sync { json, .. }
            | Cmd::Clean { json }
            | Cmd::Add { json, .. }
            | Cmd::Capture { json, .. }
            | Cmd::Remove { json, .. }
            | Cmd::Hibernate { json, .. }
            | Cmd::Install { json, .. }
            | Cmd::Dev { cmd: DevCmd::Install { json, .. } }
            | Cmd::Keymap { cmd: KeymapCmd::Apply { json, .. } } => Some(*json),
            _ => None,
        }
    };
    let mutating = mutating_json(&command).is_some();
    let json_mode = mutating && (root_json || mutating_json(&command) == Some(true));
    // The read verbs manage their own documents and stay out of the
    // one-interface match above, but a failure has the same audience as
    // a mutating failure: a caller parsing stdout. Diff against a
    // broken declaration and snapshot restore with a path outside the
    // target both used to answer with nothing at all on stdout, which
    // is not a refusal an agent can read -- it is a silence it has to
    // guess at.
    let read_json = match &command {
        Cmd::Diff { json }
        | Cmd::Check { json }
        | Cmd::Doctor { json, .. }
        | Cmd::Snapshot { json, .. }
        | Cmd::Backup { json, .. }
        | Cmd::Keymap { cmd: KeymapCmd::Status { json } } => *json || root_json,
        _ => false,
    };
    // Both kinds: a restore is a read verb that runs restic or cp, and
    // what those print must not land beside its document.
    if json_mode || read_json {
        host::set_json_output();
    }
    // Accepted before any command since 44.0, so not refused now, but a
    // caller expecting a document should hear why there is none.
    if root_json {
        if let Some(name) = without_json(&command) {
            eprintln!("note: kuma {name} has no --json output, so --json is ignored");
        }
    }
    let result = run(command, &config_path, explicit, root_json, json_mode);
    if json_mode || read_json {
        if let Err(err) = &result {
            // even failure ends machine-readably; the Error: line still
            // rides stderr through main's Result. A verb that already
            // ended its own document returns the Emitted marker instead,
            // because a second document here would leave stdout two
            // documents back to back, which is the one shape no caller
            // can parse.
            if err.downcast_ref::<response::Emitted>().is_none() {
                println!("{}", serde_json::json!({ "ok": false, "error": format!("{err:#}") }));
            }
        }
    }
    result
}

/// The commands that make a file or a stream, or open an editor, so have
/// no document to print. The same list as docs/agents.md, less `schema`,
/// whose output is JSON, and `run`, which refuses.
fn without_json(command: &Cmd) -> Option<&'static str> {
    match command {
        Cmd::Init { .. } => Some("init"),
        Cmd::Generate => Some("generate"),
        Cmd::Vm { .. } => Some("vm"),
        Cmd::Iso { .. } => Some("iso"),
        Cmd::Edit { .. } => Some("edit"),
        Cmd::Passwd { .. } => Some("passwd"),
        Cmd::Completions { .. } => Some("completions"),
        _ => None,
    }
}

fn run(
    command: Cmd,
    config_path: &Path,
    explicit: bool,
    root_json: bool,
    json: bool,
) -> Result<()> {
    match command {
        Cmd::Init { force, starter } => init(config_path, explicit, force, starter),
        Cmd::Generate => {
            // quiet fallback: stdout is the artifact, keep it clean
            let path = read_config_path(config_path, explicit, false);
            let mut config = Config::load(&path)?;
            // Show what a build would actually do. Printing `FROM …:44`
            // while builds resolve `FROM …@sha256:…` would make this verb
            // a liar about the one thing the lock exists to control. A
            // composed base is never digest-rewritten (builds FROM its
            // content tag), so only a declared image applies its pin.
            if let Some(declared) = config.system.base.clone() {
                if let Some(pinned) = lock::for_config(&path).and_then(|l| l.pin_for(&declared)) {
                    config.system.base = Some(pinned);
                }
            }
            print!("{}", containerfile::generate(&config));
            Ok(())
        }
        Cmd::Build { tag, json: _ } => build(config_path, &tag, json),
        Cmd::Switch { tag, yes, json: _ } => switch(config_path, &tag, yes, json),
        Cmd::Vm { tag, output, no_run, rebuild, apply } => {
            vm(&tag, &output, no_run, rebuild, apply)
        }
        Cmd::Install {
            disk,
            image,
            update_from,
            user,
            groups,
            hostname,
            shell,
            encrypt,
            swap,
            esp,
            boot,
            keymap,
            timezone,
            language,
            input_methods,
            browser,
            restore,
            restore_host,
            yes,
            json,
        } => {
            let groups = groups.split(',').filter(|g| !g.is_empty()).map(String::from).collect();
            // Resolved here rather than by clap, because the default is
            // not a constant: on installer media it is what the media was
            // built from. The note is why the resolution has to be
            // visible; see install::image_for_media.
            let recorded = inspect::live_source();
            let carried_dir = liveiso::restore_pack();
            let (default_image, note_about_it) =
                install::image_for_media(recorded.as_deref(), carried_dir.is_some());
            let image = match image {
                Some(named) => named,
                None => {
                    if let Some(why) = note_about_it {
                        note(&format!("\n{why}\n"));
                    }
                    default_image.clone()
                }
            };
            let media =
                if Path::new(liveiso::LIVE_MARKER).exists() { "live media" } else { "host" };
            // Only the image the media was built from is the one it can
            // install from itself. `--image` naming anything else
            // downloads it.
            let carried =
                carried_dir.filter(|_| recorded.as_deref().map(str::trim) == Some(image.as_str()));
            let request = install::Request {
                image,
                default_image,
                update_from,
                user,
                groups,
                hostname,
                shell,
                encrypt,
                swap,
                esp,
                boot,
                keymap,
                timezone,
                browser,
                language,
                input_methods,
                restore,
                restore_host,
                config_path: config_path.to_path_buf(),
                media,
                carried,
                yes,
                json,
            };
            install(disk.as_deref(), request)
        }
        Cmd::Iso { tag, output, live: _ } => iso(config_path, &tag, &output),
        Cmd::Update { tag, check, yes, json: _ } => {
            let path = read_config_path(config_path, explicit, !json);
            if check {
                update_check(&path, json)
            } else {
                update(&path, &tag, yes, json)
            }
        }
        Cmd::Rollback { yes, json: _ } => rollback(yes, json),
        Cmd::Upgrade { check, yes, json: _ } => {
            let path = read_config_path(config_path, explicit, !json);
            upgrade(&path, check, yes, json)
        }
        Cmd::Sync { json, print_brews, print_flatpaks } => {
            // The print road answers the authority question instead of
            // running convergence: the convergers themselves call this,
            // so it must not depend on a caller, a working directory, or
            // anything else a scheduled unit does not have.
            if print_brews {
                return print_governs(state::Axis::Brew, json);
            }
            if print_flatpaks {
                return print_governs(state::Axis::Flatpak, json);
            }
            // Resolved the same way diff resolves it: sync converges to
            // what the image baked, so whether the file being edited is
            // ahead of that is part of the answer, not a footnote.
            let path = read_config_path(config_path, explicit, false);
            sync(Config::load(&path).ok().as_ref(), json)
        }
        Cmd::Clean { json: _ } => {
            // Quiet fallback: which composed bases are live is decided by
            // the declaration, and a machine with only a baked one still
            // deserves a full clean.
            let path = read_config_path(config_path, explicit, false);
            clean(&path, json)
        }
        Cmd::Run { mode, command } => {
            // A stream verb: the child's output is the product, its
            // exit code the verb's, and --json has no document to add
            // (docs/agents.md's exceptions list names run). Refusing
            // beats emitting a fake document around a stream nobody
            // asked to wrap.
            if root_json {
                bail!("run streams the child's output; there is no --json document");
            }
            let mode = match mode {
                RunMode::NoHome => sandbox::Mode::NoHome,
                RunMode::Airlock => sandbox::Mode::Airlock,
            };
            sandbox::run(mode, &command)
        }
        Cmd::Add { names, rpm, flatpak, brew, json: _ } => {
            // The ArgGroup on Cmd::Add makes clap reject "none" and "more
            // than one" before this runs, with a better message than any
            // written here. This arm is the exhaustiveness the compiler
            // wants, and a backstop if that group is ever loosened.
            let list = match (rpm, flatpak, brew) {
                (true, false, false) => "rpm",
                (false, true, false) => "flatpak",
                (false, false, true) => "brew",
                _ => bail!("pick exactly one of --rpm, --flatpak, --brew"),
            };
            edit::add(config_path, list, &names, json)
        }
        Cmd::Capture { names, yes, json: _ } => {
            // No baked fallback: capture writes, and a write path needs a
            // real file of yours to write into.
            let config = Config::load(config_path)?;
            capture::capture(config_path, &config, &names, yes, json)
        }
        Cmd::Remove { names, json: _ } => edit::remove(config_path, &names, json),
        // `config_path`, not `read_config_path`. The reader's fallback
        // resolves to the baked declaration in /usr, which on a bootc
        // machine is read-only: the launcher's Kuma Setup entry
        // opened an editor on a file that cannot be saved. Same reason
        // `add` and `remove` take this path.
        Cmd::Edit { print } => edit::open(config_path, print),
        Cmd::Diff { json } => {
            let json = json || root_json;
            // announce=false in JSON mode: stdout must stay pure JSON
            let path = read_config_path(config_path, explicit, !json);
            let config = Config::load(&path)?;
            inspect::diff(&config, &path, json)
        }
        Cmd::Doctor { json, report, all } => {
            let json = json || root_json;
            // The announce that names the baked fallback is a stdout
            // feature, and a JSON document is not stdout's: one prose
            // line ahead of the findings turned every doctor_grade
            // probe on the smoke's guests into an empty grade (the
            // publish road's red lap, 2026-11-24). The check arm's
            // `!json` is the rule; doctor matches it.
            inspect::doctor(json, report, all, &read_config_path(config_path, explicit, !json))
        }
        Cmd::Check { json } => {
            let json = json || root_json;
            check(&read_config_path(config_path, explicit, !json), json)
        }
        Cmd::Snapshot { restore, from, yes, json } => {
            let json = json || root_json;
            let path = read_config_path(config_path, explicit, !json);
            let config = Config::load(&path)?;
            snapshot::snapshot(&config, &path, restore.as_deref(), from.as_deref(), yes, json)
        }
        Cmd::Backup { init, list, restore, from, yes, json } => {
            let json = json || root_json;
            let path = read_config_path(config_path, explicit, !json);
            let config = Config::load(&path)?;
            backup::backup(
                &config,
                &path,
                backup::Request {
                    init,
                    list,
                    restore: restore.as_deref(),
                    from: from.as_deref(),
                    yes,
                    json,
                },
            )
        }
        Cmd::BootTitles => boot_titles(),
        Cmd::AccountsHeal => accounts::heal(),
        Cmd::FirstDeclaration { answers, baked } => {
            let answers: install::Answers = serde_json::from_str(
                &std::fs::read_to_string(&answers)
                    .with_context(|| format!("cannot read {}", answers.display()))?,
            )
            .context("the installer's answers don't parse")?;
            let baked = std::fs::read_to_string(&baked)
                .with_context(|| format!("cannot read {}", baked.display()))?;
            // This runs inside the image being installed, so its own
            // first-boot script is right here to ask.
            let user_sync =
                std::fs::read_to_string("/usr/libexec/kuma-user-sync").unwrap_or_default();
            if install::answers_ask(Some(&baked), &answers)
                && !install::takes_first_declaration(&user_sync)
            {
                bail!(install::OLDER_IMAGE);
            }
            print!("{}", install::first_declaration(&baked, &answers)?);
            Ok(())
        }
        Cmd::FlatpakOverrides { scope } => flatpak_overrides(scope),
        Cmd::Dev { cmd: DevCmd::Install { checkouts, json: _ } } => {
            // No checkout named means this one: `kuma dev install` in the
            // tree you just built is the common call.
            let owned: Vec<PathBuf> =
                if checkouts.is_empty() { vec![PathBuf::from(".")] } else { checkouts };
            dev::install(&owned, json)
        }
        Cmd::Keymap { cmd } => match cmd {
            // apply's JSON resolution happened in main (the mutating
            // or-pattern); status is a read verb and resolves its own,
            // the way diff and doctor do.
            KeymapCmd::Apply { layout, json: _ } => keymap::apply(&layout, json),
            KeymapCmd::Status { json } => {
                keymap::status(&read_config_path(config_path, explicit, false), json || root_json)
            }
        },
        Cmd::Hibernate { size, off, yes, json: _ } => hibernate_cmd(size, off, yes, json),
        Cmd::Schema => schema(),
        Cmd::Passwd { account } => passwd(account.as_deref()),
        Cmd::Completions { shell } => {
            use clap::CommandFactory;
            clap_complete::generate(shell, &mut Cli::command(), "kuma", &mut std::io::stdout());
            Ok(())
        }
    }
}

/// Rootless podman's image ID for a tag — the question the probe, the
/// dry runs, the stale checks, and the root-storage sync all ask.
pub(crate) fn image_id(tag: &str) -> Result<String> {
    host_output(&["podman", "image", "inspect", "--format", "{{.Id}}", tag])
}

/// The GET for the write path: is this declaration one `kuma build` would
/// accept? Agents validate an edit before proposing it; humans get the
/// verdict with its next move.
fn check(config_path: &Path, json: bool) -> Result<()> {
    let shown = config_path.display().to_string();
    match Config::load(config_path) {
        Ok(config) => {
            // A valid declaration is not the end of anything, and this
            // said so only when it failed: the success branch printed a
            // verdict and stopped, while the failure branch named the
            // next move. `check` is one of the three commands the README
            // tells everyone to type, and the JSON did not even carry
            // the `actions` key, so a caller saw a different shape
            // depending on the answer.
            let next = [Action::new("build", "kuma build", "builds a system from it")];
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": true,
                        "valid": true,
                        "config": shown,
                        "declares": {
                            "rpm": config.packages.rpm.len(),
                            "flatpak": config.packages.flatpak.len(),
                            "brew": config.packages.brew.len(),
                            "overrides": config.overrides.len(),
                        },
                        "convergence": convergence_report(config_path),
                        "actions": next.iter().map(action_json).collect::<Vec<_>>(),
                    }))?
                );
            } else {
                // Overrides are counted in apps rather than keys, and
                // only when there are any: a permanent "0 overrides" on
                // every check would be noise on the many declarations
                // that never name one.
                use say::counted;
                let permissions = match config.overrides.len() {
                    0 => String::new(),
                    n => format!(", and Flatpak permissions for {}", counted(n, "app", "apps")),
                };
                println!(
                    "{} has no mistakes. It lists {}, {} and {}{permissions}.",
                    say::tilde(config_path),
                    counted(config.packages.rpm.len(), "system package", "system packages"),
                    counted(config.packages.flatpak.len(), "Flatpak app", "Flatpak apps"),
                    counted(config.packages.brew.len(), "Homebrew tool", "Homebrew tools"),
                );
                print_convergence_prose(config_path);
                println!();
                print!("{}", say::next("Next", &next, say::Style::for_stdout()));
            }
            Ok(())
        }
        Err(err) => {
            let action = if present(config_path) {
                state::edit_action(config_path, format!("{err:#}"))
            } else {
                Action::new("init", "kuma init", "writes a kuma.toml to start from")
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": false,
                        "valid": false,
                        "config": shown,
                        "error": format!("{err:#}"),
                        "actions": [state::action_json(&action)],
                    }))?
                );
            } else {
                // The error is the action's why in the document, where
                // agents read it; people read it here, above a plain
                // suggestion.
                let mut shown_action = action.clone();
                if present(config_path) {
                    println!("{} has a mistake:\n  {err:#}\n", say::tilde(config_path));
                    if shown_action.rel == "edit" {
                        shown_action.why = "opens kuma.toml so you can fix it".into();
                    }
                } else {
                    println!("{} doesn't exist.\n", say::tilde(config_path));
                }
                print!("{}", say::next("Next", &[shown_action], say::Style::for_stdout()));
            }
            // non-zero exit either way; details are already on stdout,
            // and the marker keeps main from appending its failure
            // document after this one
            Err(response::Emitted("declaration invalid".into()).into())
        }
    }
}

/// Which declaration governs each convergent axis on this machine, and
/// whether this file's opinion is the one the converger follows — the
/// divergence report the local-declaration ruling made a hard
/// requirement, because a fetch-lane owner editing their own
/// declaration must be able to ask who is listening.
///
/// The JSON shape is total: on a machine that cannot answer (not a
/// kuma image, or no primary account), the axis says `unknown` rather
/// than vanishing, so a caller reads one shape everywhere.
fn convergence_report(config_path: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(config_path).unwrap_or_default();
    let axis_doc = |axis: state::Axis| {
        let opinion = state::axis_opinion(&text, axis).ok().flatten();
        let governing = state::governing(axis).ok();
        let (governs, declaration) = match &governing {
            Some(g) => (g.source.as_str().to_string(), Some(g.path.display().to_string())),
            None => ("unknown".to_string(), None),
        };
        let diverges = match (&opinion, &governing) {
            (Some(list), Some(g)) => {
                let mine: std::collections::BTreeSet<&str> =
                    list.iter().map(String::as_str).collect();
                let theirs: std::collections::BTreeSet<&str> =
                    g.list.iter().map(String::as_str).collect();
                Some(mine != theirs)
            }
            _ => None,
        };
        serde_json::json!({
            "governs": governs,
            "declaration": declaration,
            "diverges": diverges,
        })
    };
    serde_json::json!({
        "brew": axis_doc(state::Axis::Brew),
        "flatpak": axis_doc(state::Axis::Flatpak),
    })
}

/// The same report in prose, printed under the verdict — and only when
/// this machine can answer it: a report of `unknown` on every axis is
/// silence about a question this machine was never asked, not a line
/// to print.
fn print_convergence_prose(config_path: &Path) {
    let text = std::fs::read_to_string(config_path).unwrap_or_default();
    let checked = std::fs::canonicalize(config_path).ok();
    let mut lines: Vec<String> = Vec::new();
    for axis in [state::Axis::Brew, state::Axis::Flatpak] {
        let Ok(g) = state::governing(axis) else { continue };
        let opinion = state::axis_opinion(&text, axis).ok().flatten();
        let named = opinion.is_some();
        let mine =
            checked.as_ref().is_some_and(|c| std::fs::canonicalize(&g.path).is_ok_and(|p| p == *c));
        let kind = match axis {
            state::Axis::Flatpak => "Flatpak apps",
            state::Axis::Brew => "Homebrew tools",
        };
        let what = if mine {
            format!("{kind} follow this file")
        } else if named {
            format!("{kind} follow {}, not this file", say::tilde(&g.path))
        } else {
            format!("{kind} follow {}, since this file doesn't list any", say::tilde(&g.path))
        };
        lines.push(what);
    }
    if !lines.is_empty() {
        println!("On this computer, {}.", say::and_list(&lines));
    }
}

/// The schema is generated from the same types that parse the file, so it
/// cannot drift — and the structs' doc comments ride along as field
/// descriptions. Quiet like `generate`: stdout is the artifact.
fn schema() -> Result<()> {
    let schema = schemars::schema_for!(Config);
    println!("{}", serde_json::to_string_pretty(&schema)?);
    Ok(())
}

/// The config wants a hash, not a password — kuma.toml is meant to live in
/// git. This is the ergonomic path to one; the hash applies only when the
/// account is first created.
fn passwd(account: Option<&str>) -> Result<()> {
    if let Some(name) = account {
        // The same alphabet validate() enforces on the table key: a
        // name that cannot be a section header should not be promised
        // one by the paste message.
        crate::config::validate_name(name, "other_users", &['-', '_'])?;
    }
    use std::io::IsTerminal;
    let password = if std::io::stdin().is_terminal() {
        let target =
            account.map(|n| format!("[other_users.{n}]")).unwrap_or_else(|| "[user]".into());
        let password = rpassword::prompt_password(format!("New password for {target}: "))?;
        let confirm = rpassword::prompt_password("Retype to confirm: ")?;
        if password != confirm {
            bail!("passwords don't match");
        }
        password
    } else {
        // piped stdin: read one line, no prompt — scripting-friendly
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    if password.is_empty() {
        bail!("the password is empty");
    }
    println!("\npassword_hash = '{}'", hash_password(&password)?);
    let target = account.map(|n| format!("[other_users.{n}]")).unwrap_or_else(|| "[user]".into());
    println!("\nPaste that into the {target} section of kuma.toml.");
    Ok(())
}

/// Raw salt bytes to generate. The hash stores the salt base64'd, and
/// sha512-crypt truncates that to 16 characters, so this is the largest
/// salt that survives a round trip: 12 bytes encode to exactly 16
/// characters, which is also all the entropy 16 characters can carry
/// (16 * 6 bits = 96). sha-crypt's own default is 16 *bytes*, which
/// encodes to 22 characters and does not survive: see the test.
const SALT_BYTES: usize = 12;

/// Split out so the test can exercise the real salt and format at rounds
/// it can afford, since the production cost is the whole point of the
/// number hash_password passes.
fn hash_with(password: &str, params: sha_crypt::Params) -> Result<String> {
    use sha_crypt::PasswordHasher;
    let salt = sha_crypt::password_hash::generate_salt();
    sha_crypt::ShaCrypt::new(sha_crypt::Algorithm::Sha512Crypt, params)
        .hash_password_with_salt(password.as_bytes(), &salt[..SALT_BYTES])
        .map(|hash| hash.to_string())
        .map_err(|e| anyhow::anyhow!("hashing failed: {e:?}"))
}

fn hash_password(password: &str) -> Result<String> {
    // The hash is world-readable on a kuma machine (baked kuma.toml) and
    // often committed to git, unlike /etc/shadow's mode-0 protection —
    // so the default 5000 rounds is not enough. 656k (passlib's sha512
    // calibration) makes offline guessing ~130x costlier; glibc reads the
    // rounds= prefix, and login-time cost stays well under a second.
    let params =
        sha_crypt::Params::new(656_000).map_err(|e| anyhow::anyhow!("crypt params: {e:?}"))?;
    hash_with(password, params)
}

const STARTER: &str = r#"# Kuma system definition
schema_version = 1

[system]
# Unset, and that is the default worth having: kuma composes its own base
# from Fedora's repositories, which is what every published image is
# built on. Naming a base here is the escape hatch, and a first
# declaration should not take it before anybody knows there is a choice.
# base = "quay.io/fedora/fedora-bootc:45"
# The desktop kuma sets up: "niri", or leave it out for none.
# desktop = "niri"
# Pin an IANA timezone across all machines built from this file. Usually
# leave unset: timezone is machine state (`timedatectl set-timezone`).
# timezone = "America/Denver"
# hostname = "kuma-laptop"
# locale = "en_US.UTF-8"

# Primary account, created on first boot and converged after. Get the
# hash from `kuma passwd`; it only applies at creation.
# [user]
# name = "me"
# shell = "fish"
# password_hash = '...'
# ssh_keys = ["ssh-ed25519 AAAA..."]

[packages]
rpm = []
# Flathub system apps, converged on boot: additions install, removals
# uninstall. `flatpak install --user` stays yours.
flatpak = []
# Homebrew CLI tools, converged the same way; good for fast-moving dev
# tools that shouldn't need an image rebuild. Ad-hoc `brew install` on
# the machine stays yours.
# brew = ["ripgrep", "fd", "jq"]

[services]
enable = []
disable = []
"#;

/// `--config` wins untouched. Otherwise the XDG declaration when one
/// exists, with ./kuma.toml behind it — the home file outranks the
/// working directory, because the working directory is the one place a
/// checkout kuma was pointed at can plant a file it should not get to
/// volunteer: everything a declaration names, from packages.rpm down,
/// ends up running as root in the image build. When both exist the
/// choice is announced on stderr, naming both files, so "I edited
/// kuma.toml and nothing changed" still has two files behind it but now
/// has a message too, and --config takes the other one explicitly.
/// Never creates anything; when neither exists, the local name is
/// returned so error messages point somewhere sensible.
fn resolve_config(explicit: Option<PathBuf>) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|base| base.join("kuma/kuma.toml"));
    let implicit = explicit.is_none();
    // Under sudo or pkexec that is root's home, and the declaration is
    // in the home of whoever ran it. `sudo kuma backup` is how the docs
    // say to run it, and the desktop's update button uses pkexec. Both
    // read the image's copy instead of the one being edited.
    let theirs = match &xdg {
        _ if !implicit => None,
        Some(path) if present(path) => None,
        _ => invoking_home().map(|home| home.join(".config/kuma/kuma.toml")),
    };
    let theirs = theirs.filter(|path| present(path));
    let (resolved, shadowed) = resolve_config_against(explicit, &cwd, theirs.clone().or(xdg));
    if theirs.as_ref() == Some(&resolved) {
        eprintln!("note: running as root, using {}", resolved.display());
    }
    if let Some(shadowed) = shadowed {
        eprintln!(
            "note: two declarations are visible: using {}, ignoring {}. \
             Point --config at {} to work on the other one.",
            resolved.display(),
            shadowed.display(),
            shadowed.display()
        );
    } else if sudo_note_warrants(
        implicit,
        // The path is also what comes back when there is no file at all,
        // and then there is nothing to warn about.
        resolved == cwd.join("kuma.toml") && present(&resolved),
        std::env::var_os("SUDO_USER").is_some(),
        unsafe { libc::geteuid() } == 0,
    ) {
        // Under sudo (Fedora's env_reset), HOME is /root and root's home has
        // no declaration, so what resolves is the file in the invoking
        // user's working directory — now honored by a root process. The
        // declaration's own trust story ("whoever wrote it is root-equivalent
        // through packages.rpm") does not cover that shape, so it says so
        // out loud rather than proceeding quietly. A warning, not a refusal:
        // hibernate's precedent, and `sudo kuma` in a project checkout is a
        // thing people do for reasons the resolver cannot see.
        eprintln!(
            "note: running as root under sudo, and root's home declares nothing, \
             so this is {} from the invoking user's working directory. A \
             declaration that was safe to trust as its author is not \
             automatically safe to trust as root: pass --config to pin the \
             file, or run without sudo.",
            resolved.display()
        );
    }
    resolved
}

/// Who ran kuma as root, by what sudo or pkexec left in the environment.
#[derive(Debug, PartialEq)]
enum Caller {
    Sudo(String),
    Pkexec(String),
}

fn caller(sudo_user: Option<String>, pkexec_uid: Option<String>) -> Option<Caller> {
    if let Some(name) = sudo_user.filter(|name| !name.is_empty() && name != "root") {
        return Some(Caller::Sudo(name));
    }
    let uid: u32 = pkexec_uid?.parse().ok()?;
    (uid != 0).then(|| Caller::Pkexec(uid.to_string()))
}

/// Whether `id -nG` lists the group polkit and sudo take as admins.
fn lists_wheel(groups: &str) -> bool {
    groups.split_whitespace().any(|group| group == "wheel")
}

/// The home of whoever ran kuma through sudo or pkexec. None when this
/// is not root, where HOME already answers.
///
/// sudo only runs for somebody trusted to be root. pkexec names whoever
/// asked, and an admin may be the one who typed the password. A
/// declaration decides what runs as root, so through pkexec only an
/// admin's is used. For anybody else this is None, and root's
/// declaration or the image's stands.
///
/// This is only for finding the declaration. `invoking_user_env` is
/// about which podman store holds a build, and under pkexec that is
/// root's.
fn invoking_home() -> Option<PathBuf> {
    if unsafe { libc::geteuid() } != 0 {
        return None;
    }
    let who = caller(std::env::var("SUDO_USER").ok(), std::env::var("PKEXEC_UID").ok())?;
    let (Caller::Sudo(key) | Caller::Pkexec(key)) = &who;
    let record = host_output(&["getent", "passwd", "--", key]).ok()?;
    if matches!(who, Caller::Pkexec(_)) {
        let name = record.split(':').next().filter(|name| !name.is_empty())?;
        if !lists_wheel(&host_output(&["id", "-nG", "--", name]).ok()?) {
            return None;
        }
    }
    let (home, _) = passwd_home_uid(&record).ok()?;
    Some(PathBuf::from(home))
}

/// Whether the sudo note warrants: the declaration resolved by
/// fallback — nothing passed explicitly, and no home declaration
/// anywhere — while the caller is root through sudo, which makes the
/// working directory's file the one being honored. Every factor
/// spelled as an argument so the truth table has a test that does not
/// have to stage a sudo session. An explicit `--config` is the one
/// shape that stays silent: naming the file IS the acknowledgment.
fn sudo_note_warrants(implicit: bool, resolved_local: bool, sudo_user: bool, root: bool) -> bool {
    implicit && resolved_local && sudo_user && root
}

/// Whether a path is there — including when the honest answer is "cannot
/// say", which counts as present. `Path::exists()` is `metadata().is_ok()`,
/// so a permission error reads as an absence, and the resolver would walk
/// past a declaration that exists but cannot be read and fall through to
/// the next candidate in silence — the exact authority error the
/// changelog (v45.2.0) records for state.rs: "a declaration that exists
/// but cannot be read is an authority error", not a missing one.
/// lstat rather than stat, so a dangling link is present too: reading it
/// then fails loudly, which is that same honesty, where `exists()` would
/// have skipped it.
fn present(path: &Path) -> bool {
    !matches!(
        std::fs::symlink_metadata(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
}

/// The resolution with the environment handed in, so the precedence has
/// tests that do not have to move this process's working directory or
/// rewrite its environment mid-run. Returns the path that wins and —
/// when both a home and a working-directory declaration exist — the one
/// that lost, for the caller to announce.
fn resolve_config_against(
    explicit: Option<PathBuf>,
    cwd: &Path,
    xdg: Option<PathBuf>,
) -> (PathBuf, Option<PathBuf>) {
    if let Some(path) = explicit {
        return (path, None);
    }
    let local = cwd.join("kuma.toml");
    let xdg = xdg.filter(|path| present(path));
    match xdg {
        Some(home) => {
            let shadowed = present(&local).then_some(local);
            (home, shadowed)
        }
        None => (local, None),
    }
}

/// Read-only consumers (generate, diff, update) can work straight from
/// the machine's own baked declaration when no working copy resolves —
/// "rebuild what this machine already is" needs no file of yours. Write
/// paths (init/add/remove/build-your-edits) still require a real file,
/// and an explicit --config that doesn't exist stays an error rather
/// than silently meaning something else.
fn read_config_path(resolved: &Path, explicit: bool, announce: bool) -> PathBuf {
    // present(), not exists(): an unreadable declaration is an authority
    // error the read is about to raise, not an absence that entitles the
    // baked file to step in.
    if !explicit && !present(resolved) {
        let baked = Path::new(state::BAKED_CONFIG);
        if baked.exists() {
            if announce {
                println!(
                    "You don't have a kuma.toml; using the one this system was built from ({}).\n",
                    baked.display()
                );
            }
            return baked.to_path_buf();
        }
    }
    resolved.to_path_buf()
}

/// Where `init` writes, and whether a later command would use a
/// different file without `--config`.
fn init_target(resolved: &Path, explicit: bool, cwd: &Path) -> (PathBuf, bool) {
    if explicit {
        return (resolved.to_path_buf(), false);
    }
    (PathBuf::from("kuma.toml"), resolved != cwd.join("kuma.toml"))
}

fn init(resolved: &Path, explicit: bool, force: bool, starter: bool) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (path, shadowed) = init_target(resolved, explicit, &cwd);
    let shown = path.display().to_string();
    if present(&path) && !force {
        bail!("{shown} already exists; add --force to replace it");
    }
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    // A kuma machine carries the declaration it was built from — a copy
    // of that beats a generic template, because it's true to this machine.
    let baked = (!starter).then(|| std::fs::read_to_string(state::BAKED_CONFIG).ok()).flatten();
    match baked {
        Some(text) => {
            std::fs::write(&path, text).with_context(|| format!("cannot write {shown}"))?;
            println!("Wrote {shown}, a copy of the kuma.toml this system was built from.");
        }
        None => {
            std::fs::write(&path, STARTER).with_context(|| format!("cannot write {shown}"))?;
            println!("Wrote {shown}.");
        }
    }
    if shadowed {
        println!(
            "kuma reads {} unless you pass --config, so the command below names the new file.",
            say::tilde(resolved)
        );
    }
    println!();
    print!(
        "{}",
        say::next(
            "Next",
            &[Action::new(
                "build",
                if shadowed { "kuma build --config kuma.toml" } else { "kuma build" },
                "builds a system from it; edit it first if you like",
            )],
            say::Style::for_stdout()
        )
    );
    Ok(())
}

/// The document `build` prints. Assembled apart from the print so the
/// shape tests can hold its exact keys without building an image.
fn build_response(tag: &str, actions: &[Action]) -> response::Response {
    response::Response::new().field("built", true).field("tag", tag).actions(actions)
}

fn vm_action(tag: &str) -> Action {
    Action::new(
        "vm",
        format!("kuma vm{}", state::tag_flag(tag)),
        "tries it in a throwaway virtual machine",
    )
}

fn build(config_path: &Path, tag: &str, json: bool) -> Result<()> {
    build_image(config_path, tag)?;
    // The edges out of "built" depend on where we are: only a bootc
    // machine can switch to the image; anywhere else a VM is the way in.
    let mut actions = Vec::new();
    if Path::new("/run/ostree-booted").exists() {
        actions.push(Action::new(
            "switch",
            format!("kuma switch{}", state::tag_flag(tag)),
            "sets this computer to start it on the next restart",
        ));
    }
    actions.push(vm_action(tag));
    build_response(tag, &actions).print(json, &format!("\nBuilt {tag}."));
    Ok(())
}

fn build_image(config_path: &Path, tag: &str) -> Result<()> {
    build_image_pinned(config_path, tag, Pin::Follow).map(|_| ())
}

/// Whether this build honors the lock's base digest or goes looking for
/// whatever the declared tag points at now. Only `kuma update` moves a
/// pin, which is what "moves pins deliberately" has to mean if the lock
/// is going to be worth anything.
#[derive(PartialEq)]
enum Pin {
    Follow,
    Refresh,
}

/// What this computer's storage has under the composed base's tag.
#[derive(Clone, Copy, PartialEq)]
enum BaseHere {
    Missing,
    /// The one kuma.lock records.
    Locked,
    /// One kuma.lock doesn't record, or there's no record to compare.
    Other,
}

/// Whether to make a new composed base, and what to say about it.
///
/// A base the lock doesn't record is never built on: 45.7.1 did that
/// with a month-old one, and the login screen crashed (#121). It used to
/// stop the build instead, but it is an ordinary thing to find. Podman
/// keeps root's images apart from yours and both share one kuma.lock, so
/// after Kuma Updates updates as root, your own storage has the base
/// from before. A fresh base is as safe as the one a missing base gets.
fn composed_base_plan(pin: &Pin, locked: bool, here: BaseHere) -> (bool, Option<&'static str>) {
    match (pin, locked, here) {
        (Pin::Refresh, _, _) => (true, None),
        (Pin::Follow, true, BaseHere::Locked) => {
            (false, Some("Building on the base kuma.lock records"))
        }
        (Pin::Follow, true, BaseHere::Other) => (
            true,
            Some(
                "The base here isn't the one kuma.lock records, which is normal after an update \
                 from Kuma Updates. kuma is making a new one, which can have newer packages, and \
                 kuma.lock will record it",
            ),
        ),
        (Pin::Follow, true, BaseHere::Missing) => (
            true,
            Some(
                "The base kuma.lock records is no longer on this computer, so kuma is making a \
                 new one, and kuma.lock will record it",
            ),
        ),
        (Pin::Follow, false, BaseHere::Missing) => (true, None),
        (Pin::Follow, false, _) => (false, Some("Reusing the base already on this computer")),
    }
}

fn build_image_pinned(config_path: &Path, tag: &str, pin: Pin) -> Result<Option<lock::Lock>> {
    let mut config = Config::load(config_path)?;
    let config_text = std::fs::read_to_string(config_path)
        .with_context(|| format!("cannot read {}", config_path.display()))?;
    // For a declared image this is that reference; for kuma's own
    // composed base it is the content-addressed tag the manifest hashes
    // to. Either way it is what the lock's reference must equal for a
    // pin to mean anything.
    let declared_base = config.base_ref();

    // The declaration keeps saying `:44`; only the Containerfile gets the
    // digest. The baked copy is config_text, so the machine still carries
    // the declaration a human wrote, not a resolved artifact of it.
    let mut pinned_digest = lock::for_config(config_path)
        .filter(|_| pin == Pin::Follow)
        .filter(|lock| lock.base.reference == declared_base)
        .map(|lock| lock.base.digest);

    if config.system.base.is_none() {
        // The composed base. The Containerfile always FROMs the content
        // tag (a `localhost/` tag never touches a registry, the trap a
        // pruned digest fell into during the spike), so honoring the pin
        // means making sure that tag still IS the locked image.
        let here = if !compose::image_exists(&declared_base) {
            BaseHere::Missing
        } else if pinned_digest.as_ref().is_some_and(|digest| {
            lock::base_digest(&declared_base).is_ok_and(|current| current == *digest)
        }) {
            BaseHere::Locked
        } else {
            BaseHere::Other
        };
        let (make, says) = composed_base_plan(&pin, pinned_digest.is_some(), here);
        if let Some(says) = says {
            note(&format!("{says} ({declared_base})."));
        }
        if make {
            compose::compose(&config, &declared_base)?;
            // The lock records the new one once the build is done.
            pinned_digest = None;
        }
    } else if let Some(digest) = &pinned_digest {
        let pinned = lock::pinned_ref(&declared_base, digest);
        note(&format!("Building on the base kuma.lock records ({pinned})."));
        config.system.base = Some(pinned);
    }

    let dir = tempfile::tempdir().context("cannot create build directory")?;
    // The image ships the kuma running this build, so a machine installed
    // from it can converge itself without acquiring one by hand.
    let self_exe = std::env::current_exe().context("cannot locate the running kuma binary")?;
    containerfile::write_context(&config, &config_text, &self_exe, dir.path())?;

    // What the tag pointed at before this build moved it. Asked now
    // because afterwards there is no way back to it.
    let previous = image_id(tag).ok();

    run_host(&[
        "podman",
        "build",
        "--tag",
        tag,
        dir.path().to_str().context("non-UTF-8 temp path")?,
    ])?;

    // The tag just moved, stranding the previous build as a dangling
    // <none> (~3.5 GB each — they once piled up to 150 GB). One targeted
    // delete, milliseconds; the guards live on the helper.
    reclaim_stranded(tag, previous);
    // A build that followed a pin built from exactly that digest, so
    // there is nothing to resolve; one that refreshed asks the tag it
    // just pulled what it resolved to.
    let digest = match pinned_digest {
        Some(digest) => digest,
        None => match lock::base_digest(&declared_base) {
            Ok(digest) => digest,
            Err(err) => {
                eprintln!("couldn't read the base digest ({err}), so kuma.lock wasn't updated");
                return Ok(None);
            }
        },
    };
    // The record is taken from the image that just came out, so it says
    // what shipped rather than what was asked for.
    Ok(lock::record(config_path, &declared_base, digest, tag))
}

/// Reclaim the build a tag move just stranded. A rebuild that changes
/// nothing leaves the tag on the SAME image, so deleting "the previous
/// one" unguarded deletes what was just built; and an image that still
/// carries another tag is not stranded — a machine that keeps a second
/// `localhost/kuma-*` tag pointing at the same image is ordinary, and
/// removing by ID there would either fail on multiple tags or take one
/// somebody wanted. Reclaiming what is already lying around is `kuma
/// clean`'s job and it is documented as such; what belongs here is only
/// the stray this build just made.
fn reclaim_stranded(tag: &str, previous: Option<String>) {
    if let (Some(before), Ok(after)) = (previous, image_id(tag)) {
        if before != after
            && has_no_tags(&before)
            && host_output(&["podman", "rmi", &before]).is_ok()
        {
            note("Reclaimed the previous build.");
        }
    }
}

/// Where a disk image is mounted, if anything has it open through a loop
/// device.
///
/// `lsblk` refuses a file path outright, so this resolves the file to the
/// loop devices backing it and asks about those. Empty when nothing has
/// it attached, which is every ordinary case.
fn loop_backed_mountpoints(file: &str) -> Result<String> {
    // Some systems leave sbin, where losetup is, out of a user's PATH.
    let path = format!("PATH={}", partition::TOOL_DIRS.join(":"));
    let devices =
        host_output(&["env", &path, "losetup", "-j", file, "-O", "NAME", "--noheadings"])?;
    let mut mounts = Vec::new();
    for device in devices.lines().map(str::trim).filter(|line| !line.is_empty()) {
        mounts.push(host_output(&["lsblk", "-no", "MOUNTPOINTS", device])?);
    }
    Ok(mounts.join("\n"))
}

/// Every reason not to erase this disk. A question that could not be
/// asked is an error, never an answer of "nothing wrong": some of these
/// have no second check behind them. sfdisk refuses a disk the kernel
/// has in use, but the kernel does not count an inactive LVM or RAID
/// member, or a disk image mounted through another loop device.
fn disk_problems(disk: &str, to_file: bool) -> Result<Vec<String>> {
    if !to_file {
        let not_a_device = install::disk_objections(disk, "", "", false);
        if !not_a_device.is_empty() {
            return Ok(not_a_device);
        }
        if !Path::new(disk).exists() {
            bail!("no such device");
        }
    }
    let mounts = std::fs::read_to_string("/proc/self/mounts").context("cannot read the mounts")?;
    // lsblk refuses a file, so a disk image is asked about through the
    // loop devices that use it. It isn't a member of anything.
    if to_file {
        return Ok(install::disk_objections(disk, &mounts, &loop_backed_mountpoints(disk)?, true));
    }
    // Sees through LUKS and LVM, which /proc/self/mounts cannot.
    let lsblk = host_output(&["lsblk", "-no", "MOUNTPOINTS", disk])?;
    let mut found = install::disk_objections(disk, &mounts, &lsblk, false);
    found.extend(install::membership_objections(&host_output(&["lsblk", "-no", "FSTYPE", disk])?));
    found.extend(install::whole_disk_objection(
        disk,
        &host_output(&["lsblk", "-dno", "TYPE", disk])?,
    ));
    found.extend(install::shared_btrfs_objections(
        disk,
        &host_output(&["lsblk", "-J", "-o", "PATH,FSTYPE,UUID"])?,
    )?);
    found.extend(install::mounted_btrfs_objections(
        &host_output(&["lsblk", "-no", "KNAME", disk])?,
        &host_output(&["sh", "-c", BTRFS_IN_USE])?,
    )?);
    Ok(found)
}

/// Lists the devices of every mounted btrfs. There is no list until the
/// kernel loads btrfs, but /sys itself has to be there.
const BTRFS_IN_USE: &str = "test -d /sys/block || exit 1; test -e /sys/fs/btrfs || exit 0; \
    exec find /sys/fs/btrfs -mindepth 3 -maxdepth 3 -path '*/devices/*'";

/// The reasons not to erase this disk that only root can find, because
/// they need every disk read rather than what udev remembers of it.
fn signature_problems(disk: &str) -> Result<Vec<String>> {
    let (here, elsewhere) =
        install::devices_to_read(disk, &host_output(&["lsblk", "-J", "-o", "PATH,TYPE"])?)?;
    let dirs = partition::TOOL_DIRS.join(":");
    // One sudo for all of them, so it asks for a password at most once.
    let mut argv = vec!["sudo", "sh", "-c", install::READ_SIGNATURES, "sh", &dirs];
    argv.extend(here.iter().chain(&elsewhere).map(String::as_str));
    install::signature_objections(&here, &elsewhere, &host_output(&argv)?)
}

/// Stops an install that should not erase this disk. `shown` is the name
/// the person gave, and `disk` is the device or file it leads to.
fn refuse_unsafe_disk(shown: &Path, disk: &str, to_file: bool) -> Result<()> {
    refuse_problems(shown, disk_problems(disk, to_file))
}

fn refuse_problems(shown: &Path, problems: Result<Vec<String>>) -> Result<()> {
    let found = problems.with_context(|| {
        format!("couldn't check that {} is safe to erase, so nothing was erased", shown.display())
    })?;
    if !found.is_empty() {
        bail!(
            "kuma won't install to {}:\n  {}\n\nPick another disk, or unmount what's in use.",
            shown.display(),
            found.join("\n  ")
        );
    }
    Ok(())
}

/// Which disk this name means right now. A name like /dev/sdb can move to
/// another disk when one is unplugged. The kernel gives every disk it
/// connects a new diskseq, so that tells even identical models apart. A
/// kernel too old to have one leaves the size, model and serial number.
fn disk_identity(disk: &str) -> Result<String> {
    let said = host_output(&["lsblk", "-bdno", "SIZE,MODEL,SERIAL", disk])
        .with_context(|| format!("cannot identify {disk}"))?;
    let seq = Path::new(disk)
        .file_name()
        .map(|name| Path::new("/sys/class/block").join(name).join("diskseq"))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    Ok(format!("{said} {}", seq.trim()))
}

/// Whether an image is stranded, which is the only state it is kuma's to
/// delete. An image somebody has tagged is somebody's.
fn has_no_tags(id: &str) -> bool {
    host_output(&["podman", "image", "inspect", "--format", "{{len .RepoTags}}", id])
        .map(|out| out.trim() == "0")
        .unwrap_or(false)
}

/// The documents `switch` prints: the preview, and the staged answer.
/// Assembled apart from the prints so the shape tests can hold their
/// exact keys without root, bootc, or an image.
fn switch_preview_response(tag: &str, built: bool, actions: &[Action]) -> response::Response {
    response::Response::new()
        .dry_run()
        .field("tag", tag)
        .field("image_built", built)
        .actions(actions)
}

fn switch_staged_response(tag: &str, reboot: Action) -> response::Response {
    response::Response::new().field("staged", true).field("tag", tag).action(reboot)
}

/// Whether kuma can change what this machine boots. Asked through the
/// host, because kuma can be running in a container on it.
fn boots_images() -> bool {
    host_output(&["sh", "-c", "test -e /run/ostree-booted && command -v bootc"]).is_ok()
}

/// Asked first by everything that changes it. `update` used to build for
/// many minutes before bootc was found missing, and `switch` copied the
/// whole image.
fn require_bootc() -> Result<()> {
    if !boots_images() {
        bail!(
            "kuma can't change what this machine boots: it does not run an installed bootc \
             system. `kuma vm` boots the image here in a VM, and `kuma iso` builds an \
             installer for it."
        );
    }
    Ok(())
}

fn switch(config_path: &Path, tag: &str, yes: bool, json: bool) -> Result<()> {
    if yes {
        require_bootc()?;
    }
    // The lock's record of the built image drives the sync: the tag
    // names different images in different stores, and "the built one"
    // is the fact worth syncing (#120). No lock — first build, foreign
    // machine — leaves the sync probing stores instead.
    let built =
        lock::for_config(config_path).and_then(|lock| lock.image_for(tag).map(str::to_string));
    if !yes {
        // The dry run must tell the truth: with nothing built, the switch
        // it describes could only fail. Same passwordless check the bare
        // `kuma` probe uses; the --yes path gets its error from stage().
        let exists = image_id(tag).is_ok();
        let here = boots_images();
        let actions = if exists && !here {
            vec![vm_action(tag)]
        } else if exists {
            vec![Action::new(
                "apply",
                format!("kuma switch{} --yes", state::tag_flag(tag)),
                "sets this computer to start it on the next restart",
            )]
        } else {
            vec![Action::new(
                "build",
                format!("kuma build{}", state::tag_flag(tag)),
                "builds a system from kuma.toml",
            )]
        };
        let prose = if !exists {
            format!("{tag} hasn't been built yet, so there's nothing to switch to.")
        } else if !here {
            format!("{tag} is built, but this computer isn't running an installed kumaOS or bootc system, so it can't switch to it.")
        } else {
            format!(
                "kuma switch would set this computer to start {tag} on the next restart. It copies the system to root's storage, then runs:\n\n  sudo bootc switch --transport containers-storage {tag}\n\nThe system you're running now is kept, so kuma rollback can go back to it."
            )
        };
        switch_preview_response(tag, exists, &actions).print(json, &prose);
        return Ok(());
    }
    if !stage(tag, built.as_deref())? {
        bail!("nothing changed: this computer already runs this system. Did kuma build finish?");
    }
    let reboot = reboot_action();
    switch_staged_response(tag, reboot).print(json, "\nThe new system starts on the next restart.");
    Ok(())
}

/// Sync the image into root storage and stage it with bootc. False when
/// nothing new was staged — the system already runs this image.
fn stage(tag: &str, built: Option<&str>) -> Result<bool> {
    // bootc runs as root and resolves containers-storage against ROOT's
    // storage; without this sync it would deploy whatever stale copy the
    // last `kuma vm` left there — silently. `built` is the lock's record
    // of what the last build produced when the caller has it, so the
    // sync syncs THAT image rather than whatever the tag names locally.
    let local_id = sync_image_to_root(tag, built)?;
    run_host(&["sudo", "bootc", "switch", "--transport", "containers-storage", tag])?;
    // switch is a no-op when the origin spec is unchanged (every switch
    // after the first!) — bootc upgrade is what re-pulls the origin and
    // stages new content. Then verify something IS staged: without the
    // check a no-op switch reboots into the same deployment looking like
    // success.
    run_host(&["sudo", "bootc", "upgrade"])?;
    // Root is warm — stamp which image the deployment now corresponds to
    // (staged here, or already booted when nothing staged), so the
    // passwordless bare-`kuma` probe can spot a future build outrunning
    // it. Best-effort: a missing stamp just skips that check, and doctor
    // rewrites it from the truth.
    // The scratch dir exists for this handoff and nothing else: the
    // file is written here first because /var/lib/kuma is root's, and
    // `install -D` is what places it with its mode.
    let scratch = tempfile::tempdir().context("cannot create stamp scratch")?;
    let stamp = scratch.path().join("deployed-image-id");
    if std::fs::write(&stamp, format!("{local_id}\n")).is_ok() {
        if let Ok(stamp) = path_str(&stamp) {
            let _ = host_output(&[
                "sudo",
                "install",
                "-D",
                "-m",
                "0644",
                stamp,
                state::DEPLOYED_ID_FILE,
            ]);
        }
    }
    let status = host_output(&["sudo", "bootc", "status", "--format", "json"])?;
    let json: serde_json::Value =
        serde_json::from_str(&status).context("cannot parse bootc status")?;
    Ok(deployment::Deployments::from_status_json(&json).staged.is_some())
}

/// `update --check`'s `updates` object. kuma-shell reads `moved` (each
/// entry's name, from, to and severity) and `security` (#166).
fn updates_json(source: &str, moved: Result<&Vec<updates::Move>, String>) -> Value {
    match moved {
        Ok(moved) => serde_json::json!({
            "checked": true, "source": source,
            "moved": updates::moves_json(moved),
            "security": updates::security_count(moved),
        }),
        Err(error) => serde_json::json!({
            "checked": false, "source": source, "error": error,
        }),
    }
}

/// The full update loop. The pull is the point: `kuma build` alone reuses
/// the cached base, so a same-tag base (fedora-bootc:44) never moves
/// without it. Unlike `kuma switch`, an unchanged system is a normal
/// outcome here, not an error.
/// The cheap questions: has the base moved, and what would a rebuild
/// pick up?
///
/// Which of those can be answered depends on how the base is built, and
/// the split is not cosmetic:
///
/// - **A declared base** is a tag, so the question is whether the tag
///   moved: one registry round-trip. Its packages are not in play, since
///   kuma's Containerfile runs `dnf install` rather than `dnf upgrade`
///   and a rebuild leaves what the base already shipped exactly where it
///   is. Asking dnf what could upgrade would list hundreds of packages a
///   rebuild would not touch.
/// - **A composed base** has no tag, and every package in it is in play,
///   because `kuma update` recomposes the whole thing from the repos. So
///   the useful question is the wide one, and dnf answers it from repo
///   metadata in seconds: see updates.rs.
///
/// A prediction either way. The lock diff after the update is what
/// actually happened, and this never claims to be that.
///
/// Note this is the *builder's* check. A machine running a published
/// image asks bootc instead, and `bootc upgrade --check` already exists.
/// The three documents `update --check` prints, one per state the check
/// can find: a composed base with its repo answer, a declared base with
/// no lock yet, and a declared base with a lock that may have moved.
/// Assembled apart from the prints so the shape tests can hold their
/// exact keys without a registry round trip.
///
/// Each carries `waiting`: the settings in kuma.toml that only a build
/// brings and the running system doesn't have yet (see waiting.rs), so
/// the desktop's updates panel can say an update finishes the setup.
fn check_composed_response(
    base: &str,
    locked: bool,
    manifest_changed: bool,
    fedora_release: Value,
    updates: Value,
    waiting: Value,
    actions: &[Action],
) -> response::Response {
    response::Response::new()
        .field("composed", true)
        .field("locked", locked)
        .field("base", base)
        .field("manifest_changed", manifest_changed)
        .field("fedora_release", fedora_release)
        .field("updates", updates)
        .field("waiting", waiting)
        .actions(actions)
}

fn check_unlocked_response(
    base: &str,
    fedora_release: Value,
    waiting: Value,
    build: Action,
) -> response::Response {
    response::Response::new()
        .field("locked", false)
        .field("base", base)
        .field("fedora_release", fedora_release)
        .field("waiting", waiting)
        .action(build)
}

fn check_locked_response(
    base: &str,
    moved: bool,
    digest: &str,
    fedora_release: Value,
    waiting: Value,
    actions: &[Action],
) -> response::Response {
    response::Response::new()
        .field("locked", true)
        .field("base", base)
        .field("moved", moved)
        .field("digest", serde_json::json!({ "locked": digest }))
        .field("fedora_release", fedora_release)
        .field("waiting", waiting)
        .actions(actions)
}

fn update_check(config_path: &Path, json: bool) -> Result<()> {
    let config = Config::load(config_path)?;
    let base = &config.base_ref();

    // Where the machine is, on either kind of base, in the same shape
    // `kuma update` reports a move in. One key means one thing: emitting
    // a bare string here and an object there would make `fedora_release`
    // something a caller has to type-check before reading.
    //
    // Never a prediction. For a composed base the target is only knowable
    // by composing, and for a declared one it would cost a pull of the
    // base this command deliberately does not pull.
    //
    // And never the lock's base image: the lock tells the build story,
    // and on a machine whose boots stopped matching its builds (a delta
    // upgrade) that story names a Fedora the machine does not run (#69).
    // The running system is asked instead.
    let release_now = fedora_release_of_system();
    let waiting = waiting::here(config_path);
    let waiting_json = waiting::to_json(&waiting);
    if !json && !waiting.is_empty() {
        println!(
            "Your kuma.toml asks for {}, which this system doesn't have yet. `kuma update --yes` builds it in.\n",
            waiting::words(&waiting)
        );
    }

    if config.system.base.is_none() {
        // A composed base has no registry tag whose movement can be
        // checked; the repos it composes from move continuously. The
        // honest answer is what an update would do, not a fake "current".
        let lock = lock::for_config(config_path);
        let manifest_changed = lock.as_ref().is_some_and(|lock| &lock.base.reference != base);
        let source = update_source();
        note("Checking Fedora's repos for newer packages...");
        let moved = updates::moved(&source);
        let update = Action::new(
            "update",
            "kuma update",
            "builds your system again with the newer packages, and shows what changed",
        );
        // An update is worth offering when something would come of it, or
        // when nobody could establish that it wouldn't. A confident "you
        // are current" is the one case with nothing to suggest.
        let actions: Vec<Action> = match &moved {
            Ok(moved) if moved.is_empty() && !manifest_changed => Vec::new(),
            _ => vec![update],
        };
        if json {
            let updates =
                updates_json(source.name(), moved.as_ref().map_err(|err| err.to_string()));
            check_composed_response(
                base.as_str(),
                lock.is_some(),
                manifest_changed,
                release_move_json(None, &release_now),
                updates,
                waiting_json,
                &actions,
            )
            .print(true, "");
            return Ok(());
        }
        if manifest_changed {
            println!("The base package list changed since your last build, so the next build makes a new base ({base}).");
        } else {
            println!("Your system's base is built on this computer from Fedora's repos ({base}).");
        }
        print_release_now(&release_now);
        match &moved {
            Ok(moved) => print_moves(moved, &source),
            // Named rather than silent: a check that quietly drops half
            // its answer reads exactly like a clean bill.
            Err(err) => println!("Couldn't check for newer packages ({err})."),
        }
        if !actions.is_empty() {
            println!();
            print!("{}", say::next("Next", &actions, say::Style::for_stdout()));
        }
        return Ok(());
    }

    let Some(lock) = lock::for_config(config_path) else {
        // Both verbs record a lock, but only one of them works from here:
        // `build` is a write path and needs a real file, so on a machine
        // reading its own baked declaration it would fail. Naming an edge
        // that can't be taken is worse than naming a heavier one.
        let build = if config_path == Path::new(state::BAKED_CONFIG) {
            Action::new("update", "kuma update", "builds it and records the versions it used")
        } else {
            Action::new("build", "kuma build", "builds it and records the versions it used")
        };
        if json {
            check_unlocked_response(
                base.as_str(),
                release_move_json(None, &release_now),
                waiting_json,
                build,
            )
            .print(true, "");
        } else {
            println!("There's nothing to compare yet: no build of {base} has been recorded.");
            println!();
            print!("{}", say::next("Next", &[build], say::Style::for_stdout()));
        }
        return Ok(());
    };

    let moved = lock::base_moved(base, &lock.base.digest)?;
    let update = Action::new("update", "kuma update", "builds your system again on the new base");
    let actions: Vec<Action> = if moved { vec![update] } else { Vec::new() };

    if json {
        check_locked_response(
            base.as_str(),
            moved,
            &lock.base.digest,
            release_move_json(None, &release_now),
            waiting_json,
            &actions,
        )
        .print(true, "");
        return Ok(());
    }
    // Both kinds of base say where the machine is. This line used to sit
    // in the composed branch only, so concepts.md promised every reader
    // something half of them could not see.
    print_release_now(&release_now);
    if moved {
        // The new digest isn't named: learning it would cost a second
        // tool, and `kuma update` prints the full before-and-after from
        // the lock anyway, one line per package.
        println!("{base} has changed since your last build ({}).", short(&lock.base.digest));
        println!();
        print!("{}", say::next("Next", &actions, say::Style::for_stdout()));
    } else {
        println!("{base} hasn't changed since your last build ({}).", short(&lock.base.digest));
        // Saying "nothing to do" would overclaim: only the base is
        // pinned, so a rebuild can still resolve newer packages.
        println!("kuma only records the base, so building again can still bring newer packages.");
    }
    Ok(())
}

/// The documents `update` prints: the preview it prints without --yes
/// (which still builds, so `built` is true), and the staged answer.
/// Assembled apart from the prints so the shape tests can hold their
/// exact keys without pulling a base or staging a deployment.
fn update_preview_response(
    tag: &str,
    changes: Value,
    fedora_release: Value,
    here: bool,
) -> response::Response {
    let next = if here {
        Action::new(
            "stage",
            // Not `kuma update --yes`, which would build again and could
            // stage something other than what this run just showed.
            format!("kuma switch{} --yes", state::tag_flag(tag)),
            "sets it to start on the next restart; the system you're running now is kept for kuma rollback",
        )
    } else {
        vm_action(tag)
    };
    response::Response::new()
        .dry_run()
        .field("built", true)
        .field("staged", false)
        .field("tag", tag)
        .field("changes", changes)
        .field("fedora_release", fedora_release)
        .action(next)
}

fn update_staged_response(
    tag: &str,
    staged: bool,
    changes: Value,
    fedora_release: Value,
) -> response::Response {
    let response = response::Response::new()
        .field("staged", staged)
        .field("up_to_date", !staged)
        .field("tag", tag)
        .field("changes", changes)
        .field("fedora_release", fedora_release);
    if staged {
        response.action(reboot_action())
    } else {
        response
    }
}

/// Both lanes offer the same two commands: the question, then the act.
fn upgrade_preview_actions() -> Vec<Action> {
    vec![
        Action::new("check", "kuma upgrade --check", "checks for a newer version of kumaOS"),
        Action::new(
            "upgrade",
            "kuma upgrade --yes",
            "gets the newest release; it starts on the next restart",
        ),
    ]
}

fn upgrade_preview_response(origin: &str, actions: &[Action], lane: &str) -> response::Response {
    response::Response::new().dry_run().field("lane", lane).field("origin", origin).actions(actions)
}

/// `upgrade --check --json` on a computer without a desktop: there is no
/// release for it, so `lane` is `none` and the next step is `update`.
fn upgrade_none_response() -> response::Response {
    response::Response::new().field("check", true).field("lane", "none").action(Action::new(
        "update",
        "kuma update",
        "builds your system again with the latest Fedora packages",
    ))
}

fn upgrade_check_response(
    origin: &str,
    fetch: bool,
    running: (Option<String>, Option<String>),
    release: (Option<String>, Option<String>),
    verdict: &DeltaVerdict,
    actions: &[Action],
) -> response::Response {
    let (running_version, running_digest) = running;
    let (release_version, release_digest) = release;
    response::Response::new()
        .field("check", true)
        .field("lane", if fetch { "fetch" } else { "delta" })
        .field("origin", origin)
        .field(
            "running",
            serde_json::json!({
                "version": running_version, "digest": running_digest,
            }),
        )
        .field(
            "release",
            serde_json::json!({
                "version": release_version, "digest": release_digest,
            }),
        )
        .field("current", actions.is_empty())
        // `current` is false both when there is a newer release and when
        // nothing could be compared. This tells them apart.
        .field("status", verdict.name())
        .actions(actions)
}

fn upgrade_current_response(origin: &str) -> response::Response {
    response::Response::new().field("staged", false).field("current", true).field("origin", origin)
}

fn upgrade_staged_response(
    version: Option<String>,
    digest: Option<String>,
    reboot: Action,
) -> response::Response {
    response::Response::new()
        .field("staged", true)
        .field("version", version)
        .field("digest", digest)
        .action(reboot)
}

fn update(config_path: &Path, tag: &str, yes: bool, json: bool) -> Result<()> {
    if yes {
        require_bootc()?;
    }
    // A dev install is a lease, and `--yes` is the machine committing to
    // move its image: the moment before that move is when the lease's own
    // terms (retire when the image reaches you) say the retirement runs.
    // A preview commits to nothing, so it must not delete anything: it
    // once did, and running `kuma update` to look removed the dev install.
    if yes {
        dev::retire_if_lapsed();
    }
    let config = Config::load(config_path)?;
    // The before-release is the RUNNING system's own answer, read
    // before anything moves: what the machine boots is what an update
    // moves it FROM, and the lock's base half tells the build story
    // instead — on a delta-upgraded machine those differ, and the lock
    // is the one that lied (#69). The system read is immune to the
    // pull below by nature: nothing `kuma update` does edits
    // /usr/lib/os-release of the booted deployment.
    // The after-release is read only once the build is done, because
    // the pull can move a declared tag and a recompose replaces the
    // content tag's image in place — asking earlier would answer the
    // old question with the new answer.
    let before = lock::for_config(config_path);
    let before_release = fedora_release_of_system();
    match &config.system.base {
        Some(base) => run_host(&["podman", "pull", base])?,
        // Composed base: the packages come from Fedora's repos at
        // compose time, so "pull the base" means "refresh the compose
        // environment" (repo definitions + Fedora's minimal manifest);
        // Pin::Refresh below forces the actual recompose.
        None => run_host(&["podman", "pull", compose::COMPOSE_ENV])?,
    }
    // The one command that moves the pin. Everything else builds from
    // whatever the lock already says, so an update is the only way the
    // base underneath you changes, and it says what changed.
    let after = build_image_pinned(config_path, tag, Pin::Refresh)?;
    let after_release = after.as_ref().and_then(|l| fedora_release_of(&l.base.reference));
    let release_move = release_move(&before_release, &after_release);
    let moved = match (&before, &after) {
        (Some(before), Some(after)) => Some(lock::diff(before, after)),
        _ => None,
    };
    if !json {
        print_lock_diff(moved.as_ref());
        print_release_move(release_move.as_ref());
    }
    if !yes {
        update_preview_response(
            tag,
            lock_diff_json(moved.as_ref()),
            release_move_json(release_move.as_ref(), &after_release),
            boots_images(),
        )
        .print(json, &format!("\nBuilt {tag}."));
        return Ok(());
    }
    let staged = stage(tag, after.as_ref().and_then(|l| l.image.as_deref()))?;
    let response = update_staged_response(
        tag,
        staged,
        lock_diff_json(moved.as_ref()),
        release_move_json(release_move.as_ref(), &after_release),
    );
    let prose = if staged {
        "\nThe new system starts on the next restart."
    } else {
        "\nAlready up to date: this computer already runs this system."
    };
    response.print(json, prose);
    Ok(())
}

/// What an update actually moved. The base line is the one that matters
/// (it is the only pin), but the package churn underneath it is what
/// makes a broken update bisectable, so a bounded sample of it prints
/// too; the lock has the rest, and `git diff kuma.lock` is the full story.
/// The Fedora release an image is built on, read out of the image.
///
/// Not derived from the tag. `fedora-bootc:45` is not a promise that the
/// packages inside came from Fedora 45: a branched release still carries
/// rawhide's repo definitions for a while, so composing "from 45" can
/// produce a base that calls itself 46. The image is the only thing that
/// knows, so the image is asked.
///
/// `None` for an image that is not in local storage or does not say,
/// which is a reason to stay quiet rather than to guess.
fn fedora_release_of(image: &str) -> Option<String> {
    os_release_of_image(image, "$VERSION_ID").ok().filter(|out| !out.is_empty())
}

/// What Fedora the RUNNING system is, read from the host's own
/// /usr/lib/os-release.
///
/// The lock's base reference was the stand-in for this, and the stand-in
/// lies the moment boots stop matching builds: a delta upgrade boots the
/// release's Fedora while the lock's base half keeps the last full
/// build's story, and a base image reclaimed from storage answers with
/// whatever reclaim left behind (#69). The running system cannot lie —
/// it is the machine the sentence is about.
///
/// `None` when the host does not say (a non-kumaOS host, or a read that
/// failed), which the callers treat as stay-quiet rather than guess —
/// the same courtesy fedora_release_of extends an unreadable image.
fn fedora_release_of_system() -> Option<String> {
    version_id_of(std::fs::read_to_string("/usr/lib/os-release").ok().as_deref())
}

/// The VERSION_ID out of os-release text, quotes and whitespace off.
/// Split from the read so the parsing is a thing a test can hold
/// without a filesystem.
fn version_id_of(text: Option<&str>) -> Option<String> {
    text?
        .lines()
        .find_map(|line| line.strip_prefix("VERSION_ID="))
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
}

/// A shell expansion evaluated against an image's own os-release.
///
/// `--pull=never` is the load-bearing flag, and it is not an
/// optimisation. podman's default is `--pull=missing`, which turns
/// reading a local image into downloading whatever its tag points at
/// *now*, and that is wrong in two different ways here. `update --check`
/// says in its own comments that it does not pull, and a read-only check
/// that quietly fetches a base over a metered link breaks that promise.
/// Worse, `update` reads the release *before* its pull exactly so it can
/// say the release moved: on a machine without the base in local storage,
/// pulling here would answer with the new release, `release_move` would
/// see nothing between two identical numbers, and a Fedora major would
/// arrive unannounced. That is the whole feature, silently inverted.
///
/// An image that is not in local storage therefore reports nothing, which
/// is what the callers already treat as "stay quiet rather than guess".
fn os_release_of_image(image: &str, expr: &str) -> Result<String> {
    host_output(&os_release_argv(image, expr))
}

/// Split out from the call so the `--pull=never` above is a thing a test
/// can assert rather than a flag someone can drop while tidying.
fn os_release_argv(image: &str, expr: &str) -> Vec<String> {
    ["podman", "run", "--rm", "--pull=never", image, "sh", "-c"]
        .iter()
        .map(|s| s.to_string())
        .chain(std::iter::once(format!(". /usr/lib/os-release && printf %s \"{expr}\"")))
        .collect()
}

/// Whether the release actually moved, given what each side reported.
///
/// One unknown side means silence, not a change: an image that could not
/// be asked is not evidence of a move, and announcing "Fedora ? to 45"
/// would be worse than saying nothing.
fn release_move(before: &Option<String>, after: &Option<String>) -> Option<(String, String)> {
    match (before, after) {
        (Some(from), Some(to)) if from != to => Some((from.clone(), to.clone())),
        _ => None,
    }
}

/// The one line that stops a distro upgrade from arriving unannounced.
///
/// `kuma update` already reports what moved, but a Fedora major shows up
/// there as several hundred package lines and nothing that says which
/// release you are on. This is printed after the diff and before the
/// staging gate, so the answer to "did I just change Fedora version" is
/// visible while nothing has been staged yet and `--yes` is still
/// required.
fn print_release_move(moved: Option<&(String, String)>) {
    if let Some((from, to)) = moved {
        println!();
        println!("This is a Fedora release change: {from} to {to}.");
        println!(
            "Everything in your kuma.toml is built again with Fedora {to}'s packages. \
             Nothing changes until you switch to it, and the system you're running now is \
             kept for kuma rollback."
        );
    }
}

/// Where the machine is now, for `update --check`, which never predicts
/// where it is going. Silent when the release could not be read, because
/// "Currently on Fedora ?" is worse than saying nothing.
fn print_release_now(release: &Option<String>) {
    if let Some(release) = release {
        println!("This computer runs Fedora {release}.");
    }
}

fn release_move_json(
    moved: Option<&(String, String)>,
    current: &Option<String>,
) -> serde_json::Value {
    serde_json::json!({
        "current": current,
        "changed": moved.is_some(),
        "from": moved.map(|(from, _)| from.clone()),
        "to": moved.map(|(_, to)| to.clone()),
    })
}

fn upgrade(config_path: &Path, check: bool, yes: bool, json: bool) -> Result<()> {
    require_bootc()?;
    // Same lease logic as update's: only `--yes` retires. A check
    // measures and a preview shows; neither may delete anything. An image
    // that just moved past the dev install is the moment the lease ends,
    // and the machines where it matters most are the ones whose next
    // command is the upgrade that ends it.
    if yes {
        dev::retire_if_lapsed();
    }
    // The verb never edits a declaration, but its routing reads the
    // machine's desktop, and the machine's answer is the baked one —
    // the same resolution update --check uses, for the same reason
    // (the dispatch arm already resolved the path).
    let config = Config::load(config_path)?;
    // rpm-ostree, not bootc: `bootc status` needs root, and `--check` is
    // asked by a normal user with no terminal (the desktop's updates
    // panel, every few hours). With no terminal, sudo still asks PAM,
    // and each ask counts as a failed login (#150). rpm-ostree answers
    // anyone, with the same deployment, digest and version, so every
    // form of the verb reads it the same way.
    let status = host_output(&["rpm-ostree", "status", "--json"])
        .context("cannot read what this machine runs from rpm-ostree status")?;
    let deps = deployment::Deployments::from_rpm_ostree_json(
        &serde_json::from_str(&status).context("cannot parse rpm-ostree status")?,
    );
    match upgrade_lane(config.system.desktop, &deps.booted) {
        // With --check --json this is an answer, not a failure: there is
        // nothing to upgrade to, and a program asking (the desktop's
        // updates panel) needs a field to read rather than a sentence to
        // match (#158). Prose, and --yes, still refuse.
        UpgradeLane::Headless if check && json => {
            upgrade_none_response().print(json, "");
            Ok(())
        }
        UpgradeLane::Headless => bail!(
            "there's no published release for computers without a desktop, so there's nothing \
             to upgrade to. kuma update builds your system again from kuma.toml."
        ),
        UpgradeLane::Delta { inferred } => {
            if check {
                upgrade_check(config_path, &deps, &inferred, false, json)
            } else if yes {
                upgrade_delta_apply(config_path, &inferred, deps.booted.digest.as_deref(), json)
            } else {
                let actions = upgrade_preview_actions();
                let prose = format!(
                    "This computer runs a system built on it, from the {inferred} release.\n\n\
                     kuma upgrade --yes builds your setup on the newest release, and it starts \
                     after you restart. If kuma can't do this safely, it stops, changes nothing \
                     and tells you what to do."
                );
                upgrade_preview_response(&inferred, &actions, "delta").print(json, &prose);
                Ok(())
            }
        }
        UpgradeLane::Fetch { origin } => {
            if check {
                upgrade_check(config_path, &deps, &origin, true, json)
            } else if yes {
                upgrade_fetch(&origin, json)
            } else {
                let actions = upgrade_preview_actions();
                let prose = format!(
                    "This computer gets its system from {origin}.\n\n\
                     kuma upgrade --yes downloads the newest version, and it starts after you \
                     restart."
                );
                upgrade_preview_response(&origin, &actions, "fetch").print(json, &prose);
                Ok(())
            }
        }
    }
}

/// The lane `kuma upgrade` routes on. One question decides it — *is
/// there a declaration whose choices need honoring?* — and the answer
/// comes from the booted deployment's origin, not from files on disk:
/// every installed machine has a baked declaration (the example's if
/// none of its own), so "does a declaration exist" is the wrong
/// question. The right one is where the release enters from: a machine
/// booted from a registry image boots the release's own choices, and a
/// plain fetch honors them; a machine booted from a local build has a
/// declaration's choices baked in, and a newer release must compile
/// those in as deltas. A headless machine has no release tier at all.
enum UpgradeLane {
    /// Registry origin: bootc is the engine, and the release comes off
    /// the origin tag.
    Fetch { origin: String },
    /// Local-build origin with a desktop: the release is inferred from
    /// the declared desktop, and the declaration is delta-compiled
    /// onto the release digest (see `containerfile::delta`).
    Delta { inferred: String },
    /// No desktop: no release image exists to fetch.
    Headless,
}

fn upgrade_lane(desktop: config::Desktop, booted: &deployment::Slot) -> UpgradeLane {
    // KUMA_RELEASE_REPO aims the Delta lane at a registry the caller
    // controls. It exists for the smoke's delta lap, which proves the
    // lane on a booted machine against a release the lap fabricates;
    // no real deployment carries the variable, and the published repo
    // is the only inference anything else should ever see.
    let override_repo = std::env::var("KUMA_RELEASE_REPO")
        .ok()
        .map(|repo| repo.trim().to_string())
        .filter(|repo| !repo.is_empty());
    upgrade_lane_in(override_repo.as_deref().unwrap_or_else(|| published_repo()), desktop, booted)
}

/// `upgrade_lane` with the release repo named by the caller, so the
/// override is testable without mutating process-global env state from
/// a parallel test harness.
fn upgrade_lane_in(repo: &str, desktop: config::Desktop, booted: &deployment::Slot) -> UpgradeLane {
    let Some(tag) = desktop.release_tag() else {
        return UpgradeLane::Headless;
    };
    let image = booted.image.as_deref().unwrap_or_default();
    let local = booted.transport.as_deref() == Some("containers-storage")
        || image.starts_with("localhost/");
    if !local && !image.is_empty() {
        return UpgradeLane::Fetch { origin: image.to_string() };
    }
    UpgradeLane::Delta { inferred: format!("{}:{tag}", repo) }
}

/// The delta lane's --check verdict, decided by the record the lane
/// itself writes. `Current` needs a record that names the digest the
/// tag serves; `Unknown` is the no-record case, which is a reason to
/// say so, not to claim a step behind.
#[derive(PartialEq, Eq)]
enum DeltaVerdict {
    Current,
    Behind,
    Unknown,
}

impl DeltaVerdict {
    fn name(&self) -> &'static str {
        match self {
            DeltaVerdict::Current => "current",
            DeltaVerdict::Behind => "behind",
            DeltaVerdict::Unknown => "unknown",
        }
    }
}

fn delta_verdict(lock_release: Option<&lock::Release>, tag_digest: &str) -> DeltaVerdict {
    match lock_release {
        Some(release) if release.digest == tag_digest => DeltaVerdict::Current,
        Some(_) => DeltaVerdict::Behind,
        None => DeltaVerdict::Unknown,
    }
}

fn upgrade_check(
    config_path: &Path,
    deps: &deployment::Deployments,
    origin: &str,
    fetch: bool,
    json: bool,
) -> Result<()> {
    note("Checking for the newest release...");
    // A metadata-only read: no layers. `skopeo inspect` doesn't check
    // signatures, so this only reports. The download that would be
    // installed is what gets checked.
    // Bounded like the delta lane's read: a registry that accepts the
    // connection and stalls must not hold `--check` forever. Run as the
    // user, never through sudo, for the same reason the deployment is
    // read from rpm-ostree (#150): the release image is public, so
    // reading it needs no credentials.
    let raw = host_output(&["timeout", "60", "skopeo", "inspect", &format!("docker://{origin}")])?;
    let inspect: serde_json::Value =
        serde_json::from_str(raw.trim()).context("skopeo inspect returned nothing readable")?;
    let digest = inspect
        .get("Digest")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .context("skopeo inspect answered without a digest")?;
    let release_version = inspect
        .pointer("/Labels/org.opencontainers.image.version")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    // The comparison is the lane's, because the lanes boot different
    // images. The fetch lane stages the release itself, so the booted
    // digest is the honest comparison. The delta lane compiles this
    // machine's OWN image onto the release — the booted digest is that
    // build's and can never equal the release's, so a booted-digest
    // compare reported every delta machine a step behind forever (#67).
    // What the last upgrade compiled against is the lock's release
    // story, and that is what the tag's digest meets here; a machine
    // with no record cannot be judged, and `Behind` is claimed only
    // when a comparison actually happened.
    let lock_release =
        if fetch { None } else { lock::for_config(config_path).and_then(|l| l.release) };
    let verdict = if fetch {
        if deps.booted.digest.as_deref() == Some(digest.as_str()) {
            DeltaVerdict::Current
        } else {
            DeltaVerdict::Behind
        }
    } else {
        delta_verdict(lock_release.as_ref(), &digest)
    };
    let running = verdict == DeltaVerdict::Current;
    // "Same release, new image": the tag was republished within the
    // version (a fixed compose, a re-signed one). The digest is what
    // the machine shares with the fleet, so the digest is what moves —
    // the prose says the version did not.
    let same_release = verdict == DeltaVerdict::Behind
        && deps.booted.version.is_some()
        && deps.booted.version == release_version;
    let actions = if running {
        Vec::new()
    } else {
        vec![Action::new(
            "upgrade",
            "kuma upgrade --yes",
            if fetch {
                "downloads the new version; it starts after you restart"
            } else {
                "builds your setup on the new version; it starts after you restart"
            },
        )]
    };
    if json {
        upgrade_check_response(
            origin,
            fetch,
            (deps.booted.version.clone(), deps.booted.digest.clone()),
            (release_version, Some(digest.clone())),
            &verdict,
            &actions,
        )
        .print(json, "");
        return Ok(());
    }
    let running_version =
        deps.booted.version.clone().unwrap_or_else(|| "an unlabeled version".to_string());
    if running {
        println!("You have the latest version from {origin}.");
    } else if verdict == DeltaVerdict::Unknown {
        println!(
            "kuma can't tell whether you have the latest version from {origin}, because this \
             computer has no record of an upgrade. Running kuma upgrade --yes is safe: if \
             there's nothing new, it changes nothing."
        );
    } else if same_release {
        println!(
            "There's a newer build of {running_version} (the same version, rebuilt). \
             Upgrading is a normal upgrade, and it starts on the next restart."
        );
    } else {
        println!(
            "Newest:   {} ({}) from {origin}\n\
             Running:  {running_version} ({}...)\n\n\
             kuma upgrade --yes will {}. It starts on the next restart, and the system \
             you're running now is kept for kuma rollback.",
            release_version.as_deref().unwrap_or("an unlabeled version"),
            digest.chars().take(14).collect::<String>(),
            deps.booted
                .digest
                .as_deref()
                .unwrap_or("no digest recorded")
                .chars()
                .take(14)
                .collect::<String>(),
            if fetch { "download it" } else { "build your setup on top of it" },
        );
    }
    if !actions.is_empty() {
        println!();
        print!("{}", say::next("Next", &actions, say::Style::for_stdout()));
    }
    Ok(())
}

/// The delta lane's apply: resolve the release, read the declaration
/// baked into it, compile this machine's divergences as deltas, build
/// FROM the release digest, and stage. The machine's declaration wins —
/// everything the compiler carries rides; everything else refuses
/// loudly (see the compiler). The lock's release slot records the
/// resolution, beside the base story the full builds write.
/// The delta lane pulls the full release image as scaffolding: the delta
/// build FROMs its digest, so the built image shares every layer and the
/// parent reference is dead weight from the moment the build exists.
/// Untagged (digest-pulled) and invisible to prune-by-tag, a year of
/// monthly upgrades would otherwise leave every release behind — the
/// `vm_apply` switch already rmis its copy for the same reason. Reclaimed
/// once the build succeeds, best-effort on any failure after the pull: a
/// failed removal only costs disk, never correctness.
struct ReleaseScaffold {
    reference: String,
    reclaimed: bool,
}

impl ReleaseScaffold {
    fn reclaim_now(mut self) {
        self.reclaimed = true;
        match run_host(&["podman", "rmi", "-f", &self.reference]) {
            Ok(_) => note("Removed the downloaded release; your new system keeps what it needs."),
            Err(_) => note("Couldn't remove the downloaded release; kuma clean will."),
        }
    }
}

impl Drop for ReleaseScaffold {
    fn drop(&mut self) {
        if self.reclaimed {
            return;
        }
        // A failure path: the pull happened but the build never did, so
        // nothing shares the layers and the whole image is stranded.
        let _ = run_host(&["podman", "rmi", "-f", &self.reference]);
    }
}

fn upgrade_delta_apply(
    config_path: &Path,
    inferred: &str,
    booted_digest: Option<&str>,
    json: bool,
) -> Result<()> {
    note("Checking for the newest release...");
    // Metadata-only: no layers. `skopeo inspect` doesn't check
    // signatures. The pull below does, for this same digest, before
    // anything is built from it. The digest is what the machine
    // shares with the fleet; the version label is what the delta image
    // reports (and bootupd reads).
    //
    // Like `podman manifest inspect` (lock.rs), skopeo has a dial
    // timeout and no request timeout: a registry that accepts the
    // connection and stalls would hold the verb forever, so the bound
    // is the same 60 s the other registry reads use.
    let raw = host_output(&[
        "sudo",
        "timeout",
        "60",
        "skopeo",
        "inspect",
        &format!("docker://{inferred}"),
    ])?;
    let inspect: serde_json::Value =
        serde_json::from_str(raw.trim()).context("skopeo inspect returned nothing readable")?;
    let digest = inspect
        .get("Digest")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .context("skopeo inspect answered without a digest")?;
    let version = inspect
        .pointer("/Labels/org.opencontainers.image.version")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .context("the release doesn't say which version it is, so kuma can't use it")?;
    if booted_digest == Some(digest.as_str()) {
        let prose = format!("Already up to date: you have the latest version from {inferred}.");
        upgrade_current_response(inferred).print(json, &prose);
        return Ok(());
    }
    if !lock::is_digest(&digest) {
        bail!("the registry gave a malformed answer for the newest release, so nothing was built");
    }

    // The pull is user-space: the delta build FROMs the digest out of
    // this user's storage, and stage() syncs the RESULT into root's.
    note(&format!("Downloading the release ({version})..."));
    let pinned = lock::pinned_ref(inferred, &digest);
    run_host(&["podman", "pull", &format!("docker://{pinned}")])?;
    let scaffold = ReleaseScaffold { reference: pinned.clone(), reclaimed: false };

    note("Reading the release's kuma.toml...");
    let release_text = host_output(&[
        "podman",
        "run",
        "--rm",
        "--entrypoint",
        "cat",
        &pinned,
        "/usr/lib/kuma/kuma.toml",
    ])
    .with_context(|| {
        "the release image carries no baked declaration at /usr/lib/kuma/kuma.toml".to_string()
    })?;
    // The nostr layer's presence is probed, not assumed: a 44.9.0-shaped
    // base shipped it only when its example armed it, and the delta
    // must refuse arming an absent unit rather than fail a build that
    // names a unit file that is not there.
    // host_output_any, and it matters: the one ls asks about all three
    // units, and the serve unit bakes only when the declaration arms
    // serve — so on every image that carries the daemon and the relay
    // but not the serve oneshot, ls exits non-zero WHILE PRINTING the
    // two paths it found. host_output turns that exit into an Err and
    // the caller's unwrap_or_default then reads as "the layer is
    // absent", which refused every delta arming [nostr] from a machine
    // whose release was perfectly capable of carrying it (measured
    // 2026-10-21, the delta lap dying at exactly that guard).
    let listing = host_output_any(&[
        "podman",
        "run",
        "--rm",
        "--entrypoint",
        "sh",
        &pinned,
        "-c",
        "ls /usr/lib/systemd/user/kuma-nostrd.service /usr/lib/systemd/user/nip46-relay.service /usr/lib/systemd/system/kuma-nostr-serve.service 2>/dev/null",
    ])
    .unwrap_or_default();
    let present = |name: &str| listing.lines().any(|l| l.trim().ends_with(name));
    // The account machinery's own probe, same honesty: the converger's
    // users.d loop and the sshd key conf are 44.13.0-era content —
    // an older base ignores a dropin silently, and the compiler
    // refuses rather than emit one nothing will read.
    let accounts_probe = host_output_any(&[
        "podman",
        "run",
        "--rm",
        "--entrypoint",
        "sh",
        &pinned,
        "-c",
        "grep -q '/usr/lib/kuma/users.d' /usr/libexec/kuma-user-sync 2>/dev/null && echo accounts; \
         test -f /etc/ssh/sshd_config.d/40-kuma-keys.conf && echo keys",
    ])
    .unwrap_or_default();
    let probed = |word: &str| accounts_probe.lines().any(|l| l.trim() == word);
    let units = containerfile::delta::BaseUnits {
        nostrd: present("kuma-nostrd.service"),
        relay: present("nip46-relay.service"),
        serve: present("kuma-nostr-serve.service"),
        user_sync_accounts: probed("accounts"),
        sshd_kuma_keys: probed("keys"),
    };

    // Compared with the release's own declaration, because the image is
    // built from the release. Comparing with this machine's last build
    // left out every setting that had not changed since (#142).
    note("Adding your setup to the release...");
    let config_text = std::fs::read_to_string(config_path)
        .with_context(|| format!("cannot read {}", config_path.display()))?;
    let dir = tempfile::tempdir().context("cannot create build directory")?;
    let release = containerfile::delta::Release {
        reference: inferred.to_string(),
        digest: digest.clone(),
        version: version.clone(),
    };
    containerfile::delta::write_context(&release_text, &release, units, &config_text, dir.path())?;

    note("Building your upgraded system...");
    let previous = image_id(DEFAULT_TAG).ok();
    run_host(&[
        "podman",
        "build",
        "--tag",
        DEFAULT_TAG,
        dir.path().to_str().context("non-UTF-8 temp path")?,
    ])?;
    reclaim_stranded(DEFAULT_TAG, previous);

    // The upgrade image shares the release's layers now; the parent
    // reference is scaffolding. Reclaimed before the stage so even a
    // failed stage leaves nothing behind.
    scaffold.reclaim_now();

    // The record of what this build produced, for the sync and the
    // lock — the same fact `record`/`record_release` write below.
    let built_id = image_id(DEFAULT_TAG).ok();

    note("Setting it to start on the next restart...");
    if !stage(DEFAULT_TAG, built_id.as_deref())? {
        // Nothing staged: bootc resolved the origin in root's storage
        // and found nothing newer than the booted deployment. For a
        // rebuild that reproduced the machine's own image — same
        // declaration, same release, podman's layer cache handing back
        // every layer — that is success, and it reported as an error
        // before (#68): every no-op upgrade on an already-current
        // machine exited non-zero with "nothing staged".
        //
        // The first fix confirmed the no-op through a second lens,
        // podman's .Digest record field read out of root's store —
        // and that lens lied on the v45.0.1 publish road's delta lane:
        // bootc resolved the tag, said "No update available", and the
        // confirm still refused because the field disagreed with the
        // booted digest. The field tracks the image record; the tag
        // serves the manifest; after the save/load that syncs
        // user->root (which re-serializes the manifest — measured: one
        // build, created to the nanosecond, two digests) the two can
        // answer separately, and a manifest whose content matches the
        // booted deployment can carry a different digest. bootc's own
        // comparison is the one that defines the no-op — same content,
        // nothing to stage — so it is the verdict now, not an input to
        // a second one. The digests go to the note instead of a bail:
        // if this ever reports a false already-current, the numbers
        // are on the page.
        let root_serves = host_output(&[
            "sudo",
            "podman",
            "image",
            "inspect",
            "--format",
            "{{.Digest}}",
            DEFAULT_TAG,
        ])
        .unwrap_or_else(|_| "unreadable".to_string());
        note(&format!(
            "bootc had nothing new to set up; running {}, and the new build is {}",
            booted_digest.unwrap_or("unknown"),
            root_serves.trim()
        ));
        let prose =
            "Already up to date. The new build is the same as the system you're using.".to_string();
        upgrade_current_response(inferred).print(json, &prose);
        return Ok(());
    }
    lock::record_release(
        config_path,
        lock::Release {
            reference: inferred.to_string(),
            digest: digest.clone(),
            version: Some(version.clone()),
        },
        DEFAULT_TAG,
    );

    let reboot = reboot_action();
    if json {
        upgrade_staged_response(Some(version.clone()), Some(digest.clone()), reboot)
            .print(json, "");
        return Ok(());
    }
    println!(
        "kumaOS {version} ({}) is ready, with your setup added. Restart to use it. If something \
         goes wrong, kuma rollback --yes goes back. It might not have every new package yet; \
         kuma update --yes after the restart gets the rest.",
        digest.chars().take(14).collect::<String>(),
    );
    println!();
    print!("{}", say::next("Next", &[reboot], say::Style::for_stdout()));
    Ok(())
}

fn upgrade_fetch(origin: &str, json: bool) -> Result<()> {
    // bootc pulls from the origin it already has; the engine decides
    // what "newer" means (digest comparison against its own records)
    // and stages through the same ostree-finalize machinery a `bootc
    // upgrade` timer would. The baked signature policy verifies the
    // pull; a refusal here is the policy working, not a kuma opinion.
    run_host(&["sudo", "bootc", "upgrade"])?;
    let status = host_output(&["sudo", "bootc", "status", "--format", "json"])?;
    let after = deployment::Deployments::from_status_json(
        &serde_json::from_str(&status).context("cannot parse bootc status")?,
    );
    let Some(staged) = after.staged else {
        // Nothing staged: bootc resolved the origin and found the
        // booted image. Honest "current" rather than a fake success.
        let prose = format!("Already up to date: you have the latest version from {origin}.");
        upgrade_current_response(origin).print(json, &prose);
        return Ok(());
    };
    let reboot = reboot_action();
    if json {
        upgrade_staged_response(staged.version.clone(), staged.digest.clone(), reboot)
            .print(json, "");
        return Ok(());
    }
    println!(
        "kumaOS {} ({}...) from {origin} is ready. Restart to use it.",
        staged.version.as_deref().unwrap_or("(unlabeled)"),
        staged
            .digest
            .as_deref()
            .unwrap_or("no digest recorded")
            .chars()
            .take(14)
            .collect::<String>(),
    );
    println!();
    print!("{}", say::next("Next", &[reboot], say::Style::for_stdout()));
    Ok(())
}

/// Which rpmdb the repos get compared against.
///
/// A machine that runs kuma has the better answer and always has it: its
/// own rpmdb describes what is booted right now, needs no image in podman
/// storage, and so does not care whether kuma arrived by ISO, by `kuma
/// switch`, or by a rebase. A host that is not a kuma machine has to be
/// asked about the image it builds instead, because its rpmdb describes a
/// system this declaration does not govern.
///
/// The case this reads wrong is a kuma machine building for a *different*
/// machine, where the local rpmdb answers about the wrong system. Rare
/// enough to accept, and the output names which system answered.
fn update_source() -> updates::Source {
    if Path::new(state::BAKED_CONFIG).exists() {
        updates::Source::Machine
    } else {
        updates::Source::Image(DEFAULT_TAG.to_string())
    }
}

/// The lock diff's vocabulary, for a diff that hasn't happened yet.
fn print_moves(moved: &[updates::Move], source: &updates::Source) {
    let since = source.since();
    if moved.is_empty() {
        println!("Fedora's repos have nothing newer than {since}.");
        return;
    }
    println!(
        "{} newer versions in Fedora's repos than {since}:",
        say::counted(moved.len(), "package has", "packages have")
    );
    // Twice the lock diff's limit. That one summarizes a base bump, where
    // the count is the story; this one is read to decide whether to
    // update at all, and the package that decides it is often near the
    // bottom (a compositor, a shell tool) rather than in the CVEs.
    const SHOWN: usize = 20;
    for item in moved.iter().take(SHOWN) {
        let severity = match item.severity {
            Some(severity) => format!(" ({severity})"),
            None => String::new(),
        };
        println!("  {} {} → {}{}", item.name, item.from, item.to, severity);
    }
    if moved.len() > SHOWN {
        println!("  and {} more", moved.len() - SHOWN);
    }
    let security = updates::security_count(moved);
    if security == 0 {
        println!("None of them are security fixes.");
        return;
    }
    let by_severity: Vec<String> = updates::by_severity(moved)
        .values()
        .map(|(severity, n)| format!("{n} {severity}"))
        .collect();
    println!(
        "{} security {} ({}).",
        say::counted(security, "is a", "are"),
        if security == 1 { "fix" } else { "fixes" },
        by_severity.join(", ")
    );
}

fn print_lock_diff(moved: Option<&lock::LockDiff>) {
    let Some(moved) = moved else { return };
    if moved.is_empty() {
        println!("\nNothing changed: the same base and the same packages.");
        return;
    }
    println!();
    if moved.base_from != moved.base_to {
        println!("Base: {} → {}", short(&moved.base_from), short(&moved.base_to));
    } else {
        println!("Base: unchanged ({})", short(&moved.base_to));
    }
    const SHOWN: usize = 10;
    for (name, from, to) in moved.changed.iter().take(SHOWN) {
        println!("  {name} {from} → {to}");
    }
    if moved.changed.len() > SHOWN {
        println!("  and {} more", moved.changed.len() - SHOWN);
    }
    let counts = [
        (moved.changed.len(), "changed"),
        (moved.added.len(), "added"),
        (moved.removed.len(), "removed"),
    ];
    let summary: Vec<String> =
        counts.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
    if !summary.is_empty() {
        println!("Packages: {}.", say::and_list(&summary));
    }
}

pub(crate) fn short(digest: &str) -> String {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    format!("sha256:{}", &hex[..hex.len().min(12)])
}

fn lock_diff_json(moved: Option<&lock::LockDiff>) -> serde_json::Value {
    match moved {
        None => serde_json::Value::Null,
        Some(m) => serde_json::json!({
            "base": { "from": m.base_from, "to": m.base_to, "moved": m.base_from != m.base_to },
            "rpm": {
                "changed": m.changed.iter().map(|(name, from, to)| serde_json::json!({
                    "name": name, "from": from, "to": to,
                })).collect::<Vec<_>>(),
                "added": m.added,
                "removed": m.removed,
            },
        }),
    }
}

/// Run by `kuma-boot-titles.service`: once at boot, and again after
/// ostree rotates the deployments at shutdown, which is when the titles
/// actually go out of date.
///
/// Silent on a machine with nothing to fix. It runs on every boot of
/// every kuma machine, and a converger that narrates itself into the
/// journal on every boot is a converger whose one interesting line
/// nobody sees. Silent too where there is no menu to write to at all (a
/// container, a build, live media) rather than failing a unit that had
/// no work to do.
fn boot_titles() -> Result<()> {
    let entries = Path::new(bootentries::ENTRIES);
    if !entries.is_dir() {
        return Ok(());
    }
    // #59: the write's precondition has no owner in the boot graph —
    // boot.mount orders the mount and ostree-remount does not touch
    // /boot, and the road's delta lap hit EROFS exactly in that gap. A
    // machine with stale titles guarantees rw itself, bounded, before
    // the write; a machine with nothing to fix touches no mounts. The
    // refusal is loud by design: a title the filesystem will not hold
    // is a boot menu that lies about what it boots.
    if !bootentries::stale(entries, Path::new("/")).is_empty() {
        bootentries::ensure_writable().context("guaranteeing /boot is writable")?;
    }
    let moved =
        bootentries::apply(entries, Path::new("/")).context("rewriting the boot menu's titles")?;
    for retitle in &moved {
        println!("{}: {} → {}", retitle.name(), retitle.from, retitle.to);
    }
    Ok(())
}

/// Run by `kuma-flatpak-overrides.service` at boot, by its user-scope
/// twin at login, and by `kuma sync` on demand.
///
/// Silent when it changed nothing, like every other converger that runs
/// on every boot: the interesting line is the one nobody sees if each
/// boot prints three uninteresting ones.
fn flatpak_overrides(scope: config::Scope) -> Result<()> {
    // The user pass runs inside a systemd --user manager, which sets
    // HOME; the system pass never reads it. Neither is a place to guess:
    // an empty HOME would make the store a relative path and write one
    // person's permissions into whatever directory the command was run
    // from.
    let home = std::env::var("HOME").unwrap_or_default();
    if scope == config::Scope::User && home.is_empty() {
        bail!("HOME is unset, so there is no user store to converge");
    }
    let changed = overrides::converge_store(scope, Path::new("/"), Path::new(&home))
        .with_context(|| format!("converging {} flatpak overrides", scope.as_str()))?;
    for (app, what) in &changed {
        for id in &what.set {
            println!("{app}: set {}", id.replace('\t', " "));
        }
        for id in &what.removed {
            println!("{app}: removed {}", id.replace('\t', " "));
        }
    }
    Ok(())
}

/// The update's undo. bootc keeps the previous deployment around exactly
/// for this; the command is thin on purpose — verify there IS a rollback
/// target (so the failure is kuma-flavored, not bootc's), name what the
/// next boot lands on, and surface the one sharp edge: a staged-but-
/// never-booted deployment is discarded by the swap.
fn rollback(yes: bool, json: bool) -> Result<()> {
    if yes {
        require_bootc()?;
    }
    if !yes {
        response::Response::new()
            .dry_run()
            .field("would_run", "bootc rollback")
            .action(Action::new(
                "apply",
                "kuma rollback --yes",
                "goes back to the previous system on the next restart",
            ))
            .print(
                json,
                "kuma rollback would set this computer to start the previous system on the next restart. It runs:\n\n  sudo bootc rollback\n\nRunning kuma rollback again before you restart undoes it. A new system that's waiting for a restart, if there is one, is discarded.",
            );
        note_switcher_rollback();
        return Ok(());
    }
    let status = host_output(&["sudo", "bootc", "status", "--format", "json"]).context(
        "couldn't read the system's status from bootc (is this a kumaOS or bootc computer?)",
    )?;
    let status_json: serde_json::Value =
        serde_json::from_str(&status).context("cannot parse bootc status")?;
    let Some((target, staged)) = rollback_facts(&status_json) else {
        bail!("there's no previous system on this computer to go back to");
    };
    if staged {
        note("Discarding the new system that was waiting for a restart.\n");
    }
    run_host(&["sudo", "bootc", "rollback"])?;
    // The deployment stamp names the image we just rolled back FROM, and
    // the rollback target's podman image ID is unknowable here — drop the
    // stamp so the passwordless probe skips its freshness check; the next
    // doctor run rewrites it from the truth.
    let _ = host_output(&["sudo", "rm", "-f", state::DEPLOYED_ID_FILE]);
    let reboot = Action::new(
        "reboot",
        "sudo systemctl reboot",
        "restarts into the previous system now; kuma rollback again undoes this",
    );
    response::Response::new()
        .field("target", target.as_str())
        .field("staged_discarded", staged)
        .action(reboot)
        .print(json, &format!("\nThe next restart starts the previous system, {target}."));
    note_switcher_rollback();
    Ok(())
}

/// What going back past kumaUI 0.16.0 needs by hand (#168). That shell
/// writes its app switcher's keys into niri's local.kdl, and an older
/// one refuses the file: display settings stop saving and Alt+Tab
/// spawns a command it does not know. Only the kuma doing the rollback
/// can say so, since the older system's doctor has never heard of it.
/// Which kumaUI the previous system carries is not cheap to read, so
/// the note goes out whenever the blocks are there; a 0.16.0 or newer
/// shell writes them back at its next start.
const SWITCHER_ROLLBACK_NOTE: &str = "If the system you're going back to is kumaOS 45.12.0 or older, remove two blocks from ~/.config/niri/local.kdl before you restart: recent-windows, and the binds block that runs \"kuma-shell\" \"msg\" \"switcher\". Its desktop can't read them, so it would stop saving display settings and Alt+Tab would do nothing. A newer desktop adds them back by itself.";

/// What going back past kumaUI 0.19.0 needs by hand. That shell keeps
/// the names given to workspaces from the bar as `workspace` blocks in
/// niri's local.kdl, and an older one refuses the file the same way.
/// Unlike the switcher's keys, no shell writes these back: they are the
/// person's own names, so the note says they go.
const WORKSPACE_ROLLBACK_NOTE: &str = "If the system you're going back to is kumaOS 45.15.0 or older, remove the workspace blocks from ~/.config/niri/local.kdl before you restart. They hold the names you gave workspaces from the bar, and its desktop can't read them, so it would stop saving display settings. You can name the workspaces again after a later update.";

/// Prints the notes above that apply, on both of rollback's paths.
fn note_switcher_rollback() {
    for text in rollback_notes() {
        note(&format!("\n{text}"));
    }
}

fn rollback_notes() -> Vec<&'static str> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let path = Path::new(&home).join(".config/niri/local.kdl");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    if has_switcher_blocks(&text) {
        notes.push(SWITCHER_ROLLBACK_NOTE);
    }
    if has_workspace_blocks(&text) {
        notes.push(WORKSPACE_ROLLBACK_NOTE);
    }
    notes
}

/// Whether a local.kdl carries the `workspace` blocks kuma-shell writes
/// from kumaUI 0.19.0 on, one per workspace named from the bar.
fn has_workspace_blocks(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("workspace \""))
}

/// Whether a local.kdl carries the switcher blocks kuma-shell writes
/// from kumaUI 0.16.0 on.
fn has_switcher_blocks(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        line.starts_with("recent-windows") || line.contains("\"kuma-shell\" \"msg\" \"switcher\"")
    })
}

/// What a rollback would land on, from `bootc status --format json`: the
/// rollback slot's image (digest-pinned when possible — the tag alone is
/// ambiguous, since booted and rollback usually share it), plus whether a
/// staged deployment would be discarded. None when there is no rollback
/// deployment to land on.
fn rollback_facts(json: &serde_json::Value) -> Option<(String, bool)> {
    let deps = deployment::Deployments::from_status_json(json);
    let rollback = deps.rollback.as_ref()?;
    let image = rollback.image.as_deref().unwrap_or("the previous deployment");
    let digest = rollback.digest.as_deref().unwrap_or("");
    let target = match digest.strip_prefix("sha256:") {
        Some(d) if d.len() >= 12 => format!("{image} ({})", &d[..12]),
        _ => image.to_string(),
    };
    Some((target, deps.staged.is_some()))
}

/// The systemctl calls a sync makes, in the order they must run, each
/// with whether the sync depends on it.
///
/// reset-failed comes first because a unit that spent its start limit
/// refuses `systemctl start` outright, and that is the exact state this
/// verb exists to leave. A converger that fails often enough burns
/// StartLimitBurst, doctor grades it Fail and prints `kuma sync` as the
/// fix, and without this the prescribed fix was refused by systemd
/// rather than run: the tool told a person to do something that could
/// not work until they knew to reset-failed by hand first.
fn convergence_calls(units: &[&str]) -> Vec<(Vec<String>, bool)> {
    [("reset-failed", false), ("start", true)]
        .iter()
        .map(|(verb, must_succeed)| {
            let mut call: Vec<String> =
                ["sudo", "systemctl", verb].iter().map(|s| s.to_string()).collect();
            call.extend(units.iter().map(|u| u.to_string()));
            (call, *must_succeed)
        })
        .collect()
}

/// On-demand convergence: start the same units boot and the daily timer
/// run, so there stays exactly one convergence path. systemctl blocks
/// until each oneshot finishes, so success here means converged.
/// The document `sync` prints, both from the nothing-to-converge early
/// return and from the full run. One builder rather than two, so the
/// two paths cannot disagree about the shape: an agent reading either
/// gets `converged`, whether the baked declaration is behind, and the
/// actions.
fn sync_response(
    converged: Vec<String>,
    baked_behind: bool,
    actions: &[Action],
) -> response::Response {
    response::Response::new()
        .field("converged", converged)
        .field("baked_declaration_behind", baked_behind)
        .actions(actions)
}

/// The authority answer, one axis at a time: the list convergence
/// follows and the declaration it came from. The plain form is the
/// converger's own input — one entry per line, no header, no prose —
/// and the JSON form is the same answer for a caller that wants to
/// know whose list it is, not just what it says.
fn print_governs(axis: state::Axis, json: bool) -> Result<()> {
    let g = state::governing(axis)?;
    if json {
        println!(
            "{}",
            serde_json::json!({
                "axis": axis.key(),
                "governs": g.source.as_str(),
                "declaration": g.path.display().to_string(),
                "list": g.list,
            })
        );
        return Ok(());
    }
    for item in g.list {
        println!("{item}");
    }
    Ok(())
}

fn sync(declared: Option<&Config>, json: bool) -> Result<()> {
    let mut units: Vec<&str> = Vec::new();
    if Path::new(state::BAKED_NOSTR_PRESET).exists() {
        // The layer ships in every image, so this is true on every kuma
        // machine: an on-demand sync applies the baked preset now, the
        // same convergence the boot unit runs — the road for a delta's
        // enable/disable to reach a running machine without waiting for
        // the next boot.
        units.push("kuma-nostr-preset.service");
    }
    if Path::new(state::BAKED_FLATPAKS).exists() {
        units.push("kuma-flatpak-sync.service");
    }
    if Path::new(state::BAKED_BREWS).exists() {
        units.push("kuma-brew-sync.service");
    }
    if Path::new(state::BAKED_OVERRIDES).exists() {
        units.push("kuma-flatpak-overrides.service");
    }
    if units.is_empty() {
        // Three different truths hide behind "nothing to start" — name the
        // one that holds here, with its next move.
        if Path::new("/usr/lib/kuma").is_dir() {
            // Nothing declared to converge is a terminal like in-sync: no
            // forward move, but the JSON still carries the actions key so
            // an agent sees the same shape every mutating verb promises,
            // and `baked_declaration_behind` beside it, because a behind
            // baked declaration is true here exactly as it is on a full
            // run.
            let behind =
                declared.is_some_and(|c| crate::inspect::baked_is_behind(c, Path::new("/")));
            sync_response(Vec::new(), behind, &[]).print(
                json,
                "Nothing to sync: this system's kuma.toml lists no Flatpak apps or Homebrew tools.",
            );
            return Ok(());
        }
        if Path::new("/run/ostree-booted").exists() {
            bail!("this computer isn't running kumaOS; kuma build and then kuma switch can move it to kumaOS");
        }
        bail!("this computer isn't running kumaOS, so there's nothing to sync; kuma vm starts kumaOS in a virtual machine");
    }
    // The authority probe, before "Converged" is said: the convergers
    // ask the same question this verb is about to answer for them, and
    // a local declaration that does not parse fails HERE — a refusal a
    // caller can read — instead of starting units that all fail and a
    // summary that said the opposite.
    for axis in [state::Axis::Flatpak, state::Axis::Brew] {
        if let Err(err) = state::governing(axis) {
            bail!("kuma can't tell which kuma.toml decides this computer's {}: {err}", axis.key());
        }
    }
    for (call, must_succeed) in convergence_calls(&units) {
        let args: Vec<&str> = call.iter().map(String::as_str).collect();
        if must_succeed {
            run_host(&args)?;
        } else {
            let _ = run_host(&args);
        }
    }
    // The user store's converger cannot be started with sudo: it runs in
    // the caller's own systemd manager, which is the entire reason it is
    // a second unit rather than a second ExecStart. Best effort, because
    // a machine converging from a console with no session has no user
    // manager to talk to, and that is not a failed sync.
    let mut converged: Vec<String> = units.iter().map(|u| u.to_string()).collect();
    if Path::new("/usr/lib/systemd/user/kuma-flatpak-overrides.service").exists()
        && run_host(&["systemctl", "--user", "start", "kuma-flatpak-overrides.service"]).is_ok()
    {
        converged.push("kuma-flatpak-overrides.service (user)".to_string());
    }
    // What sync converges to is the machine's own declaration where it
    // speaks, and the image's baked list where it does not — the ruling
    // the nano incident produced. What still needs a build is exactly
    // the rest: the overrides stores (still read from the image), and
    // an axis this declaration names while the machine's local road
    // does not govern it.
    let behind = declared.is_some_and(|c| crate::inspect::baked_is_behind(c, Path::new("/")));
    let mut actions = Vec::new();
    if behind {
        actions.push(Action::new(
            "build",
            "kuma build",
            "builds a new system with the changes the running one doesn't have yet",
        ));
    }
    actions.push(Action::new(
        "diff",
        "kuma diff",
        if behind {
            "shows what's still waiting for a build"
        } else {
            "shows whether this computer now matches kuma.toml"
        },
    ));
    let synced: Vec<&str> = converged
        .iter()
        .map(|unit| match unit.as_str() {
            "kuma-user-sync.service" => "your account settings",
            "kuma-nostr-preset.service" => "Nostr settings",
            "kuma-flatpak-sync.service" => "Flatpak apps",
            "kuma-brew-sync.service" => "Homebrew tools",
            "kuma-flatpak-overrides.service" => "Flatpak permissions",
            "kuma-flatpak-overrides.service (user)" => "your own Flatpak permissions",
            other => other,
        })
        .collect();
    let mut prose = format!("Synced {}.", say::and_list(&synced));
    if behind {
        prose.push_str(
            "\n\nSome changes in kuma.toml still need a build first: Flatpak permissions the running system doesn't have, and anything this file lists that the running system's kuma.toml doesn't.",
        );
    }
    sync_response(converged, behind, &actions).print(json, &prose);
    Ok(())
}
/// Two kinds of leftovers accumulate in podman storage. Every rebuild
/// Where the removed menu kept its launch counts.
///
/// Its own path under the cache dir, not a location anybody chose, which
/// is what makes it kuma's to delete rather than the person's to keep.
fn menu_cache_path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join("kuma").join("menu-apps"))
}

/// strands the previous image as a dangling <none>; worse, an interrupted
/// build abandons its buildah "working container", which pins its layers
/// while being invisible to `podman images` — one was found holding 68 GB.
/// `kuma build` self-cleans its own label; this reclaims the rest of
/// kuma's own leftovers (only images and build containers carrying
/// kuma's label, #161), including composed-base content tags the
/// declaration no longer uses.
fn clean(config_path: &Path, json: bool) -> Result<()> {
    // Held rather than printed as it goes, so the same run can render as
    // text or as one JSON document. Progress chatter from host::note
    // already routes to stderr in JSON mode.
    let tell = |line: String| {
        if !json {
            println!("{line}");
        }
    };
    // An in-flight build's working container looks identical to an
    // abandoned one — don't yank the layers out from under it. The [ ]
    // keeps the pattern from matching kuma's own pgrep invocation.
    if host_output(&["pgrep", "-f", "podman[ ].*build|^buildah"]).is_ok() {
        bail!("a build appears to be running; retry when it finishes");
    }
    let before = avail_bytes();

    // Only kuma's own (#161): other programs' build containers aren't
    // kuma's to remove.
    let abandoned = leftovers::abandoned().unwrap_or_default();
    if !abandoned.is_empty() {
        let mut args = vec!["podman", "rm", "--force"];
        args.extend(abandoned.iter().map(String::as_str));
        host_output(&args)?; // capture the ID-per-line chatter
        tell(format!(
            "Removed {}.",
            say::counted(
                abandoned.len(),
                "abandoned build container",
                "abandoned build containers"
            )
        ));
    }

    let pruned = prune_dangling(&leftovers::prune_command(false))?;
    if pruned > 0 {
        tell(format!("Removed {}.", say::counted(pruned, "unused image", "unused images")));
    }

    // Where the doctor's stranded count and this prune disagree: a
    // dangling image a container still holds is skipped by `prune -f`
    // (it won't take an image out from under a container, even a
    // stopped one), so without this the doctor warns "1 stranded build
    // image" while `kuma clean` answers "Nothing to reclaim" — both
    // telling the truth, together a lie. Naming the holder turns the
    // finding into a road; deleting the container stays the holder's
    // owner's call.
    let held: Vec<(String, Vec<String>)> = leftovers::dangling()
        .unwrap_or_default()
        .iter()
        .filter_map(|id| {
            let holders = host_output(&[
                "podman",
                "ps",
                "-a",
                "--filter",
                &format!("ancestor={id}"),
                "--format",
                "{{.Names}}",
            ])
            .ok()?;
            let holders: Vec<String> =
                holders.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
            (!holders.is_empty()).then(|| (id.to_string(), holders))
        })
        .collect();
    if !held.is_empty() {
        tell(format!(
            "Kept {} that containers still use; remove the containers to free them: {}",
            say::counted(held.len(), "unused image", "unused images"),
            held.iter()
                .map(|(id, by)| format!("{id} (held by {})", by.join(", ")))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // Composed bases are tagged, so dangling-pruning never reclaims
    // them, and every base manifest edit strands the previous content
    // tag (~1 GB each). Live means: the tag the current declaration
    // composes to, plus whatever its lock records. Without a readable
    // declaration there is no telling live from stale, so none go.
    let mut base_pruned = 0;
    if let Ok(config) = Config::load(config_path) {
        let mut keep = vec![compose::content_tag(&config)];
        if let Some(lock) = lock::for_config(config_path) {
            keep.push(lock.base.reference);
        }
        let listed = host_output_any(&[
            "podman",
            "images",
            "--format",
            "{{.Repository}}:{{.Tag}}",
            "--filter",
            "reference=localhost/kuma-base",
        ])
        .unwrap_or_default();
        for tag in stale_base_tags(&listed, &keep) {
            if host_output(&["podman", "rmi", &tag]).is_ok() {
                base_pruned += 1;
            }
        }
        if base_pruned > 0 {
            tell(format!(
                "Removed {}.",
                say::counted(base_pruned, "old system base", "old system bases")
            ));
        }
    }

    // The live ISO's root filesystem is built under a tag of its own,
    // which `iso` calls disposable where it defines it: it exists
    // between two podman calls and is worth nothing once the ISO is
    // written. Nothing reclaimed it, so a 4 GB image sat in storage until
    // somebody went looking for space.
    //
    // Unconditional, unlike the composed bases. A base tag has to be told
    // from the live one the declaration still composes to; this one has
    // no live version to confuse it with, only a leftover.
    let live_pruned = host_output(&["podman", "rmi", LIVE_TAG]).is_ok();
    if live_pruned {
        tell("Removed the image left from making installer media.".to_string());
    }

    // `kuma switch` copies each image into root storage, where the same
    // stranding happens. Only on a bootc machine — elsewhere root storage
    // isn't part of kuma's flow. bootc's own image store is untouched.
    let mut root_pruned = 0;
    if Path::new("/run/ostree-booted").exists() {
        match prune_dangling(&leftovers::prune_command(true)) {
            Ok(n) if n > 0 => {
                root_pruned = n;
                tell(format!(
                    "Removed {} from root's storage.",
                    say::counted(n, "unused image", "unused images")
                ));
            }
            Ok(_) => {}
            Err(_) => tell("Skipped root's storage, because sudo was declined.".to_string()),
        }
    }

    // The menu ranked applications by how often they were launched and
    // kept the counts here. The menu is gone; the file is not, because
    // it sits in every existing niri user's home and convergence does
    // not reach into home ([[kuma-cleanup-conventions]]: what kuma left
    // behind is kuma's to reclaim, what a person put there is not).
    // Kilobytes, and unread by anything that ships.
    let mut menu_cache_removed = false;
    if let Some(cache) = menu_cache_path() {
        if cache.exists() && std::fs::remove_file(&cache).is_ok() {
            menu_cache_removed = true;
            tell(format!("Removed {} (the old menu's launch counts).", cache.display()));
        }
    }

    let nothing = abandoned.is_empty()
        && pruned == 0
        && held.is_empty()
        && base_pruned == 0
        && !live_pruned
        && root_pruned == 0
        && !menu_cache_removed;
    let freed = match (before, avail_bytes()) {
        (Some(before), Some(after)) if after > before => Some(after - before),
        _ => None,
    };
    // `say` holds the text back until the document is decided, so this
    // prints after the gathering it describes rather than interleaved
    // with it — the same discipline JSON mode gets from one document.
    if json {
        clean_response(
            abandoned.len(),
            pruned,
            base_pruned,
            live_pruned,
            root_pruned,
            menu_cache_removed,
            freed,
        )
        .field("images_held", held_json(&held))
        .print(json, "");
    } else if nothing {
        println!("Nothing to clean up.");
    } else if let Some(freed) = freed {
        println!("Freed {}.", human_size(freed));
    }
    Ok(())
}

fn prune_dangling(cmd: &[&str]) -> Result<usize> {
    Ok(host_output(cmd)?.lines().filter(|l| !l.trim().is_empty()).count())
}

/// The stranded images `clean` left, and the containers to remove first.
/// Without these, a caller is told nothing is left that doctor still
/// warns about.
fn held_json(held: &[(String, Vec<String>)]) -> Vec<Value> {
    held.iter().map(|(id, by)| serde_json::json!({ "id": id, "held_by": by })).collect()
}

/// The document `clean` prints. Assembled apart from the print so the
/// shape tests can hold its exact keys without podman storage to
/// reclaim.
#[allow(clippy::too_many_arguments)]
fn clean_response(
    containers_removed: usize,
    images_pruned: usize,
    base_images_pruned: usize,
    live_image_pruned: bool,
    root_images_pruned: usize,
    menu_cache_removed: bool,
    freed_bytes: Option<u64>,
) -> response::Response {
    response::Response::new()
        .field("containers_removed", containers_removed)
        .field("images_pruned", images_pruned)
        .field("base_images_pruned", base_images_pruned)
        .field("live_image_pruned", live_image_pruned)
        .field("root_images_pruned", root_images_pruned)
        .field("menu_cache_removed", menu_cache_removed)
        .field("freed_bytes", freed_bytes)
}

/// Which of podman's listed references are stale composed bases: shaped
/// like a tag kuma minted, and not in the live set. Pure set arithmetic
/// so the deletion policy is testable without a podman.
fn stale_base_tags(listed: &str, keep: &[String]) -> Vec<String> {
    listed
        .lines()
        .map(str::trim)
        .filter(|t| compose::is_content_tag(t) && !keep.iter().any(|k| k == t))
        .map(str::to_string)
        .collect()
}

/// Free space on the filesystem holding the user's podman storage.
fn avail_bytes() -> Option<u64> {
    let home = std::env::var("HOME").ok()?;
    let out = host_output(&["df", "--output=avail", "-B1", &home]).ok()?;
    out.lines().nth(1)?.trim().parse().ok()
}

fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GiB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.0} MiB", b as f64 / (1u64 << 20) as f64),
        b => format!("{b} bytes"),
    }
}

fn vm(tag: &str, output: &Path, no_run: bool, rebuild: bool, apply: bool) -> Result<()> {
    if apply {
        return vm_apply(tag);
    }
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;
    let output = std::fs::canonicalize(output)?;
    let mut disk = vm_disk(&output);

    if !disk.exists() || rebuild {
        disk = build_disk(tag, &output)?;
    } else {
        println!("Using the existing disk {} (--rebuild makes a new one).", disk.display());
        // A silently stale disk once cost an hour of "where's my theme":
        // the image had the changes, the reused disk predated them.
        let stamped = std::fs::read_to_string(output.join("image-id")).unwrap_or_default();
        let current = image_id(tag).unwrap_or_default();
        if !current.is_empty() && stamped.trim() != current {
            println!(
                "Warning: {tag} is newer than this disk, so it doesn't have your latest changes. Run kuma vm --rebuild to include them."
            );
        }
    }

    if no_run {
        println!("The disk is ready: {}", disk.display());
        println!(
            "Start it later with kuma vm{} --output {}, or open it in GNOME Boxes or virt-manager.",
            state::tag_flag(tag),
            state::shell_quote(path_str(&output)?)
        );
        return Ok(());
    }
    boot_disk(&disk, &output)
}

/// Where `kuma vm` keeps its disk. Not `disk.raw` beside the folder:
/// up to 45.8.0 that was scratch, and a build that failed left half a
/// disk there, next to a qcow2 that still worked.
const VM_DISK: &str = "raw/disk.raw";

/// Where 45.8.0 and earlier kept it, converted with a qemu-img that
/// nothing else needed and Fedora's qemu-kvm does not bring.
const OLD_VM_DISK: &str = "qcow2/disk.qcow2";

/// The disk to boot. One made by an older kuma is somebody's running
/// VM, so it stays in use until `--rebuild` replaces it.
fn vm_disk(output: &Path) -> PathBuf {
    let (disk, old) = (output.join(VM_DISK), output.join(OLD_VM_DISK));
    if !disk.exists() && old.exists() {
        return old;
    }
    disk
}

/// What qemu is told about a disk. The format is named because qemu
/// otherwise guesses it from what the guest wrote, warns about that,
/// and stops the guest writing to the first sector.
fn vm_drive(disk: &Path) -> Result<String> {
    let format = if disk.ends_with(OLD_VM_DISK) { "qcow2" } else { "raw" };
    Ok(format!("file={},if=virtio,format={format}", path_str(disk)?))
}

fn build_disk(tag: &str, output: &Path) -> Result<PathBuf> {
    // No lock record here: disk builds run as the invoking user, whose
    // store the probe reads anyway.
    let local_id = sync_image_to_root(tag, None)?;
    // One read of the baked declaration answers both questions it is
    // asked here: the hash the provenance record carries, and the shell
    // the convenience account gets. Two `podman run`s over a multi-GB
    // image was the same bytes twice, at seconds a container.
    //
    // Through the seam rather than a private spawn: this is the one
    // podman call that did not escape the container kuma itself runs
    // in, so inside one it never found the tag and the shell fell back
    // to silence — and its every failure being None is exactly why
    // nobody could tell.
    let baked = host_output(&[
        "podman",
        "run",
        "--rm",
        "--entrypoint",
        "",
        tag,
        "cat",
        "/usr/lib/kuma/kuma.toml",
    ])
    .ok();
    let declaration = baked.as_ref().map(|bytes| {
        use sha2::{Digest, Sha256};
        format!(
            "sha256:{}",
            Sha256::digest(bytes.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>()
        )
    });
    // What bib used to bake and the installer now answers for: a
    // convenience account on the console — name and password kuma,
    // wheel so it can escalate, the image's shell so a declaration
    // saying fish gets fish — and the key that lets this machine reach
    // the disk it built. The declared [user] is a hardware story and
    // stays out of it: disks are not published artifacts, and the smoke
    // test and `kuma vm --apply` both speak to this account by name.
    let account = install::Account {
        name: "kuma".to_string(),
        password_hash: hash_password("kuma")?,
        groups: vec!["wheel".to_string()],
        shell: baked.as_deref().and_then(baked_shell),
    };
    let ssh_key = vm_ssh_key(output);
    let missing = partition::missing_tools(partition::REQUIRED_TOOLS, partition::TOOL_DIRS);
    if !missing.is_empty() {
        bail!(
            "can't make a disk: {} missing\n  {}\n\n\
             kuma uses them to partition and format the disk.",
            if missing.len() == 1 { "a tool is" } else { "tools are" },
            missing.join("\n  ")
        );
    }
    // Sparse, so the host pays nothing up front — the same deal the bib
    // qcow2 had. Scratch until the install is done, so half a disk is
    // never booted. The size is VM_DISK_BYTES, and the root takes what the
    // disk has left over.
    let raw = output.join("disk.raw");
    let raw_bytes = VM_DISK_BYTES;
    let layout = partition::plan(raw_bytes, false, &partition::Sizes::DEFAULT)?;
    std::fs::File::create(&raw)
        .with_context(|| format!("cannot create {}", raw.display()))?
        .set_len(raw_bytes)
        .with_context(|| format!("cannot size {}", raw.display()))?;
    let mut root = host::for_root()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let provenance = install::Provenance {
        kuma: VERSION.to_string(),
        installed_at: kuma::rfc3339(now),
        declaration,
        base: None,
        // The vm-disk road has no lock: the image was already built, and
        // its own stamp (/usr/lib/kuma/base-from) is the authority on
        // what it FROM'd. Nothing here grades on the absence.
        base_ref: None,
        image: tag.to_string(),
        image_digest: Some(local_id.clone()),
        media: "vm disk".to_string(),
    };
    root.file("kuma-install", &provenance.to_json())?;
    run_install(
        &mut root,
        &raw,
        tag,
        Source { updates: tag, local_origin: false, carried: None },
        &account,
        install::DEFAULT_HOSTNAME,
        ssh_key.as_deref(),
        false,
        None,
        None,
        &layout,
        None,
        &partition::Settings::default(),
        None,
    )?;
    let disk = output.join(VM_DISK);
    std::fs::create_dir_all(output.join("raw"))
        .with_context(|| format!("cannot create {}", output.join("raw").display()))?;
    std::fs::rename(&raw, &disk)
        .with_context(|| format!("cannot move the new disk to {}", disk.display()))?;
    // Only now: until here the old disk was the one that worked.
    std::fs::remove_file(output.join(OLD_VM_DISK)).ok();
    // Stamp which image this disk came from, so a later `kuma vm` can
    // warn when the image has moved on and the disk is silently stale.
    std::fs::write(output.join("image-id"), &local_id)?;
    Ok(disk)
}

/// The shared half of every install: the account, hostname and install
/// script written through the root runner, and the script run against
/// the target. `kuma install` wraps this with its interview and its
/// objections; `kuma vm` calls it directly with the fixed answers a
/// disk for this machine implies — no encryption, no swapfile, the
/// default partition sizes, no restore.
///
/// The layout is the caller's, the one it checked and showed, and not
/// planned again here. It once was, from the size `stat` gives, which
/// is 0 for every block device: 44.2.0 to 45.8.0 could install onto a
/// disk image and never onto a disk.
/// Where an install's image comes from, and where the machine it makes
/// updates from.
struct Source<'a> {
    /// What the installed machine records as its origin.
    updates: &'a str,
    /// The origin names local storage, as on a machine `kuma switch`
    /// moved onto its own build, rather than a registry.
    local_origin: bool,
    /// The restore pack to rebuild the image from the live root with,
    /// instead of pulling it. See `liveiso::RESTORE_PACK`.
    carried: Option<&'a Path>,
}

#[allow(clippy::too_many_arguments)]
fn run_install(
    root: &mut host::ForRoot,
    disk: &Path,
    image: &str,
    source: Source,
    account: &install::Account,
    hostname: &str,
    ssh_key: Option<&str>,
    encrypt: bool,
    passphrase: Option<&str>,
    swap_mib: Option<u64>,
    layout: &[partition::Partition],
    restore: Option<&str>,
    settings: &partition::Settings,
    answers: Option<&install::Answers>,
) -> Result<()> {
    root.credential("kuma-user", &install::user_file(account, ssh_key))?;
    root.file("kuma-hostname", &format!("{hostname}\n"))?;
    let mut containerfile = install::install_containerfile(image, account, restore);
    if source.carried.is_some() {
        containerfile.push_str(&install::media_initramfs());
    }
    // The new machine's kuma.toml (#176). `kuma vm` installs a disk for
    // a declaration that already exists, so it passes none.
    if let Some(answers) = answers {
        root.file("kuma-answers", &serde_json::to_string(answers)?)?;
        root.file("kuma-account", &format!("{}\n", answers.user))?;
        let kuma = std::env::current_exe().context("cannot locate the running kuma")?;
        std::fs::copy(&kuma, root.path().join("kuma-installer"))
            .context("cannot stage this kuma for the install")?;
        containerfile.push_str(install::FIRST_DECLARATION_LAYER);
    }
    root.file("Containerfile", &containerfile)?;
    let script =
        root.file("install", &partition::install_script(layout, encrypt, swap_mib, settings))?;
    note("Partitioning, formatting and installing (this destroys the target)...");
    let disk_str = path_str(disk)?;
    let ctx = path_str(root.path())?;
    let transport = if source.local_origin { "containers-storage" } else { "registry" };
    let carried = match source.carried {
        Some(dir) => path_str(dir)?,
        None => "",
    };
    let args = [disk_str, ctx, source.updates, transport, carried];
    match passphrase {
        Some(passphrase) => root.run_stdin(&script, &args, &format!("{passphrase}\n"))?,
        None => root.run(&script, &args)?,
    }
    Ok(())
}

/// What the plan prints, gathered rather than passed as eight
/// positional arguments: this is a description of a disk about to be
/// destroyed, and telling two `bool`s apart by position is a poor way to
/// get one right.
struct PlanView<'a> {
    disk: &'a Path,
    to_file: bool,
    image: &'a str,
    local: bool,
    /// Installed from the live media itself rather than pulled.
    from_media: bool,
    updates: &'a str,
    encrypt: bool,
    /// The swapfile, if one was asked for, and what is worth saying
    /// about it. Carried as the rendered lines rather than a size,
    /// because what the plan has to show is the size *and* the hazard,
    /// and the hazard depends on encryption rather than on the number.
    swap: Option<(u64, Vec<String>)>,
    layout: &'a [partition::Partition],
    sizes: &'a partition::Sizes,
    disk_mib: u64,
}

/// The plan a person reads before agreeing to lose a disk. Separate from
/// `install` so that "print this only for a human" is one condition
/// rather than a `!json` on every line.
fn print_install_plan(view: &PlanView) {
    println!("kuma install would do this:\n");
    // "file", not "image": the line under it is the container image,
    // and two rows labelled the same thing in a plan somebody reads
    // before destroying something is a poor place to save a word.
    println!(
        "  {}  {}  (everything {} it is erased)",
        if view.to_file { "File        " } else { "Disk        " },
        view.disk.display(),
        if view.to_file { "in" } else { "on" }
    );
    println!(
        "  System        {}  ({})",
        view.image,
        if view.from_media {
            "from this installer"
        } else if view.local {
            "already on this computer"
        } else {
            "downloaded when you confirm"
        }
    );
    println!("  Updates from  {}", view.updates);
    // Shown in full because none of it can be changed afterwards, and
    // because btrfs is load-bearing rather than taste: `[snapshots]` is
    // btrfs-only, so a machine installed on anything else could never
    // use a feature kuma ships.
    println!("  Encryption    {}", if view.encrypt { "on" } else { "off" });
    println!("  Partitions    (btrfs, which snapshots need)");
    for part in view.layout {
        println!(
            "                {:<10} {:>5}  {}",
            part.label,
            part.size_text(view.disk_mib, view.sizes),
            part.purpose
        );
    }
    // Under the layout because that is what it comes out of: the
    // swapfile is not a partition, it is a file on the root one, and
    // showing it as a fourth row would say the disk has a shape it does
    // not have.
    if let Some((mib, warnings)) = &view.swap {
        println!("  Hibernation   on, using a {} swap file", hibernate::size_words(*mib));
        for warning in warnings {
            println!("                {warning}");
        }
    }
}

/// Everything somebody chose, for the last question to be about.
struct Summary<'a> {
    disk: &'a Path,
    /// Its size and model, which is how people know their disks apart.
    about: String,
    image: &'a str,
    updates: &'a str,
    encrypt: bool,
    swap: Option<&'a (u64, Vec<String>)>,
    keymap: Option<&'a str>,
    account: &'a install::Account,
    hostname: &'a str,
    timezone: Option<&'a str>,
    language: String,
    input_methods: String,
    browser: &'a str,
    wifi: Option<&'a str>,
    restore: Option<&'a Path>,
    restore_host: Option<&'a str>,
}

/// On stderr with the questions, so `--json --yes` keeps its stdout.
fn print_install_summary(view: &Summary) {
    let row = |name: &str, value: &str| eprintln!("  {name:<14}{value}");
    eprintln!("\nReady to install:\n");
    let about = view.about.split_whitespace().collect::<Vec<_>>().join(" ");
    row("Disk", &format!("{}  ({about})", view.disk.display()));
    row("System", view.image);
    if view.updates != view.image {
        row("Updates from", view.updates);
    }
    if let Some(keymap) = view.keymap {
        row("Keyboard", keymap::offered_name(keymap).unwrap_or(keymap));
    }
    row("Encryption", if view.encrypt { "on" } else { "off" });
    match view.swap {
        Some((mib, warnings)) => {
            row("Hibernation", &format!("on, using {}", hibernate::size_words(*mib)));
            for warning in warnings {
                row("", warning);
            }
        }
        None => row("Hibernation", "off"),
    }
    row("Username", &view.account.name);
    row("Computer name", view.hostname);
    row("Time zone", view.timezone.unwrap_or("not set (UTC, unless the system sets one)"));
    row("Language", &view.language);
    row("Typing", &view.input_methods);
    row("Web browser", view.browser);
    if let Some(name) = view.wifi {
        row("Keep Wi-Fi", name);
    }
    if let Some(path) = view.restore {
        row("Restore from", &path.display().to_string());
        row("Backup of", view.restore_host.unwrap_or("the only computer there"));
    }
    eprintln!("\nEverything on {} will be erased. This can't be undone.", view.disk.display());
}

/// Ask which keyboard, and make sure it is what is being typed on.
///
/// On live media the session is switched to it first. Choosing one
/// layout and typing a hidden passphrase in another is the lockout this
/// question is here to prevent. Anywhere else the session is somebody's
/// own and is left alone, and the check shows whether the two agree.
fn choose_keymap(flag: Option<&str>) -> Result<String> {
    let live = Path::new(liveiso::LIVE_MARKER).exists();
    let layers = keymap::Layers::read();
    let mut current = layers.chosen.or(layers.vconsole).unwrap_or_else(|| "us".to_string());
    let mut given = flag.map(str::to_string);
    loop {
        let picked = match given.take() {
            Some(layout) => layout,
            None => install::ask_keymap(&current)?,
        };
        if live && picked != current {
            let kuma = std::env::current_exe().context("cannot locate the running kuma")?;
            if let Err(why) =
                host_output(&["sudo", path_str(&kuma)?, "keymap", "apply", picked.as_str()])
            {
                note(&format!("Could not switch this session's keyboard: {why:#}"));
            }
            current = picked.clone();
        }
        // Live media starts in US, so only there can US go unchecked.
        if (live && picked == "us") || install::keyboard_types_right()? {
            return Ok(picked);
        }
        eprintln!(
            "\nPick the one that matches your keyboard. If you already did, press Ctrl+C, \
             change it\nin this session's settings, and run kuma install again."
        );
    }
}

/// What this machine's kernel says about hibernating at all, as the
/// warning it deserves, or None when there is nothing to say.
///
/// Silent when `/sys/power/state` cannot be read, the same way the
/// encryption check is silent when it cannot tell: a question that could
/// not be asked is not an answer, and warning about a kernel this could
/// not reach would be inventing news.
fn lockdown_warning_here() -> Option<String> {
    let power_state = std::fs::read_to_string("/sys/power/state").ok()?;
    let lockdown = std::fs::read_to_string("/sys/kernel/security/lockdown").ok();
    hibernate::lockdown_warning(
        hibernate::kernel_allows_hibernation(&power_state),
        lockdown.as_deref().and_then(hibernate::active_lockdown).as_deref(),
    )
}

/// Set hibernate up on a machine that is already running, or take it
/// away again.
///
/// The installer asks the same question at the one moment it is cheapest
/// to answer, before anything is on the disk. This verb exists because
/// that moment passes: a machine installed before this shipped, or by
/// somebody who said no, would otherwise have reinstalling as its only
/// route to hibernate, and reinstalling is not a fix for a feature.
///
/// It is also the repair. A swapfile whose offset no longer matches the
/// kernel arguments is the failure this whole feature has to avoid, and
/// running this on a machine that already has a usable file changes only
/// the arguments: the file is left exactly where it is, because moving
/// it is what created the problem.
/// The documents `hibernate` prints for its two previews: enabling or
/// repairing, and taking it away. Assembled apart from the prints so
/// the shape tests can hold their exact keys without a swapfile to
/// read, which is a machine's to have.
fn hibernate_preview_response(
    repairing: bool,
    swap_mib: u64,
    device: String,
    warnings: Vec<String>,
    action: Action,
) -> response::Response {
    response::Response::new()
        .dry_run()
        .field("repairing", repairing)
        .field("swap_mib", swap_mib)
        .field("device", device)
        .field("warnings", warnings)
        .action(action)
}

fn hibernate_off_response(
    swapfile: bool,
    fstab_lines: bool,
    kargs: bool,
    lid: bool,
    action: Action,
) -> response::Response {
    response::Response::new()
        .dry_run()
        .field("swapfile", swapfile)
        .field("fstab_lines", fstab_lines)
        .field("kargs", kargs)
        .field("lid", lid)
        .action(action)
}

fn hibernate_cmd(size: Option<String>, off: bool, yes: bool, json: bool) -> Result<()> {
    let status = hibernate::probe();
    // /sysroot on a booted ostree deployment, / anywhere else, and the
    // mapper rather than the partition when the disk is encrypted: the
    // swapfile lives on the filesystem, which is inside the container.
    let source = host_output(&["findmnt", "-no", "SOURCE", "/sysroot"])
        .or_else(|_| host_output(&["findmnt", "-no", "SOURCE", "/"]))
        .unwrap_or_default();
    let device = inspect::root_device(&source).to_string();
    if device.is_empty() {
        bail!("kuma can't tell which disk holds the system, so there's nowhere to put a swap file");
    }
    // The next boot's arguments, because those are what rpm-ostree
    // edits. /proc/cmdline is this boot's, and after a change with no
    // reboot they differ: turning hibernate on and off again read the
    // old ones, found nothing to remove, and left the next boot told to
    // resume from a file that was gone.
    let cmdline = host_output(&["rpm-ostree", "kargs"])
        .or_else(|_| std::fs::read_to_string("/proc/cmdline"))
        .context("cannot read the kernel arguments")?;

    if off {
        return hibernate_off(&device, &cmdline, &status, yes, json);
    }

    // A file that is already there is never remade. Growing a swapfile
    // means allocating a different one, which moves the offset, and an
    // offset that moved is the one failure mode worth all of this. So
    // the size is only asked about when there is nothing there.
    let existing = status.file_offset;
    let present = std::path::Path::new(hibernate::FILE).exists();
    // Whether the kernel accepts the file is the kernel's own answer,
    // and /proc/swaps is world-readable: a file listed there as active
    // swap is one the kernel took. So "the kernel would refuse it" can
    // only be said of a file that is present and not active. Between
    // those sits the unprivileged run, which could not ask map-swapfile
    // where the file's header lives; grading its declined sudo as a
    // refused file is the conflation probe's own comment documents
    // fixing once in doctor, and it made `kuma hibernate --json` call a
    // healthy 15G swapfile unusable.
    if existing.is_none() && present && !status.active {
        bail!(
            "{} exists but the kernel can't use it as swap.\n\nkuma won't use it, because \
             something may have changed it. Delete it with `kuma hibernate --off --yes`, then \
             make a new one.",
            hibernate::FILE
        );
    }
    // The unprivileged reading of an active file: the kernel says how
    // big it is, and what is missing is only the header offset, which
    // is the one reading that needs root. This is a repair rather than
    // a fresh setup, whatever ran this, so the file is never proposed
    // for making and the gap is named in the warnings the document
    // carries.
    let repairing = existing.is_some() || (present && status.active);

    // What the disk can spare, minus the room an update needs to stage a
    // whole second deployment before it discards the old one.
    let free_mib = host_output(&["findmnt", "-nbo", "AVAIL", "--target", "/var"])
        .ok()
        .and_then(|out| out.trim().parse::<u64>().ok())
        .map(|bytes| bytes / (1024 * 1024))
        .unwrap_or(0);
    let spare_mib = free_mib.saturating_sub(hibernate::RESERVE_MIB);

    let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let size_mib = match (existing, &size) {
        // Repairing: the size is whatever the file already is, and a
        // --size naming something else would be describing a file this
        // verb has just refused to remake.
        (Some(_), Some(_)) => bail!(
            "there's already a {} swap file, and --size can't resize it.\n\n\
             kuma hibernate --yes repairs the settings for the one that's there, and \
             kuma hibernate --off --yes removes it so you can make one of a different size.",
            hibernate::size_words(status.file_mib.unwrap_or(0))
        ),
        (Some(_), None) => status.file_mib.unwrap_or(0),
        (None, _) if repairing => status.swaps_file_mib.with_context(|| {
            format!("cannot read the size of the swapfile at {}", hibernate::FILE)
        })?,
        (None, Some(text)) => {
            let Some(mib) = hibernate::parse_size(text)? else {
                bail!("--size none asks for no swap file, which is what this computer already has")
            };
            if let Some(why) =
                hibernate::objections(mib, spare_mib, hibernate::SPARE_ON_DISK).into_iter().next()
            {
                bail!("{why}");
            }
            mib
        }
        (None, None) => {
            let mib = hibernate::default_size_mib(&meminfo)
                .context("couldn't read how much memory this computer has, so pass --size")?;
            if let Some(why) =
                hibernate::objections(mib, spare_mib, hibernate::SPARE_ON_DISK).into_iter().next()
            {
                bail!("{why}\n\nPass a smaller --size if that trade suits you.");
            }
            mib
        }
    };
    let mut warnings = if repairing {
        Vec::new()
    } else {
        // Encryption is read the same way doctor reads it, from the
        // device the filesystem is actually on.
        let types = host_output(&["lsblk", "-no", "TYPE", &device]).unwrap_or_default();
        let encrypted = types.split_whitespace().any(|kind| kind == "crypt");
        hibernate::warnings(size_mib, hibernate::ram_mib(&meminfo), encrypted)
    };
    // The unprivileged repair read the file's size from the kernel's
    // own table, and what it could not read is the header offset the
    // kernel arguments have to agree with. Saying so is what makes the
    // report honest rather than merely not-an-error.
    if repairing && existing.is_none() {
        warnings.push(
            "reading where the swap file starts needs root, so this run \
             couldn't check the settings against it"
                .to_string(),
        );
    }
    // Said even when repairing, because a machine whose kernel refuses
    // is one where the repair is correct and still changes nothing, and
    // that is worth hearing before the reboot rather than after it.
    warnings.extend(lockdown_warning_here());

    if !yes {
        let action = Action::new(
            "apply",
            match &size {
                Some(text) => format!("kuma hibernate --size {text} --yes"),
                None => "kuma hibernate --yes".to_string(),
            },
            if repairing {
                "repairs the settings to match the swap file that's there"
            } else {
                "makes the swap file and sets up hibernation; it works after the next restart"
            },
        );
        // The prose is the person's half of the dry run; the document is
        // assembled from the same facts either way.
        let mut prose = if repairing {
            format!(
                "There's already a {} swap file at {}.\n\nkuma hibernate would leave the file where it is and set:\n\n",
                hibernate::size_words(size_mib),
                hibernate::FILE
            )
        } else {
            format!(
                "kuma hibernate would make a {} swap file:\n\n  {:<28} on its own btrfs subvolume, never snapshotted\n  {:<28} turns it on at startup, after zram\n\nand set:\n\n",
                hibernate::size_words(size_mib),
                hibernate::FILE,
                "/etc/fstab"
            )
        };
        for karg in hibernate::kargs("<the root filesystem's UUID>", "<the file's offset>") {
            prose.push_str(&format!("  {karg}\n"));
        }
        prose.push_str("  closing the lid suspends, then hibernates before the battery runs out\n");
        for warning in &warnings {
            prose.push_str(&format!("\n  {warning}\n"));
        }
        prose.push_str("\nNothing has been changed.");
        hibernate_preview_response(repairing, size_mib, device, warnings, action)
            .print(json, &prose);
        return Ok(());
    }

    if !repairing {
        note(&format!("Making a {} swap file...", hibernate::size_words(size_mib)));
        let root = host::for_root()?;
        let script = root.file("enable", &hibernate::enable_script())?;
        let out = root
            .output(&script, &[device.as_str(), &size_mib.to_string(), "/etc/fstab"])
            .context("cannot create the swapfile")?;
        // The script prints the offset on its last line and nothing else
        // on stdout, so this is the offset the kernel has to be told.
        let printed = out.lines().next_back().unwrap_or_default().trim().to_string();
        if printed.parse::<u64>().is_err() {
            bail!("the swap file was made, but where it starts came back as {printed:?}");
        }
    }
    // Both paths, because both can find the labels wrong. The create
    // path's script does this too and doing it twice is free; the repair
    // path has no script at all, and without this the fix doctor
    // prescribes for a mislabelled swapfile would not fix it.
    //
    // Recursive from the mount point: there are two labels, and the
    // directory's is the one a correct file hides.
    let _ = host_output(&["sudo", "restorecon", "-RF", hibernate::MOUNT]);

    // Re-read rather than reuse: on the repair path the offset came from
    // a probe, and on the create path it came from a script, and this is
    // the number a wrong value silently destroys a session with. Asking
    // the file once more, the same way doctor will, costs a second.
    let after = hibernate::probe();
    let offset = after
        .file_offset
        .context("the swapfile is there but will not report an offset; it is not usable as swap")?;
    let fs_uuid = host_output(&["findmnt", "-no", "UUID", "--target", "/var"])
        .context("cannot read the root filesystem's UUID")?
        .trim()
        .to_string();

    // The lid's half, on both paths, because only the create path runs
    // the script above and a machine being repaired for drifted kargs
    // is exactly the machine whose lid setting was lost with them.
    // `install -D` makes the directory, and no logind restart is needed
    // for the same reason the script does not issue one: the reboot the
    // kernel arguments below demand is what puts this into effect.
    note("Setting the lid to suspend, then hibernate...");
    let lid = tempfile::tempdir().context("cannot create a working directory")?;
    std::fs::write(lid.path().join("lid.conf"), hibernate::lid_dropin())
        .context("cannot stage the lid setting")?;
    run_host(&[
        "sudo",
        "install",
        "-Dm",
        "0644",
        path_str(&lid.path().join("lid.conf"))?,
        hibernate::LID_DROPIN,
    ])
    .context("cannot write the lid's suspend-then-hibernate setting")?;

    note("Setting the kernel arguments...");
    let args = hibernate::karg_arguments(&cmdline, &fs_uuid, &offset.to_string());
    let mut argv = vec!["sudo".to_string(), "rpm-ostree".to_string()];
    argv.extend(args);
    run_host(&argv).context(
        "cannot set the resume kernel arguments (rpm-ostree is what edits them on an ostree machine)",
    )?;

    let reboot = reboot_action();
    let mut prose = format!("\nDone: resume=UUID={fs_uuid} resume_offset={offset}");
    for warning in &warnings {
        prose.push_str(&format!("\n  {warning}\n"));
    }
    prose.push_str(
        "\nHibernation works after the next restart. Until then, this computer has the swap file but can't resume from it.",
    );
    response::Response::new()
        .field("enabled", true)
        .field("repairing", repairing)
        .field("lid", "suspend-then-hibernate")
        .field("swap_mib", size_mib)
        .field("resume_offset", offset)
        .field("resume", format!("UUID={fs_uuid}"))
        .field("warnings", warnings)
        .action(reboot)
        .print(json, &prose);
    Ok(())
}

/// Take hibernate away again.
///
/// Its own function because it is the reverse of the one above and
/// shares nothing with it but the device: everything here is a removal,
/// and the ordering that matters is the opposite one.
fn hibernate_off(
    device: &str,
    cmdline: &str,
    status: &hibernate::Status,
    yes: bool,
    json: bool,
) -> Result<()> {
    // Only a missing file is an empty one. What is read here is what
    // gets written back, so reading a failure as empty would erase it.
    let fstab = match std::fs::read_to_string("/etc/fstab") {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).context("cannot read /etc/fstab, so it was left alone"),
    };
    let stripped = hibernate::strip_fstab(&fstab);
    let kargs = hibernate::karg_removal(cmdline);
    let file = std::path::Path::new(hibernate::FILE).exists();
    // The lid setting goes with the rest: it is half of one feature, and
    // leaving it behind is the stale state doctor names, not a choice.
    let lid = std::path::Path::new(hibernate::LID_DROPIN).exists();
    if !file && stripped == fstab && kargs.is_empty() && !lid {
        response::Response::new()
            .field("changed", false)
            .field("reason", "nothing set up")
            .print(
                json,
                "This computer has no swap file from kuma and no hibernation settings, so there's nothing to remove.",
            );
        return Ok(());
    }
    if !yes {
        let action = Action::new("apply", "kuma hibernate --off --yes", "removes hibernation");
        let mut prose =
            String::from("kuma hibernate --off would remove hibernation from this computer:\n\n");
        if file {
            prose.push_str(&format!(
                "  swap turned off, and {} deleted ({})\n",
                hibernate::FILE,
                hibernate::size_words(status.file_mib.unwrap_or(0))
            ));
        }
        if stripped != fstab {
            prose.push_str("  the two lines kuma added to /etc/fstab removed\n");
        }
        if !kargs.is_empty() {
            prose.push_str("  resume= and resume_offset= removed from the kernel arguments\n");
        }
        if lid {
            prose.push_str("  closing the lid only suspends again\n");
        }
        prose.push_str("\nNothing has been changed.");
        hibernate_off_response(file, stripped != fstab, !kargs.is_empty(), lid, action)
            .print(json, &prose);
        return Ok(());
    }
    let root = host::for_root()?;
    let script = root.file("disable", &hibernate::disable_script())?;
    // The stripped fstab is handed over as a file rather than generated
    // in shell, so that what gets written is exactly what `strip_fstab`
    // produced and is covered by its tests.
    let new_fstab = root.file("fstab", &stripped)?;
    note("Turning swap off and removing the swap file...");
    root.run(&script, &[device, "/etc/fstab", path_str(&new_fstab)?])
        .context("cannot remove the swapfile")?;
    if !kargs.is_empty() {
        note("Removing the kernel arguments...");
        let mut argv = vec!["sudo".to_string(), "rpm-ostree".to_string()];
        argv.extend(kargs);
        run_host(&argv).context("cannot remove the resume kernel arguments")?;
    }
    let reboot = reboot_action();
    response::Response::new()
        .field("changed", true)
        .field("enabled", false)
        .action(reboot)
        .print(json, "\nDone. This computer no longer has a swap file to hibernate into.");
    Ok(())
}

/// Install kuma onto a disk. See `install` for why the account is the
/// hard part and why it arrives as an image layer.
///
/// Dry run by default, like every kuma verb that changes something, and
/// unlike every other one this change cannot be undone: there is no
/// staged deployment to discard and no rollback slot to return to. So
/// the plan is printed in full, the objections are checked before
/// anything is built, and `--yes` is the only thing that writes.
/// The documents `install` prints: the dry run every agent drives it
/// through, and the answer after the disk is written. Assembled apart
/// from the prints so the shape tests can hold their exact keys without
/// a disk to destroy.
#[allow(clippy::too_many_arguments)]
fn install_preview_response(
    disk: &str,
    image: &str,
    local: bool,
    encrypted: bool,
    swap_mib: Option<u64>,
    asks: &[&str],
    layout: Vec<Value>,
    action: Action,
) -> response::Response {
    response::Response::new()
        .dry_run()
        .field("installed", false)
        .field("disk", disk)
        .field("image", image)
        .field("image_local", local)
        .field("encrypted", encrypted)
        .field("swap_mib", swap_mib)
        .field("asks", asks)
        .field("layout", layout)
        .action(action)
}

fn install_done_response(
    disk: &str,
    image: &str,
    user: &str,
    hostname: &str,
    encrypted: bool,
    reboot: Action,
) -> response::Response {
    response::Response::new()
        .field("installed", true)
        .field("disk", disk)
        .field("image", image)
        .field("user", user)
        .field("hostname", hostname)
        .field("encrypted", encrypted)
        .action(reboot)
}

/// What the target records about its own install. Each fact is about the
/// image being installed: `baked` is the declaration read out of it, and
/// the lock counts only if this image is the one it records building.
/// The declaration and lock on the machine running this can belong to
/// another image, and live media installs one it never built.
fn install_provenance(
    config_path: &Path,
    media: &str,
    image: &str,
    baked: Option<&str>,
) -> install::Provenance {
    let declaration = baked.map(|text| {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(text.as_bytes());
        format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
    });
    let image_digest = image_id(image).ok();
    let (base, base_ref) = crate::lock::Lock::load(&crate::lock::path_for(config_path))
        .filter(|lock| lock.image.is_some() && lock.image == image_digest)
        .map(|lock| (Some(lock.base.digest), Some(lock.base.reference)))
        .unwrap_or((None, None));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    install::Provenance {
        kuma: VERSION.to_string(),
        installed_at: kuma::rfc3339(now),
        declaration,
        base,
        base_ref,
        image: image.to_string(),
        image_digest,
        media: media.to_string(),
    }
}

/// An image's version label, read from its registry without downloading
/// it. None when it can't be read: the build's own check stands behind
/// the one this feeds.
fn image_version_label(image: &str) -> Option<String> {
    let raw = host_output(&[
        "skopeo",
        "inspect",
        "--command-timeout",
        "20s",
        &format!("docker://{image}"),
    ])
    .ok()?;
    let inspect: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    inspect
        .pointer("/Labels/org.opencontainers.image.version")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn install(disk: Option<&Path>, request: install::Request) -> Result<()> {
    use std::io::IsTerminal;
    let install::Request {
        image: image_owned,
        default_image,
        update_from,
        user,
        groups,
        hostname,
        shell,
        encrypt: encrypt_flag,
        swap: swap_flag,
        esp: esp_flag,
        boot: boot_flag,
        keymap: keymap_flag,
        timezone: timezone_flag,
        browser: browser_flag,
        language: language_flag,
        input_methods: input_methods_flag,
        restore,
        restore_host,
        config_path,
        media,
        carried,
        yes,
        json,
    } = request;
    let image = image_owned.as_str();
    // Somebody to ask. They get every question and then the one that
    // starts it, `--yes` or not, so there is no second command to copy
    // and no way past the last question. `--json` without `--yes` stays
    // a preview: whoever asked for a document is not here to be asked.
    let person = std::io::stdin().is_terminal() && (yes || !json);
    let installing = yes || person;
    // What the machine fetches updates from, which is the image being
    // installed unless told otherwise.
    let updates_owned = update_from.unwrap_or_else(|| image_owned.clone());
    let updates = updates_owned.as_str();
    // A machine installed from media built from a local image updates
    // the way a machine built from its own declaration does: `kuma
    // update` rebuilds it, and `kuma upgrade` adds the declaration to the
    // newest release. Its origin says so, as `kuma switch`'s does, by
    // naming local storage rather than a registry, so the local name is
    // no stranding.
    let mut carried = carried;
    let local_origin = carried.is_some()
        && updates == image
        && install::unreachable_update_source(image).is_some();
    if !local_origin {
        if let Some(why) = install::unreachable_update_source(updates) {
            bail!("kuma won't install: {why}");
        }
    }
    // Everything already on the command line is checked before the first
    // question, dry run or not: the command a dry run prints has to work.
    install::check_account(user.as_deref(), &groups, shell.as_deref(), &install::system_names())?;
    if let Some(hostname) = &hostname {
        install::check_hostname(hostname)?;
    }
    if let Some(keymap) = &keymap_flag {
        install::check_keymap(keymap)?;
    }
    if let Some(language) = &language_flag {
        install::check_language(language)?;
    }
    if let Some(typed) = &input_methods_flag {
        install::chosen_input_methods(typed)?;
    }
    if let Some(browser) = &browser_flag {
        install::check_browser(browser)?;
    }
    if let Some(zone) = &timezone_flag {
        timezone::check(zone)?;
    }
    let sizes = partition::resolve_sizes(esp_flag.as_deref(), boot_flag.as_deref())?;
    if let Some(host) = &restore_host {
        install::check_restore_host(host)?;
    }
    let restore_text = match &restore {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("couldn't read the restore file {}", path.display()))?;
            if let Err(why) = install::restore_file_is_usable(&text) {
                bail!("kuma won't install: {why}");
            }
            Some(text)
        }
        None => None,
    };
    if person {
        eprintln!("Let's install kumaOS. Nothing is erased until you type \"erase\" at the end.");
    }
    // No --disk means ask, and asking means listing. A verb whose only
    // entry point is a device path is one a person cannot walk through:
    // on live media they would have to know about lsblk, know which of
    // two names is theirs, and get it right first time. That also makes
    // the affordance nameable, which matters more than it sounds: kuma's
    // whole shape is that a response names the next move, and
    // `kuma install --disk /dev/???` is not a move anyone can take.
    let chosen;
    let disk: &Path = match disk {
        Some(disk) => disk,
        None => {
            let listing =
                host_output_any(&["lsblk", "-J", "-o", "NAME,SIZE,MODEL,TYPE,MOUNTPOINTS"])
                    .context("cannot list disks: pass --disk")?;
            chosen =
                PathBuf::from(install::choose_disk(install::disks_from_lsblk(&listing)?)?.path);
            &chosen
        }
    };
    // A name like /dev/disk/by-id/... is a link. What was typed is what
    // gets shown, because it still names the same disk after a reboot.
    // What it points at is what gets checked and written: the mount
    // table and the partition names know only the device.
    let resolved = std::fs::canonicalize(disk).unwrap_or_else(|_| disk.to_path_buf());
    let disk_str = path_str(&resolved)?;
    // A regular file target means a disk image, which bootc writes
    // through a loopback device. Worth supporting rather than working
    // around: producing a disk image is a real thing to want, and it is
    // also the only way to exercise this verb end to end on a machine
    // with no spare disk. On live media the image being installed has to
    // land in a RAM-backed overlay first, which caps the whole path at
    // roughly 14 GB of memory; installing to a file from an ordinary
    // machine puts podman's storage on a real disk and lifts that.
    let to_file = disk.is_file();

    // Objections first: no point asking for a password before saying the
    // disk cannot be used. The picker refuses an in-use disk too, but
    // --disk skips the picker entirely, so this is the check that counts.
    refuse_unsafe_disk(disk, disk_str, to_file)?;
    let identity = if to_file { None } else { Some(disk_identity(disk_str)?) };

    // Asked here, ahead of the plan, because the answer changes the plan:
    // the layout printed below says what the root partition will hold,
    // and a plan printed before the question would be describing a disk
    // nobody had decided on yet. Only under --yes, since a dry run
    // changes nothing and has no business prompting.
    // Cheap and local: podman answers from storage without touching a
    // registry. Known before the question below, because the question is
    // the first thing typed and this decides whether an install can
    // happen at all.
    let local = host_output(&["podman", "image", "exists", image]).is_ok();

    // Before the interview, not after it.
    //
    // Installing pulls this image, and podman only discovers it is not
    // there when the build reaches out, which is several minutes and one
    // typed password later. What that looks like is `error creating build
    // container: unable to copy from source` and exit 125, after being
    // asked to choose an account. Half a second of skopeo turns that into
    // a sentence, before anything is asked — including the encryption
    // question, which used to come first and be wasted.
    //
    // Only for a real install: a dry run reaches out to no network to
    // describe itself. Skipped when the image is already local, and
    // skipped rather than fatal when skopeo is missing, because a check
    // that cannot run is not a reason to refuse an install that would
    // have worked.
    //
    // Media that can install its own image asks too, and downloads the
    // image when it can, so the machine matches the published release
    // and its first upgrade is a small one. Only offline does it install
    // from itself.
    if installing && !local && !local_origin {
        note(&format!("Checking {image} is reachable..."));
        // --command-timeout, because the comment above promises "half a
        // second of skopeo" and an unbounded call delivers an indefinite
        // stall instead. This runs on live media, at the moment a
        // captive portal is most likely to be in the way, which is the
        // exact failure the check was written to prevent, one layer down.
        match host_output(&[
            "skopeo",
            "inspect",
            "--command-timeout",
            "20s",
            "--raw",
            &format!("docker://{image}"),
        ]) {
            Ok(_) => carried = None,
            Err(_) if carried.is_some() => note(&format!(
                "Can't reach {image}, so installing it from this media. The machine's first \
                 upgrade downloads the whole image."
            )),
            Err(why) if host_output_any(&["skopeo", "--version"]).is_ok() => {
                bail!(
                    "cannot reach {image}\n\n{why}\n\n\
                     Installing pulls that image, so it has to exist and be readable from here. \
                     A 403 or 404 usually means it is not published yet, or is private. Pass \
                     --image to install a different one."
                );
            }
            Err(_) => {}
        }
    }

    // Before any passphrase or password: both are hidden as they are
    // typed, and both have to be typed in the layout chosen here.
    let keymap =
        if person { Some(choose_keymap(keymap_flag.as_deref())?) } else { keymap_flag.clone() };

    let encrypt = if installing { install::ask_encrypt(encrypt_flag)? } else { encrypt_flag };

    // With the objections, for the same reason they are: this is the
    // verb that cannot be undone, so everything that would stop it stops
    // it before anything is typed. `sgdisk` taught this the expensive
    // way, wiping a table and then failing with exit 127 one password
    // later. cryptsetup joins the list only for an encrypted install,
    // because refusing a plain one for want of it would be a check
    // inventing a requirement.
    let required: Vec<(&str, &str)> = partition::REQUIRED_TOOLS
        .iter()
        .chain(if encrypt { partition::ENCRYPT_TOOLS } else { &[] })
        .copied()
        .collect();
    let missing = partition::missing_tools(&required, partition::TOOL_DIRS);
    if !missing.is_empty() {
        bail!(
            "cannot install from this machine: {} missing\n  {}\n\n\
             Installing partitions and formats the target, and these are what does it.",
            if missing.len() == 1 { "a tool is" } else { "tools are" },
            missing.join("\n  ")
        );
    }

    // The layout is decided here, ahead of the interview, because a disk
    // too small to hold a system is an objection like a mounted one and
    // belongs with the others. It also has to be printed: it cannot be
    // changed afterwards without reinstalling.
    let disk_bytes = if to_file {
        std::fs::metadata(disk).map(|meta| meta.len()).context("cannot size the target file")?
    } else {
        host_output(&["lsblk", "-bndo", "SIZE", disk_str])
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
            .with_context(|| format!("cannot read the size of {}", disk.display()))?
    };
    let disk_mib = disk_bytes / (1024 * 1024);
    let layout = partition::plan(disk_bytes, encrypt, &sizes)
        .with_context(|| format!("cannot install to {}", disk.display()))?;

    // Here rather than with the account, so the passphrase follows the
    // question that asked for it. Still ahead of the password, which is
    // the order a pipe gives them in.
    let passphrase = if encrypt && installing { Some(install::ask_passphrase()?) } else { None };

    // After the layout, because what a swapfile can take is what the
    // layout has left over, and after the encryption question, because
    // the answer decides whether hibernating writes memory to this disk
    // in the clear and that is the thing worth saying before it happens.
    //
    // Memory is read from the machine running the installer, which on
    // live media is the machine being installed. Installing to a *file*
    // is a different case: the disk image is for some other machine, and
    // this one's memory is a fact about the wrong computer, so it does
    // not get to propose a number.
    let meminfo = (!to_file)
        .then(|| std::fs::read_to_string("/proc/meminfo").ok())
        .flatten()
        .unwrap_or_default();
    let ram_mib = hibernate::ram_mib(&meminfo);
    let spare_mib = partition::spare_mib(disk_mib, &sizes);
    // The flag is parsed on every run, dry or not, so that `--swap 16`
    // is refused while it still costs nothing. Asked only under --yes,
    // like encryption: a dry run changes nothing and has no business
    // prompting.
    let swap_mib = if installing {
        install::ask_swap(
            swap_flag.as_deref(),
            ram_mib,
            hibernate::default_size_mib(&meminfo),
            spare_mib,
        )?
    } else {
        match swap_flag.as_deref() {
            Some(text) => {
                let asked = hibernate::parse_size(text)?;
                // The dry run has to tell the truth. Without this it
                // prints a layout for a swapfile that does not fit and
                // then hands over a `--yes` command that refuses it,
                // which is the same failure `confirm` exists to avoid:
                // an affordance that does not work is worse than none.
                if let Some(mib) = asked {
                    if let Some(why) =
                        hibernate::objections(mib, spare_mib, hibernate::SPARE_AT_INSTALL)
                            .into_iter()
                            .next()
                    {
                        bail!("{why}");
                    }
                }
                asked
            }
            None => None,
        }
    };
    let swap_view = swap_mib.map(|mib| {
        let mut warnings = hibernate::warnings(mib, ram_mib, encrypt);
        // Only for a real disk, and for the same reason memory is only
        // read for one: installing to a file makes an image for some
        // other machine, and this one's firmware settings are a fact
        // about the wrong computer. On live media it is the right
        // computer, and the answer carries: the installer boots through
        // the same shim and the same firmware as the machine it writes,
        // so a kernel locked down here will be locked down there.
        if !to_file {
            warnings.extend(lockdown_warning_here());
        }
        (mib, warnings)
    });

    // The dry run is a resource like every other read: state, facts, and
    // the one legal move out of it. An agent that follows affordances
    // will be handed `kuma install` on live media once there is an image
    // to install, so it has to be able to read the answer.
    // Named once. It is the string somebody copies to destroy a disk, so
    // two spellings of it is two chances to get one wrong.
    let confirm = {
        let mut flags = format!("--disk {}", state::shell_quote(path_str(disk)?));
        // Against what a bare run resolves to *here*, not against the
        // published image. On installer media built from a registry
        // reference, the default is that reference, and naming it would
        // add a flag that changes nothing; on media built from a local
        // image, the default is the published one and a `--image` the
        // person passed has to survive into the command they copy.
        if image != default_image {
            flags.push_str(&format!(" --image {image}"));
        }
        // Carried because without it the command this prints is one the
        // next run refuses: a local image with nowhere to update from is
        // exactly the case --update-from exists for, and an affordance
        // that does not work is worse than none.
        if updates != image {
            flags.push_str(&format!(" --update-from {updates}"));
        }
        // Carried only when it was given. Adding it to the command a dry
        // run prints would be answering a question on somebody's behalf,
        // and `--yes` asks it anyway.
        if encrypt_flag {
            flags.push_str(" --encrypt");
        }
        // Same rule as --encrypt: carried only when it was given, since
        // putting it in the printed command would answer a question on
        // somebody's behalf, and `--yes` asks it anyway.
        if let Some(swap) = &swap_flag {
            flags.push_str(&format!(" --swap {swap}"));
        }
        // Same rule as --swap: carried only when it was given, for the
        // same reason. A size that reaches the next run only by being
        // re-typed is a size two runs can disagree about.
        if let Some(esp) = &esp_flag {
            flags.push_str(&format!(" --esp {esp}"));
        }
        if let Some(boot) = &boot_flag {
            flags.push_str(&format!(" --boot {boot}"));
        }
        if let Some(keymap) = &keymap_flag {
            flags.push_str(&format!(" --keymap {keymap}"));
        }
        if let Some(zone) = &timezone_flag {
            flags.push_str(&format!(" --timezone {zone}"));
        }
        if let Some(language) = &language_flag {
            flags.push_str(&format!(" --language {}", state::shell_quote(language)));
        }
        if let Some(typed) = &input_methods_flag {
            flags.push_str(&format!(" --input-methods {}", state::shell_quote(typed)));
        }
        if let Some(browser) = &browser_flag {
            flags.push_str(&format!(" --browser {}", state::shell_quote(browser)));
        }
        // Left out, this is a command that installs over the disk and
        // never restores the backup the dry run was told about.
        if let Some(restore) = &restore {
            flags.push_str(&format!(" --restore {}", state::shell_quote(path_str(restore)?)));
        }
        if let Some(host) = &restore_host {
            flags.push_str(&format!(" --restore-host {}", state::shell_quote(host)));
        }
        if let Some(user) = &user {
            flags.push_str(&format!(" --user {}", state::shell_quote(user)));
        }
        if groups != ["wheel"] {
            flags.push_str(&format!(" --groups {}", state::shell_quote(&groups.join(","))));
        }
        if let Some(shell) = &shell {
            flags.push_str(&format!(" --shell {}", state::shell_quote(shell)));
        }
        if let Some(hostname) = &hostname {
            flags.push_str(&format!(" --hostname {}", state::shell_quote(hostname)));
        }
        format!("kuma install {flags} --yes")
    };
    if json && !yes {
        let action = Action::new(
            "install",
            confirm.clone(),
            "ask for an account and hostname, then write it",
        );
        // Built before the document rather than inside it: the list is
        // conditional twice over.
        let mut asks = Vec::new();
        // In the order the questions are asked.
        if keymap_flag.is_none() {
            asks.push("keyboard layout");
        }
        if encrypt {
            asks.push("disk passphrase");
        }
        if swap_flag.is_none() {
            asks.push("whether to create a swapfile for hibernate");
        }
        asks.extend(["account name", "password", "hostname"]);
        if restore.is_some() && restore_host.is_none() {
            asks.push("which computer's backup to restore");
        }
        if timezone_flag.is_none() {
            asks.push("time zone");
        }
        if language_flag.is_none() {
            asks.push("language");
        }
        if input_methods_flag.is_none() {
            asks.push("typing other languages");
        }
        if browser_flag.is_none() {
            asks.push("web browser");
        }
        // What `--encrypt` would make it, not what a person would be
        // asked: an agent is not a terminal, so the flag is the whole
        // of the answer it can give. Same for the swapfile size.
        install_preview_response(
            path_str(disk)?,
            image,
            local,
            encrypt,
            swap_mib,
            &asks,
            layout
                .iter()
                .map(|part| {
                    serde_json::json!({
                        "label": part.label,
                        "size": part.size_text(disk_mib, &sizes),
                        "purpose": part.purpose,
                    })
                })
                .collect::<Vec<_>>(),
            action,
        )
        .print(true, "");
        return Ok(());
    }
    // `--json --yes` promised exactly one document on stdout and then
    // printed a plan above it. Somebody answering questions gets a
    // summary instead, once there are answers to put in it.
    if !json && !person {
        print_install_plan(&PlanView {
            disk,
            to_file,
            image,
            local,
            from_media: carried.is_some(),
            updates,
            encrypt,
            swap: swap_view.clone(),
            layout: &layout,
            sizes: &sizes,
            disk_mib,
        });
    }
    if !installing {
        println!(
            "\nNothing has been changed. In a terminal, kuma asks for anything missing, then \
             asks once more before it erases {}. With --yes and no terminal, it doesn't ask: \
             it needs --user, reads {}from standard input, and can't be undone.\n",
            disk.display(),
            if encrypt { "the disk passphrase and then the password " } else { "the password " }
        );
        print!(
            "{}",
            say::next(
                "Next",
                &[Action::new("install", confirm, "installs it")],
                say::Style::for_stdout()
            )
        );
        return Ok(());
    }

    // `--shell` beats what the image declares, and saying nothing leaves
    // the image's own answer standing: the converger sources the baked
    // /usr/lib/kuma/user first and the installer's file second, so an
    // omitted KUMA_SHELL is [system].shell surviving rather than a
    // default being applied. Not read here to decide anything: reading
    // it would mean running the image, running it would mean pulling
    // it, and on live media a pull lands in a RAM-backed overlay, which
    // is the ceiling this whole install path exists to get out from
    // under. An image already in local storage is read further down,
    // where running it costs nothing and what it declares is worth
    // warning about.
    let account = install::ask_account(user, groups, shell)?;
    let hostname = install::ask_hostname(hostname)?;
    let restore_host = match restore_host {
        None if person && restore.is_some() => install::ask_restore_host()?,
        given => given,
    };
    let restore_request =
        restore.is_some().then(|| install::restore_request(restore_host.as_deref()));
    let timezone = match timezone_flag {
        Some(zone) => Some(zone),
        // UTC is what a machine nobody has set says, not where it is.
        None if person => {
            install::ask_timezone(host_timezone().filter(|zone| !zone.ends_with("UTC")).as_deref())?
        }
        None => None,
    };
    // Reading the baked declaration runs the image. That is no new
    // trust: this is the image about to become the machine. It is
    // guarded on `local` because on live media the same read would mean
    // a pull into RAM. Without it, the published image's own defaults
    // stand in.
    let baked = local
        .then(|| {
            host_output(&["podman", "run", "--rm", image, "cat", "/usr/lib/kuma/kuma.toml"]).ok()
        })
        .flatten();
    // Enter keeps what the image already has, so a default answer
    // changes nothing in the declaration.
    let image_has = install::image_defaults(baked.as_deref());
    let language = match &language_flag {
        Some(typed) => Some(install::check_language(typed)?),
        None if person => install::ask_language(&image_has.locale)?,
        None => None,
    };
    let input_methods = match &input_methods_flag {
        Some(typed) => Some(install::chosen_input_methods(typed)?),
        None if person => install::ask_input_methods(&image_has.input_methods)?,
        None => None,
    };
    let browser = match &browser_flag {
        Some(typed) => Some(install::check_browser(typed)?),
        None if person => install::ask_browser(image_has.browser)?,
        None => None,
    };
    let answers = install::Answers {
        user: account.name.clone(),
        groups: account.groups.clone(),
        shell: account.shell.clone(),
        browser: browser.map(str::to_string),
        locale: language.clone(),
        input_methods: input_methods.clone(),
    };
    // Live media only: that session's connection was joined to install
    // this machine. Anywhere else, it belongs to another computer.
    let wifi = match person && Path::new(liveiso::LIVE_MARKER).exists() {
        true => host_output(&[
            "nmcli",
            "-t",
            "-e",
            "no",
            "-f",
            "UUID,TYPE,NAME",
            "connection",
            "show",
            "--active",
        ])
        .ok()
        .and_then(|listing| install::wifi_in_use(&listing)),
        false => None,
    };
    let wifi = match wifi {
        Some(found) if install::ask_keep_wifi(&found.0)? => Some(found),
        _ => None,
    };
    let mut root = host::for_root()?;
    if let (Some(text), Some(request)) = (&restore_text, &restore_request) {
        root.credential("kuma-restore-secret", text)?;
        root.file("kuma-restore-request", request)?;
    }

    // Said before anything is written, and only when it can be known
    // for free: reading the baked declaration means running the image,
    // and on live media a pull lands in RAM, which is the ceiling this
    // install path exists to get out from under. A local image is
    // already here, and a local image is exactly the case this warns
    // about, since a published one declares no user at all.
    // Both halves of "the image is already here", in the order they
    // matter: say what installing it carries before spending minutes
    // copying it anywhere.
    if let Some(baked) = &baked {
        if let Some(warning) = install::baked_user_warning(baked, &account.name) {
            // note(), not println!(): in JSON mode this belongs on
            // stderr with the rest of the progress, not inside the one
            // document stdout promised.
            note(&format!("\n{warning}\n"));
        }
    }
    // Before anything is erased: an image older than this installer
    // never hands the answers to the account, so they'd be lost. The
    // build checks again from inside the image, but by then the disk is
    // partitioned. A local image is asked directly; a registry image by
    // its version label, which costs no download. Media installing its
    // own image is as new as the installer.
    if installing && carried.is_none() {
        let asks = install::answers_ask(baked.as_deref(), &answers);
        let older = asks
            && if local {
                host_output(&["podman", "run", "--rm", image, "cat", "/usr/libexec/kuma-user-sync"])
                    .is_ok_and(|script| !install::takes_first_declaration(&script))
            } else {
                image_version_label(image).is_some_and(|v| install::version_before_answers(&v))
            };
        if older {
            bail!(install::OLDER_IMAGE);
        }
        if let Some(baked) = &baked {
            install::first_declaration(baked, &answers)?;
        }
    }
    if person {
        print_install_summary(&Summary {
            disk,
            about: (!to_file)
                .then(|| host_output(&["lsblk", "-dno", "SIZE,MODEL", disk_str]).ok())
                .flatten()
                .unwrap_or_else(|| hibernate::size_text(disk_mib)),
            image,
            updates,
            encrypt,
            swap: swap_view.as_ref(),
            keymap: keymap.as_deref(),
            account: &account,
            hostname: &hostname,
            timezone: timezone.as_deref(),
            language: install::language_name(language.as_deref().unwrap_or(&image_has.locale)),
            input_methods: install::input_methods_name(
                input_methods.as_deref().unwrap_or(&image_has.input_methods),
            ),
            browser: install::browser_name(browser.unwrap_or(image_has.browser)),
            wifi: wifi.as_ref().map(|(name, _)| name.as_str()),
            restore: restore.as_deref(),
            restore_host: restore_host.as_deref(),
        });
        install::confirm_erase()?;
    }
    if local {
        // The install script runs as root, and root's podman is a
        // different store than the one that built this image. Everything
        // else that hands an image to a root-side tool syncs it first
        // (switch and vm, for bootc); this
        // did not. So a local image was found only when some earlier
        // `kuma vm` had left a copy in root's storage: where that copy
        // existed it got installed *instead* of the image just built,
        // and where it did not the build fell through to
        // `docker://localhost/...` and a refused connection.
        sync_image_to_root(image, None)?;
    }

    // Install-time facts, onto the target the same way the account and
    // hostname travel: one layer, /var, written once at install.
    let provenance = install_provenance(&config_path, media, image, baked.as_deref());
    root.file("kuma-install", &provenance.to_json())?;

    // Read before, compared after. Installing to a file leaves a boot
    // entry in this machine's firmware naming a partition inside that
    // file, and the only way to know which entry is to know which ones
    // were there first. Readable without root, and skipped entirely when
    // the target is a real disk, where the entry is the point.
    let efi_before = if to_file { host_output(&["efibootmgr"]).ok() } else { None };

    // The checks above ran before the questions, and answering them can
    // take a while. sudo asks for its password first, because that can
    // wait just as long. Reading every disk comes next, because it can
    // be slow. The quick checks go last, closest to the erasing.
    run_host(&["sudo", "true"])?;
    if !to_file {
        refuse_problems(disk, signature_problems(disk_str))?;
    }
    refuse_unsafe_disk(disk, disk_str, to_file)?;
    if let Some(before) = &identity {
        if disk_identity(disk_str)? != *before {
            bail!(
                "{} is not the same disk it was when you started, so nothing was erased. Check \
                 which disk you want, then start again.",
                disk.display()
            );
        }
    }

    if carried.is_some() {
        note(&format!("Installing {image} from this media. It needs no network."));
    }
    run_install(
        &mut root,
        &resolved,
        image,
        Source { updates, local_origin, carried: carried.as_deref() },
        &account,
        &hostname,
        None,
        encrypt,
        passphrase.as_deref(),
        swap_mib,
        &layout,
        restore_request.as_deref(),
        &partition::Settings { keymap, timezone, wifi: wifi.map(|(_, id)| id) },
        Some(&answers),
    )?;

    let reboot = Action::new(
        "reboot",
        "sudo systemctl reboot",
        "boot the installed machine (remove the install media first)",
    );
    if json {
        install_done_response(path_str(disk)?, image, &account.name, &hostname, encrypt, reboot)
            .print(true, "");
        return Ok(());
    }
    println!("\nInstalled {image} to {}.", disk.display());
    println!(
        "The account '{}' is created on first boot by kuma-user-sync, from \
         /var/lib/kuma/user written onto the target. The hostname is '{hostname}'.",
        account.name
    );
    if encrypt {
        println!(
            "\nThe root is a LUKS volume. It asks for that passphrase at every boot, before the \
             desktop and before anything can log in. Nothing here kept a copy of it, and a lost \
             one is a lost disk."
        );
    }
    if to_file {
        println!(
            "\nStart it with UEFI firmware, which a disk image needs and plain qemu doesn't \
             provide, and with 3D graphics, without which the desktop shows a black screen \
             after login:\n\n{}",
            disk_image_boot_hint(disk)
        );
        // Named rather than removed. Deleting a firmware entry on
        // somebody's behalf is a larger liberty than leaving one they
        // can see, and the number is the whole of the difficulty.
        let added = match (efi_before, host_output(&["efibootmgr"]).ok()) {
            (Some(before), Some(after)) => install::new_efi_entries(&before, &after),
            _ => Vec::new(),
        };
        if !added.is_empty() {
            println!(
                "\nInstalling added {} to this computer's firmware, pointing at the image's \
                 boot partition. Firmware can't find that partition, and the entry comes \
                 before the ones that work. Remove it with:\n",
                if added.len() == 1 { "a boot entry" } else { "boot entries" }
            );
            for number in &added {
                println!("  sudo efibootmgr -b {number} -B");
            }
        }
        return Ok(());
    }
    println!();
    print!("{}", say::next("Next", &[reboot], say::Style::for_stdout()));
    Ok(())
}

/// Say whose accounts installer media carries, while it is being made.
/// The image's files ride on both kinds, password hashes included, so
/// anybody holding the media can read them.
fn print_media_identity(config: &Config) {
    let names: Vec<&str> = config
        .user
        .iter()
        .map(|user| user.name.as_str())
        .chain(config.other_users.keys().map(String::as_str))
        .collect();
    if !names.is_empty() {
        println!(
            "Note: this ISO includes the accounts your kuma.toml names ({}), with any password \
             hash it sets. For an ISO you'll share, build from a kuma.toml with no accounts.\n",
            names.join(", ")
        );
    }
}

/// The container the ISO is assembled inside. Fedora rather than the
/// kuma image itself: mksquashfs and xorriso are build tools that no
/// kuma machine should carry, and installing them into a throwaway
/// container keeps them off both the host and the media.
const ISO_BUILD_IMAGE: &str = "registry.fedoraproject.org/fedora:45";

/// The tag the live root filesystem is built under. Distinct from the
/// image being shipped, and disposable: it exists between the two
/// podman calls below and is worth nothing afterwards.
const LIVE_TAG: &str = "localhost/kuma-live:latest";

/// Build live installer media: the image is its own installer
/// environment, so the ISO boots one root filesystem, and installs from
/// it with the restore pack beside it. See
/// `liveiso` for why this is assembled here rather than by
/// bootc-image-builder.
///
/// This needs no root: everything here is podman and skopeo doing what
/// they do rootless, which is worth preserving. Building media that
/// needs a password is one more reason not to build it.
fn iso(config_path: &Path, tag: &str, output: &Path) -> Result<()> {
    let config = Config::load(config_path)?;
    if host_output(&["podman", "image", "exists", tag]).is_err() {
        bail!(
            "there's no built system called {tag}. Build it first:\n\n  kuma build{}\n",
            state::tag_flag(tag)
        );
    }
    print_media_identity(&config);
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;
    let output = std::fs::canonicalize(output)?;

    let dir = tempfile::tempdir().context("cannot create ISO build directory")?;
    let containerfile = dir.path().join("Containerfile");
    std::fs::write(&containerfile, liveiso::live_containerfile(&config, tag))?;
    let script = dir.path().join("build-iso");
    std::fs::write(&script, liveiso::BUILD_ISO_SCRIPT)?;
    std::fs::write(dir.path().join("live-hostname"), format!("{}\n", liveiso::LIVE_HOSTNAME))?;
    std::fs::write(dir.path().join("live-storage.conf"), liveiso::LIVE_STORAGE_CONF)?;
    std::fs::write(dir.path().join("live-zen.desktop"), liveiso::LIVE_ZEN_DESKTOP)?;
    std::fs::write(dir.path().join("live-zen-policies.json"), liveiso::LIVE_ZEN_POLICIES)?;
    std::fs::write(dir.path().join("live-mimeapps.list"), liveiso::live_mimeapps(&config))?;
    // The running binary, for the same reason `build` stages it: the
    // live layer writes a marker only a kuma new enough to read it can
    // act on, so the two have to travel together.
    let self_exe = std::env::current_exe().context("cannot locate the running kuma binary")?;
    std::fs::copy(&self_exe, dir.path().join("kuma"))
        .with_context(|| format!("staging {} into the build context", self_exe.display()))?;

    note("Building the live system...");
    run_host(&[
        "podman",
        "build",
        "-t",
        LIVE_TAG,
        "-f",
        path_str(&containerfile)?,
        path_str(dir.path())?,
    ])?;

    // The live image is mounted rather than exported: podman assembles
    // the merged filesystem itself, so nothing here unpacks 3 GB into a
    // temp directory first.
    //
    // The tools the script installs live in a throwaway container, but
    // their dnf metadata does not have to: a named volume at /var/cache
    // (which covers both dnf's and dnf5's layouts) is what keeps the
    // second `kuma iso` from re-downloading Fedora's repo metadata
    // before installing squashfs-tools and xorriso. The compose's cache
    // volume is the same pattern for the same reason.
    // The restore pack, on the same disk as the output rather than in a
    // temporary directory, which is /tmp and so memory on most machines.
    // See liveiso::RESTORE_PACK.
    note("Packing what the installer needs to install the system...");
    let pack = output.join(".kuma-restore");
    let lists = output.join(".kuma-restore-lists");
    for dir in [&pack, &lists] {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
    }
    let packed = build_restore_pack(tag, &pack, &lists);
    let _ = std::fs::remove_dir_all(&lists);
    if let Err(why) = packed {
        let _ = std::fs::remove_dir_all(&pack);
        return Err(why);
    }

    let script_mount = format!("{}:/src/build-iso:ro", path_str(&script)?);
    let rootfs_mount = format!("type=image,source={LIVE_TAG},dst=/rootfs");
    let out_mount = format!("{}:/output", path_str(&output)?);
    let pack_mount = format!("{}:/restore:ro", path_str(&pack)?);
    note("Making the ISO (compressing the system takes a while)...");
    let args = [
        "podman",
        "run",
        "--rm",
        "--security-opt",
        "label=disable",
        "-v",
        &script_mount,
        "-v",
        "kuma-iso-tools-cache:/var/cache",
        "--mount",
        &rootfs_mount,
        "-v",
        &out_mount,
        "-v",
        &pack_mount,
        ISO_BUILD_IMAGE,
        "/usr/bin/bash",
        "/src/build-iso",
        liveiso::ISO_LABEL,
    ];
    let assembled = run_host(&args);
    let _ = std::fs::remove_dir_all(&pack);
    assembled?;

    let iso_path = output.join(format!("{}.iso", liveiso::ISO_LABEL));
    let size = std::fs::metadata(&iso_path).map(|m| m.len()).unwrap_or(0);
    println!("\nThe ISO is ready: {} ({:.2} GB)", iso_path.display(), size as f64 / 1e9);
    println!(
        "It starts a {} session you can try, logged in as '{}', and kuma install there installs the system.",
        match config.system.desktop {
            config::Desktop::Niri => "niri",
            config::Desktop::None => "console",
        },
        liveiso::LIVE_USER
    );
    // Said here, where the media can still be built differently.
    if install::unreachable_update_source(tag).is_some() {
        println!("It installs {tag} without a network, and the installed computer updates from its own kuma.toml.");
    } else {
        println!(
            "With a network, installing downloads the newest {tag}; without one, it installs \
             the copy on the ISO."
        );
    }
    println!(
        "Write it to a USB stick with an app such as Fedora Media Writer, or with \
         sudo dd if={} of=/dev/sdX bs=4M status=progress (replace sdX with the stick).",
        iso_path.display()
    );
    Ok(())
}

/// Writes the restore pack for `tag` into `pack`, using `lists` for the
/// lists the script reads. See liveiso::RESTORE_PACK.
fn build_restore_pack(tag: &str, pack: &Path, lists: &Path) -> Result<()> {
    let diff = host_output(&["podman", "diff", "--format", "json", LIVE_TAG, tag])
        .with_context(|| format!("cannot compare the live root with {tag}"))?;
    let diff: serde_json::Value =
        serde_json::from_str(&diff).context("cannot read podman diff's answer")?;
    let (added, originals) = liveiso::restore_lists(&diff)?;
    std::fs::write(lists.join("added"), added)?;
    std::fs::write(lists.join("originals"), originals)?;
    let inspect = host_output(&["podman", "image", "inspect", tag])
        .with_context(|| format!("cannot read {tag}'s config"))?;
    let config = liveiso::oci_config(
        &serde_json::from_str(&inspect).context("cannot read podman image inspect's answer")?,
    )
    .with_context(|| format!("podman image inspect gave no config for {tag}"))?;
    std::fs::write(
        lists.join("config.json"),
        serde_json::to_string(&liveiso::restore_config(config))?,
    )?;
    // The image's own tar and zstd, so the pack needs no tools container.
    run_host(&[
        "podman",
        "run",
        "--rm",
        "--network",
        "none",
        "--security-opt",
        "label=disable",
        "--mount",
        &format!("type=image,source={tag},dst=/image"),
        "-v",
        &format!("{}:/lists:ro", path_str(lists)?),
        "-v",
        &format!("{}:/restore", path_str(pack)?),
        "--entrypoint",
        "/usr/bin/bash",
        tag,
        "-c",
        liveiso::BUILD_RESTORE_SCRIPT,
    ])
    .with_context(|| format!("cannot pack what turns the live root back into {tag}"))
}

/// bootc runs as root and reads root's containers-storage.
/// Sync by image ID, not tag existence: the root-side copy goes stale
/// every time the rootless image is rebuilt. Returns the image ID.
/// The invoking user's environment when kuma runs under sudo, resolved
/// far enough for a podman call to land in THEIR store: the account
/// (SUDO_USER), its passwd home, and the runtime dir podman wants even
/// for a read. None when kuma runs as itself — then a plain call
/// already answers the builder's store.
fn invoking_user_env() -> Result<Option<(String, Vec<String>)>> {
    let user = std::env::var("SUDO_USER").ok().filter(|name| name != "root" && !name.is_empty());
    let Some(user) = user else { return Ok(None) };
    let (home, uid) = passwd_home_uid(
        &host_output(&["getent", "passwd", &user])
            .with_context(|| format!("cannot resolve the invoking user {user}"))?,
    )
    .with_context(|| format!("cannot read the invoking user's {user} environment"))?;
    // The store follows the account's home; a custom XDG_DATA_HOME in
    // the user's own shell would move it, and this cannot see that —
    // the passwd home is the honest default.
    Ok(Some((user, vec![format!("HOME={home}"), format!("XDG_RUNTIME_DIR=/run/user/{uid}")])))
}

/// podman against the store `kuma build` fills: the current user's,
/// except under sudo, where the plain call answers root's — the same
/// store bootc reads — and every comparison becomes a store agreeing
/// with itself (#120, measured 2026-11-21).
/// The argv for a podman call against the store `kuma build` fills:
/// plain podman as the current user, or — under sudo, where the plain
/// call would answer root's store and every comparison becomes a store
/// agreeing with itself (#120) — the invoking user's environment via
/// sudo. Pure so the prefix regression that killed the publish road's
/// delta lane (2026-11-21: `image inspect` ran with no `podman` in
/// front of it) is pinned by a test instead of by a memory.
fn podman_argv(args: &[&str], invoking: Option<(&str, &[String])>) -> Vec<String> {
    let mut argv = Vec::with_capacity(args.len() + 6);
    match invoking {
        None => argv.push("podman".to_string()),
        Some((user, env)) => {
            argv.extend([
                "sudo".to_string(),
                "-u".to_string(),
                user.to_string(),
                "env".to_string(),
            ]);
            argv.extend(env.iter().cloned());
            argv.push("podman".to_string());
        }
    }
    argv.extend(args.iter().map(|a| a.to_string()));
    argv
}

fn builder_podman_output(args: &[&str]) -> Result<String> {
    let invoking = invoking_user_env()?;
    let argv =
        podman_argv(args, invoking.as_ref().map(|(user, env)| (user.as_str(), env.as_slice())));
    host_output(&argv)
}

fn builder_store_image_id(tag: &str) -> Result<String> {
    builder_podman_output(&["image", "inspect", "--format", "{{.Id}}", tag])
}

/// The home directory and uid out of a `getent passwd` line
/// (`name:x:1000:1000:Gecos:/home/name:/bin/bash`).
fn passwd_home_uid(line: &str) -> Result<(String, String)> {
    let fields: Vec<&str> = line.trim().split(':').collect();
    match (fields.get(5), fields.get(2)) {
        (Some(home), Some(uid)) if !home.is_empty() => {
            Ok(((*home).to_string(), (*uid).to_string()))
        }
        _ => bail!("unrecognized getent passwd line: {line}"),
    }
}

fn sync_image_to_root(tag: &str, built: Option<&str>) -> Result<String> {
    // What the last build produced. The lock's record is the honest
    // answer — `record` took it from the image the moment it came out —
    // and the store probe is the fallback for callers with no record.
    // The probe under sudo reads the invoking user's store (#120): the
    // plain call runs as root, whose store is the same one bootc reads,
    // and a store compared to itself always agreed.
    let local_id = match built {
        Some(id) => id.to_string(),
        None => builder_store_image_id(tag)
            .with_context(|| format!("{tag} not found; run `kuma build` first"))?,
    };
    let root_id = host_output(&["sudo", "podman", "image", "inspect", "--format", "{{.Id}}", tag])
        .unwrap_or_default();
    if root_id.trim() == local_id {
        // Root's storage already holds exactly the built image — the
        // build ran as root, or a sync already landed. Leaving without
        // "syncing" is the honest no-op; the vacuous compare this used
        // to be answered the same way for the wrong reason and staged
        // root's stale copy as if it were the build.
        return Ok(local_id);
    }
    note(&format!("Syncing {tag} into root podman storage (may take a minute)..."));
    // The save side must read the store that HOLDS the build. Under
    // sudo that is the invoking user's, so the plain call — root's own
    // (stale) copy — would make the sync a self-move that lands
    // nothing. The env mirrors what the user's own shell resolves.
    let save_prefix = match invoking_user_env()? {
        None => String::new(),
        Some((user, env)) => format!(
            "sudo -u {} env {} ",
            shell_quote(&user),
            env.iter().map(|e| shell_quote(e)).collect::<Vec<_>>().join(" ")
        ),
    };
    // Piped rather than staged through a file, which `vm_apply`
    // already does for the same job over ssh.
    //
    // Measured on a 1.55 GB image: `podman save` alone streams for
    // 40 s, and `podman load` cannot start until it finishes, so the
    // two passes were strictly sequential. The archive also landed
    // in a tempdir, which is /tmp, which is tmpfs: 1.55 GB of RAM
    // held for the duration. On live media that is the RAM overlay,
    // the same ceiling the ISO work already had to get out from
    // under once.
    //
    // `set -o pipefail` is load-bearing: without it a failed save is
    // masked by a load that succeeded at reading nothing.
    //
    // A load leaves the image as blobs: containers/storage unpacks
    // layers when a container is created from them, not when they
    // are loaded. The install's build mounts its working container
    // with lowerdirs from THIS store (additionalimagestore,
    // partition.rs), and a store that has never created a container
    // has no layer directories to mount — the first COPY died with
    // "no such file or directory" inside an overlay mount. Measured
    // on 2026-09-04, where every install-bearing CI job on runner
    // image 20260828 failed this way while the same job on
    // 20260819 booted. Creating one container materializes the
    // layer directories and costs seconds; it runs inside the sync
    // so a store that already has them pays nothing extra.
    run_host(&[
        "bash",
        "-c",
        &format!(
            // The tag is a CLI argument, so it arrives in the shell
            // string quoted — the same courtesy vm_apply extends
            // over ssh. An unquoted interpolation lets the
            // argument's own characters split the command, and this
            // one runs its second half under sudo.
            "set -o pipefail; {}podman save --format oci-archive {} | sudo podman load \
             && sudo podman rm -f kuma-sync-unpack \
             && sudo podman create --name kuma-sync-unpack {} true \
             && sudo podman rm -f kuma-sync-unpack",
            save_prefix,
            shell_quote(tag),
            shell_quote(tag)
        ),
    ])?;
    // The sync's whole job is making root's store hold THIS image —
    // the switch below stages whatever the tag resolves to there. A
    // load that quietly failed partway would leave the old copy
    // under the tag, and the stage would deploy it as if it were
    // the build. Read back what is actually there (#120).
    let synced = host_output(&["sudo", "podman", "image", "inspect", "--format", "{{.Id}}", tag])
        .unwrap_or_default();
    if synced.trim() != local_id {
        bail!(
            "root storage still does not hold the built {tag} after the sync; \
             refusing to stage a different image"
        );
    }
    // The load re-tagged the NEW image, which strands the copy root
    // already had — one dangling image (~3 GB) per sync, in a store
    // `kuma clean` prunes only on a bootc machine (elsewhere root
    // storage may not be kuma's to prune; a workstation's dangling
    // images can be its own). Removed here instead, at the source,
    // after the load succeeded so a failed sync keeps the old copy.
    // A booted deployment does not need it: bootc copies the content
    // into its own store at deploy time, and the origin spec is the
    // tag, which this load just re-pointed.
    if !root_id.is_empty() {
        let _ = run_host(&["sudo", "podman", "image", "rm", "-f", root_id.trim()]);
    }
    Ok(local_id)
}

const VM_SSH_OPTS: &[&str] = &[
    // the VM's host key changes with every rebuilt disk
    "-o",
    "StrictHostKeyChecking=no",
    "-o",
    "UserKnownHostsFile=/dev/null",
    "-o",
    "BatchMode=yes",
    "-o",
    "LogLevel=ERROR",
];

/// How big `kuma vm` makes its disk. It is sparse, so the host only pays
/// for what the guest writes. `kuma vm --apply` needs room for about two
/// copies of the image at once, because `podman load` keeps a temporary
/// copy in /var/tmp while it writes the layers: the 20 GiB disks made
/// before 45.16.0 had 6.6 GB free and could not take a 4.5 GB image
/// (#178).
const VM_DISK_BYTES: u64 = 40 * 1024 * 1024 * 1024;

/// The script that loads the streamed image into the VM's root podman.
/// It holds no single quote, so it can travel inside one.
const VM_REMOTE_LOAD: &str = r##"f=$(mktemp); printf "#!/bin/sh\necho kuma\n" > "$f"; chmod 700 "$f"; SUDO_ASKPASS="$f" sudo -A podman load; rc=$?; rm -f "$f"; exit $rc"##;

/// The pipe that streams an image into the VM. The guest runs the
/// account's own shell, which is fish on the published example, so the
/// script goes to `sh -c` there: fish refused `f=$(mktemp)`, and `kuma
/// vm --apply` failed on every fish image. `'\''` closes the local
/// quote, adds a quote, and reopens it, so ssh is handed
/// `sh -c '<script>'`.
fn vm_load_command(tag: &str, ssh_opts: &str) -> String {
    format!(
        r"podman save {} | ssh -p 2222 {ssh_opts} kuma@localhost 'sh -c '\''{VM_REMOTE_LOAD}'\'''",
        shell_quote(tag)
    )
}

/// The dev-loop update: stream the built image into the running VM and
/// `bootc switch` inside it. Unlike a disk rebuild this keeps /var —
/// flatpaks, brew, homes — and exercises the real update path (staged
/// deployment, rollback) instead of the install path.
fn vm_apply(tag: &str) -> Result<()> {
    image_id(tag).with_context(|| format!("{tag} not found; run `kuma build` first"))?;

    let mut probe = vec!["ssh", "-p", "2222", "-o", "ConnectTimeout=4"];
    probe.extend(VM_SSH_OPTS);
    probe.extend(["kuma@localhost", "true"]);
    host_output(&probe)
        .context("no running VM reachable on port 2222; boot one with `kuma vm` first")?;

    // Stream straight into the guest's root podman storage: no archive
    // file on the guest and no untar temp copy — the 10G disk ran out of
    // space holding three copies of the image at once with oci-archive.
    println!("Copying the system into the virtual machine...");
    let ssh_opts = VM_SSH_OPTS.join(" ");
    // The password must arrive out-of-band (askpass): `echo kuma | sudo -S`
    // would make the password pipe podman's stdin and starve it of the
    // image stream coming over ssh.
    run_host(&["sh", "-c", &vm_load_command(tag, &ssh_opts)]).context(
        "can't copy the system into the virtual machine. If it ran out of space, \
         its disk may be one of the 20 GB disks kuma made before 45.16.0: \
         `kuma vm --rebuild` makes a 40 GB one, and replaces everything on it",
    )?;

    println!("Setting the virtual machine to start the new system...");
    let mut switch = vec!["ssh", "-p", "2222"];
    switch.extend(VM_SSH_OPTS);
    // switch is a no-op when the origin spec is unchanged (every apply
    // after the first!) — bootc upgrade is what re-pulls the origin and
    // stages new content. Then verify something IS staged: without the
    // check a no-op apply reboots into the same deployment looking like
    // success. rmi after: the ostree import is self-contained and the
    // podman copy is dead weight.
    let switch_cmd = format!(
        "echo kuma | sudo -S sh -c 'bootc switch --transport containers-storage \"$1\" && bootc upgrade; podman rmi -f \"$1\" >/dev/null; bootc status | grep -qiE \"^  Staged|staged image\" || {{ echo \"kuma: nothing to do; the virtual machine already runs this system\" >&2; exit 3; }}' switch {}",
        shell_quote(tag)
    );
    switch.extend(["kuma@localhost", &switch_cmd]);
    run_host(&switch)?;

    println!("Restarting the virtual machine...");
    let mut reboot = vec!["ssh", "-p", "2222"];
    reboot.extend(VM_SSH_OPTS);
    reboot.extend(["kuma@localhost", "echo kuma | sudo -S systemctl reboot"]);
    // the connection may drop as the VM goes down; that's success
    let _ = run_host(&reboot);
    println!("Done. Apps, Homebrew tools and home folders are kept; sudo bootc rollback inside the virtual machine undoes this.");
    Ok(())
}

/// The baked declaration's shell. `--tag` can name an image kuma did not
/// build, so a declaration read here has been through no build of kuma's
/// and no check of kuma's: `Config::load` would validate it, and this
/// does not go through that, so validate here or take nothing.
fn baked_shell(baked: &str) -> Option<String> {
    let parsed: Config = toml::from_str(baked).ok()?;
    parsed.validate().ok()?;
    parsed.system.shell
}

/// `pubkey` and `shell` are both optional and both omitted entirely when
/// absent, never emitted empty.
/// The host's IANA timezone, from the /etc/localtime symlink. None when
/// the link is absent (host on UTC) or oddly shaped — the guest then just
/// stays on UTC, which is also what a wrong guess would deserve.
fn host_timezone() -> Option<String> {
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let tz = target.to_str()?.rsplit_once("zoneinfo/")?.1.to_string();
    let ok = |c: char| c.is_ascii_alphanumeric() || "/_+-".contains(c);
    (!tz.is_empty() && tz.chars().all(ok)).then_some(tz)
}

fn find_ssh_pubkey() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    for name in ["id_ed25519.pub", "id_rsa.pub", "id_ecdsa.pub"] {
        let path = Path::new(&home).join(".ssh").join(name);
        if let Ok(key) = std::fs::read_to_string(&path) {
            return Some(key);
        }
    }
    None
}

/// The public key the VM should trust: the host's own when it has one,
/// otherwise a throwaway written beside the disk.
///
/// Without the fallback, a host with no key gets a VM reachable only by
/// password, and nothing says so. That is survivable when a human is
/// typing, and it is not survivable in `scripts/smoke.sh --boot`, which
/// calls ssh dozens of times with stderr discarded: every call stops on
/// a password prompt, so whether the boot stage is interactive depends
/// on whether the person running it happens to own an ssh key.
///
/// A key already in the output directory is reused rather than
/// regenerated. The disk beside it already trusts that one, and a fresh
/// pair would lock out every VM a previous run built here.
fn vm_ssh_key(output: &Path) -> Option<String> {
    if let Some(key) = find_ssh_pubkey() {
        return Some(key);
    }
    let private = output.join("ssh-key");
    let public = output.join("ssh-key.pub");
    if !private.exists() {
        note("No ssh key in ~/.ssh; generating a throwaway one for this VM...");
        // Captured, not run: ssh-keygen prints a fingerprint and a block
        // of randomart nobody asked for. A missing ssh-keygen is not
        // worth failing the build over, since the console password still
        // works; the launch message says which way in is available.
        host_output(&[
            "ssh-keygen",
            "-t",
            "ed25519",
            "-N",
            "",
            "-C",
            "kuma vm throwaway",
            "-f",
            path_str(&private).ok()?,
        ])
        .ok()?;
    }
    // The private half is only ever meant for the caller of this
    // command, whoever that is: a key that ships world-readable makes
    // ssh refuse it outright — "bad permissions" — and the VM
    // unopenable over its own key. Heal rather than assume, because
    // the key may predate this run (a reused VM directory) and
    // whatever wrote it may not have agreed on the mode.
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(&private).ok()?.permissions();
    perms.set_mode(0o600);
    std::fs::set_permissions(&private, perms).ok()?;
    std::fs::read_to_string(&public).ok()
}

/// The ssh half of the launch message. Derived from what is on disk
/// rather than from what this run did, so a reused VM directory
/// describes itself as accurately as a freshly built one.
fn vm_ssh_hint(output: &Path) -> String {
    // Asked in the same order vm_ssh_key injects, or the two disagree:
    // a throwaway left by an earlier run would otherwise be advertised
    // for a disk that trusts the host key this run just used.
    let key = output.join("ssh-key");
    if find_ssh_pubkey().is_some() {
        "ssh: `ssh -p 2222 kuma@localhost`, using your ~/.ssh key".to_string()
    } else if key.exists() {
        format!("ssh: `ssh -p 2222 -i {} kuma@localhost`, throwaway key", key.display())
    } else {
        "ssh: console only, no key available".to_string()
    }
}

/// What a kuma desktop needs from qemu to render anything at all.
///
/// niri allocates through GBM and needs a 3D-capable device. Plain
/// `-vga std` or `-vga virtio` is display-only, and the failure is
/// quiet in the worst way: the greeter is text on a VT and comes up
/// fine, then the session that follows it renders nowhere. What that
/// looks like is a correct username and password followed by a black
/// screen, which reads like a broken install and is not one.
const VM_GPU_ARGS: [&str; 4] = ["-device", "virtio-vga-gl", "-display", "gtk,gl=on"];

/// Renders virgl on llvmpipe, so guest GL work never reaches the host
/// GPU driver. A bad guest submission can otherwise wedge the real GPU
/// and take the host session down with it.
const VM_GPU_ENV: &str = "LIBGL_ALWAYS_SOFTWARE=1";

/// How to boot a disk image kuma installed, for somebody who has one and
/// no VM manager in front of them.
///
/// Two things a plain qemu line does not supply and this one does: UEFI
/// firmware, without which the disk does not boot at all, and a
/// 3D-capable device, without which it boots to a black screen after the
/// login. Both were learned the same way, by booting one.
fn disk_image_boot_hint(disk: &Path) -> String {
    format!(
        "  cp /usr/share/edk2/ovmf/OVMF_VARS.fd /var/tmp/kuma-vars.fd\n  \
         env {VM_GPU_ENV} qemu-system-x86_64 -machine q35,accel=kvm -cpu host -m 4096 \\\n    \
         -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/ovmf/OVMF_CODE.fd \\\n    \
         -drive if=pflash,format=raw,file=/var/tmp/kuma-vars.fd \\\n    \
         -drive file={},format=raw,if=virtio \\\n    \
         {}",
        disk.display(),
        VM_GPU_ARGS.join(" ")
    )
}

/// The UEFI firmware pairs `kuma vm` can boot with, code first. Debian
/// and Ubuntu's 4M names, then Fedora's, then the others smoke.sh knows.
/// The two halves have to be the same build, so they are named together.
const OVMF: &[(&str, &str)] = &[
    ("/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"),
    ("/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/OVMF/OVMF_VARS.fd"),
    ("/usr/share/edk2/ovmf/OVMF_CODE.fd", "/usr/share/edk2/ovmf/OVMF_VARS.fd"),
    ("/usr/share/qemu/OVMF_CODE.fd", "/usr/share/qemu/OVMF_VARS.fd"),
    ("/usr/share/edk2-ovmf/x64/OVMF_CODE.fd", "/usr/share/edk2-ovmf/x64/OVMF_VARS.fd"),
];

/// Asked of the host, because qemu runs there even when kuma does not.
fn find_ovmf() -> Result<(&'static str, &'static str)> {
    let there = |path: &str| host_output(&["test", "-f", path]).is_ok();
    OVMF.iter().copied().find(|(code, vars)| there(code) && there(vars)).with_context(|| {
        "cannot start a VM: no UEFI firmware (OVMF) found, and a kuma disk needs it to boot\n  \
         On Fedora and kumaOS it is the edk2-ovmf package. On Debian and Ubuntu it is ovmf."
    })
}

/// qemu's firmware arguments. Without them qemu uses a BIOS, and these
/// disks have nothing a BIOS can start.
fn firmware_args(code: &str, vars: &str) -> Vec<String> {
    vec![
        "-machine".into(),
        "q35".into(),
        "-drive".into(),
        format!("if=pflash,format=raw,readonly=on,file={code}"),
        "-drive".into(),
        format!("if=pflash,format=raw,file={vars}"),
    ]
}

fn boot_disk(disk: &Path, output: &Path) -> Result<()> {
    let (code, vars_from) = find_ovmf()?;
    // The VM writes its boot settings here, so it gets its own copy. A
    // new one each time: the disk boots without them, and a copy from
    // another firmware build does not.
    let vars = output.join("OVMF_VARS.fd");
    let vars = path_str(&vars)?;
    host_output(&["cp", "--no-preserve=mode", vars_from, vars])
        .context("cannot copy the UEFI firmware's settings file")?;
    let firmware = firmware_args(code, vars);
    println!("Booting VM (console: kuma/kuma; {})...", vm_ssh_hint(output));
    let drive = vm_drive(disk)?;
    let mut args: Vec<&str> = vec![
        // LIBGL_ALWAYS_SOFTWARE: render virgl on llvmpipe so guest GL work
        // never reaches the host GPU driver — a bad guest submission can
        // otherwise wedge the real GPU and take the host session down.
        "env",
        VM_GPU_ENV,
        "qemu-system-x86_64",
        "-enable-kvm",
        "-cpu",
        "host",
        "-smp",
        "4",
        "-m",
        "4096",
        "-drive",
        &drive,
        // 127.0.0.1 bind: without it qemu listens on every interface and
        // the whole LAN can ssh into the default-credential test user.
        "-nic",
        "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22",
        // Host<->guest clipboard: qemu speaks the spice vdagent protocol
        // itself (no SPICE server needed); the guest's spice-vdagent picks
        // it up on the virtio-serial port named com.redhat.spice.0.
        "-device",
        "virtio-serial-pci",
        "-chardev",
        "qemu-vdagent,id=vdagent,name=vdagent,clipboard=on",
        "-device",
        "virtserialport,chardev=vdagent,name=com.redhat.spice.0",
    ];
    // Named once, because `kuma install` has to tell somebody the same
    // thing in prose and a VM that renders nothing is indistinguishable
    // from one that did not boot.
    args.extend(VM_GPU_ARGS);
    args.extend(firmware.iter().map(String::as_str));
    // Mirror the host timezone into the guest (adopted at boot by
    // kuma-vm-timezone; bib ignores [customizations.timezone] for qcow2).
    let fw_cfg = host_timezone().map(|tz| format!("name=opt/org.kuma.tz,string={tz}"));
    if let Some(fw_cfg) = &fw_cfg {
        args.extend(["-fw_cfg", fw_cfg]);
    }
    run_host(&args)
}

fn path_str(path: &Path) -> Result<&str> {
    path.to_str().context("non-UTF-8 path")
}

#[cfg(test)]
mod tests {
    /// #121: a base the lock doesn't record is never built on. It is
    /// replaced, not refused, because an update as root leaves one behind.
    #[test]
    fn a_base_the_lock_does_not_record_is_replaced() {
        let makes = |pin, locked, here| composed_base_plan(&pin, locked, here).0;
        assert!(makes(Pin::Follow, true, BaseHere::Other));
        assert!(makes(Pin::Follow, true, BaseHere::Missing));
        assert!(!makes(Pin::Follow, true, BaseHere::Locked), "the pin holds");
        assert!(!makes(Pin::Follow, false, BaseHere::Other), "nothing to compare it with");
        assert!(makes(Pin::Follow, false, BaseHere::Missing));
        for here in [BaseHere::Missing, BaseHere::Locked, BaseHere::Other] {
            assert!(makes(Pin::Refresh, true, here), "an update always makes one");
        }
    }

    #[test]
    fn only_yes_retires_a_dev_install() {
        // A preview or a check must change nothing, so every call that
        // can delete a dev install sits directly inside `if yes {`.
        let source = include_str!("main.rs");
        let body = &source[..source.rfind("#[cfg(test)]\nmod tests {").unwrap()];
        let calls: Vec<usize> =
            body.match_indices("dev::retire_if_lapsed();").map(|(at, _)| at).collect();
        assert_eq!(calls.len(), 2, "update and upgrade each retire once");
        for at in calls {
            let before = body[..at].trim_end().lines().last().unwrap_or("").trim();
            assert_eq!(before, "if yes {", "a retirement outside `if yes`: {before}");
        }
    }

    use super::*;

    /// kuma's disks boot from UEFI only, and qemu starts a BIOS unless it
    /// is told otherwise. 44.2.0 to 45.8.0 did not tell it.
    #[test]
    fn a_vm_boots_with_uefi_firmware() {
        let args = firmware_args("/code.fd", "/vars.fd").join(" ");
        assert!(args.contains("if=pflash,format=raw,readonly=on,file=/code.fd"));
        assert!(args.contains("if=pflash,format=raw,file=/vars.fd"));
        for (code, vars) in OVMF {
            assert_eq!(code.replace("CODE", "VARS"), *vars, "a pair has to be one build");
        }
    }

    /// Only answers about the disk may let an install go on. /dev/null is
    /// there, but lsblk can't say anything about it, so that's an error.
    #[test]
    fn an_install_stops_when_a_disk_check_fails() {
        assert!(disk_problems("sda", false).unwrap()[0].contains("a device path"));
        assert!(disk_problems("/dev/kuma-not-there", false).is_err());
        assert!(disk_problems("/dev/null", false).is_err());
        assert!(disk_identity("/dev/null").is_err());
        assert!(signature_problems("/dev/null").is_err());
        let shown = Path::new("/dev/disk/by-id/mine");
        let err = refuse_unsafe_disk(shown, "/dev/null", false).unwrap_err().to_string();
        assert!(err.contains("by-id/mine") && err.contains("nothing was erased"), "{err}");
    }

    /// The last check is only worth having if nothing waits between it
    /// and the erasing, and sudo's password prompt waits.
    #[test]
    fn the_disk_is_checked_again_right_before_it_is_erased() {
        let source = include_str!("main.rs");
        let body = &source[source.find("\nfn install(disk").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let at = |text: &str| body.rfind(text).unwrap_or_else(|| panic!("no {text}"));
        assert_eq!(body.matches("refuse_unsafe_disk(").count(), 2);
        assert!(at("install::confirm_erase()") < at("sync_image_to_root("));
        assert!(at("sync_image_to_root(") < at(r#"run_host(&["sudo", "true"])"#));
        assert!(at(r#"run_host(&["sudo", "true"])"#) < at("signature_problems(disk_str)"));
        assert!(at("signature_problems(disk_str)") < at("refuse_unsafe_disk("));
        assert!(at("refuse_unsafe_disk(") < at("disk_identity(disk_str)? != *before"));
        assert!(at("disk_identity(disk_str)? != *before") < at("run_install("));
    }

    /// A disk an older kuma made stays in use, and so does its format.
    /// Scratch from a build that failed is never booted.
    #[test]
    fn a_vm_keeps_its_old_disk_until_a_new_one_is_ready() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path();
        let touch = |name: &str| {
            let path = out.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        touch("disk.raw");
        assert_eq!(vm_disk(out), out.join(VM_DISK));
        assert!(!vm_disk(out).exists());

        touch(OLD_VM_DISK);
        assert_eq!(vm_disk(out), out.join(OLD_VM_DISK));
        assert!(vm_drive(&vm_disk(out)).unwrap().ends_with(",format=qcow2"));

        touch(VM_DISK);
        assert_eq!(vm_disk(out), out.join(VM_DISK));
        assert!(vm_drive(&vm_disk(out)).unwrap().ends_with(",format=raw"));
    }

    /// The invoking-user read (#120) is only as good as its getent
    /// parse: a wrong field would point the store probe at the wrong
    /// home, and a vacuous sync is exactly the failure the helper
    /// exists to prevent. The rows a live `getent` produces.
    #[test]
    fn a_getent_line_yields_home_and_uid() {
        let (home, uid) =
            passwd_home_uid("testuser:x:1000:1000:Test User:/home/testuser:/bin/bash\n").unwrap();
        assert_eq!(home, "/home/testuser");
        assert_eq!(uid, "1000");
    }

    /// The publish road's delta lane died on the store probe running
    /// `image inspect` with no `podman` in front of it — the prefix
    /// existed in the code this replaced and did not survive the
    /// refactor. Every argv shape pinned.
    #[test]
    fn the_builder_podman_argv_always_leads_with_podman() {
        let inspect = ["image", "inspect", "--format", "{{.Id}}", "localhost/kuma:latest"];
        // As the current user: a plain podman call.
        assert_eq!(podman_argv(&inspect, None)[0], "podman");
        assert_eq!(podman_argv(&inspect, None).len(), inspect.len() + 1);
        // Under sudo: the invoking user's environment, then podman,
        // then the arguments — podman still ahead of "image".
        let env =
            vec!["HOME=/home/testuser".to_string(), "XDG_RUNTIME_DIR=/run/user/1000".to_string()];
        let argv = podman_argv(&inspect, Some(("testuser", env.as_slice())));
        assert_eq!(argv[..3].to_vec(), ["sudo", "-u", "testuser"]);
        let podman_at = argv.iter().position(|a| a == "podman").unwrap();
        assert_eq!(argv[podman_at + 1], "image");
        assert_eq!(*argv.last().unwrap(), "localhost/kuma:latest");
    }

    #[test]
    fn a_service_account_without_a_home_is_named_not_silently_resolved() {
        // `greetd:x:973:973:Greeter daemon:/varempty:/sbin/nologin`-shape:
        // an empty home would have podman probe the caller's store and
        // answer for the invoked user's.
        assert!(passwd_home_uid("svc:x:973:973:::").is_err());
    }

    /// The resolution is the one place an untrusted directory could
    /// volunteer a declaration, so its precedence table gets the same
    /// treatment the routing table gets below: every row held by a
    /// test, against a pure function that takes the environment as
    /// arguments rather than reading it mid-run.
    #[test]
    fn an_explicit_config_wins_untouched_even_when_it_does_not_exist() {
        // An explicit path that does not exist is read_config_path's and
        // the command's error to give, not the resolver's to preempt.
        let dir = tempfile::tempdir().unwrap();
        let explicit = dir.path().join("elsewhere/kuma.toml");
        let (path, shadowed) = resolve_config_against(Some(explicit.clone()), dir.path(), None);
        assert_eq!(path, explicit);
        assert_eq!(shadowed, None);
    }

    /// `kuma -h` is a list to scan, so each command gets one short line
    /// and the rest goes in that command's own help.
    #[test]
    fn every_command_has_one_short_line_of_help() {
        use clap::CommandFactory;
        fn walk(cmd: &mut clap::Command, path: &str) {
            let long = cmd.render_long_help().to_string();
            assert!(!long.contains('\u{2014}'), "{path} has an em-dash in its help");
            for sub in cmd.get_subcommands_mut() {
                let path = format!("{path} {}", sub.get_name());
                if sub.is_hide_set() || sub.get_name() == "help" {
                    continue;
                }
                let about = sub.get_about().map(ToString::to_string).unwrap_or_default();
                let length = about.chars().count();
                assert!((1..=72).contains(&length), "{path}: {length} characters: {about}");
                walk(sub, &path);
            }
        }
        let mut cli = Cli::command();
        cli.build();
        walk(&mut cli, "kuma");
    }

    #[test]
    fn run_needs_a_command() {
        assert!(Cli::try_parse_from(["kuma", "run", "no-home"]).is_err());
        assert!(Cli::try_parse_from(["kuma", "run", "no-home", "--", "npm", "ci"]).is_ok());
    }

    #[test]
    fn init_writes_where_config_says_and_notices_a_file_that_wins() {
        let cwd = Path::new("/work");
        let home = Path::new("/home/x/.config/kuma/kuma.toml");
        assert_eq!(
            init_target(Path::new("/srv/a.toml"), true, cwd),
            (PathBuf::from("/srv/a.toml"), false)
        );
        assert_eq!(
            init_target(Path::new("/work/kuma.toml"), false, cwd),
            (PathBuf::from("kuma.toml"), false)
        );
        assert_eq!(init_target(home, false, cwd), (PathBuf::from("kuma.toml"), true));
    }

    #[test]
    fn an_update_preview_stages_the_image_it_built() {
        let next = |tag| {
            let doc = update_preview_response(tag, Value::Null, Value::Null, true).document();
            doc["actions"][0]["cmd"].as_str().unwrap().to_string()
        };
        assert_eq!(next(DEFAULT_TAG), "kuma switch --yes");
        assert_eq!(next("localhost/test:a"), "kuma switch --tag localhost/test:a --yes");
    }

    #[test]
    fn the_home_declaration_outranks_the_working_directory() {
        let dir = tempfile::tempdir().unwrap();
        let xdg = dir.path().join("xdg/kuma/kuma.toml");
        std::fs::create_dir_all(xdg.parent().unwrap()).unwrap();
        std::fs::write(&xdg, "schema_version = 1\n").unwrap();
        let (path, shadowed) = resolve_config_against(None, dir.path(), Some(xdg.clone()));
        assert_eq!(path, xdg);
        assert_eq!(shadowed, None, "only one declaration, nothing to announce");
    }

    #[test]
    fn the_working_directory_declaration_is_used_when_the_home_has_none() {
        // The documented project-checkout shape keeps working: the
        // precedence moved, not the fallback.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kuma.toml"), "schema_version = 1\n").unwrap();
        let (path, shadowed) =
            resolve_config_against(None, dir.path(), Some(dir.path().join("xdg/kuma/kuma.toml")));
        assert_eq!(path, dir.path().join("kuma.toml"));
        assert_eq!(shadowed, None);
    }

    #[test]
    fn two_visible_declarations_resolve_to_the_home_and_name_the_loser() {
        // The untrusted-checkout case, held directly: ./kuma.toml does
        // not outrank the home file, and the loser comes back so the
        // caller announces it instead of ignoring it silently.
        let dir = tempfile::tempdir().unwrap();
        let xdg = dir.path().join("xdg/kuma/kuma.toml");
        std::fs::create_dir_all(xdg.parent().unwrap()).unwrap();
        std::fs::write(&xdg, "schema_version = 1\n").unwrap();
        let local = dir.path().join("kuma.toml");
        std::fs::write(&local, "schema_version = 1\n").unwrap();
        let (path, shadowed) = resolve_config_against(None, dir.path(), Some(xdg));
        assert_eq!(path, dir.path().join("xdg/kuma/kuma.toml"));
        assert_eq!(shadowed.as_deref(), Some(local.as_path()));
    }

    #[test]
    fn neither_declaration_resolves_to_the_local_name_for_the_errors_sake() {
        // "run kuma init to start one here" points at the file the
        // person is standing in front of, not at a path they never wrote.
        let dir = tempfile::tempdir().unwrap();
        let (path, shadowed) =
            resolve_config_against(None, dir.path(), Some(dir.path().join("xdg/kuma/kuma.toml")));
        assert_eq!(path, dir.path().join("kuma.toml"));
        assert_eq!(shadowed, None);
    }

    #[test]
    fn an_xdg_base_without_a_declaration_changes_nothing() {
        // The directory existing is not the file existing: the old
        // resolver only ever asked about the joined file, and that is
        // still the only question.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("xdg/kuma")).unwrap();
        std::fs::write(dir.path().join("kuma.toml"), "schema_version = 1\n").unwrap();
        let (path, shadowed) =
            resolve_config_against(None, dir.path(), Some(dir.path().join("xdg/kuma/kuma.toml")));
        assert_eq!(path, dir.path().join("kuma.toml"));
        assert_eq!(shadowed, None);
    }

    /// The sudo note's truth table. The first pass at this inverted the
    /// explicit flag — the warning was silent for exactly the shape it
    /// existed to name (implicit resolution onto the invoking user's
    /// ./kuma.toml) and fired for the shape that needed no warning (an
    /// explicit --config IS the acknowledgment). The predicate takes
    /// the four facts as arguments, so the table is held without
    /// staging a sudo session.
    #[test]
    fn the_sudo_note_fires_for_the_implicit_local_shape_and_nothing_else() {
        // (implicit, resolved_local, sudo_user, root) -> warrants
        assert!(
            sudo_note_warrants(true, true, true, true),
            "the shape: implicit, local, root under sudo"
        );
        // Anything explicit is already an acknowledgment.
        assert!(!sudo_note_warrants(false, true, true, true));
        // Not a root process: nothing to warn about.
        assert!(!sudo_note_warrants(true, true, true, false));
        // Plain sudo without SUDO_USER, or no sudo at all.
        assert!(!sudo_note_warrants(true, true, false, true));
        // The home declaration won, or nothing resolved to local.
        assert!(!sudo_note_warrants(true, false, true, true));
        // And everything off stays off.
        assert!(!sudo_note_warrants(false, false, false, false));
    }

    /// pkexec names who clicked, not who typed the admin password.
    #[test]
    fn root_knows_who_ran_it_and_whether_they_are_an_admin() {
        let some = |text: &str| Some(text.to_string());
        assert_eq!(caller(None, None), None);
        assert_eq!(caller(some("user"), None), Some(Caller::Sudo("user".into())));
        assert_eq!(caller(some("user"), some("1001")), Some(Caller::Sudo("user".into())));
        assert_eq!(caller(None, some("1000")), Some(Caller::Pkexec("1000".into())));
        assert_eq!(caller(some("root"), some("1000")), Some(Caller::Pkexec("1000".into())));
        for uid in ["0", "00", "", "user", "-1", "1000:x"] {
            assert_eq!(caller(None, some(uid)), None, "{uid:?}");
        }

        assert!(lists_wheel("user wheel\n"));
        assert!(!lists_wheel("user wheelchair not-wheel\n"));
        assert!(!lists_wheel(""));
    }

    #[test]
    fn an_unreadable_home_declaration_is_present_not_absent() {
        // The v45.2.0 authority rule, held at the resolver: metadata
        // failing on anything but NotFound must not read as "not
        // there", or an unreadable ~/.config/kuma/kuma.toml silently
        // sends a root process to ./kuma.toml. A directory with no
        // execute bit makes lstat on the file inside fail with EACCES —
        // the cheapest way to stage a real permission error. Root sees
        // through mode bits, so the test says nothing there.
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let xdg_dir = dir.path().join("xdg/kuma");
        std::fs::create_dir_all(&xdg_dir).unwrap();
        std::fs::write(xdg_dir.join("kuma.toml"), "schema_version = 1\n").unwrap();
        std::fs::set_permissions(&xdg_dir, std::fs::Permissions::from_mode(0o400)).unwrap();
        let (path, shadowed) =
            resolve_config_against(None, dir.path(), Some(xdg_dir.join("kuma.toml")));
        // Put the mode back before the tempdir's own cleanup has to
        // walk the directory.
        std::fs::set_permissions(&xdg_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            path,
            xdg_dir.join("kuma.toml"),
            "an unreadable declaration is an authority error at read time, not a fallback trigger"
        );
        assert_eq!(shadowed, None);
    }

    /// The routing is the verb's whole contract on paper: the same
    /// machine, pointed at a different origin, takes a different lane.
    /// These tests hold the table's four rows, because the rows are
    /// exactly the cases a refactor is likeliest to flatten.
    fn slot(image: &str, transport: &str) -> deployment::Slot {
        deployment::Slot {
            image: Some(image.to_string()),
            digest: Some("sha256:0123".to_string()),
            timestamp: None,
            transport: Some(transport.to_string()),
            version: Some("44.9.0".to_string()),
        }
    }

    #[test]
    fn a_registry_origin_fetches() {
        let booted = slot("ghcr.io/letdown2491/kuma:niri", "registry");
        assert!(matches!(upgrade_lane(config::Desktop::Niri, &booted), UpgradeLane::Fetch { .. }));
    }

    #[test]
    fn an_unverified_registry_origin_fetches_too() {
        // The policy decides whether the pull verifies; the lane only
        // decides whether the origin is a registry at all.
        let booted = slot("ghcr.io/letdown2491/kuma:niri", "ostree-unverified-registry");
        assert!(matches!(upgrade_lane(config::Desktop::Niri, &booted), UpgradeLane::Fetch { .. }));
    }

    #[test]
    fn a_local_build_infers_from_the_declared_desktop() {
        let booted = slot("localhost/kuma:latest", "containers-storage");
        let UpgradeLane::Delta { inferred } = upgrade_lane(config::Desktop::Niri, &booted) else {
            panic!("a local build must take the delta lane");
        };
        assert_eq!(inferred, format!("{}:niri", published_repo()));
    }

    #[test]
    fn a_headless_machine_refuses_even_on_a_registry_origin() {
        // No release tier exists for a headless machine; the origin
        // naming a registry image cannot make one exist.
        let booted = slot("ghcr.io/letdown2491/kuma:niri", "registry");
        assert!(matches!(upgrade_lane(config::Desktop::None, &booted), UpgradeLane::Headless));
    }

    #[test]
    fn the_release_repo_is_the_deltas_inference_seam() {
        // The delta lap aims the lane at a registry the lap controls by
        // naming it in KUMA_RELEASE_REPO; the seam is what that variable
        // feeds. The inference is otherwise the published repo — the
        // smoke's registry reference must never leak into a real
        // machine's answer, so the default path is its own assertion.
        let booted = slot("localhost/kuma:latest", "containers-storage");
        let UpgradeLane::Delta { inferred } =
            upgrade_lane_in("10.0.2.2:19001/kuma", config::Desktop::Niri, &booted)
        else {
            panic!("a local build must take the delta lane");
        };
        assert_eq!(inferred, "10.0.2.2:19001/kuma:niri");
    }

    #[test]
    fn a_missing_origin_is_not_a_fetch() {
        // An origin this verb cannot name is a lane that would fetch
        // from an empty string; inference answers instead.
        let booted = deployment::Slot {
            image: None,
            digest: None,
            timestamp: None,
            transport: None,
            version: None,
        };
        assert!(matches!(upgrade_lane(config::Desktop::Niri, &booted), UpgradeLane::Delta { .. }));
    }

    /// The shape tests' ruler: the exact keys a document carries. The
    /// map is a BTreeMap, so the order is the alphabet's; the set is
    /// the promise, and a renamed or dropped key is exactly the break
    /// docs/contract.md says it is.
    fn shape(doc: &serde_json::Value, want: &[&str]) {
        let mut got: Vec<&str> =
            doc.as_object().expect("a JSON document").keys().map(String::as_str).collect();
        got.sort_unstable();
        let mut want = want.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "a verb's keys changed; the contract reads them");
    }

    /// Every document a mutating verb prints carries `ok` and
    /// `actions`, whatever the path that produced it. The builders
    /// covered one by one below hold each verb's own keys; this holds
    /// the floor they all stand on.
    #[test]
    fn every_mutating_document_carries_the_contract_floor() {
        let documents = vec![
            build_response("localhost/kuma:latest", &[]).document(),
            switch_preview_response("localhost/kuma:latest", false, &[]).document(),
            switch_staged_response("localhost/kuma:latest", reboot_action()).document(),
            sync_response(Vec::new(), false, &[]).document(),
            clean_response(0, 0, 0, false, 0, false, None).document(),
            update_preview_response("localhost/kuma:latest", Value::Null, Value::Null, true)
                .document(),
            update_staged_response("localhost/kuma:latest", true, Value::Null, Value::Null)
                .document(),
            check_composed_response(
                "localhost/kuma-base:latest",
                true,
                false,
                Value::Null,
                Value::Null,
                serde_json::json!([]),
                &[],
            )
            .document(),
            check_unlocked_response(
                "quay.io/fedora/fedora-bootc:44",
                Value::Null,
                serde_json::json!([]),
                Action::new("build", "kuma build", "record what this declaration resolves to"),
            )
            .document(),
            check_locked_response(
                "quay.io/fedora/fedora-bootc:44",
                false,
                "sha256:abc",
                Value::Null,
                serde_json::json!([]),
                &[],
            )
            .document(),
            install_preview_response(
                "/dev/vda",
                "localhost/kuma:latest",
                false,
                false,
                None,
                &[],
                Vec::new(),
                Action::new("install", "kuma install --yes", "write it"),
            )
            .document(),
            install_done_response(
                "/dev/vda",
                "localhost/kuma:latest",
                "me",
                "shape-test",
                false,
                reboot_action(),
            )
            .document(),
            hibernate_preview_response(
                false,
                16384,
                "/dev/vda".to_string(),
                Vec::new(),
                Action::new("apply", "kuma hibernate --yes", "make it"),
            )
            .document(),
            hibernate_off_response(
                true,
                true,
                true,
                true,
                Action::new("apply", "kuma hibernate --off --yes", "take it away"),
            )
            .document(),
        ];
        for doc in &documents {
            assert_eq!(doc.get("ok"), Some(&serde_json::Value::Bool(true)));
            assert!(
                doc.get("actions").and_then(|a| a.as_array()).is_some(),
                "actions ride every mutating document: {doc}"
            );
        }
    }

    #[test]
    fn the_document_shapes_are_the_published_surface() {
        shape(&build_response("t", &[]).document(), &["ok", "built", "tag", "actions"]);
        shape(
            &switch_preview_response("t", false, &[]).document(),
            &["ok", "dry_run", "tag", "image_built", "actions"],
        );
        shape(
            &switch_staged_response("t", reboot_action()).document(),
            &["ok", "staged", "tag", "actions"],
        );
        shape(
            &sync_response(Vec::new(), false, &[]).document(),
            &["ok", "converged", "baked_declaration_behind", "actions"],
        );
        shape(
            &clean_response(1, 2, 3, true, 4, true, Some(5)).document(),
            &[
                "ok",
                "containers_removed",
                "images_pruned",
                "base_images_pruned",
                "live_image_pruned",
                "root_images_pruned",
                "menu_cache_removed",
                "freed_bytes",
                "actions",
            ],
        );
        shape(
            &update_preview_response("t", Value::Null, Value::Null, true).document(),
            &["ok", "dry_run", "built", "staged", "tag", "changes", "fedora_release", "actions"],
        );
        shape(
            &update_staged_response("t", true, Value::Null, Value::Null).document(),
            &["ok", "staged", "up_to_date", "tag", "changes", "fedora_release", "actions"],
        );
        shape(
            &update_staged_response("t", false, Value::Null, Value::Null).document(),
            &["ok", "staged", "up_to_date", "tag", "changes", "fedora_release", "actions"],
        );
        shape(
            &check_composed_response(
                "b",
                true,
                false,
                Value::Null,
                Value::Null,
                serde_json::json!([]),
                &[],
            )
            .document(),
            &[
                "ok",
                "composed",
                "locked",
                "base",
                "manifest_changed",
                "fedora_release",
                "updates",
                "waiting",
                "actions",
            ],
        );
        shape(
            &check_unlocked_response(
                "b",
                Value::Null,
                serde_json::json!([]),
                Action::new("build", "kuma build", "w"),
            )
            .document(),
            &["ok", "locked", "base", "fedora_release", "waiting", "actions"],
        );
        shape(
            &check_locked_response(
                "b",
                false,
                "sha256:abc",
                Value::Null,
                serde_json::json!([]),
                &[],
            )
            .document(),
            &["ok", "locked", "base", "moved", "digest", "fedora_release", "waiting", "actions"],
        );
        shape(
            &install_preview_response(
                "/dev/vda",
                "i",
                false,
                false,
                None,
                &["account name"],
                Vec::new(),
                Action::new("install", "kuma install --yes", "write it"),
            )
            .document(),
            &[
                "ok",
                "dry_run",
                "installed",
                "disk",
                "image",
                "image_local",
                "encrypted",
                "swap_mib",
                "asks",
                "layout",
                "actions",
            ],
        );
        shape(
            &install_done_response("/dev/vda", "i", "me", "host", false, reboot_action())
                .document(),
            &["ok", "installed", "disk", "image", "user", "hostname", "encrypted", "actions"],
        );
        shape(
            &hibernate_preview_response(
                false,
                16384,
                "/dev/vda".to_string(),
                Vec::new(),
                Action::new("apply", "kuma hibernate --yes", "make it"),
            )
            .document(),
            &["ok", "dry_run", "repairing", "swap_mib", "device", "warnings", "actions"],
        );
        shape(
            &hibernate_off_response(
                true,
                true,
                true,
                true,
                Action::new("apply", "kuma hibernate --off --yes", "take it away"),
            )
            .document(),
            &["ok", "dry_run", "swapfile", "fstab_lines", "kargs", "lid", "actions"],
        );
    }

    #[test]
    fn the_upgrade_check_document_keeps_its_shape() {
        let action = Action::new(
            "upgrade",
            "kuma upgrade --yes",
            "add your setup to the new version. It's used after you restart",
        );
        let doc = upgrade_check_response(
            "ghcr.io/letdown2491/kuma:niri",
            false,
            (Some("45.0.1".to_string()), Some("sha256:aaa".to_string())),
            (Some("45.0.1".to_string()), Some("sha256:bbb".to_string())),
            &DeltaVerdict::Unknown,
            &[action],
        )
        .document();
        shape(
            &doc,
            &[
                "ok", "check", "lane", "origin", "running", "release", "current", "status",
                "actions",
            ],
        );
        assert_eq!(doc.get("status"), Some(&"unknown".into()));
        assert_eq!(doc.get("current"), Some(&serde_json::Value::Bool(false)));
    }

    /// #158: a computer without a desktop has no release, and
    /// `upgrade --check --json` says so with `lane: none` and `ok: true`
    /// instead of an error a program would have to recognise by wording.
    #[test]
    fn the_upgrade_check_without_a_release_says_lane_none() {
        let doc = upgrade_none_response().document();
        shape(&doc, &["ok", "check", "lane", "actions"]);
        assert_eq!(doc.get("ok"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(doc.get("lane"), Some(&"none".into()));
    }

    /// #166: kuma-shell reads inside the update documents, one level
    /// below the keys the shape tests hold. Each name here is one its
    /// Kuma Updates panel parses (kumaUI's updates.rs).
    #[test]
    fn what_kuma_shell_reads_inside_the_update_checks_holds() {
        let moved = vec![updates::Move {
            name: "openssl".into(),
            from: "3.5.1-1.fc45".into(),
            to: "3.5.1-2.fc45".into(),
            severity: Some("Important"),
        }];
        let doc = updates_json("dnf", Ok(&moved));
        shape(&doc, &["checked", "source", "moved", "security"]);
        shape(&doc["moved"][0], &["name", "from", "to", "severity"]);
        assert_eq!(doc["moved"][0]["name"], "openssl");
        assert_eq!(doc["security"], 1);
        let failed = updates_json("dnf", Err("no network".into()));
        shape(&failed, &["checked", "source", "error"]);
        assert_eq!(failed["checked"], false);

        for (fetch, lane) in [(true, "fetch"), (false, "delta")] {
            let doc = upgrade_check_response(
                "ghcr.io/letdown2491/kuma:niri",
                fetch,
                (Some("45.12.0".to_string()), Some("sha256:aaa".to_string())),
                (Some("45.13.0".to_string()), Some("sha256:bbb".to_string())),
                &DeltaVerdict::Behind,
                &[],
            )
            .document();
            assert_eq!(doc["lane"], lane);
            assert_eq!(doc["status"], "behind");
            shape(&doc["running"], &["version", "digest"]);
            shape(&doc["release"], &["version", "digest"]);
            assert_eq!(doc["running"]["version"], "45.12.0");
            assert_eq!(doc["release"]["version"], "45.13.0");
        }
        // the shell knows these three statuses and no others
        assert_eq!(DeltaVerdict::Current.name(), "current");
        assert_eq!(DeltaVerdict::Behind.name(), "behind");
        assert_eq!(DeltaVerdict::Unknown.name(), "unknown");
    }

    /// #166: `upgrade --yes --json` closes with the document the panel
    /// reads `staged` and `version` from, to offer a restart and name
    /// the release.
    #[test]
    fn the_upgrade_documents_keep_their_shape() {
        let doc = upgrade_staged_response(
            Some("45.13.0".to_string()),
            Some("sha256:bbb".to_string()),
            reboot_action(),
        )
        .document();
        shape(&doc, &["ok", "staged", "version", "digest", "actions"]);
        assert_eq!(doc["staged"], true);
        assert_eq!(doc["version"], "45.13.0");
        let doc = upgrade_current_response("ghcr.io/letdown2491/kuma:niri").document();
        shape(&doc, &["ok", "staged", "current", "origin", "actions"]);
        assert_eq!(doc["staged"], false);
    }

    /// #67: the delta lane's verdict comes from the record the lane
    /// writes, not from the booted digest — a delta machine boots its
    /// own build, whose digest can never equal the release's, and the
    /// old compare reported it a step behind forever. `Unknown` is the
    /// no-record case: a reason to say so, not to claim a step behind.
    #[test]
    fn the_delta_verdict_needs_a_record_to_say_current() {
        let record = lock::Release {
            reference: "ghcr.io/letdown2491/kuma:niri".to_string(),
            digest: "sha256:aaa".to_string(),
            version: Some("45.0.1".to_string()),
        };
        assert!(matches!(delta_verdict(Some(&record), "sha256:aaa"), DeltaVerdict::Current));
        assert!(matches!(delta_verdict(Some(&record), "sha256:bbb"), DeltaVerdict::Behind));
        assert!(matches!(delta_verdict(None, "sha256:aaa"), DeltaVerdict::Unknown));
    }

    /// #69: the running system's VERSION_ID, quotes and whitespace off.
    #[test]
    fn the_systems_version_id_survives_quoting() {
        let text = "NAME=\"Fedora Linux\"\nVERSION=\"45 (Container Image)\"\nVERSION_ID=\"45\"\nID=fedora\n";
        assert_eq!(version_id_of(Some(text)).as_deref(), Some("45"));
        assert_eq!(version_id_of(Some(text.trim_end())).as_deref(), Some("45"));
    }

    /// A host that does not say stays quiet — the same courtesy
    /// fedora_release_of extends an unreadable image.
    #[test]
    fn a_host_without_a_version_id_stays_quiet() {
        assert_eq!(version_id_of(Some("NAME=\"Fedora Linux\"\nID=fedora\n")), None);
        assert_eq!(version_id_of(Some("VERSION_ID=\"\"\n")), None);
        assert_eq!(version_id_of(None), None);
    }

    /// The one preview marker, on the paths that are previews and
    /// nowhere else: `dry_run` present exactly when the verb did not
    /// run, so a caller tells them apart in the document alone.
    #[test]
    fn dry_run_marks_previews_and_only_previews() {
        assert_eq!(
            switch_preview_response("t", false, &[]).document().get("dry_run"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(switch_staged_response("t", reboot_action()).document().get("dry_run"), None);
        assert_eq!(
            update_preview_response("t", Value::Null, Value::Null, true).document().get("dry_run"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            update_staged_response("t", true, Value::Null, Value::Null).document().get("dry_run"),
            None
        );
        assert_eq!(
            install_preview_response(
                "/dev/vda",
                "i",
                false,
                false,
                None,
                &[],
                Vec::new(),
                Action::new("install", "kuma install --yes", "write it")
            )
            .document()
            .get("dry_run"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            install_done_response("/dev/vda", "i", "me", "host", false, reboot_action())
                .document()
                .get("dry_run"),
            None
        );
        assert_eq!(
            hibernate_preview_response(
                false,
                16384,
                "/dev/vda".to_string(),
                Vec::new(),
                Action::new("apply", "kuma hibernate --yes", "make it")
            )
            .document()
            .get("dry_run"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            hibernate_off_response(
                true,
                true,
                true,
                true,
                Action::new("apply", "kuma hibernate --off --yes", "take it away",)
            )
            .document()
            .get("dry_run"),
            Some(&serde_json::Value::Bool(true))
        );
    }

    /// Doctor prints `kuma sync` as the fix for a failed converger, and
    /// a converger fails often enough to spend StartLimitBurst, after
    /// which systemd refuses to start it at all. If the reset does not
    /// come first, the fix the tool prescribes cannot run in the state
    /// the tool prescribes it for.
    #[test]
    fn sync_clears_a_spent_start_limit_before_starting() {
        let calls = convergence_calls(&["kuma-flatpak-sync.service", "kuma-brew-sync.service"]);
        let verbs: Vec<&String> = calls.iter().map(|(call, _)| &call[2]).collect();
        assert_eq!(verbs, ["reset-failed", "start"], "reset-failed must precede start");
        for (call, must_succeed) in &calls {
            assert_eq!(call[0], "sudo");
            assert!(
                call.contains(&"kuma-flatpak-sync.service".to_string())
                    && call.contains(&"kuma-brew-sync.service".to_string()),
                "both calls name every unit being converged"
            );
            // A healthy unit has nothing to reset, so requiring the
            // reset to succeed would fail syncs that had no problem.
            assert_eq!(*must_succeed, call[2] == "start");
        }
    }

    /// A disk image that boots to a black screen after a correct
    /// password is indistinguishable from a broken install, and the
    /// only thing standing between somebody and that afternoon is this
    /// line of text. It has to carry both of the things a plain qemu
    /// invocation does not supply.
    #[test]
    fn the_boot_hint_supplies_firmware_and_a_gpu() {
        let hint = disk_image_boot_hint(Path::new("/var/tmp/kuma-target.raw"));
        assert!(hint.contains("OVMF_CODE.fd"), "no firmware, no boot at all");
        assert!(hint.contains("OVMF_VARS.fd"));
        assert!(hint.contains("/var/tmp/kuma-target.raw"));
        // The half that took a black screen to find.
        for arg in VM_GPU_ARGS {
            assert!(hint.contains(arg), "missing {arg}");
        }
        assert!(hint.contains(VM_GPU_ENV), "guest GL would reach the host GPU");
    }

    /// The deletion policy for composed bases, without a podman: only
    /// tags shaped like kuma's own content tags go, and never one the
    /// declaration or its lock still points at.
    #[test]
    fn stale_base_tags_spare_the_live_and_the_hand_named() {
        let listed = "localhost/kuma-base:maaaaaaaaaaaa\n\
                      localhost/kuma-base:mbbbbbbbbbbbb\n\
                      localhost/kuma-base:spike3\n\
                      localhost/kuma:latest\n";
        let keep = vec!["localhost/kuma-base:maaaaaaaaaaaa".to_string()];
        assert_eq!(
            super::stale_base_tags(listed, &keep),
            vec!["localhost/kuma-base:mbbbbbbbbbbbb".to_string()]
        );
        // an empty live set (no lock, fresh declaration) still only
        // touches content-shaped tags
        assert_eq!(super::stale_base_tags(listed, &[]).len(), 2);
    }

    /// clap's own verifier over the whole CLI: conflicts naming arguments
    /// that don't exist, groups over missing members, duplicate flags,
    /// and the rest. Cheap, and it covers every verb at once rather than
    /// the one somebody remembered to test.
    #[test]
    fn the_cli_definition_is_coherent() {
        use clap::CommandFactory;
        super::Cli::command().debug_assert();
    }

    /// Every command the docs hand somebody has to parse against the CLI
    /// that exists.
    ///
    /// Living with the machine proves the CLI works and cannot prove the
    /// docs still describe it: a renamed flag is noticed the moment it is
    /// typed, and the page saying the old name is a page its author never
    /// reads again. Both times this project shipped stale documentation
    /// it was found by somebody reading the file on purpose, which is not
    /// a mechanism.
    ///
    /// This asserts the words parse, not that the command works. What the
    /// command does is proven by CI where CI can reach it and by use
    /// where it cannot, and neither of those ever looks at the docs.
    #[test]
    fn every_documented_command_parses_against_this_cli() {
        use clap::Parser;
        let mut checked = 0;
        for doc in crate::config::GUIDES.iter().chain(&["README.md"]) {
            for cmd in crate::config::documented_commands(doc) {
                // Up to a pipe or a redirect, which are the shell's.
                let mut words =
                    cmd.split_whitespace().take_while(|w| !["|", ">", "<"].contains(w)).peekable();
                words.next_if_eq(&"sudo");
                // The docs also give curl, dd, chmod and cargo, which are
                // not kuma's to validate.
                if words.next() != Some("kuma") {
                    continue;
                }
                let argv: Vec<&str> = std::iter::once("kuma").chain(words).collect();
                match super::Cli::try_parse_from(&argv) {
                    Err(e) if e.kind() != clap::error::ErrorKind::DisplayVersion => {
                        panic!("{doc} tells somebody to run `{cmd}`, which this kuma rejects:\n{e}")
                    }
                    _ => {}
                }
                checked += 1;
            }
        }
        assert!(checked > 15, "expected the docs to be full of kuma commands, found {checked}");
    }

    /// The verbs the one list names take a --json flag, and clap still
    /// calls it that. The two-list drift this test used to police by
    /// grepping this file's own source is retired: one or-pattern now
    /// answers both "is this verb mutating" and "what did its --json
    /// say", and a variant it listed without a json field would not
    /// compile — Install being in one list and not the other was the
    /// shipped shape of that drift. What remains outside the type
    /// system is clap's side — a flag renamed there would silently
    /// stop binding the pattern's field — so that is what is asserted.
    #[test]
    fn the_mutating_verbs_take_the_flag_the_one_list_binds() {
        use clap::CommandFactory;
        let mutating = [
            "build",
            "switch",
            "update",
            "rollback",
            "sync",
            "clean",
            "add",
            "capture",
            "remove",
            "hibernate",
            "install",
        ];
        for verb in mutating {
            let sub = Cli::command()
                .get_subcommands()
                .find(|s| s.get_name() == verb)
                .unwrap_or_else(|| panic!("{verb} is not a verb any more; update this list"))
                .clone();
            assert!(
                sub.get_arguments().any(|a| a.get_id() == "json"),
                "{verb} is treated as a json-mode verb and does not take --json"
            );
        }
    }

    /// What `kuma init` writes is the first declaration anybody has, and
    /// nothing parsed it. It also pinned a base, which opts a newcomer
    /// out of the composed base every published image is built on,
    /// before they know that is a choice.
    #[test]
    fn the_starter_declaration_parses_and_composes_its_own_base() {
        let config: crate::config::Config =
            toml::from_str(STARTER).expect("the starter declaration parses");
        config.validate().expect("the starter declaration validates");
        assert!(
            config.system.base.is_none(),
            "the first declaration a stranger gets should compose a base, not name one"
        );
    }

    /// The installer's default image and the workflow that publishes it
    /// are the same string written in two languages, and nothing else
    /// compares them. Get the owner, the package name or the tag scheme
    /// out of step and `kuma install` defaults to a ref that does not
    /// exist, which is discovered by somebody trying to install rather
    /// than by anything here.
    /// Three places key work off the repository without its tag — the
    /// policy stanza, the registries.d scope and doctor's lookup — and
    /// they have to spell it the same way or the machine requires a
    /// signature under a name nothing grades. They share one derivation
    /// now; this pins what it derives.
    #[test]
    fn the_published_repo_is_the_published_image_without_its_tag() {
        let repo = super::published_repo();
        assert!(!repo.is_empty());
        assert!(super::PUBLISHED_IMAGE.starts_with(repo));
        assert!(
            super::PUBLISHED_IMAGE[repo.len()..].starts_with(':'),
            "published_repo left something other than a tag behind"
        );
        assert!(!repo.contains(':'), "a tag survived into the repository name");
    }

    /// Reading an image's os-release must never be able to fetch one.
    /// podman's default is `--pull=missing`, and with it `update --check`
    /// downloads a base it documents itself as not pulling, while
    /// `update` reads the *post-move* release before its own pull and so
    /// reports no move across a Fedora major. The flag is the whole fix,
    /// which makes it exactly the kind of thing a tidy-up deletes.
    #[test]
    fn reading_an_images_os_release_never_pulls_it() {
        let argv = super::os_release_argv("example.invalid/image:tag", "$VERSION_ID");
        assert!(
            argv.iter().any(|a| a == "--pull=never"),
            "os-release reads must not be able to pull: {argv:?}"
        );
        assert!(argv.iter().any(|a| a.contains("VERSION_ID")));
    }

    #[test]
    fn the_default_image_is_the_one_the_workflow_publishes() {
        let workflow = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.github/workflows/publish.yml"
        ))
        .unwrap();
        // Assert the shape, not the spelling. The first version of this
        // matched one literal line of YAML and broke the moment that line
        // was rewritten to add a second tag, which is a test failing over
        // its own phrasing rather than over anything being wrong. What
        // has to hold is that the workflow builds `ghcr.io/<owner>/kuma`,
        // tags it with its `example` input, and can produce the tag the
        // installer defaults to.
        let (repo, tag) = super::PUBLISHED_IMAGE.rsplit_once(':').unwrap();
        let owner = repo.strip_prefix("ghcr.io/").unwrap().strip_suffix("/kuma").unwrap();
        assert!(
            workflow.contains(r#"repo="ghcr.io/$owner/kuma""#),
            "publish.yml no longer builds a ghcr.io/<owner>/kuma reference"
        );
        assert!(
            workflow.contains(r#"echo "remote=$repo:${{ steps.guard.outputs.example }}""#),
            "publish.yml no longer tags the image with its guarded example input"
        );
        assert!(
            workflow.contains(&format!("options: [{tag}]"))
                || workflow.contains(&format!("options: [{tag}, "))
                || workflow.contains(&format!(", {tag}]")),
            "publish.yml cannot publish the tag `{tag}` that kuma install defaults to"
        );
        assert_eq!(owner, owner.to_lowercase(), "ghcr rejects an uppercase path");
        // The default tracks rather than pins: the pinned tag carries a
        // version, and pointing installs at one would freeze every new
        // machine on whatever was current when this line was written.
        assert!(!tag.contains(char::is_numeric), "the default should be the moving tag");
    }

    /// A Fedora major arriving unannounced is the failure this exists to
    /// prevent, so the quiet cases matter as much as the loud one: a
    /// release that did not move, and a release that could not be read,
    /// must both say nothing rather than invent a change.
    #[test]
    fn a_release_change_is_announced_and_a_non_change_is_not() {
        let f = |s: &str| Some(s.to_string());
        assert_eq!(super::release_move(&f("44"), &f("45")), Some(("44".into(), "45".into())));
        assert_eq!(super::release_move(&f("44"), &f("44")), None);
        assert_eq!(super::release_move(&None, &f("45")), None);
        assert_eq!(super::release_move(&f("44"), &None), None);
        assert_eq!(super::release_move(&None, &None), None);

        let moved = super::release_move(&f("44"), &f("45"));
        let json = super::release_move_json(moved.as_ref(), &f("45"));
        assert_eq!(json["changed"], true);
        assert_eq!(json["from"], "44");
        assert_eq!(json["to"], "45");
        assert_eq!(json["current"], "45");

        // The steady state still reports where the machine is, because
        // "which Fedora am I on" should not require a release change to
        // become answerable.
        let json = super::release_move_json(None, &f("44"));
        assert_eq!(json["changed"], false);
        assert_eq!(json["current"], "44");
        assert!(json["from"].is_null());
    }

    /// `kuma update --json` is how an agent learns what an update did to
    /// the machine, so the change set has to be in the document and not
    /// only in the human text. Null when there was no previous lock to
    /// compare against (the first build), which is different from an
    /// update that moved nothing.
    #[test]
    fn update_json_carries_what_moved() {
        assert!(super::lock_diff_json(None).is_null());

        let moved = crate::lock::LockDiff {
            base_from: "sha256:old".into(),
            base_to: "sha256:new".into(),
            changed: vec![("bootc".into(), "1.16.6".into(), "1.16.7".into())],
            added: vec!["newpkg".into()],
            removed: vec![],
        };
        let json = super::lock_diff_json(Some(&moved));
        assert_eq!(json["base"]["moved"], true);
        assert_eq!(json["base"]["from"], "sha256:old");
        assert_eq!(json["rpm"]["changed"][0]["name"], "bootc");
        assert_eq!(json["rpm"]["changed"][0]["to"], "1.16.7");
        assert_eq!(json["rpm"]["added"][0], "newpkg");
        assert!(json["rpm"]["removed"].as_array().unwrap().is_empty());
    }

    /// Digests are 64 hex characters and nobody reads them; the report is
    /// unreadable if two of them wrap the terminal.
    #[test]
    fn digests_are_shortened_for_humans() {
        assert_eq!(
            super::short("sha256:3e9f042245cf5be2c092b85b5091743b8e47fd57965c512cc4352ca1ac22daa7"),
            "sha256:3e9f042245cf"
        );
        // and something already short, or not a digest at all, survives
        assert_eq!(super::short("sha256:abc"), "sha256:abc");
    }

    #[test]
    fn schema_reflects_the_parser_types() {
        let schema = serde_json::to_value(schemars::schema_for!(crate::config::Config)).unwrap();
        // unknown keys rejected at the root, same as serde does
        assert_eq!(schema["additionalProperties"], false);
        assert!(schema["properties"]["packages"].is_object());
        let text = serde_json::to_string(&schema).unwrap();
        // enum variants and field docs ride along for agents
        assert!(text.contains("\"niri\""));
        assert!(text.contains("password_hash"));
        assert!(text.contains("crypt(5)"));
    }

    #[test]
    fn the_switcher_blocks_are_found_and_an_older_store_is_not() {
        // kumaUI 0.16.0's store, as its own golden writes it
        let new = "output \"DP-1\" {\n    scale 1.25\n}\n\
                   // kuma-shell's app switcher replaces niri's: niri's is off, and its keys reach the shell\n\
                   recent-windows {\n    off\n}\n\
                   binds {\n    \
                   Alt+Tab { spawn \"kuma-shell\" \"msg\" \"switcher\" \"next\"; }\n    \
                   Alt+Shift+Tab { spawn \"kuma-shell\" \"msg\" \"switcher\" \"back\"; }\n    \
                   Alt+grave { spawn \"kuma-shell\" \"msg\" \"switcher\" \"windows\"; }\n}\n";
        assert!(has_switcher_blocks(new));
        // a store from before 0.16.0: displays and kuma-term's rule only
        let old = "output \"DP-1\" {\n    scale 1.25\n}\n\
                   window-rule {\n    match app-id=\"^kuma-term$\"\n    draw-border-with-background false\n}\n";
        assert!(!has_switcher_blocks(old));
        assert!(!has_switcher_blocks(""));
    }

    /// The load runs under sh in the guest whatever its login shell is:
    /// the local sh unquotes the command, and ssh hands the guest
    /// `sh -c '<script>'`.
    #[test]
    fn the_vm_load_runs_under_sh_in_the_guest() {
        assert!(!VM_REMOTE_LOAD.contains('\''));
        let command = vm_load_command("localhost/kuma:latest", "");
        let remote = command.split("kuma@localhost ").nth(1).unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("printf %s {remote}")])
            .output()
            .unwrap();
        let handed = String::from_utf8(out.stdout).unwrap();
        assert_eq!(handed, format!("sh -c '{VM_REMOTE_LOAD}'"));
    }

    #[test]
    fn the_workspace_blocks_are_found() {
        // kumaUI 0.19.0's store, as its own test writes it
        let named = "output \"eDP-1\" {\n    scale 1\n}\n\
                     workspace \"Inbox\" {\n    open-on-output \"eDP-1\"\n}\n";
        assert!(has_workspace_blocks(named));
        assert!(!has_workspace_blocks("output \"eDP-1\" {\n    scale 1\n}\n"));
        // A bind or a rule that only mentions a workspace isn't one.
        assert!(!has_workspace_blocks("binds {\n    Mod+1 { focus-workspace \"Inbox\"; }\n}\n"));
    }

    #[test]
    fn rollback_facts_read_the_slots() {
        // no rollback slot (fresh install): nothing to land on
        let json = serde_json::json!({"status": {"booted": {"image": {}}, "rollback": null}});
        assert!(super::rollback_facts(&json).is_none());

        // rollback present, digest-pinned target; staged would be discarded
        let json = serde_json::json!({"status": {
            "staged": {"image": {}},
            "rollback": {"image": {
                "image": {"image": "localhost/kuma:latest"},
                "imageDigest": "sha256:0123456789abcdef0123456789abcdef",
            }},
        }});
        let (target, staged) = super::rollback_facts(&json).unwrap();
        assert_eq!(target, "localhost/kuma:latest (0123456789ab)");
        assert!(staged);

        // digest missing or odd: the tag alone still names the target
        let json = serde_json::json!({"status": {
            "rollback": {"image": {"image": {"image": "localhost/kuma:latest"}}},
        }});
        let (target, staged) = super::rollback_facts(&json).unwrap();
        assert_eq!(target, "localhost/kuma:latest");
        assert!(!staged);
    }

    #[test]
    fn generated_hash_is_valid_config_material() {
        // hash_password's 656k rounds take ~13s in a debug build — hash at
        // the spec minimum instead (still a real rounds= hash, so the '='
        // path is exercised) and validate the production shape statically.
        let real = super::hash_with("kuma", sha_crypt::Params::new(1_000).unwrap()).unwrap();
        assert!(real.starts_with("$6$"));

        // The salt has to survive crypt(3) unchanged. sha512-crypt
        // truncates it to 16 characters, and PAM authenticates by
        // string-comparing crypt(password, stored) against stored, so a
        // salt longer than that hashes correctly and still fails every
        // login: libcrypt echoes back a shorter string than the one we
        // wrote. sha-crypt's own salt generator produces 22 characters
        // and would do exactly this.
        let salt = real.split('$').nth(3).expect("$6$rounds=N$salt$hash");
        assert!(salt.len() <= 16, "salt {salt:?} is {} chars, crypt(3) keeps 16", salt.len());

        for hash in [real.as_str(), "$6$rounds=656000$0aQ8mNcQ$abc./XYZ"] {
            // must survive the [user] password_hash validation round-trip
            let config: crate::config::Config = toml::from_str(&format!(
                "schema_version = 1\n[user]\nname = \"m\"\npassword_hash = '{hash}'\n"
            ))
            .unwrap();
            config.validate().unwrap();
        }
    }
}
