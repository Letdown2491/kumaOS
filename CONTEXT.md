# kumaOS

One system built and kept from one file: a declaration describes the
machine, an image is built from it, and the running machine is kept
matching it. This file sets the words used in the code and in
discussions. The guides in docs/ use plainer ones.

## Language

**Declaration**:
The `kuma.toml` stating the whole machine. The one file a person
edits; everything else in the system derives from it.
_Avoid_: config, spec, manifest

**Base**:
The floor image kuma composes from Fedora's repositories when the
declaration names no `system.base`: Fedora's minimal bootc core plus
what a real machine needs, nothing removed after the fact.
_Avoid_: base image (say "declared base" for the image `system.base`
names; the unqualified "base" is always the composed one)

**Content tag**:
The composed base's name: a hash of the base manifest that produced
it. A build can name its base before any compose has run, and a
changed manifest cannot reuse a stale one.
_Avoid_: cache key, version tag

**Release**:
A published kumaOS version: what a git tag cuts and a machine runs. Distinct from the git tag that names it (immutable once cut)
and from a moving registry tag (the upgrade lane's contract).
_Avoid_: build, version (unqualified, when the axis matters)

**Upgrade**:
The release axis: `kuma upgrade` moves a machine to a newer release
and keeps its declaration. Fetch lane on a registry origin (take the
published image whole), delta lane on a local build (compile the
declaration onto the release). The declaration axis is `kuma update`.
_Avoid_: update (that is the base axis), rebase (that is a one-time
move, not a machine's release cadence)

**Delta build**:
A release image used as an ingredient. The compiler compares the
machine's declaration with the one its last build used, and compiles
the changes onto the release. If it cannot carry a change, kuma compiles
the whole declaration onto the release instead. Either way the result is
a local image, and it can lack new packages and scripts from the
release's recipe until the next `kuma update`.
_Avoid_: incremental build, rebuild

**Operating tools**:
The package class the base carries for operating the machine: ping,
ip, the ssh client, the pager, curl. Machine operation, not work;
editors and toolchains are work and belong to the declaration's
package lists.
_Avoid_: default packages, utils, CLI tools

**Floor**:
The set of security settings baked into every image that no
declaration can turn off.
_Avoid_: hardening config, security baseline

**Deployment**:
One bootable instance of the image on disk. The machine boots one of
its slots; going back is a reboot.
_Avoid_: install, snapshot (a snapshot is home's copy, a different
thing)

**Drift**:
The running machine differing from the declaration.
_Avoid_: divergence, desync

**Convergence**:
Bringing the running machine back to the declaration, at boot and on
the daily timer, so an update lands completely or not at all.
_Avoid_: sync (that is the verb, not the concept), reconcile

**Golden**:
A checked-in file pinning generated output byte for byte. A moving
golden is the review, not noise.
_Avoid_: snapshot test, fixture

**Seam**:
The desktop-entry layer between the shell and the declaration's
verbs: entries the shell searches, every exec through kuma-launch.
_Avoid_: launcher entries, shortcuts

**Dev install**:
A development build riding a running machine beside its image:
`kuma dev install` stages a checkout's committed, own-build,
stamp-verified binaries into `~/.local/bin` and writes a receipt.
`/usr` stays the image's; nothing here is a deployment. The verb
executes the build output it verifies, so it stages only a checkout the
invoking account built.
_Avoid_: side install, overwrite (nothing is overwritten), manual
deploy

**Receipt**:
The file a dev install writes
(`~/.local/share/kuma/dev-install.json`), naming every checkout and
binary it staged, at what commit. The record of what the machine
borrows. It informs, and enforces nothing.
_Avoid_: manifest, lockfile (that is kuma.lock, a different thing)

**Lease**:
The receipt's semantics: a dev install borrows around the image only
until the image catches up, and lapses when the running image reaches
the version the dev install was staged around. The image is always
the authority; the lease never outlives its own truth quietly.
_Avoid_: pin, lock

**Retirement**:
The lease ending: the upgrade and update paths remove the staged
binaries and the receipt once the image has caught up. Doctor grades
a lapsed or broken lease and executes nothing. Retirement belongs to
the paths that end the lease, not the one that reports it.
_Avoid_: uninstall, cleanup, garbage collection

**Keyring adopt**:
The user unit (`kuma-keyring.service`) that gives the session's
PAM-unlocked keyring its bus name: it finds the login half,
`--start` adopts it, owns `org.freedesktop.secrets`, then holds the
watch. The name answering is the unit's heartbeat, and its loss is the
failure `Restart=` acts on (see docs/adr/0001). The connection beat
in `secrets::connect` is the adopt's guard, not the unit's: a
different clock for a different race.
_Avoid_: keyring service (the login half is also a service and owns
nothing on the bus), secret service (that is the D-Bus API name)

