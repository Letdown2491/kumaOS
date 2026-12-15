# Nostr

[Nostr](https://nostr.com/) is a network of social and other apps. Your
account is a secret key. Anyone who has it can post as you, and you can't
change it.

kumaOS has a signer that keeps your key on your computer. Apps ask it to
sign things for you, so they never get the key itself. These apps can be
on your computer, your phone or another device.

**Never share your secret key.** It usually starts with `nsec1`. Your
public key starts with `npub1`, and it's safe to share.

## Turn it on

Our niri image already has the signer turned on. In your own
`kuma.toml`, it's off unless you add this:

```toml
[nostr]
enable = true
```

Then [build, switch and restart](using.md#build-your-system). The signer
needs a desktop.

Turning it on doesn't make a key. Until you [set up a key](#set-up-your-key),
it stays locked and doesn't connect to the internet. Turning it off later
doesn't delete your key or paired apps.

## Set up your key

Press `Super + Ctrl + N` to open the signer, or run this in a terminal:

```console
$ kuma-nostr setup
```

You can make a new key or import one you already have. If you're already
on Nostr and want to keep using that account, import its key.

To import a key from a terminal, run:

```console
$ kuma-nostr import
```

kuma asks for the key and doesn't show it as you enter it. You can use a
key that starts with `nsec1` or `ncryptsec1`, a hex key or a recovery
phrase.

**Next, [back up your key](#back-up-your-key).**

## Pair an app

Pairing lets an app ask your signer to sign things. You can start from
either one.

**To start from your computer,** open the signer's Apps tab and choose **Copy pairing link** (**Pair another app** first, if you already have apps), or run:

```console
$ kuma-nostr bunker --qr
```

Scan the QR code with the app, or copy the link that starts with
`bunker://` into it. Each link works for one app, once. Make a new one
for each app.

**To start from the app,** copy its link that starts with `nostrconnect://`, then open the signer's Apps tab, which offers to pair the link you copied. Or run this, keeping the quotes around the link:

```console
$ kuma-nostr connect '<uri>'
```

**Treat these links like passwords.** Only paste in a link from an app
you trust. Pasting it approves the pairing.

## Choose what each app can do

New apps start at Ask. You can change an app's level in the signer:

| Level | What happens |
|---|---|
| **Ask** | It asks you about each request. |
| **Basic** | The app can do everyday things without asking. It can post notes, comments and articles, repost, react, and change your lists and pinned notes. It can also sign receipts for payments, encrypt text with NIP-44, and download, upload or list Blossom files. It still asks before anything sensitive, such as reading private messages, deleting things, or changing your profile or who you follow. |
| **Trust** | **The app can do everything without asking.** Only use this for an app you trust completely. |

`kuma doctor` lists apps set to Trust.

To change a level in a terminal, find the app's public key, then set it:

```console
$ kuma-nostr apps
$ kuma-nostr level <app> ask
```

To give an app a name that's easier to recognize:

```console
$ kuma-nostr label <app> Phone
```

## Answer requests

When an app asks for something, you'll see a notification. Read the
request before you approve it. If you don't answer within five minutes,
it's refused.

When you approve a request, you can let kuma approve the same kind for up
to an hour. To stop that sooner, set the app's level again, even to the
same one.

Blossom is a way to store files online. kuma only remembers a Blossom
request if it's for one download, upload or list. Deleting files, or
asking for more than one action, always needs your approval unless the
app is set to Trust.

You can answer from a terminal too:

```console
$ kuma-nostr prompts
$ kuma-nostr approve <id>
$ kuma-nostr deny <id>
```

To see the last 500 log entries, run:

```console
$ kuma-nostr log
```

The log shows the kind of request and what happened. It doesn't include
what your posts or messages say.

## Back up your key

**If you lose your key, nobody can get that account back.** Make an
encrypted copy:

```console
$ kuma-nostr export --output nostr-key.ncryptsec
```

Choose a passphrase of at least 16 characters, with letters and numbers.
You'll need **both the file and its passphrase** to get your key back.
Keep the file somewhere other than this computer, and save the passphrase
in a password manager.

To import the key on another computer, or after you delete it from this
one, run this and enter the passphrase:

```console
$ kuma-nostr import < nostr-key.ncryptsec
```

**This needs kumaOS 45.9.0 or newer.** Older versions can't import this
file, but the file itself is fine. Only one key can be set up at a time.
Make sure that you have a backup and its passphrase before you delete
the current key.

## Remove an app

| To | Use |
|---|---|
| block an app | `kuma-nostr revoke <app>` |
| let a blocked app pair again, with a new link | `kuma-nostr unrevoke <app>` |
| forget an app, so it can pair again with a new link | `kuma-nostr delete <app>` |

**If you don't trust an app anymore, use `revoke`.** Use its public key from `kuma-nostr apps` in place of `<app>`. In the signer's Apps tab, an app's Block and Forget buttons do the same as `revoke` and `delete`, and Cancel unused links does the same as `rotate`.

If someone else might have seen a pairing link you haven't used, this
cancels all unused links and makes a new one:

```console
$ kuma-nostr rotate
```

## Lock the signer

The signer unlocks when you sign in to your computer. To lock it, run:

```console
$ kuma-nostr lock
```

To unlock it again:

```console
$ kuma-nostr unlock
```

The button at the top of the signer locks and unlocks it too. You can also make it [lock itself after a set time](configuration.md#nostr).
Locking doesn't delete your key or paired apps.

## Delete your key

**This deletes the key from this computer and unpairs every app.**
[Back it up](#back-up-your-key) first. Without `--yes`, this only shows
what would happen:

```console
$ kuma-nostr destroy
```

To delete it:

```console
$ kuma-nostr destroy --yes
```

## Fix problems

### If it won't unlock

**If you sign in with your fingerprint, type your password when "Unlock
Login Keyring" appears.** Your key is in your login keyring. Only your
password can open the keyring, so a fingerprint can't. The signer unlocks
a few seconds after the keyring opens.

It asks once each time you sign in, and only if you've set up a key. If
you canceled, you can still open the keyring when another app asks for
it, and the signer unlocks then too. **If you lock the signer yourself,
it stays locked.** Opening the keyring doesn't unlock it.

If it still won't unlock, run `kuma doctor`. If it says **your
login keyring is locked**, save your work, sign out, and sign in with
your password.

If that doesn't work, you can restart the keyring yourself. This can
interrupt other apps that use saved passwords, so close them first:

```console
$ systemctl --user stop 'dbus-:1.2-org.freedesktop.secrets@*.service'
$ read -rsp 'Login password: ' KEYRING_PASSWORD; echo
$ printf '%s' "$KEYRING_PASSWORD" | gnome-keyring-daemon --unlock --components=secrets
$ unset KEYRING_PASSWORD
$ kuma-nostr unlock
```

The second line only works in bash. **If you use another shell, such as
fish, run `bash` first.** It keeps your password out of your command
history. When you're done, run `exit` to go back to your usual shell.

### If it can't read your paired apps

The signer keeps your paired and blocked apps in
`~/.local/state/kuma-nostr/apps.json`. If it can't read that file, it
leaves it alone. Until you fix this, no apps can use the signer or pair
with it. `kuma-nostr status` and `kuma doctor` both tell you.

If you can, repair the file or restore an older copy. An older copy may
not have apps you've blocked since then, so check the list afterward.
Then restart the signer:

```console
$ systemctl --user restart kuma-nostrd.service
```

If you can't, start a new list. **This forgets which apps you've paired
and blocked.**

1. Cancel any unused pairing links, so a blocked app can't use one:

   ```console
   $ kuma-nostr rotate
   ```

2. Move the old file out of the way:

   ```console
   $ mv ~/.local/state/kuma-nostr/apps.json ~/apps.json.damaged
   ```

3. Restart the signer, then pair the apps you still trust:

   ```console
   $ systemctl --user restart kuma-nostrd.service
   ```

## Use Nostr and hashtree with Git

Every kumaOS image has [ngit](https://ngit.dev/) and
[hashtree](https://github.com/mmalmi/hashtree), even if the signer is
off. Git can clone from links that start with `nostr://` or `htree://`:

```console
$ git clone nostr://<address>
$ git clone htree://<address>
```

**If your hashtree repository is private, keep the part of its address after the `#`.** That's `#private` for one only you can open, and `#k=` and a key for one that people with the link can open. If you pushed without it, kumaOS 45.13.0 and older could make the repository public. From 45.14.0, the push stops if htree can tell that the repository is private, but it can't always tell, so check the address yourself with `git remote -v`. If the repository was already published, treat everything in its history as public and replace any passwords or keys it held.

The system includes a set version of both, and they change when it does.
If you have your own copy in `~/.local/bin`, it's used instead. When you
run `htree`, it checks for a new version up to once a day. To turn that
off, set `auto_check` to `false` in the updater settings in
`~/.hashtree/config.toml`.

## Technical details

### Where your key is stored

Your key is in your login keyring, with your other saved passwords. It's
also encrypted with a passphrase using NIP-49, but that passphrase is in
the keyring too. **So the keyring is what protects your key.** Locking
the signer removes the key from its memory. It doesn't protect you from a
program that's running as you while the keyring is unlocked.

### What relays can see

Apps on other devices reach your signer through a server called a relay.
By default, that's `wss://relay.nip46.com`, which this project runs.

Requests and replies are encrypted with NIP-44, so a relay can't see what
you're signing. It can see the public keys of the app and the signer, how
often they connect, and how much they send. If you imported your key, the
signer uses that account's public key. People may already know that it's
yours.

You can choose other relays with [`relays`](configuration.md#nostr). To
use only the relay on your computer:

```toml
[nostr]
enable = true
relays = []

[nostr.relay]
enable = true
```

Apps on other devices can't connect through this relay unless you share
it through Tailscale. To share it, add `tailscale` to `packages.rpm` and
`tailscaled.service` to `services.enable`. Then add `serve = true` under
`[nostr]`. This only changes your own relays. An app that pairs using a
`nostrconnect://` link can still use the relays in that link.

**The relay on your computer is off by default. Turning it on has a
privacy risk.** Other accounts on this computer can connect to it.
Depending on your browser, websites you visit might be able to as well.
If you share it through Tailscale, so can devices that are allowed to
reach it. They can't read your requests or get a list of everyone who
uses the relay. But they can look up public keys they already know, even
a long list of them, and see which ones are active. **A website could use
this to work out which Nostr account is yours.**

### How the signer is protected

The signer runs as you, not as root. It can't use more than 512 MB of
memory, change the system, or save files outside its own folder. Programs
on your computer connect to it at `$XDG_RUNTIME_DIR/kuma-nostr.sock`. It
refuses connections from other accounts.
