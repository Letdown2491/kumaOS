# Scripts and AI agents

This page is for scripts, AI agents, and other programs that run kuma.
Use `--json`, which also tells you what you can do next. Don't read kuma's normal messages, because they can change. Without `--json`, don't rely on exit codes either.

1. Run `kuma --json`. It returns the `state`, the `facts`, and a list of
   `actions`.
2. Choose an action and run its `cmd` exactly as it's written.
3. Run `kuma --json` again.

Each action has three fields: `rel` (what kind of action it is), `cmd`
and `why`. The fields in `facts` are always `config`, `image` and
`machine`. Every response has an `ok` field.

Match on `state` and on each action's `rel` and `cmd`. The `headline`, the text of each fact and each action's `why` are written for people, and their wording can change in any release.

**`kuma install` erases a disk, and you can't undo it.** Read
[Installing](#installing) before you use it.

## Check the computer

These commands don't change anything:

| Command | What it tells you |
|---|---|
| `kuma --json` | the computer's state and what you can do next |
| `kuma doctor --json` | problems and how to fix them |
| `kuma check --json` | whether `kuma.toml` is valid |
| `kuma diff --json` | what's different from `kuma.toml` |
| `kuma upgrade --check --json` | whether there's a new kumaOS release, and how it would be installed |
| `kuma update --check --json` | whether the base image has changed. If kuma builds the base itself, this lists the package updates and how serious any security fixes are. |
| `kuma snapshot --json` | the snapshots on this computer |
| `kuma backup --json` | where backups go, whether the password file is there, and when the last backup finished |
| `kuma hibernate --json` | how much space hibernation needs, and where its swap file would go |
| `kuma keymap status --json` | the keyboard layout each part of the system uses. Any differences are in `drift`. |

These also don't change anything unless you add `--yes`. They tell you
what would be replaced or removed:

- `kuma snapshot --restore <path> --json`
- `kuma backup --restore <path> --json`
- `kuma hibernate --off --json`

### `kuma doctor`

If a check fails, `ok` is false. `summary` counts the results. You always
get one JSON response, even when there's a problem.

Each check's `name` and `grade` are what to match on. `detail` and the fix's `why` are sentences written for people, and their wording can change in any release.

Some checks need administrator access. **If kuma can't run a check, it
gives a `warn`, not a `fail`.** The message usually says what it couldn't
check, but it might tell you what it guessed instead. For example, it
could say an update is waiting when it just couldn't check. Without
administrator access, treat `warn` as "unknown". For a definite answer,
run `sudo kuma doctor --json`.

To report a bug, use `kuma doctor --report`. It has everything in
`kuma doctor --json`, and adds:

- `kuma.version`
- `machine`, with `pretty_name`, `version_id`, `booted_image`,
  `booted_digest`, `staged`, `rollback` and `live_media`
- `declaration`, which is the `kuma.toml` the system was built from,
  without password hashes or the values of apps' environment variables

Reports leave out every account's password hash. kuma also hides anything
that looks like a password hash in a failed service's messages. If kuma
can't read the file, `declaration.omitted` says so, and the file's text
is left out.

**Check the report for anything private before you share it.** It can
still have things like your username and where your backups go.

### Computer states

`kuma --json` gives one of these in `state`:

| State | What it means |
|---|---|
| `live` | it's running from the installer |
| `no-config` | there's no `kuma.toml` yet |
| `config-invalid` | `kuma.toml` has a mistake |
| `not-built` | `kuma.toml` hasn't been built on this computer |
| `edited` | `kuma.toml` has changed since the last build |
| `stale-build` | the image needs to be built again, such as when a different kuma built it |
| `built` | the image is ready, but this computer isn't using it |
| `built-ahead` | there's a newer build than the system that's running |
| `staged` | a new system is waiting for a restart |
| `converging` | it's still setting itself up |
| `drifted` | something is different from `kuma.toml` |
| `in-sync` | it matches its settings, and nothing is waiting |

Later versions can add states. If you don't know one, use `actions` to
see what to do. Some states need more care:

- **`live`** means it's running from the installer. Nothing you do there
  is saved, and most `doctor` checks don't apply. The only action is
  `kuma install`. It doesn't include a disk, because it asks which one
  to use.
- **`converging`** means it's still setting itself up, such as installing
  apps the first time it starts. This can take several minutes. Don't run
  `kuma sync`, because it's already running. Wait, then run `kuma --json`
  again.

### Updates

`kuma upgrade --check --json` has a `status` of `current`, `behind` or
`unknown`. `current` is false for both `behind` and `unknown`. Read
`status` before you tell someone there's an update.

Its `lane` says how the upgrade would be installed:

- **`fetch`** downloads an image. It's used when the computer gets its
  image from a registry.
- **`delta`** builds on top of the new release. It's used when the image
  was built on that computer.
- **`none`** means there's no release for this computer, because it has no desktop. `ok` is true and there's no `status`. It gets updates from `kuma update` instead.

`lane` and these three values won't change.

`running` and `release` each have the `version` and `digest` of the system that's running and of the newest release. Either can be null if kuma can't tell.

`kuma upgrade --yes --json` has `staged`. When it's true, `version` is the release that starts after a restart. `kuma update --yes --json` also has `staged`, and `up_to_date`, which is true when nothing changed.

When kuma builds the base itself, `kuma update --check --json` has `updates`. If `checked` is true, `moved` lists each package that would change, with `name`, `from`, `to` and `severity`, and `security` counts the ones with a security fix. `severity` is null when no security advisory covers the package. If `checked` is false, kuma couldn't check, `error` says why, and there's no `moved`, so don't show that as "no updates".

`kuma update --check --json` has `waiting`: a list of the settings in `kuma.toml` that only a build brings and the running system doesn't have yet, each with `setting` (`system.locale`, `system.input_methods` or `packages.flatpak_remotes`) and `wants`: what the file asks for, as a string for the language, a list of names for input methods, or an object of store names and addresses for Flatpak stores the system doesn't have yet. `wants` is null when the file leaves out a language or input methods the system has. On a computer the installer just made, this is the language and typing support it was told. An empty list means nothing is waiting. `kuma update --yes` builds them in.

`kuma update` and `kuma update --check` have a `fedora_release` field,
with `current`, `changed`, `from` and `to`. **If `changed` is true, ask a
person before you install it, even if you normally install updates
automatically.** Don't use the number of packages to guess whether the
Fedora version will change.

Only `kuma update` can find a new Fedora version. With `--check`, kuma
doesn't download or build anything, so `changed` is always false, and
`from` and `to` are null. `current` is null if kuma can't tell which
version you have. This can happen if the base image isn't on the
computer. It doesn't mean the version is the same.

### Backups

`kuma backup --json` doesn't use the network, so you can run it often.

`kuma backup --list` contacts the backup storage. With `--json`, it shows
restic's own list, which isn't in kuma's usual format.

`kuma backup --restore` also contacts the backup storage if you don't add
`--from`. It picks this computer's newest backup. In the response,
`snapshot` is that backup and `host` is the computer it came from. The
next action includes `--from`, so it restores the same backup you just
checked.

## Make changes

These commands can make changes, and support `--json`:

`build`, `switch`, `update`, `upgrade`, `rollback`, `sync`, `add`,
`capture`, `remove`, `clean`, `hibernate`, `install`, `keymap apply` and
`dev install`

With `--json`, each one gives you one JSON response:

- **If it works,** `ok` is true and the exit code is zero. The response has the results and the next `actions`.
- **If it fails,** `ok` is false and `error` says what went wrong. The
  exit code isn't zero. The commands in
  [Check the computer](#check-the-computer) also do this if they can't
  run.

With `--json`, kuma writes each progress message to stderr as one JSON line with one key, `progress`, such as `{"progress": "Downloading the release (45.11.0)..."}`. The other lines on stderr come from programs kuma runs, such as podman and bootc. The `progress` key and the one-line shape won't change, but the sentence in it can change in any release, so show it to people rather than matching on it.

If a command needs `--yes` and you leave it out, it usually only shows
what would happen. The response has `"dry_run": true`.

**`kuma update` is different. Without `--yes`, it still builds the whole
image and replaces the one saved under the same name.** It just doesn't
choose it for the next restart. The response has `"dry_run": true`, but
also `"built": true`. To check for updates without changing anything,
use `kuma update --check --json`.

**Not every command needs `--yes`, so check its `--help` first.**

`switch`, `update`, `upgrade` and `rollback` need `--yes`. Even then, the
system you're using doesn't change until you restart.

`kuma sync --json` has a `baked_declaration_behind` field. **If it's
true, build next instead of running `sync` again.** `sync` is using the
older settings in the image, so it won't use your changes.

`kuma schema` gives you the JSON Schema for `kuma.toml`. It comes from
the code that reads the file, so the two always match.

## Installing

`kuma install` starts writing to the disk straight away, so there's
nothing to roll back to. It won't use a disk if something on it is
mounted.

**If there's no terminal, or you use `--json`, it's only a preview unless
you add `--yes`.** The preview shows:

- the disk and image it would use, and whether the image is already on
  this computer
- the partitions, in `layout`
- whether the disk would be encrypted, in `encrypted`
- what it would ask a person, in `asks`

**If there's a terminal,** it asks for anything that's missing. It then
asks you to type `erase` before it starts, even with `--yes`. With
`--json` but no `--yes`, it's still only a preview. **Agents must not
type `erase` unless a person tells them to.**

**If there's no terminal and you use `--yes`, it doesn't ask you to
confirm.** Use `--user`, `--hostname` and `--disk`, and send the
account's password on standard input. This keeps it out of your command
history and the list of running programs.

Some options change what it does:

- **`--encrypt`** encrypts the disk. Send two lines on standard input:
  the disk passphrase, then the account's password. Without a terminal,
  the disk is only encrypted if you use this option.
- **`--esp` and `--boot`** set the sizes of those partitions. kuma never
  asks about these. The defaults are 600M and 2G, and the preview shows
  the sizes in `layout`.
- **`--keymap` and `--timezone`** are optional. Without a terminal or
  these options, kuma uses the image's settings. `--keymap` only accepts
  layouts the installer offers. If you use a different one, kuma lists
  your choices. The disk passphrase has to be typed using this layout.
- **`--language`, `--input-methods` and `--browser`** answer the questions about language, typing other languages and the web browser. Without a terminal or these options, kuma keeps what the image already has, which on the published image is English (US), no input methods, and Zen. `--language` takes a locale such as `de_DE` or one of the installer's language names, and refuses one glibc doesn't have. `--input-methods` takes `none` or any of `chinese`, `japanese` and `korean`, separated by spaces or commas. `--browser` takes `zen`, `firefox`, `chromium` or a browser's Flatpak ID from that list. An image older than 45.16.0 can't take these answers, so the install stops before it erases anything if any of them differs from the image's own settings.
- **`--restore-host`** chooses which computer's backup `--restore` uses.
  Always include it if more than one computer uses the same backup
  storage. If kuma can't tell which computer to use when it first starts,
  it doesn't restore anything.

## Which kuma.toml it uses

Use `--config` to choose a file. Without it, kuma uses
`~/.config/kuma/kuma.toml`. If that doesn't exist, it uses `./kuma.toml`.
If both exist, it uses the first one and says so on stderr. Running
another command won't create either file for you.

With `sudo` or `pkexec`, if root doesn't have its own file, kuma uses the
file of the person who ran the command, and names it on stderr. **With
`pkexec`, it only does this for administrators** (members of the `wheel`
group), because someone else may have entered the password.

If there's no file, commands that only need to read one use the settings
in the image. This means `kuma update --yes` works on a new computer
without one. You need your own file to change settings. `kuma init`
creates one.

## Commands without JSON output

These commands create a file, print something else, or open an editor:

`init`, `generate`, `vm`, `iso`, `edit`, `schema`, `passwd`,
`completions` and `run`

If you put `--json` before one of these, as in `kuma --json init`, kuma
ignores it. Most also print a note on stderr, but there are two
exceptions:

- **`schema`** already prints JSON. It prints the schema for `kuma.toml`,
  not a normal response.
- **`run`** refuses `--json`. It runs another program, and gives you that
  program's output and exit code.

`kuma edit --print` tells you which `kuma.toml` kuma is using.

## See what kuma is running

Set `KUMA_TRACE=1` to see the programs kuma runs. For each one, kuma
prints how long it took and a short name on stderr. The JSON on stdout
stays the same. This is only for finding problems. We try to keep the
names the same so you can compare runs, but we may add more detail.

## Test a development build

`kuma dev install` copies programs you've built into `~/.local/bin`. The
system image stays the same. Before copying them, kuma checks that:

- there are no uncommitted changes
- your account built the files in `target/`
- each program's `--version` matches what's expected for that commit

**The version check runs each program.** That's why kuma won't use files
built by another account.

It keeps a record in `~/.local/share/kuma/dev-install.json`. This only
lists filenames, not folders, so cleaning up can't remove anything
outside `~/.local/bin`.

Once your image has reached the version the test build was made for, the
next `kuma upgrade --yes` or `kuma update --yes` removes the test build. A preview or a `--check` leaves it alone. `kuma doctor`
tells you if the record doesn't match what's on the computer.

`kuma doctor` also warns about kuma and kumaUI programs in `~/.local/bin` that have no record and differ from the system's. It accepts kumaUI programs built from the commit your copy of kuma uses, because building an image needs them there.

## Nostr

`kuma-nostr` controls the Nostr signer, `kuma-nostrd`. Its responses have
`ok`, and `error` if something goes wrong. Use `--json` to get JSON. If
it refuses a request, its exit code isn't zero. You can also use the
signer's socket at `$XDG_RUNTIME_DIR/kuma-nostr.sock`. It sends one JSON
response per line.

These commands only read information:

| Command | What you get |
|---|---|
| `kuma-nostr status --json` | under `vault`: whether there's a key (`exists`) and if it's `unlocked`, its public identity (`pubkey`), the `relays` it uses and the ones it's `connected` to, the pairing link (`uri`), and the automatic lock in `inactivity`, whose `remaining_secs` counts down to it |
| `kuma-nostr prompts --json` | waiting requests, with `id`, `app`, `method` and `summary`. If an app wants an event signed, `kind` and `kind_label` say what kind it is, `content` has its text, and `sensitive` is true when it touches identity, privacy or a wallet. `detail` has anything those don't cover, such as who a decryption is for, and `retries` counts how often the app asked again. |
| `kuma-nostr apps --json` | paired apps, each with its `pubkey`, access `level`, `paired_at`, `name`, `image`, `url`, requested permissions (`perms`), `revoked_at` if it's been revoked, `request_count` and `last_used_at` |
| `kuma-nostr log --json` | the last 500 requests, answers and pairings, which are kept after a restart, each with `at`, `app`, `method`, `summary` and its `verdict` |

**Keep pairing links private.** Someone else could use an unused link to
pair their own app.

Use these to answer requests. **Agents should only approve something if a
person tells them to:**

- `kuma-nostr approve --json <id>` allows a request. Adding
  `--remember 1` also allows the app to make the same kind of request for
  an hour. kuma doesn't remember Blossom requests that delete files or
  ask for more than one action, even with `--remember`.
- `kuma-nostr deny --json <id>` refuses it.

The desktop's signer panel follows the same rules. Approving a request
there or with a command can't raise an app's access level.

These commands make changes:

| Command | What it does |
|---|---|
| `generate` | makes a new key |
| `import` | imports a key from standard input. For an `ncryptsec`, send the passphrase on the second line. |
| `export` | makes an encrypted copy of the key. With `--json`, it's in the response instead of a file. |
| `touch` | restarts the automatic lock timer, without unlocking the signer |
| `bunker --json` | makes a one-time pairing link. It's in `uri`. |
| `connect --json '<nostrconnect-uri>'` | pairs an app using its own link |
| `revoke` | blocks an app but keeps its record |
| `unrevoke` | removes that block |
| `delete` | removes an app's record. It can pair again with a new link. |
| `level` | changes an app's access level |
| `label` | gives an app a name. This is used instead of the name it chose. |
| `rotate` | stops all unused pairing links from working |
| `lock` and `unlock` | lock or unlock the signer |
| `destroy` | deletes the key. Without `--yes`, it only shows what would happen. |

The signer's socket only accepts connections from the same account.
There's no option for putting a secret key on the command line. Keys come
from standard input or the keyring, so they don't end up in your command
history or the list of running programs.

The [Nostr guide](nostr.md) explains how everything works.
