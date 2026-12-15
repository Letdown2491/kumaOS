# Settings reference

This page lists everything you can put in `kuma.toml`. The
[niri example](../examples/niri.toml) shows most of it in a real file. To
learn how to edit and use yours, see [Using kumaOS](using.md).

You only need `schema_version`. You can leave out the rest. To check your
file for mistakes, run `kuma check`.

If your editor supports JSON Schema, `kuma schema` prints one for this
file.

```toml
schema_version = 1
```

| Setting | Default | What it does |
|---|---|---|
| `schema_version` | required | The version of this file's format. Always use `1`. |

## [system]

| Setting | Default | What it does |
|---|---|---|
| `desktop` | no desktop | `"niri"` gives you the kumaOS desktop. `"cosmic"` was removed in 45.10.0; see [Move from COSMIC to niri](desktops.md#move-from-cosmic-to-niri). |
| `shell` | bash | The shell for the account that `kuma install` creates, such as `"fish"`. It must be installed. It doesn't apply to `[user]` or `[other_users]`. |
| `brew` | `false` | Installs Homebrew. Adding anything to `packages.brew` does this too. |
| `hostname` | the computer's own | Sets the same computer name on every computer built from this file. Usually, leave it out. |
| `timezone` | the computer's own | Sets the same time zone on every computer, such as `"America/Denver"`. Usually, leave it out. |
| `locale` | `en_US.UTF-8` with a desktop, `C.UTF-8` without | Sets the language and the format of dates and numbers, such as `"de_DE.UTF-8"`. A language you set yourself with `localectl` stays until you name one here. |
| `keymap` | the computer's own | Sets the keyboard layout, such as `"de"`. If you chose a layout in the installer, the disk passphrase screen keeps using it. |
| `input_methods` | none | Lets you type Chinese, Japanese or Korean, such as `["japanese"]`. Use any of `"chinese"`, `"japanese"` and `"korean"`. Each adds the Fcitx 5 input method, started with the desktop, with that language's engine: Pinyin, Mozc or Hangul. Press Ctrl+Space to switch between your keyboard layout and the engines. Chinese adds about 500 MiB to the system, Japanese about 80 MiB and Korean about 30 MiB. Some apps need more before they can use it: see [Typing other languages](desktops.md#typing-other-languages). |
| `firmware` | all of it | Includes only the hardware firmware you list, to save space. **Without the right firmware, your Wi-Fi, sound or graphics may not work.** Doesn't work with `base`. |
| `base` | built by kuma | Builds on another bootc image. Most people should leave this out. |

`firmware` can include:

- **AMD:** `amd-gpu-firmware`, `amd-ucode-firmware`
- **Intel:** `alsa-sof-firmware`, `intel-audio-firmware`,
  `intel-gpu-firmware`, `intel-vsc-firmware`, `iwlwifi-dvm-firmware`,
  `iwlwifi-mld-firmware`, `iwlwifi-mvm-firmware`
- **NVIDIA:** `nvidia-gpu-firmware`
- **Wi-Fi and other hardware:** `atheros-firmware`, `brcmfmac-firmware`,
  `cirrus-audio-firmware`, `mt7xxx-firmware`, `nxpwireless-firmware`,
  `qcom-wwan-firmware`, `realtek-firmware`, `tiwilink-firmware`

Some AMD laptops need `alsa-sof-firmware` for sound too.

### [system.ca_certificates]

Most people don't need this. Some workplaces use their own certificate
authority (CA) for their websites. This makes your computer trust it. Put
the whole certificate in the file:

```toml
[system.ca_certificates]
"my-work-ca" = """
-----BEGIN CERTIFICATE-----
...
-----END CERTIFICATE-----
"""
```

**Only add a CA you trust.** Whoever runs it can make your computer trust
fake versions of secure websites. Never add a private key. kuma won't
accept one.

## [user]

This is the computer's main account. You can only have one, but you can
add as many [other accounts](#other_users) as you want. If someone else
will use the built system, leave this section out. The kumaOS installer
will ask them for their own account.

| Setting | Default | What it does |
|---|---|---|
| `name` | required | The username. |
| `shell` | bash | This person's shell, such as `"fish"`. It must be installed. |
| `password_hash` | none | A password hash from `kuma passwd`. It's only used when the account is created. A new account can't sign in with a password without one. |
| `groups` | `["wheel"]` | Groups to join. `wheel` allows administrator changes. Removing a group here doesn't remove the person from it. |
| `ssh_keys` | none | Public SSH keys that can sign in to this account. |
| `autologin` | `false` | Signs in without a password when the computer starts. Only one account can use this. |

**Anyone who can read this file, or a system built from it, can see your
password hash and try to crack it.** Never share either one if it has a
hash.

If you installed kumaOS yourself, your account already has a password.
You don't need to add a hash.

## [other_users]

You can add more accounts. Each one gets its own section, named after the
username. They use the same settings as `[user]`, except for `name`:

```toml
[other_users.partner]
shell = "fish"
groups = []
```

| Setting | Default | What it does |
|---|---|---|
| `shell` | bash | The same as in `[user]`. |
| `password_hash` | none | The same as in `[user]`. Use `kuma passwd partner` to make one. |
| `groups` | `["wheel"]` | The same as in `[user]`. **Use `[]` if they shouldn't be able to make administrator changes.** |
| `ssh_keys` | none | The same as in `[user]`. |
| `autologin` | `false` | The same as in `[user]`. |

Removing someone from this file doesn't delete their account or files.

## [packages]

| Setting | Default | What it does |
|---|---|---|
| `rpm` | none | Fedora packages to include in the system. You need to build and restart after you change it. |
| `flatpak` | none | Desktop apps to install, by ID. They come from Flathub, or from another store when you write them as `store:app.id`, such as `orchard-rocks:io.github.Letdown2491.satori` for one from Orchard. |
| `brew` | none | Homebrew tools to install. |

Once your [system is set up to use your file](using.md#make-your-own-kumatoml),
`flatpak` and `brew` changes only need `kuma sync`.

**Removing a list isn't the same as emptying it.** With `brew = []`, kuma
uninstalls the Homebrew tools it installed. If you remove the whole
`brew` line, kuma uses the list your system was built with. `flatpak`
works the same way.

### [packages.flatpak_remotes]

Every system with Flatpak has two stores built in: Flathub, for apps listed without a store, and Orchard, for apps listed as `orchard-rocks:app.id`. For any other store, give it a name and its address here, and list its apps in `flatpak` as `name:app.id`.

```toml
[packages]
flatpak = ["org.mozilla.firefox", "example:io.example.App"]

[packages.flatpak_remotes]
example = "oci+https://registry.example.com"
```

The address is either an OCI registry, starting with `oci+https://`, or a `.flatpakrepo` file, starting with `https://`. The build downloads a `.flatpakrepo` file and stops if it has no signing key or no `https://` address, and Flatpak checks every app against that key. An OCI registry has no signing key, so you trust it the way you trust any website over HTTPS. Orchard is one of those. Apps from an OCI registry take the runtimes they need from Flathub, never from the registry itself. **Only add a store you trust,** because its apps run on your computer.

Stores are built into the system like Flathub, so a new one arrives with the next update (`kuma update --yes`), which asks for your password. Until then, Kuma Updates on the bar and `kuma doctor` say the update is waiting, and the store's apps install once it's done. Copy your `kuma.toml` to another computer and its stores come along.

kuma never removes a store that's already set up, even if you take it out of this list, because Flatpak can't remove one while apps from it are installed. Flatpak also keeps a store's address once it's set up. To change an address, uninstall the store's apps, run `sudo flatpak remote-delete <name>`, then update. To move an app to another store, uninstall it first with `sudo flatpak uninstall <app.id>`, then change its line, and the sync installs it from the new store.

## [services]

| Setting | Default | What it does |
|---|---|---|
| `enable` | none | Services to turn on, such as `["tailscaled.service"]`. The service must already be in the system, so you may need to add its package to `rpm`. |
| `disable` | none | Services to turn off, such as `["sshd.service"]`. |

The desktop already turns on the services it needs.

## [snapshots]

[Snapshots](backups.md#snapshots) are copies of your home folder on the
same disk.

| Setting | Default | What it does |
|---|---|---|
| `enable` | `false` | Turns snapshots on. |
| `target` | `"/var/home"` | What to copy. It must be a Btrfs subvolume. |
| `interval` | `"hourly"` | How often to take one. This can be any systemd calendar time, such as `"daily"` or `"*-*-* 03:00:00"`. |
| `keep_recent` | `6` | How many of the newest snapshots to keep. |
| `keep_daily` | `2` | After those, how many more days to keep one snapshot from. |

`keep_recent` and `keep_daily` can't both be `0`.

## [backup]

[Backups](backups.md#set-up-backups) are copies stored somewhere else.
They need `snapshots.enable = true`.

| Setting | Default | What it does |
|---|---|---|
| `enable` | `false` | Turns backups on. You also need to set `repo`. |
| `repo` | none | The address of your restic repository. Don't put a password in it. |
| `secret` | `"backup"` | The name of the password file. `"backup"` means `/var/lib/kuma/secrets/backup.env`. |
| `interval` | `"daily"` | How often to back up. It works like `snapshots.interval`. |
| `keep_daily` | `7` | How many daily backups to keep. |
| `keep_weekly` | `4` | How many weekly backups to keep. |
| `keep_monthly` | `6` | How many monthly backups to keep. |
| `exclude` | none | More files or folders to leave out. Each path must start with `/` or `~`. |
| `network_connections` | `false` | Includes your saved networks and their passwords. |

The three `keep` settings can't all be `0`.

## [overrides]

These are permissions for Flatpak apps. Each app gets its own section,
named after its ID:

```toml
[overrides."app.zen_browser.zen"]
filesystems = ["home", "!~/.ssh"]
environment = { MOZ_ENABLE_WAYLAND = "1" }
```

Put `!` in front of a permission to take it away.

| Setting | Default | What it does |
|---|---|---|
| `scope` | `"system"` | `"system"` applies to everyone. `"user"` applies only to the account in `[user]`. |
| `filesystems` | none | Files and folders the app can use, such as `"home"` or `"xdg-download:ro"`. |
| `sockets` | none | Connections to things like the display or sound, such as `"wayland"`. |
| `devices` | none | Hardware the app can use, such as `"dri"` for graphics. |
| `shared` | none | What the app shares with the rest of the system, such as `"network"`. |
| `features` | none | Extra features, such as `"devel"`. |
| `persistent` | none | Folders in your home folder that the app gets its own copy of, such as `".mozilla"`. |
| `environment` | none | Environment variables for the app. |
| `session-bus` | none | Services in your desktop session that the app can use. Each one is `"none"`, `"see"`, `"talk"` or `"own"`. |
| `system-bus` | none | System services that the app can use. It has the same choices as `session-bus`. |

You need to build and restart after you change these. kuma sets them each
time the computer starts, and when you run `kuma sync`. It doesn't change
permissions you leave out of your file, so you can still use Flatseal for
those.

## [nostr]

This sets up the [Nostr signer](nostr.md). It's **off** unless you turn it
on, and it needs a desktop. Our niri image and example turn it on.

| Setting | Default | What it does |
|---|---|---|
| `enable` | `false` | Starts the signer when you sign in. |
| `relays` | `["wss://relay.nip46.com"]` | The servers that your apps use to reach the signer. They must start with `wss://`. You can only use `ws://` for a relay on this computer. With `[]`, it doesn't use any relays on the internet. |
| `serve` | `false` | Lets your other Tailscale devices use this computer's relay. Tailscale and `nostr.relay.enable` must be on. |
| `inactivity_lock_secs` | off | Locks the signer after this many seconds. Unlocking it, using its desktop panel, or running `kuma-nostr touch` restarts the timer. **Signing for apps doesn't.** The minimum is `3600`, which is one hour. `0` turns it off. |

### [nostr.relay]

| Setting | Default | What it does |
|---|---|---|
| `enable` | `false` | Runs a relay on this computer, for apps on this computer. |
