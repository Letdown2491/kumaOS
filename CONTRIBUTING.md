# Contributing

This page is for people working on kuma itself. If you just want to use
kumaOS, start with [Using kumaOS](docs/using.md).

These pages can help too:

- [CONTEXT.md](CONTEXT.md) explains the words we use in the code.
- [How kumaOS works](docs/concepts.md) explains how it's built.
- [docs/adr/](docs/adr/) explains some past decisions.
- [docs/dev/research/](docs/dev/research/) has older research. Each file
  has a date, and may be out of date.

## Run the tests

Some computers don't have a C compiler, including ones running kumaOS.
This script runs the tests in a container that has one:

```console
$ scripts/test.sh
$ scripts/test.sh --test json_shapes
```

The container uses the Rust tools and downloads in your home folder. If
you build in the container, don't run `cargo` outside it in the same
checkout. The two can break each other's files in `target/`.

Before you push, make sure that these pass:

```console
$ cargo fmt --check
$ cargo clippy --locked --all-targets -- -D warnings
$ cargo test --locked
```

**In a pull request, only say that a check passed if you ran it.**

## Write for people

This applies to the docs, the changelog, and anything kuma shows people:

- Say what to do first, then explain why if it helps.
- Use short sentences and everyday words. If you need a technical word,
  explain it the first time you use it.
- Warn people before a step that could delete something or is hard to
  undo.
- Don't use em dashes, slogans or inside jokes. Comments in the code can
  use em dashes.
- Don't mention your own computer, name or files. In test data, use
  `user@host`.

Tests check the commands and TOML examples in the guides. If you add a
command, also add it to `WALKTHROUGH` in `src/config.rs`. If you add a
setting, add it to the [settings reference](docs/configuration.md).

## Change what goes in an image

The files in `src/containerfile/goldens/` are saved copies of what kuma
generates. A test fails if the output changes.

If you meant to change it, update them:

```console
$ UPDATE_GOLDENS=1 cargo test
```

**Read every change before you commit it.** It's what will change on
people's computers. kuma's version is left out, so it won't show up as a
change.

ShellCheck runs on our shell scripts and all the scripts kuma generates.
To save the generated scripts so you can check them yourself:

```console
$ KUMA_DUMP_SCRIPTS=/tmp/scripts cargo test --bin kuma dump_the_generated_scripts
```

## Change kuma.toml

**Every `kuma.toml` that worked in an older version has to keep
working.** See the [compatibility promises](docs/contract.md). New
settings have to be optional.

If you change an example, also copy it to `tests/declarations/`. Put the
next version in its name.

You can add a setting to an existing section, because older versions
refuse settings they don't know.

**Open an issue before you add a new top-level section.** Two rules get
in each other's way:

- Older versions of kuma ignore the new section when they run
  `kuma upgrade`, and can remove it. They only stop if the new file has a
  higher `schema_version`.
- kuma only accepts files whose `schema_version` is exactly
  `CURRENT_SCHEMA`. **If you only increase that number, every existing
  `kuma.toml` stops working.**

## Smoke tests

`scripts/smoke.sh` builds and tests real images:

| Command | What it does |
|---|---|
| `scripts/smoke.sh` | Checks and builds every example. |
| `scripts/smoke.sh --install` | Also installs to a disk image and checks it. Needs `sudo`. |
| `scripts/smoke.sh --boot` | Also starts each example in a virtual machine. Needs `sudo` and KVM. |
| `scripts/smoke.sh --boot niri` | Does this only for the niri example. |
| `scripts/smoke.sh --iso` | Builds the live installer and starts it in a virtual machine. |
| `scripts/smoke.sh --published ghcr.io/letdown2491/kuma:niri` | Installs and starts an image we've published. |

Some options add to those tests:

- With `--published`, `--upgrade-to <image>` tests an upgrade.
- With `--published`, `--encrypted` tests an encrypted disk.
- With `--published`, `--hibernate` tests hibernation. Add
  `--secure-boot` to check that Secure Boot blocks it.
- With `--boot`, `--delta` tests `kuma upgrade` on a system that was
  built locally.

The comments at the top of the script explain the other options.
**`--published-delta` deletes all of root's Podman images, containers and
volumes.** It only runs on GitHub's own runners. Don't change the check
that stops it from running anywhere else.

Tests that use `sudo` can leave files owned by root in `vm-smoke/`. If
those stop your next container build from working, delete the folder.

## Automated checks

The files in `.github/workflows/` are the full reference:

- **`ci.yml`** runs the quicker tests on version tags, pushes to `main`
  and pull requests, unless they only change `site/`. It also builds
  every example, except on tags. Longer virtual machine
  tests run each day, or when someone starts them by hand. They cover
  starting, installing, upgrading, hibernating, restoring and the live
  installer. A daily report treats a skipped test as a failure. A new
  push to a pull request stops its older run. Tests reuse the last
  kumaUI build until `.github/actions/kuma-shell/action.yml` changes.
  Releases always build it again.
- **`rolling.yml`** tests making a release each time something other
  than a Markdown file, the license or `site/` changes on `main`. It
  doesn't publish anything.
- **`site.yml`** checks the website in `site/` for broken links, missing images, private names, and anything loaded from another site. Pull requests are never published. Changes on `main` are published to getkumaos.com only if the repository variable `PUBLISH_SITE` is `true`, and only once every file the site links to in our releases can be downloaded. A new version's site waits for its release page, and publishes when that page goes up, which starts `site.yml` on `main`. To check it yourself, run `python3 -I scripts/check-site.py site`. This doesn't check for private names, so look for those before you push.
- **`release.yml`** makes the release files.
- **`publish-tag.yml`** and **`publish.yml`** build, test and publish
  the niri image for each version tag.
- **`published.yml`** installs, starts and upgrades published images.
- **`scope-check.yml`** checks which files a pull request changes.

We set the exact commit for other people's GitHub Actions and the exact image for some tools, so they can't change without us knowing. When Dependabot suggests an update, check what changed before you merge it.

### Pull request scope

You can list the files your pull request should change. Add one line to
its description that starts with `Scope:`:

```
Scope: src/nostr/, .github/workflows/release.yml
```

The check fails if you change anything else, or if there's more than one
`Scope:` line. If you don't add one, you'll only get a notice.

## Test your changes

`kuma --version` shows the commit it was built from. `-dirty` means there
were changes that hadn't been committed. Commit your work before you
build something you plan to install or share.

`kuma build` uses the `kuma` you run, which may not be the one you just
built. It also copies other programs from the same folder, and stops if
their versions don't match. **`KUMA_ALLOW_KUMAUI_MISMATCH=1` skips that
check. Only use it if you meant to mix versions.**

[Building your own image](docs/building.md) explains `kuma vm` and
`kuma iso`. These can help while you're working on kuma:

- To use SSH with the virtual machine, run
  `ssh -p 2222 kuma@localhost`. The password is `kuma`.
- After you build a new image, `kuma vm --rebuild` starts over with a new
  disk. `kuma vm --apply` updates the virtual machine that's running, and
  keeps its data.
- The live installer needs UEFI and 3D graphics. In QEMU, use
  `-device virtio-vga-gl -display gtk,gl=on`.
- To look inside an image, run
  `podman run --rm -it localhost/kuma:latest bash`.

Most of the installer's disk work is in one script, generated by
`src/partition.rs`. Never test it on a disk you want to keep.

To test a build on your own kumaOS computer, use `kuma dev install`. It
leaves the system's copy of kuma alone. The test build is removed once
your system has caught up with it.

## Release a new version

Before you tag a version:

1. Change the version in `Cargo.toml`, then update `Cargo.lock`:

   ```console
   $ cargo update -p kuma --offline
   ```

2. In `CHANGELOG.md`, change `Unreleased` to the new version. Add a new
   `Unreleased` section for the next one. Only include changes that
   people using kumaOS will notice. Say what changed, and what they need
   to do differently. If they won't notice anything, say that in one
   line.
3. Commit all three files. Once you have approval, push them to a branch named after the version, such as `release-45.15.0`, with `git push origin HEAD:refs/heads/release-45.15.0`.
4. Run `ci.yml` by hand on that branch, with the longer tests turned on, and wait for every check to pass. Pushes and tags don't run the hibernation test.

   ```console
   $ gh workflow run ci.yml --ref release-45.15.0 -f heavy=true
   ```

5. Once you have approval, push the same commit to `main`, then add the tag and push it. Run these from that commit, and only push the tag if `main` went up. Delete the branch once the release is out. For example:

   ```console
   $ git push origin HEAD:main
   $ git tag v45.15.0
   $ git push origin v45.15.0
   ```

The tag has to match the version in `Cargo.toml`, and that version needs
a section in the changelog. If not, the release stops.

Pushing the tag starts two workflows at the same time. `release.yml`
makes the release files and puts them in a draft. `publish-tag.yml`
starts `publish.yml`, which builds, tests and publishes the niri image.
Whichever finishes last publishes the release page, so people only see a
release when they can install it.

If `publish.yml` fails, the release page stays hidden. If publishing the
page itself fails, run that job again.

**A version can't be replaced once its image or release page has been
published.** GitHub also stops version tags from being moved or deleted.
To fix a published version, release a new one. If the code needs a fix
before the image is published, release a new version for that too.
Otherwise, the release files and the image won't come from the same code.

The release has five downloads: `kuma`, `kuma-nostrd`, `kuma-nostr`,
`nip46-relay` and the live installer. Each one has a checksum and a
signature, so there are 15 files in all. The release page isn't published
until it has all of them. The filenames don't include a version, so links
to the latest release keep working.

### Practice a release

These don't publish a release or change the image tags people use:

- **The release files:** run `release.yml` from a branch with
  `attach_iso` turned on.
- **The image:** run `publish.yml` with `promote` turned off. It builds
  the image, signs it, and tests it using a temporary tag.

### Publish an image by hand

Use this if the image for a tagged version wasn't published. **If the
problem was in the workflow, and not in kuma, start `publish.yml` from
`main`.** A tag uses the workflow from when it was made, without any
later fixes. Everything else has to match the tag, except `scripts/`,
`site/` and Markdown files. The `kuma-shell` action has to match too, because it
chooses which kumaUI goes in the image. If something else has changed,
`publish.yml` stops before it builds. Release a new version instead.

Before it publishes, it runs `scripts/publish-audit.sh`. This stops the
image from being published if it finds accounts, a computer name, SSH
keys or folder names from the computer that built it. You can check your
own image too:

```console
$ ./scripts/publish-audit.sh localhost/kuma:latest
```

If someone published an image by hand, the old `publish-tag.yml` run
still shows as failed. Check the published image and its signature, not
that old result.
