# Security

One person maintains kumaOS, and it's still young.

## Reporting a vulnerability

**Please don't open a public issue for a security problem.** Report it
privately on GitHub:
[**Report a vulnerability**](https://github.com/Letdown2491/kumaOS/security/advisories/new).

Include:

- What `kuma --version` says
- How to make the problem happen
- What someone could do with it
- Your `kuma.toml`, if it matters. **Remove password hashes and anything
  else that's private.**

You should hear back within days, but we can't promise how long it will
take. We don't pay for reports.

We only fix security problems in the newest version. The fix comes in a
new release. You can read about problems we've fixed in our
[security advisories](https://github.com/Letdown2491/kumaOS/security/advisories).

Please report problems with kuma, the images we publish, or what kuma
does on your computer. If the problem is in another project, such as
Fedora, the Linux kernel or an app, report it to them. If you're not
sure, report it to us.

To get security fixes from Fedora, run `kuma update --yes` and restart.
For fixes to kumaOS itself, run `kuma upgrade --yes` and restart.
[Using kumaOS](docs/using.md#keep-it-up-to-date) explains the difference.

## Verifying a release

You can check that a file came from our release process. You'll need
[cosign](https://docs.sigstore.dev/cosign/system_config/installation/).
**The `.sha256` file doesn't prove that on its own.** Someone who could
replace a download could replace that file too.

Each download has a `.bundle` file with its signature. Download both into
the same folder, then run the command in that folder.

To check the installer:

```console
$ cosign verify-blob \
    --bundle kuma-x86_64.iso.bundle \
    --certificate-identity-regexp '^https://github.com/Letdown2491/kumaOS/\.github/workflows/release\.yml@refs/tags/' \
    --certificate-oidc-issuer https://token.actions.githubusercontent.com \
    kuma-x86_64.iso
```

To check `kuma`:

```console
$ cosign verify-blob \
    --bundle kuma-x86_64-unknown-linux-musl.bundle \
    --certificate-identity-regexp '^https://github.com/Letdown2491/kumaOS/\.github/workflows/release\.yml@refs/tags/' \
    --certificate-oidc-issuer https://token.actions.githubusercontent.com \
    kuma-x86_64-unknown-linux-musl
```

To check another program, change both filenames. `Verified OK` means the
file came from one of our tagged releases. To check for one exact
version, use the command in that version's release notes. **If the check
fails, don't use the file.**

Our system images are signed with a different key. Its public half is
[`cosign.pub`](cosign.pub). To check the niri image, download that file
and run:

```console
$ cosign verify --key cosign.pub ghcr.io/letdown2491/kuma:niri
```

### Automatic checks

Every kumaOS system has that public key. With its standard settings,
it only installs an image from `ghcr.io/letdown2491/kuma` if it's signed
with our key. `kuma doctor` makes sure this check is set up.

**Your own signature settings can replace ours.** Podman can use
`~/.config/containers/policy.json` instead of
`/etc/containers/policy.json`. If your file doesn't ask for our
signature, `kuma upgrade` might not check it when it adds your setup to a
new version. `kuma doctor` warns you and says how to fix it. Root can
have its own file too. To check that one, run `sudo kuma doctor`.

If you use kuma to install kumaOS from another Linux system, that
system's signature settings are used, and they may not check for our
signature. To check the image first, use the `cosign` command above.

This doesn't check images from anywhere else, including Fedora's. It also
doesn't check images you build, because kuma doesn't sign them.

Before we publish an image, we check its signature with that same public
key.

## What kumaOS trusts

When you use kumaOS, you trust the people who make and publish its
software. Some of it is always included. The rest depends on your
`kuma.toml`.

### In every image

- **Fedora** provides most of the system. Package signatures are checked.
- **kumaOS** provides `kuma`, the Nostr programs, and the settings and
  scripts in the image.
- **ngit** is included in kuma, so it doesn't need to be downloaded when
  you build.
- **htree** is downloaded from its GitHub releases the first time you build with a new version of it, then kept for later builds. We set which version to use. Every build checks the file's checksum, including a kept copy, and stops if it isn't what we expect.

### With a desktop

- **RPM Fusion** provides a graphics package that helps play some kinds
  of video. Every package from it is checked with RPM Fusion's signing
  key. We get that key from a Fedora package, which is checked with
  Fedora's own key.
- **Cisco**, through Fedora's `fedora-cisco-openh264` repository, can
  provide a video package.
- **kumaUI** provides the niri desktop. We set which version to use. Our
  release process builds it from source. If you build an image, kuma
  checks that your kumaUI programs say they're the right version. **That
  doesn't prove who made them.**
- **Orchard**'s Flatpak store is set up beside Flathub, so any app store on the desktop lists its apps too. Nothing comes from it unless you install one of them. It has no signing key, so its apps are only as safe as its server and HTTPS. Apps from it take their runtimes from Flathub, never from Orchard.
- **Zen Browser** is on live installers that have a desktop. It comes
  from its GitHub releases, with a set version and checksum. If Zen is in
  your installed system, it comes from Flathub instead.

- **Game controllers:** Valve's device rules, from Fedora's `steam-devices` package, let the person signed in use controllers and VR headsets directly, which Steam needs. They also let any program that person runs create a virtual keyboard or mouse. Programs normally can't type into other apps' windows, but one using a virtual keyboard can, because it looks like real hardware.

kuma also includes its own emoji font. Images without a desktop don't use
anything in this list.

### What you add

| Setting | What you're trusting |
|---|---|
| `packages.rpm` | Fedora, or the package sources in your own `base` |
| `packages.flatpak` | Flathub, and whoever makes each app. An app listed as `orchard-rocks:app.id` comes from Orchard, which has no signing key: you trust its server over HTTPS. |
| `packages.flatpak_remotes` | whoever runs each store, and whoever makes each app in it. A `.flatpakrepo` store must have a signing key, and Flatpak checks every app against it. The build has Flatpak itself read the file and stops unless the store checks signatures over HTTPS. An OCI store has none, so you trust its server over HTTPS, and its apps take their runtimes from Flathub. A store is built into the system, so it only arrives with an update, which asks for a password, never from the account's own `kuma.toml` on its own. |
| `packages.brew` | Homebrew, and whoever makes each tool. Homebrew is downloaded over HTTPS when the computer first starts, without checking a signature. The first account (user ID 1000) owns Homebrew's files and can change its tools, so anyone else who uses them is trusting that account. Terminals run Homebrew when they open, except as root. |
| `system.base` | whoever publishes that image. Its signature isn't checked unless you've set that up. `kuma.lock` makes later builds use the same image. |
| `system.ca_certificates` | whoever runs that certificate authority. They could make your computer trust fake versions of secure websites. |
| `nostr.relays` | whoever runs those relays. They can't read requests, but they can [see some other details](docs/nostr.md#what-relays-can-see). |

Settings in `services.enable` can only turn on services that are already
in the image.

On a computer `kuma install` made, the `kuma.toml` in the first account's home counts from the first start: kuma installs the Flatpak apps it lists for everyone on the computer, and the Homebrew tools it lists, without asking. Anything that runs as that account can change the file, including an app that can write to the home folder. Everything else in it, including a new Flatpak store, waits for an update, which asks for a password.

kuma checks the names in `kuma.toml` before it uses them in commands.
This stops a package name from being used to run something else. **You
should still read someone else's `kuma.toml` before you use it.** It can
add software and accounts to your computer.

## Before you share an image

**Anyone who can read an image can read the `kuma.toml` it was built
from, even the comments.** If that file has a password hash, they can try
to crack it. Never share an image with a password hash in it.

Also remove usernames, server addresses, and anything else that's
private. Public SSH keys aren't secret, but **the people with the
matching private keys could sign in to computers that use your image.**
[Building your own image](docs/building.md#before-you-share-an-image-or-installer)
has a checklist.

With `autologin`, anyone who can turn on the computer can use that
account. Don't use it on a laptop you carry with you.

SSH is on, but the firewall blocks it from most networks.
[How kumaOS works](docs/concepts.md#ssh) explains the one exception.

## When kuma uses administrator access

Building an image uses Podman without root. If a system setting would
stop kuma from building its base, it uses `sudo` to turn that off, then
turns it back on when it's done.

These commands can use `sudo` or need to be run with it:

| Command | Why |
|---|---|
| `switch`, `update`, `upgrade`, `rollback` | to check or change which system starts next |
| `install` | to erase and set up a disk |
| `sync` | to start the services that update your apps |
| `backup` | to use the backup password and files |
| `snapshot` | to restore files you don't own |
| `hibernate` | to set up space on the disk and change startup options |
| `keymap apply` | to change the keyboard layout for the whole system |
| `vm` | to make a disk for a virtual machine |
| `clean` | to remove images that belong to root |
| `doctor` | to check parts of the system that only root can read |

Services that install apps, set up accounts and make backups also run as
root. The Nostr signer runs as you.

## If we lose our signing key

This is about the key we use to sign system images. GitHub stores the
private half. The files on our releases page use a different kind of
signature, which doesn't need a private key we have to keep.

- **If we lose the key,** you can still use and check the images we've
  already published. We can't sign new ones with it. You'd have to choose
  to trust a new key on each of your computers, because they'd refuse an
  image signed only with that key.
- **If we replace the key before anything goes wrong,** we can sign an
  update with both keys. That update can add the new key for you.
- **If someone steals the key,** they could sign a fake image, so an
  update can't safely replace the key. You'd have to choose to trust the
  new key on each computer.

[Our compatibility promises](docs/contract.md) explain what can change in
a release. [Nostr](docs/nostr.md#technical-details) explains how your own
Nostr key is stored.

## What we don't do yet

- **Identical builds:** building the same `kuma.toml` twice can give you
  slightly different images.
- **A full parts list:** we don't publish an SBOM (a software bill of
  materials). `kuma.lock` lists package versions, but it isn't an SBOM.
