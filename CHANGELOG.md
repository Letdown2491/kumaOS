# Changelog

## Unreleased

## v45.17.0 (2026-12-22)

kumaUI is 1.0.0, with a promise not to break your setup before 2.0, and sleep waits for the lock screen.

### Changed

- **kumaUI is now 1.0.0.** Its settings, bar widgets, `kuma-shell msg` commands and app names now keep working until 2.0. Joining a password-protected Wi-Fi network from the desktop works again, sleep waits for the lock screen so waking the computer never shows your desktop first, and Koguma and Higuma have many fixes that prevent lost files and unsafe pastes. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v1.0.0
- **Two `kuma-shell msg` commands work differently.** If you use them in your own shortcuts or scripts, check them: `layout <number>` now counts keyboard layouts from 1 instead of 0, so add 1 to your number, and `notify` takes its whole first argument as the title instead of the first word.
- **`Super + Ctrl + N` closes the Nostr Signer panel too.** It used to only open it.
- **`Super + D` runs `kuma-shell msg launcher`,** the command's new name. `launcher-toggle` still works in your own shortcuts until kumaUI 2.0.
- **The live installer's Zen browser is 1.27.1b,** up from 1.25b.

## v45.16.0 (2026-12-15)

The installer asks for your web browser, language and typing languages, you can type Chinese, Japanese and Korean, Orchard is built in beside Flathub, and kumaUI 0.19.0 names workspaces, formats drives and shows settings waiting for an update.

### Changed

- **The desktop uses US English formats unless your `kuma.toml` names a language.** It used `C.UTF-8` before, so dates and numbers change to US formats, such as 12/15/2026, after this update and a restart. To keep the old formats, run `sudo localectl set-locale LANG=C.UTF-8`, or set `locale = "C.UTF-8"` in `[system]`. A language you set with `localectl` stays as it is.
- **kumaUI is now 0.19.0.** Kuma Updates lists settings that only an update can add, such as the language you chose when installing, with an Update button. You can type Chinese, Japanese and Korean in kumaUI's apps through Fcitx 5. Koguma formats USB drives and memory cards. On niri, you can name workspaces and give them icons from the bar, and choose the workspace an app opens on. The Nostr Signer panel is redesigned. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.19.0
- **`kuma rollback` says what going back past named workspaces needs.** kumaUI 0.19.0 keeps the workspace names you give from the bar in `~/.config/niri/local.kdl`, and the desktop in kumaOS 45.15.0 or older can't read them. When that file has any, rollback explains how to remove them before restarting.
- **The image names the tools Koguma formats drives with,** so a change in Fedora's packages can't take one away ([#174](https://github.com/Letdown2491/kumaOS/issues/174)).
- **ngit moves from 3.2.0 to 3.3.0.** It updates Rustls, its Nostr libraries and OpenSSL for upstream security fixes, and fixes RUSTSEC-2026-0592 in its URL parser. It also adds `git-remote-grasp`, for ngit's experimental `grasp://` remotes.
- **nostr moves from 0.45.10 to 0.45.11.** It accepts a newer faster-hex, so the build no longer includes heapless 0.8.0, and `cargo audit` stops reporting its nine warnings ([#136](https://github.com/Letdown2491/kumaOS/issues/136)). The newer faster-hex needs Rust 1.95, so building kuma from source now needs Rust 1.95 or newer, up from 1.89.

### Added

- **The installer asks which web browser you want,** Zen, Firefox or Chromium, and writes your own `kuma.toml` on the new computer at `~/.config/kuma/kuma.toml`, with your account and your answers. It counts from the first start, so the browser you chose installs then, with no update. `--browser` answers the question without asking. Pressing Enter at the browser, language and typing questions keeps what the image already has, and the installer stops before erasing anything if the image is too old to take your answers. The default-app list names all three browsers, so links open in whichever one you have. Because that file lists your apps, a new computer keeps the apps it started with when a later release changes the defaults ([#176](https://github.com/Letdown2491/kumaOS/issues/176)).
- **The installer asks which language you want,** from a list or as any locale such as `de_AT`, and `--language` answers it without asking. Your choice goes into your `kuma.toml` as `[system] locale`. The new computer starts in English, and one update adds your language ([#175](https://github.com/Letdown2491/kumaOS/issues/175)).
- **You can type Chinese, Japanese and Korean.** Add any of them to the new `input_methods` setting in `[system]`, or pick them in the installer (`--input-methods`), and kumaOS adds Fcitx 5 with the Pinyin, Mozc or Hangul engine, started with the desktop. Ctrl+Space switches between your keyboard layout and the engines, and Fcitx uses the same keyboard layout as the rest of the desktop. `kuma doctor` checks that Fcitx is running ([#156](https://github.com/Letdown2491/kumaOS/issues/156)).
- **Orchard is built in beside Flathub.** List an Orchard app in `flatpak` as `orchard-rocks:app.id`, such as `orchard-rocks:io.github.Letdown2491.satori`, and it installs like a Flathub app ([#115](https://github.com/Letdown2491/kumaOS/issues/115)).
- **Flatpak apps can come from other stores too.** Name a store and its address in the new `[packages.flatpak_remotes]`, an OCI registry or a signed `.flatpakrepo` file, and list its apps in `flatpak` as `name:app.id`. Stores are built into the system like Flathub, so a new one arrives with the next update, which asks for your password, and its apps install after that. The build stops unless Flatpak reads a `.flatpakrepo` file as signed and served over HTTPS, and apps from an OCI registry take their runtimes from Flathub. `kuma edit flatpak add` checks names against each store's list, and `kuma doctor` checks that every store is set up ([#115](https://github.com/Letdown2491/kumaOS/issues/115)).
- **`kuma doctor` and `kuma update --check` say when an update is waiting** to build in a setting from your `kuma.toml`, such as a language, input methods or a Flatpak store, and `kuma update --check --json` lists them in `waiting`.

### Fixed

- **`kuma vm --apply` works on images whose account uses fish,** such as the published example. It failed before copying anything, because fish couldn't run its copy script.
- **`kuma vm` makes a 40 GB disk, so `kuma vm --apply` has room to copy a new system into it.** The 20 GB disk had too little free space for a current image. The disk only takes up what it uses, and a disk made by an older kuma needs `kuma vm --rebuild` to grow ([#178](https://github.com/Letdown2491/kumaOS/issues/178)).

## v45.15.0 (2026-12-14)

kumaUI 0.18.0 keeps your desktop's settings safe when you update or go back. kuma's entries in the app menu get plain names, and the guides say where your settings live.

### Changed

- **kuma's entries in the app menu have plain names.** Type `kuma` in the app menu to find Kuma Setup, Kuma Capture, Kuma Health, Kuma Build, Kuma Rollback and Kuma Snapshots. They used to be called Edit Declaration, Review Proposals, System Health, Rebuild System, Roll Back and Snapshots. Show Drift and Check for Updates are gone: Kuma Capture lists the same apps and says how to keep them, and Kuma Updates on the bar checks for both kinds of update. If you pinned either one to the dock, unpin it. [Using kumaOS](docs/using.md#find-kuma-in-the-app-menu) lists what each entry runs.
- **kumaUI is now 0.18.0.** Your desktop's settings and saved state now come with a written promise: a newer version reads what an older one saved, and going back to 0.18.0 or later keeps settings it doesn't know instead of dropping them. Emoji show in notifications again, Koguma copes with Trash entries written by other apps and reopens with the right tab in front, and the Wi-Fi panel lists each network once. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.18.0
- **htree moves from 0.5.26 to 0.5.28.** It checks the Git objects it downloads for SHA-1 collisions before saving them, can clone and fetch from `htree://nhash1...` addresses without a relay, and supports Git repositories that use SHA-256.
- **Going back keeps your desktop's settings.** We tested going from 45.15.0 back to 45.14.0 and forward again: the desktop and its apps start, and your settings stay. Going back to 45.14.0 or older removes any bar widget that only the newer version has, and 45.15.0 adds none. If you change a list in the older version, such as the widgets on the bar, anything in it that version didn't know is lost. [Using kumaOS](docs/using.md#go-back-to-the-previous-system) has the details ([#171](https://github.com/Letdown2491/kumaOS/issues/171)).
- **The guides say where your desktop's settings are.** [Moving](docs/moving.md#from-another-kumaos-computer) explains how to take them to another kumaOS computer, and [Backups](docs/backups.md#whats-included) says backups include them. They aren't part of `kuma.toml`, so a fresh install starts without them ([#162](https://github.com/Letdown2491/kumaOS/issues/162)).
- **The known limits say kumaOS can't type Chinese, Japanese or Korean yet.** It shows them, but has no input method to type them with ([#156](https://github.com/Letdown2491/kumaOS/issues/156)).

### Fixed

- **Building kumaUI for your own image no longer needs an extra container step.** [Building your own image](docs/building.md#2-build-kumaui-if-you-want-niri) had you build a container by hand, but kumaUI's build script now sets up its own. Skip that step if you saved the commands.

## v45.14.0 (2026-12-13)

htree now stops a push when it can tell it would make a private repository public, and kumaUI 0.17.0 fixes a lock screen leak, shows your drives' health and your graphics card in Kamuy, and finds settings from the launcher.

### Fixed

- **htree stops a push that it can tell would make a private repository public.** htree moves from 0.5.5 to 0.5.26. kumaOS 45.9.0 to 45.13.0 came with versions that could publish your own private or link-only `htree://` repository for everyone if you pushed to an address without its `#private` or `#k=` part. The push now stops when htree can tell that the repository is private. It can't always tell, so keep that part of the address, and check it with `git remote -v`. If a repository was already published, treat everything in its history as public and replace any passwords or keys it held, because updating can't take it back.
- **`kuma doctor` accepts kumaUI programs you built yourself.** It used to warn about every kumaUI program in `~/.local/bin` that wasn't identical to the system's, which a local build never is. It now passes the ones built from the kumaUI commit this kuma uses, and still warns about older ones ([#169](https://github.com/Letdown2491/kumaOS/issues/169)).
- **`kuma build` works after an update from Kuma Updates.** On a computer that builds its own system, the panel's update left your account with an older base than `kuma.lock` records, so the next `kuma build` in a terminal stopped with an error. It now makes a fresh base and says so. The first build after such an update takes a few minutes longer, and can include newer Fedora packages.

### Changed

- **kumaUI is now 0.17.0.** It fixes a lock screen leak: every fingerprint check left a file open, and after many hours locked, unlocking might have failed. Kamuy gains tiles for your graphics card (AMD only so far) and your drives' health, with a self-test you can run, and shows details for any process. The launcher finds settings as well as apps. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.17.0
- **kuma uses tokio 1.54.2 and rustls 0.23.49**, along with the latest releases of six crates they and others depend on.

## v45.13.0 (2026-12-10)

kumaUI 0.16.1 brings the shell's own Alt+Tab app switcher and firmware updates in Kuma Updates, your own niri settings get a file of their own, and `kuma clean` stops touching other programs' Podman images.

### Changed

- **kumaUI is now 0.16.1.** The shell has its own Alt+Tab app switcher, which shows your apps from every workspace and screen, most recently used first, and Alt+` steps through one app's windows. Kuma Updates lists firmware updates from fwupd and says when a package check failed, instead of calling your packages up to date. Koguma gains filters by type, size and date, checksums, a list of recent operations, and clearer cut, hidden and trash states. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.16.0 and https://github.com/Letdown2491/kumaUI/releases/tag/v0.16.1
- **Your own niri settings go in `~/.config/niri/user.kdl`.** The docs used to say you could put them in `~/.config/niri/local.kdl`, but the desktop rewrites that file and stops saving display settings if it finds anything it didn't write. niri now also reads `user.kdl`, last, so your settings there win over the system's and the desktop's. If you added your own settings to `local.kdl`, move them to `user.kdl` ([#168](https://github.com/Letdown2491/kumaOS/issues/168)).
- **`kuma clean` only deletes kuma's own leftovers.** It used to delete every unnamed Podman image and every abandoned build container, including other programs', such as another project's build cache. It now picks out kuma's by the label every kuma build carries, and `kuma doctor` counts the same set. Leftovers from builds made before 45.13.0 aren't labeled the same way, so `kuma clean` leaves them; `podman image prune` removes them, along with every other unnamed image. The label now sits at the start of the image, so the first build after updating reruns every step instead of reusing earlier ones ([#161](https://github.com/Letdown2491/kumaOS/issues/161)).
- **With `--json`, the exit code is now a promise.** It's zero when `ok` is true and isn't zero when `ok` is false, for both `kuma` and `kuma-nostr`. [Scripts and AI agents](docs/agents.md) now also lists the fields inside the update documents, such as each package's `severity`, and says that a failed package check has no `moved` list ([#166](https://github.com/Letdown2491/kumaOS/issues/166)).
- **`kuma rollback` says what going back past the new app switcher needs.** When `~/.config/niri/local.kdl` holds the switcher's keys, it explains how to remove them before restarting into kumaOS 45.12.0 or older, whose desktop can't read them.
- **The known limits list screen readers, screen rotation and computers with two graphics chips.** The desktop's own apps can't be read by a screen reader yet, 2-in-1 laptops and tablets don't turn the screen by themselves, and on a laptop with two graphics chips apps run on the built-in one unless you start them with `DRI_PRIME=1` ([#164](https://github.com/Letdown2491/kumaOS/issues/164)).
- **kuma uses cpufeatures, hybrid-array and rand at their latest patch releases.**

### Fixed

- **The Nostr signer keeps a single copy of your key in the keyring.** If something else added details to the keyring item, such as a move to another keyring service, the signer saved a second copy and could read the old one back after a restart, losing changes like new pairings. It now reads the newest copy and removes the others when it saves ([#43](https://github.com/Letdown2491/kumaOS/issues/43)).

## v45.12.0 (2026-12-09)

The boot screen and disk unlock prompt show the kumaOS logo, kumaUI 0.15.0 brings a better terminal and working tray menus, and `kuma update` only needs GitHub when htree's version changes.

### Changed

- **The boot screen shows the kumaOS logo.** While the computer starts, the logo pulses gently on deep green. On an encrypted computer, the disk unlock prompt shows the logo above a larger message and a password field. It replaces the spinner animation kumaOS borrowed from another project.
- **kumaUI is now 0.15.0.** Higuma opens file and folder links, asks before closing a tab with a program running, takes dropped files as paths, and marks a tab whose bell rang. Tray menus show their entries, which they never did before, the notification bell goes dark once you've dealt with everything, and the shell keeps your settings when you go back to an older kumaOS (from this version on). Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.15.0
- **`kuma update` downloads htree once per version.** Building an image used to download htree, the `htree://` git helper, from GitHub almost every time. The download is now kept between builds and reused while its checksum matches, so an update only needs GitHub when htree's version changes.

### Fixed

- **kuma uses serde_json 1.0.157**, which fixes two advisories: RUSTSEC-2026-0649 (a raw JSON value read from a map skipped validation) and RUSTSEC-2026-0650 (parsing untrusted JSON could overflow the stack).

## v45.11.0 (2026-12-04)

kuma speaks in plain words, `kuma doctor` checks your drives and firmware, and the desktop's Kuma Updates panel reads kuma's JSON instead of its sentences.

**Before you update:**

- **Scripts that read kuma's sentences should read its JSON instead.** Every message is reworded. With `--json`, match on keys, `state`, each action's `rel` and `cmd`, and each doctor check's `name` and `grade`. Progress messages on stderr are now `{"progress": "..."}` lines. The image's kumaUI 0.14.0 already reads kuma this way.

### Changed

- **With `--json`, kuma's progress messages on stderr are JSON lines.** Each one reads `{"progress": "..."}`, so a program can tell kuma's steps from podman's and bootc's output without matching sentences, which changed in this release ([#158](https://github.com/Letdown2491/kumaOS/issues/158)). Without `--json`, nothing changes.
- **`kuma upgrade --check --json` on a computer without a desktop answers instead of failing.** There's no release for these computers, so it returns `"ok": true` and `"lane": "none"`, and suggests `kuma update`. Without `--json`, it says so as before. [Scripts and AI agents](docs/agents.md#updates) lists `lane` and the `progress` lines as stable.
- **`kuma doctor` is easier to read.** It opens with how your computer is doing ("Everything looks good." or "1 thing needs attention."), shows each problem with the command that fixes it, then gives one line for each group of checks that's fine: System, Apps, Desktop, Security, Storage and Nostr. `kuma doctor --all` lists every check under its group. On a terminal, grades and fix commands are coloured; set `NO_COLOR` to turn that off.
- **Bare `kuma` speaks plainly too.** It opens with a sentence such as "This computer matches kuma.toml. Nothing is waiting.", labels its facts kuma.toml, System and Computer, and lists what to run next with what each command does. `kuma --json` keeps its `state`, keys and actions; only the sentences in it changed.
- **Every doctor message is rewritten in plain words.** "kuma-backup.timer active (daily)" now reads "Backups run daily". Scripts and agents that read `kuma doctor --json` should match on each check's `name` and `grade`, which haven't changed, not on its `detail` text, which has.
- **The other commands speak plainly too.** `diff`, `check`, `capture`, `add`, `remove`, `update`, `upgrade`, `switch`, `rollback`, `sync`, `clean`, `snapshot`, `backup`, `keymap`, `hibernate`, `install`, `iso`, `vm`, `passwd`, `dev install`, `kuma --help` and `kuma-nostr` now say what happens to your computer in everyday words, such as "The new system starts on the next restart." instead of "Staged.", and list the commands to run next under Next. Package changes read as sentences. In `--json` output, keys, states, `rel` and `cmd` are unchanged; only the sentences changed.

### Added

- **`kuma doctor` checks your drives' health** ([#157](https://github.com/Letdown2491/kumaOS/issues/157)). It reads what udisks2 already knows about NVMe and SATA drives. It fails when a drive says it's about to fail, fails a self-test or runs out of spare blocks, and suggests backing up now. It warns about bad sectors, heavy wear or a drive that's too hot. Drives that can't report their health, such as a VM's disk or most USB enclosures, are noted, not graded.
- **`kuma doctor` tells you about firmware updates** ([#151](https://github.com/Letdown2491/kumaOS/issues/151)). fwupd already downloads the list of updates for your computer's UEFI, drives, docks and other hardware every day, but nothing said when one was waiting. Doctor now warns, names each device and its new version, and suggests `fwupdmgr update`. It says when it couldn't check, or when fwupd's list is over a month old, instead of calling the computer up to date. [Use kumaOS](docs/using.md#firmware-updates) explains installing them, and that firmware can't be rolled back.

### Fixed

- **`kuma dev install` no longer prints the Nostr signer's unit file** before its report.
- **Previewing an upgrade no longer removes a developer install.** `kuma upgrade` without `--yes`, and `kuma update` without `--yes`, deleted a developer install once the system had reached its version. Only `--yes` removes it now.
- **`kuma diff` no longer says "No drift" under a list of apps kuma.toml doesn't have.** When apps or tools are installed outside kuma.toml, it now says everything in kuma.toml is in place and that another computer built from it won't have the ones listed.
- **`kuma keymap status` no longer says the disk password prompt "still uses the old layout"** on computers where every layout matches. It now says which layout the prompt uses.

### Image

- **kumaUI is now 0.14.0.** Every panel works from the keyboard, Kamuy shows your battery on laptops, and the Kuma Updates panel reads kuma 45.11.0's new output, so it shows every step of installing a release. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.14.0
- **Building an image no longer downloads Flathub's remote file.** kumaOS now carries it, so `kuma update` and `kuma build` keep working when that one address fails, as it did on December 4, 2026.
- **htree moves to 0.5.5.** `git clone`, `fetch` and `push` over `htree://` are faster, and fetching from Blossom servers is more reliable. Image builds download 24 MB for it instead of 54 MB.
- **Thunderbolt docks and devices work without a terminal.** The image now has `bolt`, which approves new Thunderbolt devices as you plug them in on computers with DMA protection. Older computers need `boltctl enroll` once, as [Fixing problems](docs/troubleshooting.md#a-thunderbolt-dock-or-device-doesnt-work) shows.
- **Steam Input works with more controllers.** The image now has Valve's device rules (`steam-devices`), so Steam can use the gyro, touchpads and remapping on PlayStation, Switch, Xbox Elite, 8BitDo and other controllers, and VR headsets. These rules also let programs you run create a virtual keyboard or mouse, which [Security](SECURITY.md#with-a-desktop) explains.

## v45.10.0 (2026-12-03)

The installer works with no internet, the desktop's Kuma Updates panel can install new releases, and COSMIC is gone.

**Before you update:**

- **Update in a terminal this time.** The desktop's Update button in 45.9.0 can't install a new release. Run `kuma upgrade --yes` and restart. From 45.10.0 on, the Kuma Updates panel can install releases itself.
- **COSMIC is gone.** A `kuma.toml` with `desktop = "cosmic"` now stops with a message instead of building. Move to niri first, using [the tested steps](docs/desktops.md#move-from-cosmic-to-niri): change the desktop line, then `kuma build` and `kuma switch --yes` with the kuma you have. Your files, Flatpaks and Homebrew packages stay, and `kuma rollback --yes` takes you back. kuma never changes your desktop for you.
- **`kuma iso` makes only the live installer.** The Anaconda installer it used to make is gone, without the usual release of notice: the live installer now does everything it did. Scripts that run `kuma iso --live` keep working.

### Added

- **The live installer installs with no internet** ([#134](https://github.com/Letdown2491/kumaOS/issues/134)). The desktop you try is the image, so installing copies it. With internet, an installer made from a published image still downloads it, so the computer matches the release. Made from your own build, it installs your image, and the computer updates like one you built yourself: `kuma update` rebuilds it from its `kuma.toml`, and `kuma upgrade` adds your setup to the newest release. The live desktop now has the manuals, documentation and fonts it used to leave out, and the ISO stays under GitHub's 2 GB limit for release files.

### Removed

- **The COSMIC desktop** ([#139](https://github.com/Letdown2491/kumaOS/issues/139)), announced in 45.9.0. Its example declaration and its build, CI and publish options are gone too. The niri image no longer carries `mate-polkit`, which only COSMIC used.
- **The Anaconda installer** that plain `kuma iso` made, along with bootc-image-builder, the archived tool that built it. Building an installer no longer needs `sudo`.

### Fixed

- **`kuma upgrade --check` no longer needs `sudo`** ([#150](https://github.com/Letdown2491/kumaOS/issues/150)). It asked for your password, and with no terminal, the way the desktop's Kuma Updates panel runs it, `sudo` failed and still counted a failed login. The check now reads what the computer runs from `rpm-ostree` and asks the registry as you. `kuma upgrade --yes` still asks for your password.
- **`kuma update` no longer warns that it cannot write `/usr/lib/kuma/kuma.lock`.** Without a `kuma.toml` of your own, the lock now goes in `~/.local/state/kuma`, so the next update can show which packages changed.
- **`kuma vm` lets you sign in with your SSH key again** ([#148](https://github.com/Letdown2491/kumaOS/issues/148)). The VM used to refuse the key unless your `kuma.toml` listed SSH keys, so only the password worked. Every image now has the sshd setting that reads kuma's key folder.

### Image

- **kumaUI is now 0.13.0.** The Kuma Updates panel can install new kumaOS releases, and lists them apart from Fedora updates. Keep awake, in quick settings, stops the screen from locking. A display change that could leave you without a picture is undone after 15 seconds unless you keep it. The password prompt for admin tasks no longer counts a fingerprint attempt as a wrong password. Its release notes list everything: https://github.com/Letdown2491/kumaUI/releases/tag/v0.13.0
- **fastfetch shows the kumaOS logo.** The website's k icon, drawn in color, replaces the bear. The card names kumaUI and its version beside the window manager, and calls kumaUI's terminal Higuma, with its version. The package counts fit on one line, and the color swatches at the bottom are gone. A fastfetch config in your home folder still wins.

## v45.9.0 (2026-12-01)

Security fixes for `kuma run`, Homebrew, the nostr bunker and more. `kuma
install` works on real disks again, restores pick the right backup, and
the image is smaller.

**Before you update:**

- **If you use Homebrew, don't open a root terminal or run `sudo kuma
  diff` or `sudo kuma capture` until you have updated and restarted.**
  The published niri image includes Homebrew. Don't use `kuma run` for
  anything you don't trust until then either (see Security).
- **The desktop's Update button does not install this release.** From
  44.6.0 to 45.8.0 it fails on an installed niri machine (see Fixed).
  Where it works, it keeps the kuma and the bunker you have. Upgrade in
  a terminal instead. Later releases need the same, so `kuma upgrade
  --check` says when there is one. `kuma upgrade` only works where an
  image is published, and only niri's is. On COSMIC or without a
  desktop, build with the new kuma instead.
- **If you have ever built your own niri system, do not use your
  installed kuma for this upgrade.** That includes `kuma update --yes`
  and the Update button. In 44.15.1, 44.15.2, and 45.0.1 to 45.8.0,
  `kuma upgrade` can leave out parts of your setup (see Fixed). Use the
  new kuma, which has the fix. This also works if you never built your
  own:

  ```console
  $ curl -LO https://github.com/Letdown2491/kumaOS/releases/download/v45.9.0/kuma-x86_64-unknown-linux-musl
  $ chmod +x kuma-x86_64-unknown-linux-musl
  $ ./kuma-x86_64-unknown-linux-musl upgrade --yes
  ```

  Do not use `sudo`. Restart, and `kuma --version` should say 45.9.0.
  Then delete the download. SECURITY.md says how to check that it came
  from us. If you never built your own system, the installed `kuma
  upgrade --yes` is fine.
- **Tailscale, Trayscale and `git-core-doc` leave the niri example.** A
  machine that follows the published niri image without its own
  declaration loses all three. The COSMIC example drops Trayscale and
  `git-core-doc`. To keep one, name it in your declaration. For
  Tailscale, add `tailscale` to `rpm` and `tailscaled.service` to
  `[services]` `enable`. Homebrew's tailscale does not set up that
  service. `git help <command>` needs `git-core-doc`.
- **The first unlock ties your pairings to the key it finds.** If you
  ever destroyed or replaced your identity, run `kuma-nostr apps`
  first. Revoke any app you no longer want.
- **COSMIC is deprecated.** `desktop = "cosmic"` still works, but a
  later release will remove it. Use `desktop = "niri"` instead. `kuma
  check` and image builds say so.
- **Building an image now downloads htree from GitHub.** This includes
  `kuma update` and the desktop's Update button. If GitHub can't be
  reached, the build may fail, but the running system doesn't change.
  `kuma upgrade` doesn't need this download. Building a live ISO with a
  desktop also downloads Zen from GitHub. Neither needs a GitHub account.

### Security

- **Harmful videos could trigger memory bugs in the file manager.** On
  niri, versions 44.7.0 to 45.8.0 had bugs in Koguma's own code. Copies
  from our releases also had their own FFmpeg 8.0, which system updates
  couldn't fix. One of its known bugs, CVE-2026-8461, can sometimes let
  a video run code. Opening a folder in grid view may be enough to
  trigger some of these bugs. Koguma now has fixes for its own bugs and
  uses the system's FFmpeg. Until you update and restart, don't use it
  to open videos or AVIF pictures you don't trust, or folders that
  contain them. If you build your own image, update kuma and rebuild
  kumaUI too. The build now stops if Koguma can't use the image's
  FFmpeg, and the message says what to do. Your current system stays as
  it is.
- **The bunker checks an event's signature before it acts on it.** A
  relay could resend a captured request with a new id and date, or use
  up a paired app's rate limit.
- **Answered requests stay answered.** The replay memory now survives a
  lock, an unlock and a rotation. After a restart, requests dated
  before it are refused, so an app has to send those again. Strangers
  can no longer fill the memory that protects paired apps.
- **Locking no longer waits for relays.** A relay that stopped
  responding could leave the key in memory and block other commands.
- **Pairings belong to one identity.** A new key, or a destroy, unpairs
  every app and drops remembered approvals and waiting prompts. Revoked
  apps stay revoked, at Ask. An approval for a removed app, or a request
  sent to an earlier identity, no longer runs.
- **An un-revoked app stays out until it uses a new URI.** It used to
  come back at its old level after a lock and unlock, or a restart. An
  app un-revoked by an older version still counts as paired. Revoke or
  delete it to keep it out.
- **Waiting requests are limited** to 32 for each app and 128 in all.
  An app that logged out while a request waited could also stop the
  daemon answering. If a thread panics now, the daemon exits and systemd
  restarts it.
- **`kuma run` shows a command only what it needs.** From 45.1.0 to
  45.8.0, the command could read other files you can read, such as
  snapshots of your home folder, and `no-home` could send them over the
  internet. It now gets the system's programs and settings, Homebrew's
  programs, and the folder you run it in. Copy anything else it needs
  into that folder. It also refuses to run in a snapshot or a system
  folder such as `/proc`.
- **`kuma run no-home` can't connect to your X11 apps.** It now blocks
  abstract sockets from outside the sandbox. This needs Linux 6.12 or
  newer with Landlock turned on, which kumaOS has. On systems without
  it, `no-home` no longer runs. `airlock` still does, but it has no
  internet.
- **`kuma doctor` warns about signature settings that replace the
  system's.** With your own `policy.json`, updates might not check
  kumaOS's signature. The warning says what to do.
- **An app can't hide a Blossom delete behind another action.** kuma
  looked only at the first action in a request, but signed them all. At
  Basic, or with a remembered approval, an app could get permission to
  delete files without asking. At Ask, the prompt could name only the
  safe action. Now only one download, upload or list can skip the prompt
  or be remembered. Anything else always asks, unless the app is set to
  Trust, and the prompt shows every action. In 44.4.0 and 44.5.0, Basic
  allowed every Blossom action.
- **An app can't put its own words in an encrypt or decrypt prompt.**
  The prompt now shows the other person's key only if it's a real one.
  `kuma-nostr` also removes terminal control codes from prompts.
- **A relay's redirect follows the rules for relay addresses.** It must
  use `wss://`. Only a relay on this computer can use `ws://`, and only
  to send you to another one on this computer.
- **Writing `kuma.lock` no longer changes its folder's permissions.**
  With `sudo` and a config file in a folder such as `/etc`, it could
  stop other programs from using that folder. An existing folder keeps
  the permissions it has now.
- **Root no longer runs Homebrew**, either when a terminal opens or for
  `sudo kuma diff` and `sudo kuma capture`. Homebrew's files belong to
  the first account (user ID 1000), so from 0.2.0 to 45.8.0 that
  account, or malware running as it, could change them and wait for root
  to run them. Other accounts still run Homebrew, so they have to trust
  the first one. If you changed `/etc/profile.d/kuma-brew.sh` or
  `/etc/fish/conf.d/kuma-brew.fish`, the update keeps your copy. After
  you restart, replace it:

  ```console
  $ sudo cp /usr/etc/profile.d/kuma-brew.sh /etc/profile.d/
  $ sudo cp /usr/etc/fish/conf.d/kuma-brew.fish /etc/fish/conf.d/
  ```
- **`kuma doctor --report` hides the values of apps' environment
  variables**, which can hold tokens. It used to include them, so check
  any report you have shared. The variable names still appear.
- **Errors about `kuma.toml` no longer show password hashes, or quote
  the file.** They could show a whole line, or a password hash that kuma
  didn't accept. Since 45.2.0, a mistake in your own `kuma.toml` could
  put them in the system log, and part of that in `kuma doctor
  --report`. Errors now say which line or setting is wrong. Check any
  errors, logs or reports you have shared. If one shows a password, its
  hash or a token, change that password or token. The update doesn't
  remove old log entries.
- **A bad relay address can't add lines to the signer's service file.**
  Since 44.10.0, an image includes that file even when `[nostr]` is off,
  but kuma only checks the addresses when it's on. While it's off, bad
  addresses are now left out of the file.
- **`sudo kuma doctor` no longer trusts other accounts' niri settings.**
  From 44.1.0 to 45.8.0, someone with another account could use that
  file to make it hang or to send hidden control codes to your terminal.
- **Setting an app's level clears its remembered approvals.** An app you
  moved to Ask could still use one for up to an hour.
- **Stopping an image build no longer leaves an AppArmor limit off.**
  Where `kernel.apparmor_restrict_unprivileged_userns` is on, as on
  Ubuntu, kuma turns it off while it makes the base. Ctrl+C or a crash
  could leave it off until you restarted. A small helper now turns it
  back on, even if kuma is killed.
- **`nostr` moves to 0.45.8 (#131)**, where NIP-44 checks its MAC in
  constant time. The other compatible dependencies are updated too.
- **ngit moves to 3.2.0**, which checks the pairing secret a remote
  signer returns.
- **RPM Fusion's first package has its signature checked.** It adds RPM
  Fusion's repositories and key, and used to be trusted because it came
  over HTTPS. The key now comes from a Fedora package. Building a
  desktop image fails if the check does.

### Installing

- **Installing to a disk image file no longer changes this computer's
  firmware.** `kuma install` to a file, and building a disk with `kuma
  vm`, could delete the boot entry your computer uses if it was called
  `kumaOS`, then put one that could not start first in the list. If you
  have used either, run `efibootmgr` and check the entry for your own
  disk. Installing to a real disk still adds its entry.
- **`kuma install` works on real disks again.** From 44.2.0 to 45.8.0 it
  stopped with "0.0G is too small" on every one. Nothing was written.
- **A disk that is part of something else is refused** before any
  question: btrfs across several disks, ZFS, bcache, and anything that
  is not a whole disk. Without the error above, installing to a second
  disk of a mounted btrfs would have wiped its signature. A clone of a
  btrfs disk is refused while the original is connected.
- **Install checks the disk again right before erasing it.** It stops if
  the disk is now in use, or if its name now belongs to a different
  disk. It also reads every disk, because traces of an older filesystem
  can hide a shared btrfs. So it can still refuse after you type
  `erase`, but before anything is erased. Keep every disk connected,
  because it can't see part of a btrfs on one that isn't. It also stops
  if it can't finish a check. Some failed checks used to count as "no
  problem".
- **In a terminal, install asks everything once, shows your answers, and
  starts only when you type `erase`**, even with `--yes`. Without a
  terminal, `--yes` still installs without asking. Without `--yes`, a
  script still gets only the plan.
- **It asks for the keyboard layout, the time zone and, on live media,
  whether to keep the Wi-Fi connection.** The layout also applies to the
  disk passphrase prompt. `--keymap` and `--timezone` answer the first
  two. Partition sizes are no longer asked for. `--esp` and `--boot`
  still set them.
- **Account names that would leave nobody able to log in are refused.**
  A missing group no longer stops the other groups and accounts. Names
  and groups that only the image can check are checked after the disk
  is erased.
- **The suggested command includes every option you gave.** It used to
  leave out `--restore` and the account options.
- **The live ISO carries Zen instead of Firefox**, so you try the browser
  the examples install. It is Zen's own build (1.25b), with its updater
  off. Installed machines still get the flatpak.
- **The live ISO is smaller.** It is packed more tightly, and leaves out
  the Nostr Git tools, manuals, most documentation and a Chinese,
  Japanese and Korean font for terminals. Installed systems still have
  all of them.
- **kuma now says which media installs your own build.** The live ISO
  can't install an image that is only on the machine that built it. The
  older ISO, from plain `kuma iso`, carries the image. 44.2.0 said
  `--live` would become the default in 45.0.0. It has not, and won't
  until live media can carry the image too.
- **`kuma iso` builds again.** Fedora 45 moved its repository files, and
  the older ISO's builder stopped with "There are no enabled
  repositories". Your image isn't changed.

### Backups and restores

- **`kuma install --restore` works with the published images.** Only
  images with `[backup]` had the restore service, so the official ISO
  restored nothing and gave no error. Every image now has it, and
  `restic`. Install refuses an image that can't restore, but can only
  check after the disk is erased. Restoring does not turn backups on.
- **The login screen no longer waits for the network** when there's
  nothing to restore. From 0.14.0 to 45.8.0, niri images with `[backup]`
  waited at every startup, for up to a minute. A restore still waits for
  the network and finishes before you can sign in.
- **A restore uses the right computer's backup.** Install asks which
  one, or takes `--restore-host`. If you don't choose, the first boot
  uses the only computer there, or the one with this machine's name.
  Otherwise it restores nothing and logs the names. `kuma backup
  --restore` uses this computer's newest backup, or stops and lists the
  others. Computers that share a name can't be told apart.
- **A restore preview and its command use the same backup.**
  `--list` shows each backup's computer. Its `--json` output is
  unchanged.
- **A retried first-boot restore keeps newer files.** It also gives up
  in under a minute when there is no network, and tries again at the
  next boot. Files you deleted in between come back, and a file with an
  older date can still be replaced.
- **`kuma backup --init` works on a repository that already exists.**
- **`kuma hibernate --off` no longer loses data.** It could empty
  `/etc/fstab`, remove entries after kuma's own, or delete other files
  in the swap subvolume. Turning hibernate on and off before a restart
  no longer leaves the next boot trying to resume.

### Commands

- **`kuma doctor` no longer crashes** when several of your own services
  name programs that are gone. It could since 45.7.3.
- **`kuma doctor` and other messages are easier to understand.** Scripts
  should use `--json` fields, not message text.
- **`update --yes`, `switch --yes`, `upgrade` and `rollback --yes` stop
  at once on a machine without bootc.**
- **`upgrade --check --json` gains `status`**: `current`, `behind` or
  `unknown`. `current` is unchanged.
- **Under `sudo`, kuma finds your declaration** when root has none, and
  says so. It is now used before `./kuma.toml`. `--config` still wins.
- **The desktop's Update button uses your declaration too**, if you are
  an admin. Before, it tried to build the image's copy, without your
  changes. Clicking it now applies the ones you have saved, as `kuma
  update --yes` does. Nobody else's declaration is used, even if an
  admin types the password.
- **`add`, `remove` and `capture` replace `kuma.toml` in one step** where
  they can, and keep its owner and mode. `remove` takes a name out of
  every list.
- **Suggested commands keep `--config` and `--tag`.** An `update` preview
  suggests `switch --yes`, which uses the image it just built.
  `switch --tag` works when another tag was built last. On a machine
  that follows a registry image, bare `kuma` suggests `kuma upgrade`.
- **`kuma vm` no longer needs `qemu-img`.** New disks are in
  `raw/disk.raw`. A disk you already have keeps working until
  `--rebuild` replaces it.
- **`kuma vm` starts its disks with UEFI firmware.** Disks made since
  44.2.0 need it. It comes with Fedora's `qemu-kvm`.
- **`kuma run` needs a command**, and refuses `/tmp` and other
  directories that would give the sandbox your session's sockets.
- **JSON output:** `clean` lists images that containers still use, in
  `images_held`. `backup --restore` and `snapshot --restore` print one
  document, when the work is done. Both `keymap` commands include `ok`
  and `actions`. A command with no JSON output says it is ignoring
  `--json`.
- **`kuma-nostr`:** `apps` shows each public key and whether the app is
  revoked or needs a new URI, and `log` shows dates. `connect` needs a
  URI, and `level` checks its value. With `--json`, a refused command
  exits with an error.
- Every command has a one-line summary. The rest is in its own `--help`.

### Image

- **kumaUI is now 0.12.0.** It adds a quick settings panel and more dock
  options. The lock screen, notifications and Settings have new looks.
  Its release notes list everything:
  https://github.com/Letdown2491/kumaUI/releases/tag/v0.12.0
- **`Super + S` opens quick settings**, and the new `Super + Shift + W`
  opens Wallpapers. To see every setting, click **All settings** in quick
  settings, or run `kuma-shell msg settings`. If `Super + Shift + W`
  already does something in your `~/.config/niri/local.kdl`, your
  shortcut still wins.
- **`playerctl` is gone from niri.** The media keys don't use it. If
  your own scripts do, add `playerctl` to `rpm`.
- **The file manager blocks some video formats.** These include ProRes,
  MPEG-1, MPEG-2, WMV and Theora. Videos with TrueHD or WMA sound play
  silently if their video format is allowed. Open these files in another
  player instead.
- **The image download is smaller.** It carried a first initramfs that a
  later step replaced (about 234 MB), and ngit's archive (14 MB). Neither
  was in the ISO. ngit is still installed.
- **`git clone htree://` works.** Every image has `htree` and
  `git-remote-htree` 0.5.2, beside `ngit` and `git-remote-nostr`. Doctor
  checks them.
- **PackageKit and localsearch are gone from both desktops.** PackageKit
  can't install packages on a read-only `/usr`. If a printer needs an
  extra driver package, add it to your declaration. Nothing started
  localsearch, a file indexer. `upower` stays.
- **There's a new default wallpaper**, a mountain lake in green and gold.
  On niri, the desktop's colors follow the wallpaper by default, so they
  change too. If you chose your own wallpaper, it stays the same.

### Fixed

- **People can now change their own password with `passwd`.** It
  refused every new password with "error loading dictionary", because
  the image didn't include the word list it checks passwords against
  (`cracklib-dicts`). It's now included. This didn't affect root or
  signing in.
- **Admin prompts are ready for systemd 263.** That version can stop them
  from using the list of wrong passwords, and then even the right
  password fails. They can now write to that list.
- **`kuma upgrade` keeps your whole setup when you build your own
  system (#142).** It left out settings that had not changed since your
  last build and were not in the release. Packages, the account file
  and the firmware list were lost this way. It now compares your
  `kuma.toml` with the release's, adds everything that differs, and
  takes out what only the release has. It no longer rebuilds everything
  on top of the release, which could put older scripts back. If it
  cannot upgrade safely, it stops and says what to do. If an earlier
  upgrade left something out, this one puts it back.
- **Extra accounts can be named `sync` or `keys`.** Since 44.13.0, those
  names, and ones such as `keys-alex`, could crash a build.
- **Default apps are ones you have.** On niri, Zen and Celluloid were
  set as default apps even when your `kuma.toml` left them out. Now a
  Flatpak app is only a default if you list it, after a build or an
  upgrade. Doctor also accepts another installed app you chose, so
  choosing one ends its warning. Live media sets its own browser as the
  default, and Celluloid, which it does not have, no longer is.
- **An update now creates the folders its new packages keep in `/var`**,
  including packages you add. Only a new install used to get them.
  Permissions you have changed stay as they are.
- **`kuma build`, `kuma update` and the Update button work on an
  installed niri machine.** From 44.6.0 to 45.8.0 they stopped at
  "staging kuma-files.desktop: it is not beside the running kuma". The
  file was in `/usr/share`, where kuma didn't look. `kuma upgrade` was
  not affected, so use it to get this fix.
- **`kuma-nostr import` can read an exported key.** It never passed the
  passphrase to the bunker, so importing an `ncryptsec` always failed,
  in the desktop's signer too. Files made by `kuma-nostr export` are
  fine and can be imported now. `kuma-nostr import < FILE` asks for the
  passphrase.
- **kuma no longer removes your own Tailscale mappings.** Since 44.12.0,
  a machine that enabled `tailscaled.service` but not `nostr.serve` ran
  `tailscale serve off` at every boot. That removed everything served on
  port 443, though 44.12.0's notes said mappings at other paths were
  safe. Now only the one kuma makes is removed: `/` on port 443, to its
  relay. Mappings that were removed have to be added again.
- **The bunker no longer stays locked after a fingerprint sign-in.** A
  fingerprint can't open the login keyring, which holds the key. If you
  have set up a key, you are now asked for your password once each time
  you sign in. The bunker unlocks when the keyring opens, even if you
  canceled and another app opens it later. If you lock the bunker, or
  it locks for inactivity, opening the keyring does not unlock it.
- **A typed password no longer waits for the fingerprint reader on
  niri's login screen.** With authselect's `with-fingerprint` on, the
  reader went first, and the login screen gave up before it sent your
  password. Now a password is checked at once. To use a saved
  fingerprint, leave the password empty, press Enter and touch the
  reader. This works with `with-fingerprint` on or off. Wrong passwords
  count toward the 50 that lock an account, and failed touches don't.
  An account without a password can't sign in there. Automatic sign-in
  still works.
- **A saved fingerprint can unlock the screen on niri.** It only worked
  with `with-fingerprint` on, and kumaOS ships with it off. Failed
  touches there don't count toward locking your account.
- **Doctor warns when a computer has lost the limit on wrong
  passwords.** Sign-in settings changed on a computer stay through
  updates, so it can miss the limit. Doctor doesn't change them.
- **The bunker has enough memory to open its vault.** Its limit is now
  512M. At 256M it could be killed, or swap while it held the key.
- **A pairing list the bunker can't read is kept.** It used to be
  replaced, which lost every pairing and revocation. Until it can be
  read, no app is paired and none can be. `kuma-nostr status` and doctor
  say so.
- **Relay connections are steadier.** A message is sent once when the
  socket is full, a flooding relay can't hold up answers, and a relay
  that never connects keeps its longer retry delay. The bundled relay
  no longer misses events as a client subscribes, and drops clients
  that have gone.
- **Flatpak and Homebrew's daily syncs count their skips separately**,
  so one can't hold the other back on a metered connection. A forced
  sync that fails is retried. A machine that stays metered syncs about
  every four days. Doctor also sees daily syncs and their failures.

## v45.8.0 (2026-11-24)

The quiet one: a ride, a lock fix, and the check that tells the build
machine when a release moved past it.

- **kumaUI rides to v0.11.0.** The pin moves `329ac01c` (v0.10.1) to
  `7088b9dc`, and all five siblings stage beside the running kuma at
  the new stamp — the image build's identity gate verifies the ride
  before it ships, as always.
- **The nightly's audit red clears (#130).** `url` 2.5.8 → 2.5.9
  (RUSTSEC-2026-0592, a stack overflow in `Url::origin()` on nested
  `blob:` URLs); the advisory's fix line took the lock, and the
  battery's audit lap reads green again.
- **Doctor grades the release a local machine shadows.** A machine
  whose origin is a local build never carries the release's digest —
  by construction — so nothing digest-shaped could tell it that a
  newer release shipped; `kuma upgrade --check` said so honestly and
  stopped there. Doctor now asks the registry the same bounded,
  metadata-only question once per run and grades the version: a newer
  release than the machine runs is a warning with the come-home
  command attached (`kuma upgrade --yes`), the lock's release record
  matching the tag reads "came home", a local build ahead of the tag
  is a dev machine between bumps and reads ok, and could-not-ask
  grades nothing. The check exists because the come-home ritual does:
  after a release promotes, the machine that authored it upgrades
  onto the published bytes, and something on the machine has to say
  when that is due.

## v45.7.3 (2026-11-22)

The failed-road batch (#123): the next mid-release failure recovers in
one step instead of improvising a road, plus the stability findings the
journal survey turned up.

- **The publish road names its own prerequisite (#118).** A
  re-dispatched publish.yml fails loudly when no ci run for that head
  produced a `kuma-siblings` artifact — but the loud failure did not
  say why, and the why is a trap: the artifact is heavy-tier and
  per-sha, so a fast-tier main push builds none and a re-dispatch
  without a heavy run for that head is a second failure by
  construction. The error now says so, with the dispatch command in
  it.
- **The install lap's ceiling kills by name (#119).** The 45.7.0 road
  lost an install lap at 90m16s to the runner's ceiling, reported as
  cancelled — indistinguishable from an operator's action, and the
  summary said nothing. The ceiling rises to 150 (the lap's green runs
  answer in 42m), and a cancelled-only marker step names the kill as
  the ceiling: re-run once before diagnosing the work.
- **The keyring unit holds the watch (#124).** `--start --foreground`
  makes the unit's process a client whenever a daemon already exists —
  and a client that exits 0 when its daemon dies. Twice on real
  hardware the losing boots showed the unit `Result=success` inside
  the crash second: `Restart=on-failure` never fired, and the bus name
  sat unowned and unactivatable for the session. The ExecStart shell
  now adopts and then holds while `org.freedesktop.secrets` answers a
  `Peer.Ping`, exiting one when it stops — the failure `Restart=` was
  always waiting for, whose restart puts a locked name-holder on the
  bus instead of a void. The unlock dies with the daemon either way;
  the diagnosis does not have to. (ADR 0001 records the whole
  architecture, the #190 mechanism, and the failure taxonomy.)
- **Doctor surfaces the dead-override class (#125).** The 203/EXEC
  session-killer — a user unit or drop-in whose ExecStart names a
  binary that is gone — is now a one-command doctor warning with its
  cure attached, instead of five journal restarts and a start-limit
  hit at the next boot.
- **The dev lease reads where it lives (#122).** The lanes that retire
  a lapsed dev install run under sudo, read root's HOME, found no
  receipt, and answered "nothing to do" forever — the user's lease
  outlived its own binaries into the next boot's overrides. The lease
  is read from the invoking user's home through the same passwd road
  the sync fix (#120) uses, and retired into the home that lease
  names; under sudo with no invoking-user lease there is no second
  guess.
- **fprintd-pam rides the image.** Every sudo and every lock-screen
  PAM conversation logged `unable to dlopen pam_fprintd.so` — Fedora's
  vendor PAM stacks call the module un-prefixed, a missing module is
  not skipped, and bootc images prune the package. The module is a
  subpackage (the same split gnome-keyring makes): the first candidate
  shipped the `fprintd` daemon alone and the noise survived its own
  fix, caught on the real machine before the tag. Both ship now —
  `fprintd-pam` satisfies the reference, the daemon arms fingerprint
  unlock on machines whose readers have drivers — the Fedora default
  posture either way.

## v45.7.2 (2026-11-21)

- **The keyring adopt's race is guarded at the connection, not the
  clock.** The bunker's startup OpenSession can arrive before
  gnome-keyring's daemon has created the caller's record — keyed on the
  caller's unique bus name, built from an idle callback — and the 51.x
  assertion cascade on exactly that ask (`get_pkcs11_session: assertion
  'client' failed`, then `plain_negotiate` building a GVariant from
  NULL) aborts the daemon, taking the PAM unlock it holds down with it:
  name unowned, unactivatable, bunker locked for the session (upstream
  #190). The first 45.7.2 candidate guarded this with a settle of the
  daemon's age — and the proof boots refuted it: the same +4s ask won
  one boot and lost the next, because the race is microseconds on the
  ask's own connection, not seconds on the daemon. The guard now lives
  where the race lives: `secrets::connect` gives the daemon's event loop
  a 300ms beat before the first ask goes out on the new connection —
  the idle callback that creates the caller record runs orders of
  magnitude inside it, and a beat per connection is inaudible for vault
  operations that are rare by design. The keyring unit's
  `ExecStartPost` stays: it holds until `org.freedesktop.secrets` is
  owned and answers a `Peer.Ping` (bus glue, not the secret module), so
  the bunker's `After=` is a readiness barrier instead of an ordering
  behind a corpse, and a name that never answers fails the unit into
  `Restart=`.
- **The store probe runs podman, not a program named `image`.** The
  delta lane's store-probe argv dropped the `podman` prefix, so the
  spawn failed with ENOENT on `image` and the error read `failed to run
  image` — the probe's own `format!("failed to run {}", args[0])` with
  `args[0] == "image"` naming the victim. The first 45.7.1 tag road died
  in this lane; the fix is `podman_argv` made pure, with a test.
- **The kumaui five ride v0.10.1** (shell and greeter 0.10.1; files,
  term and monitor ride their own version ladders at the same commit):
  the titlebar glyph set is the platform's (#160), and the
  percent-decode's bytes core (#159).

## v45.7.1 (2026-11-21)

- **A compose on a stale base refuses instead of shipping.** The
  `(Pin::Follow, Some(_), true)` arm — the composed base's tag present
  in storage but matching no digest the lock produced — used to note
  "building from what's there" and proceed. On this machine's
  45.7.1 road that composed the release on a month-old F44-era base:
  the boot came up on kernel `7.2.11-200.fc44`, the baked kumaui
  binaries needed a newer glibc than the base carried, and the
  greeter died at its first line (`GLIBC_2.44 not found`) with every
  gate green — the smoke lap had verified a different store's compose
  (#121). A recompose this code makes updates the lock itself, so a
  mismatching tag can only be something the lock does not speak for;
  the build now names `kuma update` and stops.

- **The user-store/root-store sync keys off what the build produced.**
  `kuma switch` syncs the built image into root's podman storage
  before staging, but its "local" read ran podman as the current user
  — under sudo, root, so the comparison was root's store against
  itself, the sync never ran, and bootc staged root's stale copy
  while the answer was "no changes" (#120). The lock now records the
  image ID every build produces (full, delta, and update lanes), and
  the sync moves THAT image: when root's storage already holds it the
  sync leaves without pretending to run; when it doesn't, the save
  side reads the store that holds the build (the invoking user's,
  under sudo); and after any sync root's store is read back, refusing
  to stage unless it holds the recorded build.

- **The keyring regression 45.7.0 shipped is fixed: the adopt half is
  back.** The dbus-activation cut (#116) removed niri's only road to
  adopt PAM's half-started keyring daemon — gnome-keyring's autostart
  entry is `OnlyShowIn=GNOME;Unity;MATE` and its exec conditions skip
  on every boot, so PAM's unlocked `--daemonize --login` daemon owned
  no bus name forever and the bunker met a nameless Secret Service
  ("cannot open a Secret Service session"). The image now ships
  `kuma-keyring.service`: `gnome-keyring-daemon --start --foreground
  --components=secrets`, wanted by `graphical-session.target` (not
  any login-wide trigger — an ssh login must not squat the bus name
  with a locked daemon), enabled by the user preset at bake time and
  masked on live media. The bunker unit gains `After=`, so the asks
  go out only after adoption has had its chance. The whole chain is
  boot-tested now: the smoke's boot lap proves the unit stays off an
  ssh login, is enabled for the account, and that the PAM unlock
  survives the adopt — the collection reads unlocked on the bus and
  the bunker answers its startup asks with no Secret Service failure.

## v45.7.0 (2026-11-21)

- **The keyring cannot lose the race it kept losing.** A 45.6.0 boot
  (2026-11-20) produced a locked session keyring behind a locked
  bunker: the greeter's PAM unlocked the keyring at login, a
  dbus-activated instance claimed `org.freedesktop.secrets` in the
  same second, PAM's unlocked daemon died on GLib assertion failures,
  and the locked replacement held the bus name for the session
  (#116). The image now removes the dbus activation file
  (`org.freedesktop.secrets.service`) so PAM's spawn is the only
  creator the Secret Service has — a client that asks while no daemon
  owns the name fails fast, and the bunker daemon's startup retries
  already answer that window — instead of arming a locked competitor
  no password can reach. `kuma-nostr unlock` still cannot open a
  locked keyring (it reads through it), so the failure now has three
  honest roads instead of one silent one: the daemon's status
  document carries a `keyring_locked` fact (asked only for a locked
  gate, so the poll cadence pays nothing while things work), the
  doctor's bunker-locked advice branches on it instead of claiming
  the keyring is open, the doctor's locked-collection error names the
  bootstrap road, and `docs/nostr.md` documents the two-step unlock a
  password-holding human runs.

- **The dev ritual stopped teaching the road that shadows the CLI.**
  `cargo install --path .` deposits copies in `~/.cargo/bin` that PATH
  resolves ahead of both the image's binary and the receipted staging
  area — a 45.5.0 copy impersonated the CLI across the whole 45.6.0
  upgrade while the image's binary was correct the entire time (#117).
  AGENTS.md's dev loop now names `kuma dev install` as the only
  staging road and the cargo-bin deposit as the one artifact no
  receipt or gate can see; the doctor's `cargo bin` check was already
  patrolling for it.

- **kumaUI v0.10.0 rides.** The kuma-shell action's pin moves to the
  v0.10.0 commit, and this image's staging gate verifies the five
  siblings against it.

## v45.6.0 (2026-11-21)

- **The daemon wakes on demand, not on the second.** The nostr layer's
  roads ran a 1 Hz spin — one wake per second per connection, forever,
  to keep writes flowing on nonblocking sockets. Every road now polls
  (2) on its socket and a wakeup pipe: the relay enqueue and the
  bunker's broadcast ring the pipe and the frame leaves the same
  instant, the ping deadline is the poll budget, and writes pace
  against their own ten-second allowance instead of trusting socket
  timeouts the old shape had to keep resetting. Relay connections poll
  with no timeout at all — their queue and the kick bound them — so a
  silent peer costs a parked thread and zero wakeups. Signing no
  longer waits for the next tick, and an idle machine's daemon stopped
  ticking. One stall the redesign could have shipped with is already
  fixed by its own tests: tungstenite holds complete frames it pulled
  off the wire in an internal buffer the raw fd cannot report, so a
  poll-the-fd-then-read-one-message loop parked with answers in hand;
  the loop reads first now and parks only on WouldBlock. This is the
  release's riskiest change — the wake profile and a signing round
  trip get a post-upgrade check on hardware.

- **The relay's memory is priced in bytes.** The local relay's store
  grew its four hardening pieces from the audit's four lenses at once:
  a seen-set so a replayed event id is answered, not re-held; a byte
  accounting so the store's 64 MiB ceiling measures what the process
  actually holds, not how many entries it keeps; filters that match
  with the p-tag keys precomputed once instead of per subscription
  walk; and a query that borrows rather than clones the store. The
  broadcast serializes an event once per fan-out, not once per
  subscriber, a hostile `sub_id` (injected quotes, absurd lengths)
  frames safely, and the bunker's socket only starts its beat after
  the handshake completes.

- **A stale approval cannot outlive the lock it was read under.** The
  revoke race the audit's two lenses both saw: a decision read before
  the app's tombstone landed was honored after it, because the bunker
  re-checked revocation outside the daemon lock. The re-check now
  happens under it, and a remembered grant is only minted when the
  app actually received the answer — an approval nobody delivered
  signs nothing. `remember_key` folds the crypto method into the
  peer key (`Nip04` and `Nip44` asks no longer share a grant), and a
  pairing whose URI teaches it a name, image, perms, or url keeps the
  lesson across a restart instead of dropping it on the floor.

- **Receipts answer for the package they name.** `kuma dev`'s receipt
  pinned its version to whichever kuma checkout sorted last — a
  `45.9.0` checkout outranked a `45.10.0` one — and the lease's
  retirement advice could outlive the binary it named. The version is
  now the anchored checkout's own, per package, with the mixed-receipt
  and kumaui-only cases pinned.

- **The uri readers agree, and the parsers refuse the same lies.** The
  config's relay validation and the nostrconnect parser held two
  opinions about the same URIs; a cross-check test drives both with
  the same table. The parser caps relays at eight with duplicates
  folded, refuses `%+4` as the hex escape it is not, and keeps a
  relay path's `+` as a plus — only the display fields decode the
  query-string space, which is what the spec's own `name=My+Client`
  example sends. The pairing handshake rolls its session back when
  the signing fails, so a half-pairing cannot stand for a pairing
  that never answered.

- **The bunker's socket answers fewer hands.** The bind unlinks
  unconditionally (a check-then-remove race was a planted path's
  blind spot), connections cap at 64 — every accept was a thread and
  a runtime, and the socket's clients are this user's own handful —
  and the handshake's entropy failure is an error, not eight zero
  bytes wearing an id.

- **Backup and restore refuse what they cannot vouch for.** A restic
  `--include` pattern carrying a glob metacharacter is refused rather
  than silently widened; the dangerous env keys live in one table the
  root loop's pattern, the verb's scan, and the test all read; and
  the compose path restores the AppArmor userns knob it relaxed, even
  when the compose died on its way there.

- **The policy flusher waits on a condvar.** The periodic flush ticked
  whether anything was dirty or not; the engine now notifies the
  flusher from the record and decide paths, and the flusher sleeps
  through clean cycles. The prompts' flood test waits on the sheds —
  the queue's length can sit at the cap while later asks are still
  registering — and the hardening stanzas are asserted as full line
  sets per unit class, so a template reflow that drops a sandbox line
  fails the suite instead of the machine.

- **Small blunt fixes.** The sandbox masks `/run/dbus` beside
  `/run/user` (the system bus was still dialable) and its comments
  say so; the socket protocol's bind no longer races its own unlink;
  the heal's account file rides the shared private write instead of a
  hand-rolled tmp a symlink could race; the flatpak converger uninstalls
  the declaration's drops in one invocation instead of one vendor round
  trip per app; the ISO build's staging tree cleans up on failure via
  trap; the relay unit's `MemoryMax` note names the queue caps it
  reconciles with; the nostr-cli's log truncation takes chars and
  only adds the ellipsis when something was cut; and the greeter
  check's test asserts its speed-up actually rewrote the script.

- **The published road's fixture derivation is one action.** The
  previous-release derivation two published laps carried as
  byte-copied run blocks — and which had already drifted once — lives
  in `/.github/actions/previous-release`, read by both.

- **CI counts what runs.** The ledger's needs include the heavy laps,
  a skipped lap is a red one, and nextest is pinned by SHA rather
  than by tag; the scope check fails a PR that declares several
  disjoint scopes and annotates instead of whispering.

- **The relay's doors are scoped, ordered, and bounded.** The scoping
  door accepted `authors`/`ids` as sufficient scoping and the match
  enforced neither — a subscription naming one dead id or one
  unrelated author passed the door and matched every held event, in
  replay and live broadcast. `matches` now enforces every field the
  door accepts, the kind parse uses `try_from` (an `as u16` aliased
  `65536 + 24133` onto the bunker's own lane), and a present-but-empty
  filter array is unsatisfiable rather than a wildcard. The walk and
  the kick took the relay's two map locks in opposite orders — a
  deadlock two concurrent broadcasts could reach; the rank now lives
  in one helper a stress test hangs without. Connections cap at 512,
  frames at 1 MiB, subscriptions at 32 per connection, and the
  handshake gets ten seconds. (#109)

- **Remember grants are scoped to what was shown.** `--remember` on a
  `SignEvent` approval keyed standing grants without the event kind:
  approving a harmless note with remember silently auto-approved
  profile writes, deletes, relay lists, and Blossom `delete` for the
  full remember window. Grants now remember the exact kind — and for
  Blossom auth, the exact verb — and out-of-range kinds (an `as u16`
  truncation) alias nothing. Remembered grants are in-memory only, so
  a daemon restart clears them all; the upgrade re-asks anything
  remembered before it. (#114)

- **A revoked app cannot re-pair after a restart.** The re-arm walk
  seeded revocation tombstones through a handle that was already
  `None`, so every tombstone died at the restart it was set to
  survive and a revoked app could pair again with a live secret.
  `mark_revoked` runs on the local handle, and the restart test holds
  `Connect` with the vault's own secret — the verb the engine's
  record never sees, which is how the bug survived its own test. (#95)

- **A failed publish rolls the half-pairing back.** Connect's
  subscribe-pair-publish is not atomic, and a publish failure left
  the pairing persisted, the app's roads threaded, and the bunker's
  session live — a request over a declared relay then routed to Ask
  and re-paired the app. The failure arm now rolls back all three
  books, unless the app was already paired before the attempt. (#95)

- **The sandbox closes the session socket door.** `connect(2)` on a
  Unix socket succeeds through a read-only bind mount, so the
  `--ro-bind / /` sandbox never kept a hostile postinstall from
  dialing the session bus or the nostr signer from `getuid()` alone.
  `/run/user` is masked with its own tmpfs — not `/run` wholesale,
  which would strand Fedora's resolv.conf symlink — and the process
  namespace is unshared, so `/proc` shows the sandbox's own. (#106)

- **The credential file's key gate holds the whole line.** A line
  without an `=`, an empty key, a digit-led key, and lowercase (a
  UTF-8 collation widens `[A-Z]`) all refused nowhere before meaning
  something; `BASH_ENV` and `ENV` join the refused names on both
  readers. The unprivileged verb's read error on a correctly-0600
  credential now says run `sudo kuma backup` instead of fix a mode
  that is already right. (#105)

- **The heal's tighten propagates.** A directory the root heal failed
  to tighten defeated the 0600 file the write exists for, quietly —
  failures are real ones now, named. The injection canary in its test
  lives in the test's own tempdir. (#104)

- **The state dir is born 0700.** The nostr unit's `mkdir -p` created
  the state dir at umask width and held it world-traversable until
  the daemon's first write tightened it; the creation is the tighten
  now, idempotent for machines whose dir already exists. (#102)

- **An unclosed IPv6 opener is not a loopback spelling.**
  `ws://[::1` passed the loopback check because `split(']')` on a
  missing closer hands back the whole tail — a typo'd URI accepted as
  trusted on the strength of its own broken shape. Both validators
  demand the bracket pair, in unison. (#92)

- **The local declaration is judged on the handle it is read from.**
  The governing read vetted one path and consumed another — a rename
  in between drove a root converger through the gap. One open, fstat
  of the same fd, then the read. (#98)

- **The apparmor userns knob is read from the path that exists.** The
  dotted sysctl spelling under `/proc/sys` names a file that does not
  exist, so the relax-or-report block never ran on any machine; the
  knob translates to its slashed spelling first. (#107)

- **The sudo note fires for the shape it named.** An inverted
  explicit-flag made the warning silent for implicit resolution onto
  the invoking user's `./kuma.toml` under root and loud for an
  explicit `--config` — backwards; the truth table is a test that
  stages no sudo session, and `--help` states the home-first order. (#103)

- **The sync's tag arrives in the shell string quoted.**
  `sync_image_to_root` interpolated the CLI tag raw into a `bash -c`
  whose second half runs under sudo — the same courtesy `vm_apply`
  already extends over ssh. (#97)

- **The bunker uri's secret opens the query.** A pairing with no
  relays minted `bunker://<pk>&secret=…` — no `?`, a garbage pubkey,
  a URI every client refuses, for a secret already minted. (#96)

- **A short or missing pubkey renders, it does not panic.** The apps
  view sliced `[..16]` off a fallback one byte long; `.get(..16)`
  renders the whole short value. (#108)

- **Three inspect nits.** The mimeapps fallback spelled `~` inside
  single quotes, where it does not expand; the sigstore coverage
  heuristic read a scope's key and ignored an explicit `false`; the
  redaction backstop knew `"` keys but not `'` ones. (#110)

- **Two review nits.** The dev receipt picked the "newest" checkout
  by string max — `"45.10.0"` sorts below `"45.9.0"`; the snapshot
  restore suggestion quotes the path it hands a shell. (#111)

- **The fstab sync's temp file goes home.** `kuma-fstab-sync` ran
  under `set -e` with no trap: a mid-flight failure leaked a temp
  file beside fstab, one per failed boot, forever. The brew tarball's
  floating HEAD is written down as an accepted trade, with the escape
  hatch named. (#94)

- **The refusal messages say what they mean.** Six `bail!` strings
  ended in a doubled backslash — an escaped backslash, then a real
  newline — and carried the next line's indentation into every
  refusal a person reads. (#93)

- **CI runs nextest, and a flaky pass is a fail.** The unit battery
  runs under a `ci` profile with two retries; a test that passes only
  on retry fails the run and is named FLAKY in the summary.
  Doc-tests are their own required check. (#112)

- **The nightly ledger counts every lap.** The `iso` lap and the new
  `doc-tests` lap join the ledger's needs — a summary that omits an
  input can close a red night as green. (#99, #113 follow-through)

- **The scope check.** A PR declares its area with a `Scope:` line
  and the check fails on any changed file outside it; no Scope line
  is a notice, not a gate, until the convention settles. (#113)

- **The idempotence guard installs skopeo before relying on it.**
  `publish-tag`'s guard read skopeo's absence the same as an
  unpublished image — every re-run dispatched with nothing red to say
  why. Same floor as the sibling workflows. (#101)

## v45.5.0 (2026-11-18)

- **Doctor can answer "did my base move since I installed."** The
  44.2.0 scope cut closes: every image now stamps the base it was
  built FROM beside the `FROM` itself (`/usr/lib/kuma/base-from`), the
  install record carries the same identity from install day
  (`base_ref` beside the digest it already named), and the provenance
  check compares the two — naming the move when the machine has
  crossed a base flip since it was installed, and comparing nothing
  where either fact predates the stamp. The stamp is the resolved
  `FROM` reference rather than a manifest digest because the digest
  is only knowable after podman resolves it, while the reference is a
  pure function of the declaration — and the reference is the
  identity a base flip changes either way.

- **The VT escape hatch works again.** Ctrl+Alt+F2 on an F45 image
  landed on a blinking cursor: systemd 262 stopped shipping the
  `autovt@.service` alias logind's on-demand VT console resolves
  through (it became an `Alias=` in `getty@.service`'s `[Install]`,
  materialized only when something enables the unit, and nothing on
  the image does — Fedora's own preset disables getty, and F45's
  default road, kmscon, is deliberately not this image's since it
  wants DRM master beside the greeter). Every desktop image now bakes
  the ≤261 alias beside its target, so a broken greeter is no longer
  one VT switch away from a machine nobody can type at. Found by the
  VT-switch check on real hardware — the keypress the #43 verification
  list asked for, catching a regression no journal line had announced
  loudly. (systemd closed the same report not-our-bug: #41602.)

- **The battery-watch proof landed on hardware.** The udev
  `power_supply` redesign 45.4.0 shipped carried its proof debt in the
  open — nothing in a VM ever discharges — and a real machine has now
  retired it: discharge past the 15% low and 5% critical bands
  announced through the shell's notification road, the event watch
  firing on real supply events rather than the smoke's synthetic
  UEVENT. Record-only; no code change rides it. (#80)

- **The home declaration outranks the working directory.** The audit's
  P1 closes: `resolve_config` preferred `./kuma.toml` over
  `~/.config/kuma/kuma.toml`, which made the current directory the one
  place a checkout kuma was pointed at could volunteer a declaration —
  and every field a declaration carries ends up running as root in the
  image build, from `packages.rpm` down to the shell fragments the
  converger sources. The precedence is the reverse now: `--config`,
  then the XDG declaration, then `./kuma.toml`. Project checkouts keep
  working — the CWD fallback only ever mattered when the home had no
  declaration — and when both files exist the resolver says so on
  stderr, naming both and pointing `--config` at the loser, so "I
  edited kuma.toml and nothing changed" has a message instead of two
  silent files. An unreadable declaration is an authority error now,
  not an absence the resolver walks past; and a root run under sudo in
  a project checkout says out loud that the invoking user's working
  directory is being honored by a root process. (#86)

- **The accounts heal's file is created 0600 in one call, and its ssh
  keys cannot speak.** Two findings from the adversarial round, in the
  path that writes the machine-state account file the root converger
  sources every boot. The quote: `ssh_keys` passed a shape check but no
  alphabet, and the heal embedded them into `KUMA_SSH_KEY='…'`
  unescaped — a key whose *comment* closed the single quote ran a
  command when the file was sourced as root. The alphabet now refuses
  quotes, `$` and backslashes (base64's `=` padding rides — a padded
  RSA key is the ordinary case, a test comment the audit gate first
  caught carrying the builder's own identity now reads `user@host`),
  the write site escapes with the installer's own shape, and neither
  layer is trusted alone; the sourcing PoC is the regression test. The
  mode: the heal's tmp was written at umask width and chmodded after —
  the same openable window the bunker's state files closed — so the
  file now opens 0600 in the one `create_new` call, synced before the
  rename, and `/var/lib/kuma/users.d` tightens to 0700: 0600 files in
  a 0755 directory are enumerable, and the names alone are the account
  list. (#89)

- **Relay urls are held to the alphabet the unit line can carry.** Relay
  strings were the one declaration value that reached generated content
  without an allowlist, and they ride the daemon's argv inside a
  systemd `ExecStart=`: a space is an argument kuma-nostrd never asked
  for, a quote re-splits the line, `%` is systemd's own specifier
  escape, `$` expands from the unit's environment, and `@` in a relay
  is authority confusion — the human reads trusted.example while the
  daemon connects to evil.example. Both validators now hold relays to
  the characters an ordinary `wss://host:port/path?query` spells with —
  the declaration's, and the nostrconnect URI's twin, which validates
  after its percent-decoding, the road a `%20` smuggles a space
  through, and whose bracketed-IPv6 loopback check no longer misreads
  `[` as the host. No privilege boundary anyone can cross this release;
  the hole closes before declarations start arriving from elsewhere.
  (#88)

- **The bunker's state files are private, and stay that way across
  restarts.** `apps.json` and `log.json` under `~/.local/state/` are
  one account's record — paired app pubkeys, the names and client URLs
  those apps claimed, every ask with its verdict — and they landed at
  umask width, 0644 on the ordinary machine, readable by every other
  account, while the daemon's unix socket beside them was 0600 with a
  peer-uid check. Writes go through the accounts heal's shape now:
  created 0600 in the one call (`O_NOFOLLOW` against a planted link),
  synced before the rename, so a crash leaves no half file and a
  concurrent reader never sees one; the state dir tightens to 0700 —
  0600 files in a 0755 directory are enumerated, and the names alone
  are the history — and startup tightens what an older daemon left at
  0644, because a machine whose pairing never changes would otherwise
  keep its world-readable files forever. (#87)

- **The backup credential file's keys are vetted where its values
  already were.** `ambiguous_values` refused any value carrying a
  quote, backslash, `$` or backtick, but the *key* rode
  `export "$line"` inside a root shell unexamined: `PATH=`,
  `LD_PRELOAD=` or `RESTIC_PASSWORD_COMMAND=` in the credential file
  rewrites the environment the backup executes under — a different
  attack than a wrong password. The key is now held to the uppercase
  alphabet every backend's variables already spell, with the
  environment-rewriting names refused, in two authorities
  independently: the verb's Rust-side check (which can be locked out
  of a 0600 root file — a lockout that is now an authority error, not
  a silent skip), and the root-side shell loop, which refuses by name
  in the shell where the export would happen. (#91)

- **Release verification pins the cosign identity to release.yml,
  spelled the way GitHub issues it.** The regexp on SECURITY.md spelled
  the repository lowercase — `kumaos` — and cosign regexps are
  case-sensitive, so the documented verify command matched no signature
  at all: it looked like a verification and verified nothing. The
  regexp now spells the repository as the identity reads and names the
  workflow file, so a signature from any other workflow in this
  repository at any ref fails the check the way a main-branch
  signature does; each release's notes quote the exact identity —
  workflow file and full tag ref — which is the strictest form. (#85)

- **build.rs's `include_bytes!` literal is debug-escaped, not
  displayed.** The plymouth theme table was generated Rust source with
  two `Display` interpolations — the manifest path and the asset
  filename. The assert above bans quotes and backslashes from the
  filenames, so the honest case was safe; the `{:?}` makes the
  defensive case loud too: a name that slipped past the assert becomes
  a compile error about a missing file instead of injected source.
  Byte-identical output for the committed spinner frames. (#90)

## v45.4.0 (2026-11-13)

- **The shell rides with its battery notifier.** The kumaui pin moves
  to v0.9.0, the release that grows threshold battery notifications
  into kuma-shell itself: low at 15%, critical at 5%, warned once per
  band through the shell's own notification road, re-armed by any
  non-Discharging status.

- **The image's battery-watch script retires.** The shell's notifier
  is the superset of what `/usr/libexec/kuma-battery-watch` did, so
  the script, its niri spawn line, and its 300-second monitor leave
  the image: one battery state announced by two programs in two
  styles was the shape the blueman retirement exists to undo. Every
  login stops respawning a second watcher that says what the shell
  already says. (#80)

- **The image's git speaks `nostr://`.** The nostr git transport rides
  in every image now: ngit and its `git-remote-nostr` launcher, baked
  from the pinned upstream release (v3.0.5, verbatim musl archive —
  the emoji-font precedent), verified by hash at build and gated on
  their own `--version` before the layer can claim it shipped.
  `git clone nostr://…` works on a fresh machine. The doctor reads the
  pair's versions back rather than trusting the layer's presence: an
  image that predates the transport grades a warn whose fix is
  `kuma update`, instead of git dying later in its own bare transport
  error. (#79)

- **Doctor grades the wire under the signer.** The 45.2.1 lesson's
  read side, closed: the vault line now grades the conjunction — an
  open vault answering over no connected relay is a warn that names
  the dead wire, not an Ok that vouches for it; the local relay's
  unit gets a liveness check when the declaration arms it (a relay
  that cannot stay up was silent while every other grade read green);
  and a unit stuck `activating` is called a crash loop, with the
  journal as the fix, instead of being told to `start`. The dev road
  stopped swallowing its own failures in the same breath: a bounce
  that fails is noted loudly at both call sites (the install print
  says the daemon is *pointed at* the staged binary — what a
  swallowed restart actually achieved), an adopt that finds a session
  bus missing bails instead of staging silently, and the dev override
  is audited — its ExecStart arguments drift when the image's unit
  moves, and the audit's fix is re-running `kuma dev install`. (#77)

- **The fallback lap's ceiling fits its work.** The upgrade-fallback
  job's in-guest fallback compile measured 117–120 minutes against a
  150-minute job ceiling that one runner shutdown and one unfinished
  lap proved was runner-weather roulette: the ceiling is 180 now. (#81)

- **Battery-watch stopped polling.** The low/critical notifier woke the
  machine every 60 seconds — 1,440 wakeups a day on every machine,
  battery or none — to read two sysfs files. It now watches udev's
  `power_supply` events, with a five-minute safety read behind them:
  the first real battery announced the plug and stayed silent through
  a whole band of draining, so the monitor's own five-minute lifespan
  is the floor the threshold can never slip past. A desktop's watch
  now costs ~288 cheap reads a day instead of 1,440 timer wakeups; a
  laptop's notice is never more than one cadence behind. The first
  read on start means a boot at 12% on battery warns immediately.
  The old poll survives as the fallback for a machine without
  udevadm. The real-battery proof (discharge past both thresholds,
  replug, re-warn) is #80's remaining half — nothing in a VM ever
  discharges.

## v45.3.0 (2026-11-12)

- **The CI's apt routes around the azure mirror.** Canonical's 2026-11-11
  archive incident killed four CI rolls in ninety minutes — all
  "Temporary failure resolving 'azure.archive.ubuntu.com'", the
  traffic-manager CNAME chain GitHub's runner image points every apt
  source at, dead on the runners while the same name answered from
  off-Azure and the runners' other fetches (rustup, crates) sailed
  through. The new `apt-route` action rewrites the mirror file to
  full `http://` URLs on `archive.ubuntu.com` / `security.ubuntu.com` —
  different domains, different DNS; the first draft's bare-host lines
  made apt parse the host as the method driver, its own one-roll
  lesson — and the action rides before every apt-get the workflows
  run.
  The same class of fix the smoke already applies to Fedora's flapping
  mirrors: the road bends around upstream weather instead of waiting
  in it.

- **The heavy jobs carry their measured ceilings.** The 45.2 audit gave
  the session daemons `MemoryMax=256M` and deliberately left the two
  heavy jobs uncapped until sized — now measured on a real machine
  (101G, 1.8M files, restic 0.19.1): a cold full backup peaks at 7.75G,
  the nightly incremental at 853M, a repo prune at 284M, the flatpak
  daily's appstream re-pull at 76M. `kuma-backup` gets the soft
  `MemoryHigh=8G` just over its one heavy day and a `MemoryMax=12G`
  leak line; the flatpak daily gets `MemoryHigh=512M` / `MemoryMax=1G`.
  A cap below the cold peak would have broken the legitimate backup
  outright — the sizing is the point.

- **Doctor's mime check attributes and prunes.** A dead mime default
  used to report as `mime → handler` with no source: the two files it
  reads have different owners (the image bakes /etc's pin, the user
  wrote ~/.config's), and the reader could not tell whose fix it was.
  Each entry now names its file, and when every dead default is the
  user's own single-handler line, the warning carries a prune Action —
  a sed that deletes exactly those lines, its pattern escaped for the
  BRE's any-char dots and bare `+`/`?` (the quantifiers are the ESCAPED
  forms in a GNU BRE; the suggested command could not widen past the
  dead entry).

- **The prune Action's command survives the shell that would run it.**
  The review caught the first draft's sed printed its BRE pattern
  UNQUOTED — the pattern's `;` is a shell command separator, so the
  suggested command failed on every input (`sed: no input files`, then
  the shell trying `\?$#d` as a second command) and touched no file.
  Every `-e` expression is single-quoted now and the target an
  absolute path (doctor runs under sudo; a pasted `~` expands to
  root's home, where the file does not exist). The line's fields are
  user-file text: they pass through `plain()` at parse, `sed_bre` in
  the pattern, and the single quotes at the shell — and a field
  carrying a single quote refuses the Action entirely, that line
  staying advice rather than a broken paste.

- **The dev deploy reads the unit's LAST non-override ExecStart — the
  45.2.1 bug's twin, caught before it bit.** `03094c9` fixed the empty-
  relay deploy by reading the image fragment's arguments out of
  `systemctl cat`, and the first draft took the FIRST non-override
  assignment — on a delta machine, the declaration's relay drop-in
  (`10-kuma-nostr-relays.conf`) sorts before the dev override and
  restates ExecStart, so the parse adopted the image's relays over the
  declaration's, silently, on exactly the machines whose declaration
  had moved. The parse now takes the LAST non-override assignment
  (systemd's own rule: a later non-empty assignment replaces an
  earlier one) and only a real fragment header — a path — may move
  which fragment a line belongs to, so the override's own comments
  cannot flip the state and its bare ExecStart is never read back as
  the argument source. Pinned against the real drop-in interleaving.

- **Doctor reads the wire facts the daemon already reports — the
  45.2.1 read-side lesson.** The release's signature bug was a signer
  that ran, listened, and heard nothing: daemon active, vault open,
  EMPTY relay set — and `kuma doctor` graded it Ok, because the
  check read two of the four facts the status document carried and
  the two it skipped were the wire's. Now graded: the daemon's
  `relays` and `connected` — an empty relay set warns naming the
  override/drop-in suspect, no live connection warns, and the
  daemon's set is diffed against the declaration's (the local relay
  added when the layer arms it) with a mismatch naming
  `systemctl --user cat kuma-nostrd` as the interrogation. The
  reachability line stays declarative — the word "answers" belongs
  to the runtime grades, and 45.2.1 is the proof of why. And the
  socket client bounds every ask at ten seconds: the daemon side
  holds its mutex across keyring D-Bus calls, so a wedged daemon
  used to be able to hang the very probe that should have reported
  the hang; now it grades a warn.

- **Drift is measured against the authority convergence follows.**
  The bare `kuma` probe counted drift against the image's baked list
  file directly — an authority the convergers stopped consulting when
  the nano-incident ruling moved the answer to the CLI: the machine's
  own declaration where it names the axis, the baked list otherwise. A
  machine whose declaration dropped an app the release still bakes
  read as "drifted" by an app no sync would ever touch, promising work
  the actor no longer meant to do — the second incident of the
  summary-reads-one-source class that inventory.rs already records
  from the brew half. The probe now asks `governing` for the same
  answer sync acts on; an authority that cannot answer stays quiet,
  because sync's refusal is the loud path and a guessed baseline was
  the bug.

- **A delta re-bakes the lists it governs.** The delta compiler's
  guard compared the declared list against the baseline DECLARATION —
  an artifact it was not rewriting — so every delta whose baseline
  already agreed with the declaration skipped the bake, and the
  release's list file rode forward through the delta chain
  unexamined: a machine whose declaration dropped a release default
  kept the release's list in its image for as long as deltas were the
  upgrade road. The re-bake now follows the runtime's authority shape
  (a declaration that names the axis governs it, empty included; one
  that omits it leaves the base's list standing), and the overrides
  tree is written unconditionally — the full build's own rule, and the
  same skip-forever shape removed from the lists.

- **Doctor reads identity, not presence, for shadowing binaries.** An
  unreceipted binary in `~/.local/bin` used to warn for existing;
  shadowing is the dev-deploy mechanism itself, so presence alone is
  not the problem. The check now compares bytes against the image's
  own binary — byte-identical is the kumaui build script's legitimate
  staging and reads ok; anything else warns naming what it is. Bytes
  are read, never executed: doctor is root, and root running a
  user-writable binary is the opinion-refusal rule's business. A new
  sweep flags cargo-installed kuma binaries in `~/.cargo/bin` — the
  one deposit no receipt knows and no gate resolves, found masquerading
  as the CLI for a whole reboot cycle.

- **A dev deploy keeps the daemon's arguments.** `kuma dev install`
  rewrote the daemon's override with the staged binary alone — and the
  image's unit bakes its relay set onto the same ExecStart line, so the
  adopted daemon came up with an EMPTY relay set: no relay threads, no
  wire, no error anywhere, a bunker that listens and never hears a
  note. The override now carries the image unit's own arguments beside
  the staged binary, the parse is pinned by test, and a unit with no
  ExecStart fails the adoption loudly instead of inventing a bare
  daemon.

## v45.2.1 (2026-11-10)

- **A restored machine no longer restores again on every boot.** The
  restore unit's sandbox — tightened in 45.1.0 to exactly the paths the
  script writes — left out the snapshot's PARENT directories, and
  restic's restore applies each directory's stored ownership on the way
  down: the chowns on `/var`, `/etc` and `/etc/NetworkManager` failed
  against the read-only sandbox, restic counted them into its exit code,
  and the script died on `set -e` before it could clear the restore
  request. Every file came back; the machine then carried a failed unit
  and re-ran the restore on every boot after it. The parents join the
  sandbox's writable set — the ownership being applied is the machine's
  own, a no-op on a converged system — and the test pins all three.

- **A locked keyring no longer reads as "no vault exists".** The vault
  is found by searching the Secret Service, and a locked login
  collection answers that search exactly like an empty one — so a
  machine whose keyring daemon died mid-session (see next entry) was
  told, on every unlock attempt, that no vault existed, which reads as
  advice to run `setup` and threatens an overwrite of a key nobody can
  see. The empty search now double-checks the collection's own
  `Locked` property before it is believed: a shut wall is an error
  naming the lock, and only a genuinely absent vault reads as absent.

- **The daemon's startup unlock rides a retry burst.** The session's
  first minute is the Secret Service's worst — gnome-keyring 51.1
  aborts on bursts of fresh `OpenSession` connections (an upstream
  `plain_negotiate` bug, see hey-cli#352/#453 for the identical
  backtrace), and the daemon's login-morning handshake could land in
  the storm and take a single NoReply as the whole session's answer,
  stranding the bunker locked even though the PAM-unlocked daemon
  survived. The startup posture now gives the same wall three tries,
  two seconds apart, and a vault that is genuinely absent or locked
  still fails fast on the last error.

- **The battery's flaky laps say what hurt.** A smoke lap that failed
  on a flaky fixture now names the flake in its verdict instead of a
  bare red, so a rerun can be judged against what actually failed.

- **The changelog reads newest first, and something checks.** The
  v45.2.0 bump renamed Unreleased in place, burying the new release
  under the previous one; the file's convention is restored and the
  container battery now holds it: Unreleased is the first section and
  every version heading descends.

- **The battery's hibernate lap declines what its fixture cannot
  prove.** The diagnostics of this cycle found the "flaky" hibernate
  reds are neither flaky nor ours: kernel 7.3's virtio-gpu driver
  refuses S4 on any virgl device, and the fixture's GPU is virgl
  because the desktop cannot boot headless without it. The lap now
  asks the still-live guest why the machine never powered down; the
  kernel's refusal reads as a loud, permanent warning naming exactly
  which checks the run did and did not make, and a guest without the
  refusal still fails honestly.

- **The publish road grants what its validation road needs.** The
  release workflow's permissions line up with the validation jobs it
  runs.

## v45.2.0 (2026-11-10)

- **Doctor's report carries facts, not escapes.** The strings doctor
  formats into its report — receipt binary names and versions, the
  handler half of a mime default — come from files a user-level
  process can write, and doctor runs under sudo: a control character
  in one was a terminal escape arriving in root's terminal. Every
  user-controlled string is stripped to plain before it is formatted
  in; UTF-8 names pass, control characters keep nothing.

- **`dev install` only executes what you built.** Three hardening
  fixes on the dev surface, all from the same audit. Receipt-controlled
  binary names are now bare filenames or the receipt reads as absent —
  a name with a `/` or `..` in it (the receipt is a user-editable file)
  would have walked the `retire` path join outside `~/.local/bin`. The
  checkout's `target/` must be owned by the invoking account: the
  verification executes the build output it stages, and
  `kuma dev install ~/some-cloned-repo` would otherwise run a
  stranger's binaries before any check names it — the refusal says so,
  and the verb's help now states the boundary too. And the staged
  `.new` copy is re-hashed against the receipt before the rename, so a
  source changed between verify and copy fails the install loudly
  instead of staging bytes the receipt vouches for falsely.

- **The local declaration is what its owner wrote, provably.** Two
  authority-resolution fixes in `state.rs`. An unreadable declaration
  used to read as an absent one (`.ok()` made "cannot be read" and
  "not there" the same answer), so a root converger could silently
  fall back to the baked list — the nano incident's shape, one
  directory-permission away. A declaration that exists but cannot be
  read is now an authority error, loud like a declaration that does
  not parse. And the declaration's mode and ownership are checked
  before its text becomes the opinion root executes: group- or
  world-writable (any local account's rewrite), or owned by anyone but
  the primary account, is refused as another account's opinion.

- **The boot path stops paying for weather it can read.** Three trims
  from the audit, plus one boundary guard. The offline boot's six
  flatpak retries now cost one busctl read each instead of a full
  vendor flail — NetworkManager's own connectivity verdict gates the
  script, a machine whose network arrives minutes after boot still
  converges through the retry ladder, and an unreadable verdict
  proceeds (convergence is the machine's contract; the daily gate's
  opposite rule governs currency). The greeter check's settle dropped
  from five seconds to three — three is past greetd's own RestartSec=2
  cadence, which is what makes the second sample an independent draw,
  and every second past that was healthy-boot latency paid on every
  boot — and the greeter wrapper's socket poll is bash builtins now,
  where `ls | head` forked two processes every hundred milliseconds.
  Both convergers' `xargs` calls take `-d '\n'`: the parse is
  positional regardless of content, so the boundary no longer leans on
  the upstream charset validator alone.

- **The session's units take the same medicine the daemons wrote
  down.** Three unit-policy changes from the audit. The shell's unit
  said `Restart=always / RestartSec=1` with no start limit — a shell
  wedged at startup respawn-spun every second forever, each attempt a
  full GPU/allocator initialization, while holding the logind
  lock-listener role. It now carries the exact lesson the daemon
  units' comments record (`StartLimitIntervalSec=60`,
  `StartLimitBurst=5`, `RestartSec=5`). The two session daemons
  (kuma-nostrd, nip46-relay) take `MemoryMax=256M` — the first memory
  ceilings in the image: a daemon that runs for weeks beside a signing
  key now fails a leak loudly instead of quietly eating the session
  (the heavy jobs — restic, flatpak — stay uncapped until their
  ceilings are sized, because a cap too low breaks legitimate
  multi-GB deltas). And the brew timer's calendar moved from `daily`
  to `01:00`, ending the resume-time double storm where
  Persistent-fired catch-ups of both convergers ran as competing
  network and IO jobs against the same home.

- **The daemon's queues are bounded, the relay's REQs replace.**
  The four-axis pre-release audit (performance, resource usage,
  memory leaks, security) found the leak posture strong everywhere
  except one shape: `std::mpsc` channels the inbound side had bounded
  and the other directions hadn't. `kuma-nostrd`'s outbound relay
  queue was unbounded (`channel::<(Event, Fan)>` per road) and the
  relay socket had a read timeout but no write timeout — a road whose
  peer died or stalled mid-write grew its queue at the bunker's
  publish rate for as long as the outage lasted, the daemon's one
  plausible OOM path on a process that runs for weeks. Both roads are
  closed with the idiom the inbound side already runs: a
  `sync_channel` bound (`OUTBOUND_CAP` 1000) with `try_send`-shed at
  the producer — a shed answer is a requester's timeout, the same end
  an unbounded queue gave everyone eventually, without the RSS — and
  a ten-second write timeout beside the read timeout, so a stalled
  peer tears its road down into the ordinary backoff. The status
  channel got the same bound (`STATUS_CAP` 100): nothing drains it
  until someone asks for status, so a relay flapping unwatched for
  weeks wrote messages nobody consumed, and the drain's
  newest-state-per-URL rule makes a shed transition free. In
  `nip46-relay`, a new REQ with a subscription id already in use now
  replaces the old filter (NIP-01's replace rule — without it, a
  client that re-REQs in a loop grew its Vec one entry a time for the
  life of the connection), and the connection maps' cleanup moved into
  a `Leaving` drop guard that also unwinds through a poisoned lock, so
  a panic inside a connection's serve loop can no longer leak its
  subscriptions and outbound queue.

- **The release road builds the siblings once, and the nightly gets a
  ledger.** Two road changes from the 45.2 plan. First (#74's Option
  A): every job that boots a disk was re-running the kumaui sibling
  compile — vendored gpui, release mode, no cache, ~100 minutes — for
  binaries another job of the same commit had already built an hour
  earlier, and the tag road paid it four times. ci now has a
  `siblings` job, once per head, uploading the fifteen files the
  compose's staging gate resolves beside the running kuma (kuma, the
  five shells, the nostr trio, the entries and icons); ci's six
  heavy jobs download it from their own run, and the tag road's four
  boot jobs wait for ci's run of the same commit and download from
  there (`actions: read` is the whole added scope). The road's target
  is ~1h15, down from ~3h10. Second: ci's boot legs skip on push,
  which made a first-boot unit bug on main invisible until a tag spent
  its road discovering it — 45.1.0's brew and home-subvol reds were
  both that class. The heavy battery's daily scheduled run now keeps a
  ledger: one issue, opened red with the run link, commented on each
  further red, closed green — one thread, because a nightly that
  opens a fresh issue a day is a wall of noise no one reads either.

- **`kuma dev install` — the dev loop's promotion step, with a
  receipt.** The container-build-and-stage loop (build in
  `kuma-dev-gcc`, land binaries in `~/.local/bin`, restart the session
  pieces by hand) never had a record: a machine carrying four binaries
  from three different commits is how the 44.9.0 story happened, and
  nothing on the machine could answer "what is dev-built here, from
  what, and is any of it stale". The verb verifies before it moves —
  every checkout's tree must be committed (a dirty tree is a stamp no
  commit describes) and every `target/release` binary that answers
  `--version` must answer for that checkout's HEAD (the same stamp
  gate the image's staging runs, caught before it matters) — then
  stages atomically (`.new` + `mv`, so a running shell or daemon keeps
  working) and writes a receipt at
  `~/.local/share/kuma/dev-install.json`. The receipt is a lease, not
  enforcement: the image is always the authority, and the lease
  retires itself on the next `kuma upgrade` or `kuma update` once the
  image reaches the version the dev install was staged around — the
  machines where it matters most are the ones whose next command is
  the upgrade that ends it — and the retirement is complete: the
  nostr daemon's override goes with the binaries, so a daemon the dev
  install adopted runs the image's binary again. `kuma doctor` grades
  the lease (executes nothing): a binary the receipt names that is
  gone, staged bytes the receipt did not record, a home binary
  shadowing the image's with no receipt to tell its story, and a lease
  the image has already caught up to, are the states where the receipt
  says one thing and the machine another.

- **The machine converges to its declaration, wherever that
  declaration lives.** The provenance gap the nano incident exposed:
  the convergers read the lists the *image* baked, so a fetch-lane
  owner editing their own `~/.config/kuma/kuma.toml` was editing a
  file nothing read — and a release adoption converged away formulae
  the machine's own declaration had installed. The convergers now ask
  `kuma sync --print-flatpaks` / `--print-brews`, which resolves the
  declared primary account's local declaration and falls back to the
  image's baked list when no local opinion exists. The ruling's edge
  rules are exact: an absent key is no opinion (the baked list
  governs), a named key governs even when empty — `brew = []` means
  converge away, because silence is not a zero. A local declaration
  that fails to parse stops convergence loudly instead of falling
  back: converging to the baked list because of a typo is the
  incident one level deeper. `kuma check` now reports which
  declaration governs each axis and whether this file's opinion is
  the one the converger follows (the divergence report, in prose and
  in the `convergence` key of its JSON), and doctor grades a mime
  default whose handler no longer resolves — the one dangling promise
  a converged-away flatpak leaves behind.

- **The convergence deferral has a ceiling.** The daily brew and
  flatpak runs already defer on a low battery or a metered connection;
  now a deferral older than 72 hours runs anyway. A deferral is a
  decision about now — none of those reasons ages into an excuse, and
  a laptop that lives in a bag or on a hotspot would otherwise never
  converge again, its browser silently going stale while the timer
  stays green. The skip stamp's oldest line is the deferral clock — a
  proceed clears the stamp, every deferral adds its own — so the cap
  needs no new state, and a forced run rewrites the stamp to the one
  line `kuma doctor` reads out: converged, and why it had to be
  forced. The 72 hours is kuma's own, like the 20% battery threshold —
  three daily skips is the shape of "parked", not a knob anyone asked
  to turn. Snapshots are untouched: the snapshot timer has never been
  gated, and a snapshot on battery costs one copy-on-write mkdir.

- **Snapshot example defaults tightened.** The examples' snapshot
  retention is now hourly, keep 6 recent plus 2 dailies (was 24 plus a
  week of dailies) — the defaults are what a stranger gets when they
  copy the example and never tune it, and 24 hours of coverage is the
  floor worth shipping, not a ceiling. Machines that declared their own
  values keep them; machines running the defaults adopt the new ones on
  the next image — the converger re-bakes what the image carries, so
  the tightened retention is self-healing doing its job.

## v45.1.0 (2026-11-07)

- **`kuma run no-home|airlock` — the sandbox a build tool's scripts
  deserve.** `npm install` runs lifecycle scripts on every package it
  touches, and pip's own documentation answers "running arbitrary code
  from distributions" for what an install does. The verb runs the
  command under bubblewrap — unprivileged, no setuid bit, already in
  every image — with the system read-only, a fresh `/dev` and `/proc`,
  a `/tmp` that vanishes when it exits, and the point: an **empty
  home**, a tmpfs mounted where yours is and gone when the command
  finishes, so the caches and tokens a postinstall reaches for are not
  in the sandbox to find. The working directory binds read-write after
  the home tmpfs (later mounts win), so the project is the one real,
  writable thing the child sees; the agent sockets are unset; the
  child cannot TIOCSTI keystrokes back into your terminal
  (`--new-session`); nothing is left orphaned (`--die-with-parent`).
  The child's output is yours and its exit code is the command's.
  `airlock` adds the network removal — loopback only — for scripts
  that should not phone home while they run. The verb refuses the two
  spellings that would defeat it: running from the home directory or
  any directory containing it.
- **External monitors get brightness.** `ddcutil` rides the image —
  tagged `uaccess`, so the sitting user's session can reach the i2c
  bus with no group story, with `i2c-dev` loaded through the module
  loader the package already ships — and the shell's brightness
  control speaks DDC/CI through it. This is the machine half of the
  kumaUI v0.8.0 ride (pin `e333d6e`: DDC/CI brightness, avif through
  the video path's libav decode, the wallpaper-derived theme's flavor
  picker in Settings). The smoke asserts the plumbing rides the image.
- **A new SUID binary fails the compose.** The image bakes a golden
  list of the seventeen setuid paths the base should have
  (`/usr/lib/kuma/suid.golden`), and the compose's check runs it — a
  package update that quietly adds a privileged binary fails the build
  instead of shipping. One-directional by design: an added SUID bit is
  the risk class (privilege surface arriving unseen); a removed one is
  visible at first boot where it matters.
- **The convergence units run sandboxed.** The four units that touch
  the machine on a schedule — backup, restore, snapshot, and the daily
  converge with its gate — run under `NoNewPrivileges` and
  `ProtectSystem=strict` with their write surfaces settled against
  what the scripts actually write: restic's cache in
  `/var/cache/restic`, and NetworkManager's `system-connections` for
  the restore path.
- **The daemon's residue is tightened.** The reviews' MINOR list came
  forward rather than waiting for 45.2: the vault's `lock` now retires
  the key with secp256k1's own `non_secure_erase` — the promise the
  doc made is the code it runs, no new dependency, the crate had the
  pass built in — and the same pass runs when the vault drops. The
  inbound relay channel is bounded: a reconnecting relay's backlog
  replay sheds at the cap instead of growing the daemon's RSS, and a
  shed is the requester's own timeout — the same end a jammed queue
  would have given it. The prompts queue caps at 100 and sheds its
  oldest, by the activity log's own eviction rule. The socket reads a
  request line under a 1 MiB cap, answers an over-long line with an
  error before closing, and no longer keeps one connection's
  secret-carrying buffer alive into the next. Revocation and deletion
  forget the relay URLs nobody serves anymore, a teardown clears the
  road-state map outright, and expired `remembered` grants are pruned
  where they are consulted. Two stay deliberate: the blob's wrapped
  secrets are ciphertext whose unwrap secret lives in memory by
  design — zeroizing the dead copies buys nothing — and `clean`'s
  per-tag `rmi` loop is per-tag tolerance, not an N+1 to fix.
- **The release road keeps its composure.** Every cosign invocation
  retries three times a minute apart (Rekor's transient failures took
  two road runs on release day — the conflict, the refused connection,
  and the maintenance window the status page named); the tag watcher
  checks the registry before dispatching, so re-firing it after a
  finished promote dispatches no leg; and the save/load digest
  experiment is run and recorded — the re-serialization is `podman
  save`'s, so the two-digests-one-content comparison stays retired in
  favor of trusting bootc's verdict (#68).

## v45.0.1 (2026-11-06)

- **`kuma upgrade` no longer refuses a moved declaration — the delta
  lane always has a path.** The diff baseline was the release's baked
  example, so any machine whose declaration ever named a custom
  hostname, keymap, or `[user]` account diverged forever and was
  refused at every crossing (#65). The baseline is now the booted
  image's baked declaration — what the machine's last build actually
  honored — so a stable declaration diffs clean and compiles as the
  small delta it is. And when the diff carries fields a delta cannot
  take (a keymap moved since the last build, a changed account), the
  verb no longer dead-ends: it compiles the FULL declaration FROM the
  release digest it already pulled — the whole compiler, so hostname,
  the initramfs half of the keymap, and the account all ride — while
  the release's own binaries, version label, and branding stand. A
  44.x binary can build this fallback (no compose env involved), which
  is the road a 44.15.2 point release gives every existing machine.
- **`kuma upgrade --check` tells a delta machine the truth.** The
  delta lane's check compared the booted digest against the release
  tag's — and a delta machine boots its own build, whose digest can
  never equal the release's, so every machine that ever upgraded
  through the delta lane was reported a step behind the release it
  was current with (#67). The comparison reads the lock's release
  story now (what the last upgrade compiled against); a machine with
  no record gets an honest "cannot tell" and keeps the action, and
  the fetch lane keeps the booted compare — it boots the release
  itself.
- **A no-op upgrade is a success.** A rebuild that reproduces the
  image the machine already runs — same declaration, same release,
  podman's layer cache — stages nothing, and the verb ended that in
  `Error: nothing staged` with exit 1: an error for the system being
  correct (#68). The no-op is confirmed against the digest bootc
  itself compares, read out of root's store (the user's store answers
  a different manifest digest for the same image — the save/load sync
  re-serializes the manifest), reported as already-current, exit 0.
  The unexplainable refusal stays an error.
- **The machine runs what it runs.** `update --check` and `update`
  read the Fedora release from the running system's os-release, not
  the lock's base image — a delta upgrade boots the release's Fedora
  while the lock's base half keeps the last full build's story, so a
  machine booting 45 was told it runs 44 and an update announced a
  release move that already happened (#69). The full compile inside
  `kuma upgrade` also re-bases the lock's base story onto the release
  image it actually FROM'd, so the next `git diff kuma.lock` and the
  next `update` both read the build story straight.
- **The smoke's upgrade failures dump the store that failed.** The
  delta and fallback builds run in the guest; the runner-side dump
  read a store that never saw a layer of the build. The failure
  branches ask the guest's root store now (images, disk, df) while
  the machine is still up (#66), and the delta lap proves the new
  contracts where they live: the post-upgrade check says current,
  the repeat upgrade stages the pure delta path, the no-op upgrade
  exits zero, and the fallback's full compile re-bases the lock.

## v45.0.0 (2026-11-05)

- **The base moves to Fedora 45.** `DEFAULT_BASE` is
  `quay.io/fedora/fedora-bootc:45` and the ISO build container is
  `fedora:45` — the next composed image is F45 root to toe (kernel
  7.2, systemd 262, dnf5 5.4.6, podman 6), everything layered on top
  baked fresh as always. The seed rides the GA digest
  (`sha256:8076cf4f…`, the 2026-10-31 release compose; the tag is
  frozen until base-images grows its 45 renovate lane), and the
  compose env's rpm-ostree 2026.3 knows F45's relocated repo configs
  (`/usr/share/dnf5/repos.d`). The greeter PAM stacks moved from
  `/etc/pam.d` to `/usr/lib/pam.d` and the keyring assert follows
  (`8906e62`); the oo7 secrets change is met by staying on
  gnome-keyring for now — the adopt lane and its preconditions are
  the research notes' subject, not this release's. The one F45 name
  change in the package set (`mesa-va-drivers` folded into
  `mesa-dri-drivers`) is handled by the mesa block's own version
  guard, which only ever installs the freeworld side. Research trail:
  `notes/45.0.0-*.md`.

## v44.15.0 (2026-10-29)

- **One keyboard layout, every layer, with the boot layer made honest.**
  `[system].keymap` ("de", "us", "de-latin1" — the console's vocabulary,
  because one value has to work for the console and the session both)
  composes a niri input stanza into `/etc/kuma/keymap.kdl`, included
  ahead of the `local.kdl` include so the machine's layout beats the
  defaults and a person's own override still beats the machine; writes
  `/etc/vconsole.conf` ahead of the build's one initramfs regeneration,
  so the LUKS passphrase prompt speaks it too; and the greeter's
  session wrapper appends the same stanza to a runtime copy of its
  pinned config. `kuma keymap apply <layout>` moves the three runtime
  layers on a booted machine and says plainly which layer it cannot
  move: the initramfs is image content, moved by declaring the keymap
  and rebuilding, never by the verb. `kuma keymap status --json` reads
  every layer back, the image's baked one included, and `kuma doctor`
  warns when the layers disagree — the common drift being exactly the
  quiet one, the prompt that kept speaking the old layout. COSMIC
  machines get the vconsole and boot layers; there is no session
  stanza to include. A keymap move refuses the delta compiler, because
  the runtime layers are three of the four and carrying them alone
  would half-converge (#58).

- **The account bridge's gap has a heal.** The delta is compiled by the
  machine's own binary — the release the machine is leaving — and a
  binary predating the account emission stages a deployment whose
  `/usr/lib/kuma/users.d` is empty while the re-baked declaration still
  names the accounts: the ride carries the names, nothing carries the
  dropins, and `/usr` is read-only at runtime, so nothing at boot could
  write them where the converger looks. `kuma-user-sync.service`'s
  ExecStartPre (`kuma accounts-heal`) fills the hole from the ride into
  `/var/lib/kuma/users.d` — 0600, the emission's own shape — the sync's
  loop converges the account the same boot, a dropin takes it back, and
  the heal retires its own file. `kuma doctor` cross-checks the
  declaration's additional accounts against what actually carries them,
  so the silent shape a stale compiler leaves is a finding (#60). The
  smoke's delta lane runs the true scenario on the N-1 compiler that
  needs it: 44.14.0 emits the dropin, 44.13.0 predates the emission,
  and the proof waits for the road whose N-1 can carry it.

- **boot-titles guarantees /boot is writable itself.** No unit in the
  boot graph owns the rw half — ostree-remount does not touch it, and
  the guest's boot.mount comes from the initramfs — so a machine with
  stale titles to fix could only fail the write. With titles to write,
  the caller remounts rw on a bounded retry (ten rounds × 200 ms, the
  mountinfo read the authority) and refuses loudly if the filesystem
  stays read-only; a machine with nothing to fix touches no mounts
  (#59).

- **The release page teaches image verification, not just artifact
  verification.** The body's verify section now names the thing most
  kuma machines actually run: `cosign verify --key cosign.pub` against
  the pinned `niri-<version>` tag — the key form, because a podman
  policy.json can name a key and not a keyless identity, which is why
  publish.yml signs with one — the key fetched from the release tag
  that names the code which shipped, and the digest-pinned form beside
  it, the verify response being where the digest comes from. A test
  holds release.yml and publish.yml to one registry path and one tag
  scheme, the same standard the asset names were already held to (#57).

- **doctor states its check conventions.** Two species, written where
  the checks live: floor checks grade the image's baked posture and are
  permanent by design — the boot smoke's hardening lap pins the same
  floor — and drift reconcilers grade stateful drift, retiring once
  every supported install path has run them. The 44.15.0 audit's
  ledger: none retire; every reconciler's drift is still produced by a
  supported upgrade chain or by ordinary use, and the smoke's doctor
  lap reads by check name and asserts no count, so a retirement, when
  one eventually comes, is a silent no-op there (#56).

- **The third audit ran before the release.** Two lanes over
  everything 44.15.0 ships (#63, the #55 pattern). Performance read
  the compose question by construction — the keymap's boot layer feeds
  the build's existing initramfs regeneration, zero added dracut
  minutes on keyed builds — and the boot graph's delta: the heal a
  no-op read on gapless machines, boot-titles' remount retry bounded
  at ~2 s and only when titles need writing, the include one stat per
  niri load, check_keymap four file reads against the ~6.6 s doctor
  baseline. Security walked the keymap value's road (one validator,
  three sinks — a KDL string, a single-quoted echo, an argv), the
  trust directions (a root-written stanza user-read; the heal steered
  solely by the ride), the heal's writes, boot-titles' remount, and
  the release page's interpolations. One finding: `kuma keymap apply`
  was the one writer in the tree off the house shape — now temp and
  rename with an explicit 0644, so a hardened umask cannot lock the
  greeter out of its own layout and a crash cannot leave a half stanza
  behind. Hand-forward: per-unit boot timing on green runs, carried
  from #55.

- **The prose names its shortcuts as commands.** The README answers
  "why this exists" before "what do I type", and the everyday-use
  section names `kuma add`, `kuma remove`, `kuma clean` and `kuma
  completions` as commands — the verb-documentation gate reads pages
  for command mentions, and bare words in a list are not one.

- **doctor's /etc drift check stops watching `/etc/vconsole.conf`.** The
  file's sanctioned writer is `localectl set-keymap` — what `kuma keymap
  apply` runs — and localectl rewrites the file in its own format (a
  header, FONT, the XKB lines), so re-applying even the declared layout
  re-shadowed the compose's one-liner and the byte compare warned again
  on every legitimate apply. The TTY layer's semantics stay watched by
  the keymap check, which reads the KEYMAP= line off every layer and
  already narrates the dangerous case — a local copy holding back a
  moved declaration — as layer-versus-initramfs drift with the right
  fix attached.

## v44.14.0 (2026-10-24)

- **A machine-added account converges through a delta.** The delta
  compiler's contract was that accounts ride the image: the declaration
  COPY is verbatim, but the `/usr/lib/kuma/users.d` dropins were
  build-time work, so a machine that added
  `[other_users.<name>]` and ran `kuma upgrade` got the re-baked
  declaration, no account, no refusal, no message. The compiler emits
  the dropin now — plus the build-time shell guard, the key file under
  `/etc/kuma/keys/<name>`, and the sshd conf serving it when the base
  lacks one — exactly what a full build would have baked, and the boot
  sync loop converges the account the same way it converges its own. A
  moved account re-emits (the dropin is the live config the sync reads
  every boot, so shell and groups moves land on the next one); a
  dropped one — an account the release names that the declaration does
  not — refuses loudly, because the sync creates accounts and never
  deletes them, and a removal the machine would never see is not
  convergence. An autologin move refuses too: the greeter's
  `[initial_session]` stanza rides the image, and a delta carrying it
  would silently not log anyone in. The smoke's delta lane now runs
  the true scenario: the release no longer bakes the account the
  machine declares.

- **The nostr layer's enablement converges at boot.** The baked preset
  governs preset applications, and the build's `--global preset` ran
  once, inside the image — a booted machine's `/etc` kept the enable
  link its last image merged into it, so a disable delivered by delta
  was a preset file standing down over a link that never heard of it.
  A boot-time converger (`kuma-nostr-preset.service`, oneshot, before
  any user manager starts) re-applies the baked preset on every boot,
  reading the unit names from the preset file itself — the preset
  stays the single source of truth, a delta's rewrite of it is the
  whole move, and the same lines carry the arm back on. `kuma sync`
  starts it on demand, so convergence need not wait for the next boot;
  `kuma doctor` reads its last run beside the other convergers. The
  smoke's delta lane asserts the flip itself now:
  `systemctl --global is-enabled` answers `disabled` on the booted
  delta deployment.

- **The second audit ran with the release.** Two full lanes over everything 44.13.0 shipped (#55, the #49 pattern): security re-walked the default-armed layer (arming creates nothing — the locked daemon touches the bus, the state dir, its socket; no relay), the hand-rolled vault client (signature-dispatched parsing, no key material in any error path), the account machinery (name charset, sourced dropins, the autologin singleton), the preset converger, and kumaui's Vault tab and restore path — no findings needing code, four hand-forwards recorded. Performance read the boot graph's delta by construction: one small pre-login oneshot (offline file ops, no D-Bus), zero-to-a-few no-op `usermod` spawns per declared account, the daemon a session cost — and named the gate that does not exist yet (per-unit boot timing on green runs), recorded as its hand-forward.

## v44.13.0 (2026-10-23)

- **Additional accounts in the declaration.** `[other_users.<name>]`
  declares an account beside the primary — the same fields `[user]`
  has, minus the name (the table key is the name), the same defaults:
  `shell`, `groups` (the default is still `wheel`; `[]` keeps an
  account out of it), `password_hash` (creation-only, from
  `kuma passwd <name>`), `ssh_keys` (served from `/etc/kuma/keys/<name>`
  like the primary's), and `autologin` — of which at most one account
  in the whole declaration may hold true, refused at check time
  otherwise, and the greeter logs in whoever holds it, primary or not.
  The accounts are created and converged at first boot and after it,
  by the same sync unit, from `/usr/lib/kuma/users.d/<name>`; an
  install of the image carries them onto every disk it makes, and
  `kuma iso` says so when installer media bakes them. A name colliding
  with `[user]`'s refuses: one name is one account.

- **The nostr layer is on by default.** The baked declaration arms it:
  the desktop's own features need the layer, and a default machine
  otherwise runs a shell that draws a signer that cannot sign. Arming
  creates nothing — the daemon never auto-provisions, so with no vault
  it starts locked and touches no relay, and the key exists only when
  you provision, at the signer's first-run or `kuma-nostr setup`. That
  moment is the consent. The project's public relay
  (`wss://relay.nip46.com`) is the fallback road — the relay carries
  ciphertext and timing metadata only — and the exposure switches (the
  loopback relay, tailscale serve) stay off. The consequence, said
  plainly: **every existing machine's next update arms the dormant,
  sandboxed daemon.** Disabling stays a one-line declaration edit, the
  vault living in the keyring either way.

- **The vault speaks the Secret Service itself.** The nostr layer's
  vault client dropped oo7 and its dependency trail — 248 crates gone
  from the build — for the tree's own zbus 6 connection: the same D-Bus
  vocabulary the daemon already speaks, three calls deep (search,
  create, delete), reading the keyring's answers by signature rather
  than by spec. No behavior change on the surface: the same keyring,
  the same vault, the same verbs.

- **The kumaui pin rides to v0.7.1** (kuma-files 0.6.1, kuma-term 0.5.1
  and kuma-monitor 0.4.1 with it). The ride's own cargo: new app icons
  for Koguma, Higuma and Kamuy — a shared bear-suite style (ears behind
  a rounded panel, lavender with navy screens) replacing the previous
  green marks — and an icon-resolution fix: an app icon installed in
  both the user and the system icon trees resolves to the user's copy
  now, where before the themed walk kept the system one and an icon
  update landed only when the image's copy moved too. From v0.7.0
  beneath it: the shell's nostr panel gains a Vault tab — generate or
  import an identity, export a backup, lock and unlock, destroy with
  the cost quoted — the signer's first-run consent moment is a set of
  buttons now, not a terminal session. Koguma reads the snapshot store:
  a toolbar clock opens the folder's timeline, and "Restore to live
  folder" copies a snapshot's version back through the conflict dialog.
  The bar gains a VPN widget (absent until NetworkManager defines one)
  and a keyboard-layout indicator, with connect/disconnect and layout
  switching in the panels. The greeter says "wrong username or
  password" instead of pam's raw text. And the performance pass: audio
  probes, network reads and icon decode off the UI thread, per-frame
  clones and drawer rebuilds cached to once per shape, watcher bursts
  coalesced, typed passwords scrubbed on every exit path.

- **The image carries libatomic.** Prebuilt third-party binaries died
  at the loader (`libatomic.so.1: cannot open`) before printing
  anything a person could act on: compilers emit calls into libatomic
  for 128-bit atomics, which prebuilt binaries link and the image did
  not ship. Both desktop lists carry it now. Tens of KiB, the same
  repo, no new trust root.

- **A snapshot no longer loses the same-second race.** The snapshot
  timer's Persistent catch-up can land in the same second a hand starts
  the unit; the second create then failed on the snapshot the first
  start made, leaving the unit failed, doctor grading Fail, and a boot
  smoke reading red. The script skips a snapshot named for a second
  that already has one.

## v44.12.0 (2026-10-22)

- **The kumaui pin rides to v0.6.0.** The audit's #1 polish gap closes:
  paste works in every shell text field (Ctrl+V into the launcher query,
  the Wi-Fi, lock, greeter and polkit passwords, and the settings edits;
  Ctrl+U kills the line), so a 40-character vault password no longer
  means typing it by hand on the lock screen. Notification toasts carry
  their action buttons and queue instead of clobbering, with the history
  panel stacking a burst under one app; `kuma-shell msg notifications`
  opens the panel, the pair to the dnd toggle. The terminal speaks the
  kitty keyboard protocol (shift+enter, ctrl+tab and friends reach
  programs that bind them), zooms at the keyboard, and gains a
  right-click Copy/Paste menu. Koguma searches file contents, shows
  directory sizes, and sniffs unnamed files by their bytes; the location
  bar completes fish-style; the bar shows when the screen is being
  shared; Kamuy can signal what it watches. kuma-files 0.5.0,
  kuma-term 0.4.0 and kuma-monitor 0.3.0 ride alongside.

- **A machine that stopped arming `tailscale serve` gets its exposure
  back.** The serve mapping lived in tailscaled's own state, which
  survives rebuilds: a declaration that no longer armed serve lost
  kuma's unit and kept publishing the relay's :7777 mount to the
  tailnet forever. An off unit ships now, enabled exactly when
  tailscaled runs and the declaration does not arm serve, and removes
  the mapping the on unit sets on every boot; serve mappings a user
  made at other mounts are not kuma's to remove. Doctor carries the
  tripwire: a tailscale still publishing :7777 under an unarmed
  declaration grades Warn and names the off unit. The serve unit also
  wears the sandbox the bunker and relay already carry, so the nostr
  layer has no unhardened unit.

- **A panic reboots, and unprivileged BPF stays off.** The floor pins
  `kernel.panic = -1`: a panicked machine reboots instantly instead of
  hanging on a screen that names nothing a person can act on; the oops
  journal is on disk, and greenboot plus the previous deployment are
  waiting for exactly that boot. And `kernel.unprivileged_bpf_disabled
  = 2`, which keeps unprivileged BPF unavailable and locks the knob
  against re-enabling at runtime.

- **Published images are chunked.** The publish road pushes with
  zstd:chunked, and its verification refuses a registry copy that lost
  the chunk annotations. Nothing changes on a machine this release:
  the payoff starts when machines run chunked images and pays out on
  the upgrade after that, when an update fetches only the chunks a
  machine is missing instead of every layer.

- **The contract page names the desktop's declined promises.** User
  dconf (the image ships defaults in the system db only and never
  reads or writes a user's) and `~/.config/niri/local.kdl` (deltas
  layer positionally and invisibly, no merged export to compare
  against) join the not-an-interface list.

- **The release process's stamp gate answers for more of the staged
  set.** nip46-relay joins the binaries the gate verifies, and the
  desktop entries carry their ride's identity in an X-Kumaui-Stamp key
  the gate reads like a `--version`: presence checks became identity
  checks, with the loud override unchanged.

## v44.11.0 (2026-10-21)

- **The kumaui pin rides to v0.5.2.** The visible substance is in the
  shell: the clock's date faces follow the system locale the way the
  time follows the system zone, so weekday and month names render in
  the user's language; the sysmon full pass (cores, loadavg, temp,
  disk, battery) runs only while a widget on the bar feeds it; and
  the dock stops rescanning the applications directories forever for
  one unmatched window. The wallpapers page no longer misreads a
  remote file URI as a relative path, so its folder picker works on
  mounted locations. The ride also carries the release process's own
  fix: cuts commit before they build, so the stamp in every installed
  binary names the commit the tag names.

- **`kuma upgrade`, `kuma update`, and `kuma check` speak in state
  and next step.** The verbs' user-facing messages now say what is so
  and what to do about it, one clause of why only where trust needs
  it, and wrap at the terminal's width instead of carrying hardcoded
  breaks mid-sentence.

- **A release cannot promote until its delta lane works.** The image
  publish road gained a pre-promote lap: a machine running the
  published previous release must take the delta lane onto the exact
  bytes being published — declaration compiled on, staged, rebooted
  into, healthy — before the moving and pinned tags move. The bytes
  that go live are the bytes the lane carried, by the same digest pin
  the boot laps already judge.

## v44.10.0 (2026-10-21)

- **The kumaui pin rides to v0.5.0, whose substance is the Kuma
  Updates chip.** The bar carries the update story built in now: fed
  by `kuma update --check --json` at boot and every four hours after,
  it shows the moved-package count and tints while updates wait, stays
  out of the bar entirely on a machine without kuma, and its Update
  now runs the full rebuild under pkexec with the build's steps
  streaming into the panel and a Restart now waiting at the end.
  Behind the chip, the ride carries night light that says Always or
  Scheduled out loud, and a signer's panel that opens on the asks when
  asks are pending instead of on the last tab a person chose.

- **`kuma upgrade` moves a machine to a newer kumaOS release without
  the codebase.** Until now the only way a machine's release moved was
  `kuma update` — a full rebuild — which meant every machine needed the
  declarations, the toolchain, and the patience that a build costs.
  The release axis is its own verb now, with two lanes picked by how
  the machine got kumaOS. A machine whose origin is a published image
  (installed from the ISO or rebased) takes the fetch lane: `upgrade`
  is `bootc upgrade` against the moving release tag, and the machine
  takes the newer image whole. A machine that builds locally takes the
  delta lane: kuma fetches the newest release, reads the declaration
  baked into it, compiles this machine's declaration as per-field
  divergences on top, and stages the result — release binaries, local
  divergence, one image. Both lanes answer `--check` (metadata only),
  speak `--json`, gate on `--yes`, and stage without rebooting.
  [Two axes](docs/concepts.md#updates-and-upgrades)
  is the name for the whole story.

- **The verbs' engines ship in the base.** Both `kuma update` (a full
  rebuild on the machine) and the upgrade verb's delta lane shell out
  to podman and skopeo on the machine itself, and neither binary was
  ever a declared dependency: podman arrived as distrobox's weak
  recommendation on the desktops that declare it — a minimal machine's
  update was luck too — and skopeo arrived by nothing at all, so an
  upgrade's first call would have died on a missing binary. The base
  names both now, by the same rule as sudo and chrony: the machinery
  every machine can run is kuma's dependency, not another package's
  recommendation.

- **The upgrade lanes stop stranding images, and the nostr layer
  stops writing at the rate it thinks.** A resource audit's findings,
  closed. The delta lane pulled the full release as scaffolding and
  never removed it — a year of monthly upgrades left every release
  behind, gigabytes apiece — and `stage`'s sync into root storage left
  the previous root copy dangling each time; both are reclaimed at the
  source now, and the upgrade path's registry reads are bounded the
  way the update path's already were, so a stalled registry cannot
  hold the verb forever. The nostr layer's churning paths stopped
  churning: the policy engine's per-decision file rewrites are batched
  to one write per five seconds (a flood no longer rewrites the log
  file per attack event, and structural changes still persist at
  once), and the log's cap sheds a flood's notes before it may shed a
  decision — the record of what was asked and answered survives the
  flood that made it worth reading. The vault-exists answer the
  panel polls is cached between
  actual changes instead of re-asking the Secret Service per poll, the
  relay's per-pubkey limiter map and event store gained the shed-oldest
  bounds the bunker's own caches always had, a slow-reading relay
  client is kicked instead of queued for forever, and the relay roads'
  reconnect backoff resets after a healthy connection instead of
  costing every later recovery a full minute.

- **A delta build refuses what it cannot carry, and says which.** The
  delta compiler reads the release's baked declaration and rebuilds
  only what diverged. Sections a delta cannot faithfully carry — the
  account, the backup target, the CA certificates, the timezone, the
  hostname, a different desktop, a `[nostr]` asking to serve a
  tailnet, the brew machinery, or a release whose base schema is newer
  than the machine's kuma understands — refuse the build by name,
  pointing at `kuma update` as the road. Unknown sections pass through
  ignored; a known section that fails to parse refuses. Every delta
  writes both slots of `kuma.lock`: the base the release was built
  from, and the release itself.

- **The nostr layer ships in every image; the switch decides whether
  it runs.** The daemon, the CLI, and the relay used to be baked only
  when the declaration armed them. Now they are always in the image —
  enablement is a systemd preset the `[nostr]` switch decides — so
  "off" means the units exist and are not enabled, rather than an
  image that was built without them, and turning the layer on is a
  declaration change rather than a different recipe. A `[nostr]`
  asking to serve a tailnet still requires tailscaled, as before. The
  release page carries the relay beside the pair now, since every
  compose stages all three from beside the running kuma and a release
  binary user had no road to the third.

- **ScreenCast and RemoteDesktop route to the gnome portal by name.**
  The image's portal routing relied on niri's `default=gnome;gtk`
  ordering to land screencast on the one backend that implements it —
  an ordering a niri update could reorder silently, sending the camera
  and the screen to gtk, which implements neither. Both interfaces are
  appended to the derived `niri-portals.conf` beside the FileChooser
  pin, and the build greps `gnome.portal` for both: if a future
  xdg-desktop-portal-gnome stops advertising either, the build fails
  naming it instead of shipping a desktop that cannot share its screen.

- **A stale kumaui ride refuses to compose.** The image build stages
  whatever kumaui binaries sit beside the running kuma, and staging
  checked presence, not identity — 44.9.0's first compose shipped an
  older kumaui under the new version's name while the changelog
  claimed the ride. Now every staged binary answers for itself: at
  compose time each sibling's `--version` is compared against what the
  build claims it is. The kumaui five answer to the pin's commit —
  the ride is the commit, and each app carries its own version line
  because a release changes some apps and not others, so kuma-files
  may still say 0.4.1 on a v0.5.0 ride — with the version demanded of
  kuma-shell alone, whose version the release tag names. The nostr
  pair answers to this kuma's own version. A mismatch refuses the
  compose naming both stamps; `KUMA_ALLOW_KUMAUI_MISMATCH=1` lets a
  deliberate one through, loudly.

## v44.9.0 (2026-10-19)

- **The session's subprocess reads can no longer hang, and the Wi-Fi
  password stays off the command line.** The kumaui pin rides to
  v0.4.1, whose hardening batches are this release's substance. Every
  subprocess read the panel and poll paths make (volume, media,
  network, bluetooth, power, brightness, the nostr CLI) is bounded by
  timeout now, so one hung CLI costs seconds instead of a subsystem's
  updates for the rest of the session; the sway and greetd readers
  refuse to allocate what a length prefix alone claims; and the polkit
  helper exchange and the per-device bluetoothctl reads are capped, so
  a hung PAM stack or device cannot pin a worker forever. Joining a
  Wi-Fi network hands nmcli its password through a 0600 passwd-file
  instead of argv, where any process could read it in /proc for the
  whole connect. And pasted text that carries the end-of-bracketed-
  paste marker is stripped of it, so a paste can no longer close the
  block and run as keystrokes.

- **kuma-term asks before output can rewrite the clipboard.** An OSC 52
  write used to succeed silently whenever the output carrying it
  reached the screen; it shows a confirm card at the prompt now, with a
  content preview, y to allow, n or escape to deny, and the card denies
  itself after ten seconds so an unanswered prompt never holds the
  keyboard hostage. URLs open on ctrl+click, matching kitty, alacritty,
  and gnome-terminal; the underline and pointing-hand cursor only show
  while ctrl is held, and a stray plain click no longer fires the
  browser.

- **The apps cost less when nothing is happening, and the crash-and-freeze bugs are out.** The
  bar stops repainting on a poll that found nothing moved, Kamuy skips
  its paint while an equal beat applies and while the window cannot
  paint, Koguma builds a tens-of-thousands-entry directory's rows on
  screen instead of all of them every frame and reads a rescanned
  directory's listing off the UI thread, and kuma-term coalesces a pty
  output burst into one repaint so its row cache can no longer be wiped
  by one scroll burst. A tab whose shell is gone no longer crashes or
  freezes the terminal; a large paste into a program that is not
  reading no longer freezes every tab; extracting `1.tgz` no longer
  underflows; and one unreadable hwmon entry no longer wipes out
  Kamuy's temperature discovery for the whole session.

## v44.8.0 (2026-10-17)

- **Kamuy, the monitor, ships: the image's kumaui pin moves to v0.4.0
  and the family's fourth app rides it.** The build stages a fifth
  baked binary on the same road as the terminal's: binary, desktop
  entry, icon, and nothing else, because Kamuy claims no mimetype
  (observation only, apps not processes), so there is no mimeapps
  question. The ride is honest about the tree it comes from: v0.4.0
  graduated the monitor's packaging, so the image no longer
  hand-places anything kumaui does not produce. The boot lap asks the
  new binary the three questions it asks of Koguma (entry, binary,
  icon), and the ldd loop over the baked binaries completes 44.7.0's
  ride: kuma-term shipped without ever being ldd'd here, and joins
  with kuma-monitor from birth.

- **The hibernate lap reads the wake off the guest's journal when the
  serial dies.** The suspend-then-hibernate cycle failed every night
  since Oct 11 on "no wake on the console inside 300s", and the run
  artifacts acquit the wake chain: the guest suspends, wakes on the
  alarm and answers ssh throughout, while its console log never grows
  past the resumed boot's login prompt. The S3 resume kills ttyS0
  where the S4 cycle's fresh boot never does. The console grep stays
  as the fast path; the journal, read over the ssh road the
  classification already trusts, is the road that does not die.
  (issue #33)

- **rustls rides to 0.23.46.** Four RUSTSEC advisories against
  0.23.45 turned the audit job red, and a red audit gate is a publish
  run refusing to start; one patch-level bump, lock-only.

- **The base carries the tools operating a machine assumes.** The
  composed base was Fedora's minimal manifest plus kuma's named adds,
  and the named adds made the machine work without making it
  operable: `ping`, `ip`, `ss`, `ssh` out and `less` were absent from
  the composed image (measured on the tag, not assumed from the
  manifest; NetworkManager does not require iproute), so a fresh
  install could not answer its own first diagnostic question.
  `iputils`, `iproute`, `procps-ng`, `openssh-clients`, `curl` and
  `less` join the base package list: machine operation, not work, so
  editors and toolchains stay in `[packages]`. procps-ng and curl were
  present by inheritance; named so they are kuma's dependency, not
  luck's. The manifest change flips the content tag, so the next
  update recomposes the base once.

- **Videos and svg open in the machine's own viewer.** The MIMEAPPS
  defaults repoint the five video types Koguma plays in-process
  (`video/mp4`, `video/webm`, `video/x-matroska`, `video/quicktime`,
  `video/x-msvideo`) at `kuma-files.desktop`, and hand it
  `image/svg+xml` now that the viewer rasterizes in-process; the
  audio types and `video/ogg` stay Celluloid's until the viewer grows
  an audio-only pane, because a claim traded for a no-preview card is
  a regression, not a flip. The floor under the claims is the shell
  action's libav configure, which grows the demuxer and decoder words
  the legacy encodings ride (`avi` demuxes; `mpeg4`, `vp8`, `vorbis`,
  `mp3` and `mjpeg` decode): a MimeType= line the image cannot honor
  is a lie with a UI. The kumaui pin moves to v0.3.0 in the same
  change: the claim, the pane, and the entry's own MimeType line are
  one build.

## v44.7.0 (2026-10-10)

- **The session answers its own privileged prompts.** kuma-shell registers
  as the polkit authentication agent (kumaui #65/#68): a prompt is the
  lock screen's shape (one centered card, exclusive keyboard, the
  ADR-0007 capture), the identity resolved from unix-user and unix-group,
  and the helper exchange riding polkit 127's socket-activated helper,
  whose per-connection sandbox replaces a permanent setuid binary.
  mate-polkit leaves the niri session (the package stays for the cosmic
  arm, whose only agent is the autostart-found mate one), and until the
  handoff the transition was two agents meeting polkitd's one-agent-per-
  session rule: the shell held the slot while mate's agent ran, and
  logged a warning every 5s saying so.

- **The launcher honors the show-in pair.** Every conforming launcher
  hides blueman-adapters outside XFCE and MATE; ours listed it, because
  the desktop-entry parser read NoDisplay and not OnlyShowIn/NotShowIn.
  The filter rides the shared load (launcher panel, dock, the per-app
  volume rows) with glib's exact semantics: case-sensitive comparison,
  the unset case shows, NoDisplay still wins outright, and `Hidden` joins
  the pair, the spec's "user deleted this entry" key the greeter's
  session list already honored.

- **The desktop's claims follow its surfaces.** The example declarations
  replace firefox, Loupe, Papers and Calculator with zen and the tools
  already on the image: zen is the browser (Calculator's arithmetic
  lives in the launcher's eval), Koguma opens the images it renders and
  the pdf, whose viewer counts pages with pdfinfo and rasters them with
  pdftocairo; `poppler-utils` joins the package list, which never
  carried it: Papers rendered in-process through libpoppler-glib, and
  every dev host hid the gap through the toolbox's copy. The baked
  defaults follow the claims: the http/https/html entries name zen, the
  image and pdf entries name Koguma (zen claims them all as browsers
  do, so the pins are the tie-breakers they were under firefox), and
  avif and svg+xml resolve unaided: Loupe's exit left zen their sole
  claimant, and Koguma's surface doesn't render them.

- **The terminal is kuma's own.** kitty leaves the image and kuma-term
  (kumaui's terminal, baked beside the shell and Koguma rather than
  packaged) takes the seat: niri's stock alacritty bind is seded onto
  it as before, and kuma-launch's verb runner resolves
  `kuma-term cosmic-term` and holds the desktop's verbs inside it. Its
  desktop entry and icon ride from the kumaui tree beside the binary,
  under the same validate-Exec-icon guard Koguma's entry answers to.
  kitty.conf (the one static theme file, build-validated by kitty's
  own loader) retires with it; the shell had stopped needing a
  terminal's config when the terminal became kuma's.

- **A lag-window freeworld can no longer poison the image.** Fedora pushed
  mesa 26.2.3 to the mirrors hours before rpmfusion's matching freeworld
  build, and every compose inside that window downgraded mesa to the older
  build, 26.0.3-4, whose LLVM 22.1 shader JIT kills SelectionDAG's type
  legalizer on the greeter's fragment shader: the greeter, or the shell
  behind it, died sig=11 at first draw, probabilistically (six runner
  boots lost to it in one afternoon while the morning's boots won, and the
  same image booted green on a real GPU all day). The core, pulled from a
  vgem-only mount namespace replicating the runner's DRM-less shape, named
  the stack: `gallivm_jit_function` under `llvmpipe_update_fs` under
  `lvp_execute_cmd_buffer` (kumaOS#36). The freeworld step now asks the
  candidate's version before installing: a build matching Fedora's mesa
  installs as before; a lag-window build is skipped with a loud note and
  the image composes alive: VA-API decode falls back to CPU, which is a
  regression of degree, where a greeter that cannot boot is a regression
  of kind. A metadata failure still fails the build rather than composing
  blind.

- **The image carries the full libav build.** kuma-files' video support
  (the previews and player riding the 44.7.0 kumaui pin) decodes
  in-process through libav, and Fedora's free build strips the codecs
  people actually hold (H.264, H.265, AAC), the same patent story the
  freeworld block answers one layer down at the VA-API driver. rpmfusion's
  `ffmpeg-libs` replaces the stripped libs under the same sonames (both
  sides on ffmpeg 8.1), so everything that linked the free build keeps
  working and H.264 decodes now. The swap carries no version chase:
  `ffmpeg-libs` pins nothing of Fedora's packages, so there is no lag
  window to guard.

- **The image's kumaui pin moves to `26af63c`.** The shell, greeter,
  Koguma and kuma-term the image bakes pick up the 0.2.0 work since
  the old pin: the app binaries answer `--version` and are stamped
  builds with an about page, Koguma gains a keybindings modal (and its
  Network section always shows), a markdown table with a multibyte
  cell no longer crashes the preview, and an app installed mid-session
  gets its icons now: the icon index re-walks on a miss and the dock
  rescans when a window matches nothing.

- **Chromium apps stop painting their own titlebars.** `prefer-no-csd`
  joins the image's niri config: niri draws no titlebars, so when an
  app like Spotify (CEF) answers the decoration request by supplying
  its own, the result was a hardcoded blue client-side bar on every
  window. Refusing the CSD offer leaves the frame to the compositor,
  which draws none.


## v44.6.0 (2026-10-09)

- **Color emoji paints in kuma's own renderers.** The shell, the greeter,
  Koguma and kuma-term rasterize glyphs through swash, which paints bitmap
  (CBDT/CBLC) emoji but cannot rasterize COLRv1, and Fedora's noto-emoji
  packaging switched to COLRv1 in April 2025, so the packaged color face
  drew every emoji as an empty box and the packaged `google-noto-emoji-fonts`
  has been monochrome since. No Fedora package ships the bitmap build any
  more, so the image vendors it: upstream Noto Color Emoji v2.048, pinned
  by hash in `assets/noto-emoji/` (license beside it, record in
  `assets/CREDITS.md`), baked at
  `/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf` on the niri arm
  beside the packaged faces, which stay for every renderer that is not
  swash-based: the kumaui font loader evicts letter-less faces it cannot
  pull a color bitmap from, so the two faces sort themselves out. A test
  pins the vendored bytes to their upstream sha256; the packaged faces
  ride the same set unchanged.

- **The image's kumaui pin moves to `76bf810`.** The shell, greeter and
  Koguma the image bakes pick up the kuma-term and shell work since the
  old pin: launched apps land in their own systemd scopes, and the dock
  menu coves toward the dock and rides the panel drawer chrome again.
  kuma-term itself is not baked: it installs user-side, beside the font
  it needs.

- **Koguma, kuma's own file manager, is the image's file manager,
  default and only.** The third kumaui binary rides the same road as
  the shell and the greeter: built at the pinned kumaui commit, staged
  beside the kuma binary, baked in at `/usr/bin/kuma-files`, with the
  desktop entry and icon shipped from the kumaui tree beside it, so
  the launcher lists it under its own name, keywords and all, and the
  mimeapps default hands it `inode/directory` outright. Thunar and its
  archive plugin leave the set in the same release, and the XFCE tail
  that rode in as their dependencies (exo, garcon, xfconf, tumbler,
  the libxfce pair, the panel straggler, ~32 MB installed) leaves
  with them. file-roller stays: it is Koguma's extract catch-all, the
  end of the ladder tar, unzip and the single-file decompressors
  cannot finish (7z/rar). The plan's original order (ship Koguma
  installed-not-default, ride it for a release, drop Thunar after)
  was collapsed by the owner's call, 2026-10-06: the ride runs on the
  drop, on the dev machine, with no net. The smoke launches Koguma in
  the guest through the session's own user manager and holds it to its
  activation socket: a shipped app that cannot launch is exactly the
  thing a smoke exists to catch, and a default that cannot launch is
  a desktop with no file manager at all.

- **Samba browsing arrives, and every gvfs mount gains a plain POSIX
  path.** `gvfs-smb` puts the samba backend in the image for the first
  time: any gvfs consumer can browse `smb://`. And `gvfs-fuse` puts
  the daemon that exposes every active gvfs mount as plain files under
  `/run/user/$UID/gvfs` into the composed image at last: a bare-metal
  install always pulled it in as a weak dependency, the composed image
  did not, so gvfs mounts existed without ever being reachable as
  files. Koguma (the file manager this release makes the default)
  browses every gvfs mount, samba and MTP alike, through those paths
  alone; the image's GIO-native consumers never needed the FUSE
  daemon, which is why the gap could hide until now.

- **A hardening floor, taken from secureblue's audited set and adapted
  to what kuma's gate can run.** Every image ships six new files:
  `/usr/lib/sysctl.d/70-kuma-hardening.conf` (the kernel's cheap
  answers to the exploit classes that start in userspace: ptrace
  restricted to your own descendants, kernel pointers gone from
  `/proc`, perf root-only, kexec disabled, SysRq off, coredumps to
  `/bin/false`, the TCP/ICMP set, and the rest),
  `/usr/lib/bootc/kargs.d/05-kuma-hardening.toml` (`init_on_free`,
  `page_alloc.shuffle`, `vsyscall=none`, `vdso32=0`,
  `module.sig_enforce`, `rd.shell=0`, `rd.emergency=halt`,
  `systemd.ssh_auto=no`, `random.trust_cpu=off`), a firewalld public
  zone that no longer serves `ssh` to the world, NTS-authenticated
  chrony (`time.cloudflare.com` and `nts.netnod.se` replacing the
  unsigned pool), stable-random Wi-Fi MACs per connection, and
  faillock at secureblue's numbers (50 failures, a day's lock) wired
  in through `authselect enable-feature`. The sysctl set subtracted
  everything the running kernel already defaults and everything with a
  price a desktop would feel (`io_uring_disabled` and
  `lockdown`/`nosmt` are named decisions that stay unmade), and the
  kargs set subtracted the three kargs the kernel's config already
  carries. The sshd story is the change's spine: the boot smoke and
  `kuma vm` reach the guest over ssh and the install lap reaches it
  with a password, so the unit stays enabled and the closure moves to
  the firewall, which is where the world's route in actually was. The
  public zone keeps a rich rule admitting ssh from 10.0.2.2 alone
  (qemu's user-net gateway, the address `kuma vm`'s 127.0.0.1 bind
  already assumes) and names its price in the zone description: a
  network numbered 10.0.2.0/24 would reach sshd, which is the cost of
  the test lane living in the shipped zone instead of a fixture. The
  boot smoke gained a hardening lap that asserts the sysctl values,
  the kargs on `/proc/cmdline`, the zone's shape from the running
  firewall, NTS sources, faillock's wiring, and the MAC conf: the
  floor's quiet regression reports itself, and the kargs merge through
  bootc's kargs.d gets its measurement on the next lap. What the user
  feels: `strace -p` and perf on host processes want root, ping goes
  unanswered, the router sees a new stable MAC per Wi-Fi network,
  SysRq is gone, the console before the LUKS prompt is quieter
  (`printk = 3 3 3 3`), and builds pay `init_on_free`'s few percent.
  And `authselect` is named in the composed base rather than riding in
  as pam's dependency, because the floor's flip is kuma's dependency
  to own.

- **`kuma-nostr export`: the backup that makes `destroy` survivable on
  purpose.** The daemon wraps the vault's key fresh under a passphrase
  the person chose and answers the `ncryptsec1` string the import
  surface already reads, so an imported nostr identity can be walked
  off the machine before `destroy`, a decommission, or a disk's last
  day. The fresh wrap is the point: the vault's stored passphrase is a
  random string carried beside the key it protects, and a backup whose
  secret lives on the disk being backed up away from is not a backup.
  The CLI asks for the passphrase twice at a terminal (once on a
  pipe), refuses weak ones through the same tested gate the
  independent-passphrase vault mode will inherit, writes the file 0600
  at creation and checked after, and never overwrites: a second
  export names the collision instead of silently replacing the older
  backup. The CLI still reads no keys: the passphrase rides the 0600
  loopback socket the import's secret rides in on, and the wrapping
  happens daemon-side against the in-memory key (a locked vault
  refuses). The docs gained the truth the code always had: the bunker's
  key is whichever road you took at setup (a generated key is
  disposable by design, an imported identity is not replaceable at all),
  and two stale claims that an imported identity never signs (a
  bunker comment, a nostr.md sentence) are corrected. The nostr-relay
  escrow from the issue's option list is declined: new infrastructure
  and a published backup's metadata signature for what a file and the
  `[backup]` restic repository already solve.

- **A blossom `delete` authorization asks, the way any deletion asks.**
  Kind 24242 rode the safe list whole: every blossom authorization
  signed unattended at Basic, blind to which verb the auth carried, and
  a delete authorization is a deletion wearing another kind. The
  policy layer now reads the auth's `t` tag (BUD-01's own field):
  `get`, `upload` and `list` keep riding Basic, `delete` prompts (the
  mute-list precedent, that a write which reshapes the user's content
  is the person's to answer), and so does an auth whose verb cannot be
  read. The ask card speaks blossom now: the summary names the act
  ("Delete blobs (blossom auth)") where the number used to. No new
  bunker surface was needed for Koguma's blossom pane: the standard
  NIP-46 `sign_event` already carries kind 24242, and the blossom
  server list is Koguma's own configuration, not the bunker's: an
  off-distro install holds its own list, so the bunker would fork the
  feature by hosting one (issues #27, #28).

- **The focus ring stays an outline: translucent windows show the
  wallpaper when focused.** niri's default renders the focused window's
  ring as a filled rectangle behind the window (its answer to
  arbitrarily shaped client-side borders), and a translucent surface
  composites over that fill, so a fully transparent kuma-term blended
  over a flat gray card instead of the wallpaper: pixel probes behind
  the focused terminal measured exactly the look block's active-color.
  The image's Kuma look window-rule now sets
  `draw-border-with-background false`, drawing the ring around the
  window instead, the conventional look everywhere else (issue #31).
  kuma-shell already writes a per-app copy of the rule into its
  local.kdl store for installs older than this image; the rules are
  additive and identical, so the shim is redundant here, not
  conflicting.

- **New installs land on the finished desktop: the shipped defaults are
  now the setup daily use converged on.** The compiled defaults were
  first-draft scaffolding (workspaces and window title on the bar,
  xterm's VGA primaries in the terminal, Koguma at 100% zoom) and a
  fresh machine opened onto them unchanged. The three surfaces now ship
  the owner's lived-in arrangement: the bar gains the apps launcher
  beside workspaces on the left, moves the clock to center, and fills
  the right cluster with tray, notifications, volume, internet and
  battery (the gear stays as the bar's fixed last element), at the
  shipped geometry (32px, two thirds, centered, xl radius, square top
  corners) with the wallpaper-derived theme on and the dock off (one
  setting away, first-run pins intact). kuma-term's built-in theme
  replaces the VGA fallback with the noctalia pastels, ANSI 16 and
  chrome both, so a box with no conf renders the shipped look, and the
  wallpaper palette still wins the chrome on kumaOS. Koguma opens at
  125% zoom with the inspector docked at the bottom. Nothing binds
  anyone: config.toml, the kuma-term conf, and the Koguma state file
  all still win over the defaults the moment they exist, so machines
  that have saved a preference keep theirs, and the change reaches only
  the boxes that never expressed one.

- **The fastfetch card reads like the distro's business card.** The
  bare module list (a stock fetch with the bear beside it) is
  replaced with a shaped one: keys in the shipped palette's periwinkle,
  usage bars on memory, disk and battery, the window manager shortened
  to WM, and the disk pinned to `/var`, because the bootc root is a
  read-only overlay that reported itself as a full disk. The wordmark
  under the bear went: the OS line beside her already says kumaOS. The
  bear stays, and now sits centered against the info block (fastfetch
  has no vertical centering, so the logo's top padding carries the
  arithmetic). The keys draw instead of spell: Font Awesome 6 glyphs,
  written as JSON `\u` escapes and resolved by the terminal's own
  fontconfig fallback into the fonts `fontawesome-fonts-all` already
  ships: no font package joins the image for a fetch line. Version and
  signer state left the card entirely: `kuma --version` answers in the
  CLI, the signer's state in `systemctl`, and a business card repeats
  neither.

## v44.5.0 (2026-10-05)

- **The image carries its OCI version, and bootloader-update stops
  failing on every boot.** bootc's install writes the installed
  image's OCI version into `/sysroot/.bootc-aleph.json`, and bootupd's
  reader requires it as a plain string (a null fails
  `bootloader-update.service` on every boot. Nothing in kuma's
  pipeline supplied one, so every image kuma has ever built installed
  with `"version": null` and the failed unit, invisible until the boot
  tier started grading failed units and blamed for a week on the
  Fedora float. The image now stamps
  `org.opencontainers.image.version` (the number alone, like
  os-release's), so installs record it and the unit stays clean.
  Existing machines: the failed unit clears on the next image
  install that carries the label.

- **The desktop appears ~5 seconds sooner after logging in.** greetd
  gives the greeter session 5 seconds to exit on its own after a
  successful login before it kills it, and the greeter session was
  `exec niri -- kuma-greeter`: a compositor that never exits when its
  child does. Every login paid the full patience window (measured: ~6 s
  between password accept and the user session starting). The greeter
  session is now a supervisor that runs niri in the background and exits
  the moment kuma-greeter quits, taking niri down with it in under a
  second; the session starts as soon as greetd sees the exit.
- **Doctor's nostr trust warning is one line, not one per app.** Three
  apps holding Trust graded three identical warnings; one warning now
  names the whole pile. Nothing about the grants changed, only how
  the doctor counts them.
- **`kuma clean` names what prune could not take.** A dangling image a
  container still holds is skipped by `podman image prune`, so the
  doctor warned "1 stranded build image" while `kuma clean` answered
  "Nothing to reclaim": both true, together a lie. Clean now says
  which container holds which image, so reclaiming it is one `podman
  rm` away.
- **The shell logs where its startup milliseconds go.** The startup
  path now logs each boot phase (entering gpui, app closure, session
  connected, settings loaded, surfaces up) with elapsed
  milliseconds, so a slow login can be priced from the journal
  (`journalctl --user -u kuma-shell -b | grep 'boot:'`) instead of
  guessed at. First warm login on the record prices the whole
  shell-side path at 16 ms: the blank-second cost lives in the
  handoff chain, not the shell.
- **The doctor's idle check asks the running shell, not the boot.**
  The check read the whole boot's journal for an idle-watcher
  failure, and success is silent, so a shell that exited mid-boot
  (a logout teardown, a crash `Restart=always` recovered) left its
  watcher's death on record, and every later check that boot graded
  the live shell by its predecessor's corpse. Found on motherbox the
  same day the boot-phase logs landed: a logout/login verification
  run failed the idle lock with a broken pipe from the pre-logout
  instance. The journal read is scoped to the unit's main PID now;
  nothing a reader does differently: a failure it reports is the
  running shell's own.

Entries land with the change they describe; the next tag takes this section
as its release notes. Say what changed and what a reader has to do
differently. Why it changed belongs in the commit that made it.

### Added

- **The login screen is kuma-greeter.** kumaUI's graphical greeter
  replaces tuigreet as the niri desktop's default: greetd now starts a
  minimal niri (`/usr/share/kumaos/greeter-niri.kdl`) hosting
  `/usr/bin/kuma-greeter`, built from the same kumaUI build as the
  shell. It shows the default wallpaper and theme (it cannot know the
  user before login) and takes free-text usernames; PAM goes through
  greetd unchanged. A `Restart=on-failure` drop-in brings greetd back
  in two seconds if the greeter ever dies, and the tuigreet line stays
  in `/etc/greetd/config.toml` as a comment: reverting is a comment
  swap from a TTY. Upgrades get all of it through the usual `/etc`
  merge: an unmodified `/etc/greetd/config.toml` takes the new default
  on upgrade, while a locally edited one keeps winning over the image
  (`kuma doctor` names it, and `sudo cp /usr/etc/greetd/config.toml
  /etc/greetd/config.toml` takes the flip by hand).

### Changed

- **Doctor's idle check knows about the settings.** The check still
  fails when the shell's idle watcher is down, but its text no longer
  claims the timeouts are compiled into the shell; they are the
  defaults, changed in the settings panel or
  `~/.config/kuma-shell/config.toml`'s `[idle]` keys, and the check now
  reads the same file: it reports the machine's actual timeouts rather
  than the defaults, and a deliberately disabled lock (`lock_timeout =
  0`) is graded as a choice rather than a failure.
- **The login handoff reads as a fade.** The gap between the greeter
  quitting and the shell's surfaces appearing was a void with niri's
  hotkey-overlay noise over it. The image's generated niri config now
  skips the overlay at startup and sedes the wallpaper into the
  layout background, so the handoff shows the wallpaper instead. Both
  tweaks are seeded into niri's default config behind grep-guarded
  anchors, so a niri update that moves them fails the build rather
  than silently dropping them.

## v44.4.0 (2026-10-04)

### Fixed

- **A locked session reported itself open.** The lock screen never set
  logind's `LockedHint`, so anything reading the session's state (and
  anything a future greeter would read) saw a session that claimed to
  be unlocked while the lock screen was up. The shell now sets the
  hint through the same logind path that drives the lock, on every
  trigger: `lock-session`, the idle timeout, and sleep.
- **The greeter refused a good password for half a minute after the
  sleep guard ended a session.** The guard terminates the session's
  scope, but the compositor and the shell are user units outside that
  scope: niri.service outlived its session by 28 seconds, and every
  password typed at the greeter in that window was answered by
  niri-session's own "A niri session is already running." check. The
  guard now stops `graphical-session.target` after the terminate
  (the same teardown niri-session performs) under a timeout, so a
  wedged stop cannot stall the sleep it runs under.
- **A laptop got its battery warning from every session it ever
  opened.** `kuma-battery-watch` is spawned by niri's
  `spawn-at-startup`, which re-runs whenever niri's config reloads,
  and a session's end never reaches the loop it starts, so each
  reload and each re-login added another copy, all polling and all
  notifying. Four copies were alive on one machine. The script now
  takes an flock in the user's runtime directory and a second copy
  exits silently: one watcher per account, whichever started first.
- **The mic key muted the speakers.** The image's `XF86AudioMicMute` bind
  spawned `kuma-shell msg mute`, and `mute` is the sink's verb (an alias
  of `volume-mute`): pressing it toggled the output mute, the microphone
  never changed, and the OSD faithfully showed a Volume card. The bind now
  spawns `mic-mute`, whose request targets `@DEFAULT_AUDIO_SOURCE@` with
  the optimistic flip and rollback the other mute keys already use, so
  the OSD raises a Microphone card. The verb needs this cycle's shell,
  so the fix and the shell ride the same image: switching to it is the
  fix. A machine already running a shell that carries the verb can hold
  the key over in `~/.config/niri/local.kdl` (included last; an
  included binds node merges over the image's, per key):

  ```kdl
  XF86AudioMicMute { spawn "kuma-shell" "msg" "mic-mute"; }
  ```

### Added

- **The desktop is kuma-shell, and it locks on idle.** The shell's
  idle contract is the swayidle line kuma has run since before
  noctalia, compiled in rather than configured: lock after 15 minutes
  of stillness, power the monitors off a minute later, and lock when
  the machine is about to sleep. Idleness is the compositor's to say
  (ext-idle-notify-v1), so a video playing or a download's progress bar
  counts as the activity it is, which an input-polling blanker cannot
  see. All three clauses land in the same lock path logind's `Lock`
  signal drives: one lock screen, one password field, one PAM chain,
  whichever of the three triggers fires. The timeouts are
  `~/.config/kuma-shell/config.toml`'s `[idle]` keys (`lock_timeout`,
  `screen_off_timeout`, `lock_before_suspend`; a 0 disables a clause).
  Hand-edited keys apply at the next shell start, same as kitty's; the
  running shell re-mints its watcher when the settings change under
  it, so a future settings panel gets live-apply for free.

- **The Nostr Signer is the shell's own panel.** The approval face the
  nostr layer shipped as a noctalia plugin is native now, and arrives
  with the shell: the bar's shield glyph counts pending asks, the
  panel (Mod+Ctrl+N, or a `nostrconnect://` link clicked anywhere)
  carries ask cards with Approve / Deny and an hour's remember, the
  app list with its levels and revoke and delete, the activity log
  newest-first, and the Pair pane with the vault's gates. Two things
  the plugin could not do are in: avatars on ask cards and the app
  list (fetched over https, cached in your state directory, an
  identicon when an app has none), and copy-to-clipboard pairing:
  the fresh URI lands in the clipboard with a mint-and-copy button
  instead of a QR code to scan with the device you are holding.

- **`Mod+S` opens the shell's settings panel.** The panel existed behind
  the bar's gear icon only, with a debug env var as the only other road.
  It now answers `kuma-shell msg settings` (toggle semantics: the same
  press closes it), and the image ships the keybind, named on the hotkey
  overlay like the record and screenshot binds. The key works against a
  shell that carries the verb, so it and the shell above ride the same
  image.

### Changed

- **The desktop shell is kuma-shell.** noctalia 5.2.0 leaves the image
  and the shell built from the kumaui tree takes its place: one
  process for the bar, notifications, wallpaper, idle, lock, control
  centre and the Nostr Signer, supervised by `kuma-shell.service` as
  before, with the binary staged into the build context beside kuma
  the way the nostr binaries ride. The keybinds follow: `Mod+D` opens
  the shell's launcher, the media and brightness keys go through its
  msg interface (the same sysmon the bar's widgets read, so key and
  widget cannot disagree), and `Super+Alt+L` targets logind
  (`loginctl lock-session`), which is the same road the idle timeout
  and sleep take, so the one lock screen answers all of them.
  `Mod+Ctrl+N` opens the Nostr Signer, and the `nostrconnect://`
  scheme handler lands in it with the offer. Two binds left and did
  not come back: `Mod+Ctrl+V` (clipboard history) and `Mod+Ctrl+W`
  (wallpaper) opened panels the shell does not have, and a bind that
  advertises a dead panel is worse than no bind; the shell's control
  centre and the Nostr Signer are new work away, not part of the
  switch. The kitty palette is static now (chosen once, shipped in
  the image) because the wallpaper-derived render died with noctalia.
  `kuma doctor` follows the shell: the environ check grades the cursor
  pair the unit must hand it, the idle check grades the watcher's own
  journal line instead of a config's promises, and the shell-config
  drift check is gone: the image's policy is in the binary, so there
  is no baked config for a machine to drift from. The sleep guard
  checks the process by name and no longer pings a session bus the
  shell never owned. Install note: the release's `kuma-shell` binary
  must sit beside `kuma` when building an image, exactly like the
  nostr binaries.

### Added

- **The lock screen authenticates under its own name.** The image
  ships `/etc/pam.d/kuma-lock`, the locker-shaped stack (auth riding
  `system-auth`, account auto-permitting) that makes the first entry
  of the desktop shell's `kuma-lock` → swaylock → vlock chain real
  instead of borrowing kbd's vlock file. No password or session
  modules, on purpose: the shell never opens a PAM session, and
  keeping pam_unix out of the account phase keeps its setuid journal
  noise out of every unlock. Unlock attempts are named `kuma-lock` in
  the journal, and nothing to do differently either way:
  `loginctl unlock-session` stays the backdoor.

- **The activity log persists, and the panel reads it.** What was
  asked, by whom, and how it went now survives daemon restarts
  (`log.json` beside the pairings, capped at the last 500 entries),
  and `kuma-nostr log` reads it. The panel grows an Activity tab
  where the same entries render newest-first, named by app and time.
- **A retried ask joins the first.** A client that retries the same
  request while the person is reading no longer stacks a pile of
  identical prompts: the retry joins the first card, the card counts
  it ("asked 3× · Sign a note"), and one answer serves every waiter,
  each through its own response id.

- **Asks and pairings speak the client's name, in Signet's words.**
  The pairing record's name is the client's own handshake metadata:
  the spec's optional connect fields (perms, name, image) ride the
  `bunker://` flow now exactly as they ride `nostrconnect://`, read
  as display hints and never as authorization, with an off-spec
  client's metadata blob at the third position recognized by its
  brace. An app that stays anonymous shows as a pubkey fragment, and
  the panel's avatar fetch is https-only with an identicon fallback.
  The paired-apps list reads like Signet's: two lines of fact per
  app: name, level badge, paired/how many asks/last used; a
  tap opens the app's own view where the acts (level, revoke, delete)
  live, because a list is not a control panel.
- **Ask prompts read like decisions.** A signature ask says what the
  event would do in words ("Sign a note", "Send DM", "Update relay
  list") with the kind and its name, the content whole, and a
  sensitive-action cue on the kinds that change identity, spend
  privacy or carry weight. The strict event parse that turned every
  odd-shaped event into "sign an unreadable event" is retired: the
  kind is read leniently, sensitivity fails open into "ask", and an
  event that truly cannot be read shows itself instead of a
  verdict-shaped shrug.

- **`kuma-nostr delete <app>` removes a paired app outright.** The
  record and its standing answers go, the live session goes with them,
  and a freshly minted URI pairs the same app again: no un-revoke,
  because deletion forgot rather than banned. Revoke stays the ban:
  the tombstone an app cannot cross until `unrevoke`. The panel offers
  both (trash deletes, shield revokes) on live and revoked cards
  alike.

- **The nostr layer.** A declaration with `[nostr]` enabled turns on a
  bunker: `kuma-nostrd`, a daemon holding a nostr signing key in your
  login keyring and answering paired apps over the relays; `kuma-nostr`,
  the CLI (`setup`, `generate`, `import`, `unlock`, `lock`, `touch`,
  `status`, `bunker --qr`, `connect`, `prompts`, `approve`, `deny`,
  `apps`, `revoke`, `unrevoke`, `level`, `rotate`, `destroy`); and the
  face in the shell: the bar glyph that counts pending asks and the
  approval panel behind it (see the Nostr Signer entry above, which is
  where that face lives now). A freshly paired app can ask for
  everything and signs nothing until a person answers; relaxing an app
  to Basic signs only the kinds an explicit safe list vouches for
  (notes, reposts, reactions, long-form, the everyday social surface),
  and every kind it does not name asks, the decrypts, NIP-04
  encryption, and NIP-44's general-purpose encryption riding like an
  everyday sign; Trust signs everything and `kuma doctor` grades it
  Warn by name. An approved ask can be remembered for an hour at most,
  and an unanswered one times out after five minutes: the app gets its
  refusal, and the log records the expiry. The pairings survive daemon
  restarts and lock/unlock cycles; a prompt approved is a prompt that
  executes in its window, not one that waited a week. Nothing to do
  differently unless the layer is wanted (absent or off, the image
  ships none of it), and a toggle never destroys anything: the key
  lives in your keyring, user state no image update touches, so a
  disable is reversible. The release carries the layer's two binaries
  beside kuma, because a nostr-enabled image stages them from beside
  the running binary: install them to the same place when the layer is
  wanted. The trust model is written down in SECURITY.md.

- **The full NIP-46 method surface.** A paired app can ask the bunker
  to `nip04_encrypt`, `nip04_decrypt`, `nip44_encrypt`, or
  `nip44_decrypt` for a third party; ask which relays it answers on
  (`switch_relays`); and end its own pairing (`logout`: the goodbye
  removes the record, the session, and the standing grants, and cannot
  reach any other app).

- **Both pairing flows.** `bunker://` (the daemon mints the URI, the
  app connects) and `nostrconnect://` (the client's own invite,
  pasted into `kuma-nostr connect <uri>` or the panel, whose paste is
  the approval: the handshake goes out on the client's own relays and
  the URI's secret echoes back as the result the client validates
  against spoofing. Every pairing URI carries a one-time secret, and
  the connect that uses it burns it: a URI pairs one app once, and a
  second connect with the same secret is refused; `kuma-nostr bunker`
  mints a fresh URI per call, and `rotate` still invalidates every
  outstanding secret at a stroke. The client's name and its requested
  permissions ride the pairing record as display hints, never
  authorization; every URI refusal names itself (a missing secret, no
  relay, a plaintext relay to a non-loopback host).

- **Revocation is a state.** `revoke` tombstones the pairing: the
  app's connect is refused whatever it carries, the tombstone survives
  restarts, and `unrevoke` clears it; the way back in is still a
  freshly minted URI, because the app's original secret burned at its
  first connect. The pairing is the bond: a known app's own reconnect
  re-verifies by identity, so a client that restarted itself needs no
  fresh URI.

- **The bunker refuses replays and sheds over-budget apps.** A relay
  redelivering its kind-24133 backlog changes nothing: an event id is
  answered at most once per window, a request implausibly old or
  future-dated drops, and one travelling backwards in its sender's own
  time drops with it. A token bucket per sender (ten a second
  refilling, thirty of burst headroom) sheds over-budget requests
  with no response, recording the shed in the activity log, so one app
  cannot spend the shared relays for every other.

- **An answer travels the road its p-tag names.** Each relay road is
  its own queue, and an answer goes to the declared set plus whichever
  app's relays its p-tag names: a nostrconnect handshake travels only
  its URI's relays. Revoking an app tears its relay roads down; one
  app's relay going down never touches the others'.

- **The inactivity switch.** Opt-in: the declaration's
  `inactivity_lock_secs` (or `kuma-nostrd --inactivity-lock-secs`)
  locks the vault (the same lock the panel's verb runs) after that
  long with no unlock and no keep-alive (`kuma-nostr touch` resets it
  without unlocking). The floor is one hour, 0 or absent is off, and
  off is the default: the desktop daemon's posture is the PAM-open
  keyring, and a switch on by default would lock the bunker while the
  person is away. The unit's exec line carries the flag when armed,
  and `kuma doctor` grades the armed state in words a person reads.

- **A local relay, and the tailnet mode.** Opt-in
  (`[nostr.relay] enable = true`): a relay on the machine itself
  (`nip46-relay`, ported from the Go original and carrying only kind
  24133/24135 traffic, in-memory, evicted after ten minutes, bound to
  loopback. When enabled, the daemon's relay list is local first, the
  declared fallbacks after, and declaring relays never removes the
  local one; the default declaration runs the bunker on the public
  relay alone, which is what makes a fresh install pairable from
  anywhere with nothing configured. When the declaration runs
  `tailscaled.service`, a converge script exposes the local relay to
  the tailnet under the machine's ts.net name: the relay is then
  reachable by a paired phone with no third party at all. Absent
  tailscale nothing is refused: the bunker is local-only, and doctor
  says so.

### Fixed

- **The bunker survives a sleep.** A relay connection that died while
  the machine was suspended stayed dead forever: the socket sat
  ESTABLISHED, the read timed out on the beat and nothing probed the
  wire, so after waking the daemon was deaf: your phone's asks
  answered by nobody until the next reboot, the status surfaces told
  nothing. The road now pings a quiet wire every thirty seconds and
  walks off after three pings with no answer, landing in the backoff
  that reconnects it; worst case a minute and a half of silence
  before the bunker is reachable again.
- **The nostr panel answers while it is open.** An ask arriving while
  you are reading the panel now shows up in it: the panel polls while
  open (the frame tick, asked for on open and given back on close)
  instead of refreshing only on open and on its own acts, which is
  why the bar's ask count moved and the panel's list did not.
- **A failed panel act says so.** A verb the CLI cannot land (a dead
  socket, a daemon refusal) now surfaces its error instead of
  repainting in silence, which is what once made a working revoke
  look broken.
- **`bunker --json` prints the document again.** It printed the bare
  URI, which no JSON parser can read: the panel's Copy fresh URI
  decoded `nil`, copied nothing, and the clipboard kept whatever was
  there before. Every verb's `--json` now prints the same shape, the
  one `docs/agents.md` always promised (`uri` in the document), and
  the button answers when a mint refuses or returns malformed.

### Changed

- **The system calls itself kumaOS.** The display name (os-release `NAME`
  and `PRETTY_NAME`, so the GRUB menu, fastfetch, and `hostnamectl` all
  follow), the login greeter's greeting, the fedora-release shim, and the
  fastfetch wordmark say kumaOS; the default hostname for new installs is
  `kumaos`. The binary, the crate, `ID=kuma`, and every machine-facing
  identifier stay `kuma`, and existing machines keep whatever hostname they
  already have. The repository is `Letdown2491/kumaos`; GitHub redirects the
  old address, and the cosign identity regexp in SECURITY.md moves with it:
  verifications of releases tagged after the rename must use the new path.

## v44.3.0 (2026-09-27)

### Fixed

- **A `kuma vm` disk no longer carries the install's dead blocks.** The
  install script trimmed the filesystem before throwing anything away:
  the store subvolume holding the image blobs and tmp's staged copies
  were still allocated at trim time, and deleting them afterwards frees
  space without discarding any, so the `qemu-img convert` that makes
  the qcow2 copied up to two gigabytes of nothing into the artifact.
  The trim now runs in the cleanup trap, after the store subvolume and
  tmp are gone and while the filesystem can still hear it; the ordering
  that keeps the mapper closing after the unmounts is pinned by test.
  Nothing a reader does changes, and the disk a machine boots from is
  byte-for-byte the same system; the qcow2 is just smaller.

- **An unparseable declaration can no longer quote a secret line back.**
  The toml crate's parse errors point at the mistake by quoting the line
  they span, and a `password_hash` with one wrong character in it is
  exactly such a line. That error text is the string kuma builds to be
  pasted: `kuma --json` carries it as the config fact and the edit
  affordance carries it as the reason, so the probe keeps the position
  and the verdict and drops the quoting, and `kuma check`'s
  not-a-crypt-hash message names the key instead of echoing the value.
  `doctor --report` already redacted; now everything that pastes does.

- **A credential file the readers would disagree about is refused in
  full.** The refusal list covered `$`, backticks, quotes and backslashes
  in values, but a line that merely *changes under trim* slipped past it:
  a `RESTIC_PASSWORD` saved by a Windows editor arrives with a trailing
  `\r`, the shell reader keeps that byte and the env-file reader does
  not, and the two log into the repository with different passwords. The
  check reads the raw text now and refuses any line whose trimmed form
  differs (CRLF endings, leading whitespace, a space before the `=`,
  trailing spaces on the value), naming the key either way. `kuma
  backup`, `kuma install --restore` and `kuma doctor` all run the same
  check; a file that was fine stays fine, and one that came off a stick
  through Windows says what is wrong with it instead of failing at the
  far end.

- **The restore suggestion survives a paste.** `kuma backup --restore`'s
  dry run names the command that performs the write, and it interpolated
  the path bare, so `/var/home/me/My Files/x` pasted as two arguments.
  The path is shell-quoted in the suggestion, in the JSON document and
  in the prose alike, the way `kuma capture` already quotes its own.

### Changed

- **Boot convergence stops where the declaration ends.** The units that
  converge flatpaks and brew at boot also updated every application on
  the machine and pruned unused runtimes (unscoped, ungated, on every
  boot, so a laptop on a metered connection paid a Flathub visit every
  morning to learn nothing had changed. Boot now answers the
  declaration's question only: what is named gets installed, what kuma
  installed and the declaration dropped is removed, and a machine that
  already matches its file runs nothing at all: no process, no vendor,
  no network. Keeping applications current, declared or ad-hoc, is the
  daily timer's job behind the battery-and-metered gate 44.1.0 added,
  which is where the docs already put it. `kuma sync` starts the boot
  unit and converges without updating. What to do differently: only if
  you relied on reboots to update applications you installed yourself:
  then the daily timer does what it was always for, or `flatpak update`
  by hand does it now.

- **Converged boots stop remounting /boot for nothing.** On every boot,
  `kuma-boot-health-sync` remounted /boot read-write, grepped two files,
  and remounted it back, including on the converged path where it
  writes nothing, which after the first boot is every boot. The greps
  run on the read-only mount now, and the remount happens only on the
  paths that write. Nothing to do differently; the boot journal is two
  lines quieter.

- **`kuma iso --live` stops re-downloading the tools' metadata.** The
  assembly container installed squashfs-tools and xorriso from a cold
  dnf cache on every build; a named volume now carries that cache
  between builds, the same pattern the compose's package cache already
  uses. Second and later builds on one machine skip most of the wait.

- **`kuma install` refuses a disk that belongs to a volume elsewhere.**
  The preflight asked whether anything on the disk is mounted, which an
  LVM physical volume and a raid member need not be: their other members
  sit on other disks, and wiping one of them breaks a VG or an array
  that may hold the only copy of something. One more lsblk asks what
  filesystem types the device tree carries, and `LVM2_member` or
  `linux_raid_member` anywhere in it is an objection named in the
  refusal, before the plan prints and before a password is asked. An
  unopened LUKS container is deliberately not objected to (reinstalling
  over an old kuma machine is the ordinary case, and its container
  endangers only itself).

## v44.2.0 (2026-09-26)

### Changed

- **`kuma vm` disks are built by kuma's own installer, and boot a btrfs
  root.** The disk half of `kuma vm` stopped handing the image to the
  frozen bootc-image-builder container (archived upstream 2026-06-18) and
  instead installs it the way `kuma install` installs a machine: the same
  partition layout, the same script, against a sparse raw file reached
  through a loop device, converted to qcow2 at the same
  `qcow2/disk.qcow2` path as before. Nothing to do differently: the
  verb, its flags and the output location are unchanged. What a reader
  gets: a VM disk that is laid out like the machine `kuma install` writes
  instead of an ext4 image, so the daily boot checks exercise the same
  snapshot, subvolume and converger paths real machines run; and the
  last load-bearing use of the frozen container is gone from disk builds
  (its pinned image still builds the deprecated `kuma iso` default, which
  flips to `--live` in 45.0.0). The convenience account on the console is
  unchanged: name and password `kuma`, wheel, and still trusts the
  host's ssh key, now delivered through the account file the first-boot
  converger reads rather than a bib blueprint.

### Deprecated

- **`kuma iso` without `--live`.** The legacy Anaconda media it builds is
  the last job of the frozen bootc-image-builder container, strangers
  download the live ISO instead (it is what releases attach), and
  Anaconda's manual partitioning buys nothing against kuma's fixed
  three-partition model. It keeps working all through 44.x, warning in
  its output; the default flips to `--live` in 45.0.0. What to use
  instead: `kuma iso --live`. The one real trade-off: a live install
  pulls the image over the network by design; an offline installer
  would be a new flag, not this default.

## v44.1.0 (2026-09-25)

### Added

- **An install records its own provenance on the machine.** Every install
  (`kuma install` from a host or live media, and a `kuma vm` disk, which
  installs by the same path) writes `/var/lib/kuma/install.json` beside
  the account and hostname: which kuma ran the install, when, from what
  media, the declaration it was driven from (hashed), the base digest the
  lock had resolved, and the image that landed. bootc records its own
  facts at the same root; this is the kuma half of the story, and the two
  answer different questions. `kuma doctor` says it back as an
  informational check, and stays silent on machines that have no record
  (every machine updated into this release is one, and absence is
  ambiguous, so nothing is graded on it.
- **The daily convergence timer waits for power and a real connection.**
  The timer that carries flatpak and brew installs fired on a sleeping
  laptop's catch-up whether the machine was on battery or paying by the
  megabyte on a metered connection; its run now passes a gate that reads
  the battery's own sysfs files and NetworkManager's `Metered` property
  (the same toggle the GNOME settings pause honours, so niri and COSMIC
  machines get it for free) and waits below 20% battery. A skipped run
  is a decision the machine reports, not a failure: the day's timer
  stays green, nothing installs, and `kuma doctor` says how many runs
  were skipped and why. Nothing to do differently, and the gate belongs
  to the timer only: converging at boot is the promise, and `kuma sync`
  always runs when asked.

- **`kuma doctor` grades a niri config that shadows the image's.** niri
  takes `~/.config/niri/config.kdl` instead of `/etc/niri/config.kdl`
  rather than merging, so one copied file unpins every bind, startup
  service and window rule the image ships, and the copy goes stale the
  moment an image update rewrites the config it was copied from
  (measured on a machine whose media keys still spawned the binary from
  before the last rename, where doctor had nothing to say while the keys
  did nothing. The check reads each account's shadow only to resolve the
  absolute paths its binds spawn: one naming a program the image does
  not ship is a Fail that names it, a shadow whose every spawn resolves
  is a Warn, and a machine running the image's config is Ok. Bare-name
  spawns and `spawn-sh` lines are deliberately unreadable from doctor
  (its PATH is not the session's), so the check misses those rather than
  cry wolf about keys that work. The fix it suggests moves the copy
  aside, which is enough because the image's config ends with an include
  of the account's `local.kdl`: the machine's own deltas survive.

### Changed

- **A machine that said nothing about weather stops calling weather
  vendors.** The shell's baked config now ships `[weather] enabled =
  false`, `[location] auto_locate = false` and `[plugins] auto_update =
  "none"`: a machine whose person never mentioned weather still
  geolocated itself by IP, called api.open-meteo.com on every login and
  retried every thirty seconds while the network was still coming up,
  and git-fetched two plugin repositories from github.com at startup
  (eight warnings in the first minute of a fresh offline session,
  measured). This is the same argument the community-template setting
  already makes, applied to the shell's other startup calls: a desktop
  that works offline should not call a vendor to render nothing, and an
  image-declared desktop does not auto-run third-party git repos without
  being asked. Everything disabled here is one settings toggle away per
  machine, and a machine that turns weather on is right to. The build's
  merged-export assert carries the two new values. One limit, the same
  everywhere else in kuma: a machine whose own settings file already
  pins these keys keeps what it pinned, and the image does not reach
  past it. Nothing a reader has to do changes; the weather and location
  warnings leave the journal of a machine that never asked for them.

### Fixed

- **The volume and brightness keys draw the OSD again.** The binds used
  to spawn a `kuma-osd` script that adjusted with `wpctl` and
  `brightnessctl`, on a comment's claim that the shell watched the
  changes and drew its own OSD from a `[osd.kinds]` config key, and no
  noctalia has ever had the key or the watcher. Nothing called the OSD,
  so for the whole life of that script the keys adjusted silently, and
  the visible half of a volume key was missing. The binds go through the
  shell's own `msg` interface now: `noctalia msg volume-up` and friends
  adjust and draw in one step, `kuma-osd` leaves the image, and the
  mute and mic-mute keys ride the same interface. Nothing a reader has
  to do changes; a machine that updates sees the OSD on the next
  keypress.

- **The nightly's S3 stopped being MinIO, and the wake-race recovery
  can finally recover.** Two nightly failures, three nights running,
  neither from a change on main. First, MinIO locked its community
  registries: quay, docker.io and ghcr answer unauthorized on every
  tag and digest now, measured, so the dead-disk stage's S3 is Garage,
  pinned by digest (the v2.4.1 multi-arch index), with the fixture
  staging the layout, bucket and key itself and the generated key
  becoming what the guest signs with. Second, the suspend-then-hibernate
  recovery shipped in 44.0.1 could never have fired: it keys on the
  guest reporting zero hibernation images after a wake, but it read that
  count through a retry that judges by exit code, and `grep -c` answers
  zero by printing 0 and exiting 1, so the honest zero burned the whole
  retry budget, came back empty, and every lost race landed on the fail
  line instead. The zero is a successful answer now; a lost ssh still
  retries. Nothing a reader has to do changes; the nightly is where both
  are answered.

## v44.0.1 (2026-09-22)

### Fixed

- **The installer and qcow2 builds no longer pull a `:latest` that
  cannot move.** `kuma iso` and `kuma vm` run bootc-image-builder from
  `quay.io/centos-bootc/bootc-image-builder:latest`, whose repository
  was archived on 2026-06-18 and merged into osbuild/image-builder: the
  tag answers pulls but has been frozen at that date ever since, and a
  frozen tag on a frozen repo is still a moving pin: one push over it
  and every later build silently takes whatever arrived. The image is
  pinned by digest now (the multi-arch index, verified 2026-09-22), so
  the bytes kuma builds against cannot change without a change to kuma.
  The successor repository carries the same container and the same
  `anaconda-iso` type forward; migrating to it is the follow-up, and
  the rebase research records it. Nothing a reader has to do changes.

- **The keyring assert survives Fedora's PAM stacks moving.** The
  build-time check that a desktop's greeter stack still calls
  `pam_gnome_keyring` grepped `/etc/pam.d/<greeter>` only, which is
  where Fedora 44 ships those files, and Fedora 45 moves them to
  `/usr/lib/pam.d`, where the assert would fail every desktop build
  during the next base rebase. The assert now greps both directories
  and is satisfied by either, which on today's images is the same
  answer it has always given: Fedora 45's own stacks still call the
  module (verified against the beta payloads), so the check tightens
  nothing and loosens nothing. Nothing a reader has to do changes.

- **The nightly hibernate fixture no longer loses the wake-alarm race, or
  ten minutes to it.** The suspend-then-hibernate cycle can wake on the
  alarm with the guest's clock a fraction of a second behind the
  hibernate deadline, and systemd (never contradicted, with no battery
  to consult) takes the wake for a manual one and returns without
  hibernating. The cycle retried that once, and from 2026-09-16 the race
  lost both attempts on five nights in seven, each red night spending
  ten minutes in two 300s waits for a poweroff the machine had already
  declined to schedule, while the plain hibernate cycle passed on its
  first attempt every night. The cycle now watches the guest console for
  the wake, and when the unit returns without hibernating it hibernates
  the machine directly, over the same manager path the plain cycle uses:
  the poweroff, the image-on-disk check, and the same-boot resume
  assertions are unchanged. What is no longer asserted is that systemd's
  own classification of the wake agrees with the clock, which is the
  thing the fixture gets wrong and the hardware it models does not. A
  hung sleep still fails, now within a minute of the wake instead of at
  the ceiling, and a wake that ends in the guest resetting itself still
  retries the cycle on a boot the run can hold to. Nothing a reader has
  to do changes; CI minutes change by about ten a red night.

## v44.0.0 (2026-09-08)

### Fixed

- **Strings that reach a shell arrive as one word.** `vm --apply` pasted
  the image tag into a host `sh -c` line and into the guest's root
  `sh -c` unquoted, and `update --check` built its dnf cache paths from
  `$HOME` the same way: a tag or a home directory carrying a quote or a
  space spelled command execution where an argument was meant. All three
  now quote through state's `shell_quote`, and the guest's switch takes
  the tag as `"$1"` rather than as text inside the script. Doctor's
  deployment-stamp heal quotes the image id it writes for the same
  reason. Nothing a reader has to do changes.

- **A `--json` verb that fails after printing its own document now ends
  in one document, not two.** `doctor --json` on a machine with a failed
  check printed its findings document and then the central
  `{"ok": false, "error": …}` failure document after it, and
  `kuma check --json` on an invalid declaration did the same: stdout was
  two JSON documents back to back, which no caller can parse: the
  cross-version job's first sight of an upgraded machine failed on
  exactly that, reading a doctor answer that was neither document. Both
  verbs now end in the one document, with `ok` carrying the verdict and
  `error` naming the failure; the summary still rides stderr and the
  exit stays non-zero. An agent reading either verb gains an `ok` key
  and changes nothing else.

- **Rebuilding no longer poisons the dnf cache.** A cached copy of the
  RPM Fusion release RPM corrupted on any build that found one: librepo
  appended the re-download beside the cached bytes, dnf5 refused the
  result ("not a rpm") and then never re-downloaded it, so every build
  through a shared cache mount after a successful one failed at the mesa
  step: `kuma update`, and the CI image job on the same cache. The mesa
  step clears the commandline cache before the URL install now, at the
  cost of re-downloading 11.5 KiB per build. Nothing a reader has to do
  changes.
- `kuma install` no longer dies inside its own one-layer build when
  root's podman storage has only ever loaded the image (a fresh CI
  runner, mostly). The sync that hands the image to root's store now
  materializes its layer directories, where the first COPY used to fail
  inside an overlay mount ("no such file or directory"). Nothing a
  reader has to do changes.

### Changed

- **Release binaries are smaller, release builds a little slower.**
  `[profile.release]` now builds with thin LTO over one codegen unit and
  strips the symbol table. The binary is baked into every image kuma
  builds and is what cargo-binstall fetches, so its size is image and
  download size; the cost is minutes of release-build time nobody pays
  but the publishing workflow. Nothing a reader has to do changes.

## v0.21.0 (2026-09-04)

### Added

- **The contract, and the version scheme it speaks.** docs/contract.md
  states what kuma 44.0 promises, what later releases may add, and what
  44.0 declines to do, with the reasons. Every 0.x release was an alpha or
  a beta; from the next release the major version names the Fedora base a
  release builds on (44.x tracks Fedora 44, 45.x will track Fedora 45),
  and the major is not a promise boundary: the promises carry through
  every release, and one that ends a promise announces itself beforehand
  through deprecations. README links the contract and SECURITY.md names it
  as the other half of the statement. SECURITY.md also now says what
  happens to the image signing key: what losing it costs, how rotation
  reaches machines while the old key is still held, and why a compromised
  key has no in-band path. Its Not-yet list now states what is actually
  unsigned, an image built from your own declaration and the base, rather
  than all of it. Nothing a reader has to do changes.
- Fedora 46 through 51 bases are named Ephraim, Grizzly, Helarctos, Iorek,
  Jambavan and Kodiak, so the bear no longer waits on a kuma release after
  a Fedora one. Nothing a reader has to do changes.

### Fixed

- **Every `--json` verb now ends machine-readably, whatever the answer.**
  `snapshot` and `backup` answered through hand-built documents that
  predated the response contract, and four of the six were missing keys
  every agent reads first: `backup --restore --json` carried neither `ok`
  nor `actions`, the init documents and `snapshot --json` carried one but
  not the other. All six now go through the one response interface, so
  `ok` and `actions` cannot be forgotten, and a restore preview names the
  command that applies it. The read verbs, which manage their own
  documents, used to fail with empty stdout; a failure in `--json` mode
  is now the same `{"ok": false, "error": …}` document the mutating verbs
  print. agents.md lists hibernate among the mutating verbs, which it
  always was.
- **`kuma hibernate --json` no longer calls a healthy swapfile unusable
  when run without root.** The file's offset lives behind one privileged
  call, and a declined sudo graded identically to a file the kernel would
  refuse: on a machine whose 15G swapfile was present, active and
  correct, the dry run answered `{"ok": false}`. Whether the kernel
  accepts the file is the kernel's own answer, and `/proc/swaps` is
  world-readable, so the unprivileged run now reports the repair it can
  see, with the file's size read from the kernel's table and the one
  thing it could not check named in its warnings. The privileged run is
  unchanged.
- `sync --json`'s "nothing to converge" answer now carries
  `baked_declaration_behind` and the same shape as every other sync
  answer: an agent reading the surface could rely on it everywhere
  except exactly the machine that had nothing to do.
- **The staged working directory is no longer widened to every local
  account for the length of a run.** Every privileged verb stages its
  script and the files it reads into a fresh 0700 tempdir, and until
  now the first root-run chmod'd the whole directory `a+rX`: the
  scripts, the install Containerfile, the fstab, readable by every
  local account from the first run until the verb ended. Nothing that
  reads them needs it, because root reads through a 0700 directory
  without help. The widen is gone, and with it the machinery that
  existed to keep it from touching a credential. A credential is still
  0600 from the moment it exists, and two guards keep it that way: a
  plain file cannot be staged over a credential's name, and a
  credential staged over an existing file is forced back to 0600
  rather than inheriting the wider mode.
- **`kuma doctor` no longer grades the desktop's own settings as a
  warning.** The shell config check compared what the desktop is
  running against what the image baked, and everything it can find
  comes from the shell's state file, the one thing that can make the
  two differ, so a person who customized once carried a warning for
  the life of the machine. The check still names the keys and the
  exporter that answers for them; it grades ok now, because a
  personalization is not a diagnosis. The state file is a full
  snapshot, so a kuma release that changes the image's default for a
  key it covers does not reach a machine whose state file predates it:
  this check is where that difference is named, and the shell's own
  settings are the way to accept a new default. The state file wins
  over the image's config exactly as before.
- `kuma doctor`'s shell config line now reads "the desktop runs 1 of the
  image's settings differently", which is correct at one key and scopes the
  claim to the keys the image sets: the rest of a person's desktop
  settings were never the image's to report. The state-file sentence and
  the compare action's description are one clause shorter each. Nothing a
  reader has to do changes.

## v0.20.0 (2026-08-31)

### Fixed

- **`kuma vm`'s disks carry the declaration's shell again when kuma runs
  inside a distrobox.** The one podman call in `vm` that spawned a private
  process did not escape the container kuma itself runs in, so inside one
  it never found the tag it was asked about, and every failure of that
  call is silent by design, so the fallback read as "no shell" and
  nothing could tell. It goes through the same escape every other podman
  call takes, which is where it always should have been.
- **A name capture cannot declare is refused when it is named, before
  it is echoed anywhere.** `kuma capture` narrows to names you type,
  and its dry run repeats those names inside the suggested command,
  the one action in the JSON document an agent is invited to run. A
  name the declaration could never hold, one carrying shell
  metacharacters for instance, rode into that suggestion as itself
  and was refused only later, by the write it would have broken. The
  names now pass the same alphabet the two lists capture writes
  enforce, before anything runs.
- The widen that opens a staged directory to root pruned its
  credentials with a `-path` pattern, and a glob pattern is what that
  is: a `*`, `?` or `[` in the path to a credential (TMPDIR is yours
  to set) would not match the file it named, the prune would miss, and
  the password hash or restore secret would be widened world-readable
  for the length of the run. The pattern is now the escaped literal
  path, and a test runs the real `find` against a directory named to
  try it.

### Changed

- **`kuma capture --json`'s dry run says `"dry_run": true`**, like every
  other gated verb's. It shipped without the field since the verb was
  born, so an agent reading the document had to infer a preview from
  `"written": false`. The document is otherwise unchanged.
- `kuma switch` and `kuma rollback` dry runs print the command they
  preview in the same `→` form every other dry run uses, rather than
  leaving it implicit in the prose.
- `kuma diff` no longer runs `brew list` to see what is installed: the
  Cellar directory says the same thing, and reading it saves the spawn
  on every run. The bare `kuma` probe already read it that way.

## v0.19.0 (2026-08-30)

### Added

- **`kuma install` can name the sizes it used to decide for you.**
  `--esp 1G` and `--boot 4G` set how big the EFI system partition and
  `/boot` are, and the interview asks for both with the defaults shown,
  so a person who does not care presses enter twice. The shape does not
  move: still three partitions, the root still takes what is left, and
  encryption still changes what the root holds rather than the disk. A
  size below what its partition is for is refused with the reason rather
  than a number (256M for the ESP, 1G for `/boot`), and the swapfile
  questions are measured against what the named sizes left over, so a
  disk that fits the defaults can be too small for what was asked, and
  the refusal says so with the arithmetic. The dry run prints the
  resolved sizes in its layout, the JSON surface carries them the same
  way, and the command it hands over keeps the flags it was given.
  Naming nothing changes nothing: the defaults are the sizes every kuma
  machine has been installed with so far.

## v0.18.0 (2026-08-27)

### Added

- **A machine with a swapfile closes its lid into suspend-then-hibernate.**
  Hibernate stops being something only a menu can ask for: `kuma install
  --swap` and `kuma hibernate` now also point the lid at
  suspend-then-hibernate, so a laptop asleep in a bag hibernates before
  the battery dies instead of draining out. On battery nothing times it:
  the machine hibernates on the firmware's own low-battery alarm, which
  knows the battery better than any setting could. Takes effect on the
  reboot the resume kernel arguments already demand; `kuma hibernate
  --off` takes it away with the rest. `kuma doctor` grades the lid
  beside hibernate: a machine that can hibernate but whose lid only
  suspends fails, and a lid setting with no swapfile behind it warns.

- **A hung desktop shell no longer suspends into an unlocked session.**
  The boot-time guard already ended a session whose shell had died; a
  shell that hangs rather than exits passed it, because a process
  existing is not a process locking. The guard now asks the shell, over
  the session bus it owns from its first moment, and ends the session
  when nothing answers twice: the machine sleeps showing a greeter
  either way, but only one of them was showing your work.

- **Every machine boots under a splash, and an encrypted one asks for its
  passphrase through it.** plymouth is base layer now, with a vendored
  spinner theme (spinner_alt, GPL-3.0, credited in `assets/CREDITS.md`):
  desktop boots show a spinner instead of boot text, and the LUKS prompt
  draws as a themed prompt with bullets instead of dracut's bare question.
  Nothing to configure, and a machine that declares no desktop keeps its
  textual boot. The image builds its initramfs with plymouth in it during
  `kuma build`, so the splash arrives with the rebuild, not with the
  machine's next kernel update.

### Fixed

- **The live ISO carries its kernel and initramfs once, not twice, and
  fits a release asset again.** Both files shipped in two places: inside
  the squashfs that becomes the live root, and under `images/pxeboot`,
  which is the copy the boot actually loads. The boot splash grew the
  initramfs by 156 MB (a splash needs a framebuffer, so dracut packs
  every GPU driver's firmware into it), and the doubled copy took the
  ISO from 1.80 GB to 2.11 GB, over the 1.9 GB budget for a GitHub
  release asset, failing the `iso` job. The in-squashfs copies were
  never read: a live boot loads the pxeboot pair, and installing pulls
  its image from a registry. `kuma iso` now excludes both from the
  squashfs; the ISO lands near 1.85 GB. Nothing for a reader to do.

## v0.17.0 (2026-08-22)

### Fixed

- **A credential file is no longer executed as root.** `kuma install
  --restore` writes a repository password to
  `/var/lib/kuma/secrets/restore.env`, and the first-boot restore used to
  read it with a shell, which runs whatever is on the right-hand side. A
  value like `$(...)` executed as root before anybody logged in. Both that
  unit and `kuma backup` now parse the file instead. **If your repository
  password contains a `$`, a backtick, a quote or a backslash, kuma will
  now refuse it by name**, because those characters meant different things
  to different readers of the same file. A repository created before this
  release was encrypted with the expanded value, so change its password
  with `restic passwd` before rewriting the file.

- **`kuma doctor` no longer reports a working swapfile as missing.** The
  hibernate check reads the swapfile through `sudo`, and a declined or
  unpromptable `sudo` graded the same as a broken file. It now says it
  could not ask. This was invisible in a terminal, where `sudo` prompts,
  and reliable for anything reading `doctor --json`.

- **Nothing suspends into an unlocked session.** The desktop shell owns
  idle lock, the lock keybind and lock-before-suspend, and it used to be
  started in a way that could not restart it. It now runs supervised, and
  a machine whose shell is gone ends the session rather than sleeping with
  the desktop on screen. A shell that hangs rather than exits is still not
  covered.

- **The desktop locks on idle again.** Every kuma niri machine has shipped
  an idle lock at 15 minutes and screen-off at 16 that never armed: the
  shell needs each idle behavior to name an `action`, and kuma set only a
  timeout, so both were dropped at startup. The config validated, `noctalia
  config export merged` showed both timeouts, and the machine never locked.
  It says so once in the journal (`idle behavior 'lock' ignored: needs an
  action`), which is where this was found. Rebuild and reboot to arm it; if
  you have set idle behaviors of your own in
  `~/.local/state/noctalia/settings.toml`, check each one names an action.
  **`kuma doctor` grades this now**, from the shell's journal, since that is
  the only place a refused behavior is reported.

- **A mounted disk image is refused again.** `kuma install --disk
  <file>` claimed to check whether the image was already mounted and could
  not: `lsblk` refuses a file path. It resolves the loop device now.

- **The install no longer widens your password hash.** For two process
  spawns, the account hash and the backup password were readable by every
  local account on the machine.

### Changed

- **`kuma doctor` says when your desktop is running something other than
  what the image set.** Settings you change in the shell are yours and the
  image will not overwrite them, but kuma cannot read that file, so
  `kuma diff` never mentioned it. Doctor now names the keys and points at
  `noctalia config export merged`.

- **`kuma doctor` fails a desktop whose shell is drawing its own defaults.**
  The shell reads kuma's config only because the service that starts it hands
  over the path, and one that comes up without it has a different bar, no
  palette taken from the wallpaper, and a first-run wizard. Doctor reads the
  running process rather than any file, because every file on such a machine
  still says the right thing.

- **`kuma build` is about four seconds faster.** It deleted the image it
  replaced by sweeping the whole store; it deletes that one image now.

- **SECURITY.md says that `sshd` is enabled on every image and that the
  firewall lets it through**, which means the account's password answers a
  prompt on port 22. That was true before and undocumented. Turn it off
  with `[services] disable = ["sshd.service"]` if you do not want it.

- **The examples added Trayscale, and the niri example removed
  TextEditor.** A machine rebuilt from an updated example gains
  Trayscale, and a niri one loses TextEditor, because convergence
  removes what it installed. Keep TextEditor by naming it in your own
  declaration.

## v0.16.0 (2026-08-22)

### Added

- **kuma's own verbs are in your launcher.** Eight entries: edit the
  declaration, show drift, review proposals, system health, check for updates,
  rebuild, roll back, snapshots. Type `kuma` into whatever launcher the session
  shipped and they come back. They are ordinary `.desktop` files, so there is
  no plugin to install and nothing to configure, and they are on the COSMIC
  desktop as well as the niri one.

  Each opens a terminal window and holds it open after the verb exits, so
  output you were meant to read is still there. Press enter to close it.

- **The niri desktop is one shell instead of eight programs.** Noctalia draws
  the bar, notifications, wallpaper, OSDs, idle, lock screen, night light and a
  control centre that owns wifi, bluetooth, audio and brightness. waybar, mako,
  fuzzel, wob, swaybg, swayidle, swaylock and wlsunset are gone from the image,
  along with `kuma menu` and the icon theme built for it.

  `Mod+D` opens the shell's launcher, which lists your applications and kuma's
  verbs together, `Mod+Ctrl+V` opens clipboard history and `Mod+Ctrl+W` the
  wallpaper picker; `Mod+Shift+/` lists every bind. Wifi and bluetooth are in
  the control centre rather than in a GTK window from another desktop, and its
  header holds lock, log out, suspend, reboot and shut down.

  Kuma configures it from the image: its own bar layout and fonts, its
  wallpaper, no first-login welcome screen, and two things noctalia ships
  **disabled** that would have been regressions to inherit, locking on idle
  and night light.

- **`kuma menu` is gone.** Everything it offered that was kuma's is in your
  launcher as a desktop entry, on COSMIC as well as niri, which the menu never
  reached. Everything it offered that was a device setting belongs to the
  shell's control centre. `kuma clean` removes the launch-count cache it left
  in your home.

- **`kuma edit`** opens the declaration this machine is actually using, in
  `$EDITOR` and otherwise nano, vim or vi. `kuma edit --print` prints the path
  it resolved without opening anything, which is the answer to "which kuma.toml
  am I editing" when a `./kuma.toml` in the current directory is outranking
  `~/.config/kuma/kuma.toml`.

### Changed

- **The desktop follows one palette.** On the niri desktop, kitty and GTK3
  applications now take their colours from the palette noctalia is showing, on
  every change and again at login. That palette comes from the wallpaper by
  default, so changing the wallpaper changes the terminal, thunar, pavucontrol
  and nm-connection-editor with it; switch the shell to a built-in palette and
  they follow that instead. The image ships `adw-gtk3-theme` and GTK3
  applications now use it rather than Adwaita.

  This includes the terminal's sixteen ANSI colours. A palette generated from a
  wallpaper maps all of them into one hue family, so a diff's `+` and `-` come
  out as tints of the same colour; a palette picked by name keeps real hues.
  The generated colours arrive as `~/.config/kitty/themes/noctalia.conf` and
  `~/.config/gtk-3.0/noctalia.css`: delete them and their include lines to keep
  the image's fixed palette.

### Fixed

- **A VM disk logs you into the shell its image declares.** `kuma vm` gave its
  convenience account a bash login whatever `[system].shell` said, so a
  declaration reading `shell = "fish"` produced a VM that handed back bash.
  `kuma install` already honored it. Rebuild the disk to pick it up.

- **niri's Important Hotkeys overlay says what the keys do.** The binds kuma
  splices into the session carried no titles, so the overlay that opens on
  first login named them by their command lines, one of which was an entire
  `sh -c` pipeline. The media keys are hidden from it now and the rest are
  named. `Super+Alt+S` is gone with them: it toggled a screen reader this
  image has never shipped, and a key that does nothing is worse than no key
  at all when the thing it claims to start is a screen reader.

### Known limits

- **Kuma cannot see the settings you change from the desktop.** The shell
  writes them to `~/.local/state/noctalia/settings.toml`, which wins over the
  config kuma bakes into the image and which the image will never overwrite.
  Nothing in kuma reads that file, so `kuma diff` will say a machine matches
  its declaration while the desktop is visibly running something else.
  `noctalia config export merged` is what shows which settings are in effect.

- **GTK4 applications do not follow the palette**, which on a kuma machine
  mostly means flatpaks. libadwaita ignores a user stylesheet that redefines
  its palette, so they keep their own dark theme while the terminal and every
  GTK3 application move.

## v0.15.0 (2026-08-21)

Swap was always zram, which is memory, so a kuma machine could sleep but never
hibernate. It can now put a swapfile on the disk, point the kernel at it, and
say plainly when the machine will refuse.

### Added

- **Kuma machines can hibernate.** Every machine's swap was zram, which is
  memory, so there was never anywhere to write a hibernate image. Kuma can now
  make a swapfile on the root disk and set the `resume=` and `resume_offset=`
  kernel arguments that resume from it.

- **`kuma install` asks**, after the encryption question, and creates the file
  before it pulls the image. Off unless you say yes. `--swap 16G` answers early
  and `--swap none` declines without being asked. On a disk you chose not to
  encrypt, the install plan says that hibernating writes the contents of memory
  to it in the clear.

- **`kuma hibernate`** does the same on a machine that is already running, so
  this needs no reinstall. It defaults to the size of memory, prints what it
  would do, and changes nothing without `--yes`. `--off --yes` removes the
  swapfile, its fstab lines and the kernel arguments. The kernel arguments take
  effect on the next boot.

  The file is never resized in place: growing it would move it on the disk, and
  the kernel would then resume from the wrong place. Change the size by turning
  it off and on again.

- **`kuma doctor` grades it**, and grades the part that fails silently. If the
  swapfile and the kernel arguments disagree, a hibernated machine boots fresh
  and the session is gone with nothing logged. Doctor compares the two and says
  so. Running `kuma hibernate --yes` on a machine that already has a usable
  swapfile repairs exactly that, leaving the file where it is. Machines with no
  swapfile are not graded, because they promise nothing.

- **Secure Boot machines are told the truth.** A kernel that booted with Secure
  Boot on runs locked down, and a locked-down kernel refuses to hibernate. Kuma
  can still make the swapfile and set the kernel arguments correctly, and the
  machine still will not do it. `kuma install` and `kuma hibernate` say so
  before you spend the disk on it, and `kuma doctor` warns rather than reporting
  a machine ready that never was. If you want hibernate on such a machine, turn
  Secure Boot off in firmware; otherwise `kuma hibernate --off --yes` takes the
  space back.

- **The swapfile is labelled for SELinux.** `systemd-sleep` can only read a
  file typed `swapfile_t`, and the policy's own default for a file under `/var`
  is `var_t`, which it cannot read. A machine with the wrong label has a
  correct swapfile, correct kernel arguments and active swap, and fails at the
  moment you ask it to hibernate. There are two labels to get right, not one:
  the file, and the directory `systemd-sleep` has to search to reach it. Kuma
  images declare that path a swapfile and relabel both at boot, and
  `kuma doctor` grades both.

### Known limits

- **Hibernate does not work under Secure Boot**, and that is the kernel's
  decision rather than kuma's. See above: everything kuma sets up is correct and
  the kernel still refuses. Turning Secure Boot off in firmware is the only way
  to have both.
- **Proven in a virtual machine, not on your hardware.** A gate installs a
  machine, hibernates it, boots it again and asks three questions the answer to
  "did it come up" cannot answer: the kernel's own `boot_id`, a marker in
  tmpfs, and whether uptime continued. All three say the same session came
  back. What that cannot cover is your machine. Lid-close behaviour, firmware
  that mishandles S4, and drivers that do not survive a suspend vary by
  hardware, and none of them are things kuma can test for you.
- **Hibernating over ssh is refused**, and not by kuma. `systemctl hibernate`
  asks logind, which gates it on polkit, whose policy wants an active session;
  an ssh login is not one and there is no agent to answer the prompt. Hibernate
  from the desktop, where your session is active.

## v0.14.0 (2026-08-20)

A declaration describes a system; it never described your files. `[backup]`
copies them somewhere else, and `kuma install --restore` puts a machine back.

### Added

- **`[backup]`** copies what `[snapshots]` keeps to a restic repository, on a
  timer, reading from a snapshot so nothing changes mid-copy. Requires
  `[snapshots].enable`; `kuma check` says so rather than the unit failing at
  3am.

- **The credential is named, not held.** `secret = "backup"` points at
  `/var/lib/kuma/secrets/backup.env`, mode 0600, which you create. A
  declaration is committed and baked world-readable, so it is the wrong place
  for a password; a repository address containing one is refused. Recovering a
  machine therefore needs two things: this file and that credential.

- **`network_connections`** carries `/etc/NetworkManager/system-connections`,
  and is **off by default**. Those files hold a passphrase per network and
  nothing else can recreate them, so `kuma doctor` names which way it is set.

- **`kuma backup`**: bare reports without touching the network, `--init` seeds
  the first copy, `--list` asks the repository, `--restore` brings a path back
  after a dry run.

- **`kuma install --restore <file>`** rebuilds a machine from the repository.
  One file carries the address and its credentials. The restore runs at first
  boot, after `/var/home` becomes a subvolume; if the repository is
  unreachable that boot, the next one tries again.

- **`kuma doctor` grades backups** on a stamp only a run that copied something
  writes, so a machine that has quietly stopped is visible. Staleness follows
  your declared interval. It also grades the credential's mode.

### Changed

- Retention applies every copy; pruning runs weekly, because pruning repacks
  and moves far more data than forgetting a snapshot does.
- `kuma check` on a valid declaration now names the next command, and its JSON
  carries `actions` either way.
- `kuma init` no longer pins `system.base`, so a first declaration composes its
  own base like every published image.
- `doctor`'s dangling-enablement check reports as `enablement` rather than
  `units`, which the failed-unit check already used.
- `kuma switch` pipes the image into root storage instead of staging 1.5 GB
  through a temp file, and `doctor` runs its podman probes concurrently.

### Fixed

- **`kuma install --restore` left the repository credential world-readable**
  for the length of an install.
- `kuma install --json` emitted no JSON on failure and printed progress into
  the document.
- `backup.repo` reached generated shell without validation.
- `kuma install --groups` was unvalidated where a declaration's groups are.
- `kuma-brew-setup` wrote as root into a directory tree a normal account owns;
  it refuses a prefix it does not own.
- A live session no longer arms kuma's timers or converges Flatpak
  permissions.
- `[system.ca_certificates]`, added in 0.13, was documented nowhere.


## v0.13.0 (2026-08-20)

State that survives every rebuild, that the declaration could not express and
nothing on the machine would report. This closes the biggest of it and draws
the line around the rest.

### Added

- **`[overrides]`** declares Flatpak permissions, per app and per scope.
  Convergence is **per key, not per file**: kuma sets the keys you declare,
  removes the keys it set that you stopped declaring, and leaves every other
  line alone, so Flatseal stays usable and this file stays the record. The
  shape is Flatpak's own override file rather than `flatpak override`'s
  flags, and `flatpak override --show` round-trips into it. Applied at boot
  and by `kuma sync`, never on the daily timer, because a permission changing
  under a running app is indistinguishable from a bug.

- **`[system.ca_certificates]`** declares certificate authorities to trust,
  keyed by the name each gets on disk, with the certificate inline: a
  declaration pointing at a path elsewhere is not one file. A private key
  there is refused, since it would be baked world-readable into every image.

- `kuma doctor` reports a unit that is enabled with no unit file, and
  `kuma add --flatpak` refuses an id Flathub does not list.

### Changed

- `kuma sync` says which declaration it converged to, so a machine converging
  to the image's baked lists rather than the file in your hand says so.
- `kuma add`, `kuma remove` and `kuma capture` no longer claim flatpak and
  brew changes apply immediately when they do not.

### Fixed

- A declared `system.timezone` produced exactly one file and nothing graded
  it, because it arrives as a symlink rather than a copy or a redirect.


## v0.12.0 (2026-08-19)

Claims that were true and unchecked became commands that pass or fail, after a
converger stopped converging on the day 0.11.0 shipped and only a person
reading a journal could tell.

### Added

- **`kuma menu`**, bound to `Mod+D` on niri: applications, connect,
  declaration, system, notifications, power, drawn by the launcher kuma
  already ships. It lists applications itself rather than opening a second
  launcher, honouring the desktop entry spec (`NoDisplay`, `TryExec`,
  `Hidden`, `OnlyShowIn`, `NotShowIn`, `Terminal`, field codes, shadowing),
  and orders by launch count. Opening a group narrows what is shown, never
  what typing can reach.

  `kuma menu --list` prints the rows instead of drawing them, for ssh, a VM
  with no session, or working out why a row is missing.

  The build repaints the icons the menu names into `/usr/share/icons/kuma`,
  because Adwaita's symbolic icons hardcode a near-black fill that is
  invisible on kuma's launcher background.

- Suspend, reboot and power off are reachable from the menu, and
  `NetworkManager-tui` ships on niri as what it offers for network settings.
- `kuma doctor` reports an override pointing at nothing, and a machine that
  has stopped converging rather than only one whose last run failed.
- AppImages run without a declaration naming anything.

### Fixed

- Every example declaration this project has shipped is tested against the
  current schema, so an old file keeps working.
- Every command the docs tell you to run is checked against the real CLI, and
  every verb is named somewhere a person reads.
- A keybinding that spawns a kuma verb names one that exists.
- Publishing an image runs the checks that install and boot it.
- One app's broken download no longer fails Flatpak convergence forever.
- `kuma sync` recovers a converger that spent its start limit, and `kuma
  doctor` quotes what a failed one actually said.
- **The boot menu names the version it boots.** Entries had been naming the
  version that previously held the slot.


## v0.11.0 (2026-08-18)

The media is a download. v0.10.0 built the ISO in CI and booted it on every
push to prove it could, and left attaching it to a release switched off until
that job had a history rather than a first day; it has one, so a release now
carries the thing you write to a USB stick. The walkthrough leads with it,
because "describe a machine, build an image, then make your own media" was the
order a project with nothing to download had to teach.

One thing the release also fixes is the assertion that guards v0.10.0's
signature policy, which could not see the policy going missing.

### Added

- Releases carry the live ISO. A tag builds it, boots it, signs it with
  Sigstore like every other release asset, and attaches it to the release that
  already exists, so downloading kuma and installing kuma are the same page.
  Booting it is not a formality: the same script CI runs starts the ISO under
  UEFI and asks the live session whether it reached a desktop, so the file on
  the release page is one that came up rather than one that built. This was
  wired in v0.10.0 and left off, waiting on the job that builds it having a
  run history rather than on a tag being its first real exercise; ci.yml has
  built and booted the ISO on every push to main and on a daily cron since,
  and went green before this was turned on.

### Fixed

- The install-and-boot smoke tests could not see a missing signature policy.
  They asserted that `kuma doctor` reports nothing graded `fail`, and the three
  ways this control goes missing are all graded `warn`: no policy file, one
  that will not parse, or one that does not name kuma's repository. Only a
  policy naming a key it does not have, or one with nowhere to look for
  signatures, was ever `fail`. So the scan saw the half-broken states and was
  blind to the absent one, which is the likeliest of the three and the one an
  `/etc` merge can cause. An installed machine now has to grade `signatures`
  as `ok`, which is the requirement rather than "not fail" because every image
  writes the policy, the key and the registries.d entry unconditionally. The
  cross-version job reports whether upgrading brings the policy to a machine
  installed before it existed, and fails only if an upgrade takes it away.

### Changed

- The getting-started walkthrough leads with installing a machine rather than
  building an image. It was ordered "build an image, then build media" because
  media was something you had to make yourself, and it said so; with media on
  the release page the front door is download, boot, install, and describing
  your own machine is what you do next rather than what you do first. The
  builder's path is unchanged and still there, one step later.

## v0.10.0 (2026-08-17)

The release that makes kuma installable by somebody who is not its author: a
download link becomes a booted machine, with no clone and no toolchain.

### Added

- **CI builds the live ISO, boots it, and keeps it as an artifact**, with a
  size guard below GitHub's 2 GB asset cap. Until now the media a stranger
  downloads was built by hand on one laptop.
- **Every image refuses an unsigned kuma update.** Images carry kuma's public
  key and a `policy.json` naming it, and `kuma doctor` grades that the machine
  actually requires a signature.
- **`kuma doctor --report`** prints what to attach to a bug report: findings,
  version, booted digest, and the declaration with secrets redacted.
- Fedora 45 bases are named Callisto.

### Changed

- A machine says which kuma built it: `PRETTY_NAME` is `Kuma <version>
  (<bear>)`, rewritten even when no bear matches the base.
- `update` and `update --check` report `fedora_release` in one shape, and
  `kuma update` says when it is about to change your Fedora release.
- The live ISO's boot menu carries a serial console.
- Both Font Awesome generations are installed and listed in waybar's font
  stack.
- `SECURITY.md` names the two package sources a desktop brings in beyond
  Fedora's own, and the README says kuma has only been booted on AMD
  graphics.
- The walkthrough describes installing from published media rather than from
  a clone.


## v0.9.0 (2026-08-16)

CI boots and installs what it builds, so a release no longer depends on
somebody booting it by hand.

### Added

- **The boot and install stages run in CI**, on every committed example.
  `scripts/smoke.sh --published <image>` installs an image kuma published and
  boots the disk it wrote; `--upgrade-to <new>` installs an older release and
  moves it forward; `--encrypted` installs a LUKS disk and unlocks it at the
  console.
- The boot checks ask the machine to grade itself with `kuma doctor --json`,
  and no unit named `kuma-*` may be failed.
- The disk under test gets `console=ttyS0`, so a machine that never boots
  still leaves evidence.

### Fixed

- **`kuma-home-subvol` and `firewalld` no longer race for `/var/home`.** The
  converger runs in an early slot instead of ordering itself against a list of
  units, and it now says why it declined rather than exiting silently.
- `kuma install` no longer refuses a disk for want of a tool that is present.
- The bar showed bluetooth twice, and two session services had two launch
  paths each.


## v0.8.1 (2026-08-16)

The snapshot timer takes a snapshot.

### Fixed

- The snapshot script asks `findmnt` which filesystem holds the target
  rather than what is mounted exactly at it. A btrfs subvolume does not
  have to be a mount point, and on a machine kuma installs `/var/home` is
  one nested inside the deployment's `/var`: the bare form printed
  nothing, so the script decided the target was not btrfs and exited 0
  having taken nothing, while `kuma doctor`, which has always asked with
  `-T`, said the target was fine. This was the second half of the same
  bug as the missing subvolume, and it survived fixing the first: an
  install from the v0.8.0 image gets a proper subvolume and still took no
  snapshot until this.

## v0.8.0 (2026-08-15)

Disk encryption, and the install path a stranger takes.

### Added

- **`kuma install --encrypt`** makes the root a LUKS volume. The passphrase is
  asked for on a terminal, read from stdin, and never appears in a flag, a
  file, or the process list. Nothing keeps a copy: a lost passphrase is a lost
  disk.
- `kuma doctor` says whether the root is encrypted.
- `kuma install` says when the image it is installing declares an account of
  its own, and defaults to the image its installer media was built from.
- Bare `kuma` says `converging` while a sync unit is running, rather than
  reporting drift against a machine that is mid-convergence.
- `scripts/smoke.sh --install` writes a real encrypted disk and verifies it.

### Fixed

- **Every image gives `/var/home` a btrfs subvolume on first boot**, without
  which `[snapshots]` silently took nothing on machines kuma installed.
- `kuma doctor` grades `kuma-user-sync` on installed machines, where the
  account is created rather than declared.
- `kuma clean` reclaims what `kuma iso --live` leaves behind.


## v0.7.0 (2026-08-15)

Installing became something a live session can actually do.

### Added

- `[system].shell` declares the login shell accounts get, separately from
  `[user].shell`, so shareable media can carry it.
- `kuma install` partitions the disk itself, takes a file as a target for
  building disk images, refuses a disk under 16G before asking anything, and
  refuses a `localhost/` image as an update source. `--update-from` installs
  one image while tracking another.
- A live session offers `kuma install` as its one affordance.
- The composed base ships `ncurses`.


## v0.6.0 (2026-08-14)

`kuma install`, and the media to run it from.

### Added

- **`kuma install`** installs kuma onto a disk. With no `--disk` it lists what
  it found and asks; `--image` defaults to the published image. Whole-disk and
  destructive: `bootc install to-disk` owns the layout.

  It asks for an account and a hostname, since a published image can declare
  neither, and writes the answers to `/var/lib/kuma/user`, which bootc fills
  from the image once at install and never touches again. Without `--yes` it
  describes what it will ask for rather than asking.

- **`kuma iso --live`** builds installer media in which the image is its own
  live root. Media for trying kuma, not yet for installing from. The live
  session runs SELinux permissive.

- The composed base ships firmware for Intel wifi and SOF audio.


## v0.5.0 (2026-08-13)

The machine notices when its own bytes went stale. Taking a new kernel is
still something you ask for.

### Behavior

- `kuma update --check` reports every package that has moved, for a composed
  base. It asks dnf which installed packages have a newer version in the repos
  and which of those carry security advisories, then prints them worst first
  with a `20 moved, 16 with security advisories (5 important, 11 moderate)`
  summary. Seconds, and it builds nothing. Previously a composed base had no
  cheap question at all and the check could only say so. A declared base still
  reports whether its tag moved, because a rebuild layers rather than upgrades
  and its packages are not in play.
- The check asks the running machine when there is one, so it does not care
  whether kuma arrived by ISO, `kuma switch`, or a rebase, and needs no image
  in podman storage. A host that is not a kuma machine is asked about the image
  it builds instead. The output names which of the two answered.
- Repo metadata for that check is cached under `~/.cache/kuma/dnf`, about
  140MB. The first run fills it and takes roughly half a minute; later runs
  re-check freshness and answer in a few seconds. Nothing needs root: the
  default dnf state directory would have, and a check that prompts for a
  password is a check nobody runs.
- `kuma doctor` reports how old the booted image is and warns past 30 days,
  which on Fedora means at least one kernel you did not take. Nothing applies
  an update on a schedule: an image update replaces the whole OS and lands on
  the next boot, so it stays a decision. A machine with a newer deployment
  already staged is told to reboot rather than warned twice.
- Bare `kuma` reports when an image was built by a different kuma than the one
  running. Images record their builder in the `io.kuma.builder` label, and an
  image without the label counts as different, so this fires on machines built
  before it existed. Previously a machine whose declaration had not moved read
  as `in-sync` no matter how old the binary that built its image was.

### Fixed

- Anaconda writes a `/` line into `/etc/fstab` describing the root as the
  filesystem it installed onto. On a bootc machine the root is a composefs
  overlay, so `systemd-remount-fs` failed on every boot of an ISO-installed
  machine. Images now carry `kuma-fstab-sync`, which comments that line out
  when the kernel reports the root as an overlay and does nothing otherwise. A
  machine installed today fails the unit once and is clean on every boot after.
  `kuma doctor` no longer excuses the failure once the cause is gone.

## v0.4.0 (2026-08-09)

A machine can run kuma, and its disks are built on ext4.

### Behavior

- Every image ships `/usr/bin/kuma`: the binary that built it, copied in rather
  than downloaded. A machine installed from a 0.3.0 image had the baked
  declaration, the convergence units, and the helpers, but nothing to run them,
  so `kuma update --yes` on an ISO-installed machine was a documented promise
  with no binary behind it.
- `kuma vm` disks are built on ext4 rather than xfs. A disk from 0.4.0 is a
  different filesystem than one from 0.3.0. Nothing migrates and nothing needs
  to, since `kuma vm --rebuild` makes the new one.
- Images name `sshd.service` rather than inheriting it from Fedora's preset.
  Behavior is unchanged, since sshd was already enabled on every kuma machine.
  What changes is that `services.disable` can turn it off, and an upstream
  preset change can no longer quietly alter what a kuma machine exposes.
- The example declarations dropped LibreOffice, Bazaar, and org.gnome.Firmware,
  and are renamed to `niri.toml`, `cosmic.toml`, and `minimal.toml`. Rebuilding
  from an updated example takes those three flatpaks back off the machine,
  because convergence removes what it installed. Add one back with
  `kuma add --flatpak`.

### Fixed

- One `kuma vm` build left udisks2 mounts holding a loop device open, and every
  later build from the same declaration then failed on a duplicate filesystem
  UUID, forty lines into an osbuild traceback that named neither the loop
  device nor the mount. ext4 permits duplicate UUIDs, so the collision can no
  longer fail a build, and `kuma vm` names any stale mounts it finds along with
  the commands that clear them.
- `kuma vm` on a host with no ssh key built a VM reachable only by password.
  It generates an ed25519 throwaway into the VM output directory instead, and
  reuses one already sitting there rather than locking out disks beside it. The
  launch message now names the key that will actually work.
- An ISO built from the shipped example installed a machine nobody could log
  into: declaring a `[user]` removes Anaconda's create-a-user screen, and with
  no password hash the account was created locked. The examples no longer
  declare a user, which makes them directly usable as shareable media.

## v0.3.0 (2026-08-08)

The download URL was still serving convergence that let packages rot.

### Behavior

- Convergence updates everything on the machine, not just what the declaration
  names. Both syncs previously upgraded only the declared list, so an
  undeclared flatpak, a brew cask, or a runtime no declared app demanded was
  never updated by anything, on a machine running convergence daily. `brew
  upgrade` and `flatpak update --system` now run without an argument list.
  This takes no authority kuma did not have: membership still comes from the
  declaration, removal still reaches only what convergence installed, and
  `flatpak mask` and `brew pin` still hold a package where it is.

  v0.3.0 exists mainly to get this to the front door. `releases/latest/download/`
  resolves to the newest non-prerelease, so it was still handing out v0.2.0,
  and a machine built from that binary looks healthy while nothing it installs
  outside the declaration ever updates.

## v0.2.0 (2026-08-08)

Getting kuma needed a compiler, and the binary could not say which one it was.

First tagged release. Everything before it is in the git log.

### Behavior

- Kuma is published as a static `x86_64` binary that needs nothing installed
  alongside it, which is the point on the image-based machines most likely to
  want it: podman and no toolchain.
- Every release asset is signed with Sigstore and carries one bundle, verified
  with `cosign verify-blob --bundle`. See [SECURITY.md](SECURITY.md).
- A rolling `latest` prerelease tracks `main` between releases.
- `kuma --version` reports the commit it was built from, and appends `-dirty`
  when that tree had uncommitted changes.
