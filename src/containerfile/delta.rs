//! The delta compiler: a declaration, compiled onto a release image.
//!
//! `kuma upgrade` on a machine that runs its own build pulls the
//! published release, compares this machine's declaration with the one
//! the release was built from, and adds the differences on top. It has
//! to be the release's: the image is built from the release, so anything
//! left out is missing from it. Comparing with this machine's last build
//! dropped every setting that had not changed since (#142).
//!
//! The release keeps its own binaries, units, and scripts, which are
//! newer than this kuma's. So there is no full build on top of a release:
//! that would put this kuma's older files back over them. A feature the
//! declaration has and the release does not comes from the same code a
//! full build uses, and what only the release has is taken out. What
//! cannot be done safely stops the upgrade before anything changes.
//!
//! Tolerance runs one way. Unknown keys at the top level and unknown
//! top-level sections are ignored — this read happens exactly once per
//! release, at the worst moment, and a newer schema must not brick the
//! upgrade. But a section this kuma KNOWS that fails to deserialize (a
//! meaning moved inside a table it diffs on) refuses: half-reading a
//! section whose meaning moved is exactly the silent choice loss the
//! whole-declaration diff exists to prevent. A release whose
//! `schema_version` outruns the compiler's refuses for the same reason.

use super::blocks::{
    self, autologin_account, dnf_install, dnf_layer, nostrd_exec_line, snapshot_script,
    snapshot_timer, SNAPSHOT_SERVICE, SSHD_KUMA_KEYS, SWEEP, VAR_TMPFILES,
};
use super::emit::{self, Content, Emitter};
use crate::config::{self, Config, Desktop};
use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// One release resolution: the moving tag the machine tracks, the
/// digest it held when this delta compiled, and the release image's
/// version label — which the delta re-prints, because a FROM line does
/// not carry labels across and bootupd needs the version on every
/// installed image.
pub(crate) struct Release {
    pub reference: String,
    pub digest: String,
    pub version: String,
}

/// The nostr unit files the base image actually carries, probed at
/// delta time. A 44.9.0-shaped base shipped the layer only when its
/// example enabled it; from 44.10.0 every image carries it inert and
/// the preset decides. The probe is what lets the compiler tell
/// "disabled" from "absent" without version arithmetic. The account
/// probes are the same honesty one release later: the converger's
/// users.d loop and the sshd key conf are 44.13.0-era content, and a
/// base older than the account machinery would ignore a dropin
/// silently.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BaseUnits {
    pub nostrd: bool,
    pub relay: bool,
    pub serve: bool,
    /// The base's kuma-user-sync reads /usr/lib/kuma/users.d — a base
    /// without this never converges a dropin the delta copies in.
    pub user_sync_accounts: bool,
    /// The base's sshd serves /etc/kuma/keys/%u; when it does not, a
    /// delta carrying declared keys brings the conf with them.
    pub sshd_kuma_keys: bool,
}

/// The release image's baked declaration, tolerantly read: each known
/// section deserialized into the REAL config types (so the diff
/// compares like with like, defaults included). Unknown top-level
/// sections are invisible to this struct; a known section that fails
/// to deserialize (a meaning moved inside it) is the caller's loud
/// refusal.
struct Baked {
    schema_version: u32,
    desktop: Desktop,
    firmware: Option<Vec<String>>,
    shell: Option<String>,
    locale: Option<String>,
    timezone: Option<String>,
    hostname: Option<String>,
    ca_certificates: BTreeMap<String, String>,
    keymap: Option<String>,
    input_methods: Vec<String>,
    brew_flag: bool,
    packages: config::Packages,
    services: config::Services,
    nostr: config::Nostr,
    snapshots: config::Snapshots,
    // The tolerant read's parse is the point — a [user] section whose
    // meaning moved inside fails to deserialize, and that refusal is
    // the delta compiler's duty. The diff reads it against the
    // declared one: an account the release already names rides, a
    // moved one refuses.
    user: Option<config::User>,
    // The additional accounts the release bakes, same tolerance: a
    // section whose meaning moved refuses, an absent one reads as
    // "none". This is what lets the compiler tell an account the
    // machine ADDED (the release does not name it — the delta's to
    // carry) from one the release bakes itself.
    other_users: BTreeMap<String, config::AdditionalUser>,
    backup: config::Backup,
    // Never read as data — the overrides tree is written
    // unconditionally now — but its tolerant read is the schema check:
    // a [overrides] section this kuma knows and cannot deserialize
    // refuses here, before any build runs.
    #[allow(dead_code)]
    overrides: BTreeMap<String, config::AppOverride>,
}

impl Baked {
    fn extract(root: &toml::Value) -> Result<Baked> {
        fn section<T: DeserializeOwned>(
            root: &toml::Value,
            key: &str,
            default: impl FnOnce() -> T,
        ) -> Result<T> {
            match root.get(key) {
                None => Ok(default()),
                Some(value) => config::read_value(value.clone()).with_context(|| {
                    format!(
                        "this kuma can't read [{key}] in the release's kuma.toml, so nothing \
                         has changed. Download the newest kuma from \
                         https://github.com/Letdown2491/kumaOS/releases/latest, then use that \
                         copy to run `upgrade --yes`"
                    )
                }),
            }
        }

        let system = section::<config::System>(root, "system", Default::default)?;
        Ok(Baked {
            schema_version: section(root, "schema_version", || 1)?,
            desktop: system.desktop,
            firmware: system.firmware.clone(),
            shell: system.shell.clone(),
            // What the release really carries: from 45.16.0 a desktop
            // release without a `locale` has the default one built in.
            locale: system.locale.clone().or_else(|| {
                (system.desktop == Desktop::Niri).then(|| blocks::DEFAULT_LOCALE.to_string())
            }),
            timezone: system.timezone.clone(),
            hostname: system.hostname.clone(),
            ca_certificates: system.ca_certificates.clone(),
            keymap: system.keymap.clone(),
            input_methods: system.input_methods.clone(),
            brew_flag: system.brew,
            packages: section(root, "packages", Default::default)?,
            services: section(root, "services", Default::default)?,
            nostr: section(root, "nostr", Default::default)?,
            snapshots: section(root, "snapshots", Default::default)?,
            user: section(root, "user", || None)?,
            other_users: section(root, "other_users", Default::default)?,
            backup: section(root, "backup", Default::default)?,
            overrides: section(root, "overrides", Default::default)?,
        })
    }
}

/// The shared front half of every delta compile: tolerantly read the
/// baseline, refuse a schema that outruns the compiler, and collect
/// the divergences the delta compiler cannot carry.
fn read_and_diff(
    declared: &Config,
    base_text: &str,
    units: BaseUnits,
) -> Result<(Baked, Vec<String>)> {
    let root: toml::Value =
        config::parse_toml(base_text).context("the baseline declaration is unreadable")?;
    let baked = Baked::extract(&root)?;
    if baked.schema_version > declared.schema_version {
        bail!(
            "this release uses a newer kuma.toml format ({}) than this kuma writes ({}), so \
             nothing has changed. Download the newest kuma from \
             https://github.com/Letdown2491/kumaOS/releases/latest, then use that copy to \
             run `upgrade --yes`.",
            baked.schema_version,
            declared.schema_version
        );
    }
    let refusals = refusals_for(declared, &baked, units);
    Ok((baked, refusals))
}

/// Everything the compiler refuses, collected before it emits.
fn refusals_for(declared: &Config, baked: &Baked, units: BaseUnits) -> Vec<String> {
    let mut refusals: Vec<String> = Vec::new();
    if declared.system.desktop != baked.desktop {
        refusals.push(format!(
            "  - your kuma.toml asks for the {:?} desktop, and this release has {:?}",
            declared.system.desktop, baked.desktop
        ));
    }
    if !declared.other_users.is_empty() && !units.user_sync_accounts {
        refusals.push(
            "  - [other_users]: this release is too old to set up more than one account"
                .to_string(),
        );
    }
    refusals
}

/// Names the block the next lines belong to, so its units are accounted
/// for the way a full build accounts for them.
fn enter(e: &mut Emitter<'_>, name: &str) {
    let block = blocks::BLOCKS.iter().find(|b| b.name == name).expect("a registered block");
    e.enter_block(block);
}

/// Turns off units the release set up and deletes their files. Only
/// units that are there: `systemctl disable` fails on any other, and an
/// older release may not have them all.
fn take_out(e: &mut Emitter<'_>, units: &[&str], files: &[&str]) {
    e.raw(&format!(
        "\nRUN set -e; for unit in {}; do \\\n        \
         if [ -e /usr/lib/systemd/system/$unit ]; then systemctl disable $unit; fi; \\\n    \
         done; \\\n    rm -f {}\n",
        units.join(" "),
        files.join(" ")
    ));
}

/// Keeps the default apps to the flatpaks this machine has. It edits the
/// release's list, which may be newer than this kuma's: every line for an
/// app only the release installs goes, and an app only this machine
/// installs gets the types the release gave nothing else.
fn default_apps(e: &mut Emitter<'_>, declared: &[String], baked: &[String]) {
    const LIST: &str = "/etc/xdg/mimeapps.list";
    let mut steps: Vec<String> = baked
        .iter()
        .filter(|app| !declared.contains(app))
        .map(|app| format!("sed -i '/={}\\.desktop;*$/d' {LIST}", app.replace('.', "\\.")))
        .collect();
    for (line, apps) in blocks::default_apps() {
        let (mime, _) = line.split_once('=').expect("default_apps yields type=app");
        let named = |list: &[String]| apps.iter().any(|app| list.iter().any(|l| l == app));
        if named(declared) && !named(baked) {
            steps.push(format!(
                "{{ grep -q '^{mime}=' {LIST} || sed -i '/^\\[Default Applications\\]$/a {line}' {LIST}; }}"
            ));
        }
        // A line naming several apps (the browsers) outlives the deletes
        // above, which only match a line that ends with the app. It goes
        // when the machine declares none of them.
        if apps.len() > 1 && !named(declared) && named(baked) {
            steps.push(format!("sed -i '\\#^{mime}=#d' {LIST}"));
        }
    }
    if !steps.is_empty() {
        e.raw(&format!("\nRUN {}\n", steps.join(" \\\n    && ")));
    }
}

/// Every package kuma installs for this declaration on its own account.
/// A release that also declares one is no reason to remove it.
fn kuma_needs(config_text: &str) -> Result<HashSet<String>> {
    let mut config: Config = config::parse_toml(config_text)?;
    config.packages.rpm.clear();
    let recipe = super::generate(&config);
    let installed = recipe
        .lines()
        .filter_map(|line| line.split_once("dnf -y install "))
        .map(|(_, packages)| packages.split("&&").next().unwrap_or_default());
    let manifest = crate::compose::manifest(&config);
    let base = manifest
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
        .map(|packages| packages.split('#').next().unwrap_or_default());
    Ok(installed
        .chain(base)
        .flat_map(str::split_whitespace)
        .filter(|word| !word.starts_with('-') && *word != "\\")
        .map(str::to_string)
        .collect())
}

/// The tailnet unit a full build ships for these settings.
fn serve_unit(services: &config::Services, nostr: &config::Nostr) -> Option<&'static str> {
    if !services.enable.iter().any(|s| s == "tailscaled.service") {
        return None;
    }
    Some(if nostr.serve { "kuma-nostr-serve" } else { "kuma-nostr-serve-off" })
}

/// Removes packages. dnf also removes whatever needs them, and one such
/// chain ends at bootc, without which the image cannot be used.
fn remove_packages(e: &mut Emitter<'_>, packages: &[String]) {
    if !packages.is_empty() {
        e.raw(&dnf_layer(&format!("dnf -y remove {} \\\n    && rpm -q bootc", packages.join(" "))));
    }
}

/// Compile the declaration's divergences from the baseline
/// declaration into a delta plan: Containerfile text plus every file
/// it stages. The caller writes the context — the declaration itself
/// rides as `kuma.toml` (the plan names it through the supplied-file
/// door), and no binary is ever staged: the base image's are newer
/// than anything this kuma could put beside them.
pub(crate) fn compile(
    config_text: &str,
    base_text: &str,
    release: &Release,
    units: BaseUnits,
) -> Result<emit::Plan> {
    // The declared opinion is read from the TEXT, not the parsed
    // struct: the struct's fields default absent and empty alike, and
    // the converged-list authority turns on exactly that difference
    // (a declaration that names an axis governs it; one that omits it
    // leaves the base's list governing). The parse below is the same
    // one the caller already ran; it repeats here so the compiler's
    // one entry point owns its own preconditions.
    let declared: Config = config::parse_toml(config_text)
        .map_err(|e| anyhow::anyhow!("the declaration does not parse: {e}"))?;
    declared.validate().map_err(|e| anyhow::anyhow!("the declaration does not validate: {e}"))?;
    let (baked, refusals) = read_and_diff(&declared, base_text, units)?;
    if !refusals.is_empty() {
        bail!(
            "kuma can't put your setup on this release, so nothing has changed:\n{}\n\n\
             Use `kuma build` and `kuma switch --yes` instead.",
            refusals.join("\n")
        );
    }

    // ---- the plan ----
    let mut e = Emitter::new(&declared);
    e.raw(&format!(
        "\n\
         # A delta build: the declaration compiled onto the release by kuma {}.\n\
         # The release image ({}) carries its own binaries, units, and identity;\n\
         # this layer carries only what the declaration moves. `kuma update` is\n\
         # the full-build road.\n",
        crate::KUMA_VERSION,
        release.reference,
    ));
    // FROM by digest: the release is what the machine shares with the
    // fleet, and the digest is what `upgrade --check` compared. The
    // reference's tag is dropped (`name@digest` is the shape every tool
    // agrees on); the pull already happened against it.
    e.raw(&format!("FROM {}\n", crate::lock::pinned_ref(&release.reference, &release.digest)));

    // Labels. The version label is the RELEASE's (the machine reports
    // the release it runs on, never the compiler's number — branding
    // stays the base's for the same reason), the builder label stays
    // the true generator, and io.kuma.delta records that a delta
    // compiled the image, which is what keeps the stale-build probe
    // honest: under a delta the builder label is always older than the
    // running kuma, and that is not staleness.
    e.raw("\n");
    e.raw("LABEL io.kuma.image=\"1\"\n");
    e.raw(&format!("LABEL io.kuma.builder=\"{}\"\n", crate::VERSION));
    e.raw(&format!("LABEL io.kuma.delta=\"{}\"\n", crate::KUMA_VERSION));
    e.raw(&format!("LABEL org.opencontainers.image.version=\"{}\"\n", release.version));

    // The declaration rides again: every later read of the baked config
    // (doctor, the next upgrade's routing, install) must speak for THIS
    // machine, not the release example's.
    let declaration = e.supplied("kuma.toml");
    e.copy(&declaration, "/usr/lib/kuma/kuma.toml");

    // ---- what only the release asked for, turned off ----
    // Before any package goes: `systemctl disable` fails on a unit
    // whose package is already gone.
    let off = diff_sets(&baked.services.enable, &declared.services.enable);
    if !off.is_empty() {
        e.raw(&format!("\nRUN systemctl disable {}\n", off.join(" ")));
    }
    if baked.backup.enable && !declared.backup.enable {
        take_out(
            &mut e,
            &["kuma-backup.timer"],
            &[
                "/usr/lib/systemd/system/kuma-backup.service",
                "/usr/lib/systemd/system/kuma-backup.timer",
                "/usr/libexec/kuma-backup",
            ],
        );
    }
    if baked.snapshots.enable && !declared.snapshots.enable {
        take_out(
            &mut e,
            &["kuma-snapshot.timer"],
            &[
                "/usr/lib/systemd/system/kuma-snapshot.service",
                "/usr/lib/systemd/system/kuma-snapshot.timer",
                "/usr/libexec/kuma-snapshot",
            ],
        );
    }
    let declared_brew = declared.system.brew || !declared.packages.brew.is_empty();
    let baked_brew = baked.brew_flag || !baked.packages.brew.is_empty();
    if baked_brew && !declared_brew {
        take_out(
            &mut e,
            &["kuma-brew-setup.service", "kuma-brew-sync.service", "kuma-brew-sync.timer"],
            &[
                "/usr/lib/systemd/system/kuma-brew-setup.service",
                "/usr/lib/systemd/system/kuma-brew-sync.service",
                "/usr/lib/systemd/system/kuma-brew-sync.timer",
                "/usr/lib/systemd/system/kuma-brew-sync-daily.service",
                "/usr/libexec/kuma-brew-setup",
                "/usr/libexec/kuma-brew-sync",
                "/usr/lib/tmpfiles.d/kuma-brew.conf",
                "/etc/profile.d/kuma-brew.sh",
                "/etc/fish/conf.d/kuma-brew.fish",
                "/usr/lib/kuma/brews",
            ],
        );
    }
    let serve = serve_unit(&declared.services, &declared.nostr);
    let baked_serve = serve_unit(&baked.services, &baked.nostr);
    if let Some(unit) = baked_serve.filter(|_| baked_serve != serve) {
        take_out(
            &mut e,
            &[&format!("{unit}.service")],
            &[&format!("/usr/lib/systemd/system/{unit}.service"), &format!("/usr/libexec/{unit}")],
        );
    }

    // ---- packages and firmware ----
    // Removals first: the install's dependency resolution should see
    // the world the declaration describes, not the one plus what is
    // leaving.
    let needed = kuma_needs(config_text)?;
    let mut remove = diff_sets(&baked.packages.rpm, &declared.packages.rpm);
    remove.retain(|package| !needed.contains(package));
    remove_packages(&mut e, &remove);
    // None means the broad set on both sides, so an untrimmed
    // declaration delta-building from a trimmed release installs the
    // trim back — the declaration wins, and "leave it alone" means the
    // broad set, not "whatever the release example chose".
    let broad = || crate::compose::FIRMWARE_PACKAGES.iter().map(|s| s.to_string()).collect();
    let declared_fw: Vec<String> = declared.system.firmware.clone().unwrap_or_else(broad);
    let baked_fw: Vec<String> = baked.firmware.clone().unwrap_or_else(broad);
    let mut fw_remove = diff_sets(&baked_fw, &declared_fw);
    fw_remove.retain(|package| !declared.packages.rpm.contains(package));
    let fw_add = diff_sets(&declared_fw, &baked_fw);
    remove_packages(&mut e, &fw_remove);
    if !fw_add.is_empty() {
        e.raw(&dnf_install(&fw_add.join(" ")));
    }
    // A removal can take a declared package with it, so after one every
    // declared package is named. dnf skips what is already there.
    let add = if remove.is_empty() && fw_remove.is_empty() {
        diff_sets(&declared.packages.rpm, &baked.packages.rpm)
    } else {
        diff_sets(&declared.packages.rpm, &[])
    };
    if !add.is_empty() {
        e.raw(&dnf_install(&add.join(" ")));
    }
    if declared_brew && !baked_brew {
        enter(&mut e, "brew");
        blocks::brew(&mut e);
    }

    // ---- shell and locale ----
    if declared.system.shell != baked.shell {
        if let Some(shell) = &declared.system.shell {
            // The same assert the full build bakes: the shell package
            // rides the rpm delta above, and a declaration naming a
            // shell no package provides fails here, at build.
            e.raw(&format!("RUN test -x /usr/bin/{shell}\n"));
        }
    }
    // Compared as the language each one gets, so leaving `locale` out
    // and naming the desktop's default build the same thing.
    let declared_locale = blocks::effective_locale(declared);
    if declared_locale != baked.locale {
        match &declared_locale {
            Some(_) => {
                enter(&mut e, "locale");
                blocks::locale(&mut e);
            }
            // The release has a language and the declaration none (no
            // desktop): take the files back and C.UTF-8 stands again.
            None => e.raw(&format!(
                "RUN rm -f /etc/locale.conf {}\n",
                blocks::LOCALE_WANTED
            )),
        }
    }

    if declared.system.hostname != baked.hostname {
        blocks::hostname(&mut e);
    }
    if declared.system.timezone != baked.timezone {
        match &declared.system.timezone {
            Some(_) => blocks::timezone(&mut e),
            None => e.raw("RUN rm -f /etc/localtime\n"),
        }
    }
    if declared.system.ca_certificates != baked.ca_certificates {
        let gone: Vec<String> = baked
            .ca_certificates
            .keys()
            .filter(|name| !declared.system.ca_certificates.contains_key(*name))
            .map(|name| format!("/etc/pki/ca-trust/source/anchors/{name}.crt"))
            .collect();
        if !gone.is_empty() {
            e.raw(&format!("RUN rm -f {} && update-ca-trust\n", gone.join(" ")));
        }
        blocks::ca_anchors(&mut e);
    }
    // A store the release doesn't have is written like a full build
    // writes it. One the file drops loses its file, but Flatpak keeps a
    // store it already set up, as it does after a full build.
    if declared.packages.flatpak_remotes != baked.packages.flatpak_remotes {
        let gone: Vec<String> = baked
            .packages
            .flatpak_remotes
            .keys()
            .filter(|name| !declared.packages.flatpak_remotes.contains_key(*name))
            .map(|name| blocks::remote_file(name))
            .collect();
        if !gone.is_empty() {
            e.raw(&format!("RUN rm -f {}\n", gone.join(" ")));
        }
        blocks::flatpak_stores(&mut e);
    }
    if declared.system.keymap != baked.keymap {
        match &declared.system.keymap {
            Some(keymap) => {
                if declared.system.desktop == Desktop::Niri {
                    let stanza = e.stage("keymap.kdl", crate::keymap::stanza(keymap));
                    e.copy(&stanza, crate::keymap::KEYMAP_KDL);
                }
                blocks::keymap(&mut e);
            }
            None => e.raw(&format!("RUN rm -f /etc/vconsole.conf {}\n", crate::keymap::KEYMAP_KDL)),
        }
    }

    // ---- input methods ----
    // dnf skips what the release already has. The order in the list
    // changes nothing on the machine: the profile follows INPUT_METHODS's
    // order, and waiting.rs compares them as sets. The keymap isn't
    // asked: Fcitx reads the machine's layout each time it starts.
    let declared_im = &declared.system.input_methods;
    let as_set = |names: &[String]| names.iter().cloned().collect::<BTreeSet<String>>();
    if as_set(declared_im) != as_set(&baked.input_methods) {
        let packages = |names: &[String]| -> Vec<String> {
            if names.is_empty() {
                return Vec::new();
            }
            blocks::fcitx_packages(names).iter().map(|p| p.to_string()).collect()
        };
        let mut gone = diff_sets(&packages(&baked.input_methods), &packages(declared_im));
        gone.retain(|package| !declared.packages.rpm.contains(package));
        if declared_im.is_empty() {
            e.raw(&format!(
                "\nRUN systemctl --global disable kuma-fcitx5.service \\\n    && rm -f {} {} {} {}\n",
                blocks::FCITX_UNIT,
                blocks::FCITX_PROFILE,
                blocks::FCITX_PROFILE_SCRIPT_PATH,
                blocks::FCITX_ENVIRONMENT
            ));
        }
        remove_packages(&mut e, &gone);
        if !declared_im.is_empty() {
            enter(&mut e, "input-methods");
            blocks::input_methods(&mut e);
        }
    }

    // ---- the declared account, and who logs straight in ----
    let mut emitted_sshd_keys = false;
    if declared.user != baked.user {
        if let Some(old) = &baked.user {
            e.raw(&format!("RUN rm -f /usr/lib/kuma/user /etc/kuma/keys/{}\n", old.name));
        }
        if let Some(user) = &declared.user {
            e.raw("\n");
            blocks::primary_account(&mut e, user);
            if !user.ssh_keys.is_empty() && !units.sshd_kuma_keys {
                let conf = e.stage("kuma-sshd-keys.conf", SSHD_KUMA_KEYS);
                e.copy(&conf, "/etc/ssh/sshd_config.d/40-kuma-keys.conf");
                emitted_sshd_keys = true;
            }
        }
    }
    let baked_autologin = baked.user.as_ref().filter(|u| u.autologin).map(|u| u.name.as_str());
    let baked_autologin = baked_autologin.or_else(|| {
        baked.other_users.iter().find(|(_, a)| a.autologin).map(|(name, _)| name.as_str())
    });
    let autologin = autologin_account(&declared);
    let greeter = match declared.system.desktop {
        Desktop::Niri => Some((blocks::GREETD_CONF, blocks::NIRI_SESSION)),
        Desktop::None => None,
    };
    if let Some((conf, session)) = greeter.filter(|_| autologin != baked_autologin) {
        // Only the login lines change, so the rest stays the release's.
        // They are the file's last section, and two would stop greetd.
        e.raw(&format!("RUN sed -i '/^\\[initial_session\\]/,$d' {conf}\n"));
        if let Some(name) = autologin {
            e.raw(&format!(
                "RUN printf '%s\\n' '' '[initial_session]' 'command = \"{session}\"' \
                 'user = \"{name}\"' >> {conf}\n"
            ));
        }
    }

    // ---- accounts the declaration adds or moves ----
    // The additional accounts are runtime convergence since 44.14: the
    // dropin is the live config kuma-user-sync reads on every boot, so
    // a re-emitted one moves shell and groups on the next boot, and a
    // first emission converges the account itself. The emission is the
    // user block's own shape (the same declaration lines, the same
    // 600 mode, the same build-time shell guard after the rpm layers
    // above), keyed to what MOVED: an account the release bakes
    // unchanged costs the delta nothing. A password hash applies only
    // at creation, which is a new account's whole story; keys ride
    // /etc, where a set that shrank is taken back by hand — absence in
    // the new image overrides nothing (the same fact the nostr
    // preset's converger exists for).
    for name in baked.other_users.keys().filter(|n| !declared.other_users.contains_key(*n)) {
        e.raw(&format!("RUN rm -f /usr/lib/kuma/users.d/{name}"));
        // The primary account can take over a name, and its keys.
        if declared.user.as_ref().map(|u| &u.name) != Some(name) {
            e.raw(&format!(" /etc/kuma/keys/{name}"));
        }
        e.raw("\n");
    }
    for (name, extra) in &declared.other_users {
        if baked.other_users.get(name) == Some(extra) {
            continue;
        }
        // The KUMA_* shape has one owner (the boot-time heal shares it,
        // so a bridged account and an emitted one source the same
        // bytes): this is the dropin half of that shape.
        let decl = crate::accounts::account_keys(name, extra);
        e.raw("\n");
        let dropin = e.stage(&format!("kuma-user.{name}"), decl);
        e.copy_private(&dropin, &format!("/usr/lib/kuma/users.d/{name}"));
        if let Some(shell) = &extra.shell {
            e.raw(&format!("RUN test -x /usr/bin/{shell}\n"));
        }
        if let Some(baked_extra) = baked.other_users.get(name) {
            if extra.ssh_keys != baked_extra.ssh_keys {
                e.raw(&format!("RUN rm -f /etc/kuma/keys/{name}\n"));
            }
        }
        if !extra.ssh_keys.is_empty() {
            let mut joined = extra.ssh_keys.join("\n");
            joined.push('\n');
            let keys = e.stage(&format!("kuma-user-keys.{name}"), joined);
            e.copy(&keys, &format!("/etc/kuma/keys/{name}"));
            if !units.sshd_kuma_keys && !emitted_sshd_keys {
                let conf = e.stage("kuma-sshd-keys.conf", SSHD_KUMA_KEYS);
                e.copy(&conf, "/etc/ssh/sshd_config.d/40-kuma-keys.conf");
                emitted_sshd_keys = true;
            }
        }
    }

    // ---- snapshots: the recipe's own templates, re-rendered ----
    // Snapshot artifacts are declaration-rendered (script, timer, and a
    // constant unit), so a divergence re-emits the whole block from
    // this kuma's templates — the same bytes a full build by this kuma
    // would bake. The converger scripts the base already carries stay
    // untouched; only the declaration-shaped files move.
    if declared.snapshots.enable && declared.snapshots != baked.snapshots {
        enter(&mut e, "snapshots");
        e.raw("\n");
        let snapshot = e.stage("kuma-snapshot", snapshot_script(&declared));
        let service = e.stage("kuma-snapshot.service", SNAPSHOT_SERVICE);
        let timer = e.stage("kuma-snapshot.timer", snapshot_timer(&declared.snapshots.interval));
        e.raw(&dnf_install("btrfs-progs"));
        e.copy_exec(&snapshot, "/usr/libexec/kuma-snapshot");
        e.copy(&service, "/usr/lib/systemd/system/kuma-snapshot.service");
        e.copy(&timer, "/usr/lib/systemd/system/kuma-snapshot.timer");
        e.enable(&["kuma-snapshot.timer"]);
    }
    // The backup script names the snapshot target, so it moves with it.
    if declared.backup.enable
        && (declared.backup != baked.backup || declared.snapshots != baked.snapshots)
    {
        enter(&mut e, "backup");
        e.raw(&dnf_install("restic"));
        blocks::backup(&mut e);
    }

    // ---- nostr: one preset file, one drop-in ----
    // Enablement rides /usr/lib/systemd/user-preset/50-kuma-nostr.preset
    // (units and binaries ship in every base from 44.10.0 on), so the
    // on/off flip is a one-file delta: rewrite the preset, apply it.
    // A custom relay set is a drop-in overriding the unit's ExecStart —
    // the sandbox around it is the base's, and evolves with the base.
    if declared.nostr != baked.nostr {
        if declared.nostr.enable && !units.nostrd {
            bail!(
                "your kuma.toml turns on [nostr], but this release ({}) ships no nostr \
                 layer. Use `kuma build` and `kuma switch --yes` instead.",
                release.reference
            );
        }
        if declared.nostr.enable && declared.nostr.relay.enable && !units.relay {
            bail!(
                "your kuma.toml turns on the local Nostr relay, but this release doesn't \
                 have it. Use `kuma build` and `kuma switch --yes` instead."
            );
        }
        let armed_nostrd = declared.nostr.enable;
        let armed_relay = declared.nostr.enable && declared.nostr.relay.enable;
        let baked_nostrd = baked.nostr.enable;
        let baked_relay = baked.nostr.enable && baked.nostr.relay.enable;
        if (armed_nostrd, armed_relay) != (baked_nostrd, baked_relay) {
            // Explicit both ways for every unit the base carries: a
            // preset with no opinion leaves a unit's existing
            // enablement standing, and the relay must not survive its
            // own disarm by silence. The same renderer the build's
            // block uses — the two sides of this file cannot drift.
            let lines = super::blocks::nostr_preset_lines(
                armed_nostrd,
                armed_relay,
                units.nostrd,
                units.relay,
            );
            let mut preset_units: Vec<&str> = Vec::new();
            if units.nostrd {
                preset_units.push("kuma-nostrd.service");
            }
            if units.relay {
                preset_units.push("nip46-relay.service");
            }
            let preset = e.stage("50-kuma-nostr.preset", lines.join("\n") + "\n");
            e.raw("\n");
            e.copy(&preset, "/usr/lib/systemd/user-preset/50-kuma-nostr.preset");
            enter(&mut e, "nostr");
            e.preset_global(&preset_units);
        }
        // The relay set, when the daemon is armed at all: an ExecStart
        // drop-in restating the line with the declaration's own relays.
        // The arg grammar is this kuma's; the daemon is the release's —
        // if a release renames a flag, the drop-in says the old word to
        // it and the bunker fails at boot, loudly, on the machine that
        // declared the road. The version guard catches the binary's
        // side of that on the next build.
        if declared.nostr.enable {
            let declared_line = nostrd_exec_line(&declared.nostr);
            let baked_line = nostrd_exec_line(&baked.nostr);
            if declared_line != baked_line {
                let dropin = e.stage(
                    "10-kuma-nostr-relays.conf",
                    format!("[Service]\nExecStart=\nExecStart={declared_line}\n"),
                );
                e.copy(
                    &dropin,
                    "/usr/lib/systemd/user/kuma-nostrd.service.d/10-kuma-nostr-relays.conf",
                );
            }
        }
    }

    if serve.is_some() && serve != baked_serve {
        enter(&mut e, "nostr");
        e.raw("\n");
        blocks::nostr_serve(&mut e);
    }
    // The panel's key and link handler, which a build without [nostr]
    // leaves out.
    if declared.system.desktop == Desktop::Niri && baked.nostr.enable && !declared.nostr.enable {
        e.raw(
            "RUN sed -i '/\"kuma-shell\" \"msg\" \"nostr\"/d' \\\n        \
             /usr/lib/kuma/niri-binds.kdl /etc/niri/config.kdl \\\n    \
             && sed -i '/^x-scheme-handler\\/nostrconnect=/d' /etc/xdg/mimeapps.list\n",
        );
    }

    // ---- services: the set difference, both directions ----
    // User-declared units, not kuma's — the same raw shape the
    // services block uses, because they have no installer-media
    // disposition to be held to.
    let declared_enable: BTreeSet<String> = declared.services.enable.iter().cloned().collect();
    let baked_enable: BTreeSet<String> = baked.services.enable.iter().cloned().collect();
    let declared_disable: BTreeSet<String> = declared.services.disable.iter().cloned().collect();
    let baked_disable: BTreeSet<String> = baked.services.disable.iter().cloned().collect();
    // To enable: newly declared, plus anything the base explicitly
    // disabled that the declaration no longer disables.
    let mut enable: Vec<String> = declared_enable.difference(&baked_enable).cloned().collect();
    enable.extend(baked_disable.difference(&declared_disable).cloned());
    // What the release enabled is already off, above.
    let disable: Vec<String> =
        declared_disable.difference(&baked_disable).filter(|s| !off.contains(s)).cloned().collect();
    enable.sort();
    enable.dedup();
    if !enable.is_empty() || !disable.is_empty() {
        let mut cmds: Vec<String> = Vec::new();
        if !enable.is_empty() {
            cmds.push(format!("systemctl enable {}", enable.join(" ")));
        }
        if !disable.is_empty() {
            cmds.push(format!("systemctl disable {}", disable.join(" ")));
        }
        e.raw(&format!("\nRUN {}\n", cmds.join(" && ")));
    }

    // ---- the initramfs, from the finished image ----
    // It holds firmware, and the keymap of the passphrase prompt.
    let firmware_moved = !fw_remove.is_empty() || !fw_add.is_empty();
    if declared.system.keymap != baked.keymap || firmware_moved {
        e.raw("\n");
        blocks::regenerate_initramfs(&mut e);
    }

    // The same cleanup as a full build, then what the new packages keep
    // in /var. This machine's /var is already there, so without an entry
    // their folders never reach it.
    if e.needs_sweep() {
        e.raw(SWEEP);
        e.raw(VAR_TMPFILES);
    }

    // ---- the converged lists: re-baked, never installed ----
    // Flatpaks, brews, and overrides are runtime state; the image
    // carries the LISTS so convergence targets the declaration. The
    // delta re-bakes them and nothing else — the converger scripts and
    // units are the base's, newer than this compiler's.
    //
    // The re-bake follows the runtime's own authority shape
    // (`governing`): a declaration that NAMES the axis governs it —
    // empty included — and its list is what the delta writes,
    // unconditionally; one that OMITS the axis leaves the base's list
    // governing, and the delta leaves that alone. The delta builds
    // FROM the release digest, so the list file that survives without
    // a copy is the RELEASE's — the old guard compared the declared
    // list against the baseline DECLARATION instead, an artifact it
    // was not rewriting, so every delta whose baseline already agreed
    // with the declaration skipped the bake and the release's list
    // rode forward through the chain unexamined: a machine whose
    // declaration dropped an app the release still bakes kept the
    // release's list in its image, and the drift probe reading that
    // file reported the release's opinion as the machine's drift.
    // Unconditional is also free in the unchanged case: the staged
    // file is byte-identical and podman's cache hands the layer back.
    //
    // The presence question is the TEXT's to answer — the defaulted
    // struct erases it, which is why the opinion is not read off
    // `declared.packages`.
    if let Some(list) = crate::state::axis_opinion(config_text, crate::state::Axis::Flatpak)
        .map_err(|e| {
            anyhow::anyhow!("the declaration's flatpak list cannot be read as an opinion: {e}")
        })?
    {
        if declared.system.desktop == Desktop::Niri {
            let ids = |entries: &[String]| -> Vec<String> {
                entries.iter().map(|f| config::flatpak_app(f).to_string()).collect()
            };
            default_apps(&mut e, &ids(&list), &ids(&baked.packages.flatpak));
        }
        let mut list = list.join("\n");
        if !list.is_empty() {
            list.push('\n');
        }
        let flatpaks = e.stage("flatpaks", list);
        e.raw("\n");
        e.copy(&flatpaks, "/usr/lib/kuma/flatpaks");
    }
    // A named axis re-bakes unconditionally, for the same reason as the
    // flatpaks.
    if declared_brew {
        if let Some(list) = crate::state::axis_opinion(config_text, crate::state::Axis::Brew)
            .map_err(|e| {
                anyhow::anyhow!("the declaration's brew list cannot be read as an opinion: {e}")
            })?
        {
            let mut list = list.join("\n");
            if !list.is_empty() {
                list.push('\n');
            }
            let brews = e.stage("brews", list);
            e.raw("\n");
            e.copy(&brews, "/usr/lib/kuma/brews");
        }
    }
    {
        // Both stores, always — the base's converger treats absence as
        // "nothing to do", and the same always-both rule applies to a
        // delta: an emptied override set has keys to take back. The
        // tree is written unconditionally, flatpak/brew-list style:
        // the tree that survives without a copy is the RELEASE's, and
        // the old guard (declared against the baseline DECLARATION)
        // could not see it — the same skip-forever shape the lists
        // had.
        let mut stores: Vec<(String, Content)> = Vec::new();
        for scope in [config::Scope::System, config::Scope::User] {
            let apps: Vec<(String, Content)> = declared
                .overrides
                .iter()
                .filter(|(_, over)| over.scope == scope)
                .map(|(app, over)| (app.clone(), Content::Text(crate::overrides::render(over))))
                .collect();
            stores.push((scope.as_str().to_string(), Content::Tree(apps)));
        }
        let overrides = e.stage_tree("overrides", stores);
        e.raw("\n");
        e.copy(&overrides, "/usr/lib/kuma/overrides");
    }

    e.reconcile();
    Ok(e.finish())
}

/// Write the delta build's context: the compiled Containerfile, the
/// declaration it carries, and every file the plan stages. No binaries
/// ride — a delta build COPYs nothing from beside the running kuma,
/// because the base image's are newer than anything this kuma could
/// stage; the declaration is the context's one supplied file.
pub(crate) fn write_context(
    base_text: &str,
    release: &Release,
    units: BaseUnits,
    config_text: &str,
    dir: &std::path::Path,
) -> Result<()> {
    let plan = compile(config_text, base_text, release, units)?;
    std::fs::write(dir.join("kuma.toml"), config_text)?;
    std::fs::write(dir.join("Containerfile"), &plan.text)?;
    emit::materialize(&plan.files, dir)
}

/// Set difference, sorted: what is in `declared` and not in `base`.
fn diff_sets(declared: &[String], base: &[String]) -> Vec<String> {
    let base: HashSet<&String> = base.iter().collect();
    let mut out: Vec<String> = declared.iter().filter(|p| !base.contains(*p)).cloned().collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release {
            reference: "ghcr.io/letdown2491/kumaos:niri".to_string(),
            digest: "sha256:aaaabbbbccccddddaaaabbbbccccddddaaaabbbbccccddddaaaabbbbccccdddd"
                .to_string(),
            version: "44.10.0".to_string(),
        }
    }

    /// The release example's shape, as 44.10.0's baked declaration
    /// reads: niri, fish, snapshots on, nostr present-but-inert.
    const BASE: &str = "schema_version = 1\n\
                        [system]\n\
                        desktop = \"niri\"\n\
                        shell = \"fish\"\n\
                        \n\
                        [packages]\n\
                        rpm = [\"fish\", \"git-core\", \"distrobox\", \"tailscale\"]\n\
                        \n\
                        [snapshots]\n\
                        enable = true\n";

    fn units() -> BaseUnits {
        BaseUnits {
            nostrd: true,
            relay: true,
            serve: false,
            user_sync_accounts: true,
            sshd_kuma_keys: false,
        }
    }

    fn compile_ok(declared_toml: &str, base: &str) -> emit::Plan {
        compile(declared_toml, base, &release(), units()).unwrap()
    }

    /// The release already speaks the desktop's default, so leaving
    /// `locale` out, or naming US English, builds nothing, and another
    /// language brings its file and the wanted copy the boot step reads.
    #[test]
    fn a_language_comes_with_the_upgrade() {
        let plan = compile_ok(BASE, BASE);
        assert!(!plan.text.contains("locale.conf"), "{}", plan.text);
        let named = BASE.replace("shell = \"fish\"\n", "shell = \"fish\"\nlocale = \"en_US.UTF-8\"\n");
        assert!(!compile_ok(&named, BASE).text.contains("locale.conf"));
        let german = BASE.replace("shell = \"fish\"\n", "shell = \"fish\"\nlocale = \"de_DE.UTF-8\"\n");
        let plan = compile_ok(&german, BASE);
        assert!(plan.text.contains("RUN echo 'LANG=de_DE.UTF-8' > /etc/locale.conf"));
        assert!(plan.text.contains("COPY locale.conf /usr/share/kuma/locale.conf"));
    }

    #[test]
    fn input_methods_come_and_go_with_the_file() {
        let with = |list: &str| {
            format!("{BASE}\n").replace(
                "shell = \"fish\"\n",
                &format!("shell = \"fish\"\ninput_methods = [{list}]\n"),
            )
        };
        // Asked for on a release without them: Fcitx, the engine, the unit.
        let plan = compile_ok(&with("\"japanese\""), BASE);
        assert!(plan.text.contains("install_weak_deps=False fcitx5 fcitx5-gtk fcitx5-mozc"));
        assert!(plan.text.contains("RUN systemctl --global enable kuma-fcitx5.service"));
        assert!(plan.text.contains(blocks::FCITX_PROFILE));
        // One engine swapped for another: the old engine goes, Fcitx stays.
        let plan = compile_ok(&with("\"korean\""), &with("\"japanese\""));
        assert!(plan.text.contains("dnf -y remove fcitx5-mozc"), "{}", plan.text);
        assert!(plan.text.contains("fcitx5-hangul"));
        // Taken out of the file: everything goes.
        let plan = compile_ok(BASE, &with("\"japanese\""));
        assert!(plan.text.contains("dnf -y remove fcitx5 fcitx5-gtk fcitx5-mozc"), "{}", plan.text);
        assert!(plan.text.contains("systemctl --global disable kuma-fcitx5.service"));
        assert!(!plan.text.contains("COPY fcitx5-profile"));
        // The same list both sides: nothing to do.
        assert!(!compile_ok(&with("\"japanese\""), &with("\"japanese\"")).text.contains("fcitx5"));
        // The same names in another order: nothing to do either.
        assert!(!compile_ok(&with("\"korean\", \"japanese\""), &with("\"japanese\", \"korean\""))
            .text
            .contains("fcitx5"));
    }

    /// A Flatpak store the file names arrives with the upgrade, like a
    /// full build's; one it drops loses its file.
    #[test]
    fn flatpak_stores_come_with_the_upgrade() {
        let with = |stores: &str| format!("{BASE}\n[packages.flatpak_remotes]\n{stores}");
        let one = "mine = \"oci+https://registry.example.com\"\n";
        let plan = compile_ok(&with(one), BASE);
        assert!(plan.text.contains(
            "COPY flatpak-store-mine.flatpakrepo /etc/flatpak/remotes.d/mine.flatpakrepo"
        ));
        let plan = compile_ok(BASE, &with(one));
        assert!(plan.text.contains("RUN rm -f /etc/flatpak/remotes.d/mine.flatpakrepo"));
        assert!(!compile_ok(&with(one), &with(one)).text.contains("flatpakrepo"));
    }

    /// The RUN step that edits the default apps, run on a real file.
    fn defaults_after(declared: &str, base: &str, release_list: &str) -> String {
        let plan = compile_ok(declared, base);
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("mimeapps.list");
        std::fs::write(&list, release_list).unwrap();
        let Some(at) =
            plan.text.find("\nRUN sed -i '/=").or_else(|| plan.text.find("\nRUN { grep -q '^"))
        else {
            return release_list.to_string();
        };
        let step = plan.text[at + 5..].split("\n\n").next().unwrap();
        let script = step.replace("/etc/xdg/mimeapps.list", list.to_str().unwrap());
        // The next instruction, when no blank line separates the two.
        let script = script.split("\nCOPY ").next().unwrap();
        let ran = std::process::Command::new("sh").args(["-ec", script]).output().unwrap();
        assert!(ran.status.success(), "{script}\n{}", String::from_utf8_lossy(&ran.stderr));
        std::fs::read_to_string(&list).unwrap()
    }

    fn with_flatpaks(list: &str) -> String {
        format!(
            "schema_version = 1\n[system]\ndesktop = \"niri\"\n[packages]\nflatpak = [{list}]\n"
        )
    }

    const BOTH: &str = r#""app.zen_browser.zen", "io.github.celluloid_player.Celluloid""#;

    /// The end state is a full build's, whichever apps each side has.
    #[test]
    fn default_apps_follow_this_machines_flatpaks() {
        let zen = r#""app.zen_browser.zen""#;
        for (declared, base) in
            [(zen, BOTH), ("", BOTH), (r#""org.mozilla.firefox""#, BOTH), (BOTH, zen), (BOTH, "")]
        {
            let list = |toml: &str| {
                let config: Config = toml::from_str(toml).unwrap();
                blocks::mimeapps(&config.packages.flatpak, false)
            };
            let (ours, theirs) = (with_flatpaks(declared), with_flatpaks(base));
            let sorted = |text: &str| {
                let mut lines: Vec<String> = text.lines().map(String::from).collect();
                assert_eq!(lines.first().unwrap(), "[Default Applications]");
                lines.sort();
                lines
            };
            let after = defaults_after(&ours, &theirs, &list(&theirs));
            assert_eq!(sorted(&after), sorted(&list(&ours)), "{declared:?} on {base:?}");
        }
    }

    /// A newer release may open a type with another app, or have a
    /// default for an app this kuma has none for.
    #[test]
    fn a_newer_releases_default_apps_are_kept_unless_they_are_not_installed() {
        let after = defaults_after(
            &with_flatpaks(BOTH),
            &with_flatpaks(r#""app.zen_browser.zen", "org.new.App""#),
            "[Default Applications]\naudio/mpeg=kuma-files.desktop\ntext/new=org.new.App.desktop\n",
        );
        assert!(after.contains("audio/mpeg=kuma-files.desktop\n"), "{after}");
        assert!(!after.contains("audio/mpeg=io.github"), "{after}");
        assert!(after.contains("audio/flac=io.github.celluloid_player.Celluloid.desktop"));
        assert!(!after.contains("org.new.App"), "{after}");
    }

    /// No flatpak list keeps the release's apps, so also their defaults.
    #[test]
    fn no_flatpak_list_keeps_the_releases_default_apps() {
        let plan =
            compile_ok("schema_version = 1\n[system]\ndesktop = \"niri\"\n", &with_flatpaks(BOTH));
        assert!(!plan.text.contains("mimeapps.list"), "{}", plan.text);
    }

    #[test]
    fn an_identical_declaration_compiles_from_plus_labels_only() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"git-core\", \"fish\", \"distrobox\", \"tailscale\"]\n\
             [snapshots]\n\
             enable = true\n",
            BASE,
        );
        // Order-insensitive list compare: the rpm lists name the same
        // packages in a different order, so no dnf layer at all.
        assert!(!plan.text.contains("dnf "));
        assert!(plan.text.contains("FROM ghcr.io/letdown2491/kumaos@sha256:aaaabbbb"));
        assert!(plan.text.contains("LABEL org.opencontainers.image.version=\"44.10.0\""));
        assert!(plan.text.contains("LABEL io.kuma.delta="));
        // The declaration always rides.
        assert!(plan.text.contains("COPY kuma.toml /usr/lib/kuma/kuma.toml"));
        // The converged-list re-bakes follow the runtime's authority
        // shape: neither side names the flatpak or brew axis, so the
        // base's lists stand and nothing is staged for them — but the
        // overrides tree is written unconditionally, and an empty
        // declaration's empty tree is the content.
        assert!(!plan.text.contains("COPY flatpaks "));
        assert!(!plan.text.contains("COPY brews "));
        assert!(plan.text.contains("COPY overrides /usr/lib/kuma/overrides"));
        match plan.files.get("overrides") {
            Some(Content::Tree(stores)) => {
                assert_eq!(stores.len(), 2);
                for (scope, content) in stores {
                    let Content::Tree(apps) = content else {
                        panic!("the {scope} store is a tree");
                    };
                    assert!(apps.is_empty(), "the {scope} store holds {apps:?}");
                }
            }
            other => panic!("the overrides stage is a tree, got {other:?}"),
        }
    }

    /// The release's list rode forward through every delta whose
    /// baseline agreed with the declaration: the old guard compared
    /// the declared list against the baseline DECLARATION and never
    /// saw the list file it was deciding for. A declaration that
    /// names the axis now re-bakes it even when the baseline agrees —
    /// the file that survives without a copy is the RELEASE's.
    #[test]
    fn a_named_axis_rebakes_even_when_the_baseline_agrees() {
        let toml = "schema_version = 1\n\
                    [system]\n\
                    desktop = \"niri\"\n\
                    [packages]\n\
                    flatpak = [\"app.zen_browser.zen\"]\n\
                    [snapshots]\n\
                    enable = true\n";
        // The baseline declaration names the same single flatpak: the
        // old guard read equality here and skipped the bake, and the
        // release's own list (whatever it held) survived underneath.
        let baseline = "schema_version = 1\n\
                        [system]\n\
                        desktop = \"niri\"\n\
                        [packages]\n\
                        flatpak = [\"app.zen_browser.zen\"]\n";
        let plan = compile_ok(toml, baseline);
        assert!(plan.text.contains("COPY flatpaks /usr/lib/kuma/flatpaks"));
        match plan.files.get("flatpaks") {
            Some(Content::Text(text)) => assert_eq!(text, "app.zen_browser.zen\n"),
            other => panic!("the flatpaks stage is a text list, got {other:?}"),
        }
    }

    /// And the mirror: a declaration that OMITS the axis leaves the
    /// base's list governing — the release's example is the fallback
    /// the runtime reads — so the delta stages nothing for it. Absent
    /// and empty mean different things; the defaulted struct erases
    /// the difference, which is why the opinion reads from the text.
    #[test]
    fn an_omitted_axis_leaves_the_base_list_governing() {
        let toml = "schema_version = 1\n\
                    [system]\n\
                    desktop = \"niri\"\n\
                    [snapshots]\n\
                    enable = true\n";
        let plan = compile_ok(toml, BASE);
        assert!(!plan.text.contains("COPY flatpaks "));
        assert!(!plan.text.contains("COPY brews "));
    }

    #[test]
    fn a_package_delta_installs_and_removes() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\", \"htop\"]\n\
             [snapshots]\n\
             enable = true\n",
            BASE,
        );
        let text = &plan.text;
        // Removals first, installs after: the dependency resolution
        // should see the destination world.
        let rm = text.find("dnf -y remove").expect("removal layer");
        let add = text.find("dnf -y install").expect("install layer");
        assert!(rm < add);
        assert!(text.contains("dnf -y remove distrobox git-core tailscale"));
        // The install rides the keepcache flag the dnf layer shape
        // carries; assert the whole shape, verb to package.
        assert!(text.contains("dnf -y install --setopt=keepcache=1 fish htop"));
    }

    #[test]
    fn firmware_flips_both_ways_against_a_trimmed_release() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 shell = \"fish\"\n\
                 firmware = [\"amd-gpu-firmware\"]\n\
                 [snapshots]\n\
                 enable = true\n",
            // The release trimmed to one package the declaration does
            // not name, and the declaration names one the release does
            // not carry.
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             firmware = [\"iwlwifi-mld-firmware\"]\n",
            &release(),
            units(),
        )
        .unwrap();
        assert!(plan.text.contains("dnf -y remove iwlwifi-mld-firmware"));
        assert!(plan.text.contains("dnf -y install --setopt=keepcache=1 amd-gpu-firmware"));
    }

    #[test]
    fn untrimmed_declaration_reinstalls_a_trimmed_release() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n",
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             firmware = [\"amd-gpu-firmware\"]\n",
            &release(),
            units(),
        )
        .unwrap();
        // None means the broad set: the release trimmed to
        // amd-gpu-firmware, the declaration names nothing, so nothing
        // is removed and the rest of the broad set comes back. (The
        // snapshot enable below is an incidental delta of this fixture;
        // the firmware install is the image's FIRST install layer.)
        assert!(!plan.text.contains("dnf -y remove"));
        let install = plan
            .text
            .lines()
            .find(|l| l.contains("dnf -y install"))
            .expect("the firmware install layer");
        assert!(install.contains("amd-ucode-firmware"), "{install}");
        // The one package the release kept is already there.
        assert!(!install.contains("amd-gpu-firmware"), "{install}");
    }

    /// The preset renderer, pinned directly: the build's block and the
    /// delta's rewrite share it, so this is the one table both sides
    /// must keep answering. Carried-and-armed speaks enable, carried-
    /// and-disarmed speaks disable, and nothing is ever silent — a
    /// preset's silence leaves old links standing.
    #[test]
    fn the_nostr_preset_lines_speak_both_ways() {
        let lines = |nostrd: bool, relay: bool, carries: (bool, bool)| {
            super::super::blocks::nostr_preset_lines(nostrd, relay, carries.0, carries.1)
        };
        assert_eq!(
            lines(true, true, (true, true)),
            vec!["enable kuma-nostrd.service", "enable nip46-relay.service"]
        );
        assert_eq!(
            lines(false, false, (true, true)),
            vec!["disable kuma-nostrd.service", "disable nip46-relay.service"]
        );
        // Mixed: the relay disarmed under an armed daemon, the shape
        // the disarm-by-silence bug lived in.
        assert_eq!(
            lines(true, false, (true, true)),
            vec!["enable kuma-nostrd.service", "disable nip46-relay.service"]
        );
        // A unit the image does not carry earns no line at all.
        assert_eq!(lines(true, true, (true, false)), vec!["enable kuma-nostrd.service"]);
        assert!(lines(true, true, (false, false)).is_empty());
    }

    #[test]
    fn nostr_flip_writes_a_preset_and_applies_it() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n\
                 [nostr]\n\
                 enable = true\n\
                 [nostr.relay]\n\
                 enable = true\n",
            BASE,
            &release(),
            units(),
        )
        .unwrap();
        assert!(plan.text.contains(
            "COPY 50-kuma-nostr.preset /usr/lib/systemd/user-preset/50-kuma-nostr.preset"
        ));
        assert!(plan.text.contains("RUN systemctl --global preset kuma-nostrd.service"));
        let preset = plan.files.get("50-kuma-nostr.preset").unwrap();
        assert_eq!(
            *preset,
            Content::Text("enable kuma-nostrd.service\nenable nip46-relay.service\n".to_string())
        );
    }

    #[test]
    fn nostr_off_against_an_armed_base_disarms_explicitly() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n",
            // The base armed both; the declaration (and its defaults)
            // arm neither.
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             [nostr]\n\
             enable = true\n\
             [nostr.relay]\n\
             enable = true\n",
            &release(),
            units(),
        )
        .unwrap();
        let preset = plan.files.get("50-kuma-nostr.preset").unwrap();
        assert_eq!(
            *preset,
            Content::Text("disable kuma-nostrd.service\ndisable nip46-relay.service\n".to_string())
        );
    }

    #[test]
    fn a_custom_relay_set_is_an_execstart_dropin() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n\
                 [nostr]\n\
                 enable = true\n\
                 relays = [\"wss://myrelay.example\"]\n",
            BASE,
            &release(),
            units(),
        )
        .unwrap();
        let dropin = plan.files.get("10-kuma-nostr-relays.conf").expect("the drop-in rides");
        let Content::Text(text) = dropin else {
            panic!("the drop-in is text");
        };
        assert!(text.starts_with("[Service]\nExecStart=\nExecStart=/usr/bin/kuma-nostrd"));
        assert!(text.contains("--relay wss://myrelay.example"));
        // The base's road stays in the unit; the drop-in only restates.
        assert!(!text.contains("--relay wss://relay.nip46.com"));
    }

    #[test]
    fn services_delta_enables_and_disables_both_directions() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [services]\n\
                 enable = [\"tailscaled.service\", \"podman.socket\"]\n",
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             [services]\n\
             enable = [\"cockpit.socket\"]\n\
             disable = [\"podman.socket\"]\n",
            &release(),
            units(),
        )
        .unwrap();
        assert!(plan.text.contains("RUN systemctl disable cockpit.socket\n"));
        let line = plan
            .text
            .lines()
            .find(|l| l.starts_with("RUN systemctl enable podman.socket"))
            .expect("the services delta line");
        // podman.socket: the base disabled it and the declaration
        // enables it — one word of direction, not two.
        assert!(line.contains("systemctl enable podman.socket"));
        // tailscaled is newly declared, so it is in the enable half too.
        assert!(line.contains("tailscaled.service"));
    }

    #[test]
    fn an_account_the_release_already_carries_rides_the_delta() {
        // The boot images bake an account (the smoke's does; a personal
        // image declares its own), and a machine's declaration starts as
        // the baked one — so the delta compiler meets a [user] that is
        // the RELEASE's own, not a move. It rides: the declaration COPY
        // is verbatim and user sync converges what it always converged.
        // The package beside it is what the delta is actually for.
        let base = format!("{BASE}[user]\nname = \"smoketest\"\nshell = \"bash\"\n");
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\", \"git-core\", \"distrobox\", \"tailscale\", \"cowsay\"]\n\
             [snapshots]\n\
             enable = true\n\
             [user]\n\
             name = \"smoketest\"\n\
             shell = \"bash\"\n",
            &base,
        );
        assert!(plan.text.contains(&dnf_install("cowsay")));
    }

    #[test]
    fn a_machine_added_account_rides_the_delta() {
        // #53's scenario, carried: the release names no such account,
        // the machine's declaration does, and the delta emits what a
        // full build would have baked — the dropin, the build-time
        // shell guard, the keys, and (this base lacking the conf) the
        // sshd line that serves them.
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n\
             [snapshots]\n\
             enable = true\n\
             [other_users.deltauser]\n\
             shell = \"fish\"\n\
             groups = []\n\
             ssh_keys = [\"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest test@kuma\"]\n",
            BASE,
        );
        assert!(plan.text.contains("/usr/lib/kuma/users.d/deltauser"));
        assert!(plan.text.contains("RUN test -x /usr/bin/fish"));
        assert!(plan.text.contains("/etc/kuma/keys/deltauser"));
        assert!(plan.text.contains("/etc/ssh/sshd_config.d/40-kuma-keys.conf"));
        let dropin = plan.files.get("kuma-user.deltauser").expect("the account's dropin is staged");
        match dropin {
            Content::Text(text) => {
                assert!(text.contains("KUMA_USER='deltauser'"));
                // groups = [] says no groups line at all, not an empty one.
                assert!(!text.contains("KUMA_GROUPS"));
            }
            _ => panic!("the account's dropin is text"),
        }
    }

    #[test]
    fn an_unchanged_account_costs_the_delta_nothing() {
        // The release bakes the account and the declaration names it
        // identically: the dropin is the release's own, and emitting a
        // second copy would be noise the diff exists to prevent.
        let base = format!("{BASE}\n[other_users.rider]\nshell = \"fish\"\ngroups = []\n");
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n\
             [snapshots]\n\
             enable = true\n\
             [other_users.rider]\n\
             shell = \"fish\"\n\
             groups = []\n",
            &base,
        );
        assert!(!plan.text.contains("/usr/lib/kuma/users.d/rider"));
    }

    #[test]
    fn a_base_without_the_account_machinery_refuses_additions() {
        // A pre-44.13.0 base's converger never reads users.d: a dropin
        // it carried would sit ignored, the exact silent-disagreement
        // shape the compiler refuses rather than bake.
        let err = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 shell = \"fish\"\n\
                 [packages]\n\
                 rpm = [\"fish\"]\n\
                 [snapshots]\n\
                 enable = true\n\
                 [other_users.deltauser]\n\
                 groups = []\n",
            BASE,
            &release(),
            BaseUnits {
                nostrd: true,
                relay: true,
                serve: false,
                user_sync_accounts: false,
                sshd_kuma_keys: false,
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("too old to set up more than one account"));
    }

    #[test]
    fn unknown_top_level_sections_are_ignored() {
        // A 45.0.0-shaped base with a section this kuma has never heard
        // of: the upgrade goes through, because the read happens once,
        // at the worst moment.
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n\
             [snapshots]\n\
             enable = true\n",
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n\
             [snapshots]\n\
             enable = true\n\
             [a-new-section]\n\
             key = \"value\"\n",
        );
        assert!(plan.text.contains("FROM ghcr.io/"));
    }

    #[test]
    fn an_unknown_key_inside_a_known_section_refuses() {
        // Different from a whole new section: [system] grew a key this
        // kuma's type rejects, which means the section's MEANING moved
        // — the compiler would half-read the rest of it. Refusal, not
        // guesswork.
        let err = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n",
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             future_feature = true\n",
            &release(),
            units(),
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("[system]"));
    }

    #[test]
    fn a_newer_schema_version_refuses() {
        let err = compile(
            "schema_version = 1\n[system]\ndesktop = \"niri\"\n",
            "schema_version = 2\n[system]\ndesktop = \"niri\"\n",
            &release(),
            units(),
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("newer kuma.toml format (2)"));
    }

    #[test]
    fn a_moved_section_meaning_refuses_loudly() {
        // [services] gained a key this kuma's type rejects: the section
        // deserialize fails and the compiler says which section moved.
        let err = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n",
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             [services]\n\
             enable = []\n\
             future_field = true\n",
            &release(),
            units(),
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("[services]"));
    }

    #[test]
    fn snapshot_interval_move_reemits_the_timer() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n\
                 interval = \"daily\"\n",
            BASE,
            &release(),
            units(),
        )
        .unwrap();
        assert!(plan.text.contains("COPY --chmod=755 kuma-snapshot /usr/libexec/kuma-snapshot"));
        assert!(plan
            .text
            .contains("COPY kuma-snapshot.timer /usr/lib/systemd/system/kuma-snapshot.timer"));
        assert!(plan.files.contains_key("kuma-snapshot.timer"));
    }

    #[test]
    fn flatpak_and_override_lists_rebake_without_installing() {
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [packages]\n\
                 flatpak = [\"org.mozilla.firefox\"]\n\
                 [snapshots]\n\
                 enable = true\n\
                 [overrides.\"org.mozilla.firefox\"]\n\
                 sockets = [\"x11\"]\n",
            BASE,
            &release(),
            units(),
        )
        .unwrap();
        assert!(plan.text.contains("COPY flatpaks /usr/lib/kuma/flatpaks"));
        assert!(plan.text.contains("COPY overrides /usr/lib/kuma/overrides"));
        // No install layer at all: the lists are not packages. (The
        // rpm removal from the base's example list rides, and only
        // that.)
        assert!(!plan.text.contains("dnf -y install"));
        // Both stores ride, system and user, whatever the declared
        // scope — the base's converger treats absence as nothing to do.
        let Content::Tree(stores) = plan.files.get("overrides").unwrap() else {
            panic!("the overrides stage is a tree");
        };
        assert_eq!(stores.len(), 2);
    }

    #[test]
    fn an_absent_nostr_layer_in_the_base_refuses_arming() {
        let err = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 [snapshots]\n\
                 enable = true\n\
                 [nostr]\n\
                 enable = true\n",
            BASE,
            &release(),
            // A 44.9.0-shaped base: the example never enabled nostr,
            // so the units are simply not there.
            BaseUnits {
                nostrd: false,
                relay: false,
                serve: false,
                user_sync_accounts: false,
                sshd_kuma_keys: false,
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("ships no nostr layer"));
    }

    /// The delta golden: one representative declaration onto one
    /// representative base, pinned byte for byte — the layer order,
    /// the label spell, the preset grammar. The two labels that name
    /// the compiler are normalized (they move with every commit, same
    /// as the full-build goldens' builder line).
    #[test]
    fn the_delta_containerfile_is_byte_stable() {
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/containerfile/goldens");
        let golden = dir.join("niri-delta.Containerfile");
        let plan = compile(
            "schema_version = 1\n\
                 [system]\n\
                 desktop = \"niri\"\n\
                 shell = \"fish\"\n\
                 firmware = [\"amd-gpu-firmware\", \"iwlwifi-mld-firmware\"]\n\
                 locale = \"de_DE.UTF-8\"\n\
                 [packages]\n\
                 rpm = [\"fish\", \"htop\"]\n\
                 flatpak = [\"org.mozilla.firefox\"]\n\
                 [services]\n\
                 enable = [\"podman.socket\"]\n\
                 [snapshots]\n\
                 enable = true\n\
                 interval = \"daily\"\n\
                 [nostr]\n\
                 enable = true\n\
                 relays = [\"wss://relay.example\"]\n\
                 [other_users.deltauser]\n\
                 shell = \"fish\"\n\
                 groups = []\n\
                 ssh_keys = [\"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest test@kuma\"]\n",
            BASE,
            &release(),
            units(),
        )
        .unwrap();
        let out = normalize_compiler(&plan.text);
        if std::env::var_os("UPDATE_GOLDENS").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&golden, &out).unwrap();
            return;
        }
        let expected = normalize_compiler(&std::fs::read_to_string(&golden).unwrap_or_default());
        assert_eq!(out, expected, "the delta golden moved; see the test's doc");
    }

    /// Both compiler labels normalized: the builder stamp moves with
    /// every commit and the delta label with every version bump, and
    /// neither is about the declaration.
    fn normalize_compiler(text: &str) -> String {
        text.lines()
            .map(|l| match l {
                _ if l.starts_with("LABEL io.kuma.builder=") => {
                    "LABEL io.kuma.builder=<version-and-commit>".to_string()
                }
                _ if l.starts_with("LABEL io.kuma.delta=") => {
                    "LABEL io.kuma.delta=<compiler-version>".to_string()
                }
                _ => l.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }

    /// What a release bakes, and a machine that changed most of it.
    const RELEASE: &str = "schema_version = 1\n\
                           [system]\n\
                           desktop = \"niri\"\n\
                           shell = \"fish\"\n\
                           [packages]\n\
                           rpm = [\"fish\", \"git-core\", \"distrobox\", \"tailscale\"]\n\
                           brew = [\"jq\"]\n\
                           [services]\n\
                           enable = [\"tailscaled.service\"]\n\
                           [snapshots]\n\
                           enable = true\n\
                           [nostr]\n\
                           enable = true\n";

    /// #142: the image is built from the release, so everything the
    /// machine declares has to be added to it, changed lately or not.
    #[test]
    fn an_unchanged_setup_survives_an_upgrade() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             hostname = \"anvil\"\n\
             keymap = \"de\"\n\
             timezone = \"Europe/Oslo\"\n\
             firmware = [\"amd-gpu-firmware\"]\n\
             [system.ca_certificates]\n\
             home = \"-----BEGIN CERTIFICATE-----\\nMIIB\\n-----END CERTIFICATE-----\\n\"\n\
             [packages]\n\
             rpm = [\"fish\", \"qemu-kvm\"]\n\
             brew = [\"jq\"]\n\
             [snapshots]\n\
             enable = true\n\
             [backup]\n\
             enable = true\n\
             repo = \"s3:https://backup.example/kuma\"\n\
             secret = \"backup\"\n\
             [user]\n\
             name = \"user\"\n\
             shell = \"fish\"\n\
             autologin = true\n\
             ssh_keys = [\"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest user@host\"]\n\
             [nostr]\n\
             enable = true\n",
            RELEASE,
        );
        for carried in [
            "qemu-kvm",
            "COPY hostname /etc/hostname",
            "KEYMAP=de",
            "COPY keymap.kdl /etc/kuma/keymap.kdl",
            "zoneinfo/Europe/Oslo",
            "/etc/pki/ca-trust/source/anchors/home.crt",
            "update-ca-trust",
            "/usr/libexec/kuma-backup\n",
            "systemctl enable kuma-backup.timer",
            "COPY --chmod=600 kuma-user /usr/lib/kuma/user",
            "COPY kuma-user-keys /etc/kuma/keys/user",
            "[initial_session]",
            "dnf -y remove alsa-sof-firmware",
        ] {
            assert!(plan.text.contains(carried), "{carried} is missing:\n{}", plan.text);
        }
        // The passphrase prompt reads its keymap from the initramfs, so
        // that is made last, from the finished image.
        let dracut = plan.text.find("dracut --add-confdir").expect("a new initramfs");
        assert!(dracut > plan.text.find("KEYMAP=de").unwrap());
        assert!(dracut > plan.text.rfind("dnf -y").unwrap());
        // The release's own greeter config stays, newer lines included.
        assert!(!plan.files.contains_key("greetd-config.toml"));
    }

    /// #142, the other way: what only the release asked for goes.
    #[test]
    fn what_only_the_release_declares_is_taken_out() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n",
            RELEASE,
        );
        // Off before its package goes: systemctl fails on a unit that
        // is not there.
        let off = plan.text.find("systemctl disable tailscaled.service").expect("turned off");
        assert!(off < plan.text.find("dnf -y remove").expect("removed"));
        for gone in ["kuma-snapshot.timer", "/usr/lib/kuma/brews", "kuma-brew-sync.timer"] {
            assert!(plan.text.contains(gone), "{gone} stays:\n{}", plan.text);
        }
        // Removing a package removes what needs it, and one such chain
        // ends at bootc.
        assert!(plan.text.contains("rpm -q bootc"));
    }

    /// Brew needs git-core whether or not anyone declares it, so a
    /// release that declares it is no reason to remove it.
    #[test]
    fn a_package_kuma_itself_needs_is_never_removed() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"fish\"]\n\
             brew = [\"jq\"]\n\
             [snapshots]\n\
             enable = true\n",
            RELEASE,
        );
        let removed = plan.text.lines().find(|l| l.contains("dnf -y remove")).unwrap();
        assert!(removed.contains("distrobox") && removed.contains("tailscale"), "{removed}");
        assert!(!removed.contains("git-core"), "{removed}");
    }

    /// tailscaled remembers what it serves across builds, so a machine
    /// that runs it without `serve` needs the unit that turns it off.
    #[test]
    fn a_tailnet_machine_that_does_not_serve_says_so() {
        let plan = compile_ok(
            "schema_version = 1\n\
             [system]\n\
             desktop = \"niri\"\n\
             shell = \"fish\"\n\
             [packages]\n\
             rpm = [\"tailscale\"]\n\
             [services]\n\
             enable = [\"tailscaled.service\"]\n",
            "schema_version = 1\n[system]\ndesktop = \"niri\"\nshell = \"fish\"\n",
        );
        assert!(plan.text.contains("systemctl enable kuma-nostr-serve-off.service"));
    }
}
