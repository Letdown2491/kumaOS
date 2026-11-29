//! Finding a time zone from what a person would type.
//!
//! `America/New_York` is not how anybody says where they live, so this
//! looks in the country names and notes tzdata ships as well. Nothing is
//! looked up online: that would tell a stranger where the machine is.

use anyhow::{bail, Result};

const ZONEINFO: &str = "/usr/share/zoneinfo";

pub struct Zone {
    pub name: String,
    country: String,
    /// tzdata's note on which part of a country this is. Often empty.
    note: String,
}

impl Zone {
    /// One line of the list a person chooses from.
    pub fn label(&self) -> String {
        match (self.country.as_str(), self.note.as_str()) {
            ("", _) => self.name.clone(),
            (country, "") => format!("{}  ({country})", self.name),
            (country, note) => format!("{}  ({country}: {note})", self.name),
        }
    }
}

/// Every zone this machine's tzdata lists. Empty when it has no list.
pub fn zones() -> Vec<Zone> {
    let read = |name| std::fs::read_to_string(format!("{ZONEINFO}/{name}")).unwrap_or_default();
    parse(&read("zone.tab"), &read("iso3166.tab"))
}

fn parse(zone_tab: &str, iso3166: &str) -> Vec<Zone> {
    fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
        text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect())
    }
    let countries: std::collections::BTreeMap<&str, &str> =
        rows(iso3166).filter(|r| r.len() >= 2).map(|r| (r[0], r[1])).collect();
    rows(zone_tab)
        .filter(|r| r.len() >= 3)
        .map(|r| Zone {
            name: r[2].to_string(),
            country: countries.get(r[0]).copied().unwrap_or_default().to_string(),
            note: r.get(3).copied().unwrap_or_default().to_string(),
        })
        .collect()
}

/// The zones matching what was typed. A whole name, city or country
/// beats part of one, so "Niger" does not also offer Nigeria.
pub fn search<'a>(zones: &'a [Zone], typed: &str) -> Vec<&'a Zone> {
    let plain = |text: &str| text.replace('_', " ").to_lowercase();
    let wanted = plain(typed.trim());
    if wanted.is_empty() {
        return Vec::new();
    }
    let exact: Vec<&Zone> = zones
        .iter()
        .filter(|zone| {
            let name = plain(&zone.name);
            name == wanted
                || name.rsplit('/').next() == Some(wanted.as_str())
                || plain(&zone.country) == wanted
        })
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    zones
        .iter()
        .filter(|zone| {
            [&zone.name, &zone.country, &zone.note].iter().any(|text| plain(text).contains(&wanted))
        })
        .collect()
}

/// Refuse a zone the installed machine could not use. It becomes a path
/// and a word in a script root runs, so its spelling is checked even
/// where there is no tzdata to look it up in.
pub fn check(name: &str) -> Result<()> {
    crate::config::validate_name(name, "time zone", &['/', '_', '-', '+'])?;
    let known = std::path::Path::new(ZONEINFO);
    if name.starts_with('/') || (known.is_dir() && !known.join(name).is_file()) {
        bail!("there is no time zone called {name:?}; they look like Europe/Berlin");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Zone> {
        parse(
            "# comment\nUS\t+4042-07400\tAmerica/New_York\tEastern (most areas)\n\
             US\t+4151-08739\tAmerica/Chicago\tCentral (most areas)\n\
             DE\t+5230+01322\tEurope/Berlin\tmost of Germany\n\
             NE\t+1331+00207\tAfrica/Niamey\nNG\t+0627+00324\tAfrica/Lagos\n",
            "# comment\nUS\tUnited States\nDE\tGermany\nNE\tNiger\nNG\tNigeria\n",
        )
    }

    #[test]
    fn a_city_a_country_or_a_zone_all_find_it() {
        let zones = some();
        let found =
            |typed| search(&zones, typed).iter().map(|z| z.name.clone()).collect::<Vec<_>>();
        for typed in ["Berlin", "germany", "Europe/Berlin", " berlin ", "europe"] {
            assert_eq!(found(typed), ["Europe/Berlin"], "{typed}");
        }
        assert_eq!(found("new york"), ["America/New_York"]);
        assert_eq!(found("United States").len(), 2);
        assert_eq!(found("central"), ["America/Chicago"]);
        assert_eq!(found("niger"), ["Africa/Niamey"], "not Nigeria as well");
        assert!(found("atlantis").is_empty() && found("  ").is_empty());
        assert_eq!(
            search(&zones, "chicago")[0].label(),
            "America/Chicago  (United States: Central (most areas))"
        );
    }

    #[test]
    fn a_zone_that_could_leave_its_directory_or_its_quotes_is_refused() {
        for bad in ["", "../../etc/passwd", "/etc/passwd", "Europe/Ber'lin", "a b", "$(id)", "-x"] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }
}
