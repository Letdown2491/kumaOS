//! The feature-block registry: what every image carries, as blocks.
//!
//! A block is one gated span of the Containerfile plus the files it
//! stages, in one function with one gate — where the old shape had the
//! text in `generate()`, the staging in `write_context()` behind a
//! re-derived gate, and the units listed again by hand in `liveiso`.
//! Table order IS emission order: the list below is the layer order of
//! every image kuma builds, and a reorder is a visible, reviewable diff.

use super::emit::{Content, Emitter};
use super::*;

/// The curated niri desktop: compositor, greeter, launcher, bar,
/// notifications, terminal, audio, portals, fonts.
pub(crate) const NIRI_PACKAGES: &[&str] = &[
    "flatpak",
    "niri",
    "xwayland-satellite",
    "greetd",
    "tuigreet",
    // The shell: built in this image from the kumaui tree, not packaged.
    // One process for the bar, notifications, wallpaper, idle, lock,
    // control centre and the nostr signer, which is why waybar, mako,
    // swaybg, swayidle, swaylock, wob and wlsunset are all gone from
    // this list. See the builder stage in generate().
    "pipewire",
    "pipewire-pulseaudio",
    "wireplumber",
    "xdg-desktop-portal-gtk",
    "xdg-desktop-portal-gnome",
    "dconf",
    "gnome-keyring",
    // the PAM module that unlocks the login keyring is a subpackage,
    // and nothing depends on it: without this every keyring-using app
    // prompts on launch, silently, because the greeter's PAM lines are
    // '-' prefixed and skip a missing module without a word
    "gnome-keyring-pam",
    // Fedora's vendor PAM stacks (system-auth and everything that
    // includes it — sudo, the shell's lock screen) call pam_fprintd
    // un-prefixed, and a missing module is not skipped: every PAM
    // conversation logged `unable to dlopen pam_fprintd.so` on every
    // sudo and every unlock. The module is a subpackage — the same
    // split gnome-keyring makes one block above — so the daemon alone
    // satisfies nothing; the 45.7.3 candidate shipped fprintd and the
    // noise survived its own fix until this pair landed. The daemon is
    // the feature (fingerprint unlock on machines whose readers have
    // an enabled driver); the module subpackage is the reference the
    // stacks demand. The Fedora default posture, absent only because
    // bootc images prune both.
    "fprintd",
    "fprintd-pam",
    "polkit",
    "mesa-dri-drivers",
    // OpenGL alone strands Vulkan apps on lavapipe software rendering
    "mesa-vulkan-drivers",
    "vulkan-loader",
    "default-fonts-core-sans",
    "default-fonts-core-mono",
    // Both desktop faces, via the metapackage rather than by naming
    // them: waybar needs Free for most glyphs and Brands for the
    // bluetooth one, and the per-face packages carry the major version
    // in their names (fontawesome-6-* became fontawesome-7-* in Fedora
    // 45), so naming the faces breaks the build on every Font Awesome
    // major. The metapackage's name is version-free, it requires
    // exactly those two packages, and it owns no files itself.
    // Kept after the bar that needed it left: the shell bundles its own
    // icon font, but flatpaks and the odd GTK app still reach for these
    // glyphs and render tofu without them.
    "fontawesome-fonts-all",
    // base ships glibc-minimal-langpack only; without real locale data
    // en_US.UTF-8 fails to resolve and anything formatting a date or a
    // number falls back to C
    "glibc-langpack-en",
    // hardware enablement — the minimal base targets servers
    "NetworkManager-wifi",
    // The icons kuma's desktop entries name, by file. GTK drags this in
    // anyway, and that is exactly the kind of luck the seam should not
    // run on: an entry whose icon does not resolve draws a blank square
    // and reports nothing. Named here so it is kuma's dependency and not
    // somebody else's.
    "adwaita-icon-theme",
    // The GTK3 half of "the desktop follows the palette". Stock Adwaita
    // GTK3 ignores the colour names a palette can set: overriding
    // theme_bg_color from the user stylesheet moves nothing, measured on
    // gtk3-3.24.52. adw-gtk3 is libadwaita's look ported back to GTK3 and
    // it does read them, so pavucontrol, nm-connection-editor and
    // blueman follow the same palette as the shell. In Fedora proper, 175
    // KiB, no new trust root.
    "adw-gtk3-theme",
    // desktop-file-validate: the build checks the entries it generates
    "desktop-file-utils",
    // The shell's control centre owns wifi now, so this is no longer the
    // desktop's answer for it. It stays because it is the TTY answer:
    // when a session refuses to start, this is the only way left to get
    // the network up and fix the machine.
    "NetworkManager-tui",
    "wpa_supplicant",
    "brightnessctl",
    // DDC/CI for external panels: the brightness backend the backlight
    // class cannot see (kumaUI #104). The package carries the whole
    // access story, which is why it is here rather than assembled from
    // parts: its udev rules tag the DRM i2c adapters for uaccess, so
    // logind hands the active seat user the ACL — no group of ours to
    // provision — and its modules-load.d conf loads i2c-dev so the
    // nodes exist without renting fwupd's drop-in. A monitor that does
    // not answer DDC simply does not appear in the shell; the honest
    // failure is the feature's own contract, not the image's problem.
    "ddcutil",
    "power-profiles-daemon",
    // power-profiles-daemon reads the battery from upower, but doesn't
    // require it: see DESKTOP_EXCLUDES.
    "upower",
    // Thunderbolt approval. A controller at security level "user" leaves
    // every new device unauthorized until something approves it, and
    // without boltd nothing does: a dock's displays, Ethernet and storage
    // stay off with no word why. boltd approves new devices by itself
    // where the controller has IOMMU DMA protection (boltd's
    // manager_auto_enroll); older controllers need `boltctl enroll` once.
    // udev starts it when a Thunderbolt device appears, so machines
    // without one never run it.
    "bolt",
    // Valve's udev rules: hidraw access for PlayStation, Switch, Xbox
    // Elite, 8BitDo, HORI, Thrustmaster and other controllers and VR
    // headsets, which Steam Input needs from inside the Steam flatpak
    // (basic joystick use works without them). They also give the active
    // seat's user /dev/uinput, so a program the user runs can create a
    // virtual keyboard or mouse: SECURITY.md names that trade.
    "steam-devices",
    // device-level settings: the config file covers system definition,
    // but wifi picking, pairing, mixers, and mounts are machine state
    "pavucontrol",
    "nm-connection-editor",
    "bluez",
    "blueman",
    // The file manager is Koguma: kuma-files rides the sibling road
    // beside the shell and the greeter, and MIMEAPPS hands it
    // inode/directory outright. Thunar and its archive plugin left in
    // the same release that made Koguma default — the owner's call,
    // 2026-10-06: the ride runs on the drop, with no XFCE file manager
    // behind it. file-roller stays: it is Koguma's extract catch-all,
    // the end of the ladder tar, unzip and the single-file
    // decompressors cannot finish (7z/rar). poppler-utils is the pdf
    // claim's floor: Koguma's viewer counts pages with pdfinfo and
    // rasters them with pdftocairo, degrading to nothing when the
    // tools are absent — and Papers, which rendered in-process through
    // libpoppler-glib, leaves in the same release that hands the pdf
    // claim over. Never rode the image before: dev hosts carry the
    // toolbox's copy, which is exactly how a missing tool hides.
    "file-roller",
    "poppler-utils",
    "gvfs",
    "gvfs-mtp",
    // gvfs-fuse: the daemon that exposes every gvfs mount as plain POSIX
    // paths under /run/user/$UID/gvfs. Koguma browses samba and MTP
    // alike through those paths — it reads $XDG_RUNTIME_DIR/gvfs directly
    // — and it is load-bearing for Koguma alone: a bare-metal install
    // pulled the daemon in as a weak dep, the composed image did not,
    // and gvfs mounts existed without ever being reachable as files.
    // gvfs-smb: the samba backend, and with it samba browsing exists in
    // the image at all, for any gvfs consumer.
    "gvfs-fuse",
    "gvfs-smb",
    "wf-recorder",
    // base ships zram-generator but not the defaults that activate it:
    // without this the desktop has zero swap and the OOM killer eats
    // windows under memory pressure
    "zram-generator-defaults",
    // avahi is named, not assumed: the desktop enables avahi-daemon, and
    // "the base ships it" was only ever true of fedora-bootc by luck —
    // kuma's composed base doesn't. nss-mdns makes .local names and
    // driverless printer discovery actually resolve
    "avahi",
    "nss-mdns",
    // (nwg-look would fit here for GTK theme tweaks, but it's COPR-only)
    "libnotify",
    "cups",
    "system-config-printer",
    // session essentials
    "wl-clipboard",
    "xsettingsd",
    "spice-vdagent",
    "xdg-user-dirs",
    // The color emoji face this pulls (COLRv1) paints nothing through
    // swash, but every other renderer in the desktop reads it fine; the
    // face kuma's own renderers paint is vendored, see NOTO_COLOR_EMOJI.
    // Both faces stay: dropping either strand half the desktop.
    "default-fonts-core-emoji",
    "firewalld",
    // niri's built-in screenshot UI covers the Print keys; grim+slurp are
    // the wlr-screencopy tools everything scriptable builds on
    "grim",
    "slurp",
    // Mod+Print: annotate before sharing (satty is COPR-only)
    "swappy",
    // automount: the file manager does not own it — udiskie mounts
    // removable media on click and at login, through gvfs, with no
    // per-desktop daemon behind it
    "udiskie",
    // Formatting a removable drive from Koguma (kumaUI#192): udisks2 does
    // the work and asks polkit first, and it runs one mkfs program per
    // filesystem. Koguma offers exFAT, FAT32, NTFS and ext4, with LUKS
    // as the encryption choice. Fedora's dependencies happened to bring
    // every one of these, so a change there would have taken a choice
    // away with nothing noticing until udisks2 refused; named here, a
    // missing one fails the build instead.
    "udisks2",
    "exfatprogs",
    "dosfstools",
    "ntfsprogs",
    "e2fsprogs",
    "cryptsetup",
    // file-roller alone can't open 7z/rar downloads
    "7zip",
    "unar",
    // default-fonts-core-sans is latin-only: CJK pages render as tofu
    "google-noto-sans-cjk-vf-fonts",
    // quiet identity: baked and configured, never run at shell startup
    "fastfetch",
    // the loader's runtime for 128-bit atomics: prebuilt third-party
    // binaries link it (Spotify's Soloist among them) and die at startup
    // — "libatomic.so.1: cannot open" — before saying anything else.
    // Tens of KiB, the same repo, no new trust root; the desktop is
    // where prebuilt binaries run.
    "libatomic",
];

/// niri Recommends these, so they arrive whether or not `NIRI_PACKAGES`
/// names them. Every one is a program kuma deliberately does not ship.
///
/// All four were found the same way and none of them by a test: build
/// the image, then ask it whether the thing you removed is still there.
/// Removing a package from `NIRI_PACKAGES` does nothing when something
/// else recommends it, and the symptom is an image quietly carrying a
/// bar, a lock screen and a launcher that nothing starts.
pub(crate) const NIRI_EXCLUDES: &[&str] = &["alacritty", "waybar", "swaylock", "fuzzel"];

/// Optional packages kept out of every desktop.
///
/// - PackageKit: the printer settings tool and file-roller use it to
///   install RPMs. `/usr` is read-only on a booted machine, so that
///   can't work: packages come from the declaration.
/// - localsearch: a file indexer neither desktop starts. It was also
///   all that kept upower in, so both lists name upower.
pub(crate) const DESKTOP_EXCLUDES: &[&str] = &["PackageKit", "localsearch"];

/// A desktop's package set, without the packages it must not pull in.
fn desktop_install(excludes: &[&str], packages: &[&str]) -> String {
    let excludes: Vec<String> =
        excludes.iter().chain(DESKTOP_EXCLUDES).map(|p| format!("--exclude={p}")).collect();
    dnf_install(&format!("{} {}", excludes.join(" "), packages.join(" ")))
}

/// kuma's own signing key, baked into the binary so that any build has
/// it. A build runs from the binary and not from a checkout, so reading
/// the repository's copy at build time would work only for people who
/// have the repository.
pub const COSIGN_PUB: &str = include_str!("../../cosign.pub");

/// Where the key lands in the image. Under /etc/pki/containers because
/// that is where a policy can name it and where an administrator would
/// look for it.
pub const COSIGN_PUB_PATH: &str = "/etc/pki/containers/kuma.pub";

/// The nostr preset's lines, explicit both ways for each unit the
/// image carries: a preset with no opinion leaves a unit's existing
/// enablement standing, so a disarm must be spoken, not implied by
/// silence. The build's nostr block and the delta's preset rewrite
/// render both from here — the preset file is the on/off fact, and
/// two hand-written copies of the fact is how one side's disable
/// comes to mean the other's enable on the machine being upgraded.
pub(crate) fn nostr_preset_lines(
    armed_nostrd: bool,
    armed_relay: bool,
    carries_nostrd: bool,
    carries_relay: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    if carries_nostrd {
        lines.push(format!(
            "{} kuma-nostrd.service",
            if armed_nostrd { "enable" } else { "disable" }
        ));
    }
    if carries_relay {
        lines.push(format!(
            "{} nip46-relay.service",
            if armed_relay { "enable" } else { "disable" }
        ));
    }
    lines
}

/// Require a signature for kuma's own published images, and nothing else.
///
/// The narrow rule is the point. This file is shared by podman and bootc,
/// so a blanket requirement would refuse Fedora's base image on the next
/// `kuma update` and refuse the machine's own locally built images on the
/// next `kuma switch`. What it buys, scoped this way, is that the one
/// registry kuma tells strangers to install from cannot serve them
/// something kuma did not sign.
///
/// `matchRepository`, not `matchRepoDigestOrExact`, and this was measured
/// rather than chosen: cosign records the identity as the bare repository
/// (`ghcr.io/letdown2491/kuma`, no tag), so an exact match can never
/// succeed and the policy would reject every image kuma has ever
/// published. Verified against the live registry in both directions, with
/// the real key and with a wrong one.
pub(crate) fn signature_policy() -> String {
    let repo = crate::published_repo();
    format!(
        r#"{{
  "default": [{{"type": "insecureAcceptAnything"}}],
  "transports": {{
    "docker": {{
      "{repo}": [
        {{
          "type": "sigstoreSigned",
          "keyPath": "{COSIGN_PUB_PATH}",
          "signedIdentity": {{"type": "matchRepository"}}
        }}
      ]
    }},
    "containers-storage": {{"": [{{"type": "insecureAcceptAnything"}}]}},
    "docker-daemon": {{"": [{{"type": "insecureAcceptAnything"}}]}},
    "dir": {{"": [{{"type": "insecureAcceptAnything"}}]}},
    "oci": {{"": [{{"type": "insecureAcceptAnything"}}]}}
  }}
}}
"#
    )
}

/// Without this the policy above cannot find anything to verify: cosign
/// stores a signature as a separate `sha256-<digest>.sig` tag beside the
/// image, and containers/image only looks there when told to.
pub(crate) fn registries_d() -> String {
    let repo = crate::published_repo();
    format!("docker:\n  {repo}:\n    use-sigstore-attachments: true\n")
}

/// Fedora's mesa VA-API driver ships with H.264/H.265/VC-1 decode
/// stripped (patents), so video silently falls back to CPU. RPM
/// Fusion's freeworld build restores it; --allowerasing swaps out
/// the gutted driver if a dependency dragged it in.
///
/// The release RPM arrives by URL, and a URL package carries no repo
/// checksum to be graded against once cached. Measured 2026-09-04,
/// locally and in CI: when a later build finds a cached copy, librepo's
/// resume path appends the re-download beside it under a zero-filled
/// stretch, dnf5 refuses the result ("not a rpm") and then keeps
/// refusing — a file larger than it expects is never re-downloaded —
/// so every build through a shared cache mount after a successful one
/// failed here. Clearing the @commandline cache first costs one
/// 11.5 KiB download per build and keeps the step off the resume path
/// entirely. The repo packages the second dnf installs are checksummed
/// and stay cached as before.
///
/// The release RPM's URL names download1, not the mirrors redirector:
/// on 2026-10-20 the redirector kept handing out repos.eggycrew.com, a
/// mirror whose DNS entry is gone (unresolvable from the runners and
/// from a local box alike), and four CI jobs died in librepo's retries
/// against the same dead host across two runs. download1 is
/// rpmfusion's own canonical host — no mirror roulette between the ask
/// and the file.
///
/// The install must never DRAG mesa back: rpmfusion's freeworld build
/// is versioned with Fedora's mesa and requires the matching one, so a
/// compose in the hours between Fedora pushing a mesa and rpmfusion's
/// rebuild landing would downgrade mesa to the older build. On
/// 2026-10-09 that downgrade carried LLVM 22.1's shader-JIT crash into
/// the image (kumaOS#36): the greeter's fragment shader kills
/// SelectionDAG's type legalizer and the greeter — or the shell — dies
/// sig=11 at first draw; six runner boots lost to it in one afternoon,
/// and the runner-side mirror stayed stale hours after the local one
/// caught up. So the step asks the candidate's version first, and in a
/// lag window composes WITHOUT freeworld rather than with a poisoned
/// mesa: VA-API decode falls back to CPU, which is a regression of
/// degree, where a greeter that cannot boot is a regression of kind.
/// The note is loud, and the resolved set records the absence.
/// A metadata failure is not a lag window — no candidate visible fails
/// the build rather than composing blind.
///
/// The first package adds RPM Fusion's repositories and key, and dnf
/// does not check the signature of a package it is given by URL. So the
/// key comes from Fedora first, in a package checked with Fedora's own
/// key, and `localpkg_gpgcheck` makes dnf use it. That package leaves
/// again unless the image already had it. `rpm -e`, because `dnf remove`
/// would also take whatever else it thinks nothing needs.
pub(crate) fn mesa_freeworld() -> String {
    dnf_layer(
        "rm -rf /var/cache/libdnf5/@commandline-* \\\n    && keys=distribution-gpg-keys && had=1 \\\n    && { rpm -q $keys >/dev/null || { had=0; dnf -y install --setopt=keepcache=1 $keys; }; } \\\n    && rpmkeys --import /usr/share/$keys/rpmfusion/RPM-GPG-KEY-rpmfusion-free-fedora-$(rpm -E %fedora) \\\n    && { [ $had = 1 ] || rpm -e $keys; } \\\n    && dnf -y install --setopt=keepcache=1 --setopt=localpkg_gpgcheck=1 \"https://download1.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm\" \\\n    && v_mesa=$(rpm -q --qf '%{version}' mesa-libEGL) \\\n    && v_free=$(dnf -q repoquery --latest-limit=1 --qf '%{version}' mesa-va-drivers-freeworld) \\\n    && { if [ -z \"$v_free\" ]; then \\\n        echo \"repoquery found no mesa-va-drivers-freeworld candidate - cannot tell whether the freeworld build lags Fedora's mesa; failing rather than composing blind\" >&2; \\\n        exit 1; \\\n    elif [ \"$v_free\" = \"$v_mesa\" ]; then \\\n        dnf -y install --setopt=keepcache=1 --allowerasing mesa-va-drivers-freeworld; \\\n    else \\\n        echo \"note: mesa-freeworld's build ($v_free) lags Fedora's mesa ($v_mesa) - installing it would downgrade mesa to the build whose LLVM JIT crashes the greeter (kumaOS#36)\" >&2; \\\n        echo \"skipping the freeworld install: VA-API decode falls back to CPU until rpmfusion's rebuild catches up\" >&2; \\\n    fi; }",
    )
}

/// Koguma (kuma-files) decodes video in-process through libav, for the
/// previews and the player. Fedora's free libav build strips the codecs
/// people actually hold — H.264, H.265, AAC — the same patent story the
/// freeworld block answers one layer down at the VA-API driver, and the
/// swap is that block's own --allowerasing pattern aimed one layer up:
/// rpmfusion's full build replaces the stripped libs under the same
/// sonames (Fedora and rpmfusion are on the same ffmpeg release),
/// so nothing that linked the free build notices except that H.264
/// decodes now. The decode path is libav's own (software, in-process)
/// and, through libva, the VA-API driver the freeworld block restores —
/// hardware decode rides the same swap. ffmpeg-libs pins nothing of
/// Fedora's packages, so there is no version chase and no lag window
/// to guard.
pub(crate) fn ffmpeg_libs() -> String {
    dnf_install("--allowerasing ffmpeg-libs")
}

/// No package says which FFmpeg kuma-files needs, so dnf can install one
/// it can't start with. The build stops then, and the machine keeps the
/// image it has. A newer release has a kuma-files that matches.
pub(crate) const KUMA_FILES_LIBS_CHECK: &str = r#"RUN libs=$(ldd /usr/bin/kuma-files 2>&1 || true) \
    && if [ -z "$libs" ] || echo "$libs" | grep 'not found'; then \
        echo "kuma-files can't use this image's libraries. Use a newer kumaOS release, or build kumaUI again on the same Fedora version as the image." >&2; \
        exit 1; \
    fi
"#;

/// The mount that turns dnf's cache from dead weight in the image into a
/// cache that survives across builds.
///
/// Every dnf layer used to end in `dnf clean all`, which threw away the
/// repo metadata (~150 MB) and the downloaded RPMs (hundreds of MB for
/// the desktop set) so they would not bloat the image. The cost was that
/// a cold build, and every `kuma update` (a base bump invalidates every
/// layer), re-downloaded all of it. A build cache mount keeps that data
/// on the host instead of in the layer: it never lands in the image, so
/// there is nothing to clean, and the next build reuses it. `keepcache=1`
/// is what makes dnf leave the RPMs there rather than only the metadata,
/// so an update re-downloads only the packages that actually changed.
pub(crate) const DNF_CACHE: &str = "/var/cache/libdnf5";

/// One dnf RUN layer with the package cache mounted rather than baked.
/// `body` is the shell after `RUN `; callers that install a plain list go
/// through `dnf_install`, and the two-step mesa case builds its own.
pub(crate) fn dnf_layer(body: &str) -> String {
    format!("RUN --mount=type=cache,target={DNF_CACHE} \\\n    {body}\n")
}

/// The common case: install a package list, cached, no clean.
pub(crate) fn dnf_install(packages: &str) -> String {
    dnf_layer(&format!("dnf -y install --setopt=keepcache=1 {packages}"))
}

/// Unlock the keyring with the login password, or every keyring-using
/// app nags for it on launch (browsers most visibly, but far from only
/// them). Autologin skips this: no password is typed.
///
/// Fedora's greeter PAM stacks already call pam_gnome_keyring, so
/// there is nothing to append; but every one of those lines carries a
/// '-' prefix, which tells PAM to skip a missing module in total
/// silence. The module ships in gnome-keyring-pam, a subpackage of
/// gnome-keyring that nothing pulls in, so the desktop lists name it
/// explicitly and this asserts both halves: the module exists on disk,
/// and the stack that actually authenticates this desktop still calls
/// it. Without the assert the failure mode is invisible: login
/// succeeds, nothing is logged, and the keyring is simply never
/// unlocked (which is exactly how it shipped until 2026-08-07).
///
/// `service` is the greeter's own PAM stack file, greetd's own for
/// niri. Each greeter reads only its own, so asserting another one
/// proves nothing. Which directory the file
/// lives in is the release's business, and it moved: Fedora 45 ships
/// vendor stacks in /usr/lib/pam.d (greetd-0.10.3-10.fc45 owns
/// /usr/lib/pam.d/greetd and nothing in /etc), where Fedora 44 shipped
/// them in /etc/pam.d. The assert names both, and grep exits 0 if
/// either matches -- a match in the vendor stack is as good as one in
/// /etc, because that is the stack PAM reads when /etc has no file of
/// its own (Linux-PAM falls back to the vendor directory). Verified
/// against the Fedora 45 Beta payloads that both directories' greetd
/// stacks still call pam_gnome_keyring; see docs/dev/research/fedora-45-rebase.md.
/// A missing file under 2>/dev/null keeps the always-absent directory
/// from printing noise on every build.
pub(crate) fn keyring_pam(service: &str) -> String {
    format!(
        "RUN test -f /usr/lib64/security/pam_gnome_keyring.so \\\n    && grep -q pam_gnome_keyring /etc/pam.d/{service} /usr/lib/pam.d/{service} 2>/dev/null\n"
    )
}

/// Dbus activation is the second road a Secret Service daemon takes
/// into a session, and the one that carries no password: any client
/// asking for `org.freedesktop.secrets` in the window before PAM's
/// spawned daemon owns the name pulls a fresh, LOCKED instance up
/// through activation, and that instance can take the bus name —
/// measured on a 45.6.0 boot (2026-11-20): PAM's unlocked daemon died
/// on GLib assertion failures with a dbus-activated locked instance
/// holding the name, and the session's keyring stayed locked behind a
/// lock nobody held a password for. Removing the activation file
/// leaves PAM's spawn as the only creator; a client that asks while no
/// daemon owns the name fails fast instead of arming a competitor, and
/// the daemon's own startup retries already answer that window (its
/// first ask rode a NoReply that day and was retried into the lock
/// message). The cut also removed this desktop's only ADOPT road —
/// gnome-keyring's autostart `--start` entry is
/// `OnlyShowIn=GNOME;Unity;MATE` and never runs here — so the adopt
/// half ships as kuma-keyring.service beside this cut; neither half
/// works without the other.
///
/// The assert is the END state, not the input: the fallback's full
/// compile (#65) FROMs the release's own image — the layered rebuild
/// — where this block has already run and the file is already gone. A
/// `test -f` on the input side fails that rebuild at this step
/// (measured: the v45.7.0 publish road's delta lap died here), so the
/// removal is `rm -f` and the loud check is that nothing can put the
/// file back.
pub(crate) fn keyring_no_activation() -> String {
    "RUN rm -f /usr/share/dbus-1/services/org.freedesktop.secrets.service \\\n    && test ! -e /usr/share/dbus-1/services/org.freedesktop.secrets.service\n"
        .to_string()
}

/// The session half of the keyring, shipped as a unit because this
/// desktop has no other. PAM half-starts the keyring at login —
/// `gnome-keyring-daemon --daemonize --login` unlocks the keyring in
/// a daemon that owns no bus name — and the session half whose `--start`
/// adopts it and registers the name is gnome-keyring's autostart
/// entry, `OnlyShowIn=GNOME;Unity;MATE`, which niri never
/// satisfy: the generated autostart units skip on their exec-condition
/// on every boot. Dbus activation was this desktop's adopt road by
/// accident — the first client ask spawned `--start --foreground`,
/// which found the PAM daemon (`discover_other_daemon: 1`) and brought
/// the UNLOCKED keyring to the bus — and 45.7.0 cut that road because
/// its failure mode was the adoption losing a race and a locked daemon
/// registering itself instead (#116). The cut left PAM's unlocked
/// daemon half-started forever: an unlocked keyring no client could
/// reach, and a bunker that cannot read it. This unit is the adopt
/// road on purpose — deterministic, ordered ahead of the bunker, and
/// the same argv activation ran.
pub(crate) const KEYRING_SERVICE: &str = r#"[Unit]
Description=Guard the PAM-unlocked keyring on the session bus
# Half of one daemon: the login half (PAM's --daemonize --login) holds
# the unlocked keyring, this half adopts it, owns the bus name, and
# then holds the watch.
PartOf=graphical-session.target
After=graphical-session-pre.target

[Service]
# The adopt, then the guardian. --start exits zero once it has found
# (or become) the daemon; what follows is the watch the 45.7.2 proof
# boots bought: while the bus name answers, the shell holds. When the
# daemon dies — 45.7.1's and 45.7.2's losing boots both lost it to the
# upstream #190 abort — the hold ends and the shell exits one, which
# is the failure Restart= was always waiting for. The restart's adopt
# finds no daemon and becomes one: a LOCKED name-holder, the honest
# verdict every client can see, instead of a name unowned and
# unactivatable for the rest of the session. The unlock is gone either
# way — nothing client-side recovers it — but a corpse that answers is
# a diagnosis, and a locked collection is a fact, where ServiceUnknown
# against nobody is a void.
ExecStart=/bin/sh -c '/usr/bin/gnome-keyring-daemon --start --foreground --components=secrets; while busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.DBus.Peer Ping >/dev/null 2>&1; do sleep 2; done; exit 1'
# The adopt's exit zero is not the readiness the bunker's After= names
# (45.7.1's second hardware boot proved the gap: the unit exited 0, the
# PAM daemon aborted on the session's first OpenSession a second later,
# and the ordering had barred nothing). This post is the barrier: hold
# until the bus name is owned and its owner answers a Peer.Ping — bus
# glue, not the secret module, so the probe cannot trip the very abort
# it guards. A name that never answers fails the unit, and Restart=
# puts a daemon back on the bus instead of leaving every dependent
# ordered behind a corpse.
ExecStartPost=/bin/sh -c 'for i in $(seq 1 10); do busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.DBus.Peer Ping >/dev/null 2>&1 && exit 0; sleep 1; done; exit 1'
Restart=on-failure
RestartSec=2s
Slice=session.slice

[Install]
# The graphical session, the same trigger as the bunker's: PAM's unlock
# happens at login auth, strictly before this target starts, and an ssh
# or serial login — which runs no PAM unlock — must not start this unit
# at all. A non-graphical login that started it would put a locked daemon
# on the bus, and the day's later graphical login could never register
# the unlocked one behind it.
WantedBy=graphical-session.target
"#;

/// The preset that turns the keyring adopt on for every account: the
/// preset file is the converged-enable shape (#54) — the converger
/// re-applies it on every boot, so the enablement is a converged fact
/// rather than a skel link nobody revisits.
pub(crate) const KEYRING_PRESET: &str = "enable kuma-keyring.service\n";

/// Two lint warnings' worth of build litter, swept before the verdict.
///
/// Installing packages leaves behind runtime state that a booted machine
/// makes for itself anyway: /run/cups, /run/dnf, /run/mdadm, /run/samba
/// and selinux-policy's scratch files, plus dnf5's own log in /var/log.
/// bootc's nonempty-run-tmp and var-log lints flag both, and both are
/// right. /run and /tmp are tmpfs on a running machine, so anything
/// baked into them is dead weight nothing will ever read, and a shipped
/// logfile is a record of the build host rather than of the machine.
///
/// rm's exit status cannot be the verdict here. podman holds two paths
/// inside /run open for the whole build: /run/secrets, and (because the
/// base's /etc/resolv.conf is a symlink into it)
/// /run/systemd/resolve/stub-resolv.conf. Deleting a live bind mount
/// fails busy no matter what the image wants. Neither survives as
/// content: what lands in the layer is an empty file, which is exactly
/// what "nonempty" means the lint does not count.
///
/// /var/log is the half kuma controls completely, so it is asserted
/// rather than hoped for: a logfile that outlives the sweep fails the
/// build instead of shipping.
pub(crate) const SWEEP: &str = r#"
RUN find /run /tmp -mindepth 1 -delete; \
    find /var/log -type f -delete; \
    ! find /var/log -type f | grep -q .
"#;

/// The setuid/setgid inventory, pinned. The floor is the published
/// image's own enumeration (45.0.1's /usr, 2026-11-07): the shadow
/// suite, mount, fusermount, pkexec, sudo, grub2-set-bootflag and the
/// dbus launch helper — the standard Fedora set, nothing that arrived
/// by surprise. Beyond the floor, deliberate additions: polkit's
/// agent helper (/usr/lib/polkit-1/polkit-agent-helper-1) — the first
/// path the gate caught in the wild, pulled by the old cosmic preset's
/// tree, the standard shim between a desktop's auth agent and the
/// polkit daemon that every graphical admin prompt rides — and nfs
/// mount's helper (/usr/bin/mount.nfs), the second catch, nfs-utils'
/// own bit in the minimal preset's tree. Both are the packages' bits,
/// not ours to drop: /usr/bin/mount is pinned for the same user-mount
/// class, and chmod-fighting a package inside the compose is brittle —
/// the next dnf update restores the bit and re-reds the gate on a
/// routine update. Presets whose trees never pull a pinned package
/// simply don't carry the file — the assertion is one-directional,
/// and their enumerations stay a subset of this list.
///
/// The file ships at /usr/lib/kuma/suid.golden beside the
/// declared flatpak list, so the image carries its own inventory; a
/// future doctor check reads it from the running machine.
///
/// The assertion is one-directional on purpose: a path in the image
/// that the golden does not name fails the compose (a package gained
/// the setuid bit — pin it deliberately or drop the bit), but a golden
/// path a preset's smaller package set does not carry is fine. Sorted
/// LC_ALL=C on both sides — comm's contract, and the check re-sorts
/// with the same locale rather than trusting the build's.
///
/// /usr/libexec/qemu-bridge-helper is pinned for declarations that
/// carry qemu-kvm: the setuid bit IS the unprivileged-bridge mechanism
/// (an unprivileged qemu attaches a bridge interface through it), so
/// the bit is deliberate, not an accident to strip. Presets without
/// qemu never ship the file; the one-directional contract above means
/// their enumerations simply don't name it.
pub(crate) const SUID_GOLDEN: &str = r#"/usr/bin/chage
/usr/bin/chfn
/usr/bin/chsh
/usr/bin/fusermount
/usr/bin/fusermount3
/usr/bin/gpasswd
/usr/bin/grub2-set-bootflag
/usr/bin/mount
/usr/bin/mount.nfs
/usr/bin/newgrp
/usr/bin/pam_timestamp_check
/usr/bin/passwd
/usr/bin/pkexec
/usr/bin/su
/usr/bin/sudo
/usr/bin/umount
/usr/bin/unix_chkpwd
/usr/lib/polkit-1/polkit-agent-helper-1
/usr/libexec/dbus-1/dbus-daemon-launch-helper
/usr/libexec/qemu-bridge-helper
"#;

pub(crate) const SUID_CHECK: &str = r#"
RUN found=$(find /usr -xdev -type f -perm /6000 | LC_ALL=C sort); \
    unexpected=$(printf '%s\n' "$found" | comm -13 /usr/lib/kuma/suid.golden -); \
    if [ -n "$unexpected" ]; then \
        printf '%s\n' "$unexpected" | sed 's/^/suid-golden: not pinned: /' >&2; \
        echo "suid-golden: a setuid/setgid path above is absent from the golden; pin it in blocks.rs (SUID_GOLDEN) deliberately or drop the bit" >&2; \
        exit 1; \
    fi; \
    printf 'suid-golden: every setuid/setgid file under /usr is pinned (%s paths)\n' "$(printf '%s' "$found" | grep -c .)"
"#;

/// bootc's own build-time check that the image is a valid bootable
/// container. It runs last, and its verdict is the build's verdict.
///
/// The wrapper exists for one upstream bug. bootc 1.16.7's var-tmpfiles
/// lint walks /usr/lib/tmpfiles.d and opens what it finds, and
/// tpm2-tss-fapi.conf points at securityfs:
///
///   z- /sys/kernel/security/ima/binary_runtime_measurements 0440 root tss - -
///
/// Inside a build that path is unreadable, so the lint aborts the whole
/// run with "Unexpected runtime error running lint var-tmpfiles" and no
/// image is produced. (Note the '-' on 'z-': that is tmpfiles' own
/// ignore-failures modifier, so systemd tolerates the very path the lint
/// will not. Same bailout as bootc-dev/bootc#1481, which hits it through
/// qemu-user instead of securityfs.) It reproduces on the unmodified
/// fedora-bootc:44 base, so nothing kuma builds can avoid it.
///
/// The insult on top: var-tmpfiles is a warning-level lint, so even
/// when it runs it cannot fail a build. Only its crash can.
///
/// Rather than pass --skip var-tmpfiles forever, which would quietly
/// retire the check the day upstream fixes this, tolerate exactly this
/// crash and nothing else: any other lint failure still fails the build
/// (verified against a fatal var-run), warnings still reach the log
/// either way, and once bootc stops crashing the first run simply
/// passes and the fallback goes cold on its own.
///
/// The output is held in a variable rather than a scratch file. A file
/// under /tmp was the obvious way to look at the lint's own stderr twice,
/// and it worked, but the lint reads /tmp while it runs: once the rest of
/// the litter was swept, the only thing left in the image was
/// /tmp/lint.err, and the check spent its last warning reporting itself.
/// Nothing on disk means nothing to notice and nothing to clean up.
pub(crate) const LINT: &str = r#"
RUN said=$(bootc container lint 2>&1); rc=$?; \
    printf '%s\n' "$said"; \
    if [ $rc -ne 0 ] && printf '%s' "$said" | grep -q 'var-tmpfiles: I/O error'; then \
        rc=0; bootc container lint --skip var-tmpfiles || rc=$?; \
    fi; \
    exit $rc
"#;

/// What an image leaves in /var, made to exist on every machine.
///
/// bootc copies an image's /var once, at install. A package that joins
/// in an update gets none of its folders there. rpm-ostree writes a
/// tmpfiles entry for each when it composes the base, and nothing did
/// that for what dnf adds after it, the packages somebody declares
/// included. bootc's lint already works out each missing entry, so its
/// own list is what ships.
///
/// The `:` makes systemd use the mode and owner only when it creates the
/// folder, so a machine's own changes last. Appended, never replaced:
/// an image built FROM a release already has that release's entries,
/// and the lint does not list those again.
///
/// The files go because tmpfiles entries cannot carry them. ldconfig and
/// appstream rebuild their caches. authselect's checksum only tells it
/// whether its profiles changed, and it writes a new one. dnf's repos
/// folder only counts how often it ran. A lint that
/// crashed lists nothing, and LINT is what decides about that.
pub(crate) const VAR_TMPFILES: &str = r#"
RUN rm -rf /var/cache/ldconfig/aux-cache /var/cache/swcatalog/cache/*.xb /var/lib/authselect/checksum /var/lib/dnf/repos; \
    bootc container lint --no-truncate 2>&1 | sed -nE \
        -e 's/^  (d \/var\/[^ ]+) ([0-7]+) ([^ ]+) ([^ ]+) - -$/\1 :\2 :\3 :\4 - -/p' \
        -e 's/^  (L \/var\/.*)$/\1/p' >> /usr/lib/tmpfiles.d/kuma-var.conf
"#;

/// The greeter session. The command is a wrapper, not the greeter
/// directly: see GREETER_SESSION for what it adds and why.
///
/// The tuigreet line stays as a comment — reverting to it is a comment
/// swap from a TTY, the recovery path when the graphical greeter cannot
/// log anyone in. Upgrades reach this file through /etc's ordinary
/// merge: an unmodified config takes the new default on upgrade, a
/// locally edited one keeps winning over the image (kuma doctor names
/// it; `sudo cp /usr/etc/greetd/config.toml /etc/greetd/config.toml`
/// takes the flip by hand).
pub(crate) const GREETD_CONFIG: &str = r#"[terminal]
vt = 1

[default_session]
# kuma-greeter: keep the tuigreet line as a commented fallback,
# reverting is a comment swap from a TTY
command = "/usr/libexec/kuma-greeter-session"
user = "greetd"
# command = "tuigreet --time --remember --greeting 'Welcome to kumaOS' --cmd niri-session"
# user = "greetd"
"#;

/// The greeter compositor's niri config, verbatim from kumaUI's
/// `greeter-niri.kdl` (pinned commit a795f43). Minimal on purpose: one
/// layer-shell window, no keybinds, no session wiring. The layout
/// block matches the shell wallpaper base, so greeter teardown into
/// session start never flashes black. Do not add keybinds here — this
/// niri exists to host the greeter, nothing else. Drift hazard: this
/// is a copy, not a build-time fetch; re-sync it on every kumaUI pin
/// bump that touches the file.
pub(crate) const GREETER_NIRI_KDL: &str = r##"// The greeter compositor config: the smallest niri that can host
// one greeter window. No keybinds, no gestures, no session wiring:
// greetd launches this niri on the test VT, niri launches
// kuma-greeter as its startup command, and GREETD_SOCK flows down
// through the environment. The hotkey overlay is noise on a login
// screen, so it never shows. Ctrl+Alt+F1 (or F3) still switches
// VTs, that is compositor-independent.
layout {
    // Matches the shell wallpaper base (0x11111B) and the session
    // config, so greeter teardown into session start never flashes.
    background-color "#11111B"
}
hotkey-overlay {
    skip-at-startup
}"##;

/// What greetd actually runs: niri hosting kuma-greeter, with the
/// greeter's cache pointed at a directory of its own. The greeter
/// renders the default wallpaper and theme (it cannot know the user
/// before login) and reads only image paths — the one thing it writes
/// is its cache (fontconfig plus Mesa's shader caches). The greetd
/// account's home is not a place the image guarantees is writable, and
/// /var/cache carries the var_t label xdm_t may not create under;
/// /var/lib/greetd is already xdm_var_lib_t, the type xdm_t owns. Its
/// cache directory under there (created at boot by
/// tmpfiles.d/kuma-greeter.conf, 0700 greetd) keeps the login screen
/// from ever fighting SELinux over a home it should not own.
/// Wallpaper, fonts and theme need nothing here: they read image paths.
///
/// The wrapper supervises instead of exec'ing, and this is a measured
/// fix, not a shape preference. greetd's contract (greetd/src/context.rs,
/// `start()`) gives the greeter session 5 seconds to exit on its own
/// after StartSession before it shoots it ("we give the greeter 5
/// seconds to prove itself well-behaved"); the session starts only when
/// the greeter process is gone. With `exec niri -- kuma-greeter` the
/// greeter process is niri, and niri double-forks its `--` child into a
/// transient scope without ever watching it — kuma-greeter exits
/// promptly, niri lingers forever, and every login paid greetd's full
/// 5-second patience plus its 1-second alarm tick (~6 s of journal
/// silence between PAM success and session start, reproduced on this
/// image). tuigreet-class greeters are fast because the greeter process
/// IS the session child. So the wrapper runs niri in the background,
/// runs kuma-greeter against its socket, and the moment the greeter
/// quits it SIGTERMs niri (measured: 0.9 s to a clean exit) and exits —
/// greetd sees a well-behaved greeter and starts the session at once.
pub(crate) const GREETER_SESSION: &str = r#"#!/usr/bin/env bash
export XDG_CACHE_HOME=/var/lib/greetd/cache

# The greeter chain's stderr — bash's own errors, niri's protocol
# errors, kuma-greeter's log lines — goes to VT1 and dies with the
# session, so the journal never sees why a login screen failed. One
# redirect at the top retargets the whole chain to the journal via
# logger: the journal is what the smoke's failure dump reads, it
# survives boots with timestamps, and no file permission can mute it
# (a log FILE can: /var/log is var_log_t, which xdm_t cannot write,
# and a 0700 greetd dir cannot be read back by the smoke's ssh user —
# both measured, Oct 04).
export RUST_LOG=info
# bash dies on SIGPIPE when a builtin writes a broken pipe: if the
# logger reader of this redirect ever stalls or dies, the wrapper's
# next echo kills the whole session silently — greetd reads that as
# "greeter exited without creating a session" and shoots a greeter
# that is mid-initialization (measured, Oct 04). The greeter itself
# is Rust and ignores SIGPIPE, which is why it outlived its wrapper.
trap '' PIPE
# A silent death needs a witness: TERM is what systemd sends before
# the cgroup goes, and if the wrapper is killed with the scope its
# last marker never lands. Log it and go.
trap 'echo >&2 "wrapper: SIGTERM at $((SECONDS - started))s"; exit 143' TERM
exec 2> >(exec logger -t kuma-greeter)

# The wrapper knows why the session ends: compositor death, socket
# timeout, or greeter exit with its status. Say so — three laps of a
# silent "greeter exited without creating a session" bought this.
echo >&2 "wrapper: greetd started the session (pid $$)"
# The machine's keymap, when one is named, rides as an appended stanza:
# niri merges includes positionally, so the assembled copy's last word
# wins — the same shape the session config gives its include. Assembled
# under XDG_RUNTIME_DIR because the pinned config is image content and
# this one is the greeter's own.
greeter_niri=/usr/share/kumaos/greeter-niri.kdl
if [ -f /etc/kuma/keymap.kdl ]; then
  greeter_niri="$XDG_RUNTIME_DIR/kuma-greeter-niri.kdl"
  cat /usr/share/kumaos/greeter-niri.kdl /etc/kuma/keymap.kdl > "$greeter_niri"
fi
niri -c "$greeter_niri" &
niri_pid=$!
started=$SECONDS
cleanup() { kill "$niri_pid" 2>/dev/null; }
trap cleanup EXIT

# niri prints its socket when ready; wait for the file rather than a
# fixed sleep, and bail if the compositor dies under us. The glob test
# is bash builtins only — an `ls | head` per hundred milliseconds forked
# two processes a beat, two hundred forks a boot, to learn what a `[ -S ]`
# answers for free. An unmatched glob names itself, and -S fails on it,
# which is the whole answer.
sock=""
for _ in $(seq 1 100); do
  for f in "$XDG_RUNTIME_DIR"/wayland-?; do
    if [ -S "$f" ]; then
      sock=$f
      break
    fi
  done
  [ -n "$sock" ] && break
  if ! kill -0 "$niri_pid" 2>/dev/null; then
    wait "$niri_pid"
    echo >&2 "wrapper: niri died after $((SECONDS - started))s (exit $?)"
    exit 1
  fi
  sleep 0.1
done
if [ -z "$sock" ]; then
  echo >&2 "wrapper: no wayland socket after 10s, niri still alive"
  exit 1
fi
echo >&2 "wrapper: wayland socket up after $((SECONDS - started))s"

# the greeter runs at info: trace was tried (Oct 04) chasing the silent
# rc=0 quit and proven counterproductive — its naga TRACE flood trips
# journald's 10000/30s burst and silently drops every later tagged line,
# wrapper markers included. The INFO-level run is the trustworthy one,
# and the quit turned out to be the smoke's display config, not the
# greeter (virtio-gpu-gl, measured Oct 05).
RUST_LOG=info WAYLAND_DISPLAY=${sock##*/} /usr/bin/kuma-greeter
rc=$?
echo >&2 "wrapper: greeter exited rc=$rc after $((SECONDS - started))s"
# the greeter only exits on success or crash: either way hand the
# session back to greetd immediately, don't make it wait out its
# 5-second patience on a compositor nobody is using
cleanup
trap - EXIT
wait "$niri_pid" 2>/dev/null
echo >&2 "wrapper: niri reaped (exit $?)"
exit $rc
"#;

/// A broken greeter cannot strand a boot: if kuma-greeter dies, greetd
/// exits with it, and this drop-in brings the unit back in two seconds.
/// TTY logins (getty) remain the always-there escape hatch regardless.
pub(crate) const GREETD_RESTART_DROPIN: &str = r#"# The greeter is the boot: without it a broken login screen strands a
# machine nobody can log into. getty remains available on the VTs.
[Service]
Restart=on-failure
RestartSec=2
"#;

/// The greeter's cache directory, created at boot before greetd runs
/// (sysv order: tmpfiles-setup precedes greetd in graphical.target).
/// See GREETER_SESSION for why the greeter cannot write a default
/// cache location.
pub(crate) const GREETER_TMPFILES: &str = "d /var/lib/greetd/cache 0700 greetd greetd -\n";

/// What starts a session, and where each greeter reads it from.
///
/// Shared with `liveiso`, which autologins its own throwaway account the
/// same way. Two copies of these strings means a session command can
/// change and break autologin in exactly one of the two places, and the
/// live one is the copy no CI boots.
pub(crate) const NIRI_SESSION: &str = "niri-session";
pub(crate) const GREETD_CONF: &str = "/etc/greetd/config.toml";

/// greetd's initial_session is exactly autologin semantics: straight
/// into the desktop at boot, greeter on logout.
pub(crate) fn initial_session(command: &str, user: &str) -> String {
    format!("\n[initial_session]\ncommand = \"{command}\"\nuser = \"{user}\"\n")
}

/// The one account that logs straight into the desktop, if any:
/// validate() refuses two across the whole declaration, so the pick is
/// unambiguous — the primary first, an additional account otherwise.
pub(crate) fn autologin_account(config: &Config) -> Option<&str> {
    if let Some(user) = &config.user {
        if user.autologin {
            return Some(&user.name);
        }
    }
    config.other_users.iter().find(|(_, a)| a.autologin).map(|(n, _)| n.as_str())
}

pub(crate) fn greetd_config(config: &Config) -> String {
    let mut out = GREETD_CONFIG.to_string();
    if let Some(name) = autologin_account(config) {
        out.push_str(&initial_session(NIRI_SESSION, name));
    }
    out
}

/// Desktop kernel args. The minimal base ships no auditd, so kernel audit
/// records spray onto the console; `quiet` keeps the console clean without
/// disabling auditing (records still reach the journal). `rhgb` hands the
/// console to plymouth: with it, encrypted machines get the themed splash
/// behind the LUKS prompt and plain machines a spinner instead of boot
/// text. Plymouth is installed unconditionally (base layer), but the
/// desktop is where a splash can be seen; headless keeps textual boots.
pub(crate) const DESKTOP_KARGS: &str = "kargs = [\"quiet\", \"rhgb\"]\n";

/// Declared flatpaks are baked into the image as a list; this oneshot
/// converges the machine to it on boot — to the machine's own
/// declaration where it names this axis, the baked list otherwise; see
/// FLATPAK_SYNC_SCRIPT. The declaration is atomic image content — only
/// the app installs are runtime state.
///
/// The retries cover the timer's Persistent=true catch-up, which fires on
/// resume before Wi-Fi is back — network-online.target only orders boot.
///
/// The low CPU/IO weights matter most on first boot, when every declared
/// app downloads at once while the user logs in for the first time: that
/// storm once starved COSMIC's panel (since removed) into a session
/// with no panel at all.
/// Convergence is background work; the session it converges for is not.
/// Permissions converge at boot and on an explicit `kuma sync`, and
/// deliberately not on the daily timer that carries installs. An install
/// arriving at a random hour is additive and idempotent; a permission
/// reverting at a random hour changes what a running app can reach, and
/// a Flatseal toggle silently flipping back the next afternoon is
/// indistinguishable from a bug. Boot-only buys a rule that fits in a
/// sentence: declared permissions are restored when you boot, and the
/// session in between is yours to experiment in, with `kuma diff` to
/// show the edit and `kuma capture` to keep it.
///
/// Ordered after the installer so an app that arrives this boot has its
/// permissions before it is first launched.
pub(crate) const FLATPAK_OVERRIDES_SERVICE: &str = "\
[Unit]
Description=Converge Flatpak permission overrides to the declaration
After=kuma-flatpak-sync.service

[Service]
Type=oneshot
ExecStart=/usr/bin/kuma flatpak-overrides --scope system

[Install]
WantedBy=multi-user.target
";

/// The user store's half. It runs as the account that owns the files
/// rather than as root reaching into a home, which is both rude and a
/// race against a running Flatseal.
pub(crate) const FLATPAK_OVERRIDES_USER_SERVICE: &str = "\
[Unit]
Description=Converge this account's Flatpak permission overrides

[Service]
Type=oneshot
ExecStart=/usr/bin/kuma flatpak-overrides --scope user

[Install]
WantedBy=default.target
";

pub(crate) const FLATPAK_SYNC_SERVICE: &str = r#"[Unit]
Description=Converge Flatpak applications to the declared list
Wants=network-online.target
# After the account exists: kuma-user-sync puts the installer's kuma.toml
# in its home on the first boot, and that file decides the list.
After=network-online.target kuma-user-sync.service
StartLimitIntervalSec=1h
StartLimitBurst=6

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-flatpak-sync
Restart=on-failure
RestartSec=2min
CPUWeight=25
IOWeight=25
# The converger's write surface is the flatpak system repo and its own
# state file; strict holds the rest of the tree while root runs a
# vendor's client against it.
NoNewPrivileges=yes
ProtectSystem=strict
PrivateTmp=yes
ReadWritePaths=/var/lib/flatpak /var/lib/kuma

[Install]
WantedBy=multi-user.target
"#;

/// Boot-only convergence goes stale on machines that stay up: a
/// two-week uptime means a two-week-old browser. Daily, with catch-up
/// for machines that were asleep at the appointed hour.
///
/// The name is load-bearing: the timer shipped enabled as
/// `kuma-flatpak-sync.timer`, and a machine updated into the gated daily
/// unit keeps that enabled timer and gains the gate with it, through the
/// `Unit=` line below retargeting what the timer fires.
pub(crate) const FLATPAK_SYNC_TIMER: &str = r#"[Unit]
Description=Daily Flatpak convergence

[Timer]
OnCalendar=daily
Persistent=true
RandomizedDelaySec=1h
Unit=kuma-flatpak-sync-daily.service

[Install]
WantedBy=timers.target
"#;

/// The unit the daily timer fires. Deliberately not the boot service:
/// the boot run is the convergence promise and never asks permission,
/// and `kuma sync` starts the boot unit for the same reason. Only the
/// timer's run passes the gate, whose skip marker its ExecStart
/// honours — and only the timer's run is `full`, the mode that carries
/// the currency passes: boot converges, the timer also keeps what the
/// declaration never named current.
pub(crate) const FLATPAK_SYNC_DAILY_SERVICE: &str = r#"[Unit]
Description=Daily Flatpak convergence, deferred on battery or a metered connection, forced past 72h
Wants=network-online.target
After=network-online.target
StartLimitIntervalSec=1h
StartLimitBurst=6

[Service]
Type=oneshot
# Each daily unit owns its marker directory: one shared path meant a
# gate's first act (rm -f) could erase the OTHER unit's skip decision
# mid-run — flatpak proceeding because brew's pre erased the marker
# brew's ExecStart was about to honor, and the reverse. The marker is
# passed explicitly on both sides (gate $3, sync $2) so the pair can
# never drift. The skip stamp is each unit's own too: with one between
# them, the first to be forced reset the other's 72 hours, and brew
# never ran on a machine that stayed metered. The last argument is the
# record a full sync leaves when it finishes.
RuntimeDirectory=kuma-converge-gate-flatpak
ExecStartPre=/usr/libexec/kuma-converge-gate /sys/class/power_supply /var/lib/kuma/flatpak-skipped /run/kuma-converge-gate-flatpak/skip /var/lib/kuma/flatpak-synced-full
ExecStart=/usr/libexec/kuma-flatpak-sync full /run/kuma-converge-gate-flatpak/skip
Restart=on-failure
RestartSec=2min
CPUWeight=25
IOWeight=25
# Measured on a real machine (2026-11-11): the daily's RSS driver is
# flathub's appstream re-pull and parse, 76M peak; an update-day with
# nothing pending peaked at 10M; an install-day (a 67M app) rode the
# same class. The High is ~7x the measured spike — soft, so a multi-GB
# delta day slows before it ever risks the hard line — and the Max
# holds the vendor client's worst day well clear of the session.
MemoryHigh=512M
MemoryMax=1G
# The converger's write surface is the flatpak system repo, its own
# state file, and the gate's marker directory; strict holds the rest
# of the tree while root runs a vendor's client against it. The same
# set as the boot unit's — the daily run's extra work (the --unused
# uninstall) writes inside the same two trees — with the marker dir
# named explicitly so the gate's write cannot depend on how
# RuntimeDirectory and ProtectSystem compose.
NoNewPrivileges=yes
ProtectSystem=strict
PrivateTmp=yes
ReadWritePaths=/var/lib/flatpak /var/lib/kuma /run/kuma-converge-gate-flatpak
"#;

/// Read-only btrfs snapshots of the declared subvolume, pruned to the
/// declared retention. The parameters are baked in by `snapshot_script`.
///
/// Two guards, both of which exit clean rather than fail: a target that
/// isn't btrfs, and a target that is btrfs but not a subvolume. The
/// declaration is one file across many machines, and a laptop laid out
/// with ext4 must not turn into a unit that fails on every timer tick.
///
/// `.snapshots` lives inside the target on purpose. It is a directory
/// holding nested subvolumes, and btrfs does not recurse into those when
/// it snapshots the parent, so the snapshots never contain each other.
///
/// It is traversable (0755) so that recovering a file is a file manager
/// and a copy rather than a root shell. That exposes nothing: a snapshot
/// preserves the permissions of everything inside it, so a home directory
/// that was 0700 in the live tree is still 0700 in every snapshot of it.
/// Only the timestamps in the listing become public.
pub(crate) const SNAPSHOT_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
target='{target}'
keep_recent={keep_recent}
keep_daily={keep_daily}
store="$target/.snapshots"

# -T, so the question is "what filesystem holds this path" rather than
# "what is mounted exactly here". A btrfs subvolume does not have to be a
# mount point: on a machine kuma installed, /var/home is a subvolume
# nested inside the deployment's /var, and the bare form prints nothing
# and sent this script home. Machines whose installer gave /var/home its
# own fstab entry answered either way, which is the only reason this ever
# looked like it worked. `kuma doctor` has always asked with -T; these
# two have to ask the same question or one of them is lying.
[ "$(findmnt -no FSTYPE -T "$target" 2>/dev/null || true)" = btrfs ] || exit 0
btrfs subvolume show "$target" >/dev/null 2>&1 || exit 0

install -d -m 0755 "$store"
snap="$store/$(date +%Y-%m-%dT%H%M%S)"

# The same second can start this unit twice: the timer's boot catch-up
# lands inside the second a hand starts it, and systemd runs a oneshot's
# second start the moment the first has finished. The snapshot named for
# this second then already exists, and creating it again fails the unit —
# which grades doctor's snapshot check fail over a race that lost
# nothing. One snapshot per second is what the name promises; the rerun
# has nothing to add.
if [ -e "$snap" ]; then exit 0; fi
btrfs subvolume snapshot -r "$target" "$snap" >/dev/null

# Newest first. Keep keep_recent whatever their age, then the newest
# survivor of each of keep_daily days the recent tier did not already
# cover, and delete the rest. Days the recent tier spans are marked seen
# without spending a daily slot, so keep_daily always buys that many
# *further* days back rather than being eaten by a busy afternoon. Only
# names this script writes are ever considered, let alone deleted.
mapfile -t all < <(find "$store" -mindepth 1 -maxdepth 1 -printf '%f\n' 2>/dev/null | grep -E '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{6}$' | sort -r)
declare -A day_seen=()
recent=0
days=0
for snap in "${all[@]}"; do
    day="${snap%%T*}"
    if [ "$recent" -lt "$keep_recent" ]; then
        recent=$((recent + 1))
        day_seen[$day]=1
        continue
    fi
    if [ -z "${day_seen[$day]:-}" ] && [ "$days" -lt "$keep_daily" ]; then
        day_seen[$day]=1
        days=$((days + 1))
        continue
    fi
    btrfs subvolume delete "$store/$snap" >/dev/null
done
"#;

/// Copy the newest local snapshot to the declared repository.
///
/// **Why it mounts the snapshot over the live path.** restic 0.19.1 has
/// no `--set-path` (checked against the package Fedora ships, not
/// assumed), and its default `--group-by` is `host,paths`. A snapshot
/// directory is named for the minute it was taken, so backing one up
/// directly would hand restic a different source path every night: no
/// parent snapshot would ever match, and every run would re-read every
/// byte of a 93 GB home to discover it already had it. Content
/// addressing means that costs no storage, only the whole disk read
/// nightly, which is the kind of waste that gets a backup turned off.
///
/// Mounting the snapshot over `target` in this unit's own mount
/// namespace fixes both halves at once. restic sees a stable path, so
/// parents match and the run is incremental; and the path it records is
/// the one the files actually live at, so a restore lands where it
/// belongs rather than under some staging directory. `PrivateMounts=yes`
/// keeps the bind inside the unit, so nothing on the running system sees
/// its home replaced by a read-only copy for the duration.
///
/// **Three guards that exit 0 rather than failing**, because each is a
/// machine that is not ready rather than a machine that is broken, and
/// one declaration describes many machines: no credential loaded yet, no
/// snapshot taken yet, and no repository at the far end. The last one is
/// deliberate rather than helpful: seeding 93 GB is `kuma backup --init`,
/// a thing somebody does on purpose while plugged in, not something a
/// timer decides to start on a train. Freshness is what escalates a
/// machine that stays in one of these states, which is why the stamp is
/// only written by a run that actually copied something.
pub(crate) const BACKUP_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
target='{target}'
store="$target/.snapshots"
stamp=/var/lib/kuma/backup-last

export RESTIC_REPOSITORY='{repo}'


if [ -z "${RESTIC_PASSWORD:-}${RESTIC_PASSWORD_FILE:-}" ]; then
    echo "no credential loaded: the declaration names one and this machine has not been given it"
    exit 0
fi

# `|| true` is load-bearing under `set -o pipefail`: with no snapshot
# yet, grep exits 1, the assignment inherits it, and `set -e` would kill
# the script one line above the guard written for exactly that case. The
# guard would have been unreachable on every machine it was for. `head`
# closing the pipe early can end `sort` the same way.
newest=$(find "$store" -mindepth 1 -maxdepth 1 -printf '%f\n' 2>/dev/null \
    | grep -E '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{6}$' | sort -r | head -1 || true)
if [ -z "$newest" ]; then
    echo "no snapshot in $store yet; nothing to copy"
    exit 0
fi

# restic keeps a cache of the repository's index and metadata, and treats
# being unable to open one as fatal rather than as a reason to go slower.
# A systemd system service has no HOME and no XDG_CACHE_HOME, so without
# this every run dies before it reaches the repository, saying "neither
# $XDG_CACHE_HOME nor $HOME are defined" from somewhere that reads like a
# network failure.
#
# /var/cache rather than a temporary directory, because the cache is why
# a second backup is quick: discarding it nightly means re-fetching the
# index to discover nothing changed. Below the guards above, because
# those need no repository and this needs root.
export RESTIC_CACHE_DIR=/var/cache/restic
install -d -m 0700 /var/cache/restic

# Bounded, because restic treats a missing bucket as a transient error
# and retries it with exponential backoff. Asking "is there a repository"
# of a machine that has not been seeded therefore takes minutes to answer
# "no", every night, and restic offers no flag to limit backend retries
# (--retry-lock is about locks; --stuck-request-timeout defaults to 5m).
#
# The two failures are told apart by what restic said rather than by an
# exit status, because a timeout looks identical either way. Both exit 0:
# one is a machine nobody has seeded and the other is a machine that
# cannot reach its repository right now, and neither is broken. Freshness
# is what escalates a machine that stays in either state.
probe=$(timeout 30 restic cat config 2>&1) || {
    if grep -qiE 'does not exist|is there a repository' <<<"$probe"; then
        echo "no repository at $RESTIC_REPOSITORY yet; seed it once with 'kuma backup --init'"
    elif grep -qiE 'wrong password|decrypt' <<<"$probe"; then
        # A credential that does not open the repository is a
        # misconfiguration, not a transient: the freshness net would
        # call it "stale" only after days, which is discovery at
        # restore time (#83's backup lane). Fail the unit and say so.
        echo "the repository at $RESTIC_REPOSITORY refused this machine's credential (wrong password?); fix the secret, do not wait for freshness to notice"
        exit 1
    else
        echo "cannot reach $RESTIC_REPOSITORY within 30s; nothing copied this run"
    fi
    exit 0
}

# Read-only already, being a btrfs snapshot; the bind is for the path,
# not for the permissions.
# Undone on the way out, and that matters outside this unit rather than
# inside it. Under PrivateMounts=yes the namespace dies with the service
# and takes the bind with it; run by hand, which is the obvious thing to
# try after "systemctl start kuma-snapshot.service" works, an untrapped
# bind leaves the live /var/home replaced by a read-only snapshot until
# the next reboot.
mount --bind "$store/$newest" "$target"
trap 'umount "$target" 2>/dev/null || true' EXIT

restic backup "$target"{extra_paths} \
    --tag kuma \
    --skip-if-unchanged \
    --exclude "$target/.snapshots" \
{excludes}
# Forget every run, prune weekly, and they are different costs. Forgetting
# drops snapshot references and is nearly free. Pruning walks the index and
# repacks pack files that expiry left mostly empty, which on a home
# directory over somebody's uplink can move gigabytes, and restic's own
# advice is to do it from time to time rather than after every backup.
# Retention still takes effect immediately either way; only the reclaiming
# waits.
#
# Timed off a stamp rather than a weekday, because a machine that is never
# on for the chosen day would never prune at all, and that is exactly the
# laptop this is for.
restic forget --tag kuma \
    --keep-daily {keep_daily} --keep-weekly {keep_weekly} --keep-monthly {keep_monthly}
# Before anything writes into it. The stamp below made the directory and
# the prune stamp above it did not, so a machine where /var/lib/kuma did
# not already exist would fail the unit after a backup that worked, which
# is the most expensive place to discover an ordering.
install -d -m 0755 /var/lib/kuma

pruned=/var/lib/kuma/backup-pruned
if [ ! -f "$pruned" ] || [ "$(( $(date -u +%s) - $(cat "$pruned" 2>/dev/null || echo 0) ))" -ge 604800 ]; then
    restic prune
    date -u +%s > "$pruned"
fi

# Epoch first because doctor parses it and this repo carries no date
# library; the readable form beside it is for whoever cats the file.
printf '%s %s\n' "$(date -u +%s)" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$stamp"
"#;

/// The curated excludes, which are additive rather than a default the
/// declaration replaces.
///
/// Every one is a tree this same file already rebuilds, so storing it
/// would be paying to keep a copy of something kuma can recreate from
/// six lines. `/home` is a symlink to `var/home`, which puts Homebrew's
/// entire prefix inside the snapshot target: `packages.brew` reconverges
/// it, so a naive copy would ship the largest rebuildable tree on the
/// machine offsite every night.
/// The one unrecoverable thing that lives outside the snapshot target.
/// Named here rather than spelled twice, since doctor reports on the
/// same path.
pub const NETWORK_CONNECTIONS: &str = "/etc/NetworkManager/system-connections";

pub(crate) const CURATED_EXCLUDES: &[&str] =
    &["/linuxbrew", "/*/.cache", "/*/.local/share/containers"];

/// Restart because a timer that fires on resume finds the network still
/// coming up, and `network-online.target` only orders boot. The start
/// limit is what keeps that from becoming an infinite retry against a
/// repository that is simply gone: six tries an hour, then stop and let
/// doctor's freshness line be the thing that says so.
///
/// The sandbox is sized to the script's settled write surface, nothing
/// wider: restic's cache (`RESTIC_CACHE_DIR=/var/cache/restic`, which
/// the script installs itself) and kuma's state dir (the freshness and
/// prune stamps). The reads the job exists for — /var/home, /etc, the
/// network — stay open, which is the honest limit of what sandboxing
/// buys a backup.
/// The measured shape behind these ceilings (2026-11-11, a real home:
/// 101G, 1.8M files, restic 0.19.1): cold full backup peaked at 7.75G,
/// the nightly incremental at 853M, a prune of the ~100G repo at 284M.
/// restic's RAM scales with the FILE COUNT of the source and the index
/// size of the repo, so the soft High sits just over the measured cold
/// peak — the one heavy day a ceiling must not throttle into an
/// all-day thrash — and the hard Max catches the leak, the runaway,
/// the repo state that answers for memory no run measured. On a
/// machine whose RAM cannot hold the cold peak, the kernel OOMs the
/// same job the cap would: the Max is inert where it cannot help and
/// real protection where it can.
pub(crate) fn backup_service(config: &Config) -> String {
    format!(
        "[Unit]\nDescription=Copy the newest snapshot to the declared repository\n\
         Wants=network-online.target\nAfter=network-online.target\n\
         After=kuma-snapshot.service\n\
         StartLimitIntervalSec=1h\nStartLimitBurst=6\n\n\
         [Service]\nType=oneshot\nExecStart=/usr/libexec/kuma-backup\n\
         EnvironmentFile=-/var/lib/kuma/secrets/{secret}.env\n\
         PrivateMounts=yes\n\
         NoNewPrivileges=yes\nProtectSystem=strict\nPrivateTmp=yes\n\
         ReadWritePaths=/var/lib/kuma /var/cache/restic\n\
         Restart=on-failure\nRestartSec=2min\nCPUWeight=25\nIOWeight=25\n\
         MemoryHigh=8G\nMemoryMax=12G\n\n\
         [Install]\nWantedBy=multi-user.target\n",
        secret = config.backup.secret,
    )
}

pub(crate) fn backup_timer(interval: &str) -> String {
    format!(
        "[Unit]\nDescription=Scheduled offsite backup\n\n[Timer]\nOnCalendar={interval}\nPersistent=true\nRandomizedDelaySec=1h\n\n[Install]\nWantedBy=timers.target\n"
    )
}

/// The script with this declaration's repository, retention and excludes
/// baked in. Validation has already restricted every substitution to a
/// conservative alphabet, and refused a repository with a password in it.
///
/// A declared `~/` means "in every home", which is the only reading that
/// works when the target holds more than one.
pub(crate) fn backup_script(config: &Config) -> String {
    let target = &config.snapshots.target;
    let mut excludes = String::new();
    // `$target` rather than the substituted path, so the script has one
    // definition of where it is looking and the line beside this one
    // (`--exclude "$target/.snapshots"`) is spelled the same way.
    for suffix in CURATED_EXCLUDES {
        excludes.push_str(&format!("    --exclude \"$target{suffix}\" \\\n"));
    }
    for path in &config.backup.exclude {
        let path = match path.strip_prefix("~/") {
            Some(rest) => format!("$target/*/{rest}"),
            None => path.clone(),
        };
        excludes.push_str(&format!("    --exclude \"{path}\" \\\n"));
    }
    // The last continuation has to go, or the blank line after it eats
    // the next command.
    let excludes = excludes.trim_end().trim_end_matches('\\').trim_end().to_string();
    // A second source path, so the one unrecoverable thing outside home
    // rides along when it is asked for. It changes restic's path group,
    // so the first run after switching this on has no parent and rescans
    // once; every run after that is incremental again.
    let extra_paths = if config.backup.network_connections {
        format!(" {NETWORK_CONNECTIONS}")
    } else {
        String::new()
    };
    BACKUP_SCRIPT
        .replace("{extra_paths}", &extra_paths)
        .replace("{target}", target)
        .replace("{repo}", &config.backup.repo)
        .replace("{excludes}", &excludes)
        .replace("{keep_daily}", &config.backup.keep_daily.to_string())
        .replace("{keep_weekly}", &config.backup.keep_weekly.to_string())
        .replace("{keep_monthly}", &config.backup.keep_monthly.to_string())
}

/// Put a home directory back on a machine that has just been installed.
///
/// **Why this is a first-boot unit and not part of `kuma install`.**
/// `/var/home` does not exist at install time. The image ships none;
/// `rpm-ostree-0-integration.conf` has tmpfiles create it every boot,
/// and `kuma-home-subvol` turns it into a btrfs subvolume with the right
/// SELinux label while it is still empty. Restoring during the install
/// would leave an ordinary directory with files in it, which is exactly
/// the state `kuma-home-subvol` steps back from, so the machine would
/// come up with no subvolume, no snapshots and nothing saying why.
///
/// So the install writes the request and the credential onto the target
/// the same way it writes the account, and this runs once, after the
/// subvolume exists and after the account it will own does.
///
/// **The request survives a failed restore, and is cleared only by one
/// that worked.** The first version cleared it first, reasoning that a
/// request outliving its own failure means a unit that re-runs forever.
/// That was wrong twice over. There is no `Restart=` here, so the loop
/// it guarded against cannot happen: what survival actually buys is one
/// attempt per boot. And the failure it caused is the worse one, because
/// a repository briefly unreachable at first boot would discard the
/// restore permanently and bring the machine up empty, with the data
/// still sitting safe somewhere nobody would think to look again.
///
/// A missing credential still clears it, because that is not a bad day,
/// it is a request nothing can ever satisfy.
pub(crate) const RESTORE_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
request=/var/lib/kuma/restore-request
secret=/var/lib/kuma/secrets/restore.env
# The snapshot an attempt has started writing.
begun=/var/lib/kuma/restore-begun
# There once any attempt has been made, even one that never reached the
# repository. The login screen comes up after it, so from then on the
# files here may be somebody's work, not only what the install left.
tried=/var/lib/kuma/restore-tried
# There only while restic is writing. Its time is when that started.
running=/var/lib/kuma/restore-running

# restic gives a file its full size first and its own time last, so one
# it did not finish looks whole and newer than the backup. A retry keeps
# newer files, so these are made old enough to be replaced. It has to
# happen before anybody can log in, while restic is what wrote them.
# .snapshots is read-only and not part of the restore.
settle() {
    [ -e "$running" ] || return 0
    find /var/home /etc/NetworkManager/system-connections \
        -path /var/home/.snapshots -prune -o \
        -type f -newer "$running" -exec touch -c -m -d @1 {} + \
        || echo "could not mark every unfinished file; some may be incomplete" >&2
    # Gone either way: left behind, the next boot would do this to files
    # somebody has changed since.
    rm -f "$running"
}

# The unit's ExecStopPost=, which runs even when this was killed.
if [ "${1:-}" = --settle ]; then
    settle
    exit 0
fi

[ -f "$request" ] || exit 0
# Still here only if the power went before ExecStopPost= could run.
settle
if [ ! -r "$secret" ]; then
    echo "a restore was requested and $secret is not there" >&2
    rm -f "$request"
    exit 1
fi

# Nothing is sourced here. The values arrive through the unit's
# EnvironmentFile=, and what this checks is that they arrived: an
# unparseable file leaves the variable unset, and `set -u` would
# otherwise abort with a message about a shell variable rather than
# about the file somebody wrote.
if [ -z "${RESTIC_REPOSITORY:-}" ]; then
    echo "$secret set no RESTIC_REPOSITORY that systemd could parse" >&2
    rm -f "$request"
    exit 1
fi

# Written down before anything below can fail and let somebody log in.
overwrite=if-newer
if [ ! -e "$tried" ] && [ ! -s "$begun" ]; then
    overwrite=always
fi
: > "$tried"
sync "$tried" /var/lib/kuma

# With no network at all, restic retries for a quarter of an hour, and
# the login screen waits for this. Somebody who has to log in to join
# their Wi-Fi would wait that long to be allowed to. So this waits under
# a minute, then leaves it to the next boot. 1 is NetworkManager for no
# network; anything else could still reach a repository, and so could an
# answer that cannot be read. One on a disk needs no network.
case "$RESTIC_REPOSITORY" in
    /* | local:*) ;;
    *)
        tries=0
        while [ "$(busctl get-property org.freedesktop.NetworkManager \
            /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Connectivity \
            2>/dev/null)" = "u 1" ]; do
            tries=$((tries + 1))
            if [ "$tries" -gt 15 ]; then
                echo "no network, so nothing was restored; connect, then restart to try again" >&2
                exit 1
            fi
            sleep 3
        done
        ;;
esac

# Same reason as the converger: a unit has no HOME, and restic will not
# start without somewhere to cache.
export RESTIC_CACHE_DIR=/var/cache/restic
install -d -m 0700 /var/cache/restic

# Both paths the converger stores, not just home. Backing up the network
# connections and then not restoring them defeats the only reason that
# knob exists, and it defeats it silently: the machine comes up, the
# files are all there, and the one thing nothing else can recreate is
# missing. Naming a path the snapshot does not hold restores nothing and
# is not an error, so this is safe when the knob was off.
#
# --tag kuma so a repository somebody also uses by hand cannot hand this
# machine a snapshot kuma never made.
#
# The first attempt replaces what is there, which is what the install
# left. Any later one keeps anything newer than the backup: somebody may
# have been working here since. Replacing it put a day's work back to
# the backup's copy, after a first boot with no network, and on every
# boot where restic restored everything and still failed.
#
# Once one has started writing, a retry also uses the same snapshot. By
# then, the latest one could be a backup of this half restored home.
#
# Several computers can share a repository, and its latest snapshot can
# be any of theirs. So: the one named at install, or the only one there,
# or the one this machine is named after. Never a guess, which would put
# somebody else's files here.
if [ ! -s "$begun" ]; then
    wanted=$(sed -n 's/^host=//p' "$request" | head -n 1)
    hosts=$(restic snapshots --tag kuma --json \
        | grep -oE '"hostname":"[^"]*"' | cut -d'"' -f4 | sort -u) || true
    if [ -z "$hosts" ]; then
        echo "cannot find a kuma snapshot in $RESTIC_REPOSITORY; trying again at the next boot" >&2
        exit 1
    fi
    if [ -n "$wanted" ]; then
        host=$wanted
    elif [ "$(wc -l <<< "$hosts")" -eq 1 ]; then
        host=$hosts
    else
        host=$(uname -n)
    fi
    if ! grep -qxF -- "$host" <<< "$hosts"; then
        echo "nothing was restored: no backup here is from $host, only from: ${hosts//$'\n'/, }" >&2
        echo "choose one with: echo host=NAME | sudo tee $request, then restart" >&2
        exit 1
    fi
    snapshot=$(restic snapshots latest --tag kuma --host "$host" --json \
        | grep -oE '"id":"[0-9a-f]{64}"' | tail -1 | cut -d'"' -f4) || true
    if [ -z "$snapshot" ]; then
        echo "cannot find a kuma snapshot in $RESTIC_REPOSITORY; trying again at the next boot" >&2
        exit 1
    fi
    echo "$snapshot" > "$begun"
fi
snapshot=$(cat "$begun")
: > "$running"
sync "$begun" "$running" /var/lib/kuma
echo "restoring /var/home from $RESTIC_REPOSITORY, snapshot ${snapshot:0:8}"
restic restore "$snapshot" --target / --overwrite "$overwrite" \
    --include /var/home \
    --include /etc/NetworkManager/system-connections

# Only now. Everything above can fail on a bad day (a repository that is
# briefly unreachable, a link that drops), and a bad day must cost a
# retry at the next boot rather than the data.
rm -f "$request" "$running" "$begun" "$tried"
echo "restore finished"
"#;

/// Ordered behind the units that have to have run first, and
/// conditioned on the request file so that every other boot skips it
/// without a unit that failed. systemd checks that condition only after
/// the units in After=, and the login screen waits for this one. So
/// nothing slow belongs in After=: network-online.target there held up
/// every login screen, even with nothing to restore.
pub(crate) const RESTORE_SERVICE: &str = r#"[Unit]
Description=Restore this machine's home directory from the declared repository
ConditionPathExists=/var/lib/kuma/restore-request
After=NetworkManager.service
After=kuma-home-subvol.service kuma-user-sync.service
Before=greetd.service

[Service]
Type=oneshot
# systemd PARSES this; it never executes it. The script used to source
# the same file, which ran whatever was on a right-hand side as root on
# first boot, on a file concepts.md tells people to carry on the stick
# beside the ISO. The backup timer beside this one already read it this
# way, so the two halves of one file now agree.
#
# `-` so a missing file is not a unit failure: the script checks for it
# and says so in words, which is the better message.
EnvironmentFile=-/var/lib/kuma/secrets/restore.env
# Only a restore waits for the network, for up to a minute. With `-` it
# still runs if there is none, and its script says what went wrong.
ExecStartPre=-/usr/bin/nm-online -s -q -t 60
ExecStart=/usr/libexec/kuma-restore
# greetd waits for this as well, so nobody has logged in yet.
ExecStopPost=/usr/libexec/kuma-restore --settle
TimeoutStartSec=infinity
# The sandbox tightens to the paths the script writes — the cache restic
# demands, the home it restores, the NetworkManager connections the
# snapshot carries (the converger backs them up for this moment), and the
# request file it clears when the restore held. Beside them, the PARENT
# directories of everything the snapshot stores: restic's restore walks
# the tree from the root applying each directory's stored ownership on
# the way down — /var, /etc and /etc/NetworkManager included, and a
# chown it cannot perform counts toward its exit code. Under a strict
# sandbox those parents are read-only, so restic restored every file and
# still exited 1, the script died on set -e before it could clear the
# request, and a fully restored machine re-restored on every boot and
# carried a failed unit forever (the dead-disk lap's red of Nov 10, run
# 42909478602). The ownership being applied is the machine's own, so
# granting the parents is a no-op on a converged system — and the one
# thing a restore may not strand is the request.
# Everything else on the machine stays read-only while root runs it.
NoNewPrivileges=yes
ProtectSystem=strict
PrivateTmp=yes
ReadWritePaths=/var/lib/kuma /var/home /var/cache/restic /etc/NetworkManager/system-connections /etc/NetworkManager /etc /var

[Install]
WantedBy=multi-user.target
"#;

pub(crate) const SNAPSHOT_SERVICE: &str = r#"[Unit]
Description=Snapshot the declared btrfs subvolume

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-snapshot
CPUWeight=25
IOWeight=25

[Install]
WantedBy=multi-user.target
"#;

/// Persistent so a laptop that was asleep at the appointed hour still
/// gets its snapshot, and jittered so a fleet doesn't stampede a shared
/// disk at the top of the hour.
pub(crate) fn snapshot_timer(interval: &str) -> String {
    format!(
        "[Unit]\nDescription=Scheduled btrfs snapshots\n\n[Timer]\nOnCalendar={interval}\nPersistent=true\nRandomizedDelaySec=5m\n\n[Install]\nWantedBy=timers.target\n"
    )
}

/// The script with this declaration's retention baked in. Validation has
/// already restricted every substitution to a conservative alphabet.
pub(crate) fn snapshot_script(config: &Config) -> String {
    SNAPSHOT_SCRIPT
        .replace("{target}", &config.snapshots.target)
        .replace("{keep_recent}", &config.snapshots.keep_recent.to_string())
        .replace("{keep_daily}", &config.snapshots.keep_daily.to_string())
}

/// Toggle screen recording: wf-recorder to ~/Videos, notifications on
/// both edges. SIGINT lets wf-recorder finalize the file properly.
pub(crate) const RECORD_SCRIPT: &str = r#"#!/usr/bin/bash
set -u
if pgrep -x wf-recorder >/dev/null; then
    pkill -INT -x wf-recorder
    notify-send "Recording stopped" "Saved in ~/Videos"
else
    dir="$HOME/Videos"
    mkdir -p "$dir"
    f="$dir/recording-$(date +%Y%m%d-%H%M%S).mp4"
    notify-send "Recording started" "Mod+Alt+R stops it."
    exec wf-recorder -f "$f"
fi
"#;

/// Convergence, not just installation: an app the declaration installed
/// and no longer names is removed, so deleting a line in kuma.toml has
/// the same authority as adding one. That authority covers applications;
/// the unused-runtime prune is the one exception and says so where it is
/// argued below.
///
/// Authority is tracked explicitly, in a state file of what the
/// declaration installed, exactly as the brew sync does — and for the
/// same reason, now that scope can no longer stand in for it. This once
/// removed every undeclared *system* app, reading `--system` as "kuma
/// put it here" and `--user` as "the owner did". That proxy held only
/// while nothing else installed system-wide, and a Flatpak store breaks
/// it: Bazaar's flatpak build talks to the system installation through
/// SystemHelper, so apps a person deliberately installed looked exactly
/// like drift and were silently uninstalled hours later. Convergence now
/// takes back only what it gave. Everything else on the machine is the
/// owner's, and `kuma capture` offers to write it down.
///
/// The uninstall tolerates failure because the state file can name an
/// app the owner already removed by hand, which is not an error.
///
/// **The prune reaches past the declaration, and this is the sentence
/// saying so.** `flatpak uninstall --unused` removes any runtime no
/// installed app needs, including one somebody installed on purpose. It
/// is kept because a runtime nothing references is dead weight of the
/// kind an image-based system exists to avoid, and because a runtime is
/// infrastructure rather than a choice: reinstalling one is a download,
/// not a decision. It runs in `full` mode only — the daily, gated run —
/// because keeping the machine current is the timer's question, not the
/// boot's. The brew converger makes the same trade, and its own script
/// comment admits it; the convergence claim above is true of
/// applications, which is what it was written about.
///
/// Membership and currency are different questions, and only the first
/// belongs to the declaration. Convergence decides what exists; the
/// update decides how old it is, and it is deliberately unscoped — an
/// app the owner installed through the store is theirs to keep, but
/// leaving it to rot is not respect, it is an unpatched browser. The
/// same call covers runtimes, which the declared install reaches only
/// when a declared app happens to demand a newer one. Unscoped or not,
/// currency is the daily run's mode, so it waits for the gate the way
/// every other update does.
///
/// Ordering is load-bearing. The state file is written before the
/// update, so a failed update (a flaky network, one broken remote)
/// cannot leave authority tracking behind and silently strand a removal
/// until the next successful run. Pruning comes last so the runtimes the
/// update orphans go in the same pass.
///
/// Both download paths retry without static deltas, because a remote can
/// serve a delta this machine refuses. ostree caps how large a
/// decompressed delta part may be, the cap is computed per machine, and
/// a delta over it fails byte-identically on every retry: Flathub's
/// Firefox did exactly this and the unit failed six times before systemd
/// stopped trying. Retrying is what the whole download is for. It costs
/// bandwidth on the path that already failed and nothing anywhere else,
/// since the second pass sees only what is still pending.
///
/// The retry belongs on the install too, not just the update. `xargs`
/// exits 123 when the command it ran failed, which is the status that
/// failure wore, and `--or-update` means the declared-install pass is
/// where an app already present gets its new version. Fixing only the
/// update line would have left the failure exactly where it was.
pub(crate) const FLATPAK_SYNC_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
# The daily timer's unit runs the gate as its ExecStartPre; when the gate
# decided to skip, it left the marker, and this run ends green having
# done nothing. The boot unit and `kuma sync` never run the gate, and
# the marker lives in a runtime directory systemd removes when the daily
# unit deactivates, so for every other caller it does not exist: the
# gate is the timer's, never the verb's. The marker is $2 because it is
# per-unit — flatpak and brew each have a daily timer, and one shared
# rm -f could erase the other's skip decision mid-run.
marker=${2:-/run/kuma-converge-gate/skip}
if [ -e "$marker" ]; then
    exit 0
fi
# The offline boot, made cheap: network-online.target proves
# NetworkManager finished, not that the internet is reachable, and a
# boot into a captive portal or downed Wi-Fi used to spend all six
# retries doing real vendor work against a dead network — kuma, the
# flatpak client, and their error output every two minutes. The read
# is NM's own connectivity verdict (4 is full; portal and limited are
# exactly the states a flatpak install cannot survive), so a retry now
# costs one busctl read instead of a flail, and the retry ladder keeps
# its real job: converging a machine whose network arrives a few
# minutes after boot. An unreadable answer proceeds — this script
# converges the declaration, the machine's contract, and a missing
# verdict is not permission to skip it; the daily gate's opposite rule
# (defer on a bad guess) governs currency, which is a different
# promise.
connectivity=$(busctl get-property org.freedesktop.NetworkManager \
    /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Connectivity 2>/dev/null \
    | tr -dc '0-9' || true)
if [ -n "$connectivity" ] && [ "$connectivity" != 4 ]; then
    echo "NetworkManager reports connectivity ${connectivity}, not full; waiting for a retry"
    exit 1
fi
# The authority question, answered by the CLI the same way a human asks
# it: the machine's own declaration when it names this axis — empty
# included — the image's baked list otherwise. The baked file this
# script used to read directly is the declaration of last resort now,
# and the CLI is where the ruling lives; a script that parsed TOML
# itself would be a second authority to keep in step. A CLI failure
# fails the run rather than converging to a list nothing vouched for:
# converging faithfully to the wrong authority is the nano incident.
declared=$(mktemp)
stores=$(mktemp)
trap 'rm -f "$declared" "$stores"' EXIT
/usr/bin/kuma sync --print-flatpaks > "$declared"
# The stores this system was built with: the image carries each one's
# file in /etc/flatpak/remotes.d (Flathub, Orchard, and the ones its
# kuma.toml names), so a store arrives with a build, which asks for a
# password, never with the account's own file at boot. A store set up
# any other way, by hand or by an image that no longer carries it, isn't
# one kuma installs from. An app from a store that isn't here waits.
for file in /etc/flatpak/remotes.d/*.flatpakrepo; do
    [ -e "$file" ] && basename "$file" .flatpakrepo
done > "$stores"
state=/var/lib/kuma/flatpaks-installed
mkdir -p /var/lib/kuma
[ -f "$state" ] || : > "$state"

# Two questions, two answers. CONVERGENCE is the declaration's question —
# what is named exists, what kuma installed and the declaration dropped
# is gone — and it runs for every caller, because it is the promise.
# CURRENCY is everything past that — updating ad-hoc applications,
# pruning unused runtimes — and it runs only in `full` mode, which is
# the daily unit's. A boot that finds the machine matching its
# declaration spawns nothing, calls no vendor, and pays no network
# until the declaration changes; the daily run is where ad-hoc
# applications get kept current, behind the gate, on the schedule the
# docs promise them.
install_declared() {
    # -d '\n': the parse is positional regardless of content. The list
    # is charset-validated upstream (validate_name rejects spaces,
    # quotes, dashes) so plain xargs is safe today, but that safety
    # lives one refactor away — a list that skips validation would
    # otherwise revert xargs to whitespace and quote splitting
    # silently. One entry per line is the contract the CLI prints;
    # this is the boundary saying so.
    #
    # One install per store: a bare line is a Flathub app, `remote:app`
    # one from that store, if this system has it. awk, not grep: it
    # exits 0 when nothing matches, and it compares the store's name as
    # a string. Every store gets its try, and any failure is the
    # answer: the caller's `||` turns set -e off in here, so without
    # rc a failed Flathub install would read as converged.
    local remote rc=0
    awk -F: 'NF == 1' "$declared" \
        | xargs -r -d '\n' flatpak install --system --assumeyes --noninteractive --or-update "$@" flathub \
        || rc=1
    while read -r remote; do
        awk -F: -v r="$remote" '$1 == r { print $2 }' "$declared" \
            | xargs -r -d '\n' flatpak install --system --assumeyes --noninteractive --or-update "$@" "$remote" \
            || rc=1
    done < <(reachable | awk -F: 'NF > 1 { print $1 }' | sort -u)
    return "$rc"
}
# The list without the apps of a store this system doesn't have yet.
# The state file records it, so those apps don't make every boot
# converge, and the first run after their store arrives installs them.
reachable() {
    awk -F: 'FILENAME == ARGV[1] { have[$1]; next } NF == 1 || $1 in have' "$stores" "$declared"
}
# The app ids alone. Flatpak lists apps by id, so the uninstall compares
# ids: an app moved from one store to another is still declared.
ids() {
    sed 's/^[^:]*://' "$1" | sort -u
}
converge() {
    install_declared || install_declared --no-static-deltas
    # One uninstall invocation for everything the declaration dropped:
    # per-app calls each paid a full vendor round trip, and a
    # declaration that dropped a fleet paid a fleet of them. comm
    # reads the installed names minus the declared ones; xargs -r
    # skips the empty case (a declaration that dropped nothing).
    comm -23 <(ids "$state") <(ids "$declared") \
        | xargs -r -d '\n' flatpak uninstall --system --assumeyes --noninteractive || true
    reachable > "$state"
}
# The state file is written only by a run that finished, so equal lists
# mean the last run converged and this one has nothing to do. An
# unequal pair is either a declaration that changed or a run that
# died; both are what converging is for.
if ! cmp -s <(reachable) "$state"; then
    converge
fi
if [ "${1:-}" = full ]; then
    flatpak update --system --assumeyes --noninteractive \
        || flatpak update --system --assumeyes --noninteractive --no-static-deltas
    flatpak uninstall --system --unused --assumeyes --noninteractive
    touch /var/lib/kuma/flatpak-synced-full
fi
# Last, so only a run that did everything leaves it: doctor reads its
# time, and the gate reads the full one's.
touch /var/lib/kuma/flatpak-synced
"#;

/// The daily timer's gate. Decides whether NOW is a time the machine
/// should converge, by two reads: the battery's own sysfs files and
/// NetworkManager's Metered property. It runs as the ExecStartPre of
/// the daily units the timers trigger — never of the boot units, and
/// never of `kuma sync`, which starts the boot unit. The decision needs
/// live power and network state, which is why it is not in the timer:
/// the service is also where the retries already live.
///
/// Skipping is a decision, not a failure, so a skip is answered green:
/// the gate appends the reason to the stamp (`kuma doctor` grades it as
/// information), leaves the skip marker its unit's ExecStart checks, and
/// exits 0. A proceed clears stale skips, because convergence is about
/// to happen.
///
/// The battery threshold is kuma's own, not a knob: 20%, where uupd's
/// measurement settled too. A declaration key would be promise surface
/// for a number nobody asked to change.
///
/// Deferral has a ceiling, by the same logic. A deferral is a decision
/// about now — low battery, a metered line — and none of those reasons
/// ages into an excuse, so a deferral older than 72 hours runs anyway
/// until a full sync finishes: the stamp's oldest line is how long
/// deferral has been true, since every deferral adds its own and only a
/// finished full sync answers them. Deciding to run answers nothing,
/// because the run can fail, and the unit's retry comes back through
/// here. Without the cap, a laptop that lives in a
/// bag or on a hotspot converges never, and the failure is silent —
/// the browser stops updating while the timer stays green. The 72 is
/// kuma's own, like the 20: three daily skips is the shape of
/// "parked", not a knob anyone asked to turn.
///
/// `<sysfs> <stamp> <marker> <full-sync record>`, all required: the last
/// three are each unit's own, and a default would be a path to share.
pub(crate) const CONVERGE_GATE_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
sysfs=$1
stamp=$2
marker=$3
synced=$4
mkdir -p "$(dirname "$marker")"
rm -f "$marker"

# A full sync that finished after the last deferral answered them all. A
# record from the future is a clock that was wrong when it was written,
# and believing it would clear every deferral until that date.
now_epoch=$(date -u +%s)
if [ "$synced" -nt "$stamp" ] \
    && [ "$(stat -L -c %Y "$synced" 2>/dev/null || echo "$now_epoch")" -le "$now_epoch" ]; then
    rm -f "$stamp"
fi

reasons=""
for supply in "$sysfs"/*/; do
    [ "$(cat "${supply}type" 2>/dev/null)" = "Battery" ] || continue
    status=$(cat "${supply}status" 2>/dev/null || true)
    capacity=$(cat "${supply}capacity" 2>/dev/null || echo 100)
    # A machine is on battery when a battery is discharging, and its
    # charge is that battery's own reading. Charging, full and absent
    # supplies all mean the wall is there.
    if [ "$status" = "Discharging" ] && [ "$capacity" -lt 20 ]; then
        reasons="on battery (${capacity}%)"
        break
    fi
done

# NetworkManager's own property, not a desktop setting: kuma is
# desktop-agnostic and NM is on every kuma image, so the same GNOME
# toggle that pauses uupd pauses this, and niri machines get it for
# free. 1 and 3 are "yes" and "guessed yes". A failed read or an
# unknown answers no: the gate may starve a run on a bad guess, but not
# on a missing answer.
metered=$(busctl get-property org.freedesktop.NetworkManager \
    /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Metered 2>/dev/null \
    | tr -dc '0-9' || true)
case "$metered" in
    1 | 3) reasons="${reasons:+$reasons; }on a metered connection" ;;
esac

if [ -n "$reasons" ]; then
    # The cap. A deferral is a decision about NOW — the battery is low,
    # the connection is metered — and none of those reasons ages into an
    # excuse: a machine parked on battery for a week would otherwise
    # never converge again, and a browser that silently stops updating
    # is the failure doctor exists to name. The stamp's oldest line is
    # how long deferral has been true, because every deferral adds its
    # own and a finished full sync clears them. Past 72 hours currency
    # is worth more than the battery the deferral saves, and the run
    # happens, with its retries, until one finishes. 72 is kuma's own,
    # like the battery threshold: three daily skips is the shape of
    # "parked", not a knob anyone asked to turn.
    force=false
    if [ -s "$stamp" ]; then
        # An unreadable or malformed stamp defers: the gate may starve
        # a run on a bad guess, never force one on a missing answer.
        oldest=$(head -n 1 "$stamp" | cut -d' ' -f1)
        oldest_epoch=$(date -u -d "$oldest" +%s 2>/dev/null || true)
        if [ -n "$oldest_epoch" ] \
            && [ $((now_epoch - oldest_epoch)) -ge 259200 ]; then
            force=true
        fi
    fi
    if [ "$force" = true ]; then
        # The stamp stays: the sync has not happened yet, and a retry
        # after a failed one has to be forced as well.
        echo "running despite ${reasons}: deferred past 72h"
        exit 0
    fi
    mkdir -p "$(dirname "$stamp")"
    echo "$(date -u '+%Y-%m-%dT%H:%M:%SZ') ${reasons}" >> "$stamp"
    : > "$marker"
fi
"#;

/// Doctor prints a `remote-add` for the same address, so a move here
/// must not leave it sending people somewhere the image disagrees with.
pub const FLATHUB_URL: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

/// Flathub's remote file, kept in the repository rather than downloaded
/// at build time. On 2026-12-04 dl.flathub.org answered this one file
/// with a redirect to itself, and every image build failed while the
/// rest of Flathub worked. It is a 4 KB file that changes when Flathub's
/// signing key does. The key expires on [`FLATHUB_KEY_EXPIRES`]; a test
/// starts failing well before then, which is the cue to fetch the file
/// again from [`FLATHUB_URL`] and check its key against flathub.gpg.
pub(crate) const FLATHUB_REPO: &str = include_str!("../../assets/flathub/flathub.flatpakrepo");

/// When the signing key in [`FLATHUB_REPO`] expires, as `gpg --show-keys`
/// prints it. Move it with the file. Only the test that watches the
/// date reads it.
#[cfg(test)]
pub(crate) const FLATHUB_KEY_EXPIRES: &str = "2027-06-14";

/// Orchard's hosted store, built in beside Flathub so `orchard-rocks:`
/// apps need no store of their own in kuma.toml. It's an OCI registry
/// with no signing key: Flatpak trusts it over TLS, which SECURITY.md
/// says. The name is the one Orchard's own README uses, because the
/// Orchard app claims `orchard` for the store it runs locally.
pub(crate) const ORCHARD_REPO: &str =
    include_str!("../../assets/orchard/orchard-rocks.flatpakrepo");

/// `kuma vm` passes the host's timezone over qemu's fw_cfg channel
/// (bootc-image-builder silently ignores [customizations.timezone] for
/// qcow2 builds). This service adopts it at boot; on real hardware the
/// fw_cfg key doesn't exist and the service is a no-op.
pub(crate) const VM_TZ_SERVICE: &str = r#"[Unit]
Description=Adopt the host timezone passed by kuma vm
Before=systemd-user-sessions.service

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-vm-timezone

[Install]
WantedBy=multi-user.target
"#;

pub(crate) const VM_TZ_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
modprobe -q qemu_fw_cfg 2>/dev/null || exit 0
raw=/sys/firmware/qemu_fw_cfg/by_name/opt/org.kuma.tz/raw
[ -r "$raw" ] || exit 0
tz=$(tr -d '\0' < "$raw")
[ -e "/usr/share/zoneinfo/$tz" ] || exit 0
ln -sfn "../usr/share/zoneinfo/$tz" /etc/localtime
"#;

/// Makes `/var/home` a btrfs subvolume while it is still empty, which is
/// the only window there is.
///
/// `[snapshots]` takes a btrfs snapshot, and a snapshot is of a
/// subvolume. On a machine kuma installed, `/var/home` was an ordinary
/// directory inside the deployment's `/var`: the snapshot script exits 0
/// on a target it cannot snapshot, so the unit succeeded, the timer
/// stayed active, and the machine reported itself healthy while taking
/// nothing, forever. Anaconda-installed machines were never affected,
/// which is how it went unnoticed.
///
/// At boot rather than at install, for two reasons that only showed up
/// by trying the install first. The image ships no `/var/home`, since
/// `rpm-ostree-0-integration.conf` has tmpfiles create it on every boot,
/// so at install time there is nothing to replace. And the directory
/// tmpfiles creates already carries the right SELinux label, which a
/// subvolume made by the installer would have to name for itself.
///
/// Empty is the whole of the safety. Moving home directories is not
/// something a boot-time unit may do, so a machine that already has one
/// is left exactly as it is and `kuma doctor` reports it instead.
pub(crate) const HOME_SUBVOL_SERVICE: &str = r#"[Unit]
Description=Give /var/home its own btrfs subvolume while it is empty
ConditionPathExists=/run/ostree-booted
# The same slot systemd-tmpfiles-setup runs in, one step later, and the
# reason is a race that took two intermittent failures to see as one.
#
# Making /var/home a subvolume means `rmdir` then `btrfs subvolume
# create`, and between those two commands the directory does not exist.
# Twenty five units on a desktop image carry ProtectHome, which makes
# systemd mount something over /var/home before the service starts, so
# the window has two losers. If this converger wins it, firewalld starts
# into a missing directory and dies with 226/NAMESPACE. If the sandboxed
# unit wins it, the mount pins the directory, `rmdir` fails with EBUSY,
# this unit dies under set -e, and /var/home stays an ordinary directory
# forever, which costs [snapshots] everything and says nothing.
#
# Listing those units in Before= was the first attempt and it was the
# wrong shape: they do not write to /var/home, systemd merely binds it
# for them, and there are twenty five of them and counting. Running
# before sysinit.target closes the window against all of them at once,
# including systemd-resolved, -timesyncd and -userdbd, which start too
# early for any multi-user.target ordering to matter.
DefaultDependencies=no
RequiresMountsFor=/var
After=systemd-tmpfiles-setup.service
Before=sysinit.target
Conflicts=shutdown.target
Before=shutdown.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/libexec/kuma-home-subvol

[Install]
WantedBy=sysinit.target
"#;

pub(crate) const HOME_SUBVOL_SCRIPT: &str = r#"#!/usr/bin/bash
# Generated by kuma. Takes the target as an argument so the branch that
# does the work is reachable in a test: on a converged machine it
# returns at the second line forever.
set -euo pipefail
target=${1:-/var/home}

# Every exit says why. Declining is the common case and the right one on
# every boot after the first, but it is also what a missed first boot
# looks like, and those were indistinguishable while both were a silent
# exit 0: the unit succeeds, the machine boots healthy, and the only
# evidence is an inode nobody looks at.
say() { echo "kuma-home-subvol: $*"; }

# Which command died, not just that one did. This unit fails on a small
# fraction of first boots, leaving /var/home an ordinary directory
# forever, and until this trap existed the only trace was `systemctl
# is-failed` saying "failed": the work below is four commands and
# `set -e` names none of them. Costs nothing on the boots that succeed.
trap 'say "FAILED at line $LINENO running: $BASH_COMMAND"' ERR

[ -d "$target" ] || { say "$target does not exist yet; nothing to do"; exit 0; }

# head -1 because findmnt prints a line per mount when something is
# stacked at or under the path, and a two-line answer never equals
# "btrfs", which would decline on a machine that is in fact btrfs.
fstype=$(findmnt -no FSTYPE -T "$target" 2>/dev/null | head -1 || true)
[ "$fstype" = btrfs ] \
    || { say "$target is on ${fstype:-an unknown filesystem}, not btrfs; nothing to do"; exit 0; }

# Inode 256 is every btrfs subvolume root, and asking this way needs no
# privilege and no btrfs command. Already one: nothing to do, on every
# boot after the first.
[ "$(stat -c %i "$target")" = 256 ] && { say "$target is already a subvolume"; exit 0; }

# Only while nothing with data in it lives there. This runs before the
# account converger and before any login, so on a first boot it is
# empty; on any later one it holds somebody's home directory and this
# must leave it alone. Empty directories are the exception, and they
# are the shape of exactly this boot: a tmpfiles `d` entry creates its
# path in sysinit, ahead of this unit — the brew prefix's parent landed
# that way, and the flat decline left every fresh install's /var/home
# an ordinary directory (snapshots taking nothing) because the one
# entry inside it was a dir tmpfiles itself had just made. An empty
# directory carries no data, so the conversion steps over it: removed
# before the rmdir, recreated with its mode after the subvolume
# exists — a unit whose sandbox names the path needs it back the same
# boot. A file, a symlink, a non-empty directory: declines, exactly
# as before.
empty_dirs=()
while IFS= read -r entry; do
    if [ -L "$entry" ] || [ ! -d "$entry" ] || [ -n "$(ls -A "$entry")" ]; then
        say "$target already holds content ($entry)"
        say "leaving it alone: making it a subvolume now would mean moving what is in it"
        exit 0
    fi
    empty_dirs+=("$entry")
done < <(find "$target" -mindepth 1 -maxdepth 1 -print)
entry_modes=()
for entry in "${empty_dirs[@]}"; do
    entry_modes+=("$(stat -c %a "$entry")")
done
for entry in "${empty_dirs[@]}"; do
    rmdir "$entry"
done

# Carried across rather than assumed: tmpfiles made this directory with
# the mode and label the system expects, and the subvolume replacing it
# should be indistinguishable.
mode=$(stat -c %a "$target")
label=$(stat -c %C "$target" 2>/dev/null || echo '?')
rmdir "$target"
btrfs subvolume create "$target" >/dev/null
chmod "$mode" "$target"
if [ "$label" != '?' ]; then chcon "$label" "$target"; fi
i=0
for entry in "${empty_dirs[@]}"; do
    mkdir -m "${entry_modes[$i]}" "$target/$(basename "$entry")"
    i=$((i + 1))
done
"#;

/// Runs before any login (console, greeter, ssh) so the declared account
/// exists the first time a login prompt appears.
pub(crate) const USER_SYNC_SERVICE: &str = r#"[Unit]
Description=Converge the declared user account
Before=systemd-user-sessions.service greetd.service

[Service]
Type=oneshot
# The heal first (#60): account files the baked declaration names and no
# dropin carries go into machine state, where the script's second loop
# reads them. Failing here fails the unit loudly — an untrusted account
# ride is not one to converge around.
ExecStartPre=/usr/bin/kuma accounts-heal
ExecStart=/usr/libexec/kuma-user-sync

[Install]
WantedBy=multi-user.target
"#;

/// Creation happens at boot, not image build: /home is machine state
/// (/var/home), so an image-built home directory would exist only on
/// disk-image installs and be missing after a `bootc switch`. The
/// password hash applies only at creation — passwords are machine state.
/// Groups converge additively so imperative grants (docker, libvirt)
/// made on the machine survive.
/// Two sources, and which one wins is the whole point.
///
/// /usr is the image and /etc is machine state, the line kuma draws
/// everywhere else, and a user belongs on both sides of it depending on
/// who the image is for. On a personal image the account is declaration:
/// it is baked, and every machine built from that image is meant to have
/// it. On a *published* image it cannot be, because the image is shared
/// and the person is not — so a published image declares no [user] at
/// all, and a machine installed from one would have no account, no root
/// password, and no way in.
///
/// So an installer writes /var/lib/kuma/user on the target and this prefers
/// it. Same fields, same converger, machine state instead of image
/// content. It also gives a machine that rebased onto kuma a way to
/// declare an account without rebuilding anything.
pub(crate) const USER_SYNC_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
# Machine state wins over image content. Neither is an error: this unit
# ships in every image now, including ones that declare no account,
# because a published image is exactly that and still needs the converger
# present for whatever an installer writes later.
#
# /var, not /etc, and the difference is not cosmetic. bootc populates /var
# from the image once at install and never touches it again, which is
# exactly what install-time state needs. /etc is three-way merged on every
# update: a file the installer shipped as image content sits in that
# deployment's /usr/etc unmodified, and the published image it updates
# from has no such file, so the merge deletes it. The account would
# survive (it is created at first boot) while the thing describing it
# vanished, and the machine would quietly stop matching what was written
# down.
if [ -f /usr/lib/kuma/user ]; then
    # shellcheck source=/dev/null
    . /usr/lib/kuma/user
fi
if [ -f /var/lib/kuma/user ]; then
    # The installer answers for the person; the image still answers for
    # itself. Clearing the account keys first means an image that
    # declared a user cannot lend its name, password or groups to the
    # account somebody typed at install time. KUMA_SHELL is the one key
    # deliberately left to carry over: [system].shell describes the
    # image, not a person, so an image that installs fish says so once
    # and an installer that was told nothing about shells inherits it.
    unset KUMA_USER KUMA_PASSWORD_HASH KUMA_GROUPS
    # shellcheck source=/dev/null
    . /var/lib/kuma/user
fi

# Written by `kuma install`, for the same reason and with one extra step.
# /etc/hostname IS image content (every kuma image bakes one), so writing
# it here makes it a local modification, which is what survives the merge.
# Shipping it in the installer's layer instead would revert to the
# published image's hostname on the first update.
if [ -f /var/lib/kuma/hostname ]; then
    want=$(cat /var/lib/kuma/hostname)
    if [ -n "$want" ] && [ "$(cat /etc/hostname 2>/dev/null)" != "$want" ]; then
        echo "$want" > /etc/hostname
        hostnamectl set-hostname "$want" 2>/dev/null || true
    fi
fi

# Written by the installs `kuma vm` performs: the key that lets the
# machine running the build reach the disk it built. It lands in
# /etc/kuma/keys/$KUMA_USER — the directory AuthorizedKeysFile already
# serves (see SSHD_KUMA_KEYS below) — rather than in the account's own
# authorized_keys, which stays the user's to edit or delete. A file
# written here at boot is a local modification, which is what survives
# the merge: the same rule the hostname block above runs on. Rewritten
# every boot rather than only at account creation, so it repairs itself
# the way the hostname does.
#
# The convergence of one account, from the KUMA_* keys. The primary's
# call happens once after the sources above; the additional declared
# accounts each get their own call, with the keys unset between them.
# The KUMA_SSH_KEY ride belongs here rather than beside the sources: it
# is the install's key for the account the installer's file names, and
# the additional accounts' files never carry one.
converge_account() {
    [ -n "${KUMA_USER:-}" ] || return 0

    if [ -n "${KUMA_SSH_KEY:-}" ]; then
        mkdir -p /etc/kuma/keys
        echo "$KUMA_SSH_KEY" > "/etc/kuma/keys/$KUMA_USER"
    fi

    if ! id -u "$KUMA_USER" &>/dev/null; then
        args=(-m)
        [ -n "${KUMA_SHELL:-}" ] && args+=(-s "$KUMA_SHELL")
        useradd "${args[@]}" "$KUMA_USER"
        if [ -n "${KUMA_PASSWORD_HASH:-}" ]; then
            echo "$KUMA_USER:$KUMA_PASSWORD_HASH" | chpasswd -e
        fi
    fi
    [ -n "${KUMA_SHELL:-}" ] && usermod -s "$KUMA_SHELL" "$KUMA_USER"
    # One missing group must not cost the account its other groups, wheel
    # among them, or stop the accounts after it. The unit still fails.
    for group in ${KUMA_GROUPS:-}; do
        if ! usermod -aG "$group" "$KUMA_USER"; then
            echo "kuma: could not add $KUMA_USER to the group $group" >&2
            failed=1
        fi
    done
}

failed=0

converge_account

# The kuma.toml `kuma install` wrote for this account (#176): the image's
# declaration with the person's answers. It moves into the account's own
# config once, written as the account rather than by root reaching into
# the home, and never over a file already there. kuma sync reads it from
# this boot on, so the apps it names install on the first start.
first=/var/lib/kuma/kuma.toml
if [ -f "$first" ] && [ -n "${KUMA_USER:-}" ] && id -u "$KUMA_USER" &>/dev/null; then
    home=$(getent passwd "$KUMA_USER" | cut -d: -f6)
    if [ -n "$home" ] && [ -d "$home" ]; then
        # shellcheck disable=SC2016  # expanded by the inner shell
        if runuser -u "$KUMA_USER" -- sh -c 'umask 022 && mkdir -p "$1/.config/kuma" \
                && { [ -e "$1/.config/kuma/kuma.toml" ] || cat > "$1/.config/kuma/kuma.toml"; }' \
                sh "$home" < "$first"; then
            rm -f "$first"
        else
            echo "kuma: could not put the installer's kuma.toml in $home/.config/kuma" >&2
            failed=1
        fi
    fi
fi

# The additional declared accounts: one file each under
# /usr/lib/kuma/users.d, converged after the primary. The keys are unset
# before each source so an account that names fewer keys than the one
# before it never inherits the previous account's answers — a silent
# inheritance would converge one person's groups onto another's name.
# The directory is image content and ships no files when the
# declaration names no additional accounts; the -f guard skips the
# unmatched glob.
for account_file in /usr/lib/kuma/users.d/*; do
    [ -f "$account_file" ] || continue
    unset KUMA_USER KUMA_SHELL KUMA_GROUPS KUMA_PASSWORD_HASH KUMA_SSH_KEY
    # shellcheck source=/dev/null
    . "$account_file"
    converge_account
done

# Machine state fills the image's holes, the same rule /var/lib/kuma/user
# runs on for the primary. The files here are the heal's (#60): a delta
# compiled by a binary predating the account emission stages no dropin,
# while the declaration it re-baked into /usr/lib/kuma/kuma.toml still
# names the accounts — the heal bridges the ride into this directory, and
# retires a file the moment a dropin takes the account back. The keys
# are unset before each source for the same reason the image loop's are.
for account_file in /var/lib/kuma/users.d/*; do
    [ -f "$account_file" ] || continue
    unset KUMA_USER KUMA_SHELL KUMA_GROUPS KUMA_PASSWORD_HASH KUMA_SSH_KEY
    # shellcheck source=/dev/null
    . "$account_file"
    converge_account
done

exit "$failed"
"#;

/// Declared keys live in root-owned image content, consulted alongside —
/// never instead of — the user's own ~/.ssh/authorized_keys.
pub(crate) const SSHD_KUMA_KEYS: &str = r#"# Kuma-declared keys, alongside the user's own.
AuthorizedKeysFile .ssh/authorized_keys /etc/kuma/keys/%u
"#;

/// The counter/fallback half of boot health is BOOTLOADER config —
/// written once at install time and never rewritten by bootupd — so a
/// machine installed before greenboot entered the image has a grub.cfg
/// that never decrements boot_counter. greenboot userspace relies on
/// grub for the countdown, and without it a failing update reboots
/// forever instead of falling back (observed empirically: the counter
/// sat at 3 across 40+ consecutive boots). grub sources
/// $prefix/custom.cfg at the end of bootupd's static config — after
/// blscfg registers the deployments, before the menu shows — which is
/// the sanctioned hook for exactly this. Converged, not just written:
/// if grub.cfg ever gains native boot_counter handling (fresh installs
/// have it; bootupd may learn to refresh), the block is removed so the
/// counter is never decremented twice per attempt.
pub(crate) const BOOT_HEALTH_SYNC_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
cfg=/boot/grub2/grub.cfg
custom=/boot/grub2/custom.cfg
begin='# >>> kuma boot-health >>>'
end='# <<< kuma boot-health <<<'
[ -f "$cfg" ] || exit 0

# Remounted rw only on the paths that write, and only once: the
# converged boots of this script are two greps and an exit, and paying
# two remounts of /boot for zero writes on every one of them is churn
# the boot journal records and nobody needs. Greps read a ro mount
# happily.
restore=""
remount_rw() {
    if [ -z "$restore" ] && grep -qw ro < <(findmnt -n -o OPTIONS /boot 2>/dev/null); then
        mount -o remount,rw /boot
        restore="ro"
    fi
}
finish() { [ "$restore" = ro ] && mount -o remount,ro /boot || true; }
trap finish EXIT

if grep -q boot_counter "$cfg"; then
    # The bootloader counts natively; drop our block if we ever wrote one.
    if [ -f "$custom" ] && grep -qF "$begin" "$custom"; then
        remount_rw
        sed -i "\|^$begin|,\|^$end|d" "$custom"
        [ -s "$custom" ] || rm -f "$custom"
    fi
    exit 0
fi
if [ -f "$custom" ] && grep -qF "$begin" "$custom"; then
    exit 0
fi
remount_rw
cat >> "$custom" <<'EOF'
# >>> kuma boot-health >>>
# Managed by kuma-boot-health-sync; do not edit between these markers.
# Boot-counter fallback for bootloaders installed before greenboot
# entered the image: decrement boot_counter each attempt, and boot the
# previous deployment (menu entry 1) when it runs out. Same logic
# greenboot ships for fresh installs via bootupd's static config.
insmod increment
# Check if boot_counter exists and boot_success=0 to activate this behavior.
if [ -n "${boot_counter}" -a "${boot_success}" = "0" ]; then
  # if countdown has ended, choose to boot rollback deployment,
  # i.e. default=1 on OSTree-based systems.
  if  [ "${boot_counter}" = "0" -o "${boot_counter}" = "-1" ]; then
    set default=1
    set boot_counter=-1
  # otherwise decrement boot_counter
  else
    decrement boot_counter
  fi
  save_env boot_counter
fi

# Reset boot_success for current boot
set boot_success=0
save_env boot_success
# <<< kuma boot-health <<<
EOF
"#;

/// Anaconda writes a `/` line into /etc/fstab describing the root as the
/// filesystem it installed onto (btrfs here). On a bootc machine the root
/// is a composefs overlay, so systemd-remount-fs reads that line, tries to
/// remount `/` with those options, and the kernel refuses:
///
///   mount: /: fsconfig() failed: overlay: No changes allowed in reconfigure.
///
/// Nothing downstream depends on it, which is why this was filed as
/// cosmetic and carried a known-benign downgrade in doctor for months. The
/// reason it earns a converger anyway: nothing else ever rewrites that
/// file. It is machine state written once by the installer, so the failure
/// is permanent on every machine kuma installs, and the only cure anyone
/// had was editing the file by hand on each one. Same category as the
/// bootloader's boot counter above, and fixed the same way.
///
/// Deliberately one-directional, unlike the boot-counter block. Leaving
/// the line commented is safe on any bootc machine: the root is already
/// mounted by the initrd, and that line drives nothing but this remount.
/// Uncommenting it again would not be safe, because the only reason to do
/// so would be a detection mistake, and the cost of that mistake is a
/// machine that fails a mount at boot. So the marker records what was done
/// and a human can reverse it; the script never will.
/// Takes the file as an argument, defaulting to the real one, for the same
/// reason inspect.rs's scan_etc takes its roots: on a machine that is
/// already converged the editing branch never runs, so without a way to
/// point it at a fixture this would ship having never once executed the
/// only lines that matter. The unit passes no argument.
// r##: the awk below prints lines starting `"#`, which closes an r#" literal.
pub(crate) const FSTAB_SYNC_SCRIPT: &str = r##"#!/usr/bin/bash
set -euo pipefail
fstab=${1:-/etc/fstab}
[ -f "$fstab" ] || exit 0
# The whole justification for the edit is that the mounted root is not
# what the line claims. Ask the kernel rather than assuming: on anything
# that is not a composefs overlay this exits having done nothing.
[ "$(findmnt -n -o FSTYPE / 2>/dev/null)" = overlay ] || exit 0

# awk, not sed: the target is "the line whose second field is /", which is
# a field test, and writing it as a regex over the whole line is how you
# end up commenting out /boot or a subvolume that merely mentions root.
# Already-commented lines cannot match, so this is idempotent without
# needing to look for its own marker.
new=$(mktemp)
# A trap, because the script runs under set -e: an awk failure (or a
# cmp on a full disk) exits mid-flight and would otherwise leave the
# temp file beside fstab forever — one stray dotfile per failed boot,
# accumulating for as long as the machine lives.
trap 'rm -f "$new"' EXIT
awk '
$1 !~ /^#/ && $2 == "/" {
    print "# Commented out by kuma-fstab-sync: this machine boots a composefs"
    print "# overlay, and systemd-remount-fs fails every boot trying to remount"
    print "# / with the options below. Uncomment only if / stops being an overlay."
    print "#" $0
    next
}
{ print }
' "$fstab" > "$new"

if cmp -s "$fstab" "$new"; then
    rm -f "$new"
    exit 0
fi
# cat into the existing file rather than mv over it: this keeps the inode,
# the mode, and the SELinux label that a rename from /tmp would replace.
cat "$new" > "$fstab"
rm -f "$new"
# The generated mount units come from this file, so tell systemd it moved.
# Nothing is remounted here: the failing remount is the thing being
# prevented, and this boot has already had it. Skipped when running
# against a fixture, which has no business reloading the host's systemd.
[ -n "${1:-}" ] || systemctl daemon-reload
"##;

/// multi-user, not early boot, and the cost is understood: systemd-remount-fs
/// runs in sysinit, so the machine that installs today still fails this unit
/// once and comes up clean on every boot after. Ordering this before it
/// instead would need DefaultDependencies=no and a hand-built ordering into
/// the middle of early boot, where a cycle does not produce a failed unit,
/// it produces a machine that does not boot. That is a bad trade against a
/// failure whose entire consequence is a red line in `systemctl --failed`.
/// What the policy has to be told, or a swapfile is unusable for the one
/// thing it was made for.
///
/// Measured on a real machine rather than reasoned about. A swapfile at
/// `/var/swap/swapfile` gets `var_t` from the policy's own default, and
/// `systemd-sleep` cannot read a `var_t` file:
///
/// ```text
/// avc: denied { read } for comm="systemd-sleep" name="swapfile"
///      scontext=systemd_sleep_t tcontext=var_t tclass=file
/// systemd-sleep: Failed to find location to hibernate to: Permission denied
/// ```
///
/// `systemd-logind` is denied the same way, which is why `CanHibernate`
/// answers "Access denied" on such a machine rather than yes or no. The
/// machine has a correct swapfile, correct kernel arguments, and cannot
/// hibernate.
///
/// So `restorecon` alone is not the fix: run against the stock policy it
/// produces exactly the `var_t` that fails. The path has to be declared
/// a swapfile first, which is what this does, and then `restorecon`
/// gives `swapfile_t` and hibernation works. Written as policy rather
/// than as a `chcon` somewhere because a rule survives a full relabel
/// and a hand-applied label does not.
pub(crate) const SWAP_FCONTEXT: &str = "\
# Added by kuma. Without this line the policy's default for a file at
# this path is var_t, and systemd-sleep cannot read a var_t file, so the
# machine gets a swapfile it can never hibernate into.
/var/swap/swapfile\t--\tsystem_u:object_r:swapfile_t:s0
";

/// Applying the rule above on the machine that has the file.
///
/// A unit rather than something the installer does, because the
/// installer cannot. It writes the swapfile from whatever host is
/// running it, and setting an SELinux label means writing a
/// `security.selinux` xattr, which a host with SELinux disabled cannot
/// do at all: CI installs from an Ubuntu runner. The label therefore has
/// to be applied by the machine, where the policy lives.
///
/// `restorecon` rather than a tmpfiles `z` line, which was tried first
/// and cannot do it: tmpfiles runs in a domain with no `relabelto` for
/// `swapfile_t` and fails with `Unable to fix SELinux security context
/// of /var/swap/swapfile: Operation not permitted`.
///
/// **Recursive, from the mount point, and that is the whole of a bug this
/// shipped with.** The first version relabelled the file alone. That
/// worked, and the machine still could not hibernate, because the
/// subvolume's own root inode carries no label at all when the installer
/// makes it, and `systemd-sleep` has to *search* the directory before it
/// can read anything inside:
///
/// ```text
/// avc: denied { search } for comm="systemd-sleep" name="swap"
///      scontext=systemd_sleep_t tcontext=unlabeled_t tclass=dir
/// ```
///
/// So there are two labels to fix, not one: `var_t` on the directory,
/// which is the policy's default and only needs applying, and
/// `swapfile_t` on the file, which needs the rule above first.
///
/// Conditioned on both the file and SELinux, so it is silently skipped
/// on the machines that have no swapfile, which is most of them. The
/// condition names the file rather than the directory on purpose: an
/// empty `/var/swap` is not a machine that wanted to hibernate.
pub(crate) const SWAP_LABEL_SERVICE: &str = r#"[Unit]
Description=Give the hibernate swapfile the SELinux label systemd-sleep needs
Documentation=man:restorecon(8)
ConditionSecurity=selinux
ConditionPathExists=/var/swap/swapfile
After=var-swap.mount

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/sbin/restorecon -RF /var/swap

[Install]
WantedBy=multi-user.target
"#;

pub(crate) const FSTAB_SYNC_SERVICE: &str = r#"[Unit]
Description=Converge Anaconda's fstab root line for a composefs root
ConditionPathExists=/run/ostree-booted

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-fstab-sync

[Install]
WantedBy=multi-user.target
"#;

/// The boot menu's titles, converged at the only two moments they can be
/// made right.
///
/// `Before=ostree-finalize-staged.service` is the whole design, and it
/// reads backwards. systemd stops units in the reverse of the order it
/// starts them, and the rotation this exists to follow happens in
/// ostree's own ExecStop, at shutdown: the deployment symlinks move onto
/// the new order and the entry files, whose titles ostree does not
/// compare, are left as they were. Ordering *before* finalize-staged at
/// start is therefore what puts this *after* it at stop, with the
/// deployments moved and the titles not yet. ostree wires its own hold
/// unit into this slot the same way; `After=` on that hold unit is what
/// keeps this pass inside the window where /boot is still mounted.
///
/// Doing it when kuma stages an image instead would write titles for an
/// arrangement that has not happened yet: `kuma switch` only stages, and
/// a staged deployment becomes the default at shutdown, or never does.
///
/// ExecStart is the same idempotent pass at boot. It costs a few file
/// reads and it covers the machine that lost power before its shutdown
/// finished, the first boot on an image that predates this unit, and
/// `bootc rollback` rotating the deployments mid-session.
///
/// DefaultDependencies=no, with Conflicts= and Before= on final.target
/// spelled out, because this has to stop in the late slot
/// finalize-staged stops in. The ordinary slot carries an implicit
/// Before=shutdown.target, which contradicts stopping after a unit that
/// stops at final.target, and systemd resolves a contradiction like that
/// by dropping one of the two rules rather than by saying anything.
pub(crate) const BOOT_TITLES_SERVICE: &str = r#"[Unit]
Description=Name the boot menu's entries after the deployments they boot
ConditionPathExists=/run/ostree-booted
DefaultDependencies=no
RequiresMountsFor=/boot /sysroot
After=local-fs.target
After=ostree-finalize-staged-hold.service
Before=ostree-finalize-staged.service
Before=basic.target final.target
Conflicts=final.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/kuma boot-titles
ExecStop=/usr/bin/kuma boot-titles
TimeoutStartSec=30s
TimeoutStopSec=2m

[Install]
WantedBy=basic.target
"#;

/// Before the health check only for tidiness — the hook matters at the
/// NEXT grub run, so any point in this boot converges in time.
pub(crate) const BOOT_HEALTH_SYNC_SERVICE: &str = r#"[Unit]
Description=Converge the bootloader's boot-counter fallback hook
# The same gate its sibling kuma-fstab-sync carries, and the one
# liveiso.rs already credited this unit with having. It did not: it
# skipped on live media only because the grub config it looks for is not
# there, which is an accident rather than a decision, and an accident
# that a future change to the script could remove without anyone noticing.
ConditionPathExists=/run/ostree-booted
RequiresMountsFor=/boot
Before=greenboot-healthcheck.service

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-boot-health-sync

[Install]
WantedBy=multi-user.target
"#;

/// greenboot required check for desktop images. Runs from greenboot's
/// health-check oneshot, which blocks multi-user.target completion — so
/// it must poll display-manager.service directly and must NEVER wait on
/// graphical.target: graphical waits for multi-user, which waits for
/// this very check. That deadlock is one comment away, hence the shout.
pub(crate) const GREETER_CHECK: &str = r#"#!/usr/bin/bash
# A desktop boot is healthy when the greeter is on screen, not when
# multi-user is reached: a broken compositor or greeter update boots
# "fine" into a black screen, and that is exactly the regression this
# check exists to roll back. display-manager.service is greetd's
# alias; it starts in parallel with
# this check and its Restart= may be mid-retry, so only the deadline
# decides. DO NOT wait on graphical.target here: it waits for
# multi-user.target, which waits for this check: instant deadlock.
#
# Active once is not the same as running. greetd's Restart= makes a
# crash loop look healthy to a single sample: a machine whose greeter
# died five times in four seconds passed this check green, because the
# poll happened to land inside one of the retries. So the greeter has to
# be up, and still up a moment later, and a unit that has given up
# entirely is a failure now rather than in two minutes.
set -u
deadline=$(( SECONDS + 120 ))
# Three, not five: the settle's job is decorrelating the second sample
# from the first, and greetd's own restart cadence (RestartSec=2, the
# drop-in above) is the cycle a crash loop rides. A settle past two
# seconds makes the second draw independent of the first — the
# detection the "five deaths in four seconds" incident demanded — and
# every second past that was healthy-boot latency on the multi-user
# path, paid on every boot to catch a case the loop below catches on
# the next round anyway.
settle=3
while true; do
    if systemctl --quiet is-failed display-manager.service; then
        echo "display-manager.service failed to start"
        exit 1
    fi
    if systemctl --quiet is-active display-manager.service; then
        sleep "$settle"
        if systemctl --quiet is-active display-manager.service; then
            exit 0
        fi
        echo "display-manager.service did not stay up; still waiting"
    fi
    if (( SECONDS >= deadline )); then
        echo "display-manager.service not running after 120s"
        exit 1
    fi
    sleep 3
done
"#;

/// Appended to niri's full default config (copied from the package) so the
/// stock keybindings survive; niri configs replace defaults entirely.
pub(crate) const NIRI_EXTRAS: &str = r##"

// adw-gtk3-dark is a real directory theme, so the plain name works
// here. (Stock Adwaita needed GTK_THEME=Adwaita:dark, because the
// settings-layer name "Adwaita-dark" loads as a nonexistent directory
// theme and falls back to light.) This variable outranks gsettings, so
// it has to move with the other three or GTK3 apps keep the old theme
// whatever dconf says.
environment {
    GTK_THEME "adw-gtk3-dark"
    XCURSOR_THEME "Adwaita"
    XCURSOR_SIZE "24"
}

// Kuma session services
spawn-at-startup "/usr/libexec/kuma-clipboard-bridge"
spawn-at-startup "/usr/libexec/kuma-xsettings"
spawn-at-startup "blueman-applet"
// Automount removable media at the session level.
spawn-at-startup "udiskie"
// The shell is NOT spawned here. It runs as kuma-shell.service, a
// supervised user unit, because a `spawn-at-startup` lands in a
// transient scope and a scope cannot carry Restart=. Every lock this
// machine has goes through that one process: idle, the keybind, and
// lock-before-suspend. When it died, nothing restarted it and nothing
// said so, and the next lid close suspended the machine with an
// unlocked session inside it.

// Kuma look: rounded windows, quiet neutral focus ring. Window rules are
// additive, so this themes every window without touching the stock layout.

// One answer for windows that ask what the compositor prefers:
// prefer-no-csd. Chromium/CEF and Electron apps paint their own titlebar
// on Wayland in Chromium's hardcoded default blue (the GTK theme never
// feeds the frame there), and niri renders no titlebars at all, so the
// compositor can neither recolor the bar nor remove it itself; its
// preference is the only lever, and it is uniform. Apps that comply
// render bare under the ring and rounding below (Chromium does), and
// apps that insist on CSD keep their headerbars: niri honors an
// explicit request.
prefer-no-csd
window-rule {
    geometry-corner-radius 8
    clip-to-geometry true
    // niri's default renders the focused window's ring as a filled rect
    // BEHIND the window (its answer to arbitrarily shaped CSD borders), and
    // a translucent surface composites over that fill: kuma-term at alpha 0
    // read as a flat gray card, probes behind it measuring exactly the
    // active-color below. false draws the ring as an outline AROUND the
    // window instead — the conventional look, and translucency shows the
    // wallpaper again. Nothing in the look needs the filled variant.
    // kuma-shell also writes a per-app copy of this rule into its local.kdl
    // store for installs older than the image that carries the fix; the
    // rules are additive and identical, so the shim is redundant here, not
    // conflicting.
    draw-border-with-background false
    focus-ring {
        active-color "#b8bec8"
        inactive-color "#333940"
    }
}

// The machine's keymap ([system].keymap at compose time, `kuma keymap
// apply` at runtime) rides as one input stanza in /etc/kuma/keymap.kdl,
// included BEFORE the local.kdl and user.kdl includes below so a
// person's own override still wins
// over the machine's layout. optional=true for the same reason the
// local include carries it: machines that never name a keymap validate
// with the file absent.
include optional=true "/etc/kuma/keymap.kdl"

// The machine's own deltas, last in this file on purpose: niri merges
// includes positionally, so whatever comes later wins over everything
// above it. Without them a user who wants one setting changed must copy
// the whole config into ~/.config/niri/config.kdl, which then shadows
// /etc forever and goes stale the moment an image update rewrites the
// config it was copied from. optional=true is what lets the build's
// `niri validate` (and every machine that never writes one) pass with
// the file absent; niri logs a reload warning in that case and carries
// on. Both optional includes and ~ expansion landed in niri 26.04, so
// this needs that or newer.
//
// Two files, because one has an owner already. kuma-shell keeps its
// display settings and its own fixed blocks (the switcher's keys since
// kumaUI 0.16.0) in local.kdl, rewrites it whole, and stops saving if
// it finds anything else there. user.kdl is the person's, nothing
// writes it, and it comes last so their settings win over the shell's.
include optional=true "~/.config/niri/local.kdl"
include optional=true "~/.config/niri/user.kdl"
"##;

/// The shell, supervised.
///
/// niri's `spawn-at-startup` hands the process to systemd as a transient
/// SCOPE, and a scope cannot carry `Restart=`: measured on a booted
/// machine, where the shell sat in `app-niri-noctalia-1441.scope` with
/// nothing watching it. That matters more here than for an ordinary
/// panel, because all three of this desktop's lock paths run through
/// that one process. A crash took the bar with it, which you notice, and
/// the idle lock and the sleep inhibitor, which you do not.
///
/// `PartOf=` and `WantedBy=graphical-session.target` because that target
/// is real in this session (measured active) and niri imports
/// WAYLAND_DISPLAY and NIRI_SOCKET into the user manager's environment
/// before it, so the unit starts with what it needs.
///
/// `Restart=always` rather than `on-failure`: a shell that exits zero has
/// still taken the lock screen with it.
///
/// `Environment=` because a unit inherits nothing from niri's
/// `environment` block. 0.17 learned that the hard way with a config
/// pointer that existed only where the shell no longer read it; the
/// kuma-shell needs less — its defaults are compiled in, the image's
/// policy ships with the binary — and the cursor theme is the one pair
/// that still has to be said here, and in niri's block for everything
/// niri spawns, and nowhere else.
pub(crate) const SHELL_SERVICE: &str = r#"[Unit]
Description=kuma-shell, the kuma desktop shell
PartOf=graphical-session.target
After=graphical-session.target
# The same lesson the daemon units below carry: a wedged shell must
# not respawn-spin forever. RestartSec=1 turned each failure into a
# full GPU/allocator initialization every second, indefinitely, while
# the shell held the logind lock-listener role; five tries a minute
# and five seconds between them keeps the restart available and the
# failure quiet.
StartLimitIntervalSec=60
StartLimitBurst=5

[Service]
Type=simple
# The shell draws its own surfaces, so the cursor over the bar and the
# lock screen is themed by these or by nothing. niri's `environment`
# block states the same pair for everything niri spawns; a unit inherits
# nothing from there, so both places carry both values and a test holds
# them together.
Environment=XCURSOR_THEME=Adwaita
Environment=XCURSOR_SIZE=24
ExecStart=/usr/bin/kuma-shell
Restart=always
RestartSec=5
Slice=session.slice

[Install]
WantedBy=graphical-session.target
"#;

/// The lock screen's PAM service, and the reason it is ours to ship.
///
/// kuma-shell authenticates through a chain — kuma-lock, swaylock,
/// vlock — where the first *installed* service wins (the shell's
/// docs/adr/0008): Linux-PAM answers a missing service from the `other`
/// policy, pam_deny here, which is exactly the answer a wrong password
/// gets — the two are indistinguishable from the caller's side, so the
/// shell can only tell them apart by checking /etc/pam.d/<service> and
/// skipping what is not there. On a stock image that check lands on
/// vlock's file, shipped by kbd: a stack shaped like this one by
/// coincidence, named like nothing the session runs. This file makes
/// the chain's first entry real — unlock attempts are named
/// `kuma-lock` in the journal, and the shell picks the stack it was
/// written for.
///
/// The stack is vlock's, on purpose: the locker shape, verified
/// working as a uid-1000 caller. Auth rides system-auth (authselect's
/// symlink; pam_unix verifies through the setuid-root unix_chkpwd
/// helper) and account auto-permits. Deliberately absent: password and
/// session phases. The shell never opens a PAM session, and pam_unix
/// in the account phase under a uid-1000 caller journals a "setuid
/// failed: Operation not permitted" line on every unlock (measured
/// against the `login` service). swaylock is excluded from the image's
/// package set, so the chain skips it by the same existence check — no
/// file here pretends otherwise.
///
/// Landed with the shell switch: the lock screen's chain starts here,
/// so unlock attempts are named `kuma-lock` in the journal and vlock's
/// coincidental stack is skipped by the same existence check that made
/// it first.
pub(crate) const KUMA_LOCK_PAM: &str = r#"#%PAM-1.0
auth       include      system-auth
account    required     pam_permit.so
"#;

/// greetd's PAM file as Fedora ships it. The build stops if the one in
/// the image is neither this nor kuma's, so a Fedora change gets read
/// instead of overwritten.
pub(crate) const FEDORA_GREETD_PAM: &str = r#"#%PAM-1.0
auth       substack    system-auth
-auth       optional    pam_gnome_keyring.so
-auth       optional    pam_kwallet5.so
-auth       optional    pam_kwallet.so
-auth       optional    pam_oo7.so
auth       include     postlogin

account    required    pam_sepermit.so
account    required    pam_nologin.so
account    include     system-auth

password   include     system-auth

session    required    pam_selinux.so close
session    required    pam_loginuid.so
session    required    pam_selinux.so open
session    optional    pam_keyinit.so force revoke
session    required    pam_namespace.so
session    include     system-auth
-session    optional    pam_gnome_keyring.so auto_start
-session    optional    pam_kwallet5.so auto_start
-session    optional    pam_kwallet.so auto_start
-session    optional    pam_oo7.so auto_start
session    include     postlogin
"#;

/// greetd's PAM file: Fedora's, with its own auth section.
///
/// greetd has one PAM service for passwords and fingerprints. With
/// authselect's with-fingerprint on, system-auth asks the reader first,
/// and a typed password waits about 30 seconds for it. Here pam_exec
/// asks for the password, and EMPTY_PASSWORD picks the path. If that
/// helper fails, the password path runs.
///
/// What the order protects:
/// - A wrong password is counted before anything can wait, so canceling
///   cannot avoid the count. It never reaches the reader.
/// - A touch skips pam_gnome_keyring's auth line. The password is then
///   set but empty, the module only checks for a missing one, and the
///   keyring could be created with an empty password. The session line
///   still starts the keyring, locked.
/// - pam_unix has no nullok, so an account without a password cannot
///   sign in here. Autologin does not use the auth section.
/// - Failed touches are not counted, or pressing Enter could lock an
///   account. A locked account still refuses a touch: preauth has
///   already failed, and nothing after it can undo that.
/// - A right password jumps over the reader. `done` only ends the
///   section if nothing has failed, so on a locked account it went on
///   to the reader. A wrong password didn't, and that wait told someone
///   guessing that they had the right one. Only a right password or a
///   good touch reaches the last pam_permit. It can't undo an earlier
///   failure either.
///
/// Dropped from Fedora's section: the KWallet and oo7 lines, which read
/// the same empty password, and postlogin, which GREETD_PAM_CHECK holds
/// to having no auth lines.
///
/// In /usr, so it updates and rolls back with the image.
pub(crate) const GREETD_PAM: &str = r#"#%PAM-1.0
# Generated by kuma. Fedora's greetd file with its own auth section, so a
# typed password never waits for the fingerprint reader. The numbers
# after success= count the auth lines to skip.
auth       required                   pam_env.so
auth       required                   pam_faildelay.so delay=2000000
auth       required                   pam_faillock.so preauth silent
auth       [success=4 default=ignore] pam_exec.so quiet quiet_log expose_authtok /usr/libexec/kuma-empty-password
# A typed password. A wrong one is counted before anything else runs.
auth       [success=1 default=ignore] pam_unix.so use_first_pass
auth       [default=die]              pam_faillock.so authfail
auth       optional                   pam_gnome_keyring.so
auth       [success=1 default=die]    pam_permit.so
# An empty one: a touch, which skips the keyring line above.
auth       [success=ok default=die]   pam_fprintd.so
auth       required                   pam_permit.so

# Resets the count after a sign-in, even if system-auth has no faillock.
account    required    pam_faillock.so
account    required    pam_sepermit.so
account    required    pam_nologin.so
account    include     system-auth

password   include     system-auth

session    required    pam_selinux.so close
session    required    pam_loginuid.so
session    required    pam_selinux.so open
session    optional    pam_keyinit.so force revoke
session    required    pam_namespace.so
session    include     system-auth
-session    optional    pam_gnome_keyring.so auto_start
-session    optional    pam_kwallet5.so auto_start
-session    optional    pam_kwallet.so auto_start
-session    optional    pam_oo7.so auto_start
session    include     postlogin
"#;

/// Succeeds only for an empty password, which pam_exec writes to stdin
/// with nothing after it. Any error is a failure, and so the password
/// path. `-p` ignores functions and BASH_ENV from the environment. It
/// must never print or log what it reads.
pub(crate) const EMPTY_PASSWORD: &str = r#"#!/usr/bin/bash -p
# Generated by kuma. Succeeds only if stdin is empty. For PAM's greetd file.
set -uo pipefail
PATH=/usr/bin
count=$(head -c 1 | wc -c) || exit 1
[ "$count" = 0 ]
"#;

/// Runs before GREETD_PAM is copied, with Fedora's file mounted. A
/// rebuild on top of a release finds kuma's file already there. A file
/// in /etc would win over the one in /usr without a word.
pub(crate) const GREETD_PAM_CHECK: &str = r#" \
    test ! -e /etc/pam.d/greetd \
    && { grep -q kuma-empty-password /usr/lib/pam.d/greetd \
        || [ "$(cat /usr/lib/pam.d/greetd)" = "$(cat /tmp/greetd.fedora)" ]; } \
    && test -f /etc/pam.d/postlogin \
    && ! grep -qE '^[[:space:]]*-?auth[[:space:]]' /etc/pam.d/postlogin \
    && test -f /usr/lib64/security/pam_exec.so \
    && test -f /usr/lib64/security/pam_faillock.so \
    && test -f /usr/lib64/security/pam_fprintd.so
"#;

/// Touch-only unlocking for kuma-shell's lock screen, which prefers it
/// to authselect's fingerprint-auth. That one always fails with
/// with-fingerprint off, which is how the image ships. With faillock on
/// too, it counts each failed or timed-out touch, and the lock screen
/// keeps trying. This one refuses a locked account and counts nothing.
/// The account lines check for locked and expired accounts.
pub(crate) const KUMA_LOCK_TOUCH_PAM: &str = r#"#%PAM-1.0
# Generated by kuma. Unlocks the lock screen with a fingerprint.
auth       required                   pam_env.so
auth       required                   pam_faillock.so preauth silent
auth       [success=done default=die] pam_fprintd.so
auth       required                   pam_deny.so
account    required                   pam_faillock.so
account    required                   pam_unix.so
"#;

/// Do not sleep into an unlocked session.
///
/// The shell holds a logind delay inhibitor from kumaUI 1.0 on, so sleep
/// waits for its lock screen. The residual case after supervision: the
/// shell is gone at the moment the lid closes, so the inhibitor is gone
/// too and the machine suspends with the desktop on screen. Supervision makes that
/// rare; this makes it loud instead of silent.
///
/// Terminating the session is the honest move rather than a harsh one:
/// with the shell dead that session has no bar, no lock screen and no
/// idle handling, so it is already unusable. What changes is that the
/// machine sleeps showing a greeter instead of sleeping showing your
/// work.
///
/// The terminate has a tail the guard also owns: the compositor and
/// the shell are user units, not members of the scope a terminate
/// kills, so niri.service outlived its session by 28 seconds when this
/// fired for real (2026-10-02) — and every password typed at the
/// greeter in that window was refused by niri-session's own
/// already-running check. The guard therefore stops
/// `graphical-session.target` after the session — the same teardown
/// niri-session performs — under a timeout, so a wedged stop cannot
/// stall the sleep this runs under.
///
/// Ordered `Before=sleep.target` and pulled in by it, so it runs on the
/// way down and on every path into sleep rather than only on the lid.
pub(crate) const SLEEP_GUARD_SERVICE: &str = r#"[Unit]
Description=Refuse to suspend a kuma desktop into an unlocked session
Before=sleep.target
StopWhenUnneeded=yes

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-sleep-guard

[Install]
WantedBy=sleep.target
"#;

pub(crate) const SLEEP_GUARD: &str = r#"#!/usr/bin/bash
set -euo pipefail

# Only on a machine kuma gave a shell to. A server has no session to
# protect and no shell to miss.
[ -f /etc/niri/config.kdl ] || exit 0

# A graphical session on the seat, and the account that owns it. Anything
# else (no session, a TTY login, a machine at the greeter) is nothing to
# do here.
while read -r id _rest; do
    # Only the session id is read positionally, and everything else is
    # ASKED. `loginctl list-sessions` has nine columns today and has
    # gained columns before; a guard that reads the wrong one skips
    # silently, and a security guard that skips silently is the exact
    # property this exists to prevent.
    seat=$(loginctl show-session "$id" -p Seat --value 2>/dev/null || true)
    [ "$seat" = "seat0" ] || continue
    type=$(loginctl show-session "$id" -p Type --value 2>/dev/null || true)
    [ "$type" = "wayland" ] || continue
    user=$(loginctl show-session "$id" -p Name --value 2>/dev/null || true)
    [ -n "$user" ] || continue
    # A process is not proof the shell can act, and 0.17's lesson was a
    # shell that hangs rather than exits. Under noctalia that case was
    # caught by ASKING the shell over its session bus — noctalia owned
    # org.freedesktop.ScreenSaver from its first moment, and Peer.Ping
    # was answered by sd-bus itself. kuma-shell owns no bus name (its
    # lock path is logind's Lock signal, not a dbus contract), so the
    # probe has nothing to ask and the guard keeps only the process
    # half: a shell that hangs now passes this check, and the guard
    # will not guess. A hung shell cannot stop sleep either. From
    # kumaUI 1.0 on, kuma-shell holds a logind delay inhibitor so sleep
    # waits for the lock screen, and lets go within 3 seconds. If it
    # hangs, logind stops waiting after InhibitDelayMaxSec, which is 5
    # seconds unless somebody changed it, and the machine sleeps.
    if ! pgrep -u "$user" -x kuma-shell >/dev/null 2>&1; then
        logger -t kuma-sleep-guard         "the desktop shell is not running in session $id; ending it rather than suspending an unlocked session"
        loginctl terminate-session "$id" || true
        # The terminate kills the session's scope, and the scope is not
        # where the desktop lives: niri and the shell are user units,
        # which outlive the scope by however long the user manager
        # takes to notice — 28 seconds, measured the first time this
        # fired for real. Every password typed at the greeter in that
        # window bought niri-session's "A niri session is already
        # running." — its is-active check saw the ghost, the session
        # command exited, and greetd reset to the greeter. So the guard
        # ends the desktop with the session: graphical-session.target
        # is the umbrella both units hang from (niri BindsTo it, the
        # shell PartOf it), the same teardown niri-session performs.
        # timeout bounds it — a wedged stop must not stall the sleep
        # this runs under — and || true takes the ordinary case, a
        # user manager already gone, without complaint.
        uid=$(id -u "$user")
        timeout 15 runuser -u "$user" -- env XDG_RUNTIME_DIR="/run/user/$uid" \
            systemctl --user --quiet stop graphical-session.target \
            2>/dev/null || true
    fi
done < <(loginctl list-sessions --no-legend 2>/dev/null || true)
"#;

/// Dark by default. Apps learn the preference from the settings portal,
/// which reads org.gnome.desktop.interface from dconf; without it every
/// CSD titlebar and GTK app falls back to light. color-scheme covers
/// GTK4/libadwaita/portal clients, gtk-theme covers GTK3 apps that
/// predate it. A system db sets the default; user settings still win.
pub(crate) const DCONF_PROFILE: &str = "user-db:user\nsystem-db:local\n";
pub(crate) const DCONF_DARK: &str = r#"[org/gnome/desktop/interface]
color-scheme='prefer-dark'
gtk-theme='adw-gtk3-dark'
"#;

/// One bluetooth indicator, not two.
///
/// blueman-applet earns its place as the Bluetooth agent: it answers
/// pairing requests and reconnects devices, and nothing else here does.
/// What it also does is spawn `blueman-tray`, which puts a second
/// bluetooth indicator in the bar's tray beside the bar's own bluetooth
/// widget. The bar then shows one state twice, in two styles, because a
/// tray renders the application's own coloured icon while every other
/// widget is a font glyph, and a tray cannot recolour what it is given.
/// The widget already opens blueman-manager on click, so the tray icon
/// was carrying no capability of its own.
///
/// Written against waybar and still true of the shell that replaced it,
/// which carries `tray` and `bluetooth` in the same group: verified on
/// the booted image, where blueman-applet runs, blueman-tray does not,
/// and one bluetooth glyph reaches the bar.
///
/// Disabling StatusIcon alone does nothing, which is the part worth
/// writing down: ShowConnected declares `__depends__ = ["StatusIcon"]`,
/// and the plugin manager loads a dependency whether or not it was
/// disabled, so the icon comes straight back. ShowConnected exists only
/// to decorate that icon ("adds an indication on the status icon...
/// shows the connections in the tooltip"), so it goes with it and takes
/// nothing else. Both names verified against a running session, after
/// the one-name version was tried and silently did nothing.
pub(crate) const DCONF_BLUEMAN: &str = r#"[org/blueman/general]
plugin-list=['!StatusIcon', '!ShowConnected']
"#;

/// One launch path per session service, and it is kuma's.
///
/// `xdg-desktop-autostart.target` is active in this session, so systemd's
/// xdg-autostart-generator turns every `/etc/xdg/autostart/*.desktop`
/// into a unit. Fedora ships one for blueman, and niri-extras.kdl *also*
/// spawns it. They are single instance, so one launch wins and the other
/// quietly loses, and which one wins is a race: measured on one boot,
/// blueman came up under `app-blueman@autostart.service` while the then-
/// mate polkit agent came up under niri's own scope. Nothing breaks, but
/// a unit reads `dead` while its program is running, the loser can log
/// noise, and which cgroup owns a process changes from boot to boot.
///
/// kuma's spawn is the one kept, because it is the one this image
/// declares: the alternative depends on the session reaching
/// `xdg-desktop-autostart.target`, and losing a session service that way
/// is invisible until somebody needs it.
///
/// `Hidden=true` rather than masking the generated unit: the generator
/// names units after the desktop file with `\x2d` escaping for every
/// dash — `app-polkit\x2dmate\x2dauthentication\x2dagent\x2d1@autostart.service`
/// was the polkit agent's, back when the agent was mate's — and
/// reproducing that escaping in a symlink is a worse thing to depend
/// on than the spec's own "ignore this entry" key. Verified against the
/// running generator, which reports the unit `not-found` with this in
/// place.
///
/// The polkit half of this race has since retired whole: the session's
/// authentication agent is kuma-shell's own (kumaui `polkit.rs`), so the
/// mate-polkit package, its spawn-at-startup, and this staging's
/// off-switch for its autostart entry went out together. Blueman is the
/// machinery's last customer.
pub(crate) fn autostart_off(name: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName={name}\nHidden=true\n")
}

/// Runs a kuma verb in a terminal window, for the desktop entries in
/// [`crate::seam`].
///
/// **`Terminal=true` is the obvious way and does not work here.** It
/// hands the job to whatever the launcher believes a terminal is, which
/// differs per launcher, is configured separately in several, and is
/// nothing at all in some. kuma knows which terminal it put in the
/// image, so it opens that one, and the entries never have to name a
/// terminal because the choice lives here instead of in them.
///
/// The window is held open after the verb exits. A terminal launched as
/// `<terminal> -e <command>` closes the instant the command returns; every
/// one of these prints something worth reading, and the ones that ask
/// for a password are exactly the ones whose window would otherwise
/// vanish as the password is finished.
pub(crate) const KUMA_LAUNCH: &str = r#"#!/usr/bin/bash
set -euo pipefail

if [ "$#" -eq 0 ]; then
    printf 'usage: kuma-launch <verb> [args...]\n' >&2
    exit 2
fi

# Not a fallback chain into xterm: an image either has the terminal its
# desktop set installed or it has no graphical session to launch from.
terminal=
if command -v kuma-term >/dev/null 2>&1; then
    terminal=kuma-term
fi
if [ -z "$terminal" ]; then
    printf "kuma-launch: this image ships no terminal to run 'kuma %s' in\n" "$1" >&2
    exit 1
fi

# The verb and its arguments are passed to the held script as arguments
# rather than pasted into it. Assembling a command line into a string is
# how an argument with a space in it becomes two arguments, and nothing
# here has to be a string.
# A LOGIN shell. Without `-l` nothing sources /etc/profile.d, so a
# desktop entry runs with a smaller PATH than the same person's terminal
# — on a machine with brew packages, `kuma edit` fell back to vi while
# the nano they installed sat unfound. A launcher that opens a terminal
# should hand over the environment that terminal would have had.
# shellcheck disable=SC2016  # the held shell expands these, not this one
exec "$terminal" -e /usr/bin/bash -lc '
"$@"
status=$?
printf "\n"
[ "$status" -eq 0 ] || printf "exited %s\n" "$status"
printf "[kuma] press enter to close "
read -r _
' kuma-launch kuma "$@"
"#;

/// The media keys. The shell owns volume and brightness in its own msg
/// interface — `kuma-shell msg volume-up` adjusts through the same
/// sysmon the bar's widgets read from, so key and widget cannot
/// disagree — so the binds go through it directly and the kuma-osd
/// helper that used to sit here is gone.
///
/// The helper was a script that adjusted with `wpctl` and
/// `brightnessctl` and drew nothing: a comment claimed the shell watched
/// the changes and drew its own OSD from a `[osd.kinds]` config key, and
/// no noctalia has ever had either. Nothing called the OSD, so for the
/// whole life of that script the keys adjusted silently — the change a
/// person can see was missing, which is the only part of a volume key
/// there is.
///
/// Titles are not decoration here. niri shows EVERY bind on the
/// Important Hotkeys overlay and generates the label from the action, so
/// an untitled `spawn` advertises itself as its own command line: the
/// clipboard bind read as its whole `sh -c` pipeline
/// on the first screen of a new machine. The five worth naming are
/// named, and the media keys are hidden outright — they are printed on
/// the keyboard, and ten of them crowd out everything worth reading.
/// The binds are spliced INTO the stock `binds {}` section during the
/// merge (niri rejects a second binds node) while the stock
/// wpctl/brightnessctl lines are sed-stripped.
///
/// `Mod+Ctrl+V` (clipboard history) left with noctalia and did not come
/// back, because kuma-shell has no such panel. A bind that advertises a
/// dead panel is the bug `no_bind_names_a_program_the_image_excludes`
/// exists for. kuma-clipboard-bridge stays for the apps that use it.
pub(crate) const NIRI_MEDIA_BINDS: &str = r#"    XF86AudioRaiseVolume allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "volume-up"; }

    XF86AudioLowerVolume allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "volume-down"; }

    XF86AudioMute allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "volume-mute"; }

    XF86AudioMicMute allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "mic-mute"; }

    XF86MonBrightnessUp allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "brightness-up"; }

    XF86MonBrightnessDown allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "brightness-down"; }

    XF86AudioPlay allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "media" "play-pause"; }

    XF86AudioStop allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "media" "stop"; }

    XF86AudioNext allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "media" "next"; }

    XF86AudioPrev allow-when-locked=true hotkey-overlay-title=null { spawn "kuma-shell" "msg" "media" "previous"; }

    Mod+Alt+R hotkey-overlay-title="Record the Screen" { spawn "/usr/libexec/kuma-record"; }

    Mod+Print hotkey-overlay-title="Screenshot a Region, then Annotate" { spawn "sh" "-c" "grim -g \"$(slurp)\" - | swappy -f -"; }

    Mod+S hotkey-overlay-title="Toggle Kuma Quick Settings" { spawn "kuma-shell" "msg" "quick-settings"; }

    Mod+Shift+W hotkey-overlay-title="Toggle Kuma Wallpapers" { spawn "kuma-shell" "msg" "settings" "wallpapers"; }
"#;

/// System-wide default apps: without associations, opening a PDF or a
/// link from the file manager is app-picker roulette. Flatpak-exported
/// desktop ids for the declared apps, native ids for the in-image tools.
///
/// A `.desktop` file's MimeType= line says an app *can* open a type;
/// this list says which one *wins*. So the entries worth having are the
/// contested types — a type with one claimant resolves to it unaided.
/// The browser is why most of this list exists, and 44.7.0 changed only
/// the browser's name: zen claims application/pdf, the raster image
/// types, and the audio/video types exactly as firefox did, every one
/// of which it would otherwise be free to take from Koguma or
/// Celluloid. The http/https/html entries say zen wins its own — the
/// one type xdg-open exists for, where the desktop's stated answer is
/// worth the obligation it puts on a declaration (install a browser).
/// Koguma's entries name the types its surface renders — pdf joined
/// them in 44.7.0, with Papers leaving and poppler-utils joining
/// NIRI_PACKAGES as the rasterizer it shells out to, and the svg and
/// video entries join them now, rasterized and played in-process.
///
/// The in-image entry is inode/directory: kitty-open.desktop used to
/// claim it alongside Koguma, and the entry below still says Koguma
/// wins — kitty's exit left the type uncontested, but the entry stays,
/// both as the guard against a future claimant winning by resolver
/// accident and because its winner is in the image, so the pin is free
/// of the dependence on a declaration's install list.
///
/// avif has no entry, so the desktop chooses between the apps that
/// claim it. Koguma does now, and Zen may too. svg+xml had no entry
/// either, until the viewer could show it and Zen was winning by
/// resolver accident. The entry below says the app that renders in the
/// pane wins, like the raster images above it.
///
/// The video entries name the five types the viewer plays in-process
/// through libav: the claim follows the surface, the same rule the
/// image entries follow. video/ogg and the audio types stay
/// Celluloid's on purpose — the pane plays sound inside a video, but
/// there is no pane for a bare audio file, and a claim traded for a
/// no-preview card is a regression, not a flip. Koguma plays only the
/// formats on its own list, with the image's FFmpeg: see
/// [`ffmpeg_libs`].
///
/// text/plain has no entry on purpose: nothing in the image claims it,
/// so a declared editor wins unopposed, and an entry would only pin an
/// app that a declaration is free not to install.
///
/// The browser's lines name the three browsers the installer offers
/// (#176), and the first one installed wins, as the desktop entry spec
/// has it. A machine installed with Firefox runs the published image
/// until its first update, and that image declares Zen: with one name
/// per line, its links would point at an app that isn't there.
///
/// Not baked as it is: [`mimeapps`] leaves out the lines that name no
/// app a machine declares.
pub(crate) const MIMEAPPS: &str = r#"[Default Applications]
x-scheme-handler/http=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;
x-scheme-handler/https=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;
text/html=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;
application/pdf=kuma-files.desktop
inode/directory=kuma-files.desktop
image/png=kuma-files.desktop
image/jpeg=kuma-files.desktop
image/webp=kuma-files.desktop
image/gif=kuma-files.desktop
image/tiff=kuma-files.desktop
image/svg+xml=kuma-files.desktop
video/mp4=kuma-files.desktop
video/webm=kuma-files.desktop
video/x-matroska=kuma-files.desktop
video/quicktime=kuma-files.desktop
video/x-msvideo=kuma-files.desktop
video/ogg=io.github.celluloid_player.Celluloid.desktop
audio/mpeg=io.github.celluloid_player.Celluloid.desktop
audio/flac=io.github.celluloid_player.Celluloid.desktop
audio/ogg=io.github.celluloid_player.Celluloid.desktop
audio/webm=io.github.celluloid_player.Celluloid.desktop
application/zip=org.gnome.FileRoller.desktop
"#;

/// The default apps that come with the image. Any other is a flatpak,
/// and is only there if the declaration names it.
pub(crate) const IMAGE_APPS: &[&str] = &["kuma-files", "org.gnome.FileRoller"];

/// The `type=app.desktop` lines of [`MIMEAPPS`], each with its apps in
/// the order they win.
pub(crate) fn default_apps() -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
    MIMEAPPS.lines().filter_map(|line| {
        let (_, handlers) = line.split_once('=')?;
        let apps = handlers
            .split(';')
            .filter(|h| !h.is_empty())
            .map(|h| h.strip_suffix(".desktop").expect("a desktop id"))
            .collect();
        Some((line, apps))
    })
}

/// The default apps for a machine with these flatpaks. A default nothing
/// installs would leave its type to whatever else claims it.
pub(crate) fn mimeapps(flatpaks: &[String], nostr: bool) -> String {
    let mut out = String::from("[Default Applications]\n");
    for (line, apps) in default_apps() {
        if apps.iter().any(|app| {
            IMAGE_APPS.contains(app)
                || flatpaks.iter().any(|f| crate::config::flatpak_app(f) == *app)
        }) {
            out.push_str(line);
            out.push('\n');
        }
    }
    if nostr {
        out.push_str("x-scheme-handler/nostrconnect=kuma-nostr-panel.desktop\n");
    }
    out
}

/// What `Mod+D` becomes.
///
/// Stock niri binds it to plain fuzzel, and the image no longer ships
/// fuzzel: the shell brought a launcher and fuzzel left with the menu
/// that was the only other thing using it. The key the hand already
/// goes to should open the thing that lists applications.
///
/// Substituted into the stock config rather than added beside it: niri
/// takes the last bind for a key, so a second `Mod+D` would leave the
/// original in the file, working or not depending on merge order.
pub(crate) const NIRI_MENU_BIND: &str = r#"Mod+D hotkey-overlay-title="Toggle Applications menu" { spawn "kuma-shell" "msg" "launcher"; }"#;

/// The stock line it replaces. Grepped for before the rewrite, so a niri
/// release that renames it fails the build instead of shipping media
/// whose main key does nothing.
///
/// Rewritten rather than left alone even though kuma once put its own
/// menu here: the stock line spawns a program this image does not have,
/// so leaving it is a dead key on the most-used bind there is.
pub(crate) const NIRI_STOCK_LAUNCHER: &str =
    r#"Mod+D hotkey-overlay-title="Run an Application: fuzzel" { spawn "fuzzel"; }"#;

/// niri's stock screen-reader toggle. kuma has never shipped orca, so
/// this has been a key that does nothing since the first niri image —
/// hidden from the overlay by its own `=null`, which is why it survived
/// this long. A dead accessibility key is worse than an absent one: it
/// tells a screen-reader user the machine has a screen reader.
pub(crate) const NIRI_STOCK_ORCA: &str = r#"Super+Alt+S allow-when-locked=true hotkey-overlay-title=null { spawn-sh "pkill orca || exec orca"; }"#;

/// niri's stock lock bind, and what kuma puts in its place.
///
/// This one is advertised on the Important Hotkeys overlay that opens on
/// every first login, so a dead key here is the first thing a new
/// machine shows a person. It was live until the shell replaced
/// swaylock, and swaylock is now excluded from the image outright, which
/// is exactly the shape of change that leaves a bind pointing at nothing.
///
/// The rewrite targets logind, not the shell: the lock screen listens
/// for the session's `Lock` signal, which is the same road the idle
/// timeout and PrepareForSleep take, and a locker that answers to one
/// trigger answers to all of them.
pub(crate) const NIRI_STOCK_LOCK: &str =
    r#"Super+Alt+L hotkey-overlay-title="Lock the Screen: swaylock" { spawn "swaylock"; }"#;
pub(crate) const NIRI_LOCK_BIND: &str =
    r#"Super+Alt+L hotkey-overlay-title="Lock the Screen" { spawn "loginctl" "lock-session"; }"#;

/// GTK theme settings travel two roads: Wayland-native apps read
/// gsettings (the dconf defaults cover those), but X11/XWayland GTK apps
/// only listen to an XSettings daemon — without one they render stock
/// light Adwaita. xsettingsd broadcasts the same dark values there.
pub(crate) const XSETTINGSD_CONF: &str = r#"Net/ThemeName "adw-gtk3-dark"
Net/IconThemeName "Adwaita"
Gtk/ApplicationPreferDarkTheme 1
Gtk/CursorThemeName "Adwaita"
Xft/DPI 98304
"#;

/// GTK's base-layer config, read by every GTK app on every backend when
/// higher-priority sources (XSettings, gsettings) don't reach it. The
/// value is 96 dpi << 10 above: without a broadcast DPI, X11 clients
/// compute one from XWayland's bogus virtual-monitor physical size and
/// render enormous.
pub(crate) const GTK3_SETTINGS_INI: &str = r#"[Settings]
gtk-theme-name = adw-gtk3-dark
gtk-application-prefer-dark-theme = true
gtk-icon-theme-name = Adwaita
"#;

pub(crate) const GTK4_SETTINGS_INI: &str = r#"[Settings]
gtk-application-prefer-dark-theme = true
"#;

/// The two X11 helpers below both start before XWayland does.
///
/// `xwayland-satellite` publishes `DISPLAY` into the session environment
/// when it comes up, which is after `spawn-at-startup` has already run
/// both of these. Waiting is the whole difference between a helper that
/// works and one that exits instantly on every login, so it is written
/// once: two copies of a 30-second timeout is two chances to fix half a
/// bug. Exit 0 rather than fail after the wait, because a session with
/// no XWayland at all is a session with nothing for either to do.
pub(crate) const WAIT_FOR_DISPLAY: &str = r#"for _ in $(seq 60); do
    [ -n "${DISPLAY:-}" ] && break
    DISPLAY=$(systemctl --user show-environment 2>/dev/null | sed -n 's/^DISPLAY=//p')
    [ -n "$DISPLAY" ] && export DISPLAY && break
    sleep 0.5
done
[ -n "${DISPLAY:-}" ] || exit 0
"#;

pub(crate) fn xsettings_launcher() -> String {
    format!(
        "#!/usr/bin/bash\nset -euo pipefail\n{WAIT_FOR_DISPLAY}\
         exec xsettingsd -c /usr/lib/kuma/xsettingsd.conf\n"
    )
}

/// Session half of host<->guest clipboard in `kuma vm`. spice-vdagent's
/// clipboard side is X11, so under niri it rides the xwayland-satellite
/// bridge — wait briefly for DISPLAY to appear in the session
/// environment. No vdagent port (real hardware) means exit quietly.
pub(crate) fn clipboard_bridge() -> String {
    format!(
        "#!/usr/bin/bash\nset -euo pipefail\n\
         [ -e /dev/virtio-ports/com.redhat.spice.0 ] || exit 0\n\
         {WAIT_FOR_DISPLAY}\
         exec spice-vdagent -x\n"
    )
}

/// The website's icon, a cream k on a green rounded square, drawn in
/// half-block characters with 24-bit color: 24 columns by 12 lines.
/// `scripts/fastfetch-logo.py` regenerates it from site/images/icon.png.
/// Identity you invoke: fastfetch is baked but nothing runs it at shell
/// startup.
pub(crate) const FASTFETCH_LOGO: &str = include_str!("../../assets/fastfetch-logo.ansi");

/// System-wide default via XDG_CONFIG_DIRS; a user config in
/// ~/.config/fastfetch still wins, same as every other config here. Keys
/// are Font Awesome 6 glyphs, written as JSON \u escapes so the source
/// names the codepoint (the penguin is the brands face, everything else
/// free-solid): the terminal's fontconfig fallback resolves them from
/// the fonts fontawesome-fonts-all already ships, so no font package
/// joins the image for a fetch line. A tofu box means the terminal
/// you're in isn't falling back. KUMA_FETCH writes the desktop and
/// terminal lines, because fastfetch can't name kumaUI or Higuma. No
/// line for kuma itself: the OS line already carries its version. The
/// padding top is the vertical centering, since fastfetch has none: the
/// info block runs 16 lines (17 while media plays) and the logo 12, so
/// (16 - 12) / 2 = 2.
pub(crate) const FASTFETCH_CONFIG: &str = r#"{
    "logo": {
        "type": "file-raw",
        "source": "/usr/lib/kuma/fastfetch-logo.txt",
        "padding": { "top": 2, "right": 3 }
    },
    "display": {
        "color": { "keys": "38;2;192;197;222" },
        "percent": { "type": 3 }
    },
    "modules": [
        "title",
        "separator",
        { "type": "os", "key": "" },
        { "type": "kernel", "key": "" },
        { "type": "uptime", "key": "" },
        { "type": "packages", "key": "", "format": "{all} ({rpm} rpm, {flatpak-all} flatpak, {brew-all} brew)" },
        "break",
        { "type": "command", "key": "", "text": "/usr/libexec/kuma-fetch desktop" },
        { "type": "command", "key": "", "text": "/usr/libexec/kuma-fetch terminal" },
        { "type": "shell", "key": "" },
        "break",
        { "type": "cpu", "key": "" },
        { "type": "gpu", "key": "" },
        { "type": "memory", "key": "" },
        { "type": "disk", "folders": "/var", "key": "" },
        { "type": "battery", "key": "" },
        { "type": "media", "key": "" }
    ]
}
"#;

/// The desktop and terminal lines on fastfetch's card. fastfetch shows
/// the window manager but not kumaUI, and names kumaUI's terminal by
/// its program name, kuma-term, with no version. A line that prints
/// nothing is left off the card.
///
/// The terminal is found the way fastfetch finds it, by walking up from
/// the caller past shells and fastfetch. Asking a nested fastfetch
/// doesn't work: it finds the outer fastfetch. Other terminals show
/// their program name.
pub(crate) const KUMA_FETCH: &str = r#"#!/usr/bin/bash
# Generated by kuma. The desktop and terminal lines for fastfetch's card.
set -uo pipefail
case "${1:-}" in
desktop)
    wm=$(fastfetch -c none -s wm --pipe true -l none 2>/dev/null | sed -n '1s/^[^:]*: //p')
    wm=${wm% (Wayland)}
    ui=$(kuma-shell --version 2>/dev/null | cut -d' ' -f2)
    line=$wm
    if [ -n "$ui" ]; then
        line="kumaUI $ui${wm:+ on $wm}"
    fi
    if [ -n "$line" ]; then
        echo "$line"
    fi
    ;;
terminal)
    pid=$PPID
    while [ "$pid" -gt 1 ] && read -r name <"/proc/$pid/comm"; do
        case $name in
        sh | bash | dash | zsh | fish | ksh | mksh | tcsh | csh | nu | xonsh | elvish | fastfetch | kuma-fetch | sudo | su | doas | run0 | login) ;;
        kuma-term)
            version=$(kuma-term --version 2>/dev/null | cut -d' ' -f2)
            echo "Higuma${version:+ $version}"
            exit 0
            ;;
        *)
            echo "$name"
            exit 0
            ;;
        esac
        stat=$(<"/proc/$pid/stat") || exit 0
        stat=${stat##*) }
        read -r _ pid _ <<<"$stat"
    done
    ;;
*)
    echo "usage: kuma-fetch desktop|terminal" >&2
    exit 2
    ;;
esac
"#;

/// Theme files for the curated desktop. All system-wide (never /etc/skel):
/// skel only reaches homes created after the image ships, so it strands
/// existing users on stale copies — image updates must retheme every
/// account. User dotfiles still win everywhere.
pub(crate) const WALLPAPER: &[u8] = include_bytes!("../../assets/kuma-wallpaper.jpg");

/// kuma's plymouth theme (assets/kuma-plymouth/, its pictures drawn by
/// scripts/render-art.py), embedded by build.rs as `(filename, bytes)`
/// pairs. Staged into the build context verbatim, installed to
/// /usr/share/plymouth/themes/kuma/, and set
/// as plymouth's default so it draws early boot and the LUKS prompt.
pub(crate) mod plymouth_theme {
    include!(concat!(env!("OUT_DIR"), "/plymouth_theme.rs"));
}

/// The install root every theme file COPY lands under.
pub(crate) const PLYMOUTH_THEME_DIR: &str = "kuma";

/// The color emoji face, vendored because no Fedora package ships it in
/// a form kuma's renderers can paint. The GPUI renderers (shell, greeter,
/// Koguma, kuma-term) rasterize glyphs through swash, which paints bitmap
/// emoji (CBDT/CBLC) but cannot rasterize COLRv1 — and Fedora's noto-emoji
/// packaging switched to COLRv1 on 2025-04-09: `google-noto-emoji-fonts`
/// has been the monochrome face since, and the color face
/// (`google-noto-color-emoji-fonts`, pulled in by
/// `default-fonts-core-emoji`) paints nothing through swash. So the CBDT
/// build is vendored here: upstream v2.048, tagged 20250623, commit
/// `c7a259fc809502bcb45d983f6a78f94dfceb1fbe`, sha256
/// `3ed77810c203e1a67735dc19d395f32c23f2d7c0c3696690f4f78e15e57ab816`,
/// installed at /usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf.
///
/// The COLRv1 face stays installed beside it on the niri arm, and that is
/// not a conflict: the kumaui font loader evicts any letter-less face it
/// cannot pull a color bitmap from, so the CBDT face is the one that
/// survives for kuma's renderers while every other renderer (pango, GTK)
/// keeps Fedora's default. See assets/CREDITS.md for the license
/// record; re-vendor by diffing against the pinned upstream commit.
pub(crate) const NOTO_COLOR_EMOJI: &[u8] =
    include_bytes!("../../assets/noto-emoji/NotoColorEmoji.ttf");

/// The nostr git transport, vendored the same way the emoji face is:
/// no Fedora package ships it, and the layer's whole point is that
/// plain git speaks the protocol kuma's daemon already serves. Three
/// statically-linked musl binaries ride in one upstream release
/// archive — `ngit`, the NIP-34/GRASP CLI, and the launchers git
/// discovers by filename: `git-remote-nostr` for a `nostr://` URL and,
/// from 3.3.0, `git-remote-grasp` for the experimental `grasp://` one
/// (each launcher contains almost nothing; it re-executes `ngit`
/// beside it on a hidden internal command, which is why the names
/// must install together, and why the archive is the vendored unit).
///
/// Upstream v3.3.0, released 2026-12-05, release archive
/// `ngit-v3.3.0-x86_64-unknown-linux-musl.tar.gz`, sha256
/// `9d55e462ba757667dc8390cc1d3e26842be0a05a2235b964100c0a3b75667fd5`
/// (the digest upstream's release page publishes itself). The archive
/// is vendored VERBATIM — never re-tarred — so the pin and upstream's
/// digest are one number; the build extracts it and the doctor reads
/// the versions back. Inert by default: no daemon, no unit, no keys —
/// the helper only runs when a human gives git a `nostr://` URL, so
/// the pair's attack surface while unused is zero. See
/// assets/ngit/LICENSE.md for the license record; re-vendor by
/// diffing against the pinned upstream tag.
///
/// The musl archive is x86_64-only, and that is fine until kuma ships
/// an aarch64 image: the extraction RUN's `--version` gates fail the
/// build loudly there — the same cost-at-build shape the nostrd
/// version guard carries — rather than baking binaries that cannot run.
pub(crate) const NGIT_RELEASE_TARBALL: &[u8] =
    include_bytes!("../../assets/ngit/ngit-v3.3.0-x86_64-unknown-linux-musl.tar.gz");

/// The vendored archive's upstream version, and the sha256 the build
/// verifies it against before extraction. One const pair so the pin
/// test, the Containerfile's extraction RUN, and the doctor's identity
/// check all read the same two numbers — a re-vendor moves them in one
/// commit or the tree refuses to agree with itself.
pub(crate) const NGIT_PIN_VERSION: &str = "3.3.0";
pub(crate) const NGIT_TARBALL_SHA256: &str =
    "9d55e462ba757667dc8390cc1d3e26842be0a05a2235b964100c0a3b75667fd5";

/// The second git transport: `git-remote-htree`, which git runs for an
/// `htree://` URL, and `htree`, the hashtree CLI. The helper does not
/// need the CLI to clone or push.
///
/// Fetched while the image builds, not vendored like ngit. The archive
/// is 26 MB, which would make the repository two thirds bigger and every
/// kuma binary that much bigger. The digest is checked before anything
/// is unpacked, so a changed file fails the build either way.
///
/// The archive is kept in a build cache (`HTREE_CACHE`) between builds.
/// The step comes after the package installs, so nearly every update
/// reruns it, and without the cache each rerun downloaded it again: an
/// update needed GitHub even when htree had not changed. Now only a
/// version bump, or an emptied cache, does. A cached file is used only
/// if its digest matches; anything else is downloaded again. A second
/// download server was considered and turned down (#140).
///
/// Only these two are unpacked. The archive also holds `htree-cashu`, a
/// wallet helper, and an installer. x86_64 only, as ngit is.
///
/// Nothing runs until somebody runs it. `htree` then looks for a newer
/// version at most once a day. It installs one only if its own
/// `auto_install` setting is on, which is off by default, and /usr is
/// read-only.
pub(crate) const HTREE_PIN_VERSION: &str = "0.5.28";
pub(crate) const HTREE_TARBALL_SHA256: &str =
    "f1585b08c9def830ce58fe350498c3ee81bffb720621583cf4701f678a73e63f";

/// Where the htree step keeps its download between builds. A cache
/// mount is never part of the image, and podman leaves no empty folder
/// behind (measured 2026-12-08).
pub(crate) const HTREE_CACHE: &str = "/var/cache/kuma-htree";

/// Rebrand the OS identity: kumaOS, not Fedora. ID_LIKE=fedora keeps tools
/// that sniff os-release (toolbox, distrobox, dnf COPR, …) working. Runs
/// last so every dnf layer before it still sees stock Fedora metadata.
///
/// Two independent axes, and keeping them apart is the point:
///
/// - **The number is kuma's**, taken from the binary that built the image,
///   so PRETTY_NAME says which kuma made this machine. The number alone,
///   deliberately: `io.kuma.builder` already carries the full
///   `<version> (<sha> <date>)` stamp for the "is this the binary with my
///   change in it" question (see build.rs), and a GRUB menu entry is the
///   wrong place to answer it. Between releases every build from main
///   therefore shows the same number, which is the same approximation
///   `--version` makes and is why the sha exists beside it.
/// - **The bear names the Fedora base**, keyed by VERSION_ID below. Two
///   machines reading (Callisto) share a base whatever their numbers say,
///   and a bear you did not expect means the base moved under you.
///
/// **VERSION_ID stays Fedora's** and must: it is machine-readable, and
/// toolbox, distrobox and COPR resolve against it. Only the display
/// fields carry kuma's version. `/usr/lib/fedora-release` likewise keeps
/// Fedora's number, because it exists to be parsed as one.
///
/// Bear names go alphabetically where a letter has a name worth using;
/// the pool is bears real, extinct, mythical and fictional. D and F are
/// skipped deliberately (Deninger and Fozzie were the only candidates and
/// neither earns a place). Assigned through K Kodiak, Fedora 51.
///
/// An unlisted base falls back to no bear, keeping "kumaOS <version>" so a
/// machine still says what built it.
pub(crate) const BRANDING: &str = r#"
RUN . /usr/lib/os-release \
    && case "${VERSION_ID}" in \
        44) CODENAME="Beorn" ;; \
        45) CODENAME="Callisto" ;; \
        46) CODENAME="Ephraim" ;; \
        47) CODENAME="Grizzly" ;; \
        48) CODENAME="Helarctos" ;; \
        49) CODENAME="Iorek" ;; \
        50) CODENAME="Jambavan" ;; \
        51) CODENAME="Kodiak" ;; \
        *) CODENAME="" ;; \
    esac \
    && sed -i \
        -e 's|^NAME=.*|NAME="kumaOS"|' \
        -e "s|^PRETTY_NAME=.*|PRETTY_NAME=\"kumaOS @KUMAVERSION@${CODENAME:+ ($CODENAME)}\"|" \
        -e "s|^VERSION=.*|VERSION=\"@KUMAVERSION@${CODENAME:+ ($CODENAME)}\"|" \
        -e 's|^ID=.*|ID=kuma|' \
        -e 's|^DEFAULT_HOSTNAME=.*|DEFAULT_HOSTNAME="{default_hostname}"|' \
        -e 's|^ANSI_COLOR=.*|ANSI_COLOR="0;38;2;126;224;168"|' \
        /usr/lib/os-release \
    && if [ -n "$CODENAME" ]; then sed -i \
        -e "s|^VERSION_CODENAME=.*|VERSION_CODENAME=$(printf %s "$CODENAME" | tr '[:upper:]' '[:lower:]')|" \
        /usr/lib/os-release; fi \
    && { grep -q '^ID_LIKE=' /usr/lib/os-release || echo 'ID_LIKE="fedora"' >> /usr/lib/os-release; } \
    && { [ ! -f /usr/lib/fedora-release ] || echo "kumaOS release ${VERSION_ID}${CODENAME:+ ($CODENAME)}" > /usr/lib/fedora-release; }
"#;

/// BRANDING with the building binary's version substituted in. Not a
/// const because the version is only knowable at compile time, and not a
/// `format!` because the block is dense with `${...}` the shell needs and
/// `format!` would demand every brace be doubled.
pub(crate) fn branding() -> String {
    BRANDING
        .replace("@KUMAVERSION@", env!("CARGO_PKG_VERSION"))
        .replace("{default_hostname}", crate::install::DEFAULT_HOSTNAME)
}

/// Homebrew lives in /home/linuxbrew — machine-local mutable state, so it
/// can't be image content. First boot installs it; the tarball is the
/// official "untar anywhere" method. Prefix owned by uid 1000, brew's
/// single-user model (same choice Bluefin makes).
///
/// The tarball is fetched at floating HEAD, deliberately, and that is an
/// accepted supply-chain trade rather than an oversight: brew is a rolling
/// tree whose releases are a daily re-tag, so a digest pin (the ngit
/// treatment) would freeze the installer or demand a human bump every day,
/// and the daily sync would turn every hash change into an emergency. What
/// the pin would buy — immunity to a Homebrew upstream compromise — is
/// traded for TLS to github.com plus brew's own release process. A hardened
/// deployment that wants the pin can mirror the tarball and serve a digest;
/// the verb and the unit both honor an image that carries one.
///
/// The in-script guard duplicates the unit's ConditionPathExists on
/// purpose: PID 1 evaluates conditions as init_t, and the script runs
/// unconfined, so the two can disagree (they did, for months — see the
/// service comment). Whichever check runs, an installed brew is left alone.
pub(crate) const BREW_SETUP_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
prefix=/home/linuxbrew/.linuxbrew

# This runs as root inside a tree the line at the bottom hands to uid
# 1000, so on the second boot every path here is one that uid can have
# replaced. Both guards (the -x below and the unit's own
# ConditionPathExists) live inside it too, which means that uid decides
# whether root runs this again.
#
# The concrete move is to delete the prefix and leave a symlink in its
# place: `mkdir -p` accepts an existing symlink-to-directory and `tar -C`
# chdirs through it, so root would extract Homebrew's tree at a path
# somebody else chose. That is a root-privileged write of fixed content
# rather than code execution, and on a machine whose account is in wheel
# (which every example declares) the attacker already has root, so no
# boundary is crossed there. It matters for a declaration that keeps its
# user out of wheel, and it is the one place kuma has root operating on
# paths a non-root uid owns.
#
# So: refuse rather than repair. A prefix that exists and is not root's
# is somebody's business, not this unit's, and saying so beats silently
# extracting into it.
#
# The guard above and the download below are deliberately not atomic,
# and that is safe rather than sloppy: between the check and the tar,
# every path this script writes through is root-owned (only root can
# create /home/linuxbrew under a root-owned /var/home), so a non-root
# uid has nothing to interleave with; once the tree has met chown -R it
# is uid-1000-owned, and the check refuses it. There is no window
# between the two states where root writes through a path anybody else
# chose.
for dir in /home/linuxbrew "$prefix" "$prefix/Homebrew" "$prefix/bin"; do
    [ -e "$dir" ] || continue
    if [ -L "$dir" ] || [ ! -d "$dir" ]; then
        echo "kuma: $dir is not a directory; refusing to set up Homebrew here" >&2
        exit 1
    fi
    if [ "$(stat -c %u "$dir")" != 0 ]; then
        echo "kuma: $dir is not root-owned; refusing to write into it as root" >&2
        exit 1
    fi
done

if [ -x "$prefix/bin/brew" ]; then exit 0; fi
mkdir -p "$prefix/Homebrew" "$prefix/bin"
curl -fsSL https://github.com/Homebrew/brew/tarball/HEAD \
    | tar -xz --strip-components=1 -C "$prefix/Homebrew"
ln -sf ../Homebrew/bin/brew "$prefix/bin/brew"
chown -R 1000:1000 /home/linuxbrew
"#;

pub(crate) const BREW_SETUP_SERVICE: &str = r#"[Unit]
Description=Install Homebrew
Wants=network-online.target
After=network-online.target
# The condition must not traverse a symlink: PID 1 checks it as init_t,
# which SELinux lets search home dirs and stat home files but not read
# home symlinks (lnk_file read), so any path through /home (itself a
# symlink to var/home) or ending at bin/brew (a symlink into Homebrew/)
# resolves as "missing" and the condition fails open — this service ran,
# and re-downloaded all of Homebrew, on every single boot. The real
# ruby entry point, named via /var/home, is symlink-free the whole way.
ConditionPathExists=!/var/home/linuxbrew/.linuxbrew/Homebrew/bin/brew

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-brew-setup
CPUWeight=25
IOWeight=25
# The installer's whole write surface is the prefix it extracts and
# chowns; strict holds the rest of the tree while root runs the
# curl-tar ladder. The network stays open — fetching the tarball is
# the job. The hole is the PHYSICAL path and it exists before this
# unit can start: tmpfiles.d/kuma-brew.conf creates /var/home/linuxbrew
# in sysinit, because a ReadWritePaths entry that names a path not yet
# on disk fails the namespace setup and the unit dies before its
# script runs — the v45.1.0 road's red, all three legs of it. /home is
# a symlink to /var/home here; naming the physical side leaves nothing
# for the resolution to decide.
NoNewPrivileges=yes
ProtectSystem=strict
PrivateTmp=yes
ReadWritePaths=/var/home/linuxbrew

[Install]
WantedBy=multi-user.target
"#;

/// The prefix's parent, created at boot before the setup unit's mount
/// namespace is assembled. A ReadWritePaths entry that names a path
/// not yet on disk fails the namespace setup and the unit dies before
/// its script runs — the v45.1.0 road's red, three legs of it
/// (install-and-boot, encrypted-boot, and the ISO lap's degraded
/// check, which is the same unit failing on the live image). tmpfiles
/// runs in sysinit.target, ahead of multi-user's units, and `d` on an
/// existing directory is a no-op: the first boot creates what the
/// namespace needs, every later boot changes nothing. Root-owned by
/// design — the setup script's own guard refuses a prefix that is not
/// root's, and this is what keeps it root's from the first second.
pub(crate) const BREW_TMPFILES: &str = "d /var/home/linuxbrew 0755 root root -\n";

/// Converge installed formulae to the declared list. Brew is
/// single-prefix, with no scope split that could stand in for
/// authority, so a state file remembers what the declaration installed
/// and only ever-declared formulae are removal candidates. Ad-hoc `brew
/// install` is untouched. The flatpak sync learned the same trick after
/// its scope proxy turned out to be one a store could break.
///
/// The upgrade is unscoped on purpose, and it is the one thing here
/// that reaches past the declaration. Ad-hoc formulae stay the owner's
/// to keep or remove; they were simply never getting updated, because
/// the upgrade used to name the declared list. Bare `brew upgrade` also
/// covers casks, which nothing else in kuma can even see. It runs in
/// `full` mode — the daily, gated run — along with `autoremove`, after
/// the state file is written so a failure cannot strand authority
/// tracking, and needs no `brew update` first because brew auto-updates
/// its taps before upgrading.
pub(crate) const BREW_SYNC_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
# The flatpak sync's marker check, word for word: the gate is the
# timer's, never the verb's. The marker is $2 because it is per-unit —
# see FLATPAK_SYNC_SCRIPT. See CONVERGE_GATE_SCRIPT.
marker=${2:-/run/kuma-converge-gate/skip}
if [ -e "$marker" ]; then
    exit 0
fi
brew=/home/linuxbrew/.linuxbrew/bin/brew
[ -x "$brew" ] || exit 0
# The flatpak sync's authority question, word for word: the machine's
# own declaration governs where it speaks, the baked list is the last
# resort, and a CLI failure fails the run. See FLATPAK_SYNC_SCRIPT.
declared=$(mktemp)
trap 'rm -f "$declared"' EXIT
/usr/bin/kuma sync --print-brews > "$declared"
state=/home/linuxbrew/.linuxbrew/.kuma-brews
[ -f "$state" ] || : > "$state"
# The convergence/currency split, the flatpak sync's word for word in
# spirit: converge for every caller, `full` — autoremove and the
# unscoped upgrade — for the daily, gated run. The state file is
# written only by a run that finished, so equal lists are a converged
# boot: no ruby, no vendor, no network.
if ! cmp -s "$declared" "$state"; then
    if [ -s "$declared" ]; then
        # -d '\n', the flatpak side's boundary rule: one entry per
        # line is the parse, whatever the entries turn out to be.
        xargs -d '\n' -a "$declared" "$brew" install
    fi
    while read -r formula; do
        grep -qxF "$formula" "$declared" && continue
        "$brew" uninstall "$formula" || true
    done < "$state"
    cp "$declared" "$state"
fi
if [ "${1:-}" = full ]; then
    "$brew" autoremove
    "$brew" upgrade
    touch /home/linuxbrew/.linuxbrew/.kuma-synced-full
fi
# The flatpak sync's records, kept where the brew user can write.
touch /home/linuxbrew/.linuxbrew/.kuma-synced
"#;

/// brew refuses to run as root; uid 1000 owns the prefix (brew's
/// single-user model). Numeric User= needs no passwd entry, so this
/// works on first boot even before kuma-user-sync creates the account.
/// HOME points inside the prefix so brew's cache lands somewhere the
/// uid can write regardless of which human account exists.
pub(crate) const BREW_SYNC_SERVICE: &str = r#"[Unit]
Description=Converge Homebrew formulae to the declared list
Wants=network-online.target
# kuma-user-sync puts the installer's kuma.toml in place on the first boot.
After=network-online.target kuma-brew-setup.service kuma-user-sync.service
StartLimitIntervalSec=1h
StartLimitBurst=6

[Service]
Type=oneshot
User=1000
Environment=HOME=/home/linuxbrew
ExecStart=/usr/libexec/kuma-brew-sync
Restart=on-failure
RestartSec=2min
CPUWeight=25
IOWeight=25

[Install]
WantedBy=multi-user.target
"#;

/// Same rationale as the flatpak timer: boot-only convergence goes
/// stale on machines that stay up. Same name-keeps-the-enablement
/// trick too, retargeting the timer at the gated daily unit.
/// The brew timer's calendar is `01:00`, not `daily`: both daily
/// convergers used to fire at midnight-plus-jitter, and on a resume
/// where Persistent fires both catch-ups at once, `flatpak update`
/// and `brew upgrade` ran as competing network and IO storms against
/// a btrfs home. The hour's stagger is the whole fix — the flatpak
/// side keeps its midnight calendar, and a job still running when the
/// other starts is one hour of margin, not one jitter away.
pub(crate) const BREW_SYNC_TIMER: &str = r#"[Unit]
Description=Daily Homebrew convergence

[Timer]
OnCalendar=01:00
Persistent=true
RandomizedDelaySec=1h
Unit=kuma-brew-sync-daily.service

[Install]
WantedBy=timers.target
"#;

/// The unit the daily brew timer fires. The gate runs as root (`+`
/// prefix: ExecStartPre runs as User= otherwise), because the skip
/// stamp it writes is machine state in /var/lib/kuma; the sync itself
/// stays uid 1000 — brew refuses root, and the prefix is owned by it.
pub(crate) const BREW_SYNC_DAILY_SERVICE: &str = r#"[Unit]
Description=Daily Homebrew convergence, deferred on battery or a metered connection, forced past 72h
Wants=network-online.target
After=network-online.target kuma-brew-setup.service
StartLimitIntervalSec=1h
StartLimitBurst=6

[Service]
Type=oneshot
User=1000
Environment=HOME=/home/linuxbrew
# Each daily unit owns its marker directory — see the flatpak daily's
# note: one shared rm -f could erase the other unit's skip decision
# mid-run. The gate runs as root (the + prefix) and passes the brew
# marker explicitly; the sync, as the brew uid, reads it back.
RuntimeDirectory=kuma-converge-gate-brew
ExecStartPre=+/usr/libexec/kuma-converge-gate /sys/class/power_supply /var/lib/kuma/brew-skipped /run/kuma-converge-gate-brew/skip /home/linuxbrew/.linuxbrew/.kuma-synced-full
ExecStart=/usr/libexec/kuma-brew-sync full /run/kuma-converge-gate-brew/skip
Restart=on-failure
RestartSec=2min
CPUWeight=25
IOWeight=25
"#;

/// Never for root. Homebrew's files belong to the first account, and root's
/// shells read this too, so running them would give that account root. The
/// comparison is false if the user ID cannot be read.
pub(crate) const BREW_PROFILE_SH: &str = r#"if [ "$(/usr/bin/id -u)" -gt 0 ] && [ -x /home/linuxbrew/.linuxbrew/bin/brew ]; then
    eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv)"
fi
"#;

pub(crate) const BREW_PROFILE_FISH: &str = r#"if test (/usr/bin/id -u) -gt 0; and test -x /home/linuxbrew/.linuxbrew/bin/brew
    /home/linuxbrew/.linuxbrew/bin/brew shellenv | source
end
"#;

/// What a kuma unit does on installer media, where nothing persists
/// and nothing should converge.
///
/// Total on purpose: a block cannot ship units without answering this,
/// because the unaccounted ones were exactly the ones the old
/// line-prefix parser could not see — `kuma-shell.service` and
/// `kuma-sleep-guard.service` are enabled by a compound `--global`
/// line, so no test ever asked what they do on media.
///
/// The reasons are read only by the self-test that keeps them from
/// being empty; a build has no use for them, and that is the point —
/// the reason is data a test can demand rather than a comment nobody
/// re-reads.
#[allow(dead_code)]
pub(super) enum Live {
    /// The live layer masks it: it converges something, and a live
    /// session converges nothing.
    Masked(&'static str),
    /// Enabled, and correct on media. The reason is load-bearing: it is
    /// the difference between "decided this is safe" and "never asked".
    Runs(&'static str),
    /// Skips itself on media via a condition in the unit's own text,
    /// which the self-test verifies rather than trusts.
    Conditioned(&'static str),
}

/// The units this block enables, with what each does on installer
/// media. External units (greenboot's, greetd's) are declared here too
/// when this block is what enables them.
type Units = &'static [(&'static str, Live)];

const MASKED_CONVERGES: Live = Live::Masked("a live session converges nothing");

fn header(e: &mut Emitter<'_>) {
    e.raw("# Generated by kuma. Edit kuma.toml instead.\n");
    e.raw(&format!("FROM {}\n", e.config.base_ref()));
    // What `kuma clean` and doctor's leftovers count filter by (#161),
    // first so every layer of the build carries it. A build that fails
    // leaves its finished steps behind as dangling images with nothing
    // above them, and with the label at the end those were unlabeled,
    // so a filtered prune could never reach them (measured 2026-12-09).
    // The value never changes, so it costs no cache. The other kuma
    // Containerfiles (delta, install, live) build FROM a kuma image and
    // inherit it.
    e.raw("LABEL io.kuma.image=\"1\"\n");
    // The base this image builds FROM, stamped onto the machine: doctor
    // compares it with the install-day record (`install.json`'s
    // base_ref) to answer "did my base move since I installed" — the
    // question 44.2.0 recorded as unanswerable, because nothing on a
    // booted machine named the FROM it was running. The reference
    // rather than the manifest digest: the digest is known only after
    // podman resolves it, while this is a pure function of the
    // declaration, and a base flip (a compose-seed move, an edited
    // `system.base`, a release crossing) changes the reference the
    // same way it changes the digest. Pure text means the goldens pin
    // it too.
    let base_from = e.stage("base-from", format!("{}\n", e.config.base_ref()));
    e.copy(&base_from, "/usr/lib/kuma/base-from");
}

/// Desktop layer first: it is large and changes rarely, so keeping it
/// before the user's packages preserves the build cache across edits.
fn desktop_niri(e: &mut Emitter<'_>) {
    let config = e.config;
    if config.system.desktop != Desktop::Niri {
        return;
    }
    let greetd = e.stage("greetd-config.toml", greetd_config(config));
    let niri_extras = e.stage("niri-extras.kdl", NIRI_EXTRAS);
    // The nostr layer's authored pieces ride the texts they belong to,
    // only when the declaration says so: the panel bind beside the
    // media binds, and the scheme handler line in the associations. A
    // user's own settings still win over every one of them.
    let clipboard = e.stage("kuma-clipboard-bridge", clipboard_bridge());
    let xsettings = e.stage("kuma-xsettings", xsettings_launcher());
    let xsettingsd = e.stage("xsettingsd.conf", XSETTINGSD_CONF);
    let binds_text = if config.nostr.enable {
        format!("{NIRI_MEDIA_BINDS}\n{NIRI_NOSTR_BIND}\n")
    } else {
        NIRI_MEDIA_BINDS.to_string()
    };
    let binds = e.stage("niri-binds.kdl", binds_text);
    let mimeapps =
        e.stage("mimeapps.list", mimeapps(&config.packages.flatpak, config.nostr.enable));
    let record = e.stage("kuma-record", RECORD_SCRIPT);
    let shell = e.stage("kuma-shell.service", SHELL_SERVICE);
    let keyring = e.stage("kuma-keyring.service", KEYRING_SERVICE);
    let keyring_preset = e.stage("50-kuma-desktop.preset", KEYRING_PRESET);
    let pam_lock = e.stage("kuma-lock", KUMA_LOCK_PAM);
    let pam_lock_touch = e.stage("kuma-lock-touch", KUMA_LOCK_TOUCH_PAM);
    let pam_greetd = e.stage("greetd.pam", GREETD_PAM);
    let pam_greetd_fedora = e.stage("greetd.fedora", FEDORA_GREETD_PAM);
    let empty_password = e.stage("kuma-empty-password", EMPTY_PASSWORD);
    let guard_service = e.stage("kuma-sleep-guard.service", SLEEP_GUARD_SERVICE);
    let guard = e.stage("kuma-sleep-guard", SLEEP_GUARD);
    let gtk3 = e.stage("gtk3-settings.ini", GTK3_SETTINGS_INI);
    let gtk4 = e.stage("gtk4-settings.ini", GTK4_SETTINGS_INI);
    let dconf_profile = e.stage("dconf-profile", DCONF_PROFILE);
    let dconf_dark = e.stage("dconf-kuma-dark", DCONF_DARK);
    let dconf_blueman = e.stage("dconf-kuma-blueman", DCONF_BLUEMAN);
    let autostart_blueman = e.stage("autostart-blueman", autostart_off("Blueman Applet"));
    // Shared with the desktop-common staging in the greeter-seam
    // block, which this arm copies from: re-staged here for the handle,
    // same contents, and the walk's same-content assert holds the two
    // to each other.
    let kargs = e.stage("kargs-desktop.toml", DESKTOP_KARGS);
    let fastfetch = e.stage("fastfetch-config.jsonc", FASTFETCH_CONFIG);
    let fastfetch_logo = e.stage("fastfetch-logo.txt", FASTFETCH_LOGO);
    let wallpaper = e.stage("kuma-wallpaper.jpg", WALLPAPER);
    // The vendored CBDT emoji face (see NOTO_COLOR_EMOJI): the only color
    // emoji font in the image that swash can paint.
    let emoji_font = e.stage("NotoColorEmoji.ttf", NOTO_COLOR_EMOJI);
    // The graphical greeter and everything it reads: the binary is
    // kumaUI's second binary from the same build as the shell, the
    // compositor config and the session wrapper are constants above,
    // the drop-in keeps a crashed greeter from stranding a boot, and
    // the tmpfiles entry creates its cache directory. See each const
    // for its why.
    let greeter_bin = e.supplied("kuma-greeter");
    let greeter_kdl = e.stage("greeter-niri.kdl", GREETER_NIRI_KDL);
    let greeter_session = e.stage("kuma-greeter-session", GREETER_SESSION);
    let greetd_restart = e.stage("greetd-restart.conf", GREETD_RESTART_DROPIN);
    let greeter_tmpfiles = e.stage("kuma-greeter-tmpfiles.conf", GREETER_TMPFILES);

    e.raw("\n");
    // niri's weak deps, which ride in past the package list unless
    // they are named here. alacritty because kuma's terminal is
    // kuma-term, baked beside the shell rather than packaged; waybar
    // and swaylock because the shell replaced them and dropping them
    // from NIRI_PACKAGES is not enough to remove them.
    // Measured: an image built without these excludes still had a bar
    // and a lock screen it never starts.
    e.raw(&desktop_install(NIRI_EXCLUDES, NIRI_PACKAGES));
    e.raw(&mesa_freeworld());
    e.raw(&ffmpeg_libs());
    // A theme named in four places and present in none is a desktop
    // that silently falls back to light Adwaita, so prove the
    // package put the directory where the four names point.
    e.raw("RUN test -d /usr/share/themes/adw-gtk3-dark\n");
    e.copy(&greetd, "/etc/greetd/config.toml");
    e.copy(&greetd_restart, "/usr/lib/systemd/system/greetd.service.d/10-kuma-restart.conf");
    e.copy(&greeter_tmpfiles, "/usr/lib/tmpfiles.d/kuma-greeter.conf");
    e.copy(&greeter_kdl, "/usr/share/kumaos/greeter-niri.kdl");
    // The greeter compositor's config is validated at build time like
    // the session config below: a kdl that stopped parsing ships as a
    // boot nobody can log in from, so the failure is the build's.
    e.raw("RUN niri validate --config /usr/share/kumaos/greeter-niri.kdl\n");
    e.copy_exec(&greeter_session, "/usr/libexec/kuma-greeter-session");
    e.copy(&kargs, "/usr/lib/bootc/kargs.d/10-kuma-desktop.toml");
    e.copy(&niri_extras, "/usr/lib/kuma/niri-extras.kdl");
    e.copy(&wallpaper, "/usr/share/backgrounds/kuma/kuma-wallpaper.jpg");
    e.copy(&emoji_font, "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf");
    // The shell: built from the kumaui tree and staged into the build
    // context beside the running kuma, the same road kuma-nostrd rides
    // — the release ships its binaries together, and a build whose
    // sibling is missing is a checkout, not a release. The failure is
    // honest and early: this COPY would name a file the context never
    // carried.
    let shell_bin = e.supplied("kuma-shell");
    e.copy_exec(&shell_bin, "/usr/bin/kuma-shell");
    // The greeter rides the same road: kumaUI's build produces both
    // binaries, and an image that ships one without the other ships a
    // greeter config pointing at a binary that is not there.
    e.copy_exec(&greeter_bin, "/usr/bin/kuma-greeter");
    // Koguma, the file manager: the third kumaui binary and the first
    // kumaui app the image offers the user — and the default: the
    // mimeapps pin below hands inode/directory to kuma-files.desktop,
    // Thunar having left the set in the same release. The desktop
    // entry and the icon ride from the kumaui tree
    // beside the binary: the entry is the app's identity — the name
    // the launcher shows, the keywords it matches, the MimeType it
    // claims — and it ships from the tree that builds the app, not
    // regenerated here.
    let files_bin = e.supplied("kuma-files");
    e.copy_exec(&files_bin, "/usr/bin/kuma-files");
    let files_desktop = e.supplied("kuma-files.desktop");
    e.copy(&files_desktop, "/usr/share/applications/kuma-files.desktop");
    let files_icon = e.supplied("kuma-files.png");
    e.copy(&files_icon, "/usr/share/icons/hicolor/256x256/apps/kuma-files.png");
    // The entry is kumaui's own, but the image installs it, so the
    // image's standard for entries holds here too — the same three
    // questions the seam block asks of the entries it generates: the
    // entry validates, the Exec it names is the binary copied just
    // above it, and the icon the entry asks for sits where the theme
    // will look for it. A malformed entry is not an error anywhere at
    // runtime — the launcher silently skips it, so the verb is simply
    // not there and nothing says why.
    e.raw(
        "RUN desktop-file-validate /usr/share/applications/kuma-files.desktop \\\n    && test -x /usr/bin/kuma-files \\\n    && test -f /usr/share/icons/hicolor/256x256/apps/kuma-files.png\n",
    );
    e.raw(KUMA_FILES_LIBS_CHECK);
    // kuma-term, the terminal: the fourth kumaui binary, baked rather
    // than packaged. The sed above retargets niri's stock alacritty
    // bind at it, and kuma-launch resolves it as the first terminal
    // candidate, so the entry needs no MimeType claim and no field
    // code — the launcher finds it by name, the verbs run inside it.
    // Entry and icon ride from the kumaui tree beside the binary,
    // same as Koguma's, and the same three questions hold.
    let term_bin = e.supplied("kuma-term");
    e.copy_exec(&term_bin, "/usr/bin/kuma-term");
    let term_desktop = e.supplied("kuma-term.desktop");
    e.copy(&term_desktop, "/usr/share/applications/kuma-term.desktop");
    let term_icon = e.supplied("kuma-term.png");
    e.copy(&term_icon, "/usr/share/icons/hicolor/256x256/apps/kuma-term.png");
    e.raw(
        "RUN desktop-file-validate /usr/share/applications/kuma-term.desktop \\\n    && test -x /usr/bin/kuma-term \\\n    && test -f /usr/share/icons/hicolor/256x256/apps/kuma-term.png\n",
    );
    // Kamuy, the monitor: the fifth kumaui binary, riding the first
    // release whose own build.sh installs the same trio this stages —
    // v0.4.0 graduated the packaging, so the image is no longer
    // hand-placing anything the tree does not produce. The entry
    // claims no MimeType (observation only: apps, not processes) and
    // no field code, so there is no mimeapps question, and the same
    // three questions hold.
    let monitor_bin = e.supplied("kuma-monitor");
    e.copy_exec(&monitor_bin, "/usr/bin/kuma-monitor");
    let monitor_desktop = e.supplied("kuma-monitor.desktop");
    e.copy(&monitor_desktop, "/usr/share/applications/kuma-monitor.desktop");
    let monitor_icon = e.supplied("kuma-monitor.png");
    e.copy(&monitor_icon, "/usr/share/icons/hicolor/256x256/apps/kuma-monitor.png");
    e.raw(
        "RUN desktop-file-validate /usr/share/applications/kuma-monitor.desktop \\\n    && test -x /usr/bin/kuma-monitor \\\n    && test -f /usr/share/icons/hicolor/256x256/apps/kuma-monitor.png\n",
    );
    e.copy_exec(&clipboard, "/usr/libexec/kuma-clipboard-bridge");
    e.copy(&fastfetch, "/etc/xdg/fastfetch/config.jsonc");
    e.copy(&fastfetch_logo, "/usr/lib/kuma/fastfetch-logo.txt");
    e.copy_exec(&xsettings, "/usr/libexec/kuma-xsettings");
    e.copy(&xsettingsd, "/usr/lib/kuma/xsettingsd.conf");
    e.copy(&binds, "/usr/lib/kuma/niri-binds.kdl");
    e.copy_exec(&record, "/usr/libexec/kuma-record");
    // The shell as a supervised unit, and the guard that refuses to
    // sleep without it. `--global` because the shell is a user unit
    // and every account on this image should get it; the sleep guard
    // is system-wide because sleep is.
    e.copy(&shell, "/usr/lib/systemd/user/kuma-shell.service");
    e.copy(&keyring, "/usr/lib/systemd/user/kuma-keyring.service");
    e.copy(&keyring_preset, "/usr/lib/systemd/user-preset/50-kuma-desktop.preset");
    e.preset_global(&["kuma-keyring.service"]);
    e.copy(&guard_service, "/usr/lib/systemd/system/kuma-sleep-guard.service");
    e.copy_exec(&guard, "/usr/libexec/kuma-sleep-guard");
    e.enable_global_then_system(&["kuma-shell.service"], &["kuma-sleep-guard.service"]);
    e.copy(&gtk3, "/etc/gtk-3.0/settings.ini");
    e.copy(&gtk4, "/etc/gtk-4.0/settings.ini");
    e.copy(&mimeapps, "/etc/xdg/mimeapps.list");
    e.copy(&dconf_profile, "/etc/dconf/profile/user");
    // Checked, then replaced. keyring_pam after it reads the new file.
    let fedora_mount = e.mount(&pam_greetd_fedora, "/tmp/greetd.fedora");
    e.raw(&format!("RUN {fedora_mount}{GREETD_PAM_CHECK}"));
    e.copy_exec(&empty_password, "/usr/libexec/kuma-empty-password");
    e.copy(&pam_greetd, "/usr/lib/pam.d/greetd");
    e.raw(&keyring_pam("greetd"));
    // And the activation road cut, so the PAM spawn is the only thing
    // that can create the daemon this layer's unlock depends on — with
    // the adopt half shipped as kuma-keyring.service, because the cut
    // also removed the only road that connected the half-started PAM
    // daemon to the bus on this desktop.
    e.raw(&keyring_no_activation());
    // The lock screen's own service, beside the other PAM stack this
    // layer touches. Inert until kuma-shell is what kuma-shell.service
    // runs; see KUMA_LOCK_PAM for why it ships ahead of that switch.
    e.copy(&pam_lock, "/etc/pam.d/kuma-lock");
    e.copy(&pam_lock_touch, "/usr/lib/pam.d/kuma-lock-touch");
    e.copy(&dconf_dark, "/etc/dconf/db/local.d/10-kuma-dark");
    e.copy(&dconf_blueman, "/etc/dconf/db/local.d/10-kuma-blueman");
    e.raw("RUN dconf update\n");
    e.copy(&autostart_blueman, "/etc/xdg/autostart/blueman.desktop");
    // The packaged default config is complete (all keybindings); Kuma's
    // config is that plus our session extras, validated at build time.
    // Fedora's default config already spawns waybar — drop that line (and
    // its comment) or the bar starts twice; Kuma's extras spawn it.
    // Upstream's terminal is alacritty; Kuma ships kuma-term, so rewrite the
    // spawn (and its hotkey-overlay title). grep first: if a niri update
    // stops naming alacritty, fail the build instead of silently
    // shipping a Mod+T that spawns a terminal the image doesn't have.
    // The same grep-before-sed guard covers the two boot-polish tweaks:
    // uncomment the stock skip-at-startup (the overlay is noise during
    // login handoff) and give the layout the shell's wallpaper base, so
    // the gap between niri.service coming up and kuma-shell painting the
    // real wallpaper reads as a fade instead of a black flash. Both are
    // seded rather than appended to NIRI_EXTRAS because niri rejects a
    // second top-level `layout`/`hotkey-overlay` node, and the default
    // config already has both.
    // The machine's keymap stanza, when the declaration names one:
    // the session config's include (in NIRI_EXTRAS, ahead of the
    // local.kdl include) resolves at the validate below, so a stanza that
    // stopped parsing fails the build rather than shipping a session
    // that refuses its own reload. The TTY and boot layers of the same
    // value ride in the keymap block further down; the greeter's
    // wrapper appends this file to its runtime copy at start.
    if let Some(keymap) = &e.config.system.keymap {
        let km = e.stage("keymap.kdl", crate::keymap::stanza(keymap));
        e.copy(&km, crate::keymap::KEYMAP_KDL);
    }
    e.raw(
        &format!("RUN grep -q '\"alacritty\"' /usr/share/doc/niri/default-config.kdl \\\n    && grep -qF '{NIRI_STOCK_LAUNCHER}' /usr/share/doc/niri/default-config.kdl \\\n    && grep -qF '{NIRI_STOCK_LOCK}' /usr/share/doc/niri/default-config.kdl \\\n    && grep -qF '{NIRI_STOCK_ORCA}' /usr/share/doc/niri/default-config.kdl \\\n    && grep -qF '// skip-at-startup' /usr/share/doc/niri/default-config.kdl \\\n    && grep -q '^layout {{' /usr/share/doc/niri/default-config.kdl \\\n    && mkdir -p /etc/niri \\\n    && sed -e 's/alacritty/kuma-term/g' -e '/starts waybar/d' -e '/^spawn-at-startup \"waybar\"$/d' -e '/XF86Audio/d' -e '/XF86MonBrightness/d' -e 's|// skip-at-startup|skip-at-startup|' -e '/^layout {{/a\\    background-color \"#11111B\"' -e 's|{NIRI_STOCK_LAUNCHER}|{NIRI_MENU_BIND}|' -e 's|{NIRI_STOCK_LOCK}|{NIRI_LOCK_BIND}|' -e '/pkill orca/d' -e '/^binds {{/r /usr/lib/kuma/niri-binds.kdl' /usr/share/doc/niri/default-config.kdl > /etc/niri/config.kdl \\\n    && cat /usr/lib/kuma/niri-extras.kdl >> /etc/niri/config.kdl \\\n    && niri validate --config /etc/niri/config.kdl\n"),
    );
    // Every "attach a file" button in every app did nothing, silently.
    //
    // niri's own portals.conf prefers the GNOME backend for everything
    // it does not name, and that backend does not implement FileChooser:
    // it delegates to org.gnome.Nautilus. kuma has never shipped
    // Nautilus — not when the file manager was Thunar, and not now it
    // is Koguma — so the name is not activatable and the request dies
    // inside the backend. The
    // only trace anywhere is "Delegated FileChooser call failed: The
    // name is not activatable" in the *user* journal, which is why this
    // survived two desktops and a bare-metal install unnoticed.
    //
    // The `default=gnome;gtk;` fallback cannot save it. Fallback is
    // resolved from the .portal files, gnome.portal advertises
    // FileChooser, and the failure only happens later, one level down,
    // where the router cannot see it. So the interface has to be
    // pointed at gtk by name. gtk implements it for real, is already
    // installed for Access and Notification, and is already running.
    //
    // Derived from niri's file rather than copied beside it: the
    // highest-precedence file wins outright instead of merging, so a
    // hand-copy would silently freeze whatever niri's defaults were the
    // day it was written. Both greps fail the build instead of shipping
    // a dead picker: the first if niri stops shipping the file this is
    // derived from, the second if the gtk backend stops implementing
    // the one interface being routed to it.
    //
    // ScreenCast and RemoteDesktop are pinned to gnome by NAME, for the
    // opposite reason: gnome implements both (niri speaks Mutter's
    // interfaces through it), and the implicit route — `default=gnome;gtk`
    // — works only as long as niri's file keeps gnome first. A niri
    // update that reorders the fallback would silently route the camera
    // and the screen to gtk, which implements neither, and nothing
    // would name the failure. The two greps against gnome.portal are
    // the twin: if xdg-desktop-portal-gnome stops advertising either
    // interface, the pin points at nothing and the build says so here.
    e.raw(
        "RUN grep -q '^\\[preferred\\]' /usr/share/xdg-desktop-portal/niri-portals.conf \\\n    && grep -q 'org.freedesktop.impl.portal.FileChooser' /usr/share/xdg-desktop-portal/portals/gtk.portal \\\n    && grep -q 'org.freedesktop.impl.portal.ScreenCast' /usr/share/xdg-desktop-portal/portals/gnome.portal \\\n    && grep -q 'org.freedesktop.impl.portal.RemoteDesktop' /usr/share/xdg-desktop-portal/portals/gnome.portal \\\n    && mkdir -p /etc/xdg-desktop-portal \\\n    && { cat /usr/share/xdg-desktop-portal/niri-portals.conf; echo 'org.freedesktop.impl.portal.FileChooser=gtk;'; echo 'org.freedesktop.impl.portal.ScreenCast=gnome;'; echo 'org.freedesktop.impl.portal.RemoteDesktop=gnome;'; } > /etc/xdg-desktop-portal/niri-portals.conf\n",
    );
    // Upstream niri-session imports the ENTIRE greeter environment into
    // the systemd user manager — deprecated (warns in the journal every
    // login) and indiscriminate. Scope it: the XDG_* trio is how
    // niri.service finds the logind session; PATH carries the login
    // shell's profile.d additions (brew) into everything niri spawns.
    // Idempotent by shape, not by guard: the sed's pattern only
    // matches the UNPATCHED line, so it is a no-op on a base that
    // already carries the patch, and the assert after it
    // keeps the loud failure if a niri update rewords the script.
    e.raw(
        "RUN sed -i 's/^    systemctl --user import-environment$/    systemctl --user import-environment PATH XDG_SESSION_ID XDG_SEAT XDG_VTNR/' /usr/bin/niri-session \\\n    && grep -q '    systemctl --user import-environment PATH XDG_SESSION_ID XDG_SEAT XDG_VTNR' /usr/bin/niri-session\n",
    );
    e.raw(
        "RUN systemctl set-default graphical.target && systemctl enable greetd.service firewalld.service power-profiles-daemon.service bluetooth.service cups.service avahi-daemon.service chronyd.service\n",
    );
    // polkit 127's direction: the helper arrives per connection as a
    // sandboxed socket-activated oneshot instead of a permanent setuid
    // binary. The shell prefers the socket when it is present, so the
    // enablement flips its path, and the setuid bit goes with it - a
    // fallback that cannot work is worse than no fallback, because it
    // answers nothing and looks like it can.
    e.raw(
        "RUN systemctl enable polkit-agent-helper.socket \\\n    && chmod u-s /usr/lib/polkit-1/polkit-agent-helper-1\n",
    );
}

/// Both flatpak spans ride this gate rather than their own: an emptied
/// list must still converge, so "is anything declared" is the wrong
/// question for a feature whose job includes taking things back.
fn wants_flatpak(config: &Config) -> bool {
    config.system.desktop != Desktop::None || !config.packages.flatpak.is_empty()
}

fn flatpak_remote(e: &mut Emitter<'_>) {
    if !wants_flatpak(e.config) {
        return;
    }
    if e.config.system.desktop == Desktop::None {
        e.raw("\n");
        e.raw(&dnf_install("flatpak"));
    }
    // Preconfigured-remote mechanism: flatpak reads /etc/flatpak/remotes.d,
    // so Flathub (with its GPG key) and Orchard ship as image content.
    // Fedora's registry carries much of what Flathub does, so the unit
    // that injects it at boot is masked, or non-interactive installs
    // become ambiguous between the two. Orchard carries apps Flathub
    // doesn't, so it doesn't make the same names ambiguous.
    let flathub = e.stage("flathub.flatpakrepo", FLATHUB_REPO);
    e.copy(&flathub, &remote_file(crate::config::FLATHUB));
    let orchard = e.stage("orchard-rocks.flatpakrepo", ORCHARD_REPO);
    e.copy(&orchard, &remote_file(crate::config::ORCHARD));
    flatpak_stores(e);
    e.raw("RUN systemctl mask flatpak-add-fedora-repos.service\n");
}

/// Where the image keeps a Flatpak store's file. Flatpak sets up each
/// file here itself, and the sync installs only from stores that have one.
pub(crate) fn remote_file(name: &str) -> String {
    format!("/etc/flatpak/remotes.d/{name}.flatpakrepo")
}

/// The other stores kuma.toml names, written to /etc/flatpak/remotes.d
/// like Flathub and Orchard, so Flatpak sets them up itself and a store
/// only arrives with a build.
///
/// An OCI registry becomes a file naming it, with NoDeps, because it has
/// no signing key: Flatpak then never takes another app's runtime from
/// it, so its TLS-only trust stays with its own apps. Orchard's file
/// says the same.
///
/// A .flatpakrepo file is downloaded, then read by Flatpak itself into
/// a throwaway installation, and the build stops unless that store
/// checks signatures and uses https. Flatpak reads only the
/// [Flatpak Repo] group, and the last Url= in it: grepping the file
/// passed a key in another group (Flatpak then sets gpg-verify=false)
/// and a later http Url, so the answer has to be Flatpak's own. The
/// names and addresses are validated, so single quotes are enough.
pub(crate) fn flatpak_stores(e: &mut Emitter<'_>) {
    for (name, url) in &e.config.packages.flatpak_remotes {
        let path = remote_file(name);
        if url.starts_with("https://") && url.ends_with(".flatpakrepo") {
            e.raw(&format!(
                "RUN f='{path}' && d=$(mktemp -d) \\\n    \
                 && curl -fsSL --proto =https --retry 3 -o \"$f\" '{url}' \\\n    \
                 && FLATPAK_USER_DIR=\"$d\" flatpak remote-add --user --from probe \"$f\" >/dev/null 2>&1 \\\n    \
                 && grep -qx 'gpg-verify=true' \"$d/repo/config\" \\\n    \
                 && grep -Eq '^url=(oci\\+)?https://' \"$d/repo/config\" \\\n    \
                 && rm -rf \"$d\" \\\n    \
                 || {{ rm -rf \"$f\" \"$d\"; echo \"{url} has no signing key or no https address, so kuma won't add the store {name}\" >&2; exit 1; }}\n"
            ));
        } else {
            let file = format!("flatpak-store-{name}.flatpakrepo");
            let text = format!("[Flatpak Repo]\nTitle={name}\nUrl={url}\nNoDeps=true\n");
            let staged = e.stage(&file, text);
            e.copy(&staged, &path);
        }
    }
}

fn flatpak_sync(e: &mut Emitter<'_>) {
    let config = e.config;
    if !wants_flatpak(config) {
        return;
    }
    let mut list = config.packages.flatpak.join("\n");
    if !list.is_empty() {
        list.push('\n');
    }
    let flatpaks = e.stage("flatpaks", list);
    let sync = e.stage("kuma-flatpak-sync", FLATPAK_SYNC_SCRIPT);
    let sync_service = e.stage("kuma-flatpak-sync.service", FLATPAK_SYNC_SERVICE);
    let sync_timer = e.stage("kuma-flatpak-sync.timer", FLATPAK_SYNC_TIMER);
    let gate = e.stage("kuma-converge-gate", CONVERGE_GATE_SCRIPT);
    let daily_service = e.stage("kuma-flatpak-sync-daily.service", FLATPAK_SYNC_DAILY_SERVICE);
    // Both stores, always present: the overrides converger treats
    // absence as "nothing to do", and an image with no declared
    // overrides is exactly the image that must take the last ones back.
    let mut stores: Vec<(String, Content)> = Vec::new();
    for scope in [crate::config::Scope::System, crate::config::Scope::User] {
        let apps: Vec<(String, Content)> = config
            .overrides
            .iter()
            .filter(|(_, over)| over.scope == scope)
            .map(|(app, over)| (app.clone(), Content::Text(crate::overrides::render(over))))
            .collect();
        stores.push((scope.as_str().to_string(), Content::Tree(apps)));
    }
    let overrides = e.stage_tree("overrides", stores);
    let over_service = e.stage("kuma-flatpak-overrides.service", FLATPAK_OVERRIDES_SERVICE);
    let over_user = e.stage("kuma-flatpak-overrides-user.service", FLATPAK_OVERRIDES_USER_SERVICE);

    // Ship the declaration and sync even when the list is empty:
    // convergence means an emptied list removes the apps too.
    e.copy(&flatpaks, "/usr/lib/kuma/flatpaks");
    e.copy_exec(&sync, "/usr/libexec/kuma-flatpak-sync");
    e.copy(&sync_service, "/usr/lib/systemd/system/kuma-flatpak-sync.service");
    e.copy(&sync_timer, "/usr/lib/systemd/system/kuma-flatpak-sync.timer");
    e.copy_exec(&gate, "/usr/libexec/kuma-converge-gate");
    e.copy(&daily_service, "/usr/lib/systemd/system/kuma-flatpak-sync-daily.service");
    e.enable(&["kuma-flatpak-sync.service", "kuma-flatpak-sync.timer"]);
    // Overrides ride the same gate rather than their own. An
    // emptied [overrides] table has keys to take back, and gating
    // on "are any declared" would delete the converger in the same
    // build that gives it its last job.
    e.copy(&overrides, "/usr/lib/kuma/overrides");
    e.copy(&over_service, "/usr/lib/systemd/system/kuma-flatpak-overrides.service");
    e.copy(&over_user, "/usr/lib/systemd/user/kuma-flatpak-overrides.service");
    // --global enables it for every account that logs in, which is
    // the only way a unit reaches a home directory without root
    // writing into one.
    e.enable_system_then_global(
        &["kuma-flatpak-overrides.service"],
        &["kuma-flatpak-overrides.service"],
    );
}

pub(super) fn brew(e: &mut Emitter<'_>) {
    let config = e.config;
    if !(config.system.brew || !config.packages.brew.is_empty()) {
        return;
    }
    let setup = e.stage("kuma-brew-setup", BREW_SETUP_SCRIPT);
    let setup_service = e.stage("kuma-brew-setup.service", BREW_SETUP_SERVICE);
    let profile_sh = e.stage("brew-profile.sh", BREW_PROFILE_SH);
    let profile_fish = e.stage("brew-profile.fish", BREW_PROFILE_FISH);
    let mut list = config.packages.brew.join("\n");
    if !list.is_empty() {
        list.push('\n');
    }
    let brews = e.stage("brews", list);
    let sync = e.stage("kuma-brew-sync", BREW_SYNC_SCRIPT);
    let sync_service = e.stage("kuma-brew-sync.service", BREW_SYNC_SERVICE);
    let sync_timer = e.stage("kuma-brew-sync.timer", BREW_SYNC_TIMER);
    let gate = e.stage("kuma-converge-gate", CONVERGE_GATE_SCRIPT);
    let daily_service = e.stage("kuma-brew-sync-daily.service", BREW_SYNC_DAILY_SERVICE);
    let tmpfiles = e.stage("kuma-brew-tmpfiles.conf", BREW_TMPFILES);

    // git-core: brew needs git at runtime to update itself.
    // tar: the setup script unpacks brew's tarball with it. fedora-bootc
    // happened to ship both; a base composed from Fedora's minimal
    // manifest ships neither, so this layer pays for its own tools.
    e.raw("\n");
    e.raw(&dnf_install("git-core tar"));
    e.copy_exec(&setup, "/usr/libexec/kuma-brew-setup");
    e.copy(&setup_service, "/usr/lib/systemd/system/kuma-brew-setup.service");
    e.copy(&profile_sh, "/etc/profile.d/kuma-brew.sh");
    e.copy(&profile_fish, "/etc/fish/conf.d/kuma-brew.fish");
    // Declaration and sync ship even when the list is empty, same as
    // flatpaks: an emptied list must still remove what it installed.
    e.copy(&brews, "/usr/lib/kuma/brews");
    e.copy_exec(&sync, "/usr/libexec/kuma-brew-sync");
    e.copy(&sync_service, "/usr/lib/systemd/system/kuma-brew-sync.service");
    // The namespace's hole must exist before the unit that names it
    // can start — see BREW_TMPFILES.
    e.copy(&tmpfiles, "/usr/lib/tmpfiles.d/kuma-brew.conf");
    e.copy(&sync_timer, "/usr/lib/systemd/system/kuma-brew-sync.timer");
    e.copy_exec(&gate, "/usr/libexec/kuma-converge-gate");
    e.copy(&daily_service, "/usr/lib/systemd/system/kuma-brew-sync-daily.service");
    e.enable(&["kuma-brew-setup.service", "kuma-brew-sync.service", "kuma-brew-sync.timer"]);
}

fn rpm(e: &mut Emitter<'_>) {
    if e.config.packages.rpm.is_empty() {
        return;
    }
    e.raw("\n");
    e.raw(&dnf_install(&e.config.packages.rpm.join(" ")));
}

/// Named rather than inherited. openssh-server is in the composed base
/// and Fedora's RPM preset already enables it, so every kuma image has
/// run a listening network service that nothing here chose. This
/// changes no behaviour; it makes the choice kuma's, and testable. A
/// preset flip upstream would otherwise silently change what a kuma
/// machine exposes, in either direction: a base that stopped enabling
/// sshd would take `kuma vm` and the boot smoke stage with it, since
/// both reach the guest over ssh.
///
/// Placed before the declaration's own [services] block on purpose.
/// That boundary is what separates a curated default from kuma's
/// floor: a desktop's units are enabled above it and an owner's
/// `disable` can override them, while greenboot, fwupd, and the
/// timezone adoption come after and cannot be turned off. sshd is a
/// default, not a floor.
fn sshd(e: &mut Emitter<'_>) {
    e.raw("\n");
    e.enable(&["sshd.service"]);
}

fn services(e: &mut Emitter<'_>) {
    let list: Vec<String> = e
        .config
        .services
        .enable
        .iter()
        .map(|s| format!("systemctl enable {s}"))
        .chain(e.config.services.disable.iter().map(|s| format!("systemctl disable {s}")))
        .collect();
    if !list.is_empty() {
        e.raw(&format!("\nRUN {}\n", list.join(" && ")));
    }
}

/// The kernel's cheap answers to the exploit classes that start in
/// userspace. Modeled on secureblue's audited 55-hardening.conf
/// (github.com/secureblue/secureblue); every line costs nothing a
/// desktop notices, and the floor is the set. What did NOT come over,
/// and why:
///
/// - `init_on_alloc`, `slab_nomerge`, `randomize_kstack_offset`,
///   `protected_hardlinks`, `protected_symlinks`: the running kernel
///   already defaults them on (measured in
///   /usr/lib/modules/*/config); the line would be a second copy of
///   the truth.
/// - `io_uring_disabled`: a real mitigation with a real breakage list
///   (databases, newer runtimes); an owner's toggle, not a floor.
/// - `lockdown=confidentiality` and `mitigations=auto,nosmt`: the
///   first disables hibernation, which the image's `resume=` kargs
///   are set up for, and the second halves the cores. Decisions, not
///   defaults; neither is made here.
/// - hardened_malloc and the per-domain user namespace restriction
///   need a kernel or policy fork kuma does not carry; the bespoke
///   attack surface (shell, greeter, nostrd) is Rust, and the win
///   does not survive the invasiveness.
///
/// Glob patterns in the conf.* keys are systemd-sysctl's, so a key
/// applies to every interface present at apply time as well as to
/// `all` and `default`.
pub(crate) const HARDENING_SYSCTL: &str = r#"# Generated by kuma. The kernel's cheap answers to the exploit classes
# that start in userspace, modeled on secureblue's audited
# 55-hardening.conf. Comments on their own lines: a trailing comment
# would become part of the value.

# ptrace: debugging a process you launched keeps working; attaching to
# one you did not launch needs root.
kernel.yama.ptrace_scope = 1

# Kernel information leaks. dmesg_restrict is already Fedora's default;
# pinned so the floor is self-describing.
kernel.kptr_restrict = 2
kernel.dmesg_restrict = 1

# perf without root stops being a side channel.
kernel.perf_event_paranoid = 3

# kexec can replace the running kernel; nothing here uses it and kdump
# is not part of a desktop appliance.
kernel.kexec_load_disabled = 1

# The magic SysRq key has been a crash lever as often as a recovery
# tool. REISUB goes with it.
kernel.sysrq = 0

# A machine that oopsed a hundred times is done. Say so and stop.
kernel.oops_limit = 100
kernel.warn_limit = 100

# And what stopping does: -1 reboots instantly. The oops journal is
# already on disk, the panic screen names nothing a person can act on,
# and the machine's greenboot and previous deployment are waiting for
# exactly this boot. Fedora's default (0) hangs until a human holds
# the power button — the one outcome none of the machinery expects.
# secureblue's audited value; the owner ruled it (2026-10-21).
kernel.panic = -1

# Consoles that echo kernel addresses leak them to whoever can read
# the screen. 3 keeps warnings legible and the addresses gone.
kernel.printk = 3 3 3 3

# Coredumps go to /bin/false, which is where they burn. suid_dumpable
# pins the setuid half.
kernel.core_pattern = |/bin/false
fs.suid_dumpable = 0

# One line each: no registering binary formats at runtime, no loading
# line disciplines on open, userfaultfd (the use-after-free race
# helper) stays privileged, ASLR's mmap entropy at the arch maximum,
# JIT-spray hardening for every BPF program, and /tmp races cannot
# O_CREAT their way into another user's files or FIFOs.
fs.binfmt_misc.status = 0
dev.tty.ldisc_autoload = 0
vm.unprivileged_userfaultfd = 0
vm.mmap_rnd_bits = 32
vm.mmap_rnd_compat_bits = 16
net.core.bpf_jit_harden = 2

# Unprivileged BPF programs stay privileged: the eBPF program and map
# surface is kernel-attack surface no desktop program needs. Fedora's
# own default is 2 — disabled permanently, where secureblue's audited
# conf pins 1 (disabled, re-enableable by root) — so the floor pins the
# kernel's stronger answer, keeping the posture if a future kernel
# config floats the default back (the :44 float moved softer keys).
kernel.unprivileged_bpf_disabled = 2

fs.protected_regular = 2
fs.protected_fifos = 2

# TCP/IP: spoofing, redirects, fingerprinting timestamps, and the
# answers a laptop owes nobody. icmp_echo_ignore_all is the reason a
# debugging session cannot ping the machine; `sysctl -w` brings it
# back for the session.
net.ipv4.tcp_syncookies = 1
net.ipv4.tcp_rfc1337 = 1
net.ipv4.tcp_timestamps = 0
net.ipv4.icmp_echo_ignore_broadcasts = 1
net.ipv4.icmp_ignore_bogus_error_responses = 1
net.ipv4.icmp_echo_ignore_all = 1
net.ipv6.icmp.echo_ignore_all = 1
net.ipv4.conf.all.rp_filter = 1
net.ipv4.conf.default.rp_filter = 1
net.ipv4.conf.*.send_redirects = 0
net.ipv4.conf.*.accept_redirects = 0
net.ipv6.conf.*.accept_redirects = 0
net.ipv4.conf.*.shared_media = 0
net.ipv4.conf.*.arp_filter = 1
net.ipv4.conf.*.arp_ignore = 2
net.ipv4.conf.all.drop_gratuitous_arp = 1
net.ipv4.conf.*.accept_source_route = 0
net.ipv6.conf.*.accept_source_route = 0
net.ipv6.conf.all.use_tempaddr = 2
net.ipv6.conf.default.use_tempaddr = 2
net.ipv4.conf.all.log_martians = 1
net.ipv4.conf.default.log_martians = 1
"#;

/// The kargs half of the floor, in bootc's kargs.d so bootc merges it
/// beside the desktop's own file. What came over from secureblue's
/// audited kargs set, after subtracting what Fedora's kernel already
/// defaults (`init_on_alloc`, `slab_nomerge`,
/// `randomize_kstack_offset`) and what is a decision rather than a
/// floor (`lockdown`, `nosmt`, the speculative-execution force flags):
///
/// - `init_on_free`: freed pages are zeroed before reuse, so a
///   use-after-free reads zeroes instead of secrets. The one karg
///   with a measurable cost, a few percent on allocation-heavy
///   work — the owner took that trade knowingly.
/// - `page_alloc.shuffle`: the page freelist stops being predictable.
/// - `vsyscall=none`, `vdso32=0`: the legacy gateways an ROP chain
///   and a 32-bit process each want, on a machine that ships neither.
/// - `module.sig_enforce`: only signed modules load. Every module in
///   the image is Fedora's own; the out-of-tree vgem the smoke builds
///   lives on the runner's host kernel, not in any image.
/// - `rd.shell=0`, `rd.emergency=halt`: the initramfs debug shell is
///   the injection point for a machine whose disk is encrypted and
///   whose bootloader is not; an emergency that cannot shell halts
///   instead.
/// - `systemd.ssh_auto=no`: systemd 259's ssh-generator can raise a
///   listening sshd from a vsock; a machine whose sshd posture the
///   zone file answers for does not get a second one from initrd.
/// - `random.trust_cpu=off`: the CPU's RNG is fast but unauditable,
///   and entropy that cannot be audited is not entropy kuma vouches
///   for.
pub(crate) const HARDENING_KARGS: &str = "kargs = [\"init_on_free=1\", \"page_alloc.shuffle=1\", \
     \"vsyscall=none\", \"vdso32=0\", \"module.sig_enforce=1\", \"rd.shell=0\", \"rd.emergency=halt\", \
     \"systemd.ssh_auto=no\", \"random.trust_cpu=off\"]\n";

/// The firewalld zone that ends the world's route to sshd — and the
/// reason the sshd unit stays enabled, which needs telling whole.
///
/// The boot smoke and `kuma vm` reach the guest over ssh, and the
/// install lap reaches it with a password because `kuma install` has
/// no way to plant a key. A masked unit would turn every lane red at
/// once, and re-enabling it per lane would mean fixtures in two
/// provisioning paths and a gate that no longer runs the shipped
/// default. So the closure lives in the firewall, which is where the
/// world's route in actually was: the zone keeps `mdns` (discovery)
/// and `dhcpv6-client` (IPv6 on networks that need it) and drops
/// `ssh` from the service list.
///
/// What remains is the lane: qemu's user-mode networking forwards the
/// host's 127.0.0.1 connections from 10.0.2.2, the address `kuma vm`'s
/// own qemu line already assumes by binding to loopback. The price is
/// named rather than hidden: a network numbered 10.0.2.0/24 would
/// reach sshd, and that is the cost of the test lane living in the
/// shipped zone instead of a fixture. sshd still answers only
/// accounts with credentials, and the image's accounts carry none a
/// stranger knows.
pub(crate) const FIREWALLD_PUBLIC_ZONE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<zone>
  <short>Public</short>
  <description>Generated by kuma. The world's route to sshd ends here:
the ssh service is not offered, and the rich rule is the qemu
user-net lane the boot smoke and kuma vm reach the guest through.
The price of that lane is named: a network numbered 10.0.2.0/24
would reach sshd too.</description>
  <service name="mdns"/>
  <service name="dhcpv6-client"/>
  <rule family="ipv4">
    <source address="10.0.2.2/32"/>
    <service name="ssh"/>
    <accept/>
  </rule>
</zone>
"#;

/// NTS instead of the unsigned pool. Chrony already carried
/// `ntsdumpdir` in Fedora's stock file; what changes is the servers:
/// an on-path attacker between the machine and the pool could feed it
/// time, and time is a root ca credential revocation, log ordering,
/// and kerberos expiry. Two independent vendors, so one vendor's bad
/// day is not the machine's. The rest of the stock file's behaviour is
/// curated here rather than appended to, because the file is short and
/// a `pool` line left behind would quietly outweigh the servers.
pub(crate) const CHRONY_CONF: &str = r#"# Generated by kuma. NTS-authenticated time from two independent
# vendors; a pool line would outweigh both, so there is none.
server time.cloudflare.com nts iburst
server nts.netnod.se nts iburst

# DHCP-provided NTP servers, and the bookkeeping the stock file keeps.
sourcedir /run/chrony-dhcp
driftfile /var/lib/chrony/drift
ntsdumpdir /var/lib/chrony

# Step the clock on the first three updates if the offset is over a
# second (a VM or a resumed laptop waking far from now), then slew.
makestep 1.0 3

# Kernel synchronization of the real-time clock.
rtcsync
"#;

/// A random but stable MAC per Wi-Fi connection: the access point sees
/// a different address on each network the machine joins and the same
/// one every time on each, so tracking across networks breaks while
/// DHCP leases and router-side rules stay durable per network.
/// Ethernet and the qemu lane are untouched — the key is wifi's.
pub(crate) const NM_MAC_CONF: &str = r#"# Generated by kuma. Random but stable per Wi-Fi connection.
[device]
wifi.cloned-mac-address=stable
"#;

/// Brute-force capping on the login and greeter PAM stacks, with
/// secureblue's numbers: 50 failures locks the account for a day. The
/// LUKS passphrase is not PAM and is untouched. The escape hatch is
/// the reason the lock is a day and not forever:
/// `faillock --user <name> --reset` from a root console clears it.
pub(crate) const FAILLOCK_CONF: &str = r#"# Generated by kuma. 50 failed attempts lock the account for a day.
# Clear with: faillock --user <name> --reset
deny = 50
unlock_time = 86400
"#;

/// Lets polkit's helper write the failure counts. Its unit has
/// `ProtectSystem=strict`, which makes /run read-only. systemd 248 to 262
/// left it writable by mistake, and 263 fixed that. pam_faillock fails a
/// sign-in when it finds a count file it can't open for writing, and a
/// normal sign-in creates one, so every admin prompt would fail.
pub(crate) const POLKIT_FAILLOCK: &str = r#"# Generated by kuma. Admin prompts check and count wrong passwords in
# /run/faillock. Without this, systemd can make that folder read-only for
# them, and then even the right password fails. The "-" lets prompts
# start when the folder is missing.
[Service]
ReadWritePaths=-/run/faillock
"#;

/// The hardening floor, in every image, emitted after the
/// declaration's own [services] block so nothing an owner writes can
/// switch it off — the same boundary greenboot and fwupd sit behind.
/// Each file's const carries its own why; the wiring here is seven
/// copies and one authselect feature flip, which regenerates the PAM
/// stacks with pam_faillock wired into system-auth and password-auth.
/// No kuma unit is enabled here, so the units table stays empty.
fn hardening(e: &mut Emitter<'_>) {
    e.raw("\n");
    let sysctl = e.stage("hardening-sysctl.conf", HARDENING_SYSCTL);
    let kargs = e.stage("kargs-hardening.toml", HARDENING_KARGS);
    let zone = e.stage("public.zone.xml", FIREWALLD_PUBLIC_ZONE);
    let chrony = e.stage("chrony.conf", CHRONY_CONF);
    let mac = e.stage("kuma-mac.conf", NM_MAC_CONF);
    let faillock = e.stage("faillock.conf", FAILLOCK_CONF);
    e.copy(&sysctl, "/usr/lib/sysctl.d/70-kuma-hardening.conf");
    e.copy(&kargs, "/usr/lib/bootc/kargs.d/05-kuma-hardening.toml");
    e.copy(&zone, "/etc/firewalld/zones/public.xml");
    e.copy(&chrony, "/etc/chrony.conf");
    e.copy(&mac, "/etc/NetworkManager/conf.d/kuma-mac.conf");
    e.copy(&faillock, "/etc/security/faillock.conf");
    let polkit = e.stage("polkit-faillock.conf", POLKIT_FAILLOCK);
    e.copy(&polkit, "/usr/lib/systemd/system/polkit-agent-helper@.service.d/10-kuma-faillock.conf");
    e.raw("\nRUN authselect enable-feature with-faillock && authselect apply-changes\n");
}

/// FUSE 2, in every image, so an AppImage runs by being executable.
///
/// An AppImage is a squashfs the runtime mounts over FUSE before it
/// starts, and Fedora ships only FUSE 3: `fuse3-libs` and
/// `fusermount3`. The runtime asks for `libfuse.so.2` by name, so a
/// downloaded AppImage on a stock kuma machine died at `dlopen():
/// error loading libfuse.so.2` before any of its own code ran.
///
/// Both packages, because neither implies the other and each one
/// alone gets a different failure. `fuse` requires only fuse-common
/// and `which`, so on its own the dlopen still fails; `fuse-libs`
/// alone loads the library and then dies at `failed to exec
/// fusermount`, since libfuse.so.2 mounts by exec'ing the setuid
/// helper that only `fuse` ships. Measured against a real AppImage,
/// all three ways.
///
/// Not gated on a desktop. AppImages are how a lot of software is
/// shipped to Linux at all, the two packages are well under a
/// megabyte, and the failure they prevent is one a person hits by
/// double-clicking a file they downloaded, which is the worst place
/// to learn that a declaration needed another line. Coexists with
/// FUSE 3: separate libraries, separate helpers, shared fuse-common.
fn fuse(e: &mut Emitter<'_>) {
    e.raw("\n");
    e.raw(&dnf_install("fuse fuse-libs"));
}

/// Boot health, in every image: greenboot arms a GRUB boot counter on
/// the first boot of each new deployment; a boot that never reaches
/// the health check leaves the counter counting down, GRUB falls back
/// to the previous deployment when it hits zero, and greenboot makes
/// that permanent with `bootc rollback`. A bad update costs reboots,
/// not the machine. Rollback triggers only for freshly-updated-into
/// deployments (ConditionNeedsUpdate arms the trigger), so a
/// previously-good deployment that starts failing demands a human
/// instead of rolling back pointlessly. Core package only:
/// greenboot-default-health-checks ships a *required* DNS probe that
/// assumes an always-networked IoT box — it would roll back a laptop
/// that happens to boot offline.
fn greenboot(e: &mut Emitter<'_>) {
    e.raw("\n");
    e.raw(&dnf_install("greenboot"));
}

/// Plymouth, in every image, for the same reason greenboot is: base
/// behavior is not a per-declaration decision. On an encrypted machine
/// the LUKS passphrase prompt IS plymouth's (dracut draws it through
/// plymouth when the module is present), so "no splash please" is not
/// a thing an unencrypted machine gets to decline on another's behalf.
///
/// Four packages and what each is for:
/// - plymouth: the daemon, the theme loader, the dracut module.
/// - plymouth-plugin-script: runs .script themes like kuma's.
///   Nothing pulls it in; without it the default theme fails to load
///   and plymouth falls back to its text plugin at boot. Invisible in
///   a build, obvious on tty0.
/// - plymouth-plugin-label: renders Image.Text(). A separate Fedora
///   package, and a silent hole: the script plugin dlopens a label
///   plugin at runtime, finds none, and draws nothing. The first
///   eyes-on boot (2026-08-26) watched a machine hang on the LUKS
///   prompt it was not drawing: spinner animating, no text, no
///   bullets, every serial assertion green.
/// - dejavu-sans-fonts: Image.Text() renders through a font, and the
///   base carries no fonts at all (kuma's terminal font is a
///   desktop-layer flatpak-adjacent install). Without one, password
///   prompts render blank: adi1090x's README warns about exactly this
///   shape on Arch. Which font ends up in the initramfs is dracut's
///   fc-match call, not this name: it installs whatever fontconfig
///   calls the default sans (measured: Noto on a desktop image that
///   ships several families). The package's job is to guarantee a
///   readable face exists at all, on even a minimal image; dejavu-sans
///   is Fedora's boringest such default.
fn plymouth(e: &mut Emitter<'_>) {
    let theme = e.stage_tree(
        "plymouth",
        plymouth_theme::FILES.iter().map(|(name, bytes)| (name.to_string(), Content::Bytes(bytes))),
    );

    e.raw("\n");
    e.raw(&dnf_install("plymouth plymouth-plugin-script plymouth-plugin-label dejavu-sans-fonts"));
    // The theme itself, staged above from build.rs's embedded table.
    // COPY copies a directory's contents, so the destination names the
    // theme directory plymouth expects to find the files under.
    e.copy(&theme, &format!("/usr/share/plymouth/themes/{PLYMOUTH_THEME_DIR}/"));
    // Setting the default theme has TWO surfaces, and the symlink alone
    // loses. plymouth-populate-initrd (which decides initramfs contents)
    // asks plymouth-set-default-theme, resolving in order: /etc/plymouth/
    // plymouthd.conf [Daemon] Theme, THEN the packaged plymouthd.defaults
    // (Fedora ships Theme=bgrt there), and only last the symlink. Measured
    // 2026-08-26 on an installed disk: bgrt won, spinner_alt lost,
    // populate exited 1 with stderr discarded, and the splash silently
    // shipped broken behind five green encrypted boots because serial
    // unlock never needs graphics. So name the theme in the conf file,
    // and keep the symlink as belt-and-suspenders for anything reading it.
    e.raw(&format!(
        "RUN printf '%s\\n' '[Daemon]' 'Theme={PLYMOUTH_THEME_DIR}' > /etc/plymouth/plymouthd.conf \\\n    && ln -sfn {PLYMOUTH_THEME_DIR}/{PLYMOUTH_THEME_DIR}.plymouth /usr/share/plymouth/themes/default.plymouth\n"
    ));
    // membership must not depend on magic: name the dracut module rather
    // than hoping hostonly detection picks plymouth up. The space on BOTH
    // sides of the value is dracut syntax, not decoration: without the
    // trailing one every dracut run in every kuma image warns
    // "<values> should have surrounding white spaces" (measured 2026-08-26
    // by A/B-ing the conf out of an image).
    e.raw(
        "RUN printf '%s\\n' 'add_dracutmodules+=\" plymouth \"' > /etc/dracut.conf.d/kuma-plymouth.conf\n",
    );
    regenerate_initramfs(e);
}

/// The image's one initramfs build. An update that changes what goes in
/// it runs this again, after everything else.
pub(super) fn regenerate_initramfs(e: &mut Emitter<'_>) {
    // Regenerate the initramfs IN THE BUILD, with everything above in
    // place. The one shipping in /usr/lib/modules was made during the
    // BASE COMPOSE, before this Containerfile ran a single line: no conf,
    // no theme, no font. Waiting for "bootc regenerates on kernel update"
    // means the splash only appears after the machine's NEXT kernel bump.
    // Measured 2026-08-26 on an installed disk: its initramfs byte-equal
    // to the compose-time one, spinner_alt count 0. liveiso.rs ships this
    // same pattern for dmsquash-live; the cost objection recorded there
    // (a slow step in every build) does not apply here because podman
    // caches the RUN layer: unchanged inputs skip the dracut minute, and
    // the cost cannot be hidden in a throwaway derived image the way the
    // ISO's can, because this image IS the one machines install from.
    //
    // Two container-only fixups the RUN does first, both measured
    // 2026-08-26:
    // - /var/roothome: dracut recreates the system's toplevel symlinks
    //   inside the initramfs, and /root -> var/roothome dangles in any
    //   bootc image because /var is empty until first boot. Without the
    //   directory, every build dies on "ERROR: installing '/root'".
    // - sysloglvl=0 through --add-confdir: Fedora's 01-dist.conf sets
    //   sysloglvl=5 and a build container has no syslog socket, so an
    //   otherwise clean run prints a fatal-LOOKING "No '/dev/log'" error
    //   that means nothing. The 99- prefix sorts the drop-in after
    //   01-dist.conf (drop-ins load by filename across directories), and
    //   --add-confdir keeps the override scoped to this invocation:
    //   nothing lands in /etc on machines, where syslog works and this
    //   line would be wrong.
    e.raw(&regenerate_initramfs_run(" --add plymouth"));
}

/// The RUN line that rebuilds the image's initramfs, with `add` passed
/// to dracut. Shared with `kuma install` on live media, which rebuilds it
/// the same way rather than carry it on the ISO, and passes nothing:
/// kuma-plymouth.conf adds plymouth wherever the image has it.
pub(crate) fn regenerate_initramfs_run(add: &str) -> String {
    REGENERATE_INITRAMFS.replace(" @ADD@", add)
}

const REGENERATE_INITRAMFS: &str = "RUN set -eux; \\\n    \
    kver=\"$(ls /usr/lib/modules)\"; \\\n    \
    test \"$(echo \"$kver\" | wc -l)\" -eq 1; \\\n    \
    mkdir -p /var/roothome; \\\n    \
    dconf=\"$(mktemp -d)\"; \\\n    \
    printf '%s\\n' 'sysloglvl=0' > \"$dconf/99-kuma-build.conf\"; \\\n    \
    dracut --add-confdir \"$dconf\" --force --no-hostonly @ADD@ \
    \"/usr/lib/modules/$kver/initramfs.img\" \"$kver\"\n";

/// Identity, wallpaper, kargs, the greeter check, and kuma's own verbs
/// in whatever launcher the session shipped — everything desktop
/// common, gated on a desktop existing at all.
fn greeter_seam(e: &mut Emitter<'_>) {
    let config = e.config;
    if config.system.desktop == Desktop::None {
        return;
    }
    // The desktop-common files, staged here and copied by this block
    // and by whichever desktop arm runs beside it.
    e.stage("kargs-desktop.toml", DESKTOP_KARGS);
    e.stage("fastfetch-config.jsonc", FASTFETCH_CONFIG);
    e.stage("fastfetch-logo.txt", FASTFETCH_LOGO);
    e.stage("kuma-wallpaper.jpg", WALLPAPER);
    let greeter_check = e.stage("kuma-greeter-check", GREETER_CHECK);
    let launch = e.stage("kuma-launch", KUMA_LAUNCH);
    let fetch = e.stage("kuma-fetch", KUMA_FETCH);
    // The VT escape hatch, on both desktop roads: logind's on-demand
    // VT console resolves through `autovt@.service`, and systemd 262
    // stopped shipping that alias — it became an `Alias=` in
    // getty@.service's [Install], materialized only when something
    // enables the unit, and nothing here does (Fedora's own
    // 90-default.preset disables getty, and the F45 default road,
    // kmscon, is deliberately not this image's: it wants DRM master
    // beside the greeter). Without the symlink, Ctrl+Alt+F2 lands on a
    // blinking cursor — logind logs "Unit autovt@ttyN.service not
    // found" and nothing spawns — and "getty remains available on the
    // VTs" (GREETD_RESTART_DROPIN) is a lie exactly on the boot a
    // broken greeter makes it matter. Upstream saw the same failure
    // and closed it not-our-bug (systemd #41602): the distro bakes the
    // alias. This is the ≤261 shape, the alias beside its target, and
    // the readlink is the build gate.
    e.raw(
        "RUN ln -sfn getty@.service /usr/lib/systemd/system/autovt@.service \\\n    && test \"$(readlink /usr/lib/systemd/system/autovt@.service)\" = getty@.service\n",
    );
    let mut entries = Vec::new();
    for entry in seam::ENTRIES {
        entries.push(e.stage(&format!("{}.desktop", entry.id), seam::render(entry)));
    }

    e.copy_exec(&greeter_check, "/usr/lib/greenboot/check/required.d/50-kuma-greeter.sh");
    // kuma's own verbs, in whatever launcher the session shipped.
    // On both desktops, deliberately: the seam is the thing being
    // tested, and it is only a seam if it is not niri's.
    e.copy_exec(&launch, "/usr/libexec/kuma-launch");
    e.copy_exec(&fetch, "/usr/libexec/kuma-fetch");
    for (entry, file) in seam::ENTRIES.iter().zip(&entries) {
        e.copy(file, &seam::path(entry));
    }
    // The build validates what it generated rather than leaving it
    // to the smoke stage. A malformed entry does not fail anything
    // at runtime: it is silently skipped, so the verb simply is not
    // in the launcher and nothing anywhere says why.
    e.raw(&format!(
        "RUN desktop-file-validate {}\n",
        seam::ENTRIES.iter().map(seam::path).collect::<Vec<String>>().join(" ")
    ));
    // And that what the entries name is in the image.
    // desktop-file-validate reads the syntax of the `Exec` line and
    // never whether the program on it exists, which is the half that
    // breaks when a package moves. The icon is checked for the same
    // reason and by file: an entry whose icon does not resolve draws
    // a blank square, which is not an error anywhere.
    //
    // `/usr/bin/kuma` is deliberately not checked here — it is copied
    // much later in the file and proved runnable there, and a guard
    // before its COPY proves nothing.
    e.raw("RUN test -x /usr/libexec/kuma-launch \\\n");
    // Every icon, not the first one. The deleted icon_theme() step
    // failed per icon and searched for the file; checking one name
    // and calling it "the icons are checked" is how the other seven
    // ship as blank squares when Adwaita moves a name.
    for (i, entry) in seam::ENTRIES.iter().enumerate() {
        let last = i + 1 == seam::ENTRIES.len();
        e.raw(&format!(
            "    && find /usr/share/icons/Adwaita -name {}.svg | grep -q .{}\n",
            entry.icon,
            if last { "" } else { " \\" }
        ));
    }
}

/// The boot-time cluster: rollback arming, fstab truth, boot menu
/// names, and the SELinux label the swapfile needs. Every image, even
/// the ones with no swapfile: doctor grades all of these, and a
/// machine that gains a swapfile later must not need a rebuild.
fn boot_health(e: &mut Emitter<'_>) {
    let health_sync = e.stage("kuma-boot-health-sync", BOOT_HEALTH_SYNC_SCRIPT);
    let health_service = e.stage("kuma-boot-health-sync.service", BOOT_HEALTH_SYNC_SERVICE);
    let swap_fcontext = e.stage("kuma-swap-fcontext", SWAP_FCONTEXT);
    let swap_label = e.stage("kuma-swap-label.service", SWAP_LABEL_SERVICE);
    let fstab_sync = e.stage("kuma-fstab-sync", FSTAB_SYNC_SCRIPT);
    let fstab_service = e.stage("kuma-fstab-sync.service", FSTAB_SYNC_SERVICE);
    let boot_titles = e.stage("kuma-boot-titles.service", BOOT_TITLES_SERVICE);

    e.copy_exec(&health_sync, "/usr/libexec/kuma-boot-health-sync");
    e.copy(&health_service, "/usr/lib/systemd/system/kuma-boot-health-sync.service");
    e.copy(&swap_fcontext, "/etc/selinux/targeted/contexts/files/file_contexts.local");
    e.copy(&swap_label, "/usr/lib/systemd/system/kuma-swap-label.service");
    e.copy_exec(&fstab_sync, "/usr/libexec/kuma-fstab-sync");
    e.copy(&fstab_service, "/usr/lib/systemd/system/kuma-fstab-sync.service");
    e.copy(&boot_titles, "/usr/lib/systemd/system/kuma-boot-titles.service");
    e.enable(&[
        "greenboot-healthcheck.service",
        "greenboot-set-rollback-trigger.service",
        "greenboot-success.target",
        "kuma-boot-health-sync.service",
        "kuma-fstab-sync.service",
        "kuma-boot-titles.service",
        "kuma-swap-label.service",
    ]);
}

/// What the machine will and will not accept from a registry. On every
/// image rather than only on published ones: the machine that needs
/// this is the one that installed from the published image and then
/// updates from it, and that machine's /etc comes from whatever image
/// it was installed from.
fn signature(e: &mut Emitter<'_>) {
    let cosign = e.stage("cosign.pub", COSIGN_PUB);
    let policy = e.stage("containers-policy.json", signature_policy());
    let sigstore = e.stage("kuma-sigstore.yaml", registries_d());

    e.raw("\n");
    e.copy(&cosign, COSIGN_PUB_PATH);
    e.copy(&policy, "/etc/containers/policy.json");
    e.copy(&sigstore, "/etc/containers/registries.d/kuma-sigstore.yaml");
}

/// Refreshes LVFS metadata only; it never applies a firmware update on
/// its own. Applying stays a deliberate act — `fwupdmgr update`, or the
/// org.gnome.Firmware flatpak the examples declare, which drives this
/// same daemon over the system bus.
fn fwupd(e: &mut Emitter<'_>) {
    e.enable(&["fwupd-refresh.timer"]);
}

fn snapshots(e: &mut Emitter<'_>) {
    if !e.config.snapshots.enable {
        return;
    }
    let snapshot = e.stage("kuma-snapshot", snapshot_script(e.config));
    let service = e.stage("kuma-snapshot.service", SNAPSHOT_SERVICE);
    let timer = e.stage("kuma-snapshot.timer", snapshot_timer(&e.config.snapshots.interval));

    // btrfs-progs is named rather than assumed: it happens to ride in
    // today, and a snapshot timer that dies on a missing binary would
    // be a backup that silently isn't one.
    e.raw("\n");
    e.raw(&dnf_install("btrfs-progs"));
    e.copy_exec(&snapshot, "/usr/libexec/kuma-snapshot");
    e.copy(&service, "/usr/lib/systemd/system/kuma-snapshot.service");
    e.copy(&timer, "/usr/lib/systemd/system/kuma-snapshot.timer");
    e.enable(&["kuma-snapshot.timer"]);
}

/// Inside the snapshots gate would read as tidier and would be wrong:
/// validation already refuses backup.enable without snapshots.enable,
/// so nesting it would hide that dependency behind an `if` instead of
/// stating it where somebody reading the Containerfile can see it.
/// The restic cache dir, created at boot before the backup or restore
/// unit's mount namespace is assembled. Same class as BREW_TMPFILES: a
/// ReadWritePaths entry naming a path not yet on disk fails the
/// namespace setup and the unit dies before its script's own
/// `install -d` can run. Worse than brew's, though, in when it can be
/// seen: kuma-backup.timer is Persistent with a random delay of up to
/// an hour, so its first fire on a fresh install lands outside every
/// road lap's window — without the tmpfiles entry, every fresh machine
/// with a declared backup gets a dead backup failing daily, and the
/// road reads green. Restore (the disaster-recovery path) names the
/// same hole. 0700 root: the cache holds restic's local index and
/// nobody but root reads it.
pub(crate) const RESTIC_TMPFILES: &str = "d /var/cache/restic 0700 root root -\n";

pub(super) fn backup(e: &mut Emitter<'_>) {
    let config = e.config;
    if !config.backup.enable {
        return;
    }
    let backup = e.stage("kuma-backup", backup_script(config));
    let service = e.stage("kuma-backup.service", backup_service(config));
    let timer = e.stage("kuma-backup.timer", backup_timer(&config.backup.interval));

    e.raw("\n");
    e.copy_exec(&backup, "/usr/libexec/kuma-backup");
    e.copy(&service, "/usr/lib/systemd/system/kuma-backup.service");
    e.copy(&timer, "/usr/lib/systemd/system/kuma-backup.timer");
    e.enable(&["kuma-backup.timer"]);
}

/// The first-boot restore, in every image and not only one that backs
/// up. The official installer installs the published image, which
/// declares no backup, so `kuma install --restore` wrote a request there
/// that nothing on the machine would ever read.
fn restore(e: &mut Emitter<'_>) {
    let restore = e.stage("kuma-restore", RESTORE_SCRIPT);
    let restore_service = e.stage("kuma-restore.service", RESTORE_SERVICE);
    let tmpfiles = e.stage("kuma-restic-tmpfiles.conf", RESTIC_TMPFILES);

    // restic is named for the same reason btrfs-progs is above: a
    // timer that dies on a missing binary is a backup that silently
    // is not one. The backup block uses this one. Fedora packages it,
    // so nothing is vendored.
    e.raw("\n");
    e.raw(&dnf_install("restic"));
    // The cache dir must exist before either unit's namespace is
    // assembled — see RESTIC_TMPFILES.
    e.copy(&tmpfiles, "/usr/lib/tmpfiles.d/kuma-restic.conf");
    // The other end of the promise. Enabled always and gated on a
    // request file, because the machine that needs it has been
    // installed exactly once and there is nobody to start it.
    e.copy_exec(&restore, "/usr/libexec/kuma-restore");
    e.copy(&restore_service, "/usr/lib/systemd/system/kuma-restore.service");
    e.enable(&["kuma-restore.service"]);
}

/// Every image can adopt a kuma vm host timezone; no-op on hardware.
fn vm_timezone(e: &mut Emitter<'_>) {
    let tz = e.stage("kuma-vm-timezone", VM_TZ_SCRIPT);
    let service = e.stage("kuma-vm-timezone.service", VM_TZ_SERVICE);

    e.raw("\n");
    e.copy_exec(&tz, "/usr/libexec/kuma-vm-timezone");
    e.copy(&service, "/usr/lib/systemd/system/kuma-vm-timezone.service");
    e.enable(&["kuma-vm-timezone.service"]);
}

pub(super) fn timezone(e: &mut Emitter<'_>) {
    let Some(tz) = e.config.system.timezone.clone() else {
        return;
    };
    // test -e first so a typo'd zone fails the build instead of
    // silently producing a dangling /etc/localtime symlink.
    e.raw(&format!(
        "\nRUN test -e /usr/share/zoneinfo/{tz} && ln -sfn /usr/share/zoneinfo/{tz} /etc/localtime\n"
    ));
}

/// The converger ships in EVERY image, including ones that declare no
/// account. A published image declares none by design, and a machine
/// installed from it has no account and no root password, so something
/// has to write /var/lib/kuma/user on the target and something has to act
/// on it at first boot. Shipping the unit only when the image already
/// knows the answer is what made that impossible.
///
/// It is a no-op with neither file present, so a desktop image built
/// from a userless declaration gains one oneshot that exits 0.
/// Before the account converger it is ordered against, and in every
/// image for the same reason that one is: the machine an image gets
/// installed onto is where this matters, and the image cannot know
/// whether that will happen.
fn home_subvol(e: &mut Emitter<'_>) {
    let subvol = e.stage("kuma-home-subvol", HOME_SUBVOL_SCRIPT);
    let service = e.stage("kuma-home-subvol.service", HOME_SUBVOL_SERVICE);

    e.raw("\n");
    e.copy_exec(&subvol, "/usr/libexec/kuma-home-subvol");
    e.copy(&service, "/usr/lib/systemd/system/kuma-home-subvol.service");
    e.enable(&["kuma-home-subvol.service"]);
}

fn user(e: &mut Emitter<'_>) {
    let config = e.config;
    let sync = e.stage("kuma-user-sync", USER_SYNC_SCRIPT);
    let sync_service = e.stage("kuma-user-sync.service", USER_SYNC_SERVICE);
    // Unconditional, like the Containerfile lines that copy them: the
    // converger has to be present in an image that declares no account,
    // because that is the image an installer writes /var/lib/kuma/user onto.
    // The sshd conf is unconditional too. `kuma vm` hands its host key to
    // whatever account the installer's answer names, and that key lands
    // in /etc/kuma/keys at boot whether or not the declaration listed
    // any; staged only for declared keys, sshd never read it (#148). The
    // directory is root's and empty until kuma writes a key there.
    let sshd_conf = e.stage("kuma-sshd-keys.conf", SSHD_KUMA_KEYS);

    // The additional accounts, one declaration file each: the same keys
    // as the primary's, the name carried by the file it lands in. They
    // stay out of /usr/lib/kuma/user because that one file answers for
    // the primary, whom the installer replaces — the additional
    // accounts are nobody's to replace, and converge on every boot the
    // same way the primary does.
    let mut others = Vec::new();
    let mut keys_others = Vec::new();
    // A dot, because an account name can't have one. With a dash, an
    // account named `sync` would take kuma-user-sync's place.
    for (name, extra) in &config.other_users {
        let mut decl = format!("KUMA_USER='{}'\n", name);
        if let Some(shell) = &extra.shell {
            decl.push_str(&format!("KUMA_SHELL='/usr/bin/{shell}'\n"));
        }
        if !extra.groups.is_empty() {
            decl.push_str(&format!("KUMA_GROUPS='{}'\n", extra.groups.join(" ")));
        }
        if let Some(hash) = &extra.password_hash {
            decl.push_str(&format!("KUMA_PASSWORD_HASH='{hash}'\n"));
        }
        others.push((name, e.stage(&format!("kuma-user.{name}"), decl)));
        if !extra.ssh_keys.is_empty() {
            let mut joined = extra.ssh_keys.join("\n");
            joined.push('\n');
            keys_others.push((name, e.stage(&format!("kuma-user-keys.{name}"), joined)));
        }
    }
    e.raw("\n");
    e.copy_exec(&sync, "/usr/libexec/kuma-user-sync");
    e.copy(&sync_service, "/usr/lib/systemd/system/kuma-user-sync.service");
    e.enable(&["kuma-user-sync.service"]);
    if let Some(user) = &config.user {
        primary_account(e, user);
    }
    // The additional accounts: same mode reasoning as the primary's
    // declaration file (a hash can ride in one), the same build-time
    // shell guard, and each account's keys under its own name.
    for (name, stage) in &others {
        e.copy_private(stage, &format!("/usr/lib/kuma/users.d/{name}"));
        if let Some(shell) = &config.other_users[*name].shell {
            e.raw(&format!("RUN test -x /usr/bin/{shell}\n"));
        }
    }
    for (name, keys) in &keys_others {
        e.copy(keys, &format!("/etc/kuma/keys/{name}"));
    }
    // One sshd conf covers every account's key file: the
    // AuthorizedKeysFile line serves /etc/kuma/keys/%u by name.
    e.copy(&sshd_conf, "/etc/ssh/sshd_config.d/40-kuma-keys.conf");
}

/// The declared account's files: what the converger reads, and its keys.
pub(super) fn primary_account(e: &mut Emitter<'_>, user: &crate::config::User) {
    let mut decl = format!("KUMA_USER='{}'\n", user.name);
    if let Some(shell) = &user.shell {
        decl.push_str(&format!("KUMA_SHELL='/usr/bin/{shell}'\n"));
    }
    if !user.groups.is_empty() {
        decl.push_str(&format!("KUMA_GROUPS='{}'\n", user.groups.join(" ")));
    }
    if let Some(hash) = &user.password_hash {
        decl.push_str(&format!("KUMA_PASSWORD_HASH='{hash}'\n"));
    }
    let account = e.stage("kuma-user", decl);
    // 600: only the root-run sync service reads this, and it can carry
    // the password hash — no reason to hand that to every local user.
    e.copy_private(&account, "/usr/lib/kuma/user");
    if let Some(shell) = &user.shell {
        // after the rpm layer, so a shell the config forgot to install
        // fails the build instead of locking the account out at login
        e.raw(&format!("RUN test -x /usr/bin/{shell}\n"));
    }
    if !user.ssh_keys.is_empty() {
        let keys = e.stage("kuma-user-keys", user.ssh_keys.join("\n") + "\n");
        e.copy(&keys, &format!("/etc/kuma/keys/{}", user.name));
    }
}

/// A declared system shell gets the same build-time guard a declared
/// user's does, and needs it more: nothing on a published image will
/// notice it is wrong until an installer creates an account with it,
/// by which point a disk has been written. Same placement reasoning,
/// after the rpm layer that would install it.
fn system_shell(e: &mut Emitter<'_>) {
    if let Some(shell) = &e.config.system.shell {
        e.raw(&format!("RUN test -x /usr/bin/{shell}\n"));
    }
}

/// /etc/hostname ships in every image because DEFAULT_HOSTNAME can't
/// win: the initrd's dracut-built os-release still says "fedora", its
/// systemd sets the kernel hostname first, and the real root won't
/// override a hostname that's already set. Image /etc is only the
/// ostree merge default, so a machine whose admin set a hostname
/// keeps it. COPY, never a RUN redirect: buildah bind-mounts
/// /etc/hostname (like /etc/hosts) into every RUN container, so a
/// redirect writes the runtime mount and never reaches the layer.
pub(super) fn hostname(e: &mut Emitter<'_>) {
    // The same default `kuma install` falls back to, whose own doc
    // comment claims it "matches what every kuma image bakes" — an
    // invariant that was asserted and not shared.
    let hostname = e.config.system.hostname.as_deref().unwrap_or(crate::install::DEFAULT_HOSTNAME);
    let file = e.stage("hostname", format!("{hostname}\n"));

    e.raw("\n");
    e.copy(&file, "/etc/hostname");
}

/// The language a declaration gets: its own `locale`, or US English on
/// a desktop, whose packages carry English's locale data. Without a
/// desktop there is none, and C.UTF-8 stands.
pub(crate) fn effective_locale(config: &Config) -> Option<String> {
    config
        .system
        .locale
        .clone()
        .or_else(|| (config.system.desktop == Desktop::Niri).then(|| DEFAULT_LOCALE.to_string()))
}

pub(crate) const DEFAULT_LOCALE: &str = "en_US.UTF-8";

/// The image's language, kept where [`LOCALE_SCRIPT`] reads it.
pub(crate) const LOCALE_WANTED: &str = "/usr/share/kuma/locale.conf";
pub(crate) const LOCALE_SCRIPT_PATH: &str = "/usr/libexec/kuma-locale";
pub(crate) const LOCALE_UNIT: &str = "kuma-locale.service";

/// Gives the computer the image's language while /etc/locale.conf is
/// one nobody chose. An update can't do it alone: an image without a
/// language ships no /etc/locale.conf, so systemd copies its fallback
/// in at the first boot, and an update keeps a file the computer added
/// over the one a newer image brings. Without this, a language picked
/// in the installer was built in by its update and never used.
///
/// A file is nobody's choice when it's missing, still systemd's
/// fallback, or the one this wrote last time. One set with `localectl`
/// or by hand is none of those, so it stays.
pub(crate) const LOCALE_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
want=${KUMA_LOCALE_WANTED:-/usr/share/kuma/locale.conf}
conf=${KUMA_LOCALE_CONF:-/etc/locale.conf}
fallback=${KUMA_LOCALE_FALLBACK:-/usr/share/factory/etc/locale.conf}
record=${KUMA_LOCALE_RECORD:-/var/lib/kuma/locale.conf}
[ -f "$want" ] || exit 0
if [ -e "$conf" ] && ! cmp -s "$conf" "$fallback" && ! cmp -s "$conf" "$record"; then
    exit 0
fi
if ! cmp -s "$conf" "$want"; then
    if [ -e "$conf" ]; then
        # In place, so the file keeps its SELinux label.
        cat "$want" > "$conf"
    else
        install -m 644 "$want" "$conf"
        restorecon "$conf" 2>/dev/null || true
    fi
fi
mkdir -p "$(dirname "$record")"
cp "$want" "$record"
"#;

pub(crate) const LOCALE_SERVICE: &str = r#"[Unit]
Description=Use the language the image declares
DefaultDependencies=no
After=local-fs.target systemd-tmpfiles-setup.service
Before=systemd-user-sessions.service greetd.service sysinit.target
ConditionPathExists=/usr/share/kuma/locale.conf

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-locale

[Install]
WantedBy=sysinit.target
"#;

pub(crate) fn locale(e: &mut Emitter<'_>) {
    let Some(locale) = effective_locale(e.config) else {
        return;
    };
    let wanted = e.stage("locale.conf", format!("LANG={locale}\n"));
    let script = e.stage("kuma-locale", LOCALE_SCRIPT);
    let unit = e.stage(LOCALE_UNIT, LOCALE_SERVICE);
    // The langpack makes the locale actually exist; without it glibc
    // silently falls back and every app renders C.UTF-8. The default's
    // comes with the desktop's packages.
    if let Some(lang) = langpack(&locale).filter(|_| e.config.system.locale.is_some()) {
        e.raw("\n");
        e.raw(&dnf_install(&format!("glibc-langpack-{lang}")));
    }
    // A declared language is the image's own /etc/locale.conf, which
    // doctor watches. The default isn't: the boot step writes it, so a
    // language set later with localectl stays the person's and isn't
    // drift. Either way the wanted copy is there for the boot step.
    if e.config.system.locale.is_some() {
        e.raw(&format!("RUN echo 'LANG={locale}' > /etc/locale.conf\n"));
    }
    e.copy(&wanted, LOCALE_WANTED);
    e.copy_exec(&script, LOCALE_SCRIPT_PATH);
    e.copy(&unit, &format!("/usr/lib/systemd/system/{LOCALE_UNIT}"));
    e.enable(&[LOCALE_UNIT]);
}

/// Fcitx 5, started with the desktop. Fedora's fcitx5 ships no
/// autostart entry, so the image starts it the way it starts the shell:
/// a supervised user unit, which can restart where a spawn-at-startup
/// can't. `--replace` lets a person run `fcitx5` by hand to try a
/// setting without two copies fighting over the keyboard.
pub(crate) const FCITX_SERVICE: &str = r#"[Unit]
Description=Fcitx 5 input method
PartOf=graphical-session.target
After=graphical-session.target
StartLimitIntervalSec=60
StartLimitBurst=5

[Service]
Type=simple
# The profile kuma-fcitx5-profile writes, ahead of the image's own
# settings in /etc/xdg; a person's ~/.config/fcitx5 still wins.
Environment=XDG_CONFIG_DIRS=%t/kuma-fcitx5:/etc/xdg
ExecStartPre=/usr/libexec/kuma-fcitx5-profile
ExecStart=/usr/bin/fcitx5 --replace
Restart=on-failure
RestartSec=5
Slice=session.slice

[Install]
WantedBy=graphical-session.target
"#;

/// Where the image puts Fcitx's user unit.
pub(crate) const FCITX_UNIT: &str = "/usr/lib/systemd/user/kuma-fcitx5.service";

/// Fcitx's starting profile, with `@LAYOUT@` where the keyboard layout
/// goes. See [`fcitx_profile`].
pub(crate) const FCITX_PROFILE: &str = "/usr/share/kuma/fcitx5-profile";

/// Fills in [`FCITX_PROFILE`] each time Fcitx starts, with the layout
/// the session types with: the one in /etc/kuma/keymap.kdl, which the
/// installer, `kuma keymap apply` and a declared keymap all write, or
/// us without it. Fcitx then reads it from the runtime directory the
/// unit puts first in XDG_CONFIG_DIRS, and a person's own profile in
/// ~/.config/fcitx5 still wins. Taking the layout at start, not at
/// build, keeps the two in step on a computer whose layout was chosen
/// in the installer and lives only in that file.
pub(crate) const FCITX_PROFILE_SCRIPT_PATH: &str = "/usr/libexec/kuma-fcitx5-profile";
pub(crate) const FCITX_PROFILE_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
keymap=${KUMA_KEYMAP_KDL:-/etc/kuma/keymap.kdl}
template=${KUMA_FCITX_PROFILE:-/usr/share/kuma/fcitx5-profile}
layout=$(sed -n 's/^[[:space:]]*layout "\([a-z0-9_-]*\)".*/\1/p' "$keymap" 2>/dev/null | head -n 1 || true)
dir="${XDG_RUNTIME_DIR:?}/kuma-fcitx5/fcitx5"
mkdir -p "$dir"
sed "s/@LAYOUT@/${layout:-us}/g" "$template" > "$dir/profile"
"#;

/// The session's environment, for every user unit and everything niri
/// starts. Wayland apps talk to Fcitx through the compositor and need
/// nothing; X11 apps under xwayland-satellite find it through
/// XMODIFIERS. GTK_IM_MODULE stays unset on purpose: on Wayland it
/// would pull GTK apps off the compositor's protocol.
pub(crate) const FCITX_ENVIRONMENT: &str = "/usr/lib/environment.d/60-kuma-fcitx5.conf";
const FCITX_ENVIRONMENT_TEXT: &str = "XMODIFIERS=@im=fcitx\n";

/// The packages the declared input methods need: Fcitx itself, its GTK
/// module, and one engine per language.
pub(crate) fn fcitx_packages(names: &[String]) -> Vec<&'static str> {
    let mut packages = vec!["fcitx5", "fcitx5-gtk"];
    for im in crate::config::INPUT_METHODS {
        if names.iter().any(|n| n == im.name) {
            packages.push(im.package);
        }
    }
    packages
}

/// Fcitx's starting profile: one group whose first item is the keyboard
/// layout the rest of the machine uses, then each engine. Fcitx treats
/// the first item as the plain keyboard and types with that layout, so
/// it has to match the one niri types with, or switching back from an
/// engine changes the layout under the person's fingers. The layout is
/// left as `@LAYOUT@` for [`FCITX_PROFILE_SCRIPT`] to fill in.
pub(crate) fn fcitx_profile(names: &[String]) -> String {
    let layout = "@LAYOUT@";
    let engines: Vec<&str> = crate::config::INPUT_METHODS
        .iter()
        .filter(|im| names.iter().any(|n| n == im.name))
        .map(|im| im.engine)
        .collect();
    let mut text = format!(
        "[Groups/0]\nName=Default\nDefault Layout={layout}\nDefaultIM={}\n\n\
         [Groups/0/Items/0]\nName=keyboard-{layout}\nLayout=\n",
        engines.first().copied().unwrap_or("")
    );
    for (at, engine) in engines.iter().enumerate() {
        text.push_str(&format!("\n[Groups/0/Items/{}]\nName={engine}\nLayout=\n", at + 1));
    }
    text.push_str("\n[GroupOrder]\n0=Default\n");
    text
}

/// `[system] input_methods`: Fcitx 5 and the named engines, started
/// with the desktop. Nothing at all when the list is empty.
pub(super) fn input_methods(e: &mut Emitter<'_>) {
    let config = e.config;
    if config.system.input_methods.is_empty() {
        return;
    }
    let unit = e.stage("kuma-fcitx5.service", FCITX_SERVICE);
    let profile = e.stage("fcitx5-profile", fcitx_profile(&config.system.input_methods));
    let script = e.stage("kuma-fcitx5-profile", FCITX_PROFILE_SCRIPT);
    let environment = e.stage("kuma-fcitx5.conf", FCITX_ENVIRONMENT_TEXT);
    e.raw("\n");
    // Without what Fcitx recommends: that is its Qt settings tool and Qt
    // module, which nearly triple the size (Korean grows from 28 MiB to
    // 168, measured on the 45.15.0 image). The settings tool is one
    // `[packages] rpm` line away for anyone who wants it.
    e.raw(&dnf_install(&format!(
        "--setopt=install_weak_deps=False {}",
        fcitx_packages(&config.system.input_methods).join(" ")
    )));
    e.copy(&unit, FCITX_UNIT);
    e.copy(&profile, FCITX_PROFILE);
    e.copy_exec(&script, FCITX_PROFILE_SCRIPT_PATH);
    e.copy(&environment, FCITX_ENVIRONMENT);
    e.enable_global(&["kuma-fcitx5.service"]);
}

/// The keymap's TTY and boot layers in one write: /etc/vconsole.conf is
/// the console's setting AND the initramfs's — dracut copies it into the
/// initrd, and the initrd is what the LUKS passphrase prompt speaks.
/// Registered before the plymouth block on purpose: the build's one
/// initramfs regeneration lives there (every image runs it, measured
/// into that block), so a compose that names a keymap gets the boot
/// layer by landing the conf file ahead of it. A second regen here
/// would pay the dracut minute twice per keyed build.
/// The session/greeter stanza of the same value rides in desktop_niri,
/// where the include that reads it is validated.
///
/// `KEYMAP` and nothing else. Plymouth takes an `XKBLAYOUT` here over
/// `rd.vconsole.keymap`, which is how `kuma install` sets the layout the
/// passphrase was typed in. Adding one would lock people out. Measured
/// at the real prompt: with `KEYMAP` alone, the argument wins.
pub(super) fn keymap(e: &mut Emitter<'_>) {
    let config = e.config;
    let Some(keymap) = &config.system.keymap else {
        return;
    };
    e.raw("\n");
    e.raw(&format!("RUN echo 'KEYMAP={keymap}' > /etc/vconsole.conf\n"));
}

/// Anchors before branding only because everything after this point
/// is cosmetic; what matters is that they land before anything that
/// might need to trust them, and that update-ca-trust runs in the
/// same layer that adds them rather than being left for a boot.
pub(super) fn ca_anchors(e: &mut Emitter<'_>) {
    let config = e.config;
    // Outside the flatpak gate: trust has nothing to do with apps.
    let mut staged = Vec::new();
    for (name, pem) in &config.system.ca_certificates {
        staged.push((name.clone(), e.stage(&format!("ca-{name}.crt"), pem.clone())));
    }
    if config.system.ca_certificates.is_empty() {
        return;
    }
    e.raw("\n");
    for (name, file) in &staged {
        e.copy(file, &format!("/etc/pki/ca-trust/source/anchors/{name}.crt"));
    }
    e.raw("RUN update-ca-trust\n");
}

fn branding_span(e: &mut Emitter<'_>) {
    // The renderer (os-release identity and friends) is a moved
    // namesake; this span is the door it ships through.
    e.raw(&branding());
}

/// The machine gets the kuma that built it. Everything else needed to
/// run kuma on a machine already shipped — the baked declaration below,
/// the convergence units, thirteen helpers in /usr/libexec — but not
/// the binary that drives them, so an ISO-installed machine could not
/// run the `kuma update --yes` docs/agents.md promises it, and the
/// fallback-to-baked-declaration path had nothing to execute it.
///
/// current_exe rather than a download: no network in the build, and no
/// version skew between the kuma that wrote this image and the kuma
/// that ships in it. The cost is that the binary is the build host's,
/// so a musl host, a different arch, or a glibc newer than the base's
/// produces one this image cannot execute.
///
/// Which is what the RUN is for. Without it the COPY succeeds, the
/// image ships, and the failure surfaces at first boot as a machine
/// whose kuma is an ELF it cannot run — the same class of far-end
/// failure as a shell that was never installed, and guarded the same
/// way (`RUN test -x /usr/bin/{shell}` above).
///
/// Late in the file, beside the declaration, because both layers
/// change on every edit.
fn kuma_binary(e: &mut Emitter<'_>) {
    // Supplied by write_context from its own parameter: the running
    // binary, not something the walk can render.
    let kuma = e.supplied("kuma");
    e.raw("\n");
    e.copy_exec(&kuma, "/usr/bin/kuma");
    e.raw("RUN /usr/bin/kuma --version\n");
}

/// The image carries the declaration it was built from, verbatim: the
/// machine stays self-describing when the original file is gone, and
/// `kuma init` seeds a working copy from it. No new secret exposure —
/// password_hash already ships in the kuma-user declaration. Late in
/// the file because this layer changes on every edit.
fn declaration(e: &mut Emitter<'_>) {
    // Supplied by write_context from its own parameter: the declaration
    // verbatim.
    let toml = e.supplied("kuma.toml");
    e.raw("\n");
    e.copy(&toml, "/usr/lib/kuma/kuma.toml");
}

/// The labels that describe the finished image. `io.kuma.image`, what
/// clean prunes by, is in the header instead, so it reaches every layer.
fn labels(e: &mut Emitter<'_>) {
    e.raw("\n");
    // Which kuma generated this. The declaration alone cannot answer "is
    // this image the one that has my last change in it": an unchanged
    // declaration built by an older binary produces a perfectly current
    // looking image, so the probe reports in-sync and is right by its own
    // definition. Same question VERSION's own doc comment exists for, one
    // level up, and the same cost when it goes unanswered.
    //
    // A label rather than reading /usr/bin/kuma out of the image: the
    // probe behind bare `kuma` is meant to stay cheap, and `podman image
    // inspect` already runs there for the id and the timestamp. Running a
    // container to ask the binary its version would not.
    e.raw(&format!("LABEL io.kuma.builder=\"{}\"\n", crate::VERSION));
    // The version bootupd reads. bootc's install writes the installed
    // image's OCI version into /sysroot/.bootc-aleph.json, and bootupd's
    // reader requires it as a plain string — a null fails
    // bootloader-update.service on every boot. Nothing in kuma's pipeline
    // supplied one: the composed base never carries a version label
    // (rpm-ostree compose image emits none, whichever env runs it), so
    // every image kuma has ever built installed with "version": null and
    // a failed unit — invisible until the failed-unit grading landed, and
    // blamed for a week on the Fedora float. The number alone, like
    // os-release's: the full stamp's home is io.kuma.builder beside it.
    let version = env!("CARGO_PKG_VERSION");
    e.raw(&format!("LABEL org.opencontainers.image.version=\"{version}\"\n"));
}

fn sweep_lint(e: &mut Emitter<'_>) {
    e.raw(SWEEP);
    e.raw(VAR_TMPFILES);
    e.raw(LINT);
}

/// The SUID inventory ships, then the build asserts against it. Runs
/// after every package block, before the sweep and bootc's lint: the
/// enumeration must see the image's final package state.
fn suid_golden(e: &mut Emitter<'_>) {
    let golden = e.stage("suid-golden", SUID_GOLDEN);
    e.copy(&golden, "/usr/lib/kuma/suid.golden");
    e.raw(SUID_CHECK);
}

/// The relay's tailnet mapping, or the unit that takes an old one down.
pub(super) fn nostr_serve(e: &mut Emitter<'_>) {
    let config = e.config;
    let tailscaled = config.services.enable.iter().any(|s| s == "tailscaled.service");
    if config.nostr.serve && tailscaled {
        let serve = e.stage("kuma-nostr-serve", NOSTR_SERVE_SCRIPT);
        let serve_unit = e.stage("kuma-nostr-serve.service", NOSTR_SERVE_SERVICE);
        e.copy_exec(&serve, "/usr/libexec/kuma-nostr-serve");
        e.copy(&serve_unit, "/usr/lib/systemd/system/kuma-nostr-serve.service");
        e.enable(&["kuma-nostr-serve.service"]);
    } else if tailscaled {
        let off = e.stage("kuma-nostr-serve-off", NOSTR_SERVE_OFF_SCRIPT);
        let off_unit = e.stage("kuma-nostr-serve-off.service", NOSTR_SERVE_OFF_SERVICE);
        e.copy_exec(&off, "/usr/libexec/kuma-nostr-serve-off");
        e.copy(&off_unit, "/usr/lib/systemd/system/kuma-nostr-serve-off.service");
        e.enable(&["kuma-nostr-serve-off.service"]);
    }
}

/// The units a live session on installer media must not run, derived
/// from the same tables that enable them — the old shape was a
/// hand-kept list in liveiso, and a unit that joined the image without
/// joining the list read as accounted-for to a test that only checked
/// the list. Table order; `systemctl mask` does not care about the
/// order of its operands.
pub(super) fn live_masks() -> Vec<&'static str> {
    BLOCKS
        .iter()
        .flat_map(|block| {
            block.units.iter().filter_map(|(unit, live)| match live {
                Live::Masked(_) => Some(*unit),
                _ => None,
            })
        })
        .collect()
}

/// The registry. Order IS emission order: the layer order of every
/// image kuma builds. A reorder here is a golden-visible diff, which
/// is the point — it is a reviewable decision, not an accident.
/// The nostr layer's daemon unit: the first user unit with the full
/// sandbox (docs/unit-sandboxing.md carries the reasoning). The relay
/// set and the inactivity window ride the exec line — `--relay` per
/// entry, `--inactivity-lock-secs` when the switch is armed — because
/// the daemon takes no declaration of its own: the declaration is
/// kuma's, and the unit is the spelling of it systemd can run. The
/// args stay the daemon's interface even now that the declaration
/// carries their values: a binary with no config file of its own is a
/// binary whose every fact arrives on argv, and that is the shape an
/// auditor can hold in their head.
/// The daemon's exec line: the fact the unit and a delta's relay
/// drop-in must agree on, so it is written once. The drop-in's whole
/// job is overriding this line with the declaration's own relay set —
/// an override ExecStart in systemd replaces the unit's, so the
/// drop-in resets the line first and restates it.
pub(crate) fn nostrd_exec_line(nostr: &crate::config::Nostr) -> String {
    // The list is [local, ...declared]: the bunker's first subscription
    // is the relay on this machine, and the declared set follows as
    // fallbacks. A relay that is not baked (the off switch) leaves the
    // declared set alone — removal was spoken in the declaration.
    let mut relay_args = String::new();
    if nostr.relay.enable {
        relay_args.push_str(&format!(" --relay {LOCAL_RELAY_URL}"));
    }
    // Relays are only checked when the layer is on, but this line ships
    // either way. Leave out a bad one rather than refuse a declaration
    // that earlier releases accepted.
    for r in nostr.relays.iter().filter(|r| crate::config::validate_relay(r).is_ok()) {
        relay_args.push_str(&format!(" --relay {r}"));
    }
    // The switch rides only when armed: absent or 0 is the daemon's
    // own off, and a flag that repeats the default is noise the unit
    // does not need.
    let mut inactivity_arg = String::new();
    if let Some(secs) = nostr.inactivity_lock_secs.filter(|secs| *secs > 0) {
        inactivity_arg.push_str(&format!(" --inactivity-lock-secs {secs}"));
    }
    format!("/usr/bin/kuma-nostrd{relay_args}{inactivity_arg}")
}

fn nostrd_service(nostr: &crate::config::Nostr) -> String {
    let exec_line = nostrd_exec_line(nostr);
    format!(
        r#"[Unit]
Description=kumaOS nostr bunker
# The bunker is session furniture: it starts and stops with the
# graphical session, and its socket lives under the session's runtime
# directory.
PartOf=graphical-session.target
After=graphical-session.target
# The keyring adopt owns the bus name the vault reads through; the
# bunker's startup asks should never race it (three retries cover a
# slow adopt, but the order makes the race not exist).
After=kuma-keyring.service

[Service]
ExecStart={exec_line}
# The state dir has to exist before the sandbox does: ReadWritePaths
# names it, and a namespace that cannot mount a missing path fails the
# unit before the daemon runs. The `+` runs this one command unsandboxed
# — ProtectHome would refuse the write the daemon itself would need.
# Created at 0700 from birth: the pairings and the ask log land here
# (see policy.rs's private writer), and a dir born at umask width is
# world-traversable until the first write narrows it — an empty
# enumerable directory is still an account-list-shaped oracle.
ExecStartPre=+/usr/bin/mkdir -m 0700 -p %h/.local/state/kuma-nostr
# A bunker that exits zero is still a bunker that stopped answering.
Restart=always
# Same case as the relay's: a crash-loop at the default 100 ms spin is
# churn for nothing; five seconds between restarts is inaudible in a
# session and keeps the failure quiet.
RestartSec=5
# The ceiling on the one process whose leak would grow without bound
# beside a signing key: the daemon runs for weeks, and the audit that
# bounded its channels also bounds what its own bugs can take from the
# session. It idles near 12M, but opening the vault runs scrypt at
# 2^18, which takes 256M by itself: a 256M cap killed the daemon there
# on a machine without swap, and with swap it could push key material
# to disk. 512M leaves room beside it. Only one runs at a time, and a
# costlier ncryptsec is refused before it starts.
MemoryMax=512M
Slice=session.slice

# The sandbox. A bunker holds a signing key; the unit is the reason an
# attacker already inside the session is the only attacker it matters
# against, and these lines are what keep it that way.
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
# The pairing list and the activity log are the daemon's own state, and
# the socket it answers on, the only things it may write. The socket
# lives in the session's runtime directory, which ProtectSystem=strict
# would otherwise mount read-only.
ReadWritePaths=%h/.local/state/kuma-nostr %t
# A unix socket to answer on, and relays over the network.
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
PrivateTmp=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
CapabilityBoundingSet=
SystemCallArchitectures=native

[Install]
WantedBy=graphical-session.target
"#
    )
}

/// The nostr layer's enablement converger. The preset file governs
/// preset APPLICATIONS, and the build's `--global preset` ran once,
/// inside this image: the booted machine's /etc is the deployed
/// machine's, and the enable link an old image merged into it survives
/// every upgrade, because an absent file in the new image overrides
/// nothing. So the layer carries its own boot-time converger — the
/// same re-run shape the user-sync and flatpak loops give their state:
/// apply the baked preset, whatever this boot's preset file says, so a
/// delta that stands the layer down takes the skel links with it on
/// the boot it lands, and an arm puts them back.
pub(crate) const NOSTR_PRESET_SCRIPT: &str = r#"#!/bin/bash
# The preset file is the declaration's [nostr] as baked; this applies
# it to the machine's /etc on every boot. The unit names are read from
# the file itself — the preset stays the single source of truth (a
# delta rewrites the file, never this script), and no other preset
# file's opinion is applied with it.
set -euo pipefail
preset=/usr/lib/systemd/user-preset/50-kuma-nostr.preset
[ -r "$preset" ] || exit 0
readarray -t units < <(awk '$1 == "enable" || $1 == "disable" { print $2 }' "$preset")
[ "${#units[@]}" -gt 0 ] || exit 0
exec systemctl --global preset "${units[@]}"
"#;

/// Ordered before any user manager can start and read the skel links:
/// the enablement the converger writes is what the first login's
/// session manager inherits.
pub(crate) const NOSTR_PRESET_SERVICE: &str = r#"[Unit]
Description=Converge the nostr layer's enablement from the baked preset
Before=systemd-user-sessions.service greetd.service

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-nostr-preset

[Install]
WantedBy=multi-user.target
"#;

/// The nostr block: the daemon and CLI binaries, the hardened unit, and
/// the guard that refuses to bake a bunker that cannot run. The relay
/// set is the declaration's own; the local relay joins the list when
/// the port lands.
fn nostr(e: &mut Emitter<'_>) {
    let config = e.config;
    // The layer ships ALWAYS: units and binaries in every image, with
    // enablement as a preset file — the distro pattern, ship the unit
    // and let the preset decide. The gate this used to return behind is
    // the one conditional a delta build could not compile across: with
    // the layer always present, `[nostr]` on/off is a one-file delta
    // (rewrite the preset, apply it) instead of a full rebuild.
    let unit = e.stage("kuma-nostrd.service", nostrd_service(&config.nostr));
    // Supplied by write_context from beside the running binary: the
    // release carries the three together, and a build that cannot find
    // the siblings fails here rather than baking a unit whose
    // ExecStart names nothing.
    let nostrd = e.supplied("kuma-nostrd");
    let cli = e.supplied("kuma-nostr");
    let panel_desktop = e.stage("kuma-nostr-panel.desktop", NOSTR_PANEL_DESKTOP);
    e.raw("\n");
    e.copy_exec(&nostrd, "/usr/bin/kuma-nostrd");
    e.copy_exec(&cli, "/usr/bin/kuma-nostr");
    e.copy(&unit, "/usr/lib/systemd/user/kuma-nostrd.service");
    // The local relay rides too, opt-in by preset rather than by
    // absence: a delta that arms it needs the unit in the base, and
    // the base is the release example's — which arms the daemon but
    // not the local relay (the public relay is the fallback road).
    let relay = e.supplied("nip46-relay");
    let relay_unit = e.stage("nip46-relay.service", relay_service());
    e.copy_exec(&relay, "/usr/bin/nip46-relay");
    e.copy(&relay_unit, "/usr/lib/systemd/user/nip46-relay.service");

    // The tailnet exposure: a converge script and a oneshot, and only
    // when the declaration says serve — with the else-arm the ruling
    // asked for (#49): tailscaled's serve state persists across
    // rebuilds, so a machine that stopped arming serve ships the off
    // unit instead, and the off state converges by the same re-run the
    // armed state gets. The switch is the declaration's own, not an
    // inference from the relay and tailscaled both being on — those
    // two say the relay exists and that the machine talks to a
    // tailnet, and neither says a loopback-only relay belongs on it.
    // Serving also needs tailscaled; a declaration that says serve
    // without it bakes nothing, and the doctor names the missing
    // piece. (These stay build-time enables rather than preset lines:
    // they are conditional on another unit's presence, which a preset
    // file cannot see.)
    nostr_serve(e);

    // The preset file, explicit both ways for both units: a preset with
    // no opinion leaves a unit's existing enablement standing, so the
    // relay's disarm must be spoken, not implied by silence. Rendered
    // by the shared `nostr_preset_lines` — the delta side rewrites the
    // same file, and two hand-written copies of the on/off fact is how
    // one side's disable comes to mean the other's enable.
    let armed_nostrd = config.nostr.enable;
    let armed_relay = config.nostr.enable && config.nostr.relay.enable;
    let preset = e.stage(
        "50-kuma-nostr.preset",
        nostr_preset_lines(armed_nostrd, armed_relay, true, true).join("\n") + "\n",
    );
    e.copy(&preset, "/usr/lib/systemd/user-preset/50-kuma-nostr.preset");
    // --global because the bunker is session furniture for every
    // account: the first login arms it without each user opting in
    // again. preset applies the file — skel links created or taken
    // away — so the same two lines carry the on and the off.
    e.preset_global(&["kuma-nostrd.service", "nip46-relay.service"]);
    // The build's preset application covers first boots and fresh
    // installs; the deployed /etc of an UPGRADING machine keeps the
    // links its last image merged into it. The converger re-applies
    // the preset on every boot after that, which is what makes a
    // delta's enable/disable a converged fact instead of a build-side
    // one (#54): without it, a disable delivered by delta is a preset
    // file standing down over a link that never heard of it.
    let preset_sync = e.stage("kuma-nostr-preset", NOSTR_PRESET_SCRIPT);
    let preset_sync_unit = e.stage("kuma-nostr-preset.service", NOSTR_PRESET_SERVICE);
    e.copy_exec(&preset_sync, "/usr/libexec/kuma-nostr-preset");
    e.copy(&preset_sync_unit, "/usr/lib/systemd/system/kuma-nostr-preset.service");
    e.enable(&["kuma-nostr-preset.service"]);
    // The version guard is the binary-runs proof the kuma COPY carries:
    // a musl-host binary on a glibc base shows up here, at build, where
    // it costs a build, not at boot, where it costs the session.
    e.raw("RUN /usr/bin/kuma-nostrd --version\n");

    // The nostr git transport rides the layer (#79): the pinned
    // upstream archive extracts both binaries into /usr/bin, and the
    // extraction RUN is the whole gate — digest verified before a byte
    // lands, both binaries answering --version after. A wrong-arch or
    // re-tarred archive fails the build here, not a user's clone.
    // tar: the extraction unpacks the archive with it, and a base
    // composed from Fedora's minimal manifest does not ship it — the
    // brew block learned this first and this layer pays for its own
    // tools the same way, because a declaration can arm the nostr
    // layer without ever arming brew. dnf no-ops when tar is already
    // present, so a brew-bearing declaration pays nothing extra.
    // curl is the same story, for the htree download below.
    e.raw(&dnf_install("curl tar"));
    let ngit_tarball = e.stage(
        &format!("ngit-v{NGIT_PIN_VERSION}-x86_64-unknown-linux-musl.tar.gz"),
        NGIT_RELEASE_TARBALL,
    );
    // Mounted for this step, not copied: a copied archive stays in the
    // image's download even after a later step deletes it. ngit makes a
    // cache in its home even for --version, so it gets one to throw
    // away. Without it, root's cache ships in every image.
    let ngit_mount = e.mount(&ngit_tarball, "/tmp/ngit.tar.gz");
    e.raw(&format!(
        "RUN {ngit_mount} \
        \\\n    echo \"{NGIT_TARBALL_SHA256}  /tmp/ngit.tar.gz\" | sha256sum -c - \
        \\\n    && tar -xzf /tmp/ngit.tar.gz -C /usr/bin \
        \\\n    && mkdir /tmp/ngit-home \
        \\\n    && HOME=/tmp/ngit-home /usr/bin/ngit --version \
        \\\n    && HOME=/tmp/ngit-home /usr/bin/git-remote-nostr --version \
        \\\n    && HOME=/tmp/ngit-home /usr/bin/git-remote-grasp --version \
        \\\n    && rm -r /tmp/ngit-home\n"
    ));

    // The htree:// transport. The version is in the URL because this
    // repository's "latest" release can be a different package. Only
    // htree is asked its version: the helper has no flag for it.
    // The cached archive is named for its version, and any other file
    // in the cache is deleted, so old versions don't pile up. A file
    // whose digest doesn't match is downloaded again; the check before
    // tar is the gate either way. The mount is locked so two builds
    // take turns: shared, one could rewrite the file while another
    // unpacks the copy it had already checked.
    e.raw(&format!(
        "RUN --mount=type=cache,target={HTREE_CACHE},sharing=locked \
        \\\n    f={HTREE_CACHE}/hashtree-v{HTREE_PIN_VERSION}-x86_64-unknown-linux-musl.tar.gz \
        \\\n    && find {HTREE_CACHE} -mindepth 1 ! -path \"$f\" -delete \
        \\\n    && {{ echo \"{HTREE_TARBALL_SHA256}  $f\" | sha256sum -c --status - \
        \\\n    || curl -fsSL --retry 3 -o \"$f\" https://github.com/mmalmi/hashtree/releases/download/v{HTREE_PIN_VERSION}/hashtree-x86_64-unknown-linux-musl.tar.gz; }} \
        \\\n    && echo \"{HTREE_TARBALL_SHA256}  $f\" | sha256sum -c - \
        \\\n    && tar -xzf \"$f\" -C /usr/bin --no-same-owner --strip-components=1 hashtree/htree hashtree/git-remote-htree \
        \\\n    && [ -x /usr/bin/git-remote-htree ] \
        \\\n    && /usr/bin/htree --version | grep -qxF \"htree {HTREE_PIN_VERSION}\"\n"
    ));

    // The scheme handler wires a nostrconnect:// link to the shell's
    // panel — the panel itself lives in kuma-shell, which this block
    // never had to carry.
    // The cache's tool, named rather than assumed: the layer ships in
    // every variant now, and the minimal ones carry no desktop list —
    // desktop-file-utils rode those lists' closures before the delta
    // compiler started diverging content, and the RUN below died
    // exit 127 the first time a variant without them composed.
    e.raw(&dnf_install("desktop-file-utils"));
    e.copy(&panel_desktop, "/usr/share/applications/kuma-nostr-panel.desktop");
    // The cache behind the pin: chooser enumeration (the portal's
    // registered/recommended lists) is built from mimeinfo.cache, and
    // every regeneration the build inherited ran in a dnf scriptlet —
    // all of them before this COPY, the last desktop entry to land. The
    // result was two lookups disagreeing: the default in mimeapps.list
    // resolved, while every chooser offered zero apps. /usr is
    // read-only at runtime, so the cache is a build-time fact, and
    // nothing after this block writes /usr/share/applications — one run
    // here covers every entry the image ships.
    e.raw("RUN update-desktop-database /usr/share/applications\n");
}

/// The local relay's address, and the port it binds: the bunker's
/// first subscription and the relay unit's exec line agree on both,
/// because the daemon connecting to a relay that is not listening is
/// the one failure the composition can have.
pub(crate) const LOCAL_RELAY_URL: &str = "ws://127.0.0.1:7777";
pub(crate) const LOCAL_RELAY_BIND: &str = "127.0.0.1:7777";

/// The local relay's unit: the ported relay as session furniture,
/// bound to loopback — the strongest privacy story the layer tells is
/// concrete by default. The sandbox is the daemon's, minus the
/// network-shy lines: this is the one component whose job is the
/// network, and its write set is empty.
fn relay_service() -> String {
    format!(
        r#"[Unit]
Description=kumaOS nostr relay (local, loopback only)
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=/usr/bin/nip46-relay --bind {LOCAL_RELAY_BIND}
Restart=always
# A crash-loop spins at systemd's default 100 ms without this; the
# daemon is a session service, not a boot-critical one, so a slow
# restart costs seconds and buys a quiet failure.
RestartSec=5
# The daemon's ceiling, for the same reason the bunker's: a session
# daemon that runs for weeks takes a cap, so its bugs fail loudly
# instead of quietly eating the desktop. Reconciled with the relay's
# queue caps, which bound COUNT (1,000 frames per connection, 512
# connections) and not bytes: their worst case with 1 MiB frames is
# a fantasy, but this ceiling is the honest byte bound — a peer
# spraying oversized frames dies here at 256 MiB, loudly and per
# unit, which is the failure shape the caps promise.
MemoryMax=256M
Slice=session.slice

# Loopback is the boundary: the relay carries signing metadata for the
# machine's own bunker, and widening the bind is a decision made in a
# declaration, not a default.
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
MemoryDenyWriteExecute=yes
LockPersonality=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_INET AF_INET6
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
CapabilityBoundingSet=
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
SystemCallArchitectures=native

[Install]
WantedBy=graphical-session.target
"#
    )
}

/// The converge script: `tailscale serve` is a runtime action in
/// tailscaled's own state — the image cannot bake it, and re-running it
/// is the convergence. Idempotent by construction: the mapping it sets
/// is the mapping this unit wants, every boot.
pub(crate) const NOSTR_SERVE_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
# The relay is loopback-only by its own bind; this is what puts it on
# the tailnet, TLS and all, under the machine's ts.net name.
exec tailscale serve --bg 127.0.0.1:7777
"#;

/// The serve unit: a system oneshot, because `tailscale serve` speaks
/// to the system daemon's LocalAPI and the mapping is the node's.
/// Ships only when the declaration runs tailscaled — absent tailscale
/// the relay is local-only and nothing is refused. The sandbox is the
/// siblings' set: the oneshot runs as root and its only job is talking
/// to tailscaled's LocalAPI socket, so it gains nothing, loads
/// nothing, and writes nothing — if the CLI needs a write the unit
/// fails loudly in the boot lap's failed-units check, which is the
/// gate that proves the set.
pub(crate) const NOSTR_SERVE_SERVICE: &str = r#"[Unit]
Description=Expose the local nostr relay to the tailnet
Wants=tailscaled.service
After=tailscaled.service

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-nostr-serve
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
MemoryDenyWriteExecute=yes
LockPersonality=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
CapabilityBoundingSet=
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
"#;

/// The off-ramp script: tailscaled's serve state is its own and persists
/// across rebuilds, so a machine that stopped arming serve keeps the
/// relay on the tailnet until something removes it.
///
/// It removes only the mapping the on script makes: port 443, path `/`,
/// to the relay. A bare `tailscale serve off` removes every path on
/// port 443, the owner's included. With more than one it asks first,
/// and with no terminal it takes the answer as yes (read in Tailscale
/// 1.104.7's source). So the mapping is looked up, and the path named.
///
/// The JSON is read by its indentation, as not every image has a JSON
/// tool. If Tailscale isn't answering, or its output changes shape,
/// nothing is removed: doctor still reports a relay left on the
/// tailnet, and the next boot tries again. A mapping that is found and
/// can't be removed fails the unit.
pub(crate) const NOSTR_SERVE_OFF_SCRIPT: &str = r#"#!/usr/bin/bash
set -euo pipefail
status=$(tailscale serve status --json) || exit 0
awk '
    /^  "/ { web = ($0 == "  \"Web\": {") }
    /^    "/ { port = ($0 ~ /:443": [{]$/) }
    /^        "/ { root = ($0 == "        \"/\": {") }
    web && port && root && /^          "Proxy": "http:[/][/]127[.]0[.]0[.]1:7777[/]?",?$/ { found = 1 }
    END { exit !found }
' <<<"$status" || exit 0
exec tailscale serve --https=443 --set-path=/ off
"#;

/// The off unit: the on unit's else-branch made physical. Ships —
/// enabled — exactly when tailscaled is enabled and the declaration
/// does not arm serve, so both units never coexist and neither can
/// fight the other at boot. Same sandbox as the on unit: root,
/// oneshot, one LocalAPI call, nothing written.
pub(crate) const NOSTR_SERVE_OFF_SERVICE: &str = r#"[Unit]
Description=Take the local nostr relay off the tailnet (the serve layer is not armed)
Wants=tailscaled.service
After=tailscaled.service

[Service]
Type=oneshot
ExecStart=/usr/libexec/kuma-nostr-serve-off
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
MemoryDenyWriteExecute=yes
LockPersonality=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
CapabilityBoundingSet=
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
"#;

/// The bind that opens the approval panel, joining the baked binds only
/// when the block renders — a key that opens a panel that does not
/// exist is exactly the dead-key shape kuma rewrites out of stock niri.
pub(crate) const NIRI_NOSTR_BIND: &str = r#"    Mod+Ctrl+N allow-when-locked=true hotkey-overlay-title="Nostr approvals" { spawn "kuma-shell" "msg" "nostr"; }"#;

/// The scheme handler: a nostrconnect:// link clicked anywhere lands in
/// the approval panel rather than in nothing. The desktop file is the
/// handler; the mimeapps line names it. The verb carries the URI when
/// the browser passes one — the offer lands even with the panel already
/// open — and a bare `nostr` (the app-grid entry clicked with no URI)
/// opens the panel. Neither spelling toggles: a clicked link while the
/// panel is open must land the offer, not close the panel over it. And
/// NoDisplay is deliberately absent: a flatpak browser's scheme clicks
/// go through the portal, whose chooser filters NoDisplay apps to
/// nothing — a hidden handler is a handler no browser can reach. The
/// cost is one honest entry in the app grid; the alternative is the
/// feature not working at all.
pub(crate) const NOSTR_PANEL_DESKTOP: &str = r#"[Desktop Entry]
Type=Application
Name=Nostr Signer
Exec=/usr/bin/kuma-shell msg nostr %u
MimeType=x-scheme-handler/nostrconnect;
"#;

pub(super) static BLOCKS: &[Block] = &[
    Block { name: "header", emit: header, units: &[] },
    Block {
        name: "desktop-niri",
        emit: desktop_niri,
        units: &[
            // The live session is a person at a desktop, and this is its
            // shell: a live boot with no bar and no lock screen is a
            // broken one. Never masked, on purpose — it just was never
            // accounted for anywhere, because the compound --global line
            // that enables it was invisible to the old test's parser.
            ("kuma-shell.service", Live::Runs("the live session is a person at a desktop, and this is its shell")),
            // Guards an unlocked session at suspend, which a live session
            // can be exactly as much as an installed one; the hibernate
            // half is inert with no swapfile to write.
            ("kuma-sleep-guard.service", Live::Runs("it guards an unlocked live session at suspend the same way; its hibernate half is inert with no swapfile")),
            // The keyring adopt: a live session converges nothing, and
            // a live boot's autologin has no PAM unlock for it to adopt
            // anyway — the activation road it replaced gave a locked
            // daemon there too.
            ("kuma-keyring.service", Live::Masked("a live session converges nothing, and a live boot's autologin never PAM-unlocks a keyring for it to adopt")),
        ],
    },
    Block { name: "flatpak-remote", emit: flatpak_remote, units: &[] },
    Block {
        name: "flatpak-sync",
        emit: flatpak_sync,
        units: &[
            ("kuma-flatpak-sync.service", MASKED_CONVERGES),
            ("kuma-flatpak-sync.timer", MASKED_CONVERGES),
            // Joined the image in 0.13 and was never added to the old
            // mask list, which the accountability test found the first
            // time it ran.
            ("kuma-flatpak-overrides.service", Live::Masked("it converges flatpak permissions, and a live session converges nothing")),
        ],
    },
    Block {
        name: "brew",
        emit: brew,
        units: &[
            ("kuma-brew-setup.service", Live::Conditioned("runs only where brew is not yet installed: a negated ConditionPathExists in the unit text")),
            ("kuma-brew-sync.service", MASKED_CONVERGES),
            ("kuma-brew-sync.timer", MASKED_CONVERGES),
        ],
    },
    Block { name: "rpm", emit: rpm, units: &[] },
    Block { name: "sshd", emit: sshd, units: &[] },
    Block { name: "services", emit: services, units: &[] },
    Block { name: "hardening", emit: hardening, units: &[] },
    // Before plymouth on purpose: the build's one initramfs regen
    // lives there, and the conf file has to exist ahead of it.
    Block { name: "keymap", emit: keymap, units: &[] },
    Block { name: "fuse", emit: fuse, units: &[] },
    Block { name: "greenboot", emit: greenboot, units: &[] },
    Block { name: "plymouth", emit: plymouth, units: &[] },
    Block { name: "greeter-seam", emit: greeter_seam, units: &[] },
    Block {
        name: "boot-health",
        emit: boot_health,
        units: &[
            ("greenboot-healthcheck.service", Live::Masked("a live boot from squashfs has no health to grade and no fallback slot to fall back to")),
            ("greenboot-set-rollback-trigger.service", Live::Masked("live media has no rollback slot to arm")),
            ("greenboot-success.target", Live::Masked("live media has no deployment to mark healthy")),
            ("kuma-boot-health-sync.service", Live::Conditioned("waits for an ostree boot: ConditionPathExists=/run/ostree-booted")),
            ("kuma-fstab-sync.service", Live::Conditioned("waits for an ostree boot: ConditionPathExists=/run/ostree-booted")),
            ("kuma-boot-titles.service", Live::Conditioned("waits for an ostree boot: ConditionPathExists=/run/ostree-booted")),
            ("kuma-swap-label.service", Live::Conditioned("waits for the swapfile it labels: ConditionPathExists=/var/swap/swapfile")),
        ],
    },
    Block { name: "signature", emit: signature, units: &[] },
    Block { name: "fwupd", emit: fwupd, units: &[] },
    Block {
        name: "snapshots",
        emit: snapshots,
        units: &[(
            "kuma-snapshot.timer",
            Live::Masked("nothing in a live session should be armed on a schedule"),
        )],
    },
    Block {
        name: "backup",
        emit: backup,
        units: &[(
            "kuma-backup.timer",
            Live::Masked("nothing in a live session should be armed on a schedule"),
        )],
    },
    Block {
        name: "restore",
        emit: restore,
        units: &[
            ("kuma-restore.service", Live::Conditioned("waits for a restore request nobody writes on media: ConditionPathExists=/var/lib/kuma/restore-request")),
        ],
    },
    Block {
        name: "nostr",
        emit: nostr,
        units: &[
            ("kuma-nostrd.service", Live::Runs("a live session is a person at a desktop, and the bunker answers its socket either way; its vault is as ephemeral as the session")),
            ("nip46-relay.service", Live::Runs("the local relay is loopback furniture of the same session")),
            ("kuma-nostr-serve.service", Live::Masked("live media's tailscaled is ephemeral, and a serve mapping nothing can reach twice is noise")),
            ("kuma-nostr-serve-off.service", Live::Masked("the same ephemeral tailscaled has no stale mapping to remove, and an off unit un-serving nothing is boot noise")),
            ("kuma-nostr-preset.service", MASKED_CONVERGES),
        ],
    },
    Block {
        name: "vm-timezone",
        emit: vm_timezone,
        units: &[(
            "kuma-vm-timezone.service",
            Live::Runs("adopts the host's timezone through qemu fw_cfg, which a live session inside `kuma vm` wants, and exits 0 immediately when that channel is absent"),
        )],
    },
    Block {
        name: "timezone",
        emit: timezone,
        units: &[],
    },
    Block {
        name: "home-subvol",
        emit: home_subvol,
        units: &[(
            "kuma-home-subvol.service",
            Live::Conditioned("waits for an ostree boot: ConditionPathExists=/run/ostree-booted"),
        )],
    },
    Block {
        name: "user",
        emit: user,
        units: &[("kuma-user-sync.service", MASKED_CONVERGES)],
    },
    Block { name: "system-shell", emit: system_shell, units: &[] },
    Block { name: "hostname", emit: hostname, units: &[] },
    Block {
        name: "locale",
        emit: locale,
        units: &[(
            "kuma-locale.service",
            Live::Runs("the media's /etc/locale.conf comes from the image, so it finds nothing to change"),
        )],
    },
    Block {
        name: "input-methods",
        emit: input_methods,
        units: &[("kuma-fcitx5.service", Live::Runs("typing in the declared languages is part of the desktop a live session shows"))],
    },
    Block { name: "ca-anchors", emit: ca_anchors, units: &[] },
    Block { name: "branding", emit: branding_span, units: &[] },
    Block { name: "kuma-binary", emit: kuma_binary, units: &[] },
    Block { name: "declaration", emit: declaration, units: &[] },
    Block { name: "labels", emit: labels, units: &[] },
    Block { name: "suid-golden", emit: suid_golden, units: &[] },
    Block { name: "sweep-lint", emit: sweep_lint, units: &[] },
];

/// The bytes one block contributed to the real output for this
/// declaration — the per-feature test surface, so a feature's tests
/// assert on what it emits rather than grepping the whole file.
///
/// A block's COPY lines for files another block stages appear here
/// (they are its text); the enable RUNs are per-span in this carving,
/// so a single-block walk is the block's true contribution.
#[cfg(test)]
pub(super) fn emitted(config: &Config, name: &str) -> String {
    for block in BLOCKS {
        if block.name == name {
            let mut e = Emitter::new(config);
            e.enter_block(block);
            (block.emit)(&mut e);
            return e.finish().text;
        }
    }
    panic!(
        "no block named {name}; BLOCKS has {:?}",
        BLOCKS.iter().map(|b| b.name).collect::<Vec<_>>()
    );
}

/// One feature-block: a gated span of the Containerfile plus the files
/// it stages, behind one gate, in one place, and the units it enables
/// with what each does on installer media.
pub(super) struct Block {
    /// The row's address: the test surface and the invariant panics
    /// name blocks by it. A walk with nothing to complain about never
    /// reads it, which is the walk working.
    #[allow(dead_code)]
    pub(super) name: &'static str,
    pub(super) emit: fn(&mut Emitter<'_>),
    pub(super) units: Units,
}
