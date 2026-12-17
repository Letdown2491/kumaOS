use anyhow::{bail, Context, Result};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The declaration schema this kuma speaks. Do not bump it alone:
/// `validate` takes this exact number and nothing older, so a bare bump
/// refuses every declaration already written, which docs/contract.md
/// promises never happens. Teach it to accept the older numbers first.
/// A bump is needed when the declaration gains a TOP-LEVEL SECTION: unknown top-level sections
/// are invisible to an older kuma's delta compiler (its tolerant read
/// ignores them), and that compiler's next upgrade then COPYs the
/// machine's declaration over the baked one — erasing the release's
/// new section from the machine without a word. The schema bump is the
/// only thing that turns that silent loss into the delta's loud
/// "the delta compiler predates the release" refusal. New fields
/// inside KNOWN sections need no bump: `deny_unknown_fields` makes an
/// older compiler refuse them on sight.
pub const CURRENT_SCHEMA: u32 = 1;
// The compose environment a compose runs in when a declaration names
// none. It followed the quay float until the 2026-09-30 boot failures
// got blamed on the float — a composed base whose install writes
// "version": null into .bootc-aleph.json, which bootupd's reader
// refuses (#18) — and was pinned by digest to a ghcr mirror of the
// last float that installed green. The pin guarded nothing: its tools
// proved byte-identical to the floating env's, and the real root cause
// was kuma's own composed bases carrying no version label, fixed in
// the generated Containerfile and base-independent. The float is
// followed again; the heartbeat below is its tripwire. The mirror
// package (kuma-compose-env) is the pin's leftover; its last-good tag
// now names the September float the pin served and has no consumer.
//
// The 45 bump (2026-11-04) rode the GA digest
// sha256:8076cf4ff9d1fda1fcc759c021b8c317fe2b687ae51259e45917c95fed3308bc
// (built 2026-10-31, the release compose) — the tag was frozen at GA and
// only moves once base-images grows its 45 renovate lane. It moved
// sooner: by 2026-11-05 the digest answered manifest unknown and :45
// served sha256:c3cccbe8c7263cfc610ca9697cf4e0a34bb5b590b394f413f1c159ef63fb15ac.
// The float is followed again; the heartbeat below is its tripwire. The
// compose env runs rpm-ostree 2026.3, which knows F45's relocated
// repo configs (/usr/share/dnf5/repos.d); older envs are the failure
// mode. See docs/dev/research/45.0.0-*-research.md and -precode-testing.md.
pub const DEFAULT_BASE: &str = "quay.io/fedora/fedora-bootc:45";

/// A kuma system declaration: the one file that describes a machine.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    #[serde(default)]
    pub system: System,
    #[serde(default)]
    pub user: Option<User>,
    /// Additional accounts, keyed by name. The primary lives in [user]
    /// forever — the corpus promise makes that permanent — so this key
    /// does not overclaim the complete set. Each account carries the
    /// same schema and defaults as [user], minus the name field: the
    /// username is the table key.
    #[serde(default)]
    pub other_users: BTreeMap<String, AdditionalUser>,
    #[serde(default)]
    pub packages: Packages,
    #[serde(default)]
    pub services: Services,
    #[serde(default)]
    pub snapshots: Snapshots,
    /// Offsite copies of what [snapshots] keeps locally. Names the
    /// credential it opens the repository with; never holds it.
    #[serde(default)]
    pub backup: Backup,
    /// Flatpak permission overrides, declared per app and converged per
    /// key. Everything else in the same file stays whoever's it was,
    /// which is what lets Flatseal and kuma both write one app without
    /// deleting each other's lines.
    #[serde(default)]
    pub overrides: Overrides,
    /// The nostr layer: a bunker daemon, its CLI, and the relays they
    /// talk to.
    #[serde(default)]
    pub nostr: Nostr,
}

/// The nostr layer's declaration.
///
/// `enable` gates the whole render: the daemon and CLI binaries, the
/// hardened user unit, the plugin and its bind when they land. Absent
/// and `enable = false` ship nothing — the same grammar as [backup],
/// and a toggle never destroys anything: the vault lives in the login
/// keyring, which is user state an image update does not touch, so a
/// disable is reversible by construction.
///
/// The relays are the bunker's roads, declared as full URLs. Absent,
/// the public relay is the road: a fresh install pairs desktop, web and
/// phone apps with nothing configured, and no tailscale story to
/// maintain — the payload is NIP-44 end-to-end, so the relay carries
/// ciphertext and metadata, not messages. An explicit empty list is the
/// local-only spelling, for a machine whose relay is its own.
#[derive(Debug, Deserialize, Default, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nostr {
    #[serde(default)]
    pub enable: bool,
    /// The relays the bunker talks to, `wss://` to the world and
    /// `ws://` only to loopback — plaintext kind 24133 traffic to
    /// anything else is exactly the shape of mistake a validator
    /// exists to catch. Every entry is validated here, at build: a
    /// typo is a build failure rather than a shrug.
    #[serde(default = "default_relays")]
    pub relays: Vec<String>,
    /// The local relay, which is opt-in now: the public relay is the
    /// default signing road, and a loopback relay is for the machine
    /// that wants its desktop apps pairing with nothing leaving the
    /// house.
    #[serde(default)]
    pub relay: NostrRelay,
    /// The inactivity switch's window, in seconds: after this long
    /// with no unlock and no keep-alive, the daemon locks itself — the
    /// dead man's switch, whose act is the panel's own lock. Absent or
    /// 0 leaves the switch off, the desktop default: the keyring is
    /// PAM-open here, and a switch on by default would lock the bunker
    /// while the person is away. The floor is an hour — a fuse shorter
    /// than that trips on lunch — and a violation is a build failure,
    /// like every other lie the declaration can tell.
    #[serde(default)]
    pub inactivity_lock_secs: Option<u64>,
    /// The tailnet exposure switch: serve the local relay on the
    /// machine's ts.net name. Absent means local-only, because widening
    /// who can reach the relay is a decision about the trust boundary
    /// and the grammar does not make it for anyone — it is not implied
    /// by the relay and tailscaled both being on, a pair of facts that
    /// say nothing about intent. Serving needs the local relay and
    /// tailscaled; the doctor says so when one is missing.
    #[serde(default)]
    pub serve: bool,
}

/// The local relay's switch. Absent means off — the public relay is
/// the default signing road, and the loopback relay is the machine
/// that asks for it by name.
#[derive(Debug, Default, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NostrRelay {
    #[serde(default)]
    pub enable: bool,
}

/// The serde default that says what absence means: the public relay
/// the layer's installs pair against. pub(crate) because the delta
/// compiler diffs a release's baked declaration against the same
/// default the parser fills — one default, read from one place.
pub(crate) fn default_relays() -> Vec<String> {
    vec!["wss://relay.nip46.com".to_string()]
}

/// Local btrfs snapshots of the machine state a declaration cannot
/// reproduce. kuma.toml rebuilds a *system*; it does not rebuild
/// /var/home, and a tool that makes machines feel disposable owes that
/// part an answer.
///
/// Deliberately the cheap half of the problem: this survives a bad
/// update, an overwrite, or a deleted directory, and not a dead disk or
/// a stolen laptop. [backup] is the other half, and it reads from here
/// rather than from the live subvolume, which is why enabling it
/// requires enabling this.
#[derive(Debug, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Snapshots {
    #[serde(default)]
    pub enable: bool,
    /// The btrfs subvolume to snapshot. Snapshots land in
    /// `<target>/.snapshots`, a nested subvolume path btrfs leaves out
    /// of the snapshots themselves, so they never nest.
    #[serde(default = "default_snapshot_target")]
    pub target: String,
    /// A systemd OnCalendar expression: "hourly", "daily", or something
    /// like "*-*-* 03:00:00".
    #[serde(default = "default_snapshot_interval")]
    pub interval: String,
    /// Keep this many of the newest snapshots, whatever their age.
    #[serde(default = "default_keep_recent")]
    pub keep_recent: u32,
    /// Then additionally keep the newest snapshot from each of this many
    /// further days, so the total ceiling is keep_recent + keep_daily.
    #[serde(default = "default_keep_daily")]
    pub keep_daily: u32,
}

fn default_snapshot_target() -> String {
    "/var/home".to_string()
}
fn default_snapshot_interval() -> String {
    "hourly".to_string()
}
fn default_keep_recent() -> u32 {
    6
}
fn default_keep_daily() -> u32 {
    2
}

impl Default for Snapshots {
    fn default() -> Self {
        Self {
            enable: false,
            target: default_snapshot_target(),
            interval: default_snapshot_interval(),
            keep_recent: default_keep_recent(),
            keep_daily: default_keep_daily(),
        }
    }
}

/// Offsite copies of the one thing a rebuild cannot produce.
///
/// [snapshots] survives a mistake; this survives the disk. It reads from
/// a read-only snapshot rather than from the live subvolume, so files
/// cannot change under it mid-run, which is why `enable` here requires
/// `snapshots.enable` and says so at `kuma check` rather than at 3am.
///
/// **The credential is named here and held on the machine, and that is
/// not a hole in the declaration.** A declaration is written to be
/// committed and is baked world-readable into an image, which is the
/// wrong place for a secret and the same boundary capture.rs draws
/// around [user]. Naming it keeps this file complete: that a credential
/// exists, and what it is called, is declared here; only its value lives
/// elsewhere. The practical consequence is about recovery rather than
/// about the file, namely that restoring a machine takes two things
/// instead of one.
#[derive(Debug, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    #[serde(default)]
    pub enable: bool,
    /// A restic repository, spelled the way restic spells it:
    /// `s3:https://host/bucket`, `sftp:user@host:/path`,
    /// `rclone:remote:path`, `b2:bucket`.
    ///
    /// One string rather than a `provider` key beside it, because
    /// restic's own scheme prefix already says which backend this is and
    /// two places to say one thing can disagree.
    #[serde(default)]
    pub repo: String,
    /// The name of the credential this repository is opened with, never
    /// the credential. The machine holds the value at
    /// `/var/lib/kuma/secrets/<secret>.env`, 0600 root, put there by
    /// hand.
    #[serde(default = "default_backup_secret")]
    pub secret: String,
    /// A systemd OnCalendar expression, as in [snapshots].
    #[serde(default = "default_backup_interval")]
    pub interval: String,
    /// Retention handed to `restic forget`. Zero disables that tier;
    /// all three at zero is refused, since it would delete every
    /// snapshot on the run that made it.
    #[serde(default = "default_backup_keep_daily")]
    pub keep_daily: u32,
    #[serde(default = "default_backup_keep_weekly")]
    pub keep_weekly: u32,
    #[serde(default = "default_backup_keep_monthly")]
    pub keep_monthly: u32,
    /// Excluded on top of the curated set, never instead of it. The
    /// curated entries are the trees a declaration already rebuilds, so
    /// dropping them would mean paying to store what kuma can recreate.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Carry `/etc/NetworkManager/system-connections` alongside home.
    ///
    /// **Off by default, which is a deliberate trade rather than an
    /// oversight.** Those files are the one thing on the machine nothing
    /// else can recreate: not this declaration, which calls them out of
    /// scope, not the image, which ships the directory empty, and not
    /// home, since they live in /etc. Restore without them and you retype
    /// every network password from memory.
    ///
    /// They are also a per-network passphrase in the clear, so including
    /// them puts those in the repository. restic encrypts client-side, so
    /// the far end never sees them, but it is still a decision rather
    /// than a default, and the conservative answer is the one that does
    /// not move secrets off the machine on somebody's behalf.
    ///
    /// The cost of that default is that a working backup quietly omits
    /// the only unrecoverable thing, so `kuma doctor` says which way this
    /// is set. An omission you read on an ordinary day is a choice; one
    /// you discover during a restore is a trap.
    #[serde(default)]
    pub network_connections: bool,
}

fn default_backup_secret() -> String {
    "backup".to_string()
}
fn default_backup_interval() -> String {
    "daily".to_string()
}
fn default_backup_keep_daily() -> u32 {
    7
}
fn default_backup_keep_weekly() -> u32 {
    4
}
fn default_backup_keep_monthly() -> u32 {
    6
}

impl Default for Backup {
    fn default() -> Self {
        Self {
            enable: false,
            repo: String::new(),
            secret: default_backup_secret(),
            interval: default_backup_interval(),
            keep_daily: default_backup_keep_daily(),
            keep_weekly: default_backup_keep_weekly(),
            keep_monthly: default_backup_keep_monthly(),
            exclude: Vec::new(),
            network_connections: false,
        }
    }
}

/// The primary account, created and converged by a boot service, not at
/// image build time, because /home is machine state (/var/home) and an
/// image-built home directory never materializes on `bootc switch`.
#[derive(Debug, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct User {
    pub name: String,
    /// Login shell by name ("fish"); the binary must exist in the image,
    /// checked at build time.
    #[serde(default)]
    pub shell: Option<String>,
    /// Converged additively: declared groups are ensured, groups granted
    /// imperatively on the machine are left alone.
    #[serde(default = "default_groups")]
    pub groups: Vec<String>,
    /// crypt(5) hash (e.g. `openssl passwd -6`), applied only when the
    /// account is first created; after that the password is machine state.
    #[serde(default)]
    pub password_hash: Option<String>,
    /// OpenSSH public keys, served from /etc/kuma/keys/<name> alongside
    /// the user's own ~/.ssh/authorized_keys (never overwriting it).
    #[serde(default)]
    pub ssh_keys: Vec<String>,
    /// Log this user straight into the desktop at boot (greetd
    /// initial_session). The greeter still appears after logout.
    #[serde(default)]
    pub autologin: bool,
}

/// An account in [other_users.<name>]: the [user] schema minus the
/// name field, with the same defaults — the username is the table key.
/// Deliberately not flattened into [user] or shared with it through
/// serde: flatten is incompatible with deny_unknown_fields, and a typo
/// in [user] must refuse, not become a phantom field.
#[derive(Debug, Default, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdditionalUser {
    /// Login shell by name ("fish"); the binary must exist in the
    /// image, checked at build time.
    #[serde(default)]
    pub shell: Option<String>,
    /// Converged additively: declared groups are ensured, groups
    /// granted imperatively on the machine are left alone.
    #[serde(default = "default_groups")]
    pub groups: Vec<String>,
    /// crypt(5) hash (e.g. `openssl passwd -6`), applied only when the
    /// account is first created; after that the password is machine
    /// state.
    #[serde(default)]
    pub password_hash: Option<String>,
    /// OpenSSH public keys, served from /etc/kuma/keys/<name> alongside
    /// the account's own ~/.ssh/authorized_keys (never overwriting it).
    #[serde(default)]
    pub ssh_keys: Vec<String>,
    /// Log this account straight into the desktop at boot. At most one
    /// account across the whole declaration may hold it true.
    #[serde(default)]
    pub autologin: bool,
}

fn default_groups() -> Vec<String> {
    vec!["wheel".to_string()]
}

#[derive(Debug, Default, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct System {
    /// Unset — the default — means kuma composes its own base from
    /// Fedora's repos (see compose.rs). Set it to any bootc image
    /// reference to build FROM that instead: the escape hatch for
    /// debugging against fedora-bootc, a mirror, or a test tag.
    #[serde(default)]
    pub base: Option<String>,
    /// Trim the composed base's firmware to these packages (members of
    /// compose::FIRMWARE_PACKAGES). Unset ships the broad set: every
    /// vendor's GPU/wifi/audio blobs, so unknown hardware still boots
    /// with everything working. Only meaningful when the base is
    /// composed — an explicit `base` image rejects it.
    #[serde(default)]
    pub firmware: Option<Vec<String>>,
    #[serde(default)]
    pub desktop: Desktop,
    /// Certificate authorities this machine trusts on top of the ones
    /// Fedora ships, keyed by the name each one gets on disk.
    ///
    /// The certificate itself goes in the file, in PEM, because a
    /// declaration that points at a path somewhere else is not one file
    /// any more. A CA certificate is public by construction, which is
    /// what makes that safe here and unsafe for anything in [user].
    #[serde(default)]
    pub ca_certificates: BTreeMap<String, String>,
    /// The login shell accounts made on this machine get, when nothing
    /// else says otherwise.
    ///
    /// Separate from `[user].shell` on purpose. That one describes a
    /// person, so shareable media cannot carry it: a published image
    /// declares no `[user]` at all, which left an image that installs
    /// fish with no way to say "and use it". This is a property of the
    /// image rather than of anybody, so it survives that rule, and
    /// `kuma install` reads it from the declaration baked into whatever
    /// it is installing.
    ///
    /// Not defaulted to a shell kuma ships, because kuma ships none:
    /// fish and the rest come from a declaration's package list, so a
    /// default would refuse to install any image that omitted it.
    #[serde(default)]
    pub shell: Option<String>,
    /// Homebrew in /home/linuxbrew: imperative CLI tools that survive image
    /// updates and need no reboot. Installed by a first-boot service.
    #[serde(default)]
    pub brew: bool,
    /// Pin an IANA timezone (e.g. "America/Denver") in the image. Usually
    /// unset: timezone is machine state, set once via timedatectl and kept
    /// across image updates; `kuma vm` mirrors the host.
    #[serde(default)]
    pub timezone: Option<String>,
    /// Pin /etc/hostname. Usually unset: hostname is machine state
    /// (`hostnamectl set-hostname` persists), and the image ships
    /// /etc/hostname "kuma" as the merge default when unset.
    #[serde(default)]
    pub hostname: Option<String>,
    /// System locale, e.g. "de_DE.UTF-8". Installs the matching glibc
    /// langpack and sets /etc/locale.conf. Unset, a desktop gets
    /// en_US.UTF-8 from a boot step (see `blocks::LOCALE_SCRIPT`) and
    /// an image without one keeps the base default, C.UTF-8.
    #[serde(default)]
    pub locale: Option<String>,
    /// The keyboard layout, e.g. "de", "us", "de-latin1" — one value for
    /// every layer that speaks it: the session and the greeter (a niri
    /// input stanza included ahead of local.kdl), the TTYs
    /// (/etc/vconsole.conf), and — because naming one regenerates the
    /// initramfs — the LUKS passphrase prompt. Unset keeps the default.
    /// Machine-level at runtime via `kuma keymap apply`.
    #[serde(default)]
    pub keymap: Option<String>,
    /// Typing Chinese, Japanese or Korean: any of "chinese", "japanese"
    /// and "korean". Naming one adds the Fcitx 5 input method, started
    /// with the desktop, and that language's engine. Left out, the image
    /// has no input method at all. Taking a name out and rebuilding
    /// removes its engine; your Fcitx settings in ~/.config/fcitx5 stay.
    #[serde(default)]
    pub input_methods: Vec<String>,
}

/// The input methods `[system] input_methods` can name: each one's
/// Fedora package and the name Fcitx 5 knows its engine by. Mozc for
/// Japanese, Hangul for Korean, and Pinyin from the Chinese add-ons.
pub const INPUT_METHODS: &[InputMethod] = &[
    InputMethod { name: "chinese", package: "fcitx5-chinese-addons", engine: "pinyin" },
    InputMethod { name: "japanese", package: "fcitx5-mozc", engine: "mozc" },
    InputMethod { name: "korean", package: "fcitx5-hangul", engine: "hangul" },
];

/// One of [`INPUT_METHODS`].
pub struct InputMethod {
    /// What `[system] input_methods` calls it.
    pub name: &'static str,
    /// The Fedora package with its engine.
    pub package: &'static str,
    /// The name Fcitx 5 knows the engine by.
    pub engine: &'static str,
}

/// The names `[system] input_methods` accepts, in the table's order.
pub fn input_method_names() -> Vec<&'static str> {
    INPUT_METHODS.iter().map(|im| im.name).collect()
}

/// The Flatpak stores every kumaOS system with Flatpak has built in.
/// Flathub apps are listed bare; an Orchard app as `orchard-rocks:id`.
pub const BUILT_IN_REMOTES: &[&str] = &[FLATHUB, ORCHARD];

/// Flathub's store name. Its apps are listed bare.
pub const FLATHUB: &str = "flathub";

/// Orchard's store name, which Orchard's own README uses: the Orchard
/// app claims `orchard` for the store it runs locally.
pub const ORCHARD: &str = "orchard-rocks";

/// The remote a `[packages] flatpak` entry names, if it names one:
/// `orchard-rocks:io.example.App` comes from `orchard-rocks`, a bare id
/// from Flathub.
pub fn flatpak_remote(entry: &str) -> Option<&str> {
    entry.split_once(':').map(|(remote, _)| remote)
}

/// The app id in a `[packages] flatpak` entry, without its remote. What
/// Flatpak itself lists, so every comparison with the machine uses this.
pub fn flatpak_app(entry: &str) -> &str {
    entry.split_once(':').map_or(entry, |(_, app)| app)
}

impl Packages {
    /// The declared Flatpak apps' ids, without their remotes.
    pub fn flatpak_ids(&self) -> Vec<&str> {
        self.flatpak.iter().map(|entry| flatpak_app(entry)).collect()
    }
}

impl Config {
    /// The image the Containerfile builds FROM: the declared base, or —
    /// the kuma default — the content-addressed tag its own composed
    /// base will carry. A pure function of the declaration, so builds,
    /// `kuma generate`, and tests all agree without touching podman.
    pub fn base_ref(&self) -> String {
        self.system.base.clone().unwrap_or_else(|| crate::compose::content_tag(self))
    }
}

/// A desktop is a curated set (compositor, greeter, portals, audio, fonts),
/// not a package list; the curation is Kuma's job. Niri is hand-assembled,
/// because a compositor needs a desktop built around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Desktop {
    #[default]
    None,
    Niri,
}

/// What a declaration that still says `desktop = "cosmic"` gets. COSMIC
/// was announced as deprecated in 45.9.0 and removed in 45.10.0
/// (docs/contract.md). The file still parses this far so the message can
/// name the move, and kuma never switches the desktop by itself.
pub const COSMIC_REMOVED: &str = "COSMIC was removed in kumaOS 45.10.0. To move this \
     computer to niri, change desktop = \"cosmic\" to desktop = \"niri\" and follow \
     https://github.com/Letdown2491/kumaOS/blob/main/docs/desktops.md#move-from-cosmic-to-niri. \
     kuma doesn't change your desktop for you.";

impl<'de> Deserialize<'de> for Desktop {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match String::deserialize(deserializer)?.as_str() {
            "none" => Ok(Desktop::None),
            "niri" => Ok(Desktop::Niri),
            "cosmic" => Err(D::Error::custom(COSMIC_REMOVED)),
            other => Err(D::Error::unknown_variant(other, &["none", "niri"])),
        }
    }
}

/// The release tier a desktop's machines track on the release axis: the
/// moving tag publish.yml promotes (its example list is the same fact —
/// this is the kuma-side mirror of it, and the one place that may name
/// the mapping). None for a headless machine: no release tier exists to
/// fetch, and upgrade refuses there.
impl Desktop {
    pub fn release_tag(&self) -> Option<&'static str> {
        match self {
            Desktop::None => None,
            Desktop::Niri => Some("niri"),
        }
    }
}

#[derive(Debug, Deserialize, Default, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Packages {
    #[serde(default)]
    pub rpm: Vec<String>,
    /// Flatpaks are runtime state, not image content: converged on boot and
    /// by `kuma sync` — additions install, removals uninstall — with no
    /// rebuild and no reboot.
    #[serde(default)]
    pub flatpak: Vec<String>,
    /// Flatpak stores besides the built-in Flathub and Orchard, by the
    /// name `flatpak` will know them as: an OCI registry (`oci+https://…`)
    /// or a `.flatpakrepo` file (`https://….flatpakrepo`, which carries
    /// the store's signing key). An app in `flatpak` comes from one as
    /// `name:app.id`; a bare id comes from Flathub. Each is image content:
    /// the build writes it to /etc/flatpak/remotes.d, and Flatpak sets it
    /// up from there. Nothing takes a store away once it's set up.
    #[serde(default)]
    pub flatpak_remotes: BTreeMap<String, String>,
    /// Homebrew formulae, converged like flatpaks: additions install,
    /// removals uninstall. Only formulae this list ever named are removal
    /// candidates; ad-hoc `brew install` on the machine stays yours.
    /// A non-empty list implies system.brew.
    #[serde(default)]
    pub brew: Vec<String>,
}

#[derive(Debug, Deserialize, Default, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Services {
    #[serde(default)]
    pub enable: Vec<String>,
    #[serde(default)]
    pub disable: Vec<String>,
}

/// Flatpak permission overrides, keyed by application ID.
pub type Overrides = BTreeMap<String, AppOverride>;

/// Which override store a declaration writes into. Flatpak keeps two,
/// and they are not alternatives: the system store covers every account
/// on the machine, the user store covers one and is the only one
/// Flatseal can write. System is the default because it is where kuma
/// installs the apps it declares.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Default, JsonSchema, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    System,
    User,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::System => "system",
            Scope::User => "user",
        }
    }
}

/// What a bus name may do. Spelled as flatpak spells it, because these
/// values are written into the override file verbatim.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BusPolicy {
    None,
    See,
    Talk,
    Own,
}

impl BusPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            BusPolicy::None => "none",
            BusPolicy::See => "see",
            BusPolicy::Talk => "talk",
            BusPolicy::Own => "own",
        }
    }
}

/// One application's declared overrides.
///
/// The shape is the override file's own, not `flatpak override`'s flag
/// strings: the six `[Context]` list keys, then the three sections that
/// hold name/value pairs. That is deliberate. From a flag string kuma
/// cannot tell which file key a `--nofilesystem` lands in without
/// reimplementing flatpak's parser, and not knowing the key means the
/// only safe convergence is to replace the whole file, which is exactly
/// the authority this feature refuses to take.
#[derive(Debug, Deserialize, Default, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct AppOverride {
    /// Which store this app's overrides are written into.
    #[serde(default)]
    pub scope: Scope,
    /// Paths, as flatpak spells them: `home`, `xdg-download:ro`,
    /// `~/src`, and `!` in front of any of them to take it away.
    #[serde(default)]
    pub filesystems: Vec<String>,
    #[serde(default)]
    pub sockets: Vec<String>,
    #[serde(default)]
    pub devices: Vec<String>,
    #[serde(default)]
    pub shared: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub persistent: Vec<String>,
    /// Environment variables the app is launched with.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    /// Session bus names, each mapped to none, see, talk, or own.
    #[serde(default)]
    pub session_bus: BTreeMap<String, BusPolicy>,
    #[serde(default)]
    pub system_bus: BTreeMap<String, BusPolicy>,
}

impl AppOverride {
    /// The `[Context]` lists, paired with the key each one is written
    /// as. One place decides the key names, so the parser, the file
    /// writer and the converger cannot disagree about them.
    pub fn context_lists(&self) -> [(&'static str, &Vec<String>); 6] {
        [
            ("filesystems", &self.filesystems),
            ("sockets", &self.sockets),
            ("devices", &self.devices),
            ("shared", &self.shared),
            ("features", &self.features),
            ("persistent", &self.persistent),
        ]
    }

    /// An app that declares nothing. Worth naming because it reads as a
    /// declaration and converges to nothing at all.
    pub fn is_empty(&self) -> bool {
        self.context_lists().iter().all(|(_, v)| v.is_empty())
            && self.environment.is_empty()
            && self.session_bus.is_empty()
            && self.system_bus.is_empty()
    }
}

/// Read a declaration. Use this instead of `toml::from_str` wherever the
/// error is shown: that one quotes the line it stopped at, which can hold
/// a password hash or an app's token. These errors end up in the journal
/// and in `kuma doctor --report`, which people share.
pub(crate) fn parse_toml<T: DeserializeOwned>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(|e| toml_error(text, e.span(), e.message()))
}

/// The same for one value that is already parsed.
pub(crate) fn read_value<T: DeserializeOwned>(value: toml::Value) -> Result<T> {
    T::deserialize(value).map_err(|e| anyhow::anyhow!(without_value(e.message())))
}

/// Where a declaration is wrong and why, without quoting it.
pub(crate) fn toml_error(
    text: &str,
    span: Option<std::ops::Range<usize>>,
    message: &str,
) -> anyhow::Error {
    let message = without_value(message);
    let Some(before) = span.and_then(|span| text.get(..span.start)) else {
        return anyhow::anyhow!(message);
    };
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
    anyhow::anyhow!("line {line}, column {column}: {message}")
}

/// serde names the value it could not use, as in "invalid type: integer
/// `12345`, expected a string". Keep only its type. What was expected
/// comes last, so a value with the same words in it can't get through.
fn without_value(message: &str) -> String {
    let kinds = ["invalid type: ", "invalid value: "];
    let Some(kind) = kinds.into_iter().find(|kind| message.starts_with(*kind)) else {
        return message.to_string();
    };
    let found = message[kind.len()..].split(['"', '`', ',']).next().unwrap_or_default().trim_end();
    match message.rsplit_once(", expected ") {
        Some((_, expected)) => format!("{kind}{found}, expected {expected}"),
        None => format!("{kind}{found}"),
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| {
            format!(
                "cannot read {}; run `kuma init` to start one here, or point --config at yours",
                path.display()
            )
        })?;
        let config: Config =
            parse_toml(&text).with_context(|| format!("invalid config in {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CURRENT_SCHEMA {
            bail!(
                "unsupported schema_version {} (this kuma understands {})",
                self.schema_version,
                CURRENT_SCHEMA
            );
        }
        if let Some(base) = &self.system.base {
            validate_name(base, "system.base", &['/', ':', '.', '-', '_', '@'])?;
        }
        if let Some(firmware) = &self.system.firmware {
            if self.system.base.is_some() {
                bail!(
                    "system.firmware trims kuma's composed base; it means nothing \
                     when system.base names an image: remove one of the two"
                );
            }
            for pkg in firmware {
                if !crate::compose::FIRMWARE_PACKAGES.contains(&pkg.as_str()) {
                    bail!(
                        "system.firmware entry {pkg:?} is not a firmware package kuma \
                         knows; the set is: {}",
                        crate::compose::FIRMWARE_PACKAGES.join(", ")
                    );
                }
            }
        }
        if let Some(tz) = &self.system.timezone {
            validate_name(tz, "system.timezone", &['/', '-', '_', '+'])?;
        }
        if let Some(hostname) = &self.system.hostname {
            validate_name(hostname, "system.hostname", &['-', '.'])?;
        }
        if let Some(locale) = &self.system.locale {
            validate_name(locale, "system.locale", &['_', '.', '-', '@'])?;
        }
        for (at, name) in self.system.input_methods.iter().enumerate() {
            if self.system.input_methods[..at].contains(name) {
                bail!("system.input_methods names {name:?} twice");
            }
            if !input_method_names().contains(&name.as_str()) {
                bail!(
                    "system.input_methods names {name:?}, which kuma doesn't know; use any of: {}",
                    input_method_names().join(", ")
                );
            }
        }
        if !self.system.input_methods.is_empty() && self.system.desktop != Desktop::Niri {
            bail!("system.input_methods needs a desktop: set system.desktop = \"niri\"");
        }
        // The keymap's vocabulary is the console's own (crate::keymap
        // owns the rule, the same one `kuma keymap apply` enforces at
        // runtime): the value rides into a KDL string and a KEYMAP=
        // line verbatim, and XKB variant spellings do not fit — the
        // same value has to work for the console and the session both.
        if let Some(keymap) = &self.system.keymap {
            crate::keymap::validate(keymap)?;
        }
        // Same character rules as user.shell: both end up as
        // /usr/bin/<name> in a shell fragment the boot converger sources.
        if let Some(shell) = &self.system.shell {
            validate_name(shell, "system.shell", &['-'])?;
        }
        if let Some(user) = &self.user {
            validate_name(&user.name, "user.name", &['-', '_'])?;
            validate_user_fields(
                &user.shell,
                &user.groups,
                &user.password_hash,
                &user.ssh_keys,
                "user",
            )?;
        }
        for (name, account) in &self.other_users {
            validate_name(name, "other_users", &['-', '_'])?;
            validate_user_fields(
                &account.shell,
                &account.groups,
                &account.password_hash,
                &account.ssh_keys,
                &format!("other_users.{name}"),
            )?;
        }
        // One account is one name: a table key that collides with the
        // primary's would converge twice, two files answering for one
        // uid, and which one wins is a question nobody should have to
        // read the sync script to answer.
        if let Some(user) = &self.user {
            if self.other_users.contains_key(&user.name) {
                bail!(
                    "other_users.{:?} collides with user.name {:?}: one name is one account",
                    user.name,
                    user.name
                );
            }
        }
        // greetd's initial_session is one session: two autologins is a
        // fight at the greeter, and "whichever rendered last" is not a
        // decision a declaration gets to make silently.
        let mut autologins: Vec<&str> = Vec::new();
        if let Some(user) = &self.user {
            if user.autologin {
                autologins.push(&user.name);
            }
        }
        for name in self.other_users.iter().filter(|(_, a)| a.autologin).map(|(n, _)| n) {
            autologins.push(name);
        }
        if autologins.len() > 1 {
            bail!(
                "autologin is declared for {} accounts ({}); at most one account may log in straight to the desktop",
                autologins.len(),
                autologins.join(", ")
            );
        }
        for pkg in &self.packages.rpm {
            validate_name(pkg, "packages.rpm", &['.', '-', '_', '+', ':'])?;
        }
        for (name, url) in &self.packages.flatpak_remotes {
            validate_name(name, "packages.flatpak_remotes", &['.', '-', '_'])?;
            if BUILT_IN_REMOTES.contains(&name.as_str()) {
                bail!(
                    "packages.flatpak_remotes names {name}, which every kumaOS system already \
                     has: take it out. Flathub apps are listed without a store, and Orchard's \
                     as orchard-rocks:app.id"
                );
            }
            let oci = url.strip_prefix("oci+https://");
            let repo = url.strip_prefix("https://").filter(|_| url.ends_with(".flatpakrepo"));
            let Some(rest) = oci.or(repo) else {
                bail!(
                    "packages.flatpak_remotes.{name} is {url:?}; use an OCI registry \
                     (oci+https://…) or a .flatpakrepo file (https://….flatpakrepo)"
                );
            };
            if rest.is_empty()
                || !rest.chars().all(|c| c.is_ascii_alphanumeric() || "-._~/:%@+=".contains(c))
            {
                bail!("packages.flatpak_remotes.{name} is {url:?}, which isn't a plain URL");
            }
        }
        for entry in &self.packages.flatpak {
            if let Some(remote) = flatpak_remote(entry) {
                validate_name(remote, "packages.flatpak", &['.', '-', '_'])?;
                if remote == FLATHUB {
                    bail!(
                        "packages.flatpak entry {entry:?} names flathub; list Flathub apps \
                         without a store, as {:?}",
                        flatpak_app(entry)
                    );
                }
                if !BUILT_IN_REMOTES.contains(&remote)
                    && !self.packages.flatpak_remotes.contains_key(remote)
                {
                    bail!(
                        "packages.flatpak entry {entry:?} comes from {remote:?}, which \
                         [packages.flatpak_remotes] doesn't name; add its URL there"
                    );
                }
            }
            validate_name(flatpak_app(entry), "packages.flatpak", &['.', '-', '_'])?;
        }
        let ids = self.packages.flatpak_ids();
        if let Some(twice) = ids.iter().enumerate().find(|(at, id)| ids[..*at].contains(id)) {
            bail!("packages.flatpak names {} twice; keep one", twice.1);
        }
        for formula in &self.packages.brew {
            // '@' for versioned formulae (node@22), '/' for taps (owner/tap/tool)
            validate_name(formula, "packages.brew", &['.', '-', '_', '+', '@', '/'])?;
        }
        for svc in self.services.enable.iter().chain(&self.services.disable) {
            validate_name(svc, "services", &['.', '-', '_', '@'])?;
        }
        for (name, pem) in &self.system.ca_certificates {
            // The name becomes a file name under the anchors directory.
            validate_name(name, "system.ca_certificates", &['.', '-', '_'])?;
            if !pem.contains("-----BEGIN CERTIFICATE-----")
                || !pem.contains("-----END CERTIFICATE-----")
            {
                bail!(
                    "system.ca_certificates {name:?} is not a PEM certificate \
                     (expected a -----BEGIN CERTIFICATE----- block)"
                );
            }
            // A private key here would be baked world-readable into every
            // image built from this file and pushed to a registry. It is
            // the same mistake password_hash guards against, one file
            // format over, and the shape says so plainly enough to
            // refuse rather than warn.
            if pem.contains("PRIVATE KEY") {
                bail!(
                    "system.ca_certificates {name:?} contains a private key. Only add the \
                     public certificate, because everyone who can use the system could read the \
                     key"
                );
            }
        }
        for (app, over) in &self.overrides {
            validate_name(app, "overrides", &['.', '-', '_'])?;
            if over.is_empty() {
                bail!(
                    "overrides.{app:?} declares no permissions; an empty table converges \
                     nothing and reads like it does, so say what you mean or drop it"
                );
            }
            // A permission token's alphabet is wider than a package
            // name's: `!` takes a permission away, `:ro` and `:create`
            // qualify a path, and a path is spelled with `/` and `~`.
            for (key, values) in over.context_lists() {
                let field = format!("overrides.{app}.{key}");
                for value in values {
                    // A space is in here because a path is: `home/My
                    // Documents` is an ordinary directory and flatpak
                    // takes it. Nothing here reaches a shell — the
                    // converger is this binary, writing a keyfile — so
                    // the only question a character has to answer is
                    // whether flatpak can mean it.
                    validate_name(value, &field, &['!', '/', '.', '-', '_', ':', '~', ' '])?;
                }
            }
            for (name, value) in &over.environment {
                let field = format!("overrides.{app}.environment");
                validate_name(name, &field, &['_'])?;
                // The value is written as a keyfile line, so anything
                // that could start a second line has to be refused here
                // rather than silently truncating the file on the machine.
                if value.contains('\n') || value.contains('\r') {
                    bail!("{field} value for {name:?} contains a newline");
                }
            }
            for (bus, _) in over.session_bus.iter().chain(&over.system_bus) {
                // `*` because flatpak takes `org.example.*` as a subtree.
                validate_name(bus, &format!("overrides.{app}.bus"), &['.', '-', '_', '*'])?;
            }
        }
        if self.snapshots.enable {
            let target = &self.snapshots.target;
            if !target.starts_with('/') || target.contains("..") {
                bail!("snapshots.target must be an absolute path with no `..` (got {target:?})");
            }
            validate_name(target, "snapshots.target", &['/', '.', '-', '_'])?;
            // Lands in a unit's OnCalendar=, so the systemd calendar
            // alphabet and nothing else.
            validate_name(
                &self.snapshots.interval,
                "snapshots.interval",
                &['*', '-', ':', ' ', ',', '.', '/', '~'],
            )?;
            // A retention that keeps nothing deletes each snapshot on the
            // run that takes it: busywork that looks like a backup.
            if self.snapshots.keep_recent == 0 && self.snapshots.keep_daily == 0 {
                bail!(
                    "snapshots keeps nothing: keep_recent and keep_daily are both 0, \
                     so every snapshot would be deleted by the run that took it"
                );
            }
        }
        if self.backup.enable {
            if self.backup.repo.is_empty() {
                bail!("backup.enable is set and backup.repo names nowhere to put it");
            }
            // A repository with a password in it puts the secret back in
            // the file this design exists to keep it out of, and it would
            // arrive by copy-paste from a working restic command line
            // rather than by anyone deciding to. Refused rather than
            // warned about, for the same reason a private key in
            // system.ca_certificates is: the file gets committed, and
            // baked world-readable into every image built from it.
            //
            // `sftp:user@host:/path` is ordinary and must pass, so what
            // is rejected is a colon inside the userinfo, not an `@`.
            if let Some(at) = self.backup.repo.find('@') {
                let before = &self.backup.repo[..at];
                let userinfo = match before.rsplit_once("://") {
                    Some((_, after)) => after,
                    None => before.split_once(':').map_or(before, |(_, rest)| rest),
                };
                if userinfo.contains(':') {
                    bail!(
                        "backup.repo carries a password. The repository address belongs \
                         here and the credential does not: name it with backup.secret and \
                         put the value in /var/lib/kuma/secrets/<name>.env instead"
                    );
                }
            }
            // The repository address lands inside single quotes in a
            // script that runs as root on a timer
            // (`export RESTIC_REPOSITORY='{repo}'`), so a quote in it
            // closes the string and whatever follows runs. Every other
            // declaration value reaching generated shell goes through
            // validate_name, and SECURITY.md states that as a rule with
            // no exceptions. This was the exception.
            //
            // Nobody crosses a privilege boundary today: whoever writes
            // the declaration already has root at build time through
            // packages.rpm. It matters because declarations are meant to
            // arrive from elsewhere later, and because a boundary with
            // one hole in it is not a boundary.
            //
            // The alphabet is restic's own: a scheme, a host, a port, a
            // path, and the `@` an sftp address needs.
            validate_name(
                &self.backup.repo,
                "backup.repo",
                &[':', '/', '.', '-', '_', '@', '+', '~'],
            )?;
            // Reading from a live subvolume means restic sees files
            // change under it, so the answer is "which snapshot" rather
            // than "whatever /var/home looked like across ten minutes".
            if !self.snapshots.enable {
                bail!(
                    "backup.enable requires snapshots.enable: a backup reads from a \
                     read-only snapshot so nothing changes under it mid-run"
                );
            }
            // Becomes a file name under /var/lib/kuma/secrets.
            validate_name(&self.backup.secret, "backup.secret", &['.', '-', '_'])?;
            validate_name(
                &self.backup.interval,
                "backup.interval",
                &['*', '-', ':', ' ', ',', '.', '/', '~'],
            )?;
            if self.backup.keep_daily == 0
                && self.backup.keep_weekly == 0
                && self.backup.keep_monthly == 0
            {
                bail!(
                    "backup keeps nothing: keep_daily, keep_weekly and keep_monthly are \
                     all 0, so every backup would be pruned by the run that made it"
                );
            }
            for path in &self.backup.exclude {
                if !path.starts_with('/') && !path.starts_with('~') {
                    bail!(
                        "backup.exclude {path:?} is neither absolute nor rooted at ~, and \
                         a relative exclude means whatever the unit's directory happens to be"
                    );
                }
                validate_name(path, "backup.exclude", &['/', '.', '-', '_', '~', '*', ' '])?;
            }
        }
        if self.nostr.enable {
            // The daemon's unit is a user unit under the graphical
            // session; on a declaration with no desktop it would ship
            // and never run, which is a silent pass by another name.
            // A system-level always-on bunker is a deployment mode worth
            // wanting and is tracked, not smuggled into this one.
            if matches!(self.system.desktop, Desktop::None) {
                bail!(
                    "nostr.enable requires a desktop, because the signer starts when you sign \
                     in to one"
                );
            }
            for relay in &self.nostr.relays {
                validate_relay(relay)?;
            }
            match self.nostr.inactivity_lock_secs {
                None | Some(0) => {}
                Some(secs) if secs < 3600 => bail!(
                    "nostr.inactivity_lock_secs is {secs}s; the floor is one hour (3600), \
                     because a fuse shorter than that trips on lunch"
                ),
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// A relay address, validated at build: `wss://` to the world, and
/// `ws://` only to loopback. The rule is not encryption theater —
/// NIP-44 already encrypts the payload end to end — it is metadata: a
/// plaintext WebSocket announces to the network path which app is
/// talking to which bunker, how often, and how big. A declaration that
/// leaks kind 24133 traffic by configuration is exactly the shape of
/// mistake a validator exists to catch.
///
/// This is one of two twins: the nostrconnect URI's parser restates
/// the same rule rather than link the layer into the system tool —
/// the lib's posture is that kuma does not link it — and the twin
/// tests on each side prove the same behavior.
/// The account fields [user] and [other_users.<name>] share, validated
/// once: the shell is a name, the groups are names, the hash is crypt(5)
/// (and inert inside the single-quoted declaration file the sync script
/// sources), the keys are single-line OpenSSH publics. `prefix` names
/// the section in the error, so a refusal says where to edit.
fn validate_user_fields(
    shell: &Option<String>,
    groups: &[String],
    password_hash: &Option<String>,
    ssh_keys: &[String],
    prefix: &str,
) -> Result<()> {
    if let Some(shell) = shell {
        validate_name(shell, &format!("{prefix}.shell"), &['-'])?;
    }
    for group in groups {
        validate_name(group, &format!("{prefix}.groups"), &['-', '_'])?;
    }
    if let Some(hash) = password_hash {
        validate_password_hash(hash, &format!("{prefix}.password_hash"))?;
    }
    for key in ssh_keys {
        let looks_like_key = ["ssh-", "ecdsa-", "sk-"].iter().any(|p| key.starts_with(p));
        if !looks_like_key || key.contains('\n') {
            bail!("{prefix}.ssh_keys entry doesn't look like a single-line OpenSSH public key");
        }
        // The key lands single-quoted in files a root shell sources —
        // the converger's account file and the installer's install
        // facts both — and a key's comment is free text, so a raw
        // quote would end the value and run whatever followed it as
        // root. The write sites escape; the alphabet here makes that
        // escaping a formality rather than the boundary. A public key
        // is an algorithm name, base64, and a comment, and none of
        // those need a quote, a `$`, or a backslash. Same rule, same
        // reason, as every other value in this file.
        // `=` rides with it: base64's padding is ordinary in public key
        // blobs (an RSA key ends in one or two), and a padded key is the
        // ordinary case, not the exotic one.
        validate_name(
            key,
            &format!("{prefix}.ssh_keys"),
            &['@', '.', '+', '-', '_', '/', ':', ' ', '='],
        )?;
    }
    Ok(())
}

pub(crate) fn validate_relay(relay: &str) -> Result<()> {
    // The relay string rides the daemon's argv inside a systemd unit —
    // split by systemd rather than by a shell, but split all the same:
    // a space is an argument kuma-nostrd never asked for, a quote
    // re-splits the line, `%` is systemd's own specifier escape (a
    // `%h` in a relay URL becomes a home directory before the daemon
    // ever sees it), and `$` expands too — systemd substitutes `$VAR`
    // in ExecStart words from the unit's environment. `@` is refused
    // not for the unit's sake but for the reader's: userinfo in a
    // relay is authority confusion, `wss://trusted.example@evil.example`
    // connects to evil.example while every human reading the URI
    // trusts trusted.example, and NIP-46 relays take no userinfo. The
    // alphabet below is what an ordinary wss://host:port/path spells
    // with; anything else is refused here, at build, rather than
    // trusted to mean nothing in the unit.
    for ch in relay.chars() {
        if !(ch.is_ascii_alphanumeric() || ":/.-_~?#[]&*+,;=".contains(ch)) {
            bail!(
                "nostr relay {relay:?} contains {ch:?}, which isn't allowed. Use an address \
                 like wss://relay.example.com"
            );
        }
    }
    if relay.split('/').any(|segment| segment == "..") {
        bail!("nostr relay {relay:?} contains a `..` segment. Use the full address without it");
    }
    let (scheme, rest) = match relay.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => {
            bail!("nostr relay {relay:?} has no scheme; relays are wss:// or ws:// to loopback")
        }
    };
    match scheme {
        "wss" => {}
        "ws" => {
            let authority = rest.split('/').next().unwrap_or_default();
            let host = match authority.strip_prefix('[') {
                // [::1]:7777 — the bracketed form, where the port's
                // colon is not the host's. Both brackets or neither:
                // split(']') on `ws://[::1` hands back everything after
                // the `[`, and a typo'd URI would pass as loopback on
                // the strength of its own broken shape.
                Some(bracketed) => match bracketed.split_once(']') {
                    Some((host, _)) => host,
                    None => bail!(
                        "nostr relay {relay:?} opens an IPv6 bracket it never closes; \
                         an IPv6 host is bracketed on both sides or not bracketed at all"
                    ),
                },
                None => authority.split(':').next().unwrap_or(authority),
            };
            let loopback = matches!(host, "127.0.0.1" | "::1" | "localhost");
            if !loopback {
                bail!(
                    "nostr relay {relay:?} is ws:// to a non-loopback host, so others could see \
                     which apps use your signer and when. Use wss:// instead. ws:// only works \
                     with 127.0.0.1, ::1 or localhost"
                );
            }
        }
        other => bail!(
            "nostr relay {relay:?} has scheme {other:?}; relays are wss://, or ws:// \
             to loopback only"
        ),
    }
    Ok(())
}

/// Entries end up inside generated RUN instructions, so restrict them to a
/// conservative character set rather than trusting shell quoting.
/// A password hash that crypt can never accept has to fail here, at
/// `kuma check`, not eight minutes later on the machine.
///
/// Found by the smoke tests: every committed example shipped the
/// placeholder `password_hash = '...'`, which validated, built, and then
/// took down kuma-user-sync on first boot, because `chpasswd -e` rejects
/// it ("invalid password hash") and the sync script runs under
/// `set -euo pipefail`. The account ended up with no password and the
/// only evidence was a failed unit nobody was looking at. A declaration
/// that validates must either become a running system or fail at the
/// earliest stage, and this was neither.
///
/// Deliberately shape-only, not an allowlist of crypt ids: `$6$`, yescrypt
/// `$y$`, bcrypt `$2b$`, and whatever glibc adds next all have to keep
/// working, and rejecting a hash someone's machine already accepts would
/// be a worse bug than the one this fixes. Anything of the form
/// `$id$[params$]salt$hash` with non-empty fields passes.
fn validate_password_hash(hash: &str, field: &str) -> Result<()> {
    // crypt(5) alphabet plus '=' for rounds= parameters; all inert inside
    // the single-quoted declaration file the sync script sources. The
    // error from validate_name is dropped because it shows the value.
    let allowed = validate_name(hash, field, &['$', '.', '/', '=']).is_ok();
    let fields: Vec<&str> = hash.strip_prefix('$').unwrap_or("").split('$').collect();
    let well_formed =
        hash.starts_with('$') && fields.len() >= 3 && fields.iter().all(|f| !f.is_empty());
    if !allowed || !well_formed {
        // The value is not echoed, deliberately: `kuma check` output is
        // pasted, and a hash that fails this check is still a secret
        // somebody meant. Naming the key says which line to fix; the
        // position in the parse error above it says where.
        bail!(
            "{field} is not a crypt(5) hash (expected `$id$salt$hash`, e.g. from `kuma passwd`); \
             a placeholder here builds fine and then fails on the machine at first boot"
        );
    }
    Ok(())
}

pub(crate) fn validate_name(value: &str, field: &str, extra: &[char]) -> Result<()> {
    if value.is_empty() {
        bail!("{field} contains an empty entry");
    }
    // A leading dash turns a "name" into a flag for whatever command the
    // list feeds — dnf, systemctl, flatpak install (as root, every boot).
    // No real package, service, zone, or locale starts with one.
    if value.starts_with('-') {
        bail!("{field} entry {value:?} starts with '-': names cannot be options");
    }
    // Punctuation on its own is never a name, and two of these fields
    // turn their value into a path component: `".."` passed every other
    // rule here, validated clean, and then failed the build with an I/O
    // error about a directory. Nothing legitimate anywhere in this file
    // is spelled without a letter or a digit.
    if !value.chars().any(|c| c.is_ascii_alphanumeric()) {
        bail!("{field} entry {value:?} has no letter or digit in it, so it is not a name");
    }
    for ch in value.chars() {
        if !ch.is_ascii_alphanumeric() && !extra.contains(&ch) {
            bail!("{field} entry {value:?} contains unsupported character {ch:?}");
        }
    }
    Ok(())
}

/// The pages that tell somebody what to type.
#[cfg(test)]
pub(crate) const GUIDES: &[&str] = &[
    "docs/install.md",
    "docs/moving.md",
    "docs/using.md",
    "docs/backups.md",
    "docs/troubleshooting.md",
    "docs/building.md",
    "docs/nostr.md",
];

/// Commands as a doc page gives them: `$ ` prefixed, with the trailing
/// comment (which is prose, not argument) removed, in the order a reader
/// meets them and without repeats.
///
/// Shared with main.rs, which parses the same lines against the real CLI
/// definition. One reader for both, because two would drift and the
/// thing being guarded against here is drift.
#[cfg(test)]
pub(crate) fn documented_commands(doc: &str) -> Vec<String> {
    let text = std::fs::read_to_string(format!("{}/{doc}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut seen: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("$ ") else { continue };
        // No documented command contains a literal '#', so this splits
        // off the explanatory comment and nothing else.
        let cmd = rest.split('#').next().unwrap_or("").trim().to_string();
        if !cmd.is_empty() && !seen.contains(&cmd) {
            seen.push(cmd);
        }
    }
    seen
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The examples now end in `.toml` like any declaration, which makes
    /// them indistinguishable by extension from a real one someone keeps
    /// beside them. `.gitignore` reserves exactly two shapes in that
    /// directory for local declarations, `kuma.toml` and `*.kuma.toml`;
    /// the example walkers skip both, so a personal declaration can never
    /// be pulled into a test that asserts what a *committed* example says.
    pub(crate) fn is_local_declaration(path: &Path) -> bool {
        path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("kuma.toml"))
    }
    /// The relay rule lives twice: `validate_relay` here for the
    /// declaration's relays, and `parse_nostrconnect_uri` in the lib
    /// for the relays a pasted URI invites — two copies, because the
    /// system tool does not link the nostr layer, and twins drift.
    /// This table is the anti-drift: every case is accepted or refused
    /// by BOTH, the URI's through the percent-encoding its paste rides.
    #[test]
    fn the_declaration_and_the_uri_refuse_the_same_relays() {
        use kuma::nostr::bunker::parse_nostrconnect_uri;

        let cases: &[(&str, bool)] = &[
            ("wss://relay.example", true),
            ("wss://relay.example/path", true),
            ("ws://127.0.0.1:7777", true),
            ("ws://localhost", true),
            ("ws://[::1]:7777", true),
            ("ws://10.0.0.1", false),
            ("ws://[::1", false),
            ("ftp://relay.example", false),
            ("relay.example", false),
            ("wss://ev il", false),
            ("wss://a$b", false),
            ("wss://a%b", false),
            ("wss://user@host", false),
            ("wss://relay.example/../other", false),
        ];
        let client = "a".repeat(64);
        for (relay, ok) in cases {
            assert_eq!(validate_relay(relay).is_ok(), *ok, "validate_relay({relay})");
            // The invited side: percent-encoded into the URI, validated
            // after the decode — the side a `%20` could smuggle
            // through, if the two rules ever disagreed.
            let encoded: String = relay
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b"-.~".contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect();
            let uri = format!("nostrconnect://{client}?relay={encoded}&secret=beat");
            assert_eq!(
                parse_nostrconnect_uri(&uri).is_ok(),
                *ok,
                "parse_nostrconnect_uri disagrees with validate_relay on {relay}"
            );
        }
    }

    #[test]
    fn other_users_carry_the_user_schema_minus_the_name() {
        // The spec's shape: same schema, same defaults, the username as
        // the table key. The default-groups claim is the one that can
        // silently drift — two parallel structs, one default fn moved.
        let base = "schema_version = 1\n[system]\ndesktop = \"niri\"\n";
        let toml =
            format!("{base}[user]\nname = \"me\"\n[other_users.partner]\nshell = \"fish\"\n");
        let config: Config = toml::from_str(&toml).unwrap();
        config.validate().unwrap();
        let partner = &config.other_users["partner"];
        assert_eq!(partner.groups, default_groups(), "same defaults as [user]");
        assert_eq!(partner.shell.as_deref(), Some("fish"));
    }

    #[test]
    fn an_other_user_typo_refuses_instead_of_becoming_a_field() {
        // deny_unknown_fields is the whole reason the account schema is
        // not flattened: a misspelled key must be a refusal, not a
        // phantom account nobody can see.
        let toml = "schema_version = 1\n[other_users.partner]\nshel = \"fish\"\n";
        assert!(toml::from_str::<Config>(toml).is_err());
    }

    #[test]
    fn one_name_is_one_account_across_both_keys() {
        let toml = "schema_version = 1\n[user]\nname = \"me\"\n[other_users.me]\n";
        let config: Config = toml::from_str(toml).unwrap();
        assert!(config.validate().unwrap_err().to_string().contains("one name is one account"));
    }

    #[test]
    fn autologin_is_a_single_seat_across_all_accounts() {
        // greetd's initial_session is one session. Two accounts asking
        // for it is a fight the declaration must lose at check time,
        // not a whatever-rendered-last at build.
        let toml = "schema_version = 1\n[user]\nname = \"me\"\nautologin = true\n\
                    [other_users.partner]\nautologin = true\n";
        let config: Config = toml::from_str(toml).unwrap();
        assert!(config.validate().unwrap_err().to_string().contains("at most one account"));
        let toml = "schema_version = 1\n[other_users.a]\nautologin = true\n\
                    [other_users.b]\nautologin = true\n";
        let config: Config = toml::from_str(toml).unwrap();
        assert!(config.validate().is_err());
        // one seat among many accounts is the honest shape
        let toml = "schema_version = 1\n[other_users.a]\n[other_users.b]\nautologin = true\n";
        let config: Config = toml::from_str(toml).unwrap();
        config.validate().unwrap();
    }

    #[test]
    fn the_inactivity_window_is_floor_validated_at_build() {
        let base = "schema_version = 1\n[system]\ndesktop = \"niri\"\n";
        let window = |nostr_tail: &str| {
            let toml = format!("{base}[nostr]\nenable = true{nostr_tail}\n");
            let config: Config = toml::from_str(&toml).unwrap();
            config.validate()
        };
        // The floor: a fuse shorter than an hour trips on lunch, and
        // the declaration that tells one is a build failure, not a
        // shrug.
        assert!(window("\ninactivity_lock_secs = 1800")
            .unwrap_err()
            .to_string()
            .contains("floor is one hour"));
        // The honest shapes: absent, the explicit off, the floor
        // itself, and a day.
        assert!(window("").is_ok());
        assert!(window("\ninactivity_lock_secs = 0").is_ok());
        assert!(window("\ninactivity_lock_secs = 3600").is_ok());
        assert!(window("\ninactivity_lock_secs = 86400").is_ok());
    }

    #[test]
    fn the_nostr_block_validates_its_relay_list_at_build() {
        let base = "schema_version = 1\n[system]\ndesktop = \"niri\"\n";
        let valid = |relays: &str| {
            let toml = format!("{base}[nostr]\nenable = true\nrelays = [{relays}]\n");
            let config: Config = toml::from_str(&toml).unwrap();
            config.validate()
        };
        assert!(valid("\"wss://relay.nip46.com\"").is_ok());
        assert!(valid("\"ws://127.0.0.1:7777\"").is_ok());
        assert!(valid("\"ws://localhost:7777\"").is_ok());
        assert!(valid("\"ws://[::1]:7777\"").is_ok());
        // Both brackets or neither: an opener without its closer would
        // otherwise pass as loopback on the strength of a typo, the
        // split handing back everything after the `[` as "the host".
        assert!(valid("\"ws://[::1\"").is_err());
        // Mixed sets are the normal case: local first, fallbacks after.
        assert!(valid("\"wss://relay.nip46.com\", \"ws://127.0.0.1:7777\"").is_ok());

        // The rule is metadata, not encryption theater: NIP-44 already
        // encrypts the payload, and the wire still announces which app
        // talks to which bunker, how often, and how big.
        let plaintext = valid("\"ws://relay.example.com\"").unwrap_err();
        assert!(plaintext.to_string().contains("others could see"));
        assert!(valid("\"http://relay.example.com\"").is_err());
        assert!(valid("\"relay.example.com\"").is_err());

        // The alphabet the unit line can hold: a relay rides
        // kuma-nostrd's argv inside a systemd unit — split by systemd,
        // not a shell, but split all the same — so a space is an extra
        // argument, a quote re-splits the line, and `%` is systemd's
        // own specifier escape. Refused at build, where it costs a
        // typo, rather than on the machine, where it costs a daemon.
        assert!(valid("\"wss://host.example/a b\"").is_err(), "a space is an extra argv");
        assert!(valid("\"wss://host.example\\\"q\"").is_err(), "a quote re-splits the line");
        assert!(valid("\"wss://host.example%h\"").is_err(), "% is systemd's specifier escape");
        assert!(
            valid("\"wss://host.example$VAR\"").is_err(),
            "$ expands in a systemd ExecStart word"
        );
        assert!(
            valid("\"wss://trusted.example@evil.example\"").is_err(),
            "@ is userinfo: the human reads one host, the daemon connects to another"
        );
        assert!(
            valid("\"wss://host.example/a/../b\"").is_err(),
            "a dot-dot segment misdirects a reader"
        );
        // Ports, paths and query strings are the ordinary spelling.
        assert!(valid("\"wss://relay.example.com:7777/path?x=1#frag\"").is_ok());
    }

    #[test]
    fn nostr_enable_is_refused_headless_and_defaults_to_nothing() {
        // Headless: the unit is a user unit under the graphical session,
        // so shipping it to a machine with no desktop is shipping a
        // daemon that can never run — a silent pass by another name.
        let headless: Config = toml::from_str(
            "schema_version = 1\n[nostr]\nenable = true\nrelays = [\"wss://relay.nip46.com\"]\n",
        )
        .unwrap();
        let error = headless.validate().unwrap_err();
        assert!(error.to_string().contains("requires a desktop"));

        // Absent and enable = false both ship nothing, and validate
        // without a desktop fine.
        let off: Config = toml::from_str(
            "schema_version = 1\n[nostr]\nenable = false\nrelays = [\"wss://relay.nip46.com\"]\n",
        )
        .unwrap();
        off.validate().unwrap();
        let absent: Config = toml::from_str("schema_version = 1\n").unwrap();
        absent.validate().unwrap();
        assert!(!absent.nostr.enable);
    }

    #[test]
    fn committed_examples_stay_valid() {
        // The examples are documentation that can rot; this keeps every
        // one honest: schema-valid, no real identity in any committed face.
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e == "toml") || is_local_declaration(&path) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let config: Config =
                toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            config.validate().unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if let Some(user) = &config.user {
                assert_eq!(user.name, "me", "{}", path.display());
                // No hash in a committed example, in either direction: a
                // real one would be identity in git, and a placeholder is
                // worse than nothing since it validates here and then
                // fails on the machine (see validate_password_hash). The
                // examples show the line commented out instead.
                assert_eq!(user.password_hash, None, "{}", path.display());
            }
            checked += 1;
        }
        assert!(checked >= 2, "expected the committed examples, found {checked}");
    }

    /// The placeholder that started this: it passed every check kuma had,
    /// built an image, and then failed kuma-user-sync on first boot
    /// because chpasswd rejects it. Rejecting it at validate time is the
    /// promise ("fail at the earliest stage") being kept.
    ///
    /// The accept list matters more than the reject list here. Rejecting
    /// a hash that a machine already accepts would lock someone out of
    /// their own declaration, so anything crypt-shaped passes: every id,
    /// with or without parameters.
    #[test]
    fn password_hash_must_be_one_crypt_could_accept() {
        let hashed = |h: &str| {
            let toml =
                format!("schema_version = 1\n[user]\nname = \"me\"\npassword_hash = '{h}'\n");
            toml::from_str::<Config>(&toml).unwrap().validate()
        };

        // sha512crypt, as `openssl passwd -6` emits it
        assert!(hashed("$6$Xy1z$abcDEF.ghi/JKL0123456789").is_ok());
        // what `kuma passwd` emits: a rounds= parameter field
        assert!(hashed("$6$rounds=656000$Xy1z$abcDEF.ghi/JKL0123456789").is_ok());
        // yescrypt (Fedora's default) and bcrypt: no id allowlist here
        assert!(hashed("$y$j9T$Xy1z$abcDEF0123456789").is_ok());
        assert!(hashed("$2b$12$Xy1zabcDEF0123456789").is_ok());

        // the placeholder, and the shapes next to it
        assert!(hashed("...").is_err(), "the placeholder every example shipped");
        assert!(hashed("$6$").is_err(), "no salt, no hash");
        assert!(hashed("$6$$abcdef").is_err(), "empty salt field");
        assert!(hashed("hunter2").is_err(), "a plaintext password is not a hash");
    }

    /// Every way a declaration can be wrong around a secret. The errors
    /// go to the journal and to reports people share.
    #[test]
    fn errors_never_show_a_secret() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kuma.toml");
        let account = "schema_version = 1\n[user]\nname = \"me\"\n";
        let other = "schema_version = 1\n[other_users.partner]\n";
        let app = "schema_version = 1\n[overrides.\"org.example.App\"]\n";
        for (text, says) in [
            // not allowed in a hash
            (format!("{account}password_hash = \"hunter2 hunter2\"\n"), "user.password_hash"),
            (
                format!("{other}password_hash = \"$6$salt$hunter2 hunter2!\"\n"),
                "other_users.partner.password_hash",
            ),
            // TOML that can't be read
            (format!("{account}password_hash = \"hunter2\n"), "line 4"),
            (format!("{account}password_hash = hunter2\n"), "line 4"),
            // the wrong type
            (format!("{account}password_hash = 48151623\n"), "expected a string"),
            (format!("{account}password_hash = [\"hunter2\"]\n"), "expected a string"),
            (format!("{account}ssh_keys = \"hunter2, expected hunter2\"\n"), "expected a seq"),
            (format!("{app}environment = \"TOKEN=hunter2\"\n"), "expected a map"),
            (format!("{app}environment = {{ TOKEN = 48151623 }}\n"), "expected a string"),
        ] {
            std::fs::write(&path, &text).unwrap();
            let err = format!("{:#}", Config::load(&path).unwrap_err());
            assert!(err.contains(says), "{err}");
            assert!(!err.contains("hunter2") && !err.contains("48151623"), "{err}");
        }
    }

    #[test]
    fn a_toml_error_says_where_it_is() {
        let text = "schema_version = 1\n[system]\nbrew = \"yes\"\n";
        let err = parse_toml::<Config>(text).unwrap_err().to_string();
        assert_eq!(err, "line 3, column 8: invalid type: string, expected a boolean");
        // A name kuma doesn't know is still shown.
        let err = parse_toml::<Config>("schema_version = 1\ncolour = 1\n").unwrap_err();
        assert!(err.to_string().contains("colour"), "{err}");
    }

    #[test]
    fn a_value_error_never_shows_the_value() {
        let value: toml::Value = toml::from_str("partner = { password_hash = 48151623 }").unwrap();
        let err = read_value::<BTreeMap<String, AdditionalUser>>(value).unwrap_err().to_string();
        assert!(err.contains("expected a string"), "{err}");
        assert!(!err.contains("48151623"), "{err}");
    }

    #[test]
    fn an_ssh_key_is_alphabet_bound_like_every_other_value() {
        // The key is quoted into files a root shell sources; the write
        // sites escape, and this holds the alphabet that makes the
        // escaping a formality. The hostile key here is the PoC from
        // adversarial review: a comment that closes the single quote
        // and runs a command when the file is sourced.
        let key = |ssh_key: &str| {
            let toml =
                format!("schema_version = 1\n[other_users.partner]\nssh_keys = [\"{ssh_key}\"]\n");
            toml::from_str::<Config>(&toml).unwrap().validate()
        };
        assert!(key("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIB7cQ9Qme@host").is_ok());
        // Base64 padding is the ordinary end of an RSA blob, and a
        // comment is ordinary too — the alphabet must hold both or the
        // rule refuses real keys.
        assert!(
            key("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQDjeK2mZ0w== user@host").is_ok(),
            "a padded RSA key is the ordinary case"
        );
        assert!(key("ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTY me@laptop:22").is_ok());
        assert!(
            key("ssh-ed25519 AAA'; touch /tmp/x; echo '").is_err(),
            "a quote breaks out of the sourced file"
        );
        assert!(key("ssh-ed25519 AAA$(id -u)").is_err(), "$ has no business in a key");
        assert!(key("ssh-ed25519 AAA\\n real key").is_err(), "a backslash is not a key byte");
    }

    /// The README tells people to download one filename and the release
    /// workflow publishes another, and nothing else connects the two. A
    /// rename on either side leaves an install command that 404s, which
    /// is invisible here and immediate for anyone following the front
    /// door. So the workflow's asset name is the assertion.
    ///
    /// The name is deliberately unversioned, which is what lets the
    /// README hold a `releases/latest/download/` URL at all; this pins
    /// that too, since putting the version back would break the link
    /// silently one release later.
    #[test]
    fn the_readme_downloads_what_the_release_workflow_publishes() {
        let workflow = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.github/workflows/release.yml"
        ))
        .unwrap();
        let target = workflow
            .lines()
            .find_map(|l| l.trim().strip_prefix("TARGET: "))
            .expect("the workflow names a build target");
        let asset = format!("kuma-{target}");
        assert!(
            workflow.contains("echo \"name=kuma-${TARGET}\""),
            "the workflow builds its asset name from TARGET, unversioned"
        );

        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
        assert!(
            readme.contains(&format!("releases/latest/download/{asset}")),
            "README should download {asset} from the latest release"
        );

        // SECURITY.md quotes the verify command against the same asset, and
        // a verify command naming a file nobody has is worse than none: it
        // reads as a check that passed.
        let security =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/SECURITY.md")).unwrap();
        assert!(
            security.contains(&format!("{asset}.bundle")) && security.contains(&asset),
            "SECURITY.md should verify {asset} against its bundle"
        );
    }

    /// docs/contract.md states what 44.0 promises, and a promise page
    /// nobody links is a promise nobody can find. README's Documentation
    /// list is the front door, SECURITY.md is named there as the other
    /// half of the statement, and both directions are pinned here, along
    /// with the page still being the promises rather than a stub.
    #[test]
    fn the_contract_doc_exists_and_both_pages_name_it() {
        let contract =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/contract.md"))
                .unwrap();
        assert!(
            contract.contains("## The two promises"),
            "docs/contract.md should carry the promises themselves"
        );

        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
        assert!(
            readme.contains("docs/contract.md"),
            "README's Documentation list should link the contract"
        );

        let security =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/SECURITY.md")).unwrap();
        assert!(
            security.contains("docs/contract.md"),
            "SECURITY.md should name the contract as the other half of the statement"
        );
    }

    /// rust-toolchain.toml names the Rust that builds kuma, and every
    /// rust-toolchain step in CI names it again, because that action
    /// installs its own `toolchain` input. If the two drift, CI's
    /// checks and release builds run on a Rust nobody tested locally.
    #[test]
    fn every_ci_toolchain_is_the_pinned_one() {
        let root = env!("CARGO_MANIFEST_DIR");
        let file = std::fs::read_to_string(format!("{root}/rust-toolchain.toml")).unwrap();
        let pinned: toml::Value = toml::from_str(&file).unwrap();
        let channel = pinned["toolchain"]["channel"].as_str().unwrap();
        assert!(
            channel.split('.').count() == 3 && channel.split('.').all(|n| n.parse::<u32>().is_ok()),
            "rust-toolchain.toml pins a moving channel: {channel}"
        );
        let mut files = Vec::new();
        for dir in [".github/workflows", ".github/actions"] {
            for entry in walk(&format!("{root}/{dir}")) {
                if entry.ends_with(".yml") {
                    files.push(entry);
                }
            }
        }
        let mut sites = 0;
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                if !line.contains("uses: dtolnay/rust-toolchain@") {
                    continue;
                }
                sites += 1;
                let named = lines[at + 1..]
                    .iter()
                    .take_while(|l| !l.trim_start().starts_with("- "))
                    .find_map(|l| l.trim().strip_prefix("toolchain:"))
                    .map(str::trim);
                assert_eq!(
                    named,
                    Some(channel),
                    "{path}:{} installs a toolchain other than rust-toolchain.toml's",
                    at + 1
                );
            }
        }
        assert!(sites > 0, "no rust-toolchain steps found; the test reads the wrong place");
    }

    fn walk(dir: &str) -> Vec<String> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(walk(path.to_str().unwrap()));
            } else {
                found.push(path.to_string_lossy().into_owned());
            }
        }
        found
    }

    /// One job of a workflow, as text.
    fn workflow_job<'a>(workflow: &'a str, name: &str) -> &'a str {
        let jobs = workflow.split_once("\njobs:\n").expect("a workflow has jobs").1;
        let heading = format!("  {name}:\n");
        let start = if jobs.starts_with(&heading) {
            0
        } else {
            jobs.find(&format!("\n{heading}")).unwrap_or_else(|| panic!("no {name} job")) + 1
        };
        let job = &jobs[start..];
        let end = job
            .match_indices("\n  ")
            .map(|(at, _)| at)
            .find(|at| job[at + 3..].starts_with(|c: char| c.is_ascii_lowercase()))
            .unwrap_or(job.len());
        &job[..end]
    }

    fn workflow(path: &str) -> String {
        std::fs::read_to_string(format!("{}/.github/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    /// SECURITY.md says every file in a release is signed. Signing and
    /// attaching read one list, so a file cannot have only one of them,
    /// and nothing else attaches a file. The page is published once it
    /// has every file in that list, so the action that publishes it has
    /// to name the same ones.
    #[test]
    fn every_release_asset_is_signed() {
        let text = workflow("workflows/release.yml");
        let job = workflow_job(&text, "release");
        let step = |name: &str| {
            let (_, rest) = job.split_once(&format!("- name: {name}\n")).expect(name);
            rest.split("\n      - ").next().unwrap().to_string()
        };
        let sign = step("sign");
        assert!(
            sign.contains(r#"sign-blob --yes --bundle "$file.bundle" "$file""#)
                && sign.contains("done < ../files.txt"),
            "the sign step no longer signs each file in the list: {sign}"
        );
        let draft = step("make the draft release");
        assert!(
            draft.contains(r#"assets+=("dist/$file" "dist/$file.sha256" "dist/$file.bundle")"#)
                && draft.contains("done < files.txt"),
            "the release no longer attaches exactly what is in the list: {draft}"
        );
        assert_eq!(draft.matches(r#""${assets[@]}""#).count(), 2, "the create and the upload");
        let attaching = ["gh release upload", "gh release create"];
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            if attaching.iter().any(|verb| line.starts_with(verb)) {
                assert!(draft.contains(line), "a file is attached outside the list: {line}");
            }
        }

        let value = |key: &str| {
            text.lines().find_map(|l| l.trim().strip_prefix(key)).expect("the key is there")
        };
        let target = value("TARGET: ");
        let mut files: Vec<String> =
            value("BINARIES: ").split_whitespace().map(|b| format!("{b}-{target}")).collect();
        assert!(step("list the files").contains("echo kuma-x86_64.iso >> files.txt"));
        files.push("kuma-x86_64.iso".into());
        let action = workflow("actions/publish-release/action.yml");
        let (_, list) = action.split_once("for file in \\\n").expect("the action lists the files");
        let named: Vec<&str> = list
            .lines()
            .map(|l| l.trim().trim_end_matches('\\').trim())
            .take_while(|l| *l != "do")
            .collect();
        assert_eq!(named, files, "the publish-release action waits for the wrong files");
    }

    /// Compiling runs the build scripts of every crate. So the jobs that
    /// do it cannot write anything or sign, and the jobs that can do not
    /// compile. Their names come from a job that runs no build code,
    /// because an output becomes text in the shell that reads it.
    #[test]
    fn the_jobs_that_build_cannot_publish() {
        let shell = "uses: ./.github/actions/kuma-shell";
        let builds = ["cargo build", "cargo test", shell, "smoke.sh", "kuma build"];
        for (file, plan, publishers) in [
            ("release.yml", "plan", &["release"][..]),
            ("publish.yml", "plan", &["publish", "promote", "release"][..]),
        ] {
            let text = workflow(&format!("workflows/{file}"));
            let head = text.split_once("\njobs:\n").unwrap().0;
            assert!(head.contains("\npermissions:\n  contents: read\n"), "{file} starts read only");
            assert!(!head.contains(": write"), "{file} gives every job a write token");
            assert!(!text.contains("allow_unsigned"), "{file} can publish an unsigned image");

            let jobs = text.split_once("\njobs:\n").unwrap().1;
            let names = jobs.lines().filter_map(|l| {
                let name = l.strip_prefix("  ")?.strip_suffix(':')?;
                name.starts_with(|c: char| c.is_ascii_lowercase()).then_some(name)
            });
            let mut seen = 0;
            for name in names {
                seen += 1;
                let code: String = workflow_job(&text, name)
                    .lines()
                    .filter(|l| !l.trim_start().starts_with('#'))
                    .map(|l| format!("{l}\n"))
                    .collect();
                let built = builds.iter().find(|b| code.contains(**b));
                if publishers.contains(&name) {
                    assert!(code.contains(": write"), "{file}: {name} publishes nothing");
                    assert!(built.is_none(), "{file}: {name} can publish, and runs {built:?}");
                } else {
                    assert!(!code.contains(": write"), "{file}: {name} has a write token");
                    assert!(!code.contains("secrets."), "{file}: {name} has a secret");
                }
                if name == plan {
                    assert!(built.is_none(), "{file}: {plan} runs {built:?}");
                } else if built.is_some() {
                    assert!(!code.contains("    outputs:\n"), "{file}: {name} sets a job output");
                }
            }
            assert!(seen > publishers.len() + 1, "{file}: found only {seen} jobs");
        }
    }

    /// What gets released is built from nothing, and an image can only be
    /// published as a version if it is that version's code.
    #[test]
    fn a_release_is_the_tagged_code_built_from_nothing() {
        for file in ["release.yml", "publish.yml"] {
            let text = workflow(&format!("workflows/{file}"));
            for cache in ["rust-cache@", "actions/cache", "kuma-shell-cached"] {
                assert!(!text.contains(cache), "{file} uses {cache}");
            }
        }
        assert!(!workflow("actions/kuma-shell/action.yml").contains("uses: actions/cache"));
        let text = workflow("workflows/publish.yml");
        let plan = workflow_job(&text, "plan");
        let (_, step) = plan.split_once("- name: this version is tagged").expect("the step");
        assert!(step.contains("if: inputs.promote\n"));
        assert!(step.contains("git fetch --quiet --depth 1 origin \"refs/tags/v$VERSION\""));
        assert!(step.contains(
            "':(exclude).github' ':(exclude)scripts' ':(exclude)site' ':(exclude)*.md')"
        ));
        assert!(step.contains("FETCH_HEAD HEAD -- .github/actions/kuma-shell)"));
        assert!(step.contains("if [ -n \"$changed$shell\" ]; then"));
    }

    /// A change to only the website skips kuma's tests, so nothing but
    /// the website may be on that list. The website is still checked for
    /// private details, and only main can publish it.
    #[test]
    fn only_the_website_skips_the_tests() {
        fn ignored(text: &str) -> Vec<Vec<&str>> {
            text.split("    paths-ignore:\n")
                .skip(1)
                .map(|list| {
                    list.lines().map_while(|l| l.strip_prefix("      - ")).collect::<Vec<_>>()
                })
                .collect()
        }
        let site = "\"site/**\"";
        let ci = workflow("workflows/ci.yml");
        assert_eq!(ignored(&ci), [[site], [site]]);
        assert!(!ci.contains("    paths:"));
        let rolling = workflow("workflows/rolling.yml");
        assert_eq!(ignored(&rolling), [["\"**.md\"", "LICENSE", site]]);

        let text = workflow("workflows/site.yml");
        assert_eq!(text.matches("      - \"site/**\"\n").count(), 2, "push and pull_request");
        assert_eq!(text.matches("      - \"docs/**\"\n").count(), 2, "push and pull_request");
        let check = workflow_job(&text, "check");
        for (file, job) in [("ci.yml", workflow_job(&ci, "audit")), ("site.yml", check)] {
            assert!(job.contains("fetch-depth: 50\n"), "{file}");
            assert!(job.contains("uses: ./.github/actions/no-identity\n"), "{file}");
            assert!(job.contains("names: ${{ secrets.IDENTITY_REGEX }}"), "{file}");
        }
        assert!(check.contains("scripts/check-site.py site\n"));
        // The guide pages under site/ are built from docs/. A guide that
        // changed without regenerating them has to fail here, or the
        // website keeps a claim the docs retired.
        assert!(check.contains("python3 -I scripts/build-site.py\n"), "site/ is built from docs/");
        assert!(check.contains("git diff --quiet -- site;"), "a stale site/ is not caught");
        assert!(!check.contains("write"), "only publishing can change anything");
        let publish = workflow_job(&text, "publish");
        for needed in [
            "needs: [check, ready]\n",
            "needs.ready.outputs.ready == 'true'",
            "github.event_name != 'pull_request'",
            "github.ref == 'refs/heads/main'",
            "vars.PUBLISH_SITE == 'true'",
            "git diff --quiet HEAD FETCH_HEAD -- site;",
        ] {
            assert!(publish.contains(needed), "publishing no longer needs {needed}");
        }
        assert_eq!(text.matches("pages: write").count(), 1);

        // The website waits for its release, so both workflows that can
        // publish the release page have to start this one. GitHub matches
        // them by name, and a wrong name is not an error.
        assert!(workflow_job(&text, "ready").contains("scripts/site-ready.sh site)"));
        let (_, after) = text.split_once("  workflow_run:\n    workflows:\n").unwrap();
        let named: Vec<&str> = after.lines().map_while(|l| l.strip_prefix("      - ")).collect();
        assert_eq!(named, ["release", "publish"]);
        for name in named {
            let other = workflow(&format!("workflows/{name}.yml"));
            assert!(other.lines().any(|l| l == format!("name: {name}")), "{name}.yml's name");
            assert!(other.contains("uses: ./.github/actions/publish-release\n"), "{name}");
        }

        // A run another workflow started may not set off workflow_run, so
        // publishing the page starts the website directly, and both jobs
        // that publish it may.
        let action = workflow("actions/publish-release/action.yml");
        assert_eq!(action.matches("gh workflow run site.yml --ref main\n").count(), 1);
        assert_eq!(action.matches("start_site\n").count(), 2, "published, and already published");
        for name in ["release", "publish"] {
            let other = workflow(&format!("workflows/{name}.yml"));
            assert!(workflow_job(&other, "release").contains("actions: write\n"), "{name}");
        }
        // A called workflow cannot ask for more than its caller grants: the
        // run fails before it starts. rolling.yml calls release.yml.
        assert!(workflow_job(&workflow("workflows/rolling.yml"), "rolling")
            .contains("actions: write\n"));
    }

    /// With FFmpeg built in, kuma-files never gets the image's updates.
    /// Jobs that reuse the program need the libraries to run it.
    #[test]
    fn kuma_files_is_built_to_use_the_images_ffmpeg() {
        let action = workflow("actions/kuma-shell/action.yml");
        assert!(action.contains("--enable-shared --disable-static"));
        assert!(action.contains("does not use the image's $lib"));
        for user in ["kuma-siblings", "kuma-shell-cached"] {
            let text = workflow(&format!("actions/{user}/action.yml"));
            assert!(text.contains("ffmpeg-libs/* /usr/local/lib/"), "{user}");
            assert!(text.contains("sudo ldconfig"), "{user}");
        }
        for (file, job) in [("ci.yml", "siblings"), ("publish.yml", "build")] {
            let text = workflow(&format!("workflows/{file}"));
            assert!(workflow_job(&text, job).contains("/ffmpeg-libs/\n"), "{file}");
        }
    }

    /// A release is tested with the binaries its own run built. Waiting
    /// for another run's failed whenever there wasn't one.
    #[test]
    fn a_release_is_tested_with_the_binaries_it_built() {
        let publish = workflow("workflows/publish.yml");
        assert!(workflow_job(&publish, "build").contains("name: kuma-siblings\n"));
        assert!(workflow_job(&publish, "validate").contains("siblings: download\n"));
        let tests = workflow("workflows/published.yml");
        let jobs = tests.matches("uses: ./.github/actions/install-boot").count();
        let given = tests.matches("siblings: ${{ inputs.siblings || 'build' }}").count();
        assert!(jobs > 0);
        assert_eq!(given, jobs);

        let files = |text: &str, dir: &str| -> Vec<String> {
            text.lines().filter_map(|l| l.trim().strip_prefix(dir)).map(String::from).collect()
        };
        let ci = workflow("workflows/ci.yml");
        let tested = files(workflow_job(&ci, "siblings"), "target/debug/");
        assert_eq!(files(workflow_job(&publish, "build"), "target/release/"), tested);
    }

    /// `--published-delta` deletes root's podman storage, volumes and all.
    /// With no kuma to run, the script stops even if it isn't refused.
    #[test]
    fn the_smoke_test_that_wipes_podman_only_runs_on_githubs_runners() {
        let run = |actions: &str, runner: &str| {
            let out = std::process::Command::new("bash")
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/smoke.sh"))
                .args(["--published-delta", "example.invalid/none:1"])
                .env("KUMA", "/nonexistent/kuma")
                .env("GITHUB_ACTIONS", actions)
                .env("RUNNER_ENVIRONMENT", runner)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2));
            String::from_utf8(out.stderr).unwrap()
        };
        for (actions, runner) in [("", ""), ("true", "self-hosted"), ("", "github-hosted")] {
            let said = run(actions, runner);
            assert!(said.contains("only runs on GitHub's own runners"), "{said}");
        }
        assert!(run("true", "github-hosted").contains("no kuma binary"));
    }

    /// "It isn't there" has to come from the guest. If ssh fails, that is
    /// not an answer, and the check must not pass.
    #[test]
    fn a_smoke_check_fails_when_the_guest_does_not_answer() {
        let script =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/smoke.sh"))
                .unwrap();
        let start = script.find("\nguest_has() {\n").unwrap() + 1;
        let len = script[start..].find("\n}\n").unwrap() + 3;
        let helper = &script[start..start + len];
        for (guest_exit, want) in [(0, 0), (1, 1), (2, 9), (127, 9), (255, 9)] {
            let run = format!(
                "guest() {{ return {guest_exit}; }}\nbad() {{ exit 9; }}\n{helper}\nguest_has true"
            );
            let status = std::process::Command::new("bash").args(["-c", &run]).status().unwrap();
            assert_eq!(status.code(), Some(want), "the guest answered {guest_exit}");
        }

        let joined = script.replace("\\\n", " ").replace("&&\n", "&& ");
        for line in joined.lines().filter(|line| line.contains("&& bad ")) {
            let asks = ["guest ", "gsudo ", "sudoq "].iter().any(|ask| line.contains(ask));
            assert!(!asks, "this passes when ssh fails; use guest_has: {line}");
        }
    }

    /// The release page's image verification section names the registry
    /// path and the tag scheme publish.yml actually pushes. A verify
    /// command naming an image nobody published reads as a check that
    /// passed — the same standard the asset names are held to above —
    /// so the two workflows answer for each other here: one registry
    /// path, one tag scheme, and the key the verify names committed
    /// where the page says it is.
    #[test]
    fn the_release_pages_image_verification_names_what_publish_pushes() {
        let read = |name: &str| {
            std::fs::read_to_string(format!(
                "{}/.github/workflows/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        let release = read("release.yml");
        let publish = read("publish.yml");

        // The registry path, computed in both workflows: the page and
        // the push must not drift into two different images.
        assert!(
            release.contains("image=ghcr.io/$owner/kuma"),
            "the release workflow's what step should output the image path publish.yml pushes"
        );
        assert!(
            publish.contains("repo=\"ghcr.io/$owner/kuma\""),
            "publish.yml moved off the path the release page verifies"
        );

        // The pinned tag scheme: <tier>-<version>, tier niri because the
        // tag road is niri-only, version from Cargo.toml in both.
        assert!(
            release.contains(":niri-${{ needs.plan.outputs.version }}"),
            "the release page should verify the image's pinned tag, not a shape publish.yml never pushed"
        );
        assert!(
            publish.contains("-$version"),
            "publish.yml moved off the pinned-tag scheme the release page names"
        );

        // The image's trust shape is the KEY, not the binaries' keyless
        // identity: a policy.json can name a key and not a keyless
        // identity, which is why publish.yml signs with one and the
        // page must not teach the other.
        assert!(
            release.contains("cosign verify --key cosign.pub"),
            "the release page should verify the image against the committed public key"
        );
        assert!(
            release.contains("/raw/${{ needs.plan.outputs.tag }}/cosign.pub"),
            "the page should hand over the key from the tag that names the code that shipped"
        );
        assert!(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("cosign.pub").exists(),
            "the committed public key the page names exists"
        );
        // And not the keyless shape the blobs use — that command
        // verifies nothing about an image signed by key. Line-level:
        // the identity-pinned blocks belong to the blobs, and none of
        // them may grow an image reference.
        assert!(
            release
                .lines()
                .filter(|l| l.contains("--certificate-identity-regexp"))
                .all(|l| !l.contains("ghcr.io")),
            "a keyless verify line names the image; the image's trust shape is the key"
        );
    }

    /// The same trap, one asset over, and a worse one to fall into: the
    /// ISO is what a stranger downloads first, and it is 1.8 GB of it.
    /// The walkthrough leads with that URL, so a rename on either side
    /// makes step one of getting started a 404.
    ///
    /// Unversioned for the same reason the binary is, and pinned here for
    /// the same reason: putting the version back would break every
    /// `releases/latest/download/` link silently, one release later.
    #[test]
    fn the_docs_download_the_iso_the_release_workflow_publishes() {
        let workflow = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.github/workflows/release.yml"
        ))
        .unwrap();
        let asset = workflow
            .lines()
            .find_map(|l| l.trim().strip_prefix("name=\"").map(|r| r.trim_end_matches('"')))
            .expect("the release workflow names its ISO asset");
        assert!(asset.ends_with(".iso"), "expected an ISO asset name, got {asset}");
        assert!(
            !asset.contains("${{"),
            "the ISO asset name is unversioned, so the docs can hold a latest/download URL: {asset}"
        );

        let url = format!("releases/latest/download/{asset}");
        for doc in ["README.md", "docs/install.md"] {
            let text =
                std::fs::read_to_string(format!("{}/{doc}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert!(text.contains(&url), "{doc} should download {asset} from the latest release");
        }

        // Same standard the binary is held to: a verify command naming a
        // file nobody has reads as a check that passed.
        let security =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/SECURITY.md")).unwrap();
        assert!(
            security.contains(&format!("{asset}.bundle")),
            "SECURITY.md should verify {asset} against its bundle"
        );
    }

    /// What executes a command the walkthrough hands somebody.
    enum Proof {
        /// A file that runs it, and the text in that file which proves
        /// it. The text is read and checked, so an entry here is
        /// evidence rather than a claim.
        Runs(&'static str, &'static str),
        /// Nothing runs it, recorded as a decision rather than left as
        /// an oversight. Shrinking this list is what turns "somebody
        /// walked the walkthrough once" into a gate.
        Unexecuted(&'static str),
    }

    /// Every command in the guides (`GUIDES`), and what proves it.
    ///
    /// They are the front door: it is what a stranger types,
    /// in order, having never seen kuma. A command in it that nothing
    /// executes is a claim, and a command that drifts from what kuma
    /// actually accepts is a 404 with extra steps.
    ///
    /// This table cannot make an unrun command run. What it does is stop
    /// the count being unknown: a new command in the docs fails this
    /// test until somebody decides which list it belongs in, and a
    /// `Runs` entry whose evidence disappears fails the moment CI stops
    /// running it.
    const WALKTHROUGH: &[(&str, Proof)] = &[
        ("curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64.iso", Proof::Unexecuted("a sibling test checks the asset name; nothing runs the download")),
        ("lsblk", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("fwupdmgr get-updates", Proof::Unexecuted("fwupd's own command; doctor reads the same answer, and its parsing is unit-tested")),
        ("fwupdmgr update", Proof::Unexecuted("writes firmware; nothing here installs firmware")),
        ("sudo dd if=kuma-x86_64.iso of=/dev/sdX bs=4M status=progress conv=fsync", Proof::Unexecuted("writes a physical disk; CI boots the ISO file directly")),
        ("kuma install", Proof::Unexecuted("smoke.sh always passes --disk; the interactive live-media form is not run")),
        ("kuma", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("rpm-ostree status", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("rpm-ostree reset", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("sudo ostree admin pin booted", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("sudo bootc switch ghcr.io/letdown2491/kuma:niri", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("sudo rpm-ostree rebase ostree-unverified-registry:ghcr.io/letdown2491/kuma:niri", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("kuma doctor", Proof::Runs("scripts/smoke.sh", "kuma doctor --json")),
        ("sudo bootc rollback", Proof::Unexecuted("run on somebody else's system; nothing here tests that move")),
        ("flatpak install flathub org.gnome.Calculator", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("brew install ripgrep", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("kuma init --config ~/.config/kuma/kuma.toml", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma edit", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma check", Proof::Runs("scripts/smoke.sh", "\"$KUMA\" --config \"$file\" check")),
        ("kuma build", Proof::Runs("scripts/smoke.sh", "kuma_build \"$file\" \"$tag\"")),
        ("kuma switch --yes", Proof::Unexecuted("changes the next boot; smoke.sh stages with upgrade instead")),
        ("kuma add --flatpak org.gnome.Calculator", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma remove org.gnome.Calculator", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma sync", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma diff", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("boltctl list", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("boltctl enroll <ID>", Proof::Unexecuted("needs a Thunderbolt device; nothing here runs it")),
        ("kuma capture", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma capture --yes", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma capture io.github.kolunmi.Bazaar --yes", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma upgrade --check", Proof::Runs("scripts/smoke.sh", "kuma upgrade --check --json")),
        ("kuma upgrade --yes", Proof::Runs("scripts/smoke.sh", "kuma upgrade --yes --json")),
        ("kuma update --check", Proof::Runs("scripts/smoke.sh", "update --check")),
        ("kuma update --yes", Proof::Unexecuted("builds and stages a deployment; nothing runs it")),
        ("kuma rollback --yes", Proof::Unexecuted("changes the boot order; nothing runs it")),
        ("sudo kuma keymap apply de", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma hibernate", Proof::Unexecuted("needs a booted machine; smoke_install writes a disk without booting it")),
        ("kuma hibernate --yes", Proof::Unexecuted("smoke_install covers the same swapfile and arguments, written by the installer")),
        ("kuma hibernate --off --yes", Proof::Unexecuted("nothing runs it; it undoes a state no stage reaches")),
        ("kuma passwd partner", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("sudo firewall-cmd --permanent --zone=public --add-service=ssh", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("sudo firewall-cmd --reload", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("kuma clean", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("cd ~/my-project", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("kuma run no-home -- npm install", Proof::Unexecuted("smoke.sh runs both modes with /bin/true, and not npm")),
        ("kuma completions fish | source", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma snapshot", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma snapshot --restore /var/home/me/Documents/notes.txt", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("sudo install -d -m 0700 /var/lib/kuma/secrets", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("sudo install -m 0600 backup.env /var/lib/kuma/secrets/backup.env", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("rm backup.env", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("sudo kuma backup --init", Proof::Runs("scripts/smoke.sh", "sudoq \"kuma backup --init\"")),
        ("kuma backup", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("sudo kuma backup --list", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("sudo kuma backup --restore /var/home/me/Documents/notes.txt", Proof::Unexecuted("the dead-disk lap restores a whole home, not one path")),
        ("kuma install --disk /dev/nvme0n1 --restore recovery.env", Proof::Runs("scripts/smoke.sh", "restore_args=(--restore \"$restore\")")),
        ("journalctl -b -u kuma-restore.service", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("echo host=old-name | sudo tee /var/lib/kuma/restore-request", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("sudo systemctl start kuma-backup.service", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("kuma edit --print", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("chmod go-w ~/.config/kuma/kuma.toml", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("kuma --version", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("chmod +x ./app.AppImage", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("chmod +x kuma-x86_64-unknown-linux-musl", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("./kuma-x86_64-unknown-linux-musl upgrade --yes", Proof::Unexecuted("CI upgrades with the installed kuma, never with a downloaded copy")),
        ("kuma doctor --report > kuma-report.json", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64-unknown-linux-musl", Proof::Unexecuted("a sibling test checks the asset name; nothing runs the download")),
        ("curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-nostrd-x86_64-unknown-linux-musl", Proof::Unexecuted("a sibling test checks the asset name; nothing runs the download")),
        ("curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-nostr-x86_64-unknown-linux-musl", Proof::Unexecuted("a sibling test checks the asset name; nothing runs the download")),
        ("curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/nip46-relay-x86_64-unknown-linux-musl", Proof::Unexecuted("a sibling test checks the asset name; nothing runs the download")),
        ("mkdir -p ~/.local/bin", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("install -m 0755 kuma-x86_64-unknown-linux-musl ~/.local/bin/kuma", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("install -m 0755 kuma-nostrd-x86_64-unknown-linux-musl ~/.local/bin/kuma-nostrd", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("install -m 0755 kuma-nostr-x86_64-unknown-linux-musl ~/.local/bin/kuma-nostr", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("install -m 0755 nip46-relay-x86_64-unknown-linux-musl ~/.local/bin/nip46-relay", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("git clone https://github.com/Letdown2491/kumaUI", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("cd kumaUI", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("git checkout <commit>", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("bash scripts/vendor-gpui.sh", Proof::Unexecuted("the kuma-shell action runs it, in kumaUI's checkout")),
        ("./scripts/build.sh build --release", Proof::Unexecuted("kumaUI's own script; CI builds the same commit with cargo directly")),
        ("kuma init", Proof::Unexecuted("a test parses it; no smoke stage runs it")),
        ("kuma vm", Proof::Unexecuted("smoke.sh runs vm --no-run and boots the disk with qemu itself")),
        ("kuma vm --apply", Proof::Unexecuted("smoke.sh runs vm --no-run; nothing exercises --apply")),
        ("kuma iso", Proof::Unexecuted("the smoke test builds it with --tag")),
        ("kuma iso --tag ghcr.io/<owner>/kuma:<tag>", Proof::Runs("scripts/smoke.sh", "iso --tag")),
        ("kuma install --image ghcr.io/<owner>/kuma:<tag>", Proof::Runs("scripts/smoke.sh", "install --disk \"$raw\" --image")),
        ("kuma-nostr setup", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr import", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr bunker --qr", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr connect '<uri>'", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr apps", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr label <app> Phone", Proof::Unexecuted("a test parses it, and nothing runs the command")),
        ("kuma-nostr level <app> ask", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr prompts", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr approve <id>", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr deny <id>", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr log", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr export --output nostr-key.ncryptsec", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr import < nostr-key.ncryptsec", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr rotate", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr lock", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr unlock", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr destroy", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("kuma-nostr destroy --yes", Proof::Unexecuted("a test parses it, and the protocol tests cover the daemon; nothing runs the command")),
        ("systemctl --user stop 'dbus-:1.2-org.freedesktop.secrets@*.service'", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("read -rsp 'Login password: ' KEYRING_PASSWORD; echo", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("printf '%s' \"$KEYRING_PASSWORD\" | gnome-keyring-daemon --unlock --components=secrets", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("unset KEYRING_PASSWORD", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("systemctl --user restart kuma-nostrd.service", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("mv ~/.local/state/kuma-nostr/apps.json ~/apps.json.damaged", Proof::Unexecuted("not a kuma command; nothing here runs it")),
        ("git clone nostr://<address>", Proof::Unexecuted("needs a repository on a relay; the image build runs ngit --version")),
        ("git clone htree://<address>", Proof::Unexecuted("needs a repository on the network; the image build runs htree --version")),
    ];

    /// Every verb is named somewhere a person reads.
    ///
    /// The sibling test walks the docs and checks each command against
    /// the CLI. This walks it the other way, which is the direction a
    /// new verb goes missing in: a verb once shipped, worked, and was
    /// documented nowhere, and every test passed. A verb nobody can find
    /// is a feature nobody has.
    ///
    /// The exceptions are named rather than filtered by a rule, so that
    /// adding one is a decision somebody makes on purpose.
    #[test]
    fn every_verb_is_documented_somewhere() {
        use clap::CommandFactory;
        /// Whether the docs name `kuma <verb>` as a command rather than
        /// as the first two words of a longer one. "kuma builds an
        /// image" is prose about the tool, and a substring match cannot
        /// tell it from the verb `build` being documented.
        fn names_command(docs: &str, verb: &str) -> bool {
            let needle = format!("kuma {verb}");
            docs.match_indices(&needle).any(|(at, _)| {
                docs[at + needle.len()..]
                    .chars()
                    .next()
                    .is_none_or(|next| !next.is_alphanumeric() && next != '-' && next != '_')
            })
        }
        /// Verbs deliberately absent from the prose.
        const UNDOCUMENTED: &[(&str, &str)] = &[
            (
                "boot-titles",
                "hidden; kuma-boot-titles.service runs it and nothing asks a person to",
            ),
            (
                "accounts-heal",
                "hidden; kuma-user-sync.service's ExecStartPre runs it and nothing asks a \
                 person to — the gap it heals is #60's, and the converger it serves is \
                 documented as [other_users] rather than as a command",
            ),
            (
                "flatpak-overrides",
                "hidden; two units and `kuma sync` run it, and the feature it converges \
                 is documented as [overrides] rather than as a command",
            ),
            (
                "first-declaration",
                "hidden; only `kuma install` runs it, inside the build that makes the \
                 installed system, and what it writes is documented as the installer's \
                 kuma.toml",
            ),
        ];
        let docs: String = [
            "README.md",
            "docs/using.md",
            "docs/backups.md",
            "docs/troubleshooting.md",
            "docs/building.md",
            "docs/configuration.md",
            "docs/concepts.md",
            "docs/desktops.md",
            "docs/agents.md",
        ]
        .iter()
        .map(|name| {
            std::fs::read_to_string(format!("{}/{name}", env!("CARGO_MANIFEST_DIR")))
                .unwrap_or_default()
        })
        .collect();
        // The matcher, proven on prose before it is trusted on the
        // pages: every verb passes today, so nothing about running it
        // over the docs could show it apart.
        assert!(names_command("run `kuma build` first", "build"), "a command is a mention");
        assert!(
            !names_command("kuma builds an image from it", "build"),
            "prose about the tool is not the verb being documented"
        );

        let mut missing: Vec<String> = Vec::new();
        for sub in crate::Cli::command().get_subcommands() {
            let verb = sub.get_name();
            if UNDOCUMENTED.iter().any(|(name, _)| *name == verb) {
                continue;
            }
            if !names_command(&docs, verb) {
                missing.push(verb.to_string());
            }
        }
        assert!(
            missing.is_empty(),
            "these verbs exist and no page mentions them: {}",
            missing.join(", ")
        );
    }

    /// Commands as the guides give them: `$ ` prefixed, with the
    /// trailing comment (which is prose, not argument) removed.
    fn walkthrough_commands() -> Vec<String> {
        let mut seen = Vec::new();
        for cmd in super::GUIDES.iter().flat_map(|doc| super::documented_commands(doc)) {
            if !seen.contains(&cmd) {
                seen.push(cmd);
            }
        }
        seen
    }

    /// Every ```toml block on a page a person reads. Some are only the
    /// section being explained, so the key every file needs is added.
    /// Parsed, not validated: a section can need another one the page
    /// has already given.
    #[test]
    fn every_toml_example_in_the_docs_parses() {
        let mut checked = 0;
        for doc in super::GUIDES.iter().chain(&["README.md", "docs/configuration.md"]) {
            let text =
                std::fs::read_to_string(format!("{}/{doc}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            for part in text.split("```toml\n").skip(1) {
                let block = part.split("```").next().unwrap();
                let full = if block.contains("schema_version") {
                    block.to_string()
                } else {
                    format!("schema_version = 1\n{block}")
                };
                if let Err(e) = toml::from_str::<Config>(&full) {
                    panic!("{doc} has an example kuma refuses:\n{block}\n{e}");
                }
                checked += 1;
            }
        }
        assert!(checked > 8, "expected the docs to be full of examples, found {checked}");
    }

    /// Every key the schema has is a row in its own section of the
    /// settings reference, and every row there is still a key. Scoped to
    /// the section because names repeat: `enable` is in four of them.
    #[test]
    fn the_settings_reference_lists_every_setting() {
        use std::collections::{BTreeMap, BTreeSet};
        fn resolve<'a>(
            root: &'a serde_json::Value,
            v: &'a serde_json::Value,
        ) -> &'a serde_json::Value {
            if let Some(name) = v["$ref"].as_str() {
                return resolve(root, root.pointer(&name[1..]).expect("a $ref resolves"));
            }
            let inner = ["anyOf", "allOf"].iter().filter_map(|k| v[*k].as_array()).flatten();
            inner.clone().find(|x| x["$ref"].is_string()).map_or(v, |x| resolve(root, x))
        }
        fn walk(
            root: &serde_json::Value,
            v: &serde_json::Value,
            section: &str,
            out: &mut BTreeMap<String, BTreeSet<String>>,
        ) {
            let Some(properties) = v["properties"].as_object() else { return };
            for (key, value) in properties {
                let value = resolve(root, value);
                let path =
                    if section.is_empty() { key.clone() } else { format!("{section}.{key}") };
                let each = resolve(root, &value["additionalProperties"]);
                if value["properties"].is_object() {
                    walk(root, value, &path, out);
                } else if each["properties"].is_object() {
                    walk(root, each, &path, out);
                } else if path == "system.ca_certificates" || path == "packages.flatpak_remotes" {
                    // Their keys are the reader's own names, so the
                    // section is the entry.
                    out.entry(path).or_default();
                } else {
                    out.entry(section.to_string()).or_default().insert(key.clone());
                }
            }
        }
        let schema = serde_json::to_value(schemars::schema_for!(Config)).unwrap();
        let mut wanted = BTreeMap::new();
        walk(&schema, &schema, "", &mut wanted);

        let page =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/configuration.md"))
                .unwrap();
        let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut section = String::new();
        for line in page.lines() {
            if line.starts_with("## ") || line.starts_with("### ") {
                section = line.trim_start_matches('#').trim().trim_matches(['[', ']']).to_string();
                listed.entry(section.clone()).or_default();
            } else if let Some(key) = line.strip_prefix("| `").and_then(|l| l.split('`').next()) {
                listed.entry(section.clone()).or_default().insert(key.to_string());
            }
        }
        assert!(wanted.len() > 8, "the schema walk found too little: {wanted:?}");
        assert_eq!(listed, wanted, "docs/configuration.md (left) and the schema (right) differ");
    }

    /// Publishing gates the mutable tag on the validation. The laps
    /// install and boot a digest-pinned ref to the bytes this run
    /// pushed; the promote job moves the tags people pull only if every
    /// lap came back green. Two of the first three publishes failed
    /// their validations after the tags were already live (44.3.0's
    /// signatures, 44.6.0's greeter) — under the old order the laps
    /// could tell somebody the same day, but what they said was that
    /// the broken thing was public. Composes of one commit are not
    /// byte-stable (src/lock.rs: layered packages resolve live on
    /// purpose), so gating on "the same image built again" is not an
    /// option: the bytes that go live must be the bytes that were
    /// validated. The pin is repo@digest because containers/image
    /// refuses a reference that carries both a tag and a digest —
    /// tag@digest died at the install preflight before any VM booted
    /// (2026-10-10's third red publish).
    #[test]
    fn publishing_triggers_the_workflow_that_validates_what_was_published() {
        let read = |name: &str| {
            std::fs::read_to_string(format!(
                "{}/.github/workflows/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        let publish = read("publish.yml");
        assert!(
            publish.contains("uses: ./.github/workflows/published.yml"),
            "publish.yml should call the workflow that validates what it published"
        );
        assert!(
            publish.contains("needs: publish"),
            "the validation runs after the staging push, so the laps see this run's bytes"
        );
        assert!(
            publish
                .contains("image: ${{ needs.publish.outputs.repo }}@${{ needs.publish.outputs.digest }}"),
            "the validation should install the digest-pinned repo ref, not a default and not an unpinned tag: \
             a tag can move under a concurrent publish and put different bytes under this run's verdict"
        );
        assert!(
            publish.contains("needs: [publish, validate]"),
            "the promote job waits on the validation: the tags move only when every lap is green"
        );
        assert!(
            publish.contains("crane tag"),
            "the promotion re-points the tags at the validated digest without moving bytes, \
             so the digest the signature names is the digest the tags serve"
        );
        assert!(
            read("published.yml").contains("workflow_call:"),
            "published.yml has to be callable for publish.yml to call it"
        );
    }

    /// The half of "your declaration keeps working" that can be checked
    /// today.
    ///
    /// Schema v1 is claimed permanent, and until now nothing held anyone
    /// to it: every field could be renamed, every default changed, and
    /// the only thing that would notice is somebody upgrading a machine
    /// whose declaration predates the change. `tests/declarations/` holds
    /// every distinct shape this project has ever shipped as an example,
    /// named for the release that introduced it, and all of them have to
    /// parse and validate on the kuma being built now.
    ///
    /// The examples are a proxy for declarations nobody here can see.
    /// They are the ones that shipped as documentation, so they are the
    /// ones a stranger copied.
    ///
    /// This says nothing about the other direction, a declaration from a
    /// newer kuma read by an older one, which is a hard parse error today
    /// (`deny_unknown_fields`) and the design question 0.14 exists for.
    #[test]
    fn every_declaration_this_project_ever_shipped_still_works() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/declarations");
        let (mut checked, mut removed) = (0, 0);
        for entry in std::fs::read_dir(dir).expect("the corpus directory exists").flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            // COSMIC's removal was announced in 45.9.0 and made in 45.10.0
            // (docs/contract.md). Its declarations stay here so they keep
            // failing the same way: with the message that names the move,
            // never a bare parse error.
            if text.lines().any(|l| l.trim() == "desktop = \"cosmic\"") {
                let err = toml::from_str::<Config>(&text)
                    .expect_err(&format!("{name} still builds COSMIC"))
                    .to_string();
                assert!(err.contains(COSMIC_REMOVED), "{name}: {err}");
                removed += 1;
                continue;
            }
            let config: Config =
                toml::from_str(&text).unwrap_or_else(|e| panic!("{name} no longer parses: {e}"));
            config.validate().unwrap_or_else(|e| panic!("{name} no longer validates: {e}"));
            checked += 1;
        }
        assert!(checked >= 7, "the corpus should hold every shape that shipped, found {checked}");
        assert_eq!(removed, 8, "the eight COSMIC declarations that shipped");

        // What keeps the corpus from rotting: whatever ships today is
        // what somebody copies tomorrow, so it has to be in here before
        // it becomes history.
        for example in
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples")).unwrap().flatten()
        {
            let path = example.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            // `.gitignore` keeps `examples/*.kuma.toml` and
            // `examples/kuma.toml` out of the repo: those are somebody's
            // own machine, sitting in the same directory as the ones that
            // ship. Reading them would fail this test on the machine that
            // has one and pass in CI, which is worse than either.
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name == "kuma.toml" || name.ends_with(".kuma.toml") {
                continue;
            }
            let current = std::fs::read_to_string(&path).unwrap();
            let in_corpus = std::fs::read_dir(dir)
                .unwrap()
                .flatten()
                .any(|f| std::fs::read_to_string(f.path()).map(|t| t == current).unwrap_or(false));
            assert!(
                in_corpus,
                "{} changed and is not in tests/declarations/; copy it there as \
                 <next-version>-<name>.toml so it keeps parsing after it ships",
                path.display()
            );
        }
    }

    /// The gate item of 0.12, and the honest version of "somebody walked
    /// the walkthrough and it worked".
    #[test]
    fn every_command_in_the_walkthrough_is_executed_or_named_as_unexecuted() {
        let documented = walkthrough_commands();
        assert!(
            documented.len() > 10,
            "the walkthrough should hand somebody more than a handful of commands"
        );

        for cmd in &documented {
            assert!(
                WALKTHROUGH.iter().any(|(known, _)| known == cmd),
                "the walkthrough gained a command nothing has decided about: {cmd}\n\
                 add it to WALKTHROUGH as Runs(file, evidence) or Unexecuted(reason)"
            );
        }
        for (known, _) in WALKTHROUGH {
            assert!(
                documented.iter().any(|cmd| cmd == known),
                "WALKTHROUGH names a command the docs no longer give: {known}"
            );
        }

        // Every claim of coverage is read back out of the file that
        // makes it, so this cannot decay into a list of good intentions.
        let mut executed = 0;
        for (cmd, proof) in WALKTHROUGH {
            match proof {
                Proof::Runs(file, evidence) => {
                    let text =
                        std::fs::read_to_string(format!("{}/{file}", env!("CARGO_MANIFEST_DIR")))
                            .unwrap_or_else(|_| {
                                panic!("{cmd} claims {file} runs it, and there is no such file")
                            });
                    assert!(
                        text.contains(evidence),
                        "{cmd} claims {file} runs it, but {file} no longer contains: {evidence}"
                    );
                    executed += 1;
                }
                Proof::Unexecuted(reason) => {
                    assert!(!reason.trim().is_empty(), "{cmd} is unexecuted for no stated reason");
                }
            }
        }
        assert!(executed > 0, "nothing in the walkthrough is executed by anything");
    }

    /// Everything on a kuma machine that outlives an image update, and
    /// what kuma does about each kind of it.
    ///
    /// This is the sweep that opened 0.13, turned into something that
    /// cannot rot. The finding it came from is that `/etc` alone carried
    /// 81 files the image never shipped, from a unit enabled with no
    /// unit file to a distribution's leftovers, and every one of them was
    /// outside every surface kuma had. The answer was not to declare all
    /// of it. It was to decide, per kind, whether kuma owns it, reports
    /// it, or deliberately leaves it, and then to write the third one
    /// down where a person can read it.
    ///
    /// **There is no fourth arm, and that is the test.** A kind of state
    /// nobody classified is the bug this rung exists to end, so a new
    /// section in the declaration fails here until it has a row, and a
    /// row claiming the docs say something fails until they do.
    #[test]
    fn every_kind_of_persistent_state_is_classified() {
        /// Where a kind of state is answered.
        enum Owned {
            /// The declaration owns it; names the section that does.
            Declared(&'static str),
            /// `kuma doctor` reports it; names the label it grades under.
            Graded(&'static str),
            /// Deliberately outside; names a phrase the docs must carry,
            /// because "out of scope" is only honest when it is written
            /// somewhere a person will find it.
            OutOfScope(&'static str),
        }
        use Owned::*;
        const STATE: &[(&str, Owned)] = &[
            ("flatpak permission overrides", Declared("overrides")),
            ("installed flatpaks", Declared("packages")),
            ("brew formulae", Declared("packages")),
            ("rpm packages", Declared("packages")),
            ("system unit enablement", Declared("services")),
            ("timezone, locale, hostname, desktop, trusted CAs", Declared("system")),
            ("the declared account", Declared("user")),
            ("the additional declared accounts", Declared("other_users")),
            ("local btrfs snapshots", Declared("snapshots")),
            ("offsite copies of what snapshots keep", Declared("backup")),
            // The nostr layer's identity: the vault lives in the login
            // keyring (user state, not the image's), the pairings and
            // the activity log in the daemon's own state dir — all of
            // it user state an image update does not touch.
            ("the nostr vault and pairings", Declared("nostr")),
            // New with [backup], and a kind of its own: a secret the
            // declaration names and deliberately does not hold, sitting
            // in /var where it survives every rebuild. Graded rather
            // than declared, because what can be checked is whether the
            // machine has the thing its declaration asked for.
            ("a credential the declaration names", Graded("backup")),
            ("/etc files this image owns", Graded("etc")),
            ("a unit enabled with no unit file", Graded("enablement")),
            ("a flatpak override pointing at nothing", Graded("flatpak overrides")),
            ("/etc files the image never shipped", OutOfScope("never shipped")),
            ("dconf and GSettings", OutOfScope("dconf")),
            ("the portal permission store", OutOfScope("portal permission")),
            ("units in a user's own manager", OutOfScope("systemd --user")),
            ("network connections and their secrets", OutOfScope("NetworkManager")),
            ("machine identity", OutOfScope("host keys")),
            ("home directories", OutOfScope("/var/home")),
            ("device pairings", OutOfScope("pairings")),
        ];

        let schema = serde_json::to_value(schemars::schema_for!(Config)).unwrap();
        let properties = schema["properties"].as_object().expect("the schema has properties");
        let doctor =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/inspect.rs"))
                .unwrap();
        // Only the section that exists to say what is out of scope
        // counts. A word that happens to appear elsewhere on the page is
        // not the docs telling anyone anything, and scoping the search
        // is what stops this from passing on a coincidence.
        let page =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/concepts.md"))
                .unwrap();
        const HEADING: &str = "## What a declaration does not reproduce";
        let docs = page
            .split_once(HEADING)
            .map(|(_, rest)| rest.split("\n## ").next().unwrap_or(rest).to_string())
            .unwrap_or_else(|| panic!("docs/concepts.md has no `{HEADING}` section"));

        for (kind, owned) in STATE {
            match owned {
                Declared(section) => assert!(
                    properties.contains_key(*section),
                    "{kind} claims [{section}] declares it, and the schema has no such section"
                ),
                // The label as doctor writes it, quotes included, so a
                // renamed check fails here rather than leaving a kind of
                // state claiming a grade nobody emits.
                Graded(label) => assert!(
                    doctor.contains(&format!("\"{label}\"")),
                    "{kind} claims doctor grades it as `{label}`, and no check reports under that name"
                ),
                OutOfScope(phrase) => assert!(
                    docs.contains(*phrase),
                    "{kind} is called out of scope, and the section that exists to say so \
                     never mentions {phrase:?}"
                ),
            }
        }

        // The anti-rot half: a new section in the declaration is a new
        // kind of state, and it does not get to arrive unclassified.
        for section in properties.keys() {
            if section == "schema_version" {
                continue;
            }
            assert!(
                STATE.iter().any(|(_, owned)| matches!(owned, Declared(s) if s == section)),
                "[{section}] is in the schema and nothing here says what it covers"
            );
        }
    }

    /// The release workflow pulls a tag's notes out of CHANGELOG.md and
    /// refuses to publish without them, which is what stops the file
    /// rotting. That check runs after the tag exists, and a tag is the one
    /// thing here that cannot be taken back, so the same question is asked
    /// where a version bump is still a working tree: the bump moves
    /// Cargo.toml, Cargo.lock, and the changelog together or it fails.
    #[test]
    fn the_changelog_has_a_section_for_this_version() {
        let changelog =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/CHANGELOG.md")).unwrap();
        let heading = format!("## v{}", env!("CARGO_PKG_VERSION"));
        assert!(
            changelog.lines().any(|l| l == heading || l.starts_with(&format!("{heading} "))),
            "CHANGELOG.md needs a `{heading}` section before this version can be released"
        );
        // Where the next release's notes accumulate. Without the heading
        // there is nowhere for an entry to land in the same push as its
        // change, and a section written at tag time is written from memory.
        assert!(
            changelog.lines().any(|l| l == "## Unreleased"),
            "CHANGELOG.md needs an `## Unreleased` section for the next release's notes"
        );
    }

    /// The changelog reads newest first: `Unreleased` is the very first
    /// section — the next release's notes accumulate above everything —
    /// and every version heading descends below it. Nothing checked
    /// order for the whole life of the file, and the v45.2.0 bump
    /// shipped a changelog where the new release sat BELOW the previous
    /// one and `Unreleased` floated mid-history: a test that only asked
    /// whether headings exist cannot see a scrambled file.
    #[test]
    fn the_changelog_reads_newest_first() {
        let changelog =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/CHANGELOG.md")).unwrap();
        let headings: Vec<&str> = changelog.lines().filter_map(|l| l.strip_prefix("## ")).collect();
        assert_eq!(
            headings.first().copied(),
            Some("Unreleased"),
            "Unreleased is the first section: the next release's notes accumulate at the top"
        );
        let mut previous: Option<(u64, u64, u64)> = None;
        for heading in headings.iter().skip(1) {
            // The heading carries a date after the version; the version
            // token is the first word, and its dotted prefix is the shape
            // dev.rs's stamp parser already speaks.
            let version = heading.split_whitespace().next().unwrap_or_default();
            let parts: Vec<u64> = version
                .strip_prefix('v')
                .unwrap_or(version)
                .split('.')
                .filter_map(|p| p.parse().ok())
                .collect();
            assert_eq!(parts.len(), 3, "unexpected heading shape: `## {heading}`");
            let current = (parts[0], parts[1], parts[2]);
            if let Some(previous) = previous {
                assert!(
                    current < previous,
                    "the changelog reads newest first: v{current:?} follows v{previous:?}"
                );
            }
            previous = Some(current);
        }
    }

    /// The README's example declaration is the first thing anyone copies,
    /// so it is held to the same bar as the committed examples. It has
    /// been wrong before: it showed `password_hash = '...'` for months,
    /// which is a placeholder the parser now rejects precisely because it
    /// built an image that failed on first boot.
    #[test]
    fn the_readme_example_is_a_valid_declaration() {
        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
        let block = readme
            .split_once("```toml\n")
            .and_then(|(_, rest)| rest.split_once("```"))
            .map(|(block, _)| block)
            .expect("README has a ```toml example");
        let config: Config = toml::from_str(block).expect("README example parses");
        config.validate().expect("README example validates");
        assert!(config.user.is_some(), "the example shows a declared [user]");
    }

    /// This guide's example is the one a newcomer copies, which makes
    /// it the worst place for a declaration that does not build. The
    /// README's is read; this one is typed.
    #[test]
    fn the_using_guides_example_is_a_valid_declaration() {
        let doc =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/using.md")).unwrap();
        let block = doc
            .split_once("```toml\n")
            .and_then(|(_, rest)| rest.split_once("```"))
            .map(|(block, _)| block)
            .expect("docs/using.md has a ```toml example");
        let config: Config = toml::from_str(block).expect("the docs/using.md example parses");
        config.validate().expect("the docs/using.md example validates");

        // The walkthrough tells the reader to run `kuma passwd` and paste
        // the result in, so the example must not already carry one: a
        // published hash in the document everyone copies is the one place
        // it would spread furthest.
        assert!(
            config.user.as_ref().is_some_and(|u| u.password_hash.is_none()),
            "the walkthrough's example must declare a user and no password hash"
        );
    }

    /// niri.toml says it shows every field the schema accepts,
    /// which is a promise a reader can't check and a schema change can
    /// quietly break. `services.disable` and `system.brew` were both
    /// missing when this was written.
    ///
    /// Commented-out fields count: an optional field is documented by
    /// showing its shape, not by being switched on in the example.
    #[test]
    fn the_full_example_documents_every_field() {
        let schema = serde_json::to_value(schemars::schema_for!(Config)).unwrap();
        let example =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/niri.toml"))
                .unwrap();

        // Field names from the schema itself, so a new one is covered the
        // day it lands rather than the day someone remembers.
        let mut fields: Vec<String> = Vec::new();
        let mut collect = |object: &serde_json::Value| {
            if let Some(props) = object["properties"].as_object() {
                fields.extend(props.keys().cloned());
            }
        };
        collect(&schema);
        if let Some(defs) = schema["$defs"].as_object() {
            for definition in defs.values() {
                collect(definition);
            }
        }
        assert!(fields.len() > 10, "schema walk found only {fields:?}");

        let mut documented_names: std::collections::BTreeSet<String> = Default::default();
        for line in example.lines() {
            let line = line.trim_start().trim_start_matches('#').trim_start();
            if let Some(header) = line.strip_prefix('[').and_then(|rest| rest.split(']').next()) {
                for segment in header.split('.') {
                    let name = segment.trim().trim_matches('"');
                    if !name.is_empty() {
                        documented_names.insert(name.to_string());
                    }
                }
                continue;
            }
            if let Some((key, _)) = line.split_once('=') {
                let key = key.trim().trim_matches('"');
                if !key.is_empty() {
                    documented_names.insert(key.to_string());
                }
            }
        }

        for field in &fields {
            // Every name the example spells anywhere: the key on the
            // left of an `=`, and each segment of a table header, so a
            // field nested two deep (`[system.ca_certificates]`) counts
            // exactly like a top-level one. Commented lines count too:
            // an optional field is documented by showing its shape, not
            // by being switched on.
            //
            // Quoted names inside a header split into segments as well,
            // so `[overrides."org.example.App"]` contributes `org`,
            // `example` and `App`. Harmless, because no schema field is
            // spelled like a fragment of a reverse-DNS id.
            let documented = documented_names.contains(field);
            assert!(documented, "examples/niri.toml never mentions `{field}`");
        }
    }

    #[test]
    fn flatpak_remotes_are_named_before_their_apps() {
        let with = |remotes: &str, apps: &str| {
            let text = format!(
                "schema_version = 1\n[packages]\nflatpak = [{apps}]\n[packages.flatpak_remotes]\n{remotes}"
            );
            toml::from_str::<Config>(&text).unwrap().validate().map_err(|e| e.to_string())
        };
        let store = "store = \"oci+https://registry.example.com\"\n";
        assert!(with(store, "\"store:io.example.App\", \"org.mozilla.firefox\"").is_ok());
        let repo = "store = \"https://example.com/store.flatpakrepo\"\n";
        assert!(with(repo, "\"store:io.example.App\"").is_ok());
        let err = with(store, "\"other:io.example.App\"").unwrap_err();
        assert!(err.contains("\"other\"") && err.contains("flatpak_remotes"), "{err}");
        let err = with("flathub = \"oci+https://x.example\"\n", "").unwrap_err();
        assert!(err.contains("already has"), "{err}");
        // A plain https URL to a repo carries no signing key, so it's refused.
        assert!(with("store = \"https://example.com/repo\"\n", "").is_err());
        assert!(with("store = \"oci+https://x.example/$(id)\"\n", "").is_err());
        let err = with(store, "\"io.example.App\", \"store:io.example.App\"").unwrap_err();
        assert!(err.contains("twice"), "{err}");
        assert!(with(store, "\"store:-io.example.App\"").is_err());
        // Orchard is built in, like Flathub: its apps need no store here.
        assert!(with("", "\"orchard-rocks:io.github.Letdown2491.satori\"").is_ok());
        let err = with("orchard-rocks = \"oci+https://apps.orchard.rocks\"\n", "").unwrap_err();
        assert!(err.contains("already has"), "{err}");
        let err = with("", "\"flathub:org.mozilla.firefox\"").unwrap_err();
        assert!(err.contains("\"org.mozilla.firefox\""), "{err}");
    }

    /// Two fields turn their value straight into a path component: an
    /// override's app id and a CA anchor's name. `".."` satisfied every
    /// other rule, validated clean, and then failed the build with an
    /// I/O error about a directory rather than a message anyone could
    /// act on. The rule is general because the reason is: nothing in
    /// this file is legitimately spelled without a letter or a digit.
    #[test]
    fn a_name_made_only_of_punctuation_is_refused_before_it_becomes_a_path() {
        let dots = "schema_version = 1\n[overrides.\"..\"]\nsockets = [\"wayland\"]\n";
        let config: Config = toml::from_str(dots).unwrap();
        let err = config.validate().unwrap_err().to_string();
        assert!(err.contains("not a name"), "{err}");

        let anchor = "schema_version = 1\n[system.ca_certificates]\n\
                      \".\" = \"\"\"\n-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n\"\"\"\n";
        let config: Config = toml::from_str(anchor).unwrap();
        assert!(config.validate().is_err());

        // and the ordinary shapes still pass, including the dotted ones
        for good in ["org.mozilla.firefox", "my-root-ca", "America/Denver", "en_US.UTF-8"] {
            validate_name(good, "probe", &['.', '-', '_', '/']).unwrap();
        }
    }

    /// An anchor is public by construction, which is the whole reason
    /// this key can exist in a file that gets committed and baked
    /// world-readable. A private key pasted here would be that reasoning
    /// turned inside out, so the shape is checked rather than trusted.
    #[test]
    fn a_ca_anchor_must_be_a_certificate_and_never_a_key() {
        let with = |body: &str| {
            format!("schema_version = 1\n[system.ca_certificates]\nmine = \"\"\"\n{body}\"\"\"\n")
        };
        let cert = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";
        let config: Config = toml::from_str(&with(cert)).unwrap();
        config.validate().unwrap();

        let config: Config = toml::from_str(&with("not a certificate at all\n")).unwrap();
        let err = config.validate().unwrap_err().to_string();
        assert!(err.contains("PEM certificate"), "{err}");

        let key = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n\
                   -----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----\n";
        let config: Config = toml::from_str(&with(key)).unwrap();
        let err = config.validate().unwrap_err().to_string();
        assert!(err.contains("private key"), "{err}");
        assert!(err.contains("could read the key"), "the refusal says why: {err}");
    }

    /// The whole point of naming the credential is that the credential
    /// is not in the file, and the way that gets undone is not by anyone
    /// deciding to: it is by pasting a restic command line that already
    /// The address lands in single quotes inside a root script, so a
    /// quote in it closes the string. Every other value that reaches
    /// generated shell is validated; this was the one that was not.
    #[test]
    fn a_repo_that_could_close_its_own_quoting_is_refused() {
        let with = |repo: &str| {
            let toml = format!(
                "schema_version = 1\n[snapshots]\nenable = true\n\
                 [backup]\nenable = true\nrepo = {repo:?}\n"
            );
            toml::from_str::<Config>(&toml).unwrap().validate()
        };
        for hostile in
            ["b2:kuma'; touch /tmp/pwned; :'", "b2:kuma$(id)", "b2:kuma`id`", "--kuma", "b2:k uma"]
        {
            assert!(with(hostile).is_err(), "should be refused: {hostile:?}");
        }
        for real in [
            "s3:https://minio.example:9000/kuma",
            "sftp:user@host:/srv/kuma",
            "rclone:start9:kuma",
            "b2:kuma-backups",
            "/mnt/usb/kuma",
        ] {
            with(real).unwrap_or_else(|e| panic!("{real} should validate: {e}"));
        }
    }

    /// worked. `sftp:user@host:/path` is ordinary and has to keep
    /// passing, so what is refused is a colon inside the userinfo.
    #[test]
    fn a_repo_carrying_its_own_password_is_refused() {
        let with_password = |repo: &str| {
            let toml = format!(
                "schema_version = 1\n[snapshots]\nenable = true\n\
                 [backup]\nenable = true\nrepo = {repo:?}\n"
            );
            toml::from_str::<Config>(&toml).unwrap().validate()
        };

        for repo in
            ["s3:https://KEY:SECRET@minio.example:9000/kuma", "sftp:user:hunter2@host:/srv/kuma"]
        {
            let err = with_password(repo).unwrap_err().to_string();
            assert!(err.contains("password"), "{repo}: {err}");
            assert!(err.contains("backup.secret"), "the refusal says where it goes: {err}");
        }

        // An `@` is not the tell. These are how people legitimately
        // address a repository and every one has to survive.
        for repo in [
            "sftp:user@host:/srv/kuma",
            "s3:https://minio.example:9000/kuma",
            "rclone:start9:kuma",
            "b2:kuma-backups",
        ] {
            with_password(repo).unwrap_or_else(|e| panic!("{repo} should validate: {e}"));
        }
    }

    /// Reading from a live subvolume means restic sees files change
    /// underneath it, so a backup has to name which snapshot it copied.
    /// Refused at `kuma check`, where a person is looking, rather than
    /// at 3am inside a unit nobody reads.
    #[test]
    fn a_backup_without_snapshots_is_refused() {
        let no_snapshots: Config =
            toml::from_str("schema_version = 1\n[backup]\nenable = true\nrepo = \"b2:kuma\"\n")
                .unwrap();
        let err = no_snapshots.validate().unwrap_err().to_string();
        assert!(err.contains("snapshots.enable"), "{err}");

        let nowhere: Config = toml::from_str(
            "schema_version = 1\n[snapshots]\nenable = true\n[backup]\nenable = true\n",
        )
        .unwrap();
        assert!(nowhere.validate().is_err(), "enable with no repo names nowhere to put it");

        // And the whole section disabled is nobody's problem: a machine
        // that never backs up must not fail a build over it.
        let disabled: Config =
            toml::from_str("schema_version = 1\n[backup]\nrepo = \"\"\n").unwrap();
        disabled.validate().unwrap();
    }

    /// Same shape as the snapshots rule beside it, and the same reason:
    /// a policy that prunes everything is busywork wearing a backup's
    /// clothes. Three tiers rather than two, because restic's forget
    /// takes daily/weekly/monthly.
    #[test]
    fn a_backup_retention_that_keeps_nothing_is_rejected() {
        let head = "schema_version = 1\n[snapshots]\nenable = true\n\
                    [backup]\nenable = true\nrepo = \"b2:kuma\"\n";
        let keeps_nothing: Config =
            toml::from_str(&format!("{head}keep_daily = 0\nkeep_weekly = 0\nkeep_monthly = 0\n"))
                .unwrap();
        assert!(keeps_nothing.validate().is_err());

        let one_tier: Config =
            toml::from_str(&format!("{head}keep_daily = 0\nkeep_weekly = 0\nkeep_monthly = 1\n"))
                .unwrap();
        one_tier.validate().unwrap();
    }

    /// An exclude is handed to restic, which resolves a relative path
    /// against whatever directory the unit happens to be in. That is not
    /// a thing anyone means, and it fails by quietly excluding nothing.
    #[test]
    fn a_relative_exclude_is_refused() {
        let head = "schema_version = 1\n[snapshots]\nenable = true\n\
                    [backup]\nenable = true\nrepo = \"b2:kuma\"\n";
        let relative: Config = toml::from_str(&format!("{head}exclude = [\"Videos\"]\n")).unwrap();
        assert!(relative.validate().is_err());

        let rooted: Config =
            toml::from_str(&format!("{head}exclude = [\"~/Videos\", \"/var/home/x/.cache\"]\n"))
                .unwrap();
        rooted.validate().unwrap();
    }

    /// A retention that keeps nothing would delete each snapshot on the
    /// run that took it: an expensive way to look protected.
    #[test]
    fn a_retention_that_keeps_nothing_is_rejected() {
        let keeps_nothing: Config = toml::from_str(
            "schema_version = 1\n[snapshots]\nenable = true\nkeep_recent = 0\nkeep_daily = 0\n",
        )
        .unwrap();
        assert!(keeps_nothing.validate().is_err());

        // one tier is enough; and the same policy disabled is nobody's
        // problem, so it must not fail a build that never snapshots
        let one_tier: Config = toml::from_str(
            "schema_version = 1\n[snapshots]\nenable = true\nkeep_recent = 0\nkeep_daily = 1\n",
        )
        .unwrap();
        one_tier.validate().unwrap();
        let disabled: Config =
            toml::from_str("schema_version = 1\n[snapshots]\nkeep_recent = 0\nkeep_daily = 0\n")
                .unwrap();
        disabled.validate().unwrap();
    }

    /// The target is baked into a root script that deletes subvolumes, so
    /// path traversal and relative paths are refused at `kuma check`.
    #[test]
    fn a_snapshot_target_must_be_an_absolute_path() {
        for bad in ["/var/home/../etc", "var/home", "/var/home; rm -rf /"] {
            let config: Config = toml::from_str(&format!(
                "schema_version = 1\n[snapshots]\nenable = true\ntarget = \"{bad}\"\n"
            ))
            .unwrap();
            assert!(config.validate().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn minimal_config_parses_with_defaults() {
        let config: Config = toml::from_str("schema_version = 1").unwrap();
        config.validate().unwrap();
        // The default base is kuma's own composed one, not fedora-bootc.
        assert_eq!(config.system.base, None);
        assert!(config.base_ref().starts_with("localhost/kuma-base:m"));
        assert!(config.packages.rpm.is_empty());
    }

    #[test]
    fn firmware_trim_is_validated() {
        let unknown: Config =
            toml::from_str("schema_version = 1\n[system]\nfirmware = [\"warp-core-firmware\"]\n")
                .unwrap();
        assert!(unknown.validate().is_err());
        let with_image_base: Config = toml::from_str(
            "schema_version = 1\n[system]\nbase = \"quay.io/x/y:1\"\nfirmware = [\"amd-gpu-firmware\"]\n",
        )
        .unwrap();
        assert!(with_image_base.validate().is_err());
        let good: Config = toml::from_str(
            "schema_version = 1\n[system]\nfirmware = [\"amd-gpu-firmware\", \"mt7xxx-firmware\"]\n",
        )
        .unwrap();
        good.validate().unwrap();
    }

    #[test]
    fn wrong_schema_version_rejected() {
        let config: Config = toml::from_str("schema_version = 2").unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn leading_dash_option_injection_rejected() {
        // "--nogpgcheck" would ride into `dnf -y install` as a flag; the
        // flatpak list feeds root-run `flatpak install` on every boot
        for toml in [
            "schema_version = 1\n[packages]\nrpm = [\"--nogpgcheck\"]\n",
            "schema_version = 1\n[packages]\nflatpak = [\"--reinstall\"]\n",
            "schema_version = 1\n[services]\nenable = [\"--global\"]\n",
        ] {
            let config: Config = toml::from_str(toml).unwrap();
            assert!(config.validate().is_err(), "should reject: {toml}");
        }
    }

    #[test]
    fn shell_metacharacters_rejected() {
        let config: Config =
            toml::from_str("schema_version = 1\n[packages]\nrpm = [\"fish; rm -rf /\"]\n").unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn brew_formula_names_validated() {
        let config: Config = toml::from_str(
            "schema_version = 1\n[packages]\nbrew = [\"node@22\", \"oven-sh/bun/bun\"]\n",
        )
        .unwrap();
        config.validate().unwrap();

        let config: Config =
            toml::from_str("schema_version = 1\n[packages]\nbrew = [\"rg $(id)\"]\n").unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn unknown_fields_rejected() {
        let result: Result<Config, _> =
            toml::from_str("schema_version = 1\n[packages]\ndnf = [\"fish\"]\n");
        assert!(result.is_err());
    }

    #[test]
    fn user_defaults_and_validation() {
        let config: Config =
            toml::from_str("schema_version = 1\n[user]\nname = \"mira\"\n").unwrap();
        config.validate().unwrap();
        assert_eq!(config.user.unwrap().groups, vec!["wheel"]);

        // hash outside the crypt(5) alphabet (it gets single-quoted into a
        // sourced shell file) is rejected
        let config: Config = toml::from_str(
            "schema_version = 1\n[user]\nname = \"m\"\npassword_hash = \"$6$a b\"\n",
        )
        .unwrap();
        assert!(config.validate().is_err());

        let config: Config = toml::from_str(
            "schema_version = 1\n[user]\nname = \"m\"\nssh_keys = [\"not-a-key\"]\n",
        )
        .unwrap();
        assert!(config.validate().is_err());
    }
}
