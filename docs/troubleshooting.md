# Fixing problems

Start with a checkup:

```console
$ kuma doctor
```

It lists any problems first, each with a `Fix:` line showing the command to run, then one `ok` line for each group of checks that's fine. Some checks need administrator access. If one couldn't be checked, run `sudo kuma doctor`.

## The USB stick doesn't show up in the boot menu

kumaOS only starts in UEFI mode. If your computer is set to start older systems, called Legacy, CSM or BIOS mode, it skips the kumaOS USB stick, so the stick is missing from the boot menu or the computer starts your old system instead.

1. Restart and open the firmware settings. The key is usually F2, F10, F12, Del or Esc, and the computer often shows it on screen as it starts.
2. Find the boot settings and turn off CSM, Legacy or BIOS mode, or set the boot mode to UEFI.
3. Save, restart, and pick the USB stick from the boot menu.

Switching modes can stop your old system from starting, so do it when you're ready to install, after you've [backed up your files](moving.md#before-you-start). Installing kumaOS erases the disk anyway.

If there's no UEFI setting at all, the computer is probably from before about 2012, and kumaOS can't run on it.

## The computer won't start after an update

After an update, kumaOS checks that the new system starts properly. If
that fails three times, it goes back to the previous system by itself.
Let it restart.

You can also pick the previous system from the boot menu. Once you're
signed in, run `kuma doctor` to see what happened. If you picked the
previous system yourself, [go back to it](using.md#go-back-to-the-previous-system)
so that it starts every time.

If both systems fail, the cause may not be the update. Check your disk
and other hardware. If you need to reinstall, you can
[restore your files from a backup](backups.md#restore-your-computer).

## My apps are missing after I install

They're probably still downloading. Run `kuma`. If it says `converging`,
give it time. If you installed without the internet, they download once you connect. If it doesn't say `converging`, check your internet connection, then run:

```console
$ kuma sync
```

## I changed kuma.toml, but nothing happened

1. See which file kuma is using:

   ```console
   $ kuma edit --print
   ```

2. Check it for mistakes. This also shows which file your app lists come
   from:

   ```console
   $ kuma check
   ```

3. If you changed `flatpak` or `brew`, run `kuma sync`. If that doesn't
   work, make sure your username is in `[user]`, then
   [build, switch and restart](using.md#build-your-system).
4. For most other changes, you always need to build, switch and restart.

kuma looks for `~/.config/kuma/kuma.toml` first, then for `kuma.toml` in
the current folder. `kuma sync` only uses the first one. It must belong
to you, and nobody else can have permission to change it. To fix the
permissions, run:

```console
$ chmod go-w ~/.config/kuma/kuma.toml
```

## The Update button doesn't work

This section is about kumaOS 44.6.0 to 45.8.0. From 45.10.0, Kuma Updates on the bar installs both kinds of update.

From kumaOS 44.6.0 to 45.8.0, `kuma build`, `kuma update` and the Update
button don't work with the copy of kuma that comes with niri. If
`kuma build` says `it is not beside the running kuma`, this is why.

To fix it, download the new kuma and use it to upgrade. **Don't use the
kuma you already have if you've ever built your own system.** Its upgrade
can leave out parts of your setup.

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64-unknown-linux-musl
$ chmod +x kuma-x86_64-unknown-linux-musl
$ ./kuma-x86_64-unknown-linux-musl upgrade --yes
```

Don't put `sudo` in front. To make sure the download came from us, see
[Verifying a release](../SECURITY.md#verifying-a-release). Restart when
it's done. You can then delete the file you downloaded.

Check that you have 45.9.0 or newer:

```console
$ kuma --version
```

## An app update didn't install

Updates wait if your battery is low or you're on a metered connection.
To update now, run `kuma sync`.

To stay on your current version of a Flatpak app, use `flatpak mask` and
its ID. For a Homebrew tool, use `brew pin` and its name.

## A system file I changed is ignoring updates

When you change a file in `/etc`, kumaOS keeps your version. Future
updates to that file won't replace it. `kuma doctor` lists any files
this affects and shows how to put the system's version back.

Use the command it gives you. **Don't delete the file.** kumaOS would
remember that too, and the file would stay missing.

## Hibernation doesn't work

Run `kuma doctor`. It can tell if Secure Boot is blocking hibernation or
if its settings are wrong. Start hibernation from the desktop, because it
doesn't work over SSH.

To change the size of the space it uses, turn it off, then turn it on
again with `--size`, such as `--size 16G`.

## Backups stopped working

See when the last one finished:

```console
$ kuma backup
```

Then run `kuma doctor`. It can tell if the password file is missing or
the last backup is too old. To test your connection to the repository,
run:

```console
$ sudo kuma backup --list
```

## Nostr won't unlock

See [If it won't unlock](nostr.md#if-it-wont-unlock).

## The computer doesn't answer ping

That's on purpose. kumaOS ignores ping, so use another way to check that
it's online. SSH works if you've
[allowed it](using.md#remote-access-with-ssh).

## An AppImage won't open

Make sure it's allowed to run:

```console
$ chmod +x ./app.AppImage
```

kumaOS already includes FUSE 2, which many AppImages need.

## A Thunderbolt dock or device doesn't work

On most computers from the last few years, kumaOS approves a new Thunderbolt device as soon as you plug it in. Some older computers need you to approve it once. With the device plugged in, list it, then approve it with the ID that `boltctl list` shows:

```console
$ boltctl list
$ boltctl enroll <ID>
```

kumaOS remembers the device after that, including after updates.

## NVIDIA graphics

kumaOS uses nouveau, the open source driver. NVIDIA's own driver isn't
available yet. Don't add `akmod-nvidia` to your `kuma.toml`. kuma's
package sources don't have it, so the build will fail. You can follow the
plans in [#138](https://github.com/Letdown2491/kumaOS/issues/138).

## Report a problem

If this page doesn't help,
[open an issue](https://github.com/Letdown2491/kumaOS/issues). Tell us
what you did, what you expected and what happened instead.

This command makes a report you can add to the issue:

```console
$ kuma doctor --report > kuma-report.json
```

**Open the file and read it before you share it.** It has details about
your computer and a copy of the settings it was built with. kuma removes
the password hashes from those settings, and the values of the
environment variables you set for apps. Remove anything else that's
private, such as names, comments or network addresses.

If it's a security problem, don't open an issue. Follow the steps in
[Security](../SECURITY.md#reporting-a-vulnerability).
