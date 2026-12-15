# Using kumaOS

This guide covers everyday use: installing apps, changing your system,
updating it, and going back when something goes wrong. If you haven't
installed kumaOS yet, start with the [install guide](install.md).

Run commands in a terminal. On niri, press `Super + T` to open one.

## See how your computer is doing

```console
$ kuma
```

This shows how your computer is doing and what you can do next. It
doesn't change anything, so you can run it whenever you like.

For a full checkup, run:

```console
$ kuma doctor
```

It shows anything that needs attention first, with a command that fixes it, then one line for each part of your computer that's fine. To see every check, run `kuma doctor --all`. Doctor also checks that your drives are healthy, and tells you to back up right away if one says it's about to fail.

## Install an app

The quickest way is to install it yourself. For a desktop app, find its
ID on [Flathub](https://flathub.org/), then use it here:

```console
$ flatpak install flathub org.gnome.Calculator
```

For a command line tool, use Homebrew:

```console
$ brew install ripgrep
```

**Don't run Homebrew's tools as root, such as with `sudo`.** The first
account created on the computer (user ID 1000) can change those tools, so
a changed one could take over the whole system. If you need a root
terminal, open it with `sudo -i` or `su -`. Plain `su` might still find
Homebrew's tools. If you use a different account, only use Homebrew if
you trust the first one.

kumaOS keeps apps you install this way, and updates them with the others.

To get the same apps on your next computer, keep them in your `kuma.toml` file. Make the file once, and `kuma capture` adds what you install from then on. The next two sections show you how.

## Make your own kuma.toml

Your system was built from a file called `kuma.toml`. If you installed kumaOS with kuma 45.16.0 or newer, the installer already made your own copy at `~/.config/kuma/kuma.toml`, with your account and the browser you chose. Open it:

```console
$ kuma edit
```

If you don't have one yet, make a copy in the place kuma looks for it:

```console
$ kuma init --config ~/.config/kuma/kuma.toml
```

A copy made this way doesn't have your account in it. Find the `[user]` lines, remove the `#` in front of `[user]` and `name`, and use your own username:

```toml
schema_version = 1

[system]
desktop = "niri"

[user]
name = "me"

[packages]
rpm = ["fish", "git-core", "distrobox"]
flatpak = ["app.zen_browser.zen"]
brew = ["ripgrep", "gh"]
```

Your real file has more in it. Keep the rest. If you already have an
account, this doesn't change its password.

There are three kinds of packages:

| List | What it's for | When changes take effect |
|---|---|---|
| `flatpak` | desktop apps, from Flathub or another store | right away, after `kuma sync` |
| `brew` | command line tools, from Homebrew | right away, after `kuma sync` |
| `rpm` | parts of the system, from Fedora | after you build and restart |

**`kuma sync` only uses your file after you've built your system from it with your name in `[user]`.** Do that once, using the steps below. After that, changes to `flatpak` and `brew` don't need another build. A file the 45.16.0 installer made counts from the first start, so it needs no build first.

The [settings reference](configuration.md) lists everything you can put
in the file.

## Keep what you've installed

This is the everyday loop. Install things by hand whenever you like, then every so often see what your file doesn't mention yet:

```console
$ kuma diff
```

See what kuma would add to your file:

```console
$ kuma capture
```

Then add it:

```console
$ kuma capture --yes
```

Capture only writes to your file. It doesn't install or remove anything. Apps you don't keep stay installed until you remove them, but they won't be on your next computer.

Flatpak apps installed with `--user` belong to your account only. Capture leaves them out unless you give the app's ID, because adding one installs it for everyone on the computer:

```console
$ kuma capture io.github.kolunmi.Bazaar --yes
```

This can also save Flatpak permissions you've changed, with an app such as Flatseal. Capture covers Flatpak and Homebrew. You can't install rpm packages by hand on kumaOS, so those are always in your file already.

## Build your system

First, check the file for mistakes:

```console
$ kuma check
```

Then build it. Building needs an internet connection. The first time
takes the longest:

```console
$ kuma build
```

Choose it for your next restart:

```console
$ kuma switch --yes
```

Restart when you're ready. Your current system doesn't change until then,
and it stays on the disk so that you can go back to it.

The build also makes a `kuma.lock` file next to `kuma.toml`. It records
the exact base system you built on. If you keep `kuma.toml` in Git, add
`kuma.lock` too.

If you want to try a big change first, you can
[start it in a virtual machine](building.md#try-it-in-a-virtual-machine).

## Add or remove apps in your file

You can edit the file, or use these commands:

```console
$ kuma add --flatpak org.gnome.Calculator
$ kuma remove org.gnome.Calculator
```

Use `--brew` or `--rpm` for the other lists. For Flatpak and Homebrew
changes, run:

```console
$ kuma sync
```

For `rpm` changes, and most other settings, build and switch again.

**If you remove an app from your file, kuma uninstalls it, but only if
kuma installed it.** Apps you installed yourself stay. So does your data
in a Flatpak app.

## Keep it up to date

Flatpak and Homebrew apps update themselves, once a day and when the
computer starts. The daily update waits if your battery is low or you're
on a metered connection, such as a phone hotspot. It won't wait more than
about three days.

System updates happen when you ask for them. There are two kinds:

| | `kuma upgrade` | `kuma update` |
|---|---|---|
| What you get | a new version of kumaOS | the latest Fedora packages, including security fixes |
| Your version of kumaOS | changes to the new one | stays the same |

Both keep your files and take effect after you restart. What else they do
depends on where your current system came from:

- **You installed kumaOS and haven't built your own system.**
  `kuma upgrade` downloads the new version we published. It doesn't use
  your `kuma.toml`.
- **You've built your own system,** or used `kuma update --yes`. Now
  `kuma upgrade` adds your setup to the new version. It doesn't always
  include every new package. Run `kuma update --yes` after you restart to
  get the rest.

`kuma update --yes` always builds a system on your computer, so it takes
longer. It uses your `kuma.toml` if you have one.

You can also click **Kuma Updates** on the bar. It shows both kinds of update, with a button for each, and asks for your password before it installs. It also lists settings in your `kuma.toml` that only an update can add, such as the language you chose when installing. The rest of this section uses the terminal.

To see if there's a new version of kumaOS:

```console
$ kuma upgrade --check
```

To get it:

```console
$ kuma upgrade --yes
```

Don't put `sudo` in front. kuma asks for your password when it needs it.

To see if there are Fedora updates, with security fixes listed first:

```console
$ kuma update --check
```

To get them:

```console
$ kuma update --yes
```

**Without `--yes`, `kuma update` still does the whole build.** It shows
what changed, but doesn't choose the new system for your next restart.
To check for updates without building anything, use `--check`.

**Which one should you use?** Use `kuma upgrade` when there's a new
version of kumaOS. Use `kuma update` in between to get Fedora's security
fixes sooner. `kuma doctor` reminds you if your system is more than a
month old.

If you don't use a desktop, there isn't a published image to upgrade to. Use `kuma update` for Fedora's updates. To get a new version of kumaOS, build with a newer copy of kuma.

### Firmware updates

Firmware is the software inside your hardware: the computer's own startup settings (UEFI), and often its drive, dock, touchpad or webcam. Updates come from the hardware makers through the [Linux Vendor Firmware Service](https://fwupd.org), and kumaOS's `fwupd` downloads the list of them once a day. It never installs them on its own.

`kuma doctor` tells you when one is waiting. To see them yourself:

```console
$ fwupdmgr get-updates
```

To install them:

```console
$ fwupdmgr update
```

It asks for your password if it needs it. Plug a laptop in first, and don't turn the computer off while an update installs.

**Some updates finish when you restart.** fwupdmgr says so, and offers to restart for you.

**Firmware can't be rolled back the way your system can.** `kuma rollback` doesn't undo it, so install firmware updates when you have time to deal with a problem, not just before you need the computer.

## Go back to the previous system

If something is wrong after an update, go back, then restart:

```console
$ kuma rollback --yes
```

This changes the system, not your personal files. Run the same command
again to switch back to the newer system.

Your desktop's settings stay too. Going back to 45.12.0 or later keeps settings the older desktop doesn't know, so they're still there when you go forward again. Going back to 45.14.0 or older removes any bar widget only the newer version has, and going back to 45.11.0 or older also drops the settings it doesn't know. Going back to 45.15.0 or older means removing the names you gave workspaces from the bar first, and `kuma rollback` says how. If you change a list in the older version, such as the widgets on one side of the bar, anything in it that version didn't know is lost.

Don't use this just to cancel an update that's waiting for a restart. It
cancels the update, but your next restart also starts the previous
system, not the one you're using now.

If the computer won't start, pick the previous system from the boot menu.
After an update, kumaOS also checks whether the new system starts
properly. If it fails three times, it goes back by itself.

To get a deleted file back, see [Backups and recovery](backups.md).

## Other settings

### Keyboard layout

To change your keyboard layout, such as to German:

```console
$ sudo kuma keymap apply de
```

This changes niri, the login screen and text consoles. To see your
current layout, run `kuma keymap status`. The disk passphrase screen
keeps the layout you picked when you installed kumaOS.

### Hibernation

Hibernation saves what you have open to the disk and turns off the
computer. See what turning it on would do:

```console
$ kuma hibernate
```

Turn it on, then restart:

```console
$ kuma hibernate --yes
```

Turn it off:

```console
$ kuma hibernate --off --yes
```

Once it's on, closing a laptop's lid makes it sleep. If the battery gets
low, it hibernates. **Hibernation doesn't work with Secure Boot on.** If
your disk isn't encrypted, someone who gets the disk could read what was
saved.

### More people

To give someone else an account, add them to your file, using the
username they want:

```toml
[other_users.partner]
groups = []
```

With `groups = []`, they can't make administrator changes. Leave that
line out if they should be able to. To give them a password, run:

```console
$ kuma passwd partner
```

Add the result to their section as `password_hash`. Build and switch, and
their account is there after you restart. **Anyone who can read your
`kuma.toml` or the built system can see that hash,** so don't share
either one. The password only applies when the account is created. They
can change it later with `passwd`.

### Remote access with SSH

SSH is running, but the firewall blocks connections from your network. To
allow them:

```console
$ sudo firewall-cmd --permanent --zone=public --add-service=ssh
$ sudo firewall-cmd --reload
```

You can sign in with a password. After 50 wrong passwords, that account
is locked for a day. To unlock it, use
`sudo faillock --user <name> --reset`.

### Free up space

Builds leave files behind. `kuma clean` deletes the ones kuma doesn't need: images from earlier and failed builds, and build containers that an interrupted build left. It only deletes kuma's own, so images and containers from other programs that use Podman are safe. On kumaOS, it also cleans root's Podman storage. It keeps images that a container is using.

```console
$ kuma clean
```

Leftovers from builds made before kumaOS 45.13.0 can't be told apart from other programs' images, so `kuma clean` leaves them. To remove them, run `podman image prune`, which deletes every unnamed image, including other programs'.

### Run a command without access to your files

Some tools run code from the internet when they install packages.
`kuma run` hides your files from them, including snapshots. The only
files of yours they can use are in the project folder you're in:

```console
$ cd ~/my-project
$ kuma run no-home -- npm install
```

The command can change files in that project, and it can use the
internet. To block the internet too, use `airlock` instead of `no-home`.
On a system other than kumaOS, `no-home` needs Linux 6.12 or newer with
Landlock turned on.
You can't run this from your home folder itself, a folder that contains
it, a snapshot, or a system folder such as `/proc`.

### Use Tab to finish commands

`kuma completions` prints a script that lets you press Tab to finish
kuma commands. For fish, turn it on in the current terminal with:

```console
$ kuma completions fish | source
```

## Find kuma in the app menu

Press `Super + D` and type `kuma`. Each entry opens a terminal and runs one kuma command:

| Entry | Runs | What it does |
|---|---|---|
| Kuma Setup | `kuma edit` | opens your `kuma.toml` |
| Kuma Capture | `kuma capture` | shows the apps you installed that your file doesn't have yet |
| Kuma Health | `kuma doctor` | checks your computer for problems |
| Kuma Build | `kuma build` | builds a new system from your file |
| Kuma Rollback | `kuma rollback` | shows what going back to the previous system would do |
| Kuma Snapshots | `kuma snapshot` | lists your snapshots; `kuma snapshot --restore` gets a file back |

Kuma Capture and Kuma Rollback only show what would happen. To go ahead, run the same command in a terminal with `--yes`. For updates, use Kuma Updates on the bar.
