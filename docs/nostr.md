# The nostr layer

kumaOS can run a **bunker**: a small daemon that holds a nostr signing key
and signs events for the apps you pair with it. Your phone's nostr app
connects to the bunker and asks it to sign. Local programs can ask too,
through a private socket. The point is that your key never has to live on
your phone or inside every app that wants to use it.

The layer is **on by default** in kumaOS's own image: the baked
declaration arms it, because the desktop's own features need it — the
shell's signer draws dead without it. On by default does not mean
created for you. The daemon never auto-provisions: with no vault it
starts locked and touches no relay, and the key comes into existence
only when you provision — the signer's first-run, or `kuma-nostr setup`
below. That moment is the consent, and it is where you actually are.

The switch is the `[nostr]` section of your declaration, and the baked
one carries it armed:

```toml
[nostr]
enable = true
```

Turning it off later is safe. The key lives in your login keyring and the
pairings in the daemon's own state, both outside the system image, so an
update or a re-enable finds everything where it was left.

The binaries and units ride in **every** image, enabled or not — the
declaration's switch decides a systemd preset, not what gets shipped.
The image also bakes the nostr git transport: `git clone nostr://…`
(ngit and its `git-remote-nostr` launcher, pinned to the upstream
release the image was built from) works out of the box on any machine
carrying the layer, no manual install. The transport is inert until git
meets a `nostr://` URL, and the doctor grades the pinned pair's
presence and identity, so an image that predates it says so with the
fix attached.
That is what keeps "off" honest: a disabled layer is a preset pointing
at units that exist, not an image that was built without them, and
turning the switch on is a declaration change rather than a different
recipe. The preset is not just a build-side fact either: a boot-time
converger re-applies it on the booted machine (and `kuma sync` applies
it on demand), so a disable delivered by an update takes the enable
link with it at the next boot instead of pointing down at a unit that
stays armed.

`git clone htree://…` works too. The image has `git-remote-htree`, which
is all git needs to clone and push, and the `htree` command. They come
from a pinned [hashtree](https://github.com/mmalmi/hashtree) release,
checked against its digest when the image is built, and the doctor
checks them as well. No service is enabled. When you run `htree`, it
looks for a newer version at most once a day and tells you if there is
one. The image's copy changes only with the image, so to stop the check,
turn off `auto_check` in the updater settings of `~/.hashtree/config.toml`.
A copy in `~/.local/bin` is used instead of the image's.

## Setup and pairing

Setup happens once, on the machine:

```console
$ kuma-nostr setup        # asks whether to make a new key or import one
```

Then pair an app. From the desktop panel (`Mod+Ctrl+N`, the Pair tab) or
from a terminal:

```console
$ kuma-nostr bunker --qr  # mints a pairing URI, as text and QR
$ kuma-nostr connect '<uri>'  # or: pair a client's own nostrconnect:// invite
$ kuma-nostr prompts      # what is waiting on you
$ kuma-nostr approve <id>
$ kuma-nostr log          # what was asked, and how it went
```

A pairing URI works for exactly one app, once. The first connect burns its
secret, so mint a new URI for each app. If an app gives you a
`nostrconnect://` invite instead, paste it into `connect`: pasting is the
approval, and the handshake happens on the client's own relays. If that
fails, the error says why: a missing secret, no relay, or a plaintext
relay to a machine that is not yours.

The panel does all of this with buttons, and also feeds the bunker's
keep-alive while you are using it and watches for new asks while it is
open.

## What an app can do

Pairing gives an app the right to *ask*. It never hands over key material.
What the app may sign is decided by the policy engine, and a newly paired
app starts at the most careful level:

- **Ask**: every real request pops a prompt naming the app and the act
  ("Sign a note", "Update relay list"), with the event's content shown for
  you to read. Sensitive requests get an extra cue. Nothing is signed
  until you answer. An unanswered ask times out after five minutes and the
  app gets the refusal.
- **Basic**: the everyday social stuff signs without asking. Notes,
  reposts, reactions, long-form. Anything sensitive still asks: profile
  and follows, relay and mute lists, deletions (kind 5's and a blossom
  `delete` authorization's alike, the same act wearing another kind),
  every decrypt, private messages (NIP-04), and anything the safe list
  does not name.
- **Trust**: signs everything unattended. `kuma doctor` flags any app at
  Trust by name, because a standing grant is the loudest thing in the
  layer.

If you approve an ask, you can let the same answer stand for an hour at
most. That ceiling is built into the verb; nothing in the layer can create
a longer-lasting grant. And if an app retries a request while you are
still reading the first copy, the retries join it: one card, a count, one
answer for everyone waiting.

Every decision lands in an activity log that survives restarts and keeps
the last 500 entries. The record holds the method, the event kind, and the
verdict, never the event's content. Read it from the panel's Activity tab
or `kuma-nostr log`.

## The key, and where it lives

The key is stored in your login keyring (the same place your browser's
certificates and wifi passwords go), wrapped with a passphrase (NIP-49,
stored as `ncryptsec`). Honest footnote: the passphrase is stored next to
the key, so today the wrapping adds nothing the keyring doesn't already
provide. It exists so that switching to a vault with an independent
passphrase later is a change of what fills the same file, not a migration.

Your session unlocks the keyring when you log in, so the daemon comes up
answering on its own. `kuma-nostr lock` drops the key from memory until
`unlock` re-reads it. What the lock protects against is the narrow case: a
guest at the keyboard, a script you didn't watch. It does not protect
against someone already running as your user inside your unlocked
session, and nothing running there could.

### When the keyring itself comes up locked

Rare, but it has a shape: the greeter's PAM unlocks the keyring at
login, and the session's keyring service then adopts that unlocked
daemon and owns the bus name. If the adopt loses that race — a locked
daemon won the name first, or the adopt's watch restarted after an
abort and its fresh adopt is locked by birth — the name your session
talks to is a locked one, and `kuma-nostr unlock` cannot help, because
it re-reads the vault through the keyring rather than opening the
keyring. The doctor names this explicitly when it sees it ("the
session's keyring itself came up locked"). The fix is a two-step
bootstrap only you can run, because the password is yours:

```console
$ systemctl --user stop 'dbus-:1.2-org.freedesktop.secrets@*.service'
$ printf '%s' 'your login password' | gnome-keyring-daemon --unlock --components=secrets
```

The first step removes the locked instance from the bus (`--unlock`
refuses to act while any secret service is running); the second starts a
fresh daemon and unlocks the login keyring as part of the bootstrap —
the PAM path in miniature. Then `kuma-nostr unlock` works, because the
keyring it reads through is open. Note the `printf '%s'` shape: no
trailing newline, because the daemon reads the password verbatim. If
this happens on more boots than the one that named the bug, say
something — the adopt's watch exists so a dead or locked name-holder
is replaced within seconds, not a session-long condition.

You can also arm an inactivity lock: give the daemon a window (an hour at
minimum) with `--inactivity-lock-secs`, and it locks itself when nothing
has used or fed it for that long. This is off by default. Starting the
daemon again starts a fresh window.

One more thing worth knowing: the bunker's key is whichever road you
took at setup. By default the layer generates a key that exists nowhere
else (machine-local, tied to nothing about you) and to a relay
operator that makes the bunker pseudonymous. If you imported an
identity you already hold, the bunker signs as that identity, and its
npub is yours.

## Removing an app

Three verbs, two outcomes:

- `revoke` tombstones the pairing. The app is refused whatever it sends,
  the record stays so it can't sneak back with a cached secret, and
  `unrevoke` lets it pair again with a freshly minted URI (the original
  burned on first use). Until it does, its requests are still refused,
  after a restart as well. It keeps the level it had.
- `delete` removes the record outright. A fresh URI can pair the same app
  again.
- An app's own `logout` is a delete the app asked for.

A known app that reconnects is recognized by its identity, so a client
restarting doesn't need a new URI. `rotate` invalidates every outstanding
pairing URI at once, for the moment you think one leaked.

### When the pairing list cannot be read

The apps you paired and revoked are in
`~/.local/state/kuma-nostr/apps.json`. If the daemon cannot read that
file when it starts, it leaves the file alone. No app is paired and none
can pair, because a new pairing could be an app you revoked.
`kuma-nostr status` and `kuma doctor` both say so.

If you can, repair the file or restore a copy, then restart the daemon
with `systemctl --user restart kuma-nostrd.service`.

To start over instead:

1. Run `kuma-nostr rotate`. Starting over forgets which apps you
   revoked, and this stops them from using an old pairing link.
2. Move the file away:
   `mv ~/.local/state/kuma-nostr/apps.json ~/apps.json.damaged`
3. Restart the daemon, then pair your apps again.

## What a relay sees

Relays only ever carry signing requests and answers (kinds 24133 and
24135), and every payload is end-to-end encrypted (NIP-44). A relay
operator can see which app asked which bunker, how often, and how big.
They never see your feed, your profile, or what was signed.

Relays you declare are the bunker's roads: `wss://` for the outside
world, `ws://` for loopback only, and a declaration asking for plaintext
to the public internet is refused at build time. Absent a list, the
project's public relay at `wss://relay.nip46.com` is the **fallback
road** every image ships with — that is what makes a fresh install
pairable from anywhere with nothing configured — and its operator lives
under the same metadata rule as any other relay. `relays = []` is the
**local-only spelling**: a bunker whose roads are the machine's own,
nothing off-site able to reach it.

The local loopback relay is opt-in (`[nostr.relay]`), for desktop apps
that should pair with nothing leaving the house, and `serve` is its
tailnet face: the exposure switch, `wss://` over tailscale, its own
declaration choice and never an inference. The relay's unit carries the
same sandbox as the daemon's, with a lower memory ceiling
(`MemoryMax` 256M).

## What the sandbox bounds

The daemon runs as a regular user service under your graphical session,
inside the full systemd sandbox: no new privileges, read-only system and
home, one writable directory for its own state, a reduced syscall filter,
no capabilities, and a memory ceiling (`MemoryMax` 512M) — a session
daemon that runs for weeks fails its own bugs loudly instead of quietly
eating the desktop. It answers on a socket at
`$XDG_RUNTIME_DIR/kuma-nostr.sock`, mode 0600, and any peer whose uid
isn't yours is dropped before its first byte. Reaching the socket buys a
program the right to ask. The policy engine still decides.

## Losing the key

The vault's key is the whole identity. `destroy` deletes it, and so does
losing the disk. What that costs depends on which road you took at
setup. A generated key is disposable by design: run `kuma-nostr setup`
again, pair your apps again, and the new npub is as good as the old
one. An imported identity is not replaceable at all: posts, followers,
and history are gone with the key.

Either way, the bunker's key is unrelated to the image signing key, to
disk encryption, and to your account password. Its loss costs the
identity and nothing else on the machine.

So before destroying the vault, or right after importing an identity
you care about, make the backup:

```console
$ kuma-nostr export --output ~/backups/nostr-identity.ncryptsec
```

The daemon wraps the key fresh under a passphrase you choose: 16 or
more characters, letters and digits, because a file that has left the
machine is defended by its passphrase alone. The file is created 0600
and never overwritten, so a second export refuses to clobber the first.
Put it somewhere off the machine: a password manager, a USB stick, or
anywhere in your home that the `[backup]` restic repository already
carries offsite, encrypted. `kuma-nostr import` reads the file back, on
this machine or the next.

Destroy itself stays unrecoverable by design, and its warning means
what it says. The export is how you walk through the point of no return
on purpose. `kuma-nostr import` brings the file back — on this machine
or the next — but it reads the ncryptsec from standard input with the
passphrase on the next line, not from a filename: pipe it in
(`kuma-nostr import < backup.ncryptsec` still asks for the passphrase).
