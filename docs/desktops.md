# The desktop

The kumaOS desktop uses [niri](https://github.com/niri-wm/niri) to
arrange your windows. [kumaUI](https://github.com/Letdown2491/kumaUI)
adds the top bar, app menu, notifications, settings, login screen and
lock screen.

In niri, your windows are in a row that can be wider than your screen. When you open a window, the others don't shrink. You scroll along the row to get to them. You can also have several rows, called workspaces, one above the other. Right-click a workspace on the bar to name it and give it an icon, and right-click an app in the dock or the app menu to choose the workspace it opens on.

## Keyboard shortcuts

`Super` is usually the key with the Windows logo. The shortcut list on
your screen may call it `Mod`.

| Press | To |
|---|---|
| `Super + D` | open the app menu |
| `Super + T` | open a terminal |
| `Super + S` | open quick settings |
| `Super + Shift + W` | choose a wallpaper |
| `Super + Q` | close a window |
| `Super + Left` or `Right` | go to the window on the left or right |
| `Super + Ctrl + Left` or `Right` | move the window left or right |
| `Super + Page Up` or `Page Down` | go to the workspace above or below |
| `Super + 1` to `9` | go to that workspace |
| `Super + O` | see all your windows and workspaces |
| `Alt + Tab` | switch to another app, most recently used first |
| ``Alt + ` `` | switch between one app's windows |
| `Super + F` | make the window as wide as the screen |
| `Super + Shift + F` | make the window full screen |
| `Super + V` | make a window float above the others, or put it back in the row |
| `Super + R` | switch the window between set widths |
| `Print Screen` | take a screenshot |
| `Super + Print Screen` | take a screenshot of part of the screen, then draw on it |
| `Super + Alt + R` | record the screen |
| `Super + Ctrl + N` | open the [Nostr signer](nostr.md), if it's turned on |
| `Super + Alt + L` | lock the screen |
| `Super + Shift + E` | sign out |
| `Super + Shift + /` | see the list of shortcuts |

The volume, microphone, brightness and media keys on your keyboard work
too.

## Settings

Press `Super + S` for quick settings, such as Wi-Fi, Bluetooth, sound
and brightness. To see every setting, click **All settings** there, or
run `kuma-shell msg settings` in a terminal.

There are also separate apps for:

- **VPNs and advanced networking:** run `nm-connection-editor` in a
  terminal
- **Sound for each app:** Volume Control (`pavucontrol`)
- **Printers:** Print Settings (`system-config-printer`)

Your desktop settings are in `~/.config/kuma-shell/config.toml`, and kumaUI's apps keep theirs nearby. kumaUI's guide to [its settings files](https://github.com/Letdown2491/kumaUI/blob/v0.19.0/docs/file-formats.md) lists them all. Changes you make to your displays are in `~/.config/niri/local.kdl`, along with the app switcher's keys and the names you give workspaces from the bar. The desktop rewrites that file, so don't edit it. Put your own niri settings, such as keyboard shortcuts, in `~/.config/niri/user.kdl` instead. niri reads it last, so your settings win over the system's and the desktop's. System updates don't change any of these files.

If you change a display's mode, scale or rotation, or turn a display off, and can't see the screen anymore, wait 15 seconds. The change is undone unless you keep it.

### Signing in with a fingerprint

First, save a fingerprint by running `fprintd-enroll` in a terminal. On
the login screen, enter your username, leave the password empty, press
Enter and touch the reader. On the lock screen, just touch the reader.
You can always type your password instead.

After you sign in with a fingerprint, you may be asked for your password
to open your saved passwords.

### Screen locking

By default, the screen locks after 15 minutes and turns off a minute
later. It also locks before the computer goes to sleep. You can change
this in settings. `kuma doctor` checks that locking works.

To stop the screen locking for a while, turn on **Keep awake** in quick settings. Choose 1 hour, 2 hours, or until you turn it off. Locking the screen turns it off again.

If the desktop stops working, kumaOS restarts it. If it isn't running
when the computer is about to sleep, **kumaOS signs you out instead, and
anything you haven't saved is lost**. Otherwise, the computer could wake
up unlocked.

### Colors

Apps that use GTK 3 follow the desktop's colors. Newer GTK 4 apps,
including many from Flathub, use their own.

## What's included

| For | What you get |
|---|---|
| Files | Koguma (`kuma-files`) |
| Terminal | Higuma (`kuma-term`) |
| Checking what's using your computer, and your drives' health | Kamuy (`kuma-monitor`) |
| Zip files and other archives | File Roller |
| Screenshots and recordings | grim, slurp, swappy and wf-recorder |
| Bluetooth | Blueman |
| Phones, USB drives and shared folders | GVfs and udiskie |

It also has support for sound, graphics, printers, fingerprint readers and fonts for many languages. Zen Browser and the Celluloid video player come from Flathub, and they're in our niri example. The installer lets you pick Firefox or Chromium instead of Zen. You can remove them from your `kuma.toml`. After your next build or upgrade, kuma stops using them as default apps. Your desktop then uses another installed app that can open the file, if there is one. You can also choose one yourself.

To see every package in your system, look for the `dnf install` lines in:

```console
$ kuma generate
```

### Typing other languages

To type Chinese, Japanese or Korean, add the languages to `input_methods` in the `[system]` part of your `kuma.toml`, then run `kuma update --yes` and restart:

```toml
[system]
input_methods = ["japanese"]
```

You can also pick them in the installer. kumaOS adds Fcitx 5, starts it with the desktop, and sets it up with your keyboard layout first and each language after it. Press Ctrl+Space to switch between them. Fcitx keeps your own settings in `~/.config/fcitx5`, and they stay after updates. For an app to change them, add `fcitx5-configtool` to `rpm` in the `[packages]` part of your `kuma.toml`.

Most apps work with it straight away, including Firefox, apps built with GTK, and kumaUI's own apps. Password fields leave it off. Chromium, Chrome and apps built with Electron need to be started with `--enable-wayland-ime`. `kuma doctor` tells you if Fcitx isn't running.

## What it can't do yet

- **Screen readers:** kumaOS doesn't include one, and the desktop and its own apps (Koguma, Higuma and Kamuy) can't be read by one, because the toolkit they're built with doesn't support the Linux accessibility system yet. You can use every panel with the keyboard. Apps built with GTK or Qt have their own screen reader support.
- **Screen rotation:** screens on 2-in-1 laptops and tablets don't turn by themselves. You can rotate a screen in display settings.
- **Laptops with two graphics chips:** apps run on the built-in one, and there's no menu option to start an app on the other. From a terminal, `DRI_PRIME=1` before a command starts it on the other chip.
- **Graphics card use:** Kamuy can only show how busy AMD graphics cards are, not Intel or NVIDIA ones.

## What you can change

You can add Fedora packages with [`packages.rpm`](configuration.md#packages).
**You can't remove packages that come with the desktop.** We try to only
include what it needs to work, and most apps come from Flathub, so you
can remove those.

PackageKit isn't included because it can't install packages on kumaOS.
The localsearch file indexer isn't included because nothing uses it.

## Why these are here

It isn't obvious why the desktop needs some of these packages:

- **`gnome-keyring-pam`** opens your saved passwords when you sign in
  with your password. Without it, apps would keep asking you to unlock
  them. A fingerprint can't open them, so you may be asked for your
  password after you sign in with one.
- **`fprintd` and `fprintd-pam`** are for fingerprint readers. Fedora's
  sign-in settings also expect them, and log errors if they're missing.
- **`avahi` and `nss-mdns`** find printers and other devices on your
  network, including names that end in `.local`. You need both.
- **`zram-generator-defaults`** compresses memory when it's almost full,
  so apps are less likely to be closed. It can't be used for hibernation.
- **`glibc-langpack-en`** adds English formats for dates and numbers.
- **`mesa-vulkan-drivers` and `vulkan-loader`** let apps that use Vulkan
  use your graphics card.
- **`fontawesome-fonts-all`** has icons that some apps need. Without it,
  they show empty boxes.
- **`google-noto-sans-cjk-vf-fonts`** has Chinese, Japanese and Korean
  characters. Without it, they show as empty boxes.
- **`ddcutil`** can control settings on external monitors, such as
  brightness.
- **`upower`** reports battery levels.
- **`libnotify`** lets scripts show notifications.
- **`poppler-utils`** lets Koguma show PDFs.
- **`udisks2`, `exfatprogs`, `dosfstools`, `ntfsprogs`, `e2fsprogs` and `cryptsetup`** let Koguma format USB drives and memory cards as exFAT, FAT32, NTFS or ext4, with a password if you like.
- **`spice-vdagent`** lets some virtual machines share the clipboard with
  the computer they run on.
- **`libatomic`** is a library that some programs need to start.
- **`fastfetch`** shows information about your computer in a terminal.

kumaOS also includes its own emoji font, because kumaUI can't show the
one in Fedora. [CREDITS.md](../assets/CREDITS.md) has more about it.

Apps ask the desktop for things like choosing a file or sharing the
screen. kumaOS picks which program handles each one, because niri's
default settings could choose one that doesn't work. If one of those
programs stops supporting what we need, the build fails.

## COSMIC

COSMIC was removed in kumaOS 45.10.0 ([#139](https://github.com/Letdown2491/kumaOS/issues/139)). A `kuma.toml` that still says `desktop = "cosmic"` stops with a message that links here. kuma never changes your desktop for you.

### Move from COSMIC to niri

You can move without reinstalling. Your files, Flatpak apps and Homebrew packages stay. COSMIC's own apps, such as its file manager and terminal, are replaced by kumaUI's. COSMIC's settings, like its wallpaper, panel and shortcuts, don't carry over. They stay in `~/.config/cosmic`, where niri ignores them.

1. Back up your files. See [Backups and recovery](backups.md).
2. Open your `kuma.toml` with `kuma edit`. If you don't have one yet, [make your own copy](using.md#make-your-own-kumatoml) first. Change `desktop = "cosmic"` to `desktop = "niri"`, and leave everything else as it is.
3. Build the new system and choose it for your next restart:

   ```console
   $ kuma build
   $ kuma switch --yes
   ```

   Don't put `sudo` in front. kuma asks for your password when it needs it.
4. Restart. You'll see the kumaOS login screen. Sign in with your usual password.
5. If your keyboard isn't a US layout, set it again with `sudo kuma keymap apply`, as [the user guide shows](using.md#keyboard-layout).

From then on, [keep it up to date](using.md#keep-it-up-to-date) like any niri computer.

To go back to COSMIC, run `kuma rollback --yes` and restart, or pick the previous system from the boot menu. Your files are the same on both.

## No desktop

Leave `desktop` out of your `kuma.toml`. You'll get a smaller system that
you use from a text screen. It has no login screen or graphical apps, and
it can't use the Nostr signer.
