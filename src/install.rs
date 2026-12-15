//! Installing kuma onto a disk.
//!
//! The account is the whole difficulty. A published image declares no
//! `[user]`, because the image is shared and the person is not, so a
//! machine installed from one has no account and no root password and no
//! way in. Anaconda's create-a-user screen used to cover that, and live
//! media has no Anaconda.
//!
//! So the installer's real output is a declaration. It asks, writes
//! `/var/lib/kuma/user` on the target, and `kuma-user-sync` creates the
//! account at first boot exactly as it does for a declared one. The
//! installer does not create users; it writes down what the machine
//! should converge to, which is the same thing kuma does everywhere else.
//!
//! Getting that file onto the target needs no post-install mounting.
//! `bootc install` copies the filesystem of the container it runs inside,
//! so kuma derives a one-layer image carrying the file and installs from
//! that, while `--target-imgref` records the *published* image as what
//! the machine fetches for subsequent updates. The installed system
//! therefore has an account and still tracks the public tag.
//!
//! Scope is deliberately whole-disk: kuma owns the partitioning (see
//! `partition`). Flags can change two of its sizes, but not where the
//! partitions go. Installing beside another system is a separate decision and a
//! later one.
//!
//! Encryption is offered rather than assumed. It is asked for, not
//! declared, because it is a property of a disk and not of an image: the
//! same declaration installed onto two machines can encrypt one and not
//! the other, and no image can carry the answer. It is also the one
//! answer here that cannot be revised without reinstalling, which is why
//! it is asked before anything is written rather than defaulted either
//! way.
//!
//! A swapfile is asked for on the same grounds and one of them is
//! weaker: the size is a property of this machine's memory, which no
//! image can know, but unlike encryption it *can* be added afterwards.
//! `kuma hibernate` is that verb. It is offered here anyway because the
//! installer is the only place that can make the file before anything
//! else is on the disk, and because a machine that is asked once at
//! install is a machine nobody has to remember to go back to.

use anyhow::{bail, Context, Result};

use crate::hibernate;

/// What was asked for, before any of it is checked.
///
/// A struct rather than ten positional parameters: this is the one
/// verb here that cannot be undone, and a call whose arguments are told
/// apart by position is a poor place to get one wrong.
pub struct Request {
    pub image: String,
    /// What a bare `kuma install` resolves to here, which is the
    /// published image on a machine and the media's own image on
    /// installer media that recorded a pullable one. Carried so the
    /// command a dry run prints names `--image` when, and only when,
    /// running it without the flag would install something else.
    pub default_image: String,
    /// What the installed machine fetches updates from, when that is not
    /// the image being installed. Installing a locally built image and
    /// tracking the published tag is the case this exists for.
    pub update_from: Option<String>,
    pub user: Option<String>,
    pub groups: Vec<String>,
    pub hostname: Option<String>,
    pub shell: Option<String>,
    /// Asked for on a terminal when this is false, so that the flag is a
    /// way to answer the question early rather than the only way to
    /// answer it at all.
    pub encrypt: bool,
    /// The swapfile size as it was typed, or None for "ask on a
    /// terminal, and take no for an answer anywhere else". Carried
    /// unparsed so that a bad size is reported by the one place that
    /// knows how to explain it, rather than by clap.
    pub swap: Option<String>,
    /// The ESP and /boot sizes as they were typed, or None each for
    /// the default. Carried unparsed for the same reason `swap` is, and
    /// there is no "none" for either: every install writes both.
    pub esp: Option<String>,
    pub boot: Option<String>,
    /// The keyboard layout and time zone, asked for on a terminal when
    /// absent and left as the image has them anywhere else.
    pub keymap: Option<String>,
    pub timezone: Option<String>,
    /// The web browser as it was typed, asked for on a terminal when
    /// absent and Zen anywhere else.
    pub browser: Option<String>,
    /// The input methods as they were typed, asked for on a terminal
    /// when absent and none anywhere else.
    pub input_methods: Option<String>,
    /// The language as it was typed, asked for on a terminal when absent
    /// and English (US) anywhere else.
    pub language: Option<String>,
    /// A file naming the repository and its credentials, written onto
    /// the target so its first boot puts the home directory back.
    pub restore: Option<std::path::PathBuf>,
    /// Which computer's backup that is, when the repository holds more
    /// than one.
    pub restore_host: Option<String>,
    /// Where the lock would be: beside this declaration.
    pub config_path: std::path::PathBuf,
    /// What is running the install, for the target's record of it.
    pub media: &'static str,
    /// The copy of `image` this media carries, which installs with no
    /// network. None when the media carries nothing, or carries a
    /// different image from the one asked for.
    pub carried: Option<std::path::PathBuf>,
    pub yes: bool,
    pub json: bool,
}

/// What the person answered, and what the target will converge to.
pub struct Account {
    pub name: String,
    pub password_hash: String,
    pub groups: Vec<String>,
    /// None means whatever `useradd` defaults to, which is what a
    /// declaration that names no shell also gets.
    pub shell: Option<String>,
}

/// The file `kuma-user-sync` sources, in the format it already reads.
///
/// Deliberately the same shape as the baked `/usr/lib/kuma/user` rather
/// than a new one: the converger gains a second source, not a second
/// parser, and a machine installed this way is indistinguishable at boot
/// from one whose declaration named the account.
pub fn user_file(account: &Account, ssh_key: Option<&str>) -> String {
    let mut out = format!("KUMA_USER='{}'\n", account.name);
    // Same key the baked declaration writes, so the converger cannot
    // tell the two apart. Absent rather than empty when unset: the sync
    // script tests `[ -n "${KUMA_SHELL:-}" ]`, so an empty value would
    // read as "set" and hand useradd nothing.
    if let Some(shell) = &account.shell {
        out.push_str(&format!("KUMA_SHELL='/usr/bin/{shell}'\n"));
    }
    if !account.groups.is_empty() {
        out.push_str(&format!("KUMA_GROUPS='{}'\n", account.groups.join(" ")));
    }
    out.push_str(&format!("KUMA_PASSWORD_HASH='{}'\n", account.password_hash));
    // The one answer a VM disk needs that the image cannot carry: the
    // key that lets the machine running the build reach the disk it
    // built. Real installs never name one — a person installs from a
    // terminal and keeps their own keys — so the field stays empty
    // everywhere else and the converger's handler never fires.
    //
    // A public key's comment is free text, and this file is sourced by
    // bash: a raw quote would end the value and swallow the rest of the
    // file. The standard single-quote escape keeps the key byte-for-byte
    // what sshd should see.
    if let Some(key) = ssh_key {
        let escaped = key.trim().replace('\'', "'\\''");
        out.push_str(&format!("KUMA_SSH_KEY='{escaped}'\n"));
    }
    out
}

/// The install-time facts written onto the target beside the account
/// and hostname.
///
/// The image carries the declaration; it cannot carry what only the
/// installer knows — when the machine was installed, with which kuma,
/// from what media, and which base digest the lock resolved that day.
/// bootc records its own facts at the same root (.bootc-aleph.json);
/// this is kuma's half of the same story, and the two answer different
/// questions: aleph says what bootc installed, this says who drove it.
///
/// `None` fields are honest unknowns, not omissions: a machine
/// installed where no lock was written cannot name a base digest, and
/// an image that came from a registry cannot have its digest read
/// locally. Readers grade nothing on absence — this file is
/// self-description, and it exists only where an install ran.
pub struct Provenance {
    /// The kuma that ran the install, as `--version` prints it.
    pub kuma: String,
    /// When the install ran, RFC3339 UTC.
    pub installed_at: String,
    /// sha256 of the declaration baked into the image, when the image
    /// was local enough to read. The hash rather than the file: the
    /// image already carries the declaration.
    pub declaration: Option<String>,
    /// The base digest the lock resolved, when the lock records building
    /// this very image. A lock for any other image says nothing here.
    pub base: Option<String>,
    /// The base REFERENCE the lock resolved — the `FROM` the image was
    /// built with, `localhost/kuma-base:m…` for the composed default or
    /// the declared reference verbatim. Beside `base`'s digest because
    /// the doctor's base-drift compare reads the reference: a digest
    /// pins one manifest, while the reference is the identity a base
    /// flip changes (a compose-seed move, an edited `system.base`, a
    /// release crossing). The image's own stamp (`/usr/lib/kuma/
    /// base-from`) carries the same identity from the other end.
    pub base_ref: Option<String>,
    /// The image ref that was installed.
    pub image: String,
    /// Its digest, when the image was local enough to ask.
    pub image_digest: Option<String>,
    /// What physically installed the machine: "host" (kuma install run
    /// from an installed machine), "live media" (the ISO), or "vm disk"
    /// (a `kuma vm` build, which installs by the same path).
    pub media: String,
}

impl Provenance {
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "kuma": self.kuma,
            "installed_at": self.installed_at,
            "declaration": self.declaration,
            "base": self.base,
            "base_ref": self.base_ref,
            "image": self.image,
            "image_digest": self.image_digest,
            "media": self.media,
        })
        .to_string()
    }
}

/// The one-layer image that carries the answers onto the target.
///
/// Into /var, not /etc. bootc fills /var from the image once at install
/// and never touches it again; /etc is three-way merged on every update,
/// and a file the installer shipped as image content is not a local
/// modification, so the merge against a published image that has no such
/// file deletes it. The account would outlive the file describing it.
///
/// 0600 on the user file for the same reason the baked one is: it holds a
/// password hash and only the root-run converger reads it. This image is
/// thrown away once the install finishes; nothing tags it for keeping.
///
/// `restore` is the request for first boot, when there is one.
pub fn install_containerfile(source: &str, account: &Account, restore: Option<&str>) -> String {
    let shell = account.shell.as_deref();
    // `useradd -s /usr/bin/nonsense` does not fail. It makes the account
    // with a shell that is not there and the machine comes up unable to
    // log anybody in, which is the exact failure this verb exists to
    // prevent. A declaration gets the same guard at image build time;
    // an install of somebody else's image has no build of its own until
    // this one, so this is where it goes. Only for an explicit --shell:
    // a shell the image declared was already checked when it was built.
    let mut guard = match shell {
        Some(shell) => format!("RUN test -x /usr/bin/{shell}\n"),
        None => String::new(),
    };
    guard.push_str(&account_guard(account));
    // An image without this would leave the request unread for good, and
    // an older one would ignore whose backup it names.
    if let Some(request) = restore {
        guard.push_str(
            "RUN test -x /usr/libexec/kuma-restore || { echo \"kuma: this image cannot restore \
             a backup; install one built by kuma 45.9.0 or newer\" >&2; exit 1; }\n",
        );
        if request.starts_with("host=") {
            guard.push_str(
                "RUN grep -q 'wanted=' /usr/libexec/kuma-restore || { echo \"kuma: this image \
                 cannot choose whose backup to restore; install one built by kuma 45.9.0 or \
                 newer\" >&2; exit 1; }\n",
            );
        }
    }
    format!(
        "# Generated by kuma for `kuma install`. One layer over the image\n\
         # being installed, carrying what the target converges to.\n\
         FROM {source}\n\
         {guard}\
         COPY --chmod=600 kuma-user /var/lib/kuma/user\n\
         COPY kuma-hostname /var/lib/kuma/hostname\n\
         COPY kuma-install /var/lib/kuma/install.json\n\
         {restore}{}",
        drop_foreign_autologin(&account.name),
        restore = if restore.is_some() { RESTORE_LAYER } else { "" }
    )
}

/// The browsers the installer offers, as their Flathub ids and the
/// names a person knows them by. Zen comes first because the published
/// image ships it, so taking the default changes nothing.
pub const BROWSERS: &[(&str, &str)] = &[
    ("app.zen_browser.zen", "Zen"),
    ("org.mozilla.firefox", "Firefox"),
    ("org.chromium.Chromium", "Chromium"),
];

/// What the person chose at install time that belongs in the new
/// machine's `kuma.toml` (#176). Serialized into the build context and
/// read back by `kuma first-declaration`, which runs inside the install
/// build where the image's own declaration is.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Answers {
    pub user: String,
    pub groups: Vec<String>,
    pub shell: Option<String>,
    /// A Flathub id from [`BROWSERS`], or None to keep the image's.
    #[serde(default)]
    pub browser: Option<String>,
    /// The locale chosen (#175), or None to keep the image's. English
    /// (US) is the published image's own, so it writes no `locale`.
    #[serde(default)]
    pub locale: Option<String>,
    /// The input methods chosen (#156), empty for none, or None to keep
    /// the image's.
    #[serde(default)]
    pub input_methods: Option<Vec<String>>,
}

/// What the image being installed already has, which pressing Enter
/// keeps: its language, input methods and browser. Read from its own
/// kuma.toml when the installer has it, otherwise the published image's.
pub struct ImageDefaults {
    pub locale: String,
    pub input_methods: Vec<String>,
    pub browser: &'static str,
}

pub fn image_defaults(baked: Option<&str>) -> ImageDefaults {
    let config = baked.and_then(|text| toml::from_str::<crate::config::Config>(text).ok());
    let config = config.as_ref();
    ImageDefaults {
        // A desktop image speaks US English unless it says otherwise, and
        // one without a desktop C.UTF-8.
        locale: match config {
            Some(c) => {
                crate::containerfile::effective_locale(c).unwrap_or_else(|| "C.UTF-8".to_string())
            }
            None => crate::containerfile::DEFAULT_LOCALE.to_string(),
        },
        input_methods: config.map(|c| c.system.input_methods.clone()).unwrap_or_default(),
        browser: BROWSERS
            .iter()
            .map(|(id, _)| *id)
            .find(|id| config.is_some_and(|c| c.packages.flatpak.iter().any(|f| f == id)))
            .unwrap_or(BROWSERS[0].0),
    }
}

/// The same set of input methods, whatever the order.
fn same_methods(a: &[String], b: &[String]) -> bool {
    let set =
        |list: &[String]| list.iter().cloned().collect::<std::collections::BTreeSet<String>>();
    set(a) == set(b)
}

/// The input methods a person typed: none, or any of the names in
/// [`crate::config::INPUT_METHODS`], split on spaces or commas. Each
/// comes out once, in the table's order.
pub fn chosen_input_methods(typed: &str) -> Result<Vec<String>> {
    let known = crate::config::input_method_names();
    let mut chosen = Vec::new();
    for word in typed.split([' ', ',']).filter(|w| !w.is_empty()) {
        let word = word.to_lowercase();
        if word == "none" {
            continue;
        }
        if !known.contains(&word.as_str()) {
            bail!(
                "the installer doesn't know the input method {word:?}.\n\nUse none, or any of: {}",
                known.join(" ")
            );
        }
        chosen.push(word);
    }
    Ok(known.iter().filter(|k| chosen.iter().any(|c| c == *k)).map(|k| k.to_string()).collect())
}

/// For the summary: "None", or "Japanese, Korean".
pub fn input_methods_name(names: &[String]) -> String {
    if names.is_empty() {
        return "None".to_string();
    }
    names
        .iter()
        .map(|n| {
            let mut c = n.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join(", ")
}

/// Which languages besides the keyboard's own the person types, or None
/// for Enter, which keeps `image`'s.
pub fn ask_input_methods(image: &[String]) -> Result<Option<Vec<String>>> {
    let names = crate::config::input_method_names().join(" ");
    loop {
        let typed = ask_line(&format!(
            "\nDo you need to type Chinese, Japanese or Korean?\n\
             Type none, or any of: {names} [{}]: ",
            input_methods_name(image).to_lowercase()
        ))?;
        if typed.is_empty() {
            return Ok(None);
        }
        match chosen_input_methods(&typed) {
            Ok(chosen) => return Ok(Some(chosen)),
            Err(_) => eprintln!("Type none, or any of: {names}."),
        }
    }
}

/// The languages the installer lists, as locales and the names a person
/// knows them by, in English and in their own words. Any other locale can
/// be typed. English (US) comes first and writes nothing, because it is
/// what the published image already uses.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en_US.UTF-8", "English (US)"),
    ("en_GB.UTF-8", "English (UK)"),
    ("de_DE.UTF-8", "German (Deutsch)"),
    ("es_ES.UTF-8", "Spanish (Español)"),
    ("es_MX.UTF-8", "Spanish, Mexico (Español, México)"),
    ("fr_FR.UTF-8", "French (Français)"),
    ("it_IT.UTF-8", "Italian (Italiano)"),
    ("nl_NL.UTF-8", "Dutch (Nederlands)"),
    ("pt_BR.UTF-8", "Portuguese, Brazil (Português, Brasil)"),
    ("pt_PT.UTF-8", "Portuguese (Português)"),
    ("pl_PL.UTF-8", "Polish (Polski)"),
    ("sv_SE.UTF-8", "Swedish (Svenska)"),
    ("tr_TR.UTF-8", "Turkish (Türkçe)"),
    ("ru_RU.UTF-8", "Russian (Русский)"),
    ("uk_UA.UTF-8", "Ukrainian (Українська)"),
    ("ja_JP.UTF-8", "Japanese (日本語)"),
    ("ko_KR.UTF-8", "Korean (한국어)"),
    ("zh_CN.UTF-8", "Chinese, simplified (简体中文)"),
    ("zh_TW.UTF-8", "Chinese, traditional (繁體中文)"),
    ("hi_IN.UTF-8", "Hindi (हिन्दी)"),
];

/// Every UTF-8 locale glibc supports that names a region, as glibc's
/// localedata/SUPPORTED lists it without the .UTF-8 (from glibc 2.44,
/// Fedora 45's). Each one's language has a glibc-langpack in Fedora, so
/// a locale from this list is one the first update can build in. A name
/// with the right shape that isn't here would fail that update on a
/// missing langpack, or start the computer in English with no word why.
const UTF8_LOCALES: &str = include_str!("../assets/glibc/utf8-locales");

/// A language by its number in the list, its name, or a locale such as
/// de_DE or de_AT.UTF-8. Locales are written the way glibc names them,
/// with .UTF-8 added when it's left off, and must be ones glibc has.
pub fn chosen_language(typed: &str) -> Option<String> {
    if let Ok(number) = typed.parse::<usize>() {
        return number.checked_sub(1).and_then(|at| LANGUAGES.get(at)).map(|(l, _)| l.to_string());
    }
    if let Some((locale, _)) = LANGUAGES.iter().find(|(locale, name)| {
        locale.eq_ignore_ascii_case(typed)
            || name.eq_ignore_ascii_case(typed)
            || name.split(" (").next().is_some_and(|english| english.eq_ignore_ascii_case(typed))
    }) {
        return Some(locale.to_string());
    }
    let (base, modifier) = match typed.split_once('@') {
        Some((base, modifier)) => (base, Some(modifier)),
        None => (typed, None),
    };
    let base = base.strip_suffix(".UTF-8").or_else(|| base.strip_suffix(".utf8")).unwrap_or(base);
    let known = match modifier {
        Some(m) => format!("{base}@{m}"),
        None => base.to_string(),
    };
    UTF8_LOCALES.lines().any(|line| line == known).then(|| match modifier {
        Some(m) => format!("{base}.UTF-8@{m}"),
        None => format!("{base}.UTF-8"),
    })
}

/// Refuse a language the installer can't make sense of.
pub fn check_language(typed: &str) -> Result<String> {
    chosen_language(typed).with_context(|| {
        format!(
            "the installer doesn't know the language {typed:?}.\n\nUse a locale such as de_DE or \
             pt_BR, or one of the languages it lists in a terminal."
        )
    })
}

/// The language's name, for the summary.
pub fn language_name(locale: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(known, _)| *known == locale)
        .map_or_else(|| locale.to_string(), |(_, name)| name.to_string())
}

/// Which language, from [`LANGUAGES`] or typed as a locale, or None for
/// Enter, which keeps `image`'s.
pub fn ask_language(image: &str) -> Result<Option<String>> {
    eprintln!("\nWhich language do you want?\n");
    for (index, (_, name)) in LANGUAGES.iter().enumerate() {
        eprintln!("  {:>2}  {name}", index + 1);
    }
    loop {
        let typed = ask_line(&format!(
            "\nType a number or a locale such as de_AT, or press Enter for {}: ",
            language_name(image)
        ))?;
        if typed.is_empty() {
            return Ok(None);
        }
        match chosen_language(&typed) {
            Some(locale) => return Ok(Some(locale)),
            None => eprintln!(
                "Type a number from 1 to {}, or a locale such as de_AT or pt_BR.",
                LANGUAGES.len()
            ),
        }
    }
}

/// A browser by its number in the list, its name or its id.
pub fn chosen_browser(typed: &str) -> Option<&'static str> {
    if let Ok(number) = typed.parse::<usize>() {
        return number.checked_sub(1).and_then(|at| BROWSERS.get(at)).map(|(id, _)| *id);
    }
    BROWSERS
        .iter()
        .find(|(id, name)| id.eq_ignore_ascii_case(typed) || name.eq_ignore_ascii_case(typed))
        .map(|(id, _)| *id)
}

/// Refuse a browser the installer doesn't offer.
pub fn check_browser(typed: &str) -> Result<&'static str> {
    chosen_browser(typed).with_context(|| {
        let names: Vec<&str> = BROWSERS.iter().map(|(_, name)| *name).collect();
        format!(
            "the installer doesn't offer the browser {typed:?}.\n\nChoose one of: {}\n\nFor any \
             other, install with one of these, then add it to packages.flatpak in kuma.toml.",
            names.join(", ").to_lowercase()
        )
    })
}

/// The browser's name, for the summary.
pub fn browser_name(id: &str) -> &str {
    BROWSERS.iter().find(|(known, _)| *known == id).map_or(id, |(_, name)| *name)
}

/// Which web browser, from [`BROWSERS`], or None for Enter, which keeps
/// `image`'s.
pub fn ask_browser(image: &str) -> Result<Option<&'static str>> {
    let names: Vec<String> = BROWSERS
        .iter()
        .enumerate()
        .map(|(index, (_, name))| format!("{}) {name}", index + 1))
        .collect();
    loop {
        let typed = ask_line(&format!(
            "\nWhich web browser do you want? {}  [{}] ",
            names.join("  "),
            browser_name(image)
        ))?;
        if typed.is_empty() {
            return Ok(None);
        }
        match chosen_browser(&typed) {
            Some(id) => return Ok(Some(id)),
            None => eprintln!("Type a number from 1 to {}.", BROWSERS.len()),
        }
    }
}

/// The new machine's `kuma.toml`: the image's own declaration, the
/// account in `[user]`, and the answers.
///
/// `[user]` is replaced whole rather than edited: an image built from
/// somebody's own declaration carries their account, and nothing of it
/// (a password hash, keys, autologin) belongs to the person installing.
/// An answer that matches the image changes nothing, so a machine
/// installed with every default declares exactly what its image does.
pub fn first_declaration(baked: &str, answers: &Answers) -> Result<String> {
    use toml_edit::{value, Array, DocumentMut, Item, Table};
    let mut doc: DocumentMut = baked.parse().context("the image's kuma.toml doesn't parse")?;

    let mut user = Table::new();
    user["name"] = value(answers.user.as_str());
    if let Some(shell) = &answers.shell {
        user["shell"] = value(shell.as_str());
    }
    let mut groups = Array::new();
    for group in &answers.groups {
        groups.push(group.as_str());
    }
    user["groups"] = value(groups);
    // After [system] when there is one, where a person would write it.
    doc.remove("user");
    doc.insert("user", Item::Table(user));

    let packages = doc.entry("packages").or_insert_with(|| Item::Table(Table::new()));
    let packages = packages.as_table_like_mut().context("[packages] isn't a table")?;
    let flatpaks = packages.entry("flatpak").or_insert(value(Array::new()));
    let flatpaks = flatpaks.as_array_mut().context("packages.flatpak isn't a list")?;
    let listed = |id: &str| flatpaks.iter().any(|v| v.as_str() == Some(id));
    if let Some(browser) = answers.browser.as_deref().filter(|id| !listed(id)) {
        let others: Vec<&str> = BROWSERS.iter().map(|(id, _)| *id).collect();
        let at = flatpaks.iter().position(|v| v.as_str().is_some_and(|id| others.contains(&id)));
        flatpaks.retain(|v| !v.as_str().is_some_and(|id| others.contains(&id)));
        match at {
            Some(at) => flatpaks.insert(at, browser),
            None => flatpaks.push(browser),
        }
    }
    // A language or input methods the image doesn't already have. English
    // (US) on an image with its own language is written out too, since
    // leaving `locale` out would keep the image's.
    let image = image_defaults(Some(baked));
    let locale = answers.locale.as_deref().filter(|l| *l != image.locale);
    let methods =
        answers.input_methods.as_deref().filter(|m| !same_methods(m, &image.input_methods));
    if locale.is_some() || methods.is_some() {
        let system = doc.entry("system").or_insert_with(|| Item::Table(Table::new()));
        let system = system.as_table_like_mut().context("[system] isn't a table")?;
        if let Some(locale) = locale {
            system.insert("locale", value(locale));
        }
        match methods {
            Some([]) => {
                system.remove("input_methods");
            }
            Some(methods) => {
                let list: Array = methods.iter().map(String::as_str).collect();
                system.insert("input_methods", value(list));
            }
            None => {}
        }
    }
    let text = doc.to_string();
    // What a person chose has to make a declaration kuma accepts, such
    // as no input methods on an image without a desktop.
    let config: crate::config::Config =
        toml::from_str(&text).context("the answers don't fit this image")?;
    config.validate().context("the answers don't fit this image")?;
    Ok(text)
}

/// Whether the answers ask for anything the image's own declaration
/// doesn't already have. Every default asks for nothing.
pub fn answers_ask(baked: Option<&str>, answers: &Answers) -> bool {
    let image = image_defaults(baked);
    answers.locale.as_deref().is_some_and(|l| l != image.locale)
        || answers.input_methods.as_deref().is_some_and(|m| !same_methods(m, &image.input_methods))
        || answers.browser.as_deref().is_some_and(|b| b != image.browser)
}

/// What stops an install whose answers an older image would lose.
pub const OLDER_IMAGE: &str = "this image is older than the installer, so it would lose your \
     answers (language, typing or browser). Install it with every default, or install kumaOS \
     45.16.0 or newer.";

/// Whether an image's version, as its org.opencontainers.image.version
/// label gives it, is older than the first one that takes the
/// installer's answers. A label that doesn't read as a version is not
/// called older: the build's own check still stands behind this one.
pub fn version_before_answers(version: &str) -> bool {
    let numbers: Vec<u64> =
        version.split(['.', '-', '+']).take(3).map_while(|part| part.parse().ok()).collect();
    match numbers.as_slice() {
        [major, minor, patch] => (*major, *minor, *patch) < (45, 16, 0),
        _ => false,
    }
}

/// Whether an image's `kuma-user-sync` hands the installer's kuma.toml
/// to the account at first boot. Images before 45.16.0 don't, so the
/// answers in it would be lost without a word.
pub fn takes_first_declaration(user_sync: &str) -> bool {
    user_sync.contains("first=/var/lib/kuma/kuma.toml")
}

/// What the install's Containerfile adds to put the new machine's
/// `kuma.toml` where `kuma-user-sync` hands it to the account at first
/// boot. The installer's own kuma does the writing, bound in for the one
/// step: it knows the answers, and the image's kuma may be older than
/// they are. The image's declaration is read where it is, inside the
/// build, so nothing is pulled or run beforehand.
pub const FIRST_DECLARATION_LAYER: &str = "\
COPY kuma-account /var/lib/kuma/account\n\
RUN --mount=type=bind,source=kuma-installer,target=/run/kuma-installer \\\n    \
--mount=type=bind,source=kuma-answers,target=/run/kuma-answers \\\n    \
/run/kuma-installer first-declaration /run/kuma-answers /usr/lib/kuma/kuma.toml \\\n    \
> /var/lib/kuma/kuma.toml\n";

/// What the install's Containerfile adds when the image comes from the
/// media rather than a registry: the image's initramfs, rebuilt the way
/// the image build makes it, because the ISO leaves it out. See
/// `liveiso::RESTORE_PACK`.
pub fn media_initramfs() -> String {
    crate::containerfile::regenerate_initramfs_run("")
}

/// Stop the install if first boot could not make this account.
///
/// `kuma-user-sync` leaves an account that already exists alone, so a
/// name the image uses never gets its password. A name that is already a
/// group makes `useradd` fail, and a missing group makes `usermod` fail.
/// Only the image knows, so it is asked here, before bootc writes it.
/// A group may also be one sysusers makes at boot, ahead of that unit.
///
/// The names are safe in single quotes: see `check_account`.
fn account_guard(account: &Account) -> String {
    let name = &account.name;
    let mut out = format!(
        "RUN if getent passwd '{name}' >/dev/null || getent group '{name}' >/dev/null; then \\\n    \
         echo \"kuma: this image already uses the name '{name}'; pick another account name\" >&2; \\\n    \
         exit 1; fi\n"
    );
    for group in &account.groups {
        out.push_str(&format!(
            "RUN getent group '{group}' >/dev/null \\\n    \
             || grep -qsE '^[gu]!?[[:space:]]+{}([[:space:]]|$)' /usr/lib/sysusers.d/*.conf \\\n    \
             || {{ echo \"kuma: this image has no group '{group}'; leave it out of --groups\" >&2; exit 1; }}\n",
            group.replace('.', "[.]")
        ));
    }
    out
}

/// What first boot is asked to restore. Without a name, it uses the only
/// computer in the repository, or the one this machine is named after.
pub fn restore_request(host: Option<&str>) -> String {
    match host {
        Some(host) => format!("host={host}\n"),
        None => "requested by kuma install\n".to_string(),
    }
}

/// Refuse a name no computer could have made backups under.
pub fn check_restore_host(host: &str) -> Result<()> {
    crate::config::validate_name(host, "name of the computer to restore", &['.', '_', '-'])
}

/// Which computer's backup to put back. None when there is only one.
pub fn ask_restore_host() -> Result<Option<String>> {
    loop {
        let typed = ask_line(
            "\nWhich computer's backup should be restored? Type its name, or press Enter\n\
             if only one computer backs up there: ",
        )?;
        if typed.is_empty() {
            return Ok(None);
        }
        match check_restore_host(&typed) {
            Ok(()) => return Ok(Some(typed)),
            Err(why) => eprintln!("{why}"),
        }
    }
}

/// The request and the credential, written onto the target exactly the
/// way the account is: bootc fills `/var` from the image once, at
/// install, and never again, which is what install-time answers need.
///
/// 0600 because it is a credential, and in `/var/lib/kuma/secrets` so it
/// sits where the machine's own credential would, under the fixed name
/// the first-boot unit looks for. The declaration's `secret` name is not
/// used here: the machine being restored has no declaration of its own
/// yet, and the file it is given is the one that names the repository.
const RESTORE_LAYER: &str =
    "COPY --chmod=600 kuma-restore-secret /var/lib/kuma/secrets/restore.env\n\
     COPY kuma-restore-request /var/lib/kuma/restore-request\n";

/// What a restore file has to say before an install will accept it.
///
/// `RESTIC_REPOSITORY` rather than a second flag, because the machine
/// being restored has no declaration yet and the address has to come
/// from somewhere. That makes the whole recovery one file: put it on the
/// stick beside the ISO and a dead disk needs nothing else typed.
///
/// Checked here rather than at first boot, where the only person who
/// could read the error has already walked away.
pub fn restore_file_is_usable(text: &str) -> Result<(), String> {
    let names: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim()))
        .collect();
    if !names.contains(&"RESTIC_REPOSITORY") {
        return Err("the restore file must set RESTIC_REPOSITORY: the machine being restored has \
             no declaration yet, so the address has to come from the file"
            .to_string());
    }
    if !names.iter().any(|n| n.starts_with("RESTIC_PASSWORD")) {
        return Err("the restore file sets no RESTIC_PASSWORD (or RESTIC_PASSWORD_FILE), so \
             nothing could open the repository"
            .to_string());
    }
    // And the values, which this used to skip entirely while `kuma
    // backup` refused them. This is the door the file comes in through
    // and the best place to say no: refusing here costs somebody a
    // sentence, and not refusing here means a machine that installs,
    // reboots, and fails its restore with the repository password read
    // differently from the one that encrypted it.
    let ambiguous = crate::backup::ambiguous_values(text);
    if !ambiguous.is_empty() {
        return Err(format!(
            "the restore file sets {} with a value carrying a quote, a backslash, `$` or a \
             backtick. The first-boot restore reads this file through systemd and `kuma \
             backup` reads it with a shell loop, and they do not agree about such a value, \
             so write it as plain text. A repository made before kuma 0.17 was encrypted \
             with the expanded value and needs `restic passwd` first.",
            ambiguous.join(", ")
        ));
    }
    Ok(())
}

/// Where the greeter autologins somebody who will not exist here.
///
/// An image built from a declaration with `autologin = true` bakes that
/// account's name into the greeter's config. Installed for a different
/// account, the name resolves to nobody: greetd fails
/// `pam_acct_mgmt: USER_UNKNOWN`, restarts five times, and gives up, so
/// the machine boots to a console nobody can log in at. Found on a real
/// install, where every other part had converged correctly.
///
/// Dropped rather than pointed at the new account, because kuma already
/// answered this question once: `kuma-user-sync` clears the account keys
/// between the baked declaration and the installer's file so that "an
/// image that declared a user cannot lend its password to somebody
/// else's account". Autologin is a property of that same account, and
/// lending it is the same move.
///
/// Cut at the section header, because kuma writes this block last in
/// greetd's file, and because a greeter that has lost its
/// autologin still greets. Only when the names differ: installing an
/// image onto a machine for the account it already declares is the case
/// where autologin was meant.
///
/// The name goes into single quotes in generated shell. That is safe
/// because `ask_account` has already put it through `validate_name`,
/// which rejects quotes and every shell metacharacter; it is not safe on
/// its own, and this is the sentence that says so.
fn drop_foreign_autologin(name: &str) -> String {
    format!(
        "# A greeter cannot autologin an account this machine will not\n\
         # have. Runs inside the build, so nothing has to read the image\n\
         # from outside it: the primary's name comes from the image's own\n\
         # user file. An additional declared account is never foreign —\n\
         # its declaration rides in /usr/lib/kuma/users.d, image content,\n\
         # so it exists on every install of this image, whoever the\n\
         # installer's person is. Only the primary's autologin is the\n\
         # primary's own, and only that one gets dropped here.\n\
         RUN primary=\"$(sed -n \"/^KUMA_USER=/s/KUMA_USER='\\\\(.*\\\\)'/\\\\1/p\" /usr/lib/kuma/user 2>/dev/null)\"; \\\n    \
         for conf in {}; do \\\n    \
         [ -f \"$conf\" ] || continue; \\\n    \
         grep -q '^\\[initial_session\\]' \"$conf\" || continue; \\\n    \
         conf_user=\"$(sed -n 's/^user *= *\"\\(.*\\)\"/\\1/p' \"$conf\" | tail -1)\"; \\\n    \
         [ \"$conf_user\" = \"$primary\" ] || continue; \\\n    \
         [ \"$primary\" = '{name}' ] && continue; \\\n    \
         sed -i '/^\\[initial_session\\]/,$d' \"$conf\"; \\\n\
         done\n",
        crate::containerfile::GREETD_CONF,
    )
}

/// What installing this image puts on the disk that a published one
/// would not.
///
/// A shared image declares no `[user]`, which is why the installer asks
/// for one. An image built from somebody's own declaration does declare
/// one, and installing it carries that account's name and password hash
/// onto the disk in the baked declaration, for an account this machine
/// will not even create. `kuma iso` already warns when a declared user
/// rides into installer media; this is the same hazard by the same
/// route, and it went unremarked until an install produced a machine
/// nobody could log in to.
pub fn baked_user_warning(baked: &str, installing: &str) -> Option<String> {
    let config: crate::config::Config = toml::from_str(baked).ok()?;
    let declared = config.user?;
    if declared.name == installing {
        return None;
    }
    let mut out = format!(
        "note: this image declares the account '{}', which is not the '{installing}' being \
         created here. Its password hash rides along in the image's baked declaration, so this \
         disk carries a credential for an account it will never have.",
        declared.name
    );
    if declared.autologin {
        out.push_str(
            "\nIts autologin has been dropped from the greeter, which would otherwise try to log \
             in a user that does not exist and fail to start at all.",
        );
    }
    out.push_str("\n\nImages meant to be installed elsewhere should declare no [user].");
    Some(out)
}

/// The hostname the installed machine takes.
///
/// Machine state, like the account: a published image cannot know it, and
/// every machine installed from one would otherwise answer to the same
/// name. Defaulted rather than demanded, because a name is the least
/// consequential thing being decided here.
pub fn ask_hostname(given: Option<String>) -> Result<String> {
    use std::io::IsTerminal;
    if let Some(name) = given {
        check_hostname(&name)?;
        return Ok(name);
    }
    if !std::io::stdin().is_terminal() {
        return Ok(DEFAULT_HOSTNAME.to_string());
    }
    loop {
        let name =
            ask_line(&format!("\nName this computer, or press Enter for {DEFAULT_HOSTNAME}: "))?;
        if name.is_empty() {
            return Ok(DEFAULT_HOSTNAME.to_string());
        }
        match check_hostname(&name) {
            Ok(()) => return Ok(name),
            Err(why) => eprintln!("{why:#}"),
        }
    }
}

/// Whether systemd would take this as a hostname. It ignores one it
/// would not, and the machine comes up with another name.
pub fn check_hostname(name: &str) -> Result<()> {
    crate::config::validate_name(name, "hostname", &['.', '-'])?;
    if name.len() > 64 {
        bail!("the computer name {name:?} is longer than 64 characters");
    }
    if name.split('.').any(|part| part.is_empty() || part.starts_with('-') || part.ends_with('-')) {
        bail!(
            "the computer name {name:?} has an empty part, or a part that starts or ends with '-'"
        );
    }
    Ok(())
}

/// One typed answer. The end of the input is an error, because a loop
/// that asked again would never stop.
fn ask_line(prompt: &str) -> Result<String> {
    eprint!("{prompt}");
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        bail!("no answer; nothing was changed");
    }
    Ok(line.trim().to_string())
}

/// A secret typed twice, asked again until both match and it is not
/// empty. A typo used to end the interview and lose every answer.
fn ask_secret(prompt: &str, again: &str) -> Result<String> {
    loop {
        let first = rpassword::prompt_password(prompt)?;
        if first.is_empty() {
            eprintln!("That was empty. Try again, or press Ctrl+C to stop.");
            continue;
        }
        if rpassword::prompt_password(again)? == first {
            return Ok(first);
        }
        eprintln!("Those don't match. Try again.");
    }
}

/// Matches what every kuma image bakes, so accepting the default changes
/// nothing rather than writing a file that says what was already true.
pub const DEFAULT_HOSTNAME: &str = "kumaos";
// Read by containerfile.rs for both the os-release DEFAULT_HOSTNAME and
// the /etc/hostname fallback, so the invariant this comment used to only
// assert is now the same string in every place that depends on it.

/// Reasons not to write to this disk, in the order a person would want
/// to hear them.
///
/// Pure over the mount table so the dangerous branch is testable without
/// a spare disk. Every other kuma verb is reversible: `switch` stages,
/// `rollback` exists, a bad build is a build. This one is not, so the
/// checks that stop it are the part worth being sure of.
pub fn disk_objections(
    disk: &str,
    proc_mounts: &str,
    lsblk_mountpoints: &str,
    to_file: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    // A file target is a disk image, written through a loopback device.
    // It is not a device path and must not be judged as one.
    //
    // The mount checks below still run, and for a file the caller has to
    // work for that: `lsblk` refuses a file path, so it resolves the
    // image to the loop devices backing it (`losetup -j`) and asks about
    // those. Before that, this function received an empty string for
    // every file target and the comment here claimed a protection that
    // could not fire, with a test that passed only because it fed the
    // input by hand.
    if !to_file && !disk.starts_with("/dev/") {
        out.push(format!("{disk} isn't a device path, such as /dev/sda"));
    }

    // lsblk first, because it is the only one that sees through LUKS and
    // LVM. /proc/mounts names the *mapper* device for an encrypted root,
    // so a disk whose every partition is inside a crypt container has no
    // line in it that mentions the disk at all. On a machine with /boot
    // encrypted too, a check built only on /proc/mounts finds nothing to
    // object to and cheerfully wipes the running system.
    for mount in lsblk_mountpoints.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if seen.insert(mount.to_string()) {
            out.push(format!("something on {disk} is in use at {mount}"));
        }
    }

    // And /proc/mounts, which needs no external command and is a second
    // answer to the same question.
    // Matches /dev/sda1 for /dev/sda and /dev/nvme0n1p1 for /dev/nvme0n1.
    for line in proc_mounts.lines() {
        let mut fields = line.split_whitespace();
        let (Some(source), Some(target)) = (fields.next(), fields.next()) else {
            continue;
        };
        let is_partition = source == disk
            || source.strip_prefix(disk).is_some_and(|rest| {
                let rest = rest.strip_prefix('p').unwrap_or(rest);
                !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
            });
        if is_partition && seen.insert(target.to_string()) {
            out.push(format!("{source} from {disk} is mounted at {target}"));
        }
    }
    out
}

/// Objections to a disk that is a member of a volume living beyond it.
///
/// A physical volume or a raid member is data's door into a volume whose
/// other members sit on other disks, and nothing has to be mounted for
/// either to be true — that is exactly why the mount checks above see
/// nothing. Wiping one member can break a VG or an array that still
/// holds the only copy of something. `crypto_LUKS` is deliberately
/// absent: an old install's encrypted root is the ordinary reinstall
/// case, and an unopened container endangers only itself.
///
/// btrfs is not here, because its signature is the same on one disk or
/// several: `shared_btrfs_objections` asks who else has it.
///
/// Pure over `lsblk -no FSTYPE <disk>`'s output (one row per node in the
/// device's tree, disk included). Empty is what a blank disk says, so
/// the caller has to refuse an lsblk that failed.
pub fn membership_objections(fstypes: &str) -> Vec<String> {
    fstypes
        .lines()
        .map(str::trim)
        .filter(|t| matches!(*t, "LVM2_member" | "linux_raid_member" | "zfs_member" | "bcache"))
        .map(|t| {
            format!("{t} signature: this disk is a member of a volume elsewhere, and wiping it breaks that volume")
        })
        .collect()
}

/// Why this is not something to partition, going by what lsblk calls it.
///
/// A partition, a volume or an array has no partitions of its own under
/// the names the install script builds, so it would be wiped and the
/// install would then fail. An empty answer says nothing about the disk,
/// so it is refused too.
pub fn whole_disk_objection(disk: &str, lsblk_type: &str) -> Option<String> {
    match lsblk_type.trim() {
        "disk" | "loop" => None,
        "" => Some(format!("lsblk doesn't say what {disk} is")),
        "part" => Some(format!("{disk} is a partition, and installing needs the whole disk")),
        other => Some(format!("{disk} isn't a whole disk: lsblk calls it {other}")),
    }
}

/// Objections to a disk holding part of a btrfs filesystem that other
/// disks hold the rest of.
///
/// The kernel names only one device of a mounted btrfs, so lsblk shows
/// the mount on that disk and nothing on the others. They look free, and
/// the filesystem is running on them. They all carry its UUID, mounted
/// or not, and that is what this compares.
///
/// Pure over `lsblk -J -o PATH,FSTYPE,UUID`, for every disk. A clone of
/// a disk shares its UUID as well, and is refused too: nothing here can
/// tell the two apart.
pub fn shared_btrfs_objections(disk: &str, lsblk_json: &str) -> Result<Vec<String>> {
    fn btrfs_in(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
        let text = |key: &str| node.get(key).and_then(|v| v.as_str()).unwrap_or_default();
        if text("fstype") == "btrfs" && !text("uuid").is_empty() {
            out.push((text("uuid").to_string(), text("path").to_string()));
        }
        for child in node.get("children").and_then(|v| v.as_array()).into_iter().flatten() {
            btrfs_in(child, out);
        }
    }
    let root: serde_json::Value =
        serde_json::from_str(lsblk_json).context("cannot read the disk list from lsblk")?;
    let (mut here, mut elsewhere) = (Vec::new(), Vec::new());
    for dev in root.get("blockdevices").and_then(|v| v.as_array()).into_iter().flatten() {
        let ours = dev.get("path").and_then(|v| v.as_str()) == Some(disk);
        btrfs_in(dev, if ours { &mut here } else { &mut elsewhere });
    }
    Ok(shared_btrfs(&here, &elsewhere))
}

/// The btrfs filesystems in `here` that are in `elsewhere` too. Both are
/// (UUID, device).
fn shared_btrfs(here: &[(String, String)], elsewhere: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (uuid, path) in here {
        let mut others: Vec<&str> =
            elsewhere.iter().filter(|(u, _)| u == uuid).map(|(_, p)| p.as_str()).collect();
        others.sort_unstable();
        others.dedup();
        if !others.is_empty() {
            out.push(format!(
                "{path} holds part of a btrfs filesystem that is also on {}, and wiping it \
                 breaks that filesystem",
                others.join(", ")
            ));
        }
    }
    out
}

/// Objections to a disk that a mounted btrfs is using, going by the
/// kernel's own list of every device in each one.
///
/// lsblk shows the mount on one device only, and cannot see btrfs at all
/// on a device that still has an older filesystem's signature: blkid
/// finds two, can't choose, and reports none. The kernel doesn't guess.
///
/// Pure over `lsblk -no KNAME <disk>`, and the device paths under
/// /sys/fs/btrfs (`.../<uuid>/devices/sda1`). sysfs writes the `/` in a
/// device's name as `!`.
pub fn mounted_btrfs_objections(knames: &str, in_use: &str) -> Result<Vec<String>> {
    let ours: Vec<&str> = knames.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if ours.is_empty() {
        bail!("lsblk doesn't say what's on the disk");
    }
    Ok(in_use
        .lines()
        .filter_map(|path| path.trim().rsplit('/').next())
        .map(|name| name.replace('!', "/"))
        .filter(|name| ours.contains(&name.as_str()))
        .map(|name| format!("/dev/{name} is in use by a mounted btrfs filesystem"))
        .collect())
}

/// Every device to read for signatures: the ones on this disk, then the
/// ones on every other. Optical drives are left out, because an empty
/// one cannot be read and nothing on one can be part of a disk's volume.
///
/// Pure over `lsblk -J -o PATH,TYPE`. A device that is on this disk and
/// on another (an array, say) counts as this disk's.
pub fn devices_to_read(disk: &str, lsblk_json: &str) -> Result<(Vec<String>, Vec<String>)> {
    fn walk(node: &serde_json::Value, out: &mut Vec<String>) -> Result<()> {
        if node.get("type").and_then(|v| v.as_str()) != Some("rom") {
            let path = node.get("path").and_then(|v| v.as_str());
            out.push(path.context("lsblk lists a device without a path")?.to_string());
        }
        for child in node.get("children").and_then(|v| v.as_array()).into_iter().flatten() {
            walk(child, out)?;
        }
        Ok(())
    }
    let root: serde_json::Value =
        serde_json::from_str(lsblk_json).context("cannot read the disk list from lsblk")?;
    let (mut here, mut elsewhere) = (Vec::new(), Vec::new());
    for dev in root.get("blockdevices").and_then(|v| v.as_array()).into_iter().flatten() {
        let ours = dev.get("path").and_then(|v| v.as_str()) == Some(disk);
        walk(dev, if ours { &mut here } else { &mut elsewhere })?;
    }
    if here.is_empty() {
        bail!("lsblk doesn't list {disk}");
    }
    elsewhere.sort_unstable();
    elsewhere.dedup();
    elsewhere.retain(|path| !here.contains(path));
    Ok((here, elsewhere))
}

/// Prints what `wipefs` finds on each device, after a line that names
/// it. `-n` is what keeps it from erasing anything. The first argument
/// is the PATH to use, and the rest are the devices.
pub const READ_SIGNATURES: &str = r#"PATH=$1; export PATH; shift
for d; do echo "kuma-device $d"; wipefs -n -J "$d" || exit 1; done"#;

/// Objections found by reading every signature on every device, however
/// many each one has. lsblk reports one or none (see
/// `mounted_btrfs_objections`), and this needs root.
///
/// Pure over what `READ_SIGNATURES` prints. A device it says nothing
/// about is an error, because no answer is not a yes.
pub fn signature_objections(
    here: &[String],
    elsewhere: &[String],
    said: &str,
) -> Result<Vec<String>> {
    let said = format!("\n{said}");
    let mut answers = std::collections::HashMap::new();
    for part in said.split("\nkuma-device ").skip(1) {
        let (path, json) = part.split_once('\n').unwrap_or((part, ""));
        answers.insert(path, json);
    }
    // (type, uuid, device) for everything on these devices.
    let read = |devices: &[String]| -> Result<Vec<(String, String, String)>> {
        let mut out = Vec::new();
        for device in devices {
            let json = answers
                .get(device.as_str())
                .with_context(|| format!("wipefs did not say what is on {device}"))?;
            let found: serde_json::Value = serde_json::from_str(json)
                .with_context(|| format!("cannot read what wipefs says is on {device}"))?;
            let found = found
                .get("signatures")
                .and_then(|v| v.as_array())
                .with_context(|| format!("wipefs did not list what is on {device}"))?;
            for one in found {
                let text = |key: &str| one.get(key).and_then(|v| v.as_str()).unwrap_or_default();
                out.push((text("type").to_string(), text("uuid").to_string(), device.clone()));
            }
        }
        Ok(out)
    };
    let (here, elsewhere) = (read(here)?, read(elsewhere)?);
    // ZFS alone can leave dozens of copies of its signature.
    let mut types: Vec<&str> = here.iter().map(|(kind, _, _)| kind.as_str()).collect();
    types.sort_unstable();
    types.dedup();
    let btrfs = |found: &[(String, String, String)]| -> Vec<(String, String)> {
        found
            .iter()
            .filter(|(kind, uuid, _)| kind == "btrfs" && !uuid.is_empty())
            .map(|(_, uuid, device)| (uuid.clone(), device.clone()))
            .collect()
    };
    let mut out = membership_objections(&types.join("\n"));
    out.extend(shared_btrfs(&btrfs(&here), &btrfs(&elsewhere)));
    Ok(out)
}

/// Why this reference cannot be what a machine updates from.
///
/// `localhost/...` is not a registry anybody else can reach: on the
/// installed machine it means that machine, which has no registry
/// running, so the first `kuma update` fails with a connection refused
/// naming a host nobody meant. The image installs fine and the machine
/// is stranded on it forever, which is worth catching before a disk is
/// written rather than weeks later.
pub fn unreachable_update_source(reference: &str) -> Option<String> {
    const SAY_WHERE: &str = "Install a published image, or keep this one and say where the \
        machine should update from:\n\n  --update-from ghcr.io/<owner>/kuma:niri";
    if reference.starts_with("localhost/") {
        return Some(format!(
            "{reference} is local to the machine running this install.\n\n\
             The installed machine records it as where updates come from, and `localhost` there \
             means itself. It has no registry, so it would never update.\n\n{SAY_WHERE}"
        ));
    }
    if reference.contains("://") {
        return Some(format!(
            "{reference} starts with a transport. Leave that part off, so it starts with the \
             registry: ghcr.io/<owner>/kuma:niri"
        ));
    }
    // podman finds a local image by its short name. The installed
    // machine reads the same name as Docker Hub's, where it could be
    // anybody's image.
    let registry = reference.split_once('/').map(|(host, _)| host).unwrap_or_default();
    if registry != "localhost" && !registry.contains(['.', ':']) {
        return Some(format!(
            "{reference} does not name a registry.\n\n\
             The installed machine records it as where updates come from, and could fetch \
             somebody else's image of that name from a public registry.\n\n{SAY_WHERE}"
        ));
    }
    None
}

/// Which image a bare `kuma install` writes, given what the media it is
/// running on recorded about itself, and what to say about the choice.
///
/// Installing never copies the live root, which leaves files out. It pulls
/// the image from a registry, or loads the copy the media carries. The
/// four cases are worth keeping apart:
///
/// - Nothing recorded: an ordinary machine, or media built before kuma
///   recorded this. The published image, silently, as before.
/// - A registry reference: install what this media is. Somebody who
///   built media from their declaration and booted it was looking at
///   their own system, and installing something else is a surprise no
///   message makes acceptable.
/// - A `localhost/` reference on media with a restore pack: install
///   the image from the media, with no network. This is what `kuma iso`
///   makes from a local build.
/// - A `localhost/` reference on media without one, which is media
///   built by a kuma older than 45.10.0. It cannot
///   be pulled from anywhere, so the published image is the only thing
///   that can be installed, and the difference has to be said out loud
///   rather than discovered afterwards.
pub fn image_for_media(recorded: Option<&str>, carried: bool) -> (String, Option<String>) {
    let published = crate::PUBLISHED_IMAGE.to_string();
    let Some(recorded) = recorded.map(str::trim).filter(|r| !r.is_empty()) else {
        return (published, None);
    };
    if carried || unreachable_update_source(recorded).is_none() {
        return (recorded.to_string(), None);
    }
    let note = format!(
        "This will download and install {published}. It can differ from the system you \
         started from this media, which was built from {recorded} and can't be downloaded. \
         To install another image, name it: kuma install --image ghcr.io/<owner>/kuma:<tag>"
    );
    (published, Some(note))
}

/// A disk somebody might install onto, as `lsblk` describes it.
pub struct Disk {
    pub path: String,
    pub size: String,
    pub model: String,
    /// Everything mounted anywhere on it, found through partitions and
    /// through LUKS and LVM children. Non-empty means refuse.
    pub mounts: Vec<String>,
}

/// The disks worth offering, from `lsblk -J -o NAME,SIZE,MODEL,TYPE,MOUNTPOINTS`.
///
/// Pure over the JSON so the list a person chooses from is testable
/// without spare hardware, which matters more here than usual: choosing
/// wrong is not recoverable.
///
/// zram and loop devices are dropped. Both report `type: "disk"`, and
/// neither is a thing anyone can install onto: one is compressed RAM,
/// the other is a file. A list that offers them invites a mistake in the
/// one place a mistake is permanent.
pub fn disks_from_lsblk(json: &str) -> Result<Vec<Disk>> {
    fn mounts_of(node: &serde_json::Value, out: &mut Vec<String>) {
        if let Some(points) = node.get("mountpoints").and_then(|v| v.as_array()) {
            for point in points.iter().filter_map(|p| p.as_str()) {
                if !point.is_empty() {
                    out.push(point.to_string());
                }
            }
        }
        // Recursive, because the mount that matters is usually two levels
        // down: a partition holding a LUKS container holding the root.
        for child in node.get("children").and_then(|v| v.as_array()).into_iter().flatten() {
            mounts_of(child, out);
        }
    }

    let root: serde_json::Value =
        serde_json::from_str(json).context("cannot read the disk list from lsblk")?;
    let mut out = Vec::new();
    for dev in root.get("blockdevices").and_then(|v| v.as_array()).into_iter().flatten() {
        if dev.get("type").and_then(|v| v.as_str()) != Some("disk") {
            continue;
        }
        let name = dev.get("name").and_then(|v| v.as_str()).unwrap_or_default();
        if name.is_empty() || name.starts_with("zram") || name.starts_with("loop") {
            continue;
        }
        // A card reader with no card in it.
        if dev.get("size").and_then(|v| v.as_str()) == Some("0B") {
            continue;
        }
        let mut mounts = Vec::new();
        mounts_of(dev, &mut mounts);
        out.push(Disk {
            path: format!("/dev/{name}"),
            size: dev.get("size").and_then(|v| v.as_str()).unwrap_or("?").to_string(),
            model: dev.get("model").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
            mounts,
        });
    }
    Ok(out)
}

impl Disk {
    /// Why this disk cannot be chosen, if it cannot.
    fn unavailable(&self) -> Option<&'static str> {
        if self.mounts.iter().any(|at| at.starts_with("/run/initramfs/")) {
            Some("can't be used: you started from this one")
        } else if !self.mounts.is_empty() {
            Some("can't be used: it's in use")
        } else {
            None
        }
    }
}

/// Ask which disk, listing what was found.
///
/// Never picks for you, not even when exactly one disk is free. Every
/// other kuma verb can be undone; this one writes a partition table.
/// A single-candidate machine is also the most likely place for the one
/// disk to be the one you are running from.
///
/// In-use disks stay on the list, marked and refused, rather than being
/// hidden. Hiding them makes somebody wonder where their disk went and
/// look for it among the ones that are left.
pub fn choose_disk(mut disks: Vec<Disk>) -> Result<Disk> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        bail!("no disk was given and there's no terminal to ask in, so pass --disk");
    }
    if disks.is_empty() {
        bail!("no disks found to install onto");
    }
    // stderr, like every other prompt: stdout is the document's.
    eprintln!("\nWhich disk should kumaOS go on? Everything on it will be erased.\n");
    for (index, disk) in disks.iter().enumerate() {
        // The name and size first: that is how people know their disks
        // apart. The path is there for whoever goes by it.
        let model = if disk.model.is_empty() { "Unnamed disk" } else { &disk.model };
        eprintln!(
            "  {:>2}  {model}, {}  ({}){}",
            index + 1,
            disk.size,
            disk.path,
            disk.unavailable().map(|why| format!("  {why}")).unwrap_or_default()
        );
    }
    let free = disks.iter().filter(|d| d.mounts.is_empty()).count();
    if free == 0 {
        bail!("every disk here is in use, so there's nowhere safe to install");
    }
    loop {
        eprint!("\nType a number, or q to quit: ");
        std::io::stderr().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            bail!("no answer");
        }
        let answer = line.trim();
        if answer.eq_ignore_ascii_case("q") {
            bail!("nothing was changed");
        }
        match answer.parse::<usize>() {
            Ok(n) if n >= 1 && n <= disks.len() => {
                let disk = &disks[n - 1];
                if !disk.mounts.is_empty() {
                    eprintln!("You can't use that one. Pick another.");
                    continue;
                }
                // This list can be out of date by now. The caller checks
                // the disk again, and once more before erasing it.
                return Ok(disks.swap_remove(n - 1));
            }
            _ => eprintln!("Type a number from the list, or q to quit."),
        }
    }
}

/// EFI boot entries that appeared while installing, as `efibootmgr`
/// numbers them.
///
/// Installing wrote a boot entry into the firmware of the machine doing
/// the installing, because `bootupctl` names the ESP it just wrote and
/// asks the firmware to remember it. That is exactly right for a disk
/// and useless for a file: the entry points at a partition inside an
/// image, sorts itself to the front of the boot order, and names a
/// device no firmware can ever find.
///
/// bootc has no flag for this. `--generic-image` skips the firmware but
/// also installs every bootloader type, and this layout has no BIOS Boot
/// Partition, so it fails at `grub2-install` after the disk is already
/// written. It also deleted any entry that had the image's name, so on a
/// kumaOS machine it could delete the one that machine boots from. For a
/// file, the install script now runs bootupd itself, without the
/// firmware step. This stays to say so if an entry gets through anyway.
///
/// A diff of two `efibootmgr` listings rather than a search for kuma's
/// own name: the entry is named by the image's os-release, an install of
/// somebody else's image can call it anything, and the only thing kuma
/// knows for certain is that it was not there a minute ago.
pub fn new_efi_entries(before: &str, after: &str) -> Vec<String> {
    after
        .lines()
        .filter(|line| line.starts_with("Boot") && !before.lines().any(|old| old == *line))
        .filter_map(|line| {
            // `Boot0008* Kuma\tHD(1,GPT,...)`. The number is fixed width
            // and the rest is a device path nobody needs here.
            let rest = line.strip_prefix("Boot")?;
            let (number, _) = rest.split_at(rest.find(['*', ' '])?);
            (number.len() == 4 && number.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| number.to_string())
        })
        .collect()
}

/// Whether to encrypt the root, asked unless `--encrypt` already said so.
///
/// Not a default in either direction. Encryption on by default would
/// hand somebody a machine that stops at a passphrase prompt they never
/// asked for and cannot remove without reinstalling; off by default and
/// never asked is how a laptop ends up unencrypted because nothing
/// mentioned it. So the flag answers it early, a terminal is asked, and
/// a pipe with no flag gets the safe-to-be-wrong answer: an unencrypted
/// machine can be reinstalled, and a machine whose passphrase nobody
/// chose cannot be booted.
pub fn ask_encrypt(flagged: bool) -> Result<bool> {
    use std::io::{IsTerminal, Write};
    if flagged {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    loop {
        // stderr, like `ask_account` and `ask_hostname`. A prompt on
        // stdout would land inside the JSON document that `--json --yes`
        // promises is the only thing there.
        eprint!(
            "\nEncrypt this disk? It keeps your files private if the computer is lost or \
             stolen. You'll type a passphrase every time it starts, and if you forget it, \
             nobody can get your files back. [y/N] "
        );
        std::io::stderr().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            return Ok(false);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "" | "n" | "no" => return Ok(false),
            _ => eprintln!("Answer y or n."),
        }
    }
}

/// Whether this machine gets a swapfile, and how big.
///
/// Two questions rather than one, in the shape `ask_encrypt` already
/// uses: a yes or no that defaults to no, and only a yes earns the
/// second. A single "size, or none" prompt would make everybody answer a
/// question about gibibytes in order to decline a feature.
///
/// Off when nobody is there to ask, for the same reason encryption is: a
/// pipe driving an install gets what it asked for on the command line
/// and nothing it did not.
///
/// The size is re-asked rather than fatal when it does not fit. Every
/// other answer in this interview is typed once and cannot be wrong in a
/// way the installer can see; this one can be too big for the disk, and
/// the disk is standing right there to be measured against. Failing the
/// whole install over a number somebody can retype would mean answering
/// the account and hostname questions again for nothing.
pub fn ask_swap(
    flagged: Option<&str>,
    ram_mib: Option<u64>,
    default_mib: Option<u64>,
    spare_mib: u64,
) -> Result<Option<u64>> {
    use std::io::{IsTerminal, Write};
    if let Some(text) = flagged {
        let asked = hibernate::parse_size(text)?;
        if let Some(mib) = asked {
            // A flag is not a conversation: this one cannot be re-asked,
            // so it fails here, before the disk is touched.
            if let Some(why) = hibernate::objections(mib, spare_mib, hibernate::SPARE_AT_INSTALL)
                .into_iter()
                .next()
            {
                bail!("{why}");
            }
        }
        return Ok(asked);
    }
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }
    // A default only counts as one if it fits. On a disk with no room to
    // spare, offering the size of memory would be offering a number the
    // next line refuses.
    let default_mib = default_mib.filter(|mib| *mib <= spare_mib);
    loop {
        // stderr, like every other prompt here: stdout is where
        // `--json --yes` promises exactly one document.
        eprint!(
            "\nSet up hibernation? It saves what's open to disk and turns the computer off, \
             so it uses no battery."
        );
        if let Some(mib) = default_mib {
            eprint!(" It takes {} of disk space.", hibernate::size_words(mib));
        }
        eprint!(" [y/N] ");
        std::io::stderr().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            return Ok(None);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            // The size of memory is the right answer whenever it fits,
            // and `--swap` is there for anybody who wants another.
            "y" | "yes" if default_mib.is_some() => return Ok(default_mib),
            "y" | "yes" => break,
            "" | "n" | "no" => return Ok(None),
            _ => eprintln!("Answer y or n."),
        }
    }
    loop {
        let memory = match ram_mib {
            Some(mib) => {
                format!(", and this computer has {} of memory", hibernate::size_words(mib))
            }
            None => String::new(),
        };
        eprint!(
            "How much disk space for it? There's {} to spare{memory}. Type a size such as 16G, or none: ",
            hibernate::size_words(spare_mib)
        );
        std::io::stderr().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let answer = line.trim();
        if answer.is_empty() {
            eprintln!("Type a size like 16G, or none.");
            continue;
        }
        let parsed = match hibernate::parse_size(answer) {
            Ok(parsed) => parsed,
            Err(why) => {
                eprintln!("{why}");
                continue;
            }
        };
        let Some(mib) = parsed else { return Ok(None) };
        match hibernate::objections(mib, spare_mib, hibernate::SPARE_AT_INSTALL).into_iter().next()
        {
            Some(why) => eprintln!("{why}"),
            None => return Ok(Some(mib)),
        }
    }
}

/// Which keyboard layout, from a short list.
///
/// Only layouts that work at the boot prompt and in the desktop are
/// offered, so there is no choice here that leaves either one wrong.
pub fn ask_keymap(current: &str) -> Result<String> {
    use crate::keymap::{offered_name, OFFERED};
    let default = if offered_name(current).is_some() { current } else { OFFERED[0].0 };
    eprintln!("\nWhich keyboard do you have?\n");
    for (index, (_, name)) in OFFERED.iter().enumerate() {
        eprintln!("  {:>2}  {name}", index + 1);
    }
    loop {
        let shown = offered_name(default).unwrap_or(default);
        let typed = ask_line(&format!("\nType a number, or press Enter for {shown}: "))?;
        if typed.is_empty() {
            return Ok(default.to_string());
        }
        match chosen_keymap(&typed) {
            Some(code) => return Ok(code.to_string()),
            None => eprintln!("Type a number from 1 to {}.", OFFERED.len()),
        }
    }
}

/// A layout by its number in the list, its name or its code.
fn chosen_keymap(typed: &str) -> Option<&'static str> {
    let offered = crate::keymap::OFFERED;
    if let Ok(number) = typed.parse::<usize>() {
        return number.checked_sub(1).and_then(|at| offered.get(at)).map(|(code, _)| *code);
    }
    offered
        .iter()
        .find(|(code, name)| code.eq_ignore_ascii_case(typed) || name.eq_ignore_ascii_case(typed))
        .map(|(code, _)| *code)
}

/// Refuse a layout that might not work at the boot prompt.
pub fn check_keymap(layout: &str) -> Result<()> {
    if crate::keymap::offered_name(layout).is_none() {
        let codes: Vec<&str> = crate::keymap::OFFERED.iter().map(|(code, _)| *code).collect();
        bail!(
            "the installer doesn't offer the keyboard layout {layout:?}.\n\nChoose one of: \
             {}\n\nFor any other, install with one of these, then run sudo kuma keymap apply \
             afterwards.",
            codes.join(", ")
        );
    }
    Ok(())
}

/// Let somebody see what their keys type before they type a passphrase
/// nobody can see. This is the only chance to notice: a passphrase typed
/// in the wrong layout matches itself twice, then fails at every boot.
pub fn keyboard_types_right() -> Result<bool> {
    ask_line("\nLet's check it. Type a few letters and symbols, then press Enter:\n> ")?;
    loop {
        match ask_line("Did every key type what you expected? [y/n] ")?.to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => eprintln!("Type y or n."),
        }
    }
}

/// Where this computer is, as a time zone, from a city or a country.
/// None leaves it on UTC. `current` is offered when this session has one.
pub fn ask_timezone(current: Option<&str>) -> Result<Option<String>> {
    use crate::timezone::{search, zones};
    let zones = zones();
    if zones.is_empty() {
        return Ok(current.map(str::to_string));
    }
    let enter = match current {
        Some(zone) => format!("for {zone}"),
        None => "to skip and use UTC".to_string(),
    };
    loop {
        let typed = ask_line(&format!(
            "\nFor the clock, type a big city near you or your country. \
             Or press Enter {enter}: "
        ))?;
        if typed.is_empty() {
            return Ok(current.map(str::to_string));
        }
        if typed.eq_ignore_ascii_case("utc") {
            return Ok(Some("UTC".to_string()));
        }
        let found = search(&zones, &typed);
        match found.as_slice() {
            [] => eprintln!("Nothing matches that. Try a bigger city nearby, or your country."),
            [only] => return Ok(Some(only.name.clone())),
            several if several.len() > 40 => {
                eprintln!("That matches too many places. Try a city.")
            }
            several => {
                eprintln!();
                for (index, zone) in several.iter().enumerate() {
                    eprintln!("  {:>2}  {}", index + 1, zone.label());
                }
                let number = ask_line("\nType a number, or press Enter to search again: ")?;
                if let Some(zone) =
                    number.parse::<usize>().ok().and_then(|n| several.get(n.checked_sub(1)?))
                {
                    return Ok(Some(zone.name.clone()));
                }
            }
        }
    }
}

/// The Wi-Fi connection in use, as its name and NetworkManager id, from
/// `nmcli -t -e no -f UUID,TYPE,NAME connection show --active`. The name
/// comes last because it can hold a colon.
pub fn wifi_in_use(nmcli: &str) -> Option<(String, String)> {
    nmcli.lines().find_map(|line| {
        let mut fields = line.splitn(3, ':');
        let (id, kind, name) = (fields.next()?, fields.next()?, fields.next()?);
        let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        // Anybody nearby can name a network, so it is cleaned before it
        // is printed.
        let name: String = name.chars().filter(|c| !c.is_control()).collect();
        (kind == "802-11-wireless" && plain).then(|| (name, id.to_string()))
    })
}

/// Whether to keep the Wi-Fi connection this session is using.
///
/// Asked because the password is saved on the new disk. Yes by default
/// because the first start downloads apps, and a restore needs a network
/// before anybody can log in to join one.
pub fn ask_keep_wifi(name: &str) -> Result<bool> {
    loop {
        let typed = ask_line(&format!(
            "\nKeep using the Wi-Fi network {name} after installing? The new system \
             needs the internet to finish setting up. This saves its password there. [Y/n] "
        ))?;
        match typed.to_lowercase().as_str() {
            "" | "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => eprintln!("Type y or n."),
        }
    }
}

/// The last question. A word rather than y or Enter, because those are
/// what a hand does by itself after a dozen questions.
pub fn confirm_erase() -> Result<()> {
    let typed = ask_line("\nType erase to start, or press Enter to cancel: ")?;
    if !agrees_to_erase(&typed) {
        bail!("cancelled; nothing was erased");
    }
    Ok(())
}

fn agrees_to_erase(typed: &str) -> bool {
    typed.trim().eq_ignore_ascii_case("erase")
}

/// The passphrase that unlocks the disk at every boot.
///
/// Asked twice on a terminal, because a mistyped one is not discovered
/// until the machine will not boot and there is nothing left to compare
/// it against. From stdin otherwise, one line, ahead of the account
/// password for the same reason it is asked first: it decides the shape
/// of the disk, and the account does not.
///
/// No minimum length and no strength opinion. Unlike everything else
/// decided here, this one *can* be changed later on the installed
/// machine (`cryptsetup luksChangeKey`), so a rule invented here would
/// be a rule nothing enforces afterwards.
pub fn ask_passphrase() -> Result<String> {
    use std::io::IsTerminal;
    let passphrase = if std::io::stdin().is_terminal() {
        ask_secret("Choose a disk passphrase: ", "Type it again: ")?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    if passphrase.is_empty() {
        bail!("the passphrase is empty, so the disk would be encrypted with nothing");
    }
    Ok(passphrase)
}

/// Refuse an account first boot could not make, as far as can be told
/// without the image. `account_guard` asks the image the rest.
///
/// `taken` is the names the running system uses, where that system is
/// kuma: live media is the same distribution as what it installs, and
/// can say no before the disk is erased.
///
/// All three end up inside single quotes in files root runs, the user
/// file and the install's Containerfile, and nothing here lets a quote
/// through.
pub fn check_account(
    name: Option<&str>,
    groups: &[String],
    shell: Option<&str>,
    taken: &[String],
) -> Result<()> {
    if let Some(name) = name {
        crate::config::validate_name(name, "user.name", &['.', '-', '_'])?;
        if name.chars().all(|c| c.is_ascii_digit()) {
            bail!("the account name {name:?} is only digits, which Linux doesn't allow");
        }
        if name == "root" || taken.iter().any(|used| used == name) {
            bail!("the account name {name:?} is already used by the system; pick another");
        }
    }
    for group in groups {
        crate::config::validate_name(group, "user.groups", &['.', '-', '_'])?;
    }
    if let Some(shell) = shell {
        crate::config::validate_name(shell, "user.shell", &['.', '-', '_'])?;
    }
    Ok(())
}

/// The account and group names this system uses for itself. Empty off
/// kuma, where they say nothing about the image.
pub fn system_names() -> Vec<String> {
    if !std::path::Path::new("/usr/lib/kuma").is_dir() {
        return Vec::new();
    }
    ["/etc/passwd", "/usr/lib/passwd", "/etc/group", "/usr/lib/group"]
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .flat_map(|text| system_names_in(&text))
        .collect()
}

/// The names in a passwd or group file whose id is below 1000. People
/// start there, and their names are free on another machine.
fn system_names_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let id: u32 = fields.nth(1)?.parse().ok()?;
            (id < 1000).then(|| name.to_string())
        })
        .collect()
}

/// Ask for the account the target will create at first boot.
///
/// Not a terminal: the name comes from `--user` and stdin supplies the
/// password, one line, nothing else. That is what keeps the password out
/// of argv where `ps` would show it, and it is why there is no
/// `--password` flag. Omitting `--user` there is an error rather than a
/// prompt nobody is present to answer.
pub fn ask_account(
    name: Option<String>,
    groups: Vec<String>,
    shell: Option<String>,
) -> Result<Account> {
    use std::io::IsTerminal;
    let interactive = std::io::stdin().is_terminal();
    // Before the password prompt: refusing an argument after making
    // somebody type a password twice is a worse way to say it.
    check_account(name.as_deref(), &groups, shell.as_deref(), &system_names())?;
    let name = match name {
        Some(name) => name,
        None if interactive => loop {
            let name = ask_line("\nChoose a username, like sam: ")?;
            match check_account(Some(&name), &[], None, &system_names()) {
                Ok(()) => break name,
                Err(why) => eprintln!("{why:#}"),
            }
        },
        None => bail!("there's no account name: pass --user, or run this in a terminal"),
    };

    let password = if interactive {
        ask_secret(&format!("Choose a password for {name}: "), "Type it again: ")?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    if password.is_empty() {
        bail!("the password is empty, so nobody could log in to the installed computer");
    }
    Ok(Account { name, password_hash: crate::hash_password(&password)?, groups, shell })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account {
            name: "mira".into(),
            password_hash: "$6$abc$def".into(),
            groups: vec!["wheel".into()],
            shell: Some("fish".into()),
        }
    }

    /// The installer writes what the converger already reads. If these
    /// drift, an installed machine silently comes up with no account,
    /// which is the exact failure this verb exists to prevent.
    #[test]
    fn the_written_file_is_what_user_sync_sources() {
        let text = user_file(&account(), None);
        assert!(text.contains("KUMA_USER='mira'"));
        assert!(text.contains("KUMA_GROUPS='wheel'"));
        assert!(text.contains("KUMA_PASSWORD_HASH='$6$abc$def'"));
        assert!(text.contains("KUMA_SHELL='/usr/bin/fish'"));
        // Unset means absent, not empty: the sync script treats an empty
        // KUMA_SHELL as set and would pass useradd nothing.
        let bare = Account { shell: None, ..account() };
        assert!(!user_file(&bare, None).contains("KUMA_SHELL"));
        // Shell-sourceable: one KEY='value' per line, nothing else.
        for line in text.lines() {
            assert!(line.contains("='"), "not a shell assignment: {line}");
        }
    }

    /// A public key's trailing comment is free text fixed at the moment
    /// the key was generated, so it can hold anything a hostname or a
    /// `-C` once held, quotes included. The user file is sourced by the
    /// converger with set -euo pipefail, so a raw quote does not stop at
    /// looking wrong — it swallows the rest of the file, and the machine
    /// comes up with no account. (The old bib path had the same test
    /// against TOML; the guarantee moved here with the file.)
    #[test]
    fn a_pubkey_comment_cannot_break_the_user_file() {
        let hostile = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5 a 'quoted\\name'";
        let text = user_file(&account(), Some(hostile));
        // Escaped, not raw: the value survives sourcing with its quote.
        let sourced = format!("{}\necho \"$KUMA_SSH_KEY\"\n", text);
        let got = std::process::Command::new("bash").arg("-c").arg(&sourced).output().unwrap();
        assert!(got.status.success());
        assert_eq!(String::from_utf8(got.stdout).unwrap().trim(), hostile);
        // And a VM that names no key writes no line at all.
        assert!(!user_file(&account(), None).contains("KUMA_SSH_KEY"));
    }

    #[test]
    fn only_a_whole_disk_can_be_partitioned() {
        for fine in ["disk\n", "loop"] {
            assert_eq!(whole_disk_objection("/dev/sda", fine), None, "{fine:?}");
        }
        assert!(whole_disk_objection("/dev/sda", "").is_some(), "no answer is not a yes");
        assert!(whole_disk_objection("/dev/sda2", "part\n").unwrap().contains("whole disk"));
        for other in ["crypt", "lvm", "raid1", "rom", "mpath"] {
            assert!(whole_disk_objection("/dev/x", other).unwrap().contains(other));
        }
    }

    /// What lsblk said in a VM with a btrfs raid1 on vdb and vdc, mounted
    /// at /live: the mount was on vdb, and vdc was accepted.
    #[test]
    fn every_disk_of_a_btrfs_filesystem_is_refused() {
        let json = r#"{"blockdevices": [
            {"path": "/dev/vda", "fstype": null, "uuid": null, "children": [
                {"path": "/dev/vda3", "fstype": "btrfs", "uuid": "alone"}]},
            {"path": "/dev/vdb", "fstype": "btrfs", "uuid": "pair"},
            {"path": "/dev/vdc", "fstype": null, "uuid": null, "children": [
                {"path": "/dev/vdc1", "fstype": "crypto_LUKS", "uuid": "luks", "children": [
                    {"path": "/dev/mapper/c", "fstype": "btrfs", "uuid": "pair"}]}]},
            {"path": "/dev/vdd", "fstype": "ext4", "uuid": "pair"}
        ]}"#;
        let b = shared_btrfs_objections("/dev/vdb", json).unwrap();
        assert_eq!(b.len(), 1);
        assert!(b[0].contains("also on /dev/mapper/c"), "{b:?}");
        let c = shared_btrfs_objections("/dev/vdc", json).unwrap();
        assert!(c.len() == 1 && c[0].contains("also on /dev/vdb"), "{c:?}");
        for free in ["/dev/vda", "/dev/vdd", "/dev/vde"] {
            assert!(shared_btrfs_objections(free, json).unwrap().is_empty(), "{free}");
        }
        assert!(shared_btrfs_objections("/dev/vdb", "").is_err(), "no answer is not a yes");
    }

    /// From a VM: vdc and vda shared a mounted btrfs, and vdb3 was the
    /// system. lsblk showed nothing mounted on vda.
    #[test]
    fn every_disk_the_kernel_uses_for_btrfs_is_refused() {
        let in_use = "/sys/fs/btrfs/aa-1/devices/vdb3\n/sys/fs/btrfs/bb-2/devices/vda\n\
                      /sys/fs/btrfs/bb-2/devices/vdc\n/sys/fs/btrfs/cc-3/devices/cciss!c0d0p1\n";
        for (tree, name) in [
            ("vda\n", "vda"),
            ("vdc", "vdc"),
            ("vdb\nvdb1\nvdb3\n", "vdb3"),
            ("cciss/c0d0\ncciss/c0d0p1", "cciss/c0d0p1"),
        ] {
            let found = mounted_btrfs_objections(tree, in_use).unwrap();
            assert!(found.len() == 1 && found[0].contains(&format!("/dev/{name} ")), "{found:?}");
        }
        assert!(mounted_btrfs_objections("vd\nvdd\nvdb33", in_use).unwrap().is_empty());
        assert!(mounted_btrfs_objections("vda", "").unwrap().is_empty(), "nothing is mounted");
        assert!(mounted_btrfs_objections("\n", in_use).is_err(), "no answer is not a yes");
    }

    #[test]
    fn every_device_but_optical_drives_is_read() {
        let json = r#"{"blockdevices": [
            {"path": "/dev/sr0", "type": "rom"},
            {"path": "/dev/vda", "type": "disk", "children": [
                {"path": "/dev/vda1", "type": "part", "children": [
                    {"path": "/dev/md0", "type": "raid1"}]}]},
            {"path": "/dev/vdb", "type": "disk", "children": [
                {"path": "/dev/md0", "type": "raid1"}]}
        ]}"#;
        let (here, elsewhere) = devices_to_read("/dev/vda", json).unwrap();
        assert_eq!(here, ["/dev/vda", "/dev/vda1", "/dev/md0"]);
        assert_eq!(elsewhere, ["/dev/vdb"]);
        assert!(devices_to_read("/dev/vdz", json).is_err(), "a disk lsblk doesn't list");
        assert!(devices_to_read("/dev/vda", "").is_err());
        let unnamed = r#"{"blockdevices": [{"path": "/dev/vda"}, {"type": "disk"}]}"#;
        assert!(devices_to_read("/dev/vda", unnamed).is_err(), "a device it can't read");
    }

    /// From a VM: vdc had held ext4, and mkfs.btrfs left its signature.
    /// lsblk said vdc was blank, and the install erased it.
    #[test]
    fn an_old_signature_does_not_hide_a_shared_btrfs() {
        let one = |kind: &str, uuid: &str| format!(r#"{{"type": "{kind}", "uuid": {uuid}}}"#);
        let said = |devices: &[(&str, &[String])]| -> String {
            devices
                .iter()
                .map(|(path, found)| {
                    format!("kuma-device {path}\n{{\n \"signatures\": [{}]\n}}\n", found.join(","))
                })
                .collect()
        };
        let paths = |list: &[&str]| list.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let (ext4, btrfs) = (one("ext4", r#""old""#), one("btrfs", r#""pair""#));
        let all = said(&[
            ("/dev/vda", std::slice::from_ref(&btrfs)),
            ("/dev/vdb", &[one("gpt", "null")]),
            ("/dev/vdc", &[ext4.clone(), btrfs.clone()]),
            ("/dev/vdd", &[ext4, one("btrfs", r#""alone""#)]),
            ("/dev/vde", &[]),
        ]);
        let every = ["/dev/vda", "/dev/vdb", "/dev/vdc", "/dev/vdd", "/dev/vde"];
        let check = |disk: &str| {
            let others: Vec<&str> = every.into_iter().filter(|d| *d != disk).collect();
            signature_objections(&paths(&[disk]), &paths(&others), &all).unwrap()
        };
        for (disk, other) in [("/dev/vdc", "/dev/vda"), ("/dev/vda", "/dev/vdc")] {
            let found = check(disk);
            assert!(
                found.len() == 1 && found[0].contains(&format!("also on {other}")),
                "{found:?}"
            );
        }
        for free in ["/dev/vdb", "/dev/vdd", "/dev/vde"] {
            assert!(check(free).is_empty(), "{free}");
        }

        // One objection for each kind, however many copies there are.
        let zfs = one("zfs_member", r#""1""#);
        let members = said(&[("/dev/x", &[zfs.clone(), zfs, one("LVM2_member", r#""2""#)])]);
        assert_eq!(signature_objections(&paths(&["/dev/x"]), &[], &members).unwrap().len(), 2);

        // No answer is not a yes, whichever disk it was about.
        let (x, y) = (paths(&["/dev/x"]), paths(&["/dev/y"]));
        for bad in ["", "kuma-device /dev/x", "kuma-device /dev/x\n{}", "kuma-device /dev/x\n{"] {
            assert!(signature_objections(&x, &[], bad).is_err(), "{bad:?}");
        }
        assert!(signature_objections(&x, &y, &said(&[("/dev/x", &[])])).is_err());
    }

    /// Runs it on real files: wipefs must only ever look, and one it
    /// can't read has to fail the whole check.
    #[test]
    fn reading_signatures_changes_nothing_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        let blank = dir.path().join("blank");
        std::fs::write(&blank, vec![0u8; 1 << 20]).unwrap();
        // Swap's signature needs no tool to make: version 1, the number
        // of its last page, and its name at the end of the first page.
        let swap = dir.path().join("swap");
        let mut bytes = vec![0u8; 1 << 20];
        bytes[1024] = 1;
        bytes[1028] = 255;
        bytes[4086..4096].copy_from_slice(b"SWAPSPACE2");
        std::fs::write(&swap, &bytes).unwrap();
        let run = |files: &[&std::path::Path]| {
            std::process::Command::new("sh")
                .args(["-c", READ_SIGNATURES, "sh"])
                .arg(crate::partition::TOOL_DIRS.join(":"))
                .args(files)
                .output()
                .unwrap()
        };
        let out = run(&[&blank, &swap]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.contains("\"swap\""), "{said}");
        let names: Vec<String> = [&blank, &swap].iter().map(|p| p.display().to_string()).collect();
        assert!(signature_objections(&names[..1], &names[1..], &said).unwrap().is_empty());
        assert_eq!(std::fs::read(&swap).unwrap(), bytes, "it only looks");
        assert!(!run(&[&dir.path().join("gone"), &blank]).status.success());
    }

    /// A mounted partition of the target is the one thing between this
    /// verb and destroying the medium it is running from. On live media
    /// the ISO is mounted, and a person who typed the wrong letter would
    /// otherwise find out afterwards.
    #[test]
    fn a_mounted_partition_of_the_target_is_an_objection() {
        let mounts = "\
/dev/nvme0n1p3 / btrfs rw 0 0
/dev/nvme0n1p2 /boot ext4 rw 0 0
/dev/sr0 /run/initramfs/live iso9660 ro 0 0
tmpfs /tmp tmpfs rw 0 0
";
        let objections = disk_objections("/dev/nvme0n1", mounts, "", false);
        assert_eq!(objections.len(), 2, "both partitions of the target");

        // A different disk is not an objection just because it exists.
        assert!(disk_objections("/dev/sda", mounts, "", false).is_empty());
        // ... and the partition-suffix match must not fire on a disk
        // whose name merely starts the same way.
        assert!(disk_objections("/dev/nvme0", mounts, "", false).is_empty());
    }

    /// The case /proc/mounts cannot see, and the one most likely to be
    /// somebody's actual laptop: every partition inside a LUKS container,
    /// so the mount table names /dev/mapper/luks-... and never the disk.
    /// Without lsblk this disk looks idle and gets wiped while running.
    #[test]
    fn an_encrypted_disk_with_no_direct_mounts_is_still_in_use() {
        let mounts = "\
/dev/mapper/luks-f5d1fc89 /sysroot btrfs rw 0 0
/dev/mapper/luks-f5d1fc89 /var btrfs rw 0 0
";
        assert!(
            disk_objections("/dev/nvme0n1", mounts, "", false).is_empty(),
            "the mount table genuinely cannot see this, which is the point"
        );
        let lsblk = "/var\n/sysroot\n\n/boot\n";
        let objections = disk_objections("/dev/nvme0n1", mounts, lsblk, false);
        assert_eq!(objections.len(), 3, "blank lines are unmounted partitions");
        assert!(objections.iter().all(|o| o.contains("in use at")));
    }

    /// Both sources naming the same mount point is one objection, not two.
    #[test]
    fn the_two_sources_do_not_double_report() {
        let mounts = "/dev/sda1 /boot ext4 rw 0 0\n";
        let objections = disk_objections("/dev/sda", mounts, "/boot\n", false);
        assert_eq!(objections.len(), 1);
    }

    /// A member of a volume beyond this disk is refused with nothing
    /// mounted: that is the case the mount checks cannot see. A plain
    /// filesystem, an unopened LUKS container and an absent lsblk are
    /// the ordinary reinstall, and objecting to any of them would break
    /// it.
    #[test]
    fn a_member_of_another_volume_is_refused_without_being_mounted() {
        let tree = "btrfs\nLVM2_member\nlinux_raid_member\n";
        let objections = membership_objections(tree);
        assert_eq!(objections.len(), 2, "{objections:?}");
        assert!(objections[0].contains("LVM2_member"));
        assert!(objections[1].contains("linux_raid_member"));

        let reinstall = "crypto_LUKS\nbtrfs\nvfat\nswap\n\n";
        assert!(membership_objections(reinstall).is_empty());
        assert!(membership_objections("").is_empty(), "a blank disk");
    }

    /// zram reports `type: "disk"` and would otherwise appear in a list
    /// somebody picks from with no undo. It is compressed RAM.
    #[test]
    fn the_disk_list_offers_only_things_that_can_be_installed_onto() {
        let json = r#"{"blockdevices":[
          {"name":"zram0","size":"8G","model":null,"type":"disk","mountpoints":["[SWAP]"]},
          {"name":"loop0","size":"1G","model":null,"type":"disk","mountpoints":[]},
          {"name":"sr0","size":"1.5G","model":"QEMU DVD-ROM","type":"rom","mountpoints":["/run/initramfs/live"]},
          {"name":"sda","size":"932G","model":"ST1000LM035 ","type":"disk","mountpoints":[]}
        ]}"#;
        let disks = disks_from_lsblk(json).unwrap();
        assert_eq!(disks.len(), 1, "zram, loop and the optical drive are not targets");
        assert_eq!(disks[0].path, "/dev/sda");
        assert_eq!(disks[0].model, "ST1000LM035", "lsblk pads the model");
        assert!(disks[0].mounts.is_empty());
    }

    /// The mount that decides it is usually two levels down: a partition
    /// holding a LUKS container holding the root. A list built from the
    /// top level alone shows the running system's disk as free.
    #[test]
    fn a_disk_is_in_use_when_anything_nested_under_it_is_mounted() {
        let json = r#"{"blockdevices":[
          {"name":"nvme0n1","size":"476.9G","model":"Micron","type":"disk","mountpoints":[],
           "children":[
             {"name":"nvme0n1p1","size":"600M","type":"part","mountpoints":["/boot/efi"]},
             {"name":"nvme0n1p3","size":"474G","type":"part","mountpoints":[],
              "children":[{"name":"luks-abc","size":"474G","type":"crypt","mountpoints":["/sysroot","/var"]}]}
           ]}
        ]}"#;
        let disks = disks_from_lsblk(json).unwrap();
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].mounts, vec!["/boot/efi", "/sysroot", "/var"]);
    }

    #[test]
    fn a_path_that_is_not_a_device_is_an_objection() {
        assert!(!disk_objections("nvme0n1", "", "", false).is_empty());
        assert!(!disk_objections("/home/me/disk.img", "", "", false).is_empty());
    }

    /// Installing to a file is installing to a disk image, which bootc
    /// writes through a loopback device. The device-path rule has to
    /// stand down for it, and every other check has to stay: a disk
    /// image someone has mounted is exactly as bad to overwrite as a
    /// disk, and more likely to be in use without being noticed.
    /// A machine that cannot update is not a machine anybody wants, and
    /// nothing about the install says so: it succeeds, boots, works, and
    /// fails the first time it is asked to take a new image.
    #[test]
    fn a_local_image_cannot_be_what_a_machine_updates_from() {
        assert!(unreachable_update_source("localhost/kuma:latest").is_some());
        assert!(unreachable_update_source("ghcr.io/someone/kuma:niri").is_none());
        // Not a prefix match on the word: a registry that merely starts
        // with those letters is somebody's real host.
        assert!(unreachable_update_source("localhost.example.com/kuma:v1").is_none());
        // podman finds a local image by a short name, and the installed
        // machine would look for the same name on Docker Hub.
        for short in ["kuma", "kuma:latest", "someone/kuma:niri", "docker://ghcr.io/o/kuma:niri"] {
            assert!(unreachable_update_source(short).is_some(), "{short}");
        }
        assert!(unreachable_update_source("registry.lan:5000/kuma:niri").is_none());
    }

    /// What a bare `kuma install` writes, which was kuma's published
    /// image on every medium regardless of what that medium was. Someone
    /// could build installer media from their own declaration, boot it,
    /// look at their own desktop, install, and get a different system,
    /// with nothing anywhere saying so.
    #[test]
    fn a_bare_install_writes_the_media_it_can_actually_pull() {
        // An ordinary machine, and media built before this was recorded.
        let (image, note) = image_for_media(None, false);
        assert_eq!(image, crate::PUBLISHED_IMAGE);
        assert!(note.is_none(), "nothing recorded is not worth a paragraph");

        // Media built from something installable: install what you booted.
        let (image, note) = image_for_media(Some("ghcr.io/someone/kuma:cosmic"), false);
        assert_eq!(image, "ghcr.io/someone/kuma:cosmic");
        assert!(note.is_none());

        // The common case, since `kuma build` writes a localhost tag. The
        // published image is the only installable answer, and the
        // difference is said rather than left to be discovered.
        let (image, note) = image_for_media(Some("localhost/kuma:latest"), false);
        assert_eq!(image, crate::PUBLISHED_IMAGE);
        let note = note.expect("a substitution this surprising has to be announced");
        assert!(note.contains("localhost/kuma:latest"));
        assert!(note.contains(crate::PUBLISHED_IMAGE));
        assert!(note.contains("--image"), "and it has to say how to get what you built");

        // A file with a trailing newline is what `printf` writes, and an
        // empty one is a record that failed to say anything.
        assert_eq!(image_for_media(Some("ghcr.io/o/k:t\n"), false).0, "ghcr.io/o/k:t");
        assert_eq!(image_for_media(Some("  "), false).0, crate::PUBLISHED_IMAGE);

        // Media that carries its local build installs that build, and has
        // nothing to warn about. Carrying cannot conjure a record, though.
        let (image, note) = image_for_media(Some("localhost/kuma:latest"), true);
        assert_eq!(image, "localhost/kuma:latest");
        assert!(note.is_none());
        assert_eq!(image_for_media(None, true).0, crate::PUBLISHED_IMAGE);
    }

    #[test]
    fn a_file_target_is_allowed_but_not_excused() {
        assert!(disk_objections("/var/tmp/kuma.raw", "", "", true).is_empty());
        let mounted = "/dev/loop0 /mnt/img ext4 rw 0 0\n";
        assert!(
            !disk_objections("/var/tmp/kuma.raw", mounted, "/mnt/img\n", true).is_empty(),
            "a mounted image is still in use"
        );
    }

    /// The account rides in as a layer rather than being written after
    /// the fact, and the installed machine still tracks the published
    /// image. Losing either half is silent: the first gives a machine
    /// with no account, the second a machine that can never update.
    #[test]
    fn the_derived_layer_carries_the_answers_at_0600() {
        let bare = Account { shell: None, ..account() };
        let out = install_containerfile("ghcr.io/example/kuma:niri", &bare, None);
        assert!(out.contains("FROM ghcr.io/example/kuma:niri"));
        assert!(out.contains("COPY --chmod=600 kuma-user /var/lib/kuma/user"));
        assert!(out.contains("COPY kuma-hostname /var/lib/kuma/hostname"));
        // Nothing to check when nobody asked for a shell: whatever the
        // image declares was already checked when the image was built.
        assert!(!out.contains("test -x"));
        // /etc is three-way merged against the published image on every
        // update, and a file shipped as image content is not a local
        // modification, so the merge would delete both of these.
        assert!(!out.contains("/etc/kuma/"));
    }

    /// A greeter that autologins the image author's account cannot start
    /// on a machine that has a different one. Proven on a real install:
    /// `pam_acct_mgmt: USER_UNKNOWN` from `getpwnam()` for an account
    /// the machine lacked, five restarts, then no greeter at all.
    #[test]
    fn autologin_for_an_account_this_machine_lacks_is_removed() {
        let out = install_containerfile("localhost/kuma:latest", &account(), None);
        assert!(out.contains(crate::containerfile::GREETD_CONF));
        // Cut at the section header, which is where kuma writes it.
        assert!(out.contains(r"sed -i '/^\[initial_session\]/,$d'"));
        // And only when the name differs: an image installed for the
        // account it declares is the case autologin was written for.
        assert!(out.contains("= 'mira' ]"));
        // The greeter survives; only its autologin goes.
        assert!(!out.contains("rm -f /etc/greetd"));
    }

    /// The other half of the same hazard, which no code can undo: the
    /// `user.groups` goes through validate_name from a declaration and
    /// did not from `--groups`, though both end up in the same
    /// root-sourced file.
    #[test]
    fn groups_from_the_command_line_are_validated_like_declared_ones() {
        let hostile = vec!["wheel'; touch /tmp/pwned; :'".to_string()];
        // Matched rather than unwrap_err'd: Account holds a password
        // hash and deliberately does not derive Debug, which is what
        // unwrap_err would require.
        match ask_account(Some("probe".into()), hostile, None) {
            Err(e) => assert!(e.to_string().contains("user.groups"), "{e}"),
            Ok(_) => panic!("a group that closes its own quoting was accepted"),
        }

        // Nothing about the fix may refuse the ordinary case, and the
        // interview is not reachable from a test, so this only asserts
        // the shape a real group name has to keep passing.
        for good in ["wheel", "libvirt", "docker", "video", "kuma-users", "group.with.dots"] {
            crate::config::validate_name(good, "user.groups", &['.', '-', '_'])
                .unwrap_or_else(|e| panic!("{good} should validate: {e}"));
        }
    }

    /// A restore that cannot work is worth refusing while the old
    /// machine's disk is still the only copy of the data. At first boot
    /// the only person who could read the error has walked away.
    #[test]
    fn a_restore_file_that_could_not_open_the_repository_is_refused() {
        // The address has to be in the file: the machine being restored
        // has no declaration yet, so there is nowhere else for it.
        let no_repo = "RESTIC_PASSWORD=hunter2\n";
        assert!(restore_file_is_usable(no_repo).unwrap_err().contains("RESTIC_REPOSITORY"));

        let no_password = "RESTIC_REPOSITORY=b2:kuma\n";
        assert!(restore_file_is_usable(no_password).unwrap_err().contains("RESTIC_PASSWORD"));

        let usable = "# recovery\nRESTIC_REPOSITORY=s3:https://minio.example:9000/kuma\n\
                      RESTIC_PASSWORD=hunter2\nAWS_ACCESS_KEY_ID=k\nAWS_SECRET_ACCESS_KEY=s\n";
        restore_file_is_usable(usable).unwrap();

        // A password held in a file beside it counts, which is the
        // shape restic prefers and the one that keeps a secret out of
        // an environment children inherit.
        let by_file = "RESTIC_REPOSITORY=b2:kuma\nRESTIC_PASSWORD_FILE=/run/key\n";
        restore_file_is_usable(by_file).unwrap();
    }

    /// The request rides in the same layer as the account, because it is
    /// the same kind of thing: an install-time answer that /var carries
    /// once. Without --restore it must leave no trace, so an ordinary
    /// install cannot end up with a unit waiting for a file it will
    /// never get.
    #[test]
    fn a_restore_request_rides_the_install_layer_only_when_asked() {
        let plain = install_containerfile("ghcr.io/example/kuma:niri", &account(), None);
        assert!(!plain.contains("restore"), "{plain}");

        let restoring =
            install_containerfile("ghcr.io/example/kuma:niri", &account(), Some("host=den\n"));
        assert!(restoring
            .contains("COPY --chmod=600 kuma-restore-secret /var/lib/kuma/secrets/restore.env"));
        assert!(restoring.contains("/var/lib/kuma/restore-request"));
        // 0600 on the credential and not on the request: one is a
        // secret and the other is a flag saying to look for it.
        let secret_line = restoring
            .lines()
            .find(|l| l.contains("restore.env"))
            .expect("the credential is copied");
        assert!(secret_line.contains("--chmod=600"), "{secret_line}");
    }

    /// image carries a password hash for an account this disk will never
    /// create. `kuma iso` warns about the same thing for media.
    #[test]
    fn installing_someone_elses_image_says_what_rides_along() {
        let baked = "schema_version = 1\n[user]\nname = \"kai\"\n\
                     password_hash = '$6$abc$def'\nautologin = true\n";
        let warning = baked_user_warning(baked, "mira").expect("a declared user is worth saying");
        assert!(warning.contains("kai"));
        assert!(warning.contains("password hash"));
        assert!(warning.contains("autologin"));
        // Nothing to warn about when the image declares the same account
        // it is being installed for, or declares none at all.
        assert!(baked_user_warning(baked, "kai").is_none());
        assert!(baked_user_warning("schema_version = 1\n", "mira").is_none());
        // A declaration without autologin still carries the hash, and
        // still says so, but has no greeter line to explain.
        let quiet = "schema_version = 1\n[user]\nname = \"kai\"\n";
        let warning = baked_user_warning(quiet, "mira").unwrap();
        assert!(warning.contains("password hash") && !warning.contains("autologin"));
    }

    /// An explicit --shell is the one thing here the image has never
    /// seen, so it is the one thing this layer checks. It fails the
    /// build rather than the boot, which is the difference between an
    /// install that stops and a machine nobody can log into.
    #[test]
    fn an_asked_for_shell_is_checked_before_the_account_is_written() {
        let out = install_containerfile("ghcr.io/example/kuma:niri", &account(), None);
        let guard = out.find("RUN test -x /usr/bin/fish").unwrap();
        assert!(guard < out.find("COPY --chmod=600").unwrap());
    }

    /// The entry an install leaves in this machine's firmware, which is
    /// pollution when the target was a file. Found by what changed, not
    /// by name: the name comes from the image being installed.
    #[test]
    fn a_boot_entry_that_was_not_there_before_is_reported() {
        let before = "\
BootCurrent: 0003
BootOrder: 0003,0000
Boot0000* Windows Boot Manager\tHD(1,GPT,c0355a54)/\\EFI\\Microsoft\\Boot\\bootmgfw.efi
Boot0003* Fedora\tHD(1,GPT,f3035b31)/\\EFI\\fedora\\shimx64.efi
";
        let after = "\
BootCurrent: 0003
BootOrder: 0008,0003,0000
Boot0000* Windows Boot Manager\tHD(1,GPT,c0355a54)/\\EFI\\Microsoft\\Boot\\bootmgfw.efi
Boot0003* Fedora\tHD(1,GPT,f3035b31)/\\EFI\\fedora\\shimx64.efi
Boot0008* Kuma\tHD(1,GPT,b0180ce6)/\\EFI\\fedora\\shimx64.efi
";
        assert_eq!(new_efi_entries(before, after), vec!["0008"]);
        // A reordered boot order is not a new entry, and neither is an
        // unchanged listing.
        assert!(new_efi_entries(after, after).is_empty());
        assert!(new_efi_entries(before, before).is_empty());
        // Nothing to say when the firmware cannot be read at all.
        assert!(new_efi_entries("", "").is_empty());
    }

    /// The flag answers the question, and a pipe with no flag answers it
    /// the way that can be undone. Both directions matter: an install
    /// driven by a script must not stop on a prompt nobody is there for,
    /// and it must not quietly encrypt a disk with a passphrase nobody
    /// chose either.
    ///
    /// The terminal branch cannot be reached from a test, which is why
    /// the two branches that can are pinned here.
    #[test]
    fn encryption_is_answered_by_the_flag_or_left_off_when_nobody_is_asked() {
        assert!(ask_encrypt(true).unwrap());
        assert!(!ask_encrypt(false).unwrap(), "piped stdin, no flag");
    }

    /// A name is the least consequential thing being decided here, so it
    /// is defaulted rather than demanded, and the default matches what
    /// every kuma image already bakes.
    #[test]
    fn the_hostname_falls_back_rather_than_failing() {
        assert_eq!(ask_hostname(Some("workshop".into())).unwrap(), "workshop");
        // Piped stdin takes the default instead of blocking on a prompt
        // nobody is there to answer.
        assert_eq!(ask_hostname(None).unwrap(), DEFAULT_HOSTNAME);
        assert!(ask_hostname(Some("not a hostname".into())).is_err());
    }

    #[test]
    fn a_layout_is_chosen_by_number_name_or_code_and_only_from_the_list() {
        assert_eq!(chosen_keymap("1"), Some("us"));
        assert_eq!(chosen_keymap("german"), Some("de"));
        assert_eq!(chosen_keymap("DE"), Some("de"));
        for bad in ["0", "99", "-1", "klingon", "d'e"] {
            assert_eq!(chosen_keymap(bad), None, "{bad}");
        }
        assert!(check_keymap("de").is_ok());
        assert!(check_keymap("ru").unwrap_err().to_string().contains("kuma keymap apply"));
    }

    #[test]
    fn the_wifi_in_use_is_found_among_other_connections() {
        let listing =
            "aaaa-1:802-3-ethernet:Wired\nbbbb-2:802-11-wireless:Cafe: up\u{1b}[2Jstairs\n";
        assert_eq!(wifi_in_use(listing), Some(("Cafe: up[2Jstairs".into(), "bbbb-2".into())));
        for none in ["", "aaaa-1:802-3-ethernet:Wired\n", "a'b:802-11-wireless:x\n", "junk"] {
            assert_eq!(wifi_in_use(none), None, "{none}");
        }
    }

    #[test]
    fn the_stick_you_started_from_is_named_and_an_empty_reader_is_left_out() {
        let disks = disks_from_lsblk(
            r#"{"blockdevices":[
            {"name":"sda","size":"58G","type":"disk","mountpoints":[null],
             "children":[{"name":"sda1","mountpoints":["/run/initramfs/live"]}]},
            {"name":"sdb","size":"0B","type":"disk","mountpoints":[null]},
            {"name":"sdc","size":"1T","type":"disk","mountpoints":["/data"]},
            {"name":"sdd","size":"1T","type":"disk","mountpoints":[null]}]}"#,
        )
        .unwrap();
        let why: Vec<_> = disks.iter().map(|d| (d.path.as_str(), d.unavailable())).collect();
        assert_eq!(why.len(), 3, "{why:?}");
        assert!(why[0].1.unwrap().contains("started from"));
        assert!(why[1].1.unwrap().contains("in use"));
        assert_eq!(why[2], ("/dev/sdd", None));
    }

    /// A machine whose image cannot restore would never read the request,
    /// and come up empty without a word.
    #[test]
    fn an_image_that_cannot_restore_is_refused() {
        let file = |request: Option<&str>| {
            install_containerfile("ghcr.io/example/kuma:niri", &account(), request)
        };
        assert!(!file(None).contains("kuma-restore"));
        let any = file(Some(&restore_request(None)));
        assert!(any.contains("test -x /usr/libexec/kuma-restore") && !any.contains("wanted="));
        let named = file(Some(&restore_request(Some("den"))));
        let guard = named.find("grep -q 'wanted='").unwrap();
        assert!(guard < named.find("COPY").unwrap(), "refused before anything is written");

        assert_eq!(restore_request(Some("den")), "host=den\n");
        for bad in ["", "-x", "a b", "a\nb", "$(id)"] {
            assert!(check_restore_host(bad).is_err(), "{bad}");
        }
        assert!(check_restore_host("Den-2.local").is_ok());
    }

    /// Every habit a hand has must cancel.
    #[test]
    fn only_the_word_erases_the_disk() {
        assert!(agrees_to_erase("erase") && agrees_to_erase(" Erase "));
        for no in ["", "y", "yes", "n", "eras", "erase it", "don't erase"] {
            assert!(!agrees_to_erase(no), "{no}");
        }
    }

    /// systemd ignores a hostname it does not like, and the machine
    /// comes up under another name with nothing said.
    #[test]
    fn a_hostname_systemd_would_ignore_is_refused() {
        let longest = "a".repeat(64);
        for good in ["workshop", "a.b", "my-laptop", "7", longest.as_str()] {
            assert!(check_hostname(good).is_ok(), "{good}");
        }
        let too_long = "a".repeat(65);
        for bad in ["a..b", "a.", ".a", "a-", "a.-b", "a-.b", too_long.as_str()] {
            assert!(check_hostname(bad).is_err(), "{bad}");
        }
    }

    /// Every one of these installed cleanly and booted to a machine
    /// nobody could log in to.
    #[test]
    fn an_account_first_boot_cannot_make_is_refused_before_the_disk_is_touched() {
        let taken = system_names_in(
            "greetd:x:979:979::/:/usr/sbin/nologin\nliveuser:x:1000:1000::/home/liveuser:/bin/bash\n",
        );
        assert_eq!(taken, vec!["greetd"], "a person's name is free on another machine");
        assert_eq!(system_names_in("wheel:x:10:me\nme:x:1000:\n"), vec!["wheel"]);
        let check = |name| check_account(Some(name), &[], None, &taken);
        for bad in ["root", "42", "greetd", "a'b", "-x", ""] {
            assert!(check(bad).is_err(), "{bad}");
        }
        for good in ["mira", "1bob", "a.b", "liveuser"] {
            assert!(check(good).is_ok(), "{good}");
        }
        assert!(check_account(None, &["wh'eel".into()], None, &[]).is_err());
        assert!(check_account(None, &[], Some("fi'sh"), &[]).is_err());
    }

    /// The running system is not always the image being installed, so
    /// the image is asked too, before anything is written from it.
    #[test]
    fn the_image_is_asked_whether_it_can_make_the_account() {
        let who = Account { groups: vec!["wheel".into(), "a.b".into()], ..account() };
        let out = install_containerfile("ghcr.io/example/kuma:niri", &who, None);
        let copy = out.find("COPY --chmod=600").unwrap();
        for needed in
            ["getent passwd 'mira'", "getent group 'mira'", "getent group 'wheel'", "+a[.]b("]
        {
            assert!(out.find(needed).unwrap() < copy, "{needed}");
        }
    }

    fn answers(browser: &str) -> Answers {
        Answers {
            user: "me".into(),
            groups: vec!["wheel".into()],
            shell: None,
            browser: Some(browser.into()),
            locale: None,
            input_methods: None,
        }
    }

    /// An image built from somebody's own declaration, in German with
    /// Japanese typing and Firefox.
    const OWN_IMAGE: &str = "schema_version = 1\n\n[system]\ndesktop = \"niri\"\n\
        locale = \"de_DE.UTF-8\"\ninput_methods = [\"japanese\"]\n\n\
        [packages]\nflatpak = [\"org.mozilla.firefox\"]\n";

    const IMAGE: &str = "schema_version = 1\n\n[system]\ndesktop = \"niri\"\n\n\
        [packages]\nflatpak = [\n    \"org.gnome.Calculator\",\n    \"app.zen_browser.zen\",\n    \
        \"io.github.celluloid_player.Celluloid\",\n]\n";

    /// Taking every default changes nothing but the account, so the
    /// machine declares exactly what its image does (#176).
    #[test]
    fn the_defaults_only_add_the_account() {
        let out = first_declaration(IMAGE, &answers("app.zen_browser.zen")).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(config.user.as_ref().unwrap().name, "me");
        assert_eq!(config.user.unwrap().groups, ["wheel"]);
        let image: crate::config::Config = toml::from_str(IMAGE).unwrap();
        assert_eq!(config.packages.flatpak, image.packages.flatpak);
        assert_eq!(config.system.desktop, image.system.desktop);
    }

    /// Another browser takes Zen's place in the list and nothing else moves.
    #[test]
    fn another_browser_replaces_zen_where_it_was() {
        let out = first_declaration(IMAGE, &answers("org.mozilla.firefox")).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(
            config.packages.flatpak,
            ["org.gnome.Calculator", "org.mozilla.firefox", "io.github.celluloid_player.Celluloid"]
        );
    }

    /// An image with no flatpak list gets one with the browser in it.
    #[test]
    fn an_image_without_flatpaks_gets_the_browser() {
        let out =
            first_declaration("schema_version = 1\n", &answers("org.chromium.Chromium")).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(config.packages.flatpak, ["org.chromium.Chromium"]);
        config.validate().unwrap();
    }

    /// An image built from somebody's own declaration carries their
    /// account: none of it may reach the person installing.
    #[test]
    fn the_images_own_account_is_replaced_whole() {
        let image = "schema_version = 1\n[user]\nname = \"owner\"\npassword_hash = \"$6$x\"\n\
                     autologin = true\nssh_keys = [\"ssh-ed25519 AAAA user@host\"]\n";
        let out = first_declaration(image, &answers("app.zen_browser.zen")).unwrap();
        assert!(!out.contains("owner") && !out.contains("$6$") && !out.contains("ssh-ed25519"));
        assert!(!out.contains("autologin"));
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(config.user.unwrap().name, "me");
    }

    #[test]
    fn a_browser_is_chosen_by_number_name_or_id() {
        assert_eq!(chosen_browser("2"), Some("org.mozilla.firefox"));
        assert_eq!(chosen_browser("chromium"), Some("org.chromium.Chromium"));
        assert_eq!(chosen_browser("app.zen_browser.zen"), Some("app.zen_browser.zen"));
        assert_eq!(chosen_browser("4"), None);
        assert!(check_browser("brave").is_err());
        // The default is the browser the published image ships.
        let example = include_str!("../examples/niri.toml");
        assert!(example.contains(&format!("\"{}\"", BROWSERS[0].0)));
    }

    /// The layer runs the installer's own kuma on the image's declaration,
    /// and the verb it names exists.
    #[test]
    fn the_first_declaration_layer_writes_where_first_boot_reads() {
        assert!(FIRST_DECLARATION_LAYER.contains("first-declaration"));
        assert!(FIRST_DECLARATION_LAYER.contains("> /var/lib/kuma/kuma.toml"));
        assert!(FIRST_DECLARATION_LAYER.contains("COPY kuma-account /var/lib/kuma/account"));
        let sync = crate::containerfile::USER_SYNC_SCRIPT;
        assert!(sync.contains("first=/var/lib/kuma/kuma.toml"));
        assert!(crate::state::INSTALLED_ACCOUNT == "/var/lib/kuma/account");
    }

    /// An image older than the installer can't take its answers, so the
    /// install stops when there are any, and goes ahead when there are
    /// none, since that machine would follow its image anyway.
    #[test]
    fn an_older_image_takes_no_answers() {
        assert!(version_before_answers("45.15.0"));
        assert!(version_before_answers("44.10.2"));
        assert!(!version_before_answers("45.16.0"));
        assert!(!version_before_answers("45.16.0-rc.1"));
        assert!(!version_before_answers("46.0.0"));
        assert!(!version_before_answers("latest"));
        assert!(takes_first_declaration(crate::containerfile::USER_SYNC_SCRIPT));
        assert!(!takes_first_declaration("#!/usr/bin/bash\n"));
        let mut defaults = answers(BROWSERS[0].0);
        assert!(!answers_ask(Some(IMAGE), &defaults));
        // Without the image's declaration, the published image's stands in.
        assert!(!answers_ask(None, &defaults));
        defaults.browser = Some("org.mozilla.firefox".into());
        assert!(answers_ask(Some(IMAGE), &defaults));
        assert!(!answers_ask(Some(OWN_IMAGE), &defaults));
        let mut german = answers(BROWSERS[0].0);
        german.locale = Some("de_DE.UTF-8".into());
        assert!(answers_ask(Some(IMAGE), &german));
        // Pressing Enter at every question asks for nothing on any image.
        let mut kept = answers(BROWSERS[0].0);
        kept.browser = None;
        assert!(!answers_ask(Some(OWN_IMAGE), &kept));
        assert!(!answers_ask(None, &kept));
    }

    #[test]
    fn a_language_is_chosen_by_number_name_or_locale() {
        assert_eq!(chosen_language("3").as_deref(), Some("de_DE.UTF-8"));
        assert_eq!(chosen_language("german").as_deref(), Some("de_DE.UTF-8"));
        assert_eq!(chosen_language("de_AT").as_deref(), Some("de_AT.UTF-8"));
        assert_eq!(chosen_language("sr_RS@latin").as_deref(), Some("sr_RS.UTF-8@latin"));
        assert_eq!(chosen_language("fil_PH.UTF-8").as_deref(), Some("fil_PH.UTF-8"));
        assert_eq!(chosen_language("klingon"), None);
        assert_eq!(chosen_language("de_de"), None);
        // The right shape isn't enough: glibc has to have the locale.
        assert_eq!(chosen_language("xx_YY"), None);
        assert_eq!(chosen_language("de_JP"), None);
        assert_eq!(chosen_language("de_DE@latin"), None);
        // Every locale glibc has passes kuma.toml's check and has a
        // langpack name, and glibc's list has every listed language.
        for known in UTF8_LOCALES.lines() {
            let locale = chosen_language(known).unwrap_or_else(|| panic!("{known}"));
            let text = format!("schema_version = 1\n[system]\nlocale = \"{locale}\"\n");
            let config: crate::config::Config = toml::from_str(&text).unwrap();
            config.validate().unwrap_or_else(|e| panic!("{locale}: {e}"));
            assert!(crate::containerfile::langpack(&locale).is_some(), "{locale}");
        }
        for (locale, _) in LANGUAGES {
            assert_eq!(chosen_language(locale).as_deref(), Some(*locale));
        }
    }

    /// Enter keeps what the image has, and a different answer on an image
    /// with its own language or typing is written out, English and none
    /// included, since leaving them out would keep the image's.
    #[test]
    fn the_defaults_are_the_images_own() {
        let own = image_defaults(Some(OWN_IMAGE));
        assert_eq!(own.locale, "de_DE.UTF-8");
        assert_eq!(own.input_methods, ["japanese"]);
        assert_eq!(own.browser, "org.mozilla.firefox");
        let published = image_defaults(None);
        assert_eq!(published.locale, LANGUAGES[0].0);
        assert!(published.input_methods.is_empty());
        assert_eq!(published.browser, BROWSERS[0].0);
        // English (US) on the published image writes nothing.
        let mut english = answers(BROWSERS[0].0);
        english.locale = Some(LANGUAGES[0].0.into());
        english.input_methods = Some(Vec::new());
        let out = first_declaration(IMAGE, &english).unwrap();
        assert!(!out.contains("locale") && !out.contains("input_methods"), "{out}");
        // The same answers on the German image are changes.
        english.browser = None;
        let out = first_declaration(OWN_IMAGE, &english).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(config.system.locale.as_deref(), Some(LANGUAGES[0].0));
        assert!(config.system.input_methods.is_empty());
        assert_eq!(config.packages.flatpak, ["org.mozilla.firefox"]);
        // Answers kuma.toml wouldn't take stop here, not at first boot.
        let mut typing = answers(BROWSERS[0].0);
        typing.input_methods = Some(vec!["korean".into()]);
        assert!(first_declaration("schema_version = 1\n", &typing).is_err());
    }

    #[test]
    fn the_language_goes_in_system() {
        let mut with = answers("app.zen_browser.zen");
        with.locale = Some("pt_BR.UTF-8".into());
        let out = first_declaration(IMAGE, &with).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        assert_eq!(config.system.locale.as_deref(), Some("pt_BR.UTF-8"));
        assert_eq!(
            config.system.desktop,
            toml::from_str::<crate::config::Config>(IMAGE).unwrap().system.desktop
        );
    }

    #[test]
    fn input_methods_are_chosen_by_name() {
        assert!(chosen_input_methods("").unwrap().is_empty());
        assert!(chosen_input_methods("none").unwrap().is_empty());
        assert_eq!(
            chosen_input_methods("Korean, japanese korean").unwrap(),
            ["japanese", "korean"]
        );
        assert!(chosen_input_methods("klingon").is_err());
        assert_eq!(input_methods_name(&["japanese".into(), "korean".into()]), "Japanese, Korean");
        let mut with = answers("app.zen_browser.zen");
        with.input_methods = Some(vec!["chinese".into()]);
        let out = first_declaration(IMAGE, &with).unwrap();
        let config: crate::config::Config = toml::from_str(&out).unwrap();
        config.validate().unwrap();
        assert_eq!(config.system.input_methods, ["chinese"]);
    }
}
