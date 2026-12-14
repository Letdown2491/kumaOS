//! What kuma.toml asks for that the running system doesn't have yet.
//!
//! Flatpak and Homebrew apps follow the file without a build, but some
//! settings only take effect when the system is built from it. A machine
//! fresh from `kuma install` runs the published image, and the kuma.toml
//! the installer wrote may already ask for a language (#175) or an input
//! method (#156) that image doesn't have. Until an update builds them in,
//! `kuma doctor` and `kuma update --check` say so, instead of leaving
//! the person to wonder why the answer they gave did nothing.
//!
//! The running system's side is the declaration it was built from,
//! `/usr/lib/kuma/kuma.toml`: the same file `kuma init` copies.

use std::path::Path;

use crate::config::Config;

/// One setting kuma.toml asks for that the system doesn't have.
#[derive(Debug, PartialEq)]
pub struct Waiting {
    /// The key, as kuma.toml spells it.
    pub setting: &'static str,
    /// What the file asks for, as it's written there, or None when the
    /// file leaves out a setting the system has.
    pub wants: Option<String>,
    /// The same, for a person: "the language de_DE.UTF-8".
    pub words: String,
}

/// The settings `declared` asks for that `built` doesn't have.
pub fn waiting(declared: &Config, built: &Config) -> Vec<Waiting> {
    let mut out = Vec::new();
    if declared.system.locale != built.system.locale {
        let wants = declared.system.locale.clone();
        let words = match &wants {
            Some(locale) => format!("the language {locale}"),
            None => "the default language".to_string(),
        };
        out.push(Waiting { setting: "system.locale", wants, words });
    }
    let mut wanted = declared.system.input_methods.clone();
    let mut have = built.system.input_methods.clone();
    wanted.sort();
    have.sort();
    if wanted != have {
        let words = if wanted.is_empty() {
            "no input methods".to_string()
        } else {
            format!("typing {}", wanted.join(", "))
        };
        let wants = (!wanted.is_empty()).then(|| wanted.join(","));
        out.push(Waiting { setting: "system.input_methods", wants, words });
    }
    out
}

/// What this machine's kuma.toml at `config_path` is waiting for. Empty
/// when either side can't be read: this is a note about an update, and
/// a file that doesn't parse has its own, louder, errors elsewhere.
pub fn here(config_path: &Path) -> Vec<Waiting> {
    let read = |path: &Path| -> Option<Config> {
        let text = std::fs::read_to_string(path).ok()?;
        toml::from_str(&text).ok()
    };
    let baked = Path::new(crate::state::BAKED_CONFIG);
    if config_path == baked {
        return Vec::new();
    }
    match (read(config_path), read(baked)) {
        (Some(declared), Some(built)) => waiting(&declared, &built),
        _ => Vec::new(),
    }
}

/// The list as `update --check --json` carries it.
pub fn to_json(list: &[Waiting]) -> serde_json::Value {
    list.iter()
        .map(|w| serde_json::json!({ "setting": w.setting, "wants": w.wants }))
        .collect::<Vec<_>>()
        .into()
}

/// "the language de_DE.UTF-8 and ..." for a sentence.
pub fn words(list: &[Waiting]) -> String {
    let parts: Vec<&str> = list.iter().map(|w| w.words.as_str()).collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn a_language_the_system_lacks_is_waiting() {
        let declared = config("schema_version = 1\n[system]\nlocale = \"de_DE.UTF-8\"\n");
        let built = config("schema_version = 1\n");
        let list = waiting(&declared, &built);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].setting, "system.locale");
        assert_eq!(list[0].wants.as_deref(), Some("de_DE.UTF-8"));
        assert_eq!(words(&list), "the language de_DE.UTF-8");
        assert_eq!(to_json(&list)[0]["wants"], "de_DE.UTF-8");
    }

    #[test]
    fn the_same_settings_wait_for_nothing() {
        let text = "schema_version = 1\n[system]\nlocale = \"de_DE.UTF-8\"\n";
        assert!(waiting(&config(text), &config(text)).is_empty());
        // The account and the apps follow the file without a build.
        let declared = config(
            "schema_version = 1\n[user]\nname = \"me\"\n[packages]\nflatpak = [\"org.mozilla.firefox\"]\n",
        );
        assert!(waiting(&declared, &config("schema_version = 1\n")).is_empty());
    }

    #[test]
    fn input_methods_wait_until_built_in_any_order() {
        let declared =
            config("schema_version = 1\n[system]\ninput_methods = [\"korean\", \"japanese\"]\n");
        let list = waiting(&declared, &config("schema_version = 1\n"));
        assert_eq!(words(&list), "typing japanese, korean");
        assert_eq!(list[0].wants.as_deref(), Some("japanese,korean"));
        let built =
            config("schema_version = 1\n[system]\ninput_methods = [\"japanese\", \"korean\"]\n");
        assert!(waiting(&declared, &built).is_empty());
    }

    #[test]
    fn the_words_join_like_a_sentence() {
        let w = |words: &str| Waiting { setting: "x", wants: None, words: words.into() };
        assert_eq!(words(&[w("a"), w("b")]), "a and b");
        assert_eq!(words(&[w("a"), w("b"), w("c")]), "a, b and c");
    }
}
