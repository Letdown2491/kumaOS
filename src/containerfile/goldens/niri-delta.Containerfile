
# A delta build: the declaration compiled onto the release by kuma 45.15.0.
# The release image (ghcr.io/letdown2491/kumaos:niri) carries its own binaries, units, and identity;
# this layer carries only what the declaration moves. `kuma update` is
# the full-build road.
FROM ghcr.io/letdown2491/kumaos@sha256:aaaabbbbccccddddaaaabbbbccccddddaaaabbbbccccddddaaaabbbbccccdddd

LABEL io.kuma.image="1"
LABEL io.kuma.builder=<version-and-commit>
LABEL io.kuma.delta=<compiler-version>
LABEL org.opencontainers.image.version="44.10.0"
COPY kuma.toml /usr/lib/kuma/kuma.toml
RUN --mount=type=cache,target=/var/cache/libdnf5 \
    dnf -y remove distrobox git-core tailscale \
    && rpm -q bootc
RUN --mount=type=cache,target=/var/cache/libdnf5 \
    dnf -y remove alsa-sof-firmware amd-ucode-firmware atheros-firmware brcmfmac-firmware cirrus-audio-firmware intel-audio-firmware intel-gpu-firmware intel-vsc-firmware iwlwifi-dvm-firmware iwlwifi-mvm-firmware mt7xxx-firmware nvidia-gpu-firmware nxpwireless-firmware qcom-wwan-firmware realtek-firmware tiwilink-firmware \
    && rpm -q bootc
RUN --mount=type=cache,target=/var/cache/libdnf5 \
    dnf -y install --setopt=keepcache=1 fish htop

RUN --mount=type=cache,target=/var/cache/libdnf5 \
    dnf -y install --setopt=keepcache=1 glibc-langpack-de
RUN echo 'LANG=de_DE.UTF-8' > /etc/locale.conf
COPY locale.conf /usr/share/kuma/locale.conf
COPY --chmod=755 kuma-locale /usr/libexec/kuma-locale
COPY kuma-locale.service /usr/lib/systemd/system/kuma-locale.service
RUN systemctl enable kuma-locale.service

COPY --chmod=600 kuma-user.deltauser /usr/lib/kuma/users.d/deltauser
RUN test -x /usr/bin/fish
COPY kuma-user-keys.deltauser /etc/kuma/keys/deltauser
COPY kuma-sshd-keys.conf /etc/ssh/sshd_config.d/40-kuma-keys.conf

RUN --mount=type=cache,target=/var/cache/libdnf5 \
    dnf -y install --setopt=keepcache=1 btrfs-progs
COPY --chmod=755 kuma-snapshot /usr/libexec/kuma-snapshot
COPY kuma-snapshot.service /usr/lib/systemd/system/kuma-snapshot.service
COPY kuma-snapshot.timer /usr/lib/systemd/system/kuma-snapshot.timer
RUN systemctl enable kuma-snapshot.timer

COPY 50-kuma-nostr.preset /usr/lib/systemd/user-preset/50-kuma-nostr.preset
RUN systemctl --global preset kuma-nostrd.service nip46-relay.service
COPY 10-kuma-nostr-relays.conf /usr/lib/systemd/user/kuma-nostrd.service.d/10-kuma-nostr-relays.conf

RUN systemctl enable podman.socket

RUN set -eux; \
    kver="$(ls /usr/lib/modules)"; \
    test "$(echo "$kver" | wc -l)" -eq 1; \
    mkdir -p /var/roothome; \
    dconf="$(mktemp -d)"; \
    printf '%s\n' 'sysloglvl=0' > "$dconf/99-kuma-build.conf"; \
    dracut --add-confdir "$dconf" --force --no-hostonly --add plymouth "/usr/lib/modules/$kver/initramfs.img" "$kver"

RUN find /run /tmp -mindepth 1 -delete; \
    find /var/log -type f -delete; \
    ! find /var/log -type f | grep -q .

RUN rm -rf /var/cache/ldconfig/aux-cache /var/cache/swcatalog/cache/*.xb /var/lib/authselect/checksum /var/lib/dnf/repos; \
    bootc container lint --no-truncate 2>&1 | sed -nE \
        -e 's/^  (d \/var\/[^ ]+) ([0-7]+) ([^ ]+) ([^ ]+) - -$/\1 :\2 :\3 :\4 - -/p' \
        -e 's/^  (L \/var\/.*)$/\1/p' >> /usr/lib/tmpfiles.d/kuma-var.conf

RUN { grep -q '^x-scheme-handler/http=' /etc/xdg/mimeapps.list || sed -i '/^\[Default Applications\]$/a x-scheme-handler/http=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;' /etc/xdg/mimeapps.list; } \
    && { grep -q '^x-scheme-handler/https=' /etc/xdg/mimeapps.list || sed -i '/^\[Default Applications\]$/a x-scheme-handler/https=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;' /etc/xdg/mimeapps.list; } \
    && { grep -q '^text/html=' /etc/xdg/mimeapps.list || sed -i '/^\[Default Applications\]$/a text/html=app.zen_browser.zen.desktop;org.mozilla.firefox.desktop;org.chromium.Chromium.desktop;' /etc/xdg/mimeapps.list; }

COPY flatpaks /usr/lib/kuma/flatpaks

COPY overrides /usr/lib/kuma/overrides
