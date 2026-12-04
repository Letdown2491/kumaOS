# Asset credits

Kuma's code is MIT (see `LICENSE`). The artwork here is not kuma's work and
carries its own terms, recorded so nobody has to guess.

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

## spinner_alt/ (plymouth theme)

Theme by **Aditya Shakya** ([@adi1090x](https://github.com/adi1090x)), from
the [plymouth-themes](https://github.com/adi1090x/plymouth-themes)
collection (`pack_4/spinner_alt`): a 60-frame grayscale boot spinner.

- Source: <https://github.com/adi1090x/plymouth-themes/tree/master/pack_4/spinner_alt>
- Vendored at upstream commit `5d8817458d764bff4ff9daae94cf1bbaabf16ede`
  (master, 2026-08-26). One file modified from that commit:
  `spinner_alt.script` renders the system-provided password prompt text
  ("Please enter passphrase for disk ...", naming the actual disk)
  where upstream discarded it and hardcoded "Enter Password". Diff
  future updates against that commit and re-apply this edit.
- License: [GPL-3.0](https://www.gnu.org/licenses/gpl-3.0.html), whose full
  text ships inside the theme directory (`spinner_alt/LICENSE`). kuma is
  MIT and links nothing of the theme's code: the files are data copied
  into images it builds, which keeps the two licenses side by side rather
  than combined.
- The directory ships into every image kuma builds at
  `/usr/share/plymouth/themes/spinner_alt/` and is set as plymouth's
  default theme, so it draws the early-boot splash and the LUKS unlock
  prompt on encrypted machines.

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

**ngit** and **git-remote-nostr**, Dan Conway's NIP-34/GRASP git-over-nostr
tooling, from the [ngit-cli](https://github.com/DanConwayDev/ngit-cli)
repository.

- Source: <https://github.com/DanConwayDev/ngit-cli/tree/v3.2.0>
- Vendored at upstream tag `v3.2.0` (2026-11-19) as the verbatim release
  archive `ngit-v3.2.0-x86_64-unknown-linux-musl.tar.gz`, sha256
  `20955b31e01612bae5bbfc68ec9a95fc4d7138228564179cf328783ae409b332` — the
  digest upstream's release page publishes. Unmodified; the archive is the
  vendored unit because its two binaries install together
  (`git-remote-nostr` is a launcher that re-executes `ngit` beside it).
- License: [MIT](https://opensource.org/license/mit), whose full text ships
  beside the archive (`ngit/LICENSE.md`). The binaries are data copied into
  images kuma builds, which keeps the licenses side by side rather than
  combined.
- Why vendored at all: the nostr layer ships git-over-nostr out of the box
  (`git clone nostr://…` works with no manual install), and the image build
  carries no Rust toolchain — binaries arrive complete, so the pinned
  upstream archive is the road that keeps provenance exact. Inert by
  default: nothing runs until git meets a `nostr://` URL.
- Checked for v3.2.0: the archive was downloaded from GitHub and from
  relay.ngit.dev, where ngit.dev's installer gets it, and the two are
  identical. That installer has the same sha256. The tag is not signed,
  so there was no signature to verify, and both downloads used the same
  network. The archive holds only the two binaries, and neither was run
  for these checks.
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

- Source: <https://github.com/mmalmi/hashtree/tree/v0.5.5>
- Not vendored. The image build downloads `hashtree-x86_64-unknown-linux-musl.tar.gz` from release `v0.5.5` (2026-12-03) and checks it against sha256 `b713c4cff0a71dce4e21fe8163fe5415f8f21aa7505eee5d0616a969ef149d68`, the digest GitHub lists for it. It is too big to vendor: 24 MB. Only the two binaries above are unpacked, unmodified.
- License: [MIT](https://opensource.org/license/mit), full text in
  `htree/LICENSE`.
- GitHub has build provenance for that digest, and `gh attestation verify` accepts it. It names hashtree's `release.yml` run on `master` at commit `6b3521ee8b6c72336ad822cc9a1d755e24c6f254`, which is the commit tag `v0.5.5` points to. Before moving the pin, run `gh attestation verify <archive> --repo mmalmi/hashtree`, check that the commit it names is the tag's, and check that both binaries are still under `hashtree/`. Use a `vX.Y.Z` tag: "latest" can be a different package.

## flathub/ (Flathub remote)

`flathub.flatpakrepo`, Flathub's remote description with its signing key, from <https://dl.flathub.org/repo/flathub.flatpakrepo>.

- Kept here, unmodified, so building an image doesn't download it. On 2026-12-04 that address redirected to itself and every image build failed.
- Its `GPGKey` is byte for byte the key at <https://dl.flathub.org/repo/flathub.gpg>, checked 2026-12-04: "Flathub Repo Signing Key", fingerprint `6E5C05D979C76DAF93C081354184DD4D907A7CAE`, which expires on 2027-06-14. A test fails 120 days before that. To refresh it, download the file again, check its key against `flathub.gpg` with `gpg --show-keys`, and move `FLATHUB_KEY_EXPIRES` in `src/containerfile/blocks.rs` to the new date.
- It's a description of a service, not software, and carries no license of its own.
