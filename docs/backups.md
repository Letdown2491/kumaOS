# Backups and recovery

kumaOS can protect your files in two ways:

- **Snapshots** are copies on the same disk. Use them to get back a file
  you changed or deleted by mistake.
- **Backups** are encrypted copies stored somewhere else. Use them if
  your disk breaks or your computer is lost or stolen.

Snapshots can't help if the disk breaks. **For files you can't lose, use
backups too.**

## Snapshots

Our niri image has snapshots turned on. To turn them on in your own
`kuma.toml`, add this:

```toml
[snapshots]
enable = true
```

Then [build and switch](using.md#build-your-system). kuma takes a
snapshot of everyone's home folder each hour. It keeps the newest six,
then one a day for two more days. You can
[change this](configuration.md#snapshots).

Snapshots need a Btrfs disk, which the kumaOS installer uses. If you
moved from another system, run `kuma doctor` to check that they work.

### Get a file back

List your snapshots:

```console
$ kuma snapshot
```

See what would happen if you restored a file. Use its full path, starting
with `/var/home`:

```console
$ kuma snapshot --restore /var/home/me/Documents/notes.txt
```

This uses the newest snapshot that has the file. For an older one, add
`--from` and the snapshot's name. Nothing changes until you add `--yes`.

**Restoring replaces the current file.** If you need that version too,
copy it somewhere else first. You can restore folders the same way.

## Set up backups

Backups use [restic](https://restic.net/), which encrypts your files
before they leave your computer. You need somewhere to store them, such
as another computer, a server or a cloud storage service. Restic calls
this a repository. Its guide explains
[what you can use](https://restic.readthedocs.io/en/stable/030_preparing_a_new_repo.html).

**Keep the repository's password somewhere other than this computer. If
you lose it, nobody can open your backups.**

### 1. Add the repository to kuma.toml

Change `repo` to your repository's address. Don't put a password in it:

```toml
[snapshots]
enable = true

[backup]
enable = true
repo = "s3:https://storage.example.com/my-backups"
secret = "backup"
```

Snapshots need to be on, because kuma backs up a snapshot. That way,
files can't change partway through. Now
[build, switch and restart](using.md#build-your-system).

### 2. Save the password on this computer

In a text editor, make a file called `backup.env`. Add the repository's
password, and anything else your storage needs. For S3 storage, it looks
like this:

```
RESTIC_PASSWORD=your-long-password
AWS_ACCESS_KEY_ID=your-key-id
AWS_SECRET_ACCESS_KEY=your-secret-key
```

Put one setting on each line, with no spaces around the `=` or at the end
of the line. Don't use quotes, backslashes, backticks or `$` in a value.
kuma won't accept the file if you do.

Open a terminal in the folder with that file. Copy it to a place only an
administrator can read, then delete the first copy. The name has to match
`secret` in your `kuma.toml`:

```console
$ sudo install -d -m 0700 /var/lib/kuma/secrets
$ sudo install -m 0600 backup.env /var/lib/kuma/secrets/backup.env
$ rm backup.env
```

### 3. Make the first backup

```console
$ sudo kuma backup --init
```

This sets up the repository and backs up everyone's home folder, so it
can take a while. After that, kuma makes a backup every day.

### 4. Check that it works

See when the last backup finished:

```console
$ kuma backup
```

List the backups in the repository:

```console
$ sudo kuma backup --list
```

`kuma doctor` also warns you if backups stop working. Try restoring a
file now and then too.

### What's included

Backups include everyone's home folder, except for:

- `~/.cache`
- `~/.local/share/containers`
- Homebrew, in `/home/linuxbrew`

**`~/.local/share/containers` includes data in your Podman volumes.** If
you need that data, back it up separately.

Your desktop's settings are files in your home folder, so snapshots and backups include them. They're in `~/.config/kuma-shell`, `~/.config/kuma-term`, `~/.config/kuma-files`, `~/.config/kuma-monitor` and `~/.local/state/kuma-shell`. They aren't part of `kuma.toml`. kumaUI's guide to [its settings files](https://github.com/Letdown2491/kumaUI/blob/v0.18.0/docs/file-formats.md) lists each one.

Backups don't include saved Wi-Fi networks unless you add the second
line here to your `[backup]` section:

```toml
[backup]
network_connections = true
```

This puts your Wi-Fi passwords in the encrypted backup. To leave out more
folders, use [`exclude`](configuration.md#backup).

The people who run your storage can't read your files. They can see how
much you store and when you make backups.

## Get one file back from a backup

See what would happen first:

```console
$ sudo kuma backup --restore /var/home/me/Documents/notes.txt
```

This uses the newest backup from this computer. Add `--from` and an ID
from `sudo kuma backup --list` to choose another one. Add `--yes` to
restore the file. **This replaces the current file.**

## Make a recovery file

You'll need this file to restore to a new disk or computer. It has your
repository's address, its password and any storage keys:

```
RESTIC_REPOSITORY=s3:https://storage.example.com/my-backups
RESTIC_PASSWORD=your-long-password
AWS_ACCESS_KEY_ID=your-key-id
AWS_SECRET_ACCESS_KEY=your-secret-key
```

It follows the same rules as `backup.env`. Save it as `recovery.env`
**somewhere other than this computer**, such as a password manager.
Anyone who has it can open your backups and may be able to delete them.

Also keep a copy of your `kuma.toml`. The recovery file brings back your files, including your desktop's settings, but not your system settings.

## Restore your computer

**This erases everything on the disk you install to.** Before you start,
make sure the recovery file can open your repository. The installer only
checks that the file has the right settings, not whether they work.

1. [Start from the kumaOS USB installer](install.md#2-try-it-first) and
   connect to the internet. Use an installer with kuma 45.9.0 or newer.
2. Copy `recovery.env` to the live system. Open a terminal in the folder
   where you put it.
3. Find the name of the disk you want to install to:

   ```console
   $ lsblk
   ```

4. Start the installer. Replace `/dev/nvme0n1` with your disk:

   ```console
   $ kuma install --disk /dev/nvme0n1 --restore recovery.env
   ```

5. Answer the questions. **Use the same username as before,** so that
   your files go in the right folder. Keep your Wi-Fi connection if
   you're using one, because the first start needs the internet. If more
   than one computer uses the repository, enter the old computer's name.
6. Restart. Your files are restored before the login screen appears,
   which can take a long time.

**If the computer can't connect, it tries again the next time it
starts.** Sign in, connect to the internet, and restart before you open
any apps. The first try replaces files on the new system with the ones
from your backup. Later tries keep a file if it's newer than the backup's
copy, including settings that an app just saved.

**If kuma can't tell which computer to restore,** it doesn't restore
anything. Run this to see the names it found:

```console
$ journalctl -b -u kuma-restore.service
```

Choose one, then restart. Replace `old-name` with the computer's name:

```console
$ echo host=old-name | sudo tee /var/lib/kuma/restore-request
```

Give each computer its own name. kuma can't tell two computers apart if
they have the same name.

After you restore, backups aren't on yet. Copy your `kuma.toml` back,
then do steps 1 and 2 of [Set up backups](#set-up-backups) again, with
the same repository. Skip step 3, because the repository already exists.
The next daily backup adds to it. To make one now, wait until you have a
snapshot, then run:

```console
$ sudo systemctl start kuma-backup.service
```

Run `kuma backup` to check that it finished.
