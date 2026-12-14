# How kumaOS works

You don't need this page to use kumaOS. It explains how the system works
and why it's built this way. For everyday tasks, see
[Using kumaOS](using.md).

## The main idea

Most Linux systems change a little each time you install or update
something. Over time, it gets hard to know what changed or set up another
computer the same way.

kumaOS builds the whole system from your `kuma.toml`:

1. You describe the system in `kuma.toml`.
2. `kuma build` turns that into a **system image**, a full copy of the
   operating system.
3. `kuma switch --yes` sets up the image as your next system.
4. After you restart, you're using it. The old system stays on the disk
   in case you need it.

Your file doesn't have to come first. Most systems built from a file treat anything you change by hand as an error and undo it. kumaOS treats it as a suggestion: `kuma diff` shows it, and `kuma capture` writes it into your file if you want to keep it. Your file can follow what you actually do on your computer.

This uses [bootc](https://bootc-dev.github.io/bootc/), which lets a
computer start from a container image. The packages come from Fedora,
except for a few sources listed in
[Security](../SECURITY.md#what-kumaos-trusts). kuma doesn't build its own
packages or its own Linux kernel.

Some of kuma's messages use these words:

- **Declaration:** your `kuma.toml`.
- **Deployment:** a copy of the system that's installed on your disk.
- **Staged:** set up for your next restart.
- **Drift:** a difference between your computer and your `kuma.toml`.
- **Converging:** installing, updating or removing things so that your
  computer matches its settings.

## Where things are kept

| Place | What's there | What happens when you update |
|---|---|---|
| `/usr` | the system | It's replaced. You can't change it directly. |
| `/etc` | system settings | The system can update these, but it keeps files you've changed. |
| `/var` | your files, apps and other data | It stays. Home folders are in `/var/home`. |

### Files you change in /etc

If you edit a file in `/etc`, your version stays, even if a newer system
changes that file. This can be confusing. You might fix something in
`/etc`, then change the same thing in `kuma.toml`. The file you edited
still wins, so your change in `kuma.toml` does nothing.

`kuma doctor` lists any system files this affects. To put the system's
version back, use the copy command it gives you. Deleting the file
doesn't work, because kumaOS keeps it deleted.

When a file comes with the image and you haven't changed it, a later
image can remove it. That's why the installer keeps the account you
create in `/var`.

## Apps and changes you make yourself

kuma keeps track of the Flatpak and Homebrew apps it installs. If you
remove one of those apps from your settings, kuma uninstalls it. **It
doesn't remove apps you installed yourself.** The exception is Flatpak
runtimes, which are shared files that apps need. kuma removes a runtime
when no app uses it.

`kuma diff` shows what's different. `kuma capture` can add some of those changes to `kuma.toml`, but not changes to `rpm`, `[user]` or `[system]`. Capture only writes to the file and never changes the computer, so it's safe to run just to look. `rpm` is left out because you can't install rpm packages by hand on kumaOS. `[user]` and `[system]` are left out on purpose: `[user]` can hold a password hash, and the computer's name and time zone belong to the computer, not to a file you copy to other computers.

Permissions for Flatpak apps work the same way. kuma only controls the
ones in your file. It sets them when the computer starts and when you run
`kuma sync`. The daily update doesn't change them, so an app won't
suddenly lose a permission while you're using it.

### Which app list is used

kuma can get its list of Flatpak and Homebrew apps from two places: your
`kuma.toml`, or the settings that were built into your system. It looks
at each list separately:

1. It finds the username in the `[user]` section that was built into your
   system. If there isn't one, it uses the built-in list. This includes
   our published image.
2. If that person's `~/.config/kuma/kuma.toml` has the list, it uses
   that, even if the list is empty.
3. Otherwise, it uses the built-in list.

kuma runs these updates as root, so the file must belong to that person,
and nobody else can have permission to change it. If it doesn't pass
those checks or has a mistake, kuma stops without changing your apps.

`kuma check` shows where each list comes from. Flatpak permissions always
come from the settings built into your system.

### When apps update

Flatpak and Homebrew apps update when the computer starts, and once a
day. The daily update waits if your battery is low or you're on a metered
connection. Flatpak and Homebrew each keep track of how long they've
waited. After 72 hours, they update anyway. You can't change that limit.

## Updates and upgrades

`kuma update` rebuilds your system with newer Fedora packages. Your
version of kumaOS doesn't change. If an update moves you to a new version
of Fedora, kuma tells you before you restart into it.

`kuma upgrade` gets a newer version of kumaOS. It doesn't edit your
`kuma.toml`. It works in one of two ways:

- **If your current system came from a registry,** such as our published niri image, it downloads the newest version of that image. It doesn't use your `kuma.toml`. With `--json`, kuma calls this the `fetch` lane.
- **If you built your current system,** kuma starts with our new image, then adds everything in your `kuma.toml` that's different. It also removes anything that only our image asks for. With `--json`, kuma calls this the `delta` lane. If kuma can't do this safely, it stops, changes nothing and tells you what to do.

The second way uses the kuma you already have. It may not know about
every package or script that's new in this version. After you restart,
you'll have the new kuma. Run `kuma update --yes` to get the rest.

Only niri has a published image. If you don't use a desktop, `kuma update` gets Fedora's updates. To get a new version of
kumaOS, you need to build with a newer copy of kuma.

When we publish a new niri image, we install it and test that it starts
before people get it through `kuma upgrade`. If a test fails, they keep
getting the last image that passed.

## Going back after a bad update

Every image has [greenboot](https://github.com/fedora-iot/greenboot-rs),
which checks whether a new system starts properly. With a desktop, the
login screen has to appear. If the new system fails three times, the
computer goes back to the previous one.

If a system has worked before and then starts to fail, it won't go back
by itself. The problem might not be the update.

You can add your own checks in `/etc/greenboot/check/required.d/`. Be
careful, because a check that fails can make the computer go back. For
example, don't check for an internet connection on a laptop that's
sometimes offline.

## The base system

Unless you set `system.base`, kuma builds its own base from Fedora
packages. It uses `rpm-ostree compose image`, and starts with Fedora's
smallest bootc setup. Then it adds hardware support and basic tools such
as `curl`, `ping` and `ssh`.

By default, the base has firmware for many kinds of hardware. You can
[choose only what you need](configuration.md#system).

The base's name comes from the settings used to build it. If those
settings don't change, kuma can use the same base again.

The desktop adds the packages it needs to work. You can't remove those,
which is why most apps come from Flathub instead. See
[The desktop](desktops.md#what-you-can-change).

### What every image includes

- A copy of the `kuma.toml` it was built from, at
  `/usr/lib/kuma/kuma.toml`. **Anyone who can use the computer can read
  it.**
- `kuma`, and what it needs to install apps, create accounts and check
  that the system starts properly.
- The Nostr programs, even if the signer is off.
- The key that checks signatures on our published images.
- FUSE 2, for AppImages.

That copy lets you use `kuma update --yes` even if you haven't made your
own `kuma.toml`. `kuma init` can also make you a copy of it.

### kuma.lock

`kuma build` makes `kuma.lock` next to your `kuma.toml`. It records:

- **The exact base image.** Later builds use that one again. If kuma made the base and your account no longer has that exact one, kuma tells you and makes a new one. Its packages may be newer. This is normal the first time you run `kuma build` after installing an update from Kuma Updates, which keeps its base in the administrator's storage, not yours.
- **The package versions in your build.** This is only a record. Later
  builds can use newer packages, because Fedora removes old ones from its
  servers.

Only `kuma update` changes which base you use on purpose. `kuma upgrade`
also records the kumaOS version it used. If you keep `kuma.toml` in Git,
add `kuma.lock` too. Then `git diff kuma.lock` shows what changed.

Without a `kuma.toml` of your own, kuma builds from the one your system was built from, and keeps `kuma.lock` in `~/.local/state/kuma`.

`kuma update --check` shows what's likely to change. The real update can
be a little different, because Fedora may need to add or remove other
packages.

## Security settings

Every image has these security settings. You can't turn them off in
`kuma.toml`:

- **Kernel settings** limit which programs can look at each other or see
  private kernel information. They turn off kexec, SysRq keys and core
  dumps. They also make the computer ignore ping.
- **Kernel startup options** clear memory when it's no longer needed,
  which can make the computer a few percent slower. They require signed
  kernel modules and turn off some older features. They also turn off the
  emergency shell that can appear early in startup.
- **The firewall** blocks SSH from your network.
- **The clock** is set by servers that prove who they are, using NTS.
- **Wi-Fi** uses a different hardware address for each network, but the
  same one each time you join that network.
- **Sign-in** locks an account for a day after 50 wrong passwords. On
  niri's login and lock screens, failed fingerprints don't count.
  `kuma doctor` warns you if changes on your computer have turned off
  this limit.

Many of these come from [secureblue](https://secureblue.dev/). We left
out some of its settings. One would turn off hibernation, another can
turn off some of your processor's threads, and another can stop some
programs from working.

### SSH

SSH is always installed and starts by default, because `kuma vm` uses it.
The firewall only allows SSH from `10.0.2.2`, the address that QEMU
virtual machines use for the computer they're running on. **If your own
network uses `10.0.2.x` addresses, a device at that exact address could
connect.**

To allow SSH from your network, see
[Remote access with SSH](using.md#remote-access-with-ssh). To turn it
off, add `sshd.service` to
[`services.disable`](configuration.md#services). `kuma vm` still works,
but you can't connect to that virtual machine with SSH or use
`kuma vm --apply`.

Keys in `ssh_keys` don't replace the ones in someone's
`~/.ssh/authorized_keys`. Adding keys doesn't turn off passwords. To do
that, add your own settings in `/etc/ssh/sshd_config.d/`.

### The kuma run sandbox

`kuma run` uses bubblewrap to run a command with:

- The system's programs and settings, and Homebrew's programs. It can't
  change them.
- An empty home folder and an empty `/tmp`, which are deleted when the
  command ends.
- No snapshots, other drives or other folders.
- The current folder, which it can read and change.
- Only a few environment variables: `PATH`, `HOME`, `TERM`, `LANG` and
  proxy settings. It doesn't get the ones that point to your desktop
  session, SSH agent or Nostr signer.

`no-home` lets the command use the internet, and `airlock` doesn't.
With `no-home`, the command can also use your local network and network
services on your computer. Neither one can use abstract sockets from
outside the sandbox, which X11 apps use. For that, `no-home` needs a
Linux feature called Landlock. Without it, kuma doesn't run the command.
Neither one needs root. kuma won't run this in your home folder itself,
in a folder that contains it, in a snapshot, or in a system folder such
as `/proc`. That could let the command see your files. To use a project
from a snapshot, copy it out first.

## Installing and encryption

The same image can be used by many people, so `kuma install` asks for
your account, computer name, keyboard layout and disk settings. It stores
the answers on the new computer, not in the image. Your account is
created the first time it starts.

It makes three partitions:

| Partition | Default size | What it's for |
|---|---|---|
| EFI | 600 MB | Used by the computer to start the bootloader. |
| `/boot` | 2 GB | Has the Linux kernel and startup files. |
| Root | the rest of the disk | Has everything else. It can be encrypted. |

You can choose the first two sizes with `--esp` and `--boot`. You can't
change them later without reinstalling. Other disk layouts aren't
supported yet
([#137](https://github.com/Letdown2491/kumaOS/issues/137)).

**Encryption protects your files if someone steals the computer or disk
while it's turned off.** It doesn't protect them while you're using the
computer. The EFI and `/boot` partitions aren't encrypted. Someone who
can get to your computer more than once could change the startup files
to steal your passphrase. kumaOS can't prevent that yet.

kuma never puts your disk passphrase in a file or on a command line.
There's no recovery key. If you forget your passphrase, nobody can unlock
the disk. You can change it with `cryptsetup luksChangeKey`, but you'll
need your current one.

## Hibernation

When a computer hibernates, it saves its memory to a file on the disk,
then turns off. By default, the file is as big as your memory.

Linux needs to know exactly where that file is on the disk. That's
different on each computer, so it isn't in `kuma.toml`. `kuma hibernate`
sets it up for you. `kuma doctor` checks that the location is right,
because the computer can't restore your session if it isn't.

Secure Boot turns on a kernel protection called lockdown, which blocks
hibernation. Hibernation also needs you to be signed in at the computer,
so it doesn't work over SSH.

## Backups and restores

Backups copy a snapshot, so files can't change partway through. The
password for your backups isn't in `kuma.toml`, because a copy of that
file goes in every image. It's in `/var/lib/kuma/secrets`.

A backup service can run without an error but still not make a backup,
such as when it doesn't have a password. That's why `kuma doctor` checks
when a backup last finished, not just whether the service ran.

When you restore a whole computer, your files are put back the first
time the new system starts. This has to wait until it has made `/var/home`
and your account. If it can't connect, it tries again each time the
computer starts. After the first try, it keeps any file that's newer than
the backup's copy.

Every image made with kuma 45.9.0 or newer can restore backups. An older
image can only do this if it was built with `[backup]`. The installer
can't check that until after it has erased the disk. If it finds that the
image can't restore, install again with a newer one. Your backup isn't
changed.

## What a declaration does not reproduce

Your `kuma.toml` describes the system, not everything on your computer.
These things stay when you update, but they aren't in the file:

- **Your files,** in `/var/home`. Use [backups](backups.md) to protect
  them.
- **What makes each computer different,** such as its SSH host keys,
  machine ID and disk layout. Don't copy these to another computer.
- **Passwords and other secrets,** including saved Wi-Fi networks in
  `/etc/NetworkManager/system-connections`.
- **App and desktop settings,** including the desktop's own settings in `~/.config/kuma-shell` and its apps' folders beside it, and dconf and GSettings. [Moving](moving.md#from-another-kumaos-computer) lists the desktop's folders. This also
  includes the portal permission store, which remembers your answers when
  apps ask for things like your location.
- **Bluetooth and other device pairings.**
- **Services that you turned on just for yourself,** with
  `systemd --user`. `[services]` only controls services for the whole
  system.
- **Display settings,** which are in `~/.config/niri/local.kdl`, because each computer has different screens, and your own niri settings in `~/.config/niri/user.kdl`.
- **Any files in `/etc` that the image never shipped.** Most of these are
  normal, so `kuma doctor` doesn't list them all. It does warn you about
  broken links to Flatpak permission files, and services that are turned
  on but no longer exist.

Your computer's name, time zone and keyboard layout usually aren't in
the file either. Only add them if every computer you build from it should
use the same ones.
