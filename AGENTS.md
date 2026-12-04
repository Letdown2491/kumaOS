# agents

## Building and testing

This host has no C compiler and no glibc development files: `cargo build`
and `cargo test` cannot link here, not even for build scripts. The build
environment is the `kuma-dev-gcc` container, which carries gcc and shares
the toolchain:

```
# from the checkout's root; ~ is this machine's home, which is the
# only identity the tree is allowed to carry
podman run --rm -v "$PWD":/kuma:Z \
  -v ~/.cargo:/mnt/cargo:Z -v ~/.rustup:/mnt/rustup:Z \
  -w /kuma -e RUSTUP_HOME=/mnt/rustup -e CARGO_HOME=/mnt/cargo \
  localhost/kuma-dev-gcc bash -c 'export PATH=/mnt/cargo/bin:$PATH; cargo test'
```

Host `cargo check` is a trap, not a shortcut: it works until the
container rebuilds `target/`, then poisons the shared artifacts in both
directions. Build and test in the container only.

`rust-toolchain.toml` pins the Rust version, and the container's rustup installs it on first use, so local checks run on the same compiler as CI and the release builds. Moving to a new Rust changes that file and the `toolchain:` line on every `dtolnay/rust-toolchain` step in `.github`; a test fails if they differ. `rust-version` in Cargo.toml is a different thing: the oldest Rust kuma still builds with, checked by CI's `oldest-rust` job.

## Commit before build

Commit everything first, then build. The build script stamps the working
tree's identity into the binary (`build.rs`): an uncommitted tree ships a
`-dirty` binary, and a binary installed locally with that stamp is one
that answers for code no commit describes. The tree that produced a
running binary should always be a commit you can name.

## Pushes wait for the user

A PR body claims the gates it ran and no others. The Nov 2026
adversarial round's seven bodies each said "full suite green, clippy
clean" — honestly — and three of the seven still failed the battery's
`cargo fmt --check` step, because no one in the loop ran it. Run
`cargo fmt --check` beside `cargo test` before a branch is pushed;
the claim names the gate, the gate does not name itself.

And the audit's tracked-file scan reads the tree's prose too: a test
fixture's comment field carried the builder's identity once (a key
comment in a validation test), and the scan caught it. Fixtures speak
`user@host`; a name rides in where prose is expected as easily as in
a commit message.

Commits are the agent's to make — the tree stays clean and every change
is named by a commit — but `git push`, branch or tag, moves only on an
explicit go: a branch push starts a 35-minute battery, and a `v*` tag
starts the release road — the release files and the niri image publish
with its validation battery, side by side, and whichever finishes last
publishes the release page (the tag road is niri-only, and COSMIC
was removed in 45.10.0) — and neither
is the agent's call to spend. And when a battery is red and a fix is
ready: the fix commits, but the push waits until the running workflows
have all concluded — a mid-battery push cuts the remaining laps off
mid-flight, spends the runners, and throws away the signal the lap was
midway through producing. One battery at a time, read to the end.
The gates a push claims are the gates the host runs: `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings`, and `cargo test`
beside each other before any push — 45.6.0's first push claimed green
and shipped red because clippy ran only in CI.

## Come home after a release (45.8.0)

After a release promotes, the build machine comes home: `kuma upgrade
--yes` delta-builds the declaration onto the published release and
stages it. The machine that authored the release boots the fleet's
bytes instead of a localhost cousin. First production run was 45.7.3's
tail (the lane itself is #38/#44 machinery, never used by its own
author before then). Candidate testing before the tag stays on the
local road — compose, verify the digest and the packages inside, `kuma
switch` — which 45.7.3 proved: the machine validates the candidate,
the battery validates the publish. Two facts the ritual lives with:
the staged delta carries the declaration's lock, not the release's
package updates (the next `kuma update` picks those up), and `kuma
upgrade --check` on a delta-lane machine cannot say "current" — the
machine's own digest never equals the release's, so the check answers
"run it anyway; a rebuild that reproduces what runs stages nothing."

## The nostr layer's dev loop (44.4.0)

The daemon on a kuma machine is deployed from the checkout: a user-level
drop-in (`~/.config/systemd/user/kuma-nostrd.service.d/override.conf`)
re-points `ExecStart` at `target/release/kuma-nostrd`, marked TEMPORARY
until the image ships the fixed daemon. Since 45.2's dev install,
`kuma dev install` performs this ritual as its daemon step: it stages
the nostr road's binaries beside kuma (their `--version` is held to the
checkout's version, the same rule the image's staging gate uses),
writes the override at the staged binary, and restarts the unit only if
it was running; the lease's retirement removes the override, so
`kuma upgrade` puts the daemon back on the image's binary. The manual
road below still works and is the fallback. So the deploy is: commit,
then `cargo build --release` in the container, then
`kuma dev install ~/Documents/kuma` — which stages the CLI and every
sibling into `~/.local/bin` (the home the stamp gate resolves them
beside the running kuma) with a receipt, and restarts the daemon only
if it was running. Do NOT `cargo install --path .`: that deposits
copies in `~/.cargo/bin`, which PATH resolves ahead of both the
image's binary and `~/.local/bin`, and a 45.5.0 copy from the Nov 2026
ritual impersonated the CLI across a whole 45.6.0 upgrade (the
doctor's `cargo bin` check exists because of that class — found
2026-11-10, hit again 2026-11-20; the road is retired, and its
deposits are the one artifact no receipt or gate can see).

## The desktop shell's dev loop (44.4.0)

The shell is the kumaui tree (`~/Documents/kumaui`), not this repo: a
GPUI program whose binary lands at `/usr/bin/kuma-shell` in the image.
Build and test only inside its `localhost/kuma-dev-rust` container
(`./scripts/build.sh build --release`; bare, the script runs `cargo`
with no subcommand and prints its help), never on the host — this
machine has no C compiler, and a host build poisons shared target
artifacts. The dev-deploy override retired with 44.9.0's corrected
compose: the service runs the image's binary, and a dev build is
verified by hand — stop `kuma-shell.service`, run
`~/.local/bin/kuma-shell` by hand, start the service again. A raw `cp`
over a running binary fails with "Text file busy"; the build script's
`.new` + `mv` rename works and is why a hand-run shell survives the
next build's install. Two shells cannot share the layer surfaces or
the logind lock listener, so a quiet moment is a requirement, not a
preference.

An image build stages the release binaries from beside the kuma that
runs the build — `current_exe()`'s siblings (`~/.local/bin` in
practice): five kumaui binaries (`kuma-shell`, `kuma-greeter`,
`kuma-files`, `kuma-term`, `kuma-monitor`), their three `.desktop`
entries and three icons, plus the nostr pair and `nip46-relay` ALWAYS
(44.10.0 ships the layer in every image; the preset decides
enablement). A *missing* sibling fails the staging loudly ("it is not
beside the running kuma"); a *stale* one fails too since the stamp gate
(#42): every staged binary must answer `--version` matching what the
build claims it is — the kumaui five against the action file's pin
(version AND commit sha), the nostr pair against this kuma's own
version. `KUMA_ALLOW_KUMAUI_MISMATCH=1` lets a deliberate mismatch
through, loudly — that override, not the old silent compose, is the
44.9.0 story's residue (Oct 17's kumaui shipped under the new version's
name because staging checked presence, not identity). So a kumaui pin
ride is a four-step road: commit the ride in kumaui, build in the
container at that commit (v0.4.1's first binaries stamped the commit
*before* the release commit because the build ran first — a stamp that
names no commit in the checkout is the tell; rebuild after the commit
lands), refresh the siblings beside the running kuma, bump the pin in
`.github/actions/kuma-shell/action.yml` and rebuild kuma so the pin the
binary carries is the ride it stages, recompose. The gate verifies the
image's stamps itself; the human check
(`podman run --rm --entrypoint /usr/bin/kuma-shell localhost/kuma:latest --version`)
is a spot-check, not the gate.

A session death that reaches the greeter with clean teardown — portals
stopping in order, no crash, no OOM, no signal in the journal — is not
a crash: niri's stock `Mod+Shift+E` exit dialog confirms in two
presses and the only log line is "quitting after confirming exit
dialog". Grep that line before diagnosing hardware; 2026-10-19
produced two in three minutes and the journal had no third fact to
offer beyond the confirmation line itself.

## The gpui host API's loaded facts (each learned the hard way)

- A Luau local read before its declaration exists resolves to the
  global — nil. The panel forward-declares `render` for this reason;
  every helper a callback calls must be declared above the callback's
  definer too. (The noctalia plugin is gone; the fact stays because the
  pattern recurs in any event-callback host language.)
- A flex container (column/row/scroll) centers its children on the
  cross axis by default: pass `align = "stretch"` for full-width. The
  docs page says the stretch is the default; the reference
  implementation's own layout notes say center. The notes are right.
- A clickable container (onClick on row/column) is wrapped
  content-sized by the host: the card's width does not survive it.
  Clicks go on buttons or inner rows.
- A fetch's failure is not a fact about the world: keep last-known
  state, or the empty state impersonates the list for a poll cycle.
- `NoDisplay=true` on a scheme-handler desktop file hides it from
  xdg-desktop-portal's chooser — a flatpak browser then reports "no
  supported apps". Handlers stay visible.
- The argv form of any subprocess call is the road for every argument
  that is not a literal: a nostrconnect URI joined into a shell line is
  shattered by its own `&`s.
- `cx.spawn` takes the 2-arg form `async move |this, cx|`; `cx.listener`
  closures are `Fn` — clone captured ids before the listener AND inside
  it. Goldens pin bytes; a moving golden is the review.

## The journal's loaded facts (45.7.3)

- The journal identifier is not the process: Orchard runs its catalog
  and refresh logging under kuma-shell's syslog identifier, so the
  flatpak CLI aborts its refreshes spawned read as the shell's, and
  every grep for shell errors pulls Orchard's work into the net while
  greps scoped to `kuma-shell` hide Orchard's own failure reports.
  Trust `_COMM`/`_EXE` (read the entry as json, not the identifier)
  before diagnosing from a journal line (2026-11-21, #127's diagnosis;
  the fix is Orchard's, Orchard#17).
- `/proc/sys/kernel/core_pattern` was `/bin/false` — an ANOM_ABEND with
  no coredump anywhere, and `coredumpctl` answers "No coredumps found"
  for every past crash. It is piped to systemd-coredump on this
  machine now; a fresh abort leaves a backtrace, and an intermittent
  crash is a wait-for-it, not a repro-until-it.

## The vm smoke's loaded facts (44.4.0)

- Auditing "does the distro have X" must grep `src/containerfile/blocks.rs`
  — the package lists AND the session niri KDL live there, so keybinds
  (screenshot, recording, media) are invisible to a search of the shell's
  source tree. An audit that missed them filed a screenshot issue for a
  feature that shipped (grim | slurp | swappy; search blocks.rs for
  Mod+Print; closed within the hour).

- `fs.binfmt_misc.status` reads back 0 or the word: while the misc fs
  is unregistered the sysctl is numeric, once systemd-binfmt mounts it
  the same floor value reports `disabled`. The hardening lap's read
  normalizes the words before the compare — the posture is one thing,
  its spellings are two.
- A `-u` unit filter misses the "Started" line: `journalctl -u` filters
  by `_SYSTEMD_UNIT`, and a start line belongs to the manager that
  wrote it, not the unit it names. The user manager forwards to the
  system journal and the smoketest account reads it back; a `--user`
  probe came back empty while the system journal carried the line.
  The failure dump's `journalctl -b` shape is the proven reader.
- Displayless (`virtio-vga` + `QEMU_DISPLAY: none`), niri dies on
  early import and the pre-fix shell followed — "window not found" —
  restart-looping until the unit's start limit ended the waves: a
  probe needing a live shell process was a coin flip wearing a
  deadline. kumaui's idle-without-windows fix (Oct 2026, e90884c)
  keeps the shell alive holding its DBus names through output loss,
  and the notification probe is armed again. The sleep-inhibitor
  check stayed retired: kuma-shell holds no logind delay inhibitor
  by design (a hung shell cannot stall sleep), so that probe
  asserted noctalia's contract, not this desktop's. Two lessons: a
  probe that needs a live process asks the runner's timing unless
  the process is guaranteed alive; and a fix's report that claims
  more than its diff gets caught by the gate that runs the diff.
- `egl-headless` wants a host DRM node a runner lacks — even with
  `LIBGL_ALWAYS_SOFTWARE=1`: qemu's GL helpers open a render node
  before mesa's software path gets a word in ("egl: no drm render
  node available", measured Oct 05 on a runner and on a local
  mount namespace with /dev/dri bind-hidden). And the "displayless"
  `QEMU_DISPLAY: none` is worse in a subtler way: with
  no display frontend the guest's virtio-gpu reports every connector
  DISCONNECTED, so niri comes up with zero outputs and any
  layer-shell client (the greeter) cannot map its window — gpui
  quits when its last window closes, rc=0, and greetd reads "greeter
  exited without creating a session". The greeter was never buggy;
  the VM had no screen.
- A connected connector is not enough, Oct 05: a 3D-less virtio-gpu
  (dmesg `features: -virgl`) gives niri's DRM backend a device it
  cannot allocate through — software EGL renderers are skipped for
  the renderer, GBM finds no allocator — so niri still comes up with
  zero outputs and the greeter dies the same clean rc=0 a second
  after start. The guest needs virgl: `virtio-gpu-gl`. Its guest
  driver allocates through llvmpipe alone, no host GPU. The
  end-to-end repro took one evening locally: same disk, same binary,
  greeter died in 1s on virtio-vga and ran indefinitely on
  virtio-gpu-gl.
- The runner image has no libEGL: any GL display makes qemu abort at
  its first line ("Couldn't open libEGL.so.1", core dumped) and the
  stage reads "qemu died". The kvm action installs libegl1 and
  libgl1 for the same reason it installs ovmf. And `xvfb-run` is
  the wrong way to head a GL display: it runs the command as a
  child, not exec, so the script's `$!` names the wrapper shell and
  every `kill $qemu` orphans the VM. One Xvfb per run, `DISPLAY`
  exported, qemu the direct child — that was the contract until
  egl-headless replaced the X server entirely (Oct 05, ab6e736; the
  gtk-on-Xvfb pairing killed qemu three ways); the orphan-VM trap
  stays recorded for the next host that heads a display.
- The greeter chain's stderr (niri's protocol errors, kuma-greeter's
  log lines) goes to VT1 and dies with the greetd session: the
  journal never sees why a login screen failed, and "greeter exited
  without creating a session" is greetd's whole testimony. The
  wrapper retargets the chain to the journal with `exec 2> >(logger
  -t kuma-greeter)` — the journal is what the failure dump reads. A
  log FILE cannot work there: /var/log is var_log_t, which xdm_t
  cannot write, and the 0700 greetd cache dir cannot be read back by
  the smoke's ssh user (both measured, Oct 04).
- The audit gate reads the last 50 commit messages as well as the
  tree: a fix that quotes what it scrubbed puts the name back into
  history where no later commit can reach — rewriting costs a
  force-push the branch rule exists to prevent. Describe the match
  ("the builder's name"), never quote it.
- A KDL config string embedded as an `r#"…"#` literal breaks the
  compile the moment the config gains a `"#` sequence (a color like
  `background-color "#11111B"`): the literal ends at the color. Use
  `r##"…"##` for anything that quotes. The staging goldens caught it
  only after rustfmt and the identity checks were already fixed —
  `cargo test` in the container is the gate that actually runs first.
- The runner's ground moves under a green CI, Oct 05: the 20261004
  image's kernel (6.17.0-1022-azure) dropped vgem from modules-extra,
  and every VM lap after the image update died at qemu's first line
  ("egl: no drm render node available") with no repo change to blame.
  The guest's GL is virgl's, and virgl builds its host context through
  a DRM render node a GPU-less runner does not have; the kvm action
  builds vgem out of tree against the running kernel's headers when
  the module will not load (the WSL trick: one file, seconds, no
  reboot). Oct 20's bite is the sequel: the 7.x azure kernels stopped
  publishing modules-extra altogether — its contents merged into
  linux-modules — so the kvm action installs it only when the fresh
  lists say it exists; a hardcoded modules-extra install fails
  "Couldn't find any package" on any 7.x runner.
- The boot smoke's hardening lap pins the image's floor (blocks.rs's
  hardening block): the sysctl values, the kargs on /proc/cmdline, the
  public zone's shape, NTS sources, faillock's wiring, the MAC conf.
  A floor change is a two-file change — blocks.rs AND the lap — and
  the kargs' merge through bootc's kargs.d is measured there, not in
  cargo test. The zone's slirp rule is the lane the smoke arrives
  through; removing it strands the stage that reads everything else.
- Existence is not accessibility, Oct 05: an insmod'd node ships 0600
  root:root — devtmpfs's default, and the runner's udev rules do not
  widen a faux-bus vgem — while the smoke's qemu runs as the runner
  user. qemu's node scan silently skips the EACCES and reports "no
  node", and the ls check passed, because ls opens nothing. The node
  is chmod'd 666 like /dev/kvm, and the gate is the qemu user's own
  access(2).
- An anonymous curl against raw.githubusercontent.com is rate-limited
  (HTTP 429) from Actions egress, Oct 05 — the iso lap died on the
  third fetch, after the expensive apt steps had already run. Small
  frozen upstream sources vendor into the repo (the vgem pair,
  torvalds v6.17 verbatim, beside the action): a build step with no
  network has no network to lose.
- The release's live ISO step is the one qemu site no pre-tag run
  exercises, Oct 05: ci's iso job rides the smoke defaults, and the
  rolling channel's publish=false skips the ISO entirely, so display
  pins older than a default change strand there until a release pays
  for them — the vnc-era pair that bc4f4e1's virgl fix missed, caught
  by reading the tag road, not by a run (8d823ad).
- ssh refuses a world-readable private key outright, and BatchMode
  swallows the refusal, Oct 05: the stage read "no ssh within 1800s"
  while the guest sat at its login prompt, reachable and willing, for
  half an hour. The key is 0600 at write and at the use site both, so
  an artifact kept by an older binary still works.
- a local smoke lap leaves root-owned `vm-smoke/` debris behind, Oct 05:
  smoke.sh's sudo steps (losetup, cryptsetup, the install lap's mounts)
  write as root, so the next rootless `podman run :Z` dies at lsetxattr
  EPERM — the relabel cannot touch root's files — and the canonical
  container `cargo test` is blocked until `sudo rm -rf vm-smoke` runs
  (15 GB of disk.raw and OVMF state measured, Oct 5's laps). Clean the
  debris after any local lap, before the next container build or test.
- doctor --json exits non-zero on a failed check and the document still
  carries the grades: a smoke step that judged the exit before the grades
  read a graded failure as "cannot read doctor --json" (Oct 23's
  dead-disk red, the verdict buried under the wrong message). Read the
  document first, then judge the grades.
- the snapshot timer's Persistent catch-up can land in the same second a
  hand starts the unit, and a oneshot's second start runs the moment the
  first finished — the snapshot script now skips a snapshot named for a
  second that already has one (the same loss left the unit failed and
  doctor's snapshot check red, Oct 23's dead-disk red).

## Agent skills

### Issue tracker

Issues are tracked as GitHub Issues on Letdown2491/kumaOS via the `gh` CLI. See `docs/dev/issue-tracker.md`.

### Triage labels

The five canonical triage roles, each label string equal to its name. See `docs/dev/triage-labels.md`.

### Domain docs

Single-context: `CONTEXT.md` + `docs/adr/` at the repo root. See `docs/dev/domain.md`.
