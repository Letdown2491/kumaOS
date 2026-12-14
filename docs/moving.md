# Move to kumaOS

How you move depends on the system you have now.

- **Ubuntu, Fedora Workstation, Arch and most others:** [start fresh](#start-fresh).
- **secureblue:** [start fresh](#secureblue).
- **Silverblue, Bluefin, Bazzite and similar:** start fresh, or [switch without erasing the disk](#switch-without-erasing-the-disk).
- **Another kumaOS computer:** [install, then copy your settings](#from-another-kumaos-computer).

**Starting fresh is the safer choice.** We've tested switching from Silverblue and Bluefin, but your setup may be different. kumaOS has its own desktop, and old settings can cause problems. Bazzite [tells people not to switch between different desktops](https://docs.bazzite.gg/Installing_and_Managing_Software/Updates_Rollbacks_and_Rebasing/rebase_guide/) without reinstalling.

**Back up your files first, whichever way you choose.**

## Before you start

1. Check that your computer has [what kumaOS needs](install.md#what-you-need). Then [try it from a USB stick](install.md#2-try-it-first).
2. Copy your home folder to another disk. Check that you can open the copied files.
3. Write down the apps you use. If you use Flatpak, `flatpak list` shows those. If you have Homebrew, `brew leaves` shows the packages you installed with it.
4. Save your Wi-Fi passwords, recovery keys and anything else you can't replace.

## Start fresh

**This erases the disk you choose.**

1. Follow the [install guide](install.md).
2. Copy your documents and other files back to your new home folder. Don't replace its hidden settings folders with the old ones. Copy only the settings you need.
3. Install your apps again, or [add them to your file](using.md#make-your-own-kumatoml).

## From another kumaOS computer

1. Copy your `kuma.toml` from `~/.config/kuma/kuma.toml` on the old computer. Then follow the [install guide](install.md), and [build from your file](using.md#build-your-system) to get the same system.
2. Copy your documents and other files to your new home folder, or [restore them from a backup](backups.md#restore-your-computer).
3. Copy your desktop's settings. They aren't part of `kuma.toml`, so a fresh install starts without them. They're in these folders in your home folder:
   - `~/.config/kuma-shell`: the bar, dock, launcher and other desktop settings, and bar widgets of your own
   - `~/.config/kuma-term`: Higuma's settings
   - `~/.config/kuma-files` and `~/.config/kuma-monitor`: Koguma's and Kamuy's open tabs and views
   - `~/.local/state/kuma-shell`: how often you open each app, which sets the launcher's order
4. Sign out and back in, so the desktop reads them.

Don't copy `~/.config/niri/local.kdl`. It holds the old computer's display settings. If you put your own niri settings in `~/.config/niri/user.kdl`, copy that.

The settings keep working when the new computer has the same version of kumaOS or a newer one. If it has an older version, use 45.15.0 or later, which ignores settings it doesn't know and keeps them in the file. kumaUI's guide to [its settings files](https://github.com/Letdown2491/kumaUI/blob/v0.18.0/docs/file-formats.md) has the details.

## Switch without erasing the disk

This is for Silverblue, Bluefin, Bazzite and similar systems. They use system images too, so you can replace the system and keep your files. **It may not work on your computer, so don't skip the backup.**

### 1. Check your system

Restart to finish any updates. Then run:

```console
$ rpm-ostree status
```

If it lists layered packages, or packages you removed or replaced, they can get in the way. Write them down, then return to your system's original packages:

```console
$ rpm-ostree reset
```

Restart, and make sure everything still works. Don't go on if your computer needs one of those packages to start or connect to the internet.

### 2. Keep your current system

This stops later updates from removing it:

```console
$ sudo ostree admin pin booted
```

If this shows an error, stop and start fresh instead. Keeping the old system doesn't back up your files.

### 3. Switch

[Check the kumaOS image's signature](../SECURITY.md#verifying-a-release) first. Your current system may not check it when you switch.

If your system has `bootc`, run:

```console
$ sudo bootc switch ghcr.io/letdown2491/kuma:niri
```

If it doesn't have `bootc`, use `rpm-ostree`. This command doesn't require a signature:

```console
$ sudo rpm-ostree rebase ostree-unverified-registry:ghcr.io/letdown2491/kuma:niri
```

If your system refuses the image, **don't turn off its security checks**. Start fresh instead.

When it finishes, restart.

### 4. Check that it worked

Sign in, then run:

```console
$ kuma doctor
```

Follow any advice it gives. It also checks that kumaOS will only accept its own system images if they have our signature. Automatic snapshots might not work after you switch, and `kuma doctor` tells you if they don't.

**What should stay:** your account, files, Wi-Fi networks and Flatpak apps.

**What changes:** apps that were part of your old system won't be there. Commands made for it, such as `ujust`, won't be either.

**What can cause problems:** your old desktop's settings, and system settings you changed in `/etc`, can stay. So can startup options you added. If something doesn't work, they could be why.

Next, learn [how to use kumaOS](using.md) and [make your own file](using.md#make-your-own-kumatoml).

## Go back

Only use this **after you've started kumaOS**, and before you install any more system updates:

```console
$ sudo bootc rollback
```

Then restart. If kumaOS won't start, or you've already updated it, choose your old system from the boot menu.

Going back doesn't undo changes to your files. Once you're sure you want to keep kumaOS, you can stop keeping the old system to free up space. Run `rpm-ostree status` and find the old system, counting from 0 at the top. Then run `sudo ostree admin pin --unpin` with that number at the end.

## More about your system

### Silverblue

Use the steps above. The GNOME apps and settings tools that are part of Silverblue won't be there after you switch. Apps you installed from Flathub should stay.

### Bluefin

Use the steps above. Bluefin's guide explains [how to remove layered packages](https://docs.projectbluefin.io/administration/). Its `ujust` commands won't work in kumaOS. Homebrew works in kumaOS too. After you switch, check that the packages you installed with it still work.

### Bazzite

Bazzite doesn't support switching between different desktops, and kumaOS uses a different one. **We recommend starting fresh.** kumaOS doesn't include Bazzite's gaming tools or NVIDIA's own driver.

Bazzite's guide explains [how to keep an old system or go back](https://docs.bazzite.gg/Installing_and_Managing_Software/Updates_Rollbacks_and_Rebasing/rolling_back_system_updates/).

### secureblue

**Start fresh.** secureblue [rejects container images by default](https://secureblue.dev/faq), except for those on its list. It also [doesn't include `sudo`](https://secureblue.dev/features), so the commands above won't work as written. We didn't find official steps for moving from secureblue to another system. Don't turn off its image checks to switch.

kumaOS uses some of secureblue's security settings, but not all of them. Before you move, read [how kumaOS protects your computer](concepts.md#security-settings).
