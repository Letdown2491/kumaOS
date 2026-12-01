# Install kumaOS

This guide takes you from a USB stick to your new desktop. If your
computer already runs Linux, read
[Moving from another Linux system](#moving-from-another-linux-system)
first.

> **Installing kumaOS erases the whole disk you choose.** You can't
> install it next to Windows or another Linux system on the same disk.
> Back up your files first.

## What you need

- A computer with a 64-bit Intel or AMD processor that starts in UEFI
  mode. Most computers from the last ten years can.
- A disk of at least 16 GB. Use a bigger one if you can: your apps and
  files need room too.
- A USB stick of at least 4 GB. Everything on it will be erased.
- An internet connection. The installer downloads kumaOS, and your apps
  download the first time you start it.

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

1. Connect to the internet. For Wi-Fi, click the network icon in the top
   bar.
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
7. **Your Wi-Fi,** if you're using it. If you keep the connection, the
   new system can use it on the first start. Its password is saved on the
   new disk, where only an administrator can read it.

If there's a suggested answer, press Enter to use it. At the end, you'll
see everything you chose. **Nothing is erased until you type `erase`.**
Type anything else to cancel.

kuma checks the disk again just before it erases it. It stops if the
disk is in use, or shares a Btrfs filesystem with another disk. **If any
of your Btrfs filesystems use more than one disk, connect all of those
disks first.** kuma can't check a disk that isn't connected. If it can't
read a connected disk, it also stops. Follow the message it shows. Don't
unplug a disk that's part of a Btrfs filesystem to get past it.

The installer then downloads kumaOS and installs it. How long this takes
depends on your internet connection. When it's done, restart and take out
the USB stick.

If your keyboard layout isn't in the list, pick one that is and use it to
type your passphrase. After you install, run
`sudo kuma keymap apply <layout>` to use yours everywhere else. The
passphrase screen keeps the layout you picked in the installer.

## 4. Start it for the first time

If you turned on encryption, type your passphrase. Then sign in with the
username and password you chose.

Your apps download in the background, about 1 GB in total. This can take
several minutes, so some apps might not show up right away. To see how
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

**Back up your files before you start, whichever way you choose.**

### From Ubuntu, Fedora Workstation, Arch and most others

You'll need to install kumaOS from scratch, which erases the disk:

1. Copy your home folder to another disk. Check that you can open the
   copied files.
2. Write down the apps you use. If you use Flatpak, `flatpak list` shows
   those.
3. Follow the steps above to install kumaOS.
4. Copy your documents and other files back to your new home folder.
   Don't replace its hidden settings folders with the old ones. Copy only
   the settings you need.
5. Install your apps again, or
   [add them to your file](using.md#make-your-own-kumatoml).

### From Bluefin, Bazzite, Silverblue or similar

You may be able to switch to kumaOS and keep your files. These systems
also use system images, so you can replace the system without erasing the
disk. **We don't test switching from every system or version.** If you'd
rather not risk it, back up your files and install from a USB stick.

If your system uses bootc, run:

```console
$ sudo bootc switch ghcr.io/letdown2491/kuma:niri
```

On an older system that uses rpm-ostree, run:

```console
$ sudo rpm-ostree rebase ostree-unverified-registry:ghcr.io/letdown2491/kuma:niri
```

That second command doesn't check kumaOS's signature. Your current system
may not check it with the first one either.
[Security](../SECURITY.md#verifying-a-release) shows how to check it
yourself first.

When the download finishes, restart. You'll have the kumaOS desktop, and
your account, files, Wi-Fi networks and Flatpak apps should still be
there. Apps that were part of your old system won't be.

Automatic snapshots might not work after you switch. To check, run:

```console
$ kuma doctor
```

**To go back,** run this before you install any more system updates, then
restart:

```console
$ sudo bootc rollback
```

If kumaOS won't start, choose your old system from the boot menu.
