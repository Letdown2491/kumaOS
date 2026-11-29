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
working, and their meaning doesn't change.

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

**We also announce other changes that could break something.** This
includes renaming a command, option or JSON field, or changing what a
setting means. If an update can't read your `kuma.toml`, it stops instead
of guessing.

## What can change at any time

We don't make promises about these:

- **`kuma.lock`:** kuma creates this file. Any release can replace it.
- **Exit codes:** scripts should read the `--json` output instead.
- **Messages:** the wording of anything outside `--json` can change.
- **The installer's files and volume label:** each release's installer
  works on its own.
- **`kuma generate`:** what it prints can change.
- **`KUMA_TRACE` names:** we try not to change them, so you can compare
  runs. We may add more detail.
- **`~/.config/niri/local.kdl`:** this is your file. Your settings in it
  can override newer kumaOS defaults. kuma can't check for that, because
  niri can't show the combined settings.
- **Your own dconf settings:** kumaOS only sets the system's defaults. It
  never reads or changes your settings. If you've changed one, yours is
  used even if our default changes. This includes settings that Flatpak
  apps read from the desktop.

## What 44.0 doesn't do

These are choices we made for 44.0. We're not promising that they'll
never change, and the first two have issues where we're discussing them.

### NVIDIA's own driver

NVIDIA cards use the open source nouveau driver. If you add
`akmod-nvidia` to a standard kumaOS build, the build fails. That package
isn't in the sources kuma uses.

There are two main ways to add NVIDIA's driver, and both have problems.
We could use driver files built by another project, but we'd have to
trust files that we can't check with our own signatures. Or we could
build the driver ourselves, but then any kernel update could make the
build fail.
[#138](https://github.com/Letdown2491/kumaOS/issues/138) has the
discussion.

### Other disk layouts

The installer always creates three partitions: one for EFI, one for
`/boot`, and one that uses the rest of the disk. You can choose the size
of the first two. Hibernation relies on this layout.

The installer can't add more partitions, use RAID or LVM, or install
kumaOS next to another system.
[#137](https://github.com/Letdown2491/kumaOS/issues/137) has the
discussion.

### More than one main account

An image has at most one main account, in `[user]`. You can add as many
others as you want in `[other_users.<name>]`. They have the same settings
as the main account, except `name`. The name is in the section heading
instead.

The main account is the one the installer asks about. Leave it out of
any image you share. `[user]` will always work, because older files use
it.

### Identical builds and a full parts list

If you build the same `kuma.toml` twice, the images might not be exactly
the same. We also don't publish an SBOM, which is a full list of what's
in an image. `kuma.lock` lists package versions, but it doesn't replace
either of these. Our [security page](../SECURITY.md#what-we-dont-do-yet)
covers this too.

### Signing your own images

We sign the images we publish. kumaOS computers refuse any image from our
address that isn't signed with our key. kuma doesn't sign images you
build, so you'd need to do that yourself.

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
