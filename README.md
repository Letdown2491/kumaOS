# kumaOS

[![ci](https://github.com/Letdown2491/kumaos/actions/workflows/ci.yml/badge.svg)](https://github.com/Letdown2491/kumaos/actions/workflows/ci.yml)

kumaOS is a Linux desktop based on Fedora. Put your apps and system settings in a simple config file, and `kuma` builds your system from it. You don't have to write one, though. You can use kumaOS as it comes.

![The kumaOS desktop, with a bar at the top, a dock at the bottom, and a green mountain and lake wallpaper](docs/screenshots/desktop.webp)

| Files | Terminal | System monitor |
|---|---|---|
| [![The file manager showing a folder and its details](docs/screenshots/files.webp)](docs/screenshots/files.webp) | [![A see-through terminal window](docs/screenshots/terminal.webp)](docs/screenshots/terminal.webp) | [![The system monitor showing processor, memory, disk and network use above a list of apps](docs/screenshots/monitor.webp)](docs/screenshots/monitor.webp) |

- **One file describes your computer.** Keep a copy, and you can set up
  another computer the same way.
- **System updates wait for a restart.** They don't change the system
  while you're using it.
- **You can go back.** kumaOS keeps the previous system. If an update
  can't start properly after three tries, it goes back by itself.
- **You can still install apps normally.** kumaOS leaves them alone, and
  `kuma capture` can add them to your file.

kumaOS is still young, and not many people have tested it. Back up
anything you can't lose before you install it.

## Install it

Download the installer (about 1.9 GB):

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64.iso
```

Then follow the **[install guide](docs/install.md)**. You can try the desktop from a USB stick before you install anything. If you already use Linux, read **[Move to kumaOS](docs/moving.md)** first.

## What the file looks like

```toml
schema_version = 1

[system]
desktop = "niri"

[user]
name = "me"
shell = "fish"

[packages]
rpm = ["fish", "distrobox"]        # part of the system, needs a restart
flatpak = ["app.zen_browser.zen"]  # desktop apps
brew = ["ripgrep", "gh"]           # command line tools

[snapshots]
enable = true                      # hourly copies of your home folder
```

It's called `kuma.toml`. To change the system, edit the file, then build
the new version and choose it for your next restart:

```console
$ kuma check
$ kuma build
$ kuma switch --yes
```

[Using kumaOS](docs/using.md) goes through this step by step, and the
[settings reference](docs/configuration.md) lists everything you can put
in the file.

## The desktop

kumaOS uses the [niri](https://github.com/niri-wm/niri) window manager,
which puts windows side by side in a row you can scroll.
[kumaUI](https://github.com/Letdown2491/kumaUI) adds the top bar, app
menu, settings and lock screen. It also has its own file manager,
terminal and system monitor. Press `Super + Shift + /` to see the
keyboard shortcuts.

Leave out `desktop` if you don't want one. COSMIC was removed in 45.10.0, and [the desktops guide](docs/desktops.md#move-from-cosmic-to-niri) shows how to move a COSMIC computer to niri.

## Build it on another Linux system

You don't need kumaOS to build it. `kuma` also runs on other 64-bit Intel
and AMD Linux systems, and uses [Podman](https://podman.io/) to build.
Start by
[downloading kuma](https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64-unknown-linux-musl),
then follow [Building your own image](docs/building.md). That guide
covers the other programs you need, including
[kumaUI](https://github.com/Letdown2491/kumaUI) for the niri desktop.

If you already use kumaOS, don't install another copy of `kuma`.

## Documentation

**Using kumaOS**

- [Install kumaOS](docs/install.md)
- [Using kumaOS](docs/using.md): install apps, change your system and
  update it
- [The desktop](docs/desktops.md)
- [Backups and recovery](docs/backups.md)
- [Fixing problems](docs/troubleshooting.md)
- [Nostr](docs/nostr.md): keep a Nostr key on your computer and use it to
  sign in to apps

**More detail**

- [Settings reference](docs/configuration.md): everything you can put in
  `kuma.toml`
- [Building your own image](docs/building.md)
- [How kumaOS works](docs/concepts.md)
- [Security](SECURITY.md): report a problem or check a download
- [Compatibility promises](docs/contract.md)
- [Using kuma from scripts and AI tools](docs/agents.md)
- [Contributing](CONTRIBUTING.md)
- [What's changed](CHANGELOG.md)
