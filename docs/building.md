# Building your own image

`kuma build` turns your `kuma.toml` into a system image, which is a full
copy of the operating system. You can install it, try it in a virtual
machine, or put it on a USB stick.

If you only want to change your own kumaOS computer,
[Using kumaOS](using.md#build-your-system) has all you need. This page is
for building on another Linux system, testing an image, or making an
installer.

## What you need

- A 64-bit Intel or AMD computer running Linux
- [Podman](https://podman.io/)
- An internet connection
- Plenty of free disk space, because an image takes up several gigabytes

You don't need kumaOS. Building doesn't change the system you're using,
but on some computers, kuma asks for `sudo` to change a security setting
for a moment. Virtual machines also need `sudo` and
[KVM](https://linux-kvm.org/).

## Build on another Linux system

**Skip this section if you use kumaOS.** It already has everything, so
don't install another copy of kuma.

### 1. Get kuma

Every image needs these four programs, all from the same release:

```console
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-x86_64-unknown-linux-musl
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-nostrd-x86_64-unknown-linux-musl
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/kuma-nostr-x86_64-unknown-linux-musl
$ curl -LO https://github.com/Letdown2491/kumaos/releases/latest/download/nip46-relay-x86_64-unknown-linux-musl
```

[Check that they came from us](../SECURITY.md#verifying-a-release). Then
put them in the same folder:

```console
$ mkdir -p ~/.local/bin
$ install -m 0755 kuma-x86_64-unknown-linux-musl ~/.local/bin/kuma
$ install -m 0755 kuma-nostrd-x86_64-unknown-linux-musl ~/.local/bin/kuma-nostrd
$ install -m 0755 kuma-nostr-x86_64-unknown-linux-musl ~/.local/bin/kuma-nostr
$ install -m 0755 nip46-relay-x86_64-unknown-linux-musl ~/.local/bin/nip46-relay
```

Check that it works:

```console
$ kuma --version
```

If your terminal can't find `kuma`, add `~/.local/bin` to your `PATH`.

### 2. Build kumaUI, if you want niri

You can skip this if your image won't have a desktop.

Our release downloads don't include the niri desktop's programs. You need
to build the exact version of [kumaUI](https://github.com/Letdown2491/kumaUI)
that your copy of kuma uses. To find it:

1. Open [our releases](https://github.com/Letdown2491/kumaOS/releases)
   and choose the version that `kuma --version` shows.
2. Open that version's source code, then
   `.github/actions/kuma-shell/action.yml`.
3. Under `kumaui-ref`, copy the long code after `default:`.

**If you've built kumaUI before,** delete the `target` folder inside its
`kumaUI` folder first. It can hold files made for an older FFmpeg, which
can stop the build or cause video problems. If you already have the
`kumaUI` folder, run `git fetch` in it instead of `git clone`.

Replace `<commit>` with that code:

```console
$ git clone https://github.com/Letdown2491/kumaUI
$ cd kumaUI
$ git checkout <commit>
$ bash scripts/vendor-gpui.sh
$ podman build -t localhost/kuma-dev-gcc -f containers/kuma-dev-gcc.containerfile containers/
$ ./scripts/build.sh build --release
```

The build runs in a container. It puts kumaUI's programs, icons and
launcher files in `~/.local/bin`, with the programs from step 1. It also
adds kumaUI's apps to your app menu and **makes its file manager the
default for opening folders**. To avoid that, use a separate user account
for all these steps.

kumaUI's build container has to use the same version of Fedora as your
image. If kuma says the kumaUI version is wrong, check that you used the
right code in `git checkout`, then build kumaUI again.

### 3. Make a kuma.toml

In an empty folder, run:

```console
$ kuma init
```

Edit the file using the [settings reference](configuration.md). You can
also start with our [niri example](../examples/niri.toml) or
[minimal example](../examples/minimal.toml), which has no desktop.

## Build the image

```console
$ kuma check
$ kuma build
```

The image is called `localhost/kuma:latest`. The build also makes a
`kuma.lock` file, so your next build starts from the same base system.

If you're using kumaOS or another bootc system, you can choose this image
for your next restart. **This replaces your current system. Back up your
files first:**

```console
$ kuma switch --yes
```

## Try it in a virtual machine

You need QEMU. On kumaOS, add `qemu-kvm` to `rpm` in your `kuma.toml`,
build, and restart. On Fedora, install `qemu-kvm`. On Debian or Ubuntu,
install `qemu-system-x86` and `ovmf`. Your computer also needs
virtualization turned on, usually in its firmware settings.

```console
$ kuma vm
```

Sign in with the username `kuma` and the password `kuma`. These are only
in the virtual machine, not your image. **They're easy to guess, so don't
use this virtual machine as a real computer.**

If you make changes, build the image again while the virtual machine is
running. Then update it:

```console
$ kuma vm --apply
```

This keeps its files and apps. To start with a new disk instead, close
the virtual machine and run `kuma vm --rebuild`. **That erases everything
in it.**

The disk is in `vm/raw/disk.raw`. It can hold 20 GB but only takes up
what it uses. If you copy it, use `cp --sparse=always` so the copy stays
small.

## Make a USB installer

```console
$ kuma iso
```

You'll find it at `iso/KUMA.iso`. It starts a desktop you can try, and `kuma install` there installs your image. The installer carries a copy of your image, so installing doesn't need the internet.

A computer installed this way updates like one you built yourself: `kuma update` rebuilds it from its `kuma.toml`, and `kuma upgrade` adds your setup to the newest kumaOS release.

To save space, the live desktop doesn't have manuals, most documentation, the Nostr Git tools or an extra Chinese, Japanese and Korean font for terminals. Installing doesn't copy the live desktop, so these aren't removed from the image you install.

To make a smaller installer, leave the image off with `--download`. Installing then downloads the image. That only works for an image in a registry, so build it with `--tag`, push it, and use the same name here:

```console
$ kuma iso --download --tag ghcr.io/<owner>/kuma:<tag>
```

Made with `--download` from an image that's only on your computer, the installer installs our niri image instead of yours, and kuma warns you when you make it and before it installs. You can also choose the image when you install:

```console
$ kuma install --image ghcr.io/<owner>/kuma:<tag>
```

To put the installer on a USB stick, use the steps in
[Make the USB stick](install.md#1-make-the-usb-stick).

## Before you share an image or installer

**Your image includes a full copy of your `kuma.toml`, even its
comments.** Before you build something to share:

- Remove `[user]` and `[other_users]`, unless everyone should get those
  accounts. **Never share a password hash.**
- Remove anything else that's private, such as computer names, server
  addresses and comments.

The kumaOS installer asks each person to create their own account. So
does Fedora's, as long as your image doesn't have a `[user]`.

kuma doesn't sign your images. If you publish one, signing it is up to
you.
