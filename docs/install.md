# Install kumaOS

This guide takes you from a USB stick to your new desktop. If your computer already runs Linux, read [Move to kumaOS](moving.md) first.

> **Installing kumaOS erases the whole disk you choose.** You can't
> install it next to Windows or another Linux system on the same disk.
> Back up your files first.

## What you need

- A computer with a 64-bit Intel or AMD processor that starts in UEFI mode. Most computers from the last ten years can. If the USB stick doesn't show up, [switch the firmware to UEFI](troubleshooting.md#the-usb-stick-doesnt-show-up-in-the-boot-menu).
- A disk of at least 16 GB. Use a bigger one if you can: your apps and
  files need room too.
- A USB stick of at least 4 GB. Everything on it will be erased.
- An internet connection, if you have one. With it, the installer downloads kumaOS, so your computer matches the release exactly. Without it, kumaOS installs from the USB stick, and its first update downloads the whole system. Your apps download the first time the new system is online.

The installer uses the whole disk. It doesn't support RAID or LVM, and it
can't add extra partitions. You can follow the plans for other disk
layouts in [#137](https://github.com/Letdown2491/kumaOS/issues/137).

NVIDIA cards use nouveau, the open source driver. We've only tested one,
a GTX 970. NVIDIA's own driver isn't included.

## 1. Make the USB stick

Download the installer:

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64.iso
```

You can also [download it in your browser](https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64.iso).
To make sure it really came from us, follow the steps in
[Security](../SECURITY.md#verifying-a-release).

Write the file to your USB stick with an app such as
[Fedora Media Writer](https://github.com/FedoraQt/MediaWriter), which
runs on Windows, macOS and Linux. Choose its option for using your own
image file.

You can use the terminal on Linux instead. First, find your USB stick's
name:

```console
$ lsblk
```

Then replace `sdX` with that name. Use the whole stick, like `sdb`, not
one of its partitions, like `sdb1`. **Check it twice. This command erases
whatever disk you name, without asking.**

```console
$ sudo dd if=kuma-x86_64.iso of=/dev/sdX bs=4M status=progress conv=fsync
```

## 2. Try it first

Put the USB stick in the computer, restart, and choose the stick from the
boot menu. The key that opens this menu depends on the computer. It's
often F12, F10, F8 or Esc.

kumaOS starts from the stick and doesn't change your disk. Check that
your Wi-Fi, sound, screen and touchpad work. Nothing you do here is saved
when you restart.

These shortcuts help you get around. `Super` is usually the key with the
Windows logo:

| Press | To |
|---|---|
| `Super + D` | open the app menu |
| `Super + T` | open a terminal |
| `Super + Q` | close a window |
| `Super + Shift + /` | see all the shortcuts |

## 3. Install it

1. Connect to the internet if you can. For Wi-Fi, click the network icon in the top bar.
2. Press `Super + T` to open a terminal.
3. Type this and press Enter:

   ```console
   $ kuma install
   ```

The installer asks you for:

1. **The disk** to install on.
2. **Your keyboard layout.** You can type something to check it.
3. **Disk encryption.** This protects your files if the computer is lost
   or stolen. You'll type a passphrase each time it starts. **If you
   forget the passphrase, nobody can get your files back.** To turn
   encryption on later, you'd have to install kumaOS again.
4. **Hibernation.** This saves what you have open and turns the computer
   off. It doesn't work with Secure Boot on. Without disk encryption,
   anyone who gets the disk could read what it saved. You can change this
   later with `kuma hibernate`.
5. **Your username and password,** and a name for the computer.
6. **Your city or country,** to set the clock.
7. **Your language.** It also decides how dates and numbers look. English (US) is the suggested answer. For any other, the new computer starts in English, and Kuma Updates on the bar says an update is waiting to add your language. Click its Update button, or run `kuma update --yes`. It needs the internet and a few minutes. Then restart. kumaOS uses your language from then on.
8. **Whether you type Chinese, Japanese or Korean.** None is the suggested answer. If you pick any, they're added in the same update as your language. See [Typing other languages](desktops.md#typing-other-languages).
9. **Your web browser:** Zen, Firefox or Chromium. Zen is the suggested answer. You can add others later.
10. **Your Wi-Fi,** if you're using it. If you keep the connection, the new system can use it on the first start. Its password is saved on the new disk, where only an administrator can read it.

If there's a suggested answer, press Enter to use it. Your username, language, typing languages and web browser go into your own `kuma.toml` on the new computer, at `~/.config/kuma/kuma.toml`, where you can change them later. Because that file lists your apps, your computer keeps the ones it started with when a later kumaOS release changes its defaults. At the end, you'll see everything you chose. **Nothing is erased until you type `erase`.** Type anything else to cancel.

kuma checks the disk again just before it erases it. It stops if the
disk is in use, or shares a Btrfs filesystem with another disk. **If any
of your Btrfs filesystems use more than one disk, connect all of those
disks first.** kuma can't check a disk that isn't connected. If it can't
read a connected disk, it also stops. Follow the message it shows. Don't
unplug a disk that's part of a Btrfs filesystem to get past it.

The installer then installs kumaOS. With internet, it downloads it, so a slow connection takes longer. Without, it installs from the USB stick. When it's done, restart and take out the USB stick.

If your keyboard layout isn't in the list, pick one that is and use it to
type your passphrase. After you install, run
`sudo kuma keymap apply <layout>` to use yours everywhere else. The
passphrase screen keeps the layout you picked in the installer.

## 4. Start it for the first time

If you turned on encryption, type your passphrase. Then sign in with the
username and password you chose.

Your apps download in the background, about 1 GB in total. This can take
several minutes, so some apps might not show up right away. If you installed without the internet, they start once you connect. To see how
it's going, open a terminal and run:

```console
$ kuma
```

`converging` means it's still working. `in-sync` means everything is
ready.

**You're done.** You can start using your computer. When you want to add
apps or change the system, go to
[Using kumaOS](using.md).

## Moving from another Linux system

[Move to kumaOS](moving.md) explains what to back up and how to move from Ubuntu, Silverblue, Bluefin, Bazzite, secureblue and others.
