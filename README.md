# kumaOS

[![ci](https://github.com/Letdown2491/kumaos/actions/workflows/ci.yml/badge.svg)](https://github.com/Letdown2491/kumaos/actions/workflows/ci.yml)

kumaOS is a Linux system you set up with one file. The file lists your
apps and settings, and `kuma` uses it to build and update your computer.
It's based on Fedora and comes with its own desktop.

![The kumaOS desktop, with a bar across the top and a list of keyboard shortcuts open](docs/screenshots/niri.png)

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

Download the installer (about 2 GB):

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64.iso
```

Then follow the **[install guide](docs/install.md)**. You can try the
desktop from a USB stick before you install anything. The guide also
covers moving from another Linux system.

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

[Getting started](docs/getting-started.md) goes through this step by
step, and the [example file](examples/niri.toml) has more settings.

## The desktop

kumaOS uses the [niri](https://github.com/niri-wm/niri) window manager,
which puts windows side by side in a row you can scroll.
[kumaUI](https://github.com/Letdown2491/kumaUI) adds the top bar, app
menu, settings and lock screen. It also has its own file manager,
terminal and system monitor. Press `Super + Shift + /` to see the
keyboard shortcuts.

COSMIC (`desktop = "cosmic"`) is deprecated, and a later version will
remove it. Leave out `desktop` if you don't want one.

## Build it on another Linux system

You don't need kumaOS to build it. The `kuma` command also runs on other
64-bit Intel and AMD Linux systems. You'll need
[podman](https://podman.io/) to build:

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64-unknown-linux-musl
```

Every build also needs the `kuma-nostrd`, `kuma-nostr` and `nip46-relay`
programs from the same release.
[Getting started](docs/getting-started.md#5-describe-the-machine) shows
how to install all four. The niri desktop also needs
[kumaUI](https://github.com/Letdown2491/kumaUI), which isn't in the
release downloads. Build the version your copy of kuma asks for. Its
programs, launchers and icons must be in the same folder as `kuma`.

Don't put another copy of `kuma` on a kumaOS computer. It already has one.

## Documentation

**Using kumaOS**

- [Install kumaOS](docs/install.md)
- [Getting started](docs/getting-started.md): change your system, update
  it, and recover from problems
- [The desktop](docs/desktops.md)
- [Nostr](docs/nostr.md): keep a Nostr key on your computer and use it to
  sign in to apps

**More detail**

- [How kumaOS works](docs/concepts.md)
- [Glossary](docs/glossary.md)
- [Security](SECURITY.md): report a problem or check a download
- [Compatibility promises](docs/contract.md)
- [Using kuma from scripts and AI tools](docs/agents.md)
- [Contributing](CONTRIBUTING.md)
- [What's changed](CHANGELOG.md)
