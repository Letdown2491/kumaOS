# Asset credits

Kuma's code is MIT (see `LICENSE`). The artwork here is not kuma's work and
carries its own terms, recorded so nobody has to guess.

The logo (`kuma-logo.svg`) and the boot screen drawn from it (`kuma-plymouth/`) are kuma's own and MIT like the code, so they have no entry below.

## kuma-wallpaper.jpg

Photograph by **Cora Leach** ([@coramaureen](https://unsplash.com/@coramaureen)),
sunrise at Schwabacher's Landing in Wyoming, USA.

- Source: <https://unsplash.com/photos/p0jz4pmnl9E>
- License: [Unsplash License](https://unsplash.com/license), which lets
  anyone copy, change and share the photo, including commercially, without
  permission or credit. We credit it anyway.
- Changed from the 5115x3653 original: cropped and resized to 2560x1440,
  recolored in green and gold, and saved as a JPEG at quality 90 with 4:4:4
  chroma, which helps keep the sky smooth. Metadata was removed.

The license forbids two things, neither of which kuma does: selling the image
unmodified, and compiling Unsplash images into a competing image service.

## noto-emoji/ (color emoji font)

Google's **Noto Color Emoji** face, the CBDT/CBLC bitmap build from the
[noto-emoji](https://github.com/googlefonts/noto-emoji) repository.

- Source: <https://github.com/googlefonts/noto-emoji/tree/v2.048>
- Vendored at upstream tag `v2.048` (commit
  `c7a259fc809502bcb45d983f6a78f94dfceb1fbe`, 2025-06-23), sha256
  `3ed77810c203e1a67735dc19d395f32c23f2d7c0c3696690f4f78e15e57ab816`,
  unmodified. Diff future updates against that commit.
- License: [SIL Open Font License 1.1](https://openfontlicense.org), whose
  full text ships beside the face (`noto-emoji/LICENSE`).
- Why vendored at all: no Fedora package ships this format any more. The
  noto-emoji packaging switched to the COLRv1 build on 2025-04-09, and
  COLRv1 is beyond the swash rasterizer every kuma GPUI renderer paints
  through: the packaged color face draws blank boxes in the shell,
  greeter, Koguma and kuma-term, and the packaged `google-noto-emoji-fonts`
  has been monochrome since the same switch. The image installs the vendored
  face at `/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf` beside the
  packaged faces, which stay for every renderer that is not swash-based.

## ngit/ (nostr git transport)

**ngit**, **git-remote-nostr** and **git-remote-grasp**, Dan Conway's NIP-34/GRASP git-over-nostr
tooling, from the [ngit-cli](https://github.com/DanConwayDev/ngit-cli)
repository.

- Source: <https://github.com/DanConwayDev/ngit-cli/tree/v3.3.0>
- Vendored at upstream tag `v3.3.0` (2026-12-05) as the verbatim release archive `ngit-v3.3.0-x86_64-unknown-linux-musl.tar.gz`, sha256 `9d55e462ba757667dc8390cc1d3e26842be0a05a2235b964100c0a3b75667fd5`, the digest upstream's release page publishes. Unmodified; the archive is the vendored unit because its three binaries install together (`git-remote-nostr` and `git-remote-grasp` are launchers that re-execute `ngit` beside them).
- License: [MIT](https://opensource.org/license/mit), whose full text ships
  beside the archive (`ngit/LICENSE.md`). The binaries are data copied into
  images kuma builds, which keeps the licenses side by side rather than
  combined.
- Why vendored at all: the nostr layer ships git-over-nostr out of the box
  (`git clone nostr://…` works with no manual install), and the image build
  carries no Rust toolchain — binaries arrive complete, so the pinned
  upstream archive is the road that keeps provenance exact. Inert by
  default: nothing runs until git meets a `nostr://` URL.
- Checked for v3.3.0: the archive was downloaded from GitHub and from relay.ngit.dev, where ngit.dev's installer gets it, and the two are identical. That installer has the same sha256. The tag is annotated but not signed, so there was no signature to verify, and both downloads used the same network. The archive holds only the three binaries, and none was run for these checks. The license at the tag is unchanged.
- Before moving the pin again: it shows that the archive has not changed,
  not who built it. Verify the tag if it is signed (`git verify-tag
  v<version>` in a clone of ngit-cli). If it is not, download the archive
  from both places above and compare them, with the installer's sha256 as
  well. Then read the `--version` output the image build prints. The
  build checks only that the command succeeds, and doctor checks the
  version it prints.

## htree (hashtree git transport)

**htree** and **git-remote-htree**, from
[hashtree](https://github.com/mmalmi/hashtree).

- Source: <https://github.com/mmalmi/hashtree/tree/v0.5.28>
- Not vendored. The image build downloads `hashtree-x86_64-unknown-linux-musl.tar.gz` from release `v0.5.28` (2026-12-13) and checks it against sha256 `f1585b08c9def830ce58fe350498c3ee81bffb720621583cf4701f678a73e63f`, the digest GitHub lists for it. It is too big to vendor: 25 MB. Only the two binaries above are unpacked, unmodified.
- License: [MIT](https://opensource.org/license/mit), full text in
  `htree/LICENSE`.
- GitHub has build provenance for that digest, and `gh attestation verify` accepts it. It names hashtree's `release.yml` run on `master` at commit `b214f0c8917c47706836e7d878c336a5ad46ec5b`, which is the commit tag `v0.5.28` points to. Before moving the pin, run `gh attestation verify <archive> --repo mmalmi/hashtree`, check that the commit it names is the tag's, and check that both binaries are still under `hashtree/`. Use a `vX.Y.Z` tag: "latest" can be a different package.

## flathub/ (Flathub remote)

`flathub.flatpakrepo`, Flathub's remote description with its signing key, from <https://dl.flathub.org/repo/flathub.flatpakrepo>.

- Kept here, unmodified, so building an image doesn't download it. On 2026-12-04 that address redirected to itself and every image build failed.
- Its `GPGKey` is byte for byte the key at <https://dl.flathub.org/repo/flathub.gpg>, checked 2026-12-04: "Flathub Repo Signing Key", fingerprint `6E5C05D979C76DAF93C081354184DD4D907A7CAE`, which expires on 2027-06-14. A test fails 120 days before that. To refresh it, download the file again, check its key against `flathub.gpg` with `gpg --show-keys`, and move `FLATHUB_KEY_EXPIRES` in `src/containerfile/blocks.rs` to the new date.
- It's a description of a service, not software, and carries no license of its own.
