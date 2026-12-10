# Our compatibility promises

This page says what will keep working when you update kumaOS, and what
might change. We made these promises starting with kumaOS 44.0. **If one
of them is broken, that's a bug.**

The first number in a kumaOS version is the version of Fedora it uses.
For example, 45.x uses Fedora 45. The other numbers are for kumaOS
releases that use that version of Fedora.

A new first number doesn't let us break these promises. We can only end
one in a release that comes after we've announced it, as explained in
[How we make changes](#how-we-make-changes).

## The two promises

### Your kuma.toml keeps working

If any release of kuma accepted your `kuma.toml`, every later release
will accept it too. New settings are always optional. Old settings keep
working, and their meaning doesn't change. This includes `[user]`, which
sets up the main account.

This doesn't work the other way around. An older kuma might not know
about a newer setting. If so, it stops and tells you instead of ignoring
the setting. Update kuma to fix it.

**How we check:** `tests/declarations/` has real files from v0.4.0
onward. Our tests make sure kuma can still read all of them.

### Your computer keeps starting after an update

You can update a working kumaOS computer from one release to the next,
and it will still start.

We don't promise that you can skip several releases at once. If your
computer is further behind, update it one release at a time.

**How we check:** each time we publish an image, we install the previous
release in a virtual machine and upgrade it.

## What stays the same

- **`kuma.toml`:** your files keep working, as explained above.
  `schema_version` has never changed, and it won't.
- **Commands and options:** every command and option in 44.0 keeps
  working in later releases and means the same thing. We can add new
  ones.
- **`--json` output:** we can add fields, but we don't remove any. A
  program that can read the output from 44.0 can read it from later
  releases too. This doesn't cover
  [commands that don't have JSON output](agents.md#commands-without-json-output).
  That list is part of this promise.
- **Exit codes with `--json`:** the exit code is zero when `ok` is true, and isn't zero when `ok` is false. This is true of `kuma` and `kuma-nostr`.
- **Published images:** once we publish an image with a version tag, we
  never delete, move or change that tag. People's computers and our
  upgrade tests use them.

## How we make changes

**We can add things in any release.** This includes commands, options,
JSON fields, optional settings and `kuma doctor` checks.

**We announce it before we remove something.** The changelog says what
we're removing and what to use instead. kuma might also show a warning.
It keeps working until the release that removes it, which is always a
later one.

So far we've removed one thing this way: the COSMIC desktop, announced in 45.9.0 and removed in 45.10.0. A `kuma.toml` that still asks for it stops with a message that links to [the steps for moving to niri](desktops.md#move-from-cosmic-to-niri).

One removal skipped the notice: the Anaconda installer that plain `kuma iso` used to make, removed in 45.10.0. In the same release, the live installer learned to carry your image and install it without a network, so it does everything the old one did. The old one was built by a tool whose project had been archived, and our tests never built or installed it. `kuma iso` now makes the live installer, and `--live` is still accepted.

**We also announce other changes that could break something.** This
includes renaming a command, option or JSON field, or changing what a
setting means. If an update can't read your `kuma.toml`, it stops instead
of guessing.

## What can change at any time

We don't make promises about these:

- **`kuma.lock`:** kuma creates this file. Any release can replace it.
- **Exit codes without `--json`:** scripts should read the `--json` output instead.
- **Messages:** the wording of anything outside `--json` can change.
- **The installer's files and volume label:** each release's installer
  works on its own.
- **`kuma generate`:** what it prints can change.
- **`KUMA_TRACE` names:** we try not to change them, so you can compare
  runs. We may add more detail.
- **`~/.config/niri/user.kdl`:** this is your file. Your settings in it can override newer kumaOS defaults. kuma can't check for that, because niri can't show the combined settings.
- **`~/.config/niri/local.kdl`:** the desktop keeps your display settings and its own keys here, and rewrites it. It stops saving display settings if it finds anything else in the file, so put your own settings in `user.kdl`.
- **Your own dconf settings:** kumaOS only sets the system's defaults. It
  never reads or changes your settings. If you've changed one, yours is
  used even if our default changes. This includes settings that Flatpak
  apps read from the desktop.

## How we check our promises

- Our tests read real `kuma.toml` files from v0.4.0 onward.
- Other tests check the exact fields in kuma's `--json` output. They fail
  if one is renamed or removed.
- Each time we publish an image, we upgrade the previous release to it in
  a virtual machine. The virtual machine has to start again afterward.
- `kuma doctor` checks that your computer refuses unsigned images from
  our address.
- The changelog lists every change that people will notice, and what they
  need to do differently.

## Security

Our [security page](../SECURITY.md) says what kumaOS trusts and how to
check downloads. It also says what happens if we lose or replace our
signing key. That page and this one go together, and neither one
overrides the other.
