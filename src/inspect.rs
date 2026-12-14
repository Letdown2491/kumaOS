//! Day-2 visibility: `kuma diff` shows drift between the declaration and
//! this machine, `kuma doctor` checks the machine itself. Both are
//! read-only about the machine — convergence stays with the boot services
//! and timers, so a diff is safe to run out of curiosity. The one thing
//! doctor writes is kuma's own deployed-image stamp, which it refreshes
//! from the truth it alone (having root) can see.
//!
//! Check conventions. Every check below is one of two species, and its
//! own doc comment says which by naming what produces the drift it
//! grades:
//!
//! - **Floor checks** grade the image's baked posture — greenboot's
//!   machinery, the signature policy, the encryption choice, the
//!   hibernate geometry — the values an image either carried or did not.
//!   Permanent by design: the boot smoke's hardening lap pins the same
//!   floor (a floor change is a two-file change, blocks.rs AND the lap),
//!   and a posture either baked or not has no retirement to state.
//! - **Drift reconcilers** grade stateful drift a running machine
//!   accumulates: timers that stopped, links a disable left dangling, a
//!   person's /etc edits, a shadow config one copy away. Each exists
//!   because some machine, once, drifted.
//!
//! The retirement rule, so doctor only grows while the growth is real:
//! a drift reconciler retires once every supported install path has run
//! it — new installs never had the drift, and upgraded installs have had
//! at least one doctor run that converged. The audit question beneath
//! the rule is *what produces this drift today*, and there are exactly
//! three honest answers, two of which never die: an image outside every
//! supported upgrade chain (the only answer that retires — the check
//! goes, its tests with it, and the boot smoke's doctor lap reads the
//! graded document by check name and asserts no count, so the retirement
//! is a silent no-op there), the machine's own converger misbehaving
//! (perpetual — a check on the converger, not on a migration), and the
//! person at the keyboard (perpetual). When a check is added whose only
//! producer is a one-time transition, its retirement condition goes in
//! its own doc comment in the same commit.
//!
//! Audit ledger. 44.15.0 (#56): none retire. Every reconciler's drift is
//! still produced by a supported path — upgrades from pre-feature images
//! (greenboot's boot counter, the signature policy, the kuma-shell unit,
//! the accounts bridge), whose machines are exactly who the checks exist
//! for — or by ordinary use, which never stops producing drift to grade.
//! The names the smoke pins today (signatures, hibernate, lid,
//! snapshots) are all posture or converger grades; the next audit asks
//! the same question of whatever is new.

use crate::config::Config;
use crate::containerfile::{HTREE_PIN_VERSION, NGIT_PIN_VERSION};
use crate::hibernate;
use crate::host::{host_output, host_output_any, host_output_code};
use crate::inventory::{observe, to_set, List, Machine};
use crate::response;
use crate::say::{and_list, counted, human_age, human_size, sentence, upper_first, Style};
use crate::snapshot;
use crate::state::{action_json, Action, BAKED_BREWS, BAKED_CONFIG, BAKED_FLATPAKS};
use anyhow::{bail, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The declaration this image was built from, baked in at build time.
/// Doctor reads it to learn what the machine was meant to do, which is a
/// better question than what its unit files happen to say.
/// The account a declaration asked for, baked in at build time.
const BAKED_USER: &str = "/usr/lib/kuma/user";
/// The additional declared accounts, one file each. Image content like
/// the primary's file, so its presence means the sync unit has work.
const BAKED_USERS_D: &str = "/usr/lib/kuma/users.d";
/// The account an installer asked for, written onto the target. A
/// published image declares none, so on an installed machine this is the
/// only one of the two that exists.
const INSTALLED_USER: &str = "/var/lib/kuma/user";

/// One drift observation: what would change ("add"/"remove"/"mismatch"),
/// which item, and the note that carries its consequence or cure.
struct DiffEntry {
    change: &'static str,
    item: String,
    note: String,
}

/// A [packages]/[services] section of the diff. `skipped` is a section-
/// level caveat ("flatpak unavailable") — while one is present, "no
/// drift" would be a claim the observation can't back.
struct DiffSection {
    name: &'static str,
    entries: Vec<DiffEntry>,
    skipped: Option<String>,
}

/// What this machine actually has, gathered in one pass. `diff` renders
/// it as drift and `capture` filters it into declaration edits, and both
/// read this same observation on purpose: a diff that threatens to remove
/// something capture won't offer to keep is the worst bug this pair could
/// have, and sharing the source makes it unrepresentable rather than
/// merely unlikely.
///
/// `None` means "couldn't look" (tool absent, brew not bootstrapped),
/// which is not the same as "nothing there" and never reads as drift.
/// Something this machine has that the declaration does not name.
pub(crate) struct Candidate {
    /// The [packages] list it would join. Only ever "flatpak" or "brew";
    /// capture.rs carries the reasoning for what can never be here.
    pub list: &'static str,
    pub item: String,
    /// Convergence removes this on its next run, so declaring it is the
    /// only way to keep it. The rest are merely unreproducible.
    pub doomed: bool,
    /// Declaring it changes what it *is* rather than just writing it
    /// down: a --user flatpak becomes a system one, installed for every
    /// account and owned by convergence from then on. Never in the
    /// default set.
    pub promotes: bool,
}

/// The undeclared half of the comparison, which `diff` reports and
/// `capture` offers to keep. Pure over the observation, so the rules for
/// what counts as a choice are testable without a machine to run on.
///
/// rpm is deliberately absent, and not because it is hard: on a bootc
/// machine you *cannot* imperatively install one, so [packages].rpm is
/// already declarative by construction and there is nothing to capture.
/// The mutable edge is exactly flatpak and brew, which is exactly this.
pub(crate) fn candidates(config: &Config, machine: &Machine) -> Vec<Candidate> {
    let flatpak: BTreeSet<&str> = config.packages.flatpak_ids().into_iter().collect();
    let brew: BTreeSet<&str> = config.packages.brew.iter().map(String::as_str).collect();
    let mut out: Vec<Candidate> = Vec::new();

    if let Some(installed) = &machine.flatpak_system {
        for app in installed.iter().filter(|a| !flatpak.contains(a.as_str())) {
            let doomed = machine.convergence_removes(List::Flatpak, app, &flatpak);
            // An app from another store is written with its store, so
            // keeping it asks for the store rather than trying Flathub.
            let item = match machine.flatpak_origins.get(app) {
                Some(origin) => format!("{origin}:{app}"),
                None => app.clone(),
            };
            out.push(Candidate { list: "flatpak", item, doomed, promotes: false });
        }
    }

    if let Some(installed) = &machine.brew_installed {
        for f in installed.iter().filter(|f| !brew.contains(f.as_str())) {
            // A dependency of a choice is neither the owner's nor a
            // choice, so it is never offered; convergence taking back
            // what it installed is the exception.
            let doomed = machine.convergence_removes(List::Brew, f, &brew);
            if !doomed && !machine.brew_leaves.contains(f) {
                continue;
            }
            out.push(Candidate { list: "brew", item: f.clone(), doomed, promotes: false });
        }
    }

    for app in &machine.flatpak_user {
        if flatpak.contains(app.as_str())
            || machine.flatpak_system.as_ref().is_some_and(|s| s.contains(app))
        {
            continue;
        }
        out.push(Candidate { list: "flatpak", item: app.clone(), doomed: false, promotes: true });
    }

    // Urgent first (declare it or lose it), opt-in last, alphabetical
    // inside each band so two runs read the same.
    out.sort_by(|a, b| {
        (!a.doomed, a.promotes, a.list, &a.item).cmp(&(!b.doomed, b.promotes, b.list, &b.item))
    });
    out
}

/// Three-way, because that's how changes actually flow: kuma.toml is the
/// truth, the image carries a baked copy of the declaration, and the
/// machine converges to the IMAGE's copy — so config edits that were never
/// built show up here as "image declaration behind kuma.toml", not as
/// drift the next convergence run would fix.
pub fn diff(config: &Config, config_path: &Path, json: bool) -> Result<()> {
    let machine = observe(config);
    let found = candidates(config, &machine);
    let mut sections: Vec<DiffSection> = Vec::new();
    let mut stale_image = false;

    // rpm lives in the image itself; missing means the declaration was
    // never built (or the build was never switched to).
    let mut entries = Vec::new();
    if let Some(installed) = &machine.rpm {
        entries = config
            .packages
            .rpm
            .iter()
            .filter(|pkg| !installed.contains(pkg.as_str()))
            .map(|pkg| DiffEntry {
                change: "add",
                item: pkg.to_string(),
                note: "in kuma.toml, but not in the running system".into(),
            })
            .collect();
    }
    sections.push(DiffSection { name: "packages.rpm", entries, skipped: None });

    let declared: BTreeSet<&str> = config.packages.flatpak_ids().into_iter().collect();
    let mut entries = Vec::new();
    let mut skipped = None;
    match &machine.flatpak_system {
        Some(installed) => {
            for app in declared.iter().filter(|a| !installed.contains(**a)) {
                entries.push(DiffEntry {
                    change: "add",
                    item: app.to_string(),
                    note: "in kuma.toml, not installed yet; syncing installs it".into(),
                });
            }
            for c in found.iter().filter(|c| c.list == "flatpak" && c.doomed) {
                entries.push(DiffEntry {
                    change: "remove",
                    item: c.item.clone(),
                    note: "installed by kuma, no longer in kuma.toml; syncing removes it".into(),
                });
            }
        }
        None => skipped = Some("Flatpak isn't available, so this wasn't checked".to_string()),
    }
    // The baked list keeps each app's store, so it's compared with the
    // entries as written, not the bare ids the machine is checked with.
    let entries_written: BTreeSet<&str> =
        config.packages.flatpak.iter().map(String::as_str).collect();
    stale_image |= image_list_stale(BAKED_FLATPAKS, &entries_written);
    sections.push(DiffSection { name: "packages.flatpak", entries, skipped });

    let declared: BTreeSet<&str> = config.packages.brew.iter().map(String::as_str).collect();
    let mut entries = Vec::new();
    let mut skipped = None;
    if !declared.is_empty() || Path::new(crate::inventory::BREW).exists() {
        match &machine.brew_installed {
            Some(installed) => {
                for f in declared.iter().filter(|f| !installed.contains(**f)) {
                    entries.push(DiffEntry {
                        change: "add",
                        item: f.to_string(),
                        note: "in kuma.toml, not installed yet; syncing installs it".into(),
                    });
                }
                for c in found.iter().filter(|c| c.list == "brew" && c.doomed) {
                    entries.push(DiffEntry {
                        change: "remove",
                        item: c.item.clone(),
                        note: "installed by kuma, no longer in kuma.toml; syncing removes it"
                            .into(),
                    });
                }
            }
            None => {
                skipped =
                    Some("Homebrew isn't set up yet; the first startup installs it".to_string())
            }
        }
    }
    stale_image |= image_list_stale(BAKED_BREWS, &declared);
    sections.push(DiffSection { name: "packages.brew", entries, skipped });

    // Ad-hoc installs are the non-doomed half of the same set:
    // convergence leaves them alone, so the only thing undeclared costs
    // them is that a rebuild elsewhere wouldn't reproduce them. Per-user
    // flatpaks are excluded because declaring one would change what it
    // is, and diff has never reported them as anything to reconcile.
    let adhoc_brews: Vec<String> =
        found.iter().filter(|c| c.list == "brew" && !c.doomed).map(|c| c.item.clone()).collect();
    let adhoc_flatpaks: Vec<String> = found
        .iter()
        .filter(|c| c.list == "flatpak" && !c.doomed && !c.promotes)
        .map(|c| c.item.clone())
        .collect();

    // Service state is machine state (an /etc overlay change survives image
    // updates), so the cure is systemctl, not a rebuild — name it when it
    // plainly applies.
    let mut entries = Vec::new();
    // One call for every unit this declaration mentions, in both
    // directions, rather than one spawn per line of [services].
    let mentioned: Vec<&str> =
        config.services.enable.iter().chain(&config.services.disable).map(String::as_str).collect();
    let states = unit_states(&mentioned);
    let state_of = |unit: &str| states.get(unit).cloned().unwrap_or_else(|| "not found".into());
    for svc in &config.services.enable {
        let state = state_of(svc);
        if state != "enabled" && state != "alias" {
            let cure = if state == "disabled" {
                format!("; `sudo systemctl enable {svc}` turns it on")
            } else {
                String::new()
            };
            entries.push(DiffEntry {
                change: "mismatch",
                item: svc.clone(),
                note: format!("kuma.toml turns it on, but it's {state}{cure}"),
            });
        }
    }
    for svc in &config.services.disable {
        if state_of(svc) == "enabled" {
            entries.push(DiffEntry {
                change: "mismatch",
                item: svc.clone(),
                note: format!(
                    "kuma.toml turns it off, but it's on; `sudo systemctl disable {svc}` turns it off"
                ),
            });
        }
    }
    sections.push(DiffSection { name: "services", entries, skipped: None });

    // Permissions are machine state the same way services are, and the
    // store is shared with whoever else edits it, so a difference here
    // is as likely to be a Flatseal toggle worth keeping as it is a
    // drift worth erasing. Which is the point of reporting it at all.
    let home = std::env::var("HOME").unwrap_or_default();
    let entries = crate::overrides::drift(&config.overrides, Path::new("/"), Path::new(&home))
        .iter()
        .map(|d| DiffEntry {
            change: d.change,
            item: d.item(),
            note: match d.change {
                "add" => "in kuma.toml, not applied yet; syncing applies it".into(),
                _ => "set by kuma, no longer in kuma.toml; syncing removes it".into(),
            },
        })
        .collect();
    sections.push(DiffSection { name: "overrides", entries, skipped: None });
    stale_image |= crate::overrides::image_stale(&config.overrides, Path::new("/"));

    let drift = sections.iter().any(|s| !s.entries.is_empty());
    let converge_hint = sections
        .iter()
        .any(|s| s.name != "packages.rpm" && s.name != "services" && !s.entries.is_empty());
    // Drift is a fork, not an error: everything undeclared can be kept by
    // writing it down as easily as it can be erased by converging. When
    // convergence is about to destroy something, the keeping edge goes
    // first, because that is the one with a deadline.
    let mut capture = (!found.iter().all(|c| c.promotes))
        .then(|| Action::new("capture", "kuma capture", "adds them to kuma.toml, so they're kept"));
    let mut actions: Vec<Action> = Vec::new();
    if found.iter().any(|c| c.doomed) {
        actions.extend(capture.take());
    }
    if stale_image {
        actions.push(Action::new(
            "build",
            "kuma build",
            "builds a new system with your changes; then kuma switch and a restart bring it to this computer",
        ));
    } else if converge_hint {
        actions.push(Action::new(
            "sync",
            "kuma sync",
            "applies the changes now; otherwise the next startup or daily sync does",
        ));
    }
    actions.extend(capture);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&diff_json(
                config_path,
                &sections,
                &adhoc_brews,
                &adhoc_flatpaks,
                stale_image,
                drift,
                &actions
            ))?
        );
        return Ok(());
    }

    let observed_all = sections.iter().all(|s| s.skipped.is_none());
    let style = Style::for_stdout();
    let mut out = String::new();
    for section in &sections {
        if section.entries.is_empty() && section.skipped.is_none() {
            continue;
        }
        out.push_str(&format!("{}\n", style.paint("1", diff_title(section.name))));
        let width = section.entries.iter().map(|e| e.item.chars().count()).max().unwrap_or(0);
        for e in &section.entries {
            let mark = match e.change {
                "add" => '+',
                "remove" => '-',
                _ => '!',
            };
            let pad = " ".repeat(width - e.item.chars().count());
            out.push_str(&format!("  {mark} {}{pad}   {}\n", e.item, e.note));
        }
        if let Some(reason) = &section.skipped {
            out.push_str(&format!("  {}\n", sentence(reason)));
        }
        out.push('\n');
    }
    if !adhoc_flatpaks.is_empty() || !adhoc_brews.is_empty() {
        out.push_str(&format!(
            "{}\n",
            style.paint("1", "Installed outside kuma.toml, and left alone")
        ));
        if !adhoc_flatpaks.is_empty() {
            out.push_str(&format!("  Flatpak apps     {}\n", adhoc_flatpaks.join(", ")));
        }
        if !adhoc_brews.is_empty() {
            out.push_str(&format!("  Homebrew tools   {}\n", adhoc_brews.join(", ")));
        }
        out.push('\n');
    }
    if stale_image {
        out.push_str(&format!(
            "Your system was built from an older version of {}.\n",
            crate::say::tilde(config_path)
        ));
    } else if !drift && observed_all {
        out.push_str(&format!(
            "{}\n",
            diff_summary(config_path, adhoc_flatpaks.len() + adhoc_brews.len())
        ));
    }
    if !actions.is_empty() {
        out.push('\n');
        out.push_str(&crate::say::next("Next", &actions, style));
    }
    print!("{out}");
    Ok(())
}

/// A diff section's name, which --json carries, as a title for people.
fn diff_title(name: &str) -> &str {
    match name {
        "packages.rpm" => "System packages",
        "packages.flatpak" => "Flatpak apps",
        "packages.brew" => "Homebrew tools",
        "services" => "Services",
        "overrides" => "Flatpak permissions",
        other => other,
    }
}

/// The last word when kuma has nothing to change. Apps installed outside
/// kuma.toml are left alone, so they are not drift, but "this machine
/// matches" printed under a list of them read as a contradiction.
fn diff_summary(config_path: &Path, kept: usize) -> String {
    let path = crate::say::tilde(config_path);
    if kept == 0 {
        format!("This computer matches {path}. kuma has nothing to change.")
    } else {
        format!(
            "Everything in {path} is in place, and kuma won't change anything. {} in it, \
             so another computer built from it won't have {}.",
            if kept == 1 {
                "The one above isn't".to_string()
            } else {
                format!("The {kept} above aren't")
            },
            if kept == 1 { "it" } else { "them" },
        )
    }
}

fn diff_json(
    config_path: &Path,
    sections: &[DiffSection],
    adhoc_brews: &[String],
    adhoc_flatpaks: &[String],
    stale_image: bool,
    drift: bool,
    actions: &[Action],
) -> serde_json::Value {
    serde_json::json!({
        "config": config_path.display().to_string(),
        "drift": drift,
        "image_declaration_stale": stale_image,
        "sections": sections.iter()
            .filter(|s| !s.entries.is_empty() || s.skipped.is_some())
            .map(|s| serde_json::json!({
                "name": s.name,
                "skipped": s.skipped,
                "entries": s.entries.iter().map(|e| serde_json::json!({
                    "change": e.change, "item": e.item, "note": e.note,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        "adhoc_brews": adhoc_brews,
        "adhoc_flatpaks": adhoc_flatpaks,
        "actions": actions.iter().map(action_json).collect::<Vec<_>>(),
    })
}

/// The baked copy at /usr/lib/kuma/<list> is what convergence follows;
/// absent (not a kuma image, list never declared) means nothing to lag.
pub(crate) fn image_list_stale(path: &str, declared: &BTreeSet<&str>) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => to_set(&text) != *declared,
        Err(_) => false,
    }
}

/// Whether what this image baked is behind the declaration in hand.
///
/// The override stores, yes, always: their converger still reads the
/// image's baked stores, so an edit that has not been built cannot
/// reach them however many times you run sync. The flatpak and brew
/// lists, only where the baked list still governs — an axis the
/// machine's own declaration names reaches the converger through the
/// CLI road with no build, and an axis this declaration leaves silent
/// is no opinion for the baked list to be behind. rpm is out of scope
/// here for the usual reason: it never converges at all, so a stale
/// rpm list is a rebuild you have not done rather than a sync that
/// lied.
pub(crate) fn baked_is_behind(config: &Config, root: &Path) -> bool {
    let axis_stale = |axis: crate::state::Axis, declared: &[String]| -> bool {
        if !crate::state::locally_governed(axis) {
            let set: BTreeSet<&str> = declared.iter().map(String::as_str).collect();
            let list = root.join("usr/lib/kuma").join(match axis {
                crate::state::Axis::Flatpak => "flatpaks",
                crate::state::Axis::Brew => "brews",
            });
            image_list_stale(&list.to_string_lossy(), &set)
        } else {
            false
        }
    };
    axis_stale(crate::state::Axis::Flatpak, &config.packages.flatpak)
        || axis_stale(crate::state::Axis::Brew, &config.packages.brew)
        || crate::overrides::image_stale(&config.overrides, root)
}

/// Everything doctor asks about a unit, for every unit, in one systemctl
/// call. There were one or two spawns per unit, and batching them was
/// right for the reason below rather than for the number this comment
/// used to give: it claimed 140ms a spawn, and a later measurement on
/// this machine put it at 15-20ms for a five-unit, five-property query.
/// The saving is real and small; the reason to do it is that one call
/// cannot disagree with itself about which unit answered.
///
/// Keyed by the unit rather than positional: `--value` is terser but
/// separates its answers with blank lines, so lining them up with the
/// units asked for means relying on a shape systemd never promised, and
/// getting it wrong pairs one unit's verdict with another's name. Asking
/// for Id as well makes every answer say who it belongs to, which makes
/// that mistake unrepresentable rather than merely unlikely.
#[derive(Default)]
struct UnitFacts {
    active: String,
    result: String,
    /// The last run's invocation, which is how its own output is found
    /// again after it has exited.
    invocation: String,
    /// When the last run ended, as a unix epoch. Absent for a unit that
    /// has never run.
    last_exit: Option<i64>,
}

fn unit_facts(units: &[&str]) -> BTreeMap<String, UnitFacts> {
    if units.is_empty() {
        return BTreeMap::new();
    }
    let mut args = vec![
        "systemctl",
        "show",
        // Timestamps default to a locale-shaped string; this one is
        // arithmetic, so ask for the epoch rather than parse prose.
        "--timestamp=unix",
        "-p",
        "Id",
        "-p",
        "ActiveState",
        "-p",
        "Result",
        "-p",
        "InvocationID",
        "-p",
        "ExecMainExitTimestamp",
    ];
    args.extend(units);
    parse_unit_facts(&host_output_any(&args).unwrap_or_default())
}

/// Split from the call so the property that matters is testable: every
/// field lands on the unit whose `Id=` preceded it. `systemctl show`
/// emits one flat stream for many units, so a key attributed to the
/// wrong Id would misreport one unit's health as another's.
fn parse_unit_facts(text: &str) -> BTreeMap<String, UnitFacts> {
    let mut facts: BTreeMap<String, UnitFacts> = BTreeMap::new();
    let mut current = String::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "Id" => current = value.to_string(),
            "ActiveState" => facts.entry(current.clone()).or_default().active = value.to_string(),
            "Result" => facts.entry(current.clone()).or_default().result = value.to_string(),
            "InvocationID" => {
                facts.entry(current.clone()).or_default().invocation = value.to_string()
            }
            // `@1787093909` with --timestamp=unix, and empty for a unit
            // that has never run.
            "ExecMainExitTimestamp" => {
                facts.entry(current.clone()).or_default().last_exit =
                    value.strip_prefix('@').and_then(|e| e.parse().ok())
            }
            _ => {}
        }
    }
    facts
}

/// How much of a failing unit's own words a health report will carry.
/// Long enough for the sentence that names the cause, short enough that
/// a report stays a column and not a transcript. Set by the line this
/// was built for: at 100 the flatpak failure could show which app broke
/// or why, but not both.
const REASON_MAX: usize = 120;

/// One line, bounded, no control characters: a journal line is arbitrary
/// text from whatever the unit ran, and this one gets printed inside a
/// health report.
///
/// What gets dropped is the middle, not the tail. Errors nest their
/// context front to back, so the first clause names the thing that
/// failed and the last one says why: flatpak's was "Failed to update
/// org.mozilla.firefox: While pulling … : Decompressed delta part
/// exceeds configured limit". Cutting the end kept the half a person
/// could already guess from the unit's name and threw away the half
/// they came for.
/// crypt(5) hashes, masked wherever a unit's own output is about to be
/// repeated back.
///
/// `doctor --report` exists to be pasted, which is why the declaration
/// it carries goes through `redact_declaration` first. A unit's journal
/// is a second way into that same report and this is its equivalent:
/// `kuma-user-sync` holds the declared hash in its environment and pipes
/// it to `chpasswd -e`, so the material is one `set -x` away from the
/// journal. Nothing echoes it today. That is a fact about the current
/// script rather than a property of the report, and the report is the
/// place this project already decided not to rely on luck.
///
/// Matches the shape rather than any particular hash, so it also covers
/// a hash the machine has and the declaration does not.
fn mask_hashes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        let (before, from_dollar) = rest.split_at(at);
        out.push_str(before);
        // `$id$` opens every crypt hash: $6$, $y$, $2b$, $argon2id$.
        let id: String =
            from_dollar[1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let opens = !id.is_empty() && from_dollar[1 + id.len()..].starts_with('$');
        if !opens {
            out.push('$');
            rest = &from_dollar[1..];
            continue;
        }
        out.push_str("<redacted>");
        // A hash runs to the next whitespace; everything after it on the
        // line is still the sentence somebody needs.
        let end = from_dollar.find(char::is_whitespace).unwrap_or(from_dollar.len());
        rest = &from_dollar[end..];
    }
    out.push_str(rest);
    out
}

/// Cut `text` to at most `max` bytes without splitting a character, which
/// `String::truncate` panics on.
fn truncate_to(text: &mut String, max: usize) {
    let end = (0..=max).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    text.truncate(end);
}

fn one_line_reason(line: &str) -> String {
    const JOIN: &str = " ... ";
    let line = mask_hashes(line);
    let clean: String = line.trim().chars().filter(|c| !c.is_control()).collect();
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= REASON_MAX {
        return clean;
    }
    let room = REASON_MAX - JOIN.chars().count();
    let head = room / 2;
    let tail = room - head;
    let front: String = chars[..head].iter().collect();
    let back: String = chars[chars.len() - tail..].iter().collect();
    // Land on word boundaries when one is within reach. A cut through
    // the middle of a word reads as corruption rather than as elision
    // ("While pullin ... ssed delta part"), and the few characters it
    // costs are characters nobody could read anyway. A boundary further
    // off than this is not worth the text it would eat, so the hard cut
    // stands: long paths and URLs have no spaces to find.
    const NUDGE: usize = 12;
    let front = match front.rfind(' ') {
        Some(cut) if front.len() - cut <= NUDGE => &front[..cut],
        _ => front.as_str(),
    };
    let back = match back.find(' ') {
        Some(cut) if cut <= NUDGE => &back[cut..],
        _ => back.as_str(),
    };
    format!("{}{JOIN}{}", front.trim_end(), back.trim_start())
}

/// The last thing a failed unit said, scoped to the invocation that
/// failed.
///
/// `Result=exit-code` is true and inert: it says a run failed and
/// withholds the only sentence a person can act on, which cost a
/// journalctl round trip every time. Scoping by invocation ID rather
/// than filtering the unit's journal by string is what keeps systemd's
/// own "Failed to start" lines out of it; those are about the unit, not
/// from it, and they say nothing the grade did not already say.
fn last_run_reason(invocation: &str) -> Option<String> {
    if invocation.is_empty() {
        return None;
    }
    let out = host_output_any(&[
        "journalctl",
        &format!("_SYSTEMD_INVOCATION_ID={invocation}"),
        "-o",
        "cat",
        "-n",
        "50",
        "--no-pager",
    ])
    .ok()?;
    let line = out.lines().rev().find(|l| !l.trim().is_empty())?;
    let reason = one_line_reason(line);
    if reason.is_empty() {
        None
    } else {
        Some(reason)
    }
}

/// Every unit's enablement in one call.
///
/// `systemctl is-enabled` takes many units and answers one line each, in
/// the order asked, so a declaration with a long `[services]` block cost
/// one spawn per entry for no reason. is-enabled exits non-zero when any
/// unit is disabled but still names every state on stdout, so the status
/// is ignored and the lines are read regardless.
///
/// A unit systemd does not know produces a line too, so pairing by
/// position holds; anything short of that is reported as not found
/// rather than silently shifting every later answer up by one.
fn unit_states(units: &[&str]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if units.is_empty() {
        return out;
    }
    let mut args = vec!["systemctl", "is-enabled"];
    args.extend_from_slice(units);
    let answered = host_output_any(&args).unwrap_or_default();
    let mut lines = answered.lines();
    for unit in units {
        let state = lines.next().unwrap_or("").trim();
        let state = if state.is_empty() { "not found" } else { state };
        out.insert((*unit).to_string(), state.to_string());
    }
    out
}

#[derive(Debug, PartialEq)]
pub(crate) enum Grade {
    Ok,
    Warn,
    Fail,
}

/// One doctor check's verdict, held rather than printed so the same run
/// can render as text or as JSON for agents.
struct Finding {
    grade: Grade,
    name: String,
    detail: String,
    fix: Option<Action>,
}

/// Machine health: the deployment, the convergence machinery, and the
/// hardware basics a desktop lives on.
///
/// Two claims this used to make are no longer true and are corrected
/// rather than deleted, because both were load-bearing when written.
/// "No config needed" stopped holding when snapshots, backup and the
/// /etc check began reading the baked declaration to know what the
/// machine promised. "Read-only" stopped holding when the deployment
/// check began healing the stamp bare `kuma` reads; that write is kuma's
/// own metadata rather than machine state, and it is argued at its own
/// site.
/// A finding that has a cure carries it as an action — a diagnosis
/// without its next command is a dead end.
/// Does this fstab still have an active `/` entry, the one kuma-fstab-sync
/// exists to comment out? The field test rather than a regex over the line:
/// "root" appears inside subvolume names and inside /var/roothome, and a
/// loose match there decides whether a real failure gets excused.
fn fstab_declares_root(text: &str) -> bool {
    text.lines().any(|line| {
        let mut fields = line.split_whitespace();
        match (fields.next(), fields.next()) {
            (Some(dev), Some(target)) => !dev.starts_with('#') && target == "/",
            _ => false,
        }
    })
}

/// User unit files and drop-ins whose ExecStart, ExecStartPre or
/// ExecStartPost names an absolute path that does not exist — the
/// 203/EXEC class (#125): dev leases and overrides that outlived their
/// binaries, invisible until the next boot restarts the unit into a
/// loop. Every `.service` and every drop-in conf under
/// `~/.config/systemd/user` is read; every exec line with a value is
/// judged, `None` when the directory cannot be read at all (a machine
/// that keeps no user units answers nothing rather than everything).
fn dead_execstart_overrides() -> Option<Vec<(String, String)>> {
    let home = std::env::var("HOME").ok()?;
    let user_dir = Path::new(&home).join(".config/systemd/user");
    let mut stale = Vec::new();
    // Two levels only: the units themselves and one drop-in directory
    // each — `*.service` beside `*.service.d/*.conf` — which is the
    // whole shape a user unit tree has.
    let judge = |path: &Path, stale: &mut Vec<(String, String)>| {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        for line in text.lines() {
            let trimmed = line.trim();
            let value = match (
                trimmed.strip_prefix("ExecStart="),
                trimmed.strip_prefix("ExecStartPre="),
                trimmed.strip_prefix("ExecStartPost="),
            ) {
                (Some(v), _, _) | (_, Some(v), _) | (_, _, Some(v)) if !v.trim().is_empty() => v,
                _ => continue,
            };
            // systemd's argv[0] prefixes: `-` ignores the failure, `+`,
            // `!` and `!!` are privilege/ambient modifiers. Strip them
            // and judge the path itself.
            let argv0 = match value.split_whitespace().next() {
                Some(a) => a.trim_start_matches(['-', '+', '!', ':']),
                None => continue,
            };
            let expanded = argv0.replace("%h", &home);
            if let Some(p) = expanded.strip_prefix('/') {
                if !Path::new("/").join(p).exists() {
                    stale.push((path.display().to_string(), expanded));
                }
            }
        }
    };
    let entries = match std::fs::read_dir(&user_dir) {
        Ok(entries) => entries,
        // No user units at all answers nothing rather than everything.
        Err(_) => return Some(Vec::new()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".service") {
            judge(&path, &mut stale);
        } else if name.ends_with(".service.d") {
            if let Ok(dropins) = std::fs::read_dir(&path) {
                for dropin in dropins.flatten() {
                    if dropin.file_name().to_string_lossy().ends_with(".conf") {
                        judge(&dropin.path(), &mut stale);
                    }
                }
            }
        }
    }
    stale.sort();
    stale.dedup();
    Some(stale)
}

/// Is this installer media rather than a machine?
///
/// A marker file, not an inference. The tempting test is "a kuma image
/// that is not ostree-booted", but that is also true of `podman run` on
/// the image and of an image being built, and a check that quietly
/// changes its mind about what it is looking at is worse than one that
/// asks. The live layer writes this; nothing else does.
fn live_media() -> bool {
    Path::new(crate::liveiso::LIVE_MARKER).exists()
}

/// What this media was built from, if it is media and it recorded one.
///
/// `None` on a machine, and on media built by a kuma that predates the
/// record, which is why every caller has to have an answer for "nothing
/// recorded" rather than treating it as an error.
pub fn live_source() -> Option<String> {
    std::fs::read_to_string(crate::liveiso::LIVE_SOURCE)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

/// A kuma machine that kuma actually converges: the image is kuma's AND
/// it was booted as a deployment. The second half is what separates a
/// running machine from live media or a container of the same image, and
/// it is the condition kuma's own boot units already use.
fn booted_kuma_machine() -> bool {
    Path::new("/usr/lib/kuma").is_dir() && Path::new("/run/ostree-booted").exists()
}

pub fn doctor(json: bool, as_report: bool, all: bool, config_path: &Path) -> Result<()> {
    // Started first and collected last. These two podman calls were
    // ~60% of a doctor run and nothing else here waits on them, so they
    // run alongside everything that follows instead of after it.
    //
    // Measured on 44.0.0, a kuma 44 machine, warm caches, sudo declined
    // so the root checks fail fast: `kuma doctor --json` answers in
    // ~6.6 s ± 0.6 (15 runs) while the bare `kuma --json` probe answers
    // in ~154 ms. kuma's own CPU is under 2 s of the 6.6 — the rest is
    // waiting on the tools each check spawns, which is also why the
    // release profile's LTO does not move this number. A faster doctor
    // is fewer or more parallel probes, not faster Rust.
    let leftovers = build_leftovers_probe();
    let mut findings: Vec<Finding> = Vec::new();
    let mut report = |grade: Grade, name: &str, detail: String, fix: Option<Action>| {
        findings.push(Finding { grade, name: name.to_string(), detail, fix });
    };

    let live = live_media();
    // Live media has no deployment by design, so asking about one can
    // only produce a warning about a fact rather than a problem.
    //
    // Fetched even on live media when a report was asked for: a report
    // from installer media is exactly the case where somebody needs to
    // see that there is no deployment, rather than see the question
    // skipped.
    let status = (!live || as_report).then(bootc_status).flatten();
    // Parsed once here for the alignment probe's lane decision; the
    // deployment check re-parses the same document because its
    // signature and tests speak in raw bootc JSON.
    let deps = status.as_ref().map(crate::deployment::Deployments::from_status_json);
    if !live {
        check_deployment(status.as_ref(), &mut report);
    }

    match host_output_any(&["systemctl", "--failed", "--plain", "--no-legend"]) {
        Ok(out) if out.is_empty() => {
            report(Grade::Ok, "units", "No system services have failed".into(), None)
        }
        Ok(out) => {
            let names: Vec<&str> =
                out.lines().filter_map(|l| l.split_whitespace().next()).collect();
            // Anaconda writes a `/` line into fstab that composefs can't
            // remount, so this one fails on every boot of an installed
            // system — real, but cosmetic; don't bury real failures in it.
            //
            // Narrowed to the cause rather than the unit name. kuma-fstab-sync
            // now comments that line out on first boot, so a machine can fail
            // this unit for the known reason (line still active, converger has
            // not run yet) or for an unknown one (line already gone, so
            // whatever broke is not this). Excusing the unit by name would
            // keep calling the second case benign forever, which is how a
            // workaround outlives its bug and starts hiding news.
            let root_line_active = std::fs::read_to_string("/etc/fstab")
                .map(|f| fstab_declares_root(&f))
                .unwrap_or(false);
            let (benign, real): (Vec<&str>, Vec<&str>) = names.iter().partition(|n| {
                **n == "systemd-remount-fs.service"
                    && Path::new("/run/ostree-booted").exists()
                    && root_line_active
            });
            if !real.is_empty() {
                let fix = Action::new(
                    "inspect",
                    format!("systemctl status {}", real[0]),
                    "shows why it failed",
                );
                let detail = format!(
                    "{}: {}",
                    counted(real.len(), "system service failed", "system services failed"),
                    real.join(", ")
                );
                report(Grade::Fail, "units", detail, Some(fix));
            }
            if !benign.is_empty() {
                report(
                    Grade::Warn,
                    "units",
                    "systemd-remount-fs failed, which is harmless: the installer left a line in /etc/fstab that can't apply to this system".into(),
                    Some(Action::new(
                        "reboot",
                        "sudo systemctl reboot".to_string(),
                        "kumaOS has already fixed the line, so this stops after a restart",
                    )),
                );
            }
        }
        Err(_) => {
            report(Grade::Warn, "units", "Couldn't ask systemd which services failed".into(), None)
        }
    }

    // The 203/EXEC class (#125): a user unit or drop-in whose ExecStart
    // names a binary under the home that is gone. Dev residue that
    // outlived its binaries — a lease's overrides, a receipt's unnamed
    // siblings — reads as nothing until the next boot restarts the unit
    // into a loop and the session arrives without its shell. Scanned
    // here so the verdict is a check's one command, not a journal
    // session; only absolute paths are judged, because anything else is
    // the daemon's PATH search and a guess.
    match dead_execstart_overrides() {
        None => {}
        Some(stale) if stale.is_empty() => report(
            Grade::Ok,
            "user units",
            "Your own services all start programs that exist".into(),
            None,
        ),
        Some(stale) => {
            let mut detail = format!(
                "Some of your own services start programs that no longer exist: {}",
                stale.iter().map(|(f, b)| format!("{f} → {b}")).collect::<Vec<_>>().join("; "),
            );
            truncate_to(&mut detail, 300);
            let (file, _) = &stale[0];
            let fix = Action::new(
                "inspect",
                format!("rm {} && systemctl --user daemon-reload", file),
                "deletes the first one, which fails each time it starts",
            );
            report(Grade::Warn, "user units", detail, Some(fix));
        }
    }

    // Three different places kuma can be asked how a machine is doing,
    // and only one of them has a machine.
    //
    // The checks below all grade a system kuma converges: timers that
    // should be running, a bootloader that should count boot attempts,
    // an /etc that should match the image. Live media runs none of that
    // on purpose and an unbooted image has not started yet, so reporting
    // those as failures states a deliberate design as a fault. That
    // matters most exactly where it looked worst: the first `kuma
    // doctor` a newcomer runs is the one inside the live session.
    if live {
        report(
            Grade::Ok,
            "live media",
            "Running from installer media, so nothing is synced and nothing is kept".into(),
            None,
        );
    } else if booted_kuma_machine() {
        check_convergence(&mut report);
        check_install_provenance(&mut report);
        check_overrides(&override_roots(), &mut report);
        check_enablements(Path::new(ETC_UNITS), &mut report);
        // The same shape one directory over: `systemctl --global enable`
        // writes here, so an image can leave a broken one behind exactly
        // like a system unit can. A person's own ~/.config/systemd/user is
        // deliberately not read; that is theirs.
        check_enablements(Path::new("/etc/systemd/user"), &mut report);
        // The baked declaration read once for the four checks that
        // grade from it — four `Config::load` calls of the same file
        // in one run was the doctor re-reading a three-KB TOML each
        // time it changed neighborhoods. check_snapshots is the one
        // that names an unreadable file; the rest stay silent on None
        // because it already said so.
        let baked = Config::load(Path::new(BAKED_CONFIG)).ok();
        // The alignment probe starts here, on the leftovers-probe
        // pattern: everything between this line and its join is local
        // work, and the read is one bounded registry round trip.
        let release_probe = deps
            .as_ref()
            .zip(baked.as_ref())
            .and_then(|(d, c)| release_probe(&d.booted, &c.system.desktop));
        check_snapshots(&mut report, baked.as_ref());
        check_shell(&mut report);
        check_niri_shadow(&mut report);
        check_backup(&mut report, baked.as_ref());
        check_nostr(&mut report, baked.as_ref());
        check_boot_health(&mut report);
        check_boot_titles(Path::new(crate::bootentries::ENTRIES), Path::new("/"), &mut report);
        check_encryption(&mut report);
        check_hibernate(&mut report);
        check_etc_drift(&mut report, baked.as_ref());
        check_faillock(Path::new("/usr"), Path::new("/"), &mut report);
        check_keymap(config_path, &mut report);
        check_waiting(config_path, &mut report);
        check_input_methods(&mut report);
        check_mime_defaults(&mut report);
        check_oo7_posture(&mut report);
        check_dev_install(&mut report);
        check_cargo_bin(&mut report);
        let release_answer = release_probe.map(|h| h.join().ok().flatten());
        let lock_release = crate::lock::for_config(config_path).and_then(|l| l.release);
        if let Some(d) = deps.as_ref() {
            check_release_alignment(&d.booted, release_answer, lock_release.as_ref(), &mut report);
        }
    } else if Path::new("/usr/lib/kuma").is_dir() {
        report(
            Grade::Warn,
            "kuma",
            "This is a kumaOS image, but it wasn't started as an installed system, so the system checks were skipped".into(),
            None,
        );
    } else {
        // The same machine state `kuma sync` and bare `kuma` both name an
        // edge for, and doctor's own rule eight lines above the checks
        // says a diagnosis without its next command is a dead end. This
        // is also the machine most people run doctor on first.
        report(
            Grade::Warn,
            "kuma",
            "This computer isn't running kumaOS, so the system checks were skipped".into(),
            Some(Action::new(
                "adopt",
                "kuma build",
                "builds a system from your kuma.toml; then `kuma switch` starts this computer on it",
            )),
        );
    }

    // Any kuma image, booted or on live media, because installer media is
    // where the published image is pulled and an unbooted one still holds
    // the policy that will govern it. Not on a host that merely builds
    // kuma: that machine will never `bootc upgrade` from kuma's registry,
    // so the answer there is true and beside the point, and doctor has
    // already said it is not running a kuma image.
    if Path::new("/usr/lib/kuma").is_dir() {
        check_signature_policy(&mut report);
    }
    check_gpu(&mut report);
    check_drive_health(&mut report);
    check_firmware(&mut report);
    check_build_leftovers(leftovers, &mut report);

    match host_output(&["df", "-h", "--output=pcent,avail", "/sysroot"])
        .or_else(|_| host_output(&["df", "-h", "--output=pcent,avail", "/"]))
    {
        Ok(out) => {
            let fields: Vec<&str> = out.lines().nth(1).unwrap_or("").split_whitespace().collect();
            let pcent: u32 =
                fields.first().and_then(|p| p.trim_end_matches('%').parse().ok()).unwrap_or(0);
            let free = fields.get(1).map(|f| human_size(f)).unwrap_or_else(|| "?".into());
            let detail = format!("{pcent}% used, {free} free");
            if pcent >= 90 {
                let fix = Action::new(
                    "clean",
                    "kuma clean",
                    "removes leftover build files, usually the quickest win",
                );
                report(Grade::Warn, "disk", detail, Some(fix));
            } else {
                report(Grade::Ok, "disk", detail, None);
            }
        }
        Err(_) => report(Grade::Warn, "disk", "Couldn't measure free space".into(), None),
    }

    let fails = findings.iter().filter(|f| matches!(f.grade, Grade::Fail)).count();
    let warns = findings.iter().filter(|f| matches!(f.grade, Grade::Warn)).count();
    if as_report {
        println!("{}", serde_json::to_string_pretty(&report_json(&findings, status.as_ref()))?);
        if fails > 0 {
            // The report is the machine-readable ending: the verdict
            // rides inside it as `ok` and `error`, and a second document
            // here would make stdout two documents back to back.
            return Err(
                response::Emitted(format!("{fails} check(s) failed, {warns} warning(s)")).into()
            );
        }
    } else if json {
        println!("{}", serde_json::to_string_pretty(&doctor_json(&findings))?);
        if fails > 0 {
            // Same ending rule as the report: the document carries the
            // verdict, and the marker below keeps main from appending a
            // second one.
            return Err(
                response::Emitted(format!("{fails} check(s) failed, {warns} warning(s)")).into()
            );
        }
    } else {
        print!("{}", render_doctor(&findings, all, Style::for_stdout()));
        // Non-zero exit on failed checks either way; in prose the
        // summary rides the error, because stdout here is for people.
        if fails > 0 {
            bail!("{}", counted(fails, "check failed", "checks failed"));
        }
    }
    Ok(())
}

/// What a stranger pastes when their machine did not come up.
///
/// `--json` answers "what does doctor think", which is enough for an
/// agent already standing on the machine. Somebody filing a bug is not
/// standing on it, and the three things always asked first — which kuma,
/// which image, what did you declare — are exactly the three `--json`
/// does not carry.
///
/// The declaration is the machine's own baked copy rather than whatever
/// kuma.toml happens to be in the reporter's working directory, because
/// the question is what built this machine.
fn report_json(findings: &[Finding], status: Option<&serde_json::Value>) -> serde_json::Value {
    let os = os_release_fields();
    let slots = status.map(crate::deployment::Deployments::from_status_json);
    // Built on top of the `--json` object rather than beside it, so
    // `checks` and `summary` sit at the top level in both and anything
    // that already reads `--json` reads a report unchanged.
    let mut out = doctor_json(findings);
    let extra = serde_json::json!({
        "kuma": {
            "version": crate::VERSION,
            // Which verb produced this, so a pasted report is not mistaken
            // for `--json` output with fields mysteriously added.
            "report": "doctor",
        },
        "machine": {
            "pretty_name": os.get("PRETTY_NAME"),
            "id": os.get("ID"),
            "version_id": os.get("VERSION_ID"),
            "version_codename": os.get("VERSION_CODENAME"),
            "booted_image": slots.as_ref().and_then(|d| d.booted.image.clone()),
            "booted_digest": slots.as_ref().and_then(|d| d.booted.digest.clone()),
            "staged": slots.as_ref().is_some_and(|d| d.staged.is_some()),
            "rollback": slots.as_ref().is_some_and(|d| d.rollback.is_some()),
            "live_media": live_media(),
            "booted_kuma_machine": booted_kuma_machine(),
        },
        "declaration": declaration_for_report(),
    });
    if let (Some(out), Some(extra)) = (out.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The baked declaration with `user.password_hash` removed.
///
/// Fails closed in both directions. A file that will not parse is
/// omitted entirely rather than pasted raw, because "cannot parse" is not
/// a reason to publish a hash; and the redaction is asserted afterwards,
/// so a future key that also holds a secret cannot slip out by being
/// added somewhere this function does not look.
fn declaration_for_report() -> serde_json::Value {
    let path = Path::new(BAKED_CONFIG);
    let Ok(text) = std::fs::read_to_string(path) else {
        return serde_json::json!({ "present": false });
    };
    match redact_declaration(&text) {
        Some(redacted) => serde_json::json!({
            "present": true,
            "path": BAKED_CONFIG,
            "toml": redacted,
        }),
        None => serde_json::json!({
            "present": true,
            "path": BAKED_CONFIG,
            "omitted": "kuma could not parse this declaration, and will not paste one it cannot redact",
        }),
    }
}

const REDACTED: &str = "<redacted by kuma doctor --report>";

/// Keys whose value is never safe to paste into a bug report.
///
/// `password_hash` is the only one the schema has today. The rest are
/// named ahead of themselves: a report is pasted by somebody who will not
/// read it first, so the list is the cheap half of the bargain and being
/// wrong about it is the expensive half. `nsec` stays on the list even
/// though the work that would have declared one was dropped, for the same
/// reason the others are on it: no declaration has to contain a key for
/// redacting it to be free.
const SECRET_KEYS: &[&str] = &["password_hash", "password", "nsec", "private_key", "secret"];

/// The redaction itself. `None` means "could not be made safe", which the
/// caller must treat as "do not include".
///
/// `toml_edit` rather than a line rewrite: the value can be single- or
/// double-quoted, literal or basic, and a regex over lines gets one of
/// those wrong eventually. Parsing cannot.
///
/// Two layers, and the second is what makes the first safe to be wrong.
/// The walk redacts every key in `SECRET_KEYS` wherever it sits, nested
/// tables included; the guard afterwards re-reads the *output* and omits
/// the declaration entirely if any of those keys survived unredacted. So
/// a secret in a shape the walk does not reach — an array of tables, say,
/// which this schema does not have and a later one might — costs a
/// missing field in a report rather than a published secret.
fn redact_declaration(text: &str) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    redact_table(doc.as_table_mut());
    redact_environments(doc.as_table_mut())?;
    let out = doc.to_string();

    // The belt to the parser's braces, and the reason the doc comment
    // above can promise anything at all. A key is matched exactly rather
    // than by prefix: `token_path` is not a secret and omitting a whole
    // declaration over it would be its own kind of wrong.
    let survived = out.lines().any(|line| {
        let Some((key, _)) = line.split_once('=') else { return false };
        // TOML spells bare keys bare, but quoted keys ride in both
        // quote flavors: 'password_hash' and "password_hash" are the
        // same key to the parser, and the redactor refuses neither.
        let key = key.trim().trim_matches(['"', '\'']);
        SECRET_KEYS.contains(&key) && !line.contains(REDACTED)
    });
    if survived {
        return None;
    }
    Some(out)
}

/// Replace every `SECRET_KEYS` value in this table and its children.
fn redact_table(table: &mut dyn toml_edit::TableLike) {
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_string()).collect();
    for key in keys {
        if SECRET_KEYS.contains(&key.as_str()) {
            table.insert(&key, toml_edit::value(REDACTED));
            continue;
        }
        if let Some(child) = table.get_mut(&key).and_then(|item| item.as_table_like_mut()) {
            redact_table(child);
        }
    }
}

/// Replace the value of every environment variable `[overrides]` sets.
/// Apps take tokens that way, and the variable's name does not say which
/// ones are secret. `None` if any of it is in a shape this cannot read.
fn redact_environments(declaration: &mut toml_edit::Table) -> Option<()> {
    let Some(overrides) = declaration.get_mut("overrides") else { return Some(()) };
    for (_, app) in overrides.as_table_like_mut()?.iter_mut() {
        let Some(environment) = app.as_table_like_mut()?.get_mut("environment") else {
            continue;
        };
        let environment = environment.as_table_like_mut()?;
        let names: Vec<String> = environment.iter().map(|(name, _)| name.to_string()).collect();
        for name in names {
            environment.insert(&name, toml_edit::value(REDACTED));
        }
    }
    Some(())
}

/// os-release as a map. `/etc` first because a machine may have been
/// given a local one, `/usr/lib` second because that is where kuma's
/// branding actually writes.
fn os_release_fields() -> BTreeMap<String, String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .map(|text| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// The groups doctor's prose output sorts its checks into, in the order
/// it prints them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    System,
    Apps,
    Desktop,
    Security,
    Storage,
    Nostr,
    Developer,
}

impl Group {
    const ALL: [Group; 7] = [
        Group::System,
        Group::Apps,
        Group::Desktop,
        Group::Security,
        Group::Storage,
        Group::Nostr,
        Group::Developer,
    ];

    fn title(self) -> &'static str {
        match self {
            Group::System => "System",
            Group::Apps => "Apps",
            Group::Desktop => "Desktop",
            Group::Security => "Security",
            Group::Storage => "Storage",
            Group::Nostr => "Nostr",
            Group::Developer => "Developer",
        }
    }
}

/// Where a check goes in the prose output: its group, the title a
/// problem is shown under, and the word its group's summary line uses
/// for it. Keyed by the check's name, which `--json` and `--report`
/// carry unchanged: agents and the smoke read those names, so this is
/// the only place a check's wording for people is chosen.
fn check_meta(name: &str) -> Option<(Group, &'static str, &'static str)> {
    use Group::*;
    Some(match name {
        "deployment" => (System, "Your system", "rollback"),
        "release" => (System, "kumaOS release", "updates"),
        "setup" => (System, "Waiting for an update", "updates"),
        "firmware" => (System, "Firmware updates", "firmware"),
        "units" => (System, "System services", "services"),
        "user units" => (System, "Your services", "services"),
        "enablement" => (System, "Enabled services", "services"),
        "user" => (System, "Your account", "accounts"),
        "accounts" => (System, "Accounts", "accounts"),
        "etc" => (System, "Settings in /etc", "/etc"),
        "install" => (System, "Install record", "install record"),
        "boot health" => (System, "Boot health", "boot checks"),
        "boot menu" => (System, "Boot menu", "boot checks"),
        "hibernate" => (System, "Hibernation", "power"),
        "lid" => (System, "Lid", "power"),
        "kuma" => (System, "kumaOS", "kumaOS"),
        "live media" => (System, "Live media", "live media"),
        "flatpak sync" => (Apps, "Flatpak apps", "Flatpak"),
        "flathub" => (Apps, "Flathub", "Flatpak"),
        "flatpak remotes" => (Apps, "Other Flatpak stores", "Flatpak"),
        "flatpak overrides" => (Apps, "Flatpak permissions", "Flatpak"),
        "brew sync" => (Apps, "Homebrew tools", "Homebrew"),
        "convergence" => (Apps, "App syncing", "syncing"),
        "defaults" => (Apps, "Default apps", "default apps"),
        "shell" => (Desktop, "Desktop shell", "shell"),
        "idle lock" => (Desktop, "Screen lock", "screen lock"),
        "niri config" => (Desktop, "niri settings", "niri"),
        "keymap" => (Desktop, "Keyboard layout", "keyboard"),
        "input methods" => (Desktop, "Typing other languages", "keyboard"),
        "gpu" => (Desktop, "Graphics", "graphics"),
        "encryption" => (Security, "Disk encryption", "encryption"),
        "signatures" => (Security, "Update signatures", "update signatures"),
        "faillock" => (Security, "Password limits", "passwords"),
        "oo7" => (Security, "Password storage", "passwords"),
        "drive health" => (Storage, "Drive health", "drive health"),
        "disk" => (Storage, "Free space", "free space"),
        "storage" => (Storage, "Build leftovers", "build leftovers"),
        "snapshots" => (Storage, "Snapshots", "snapshots"),
        "backup" => (Storage, "Backups", "backups"),
        "nostr" => (Nostr, "Nostr", "signer and relays"),
        "dev install" => (Developer, "Developer install", "developer install"),
        "cargo bin" => (Developer, "Programs in ~/.cargo/bin", "~/.cargo/bin"),
        _ => return None,
    })
}

/// A check doctor has no entry for still prints, under System with its
/// own name, so a new check can't vanish from the output.
fn meta_or_default(name: &str) -> (Group, String, String) {
    match check_meta(name) {
        Some((group, title, topic)) => (group, title.to_string(), topic.to_string()),
        None => (Group::System, upper_first(name), name.to_string()),
    }
}

/// An OnCalendar value as words: "daily" stays "daily", and anything
/// else is quoted as the schedule it is.
fn schedule_words(interval: &str) -> String {
    if !interval.is_empty() && interval.chars().all(|c| c.is_ascii_alphabetic()) {
        interval.to_string()
    } else {
        format!("on the schedule \"{interval}\"")
    }
}

/// "the amdgpu driver", "the amdgpu and i915 drivers".
fn driver_words(drivers: &[String]) -> String {
    let noun = if drivers.len() == 1 { "driver" } else { "drivers" };
    format!("{} {noun}", and_list(drivers))
}

/// The line that says how the computer is doing, coloured by the worst
/// grade.
fn doctor_headline(fails: usize, warns: usize, style: Style) -> String {
    let needs = |n: usize| {
        if n == 1 {
            "1 thing that needs attention".to_string()
        } else {
            format!("{n} things that need attention")
        }
    };
    match (fails, warns) {
        (0, 0) => style.paint("32", "Everything looks good."),
        (0, 1) => style.paint("33", "1 thing needs attention."),
        (0, w) => style.paint("33", &format!("{w} things need attention.")),
        (f, 0) => style.paint("1;31", &format!("{}.", counted(f, "problem", "problems"))),
        (f, w) => {
            style.paint("1;31", &format!("{} and {}.", counted(f, "problem", "problems"), needs(w)))
        }
    }
}

/// A fix, as two lines under a problem: the command, then why.
fn render_fix(out: &mut String, fix: &Action, indent: &str, style: Style) {
    out.push_str(&format!("{indent}Fix: {}\n", style.paint("1", &fix.cmd)));
    out.push_str(&format!("{indent}     {}\n", sentence(&upper_first(&fix.why))));
}

/// doctor's prose. By default problems come first, each in full, then
/// one line for each group with nothing wrong. `all` lists every check
/// under its group instead.
fn render_doctor(findings: &[Finding], all: bool, style: Style) -> String {
    let fails = findings.iter().filter(|f| matches!(f.grade, Grade::Fail)).count();
    let warns = findings.iter().filter(|f| matches!(f.grade, Grade::Warn)).count();
    let mut out = format!("{}\n\n", doctor_headline(fails, warns, style));
    let grouped =
        |group: Group| findings.iter().filter(move |f| meta_or_default(&f.name).0 == group);
    if all {
        for group in Group::ALL {
            if grouped(group).next().is_none() {
                continue;
            }
            out.push_str(&format!("{}\n", style.paint("1", group.title())));
            for f in grouped(group) {
                out.push_str(&format!("  {}  {}\n", style.grade(&f.grade), f.detail));
                if let Some(fix) = &f.fix {
                    render_fix(&mut out, fix, "        ", style);
                }
            }
            out.push('\n');
        }
        return out;
    }
    // Problems first, worst first, then in group order.
    let mut problems: Vec<&Finding> =
        findings.iter().filter(|f| !matches!(f.grade, Grade::Ok)).collect();
    problems.sort_by_key(|f| (!matches!(f.grade, Grade::Fail), meta_or_default(&f.name).0));
    for f in &problems {
        let (_, title, _) = meta_or_default(&f.name);
        out.push_str(&format!("{}  {title}\n", style.grade(&f.grade)));
        out.push_str(&format!("      {}\n", sentence(&f.detail)));
        if let Some(fix) = &f.fix {
            render_fix(&mut out, fix, "      ", style);
        }
        out.push('\n');
    }
    // A group with a problem is shown by its problem; the rest get one
    // line naming what was checked.
    let width = Group::ALL.iter().map(|g| g.title().len()).max().unwrap_or(0);
    let mut any = false;
    for group in Group::ALL {
        let checks: Vec<&Finding> = grouped(group).collect();
        if checks.is_empty() || checks.iter().any(|f| !matches!(f.grade, Grade::Ok)) {
            continue;
        }
        let mut topics: Vec<String> = Vec::new();
        for f in &checks {
            let topic = meta_or_default(&f.name).2;
            if !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        out.push_str(&format!(
            "{}  {:<width$}  {}\n",
            style.grade(&Grade::Ok),
            group.title(),
            topics.join(", ")
        ));
        any = true;
    }
    if any {
        out.push('\n');
    }
    out.push_str(&style.paint("2", "Run kuma doctor --all to see every check."));
    out.push('\n');
    out
}

fn doctor_json(findings: &[Finding]) -> serde_json::Value {
    let grade = |g: &Grade| match g {
        Grade::Ok => "ok",
        Grade::Warn => "warn",
        Grade::Fail => "fail",
    };
    let fails = findings.iter().filter(|f| matches!(f.grade, Grade::Fail)).count();
    let warns = findings.iter().filter(|f| matches!(f.grade, Grade::Warn)).count();
    let mut document = serde_json::json!({
        // The verdict, first, the same key every other --json document
        // carries: false when any check failed, and `error` below names
        // the count.
        "ok": fails == 0,
        "checks": findings.iter().map(|f| serde_json::json!({
            "grade": grade(&f.grade),
            "name": f.name,
            "detail": f.detail,
            "fix": f.fix.as_ref().map(action_json),
        })).collect::<Vec<_>>(),
        "summary": {
            "fails": fails,
            "warns": warns,
        },
    });
    if fails > 0 {
        document["error"] = format!("{fails} check(s) failed, {warns} warning(s)").into();
    }
    document
}

/// When a booted image stops being merely old and starts being worth
/// saying out loud. Fedora moves the kernel every couple of weeks, so a
/// month means at least one missed and usually two. Nothing here applies
/// anything: an image update replaces the whole OS and needs a reboot,
/// which is a human's call. Knowing is what a machine can automate.
const STALE_IMAGE_DAYS: u64 = 30;

/// Epoch seconds from an RFC 3339 timestamp. Everything after the
/// minutes is ignored — seconds, fractional seconds, and the offset —
/// because bootc writes UTC and none of it can move an answer measured
/// in days. The inverse of lock.rs's formatter, which hand-rolls the
/// same civil-date arithmetic in the other direction, and hand-rolled
/// here for the same reason: one timestamp is not worth a date crate.
fn epoch_from_rfc3339(stamp: &str) -> Option<i64> {
    let (date, time) = stamp.split_once('T')?;
    let mut fields = date.split('-');
    let year = leading_number(fields.next()?)?;
    let month = leading_number(fields.next()?)?;
    let day = leading_number(fields.next()?)?;
    let mut clock = time.split(':');
    let hour = leading_number(clock.next()?)?;
    let minute = leading_number(clock.next()?)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    // Howard Hinnant's days_from_civil, the inverse of the era shift in
    // lock.rs: March-based years, so the leap day lands last.
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let yoe = shifted - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60)
}

/// The digits a field starts with: `"56Z"` is a seconds field, `"34"` a
/// minutes one, and both have to parse the same way.
fn leading_number(field: &str) -> Option<i64> {
    let digits: String = field.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Whole days between an RFC 3339 timestamp and now. A timestamp in the
/// future (clock skew, a machine that booted before its RTC was set)
/// reads as zero rather than as an enormous unsigned number.
fn days_since(stamp: &str) -> Option<u64> {
    let then = epoch_from_rfc3339(stamp)?;
    days_since_epoch(then)
}

fn days_since_epoch(then: i64) -> Option<u64> {
    Some(whole_days_between(then, now_epoch()?))
}

fn now_epoch() -> Option<i64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// Clock skew is real on a machine whose RTC has not been set: a
/// timestamp in the future reads as zero rather than as an enormous
/// unsigned number.
fn whole_days_between(then: i64, now: i64) -> u64 {
    now.saturating_sub(then).max(0) as u64 / 86_400
}

/// How long a machine may go without converging before that is a
/// finding.
///
/// The convergers run at boot and on a daily timer with
/// `Persistent=true`, so a machine that has been asleep catches up when
/// it wakes and a machine that is running converges every day. Seven
/// days is therefore seven missed firings plus every boot in between: it
/// cannot be reached by a laptop that was shut for a week, only by a
/// loop that has stopped turning.
const STALE_CONVERGENCE_DAYS: u64 = 7;

/// Days since the last run, when that is long enough to report.
///
/// This is the quiet half of the failure that cost a day on 2026-08-18.
/// The loud half is a converger whose last run failed, which `Result=`
/// already answers. The quiet half is a converger whose last run
/// succeeded three weeks ago, because "last run succeeded" and "timer
/// active" are both true of a machine that has silently stopped
/// converging, and nothing else here can tell them apart.
///
/// Only asked of units a timer runs again. A boot-only unit's last run
/// is the last boot, so its age measures uptime and answers nothing
/// about the machine's health.
///
/// `None` for a machine that is fine, and also for a missing timestamp:
/// grading a machine unhealthy because systemd stopped emitting a field
/// would be reporting on systemd, not on the machine.
fn convergence_staleness(
    on_a_timer: bool,
    last_exit: Option<i64>,
    now: Option<i64>,
) -> Option<u64> {
    if !on_a_timer {
        return None;
    }
    let days = whole_days_between(last_exit?, now?);
    (days >= STALE_CONVERGENCE_DAYS).then_some(days)
}

/// bootc status needs root; a sudo prompt out of `kuma doctor` is the
/// price of seeing the deployment at all, same as `kuma switch` pays.
///
/// Fetched once per run and shared, because `--report` wants the same
/// answer and two sudo prompts for one question is a worse tool.
fn bootc_status() -> Option<serde_json::Value> {
    host_output(&["sudo", "bootc", "status", "--format", "json"])
        .ok()
        .and_then(|out| serde_json::from_str(&out).ok())
}

fn check_deployment(
    status: Option<&serde_json::Value>,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    let json = match status {
        Some(json) => json.clone(),
        None => {
            report(
                Grade::Warn,
                "deployment",
                "Couldn't read the system's status from bootc (this isn't a bootc system, or sudo was declined)".into(),
                None,
            );
            return;
        }
    };
    let deps = crate::deployment::Deployments::from_status_json(&json);
    let mut detail = match deps.booted.image.clone() {
        Some(image) => format!("Running {image}"),
        None => {
            report(
                Grade::Warn,
                "deployment",
                "bootc doesn't know which system is running".into(),
                None,
            );
            return;
        }
    };
    let mut fix = None;
    if deps.staged.is_some() {
        detail.push_str("; a newer system is ready and starts on the next restart");
        fix =
            Some(Action::new("reboot", "sudo systemctl reboot", "restarts into the newer system"));
    }
    if deps.rollback.is_some() {
        detail.push_str("; the previous system is kept, so kuma rollback can go back to it");
    }
    report(Grade::Ok, "deployment", detail, fix);

    // How old the running bytes are. On a machine that only updates when
    // asked, nothing else on it will ever mention this: the flatpak and
    // brew timers converge their own layers daily and say so, while the
    // kernel underneath them waits for a human. bootc carries the image's
    // creation time, and an image that never recorded one is no answer
    // rather than a wrong one.
    if let Some(days) = deps.booted.timestamp.as_deref().and_then(days_since) {
        // A staged deployment is a newer image already waiting and the
        // reboot that takes it is named above; a second alarm for a fire
        // already out is how a health check teaches people to skim it.
        let stale = days >= STALE_IMAGE_DAYS && deps.staged.is_none();
        let detail = match days {
            0 => "This system was built today".to_string(),
            1 => "This system was built yesterday".to_string(),
            days => format!("This system was built {days} days ago"),
        };
        let fix = stale.then(|| {
            // The stale-image advice is where the two axes meet, and it
            // names the axis the machine actually rides: a registry
            // origin has a release to fetch (kuma upgrade), a local
            // build can only recompose from its declaration (kuma
            // update). Advising update on a fetch machine sends it
            // through a 20-minute rebuild that answers nothing — the
            // exact detour the release axis exists to remove.
            if deps.booted.transport.as_deref() == Some("registry") {
                Action::new(
                    "upgrade",
                    "kuma upgrade --check",
                    "checks for a newer version of kumaOS",
                )
            } else {
                Action::new(
                    "update",
                    "kuma update",
                    "builds it again with the latest Fedora packages",
                )
            }
        });
        report(if stale { Grade::Warn } else { Grade::Ok }, "deployment", detail, fix);
    }

    // A build that was never switched to is the easy thing to forget.
    // Two storages are in play: the rootless build, and root's copy that
    // bootc actually deploys. Manifest digests don't survive the
    // save/load sync between them — only image IDs (config digests) do —
    // so compare IDs across storages and digests only within root's.
    //
    // Compare against the tag the machine actually deploys, not a
    // hardcoded one: a deployment that intentionally tracks another tag
    // (an overridden build, a test image) must never be told the
    // unrelated default build is "newer" — following that suggestion
    // would switch the machine off the tag its admin chose.
    let compared_tag = deps
        .booted
        .transport
        .as_deref()
        .filter(|transport| *transport == "containers-storage")
        .and_then(|_| deps.booted.image.clone())
        .unwrap_or_else(|| crate::DEFAULT_TAG.to_string());
    if let Ok(local_id) = crate::image_id(&compared_tag) {
        let root = host_output(&[
            "sudo",
            "podman",
            "image",
            "inspect",
            "--format",
            "{{.Id}} {{.Digest}}",
            &compared_tag,
        ])
        .unwrap_or_default();
        let (root_id, root_digest) = root.split_once(' ').unwrap_or(("", ""));
        let deployed: Vec<&str> = [Some(&deps.booted), deps.staged.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(|slot| slot.digest.as_deref())
            .collect();
        let deployment_current = !root_digest.is_empty() && deployed.contains(&root_digest);
        if local_id != root_id || (!deployed.is_empty() && !deployment_current) {
            let switch_cmd = if compared_tag == crate::DEFAULT_TAG {
                "kuma switch".to_string()
            } else {
                format!("kuma switch --tag {compared_tag}")
            };
            report(
                Grade::Warn,
                "deployment",
                format!("You've built a newer system ({compared_tag}) than the one running"),
                Some(Action::new("switch", switch_cmd, "sets it to start on the next restart")),
            );
        }
        // Doctor holds root and the truth, so refresh the stamp the
        // passwordless bare-`kuma` probe reads — this heals it after
        // out-of-band changes (`bootc rollback`, raw `bootc switch`).
        // Kuma's own metadata, not machine state, so doctor stays
        // read-only about the machine itself. When the deployment no
        // longer matches root storage's tag, the deployed ID is unknowable
        // here — drop the stamp so the probe skips the check.
        //
        // Only when it is actually wrong. This ran on every doctor,
        // spawning sudo and sh to write back a value that was already
        // there, which is two processes and a write of pure waste on the
        // common path.
        let stamp = std::fs::read_to_string(crate::state::DEPLOYED_ID_FILE).ok();
        let heal = if deployment_current {
            let current = stamp.as_deref().map(str::trim);
            (current != Some(root_id)).then(|| {
                format!(
                    "mkdir -p /var/lib/kuma && printf '%s\\n' {} > {}",
                    crate::state::shell_quote(root_id),
                    crate::state::DEPLOYED_ID_FILE
                )
            })
        } else {
            stamp.is_some().then(|| format!("rm -f {}", crate::state::DEPLOYED_ID_FILE))
        };
        if let Some(heal) = heal {
            let _ = host_output(&["sudo", "sh", "-c", &heal]);
        }
    }
}

/// The delta lane's blind spot, graded as a check. A machine that
/// builds locally never carries the release's digest — by
/// construction — so nothing digest-shaped can ever tell it that a
/// newer release shipped; `kuma upgrade --check` says as much. The
/// version can. This is the come-home ritual's standing reminder: the
/// release the machine shadows, graded from one bounded registry
/// metadata read, with the verdict the lane itself writes.
///
/// Only delta-lane machines run it. A fetch machine's origin IS the
/// release tag — bootc owns its currency, and `bootc upgrade` is the
/// road; a headless machine has no release tier to shadow. Skipping
/// is silent on both: doctor reports the checks that ran, and a
/// check that names a fact the machine's own lane already answers
/// is a second alarm for a fire already covered.
fn check_release_alignment(
    booted: &crate::deployment::Slot,
    release: Option<Option<(String, String)>>,
    lock_release: Option<&crate::lock::Release>,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    // The lane gate, kept in the check and not only in the probe: a
    // fetch lane's currency is bootc's to say (its origin IS the
    // release tag) and a headless lane has no release tier to shadow.
    // Silent skip on both — doctor reports the checks that ran.
    let local = booted.transport.as_deref() == Some("containers-storage")
        || booted.image.as_deref().unwrap_or_default().starts_with("localhost/");
    if !local {
        return;
    }
    // Outer None: the probe never started — same lanes, or a booted
    // slot unreadable enough that no lane could be decided.
    let Some(release) = release else {
        return;
    };
    let Some((release_version, release_digest)) = release else {
        // "Could not ask" is not "wrong": an offline machine gets the
        // line without a grade attached to it, the same posture `kuma
        // edit` takes when it cannot read a catalog.
        report(
            Grade::Ok,
            "release",
            "Couldn't ask the registry about new versions, so this wasn't checked".into(),
            None,
        );
        return;
    };
    let fix = || {
        Some(Action::new(
            "upgrade",
            "kuma upgrade --yes",
            "builds your setup on the new version; it starts after you restart",
        ))
    };
    match lock_release {
        // The lock's record is the lane's own answer, the same verdict
        // `kuma upgrade --check` computes: Current and Behind are
        // claimed only where a comparison actually happened.
        Some(record) if record.digest == release_digest => report(
            Grade::Ok,
            "release",
            format!("You have the latest kumaOS release ({release_version})"),
            None,
        ),
        Some(_) => report(
            Grade::Warn,
            "release",
            format!(
                "kumaOS {release_version} is out, and it's newer than this computer's last upgrade"
            ),
            fix(),
        ),
        // No record — the machine that has never come home. The
        // versions still speak where both sides have labels.
        None => match (
            booted.version.as_deref().map(|v| version_compare(v, &release_version)),
            booted.version.as_deref(),
        ) {
            (Some(Some(std::cmp::Ordering::Less)), Some(running)) => report(
                Grade::Warn,
                "release",
                format!("kumaOS {release_version} is out, and this computer has {running}"),
                fix(),
            ),
            (Some(Some(std::cmp::Ordering::Equal)), Some(running)) => report(
                Grade::Ok,
                "release",
                format!(
                    "You have the latest release ({running}), built on this computer; \
                     `kuma upgrade --yes` would record it as an upgrade"
                ),
                None,
            ),
            (Some(Some(_)), Some(running)) => report(
                Grade::Ok,
                "release",
                format!(
                    "This computer has {running}, which is newer than the latest release \
                     ({release_version})"
                ),
                None,
            ),
            _ => report(
                Grade::Ok,
                "release",
                format!(
                    "kumaOS {release_version} is out, but this system doesn't say which version \
                     it is, so it can't be compared"
                ),
                None,
            ),
        },
    }
}

/// Dot-separated numeric compare for kumaOS version labels (`45.7.3`).
/// A missing part reads as zero, so `45.7` sorts before `45.7.3`; a
/// part that refuses to parse is no answer rather than a wrong one —
/// a suffixed label grades as unjudgeable, never as less.
fn version_compare(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let mut ai = a.split('.').map(|p| p.parse::<u64>());
    let mut bi = b.split('.').map(|p| p.parse::<u64>());
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Some(std::cmp::Ordering::Equal),
            (None, Some(part)) => {
                // A missing part reads as zero: 45.7 sorts before 45.7.3.
                return Some(0u64.cmp(&part.ok()?));
            }
            (Some(part), None) => return Some(part.ok()?.cmp(&0u64)),
            (Some(x), Some(y)) => {
                let (x, y) = (x.ok()?, y.ok()?);
                match x.cmp(&y) {
                    std::cmp::Ordering::Equal => continue,
                    other => return Some(other),
                }
            }
        }
    }
}

/// The alignment check's one network read, started beside the
/// leftovers probe so it hides behind the local checks: a
/// metadata-only skopeo inspect of the release tag — no layers, and no
/// signature check, since this only reports. Bounded so a registry that
/// accepts the connection and stalls cannot hold the run. Unprivileged
/// on purpose: the tag is public.
/// The lane gate lives here rather than in the check: a fetch lane's
/// currency is bootc's to say and a headless lane has no tag, so only
/// a delta-lane machine starts the read at all.
fn release_probe(
    booted: &crate::deployment::Slot,
    desktop: &crate::config::Desktop,
) -> Option<std::thread::JoinHandle<Option<(String, String)>>> {
    let local = booted.transport.as_deref() == Some("containers-storage")
        || booted.image.as_deref().unwrap_or_default().starts_with("localhost/");
    if !local {
        return None;
    }
    let tag = desktop.release_tag()?;
    Some(std::thread::spawn(move || {
        let raw = host_output(&[
            "timeout",
            "30",
            "skopeo",
            "inspect",
            &format!("docker://{}:{tag}", crate::published_repo()),
        ])
        .ok()?;
        let inspect: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
        Some((
            inspect.pointer("/Labels/org.opencontainers.image.version")?.as_str()?.to_string(),
            inspect.get("Digest")?.as_str()?.to_string(),
        ))
    }))
}

/// Where flatpak keeps per-app permission overrides: one store for the
/// system installation, one per person.
const SYSTEM_OVERRIDES: &str = "/var/lib/flatpak/overrides";
const USER_OVERRIDES: &str = ".local/share/flatpak/overrides";

/// Both stores on this machine: the system one, and the home of whoever
/// is asking. Doctor runs as a person, so their overrides are the ones
/// they can act on; reaching into every home would be root rummaging
/// through accounts to report on files it has no business converging.
fn override_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(SYSTEM_OVERRIDES)];
    if let Ok(home) = std::env::var("HOME") {
        roots.push(PathBuf::from(home).join(USER_OVERRIDES));
    }
    roots
}

/// Override files that are symlinks to somewhere that does not exist,
/// with what each one points at.
///
/// Takes its roots so the finding path is testable. A healthy machine
/// has nothing here, which is exactly the branch that never runs and so
/// never gets checked; `scan_etc` and `kuma-fstab-sync` are parameterised
/// for the same reason.
///
/// Only symlinks are examined. A regular override file is somebody's
/// settings, whatever wrote it, and none of kuma's business until the
/// declaration learns to own these.
/// Symlinks in one directory whose target is not there.
///
/// exists() follows the link, so on its own it already skips every
/// regular file and every symlink that resolves. The is_symlink() guard
/// earns its line in the race the pair leaves open: a file deleted
/// between the read_dir and the exists() would otherwise be reported as
/// pointing at nothing, with nothing to name as its target.
fn broken_links(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_symlink() && !path.exists() {
            found.push(path);
        }
    }
    found
}

fn dangling_overrides(roots: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    let mut found: Vec<(PathBuf, PathBuf)> = roots
        .iter()
        .flat_map(|root| broken_links(root))
        .map(|path| {
            let target = std::fs::read_link(&path).unwrap_or_default();
            (path, target)
        })
        .collect();
    found.sort();
    found
}

/// An override pointing at nothing is inherited wreckage: a distribution
/// that shipped its own overrides directory, a machine that was
/// something else before it was this, and a symlink that survived in
/// /var across every image switch because nothing has ever looked at it.
///
/// Graded warn rather than fail. flatpak tolerates it, the machine is
/// not broken, and nothing kuma converges depends on it. `[overrides]`
/// cannot take it back either: a link pointing at nothing has no keys to
/// read, so convergence has nothing to own and capture has nothing to
/// propose. Saying so remains the whole of what kuma can honestly do.
fn check_overrides(
    roots: &[PathBuf],
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    for (link, target) in dangling_overrides(roots) {
        let name = link.file_name().unwrap_or_default().to_string_lossy().to_string();
        let sudo = if link.starts_with(SYSTEM_OVERRIDES) { "sudo " } else { "" };
        let fix = Action::new(
            "remove-override",
            format!("{sudo}rm {}", link.display()),
            "removes a setting that points at nothing",
        );
        report(
            Grade::Warn,
            "flatpak overrides",
            format!(
                "The Flatpak permission file {name} points at {}, which doesn't exist",
                target.display()
            ),
            Some(fix),
        );
    }
}

/// Where systemd records that a unit was enabled: a symlink under
/// `/etc/systemd/system` in the target's `.wants` or `.requires`
/// directory, pointing at the unit file it should start.
const ETC_UNITS: &str = "/etc/systemd/system";

/// Enablement symlinks whose unit file is gone.
///
/// Deliberately narrow, for the reason `check_etc_drift` explains at
/// length: `/etc` on a real machine carries dozens of legitimately local
/// files, and a check that lists them all is a check people learn to
/// scroll past. A link into a `.wants` directory is different in kind.
/// It is not somebody's configuration, it is a machine saying it will
/// start something at every boot, and when the target is missing that
/// sentence is simply false.
fn dangling_enablements(root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let Ok(targets) = std::fs::read_dir(root) else { return found };
    for target in targets.flatten() {
        let dir = target.path();
        let name = target.file_name().to_string_lossy().to_string();
        if !name.ends_with(".wants") && !name.ends_with(".requires") {
            continue;
        }
        for path in broken_links(&dir) {
            let unit = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            found.push((path, unit));
        }
    }
    found.sort();
    found
}

/// A unit enabled into a target that has no unit file behind it.
///
/// Found by reading a real machine: `default.target.wants/nostrd.service`
/// pointed at a unit file that had been deleted, `systemctl is-enabled`
/// answered `not-found`, and every other surface kuma has said the
/// machine was in sync. Nothing fails, because a unit that was never
/// found can never fail, which is exactly why nothing reported it.
///
/// Warn rather than fail, for the same reason as the override sibling:
/// the machine boots and works. What it is not doing is the thing it
/// says it does.
fn check_enablements(root: &Path, report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    for (link, unit) in dangling_enablements(root) {
        let fix =
            Action::new("remove-enablement", format!("sudo rm {}", link.display()), "removes it");
        // "enablement" rather than "units", which the failed-unit check
        // already answers to. Two different questions under one name
        // collide for anything keying on `doctor --json`, and every
        // other check name in the report is unique.
        report(
            Grade::Warn,
            "enablement",
            format!(
                "The service {unit} is turned on, but it doesn't exist, so it has never started"
            ),
            Some(fix),
        );
    }
}

/// Whether there is an account for `kuma-user-sync` to converge, asked
/// of both files the converger itself reads.
///
/// Baked, or installed, and on the whole install path only the second
/// one exists: a published image declares no account, `kuma install`
/// writes the answer onto the target, and the unit creates it at first
/// boot. Asking only about the baked file left that machine's one
/// account-creating unit ungraded, which is where a failure costs the
/// most, because a machine whose account was never created is a machine
/// nobody can log in to and doctor had nothing to say about it.
///
/// Takes both paths so the branch is testable: on a real machine only
/// one of the four combinations is ever live.
fn user_sync_has_an_account(baked: &Path, installed: &Path, additional: &Path) -> bool {
    // An additional-accounts-only declaration (no [user]) bakes no
    // primary file, but the accounts still converge every boot: the
    // users.d directory names the work the same way the primary's file
    // does.
    baked.exists() || installed.exists() || read_dir_has_files(additional)
}

fn read_dir_has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok()).any(|e| e.path().is_file()))
        .unwrap_or(false)
}

/// The additional accounts the ride names, as bare names: doctor
/// cross-checks existence, not contents. A ride that does not parse
/// reads as naming nothing — the heal's own loud refusal is the check
/// for that failure, and two checks refusing for one reason is noise.
fn ride_account_names(ride: Option<&str>) -> Vec<String> {
    ride.map(|text| {
        toml::from_str::<toml::Value>(text)
            .ok()
            .and_then(|value| {
                value.get("other_users")?.as_table().map(|table| table.keys().cloned().collect())
            })
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// The accounts an image's converger can actually create: the check
/// #60's doctor pass owes — `user_sync_has_an_account` grades the
/// converger's inputs, and those inputs can be green while the
/// declaration's `[other_users]` is carried by nothing, which is the
/// silent shape a stale compiler's delta leaves. An account named by
/// the declaration and carried by no dropin and no machine-state file
/// is a login that will never exist and a boot that says nothing about
/// it. The fix is `kuma sync`: restarting the unit runs its heal, which
/// bridges the ride into machine state, and the account converges now
/// rather than at the next boot.
fn declared_accounts_missing(
    names: &[String],
    image_users_d: &Path,
    machine_users_d: &Path,
) -> Vec<String> {
    names
        .iter()
        .filter(|name| !image_users_d.join(name).exists() && !machine_users_d.join(name).exists())
        .cloned()
        .collect()
}

fn check_declared_accounts(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let ride = std::fs::read_to_string(BAKED_CONFIG).ok();
    let names = ride_account_names(ride.as_deref());
    if names.is_empty() {
        return;
    }
    let missing = declared_accounts_missing(
        &names,
        Path::new(crate::accounts::IMAGE_USERS_D),
        Path::new(crate::accounts::MACHINE_USERS_D),
    );
    if missing.is_empty() {
        report(
            Grade::Ok,
            "accounts",
            format!(
                "The {} from kuma.toml {} set up",
                counted(names.len(), "other account", "other accounts"),
                if names.len() == 1 { "is" } else { "are" }
            ),
            None,
        );
    } else {
        let list = missing.join(", ");
        let fix = Action::new("sync", "kuma sync", "installs and updates what kuma.toml lists");
        report(
            Grade::Warn,
            "accounts",
            format!(
                "kuma.toml lists {list}, but this system is missing the settings it needs to \
                 add {}",
                if missing.len() == 1 { "it" } else { "them" }
            ),
            Some(fix),
        );
    }
}

/// The oneshots record their last run in Result=; the timers are what
/// keeps long-uptime machines converged.
///
/// The third column is whether a timer runs this unit again, and it is
/// what makes "how long since it last ran" a question worth asking.
/// `kuma-user-sync.service` is `WantedBy=multi-user.target` and nothing
/// else, so its last run is always the last boot: asking a machine with
/// eight days of uptime why its account has not been converged in eight
/// days is asking about the uptime, not about the account.
fn convergence_targets(
    has_account: bool,
    has_flatpaks: bool,
    has_brews: bool,
    has_nostr_preset: bool,
) -> Vec<(&'static str, &'static str, bool)> {
    let mut targets: Vec<(&str, &str, bool)> = Vec::new();
    if has_account {
        targets.push(("kuma-user-sync.service", "user", false));
    }
    // The preset converger rides every image since the layer went
    // always-shipped (44.10.0's shape); a base older than the preset
    // file has nothing to converge and nothing to grade.
    if has_nostr_preset {
        targets.push(("kuma-nostr-preset.service", "nostr", false));
    }
    if has_flatpaks {
        targets.push(("kuma-flatpak-sync.service", "flatpak sync", true));
        targets.push(("kuma-flatpak-sync.timer", "flatpak sync", false));
    }
    if has_brews {
        targets.push(("kuma-brew-sync.service", "brew sync", true));
        targets.push(("kuma-brew-sync.timer", "brew sync", false));
    }
    targets
}

/// What each converger leaves behind, for doctor and the daily gate.
pub(crate) struct Sync {
    name: &'static str,
    boot: &'static str,
    daily: &'static str,
    /// Touched by every sync that finished, the boot one included.
    pub(crate) synced: &'static str,
    /// Touched only by a full sync that finished.
    pub(crate) synced_full: &'static str,
    /// The gate's reasons for skipping, one line each.
    pub(crate) skipped: &'static str,
}

pub(crate) const SYNCS: [Sync; 2] = [
    Sync {
        name: "flatpak sync",
        boot: "kuma-flatpak-sync.service",
        daily: "kuma-flatpak-sync-daily.service",
        synced: "/var/lib/kuma/flatpak-synced",
        synced_full: "/var/lib/kuma/flatpak-synced-full",
        skipped: "/var/lib/kuma/flatpak-skipped",
    },
    Sync {
        name: "brew sync",
        boot: "kuma-brew-sync.service",
        daily: "kuma-brew-sync-daily.service",
        synced: "/home/linuxbrew/.linuxbrew/.kuma-synced",
        synced_full: "/home/linuxbrew/.linuxbrew/.kuma-synced-full",
        skipped: "/var/lib/kuma/brew-skipped",
    },
];

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// When a sync last finished: its own record, whichever unit ran it. An
/// exit time cannot say, because a skipped run exits clean as well.
/// `boot_exit` is for a machine whose sync has not left a record yet.
fn last_synced(record: &Path, boot_exit: Option<i64>) -> Option<i64> {
    modified(record)
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64)
        .or(boot_exit)
}

/// The daily runs a sync has skipped and not made up for, in words. A
/// full sync since the last skip answers them, and the gate only clears
/// the stamp the next time it runs.
fn skipped_runs(name: &str, stamp: &Path, synced_full: &Path) -> Option<String> {
    let text = std::fs::read_to_string(stamp).ok()?;
    if let (Some(synced), Some(skipped)) = (modified(synced_full), modified(stamp)) {
        if synced > skipped && synced <= std::time::SystemTime::now() {
            return None;
        }
    }
    // Each line is "<UTC timestamp> <reason>"; the reasons are what a
    // reader acts on, the count is how often.
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    let mut reasons: Vec<&str> =
        lines.iter().filter_map(|l| l.split_once(' ')).map(|(_, r)| r).collect();
    reasons.sort_unstable();
    reasons.dedup();
    Some(format!(
        "The daily {} sync was skipped {} since it last finished: {}",
        sync_subject(name).1,
        counted(lines.len(), "time", "times"),
        reasons.join("; ")
    ))
}

/// What a converger keeps in step, for people: the subject of its
/// sentences, the short name of its sync, and what it says when its
/// last run went well.
fn sync_subject(name: &str) -> (&'static str, &'static str, &'static str) {
    match name {
        "user" => (
            "Your account settings",
            "account",
            "Your account settings from kuma.toml were applied",
        ),
        "nostr" => {
            ("Your Nostr settings", "Nostr", "Your Nostr settings from kuma.toml were applied")
        }
        "flatpak sync" => ("Flatpak apps", "Flatpak", "Flatpak apps last synced without errors"),
        "brew sync" => ("Homebrew tools", "Homebrew", "Homebrew tools last synced without errors"),
        _ => ("kuma.toml's settings", "kuma", "kuma.toml's settings were applied"),
    }
}

fn check_convergence(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    check_declared_accounts(report);
    let targets = convergence_targets(
        user_sync_has_an_account(
            Path::new(BAKED_USER),
            Path::new(INSTALLED_USER),
            Path::new(BAKED_USERS_D),
        ),
        Path::new(BAKED_FLATPAKS).exists(),
        Path::new(BAKED_BREWS).exists(),
        Path::new(crate::state::BAKED_NOSTR_PRESET).exists(),
    );
    let mut names: Vec<&str> = targets.iter().map(|(unit, _, _)| *unit).collect();
    let syncs: Vec<&Sync> = SYNCS.iter().filter(|s| names.contains(&s.boot)).collect();
    names.extend(syncs.iter().map(|s| s.daily));
    let facts = unit_facts(&names);
    for (unit, name, on_a_timer) in &targets {
        let (subject, short, went_well) = sync_subject(name);
        let Some(fact) = facts.get(*unit) else {
            let detail =
                format!("Couldn't tell whether {} last synced ({unit})", subject.to_lowercase());
            report(Grade::Warn, name, detail, None);
            continue;
        };
        if unit.ends_with(".timer") {
            if fact.active == "active" {
                report(Grade::Ok, name, format!("{subject} sync daily"), None);
            } else {
                let fix = Action::new(
                    "start",
                    format!("sudo systemctl start {unit}"),
                    "turns the daily sync back on",
                );
                report(Grade::Fail, name, format!("{subject} no longer sync daily"), Some(fix));
            }
        } else if fact.active == "active" || fact.active == "activating" {
            // Asked before the result, because systemd reports
            // Result=success for a unit that has not finished: a first
            // boot downloading a gigabyte of flatpaks was graded "last
            // run succeeded" while the run was still going, which is a
            // true field and a false sentence.
            report(Grade::Ok, name, format!("{short} sync is running now"), None);
        } else if fact.result == "success" {
            let last = match syncs.iter().find(|s| s.boot == *unit) {
                Some(sync) => last_synced(Path::new(sync.synced), fact.last_exit),
                None => fact.last_exit,
            };
            match convergence_staleness(*on_a_timer, last, now_epoch()) {
                Some(days) => {
                    let fix = Action::new("sync", "kuma sync", "syncs everything now");
                    let detail = format!(
                        "{subject} last synced {days} days ago, though they should sync at \
                         startup and daily"
                    );
                    report(Grade::Fail, name, detail, Some(fix));
                }
                None => report(Grade::Ok, name, went_well.to_string(), None),
            }
        } else {
            let fix = Action::new("sync", "kuma sync", "installs and updates what kuma.toml lists");
            let detail = match last_run_reason(&fact.invocation) {
                Some(reason) => {
                    format!("The last {short} sync failed ({}: {reason})", fact.result)
                }
                None => format!("The last {short} sync failed ({})", fact.result),
            };
            report(Grade::Fail, name, detail, Some(fix));
        }
    }
    if Path::new(BAKED_FLATPAKS).exists() {
        let configured = host_output(&["flatpak", "remotes", "--system", "--columns=name"]);
        // The stores the system was built with, and Orchard when an app
        // comes from it: one missing means its apps can't install. The
        // image carries each one's file in /etc/flatpak/remotes.d, so a
        // missing one was removed by hand. A store only the account's
        // own kuma.toml names is waiting for an update, which the setup
        // check reports.
        let built = crate::state::baked_remotes();
        let list = crate::state::governing(crate::state::Axis::Flatpak)
            .map(|g| g.list)
            .unwrap_or_default();
        let needed = needed_remotes(&built, &list);
        if let (Ok(out), false) = (&configured, needed.is_empty()) {
            let missing: Vec<&str> = needed
                .iter()
                .filter(|name| !out.lines().any(|l| l.trim() == name.as_str()))
                .map(String::as_str)
                .collect();
            if missing.is_empty() {
                report(
                    Grade::Ok,
                    "flatpak remotes",
                    format!(
                        "Every other Flatpak store kuma.toml uses is set up ({})",
                        needed.len()
                    ),
                    None,
                );
            } else {
                let fix = Action::new(
                    "add-remote",
                    missing
                        .iter()
                        .map(|name| {
                            format!(
                                "sudo flatpak remote-add --if-not-exists --from {name} {}",
                                crate::containerfile::remote_file(name)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" && "),
                    "adds them back from the files the system has",
                );
                report(
                    Grade::Fail,
                    "flatpak remotes",
                    format!(
                        "kuma.toml uses Flatpak stores that aren't set up: {}. Their apps can't \
                         install until they are",
                        missing.join(", ")
                    ),
                    Some(fix),
                );
            }
        }
        match configured {
            Ok(out) if out.lines().any(|l| l.trim() == "flathub") => {
                report(Grade::Ok, "flathub", "Flathub is set up".into(), None)
            }
            _ => {
                let fix = Action::new(
                    "add-remote",
                    format!(
                        "sudo flatpak remote-add --if-not-exists flathub {}",
                        crate::containerfile::FLATHUB_URL
                    ),
                    "adds Flathub back",
                );
                report(
                    Grade::Fail,
                    "flathub",
                    "Flathub isn't set up, so Flatpak apps can't be installed".into(),
                    Some(fix),
                );
            }
        }
    }

    for sync in syncs {
        // The daily unit also updates what the boot unit does not, so a
        // healthy boot run says nothing about it. A warning, because the
        // timer tries again tomorrow and the age above is the failure.
        if let Some(fact) = facts.get(sync.daily) {
            if fact.active == "failed" {
                let why = last_run_reason(&fact.invocation)
                    .map(|reason| format!(" ({reason})"))
                    .unwrap_or_default();
                report(
                    Grade::Warn,
                    sync.name,
                    format!(
                        "The last daily {} sync failed ({}{why})",
                        sync_subject(sync.name).1,
                        fact.result
                    ),
                    Some(Action::new(
                        "run",
                        format!("sudo systemctl start {}", sync.daily),
                        "runs the daily sync again now",
                    )),
                );
            }
        }
        // A skip is a decision the machine made, so it is information
        // and never a fault, and a machine that skips nothing says
        // nothing.
        if let Some(said) =
            skipped_runs(sync.name, Path::new(sync.skipped), Path::new(sync.synced_full))
        {
            report(Grade::Ok, "convergence", said, None);
        }
    }
}

/// The install record, when this machine has one. bootc writes its own
/// facts to the same root; this is the kuma half — who ran the install,
/// when, from what, and what the lock had resolved. Informational by
/// design and silent when absent: every machine that updated into the
/// feature has no file, absence is ambiguous (pre-feature install vs
/// never-kuma), and a check that nagged its most loyal machines about a
/// fact nothing can act on would be a broken check. Corrupt counts as
/// absent for the same reason: an unparseable self-description answers
/// nothing, and saying so on every run is noise.
fn check_install_provenance(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let Ok(text) = std::fs::read_to_string("/var/lib/kuma/install.json") else { return };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    let mut said = String::new();
    for (key, label) in [("kuma", "with kuma"), ("installed_at", "on"), ("media", "from")] {
        if let Some(value) = parsed[key].as_str() {
            said.push_str(&format!(" {label} {value}"));
        }
    }
    if let Some(base) = parsed["base"].as_str() {
        said.push_str(&format!(", on base {}", crate::short(base)));
    }
    if said.is_empty() {
        return;
    }
    let mut said = format!("Installed{said}");
    // The base-drift answer, the 44.2.0 scope cut: the image's own
    // stamp says what it was built FROM, the install record says what
    // it was built from THAT DAY, and a difference is a base move the
    // machine crossed — worth naming in the same breath as the rest of
    // the provenance, graded Ok because a base crossing is what a
    // deliberate update does, not a defect. Either fact missing (any
    // machine from before either existed) compares nothing.
    if let Some(clause) = base_moved(parsed["base_ref"].as_str(), booted_base_from().as_deref()) {
        said.push_str(&format!(", {clause}"));
    }
    report(Grade::Ok, "install", said, None);
}

/// The base reference the booted image was built FROM, from its stamp
/// (/usr/lib/kuma/base-from, written by the build's header beside the
/// FROM it names). None wherever the stamp is missing — a machine
/// whose image predates it — and for an empty file, because a stamp
/// that says nothing is the same absence.
fn booted_base_from() -> Option<String> {
    let text = std::fs::read_to_string("/usr/lib/kuma/base-from").ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The base-drift clause: what moved, or None for nothing to say. The
/// rows held pure so the table is testable without a machine — a
/// missing fact on either side compares nothing (an empty string is a
/// missing fact, the same absence booted_base_from filters), and an
/// equal pair is the quiet healthy answer the provenance line already
/// carries.
fn base_moved(installed: Option<&str>, booted: Option<&str>) -> Option<String> {
    let installed = installed.map(str::trim).filter(|s| !s.is_empty());
    let booted = booted.map(str::trim).filter(|s| !s.is_empty());
    match (installed, booted) {
        (Some(installed), Some(booted)) if installed != booted => {
            Some(format!("and the base has changed since: {installed} → {booted}"))
        }
        _ => None,
    }
}

/// Whether a `stat -c %i` answer names the root of a btrfs subvolume.
///
/// Inode 256 is what every subvolume root has, and it is the only form
/// of the question that can be asked without root: `btrfs subvolume
/// show` searches the B-tree, which needs privilege, and it fails with
/// an error for "not a subvolume" and for "not allowed to look" alike.
/// A check built on that would grade a working machine broken the moment
/// it ran unprivileged.
///
/// `None` for an answer that isn't a number, which means the question
/// could not be asked and nothing should be graded on it.
fn subvolume_root(stat_output: &str) -> Option<bool> {
    stat_output.trim().parse::<u64>().ok().map(|inode| inode == 256)
}

/// How long a machine may go without a completed backup before that is
/// worth saying out loud.
///
/// Two missed firings plus slack, never less than a week. A week cannot
/// be reached by a laptop that was shut: the timer is `Persistent=true`,
/// so a machine that was asleep at the appointed hour runs on the next
/// wake. Reaching it means the loop has stopped turning, or the far end
/// has been unreachable the whole time, or nobody ever provisioned the
/// credential.
///
/// Derived from the declared interval rather than fixed, because a
/// declaration that asks for monthly copies is not unhealthy on day
/// eight. Only the words systemd's calendar spells as plain periods are
/// recognised; anything more elaborate falls back to the floor, which
/// errs toward asking rather than toward silence.
fn backup_stale_after_days(interval: &str) -> u64 {
    let period = match interval.trim() {
        "weekly" => 7,
        "monthly" => 31,
        "quarterly" => 92,
        "semiannually" => 183,
        "yearly" | "annually" => 365,
        // hourly, daily, and every explicit OnCalendar expression
        // somebody writes by hand, which is almost always sub-daily.
        _ => 1,
    };
    (period * 2).max(7)
}

/// Epoch seconds from the stamp the backup writes, which is the first
/// field of a line whose second field is the same moment for people.
///
/// `None` for a file that is absent or unparseable, and the caller must
/// treat those as "no backup has completed" rather than as an error:
/// they are the same thing to whoever needs the data back.
fn backup_stamp(text: &str) -> Option<i64> {
    text.split_whitespace().next()?.parse().ok()
}

/// Absolute-path programs a niri config's binds and startup list spawn,
/// in order of appearance, deduplicated.
///
/// Deliberately narrower than everything niri can run, because doctor's
/// PATH is not the session's: a bare `spawn "wpctl"` resolves through the
/// session's PATH, which carries brew and the user's own bins, and a
/// `spawn-sh` line is a whole shell line rather than a program, so
/// neither can be checked from here without risking a false alarm about
/// a key that works. Absolute paths carry their own answer, and every
/// program the image's binds spawn is one — so the class that goes
/// stale, a config copied out of an older image, is exactly the class
/// this sees.
///
/// Line comments are skipped; a `/-` node comment that folds a spawn
/// into its block would still be seen, which errs toward reporting a key
/// as dead that is commented out — the survivable direction, since the
/// opposite is how a dead key hides from the one check that reads every
/// bind.
fn niri_spawn_targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        let rest = match trimmed.find("spawn-at-startup \"") {
            Some(i) => &trimmed[i + "spawn-at-startup \"".len()..],
            None => match trimmed.find("spawn \"") {
                Some(i) => &trimmed[i + "spawn \"".len()..],
                None => continue,
            },
        };
        let Some(arg) = rest.split('"').next() else { continue };
        if arg.starts_with('/') && !out.iter().any(|seen| seen == arg) {
            out.push(arg.to_string());
        }
    }
    out
}

/// Read a file that another account may control. It can be anything: a
/// FIFO would make doctor wait forever, opening a device can have side
/// effects, and a huge file would fill memory. It can also change after
/// the first look, so the open never waits and looks again.
fn read_untrusted(path: &Path) -> Option<String> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    const MAX: u64 = 1 << 20;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let read = file.take(MAX + 1).read_to_string(&mut text).ok()?;
    (read as u64 <= MAX).then_some(text)
}

/// Whether a machine's own niri config shadows the image's, and what
/// that costs.
///
/// niri takes `~/.config/niri/config.kdl` INSTEAD of /etc/niri/config.kdl
/// rather than merging the two, so one copied file silently unpins every
/// bind, startup service and window rule the image ships — and the copy
/// goes stale the moment an image update rewrites the config it was
/// copied from, which is the machine this check was written on: its
/// media keys spawned a binary from the image before the last rename.
/// The image's config ends with `include optional=true` on
/// `.config/niri/local.kdl` (the shell's) and `.config/niri/user.kdl`
/// (the person's) precisely so a full copy is never needed;
/// their deltas survive either way.
///
/// A shadow with every absolute spawn resolvable is a Warn: nothing it
/// binds is dead today, but the same staleness applies and nothing here
/// can see bare-name spawns to say otherwise. Dead absolute paths are a
/// Fail naming them, because a bind that spawns a missing program is a
/// key that does nothing.
///
/// Takes the sysroot so the branches are testable; on a machine the
/// argument is `/`.
fn check_niri_shadow_at(
    sysroot: &Path,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    // Only where the image ships a niri config. A headless machine has
    // no session config to shadow.
    if !sysroot.join("etc/niri/config.kdl").exists() {
        return;
    }
    let homes = match std::fs::read_dir(sysroot.join("var/home")) {
        Ok(entries) => entries,
        // No home root to shadow from (a container of the image): nothing
        // to report and nothing to be right about.
        Err(_) => return,
    };
    let mut homes: Vec<PathBuf> =
        homes.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    homes.sort();
    let mut shadowed = false;
    for home in homes {
        let shadow = home.join(".config/niri/config.kdl");
        if !shadow.exists() {
            continue;
        }
        // There is a config here, read or not, so it is never right to
        // go on and say that the session runs the image's.
        shadowed = true;
        let Some(text) = read_untrusted(&shadow) else { continue };
        let user = home.file_name().and_then(|n| n.to_str()).unwrap_or("an account").to_string();
        let dead: Vec<String> = niri_spawn_targets(&text)
            .into_iter()
            .filter(|t| !sysroot.join(t.trim_start_matches('/')).exists())
            .collect();
        // Whoever owns the config chose these names, and doctor may be
        // running in an administrator's terminal.
        let mut named = plain(&dead.join(", "));
        truncate_to(&mut named, 300);
        let aside = format!("{}.bak", shadow.display());
        if dead.is_empty() {
            report(
                Grade::Warn,
                "niri config",
                format!(
                    "{user} has their own niri config in place of this system's, so updates \
                     to the desktop (new shortcuts, startup apps, window rules) don't reach it"
                ),
                Some(Action::new(
                    "move",
                    format!("mv {} {aside}", shadow.display()),
                    "sets it aside; your own settings in user.kdl still apply",
                )),
            );
        } else {
            report(
                Grade::Fail,
                "niri config",
                format!(
                    "{user} has their own niri config in place of this system's, and some of \
                     its shortcuts start programs this system doesn't have ({named}), so \
                     those keys do nothing"
                ),
                Some(Action::new(
                    "move",
                    format!("mv {} {aside}", shadow.display()),
                    "sets it aside so this system's config runs again; log out and back in \
                     after. Your own settings in user.kdl still apply",
                )),
            );
        }
    }
    if !shadowed {
        report(
            Grade::Ok,
            "niri config",
            "niri is using the settings that came with this system".into(),
            None,
        );
    }
}

fn check_niri_shadow(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    check_niri_shadow_at(Path::new("/"), report);
}

/// The one process every lock on this desktop goes through.
///
/// Idle lock, the keybind and lock-before-suspend all run through the
/// shell. Until 0.17 it was started by `spawn-at-startup`, which lands in
/// a transient scope that cannot be restarted, so a crash took the lock
/// with it and nothing said so. It is a supervised unit now, and this is
/// the readback: a fact a command can check, which is the whole reason
/// the unit exists rather than the spawn.
///
/// Asked only where kuma put a shell and only inside a session. A server
/// or an ssh login to a machine sitting at its greeter has no shell to
/// miss, and grading one there would be this check
/// reporting the wrong desktop rather than a broken one.
/// The variables the shell has to have been handed, read off the running
/// process rather than off any file. Returns the first one missing.
///
/// `/proc/<pid>/environ` because that is the only place the answer is
/// not a claim: the unit can say it, the niri config can say it, and
/// neither settles what the process that is drawing the screen was
/// given. Same user, so it reads without sudo.
/// The parse, kept apart from the journal so it can be tested against a
/// log rather than against a machine.
///
/// The LAST failure line is the finding, because a later failure
/// replaces an earlier one as this moment's answer. Success is silent —
/// the watcher logs nothing when it is running — so a failure followed
/// by silence still reads as a failure: conservative on purpose, and
/// the message quotes the journal so a stale report can be checked
/// against the machine it names.
fn idle_watcher_failure(log: &str) -> Option<String> {
    log.lines()
        .rev()
        .find(|line| line.contains("idle watcher stopped") || line.contains("idle locking is off"))
        .map(str::to_string)
}

/// The running shell's main PID, or None when there is not one: "0"
/// and empty are systemd's answers for none. Two checks read the same
/// property to scope the same unit's evidence, so one helper.
fn shell_main_pid() -> Option<String> {
    let pid = host_output_any(&[
        "systemctl",
        "--user",
        "show",
        "kuma-shell.service",
        "-p",
        "MainPID",
        "--value",
    ])
    .ok()?;
    let pid = pid.trim().to_string();
    if pid.is_empty() || pid == "0" {
        None
    } else {
        Some(pid)
    }
}

/// The idle watcher's failure line, if the running shell's journal
/// carries one.
///
/// Outer `None` — the journal could not be read, which is not a
/// finding. Inner `Some(line)` — the watcher logged a failure. Inner
/// `None` — the journal is readable and says nothing is wrong.
///
/// The read is scoped to the unit's main PID, not to the boot: a
/// shell that exited mid-boot — a logout teardown, a crash that
/// `Restart=always` recovered — logged its watcher's death, and the
/// boot's journal keeps that line forever after. The "shell" check
/// just graded *this* process active, so *this* process is the
/// witness; a dead instance cannot testify about the live one. A unit
/// that names no PID falls back to the whole boot, where the older,
/// conservative reading applies.
fn shell_idle_broken() -> Option<Option<String>> {
    let pid = shell_main_pid()?;
    // A running unit's MainPID is its process; "0" (or empty) is
    // systemd's answer for none — leave the read unscoped rather than
    // asking the journal for a process that does not exist.
    let mut args: Vec<String> =
        ["journalctl", "--user", "-b", "-u", "kuma-shell.service", "--no-pager", "-o", "cat"]
            .into_iter()
            .map(String::from)
            .collect();
    args.push(format!("_PID={pid}"));
    let log = host_output_any(&args).ok()?;
    Some(idle_watcher_failure(&log))
}

/// The shell's configured idle lock, in seconds, read off the same file
/// the shell reads: `XDG_CONFIG_HOME` (or `~/.config`)
/// `kuma-shell/config.toml`'s `[idle] lock_timeout`.
///
/// `None` — nothing configured (no file, no `[idle]` section, a file
/// that does not parse), which means the defaults run; the shell treats
/// an unparsable config the same way, so doctor agrees with the shell
/// on every input. `Some(0)` — the lock is disabled, and deliberately:
/// a 0 is a choice made in the settings panel or by hand, not a
/// broken machine.
fn shell_idle_lock() -> Option<u64> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    let text = std::fs::read_to_string(base.join("kuma-shell/config.toml")).ok()?;
    configured_idle_lock(&text)
}

/// The `[idle] lock_timeout` of a shell config's text. A missing
/// section, a missing key, or a file that does not parse all read as
/// "nothing configured": the defaults run, which is how the shell
/// itself treats every one of those inputs.
fn configured_idle_lock(text: &str) -> Option<u64> {
    #[derive(serde::Deserialize, Default)]
    struct Idle {
        lock_timeout: Option<u64>,
    }
    #[derive(serde::Deserialize, Default)]
    struct ShellConfig {
        #[serde(default)]
        idle: Idle,
    }
    toml::from_str::<ShellConfig>(text).ok()?.idle.lock_timeout
}

fn shell_env_missing() -> Option<String> {
    let pid = shell_main_pid()?;
    if pid.is_empty() || pid == "0" {
        return None;
    }
    // Unreadable environ is not a finding: a machine where this cannot
    // be asked is not a machine where it is known to be wrong.
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let set: Vec<&[u8]> = environ.split(|b| *b == 0).collect();
    // The variables the unit states, in the order the unit states them.
    // kuma-shell's own config is compiled in, so the cursor pair is all
    // the environ contract left.
    ["XCURSOR_THEME=Adwaita", "XCURSOR_SIZE=24"]
        .into_iter()
        .find(|want| !set.contains(&want.as_bytes()))
        .map(|want| want.split('=').next().unwrap_or(want).to_string())
}

fn check_shell(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // Only where the IMAGE ships the unit. A machine built before 0.17
    // starts its shell from a niri spawn and is perfectly correct, and
    // grading it against a unit its image never had would be this check
    // reporting the wrong version rather than a broken machine. That is
    // the same mistake three smoke assertions made this cycle.
    if !Path::new("/usr/lib/systemd/user/kuma-shell.service").exists() {
        return;
    }
    if !Path::new("/etc/niri/config.kdl").exists() {
        return;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    match host_output_any(&["systemctl", "--user", "is-active", "kuma-shell.service"]) {
        Ok(state) if state.trim() == "active" => {
            // Running is not the same as running as kuma's desktop.
            //
            // 0.17.0 moved the shell out of a niri spawn and into this
            // unit, and left NOCTALIA_CONFIG_HOME behind in niri's
            // `environment` block, which a unit does not inherit. The
            // machine booted, the unit was active, the config was in
            // the image and the niri file still named the variable, so
            // every check passed while the desktop drew stock noctalia.
            // Nothing on that machine was readable as wrong except the
            // process itself, so the process is what this asks. The
            // kuma-shell needs less of an environ — its defaults are
            // compiled in — but what its unit states must reach it, or
            // the cursor over the bar and the lock screen is the
            // compositor's default.
            if let Some(missing) = shell_env_missing() {
                report(
                    Grade::Fail,
                    "shell",
                    format!(
                        "The desktop shell is running without {missing}, so it shows the \
                         default cursor instead of this system's"
                    ),
                    Some(Action::new(
                        "read",
                        "systemctl --user cat kuma-shell.service",
                        "shows the shell's service file, which has to set the variable \
                         itself; niri's settings don't reach it",
                    )),
                );
                return;
            }
            report(
                Grade::Ok,
                "shell",
                "The desktop shell is running, and restarts if it crashes".into(),
                None,
            );
            // Supervised and configured is still not locking.
            //
            // Every niri image kuma ever built set an idle lock at 15
            // minutes and screen-off at 16, and no machine ever armed
            // either: noctalia wanted each behavior to name an `action`
            // and kuma gave it only a timeout, so both were dropped at
            // startup, invisibly. Those numbers are the shell's
            // defaults now, and they are configurable — 44.4.0 put the
            // [idle] keys in ~/.config/kuma-shell/config.toml, and the
            // settings panel edits them live. Doctor reads the same
            // file, so the text says what this machine does rather
            // than what shells do, and a deliberately disabled lock is
            // named as a choice instead of failed as a bug.
            let disabled = shell_idle_lock() == Some(0);
            match shell_idle_broken() {
                Some(Some(line)) if !disabled => report(
                    Grade::Fail,
                    "idle lock",
                    format!(
                        "The screen won't lock when you're away: the shell's idle watcher \
                         stopped (its log says \"{line}\")"
                    ),
                    Some(Action::new(
                        "read",
                        "journalctl --user -b -u kuma-shell.service | grep -i idle",
                        "shows why it stopped. The timeouts are in Settings, or the [idle] \
                         keys in ~/.config/kuma-shell/config.toml",
                    )),
                ),
                Some(Some(line)) => report(
                    Grade::Ok,
                    "idle lock",
                    format!(
                        "Locking when you're away is turned off in your settings, so the \
                         idle watcher stopping (\"{line}\") changes nothing"
                    ),
                    None,
                ),
                Some(None) if disabled => report(
                    Grade::Ok,
                    "idle lock",
                    "Locking when you're away is turned off in your settings \
                     ([idle] lock_timeout = 0)"
                        .into(),
                    None,
                ),
                Some(None) => {
                    let after = human_secs(shell_idle_lock().unwrap_or(15 * 60));
                    report(
                        Grade::Ok,
                        "idle lock",
                        format!(
                            "The screen locks after {after} away, turns off a minute later, \
                             and locks before sleep"
                        ),
                        None,
                    )
                }
                None => report(
                    Grade::Warn,
                    "idle lock",
                    "Couldn't read the shell's log, so it's unknown whether the screen \
                     locks when you're away"
                        .into(),
                    None,
                ),
            }
        }
        Ok(state) => report(
            Grade::Fail,
            "shell",
            format!(
                "The desktop shell isn't running ({}), so the screen can't lock: not when \
                 you're away, not from the shortcut and not before sleep",
                state.trim()
            ),
            Some(Action::new(
                "start",
                "systemctl --user start kuma-shell.service",
                "starts the shell, and the screen lock with it",
            )),
        ),
        Err(_) => report(
            Grade::Warn,
            "shell",
            "Couldn't ask systemd about the desktop shell".into(),
            None,
        ),
    }
}

/// A backup fails quietly in more ways than a snapshot does. The unit
/// exits 0 on a machine with no credential, no snapshot and no
/// repository, all three deliberately, so "last run succeeded" is true
/// of a machine that has never copied a byte. The timer being active is
/// true of a machine whose repository has been unreachable for a month.
/// Neither is answerable from `Result=`, which is why the converger
/// stamps only on a run that actually copied something, and why this
/// grades the stamp rather than the unit.
fn check_backup(
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
    baked: Option<&Config>,
) {
    let Some(config) = baked else {
        // check_snapshots already named an unreadable baked declaration;
        // saying it twice in one report is noise.
        return;
    };
    if !config.backup.enable {
        return;
    }

    // What it covers, on every run and before any grade. This is the
    // whole reason `network_connections` defaults off rather than being
    // absent: an omission you read on an ordinary day is a choice, and
    // one you discover during a restore is a trap.
    let carries = if config.backup.network_connections {
        ", including your network connections"
    } else {
        ", but not your network connections, so you'd retype Wi-Fi passwords after a restore"
    };
    report(
        Grade::Ok,
        "backup",
        format!("Backups cover {}{carries}", config.snapshots.target),
        None,
    );

    // The declaration names a credential; this machine either has it or
    // has not been finished being set up. Naming it is what makes that
    // answerable at all: an unnamed credential could only fail inside
    // the unit at whatever hour the timer fires.
    // The verb's own answer rather than a second copy of the same format
    // string: doctor naming a path `kuma backup` does not would send
    // somebody to provision a file nothing ever reads.
    let secret = crate::backup::secret_path(config);
    // Existence is not the promise. SECURITY.md says "mode 0600, owned
    // by root", and kuma prints the command that makes it so, but the
    // operator creates this file by hand and a plain `>` redirect leaves
    // it 0644. That is a repository password readable by every local
    // account, permanently, on a machine reporting itself healthy. A
    // promise a stranger relies on is one doctor has to grade.
    if let Ok(meta) = std::fs::metadata(&secret) {
        use std::os::unix::fs::MetadataExt;
        let mode = meta.mode() & 0o777;
        if mode & 0o077 != 0 || meta.uid() != 0 {
            let fix = Action::new(
                "restrict",
                format!("sudo chown root:root {secret} && sudo chmod 600 {secret}"),
                "makes it readable by root only",
            );
            report(
                Grade::Fail,
                "backup",
                format!(
                    "Other accounts on this computer can read your backup password in \
                     {secret} (mode {mode:04o}, owned by uid {})",
                    meta.uid()
                ),
                Some(fix),
            );
        }
    }
    // A value the readers disagree about, named before the night the
    // timer needs it rather than after. Only when the file is readable:
    // it is 0600 root by design, so an ordinary `kuma doctor` cannot see
    // it and says nothing rather than guessing. A root-run doctor can,
    // and `kuma backup` refuses outright, which is the enforcing path.
    if let Ok(text) = std::fs::read_to_string(&secret) {
        let ambiguous = crate::backup::ambiguous_values(&text);
        if !ambiguous.is_empty() {
            report(
                Grade::Fail,
                "backup",
                format!(
                    "{secret} sets {} in a way kuma backup, the backup timer and a first-boot \
                     restore would each read differently, so they may not use the same password",
                    and_list(&ambiguous)
                ),
                Some(Action::new(
                    "rewrite",
                    format!("sudoedit {secret}"),
                    "write the value as plain text. A backup made before kumaOS 0.17 needs \
                     `restic passwd` first, because it used the expanded value",
                )),
            );
        }
    }
    if !Path::new(&secret).exists() {
        let fix = Action::new(
            "provision",
            crate::backup::provision_command(&secret),
            "creates the file; then put your backup's keys in it",
        );
        report(
            Grade::Warn,
            "backup",
            format!("Nothing is being backed up: there's no backup password at {secret} yet"),
            Some(fix),
        );
        return;
    }

    let facts = unit_facts(&["kuma-backup.timer", "kuma-backup.service"]);
    match facts.get("kuma-backup.timer") {
        Some(fact) if fact.active == "active" => report(
            Grade::Ok,
            "backup",
            format!("Backups run {}", schedule_words(&config.backup.interval)),
            None,
        ),
        Some(_) => {
            let fix = Action::new(
                "start",
                "sudo systemctl start kuma-backup.timer",
                "turns scheduled backups back on",
            );
            report(Grade::Fail, "backup", "Scheduled backups are off".into(), Some(fix));
        }
        None => report(
            Grade::Warn,
            "backup",
            "Couldn't tell whether scheduled backups are on".into(),
            None,
        ),
    }

    if let Some(fact) = facts.get("kuma-backup.service") {
        if !fact.result.is_empty() && fact.result != "success" {
            let detail = match last_run_reason(&fact.invocation) {
                Some(reason) => format!("The last backup failed: {reason}"),
                None => "The last backup failed".to_string(),
            };
            let fix = Action::new(
                "logs",
                "journalctl -u kuma-backup.service -n 50",
                "shows what the last backup said",
            );
            report(Grade::Fail, "backup", detail, Some(fix));
        }
    }

    // The stamp, which is the only surface that can tell a machine
    // copying nightly from one that has quietly stopped.
    let stamp =
        std::fs::read_to_string(crate::backup::STAMP).ok().as_deref().and_then(backup_stamp);
    let stale_after = backup_stale_after_days(&config.backup.interval);
    match (stamp, now_epoch()) {
        (Some(then), Some(now)) => {
            let days = whole_days_between(then, now);
            if days >= stale_after {
                let fix = Action::new(
                    "logs",
                    "journalctl -u kuma-backup.service -n 50",
                    "shows what's going wrong",
                );
                report(
                    Grade::Warn,
                    "backup",
                    format!(
                        "The last backup finished {days} days ago, even though backups are \
                         scheduled, so something is stopping them"
                    ),
                    Some(fix),
                );
            } else {
                let when = match days {
                    0 => "today".to_string(),
                    1 => "yesterday".to_string(),
                    n => format!("{n} days ago"),
                };
                report(Grade::Ok, "backup", format!("The last backup finished {when}"), None);
            }
        }
        (None, _) => {
            let fix = Action::new(
                "seed",
                "sudo kuma backup --init",
                "makes the first backup; best done while plugged in",
            );
            report(
                Grade::Warn,
                "backup",
                "No backup has finished on this computer yet".into(),
                Some(fix),
            );
        }
        // No clock is not a backup problem, and grading one on it would
        // be reporting on the RTC.
        (Some(_), None) => {}
    }
}

/// Snapshots fail quietly by design, and correctly so: the script
/// degrades rather than erroring when the target isn't btrfs, and the
/// timer is Persistent with a jittered delay, so nothing complains on a
/// machine taking no snapshots at all. Both choices are right for the
/// machine and wrong for the person, who otherwise learns on the one day
/// they wanted a file back. This is the check that asks out loud.
fn check_snapshots(
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
    baked: Option<&Config>,
) {
    let config = match baked {
        Some(config) => config,
        // The build validated this file before baking it in, so a copy
        // that won't load is worth naming even though this check can't
        // say more than that.
        None => {
            report(
                Grade::Warn,
                "snapshots",
                format!("Couldn't read this system's kuma.toml ({BAKED_CONFIG}), so snapshots weren't checked"),
                None,
            );
            return;
        }
    };
    // A declaration that never asked for snapshots is not unhealthy for
    // not having any, and saying so on every run would train people to
    // read past it.
    if !config.snapshots.enable {
        return;
    }

    // Ask the filesystem first: on a target that can't snapshot, the
    // timer being active is true and beside the point.
    let target = &config.snapshots.target;
    let fstype = host_output(&["findmnt", "-no", "FSTYPE", "-T", target]).unwrap_or_default();
    let fstype = fstype.trim();
    if !fstype.is_empty() && fstype != "btrfs" {
        report(
            Grade::Fail,
            "snapshots",
            format!("Snapshots can't work here: {target} is on {fstype}, and they need btrfs"),
            // No action, for the same reason as the sibling below, and
            // said out loud here because it was not. The cure is an edit
            // to the declaration ([snapshots].target, or enable = false)
            // followed by a rebuild, and doctor reads the declaration the
            // image baked rather than the one somebody edits, so it
            // cannot name that file without guessing at a path that may
            // not be on this machine at all.
            None,
        );
        return;
    }

    // btrfs is necessary and not sufficient. A snapshot is taken of a
    // subvolume, and on a machine installed before kuma made one of
    // /var/home, the target is an ordinary directory inside the
    // deployment's /var. The snapshot script exits 0 on it, so the unit
    // succeeds, the timer is active, the store stays empty, and every
    // line here reads healthy while nothing will ever be taken.
    //
    // Unfixable from here: converting a directory that holds home
    // directories into a subvolume means moving them, which is not
    // something a health check should offer to do while people are
    // logged in. Saying so is the whole of the job.
    if let Some(false) =
        host_output(&["stat", "-c", "%i", target]).ok().as_deref().and_then(subvolume_root)
    {
        report(
            Grade::Fail,
            "snapshots",
            format!(
                "Snapshots aren't being taken: {target} is a plain folder, not a btrfs \
                 subvolume, so each scheduled snapshot does nothing"
            ),
            None,
        );
        return;
    }

    let facts = unit_facts(&["kuma-snapshot.timer", "kuma-snapshot.service"]);
    match facts.get("kuma-snapshot.timer") {
        Some(fact) if fact.active == "active" => report(
            Grade::Ok,
            "snapshots",
            format!("Snapshots are taken {}", schedule_words(&config.snapshots.interval)),
            None,
        ),
        Some(_) => {
            let fix = Action::new(
                "start",
                "sudo systemctl start kuma-snapshot.timer",
                "turns scheduled snapshots back on",
            );
            report(Grade::Fail, "snapshots", "Scheduled snapshots are off".into(), Some(fix));
        }
        None => report(
            Grade::Warn,
            "snapshots",
            "Couldn't tell whether scheduled snapshots are on".into(),
            None,
        ),
    }

    if let Some(fact) = facts.get("kuma-snapshot.service") {
        if !fact.result.is_empty() && fact.result != "success" {
            let fix = Action::new(
                "inspect",
                "systemctl status kuma-snapshot.service",
                "shows why it failed",
            );
            report(
                Grade::Fail,
                "snapshots",
                format!("The last snapshot failed ({})", fact.result),
                Some(fix),
            );
        }
    }

    // The store is the only evidence the whole chain ran. A unit can be
    // active and successful and still have written nothing.
    let (store, count) = snapshot::store_state(config);
    if count == 0 {
        // Warn, not fail: between switching to a declaration that asks
        // for snapshots and the timer's first tick, empty is the correct
        // state rather than a broken one.
        let fix = Action::new(
            "snapshot",
            "sudo systemctl start kuma-snapshot.service",
            "takes the first one now instead of waiting",
        );
        report(
            Grade::Warn,
            "snapshots",
            format!("No snapshots have been taken yet in {}", store.display()),
            Some(fix),
        );
    } else {
        report(
            Grade::Ok,
            "snapshots",
            format!(
                "{} saved in {}",
                counted(count, "snapshot is", "snapshots are"),
                store.display()
            ),
            None,
        );
    }
}

/// What a machine has done to a file its own image ships.
#[derive(PartialEq, Debug)]
enum EtcState {
    /// Not in /usr/etc: this image doesn't ship it, so there is nothing
    /// to shadow.
    NotShipped,
    Matches,
    /// Edited locally. ostree carries the difference between /etc and
    /// /usr/etc forward onto every future deployment, so this copy wins
    /// over the image's, permanently and silently.
    Shadowed,
    /// Deleted locally, which carries forward the same way: the image's
    /// file stays gone across updates.
    Removed,
}

fn classify_etc(image: Option<&[u8]>, live: Option<&[u8]>) -> EtcState {
    match (image, live) {
        (None, _) => EtcState::NotShipped,
        (Some(_), None) => EtcState::Removed,
        (Some(from_image), Some(on_disk)) if from_image == on_disk => EtcState::Matches,
        _ => EtcState::Shadowed,
    }
}

struct EtcScan {
    /// Paths the image actually ships, which is what a percentage or a
    /// count should be taken over.
    owned: usize,
    shadowed: Vec<String>,
    removed: Vec<String>,
}

/// Compare each owned path under two roots. `paths` are absolute
/// (`/etc/greetd/config.toml`), so both roots get the same relative tail.
fn scan_etc(paths: &[String], image_root: &Path, live_root: &Path) -> EtcScan {
    let mut scan = EtcScan { owned: 0, shadowed: Vec::new(), removed: Vec::new() };
    for path in paths {
        let tail = path.trim_start_matches('/');
        let from_image = std::fs::read(image_root.join(tail)).ok();
        if from_image.is_none() {
            continue;
        }
        scan.owned += 1;
        let on_disk = std::fs::read(live_root.join(tail)).ok();
        match classify_etc(from_image.as_deref(), on_disk.as_deref()) {
            EtcState::Shadowed => scan.shadowed.push(path.clone()),
            EtcState::Removed => scan.removed.push(path.clone()),
            EtcState::Matches | EtcState::NotShipped => {}
        }
    }
    scan
}

/// /etc drift: is anything the image ships being overridden locally?
///
/// This is the general form of a trap that cost real time here. A var was
/// added to /etc/environment by hand to fix a display bug, later baked
/// into the image properly, and the hand-edited copy went on winning: the
/// declared version could never be tested, and nothing anywhere said so.
/// ostree's /etc merge is the mechanism, and it is working as designed;
/// what's missing is anyone telling you it happened.
///
/// Two design choices worth keeping. It compares /etc against /usr/etc
/// directly instead of shelling out to `ostree admin config-diff`, which
/// needs root: a health check that prompts for a password is a health
/// check people stop running, and /usr/etc is world-readable. And it only
/// looks at paths kuma's own image writes, computed from the machine's
/// baked declaration, because config-diff on a real system reports dozens
/// of legitimately-local files (machine-id, fstab, ssh host keys) and a
/// check that cries wolf teaches you to ignore it.
fn check_etc_drift(
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
    baked: Option<&Config>,
) {
    // The machine's own declaration says what its image owns. Passed
    // in read-once (check_snapshots names it when it will not load).
    let Some(config) = baked else {
        return;
    };
    // "/usr" and "/" in production; parameterized so the states this
    // check exists to catch can be exercised against a temp tree instead
    // of only ever running the everything-is-fine branch.
    let scan =
        scan_etc(&crate::containerfile::etc_paths(config), Path::new("/usr"), Path::new("/"));
    let EtcScan { owned, shadowed, removed } = scan;
    if owned == 0 {
        return;
    }
    // Restoring the image's copy is `cp`, not `rm`: a deletion is itself
    // a local modification and carries forward as one, so removing the
    // file would keep it removed rather than let the image's version back.
    let restore = |path: &str| {
        Action::new(
            "restore",
            format!("sudo cp /usr{path} {path}"),
            "puts this system's copy back, so future updates reach it",
        )
    };
    if !shadowed.is_empty() {
        report(
            Grade::Warn,
            "etc",
            // No capture edge here, deliberately, and the message says so
            // rather than leaving the asymmetry with `kuma diff` looking
            // like an oversight. Package drift is a fork because a package
            // is your choice; /etc content is kuma's curation, so an edit
            // worth keeping belongs in the image rather than in your
            // declaration. That is how the COSMIC scanout vars got fixed.
            format!(
                "Settings files in /etc were changed on this computer, so updates to them never apply: {}. kuma capture can't keep these; a change worth keeping belongs in the system image",
                shadowed.join(", ")
            ),
            Some(restore(&shadowed[0])),
        );
    }
    if !removed.is_empty() {
        report(
            Grade::Warn,
            "etc",
            format!(
                "Settings files in /etc were deleted on this computer, and stay deleted through updates: {}",
                removed.join(", ")
            ),
            Some(restore(&removed[0])),
        );
    }
    if shadowed.is_empty() && removed.is_empty() {
        report(
            Grade::Ok,
            "etc",
            format!("None of the {owned} settings files kumaOS manages in /etc have been changed"),
            None,
        );
    }
}

/// Whether a PAM file has all three faillock lines: the check, the
/// count, and the reset after a sign-in.
fn has_faillock(text: &str) -> bool {
    let has = |kind: &str, option: Option<&str>| {
        text.lines().any(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            words.first() == Some(&kind)
                && words.contains(&"pam_faillock.so")
                && option.is_none_or(|option| words.contains(&option))
        })
    };
    has("auth", Some("preauth")) && has("auth", Some("authfail")) && has("account", None)
}

/// The shared PAM files where the image limits wrong passwords and this
/// machine may not. None if the image limits neither.
///
/// The image's copies are read from authselect's own folder. The ones in
/// pam.d are links to /etc/authselect, so under /usr/etc they would lead
/// back to this machine's files.
fn faillock_gaps(image_root: &Path, live_root: &Path) -> Option<Vec<&'static str>> {
    let limited: Vec<&str> = ["system-auth", "password-auth"]
        .into_iter()
        .filter(|name| {
            std::fs::read_to_string(image_root.join("etc/authselect").join(name))
                .is_ok_and(|text| has_faillock(&text))
        })
        .collect();
    if limited.is_empty() {
        return None;
    }
    Some(
        limited
            .into_iter()
            .filter(|name| {
                !std::fs::read_to_string(live_root.join("etc/pam.d").join(name))
                    .is_ok_and(|text| has_faillock(&text))
            })
            .collect(),
    )
}

/// Sign-in settings changed on this machine stay through updates, so it
/// can miss the limit on wrong passwords that every image has.
///
/// It only warns. Someone may have turned the limit off on purpose. It
/// offers no command either: with authselect's fingerprint feature on,
/// turning faillock on also counts failed touches.
fn check_faillock(
    image_root: &Path,
    live_root: &Path,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    let Some(gaps) = faillock_gaps(image_root, live_root) else { return };
    if gaps.is_empty() {
        report(
            Grade::Ok,
            "faillock",
            "Too many wrong passwords in a row lock the account for a while".into(),
            None,
        );
        return;
    }
    let files: Vec<String> = gaps.iter().map(|name| format!("/etc/pam.d/{name}")).collect();
    report(
        Grade::Warn,
        "faillock",
        format!(
            "Wrong passwords may not be limited: {} has no limit. This computer's sign-in \
             settings were changed from the system's, and updates keep them. system-auth \
             covers sudo, text logins and password prompts; password-auth covers SSH and \
             the lock screen. kuma hasn't changed anything",
            files.join(" or ")
        ),
        None,
    );
}

/// The keymap's layers against each other: the stanza file the session
/// includes and the greeter's wrapper appends, the TTYs' vconsole.conf,
/// and the layout the image baked into its initramfs — the LUKS
/// passphrase prompt's, and the one layer no runtime verb can move. The
/// common drift is exactly the quiet one: `kuma keymap apply` moved the
/// runtime layers, nothing recomposed, and the prompt kept speaking the
/// old layout. Warn, not Fail: every layer works, they just disagree.
/// A mime default is a promise about a desktop entry, and convergence
/// is one of the things that can take the entry away: a flatpak the
/// machine's declaration converges away (or a store uninstall) removes
/// the exported `.desktop`, and the default silently points at nothing
/// — clicks on that mime type fall back to a chooser the user never
/// chose. The edge is cheap to check and invisible to feel: both
/// mimeapps files the spec names, every standard entry directory, and
/// the first handler of each default, which is the only one consulted.
fn check_mime_defaults(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let home = crate::state::primary_home();
    let mut files: Vec<std::path::PathBuf> = vec!["/etc/xdg/mimeapps.list".into()];
    if let Some(home) = &home {
        files.push(home.join(".config/mimeapps.list"));
    }
    // The directories a desktop entry may resolve in: the image's own,
    // flatpak's two exports, and the account's private additions.
    let mut dirs: Vec<std::path::PathBuf> = [
        "/usr/share/applications",
        "/usr/local/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect();
    if let Some(home) = &home {
        dirs.push(home.join(".local/share/applications"));
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }

    let texts: Vec<(&str, String)> = files
        .iter()
        .zip([BAKED_DEFAULTS, OWN_DEFAULTS])
        .filter_map(|(path, shown)| Some((shown, std::fs::read_to_string(path).ok()?)))
        .collect();
    let resolves = |handler: &str| -> bool {
        handler.contains('/') || dirs.iter().any(|dir| dir.join(handler).exists())
    };
    let (total, missing) = missing_defaults(&texts, resolves);
    if total == 0 {
        return;
    }
    if missing.is_empty() {
        report(
            Grade::Ok,
            "defaults",
            if total == 1 {
                "Your 1 default app is installed".to_string()
            } else {
                format!("All {total} default apps are installed")
            },
            None,
        );
        return;
    }
    let named: Vec<String> = missing
        .iter()
        .map(|(mime, handler, src, _)| format!("{} → {} ({})", plain(mime), plain(handler), src))
        .collect();
    // The prune Action exists only where a delete is exactly the fix:
    // every dead default in the user's OWN file, no alternates on any
    // line (dropping the line then takes nothing alive with it), and
    // each line a whole-line delete can name. Anything else — /etc's
    // baked pin, a line with a live second handler — stays advice: an
    // approximate command is not a fix, and the attribution above now
    // says which file to open.
    //
    // The command single-quotes every expression: the BRE's `;` is a
    // shell separator unquoted, and the fields — though stripped of
    // control characters and BRE-escaped — are still file text, so
    // shell metacharacters in it must arrive at sed as data, not as
    // command structure. sed_bre escapes BRE, not shell.
    let prunable = missing.iter().all(|(mime, handler, src, alternates)| {
        !alternates
            && src.starts_with('~')
            && !mime.is_empty()
            && !handler.is_empty()
            && !mime.contains('\'')
            && !handler.contains('\'')
    });
    let action = prunable.then(|| {
        let lines: Vec<(String, String)> =
            missing.iter().map(|(mime, handler, _, _)| (mime.clone(), handler.clone())).collect();
        Action::new(
            "prune",
            prune_command(&lines, home.as_deref()),
            "removes these defaults, so the desktop can choose an installed app",
        )
    });
    report(
        Grade::Warn,
        "defaults",
        format!(
            "Some default apps aren't installed. Choose others in your desktop's settings, or \
             add the apps to kuma.toml again: {}",
            named.join(", ")
        ),
        action,
    );
}

const BAKED_DEFAULTS: &str = "/etc/xdg/mimeapps.list";
const OWN_DEFAULTS: &str = "~/.config/mimeapps.list";

/// One default: its type, its first handler, the file it is in, and
/// whether its line names more handlers.
type MimeDefault = (String, String, String, bool);

/// How many defaults count, and the ones nothing installed answers.
///
/// [Default Applications] entries only: `mime=handler.desktop`, the
/// first handler of a list being the default. Added Associations are
/// candidates, not answers, and nothing here grades them. The source is
/// kept because the two files have different owners (the image bakes
/// /etc's, the user wrote ~/.config's), and the alternates because a
/// prune that drops a whole line must not take a live second handler
/// with the dead first.
///
/// The person's own choice outranks the image's, so a type they gave to
/// an app that is installed is answered, whatever the image says.
fn missing_defaults(
    texts: &[(&str, String)],
    resolves: impl Fn(&str) -> bool,
) -> (usize, Vec<MimeDefault>) {
    let mut defaults: Vec<(MimeDefault, bool)> = Vec::new();
    let mut chosen: std::collections::HashSet<String> = Default::default();
    for (shown, text) in texts {
        let mut in_defaults = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_defaults = line == "[Default Applications]";
                continue;
            }
            if !in_defaults || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((mime, handlers)) = line.split_once('=') else { continue };
            let handlers: Vec<&str> =
                handlers.split(';').map(str::trim).filter(|h| !h.is_empty()).collect();
            let Some(handler) = handlers.first() else { continue };
            // plain() at the door: every later surface — the report's
            // named list, the prune Action's sed pattern, the terminal
            // it prints in — derives from these strings, and a
            // mimeapps.list is user-writable. Control characters are
            // stripped once, here, the same rule every other
            // user-sourced report string lives by.
            let mime = plain(mime.trim());
            let answered = handlers.iter().any(|h| resolves(&plain(h)));
            if *shown == OWN_DEFAULTS && answered {
                chosen.insert(mime.clone());
            }
            defaults
                .push(((mime, plain(handler), shown.to_string(), handlers.len() > 1), answered));
        }
    }
    defaults.retain(|((mime, _, src, _), _)| src != BAKED_DEFAULTS || !chosen.contains(mime));
    let total = defaults.len();
    // A line is answered when any app it names is installed: the first
    // one installed wins, which is how the image's browser line works
    // whichever browser a machine has.
    let missing = defaults.into_iter().filter(|(_, answered)| !answered).map(|(d, _)| d).collect();
    (total, missing)
}

/// Escape a string for a BRE used as a `\#…#` sed address: every
/// character that could widen the match beyond the literal line. The
/// suggested command deletes lines from a user file; a pattern that
/// could match more than the dead entry has no place in a fix.
/// The prune Action's command, built and quoted as one pure step so
/// the test can hold its shape: every `-e` expression single-quoted —
/// the BRE's `;` is a shell command separator unquoted, and the first
/// draft's bare pattern made the suggested command fail on EVERY
/// input (`sed: no input files`, then the shell trying `\?$#d` as a
/// second command) — and the target an absolute path, because doctor
/// runs under sudo and a pasted `~` expands to root's home, where the
/// file does not exist.
fn prune_command(lines: &[(String, String)], home: Option<&std::path::Path>) -> String {
    let drops: Vec<String> = lines
        .iter()
        .map(|(mime, handler)| format!(r"'\#^{}={};\?$#d'", sed_bre(mime), sed_bre(handler)))
        .collect();
    // The fallback spells ~ because a tilde inside quotes does not
    // expand — the single-quoted absolute path is quoted (with any
    // embedded single quote escaped), the tilde fallback is left bare
    // for the shell to expand.
    let target = home
        .map(|h| {
            format!(
                "'{}'",
                h.join(".config/mimeapps.list").display().to_string().replace('\'', r"'\''")
            )
        })
        .unwrap_or_else(|| "~/.config/mimeapps.list".to_string());
    format!("sed -i -e {} {}", drops.join(" -e "), target)
}

fn sed_bre(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // `+` and `?` stay BARE on purpose: in a GNU BRE they are the
        // quantifiers (\+, \?) and the bare characters are literal —
        // escaping them would turn a mime type's `+json` into a
        // quantifier and break the match the pattern exists for.
        if matches!(c, '\\' | '.' | '*' | '[' | ']' | '^' | '$' | '#') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The Flatpak stores besides Flathub this machine needs: every store
/// the system was built with, and Orchard when an app in `list` comes
/// from it.
fn needed_remotes(
    built: &std::collections::BTreeMap<String, String>,
    list: &[String],
) -> std::collections::BTreeSet<String> {
    let mut needed: std::collections::BTreeSet<String> = built.keys().cloned().collect();
    let orchard = crate::config::ORCHARD;
    if list.iter().any(|entry| crate::config::flatpak_remote(entry) == Some(orchard)) {
        needed.insert(orchard.to_string());
    }
    needed
}

#[cfg(test)]
mod mime_tests {
    use super::*;

    /// Choosing another app is what the warning says to do, so doing it
    /// has to end the warning. Any app, and only for its own type.
    #[test]
    fn a_working_choice_answers_a_missing_default() {
        let baked = "[Default Applications]\naudio/mpeg=gone.desktop\ntext/html=gone2.desktop\n";
        let missing = |own: &str| {
            let texts = [(BAKED_DEFAULTS, baked.to_string()), (OWN_DEFAULTS, own.to_string())];
            let (total, missing) = missing_defaults(&texts, |h| h == "here.desktop");
            let named: Vec<String> =
                missing.iter().map(|(mime, app, _, _)| format!("{mime}={app}")).collect();
            (total, named.join(" "))
        };
        assert_eq!(missing(""), (2, "audio/mpeg=gone.desktop text/html=gone2.desktop".into()));
        let own = |line: &str| format!("[Default Applications]\n{line}\n");
        assert_eq!(missing(&own("audio/mpeg=here.desktop")), (2, "text/html=gone2.desktop".into()));
        // A choice that is itself missing answers nothing.
        assert_eq!(missing(&own("audio/mpeg=lost.desktop")).1.matches("audio/mpeg").count(), 2);
        // An added association is not a choice.
        assert_eq!(missing("[Added Associations]\naudio/mpeg=here.desktop\n").1, missing("").1);
    }

    /// The browser line names three browsers, and any one installed
    /// answers it: a machine installed with Firefox has no Zen (#176).
    #[test]
    fn any_app_on_a_line_answers_it() {
        let baked = "[Default Applications]\ntext/html=gone.desktop;here.desktop;\n".to_string();
        let texts = [(BAKED_DEFAULTS, baked)];
        let (total, missing) = missing_defaults(&texts, |h| h == "here.desktop");
        assert_eq!((total, missing.len()), (1, 0));
        let (_, missing) = missing_defaults(&texts, |_| false);
        assert_eq!(missing.len(), 1);
    }

    #[test]
    fn the_prune_pattern_matches_only_the_literal_line() {
        // A mime type's dots are literal dots, not the BRE's any-char:
        // text/plain and textXplain are different lines, and a suggested
        // delete that could take the wrong one is not a fix.
        assert_eq!(sed_bre("text/plain"), "text/plain");
        assert_eq!(sed_bre("org.gnome.Nautilus.desktop"), r"org\.gnome\.Nautilus\.desktop");
        // The GNU BRE subtlety the escaper exists to navigate: `+` and
        // `?` are the quantifiers ONLY when escaped — application/vnd.api+json
        // must ride bare, or the pattern matches something else entirely.
        assert_eq!(sed_bre("application/vnd.api+json"), r"application/vnd\.api+json");
        assert_eq!(sed_bre("a+b?c"), "a+b?c");
        // The delimiter itself cannot survive unescaped — the address is
        // a \#…# form, and a raw # in the pattern ends it early.
        assert_eq!(sed_bre("we#ird"), r"we\#ird");
    }

    #[test]
    fn the_prune_command_survives_the_shell() {
        // The command is DESIGNED to be pasted into a root terminal, so
        // its shape is a correctness question, not style: the `;` in
        // the BRE pattern is a shell command separator unquoted — the
        // first draft printed the pattern bare and the command failed
        // on every input (`sed: no input files`, then the shell trying
        // `\?$#d` as a second command).
        let cmd = prune_command(
            &[("text/plain".into(), "org.gnome.Nautilus.desktop".into())],
            Some(std::path::Path::new("/var/home/myuser")),
        );
        assert_eq!(
            cmd,
            "sed -i -e '\\#^text/plain=org\\.gnome\\.Nautilus\\.desktop;\\?$#d' \
             '/var/home/myuser/.config/mimeapps.list'"
        );
        // Two dead lines ride as two -e expressions, one command. The
        // fallback target rides bare: a tilde inside quotes does not
        // expand, and ~ is the whole point of the fallback.
        let two = prune_command(
            &[("text/plain".into(), "a.desktop".into()), ("image/png".into(), "b.desktop".into())],
            None,
        );
        assert_eq!(
            two,
            "sed -i -e '\\#^text/plain=a\\.desktop;\\?$#d' \
             -e '\\#^image/png=b\\.desktop;\\?$#d' ~/.config/mimeapps.list"
        );
        // The escape-injection facet: the fields are FILE TEXT from a
        // user-writable file. Control characters left at plain(), BRE
        // metacharacters at sed_bre, and shell structure at the single
        // quotes — a backtick or `$(...)` in a mime type arrives at
        // sed as data. The one character that could break OUT of the
        // quotes, a single quote, never reaches the builder: the
        // prunable gate refuses the Action for any field carrying one,
        // and that line stays advice.
        let hostile =
            prune_command(&[("application/x-`id`.type".into(), "a$(reboot).desktop".into())], None);
        assert!(hostile.starts_with("sed -i -e '\\#^application/x-`id`"));
        assert!(hostile.ends_with("~/.config/mimeapps.list"));
        assert_eq!(hostile.matches('\'').count(), 2, "only the one -e quoting pair");
        // A home directory carrying a single quote escapes it instead of
        // breaking out of the single-quoted path.
        let quoted_home = prune_command(
            &[("text/plain".into(), "a.desktop".into())],
            Some(std::path::Path::new("/var/home/o'brien")),
        );
        assert!(
            quoted_home.ends_with(r"'/var/home/o'\''brien/.config/mimeapps.list'"),
            "embedded single quotes in home path are shell-escaped: {quoted_home}"
        );
    }
}

/// The dev install's lease, graded where the machine can read it.
/// Informational by design: a receipt on the machine is a developer's
/// own choice, doctor executes nothing, and the retirement belongs to
/// the upgrade path that ends the lease. What is graded is the gap
/// between the receipt's story and the machine: a binary the receipt
/// names that is gone, staged bytes the receipt did not record, and a
/// lease the image has already caught up to — the states where the
/// receipt says one thing and the machine another, which is the only
/// lie doctor exists to catch.
/// The known sibling names — the set `kuma build`'s staging gate
/// resolves beside the running kuma (kuma itself, the five kumaui
/// binaries, the nostr road's three). The dev-install check and the
/// cargo-bin sweep both patrol by these names.
const DEV_BINARY_NAMES: &[&str] = &[
    "kuma",
    "kuma-shell",
    "kuma-greeter",
    "kuma-files",
    "kuma-term",
    "kuma-monitor",
    "kuma-nostrd",
    "kuma-nostr",
    "nip46-relay",
];

/// The programs in ~/.local/bin that no receipt covers, by what they are.
#[derive(Debug, Default, PartialEq)]
struct HomeCopies {
    /// Byte-equal to the system's.
    current: Vec<String>,
    /// A kumaui build of the pinned commit. Local builds are never
    /// byte-equal to CI's, and `kuma build` needs them here, so this is
    /// the normal state of a machine that builds kumaui (#169).
    pinned: Vec<String>,
    /// Neither: stale, or of unknown origin.
    drifted: Vec<String>,
    /// The system has no such program.
    unshadowed: Vec<String>,
}

/// Sorts the copies by reading their bytes, never by running them:
/// doctor is root, and root executing a user-writable binary is root
/// consuming an opinion the refuse-foreign-opinion rule exists to
/// refuse.
fn home_copies(
    local: &std::path::Path,
    system: &std::path::Path,
    kumaui_sha: Option<&str>,
) -> HomeCopies {
    use crate::dev::sha256_file;
    let mut copies = HomeCopies::default();
    for name in DEV_BINARY_NAMES {
        let staged = local.join(name);
        if !staged.exists() {
            continue;
        }
        let list = match (sha256_file(&staged).ok(), sha256_file(&system.join(name)).ok()) {
            (Some(staged), Some(image)) if staged == image => &mut copies.current,
            (Some(_), Some(_)) => {
                let at_pin = crate::containerfile::KUMAUI_BINARIES.contains(name)
                    && kumaui_sha.is_some_and(|sha| {
                        read_program(&staged).is_ok_and(|bytes| bytes_stamped_with(&bytes, sha))
                    });
                if at_pin {
                    &mut copies.pinned
                } else {
                    &mut copies.drifted
                }
            }
            _ => &mut copies.unshadowed,
        };
        list.push((*name).into());
    }
    copies
}

/// A user's program, read by root: never through a link, never from a
/// pipe or device, and never more than any kumaui program needs (the
/// largest is about 40 MB).
fn read_program(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    const MOST: u64 = 512 * 1024 * 1024;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MOST {
        return Err(std::io::Error::other("not a program kuma reads"));
    }
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Whether a kumaui program's bytes carry the `(g<commit>)` stamp its
/// `--version` prints, and every stamp in them names `sha`. The stamp is
/// in the file as one piece, but the version beside it is not (measured
/// on kumaui 0.16.1 and 0.17.0), so only the commit is read. A stamp of
/// `(gunknown)` is not hex and doesn't count.
fn bytes_stamped_with(bytes: &[u8], sha: &str) -> bool {
    let mut found = false;
    for (at, _) in bytes.windows(2).enumerate().filter(|(_, w)| w == b"(g") {
        let rest = &bytes[at + 2..];
        let len = rest.iter().take_while(|b| b.is_ascii_hexdigit()).count();
        // git's short commits are 7 characters or more, a full one 40.
        if !(7..=40).contains(&len) || rest.get(len) != Some(&b')') {
            continue;
        }
        if !sha.as_bytes().starts_with(&rest[..len]) {
            return false;
        }
        found = true;
    }
    found
}

fn check_dev_install(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // Report text is terminal text, and doctor runs under sudo: the
    // strings below come from files a user-level process can write —
    // the receipt's names and versions, a mimeapps.list handler — and
    // a control character in one is a terminal escape arriving in
    // root's report. Everything user-controlled is stripped to plain
    // before it is formatted in; `plain` is the one place that rule
    // lives.
    let Some(receipt) = crate::dev::Receipt::read() else {
        // No receipt: the default, not an achievement — unless a home
        // binary shadows the image's anyway. A hand-staged copy is
        // the stale-sibling incident with no story attached: the
        // stamp gate cannot interrogate it, the lease cannot retire
        // it, and PATH prefers it over the image's binary.
        if let Some(home) = crate::state::primary_home() {
            // Shadowing is the dev-deploy mechanism, so presence alone
            // is not the problem, IDENTITY is.
            let pin = crate::containerfile::kumaui_pin();
            let HomeCopies { current, pinned, drifted, unshadowed } = home_copies(
                &home.join(".local/bin"),
                std::path::Path::new("/usr/bin"),
                pin.as_ref().map(|(sha, _)| sha.as_str()),
            );
            if !drifted.is_empty() {
                report(
                    Grade::Warn,
                    "dev install",
                    format!(
                        "These programs in ~/.local/bin are different from the system's, and \
                         can run instead of them: {}. Nothing records where they came from",
                        drifted.join(", ")
                    ),
                    Some(Action::new(
                        "dev install",
                        "kuma dev install",
                        "installs them again so there's a record; or delete them to use the \
                         system's",
                    )),
                );
            }
            if !unshadowed.is_empty() {
                report(
                    Grade::Warn,
                    "dev install",
                    format!(
                        "These programs in ~/.local/bin aren't part of the system: {}. If a \
                         later version includes them, these old copies would be used instead",
                        unshadowed.join(", ")
                    ),
                    Some(Action::new(
                        "dev install",
                        "kuma dev install",
                        "installs the ones you want so there's a record; delete the rest",
                    )),
                );
            }
            if drifted.is_empty() && unshadowed.is_empty() {
                let mut same = Vec::new();
                if !current.is_empty() {
                    same.push(format!("the same as the system's: {}", current.join(", ")));
                }
                if !pinned.is_empty() {
                    same.push(format!(
                        "built from the kumaUI commit this kuma uses: {}",
                        pinned.join(", ")
                    ));
                }
                if !same.is_empty() {
                    report(
                        Grade::Ok,
                        "dev install",
                        format!("These programs in ~/.local/bin are {}", same.join("; and ")),
                        None,
                    );
                }
            }
        }
        return;
    };
    // The staged binaries live beside the account that ran the install.
    let Some(home) = crate::state::primary_home() else {
        report(
            Grade::Warn,
            "dev install",
            format!(
                "The developer install record at {} lists {}, but the system's kuma.toml \
                 has no main account, so kuma can't find them",
                crate::dev::receipt_path().display(),
                counted(receipt.binaries.len(), "program", "programs")
            ),
            None,
        );
        return;
    };
    let missing: Vec<String> = receipt
        .binaries
        .iter()
        .filter(|b| !home.join(".local/bin").join(&b.name).exists())
        .map(|b| plain(&b.name))
        .collect();
    if !missing.is_empty() {
        report(
            Grade::Warn,
            "dev install",
            format!(
                "These programs are in the developer install record, but they're gone: {}",
                missing.join(", ")
            ),
            Some(Action::new(
                "dev retire",
                format!("rm {}", crate::dev::receipt_path().display()),
                "deletes the old record",
            )),
        );
        return;
    }
    // The bytes must still be the bytes the receipt vouched for: a
    // staged file replaced by hand is the receipt lying by proxy —
    // every stamp it recorded describes bytes that are no longer
    // there.
    let replaced: Vec<String> = receipt
        .binaries
        .iter()
        .filter(|b| {
            crate::dev::sha256_file(&home.join(".local/bin").join(&b.name))
                .map(|actual| actual != b.sha256)
                .unwrap_or(true)
        })
        .map(|b| plain(&b.name))
        .collect();
    if !replaced.is_empty() {
        report(
            Grade::Warn,
            "dev install",
            format!(
                "These programs have changed since kuma dev install copied them: {}",
                replaced.join(", ")
            ),
            Some(Action::new(
                "dev install",
                "kuma dev install",
                "installs them again; or delete them and the record yourself",
            )),
        );
        return;
    }
    if crate::dev::lapsed(&receipt) {
        let version = plain(receipt.version());
        report(
            Grade::Warn,
            "dev install",
            format!("This computer already runs {version}, so the developer install isn't needed"),
            Some(Action::new("upgrade", "kuma upgrade", "this also removes the developer install")),
        );
        return;
    }
    let commits: Vec<&str> = receipt.checkouts.iter().map(|c| c.commit.as_str()).collect();
    report(
        Grade::Ok,
        "dev install",
        format!(
            "{} from {} {} in use. They're removed once the system has version {}",
            counted(receipt.binaries.len(), "program", "programs"),
            if commits.len() == 1 { "commit" } else { "commits" },
            plain(&commits.join(", ")),
            plain(receipt.version())
        ),
        None,
    );
    // The override audit (fix shape 3, #77): a non-lapsed override
    // holds the arguments of the image install that wrote it, and
    // nothing re-reads them when the image's unit moves — the daemon
    // runs the stale relay set while the override's own words are the
    // only story any check reads. The audit diffs the override's
    // ExecStart arguments against the unit's current non-override
    // ones; either direction of drift is the same stale story, and
    // the re-run is the fix — install reads the unit's args fresh.
    // Unaskable is silent: the unit questions need a session bus, and
    // a check that could not be made is not a broken machine.
    if !receipt.binaries.iter().any(|b| b.name == "kuma-nostrd") {
        return;
    }
    let Ok(unit_args) = crate::dev::unit_execstart_args() else { return };
    let override_path = crate::dev::daemon_override();
    let override_text = match std::fs::read_to_string(&override_path) {
        Ok(text) => text,
        Err(_) => {
            // The receipt claims the daemon and retire removes the
            // override WITH the receipt, never one without the other —
            // so receipt-without-override is the adopt bail's
            // half-state (#83 lane 1): a busless session staged the
            // binaries, wrote the receipt, and could not adopt. The
            // daemon runs the image's binary under a receipt that
            // claims otherwise.
            report(
                Grade::Warn,
                "dev install",
                "The developer install includes the Nostr signer, but the system's copy is \
                 running instead"
                    .to_string(),
                Some(Action::new(
                    "dev install",
                    "kuma dev install",
                    "runs it again; do this while you're signed in to the desktop",
                )),
            );
            return;
        }
    };
    let override_args = match crate::dev::override_execstart_args(&override_text) {
        Some(args) => args,
        None => {
            // An override with no ExecStart line at all is a
            // truncated write or a hand edit — a FACT to grade, not
            // an empty answer to diff (an unwrap_or_default here
            // grades a corrupt override green on an arg-less unit,
            // lane 1 finding 3).
            report(
                Grade::Warn,
                "dev install",
                "The developer install's settings for the Nostr signer don't say what to run. \
                 The file may be damaged"
                    .to_string(),
                Some(Action::new("dev install", "kuma dev install", "replaces the settings file")),
            );
            return;
        }
    };
    if override_args != unit_args {
        report(
            Grade::Warn,
            "dev install",
            format!(
                "The developer install runs the Nostr signer with old options, which can include \
                 the wrong relays. It uses {}, and the system uses {}",
                if override_args.is_empty() {
                    "nothing".to_string()
                } else {
                    plain(&override_args)
                },
                if unit_args.is_empty() { "nothing".to_string() } else { plain(&unit_args) }
            ),
            Some(Action::new(
                "dev install",
                "kuma dev install",
                "installs it again with the system's options",
            )),
        );
    }
}

/// The relic sweep: kuma's own binary names in `~/.cargo/bin`. The
/// dev loop's roads are the image's `/usr/bin` and the receipted
/// staging area in `~/.local/bin`; `cargo install` is a road the
/// project retired, and its deposits are the one artifact NO other
/// check can see — the receipt does not know them, the staging gate
/// does not resolve them, and PATH resolves them ahead of the
/// image's binary the moment `~/.local/bin` is empty (found 2026-11-10:
/// a 45.0.0 relic impersonating the CLI for a whole reboot cycle,
/// prescribing a reboot the machine did not need). Presence is the
/// warn — a cargo build can never be the image's bytes, so there is
/// no identity question to ask first.
fn check_cargo_bin(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let Some(home) = crate::state::primary_home() else {
        return;
    };
    let relics: Vec<String> = DEV_BINARY_NAMES
        .iter()
        .filter(|n| home.join(".cargo/bin").join(n).exists())
        .map(|n| (*n).to_string())
        .collect();
    if relics.is_empty() {
        return;
    }
    let paths: Vec<String> = relics.iter().map(|n| format!("~/.cargo/bin/{n}")).collect();
    report(
        Grade::Warn,
        "cargo bin",
        format!(
            "Cargo installed these copies of kuma's programs: {}. They can be used instead of \
             the system's",
            plain(&paths.join(", "))
        ),
        Some(Action::new(
            "remove",
            format!("rm {}", paths.join(" ")),
            "deletes them, so the system's copies are used",
        )),
    );
}

/// Doctor's report strings are terminal bytes, and the ones sourced
/// from user-writable files — receipt fields, mime handlers — are
/// opinions about what to display, written by whatever process edited
/// the file. Control characters (ESC first among them: C0, DEL, and
/// the C1 range `char::is_control` names) are stripped; everything
/// else, UTF-8 included, passes — a fact a report needs is allowed to
/// have a name in any script.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn check_keymap(config_path: &Path, report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let layers = crate::keymap::Layers::read();
    let drifts = layers.drifts();
    if drifts.is_empty() {
        // Report the agreement rather than going silent: "which layer
        // answered" is otherwise indistinguishable from "the check
        // never ran".
        let named = layers.chosen.clone().or(layers.vconsole.clone()).or(layers.baked.clone());
        match named {
            Some(km) => report(
                Grade::Ok,
                "keymap",
                format!("The keyboard layout is {km:?} everywhere"),
                None,
            ),
            None => report(
                Grade::Ok,
                "keymap",
                "No keyboard layout is set, so the default is used everywhere".into(),
                None,
            ),
        }
        return;
    }
    for drift in &drifts {
        report(Grade::Warn, "keymap", drift.detail.clone(), Some(drift.action(config_path)));
    }
}

/// Typing Chinese, Japanese or Korean: the input methods this system was
/// built with have their engines installed, and Fcitx is running to use
/// them. Silent on an image that names none, and outside a desktop
/// session, where there's no Fcitx to ask about.
fn check_input_methods(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let built: Vec<String> = std::fs::read_to_string(crate::state::BAKED_CONFIG)
        .ok()
        .and_then(|text| toml::from_str::<crate::config::Config>(&text).ok())
        .map(|config| config.system.input_methods)
        .unwrap_or_default();
    if built.is_empty() || std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let missing: Vec<&str> = crate::config::INPUT_METHODS
        .iter()
        .filter(|im| built.iter().any(|b| b == im.name))
        .filter(|im| {
            !Path::new(&format!("/usr/share/fcitx5/inputmethod/{}.conf", im.engine)).exists()
        })
        .map(|im| im.name)
        .collect();
    if !missing.is_empty() {
        report(
            Grade::Fail,
            "input methods",
            format!(
                "This system was built to type {}, but the engine isn't installed",
                missing.join(" and ")
            ),
            Some(Action::new("update", "kuma update --yes", "builds the system again")),
        );
        return;
    }
    match host_output_any(&["systemctl", "--user", "is-active", "kuma-fcitx5.service"]) {
        Ok(state) if state.trim() == "active" => report(
            Grade::Ok,
            "input methods",
            format!("Fcitx is running, ready to type {}", built.join(", ")),
            None,
        ),
        _ => report(
            Grade::Warn,
            "input methods",
            format!("Fcitx isn't running, so you can't type {} right now", built.join(", ")),
            Some(Action::new(
                "start",
                "systemctl --user restart kuma-fcitx5.service",
                "starts it; `journalctl --user -u kuma-fcitx5` says why it stopped",
            )),
        ),
    }
}

/// Settings in kuma.toml that only a build brings, and that the running
/// system doesn't have yet: on a new machine, the language and typing the
/// installer was told (#175, #156). Quiet when there's no kuma.toml.
fn check_waiting(config_path: &Path, report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    if !config_path.exists() {
        return;
    }
    let list = crate::waiting::here(config_path);
    if list.is_empty() {
        report(Grade::Ok, "setup", "Nothing in kuma.toml is waiting for an update".into(), None);
        return;
    }
    report(
        Grade::Warn,
        "setup",
        format!(
            "Your kuma.toml asks for {}, which this system doesn't have yet. One update adds it.",
            crate::waiting::words(&list)
        ),
        Some(Action::new(
            "update",
            "kuma update --yes",
            "builds it in; restart afterwards to use it",
        )),
    );
}

/// Boot health: is the greenboot auto-rollback machinery in the image,
/// did THIS boot pass its checks, and does the bootloader actually
/// consult the boot counter — the part that can silently be missing on
/// machines whose bootloader config predates greenboot in the image.
/// Whether the boot menu names what it boots.
///
/// This grade exists because there is a repair behind it. ostree leaves
/// the entry titles alone whenever a deploy reuses the kernel and the
/// kargs, which is every kuma deploy that does not move the base, so
/// each title drifts one deployment behind the slot it labels.
/// `kuma-boot-titles.service` rewrites them at boot and after the
/// shutdown rotation; this is the check that says whether it did, and
/// the same pass is the fix it prescribes.
///
/// Takes its paths so the finding path is testable: on a machine where
/// the unit is working, the interesting branch is the one that never
/// runs.
fn check_boot_titles(
    entries: &Path,
    sysroot: &Path,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    if !entries.is_dir() {
        return;
    }
    let stale = crate::bootentries::stale(entries, sysroot);
    if stale.is_empty() {
        report(Grade::Ok, "boot menu", "The boot menu names each system correctly".into(), None);
        return;
    }
    for retitle in stale {
        report(
            Grade::Warn,
            "boot menu",
            format!(
                "The boot menu entry {} is called \"{}\" but starts {}",
                retitle.name(),
                crate::bootentries::without_slot(&retitle.from),
                crate::bootentries::without_slot(&retitle.to)
            ),
            Some(Action::new(
                "retitle",
                "sudo kuma boot-titles",
                "names each entry after the system it starts",
            )),
        );
    }
}

/// The nostr layer's grades, all informational-or-warn, absence silent:
/// a machine whose declaration never enabled the layer says nothing
/// here, because a feature somebody did not choose is not a finding.
///
/// The checks are the daemon's own answers read through its socket —
/// the unit active, the vault open, which relays answer — and two
/// things doctor is where they stay visible: an app holding Trust, the
/// standing grant the plan calls the loudest thing in the layer, and
/// the reachability fact, because an off-tailnet phone showing a dead
/// bunker needs the why and not just the symptom.
///
/// Everything here assumes a socket that might not answer: the doctor
/// runs as the user in the session, so the check is real, and a
/// refusal is a Warn with the fix — never a Fail, never a crash.
fn check_nostr(
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
    baked: Option<&Config>,
) {
    let Some(config) = baked else {
        // check_snapshots already named an unreadable baked declaration.
        return;
    };
    if !config.nostr.enable {
        return;
    }

    // The reachability fact, from the declaration rather than the
    // daemon: the relay set is what the unit runs, and the local relay
    // the layer bakes is this machine's own — so the fact is about
    // what the public set is. A ts.net entry says the tailnet is a
    // first-class caller; an empty list says the bunker is this
    // machine's and the CLI's alone.
    report(Grade::Ok, "nostr", reachability_wording(&config.nostr.relays), None);

    // The inactivity switch, from the declaration: the unit is what
    // carries it, so the declared window is the fact. Armed says so
    // and names the window; the off switch is silent, because the
    // desktop posture is the PAM-open keyring and a switch nobody
    // configured is not a finding. The floor is validated at build,
    // so an armed window here is floor-honest by construction.
    match config.nostr.inactivity_lock_secs {
        Some(0) => {}
        Some(secs) => report(
            Grade::Ok,
            "nostr",
            format!("The Nostr signer locks itself after {} without use", human_secs(secs)),
            None,
        ),
        None => {}
    }

    // The git transport's ride, presence and identity (#79): the pair
    // is baked from the pinned upstream archive, and the doctor reads
    // the versions back rather than trusting the layer's presence — a
    // machine on an image that predates the pair grades a warn with
    // its next move, instead of a `git clone nostr://…` dying later in
    // git's own bare transport error.
    let transport = match host_output(&["/usr/bin/ngit", "--version"]) {
        Ok(out) if out.contains(NGIT_PIN_VERSION) => {
            match host_output(&["/usr/bin/git-remote-nostr", "--version"]) {
                Ok(out) if out.contains(NGIT_PIN_VERSION) => None,
                Ok(_) => Some("git-remote-nostr isn't the version this system expects".to_string()),
                Err(_) => Some("git-remote-nostr isn't installed".to_string()),
            }
        }
        Ok(_) => Some("ngit isn't the version this system expects".to_string()),
        Err(_) => Some("ngit isn't installed".to_string()),
    };
    match transport {
        Some(detail) => report(
            Grade::Warn,
            "nostr",
            format!(
                "Git over Nostr won't work: {detail}. It comes with the system, not separately"
            ),
            Some(Action::new(
                "update",
                "kuma update",
                "builds your system again on a release that includes it",
            )),
        ),
        None => report(
            Grade::Ok,
            "nostr",
            format!("Git over Nostr works (ngit {NGIT_PIN_VERSION}), so nostr:// clones work"),
            None,
        ),
    }

    // The htree:// pair. The helper cannot be asked its version, so it
    // is only checked for. They come from one archive.
    let htree = match host_output(&["/usr/bin/htree", "--version"]) {
        Ok(out) if out.trim() != format!("htree {HTREE_PIN_VERSION}") => {
            Some("htree isn't the version this system expects")
        }
        Ok(_) if !std::path::Path::new("/usr/bin/git-remote-htree").exists() => {
            Some("git-remote-htree isn't installed")
        }
        Ok(_) => None,
        Err(_) => Some("htree isn't installed"),
    };
    match htree {
        Some(detail) => report(
            Grade::Warn,
            "nostr",
            format!(
                "htree:// clones won't work: {detail}. It comes with the system, not separately"
            ),
            Some(Action::new(
                "update",
                "kuma update",
                "builds your system again on a release that includes it",
            )),
        ),
        None => report(
            Grade::Ok,
            "nostr",
            format!("htree {HTREE_PIN_VERSION} is installed, so htree:// clones work"),
            None,
        ),
    }

    // The local relay's liveness (fix shape 4, #77): the declaration
    // arming the relay is what the preset arms the unit from, and the
    // daemon's first subscription dying is silent today — the pool
    // retries forever, stderr only, while the bunker hears nothing and
    // every other check reads green. The unit is asked the same way
    // the daemon's is; unaskable is silent (a check that could not be
    // made is not a broken machine), and a crash loop names itself.
    if config.nostr.relay.enable {
        match unit_state("nip46-relay.service") {
            UnitState::Active => {
                report(Grade::Ok, "nostr", "The local relay is running".into(), None)
            }
            UnitState::Activating => report(
                Grade::Warn,
                "nostr",
                "The local relay keeps stopping and starting again, so apps may not reach the \
                 signer through it"
                    .into(),
                Some(Action::new(
                    "read the journal",
                    "journalctl --user -u nip46-relay.service -n 50".to_string(),
                    "shows why it keeps stopping",
                )),
            ),
            UnitState::Inactive => report(
                Grade::Warn,
                "nostr",
                "The local relay is turned on in kuma.toml, but it isn't running".into(),
                Some(Action::new(
                    "start",
                    "systemctl --user start nip46-relay.service".to_string(),
                    "starts it now; it normally starts when you sign in",
                )),
            ),
            UnitState::Unknown => {}
        }
    }

    // The tailnet exposure, graded against the declaration: the baked
    // unit exists exactly when the declaration said serve, so the
    // question is whether tailscale's own state agrees. Asking it can
    // fail three ways (no operator, daemon down, command missing) and
    // all three grade warn — a check that could not be made is not a
    // broken machine.
    let serve_declared = config.nostr.serve;
    if serve_declared
        && (!config.nostr.relay.enable
            || !config.services.enable.iter().any(|s| s == "tailscaled.service"))
    {
        // A spoken serve with nothing to serve it: the relay is what
        // gets mapped and tailscaled is what answers for the tailnet,
        // and the unit that was not baked is the honest sign.
        report(
            Grade::Warn,
            "nostr",
            "Sharing the relay over Tailscale (nostr.serve) is on, but it also needs the local \
             relay and Tailscale, and at least one is off"
                .into(),
            None,
        );
    } else if serve_declared {
        match host_output(&["tailscale", "serve", "status"]) {
            Ok(status) if status.contains(":7777") => {
                report(
                    Grade::Ok,
                    "nostr",
                    "Your Tailscale devices can reach the local relay".into(),
                    None,
                );
            }
            Ok(_) => report(
                Grade::Warn,
                "nostr",
                "Sharing the relay over Tailscale (nostr.serve) is on, but Tailscale isn't \
                 sharing it"
                    .into(),
                Some(Action::new(
                    "converge",
                    "sudo systemctl start kuma-nostr-serve.service".to_string(),
                    "shares the relay again",
                )),
            ),
            Err(_) => report(
                Grade::Warn,
                "nostr",
                "Couldn't ask Tailscale whether the relay is shared".into(),
                None,
            ),
        }
    } else if config.services.enable.iter().any(|s| s == "tailscaled.service") {
        // The inverse read (#49's ruled off-ramp): the layer is not
        // armed, but tailscaled's serve state is its own and persists
        // across rebuilds — a mapping left over from an armed past is a
        // live tailnet exposure the declaration no longer speaks for.
        // The off unit is this image's convergence; the doctor only
        // names the stale mapping it can see, and asks nothing it
        // cannot ask quietly: a tailscale that will not answer here is
        // the off unit's problem, and every boot is its retry.
        match host_output(&["tailscale", "serve", "status"]) {
            Ok(status) if status.contains(":7777") => report(
                Grade::Warn,
                "nostr",
                "Sharing the relay over Tailscale (nostr.serve) is off, but Tailscale is still \
                 sharing it"
                    .into(),
                Some(Action::new(
                    "converge",
                    "sudo systemctl start kuma-nostr-serve-off.service".to_string(),
                    "stops sharing the relay",
                )),
            ),
            Ok(_) => {}
            Err(_) => {}
        }
    }

    // The daemon's own answers, through its socket. Every question is
    // one ask; the socket not answering is the first finding, and the
    // rest are not asked.
    let mut client = match kuma::nostr::client::connect(None) {
        Ok(client) => client,
        Err(_) => {
            let (grade, detail, fix) = match unit_state("kuma-nostrd.service") {
                UnitState::Inactive => (
                    Grade::Warn,
                    "The Nostr signer isn't running".to_string(),
                    Some(Action::new(
                        "start",
                        "systemctl --user start kuma-nostrd.service".to_string(),
                        "starts the signer",
                    )),
                ),
                UnitState::Activating => (
                    Grade::Warn,
                    "The Nostr signer keeps stopping and starting again".to_string(),
                    Some(Action::new(
                        "read the journal",
                        "journalctl --user -u kuma-nostrd.service -n 50".to_string(),
                        "shows why it keeps stopping",
                    )),
                ),
                UnitState::Active => (
                    Grade::Warn,
                    "The Nostr signer is running but not answering".to_string(),
                    Some(Action::new(
                        "restart",
                        "systemctl --user restart kuma-nostrd.service".to_string(),
                        "restarts it",
                    )),
                ),
                UnitState::Unknown => {
                    (Grade::Warn, "The Nostr signer is not answering".to_string(), None)
                }
            };
            report(grade, "nostr", detail, fix);
            return;
        }
    };

    // The vault and the gate, from the daemon's own status.
    match client.status() {
        Ok(status) => {
            let vault = &status["vault"];
            match (vault["exists"].as_bool(), vault["unlocked"].as_bool()) {
                // Locked and never set up are different facts with
                // different roads: unlock on a missing vault is an
                // error, and advice that names it turns a fresh machine
                // into a dead end.
                (Some(false), _) => report(
                    Grade::Warn,
                    "nostr",
                    "The Nostr signer doesn't have a key yet".into(),
                    Some(Action::new(
                        "setup",
                        "kuma-nostr setup".to_string(),
                        "makes a new key or imports one; in a script, use `kuma-nostr import`",
                    )),
                ),
                (_, Some(true)) => {
                    // The conjunction (fix shape 5, #77): "the signer
                    // works" is the AND of unit active, socket
                    // answering, vault unlocked, and a wire. The first
                    // two are the road that reached this line, so the
                    // vault line claims the pair only when a wire is
                    // under it — an open vault on a dead wire is the
                    // 45.2.1 afternoon in one grade, and the wire's
                    // own detail carries the diagnosis below.
                    let (grade, wording) =
                        signer_grade(json_strings(&status["vault"]["connected"]).as_deref());
                    report(grade, "nostr", wording, None);
                }
                (_, Some(false)) => {
                    // The keyring fact decides the road: a shut vault
                    // behind an open keyring is one `unlock` away from
                    // working, and the same warning behind a shut
                    // keyring is advice that cannot work — the
                    // 2026-11-20 boot had a locked keyring under a
                    // doctor that claimed the opposite. Absent (an
                    // older daemon across a dev install, or a store
                    // with no keyring) keeps the open wording: absent
                    // facts are not failing ones.
                    match vault["keyring_locked"].as_bool() {
                        Some(true) => report(
                            Grade::Warn,
                            "nostr",
                            "The Nostr signer is locked because your login keyring is locked, \
                             so it can't sign anything"
                                .into(),
                            Some(Action::new(
                                "bootstrap the keyring",
                                "docs/nostr.md",
                                "explains how to unlock the keyring first",
                            )),
                        ),
                        _ => report(
                            Grade::Warn,
                            "nostr",
                            "The Nostr signer is locked, so it can't sign anything".into(),
                            Some(Action::new(
                                "unlock",
                                "kuma-nostr unlock".to_string(),
                                "unlocks the signer; your keyring is already open",
                            )),
                        ),
                    }
                }
                _ => report(
                    Grade::Warn,
                    "nostr",
                    "The Nostr signer didn't say whether it's unlocked".into(),
                    None,
                ),
            }

            if let Some((detail, fix)) = pairings_finding(&status) {
                report(Grade::Warn, "nostr", detail, Some(fix));
            }

            // The wire, from the same document — the read that would
            // have caught 45.2.1's silent afternoon. A status with no
            // wire fields (an older daemon across a dev install) is
            // not judged: absent facts are not failing ones.
            let relays = json_strings(&status["vault"]["relays"]);
            let connected = json_strings(&status["vault"]["connected"]);
            if let (Some(relays), Some(connected)) = (&relays, &connected) {
                // The expected set is the declaration's, plus the
                // local relay the image bakes onto the exec line when
                // the layer arms it — the exact argv the unit speaks.
                let mut declared = config.nostr.relays.clone();
                if config.nostr.relay.enable
                    && !declared.iter().any(|r| r == crate::containerfile::LOCAL_RELAY_URL)
                {
                    declared.push(crate::containerfile::LOCAL_RELAY_URL.to_string());
                }
                for (grade, wording) in wire_grades(relays, connected, &declared) {
                    report(grade, "nostr", wording, None);
                }
            }
        }
        Err(e) => {
            // The locked collection's error is this layer's own
            // message — secrets.rs names it once so the match cannot
            // drift — and it is the one status failure whose road is
            // not `kuma-nostr unlock`: the keyring itself is shut, so
            // unlocking the bunker cannot work until a human opens
            // the session's keyring. 2026-11-20's boot left this
            // branch silent about exactly that.
            let keyring_shut = e.to_string().contains(kuma::nostr::secrets::LOCKED_COLLECTION_MSG);
            report(
                Grade::Warn,
                "nostr",
                format!("The Nostr signer didn't give its status: {e}"),
                if keyring_shut {
                    Some(Action::new(
                        "bootstrap the keyring",
                        "docs/nostr.md",
                        "explains how to unlock your login keyring, which `kuma-nostr \
                             unlock` can't do",
                    ))
                } else {
                    None
                },
            );
        }
    }

    // The loudest thing in the layer, by name — one warning for the
    // whole pile, so three apps on Trust read as one finding instead of
    // the same finding three times.
    if let Ok(apps) = client.apps() {
        let trusted = trust_apps(&apps);
        if !trusted.is_empty() {
            report(
                Grade::Warn,
                "nostr",
                trust_warning_wording(&trusted),
                Some(Action::new(
                    "review",
                    "kuma-nostr apps".to_string(),
                    "lists the apps you trust, so you can change any you don't",
                )),
            );
        }
    }
}

/// The standing-grant warning's wording: one line for the whole pile of
/// apps on Trust, so three grants read as one finding instead of the
/// same finding three times.
fn trust_warning_wording(trusted: &[String]) -> String {
    let (subject, holds) = if trusted.len() == 1 {
        ("1 app".to_string(), "holds")
    } else {
        (format!("{} apps", trusted.len()), "hold")
    };
    format!(
        "{subject} {holds} the Trust level, and can sign anything without asking: {}",
        trusted.join(", ")
    )
}

/// The reachability fact's wording: what a person with a phone that
/// cannot reach the bunker needs first — the why, not the symptom.
/// A ts.net entry in the declared set means the tailnet is a
/// first-class caller; an empty set means the bunker is this
/// machine's and the CLI's alone.
/// One array-of-strings field off the daemon's status document.
fn json_strings(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

/// The wire's grades, from the two facts the doctor skipped when it
/// graded the 45.2.1 bunker green: a daemon active, a vault open, an
/// EMPTY relay set — no wire, no error anywhere, and `kuma doctor`
/// vouching. The status document carried `relays` and `connected` the
/// whole time; the read took two of the four. Pure so the test can
/// hold every wording. The daemon's argv is the truth here, and the
/// declaration is what the diff is judged against: a mismatch is not a
/// daemon bug but a fingerprint — a dev override's, a delta drop-in's,
/// an upgrade's — and naming which suspect class to interrogate is the
/// fix half of the warning.
fn wire_grades(
    relays: &[String],
    connected: &[String],
    declared: &[String],
) -> Vec<(Grade, String)> {
    let mut grades = Vec::new();
    if relays.is_empty() {
        grades.push((
            Grade::Warn,
            "The Nostr signer has no relays, so apps can't reach it. Other settings for its \
             service may have removed them"
                .to_string(),
        ));
    } else if connected.is_empty() {
        grades.push((
            Grade::Warn,
            format!(
                "The Nostr signer isn't connected to any of its {}. Check your connection and \
                 the relay addresses",
                counted(relays.len(), "relay", "relays")
            ),
        ));
    } else {
        grades.push((
            Grade::Ok,
            if connected.len() == relays.len() {
                format!(
                    "The Nostr signer is connected to {}",
                    match relays.len() {
                        1 => "its relay".to_string(),
                        n => format!("all {n} of its relays"),
                    }
                )
            } else {
                format!(
                    "The Nostr signer is connected to {} of its {} relays",
                    connected.len(),
                    relays.len()
                )
            },
        ));
    }
    let missing: Vec<&String> = declared.iter().filter(|r| !relays.contains(r)).collect();
    let extra: Vec<&String> = relays.iter().filter(|r| !declared.contains(r)).collect();
    if !missing.is_empty() || !extra.is_empty() {
        let named = |list: &[&String]| {
            if list.is_empty() {
                "none".to_string()
            } else {
                list.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            }
        };
        grades.push((
            Grade::Warn,
            format!(
                "The Nostr signer's relays don't match kuma.toml. Missing: {}. Not expected: \
                 {}. To see which settings it uses, run `systemctl --user cat kuma-nostrd`",
                named(&missing),
                named(&extra)
            ),
        ));
    }
    grades
}

/// The pairing list the daemon could not read, when its status says
/// so. An older daemon has no such field and is not judged.
fn pairings_finding(status: &serde_json::Value) -> Option<(String, Action)> {
    let fault = status["pairings_unreadable"].as_str()?;
    Some((
        format!(
            "The Nostr signer can't read its list of paired apps ({fault}), so no app is \
             paired or can pair. kuma left the file alone"
        ),
        Action::new(
            "repair",
            "docs/nostr.md",
            "explains how to repair the file or start over; it also lists the apps you blocked",
        ),
    ))
}

/// The conjunction the nostr section grades toward (fix shape 5,
/// #77): "the signer works" is the AND of unit active, socket
/// answering, vault unlocked, and a wire. The first two are the road
/// that reached the vault read, so this grades the last pair. A
/// status document with no connected field (an older daemon across a
/// dev install) is not judged: absent facts are not failing ones.
/// Pure, so the test can pin all three shapes.
fn signer_grade(connected: Option<&[String]>) -> (Grade, String) {
    match connected {
        Some([]) => (
            Grade::Warn,
            "The Nostr signer is unlocked, but it isn't connected to any relays, so apps can't \
             reach it"
                .to_string(),
        ),
        _ => (Grade::Ok, "The Nostr signer is unlocked and working".to_string()),
    }
}

fn reachability_wording(relays: &[String]) -> String {
    let tailnet = relays.iter().any(|relay| relay.contains(".ts.net"));
    // Declarative by design: this line is the declaration's story, and
    // "answers" is the daemon's — a word the 45.2.1 release proved this
    // line must not spend before the socket has spoken. The wire's own
    // grades, from the status document, are the runtime half.
    if relays.is_empty() {
        "kuma.toml has no Nostr relays on the internet, so only this computer can reach the \
         signer"
            .into()
    } else if tailnet {
        "kuma.toml lets apps reach the signer through Tailscale and the relays it lists".into()
    } else {
        "kuma.toml lets apps reach the signer through the relays it lists".into()
    }
}

/// A window in words: 86400 reads as "1 day", 3600 as "1 hour" — the
/// doctor's grades are read by a person, and a person does not divide
/// by 3600 for pleasure.
fn human_secs(secs: u64) -> String {
    match secs {
        s if s % 86400 == 0 => {
            format!("{} day{}", s / 86400, if s / 86400 > 1 { "s" } else { "" })
        }
        s if s % 3600 == 0 => {
            format!("{} hour{}", s / 3600, if s / 3600 > 1 { "s" } else { "" })
        }
        s if s % 60 == 0 => {
            format!("{} minute{}", s / 60, if s / 60 > 1 { "s" } else { "" })
        }
        s => format!("{s}s"),
    }
}

/// Whether the bunker's user unit is active, as `Some(active)` — `None`
/// when systemd could not be asked, which the caller renders as its
/// own warn rather than as a unit verdict.
/// A user unit's state, as `systemctl --user is-active` names it. The
/// string, not a boolean: `activating` is the crash loop's state, and
/// the old `Option<bool>` mapped it onto "stopped" — whose fix action
/// (`systemctl start`) cannot help a unit that keeps dying and hides
/// the loop it is in (#77 finding 10).
#[derive(Debug, PartialEq)]
enum UnitState {
    Active,
    /// Starting or auto-restarting — the crash loop's own name.
    Activating,
    /// inactive, failed, anything else that is not mid-flight.
    Inactive,
    /// systemctl itself could not be asked (no session bus over ssh).
    Unknown,
}

fn unit_state(unit: &str) -> UnitState {
    // host_output_any, not host_output: is-active reports its state
    // through stdout AND its exit status (inactive exits 3, not-found
    // 4, active 0), and host_output bails on every non-zero exit —
    // which mapped every down state onto Unknown and made this enum's
    // warn arms dead code, the false-green lane 1 of #83 caught.
    match host_output_any(&["systemctl", "--user", "is-active", unit]) {
        Ok(out) => unit_state_from(&out),
        Err(_) => UnitState::Unknown,
    }
}

fn unit_state_from(answer: &str) -> UnitState {
    match answer.trim() {
        "active" => UnitState::Active,
        "activating" => UnitState::Activating,
        _ => UnitState::Inactive,
    }
}

/// The apps holding Trust, named — the standing grants, by npub. A
/// non-array answer is no apps rather than an error: the daemon said
/// nothing, and doctor does not invent findings.
fn trust_apps(apps: &serde_json::Value) -> Vec<String> {
    apps["apps"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|app| app["level"] == "trust")
                .filter_map(|app| app["pubkey"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn check_boot_health(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    if !Path::new("/usr/libexec/greenboot/greenboot").exists() {
        report(
            Grade::Warn,
            "boot health",
            "This system can't go back by itself if an update won't start".into(),
            Some(Action::new(
                "update",
                "kuma update",
                "builds your system again with a newer kuma, which adds this",
            )),
        );
        return;
    }
    // RemainAfterExit keeps the health-check oneshot `active` after
    // success, so is-active is this boot's green/red verdict.
    match host_output_any(&["systemctl", "is-active", "greenboot-healthcheck.service"]).as_deref() {
        Ok("active") => {
            report(Grade::Ok, "boot health", "This startup passed its health checks".into(), None)
        }
        Ok("failed") => report(
            Grade::Fail,
            "boot health",
            "This startup failed its health checks, so the computer may restart into the previous system".into(),
            Some(Action::new(
                "inspect",
                "systemctl status greenboot-healthcheck.service",
                "shows which check failed",
            )),
        ),
        Ok(state) => report(
            Grade::Warn,
            "boot health",
            format!(
                "The startup health check is {state}: the computer may still be starting up, or the check is turned off"
            ),
            None,
        ),
        Err(_) => report(
            Grade::Warn,
            "boot health",
            "Couldn't ask systemd about the startup health check".into(),
            None,
        ),
    }
    // The counter lives in GRUB: its config must decrement boot_counter
    // and fall back when it hits zero. Fresh installs carry it in
    // grub.cfg (bootupd assembles greenboot's snippet); machines
    // installed before greenboot get it converged into custom.cfg by
    // kuma-boot-health-sync — grep both, or converged machines warn
    // forever. /boot/grub2 is 0700 on Fedora, hence sudo; `true` keeps
    // no-match from reading as sudo-declined.
    let cfg = host_output(&[
        "sudo", "sh", "-c",
        "grep -h boot_counter /boot/grub2/grub.cfg /boot/grub2/custom.cfg /boot/efi/EFI/fedora/grub.cfg 2>/dev/null; true",
    ]);
    match cfg {
        Ok(out) if !out.trim().is_empty() => report(
            Grade::Ok,
            "boot health",
            "If an update can't start, the computer goes back to the previous system by itself".into(),
            None,
        ),
        Ok(_) => report(
            Grade::Warn,
            "boot health",
            "If an update can't start, the computer will keep restarting instead of going back to the previous system: the boot menu's settings are older than this feature".into(),
            Some(Action::new(
                "converge",
                "sudo /usr/libexec/kuma-boot-health-sync",
                "adds it to the boot menu now; this also runs at every startup",
            )),
        ),
        Err(_) => report(
            Grade::Warn,
            "boot health",
            "Couldn't read the boot menu's settings (was sudo declined?)".into(),
            None,
        ),
    }
}

/// Build leftovers eat disk quietly: rebuilds strand dangling images
/// (~3.5 GB each), and interrupted builds abandon buildah working
/// containers that pin their layers while being invisible to
/// `podman images` — one was once found holding 68 GB.
/// The two podman questions this check needs, asked off the main thread.
///
/// Measured on a machine with 232 image records: `podman images -f
/// dangling=true -q` takes 1.13 s and `podman ps -a --external` 40 ms,
/// together roughly 60% of a `kuma doctor`. The cost is enumeration
/// rather than filtering — `podman images -q` with any filter, or none,
/// costs the same — so it grows with how much podman storage has piled
/// up, which is exactly what this check exists to notice. It gets
/// slowest on the machines that most need it.
///
/// Nothing else in doctor depends on these, so they run while the rest
/// of the report is being gathered and are collected where they are
/// needed. Deliberately not the sudo-bearing probes: a password prompt
/// arriving from a background thread would interleave with the output.
fn build_leftovers_probe() -> std::thread::JoinHandle<(Option<usize>, Option<usize>)> {
    std::thread::spawn(|| {
        // kuma's own only, the same set `kuma clean` removes (#161)
        let dangling = crate::leftovers::dangling().map(|ids| ids.len()).ok();
        let abandoned = crate::leftovers::abandoned().map(|ids| ids.len()).ok();
        (dangling, abandoned)
    })
}

fn check_build_leftovers(
    probe: std::thread::JoinHandle<(Option<usize>, Option<usize>)>,
    report: &mut impl FnMut(Grade, &str, String, Option<Action>),
) {
    // A panicked probe is a thread that told us nothing, which is the
    // same answer as podman being absent.
    let (dangling, abandoned) = probe.join().unwrap_or((None, None));
    let (dangling, abandoned) = (dangling.ok_or(()), abandoned.ok_or(()));
    match (dangling, abandoned) {
        (Err(_), Err(_)) => {} // no podman here — nothing to check
        (dangling, abandoned) => {
            let (dangling, abandoned) = (dangling.unwrap_or(0), abandoned.unwrap_or(0));
            if dangling == 0 && abandoned == 0 {
                report(Grade::Ok, "storage", "No leftover build files".into(), None);
            } else {
                // `kuma clean` reports every image object the prune cascade
                // deletes, so counting the same way needs a dry run podman
                // doesn't have — name the stranded builds instead.
                let mut parts = Vec::new();
                if dangling > 0 {
                    parts.push(format!(
                        "{} and their cached layers",
                        counted(dangling, "unfinished build", "unfinished builds")
                    ));
                }
                if abandoned > 0 {
                    parts.push(counted(
                        abandoned,
                        "abandoned build container",
                        "abandoned build containers",
                    ));
                }
                report(
                    Grade::Warn,
                    "storage",
                    format!("{} are taking up space", parts.join(", and ")),
                    Some(Action::new("clean", "kuma clean", "deletes them")),
                );
            }
        }
    }
}

/// Kernel-side only (driver bound, render node present) — userspace probes
/// need tools the image deliberately doesn't carry.
/// Whether the root filesystem sits inside a LUKS container.
///
/// Pure over what `findmnt` and `lsblk` answer, because the interesting
/// case is a machine this one is not: a check that can only run on an
/// encrypted machine would ship having never taken the other branch.
///
/// `findmnt` prints a btrfs subvolume as `/dev/mapper/luks-x[/root]`, so
/// the source has to be cut at the bracket before anything can be asked
/// about the device. `None` means the question could not be answered,
/// which is a reason to say nothing rather than to guess.
fn root_encrypted(findmnt_source: &str, lsblk_types: &str) -> Option<bool> {
    let source = root_device(findmnt_source);
    if source.is_empty() {
        return None;
    }
    let types: Vec<&str> = lsblk_types.split_whitespace().collect();
    if types.is_empty() {
        return None;
    }
    // lsblk names the whole stack under the device; a crypt layer
    // anywhere in it is the root sitting inside a container.
    Some(types.contains(&"crypt"))
}

/// The device out of what `findmnt` printed, which appends the btrfs
/// subvolume in brackets. Shared with the caller, which needs the same
/// answer to ask lsblk about it, and had its own copy of this until the
/// two could have disagreed.
pub fn root_device(findmnt_source: &str) -> &str {
    findmnt_source.trim().split('[').next().unwrap_or_default().trim()
}

/// Whether this machine can really come back from a hibernate.
///
/// Silent on a machine that never asked for one, like the checks that
/// grade a declared feature only where it is declared: a machine with no
/// swapfile suspends fine and promises nothing, and a permanent line
/// saying so would be doctor listing features rather than grading them.
///
/// Loud everywhere else, because every way this breaks is quiet. The
/// worst of them is an offset that no longer matches the file: the
/// machine writes memory to disk, powers off, boots fresh, and the only
/// evidence is a session that is gone. Nothing else on a running system
/// compares those two numbers, which is the whole reason this check is
/// worth its two `sudo` calls.
fn check_hibernate(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // Probed once for both gradings: the lid verdict is a pure function
    // of the hibernate one plus one world-readable file, and asking the
    // machine twice for the sake of two check names is the lesser
    // version of the four-sudo probe this check used to be.
    let status = hibernate::probe();
    let verdict = hibernate::verdict(&status);
    match &verdict {
        hibernate::Verdict::NotSet => {}
        // Warn, like the bootc and grub.cfg reads that also need root.
        // A check that cannot run says so; it does not invent an answer.
        hibernate::Verdict::Unasked(detail) => {
            report(Grade::Warn, "hibernate", detail.clone(), None)
        }
        hibernate::Verdict::Ready(detail) => report(Grade::Ok, "hibernate", detail.clone(), None),
        hibernate::Verdict::Short(detail) => report(
            Grade::Warn,
            "hibernate",
            detail.clone(),
            Some(Action::new(
                "resize",
                "kuma hibernate --off --yes && kuma hibernate --yes",
                "replaces it with one the size of this computer's memory; it can't be enlarged",
            )),
        ),
        // Warn, not fail: nothing kuma set up is wrong, and nothing kuma
        // can do will change it. It is still not silent, because the
        // machine is carrying a swapfile it will never use, and the one
        // legal move from here is to take that space back.
        hibernate::Verdict::Refused(detail) => report(
            Grade::Warn,
            "hibernate",
            detail.clone(),
            Some(Action::new(
                "reclaim",
                "kuma hibernate --off --yes",
                "removes the swap file; or turn Secure Boot off in your firmware settings and restart",
            )),
        ),
        hibernate::Verdict::Broken(detail) => report(
            Grade::Fail,
            "hibernate",
            detail.clone(),
            Some(Action::new(
                "repair",
                "kuma hibernate --yes",
                "repairs the swap file's settings",
            )),
        ),
    }
    // The lid, beside hibernate and after it: a separate setting with a
    // separate name, so an assertion (and a reader) can ask for it
    // alone, and so hibernate's own grade stays about the swapfile and
    // the kernel arguments.
    match hibernate::lid_verdict(&verdict, status.lid_dropin) {
        hibernate::LidVerdict::Silent => {}
        hibernate::LidVerdict::Ok(detail) => report(Grade::Ok, "lid", detail, None),
        hibernate::LidVerdict::Missing(detail) => report(
            Grade::Fail,
            "lid",
            detail,
            Some(Action::new(
                "repair",
                "kuma hibernate --yes",
                "sets the lid to suspend and then hibernate",
            )),
        ),
        hibernate::LidVerdict::Stale(detail) => report(
            Grade::Warn,
            "lid",
            detail,
            Some(Action::new(
                "take back",
                "kuma hibernate --off --yes",
                "removes the lid setting along with the rest of hibernation",
            )),
        ),
    }
}

fn check_encryption(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // /sysroot on a booted ostree deployment, / everywhere else.
    let source = host_output(&["findmnt", "-no", "SOURCE", "/sysroot"])
        .or_else(|_| host_output(&["findmnt", "-no", "SOURCE", "/"]))
        .unwrap_or_default();
    let device = root_device(&source);
    let types = if device.is_empty() {
        String::new()
    } else {
        host_output(&["lsblk", "-no", "TYPE", device]).unwrap_or_default()
    };
    // Silent when unknowable. Encryption is a choice, so neither answer
    // is a fault and neither carries a fix: this line exists so that a
    // machine can say which choice was made, since nothing else on a
    // running system does.
    match root_encrypted(&source, &types) {
        Some(true) => report(
            Grade::Ok,
            "encryption",
            "Your disk is encrypted, and unlocked at startup".into(),
            None,
        ),
        Some(false) => report(
            Grade::Ok,
            "encryption",
            "Your disk isn't encrypted. That was chosen when the disk was set up for kumaOS".into(),
            None,
        ),
        None => {}
    }
}

/// Does this machine actually refuse an unsigned kuma image?
///
/// SECURITY.md says published images are signed, and a signature nobody
/// checks is a claim rather than a control. The check is the policy file
/// as the machine will really read it, not kuma's intent: an image built
/// before this shipped, or a hand-edited policy, both land here.
/// The key a policy requires for `repo`, or `None` if it requires none.
///
/// Split out from the check so it can be tested against the policy kuma
/// actually ships rather than against a hand-written copy of it. The two
/// halves of this feature live in different modules and are useless
/// apart: a policy nothing grades, or a grader that misreads the policy.
/// The second is what happened. `serde_json`'s `pointer` reads `/` as a
/// path separator, so `/transports/docker/ghcr.io/letdown2491/kuma`
/// addressed four nested objects instead of one key containing slashes,
/// found nothing, and reported that an image shipping the policy did not
/// have it. Nothing caught that until doctor ran inside a real image.
fn signature_key_for(policy_text: &str, repo: &str) -> Option<String> {
    let policy: serde_json::Value = serde_json::from_str(policy_text).ok()?;
    let rules = policy.get("transports")?.get("docker")?.get(repo)?.as_array()?;
    let signed =
        rules.iter().find(|r| r.get("type").and_then(|t| t.as_str()) == Some("sigstoreSigned"))?;
    Some(
        signed
            .get("keyPath")
            .and_then(|k| k.as_str())
            .unwrap_or(crate::containerfile::COSIGN_PUB_PATH)
            .to_string(),
    )
}

/// Does one registries.d file turn sigstore attachments on for `repo`?
///
/// containers/image scopes these by prefix, most specific first: an entry
/// for `ghcr.io` governs `ghcr.io/letdown2491/kuma` just as well as one
/// naming the repository outright, and `default-docker` governs
/// everything. Testing for the full repository string alone graded a
/// machine whose broader entry works perfectly as `Fail: updates would be
/// refused`, which is the worst direction for this check to be wrong in:
/// it sends somebody to fix a machine that is not broken.
///
/// Deliberately not a YAML parse. These files are three lines, kuma has
/// no YAML dependency and would not gain one for this, and the question
/// asked here is narrow enough that a prefix over the scope lines answers
/// it. The cost is that this is not a real YAML reader — a scope line
/// whose colon hides inside quoting tricks would not match — but the
/// plain shapes, quoted or not, commented after or not, all answer.
fn sigstore_attachments_cover(text: &str, repo: &str) -> bool {
    // Every prefix of the repository that could legally be a scope, plus
    // the catch-all, so the widest working configuration still passes.
    let mut scopes = vec!["default-docker".to_string()];
    let parts: Vec<&str> = repo.split('/').collect();
    for n in 1..=parts.len() {
        scopes.push(parts[..n].join("/"));
    }
    // Track the indentation of a matching scope block so an unrelated
    // sibling registry carrying `use-sigstore-attachments: true` cannot
    // satisfy a matching scope that omits or disables it.
    let mut active_indent: Option<usize> = None;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if let Some(scope_indent) = active_indent {
            if indent > scope_indent {
                if let Some((k, v)) = trimmed.split_once(':') {
                    let val = v.split('#').next().unwrap_or("").trim();
                    // YAML spells booleans three ways, and a machine
                    // that wrote `True` is a machine whose attachments
                    // work — casing is not a posture.
                    if k.trim() == "use-sigstore-attachments" && val.eq_ignore_ascii_case("true") {
                        return true;
                    }
                }
                continue;
            }
            active_indent = None;
        }
        // A scope line can carry a trailing comment (`ghcr.io: # the
        // company registry`), and that machine works — the comment is
        // stripped before the colon is looked for, or the file that
        // documents its own scope fails the check it satisfies.
        let no_comment = trimmed.split('#').next().unwrap_or("").trim();
        if let Some(key) = no_comment.strip_suffix(':') {
            let key = key.trim().trim_matches(['"', '\'']);
            if scopes.iter().any(|s| s == key) {
                active_indent = Some(indent);
            }
        }
    }
    false
}

/// Signature settings that podman may use instead of the system's, and
/// that don't ask for the same key for `repo`. Settings that do ask for
/// it are fine, however they treat other images. A file that can't be
/// read can't be shown to ask for it, so it counts.
fn weaker_policies(candidates: Vec<PathBuf>, repo: &str, key: &str) -> Vec<PathBuf> {
    let mut weaker: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| path.symlink_metadata().is_ok())
        .filter(|path| {
            let asked = read_untrusted(path).and_then(|text| signature_key_for(&text, repo));
            asked.as_deref() != Some(key)
        })
        .collect();
    weaker.sort();
    weaker.dedup();
    weaker
}

/// Where podman may look before /etc, for the main account, for whoever
/// runs doctor, and for root. Only root can see root's file.
fn other_policy_files() -> Vec<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let homes = [crate::state::primary_home(), set("HOME"), Some(PathBuf::from("/root"))];
    let mut files: Vec<PathBuf> = homes
        .into_iter()
        .flatten()
        .map(|home| home.join(".config/containers/policy.json"))
        .collect();
    files.extend(set("XDG_CONFIG_HOME").map(|dir| dir.join("containers/policy.json")));
    files.extend(set("CONTAINERS_POLICY_JSON"));
    files
}

fn check_signature_policy(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let repo = crate::published_repo();
    let rebuild = || {
        Some(Action::new(
            "rebuild",
            "kuma update",
            "builds your system again, which puts the policy back",
        ))
    };
    let Ok(text) = std::fs::read_to_string("/etc/containers/policy.json") else {
        report(
            Grade::Warn,
            "signatures",
            "Updates aren't checked for kumaOS's signature: there's no signature policy".into(),
            rebuild(),
        );
        return;
    };
    if serde_json::from_str::<serde_json::Value>(&text).is_err() {
        report(
            Grade::Warn,
            "signatures",
            "Couldn't read the signature policy in /etc/containers/policy.json".into(),
            None,
        );
        return;
    }
    let Some(key) = signature_key_for(&text, repo) else {
        report(
            Grade::Warn,
            "signatures",
            format!("Updates from {repo} aren't required to be signed"),
            rebuild(),
        );
        return;
    };
    // A rule naming a key that is not there fails closed at pull time,
    // which is safe but arrives as a confusing error during an update
    // rather than as an answer here.
    let key = key.as_str();
    if !Path::new(key).exists() {
        report(
            Grade::Fail,
            "signatures",
            format!("Updates from {repo} must be signed, but the key to check them is missing ({key}), so updates would be refused"),
            rebuild(),
        );
        return;
    }
    // The other half of the pair. cosign stores a signature as a separate
    // tag beside the image, and without this the policy has nothing to
    // check and refuses every pull.
    let attachments = std::fs::read_dir("/etc/containers/registries.d")
        .map(|entries| {
            entries.flatten().any(|e| {
                std::fs::read_to_string(e.path())
                    .map(|t| sigstore_attachments_cover(&t, repo))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if !attachments {
        report(
            Grade::Fail,
            "signatures",
            format!("Updates from {repo} must be signed, but nothing says where to find the signatures, so updates would be refused"),
            rebuild(),
        );
        return;
    }
    let weaker = weaker_policies(other_policy_files(), repo, key);
    if !weaker.is_empty() {
        let files: Vec<String> =
            weaker.iter().map(|path| plain(&path.display().to_string())).collect();
        report(
            Grade::Warn,
            "signatures",
            format!(
                "Podman may use these settings instead of the system's, and then updates might \
                 not check kumaOS's signature: {}. If you don't need a file, move it out of its \
                 folder. Otherwise, copy the rule for {repo} into it from \
                 /etc/containers/policy.json. If CONTAINERS_POLICY_JSON is set, remove it or \
                 use a file with that rule",
                files.join(", ")
            ),
            None,
        );
        return;
    }
    report(
        Grade::Ok,
        "signatures",
        format!("Updates from {repo} must be signed by kumaOS; unsigned ones are refused"),
        None,
    );
}

/// The oo7 posture: the beta Secret Service daemon rides the F45 image
/// as a transitive pull (issue #43's 2026-11-07 finding) and is held
/// OFF the secrets surface by construction — the scriptlet's user-unit
/// enablement provably does not apply on a bootc deploy, so no wants
/// symlink exists and no preset names it, and the PAM twins are
/// `-`-prefixed and optional beside gnome-keyring's lines. The posture
/// is graded while it holds, so the day an image update or a machine
/// command flips it, doctor says so: two Secret Service providers on
/// one session is the dual-daemon state the rebase's own research
/// named the shipped symptom to avoid. The stay lane (issue #43,
/// decided 2026-11-18: hold for upstream's activation file) is what
/// makes this a maintained posture rather than an absence, and a
/// maintained posture is exactly the thing a graded check exists for.
fn check_oo7_posture(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // rpm -q answers presence; "not installed" is the ordinary answer
    // on any base older than the sneak-in and grades nothing — the
    // check exists for the posture of a present daemon, not to miss
    // one that is not there.
    let present = host_output_any(&["rpm", "-q", "oo7-daemon"])
        .map(|out| out.starts_with("oo7-daemon-"))
        .unwrap_or(false);
    let enabled = oo7_user_enablement(
        &[Path::new("/usr/lib/systemd/user"), Path::new("/etc/systemd/user")],
        &[Path::new("/usr/lib/systemd/user-preset"), Path::new("/etc/systemd/user-preset")],
    );
    let Some((grade, detail)) = oo7_posture(present, enabled) else { return };
    report(grade, "oo7", detail.to_string(), None);
}

/// The two enablement shapes a bootc image or a machine command can
/// carry: the user unit dropped into a target's wants directory (baked
/// at /usr/lib, machine-set at /etc), and a preset file whose enable
/// line names the unit. The person's own ~/.config enablement is
/// theirs, deliberately not read — check_enablements' rule one
/// directory over, and the same reason. The read is the name itself
/// (symlink_metadata, not exists()): a wants link whose target was
/// removed is still enablement — check_enablements grades that same
/// shape as dangling — and exists() would follow the link and call
/// an enablement absent.
fn oo7_user_enablement(user_dirs: &[&Path], preset_dirs: &[&Path]) -> bool {
    for dir in user_dirs {
        for target in ["default.target.wants", "graphical-session.target.wants"] {
            let link = dir.join(target).join("oo7-daemon.service");
            if std::fs::symlink_metadata(&link).is_ok() {
                return true;
            }
        }
    }
    for dir in preset_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with("enable ") && line[6..].trim() == "oo7-daemon.service" {
                    return true;
                }
            }
        }
    }
    false
}

/// The posture table's rows. Absent grades nothing (None); present and
/// inert is the maintained stay lane and reads green with its reason
/// named; present and enabled is the flip — two Secret Service
/// providers on one session — and warns without a fix action, because
/// the cure is a decision (issue #43's lane), not a command.
fn oo7_posture(present: bool, enabled: bool) -> Option<(Grade, &'static str)> {
    if !present {
        return None;
    }
    if enabled {
        Some((
            Grade::Warn,
            "oo7 and GNOME Keyring are both turned on. They both store passwords, so apps may \
             not find yours",
        ))
    } else {
        Some((Grade::Ok, "GNOME Keyring stores your passwords (oo7 is installed but turned off)"))
    }
}

fn check_gpu(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    let mut drivers: Vec<String> = Vec::new();
    if let Ok(cards) = std::fs::read_dir("/sys/class/drm") {
        for card in cards.flatten() {
            let name = card.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            if let Ok(driver) = std::fs::read_link(card.path().join("device/driver")) {
                if let Some(driver) = driver.file_name() {
                    drivers.push(driver.to_string_lossy().into_owned());
                }
            }
        }
    }
    let render = std::fs::read_dir("/dev/dri").is_ok_and(|mut d| {
        d.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().starts_with("renderD")))
    });
    match (drivers.is_empty(), render) {
        (false, true) => report(
            Grade::Ok,
            "gpu",
            format!("Graphics use the {}, with hardware acceleration", driver_words(&drivers)),
            None,
        ),
        (false, false) => report(
            Grade::Warn,
            "gpu",
            format!(
                "Graphics use the {}, but without hardware acceleration, so things may be slow",
                driver_words(&drivers)
            ),
            None,
        ),
        (true, _) => report(
            Grade::Warn,
            "gpu",
            "No graphics driver is loaded (normal in a VM or without a screen)".into(),
            None,
        ),
    }
}

const UDISKS: &str = "org.freedesktop.UDisks2";
const UDISKS_DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const UDISKS_ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const UDISKS_NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";

/// One drive's health, as udisks2 reports it.
#[derive(Debug, Default, Clone, PartialEq)]
struct DriveHealth {
    path: String,
    name: String,
    nvme: bool,
    /// ATA: the drive's own "about to fail" verdict.
    failing: bool,
    /// ATA: pending and reallocated sectors, -1 when unknown.
    bad_sectors: i64,
    /// ATA: attributes past their threshold right now, -1 when unknown.
    attrs_failing: i64,
    /// The last self-test's status, in udisks2's words.
    selftest: String,
    /// NVMe: the controller's critical warnings; empty is healthy.
    critical: Vec<String>,
    /// NVMe: percentage of the rated endurance used. Can pass 100.
    wear: Option<u64>,
    /// NVMe: media and data integrity errors.
    media_errors: Option<u64>,
}

/// A variant's value in busctl's JSON: `{"type": "s", "data": ...}`.
fn busctl_prop<'a>(
    ifaces: &'a serde_json::Value,
    iface: &str,
    name: &str,
) -> Option<&'a serde_json::Value> {
    ifaces.get(iface)?.get(name)?.get("data")
}

/// The drives in udisks2's `GetManagedObjects` answer that report their
/// health, and how many don't. A drive without SMART (a VM's disk, most
/// USB enclosures) or one udisks2 hasn't read yet is counted, not graded:
/// it can't say anything, which is not the same as saying it's fine.
fn read_drive_health(managed: &serde_json::Value) -> (Vec<DriveHealth>, usize) {
    let objects = managed.get("data").and_then(|d| d.get(0)).and_then(|o| o.as_object());
    let (mut drives, mut silent) = (Vec::new(), 0);
    for (path, ifaces) in objects.into_iter().flatten() {
        if ifaces.get(UDISKS_DRIVE).is_none() {
            continue;
        }
        let text = |iface, name| {
            busctl_prop(ifaces, iface, name).and_then(|v| v.as_str()).unwrap_or("").trim()
        };
        let number = |iface, name| busctl_prop(ifaces, iface, name).and_then(|v| v.as_i64());
        let model = text(UDISKS_DRIVE, "Model");
        let name = if model.is_empty() { text(UDISKS_DRIVE, "Id") } else { model };
        let mut drive = DriveHealth {
            path: path.clone(),
            name: if name.is_empty() { "a drive".into() } else { name.to_string() },
            bad_sectors: -1,
            attrs_failing: -1,
            ..Default::default()
        };
        if ifaces.get(UDISKS_NVME).is_some() && number(UDISKS_NVME, "SmartUpdated") > Some(0) {
            drive.nvme = true;
            drive.selftest = text(UDISKS_NVME, "SmartSelftestStatus").to_string();
            drive.critical = busctl_prop(ifaces, UDISKS_NVME, "SmartCriticalWarning")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|w| w.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
        } else if busctl_prop(ifaces, UDISKS_ATA, "SmartEnabled").and_then(|v| v.as_bool())
            == Some(true)
            && number(UDISKS_ATA, "SmartUpdated") > Some(0)
        {
            drive.failing = busctl_prop(ifaces, UDISKS_ATA, "SmartFailing")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            drive.bad_sectors = number(UDISKS_ATA, "SmartNumBadSectors").unwrap_or(-1);
            drive.attrs_failing = number(UDISKS_ATA, "SmartNumAttributesFailing").unwrap_or(-1);
            drive.selftest = text(UDISKS_ATA, "SmartSelftestStatus").to_string();
        } else {
            silent += 1;
            continue;
        }
        drives.push(drive);
    }
    (drives, silent)
}

/// Wear and data errors from `SmartGetAttributes` on an NVMe controller.
fn nvme_wear(attrs: &serde_json::Value) -> (Option<u64>, Option<u64>) {
    let attrs = attrs.get("data").and_then(|d| d.get(0));
    let value = |name| attrs?.get(name)?.get("data")?.as_u64();
    (value("percent_used"), value("media_errors"))
}

/// What's wrong with one drive, worst first, each with its grade.
fn drive_problems(d: &DriveHealth) -> Vec<(Grade, String)> {
    let mut out = Vec::new();
    for warning in &d.critical {
        let (grade, words) = match warning.as_str() {
            "spare" => (Grade::Fail, "is running out of spare blocks".to_string()),
            "degraded" => (Grade::Fail, "reports its reliability is degraded".to_string()),
            "readonly" => (Grade::Fail, "has switched itself to read-only".to_string()),
            "volatile_mem" => (Grade::Fail, "reports its backup memory failed".to_string()),
            "pmr_readonly" => (Grade::Fail, "reports its persistent memory failed".to_string()),
            // Over or under its temperature limit: real, and often
            // passing, so it warns rather than fails.
            "temperature" => (Grade::Warn, "is outside its safe temperature".to_string()),
            other => (Grade::Fail, format!("reports a critical warning ({other})")),
        };
        out.push((grade, words));
    }
    if d.failing {
        out.push((Grade::Fail, "says it's about to fail".into()));
    }
    match d.selftest.as_str() {
        // ATA's failures are error_*; NVMe's are the segment failures.
        s if s.starts_with("error_") || s == "known_seg_fail" || s == "unknown_seg_fail" => {
            out.push((Grade::Fail, "failed its last self-test".into()))
        }
        "fatal" | "fatal_error" => {
            out.push((Grade::Warn, "couldn't finish its last self-test".into()))
        }
        _ => {}
    }
    if d.bad_sectors > 0 {
        out.push((Grade::Warn, format!("has {} bad sectors", d.bad_sectors)));
    }
    if d.attrs_failing > 0 {
        out.push((
            Grade::Warn,
            format!("has {} health readings past their limit", d.attrs_failing),
        ));
    }
    if let Some(errors) = d.media_errors.filter(|&e| e > 0) {
        out.push((Grade::Warn, format!("has recorded {errors} data errors")));
    }
    if let Some(wear) = d.wear.filter(|&w| w >= 90) {
        out.push((Grade::Warn, format!("is {wear}% worn")));
    }
    out
}

/// The drive health check's verdict, from what udisks2 reported.
fn grade_drive_health(drives: &[DriveHealth], silent: usize) -> (Grade, String, Option<Action>) {
    let mut worst = Grade::Ok;
    let mut troubled = Vec::new();
    for d in drives {
        let problems = drive_problems(d);
        if problems.is_empty() {
            continue;
        }
        if problems.iter().any(|(g, _)| matches!(g, Grade::Fail)) {
            worst = Grade::Fail;
        } else if matches!(worst, Grade::Ok) {
            worst = Grade::Warn;
        }
        let words: Vec<&str> = problems.iter().map(|(_, w)| w.as_str()).collect();
        troubled.push(format!("{} {}", d.name, and_list(&words)));
    }
    let quiet = match silent {
        0 => String::new(),
        1 => "1 drive can't report its health".into(),
        n => format!("{n} drives can't report their health"),
    };
    if troubled.is_empty() {
        let worn = |d: &DriveHealth| d.wear.map(|w| format!(" ({w}% worn)")).unwrap_or_default();
        let healthy = match drives {
            [] => String::new(),
            [d] => format!("{} is healthy{}", d.name, worn(d)),
            _ => {
                let named: Vec<String> =
                    drives.iter().map(|d| format!("{}{}", d.name, worn(d))).collect();
                format!("{} are healthy", and_list(&named))
            }
        };
        let detail = match (healthy.is_empty(), quiet.is_empty()) {
            (true, true) => "No drives found".to_string(),
            (true, false) => {
                format!("{quiet}, which is normal in a VM or a USB enclosure")
            }
            (false, true) => healthy,
            (false, false) => format!("{healthy}; {quiet}"),
        };
        return (Grade::Ok, detail, None);
    }
    let mut detail = troubled.join("; ");
    truncate_to(&mut detail, 300);
    let fix = matches!(worst, Grade::Fail).then(|| {
        Action::new(
            "backup",
            "kuma backup",
            "copies your files to your backup now; then replace the drive",
        )
    });
    (worst, detail, fix)
}

/// Drive health, as udisks2 already reads it (#157). Read-only: doctor
/// never starts a self-test or refreshes SMART data, so the answer is
/// as fresh as udisks2's own polling.
fn check_drive_health(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // Not every image carries udisks2. Without it there's no question to
    // ask, and warning would grade the image's shape, not the drives.
    if !Path::new("/usr/libexec/udisks2/udisksd").exists() {
        return;
    }
    let busctl = |args: &[&str]| {
        let mut all = vec!["busctl", "--system", "--json=short"];
        all.push("--allow-interactive-authorization=no");
        all.extend_from_slice(args);
        host_output(&all).ok().and_then(|out| serde_json::from_str::<serde_json::Value>(&out).ok())
    };
    let Some(managed) = busctl(&[
        "call",
        UDISKS,
        "/org/freedesktop/UDisks2",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
    ]) else {
        // A failed read isn't a healthy drive.
        report(
            Grade::Warn,
            "drive health",
            "Couldn't ask udisks2 about your drives, so their health wasn't checked".into(),
            None,
        );
        return;
    };
    let (mut drives, silent) = read_drive_health(&managed);
    for drive in drives.iter_mut().filter(|d| d.nvme) {
        let attrs =
            busctl(&["call", UDISKS, &drive.path, UDISKS_NVME, "SmartGetAttributes", "a{sv}", "0"]);
        if let Some(attrs) = attrs {
            (drive.wear, drive.media_errors) = nvme_wear(&attrs);
        }
    }
    let (grade, detail, fix) = grade_drive_health(&drives, silent);
    report(grade, "drive health", detail, fix);
}

/// One firmware update fwupd offers: a device, the version it runs,
/// and the newest release for it.
#[derive(Debug, PartialEq)]
struct FirmwareUpdate {
    device: String,
    from: String,
    to: String,
    reboot: bool,
    urgent: bool,
}

/// What `fwupdmgr get-updates --json` answered.
#[derive(Debug, PartialEq)]
enum FirmwareAnswer {
    Updates(Vec<FirmwareUpdate>),
    /// fwupdmgr's "nothing to do" (exit 2): no device has an update.
    Nothing,
    Failed,
}

/// When fwupd last downloaded its list of updates.
#[derive(Debug, PartialEq)]
enum FirmwareList {
    /// No download source is turned on, so no list ever arrives.
    Off,
    Never,
    At(u64),
}

/// The answer, from fwupdmgr's exit code and stdout. JSON wins when it
/// parses, because that's the document; exit 2 without one is "nothing
/// to do", and anything else is a failure, never a clean bill.
fn read_firmware_updates(code: Option<i32>, stdout: &str) -> FirmwareAnswer {
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(stdout) else {
        return if code == Some(2) { FirmwareAnswer::Nothing } else { FirmwareAnswer::Failed };
    };
    let Some(devices) = doc["Devices"].as_array() else { return FirmwareAnswer::Failed };
    let updates = devices
        .iter()
        .filter_map(|dev| {
            // fwupd lists the newest release first.
            let release = dev["Releases"].as_array()?.first()?;
            let flags = dev["Flags"].as_array();
            Some(FirmwareUpdate {
                device: dev["Name"].as_str().unwrap_or("A device").to_string(),
                from: dev["Version"].as_str().unwrap_or("?").to_string(),
                to: release["Version"].as_str().unwrap_or("?").to_string(),
                reboot: flags.is_some_and(|f| f.iter().any(|x| x == "needs-reboot")),
                urgent: matches!(release["Urgency"].as_str(), Some("high" | "critical")),
            })
        })
        .collect();
    FirmwareAnswer::Updates(updates)
}

/// The newest refresh among fwupd's turned-on download sources, from
/// `fwupdmgr get-remotes --json`. A remote that never refreshed has an
/// Mtime of -1.
fn firmware_list_age(remotes: &serde_json::Value) -> FirmwareList {
    let downloads: Vec<&serde_json::Value> = remotes["Remotes"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|r| r["Kind"] == "download" && r["Enabled"].as_bool() == Some(true))
                .collect()
        })
        .unwrap_or_default();
    if downloads.is_empty() {
        return FirmwareList::Off;
    }
    match downloads.iter().filter_map(|r| r["Mtime"].as_i64()).filter(|m| *m > 0).max() {
        Some(mtime) => FirmwareList::At(mtime as u64),
        None => FirmwareList::Never,
    }
}

/// Older than this, the list may be missing updates: fwupd refreshes it
/// daily, so a month means the refresh has stopped working.
const FIRMWARE_LIST_STALE_SECS: u64 = 30 * 86400;

fn grade_firmware(
    answer: &FirmwareAnswer,
    list: &FirmwareList,
    now: u64,
) -> (Grade, String, Option<Action>) {
    let refresh = || {
        Some(Action::new(
            "refresh",
            "fwupdmgr refresh",
            "downloads the newest list of firmware updates",
        ))
    };
    let age = match list {
        FirmwareList::At(at) => Some(now.saturating_sub(*at)),
        _ => None,
    };
    let stale = age.filter(|a| *a > FIRMWARE_LIST_STALE_SECS);
    match (answer, list) {
        (FirmwareAnswer::Failed, _) => (
            Grade::Warn,
            "Couldn't ask fwupd for firmware updates, so they weren't checked".into(),
            None,
        ),
        (_, FirmwareList::Off) => (
            Grade::Ok,
            "fwupd's download source is turned off, so firmware updates aren't checked".into(),
            None,
        ),
        (FirmwareAnswer::Updates(updates), _) if !updates.is_empty() => {
            let named: Vec<String> = updates
                .iter()
                .map(|u| {
                    let notes: Vec<&str> = [(u.urgent, "urgent"), (u.reboot, "needs a restart")]
                        .into_iter()
                        .filter_map(|(on, word)| on.then_some(word))
                        .collect();
                    let notes =
                        if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) };
                    format!("{} {} → {}{notes}", u.device, u.from, u.to)
                })
                .collect();
            let mut detail = format!(
                "{} waiting: {}",
                counted(updates.len(), "firmware update", "firmware updates"),
                named.join("; ")
            );
            if let Some(stale) = stale {
                detail.push_str(&format!(
                    ". fwupd's list is {} old, so there may be more",
                    human_age(stale)
                ));
            }
            truncate_to(&mut detail, 300);
            let fix = Action::new(
                "firmware",
                "fwupdmgr update",
                "installs them; some need a restart, and firmware can't be rolled back like the system can",
            );
            (Grade::Warn, detail, Some(fix))
        }
        (_, FirmwareList::Never) => (
            Grade::Warn,
            "fwupd hasn't downloaded its list of firmware updates yet, so kuma can't tell whether any are waiting".into(),
            refresh(),
        ),
        _ => match stale {
            Some(stale) => (
                Grade::Warn,
                format!(
                    "fwupd's list of firmware updates is {} old, so newer updates may be missing",
                    human_age(stale)
                ),
                refresh(),
            ),
            None => (
                Grade::Ok,
                format!(
                    "No firmware updates are waiting (fwupd's list is {} old)",
                    human_age(age.unwrap_or(0))
                ),
                None,
            ),
        },
    }
}

/// Firmware updates, as fwupd already knows them (#151). Read-only:
/// doctor never refreshes the list or installs anything, so this costs
/// two quick calls to fwupdmgr.
fn check_firmware(report: &mut impl FnMut(Grade, &str, String, Option<Action>)) {
    // An image without fwupd has nothing to ask.
    if !Path::new("/usr/libexec/fwupd/fwupd").exists() {
        return;
    }
    let (code, stdout) = host_output_code(&[
        "fwupdmgr",
        "get-updates",
        "--json",
        "--no-metadata-check",
        "--no-unreported-check",
    ])
    .unwrap_or((None, String::new()));
    let answer = read_firmware_updates(code, &stdout);
    let list = host_output(&["fwupdmgr", "get-remotes", "--json"])
        .ok()
        .and_then(|out| serde_json::from_str::<serde_json::Value>(&out).ok())
        .map(|remotes| firmware_list_age(&remotes))
        .unwrap_or(FirmwareList::Never);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (grade, detail, fix) = grade_firmware(&answer, &list, now);
    report(grade, "firmware", detail, fix);
}

#[cfg(test)]
mod tests {
    fn fw_update(device: &str, from: &str, to: &str) -> FirmwareUpdate {
        FirmwareUpdate {
            device: device.into(),
            from: from.into(),
            to: to.into(),
            reboot: false,
            urgent: false,
        }
    }

    #[test]
    fn fwupds_answer_reads_as_updates_nothing_or_a_failure() {
        // Trimmed from a real 45.10.0 machine with a pending dbx update.
        let doc = r#"{"Devices":[{"Name":"UEFI dbx","Version":"20250902",
            "Flags":["internal","updatable","needs-reboot"],
            "Releases":[{"Version":"20260707","Urgency":"high"},{"Version":"20250902"}]},
            {"Name":"Touchpad","Version":"1.0","Flags":[]}]}"#;
        assert_eq!(
            read_firmware_updates(Some(0), doc),
            FirmwareAnswer::Updates(vec![FirmwareUpdate {
                reboot: true,
                urgent: true,
                ..fw_update("UEFI dbx", "20250902", "20260707")
            }]),
            "a device with no releases has nothing to offer"
        );
        assert_eq!(read_firmware_updates(Some(2), ""), FirmwareAnswer::Nothing);
        assert_eq!(read_firmware_updates(Some(1), "error"), FirmwareAnswer::Failed);
        assert_eq!(read_firmware_updates(None, ""), FirmwareAnswer::Failed);
    }

    #[test]
    fn the_list_age_comes_from_turned_on_download_sources() {
        let remotes = |entries: &str| -> serde_json::Value {
            serde_json::from_str(&format!(r#"{{"Remotes":[{entries}]}}"#)).unwrap()
        };
        let dir = r#"{"Kind":"directory","Enabled":true,"Mtime":0}"#;
        let off = r#"{"Kind":"download","Enabled":false,"Mtime":-1}"#;
        let lvfs = |mtime: i64| format!(r#"{{"Kind":"download","Enabled":true,"Mtime":{mtime}}}"#);
        assert_eq!(firmware_list_age(&remotes(&format!("{dir},{off}"))), FirmwareList::Off);
        assert_eq!(
            firmware_list_age(&remotes(&format!("{dir},{}", lvfs(-1)))),
            FirmwareList::Never
        );
        assert_eq!(
            firmware_list_age(&remotes(&format!("{off},{}", lvfs(1_796_293_038)))),
            FirmwareList::At(1_796_293_038)
        );
    }

    #[test]
    fn firmware_grades_say_what_is_waiting_and_never_guess() {
        let now = 1_796_360_215;
        let fresh = FirmwareList::At(now - 3600);
        let dbx = FirmwareUpdate {
            reboot: true,
            urgent: true,
            ..fw_update("UEFI dbx", "20250902", "20260707")
        };
        let (grade, detail, fix) = grade_firmware(&FirmwareAnswer::Updates(vec![dbx]), &fresh, now);
        assert!(matches!(grade, Grade::Warn));
        assert_eq!(
            detail,
            "1 firmware update waiting: UEFI dbx 20250902 → 20260707 (urgent, needs a restart)"
        );
        assert_eq!(fix.unwrap().cmd, "fwupdmgr update");

        let (grade, detail, fix) = grade_firmware(&FirmwareAnswer::Nothing, &fresh, now);
        assert!(matches!(grade, Grade::Ok));
        assert_eq!(detail, "No firmware updates are waiting (fwupd's list is 1 hour old)");
        assert!(fix.is_none());
        let empty = FirmwareAnswer::Updates(Vec::new());
        assert!(matches!(grade_firmware(&empty, &fresh, now).0, Grade::Ok));

        // "Couldn't check" is never "up to date".
        let (grade, _, fix) = grade_firmware(&FirmwareAnswer::Nothing, &FirmwareList::Never, now);
        assert!(matches!(grade, Grade::Warn));
        assert_eq!(fix.unwrap().cmd, "fwupdmgr refresh");
        let old = FirmwareList::At(now - 40 * 86400);
        let (grade, detail, _) = grade_firmware(&FirmwareAnswer::Nothing, &old, now);
        assert!(matches!(grade, Grade::Warn));
        assert!(detail.contains("40 days old"), "{detail}");
        let (grade, detail, _) =
            grade_firmware(&FirmwareAnswer::Updates(vec![fw_update("SSD", "1", "2")]), &old, now);
        assert!(matches!(grade, Grade::Warn));
        assert!(detail.ends_with("40 days old, so there may be more"), "{detail}");
        assert!(matches!(grade_firmware(&FirmwareAnswer::Failed, &fresh, now).0, Grade::Warn));

        // Turned off on purpose isn't a problem to fix.
        assert!(matches!(
            grade_firmware(&FirmwareAnswer::Nothing, &FirmwareList::Off, now).0,
            Grade::Ok
        ));
    }

    #[test]
    fn diff_does_not_say_matches_over_a_list_of_kept_apps() {
        let path = Path::new("/home/me/.config/kuma/kuma.toml");
        assert!(diff_summary(path, 0).contains("kuma has nothing to change"));
        let kept = diff_summary(path, 26);
        assert!(!kept.contains("matches"), "{kept}");
        assert!(kept.contains("The 26 above aren't in it"), "{kept}");
        assert!(diff_summary(path, 1).contains("The one above isn't in it"));
    }

    fn finding(grade: Grade, name: &str, detail: &str, fix: Option<Action>) -> Finding {
        Finding { grade, name: name.into(), detail: detail.into(), fix }
    }

    const PLAIN: Style = Style { color: false };

    #[test]
    fn doctor_leads_with_problems_and_sums_up_the_rest() {
        let findings = vec![
            finding(Grade::Ok, "deployment", "rollback available", None),
            finding(Grade::Ok, "disk", "36% used", None),
            finding(Grade::Warn, "drive health", "Example SSD has 3 bad sectors", None),
            finding(
                Grade::Fail,
                "signatures",
                "Unsigned images are accepted",
                Some(Action::new("repair", "kuma upgrade", "put the policy back")),
            ),
            finding(Grade::Ok, "nostr", "signer unlocked", None),
        ];
        let out = render_doctor(&findings, false, PLAIN);
        assert_eq!(
            out,
            "1 problem and 1 thing that needs attention.\n\n\
             fail  Update signatures\n      Unsigned images are accepted.\n      \
             Fix: kuma upgrade\n           Put the policy back.\n\n\
             warn  Drive health\n      Example SSD has 3 bad sectors.\n\n\
             ok    System     rollback\n\
             ok    Nostr      signer and relays\n\n\
             Run kuma doctor --all to see every check.\n"
        );
    }

    #[test]
    fn doctor_all_lists_every_check_under_its_group() {
        let findings = vec![
            finding(Grade::Ok, "disk", "36% used", None),
            finding(Grade::Ok, "deployment", "Rollback available", None),
            finding(Grade::Ok, "a check nobody filed", "Still shown", None),
        ];
        let out = render_doctor(&findings, true, PLAIN);
        assert_eq!(
            out,
            "Everything looks good.\n\nSystem\n  ok    Rollback available\n  ok    Still shown\n\n\
             Storage\n  ok    36% used\n\n"
        );
    }

    #[test]
    fn every_check_doctor_reports_has_a_group() {
        // A check missing from check_meta prints under System with its
        // raw name; this keeps new checks from landing there unnoticed.
        let source = include_str!("inspect.rs");
        let body = &source[..source.find("#[cfg(test)]\nmod tests {").unwrap()];
        let mut names: Vec<&str> = Vec::new();
        for (at, _) in body.match_indices("report(") {
            let rest = &body[at + "report(".len()..];
            let Some(comma) = rest.find(',') else { continue };
            let grade = rest[..comma].trim();
            if !grade.starts_with("Grade::") && grade != "grade" {
                continue;
            }
            let after = rest[comma + 1..].trim_start();
            if let Some(quoted) = after.strip_prefix('"') {
                names.push(&quoted[..quoted.find('"').unwrap()]);
            }
        }
        for sync in &SYNCS {
            names.push(sync.name);
        }
        names.push("user");
        assert!(names.len() > 30, "found {names:?}");
        for name in names {
            assert!(check_meta(name).is_some(), "doctor check {name:?} has no group");
        }
    }

    #[test]
    fn headlines_count_in_words() {
        assert_eq!(doctor_headline(0, 0, PLAIN), "Everything looks good.");
        assert_eq!(doctor_headline(0, 2, PLAIN), "2 things need attention.");
        assert_eq!(doctor_headline(2, 0, PLAIN), "2 problems.");
        assert_eq!(doctor_headline(1, 2, PLAIN), "1 problem and 2 things that need attention.");
        let red = doctor_headline(1, 0, Style { color: true });
        assert_eq!(red, "\x1b[1;31m1 problem.\x1b[0m");
    }

    /// udisks2's GetManagedObjects answer as busctl prints it, for one
    /// drive with these interfaces.
    fn udisks_answer(drives: &[(&str, serde_json::Value)]) -> serde_json::Value {
        let mut objects = serde_json::Map::new();
        for (path, ifaces) in drives {
            objects.insert(path.to_string(), ifaces.clone());
        }
        serde_json::json!({ "type": "a{oa{sa{sv}}}", "data": [objects] })
    }

    fn nvme(critical: &[&str], selftest: &str) -> serde_json::Value {
        serde_json::json!({
            "org.freedesktop.UDisks2.Drive": {
                "Model": { "type": "s", "data": "Example NVMe 512GB" },
                "Id": { "type": "s", "data": "Example-NVMe-512GB-1" },
            },
            "org.freedesktop.UDisks2.NVMe.Controller": {
                "SmartUpdated": { "type": "t", "data": 1796351984u64 },
                "SmartCriticalWarning": { "type": "as", "data": critical },
                "SmartSelftestStatus": { "type": "s", "data": selftest },
            },
        })
    }

    fn ata(failing: bool, bad: i64, attrs: i64, selftest: &str) -> serde_json::Value {
        serde_json::json!({
            "org.freedesktop.UDisks2.Drive": {
                "Model": { "type": "s", "data": "Example SATA SSD" },
            },
            "org.freedesktop.UDisks2.Drive.Ata": {
                "SmartSupported": { "type": "b", "data": true },
                "SmartEnabled": { "type": "b", "data": true },
                "SmartUpdated": { "type": "t", "data": 1796351984u64 },
                "SmartFailing": { "type": "b", "data": failing },
                "SmartNumBadSectors": { "type": "x", "data": bad },
                "SmartNumAttributesFailing": { "type": "i", "data": attrs },
                "SmartSelftestStatus": { "type": "s", "data": selftest },
            },
        })
    }

    fn silent_disk() -> serde_json::Value {
        serde_json::json!({
            "org.freedesktop.UDisks2.Drive": { "Model": { "type": "s", "data": "QEMU HARDDISK" } },
        })
    }

    fn graded(drives: &[(&str, serde_json::Value)]) -> (Grade, String, Option<Action>) {
        let (drives, silent) = read_drive_health(&udisks_answer(drives));
        grade_drive_health(&drives, silent)
    }

    #[test]
    fn a_healthy_nvme_drive_grades_ok_and_names_its_wear() {
        let (drives, silent) = read_drive_health(&udisks_answer(&[("/d/1", nvme(&[], "success"))]));
        assert_eq!(silent, 0);
        let mut drives = drives;
        // The shape SmartGetAttributes answers in, measured on a real drive.
        let attrs = serde_json::json!({ "type": "a{sv}", "data": [{
            "percent_used": { "type": "y", "data": 8 },
            "media_errors": { "type": "t", "data": 0 },
            "avail_spare": { "type": "y", "data": 100 },
        }]});
        (drives[0].wear, drives[0].media_errors) = nvme_wear(&attrs);
        let (grade, detail, fix) = grade_drive_health(&drives, silent);
        assert!(matches!(grade, Grade::Ok), "{detail}");
        assert_eq!(detail, "Example NVMe 512GB is healthy (8% worn)");
        assert!(fix.is_none());
    }

    #[test]
    fn a_failing_drive_fails_and_says_to_back_up() {
        for drive in [
            nvme(&["spare"], "success"),
            nvme(&["readonly"], "success"),
            nvme(&[], "known_seg_fail"),
            ata(true, 0, 0, "success"),
            ata(false, 0, 0, "error_read"),
        ] {
            let (grade, detail, fix) = graded(&[("/d/1", drive)]);
            assert!(matches!(grade, Grade::Fail), "{detail}");
            assert_eq!(fix.expect("a failing drive names a fix").cmd, "kuma backup");
        }
    }

    #[test]
    fn early_signs_warn_without_a_fix() {
        for (drive, says) in [
            (nvme(&["temperature"], "success"), "outside its safe temperature"),
            (nvme(&[], "fatal_error"), "couldn't finish its last self-test"),
            (ata(false, 12, 0, "success"), "has 12 bad sectors"),
            (ata(false, 0, 2, "success"), "2 health readings past their limit"),
            (ata(false, 0, 0, "fatal"), "couldn't finish its last self-test"),
        ] {
            let (grade, detail, fix) = graded(&[("/d/1", drive)]);
            assert!(matches!(grade, Grade::Warn), "{detail}");
            assert!(detail.contains(says), "{detail}");
            assert!(fix.is_none(), "{detail}");
        }
        let worn =
            DriveHealth { name: "Worn".into(), nvme: true, wear: Some(93), ..Default::default() };
        let (grade, detail, _) = grade_drive_health(&[worn], 0);
        assert!(matches!(grade, Grade::Warn));
        assert_eq!(detail, "Worn is 93% worn");
    }

    #[test]
    fn drives_that_cant_report_are_counted_not_graded() {
        // A VM's disk has no SMART: the smoke VMs must stay green.
        let (grade, detail, _) = graded(&[("/d/1", silent_disk())]);
        assert!(matches!(grade, Grade::Ok), "{detail}");
        assert!(detail.contains("can't report its health"), "{detail}");
        // SMART that is off, or never read, says nothing either.
        let mut off = ata(true, 5, 5, "error_read");
        off["org.freedesktop.UDisks2.Drive.Ata"]["SmartEnabled"]["data"] = false.into();
        let mut unread = nvme(&["spare"], "success");
        unread["org.freedesktop.UDisks2.NVMe.Controller"]["SmartUpdated"]["data"] = 0.into();
        let (grade, detail, _) = graded(&[("/d/1", off), ("/d/2", unread)]);
        assert!(matches!(grade, Grade::Ok), "{detail}");
        assert!(detail.starts_with("2 drives can't report"), "{detail}");
        let (grade, detail, _) = graded(&[]);
        assert!(matches!(grade, Grade::Ok));
        assert_eq!(detail, "No drives found");
    }

    #[test]
    fn only_the_troubled_drive_is_named() {
        let (grade, detail, _) =
            graded(&[("/d/1", nvme(&[], "success")), ("/d/2", ata(true, 3, 0, "success"))]);
        assert!(matches!(grade, Grade::Fail));
        assert_eq!(detail, "Example SATA SSD says it's about to fail and has 3 bad sectors");
    }

    /// The oo7 posture table's rows, held the way the routing table's
    /// rows are: absent grades nothing, the maintained stay lane reads
    /// green with its reason named, and the flip — a live daemon beside
    /// gnome-keyring — warns without a fix action, because the cure is
    /// issue #43's lane, not a command.
    /// The base-drift table's rows: the 44.2.0 question asked of two
    /// facts that can each be missing. Nothing compares until both
    /// exist, equal is the quiet healthy answer, and a difference is
    /// the machine's base-move story in one clause.
    #[test]
    fn the_base_drift_rows() {
        assert!(base_moved(None, None).is_none(), "no record, no stamp: nothing to compare");
        assert!(
            base_moved(Some("localhost/kuma-base:mabc"), None).is_none(),
            "no stamp grades nothing"
        );
        assert!(
            base_moved(None, Some("localhost/kuma-base:mabc")).is_none(),
            "no record grades nothing"
        );
        assert!(
            base_moved(Some("localhost/kuma-base:mabc"), Some("localhost/kuma-base:mabc"))
                .is_none(),
            "an unchanged base is the quiet answer the provenance line already carries"
        );
        let clause = base_moved(
            Some("localhost/kuma-base:m000000000000"),
            Some("localhost/kuma-base:m111111111111"),
        )
        .expect("a difference is the finding");
        assert!(clause.contains("m000000000000"), "names what it was: {clause}");
        assert!(clause.contains("m111111111111"), "names what it is now: {clause}");
        assert!(clause.contains("base has changed since"), "{clause}");
        // A stamp an empty file would make must not read as a base.
        assert!(base_moved(Some("x"), Some("")).is_none(), "an empty stamp is the absence");
    }

    #[test]
    fn faillock_is_graded_only_where_the_image_has_it() {
        let limited = "auth required pam_faillock.so preauth silent\n\
                       auth sufficient pam_unix.so nullok\n\
                       auth required pam_faillock.so authfail\n\
                       account required pam_faillock.so\n";
        let open = "auth sufficient pam_fprintd.so\nauth sufficient pam_unix.so nullok\n";
        assert!(has_faillock(limited));
        assert!(!has_faillock(open));
        // any one line missing, or only in a comment, is not a limit
        for line in limited.lines().filter(|line| line.contains("faillock")) {
            assert!(!has_faillock(&limited.replace(line, "")), "{line}");
            assert!(!has_faillock(&limited.replace(line, &format!("# {line}"))), "{line}");
        }

        let dir = tempfile::tempdir().unwrap();
        let (image, live) = (dir.path().join("usr"), dir.path().join("live"));
        let shipped = image.join("etc/authselect");
        let local = live.join("etc/pam.d");
        std::fs::create_dir_all(&shipped).unwrap();
        std::fs::create_dir_all(&local).unwrap();
        let write = |dir: &Path, system: &str, password: &str| {
            std::fs::write(dir.join("system-auth"), system).unwrap();
            std::fs::write(dir.join("password-auth"), password).unwrap();
        };
        let grade = || {
            let mut found = Vec::new();
            check_faillock(&image, &live, &mut |grade, _, detail, fix| {
                assert!(fix.is_none(), "it only warns");
                found.push((grade, detail));
            });
            assert!(found.len() <= 1);
            found.pop()
        };

        // no image copy to compare with, then an image without the limit
        write(&local, open, open);
        assert!(grade().is_none());
        write(&shipped, open, open);
        assert!(grade().is_none());

        write(&shipped, limited, limited);
        let (warned, detail) = grade().unwrap();
        assert!(matches!(warned, Grade::Warn));
        assert!(detail.contains("/etc/pam.d/system-auth or /etc/pam.d/password-auth"));

        write(&local, limited, open);
        assert_eq!(faillock_gaps(&image, &live).unwrap(), ["password-auth"]);
        write(&local, limited, limited);
        assert!(matches!(grade().unwrap().0, Grade::Ok));

        // a file that can't be read is not one that limits anything
        std::fs::remove_file(local.join("system-auth")).unwrap();
        assert_eq!(faillock_gaps(&image, &live).unwrap(), ["system-auth"]);
    }

    #[test]
    fn the_oo7_posture_rows() {
        assert!(
            oo7_posture(false, false).is_none(),
            "a base without the transitive pull grades nothing"
        );
        assert!(
            oo7_posture(false, true).is_none(),
            "an absent daemon cannot be enabled into a finding"
        );
        let (inert_grade, inert_detail) =
            oo7_posture(true, false).expect("the stay lane is a finding");
        assert!(
            matches!(inert_grade, Grade::Ok),
            "the maintained posture is healthy: {inert_grade:?}"
        );
        assert!(inert_detail.contains("turned off"), "{inert_detail}");
        assert!(
            inert_detail.contains("GNOME Keyring"),
            "the message names what owns the surface: {inert_detail}"
        );
        let (flip_grade, flip_detail) = oo7_posture(true, true).expect("the flip is a finding");
        assert!(
            matches!(flip_grade, Grade::Warn),
            "the machine boots; the posture is what moved: {flip_grade:?}"
        );
        assert!(flip_detail.contains("turned on"), "{flip_detail}");
    }

    /// The enablement detector against the shapes a bootc image or a
    /// machine command can carry: the baked wants symlink, the
    /// machine-set one, the preset's enable line — and the near misses
    /// that must not read as enablement.
    #[test]
    fn the_oo7_enablement_detector_reads_both_roads() {
        let dir = tempfile::tempdir().unwrap();
        let baked = dir.path().join("usr/lib/systemd/user");
        let etc = dir.path().join("etc/systemd/user");
        let baked_presets = dir.path().join("usr/lib/systemd/user-preset");
        let empty: &[&Path] = &[];
        assert!(!oo7_user_enablement(empty, empty), "nothing anywhere is not enablement");

        // The baked wants symlink: what a scriptlet's enablement would
        // leave if a base update ever started applying it.
        std::fs::create_dir_all(baked.join("default.target.wants")).unwrap();
        std::os::unix::fs::symlink(
            "/usr/lib/systemd/user/oo7-daemon.service",
            baked.join("default.target.wants/oo7-daemon.service"),
        )
        .unwrap();
        assert!(
            oo7_user_enablement(&[baked.as_path()], empty),
            "a baked wants symlink is enablement"
        );

        // The machine-set shape, one directory over.
        std::fs::create_dir_all(etc.join("graphical-session.target.wants")).unwrap();
        std::os::unix::fs::symlink(
            "/usr/lib/systemd/user/oo7-daemon.service",
            etc.join("graphical-session.target.wants/oo7-daemon.service"),
        )
        .unwrap();
        assert!(
            oo7_user_enablement(&[baked.as_path(), etc.as_path()], empty),
            "a machine-set wants symlink is enablement too"
        );

        // The preset road: an enable line naming the unit.
        std::fs::create_dir_all(&baked_presets).unwrap();
        std::fs::write(
            baked_presets.join("90-oo7.preset"),
            "# a comment\nenable oo7-daemon.service\n",
        )
        .unwrap();
        assert!(
            oo7_user_enablement(empty, &[baked_presets.as_path()]),
            "a preset's enable line is enablement"
        );

        // Near misses: a preset line for another unit, a commented
        // enable line, and disable is the opposite of enable.
        std::fs::write(baked_presets.join("90-oo7.preset"), "enable some-other.service\n").unwrap();
        assert!(
            !oo7_user_enablement(empty, &[baked_presets.as_path()]),
            "another unit's enable line is not oo7's"
        );
        std::fs::write(baked_presets.join("90-oo7.preset"), "# enable oo7-daemon.service\n")
            .unwrap();
        assert!(
            !oo7_user_enablement(empty, &[baked_presets.as_path()]),
            "a commented enable line enables nothing"
        );
        std::fs::write(baked_presets.join("90-oo7.preset"), "disable oo7-daemon.service\n")
            .unwrap();
        assert!(
            !oo7_user_enablement(empty, &[baked_presets.as_path()]),
            "disable is the opposite of enable"
        );
    }

    use super::*;

    /// Doctor wants every store the system was built with, and Orchard
    /// only when an app comes from it. A store only the account's file
    /// names is waiting for an update, which the setup check reports.
    #[test]
    fn doctor_wants_the_built_stores_and_orchard_when_used() {
        let built: std::collections::BTreeMap<String, String> =
            [("mine".to_string(), "oci+https://registry.example.com".to_string())].into();
        let list = vec!["org.mozilla.firefox".to_string(), "other:io.example.App".to_string()];
        assert_eq!(needed_remotes(&built, &list), ["mine".to_string()].into());
        let list = vec!["orchard-rocks:io.github.Letdown2491.satori".to_string()];
        assert_eq!(
            needed_remotes(&Default::default(), &list),
            ["orchard-rocks".to_string()].into()
        );
        assert!(needed_remotes(&Default::default(), &[]).is_empty());
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// The lines below are the watcher's own failure vocabulary,
    /// copied from the idle module's log calls. The parse takes the
    /// LAST failure line, because a later failure replaces an earlier
    /// one as this moment's answer, and reads a healthy journal — which
    /// says nothing about idle at all — as healthy: a watcher that logs
    /// nothing is the one that is working. There is no "started fine"
    /// line to look for; silence is the success signal.
    #[test]
    fn the_last_word_about_the_idle_watcher_is_the_one_that_counts() {
        // a failure is the finding
        assert_eq!(
            idle_watcher_failure("idle watcher stopped: connection closed"),
            Some("idle watcher stopped: connection closed".to_string())
        );
        // the protocol-missing line is the same finding in other words
        assert_eq!(
            idle_watcher_failure(
                "the compositor does not advertise ext-idle-notify-v1; idle locking is off"
            ),
            Some(
                "the compositor does not advertise ext-idle-notify-v1; idle locking is off"
                    .to_string()
            )
        );
        // silence is health
        assert_eq!(idle_watcher_failure("hot reload: reloaded\nbar started"), None);
        // the last word wins: the newest failure is the live one
        assert_eq!(
            idle_watcher_failure(
                "idle watcher stopped: connection closed\n\
                 idle watcher stopped: compositor went away"
            ),
            Some("idle watcher stopped: compositor went away".to_string())
        );
    }

    /// The shell's [idle] section is optional and partial-tolerant: a
    /// config that predates it, or names only some keys, must read as
    /// "the defaults run" rather than as an error, because that is
    /// exactly how the shell reads it. A 0 is not missing — it is the
    /// user's "never lock on idle", and doctor's grading branches on
    /// the difference.
    #[test]
    fn the_shells_idle_config_is_optional_until_it_says_zero() {
        // nothing configured: the defaults run
        assert_eq!(configured_idle_lock(""), None);
        assert_eq!(configured_idle_lock("[notifications]\ndnd = true\n"), None);
        // a partial section: only one key named is still a valid config
        assert_eq!(configured_idle_lock("[idle]\nscreen_off_timeout = 60\n"), None);
        assert_eq!(configured_idle_lock("[idle]\nlock_timeout = 600\n"), Some(600));
        // the disabled lock: a fact about a choice, not an absence
        assert_eq!(configured_idle_lock("[idle]\nlock_timeout = 0\n"), Some(0));
        // a file that does not parse is the shell's default too
        assert_eq!(configured_idle_lock("[idle\nlock_timeout = 600"), None);
    }

    /// `systemctl show` answers for many units in one flat stream, and
    /// every key belongs to the `Id=` above it. Attributing one unit's
    /// invocation to another would quote the wrong unit's failure back
    /// at a person, which is worse than quoting none.
    #[test]
    fn unit_facts_keep_every_key_with_its_own_unit() {
        let text = "Id=kuma-flatpak-sync.service\n\
                    ActiveState=failed\n\
                    Result=exit-code\n\
                    InvocationID=aaaa1111\n\
                    ExecMainExitTimestamp=@1787093909\n\
                    Id=kuma-brew-sync.service\n\
                    ActiveState=active\n\
                    Result=success\n\
                    InvocationID=bbbb2222\n\
                    ExecMainExitTimestamp=\n";
        let facts = parse_unit_facts(text);
        let flatpak = &facts["kuma-flatpak-sync.service"];
        assert_eq!((flatpak.active.as_str(), flatpak.result.as_str()), ("failed", "exit-code"));
        assert_eq!(flatpak.invocation, "aaaa1111");
        assert_eq!(flatpak.last_exit, Some(1_787_093_909));
        let brew = &facts["kuma-brew-sync.service"];
        assert_eq!(brew.invocation, "bbbb2222");
        assert_eq!(brew.last_exit, None, "a unit that never ran has no exit time");
    }

    /// The finding here only exists on machines that were something else
    /// first, which is why the scan takes its roots: on a healthy
    /// machine this branch never runs, and a branch that never runs is
    /// not covered by anything.
    #[test]
    fn an_override_pointing_at_nothing_is_found_and_the_rest_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("overrides");
        std::fs::create_dir_all(&root).unwrap();

        // Somebody's real settings, whoever wrote them.
        std::fs::write(root.join("com.google.Chrome"), "[Context]\n").unwrap();
        // A symlink that resolves: still somebody's settings.
        let real = dir.path().join("elsewhere");
        std::fs::write(&real, "[Context]\n").unwrap();
        std::os::unix::fs::symlink(&real, root.join("org.chromium.Chromium")).unwrap();
        // The wreckage: a distribution's overrides directory that this
        // machine does not have, inherited across an image switch.
        let gone = Path::new("/usr/share/ublue-os/flatpak-overrides/io.github.kolunmi.Bazaar");
        std::os::unix::fs::symlink(gone, root.join("io.github.kolunmi.Bazaar")).unwrap();

        let roots = [root.clone()];
        let found = dangling_overrides(&roots);
        assert_eq!(found.len(), 1, "only the dangling link is a finding: {found:?}");
        assert_eq!(found[0].0, root.join("io.github.kolunmi.Bazaar"));
        assert_eq!(found[0].1, gone, "the report names what it points at");

        // A directory that does not exist is not an error: plenty of
        // machines have no overrides at all.
        assert!(dangling_overrides(&[dir.path().join("nothing-here")]).is_empty());

        let mut graded = Vec::new();
        check_overrides(&[root], &mut |grade, name, detail, action| {
            graded.push((grade, name.to_string(), detail, action))
        });
        assert_eq!(graded.len(), 1);
        assert!(matches!(graded[0].0, Grade::Warn), "a machine with one is not broken");
        assert!(graded[0].2.contains("io.github.kolunmi.Bazaar"));
        let fix = graded[0].3.as_ref().unwrap();
        assert!(fix.cmd.starts_with("rm ") || fix.cmd.starts_with("sudo rm "), "{}", fix.cmd);
        assert!(
            fix.cmd.ends_with("io.github.kolunmi.Bazaar"),
            "the fix names the link: {}",
            fix.cmd
        );
    }

    /// The quiet failure this check exists for: a converger whose last
    /// run succeeded, weeks ago, on a machine where nothing has
    /// A declaration asking for monthly copies is not unhealthy on day
    /// eight, and one asking for hourly copies is not healthy on day
    /// six. The floor exists because the timer is Persistent: a week
    /// cannot be reached by a laptop that was shut, only by a loop that
    /// has stopped turning.
    #[test]
    fn how_stale_is_too_stale_follows_the_declared_interval() {
        assert_eq!(backup_stale_after_days("daily"), 7, "the floor, not two days");
        assert_eq!(backup_stale_after_days("hourly"), 7);
        assert_eq!(backup_stale_after_days("weekly"), 14, "two missed firings");
        assert_eq!(backup_stale_after_days("monthly"), 62);
        // An expression somebody wrote by hand is almost always
        // sub-daily, and erring toward asking beats erring toward
        // silence on this particular question.
        assert_eq!(backup_stale_after_days("*-*-* 03:00:00"), 7);
    }

    /// The stamp is two fields: epoch for this code, readable for
    /// whoever cats the file. Anything unreadable has to mean "no backup
    /// has completed", because to the person who needs their data back
    /// those are the same thing.
    #[test]
    fn the_stamp_is_read_by_its_first_field() {
        assert_eq!(backup_stamp("1787201660 2026-08-20T04:54:20Z\n"), Some(1_787_201_660));
        assert_eq!(backup_stamp("1787201660\n"), Some(1_787_201_660));
        for junk in ["", "\n", "not-a-number today", "2026-08-20T04:54:20Z"] {
            assert_eq!(backup_stamp(junk), None, "unreadable must not read as fresh: {junk:?}");
        }
    }

    /// converged since. `Result=success` and an active timer are both
    /// true of that machine.
    #[test]
    fn a_machine_that_stopped_converging_is_a_finding() {
        const DAY: i64 = 86_400;
        let now = 1_800_000_000;
        let ago = |days: i64| Some(now - days * DAY);
        let stale = |days: i64| convergence_staleness(true, ago(days), Some(now));

        assert_eq!(stale(0), None, "converged today");
        assert_eq!(stale(6), None, "six days is six timer firings");
        assert_eq!(
            stale(STALE_CONVERGENCE_DAYS as i64),
            Some(STALE_CONVERGENCE_DAYS),
            "the threshold itself reports"
        );
        assert_eq!(stale(30), Some(30));

        // A unit no timer runs again last ran at boot, so its age is the
        // machine's uptime. kuma-user-sync is that unit, and asking it
        // this question failed healthy machines for staying up a week.
        assert_eq!(
            convergence_staleness(false, ago(30), Some(now)),
            None,
            "a boot-only unit is never stale, however long the uptime"
        );

        // Reporting on systemd rather than on the machine is not this
        // check's job: a unit that never ran, or a field that stopped
        // being emitted, is not a stale machine.
        assert_eq!(convergence_staleness(true, None, Some(now)), None, "a unit that never ran");
        assert_eq!(convergence_staleness(true, ago(365), None), None, "an unreadable clock");

        // An unset RTC puts the last run in the future; that is zero days
        // old, not an enormous unsigned number.
        assert_eq!(convergence_staleness(true, Some(now + DAY), Some(now)), None);
    }

    #[test]
    fn a_sync_is_as_old_as_its_last_finish_and_not_its_last_exit() {
        let dir = tempfile::tempdir().unwrap();
        let (record, full, stamp) =
            (dir.path().join("synced"), dir.path().join("full"), dir.path().join("skipped"));
        let touch = |file: &Path, when: &str| {
            let done = std::process::Command::new("touch").args(["-d", when]).arg(file).status();
            assert!(done.unwrap().success());
        };
        // No record yet: the boot unit's exit is all there is.
        assert_eq!(last_synced(&record, Some(7)), Some(7));
        touch(&record, "@1700000000");
        assert_eq!(last_synced(&record, Some(1_800_000_000)), Some(1_700_000_000));

        let said = || skipped_runs("brew sync", &stamp, &full);
        assert_eq!(said(), None, "no stamp");
        std::fs::write(&stamp, "T1 on a metered connection\nT2 on a metered connection\n").unwrap();
        touch(&stamp, "2 days ago");
        let text = said().expect("nothing has made up for them");
        assert!(text.contains("Homebrew sync was skipped 2 times"), "{text}");
        assert_eq!(text.matches("metered").count(), 1, "{text}");
        touch(&full, "3 days ago");
        assert!(said().is_some(), "that one finished before the skips");
        touch(&full, "tomorrow");
        assert!(said().is_some(), "the gate does not believe it either");
        touch(&full, "1 day ago");
        assert_eq!(said(), None);
    }

    /// Whether a unit is judged on how long ago it last ran is a column
    /// in a table, and a column is a thing somebody can flip. The table
    /// carries its own answer: a service is run again by a timer exactly
    /// when this list also carries that timer, so the two halves cannot
    /// disagree without saying so.
    /// The shape found on a real machine: an enablement whose unit file
    /// is gone. The negatives beside it are what keep the check narrow
    /// enough to be worth reading: a working enablement, a plain file
    /// somebody dropped in /etc/systemd/system, and a directory that is
    /// not a target's wants at all.
    #[test]
    fn a_unit_enabled_with_no_unit_file_is_found_and_nothing_else_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let wants = root.join("default.target.wants");
        std::fs::create_dir_all(&wants).unwrap();

        // the real unit, enabled the ordinary way
        let real = root.join("real.service");
        std::fs::write(&real, "[Service]\n").unwrap();
        std::os::unix::fs::symlink(&real, wants.join("real.service")).unwrap();
        // the wreckage: enabled, then the unit file deleted
        std::os::unix::fs::symlink(root.join("gone.service"), wants.join("gone.service")).unwrap();
        // a unit file sitting in /etc that nothing enabled is not a finding
        std::fs::write(root.join("idle.service"), "[Service]\n").unwrap();
        // and a directory that is not an enablement directory is skipped
        let other = root.join("some.service.d");
        std::fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(root.join("also-gone"), other.join("10-x.conf")).unwrap();

        let found = dangling_enablements(root);
        assert_eq!(found.len(), 1, "only the dangling enablement is a finding: {found:?}");
        assert_eq!(found[0].1, "gone.service");

        let mut graded = Vec::new();
        check_enablements(root, &mut |grade, name, detail, action| {
            graded.push((grade, name.to_string(), detail, action));
        });
        assert_eq!(graded.len(), 1);
        assert!(matches!(graded[0].0, Grade::Warn), "the machine boots; it just does not do this");
        assert!(graded[0].2.contains("has never started"), "{:?}", graded[0].2);
        assert!(graded[0].3.as_ref().unwrap().cmd.starts_with("sudo rm "));
        // a machine with nothing enabled locally is silent
        assert!(dangling_enablements(&root.join("nope")).is_empty());
    }

    #[test]
    fn only_units_a_timer_runs_again_are_judged_on_their_age() {
        let all = convergence_targets(true, true, true, true);
        assert_eq!(
            all.len(),
            6,
            "an account, a service plus a timer for each converger, and the nostr preset"
        );
        for (unit, _, on_a_timer) in &all {
            let Some(stem) = unit.strip_suffix(".service") else {
                assert!(!on_a_timer, "{unit} is a timer; nothing asks a timer its age");
                continue;
            };
            let timer = format!("{stem}.timer");
            let has_timer = all.iter().any(|(u, _, _)| *u == timer);
            assert_eq!(
                *on_a_timer, has_timer,
                "{unit} is judged on its age as if a timer ran it, and {timer} is not here"
            );
        }
        // The one that made this a bug rather than a hypothetical.
        assert!(
            all.iter().any(|(u, _, timed)| *u == "kuma-user-sync.service" && !timed),
            "user-sync runs at boot only; its last run is the last boot"
        );
        // Nothing is graded on a machine that declares neither, except
        // the nostr converger — it rides every preset-file image,
        // declared accounts or not.
        let bare = convergence_targets(false, false, false, false);
        assert!(bare.is_empty());
        let nostr_only = convergence_targets(false, false, false, true);
        assert_eq!(
            nostr_only,
            vec![("kuma-nostr-preset.service", "nostr", false)],
            "the nostr converger grades on every image that carries the preset file"
        );
    }

    /// `doctor --report` is written to be pasted, which is why the
    /// declaration inside it is redacted. A failed unit's own words are a
    /// second way into the same report, and `kuma-user-sync` runs with
    /// the declared hash in its environment.
    #[test]
    fn a_quoted_failure_cannot_carry_a_password_hash() {
        let real = "chpasswd: line 1: user 'mira' \
                    $6$rounds=656000$abcdefgh$0123456789abcdef not found";
        let masked = one_line_reason(real);
        assert!(!masked.contains("$6$"), "the hash survived: {masked}");
        assert!(!masked.contains("0123456789abcdef"), "the hash survived: {masked}");
        assert!(masked.contains("<redacted>"));
        // Redaction that eats the sentence would just move the problem.
        assert!(masked.contains("chpasswd") && masked.contains("not found"), "{masked}");

        for shape in ["$y$j9T$abc", "$2b$12$abcdefgh", "$argon2id$v=19$m=64"] {
            let out = mask_hashes(&format!("failed with {shape} here"));
            assert!(!out.contains(shape), "{shape} survived: {out}");
            assert!(out.ends_with(" here"), "the rest of the line survives: {out}");
        }

        // A lone dollar is money, a shell variable, or an exit code, and
        // masking those would make ordinary failures unreadable.
        for kept in ["exit $?", "costs $5 a month", "PATH=$HOME/bin not found"] {
            assert_eq!(mask_hashes(kept), kept);
        }
    }

    /// The reason is arbitrary output from whatever the unit ran, and it
    /// gets printed inside a health report: one line, bounded, and no
    /// control characters that could rewrite the lines around it.
    #[test]
    fn a_failure_reason_stays_one_bounded_line() {
        let plain = "Error: Failed to update org.mozilla.firefox";
        assert_eq!(one_line_reason(plain), plain);
        assert_eq!(one_line_reason("  spaced  "), "spaced");

        let escape = one_line_reason("Error:\u{1b}[2Ktampered\nsecond line");
        assert!(!escape.contains('\u{1b}'), "an escape sequence would rewrite the report");
        assert!(!escape.contains('\n'), "a health report is one line per check");

        let long = one_line_reason(&"x".repeat(500));
        assert!(long.chars().count() <= REASON_MAX);
        assert!(long.contains(" ... "), "a truncated reason says that it was truncated");

        // The real line that motivated all of this. Both ends have to
        // survive: the head names what failed, the tail says why, and
        // an earlier cut kept only the head.
        let real = "Error: Failed to update org.mozilla.firefox: While pulling \
                    app/org.mozilla.firefox/x86_64/stable from remote flathub: Decompressed \
                    delta part exceeds configured limit of 76330069 bytes";
        let shown = one_line_reason(real);
        assert!(shown.chars().count() <= REASON_MAX);
        assert!(shown.contains("org.mozilla.firefox"), "the reason must name what failed");
        assert!(shown.contains("exceeds configured limit"), "the reason must say why");
        // Elision, not damage: neither end may stop mid-word when a
        // space was within reach of the cut.
        let (head, tail) = shown.split_once(" ... ").expect("a truncated reason marks the gap");
        assert!(real.contains(&format!("{head} ")), "the head stopped mid-word: {head}");
        assert!(real.contains(&format!(" {tail}")), "the tail started mid-word: {tail}");

        // A run of characters with no space in it has no boundary to
        // find, and hunting for one would eat the text instead.
        let unbroken = one_line_reason(&format!("prefix {} suffix", "u".repeat(400)));
        assert!(unbroken.chars().count() <= REASON_MAX);
        assert!(unbroken.contains(" ... "));
        assert!(
            unbroken.chars().count() > REASON_MAX / 2,
            "walking to a distant space would throw away most of the line: {unbroken}"
        );
    }

    /// The epoch values come from `date -u -d … +%s`. A date crate would
    /// have brought its own tests; a hand-rolled civil-from-days needs
    /// these, and the leap-year cases are where that arithmetic breaks.
    #[test]
    fn rfc3339_parses_to_the_same_instant_date_reports() {
        assert_eq!(epoch_from_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch_from_rfc3339("2026-08-13T00:00:00Z"), Some(1_786_579_200));
        assert_eq!(epoch_from_rfc3339("2026-07-04T13:45:00Z"), Some(1_783_172_700));
        // 2000 is a leap year (divisible by 400), 1900 was not.
        assert_eq!(epoch_from_rfc3339("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(epoch_from_rfc3339("2024-02-29T00:00:00Z"), Some(1_709_164_800));
    }

    /// bootc's timestamp is chrono-serialized, so the tail varies with
    /// what the image recorded. Everything past the minutes is noise to a
    /// number of days, and none of it may turn a real answer into None.
    #[test]
    fn the_tail_of_a_timestamp_is_ignored_not_fatal() {
        let plain = epoch_from_rfc3339("2026-08-13T00:00:00Z");
        assert_eq!(epoch_from_rfc3339("2026-08-13T00:00:00.123456789Z"), plain);
        assert_eq!(epoch_from_rfc3339("2026-08-13T00:00:00+00:00"), plain);
        assert_eq!(epoch_from_rfc3339("2026-08-13T00:00Z"), plain);
    }

    /// An unreadable timestamp has to read as "no answer". The failure
    /// this guards is a garbage field parsing to *some* number and a
    /// machine being told its image is fifty years old.
    #[test]
    fn a_timestamp_that_isnt_one_is_no_answer() {
        for bad in [
            "",
            "2026-08-13",
            "not-a-date",
            "2026-13-01T00:00:00Z", // month 13
            "2026-08-32T00:00:00Z", // day 32
            "2026-08-13T24:00:00Z", // hour 24
            "2026-08-13T00:60:00Z", // minute 60
            "2026-08-13Tmorning",
        ] {
            assert_eq!(epoch_from_rfc3339(bad), None, "{bad}");
        }
    }

    /// Clock skew is real on a machine whose RTC hasn't been set yet, and
    /// the subtraction is unsigned: without the floor, an image stamped
    /// one hour in the future reads as some hundred-million days old and
    /// doctor screams about it.
    #[test]
    fn a_future_timestamp_is_zero_days_old_not_an_enormous_number() {
        assert_eq!(days_since("2099-01-01T00:00:00Z"), Some(0));
        assert_eq!(days_since("1970-01-02T00:00:00Z").map(|d| d > 20_000), Some(true));
        assert_eq!(days_since("nonsense"), None);
    }

    /// This decides whether a failed systemd-remount-fs is excused, so a
    /// loose match here is how a real failure gets called known-benign
    /// forever. The near-misses are the point: `root` is a subvolume name
    /// on every Anaconda btrfs install, and /var/roothome is a real mount.
    #[test]
    fn only_an_active_root_entry_excuses_the_remount_failure() {
        let anaconda = "UUID=86bf4581 / btrfs subvol=root,compress=zstd:1,ro 0 0\n\
                        UUID=4de4aa74 /boot ext4 defaults 1 2\n";
        assert!(fstab_declares_root(anaconda));

        // What kuma-fstab-sync leaves behind: the same line, commented.
        let converged = "# Commented out by kuma-fstab-sync: this machine boots a composefs\n\
                         #UUID=86bf4581 / btrfs subvol=root,compress=zstd:1,ro 0 0\n\
                         UUID=4de4aa74 /boot ext4 defaults 1 2\n";
        assert!(!fstab_declares_root(converged));

        // A space after the comment marker shifts every field right, which
        // is exactly how a naive field test would still see a root mount.
        assert!(!fstab_declares_root("# UUID=86bf4581 / btrfs subvol=root 0 0\n"));

        // Neither of these is a root entry, and both contain "root".
        assert!(!fstab_declares_root("UUID=y /var/roothome btrfs subvol=root 0 0\n"));
        assert!(!fstab_declares_root("UUID=4de4aa74 /boot ext4 defaults 1 2\n"));

        assert!(!fstab_declares_root(""));
    }

    fn config(toml: &str) -> Config {
        toml::from_str(toml).expect("test config parses")
    }

    /// A machine with nothing on it, to be filled in per test. Every
    /// observation present means "looked, found this"; the Nones in the
    /// individual tests mean "couldn't look at all".
    fn machine() -> Machine {
        Machine {
            rpm: None,
            flatpak_system: Some(BTreeSet::new()),
            flatpak_origins: Default::default(),
            flatpak_user: BTreeSet::new(),
            flatpak_state: BTreeSet::new(),
            brew_installed: Some(BTreeSet::new()),
            brew_leaves: BTreeSet::new(),
            brew_state: BTreeSet::new(),
        }
    }

    fn items(found: &[Candidate]) -> Vec<&str> {
        found.iter().map(|c| c.item.as_str()).collect()
    }

    /// The whole point of the verb: what convergence is about to destroy
    /// is exactly what capture offers to keep. diff builds its "removes
    /// it" entries from this same set, so the two cannot disagree.
    #[test]
    fn capture_offers_what_convergence_would_destroy() {
        let config = config("schema_version = 1\n[packages]\nflatpak = [\"org.gnome.Loupe\"]\n");
        let mut m = machine();
        m.flatpak_system = Some(set(&["org.gnome.Loupe", "org.gnome.Boxes"]));
        // the sync installed Boxes back when it was declared, so it is
        // convergence's to take back
        m.flatpak_state = set(&["org.gnome.Loupe", "org.gnome.Boxes"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["org.gnome.Boxes"]);
        assert!(found[0].doomed);
        assert_eq!(found[0].list, "flatpak");
        // and the declared one is never offered back to itself
        assert!(!items(&found).contains(&"org.gnome.Loupe"));
    }

    /// The reason a Flatpak store can exist on a kuma machine at all.
    /// Installing system-wide is no longer evidence that convergence put
    /// it there, so an app the owner installed is offered for capture
    /// and left alone until they decide — while one the sync installed
    /// and the declaration dropped is still removed.
    #[test]
    fn a_store_install_is_the_owners_not_convergences() {
        let config = config("schema_version = 1\n");
        let mut m = machine();
        m.flatpak_system = Some(set(&["io.github.kolunmi.Bazaar", "org.gnome.Boxes"]));
        m.flatpak_state = set(&["org.gnome.Boxes"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["org.gnome.Boxes", "io.github.kolunmi.Bazaar"], "urgent first");
        assert!(found[0].doomed, "Boxes was convergence's and is now undeclared");
        assert!(!found[1].doomed, "the store put Bazaar there, so it is the owner's");
        assert!(!found[1].promotes, "it is already system-wide; declaring only writes it down");
    }

    /// You cannot imperatively install an rpm on a bootc machine, so
    /// [packages].rpm is already declarative and there is nothing to
    /// capture. An observation full of undeclared rpms changes nothing.
    #[test]
    fn rpm_is_never_a_capture_candidate() {
        let config = config("schema_version = 1\n[packages]\nrpm = [\"fish\"]\n");
        let mut m = machine();
        m.rpm = Some(set(&["fish", "vim", "gcc", "systemd"]));
        assert!(candidates(&config, &m).is_empty());
    }

    /// Leaves, not the full list: a dependency is baggage that arrived
    /// with a choice, and declaring it would pin someone else's
    /// implementation detail into your system definition.
    #[test]
    fn brew_dependencies_are_not_choices() {
        let config = config("schema_version = 1\n");
        let mut m = machine();
        m.brew_installed = Some(set(&["ripgrep", "pcre2"]));
        m.brew_leaves = set(&["ripgrep"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["ripgrep"]);
        // ad-hoc, so convergence isn't coming for it: undeclared costs it
        // reproducibility, not survival
        assert!(!found[0].doomed);
        assert_eq!(found[0].list, "brew");
    }

    /// A formula the sync installed and the declaration no longer names
    /// is on convergence's removal list, so it is urgent even though the
    /// ad-hoc ones next to it are not.
    #[test]
    fn brew_convergence_owns_what_it_installed() {
        let config = config("schema_version = 1\n");
        let mut m = machine();
        m.brew_installed = Some(set(&["btop", "jq"]));
        m.brew_leaves = set(&["btop", "jq"]);
        m.brew_state = set(&["btop"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["btop", "jq"], "urgent first");
        assert!(found[0].doomed, "btop was convergence's and is now undeclared");
        assert!(!found[1].doomed, "jq was always the owner's");
    }

    /// The escape hatch stays an escape hatch. Capturing a --user flatpak
    /// installs it system-wide and hands it to convergence, which is a
    /// change to what it is, not just to where it is written down.
    #[test]
    fn user_flatpaks_are_opt_in_only() {
        let config = config("schema_version = 1\n");
        let mut m = machine();
        m.flatpak_user = set(&["org.gnome.Boxes"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["org.gnome.Boxes"]);
        assert!(found[0].promotes);
        assert!(!found[0].doomed, "convergence never touches --user installs");
    }

    /// The same app installed both ways, or already declared, must not
    /// show up twice or at all.
    #[test]
    fn user_flatpaks_already_covered_are_not_offered_again() {
        let config = config("schema_version = 1\n[packages]\nflatpak = [\"org.gnome.Papers\"]\n");
        let mut m = machine();
        m.flatpak_system = Some(set(&["org.gnome.Boxes"]));
        m.flatpak_user = set(&["org.gnome.Boxes", "org.gnome.Papers"]);
        let found = candidates(&config, &m);
        assert_eq!(items(&found), ["org.gnome.Boxes"], "system install already covers it");
        assert!(!found[0].promotes);
    }

    /// An observation nobody could make is not evidence of an empty
    /// machine: flatpak missing must never read as "everything you have
    /// is undeclared" (or, worse, propose declaring nothing at all).
    #[test]
    fn unobservable_lists_yield_no_candidates() {
        let config = config("schema_version = 1\n");
        let mut m = machine();
        m.flatpak_system = None;
        m.brew_installed = None;
        m.brew_leaves = set(&["ripgrep"]);
        assert!(candidates(&config, &m).is_empty());
    }

    /// The trap `kuma sync` used to walk into: it starts convergers,
    /// convergers read what the image baked, and an edit that has not
    /// been built cannot reach them however often sync runs. Reported
    /// per list, because being ahead in any one of them is enough.
    #[test]
    fn a_declaration_ahead_of_the_image_is_visible_before_converging() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("usr/lib/kuma")).unwrap();
        std::fs::write(root.join("usr/lib/kuma/flatpaks"), "org.mozilla.firefox\n").unwrap();
        std::fs::write(root.join("usr/lib/kuma/brews"), "ripgrep\n").unwrap();

        let matching = config(
            "schema_version = 1\n[packages]\n\
             flatpak = [\"org.mozilla.firefox\"]\nbrew = [\"ripgrep\"]\n",
        );
        assert!(!baked_is_behind(&matching, root), "a built declaration is not behind");

        let edited = config(
            "schema_version = 1\n[packages]\n\
             flatpak = [\"org.mozilla.firefox\", \"org.gnome.Loupe\"]\nbrew = [\"ripgrep\"]\n",
        );
        assert!(baked_is_behind(&edited, root), "an unbuilt flatpak edit is behind");

        let brewed = config(
            "schema_version = 1\n[packages]\n\
             flatpak = [\"org.mozilla.firefox\"]\nbrew = [\"ripgrep\", \"jq\"]\n",
        );
        assert!(baked_is_behind(&brewed, root), "an unbuilt brew edit is behind");

        // permissions count too: they converge from the image the same way
        let permitted = config(
            "schema_version = 1\n[packages]\n\
             flatpak = [\"org.mozilla.firefox\"]\nbrew = [\"ripgrep\"]\n\
             [overrides.\"org.mozilla.firefox\"]\nsockets = [\"wayland\"]\n",
        );
        assert!(baked_is_behind(&permitted, root), "an unbuilt permission edit is behind");
    }

    /// The four states an image-owned /etc file can be in. "Not shipped"
    /// has to be distinct from "matches": a path the declaration implies
    /// but this image never wrote cannot be shadowed, and reporting it
    /// would be the false alarm that gets the whole check ignored.
    #[test]
    fn etc_states_separate_shadowing_from_absence() {
        let image = b"KUMA=1\n".as_slice();
        assert_eq!(classify_etc(Some(image), Some(image)), EtcState::Matches);
        assert_eq!(classify_etc(Some(image), Some(b"KUMA=0\n")), EtcState::Shadowed);
        assert_eq!(classify_etc(Some(image), None), EtcState::Removed);
        // no image copy: nothing to shadow, whatever is on disk
        assert_eq!(classify_etc(None, Some(b"local only\n")), EtcState::NotShipped);
        assert_eq!(classify_etc(None, None), EtcState::NotShipped);
        // byte comparison, so whitespace counts: an /etc file that differs
        // by a trailing newline still wins over the image's copy
        assert_eq!(classify_etc(Some(b"KUMA=1\n"), Some(b"KUMA=1")), EtcState::Shadowed);
    }

    /// The question doctor asks about a snapshot target, and the reason
    /// it asks it by inode: 256 is every subvolume root, and the
    /// privileged way to ask cannot tell "not a subvolume" from "not
    /// allowed to look".
    #[test]
    fn a_subvolume_root_is_inode_256() {
        assert_eq!(subvolume_root("256\n"), Some(true));
        assert_eq!(subvolume_root("256"), Some(true));
        // A directory inside one, which is what an installed /var/home
        // was: a real inode, and not that one.
        assert_eq!(subvolume_root("103740"), Some(false));
        // No answer is not an answer. `stat` on a path that is not there
        // prints nothing to stdout, and grading a machine on that would
        // report a fault where there was only a missing probe.
        assert_eq!(subvolume_root(""), None);
        assert_eq!(subvolume_root("stat: cannot stat"), None);
    }

    /// The case that went unchecked: an image declaring no account,
    /// installed onto a disk, where the only record of the account is the
    /// one the installer wrote. A machine installed from the published
    /// image has exactly this shape, and doctor said nothing about the
    /// unit that creates its only account.
    #[test]
    fn the_account_converger_is_graded_on_an_installed_machine_too() {
        let dir = tempfile::tempdir().unwrap();
        let (baked, installed) = (dir.path().join("usr-user"), dir.path().join("var-user"));
        let additional = dir.path().join("users.d");

        // A published image before its first boot: nothing to converge.
        assert!(!user_sync_has_an_account(&baked, &installed, &additional));

        // The same image after `kuma install` wrote the answer.
        std::fs::write(&installed, "KUMA_USER='test'\n").unwrap();
        assert!(user_sync_has_an_account(&baked, &installed, &additional));

        // A declaration that names an account, built and booted directly.
        std::fs::remove_file(&installed).unwrap();
        std::fs::write(&baked, "KUMA_USER='declared'\n").unwrap();
        assert!(user_sync_has_an_account(&baked, &installed, &additional));

        // Both, which is an installed machine whose image declared one.
        std::fs::write(&installed, "KUMA_USER='test'\n").unwrap();
        assert!(user_sync_has_an_account(&baked, &installed, &additional));

        // An additional-accounts-only declaration: no primary file
        // bakes, but the accounts ride in /usr/lib/kuma/users.d and the
        // sync unit has work on every boot. The directory is real image
        // content in that shape, so its files name the work.
        std::fs::remove_file(&baked).unwrap();
        std::fs::remove_file(&installed).unwrap();
        assert!(!user_sync_has_an_account(&baked, &installed, &additional));
        std::fs::create_dir(&additional).unwrap();
        std::fs::write(additional.join("partner"), "KUMA_USER='partner'\n").unwrap();
        assert!(user_sync_has_an_account(&baked, &installed, &additional));
    }

    /// #60's cross-check: an account the ride names is carried by a
    /// dropin or by the heal's machine-state file, and one named by
    /// neither is the silent shape a stale compiler's delta leaves.
    #[test]
    fn an_account_nothing_carries_is_named_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let (image, machine) = (dir.path().join("image.d"), dir.path().join("machine.d"));

        // A ride naming two accounts, one carried by each half.
        std::fs::create_dir_all(&image).unwrap();
        std::fs::create_dir_all(&machine).unwrap();
        std::fs::write(image.join("partner"), "").unwrap();
        std::fs::write(machine.join("deltauser"), "").unwrap();
        let names = vec!["partner".to_string(), "deltauser".to_string()];
        assert!(declared_accounts_missing(&names, &image, &machine).is_empty());

        // Neither half carries ghost: the gap, named.
        let names = vec!["ghost".to_string()];
        assert_eq!(declared_accounts_missing(&names, &image, &machine), vec!["ghost".to_string()]);
    }

    /// The ride's names are read tolerantly — keys, not structure — so
    /// a section whose meaning moved is the heal's loud refusal and not
    /// this check's business.
    #[test]
    fn the_ride_s_names_are_read_tolerantly() {
        assert!(ride_account_names(None).is_empty());
        assert!(ride_account_names(Some("schema_version = 1\n[system]\n")).is_empty());
        let ride = "schema_version = 1\n[other_users.partner]\nshell = \"fish\"\n";
        assert_eq!(ride_account_names(Some(ride)), vec!["partner".to_string()]);
        // A meaning moved inside: keys-only reading names what is
        // there, and the heal refuses on the shape it alone reads.
        let moved = "schema_version = 1\n[other_users.partner]\nshel = \"fish\"\n";
        assert_eq!(ride_account_names(Some(moved)), vec!["partner".to_string()]);
    }

    /// The branch that fires when something is actually wrong, which on a
    /// healthy machine never runs. All four states in one tree: a file
    /// left alone, one edited (the /etc/environment trap), one deleted,
    /// and one the image never shipped.
    #[test]
    fn scanning_etc_finds_the_shadowed_and_the_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (image, live) = (dir.path().join("usr"), dir.path().join("live"));
        let put = |root: &Path, rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };

        put(&image, "etc/greetd/config.toml", "greeter\n");
        put(&live, "etc/greetd/config.toml", "greeter\n");
        put(&image, "etc/environment", "COSMIC_DISABLE_OVERLAY_SCANOUT=1\n");
        put(&live, "etc/environment", "COSMIC_DISABLE_OVERLAY_SCANOUT=1\nEDITED=1\n");
        put(&image, "etc/xdg/mimeapps.list", "defaults\n");
        // no live copy of mimeapps.list: deleted by hand
        put(&live, "etc/local-only.conf", "not the image's\n");

        let paths: Vec<String> = [
            "/etc/greetd/config.toml",
            "/etc/environment",
            "/etc/xdg/mimeapps.list",
            "/etc/local-only.conf",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let scan = scan_etc(&paths, &image, &live);
        assert_eq!(scan.owned, 3, "the local-only file is not the image's to own");
        assert_eq!(scan.shadowed, ["/etc/environment"]);
        assert_eq!(scan.removed, ["/etc/xdg/mimeapps.list"]);
    }

    /// Both answers, since the machine writing this check can only be
    /// one of them and the other would otherwise ship unexercised.
    #[test]
    fn an_encrypted_root_is_told_apart_from_a_plain_one() {
        // A LUKS root, as an ostree deployment reports it: the mapper
        // plus the subvolume in brackets, and the stack under it.
        assert_eq!(
            root_encrypted("/dev/mapper/luks-f5d1fc89[/root]", "crypt\n"),
            Some(true),
            "a crypt layer means the root is inside a container"
        );
        // lsblk prints the whole stack when asked about a partition.
        assert_eq!(root_encrypted("/dev/nvme0n1p3", "part\ncrypt\n"), Some(true));
        // And a plain install, which is the default and must not be
        // reported as anything else.
        assert_eq!(root_encrypted("/dev/sda3[/root]", "part\n"), Some(false));
        assert_eq!(root_encrypted("/dev/vda3", "part\n"), Some(false));
        // LVM is not encryption.
        assert_eq!(root_encrypted("/dev/mapper/fedora-root", "lvm\n"), Some(false));
        // Unanswerable rather than guessed: no findmnt, no lsblk, or a
        // source that is not a device at all.
        assert_eq!(root_encrypted("", "part\n"), None);
        assert_eq!(root_encrypted("/dev/sda3", ""), None);
        assert_eq!(root_encrypted("  ", "  "), None);
    }

    /// An image that ships none of the paths it declares means the check
    /// has nothing to say, not that everything is fine. Saying "0 files,
    /// all good" would be a green light nobody earned.
    #[test]
    fn an_image_owning_nothing_reports_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let scan = scan_etc(
            &["/etc/greetd/config.toml".to_string()],
            &dir.path().join("usr"),
            &dir.path().join("live"),
        );
        assert_eq!(scan.owned, 0);
        assert!(scan.shadowed.is_empty() && scan.removed.is_empty());
    }

    #[test]
    fn the_reachability_wording_says_what_a_dead_phone_needs() {
        let none: Vec<String> = Vec::new();
        assert!(reachability_wording(&none).contains("only this computer"));
        assert!(
            reachability_wording(&["wss://machine.tailnet.ts.net".into()]).contains("Tailscale")
        );
        assert!(
            reachability_wording(&["wss://relay.nip46.com".into()]).contains("the relays it lists"),
            "a public set is named as one"
        );
        // And the wording stays declarative: this line is the
        // declaration's story, and "answers" is the daemon's — the
        // word 45.2.1 proved this line must not spend before the
        // socket has spoken.
        assert!(
            !reachability_wording(&["wss://relay.nip46.com".into()]).contains("answer"),
            "the declarative line must not assert the runtime fact"
        );
    }

    #[test]
    fn the_wire_grades_read_the_two_facts_the_vault_read_skipped() {
        // The 45.2.1 shape, and the whole point: a daemon active, a
        // vault open, an EMPTY relay set graded Ok here for a release.
        let grades = wire_grades(&[], &[], &["wss://relay.nip46.com".into()]);
        assert!(grades.iter().any(|(g, w)| *g == Grade::Warn && w.contains("has no relays")));

        // All roads dark with a set configured: a different silent
        // state with the same green doctor read before this.
        let grades = wire_grades(
            &["wss://relay.nip46.com".into(), "ws://127.0.0.1:7777".into()],
            &[],
            &["wss://relay.nip46.com".into(), "ws://127.0.0.1:7777".into()],
        );
        assert!(grades
            .iter()
            .any(|(g, w)| *g == Grade::Warn && w.contains("isn't connected to any")));

        // Healthy: one Ok line naming the count, no warning.
        let grades = wire_grades(
            &["wss://relay.nip46.com".into()],
            &["wss://relay.nip46.com".into()],
            &["wss://relay.nip46.com".into()],
        );
        assert_eq!(grades.len(), 1);
        assert_eq!(grades[0].0, Grade::Ok);

        // The diff: the daemon running what the declaration does not
        // speak for is a fingerprint of an override or a drop-in, and
        // the warning names both directions and the interrogation.
        let grades = wire_grades(
            &["wss://relay.nip46.com".into()],
            &["wss://relay.nip46.com".into()],
            &["wss://my-share.brainstick.wtf".into(), "ws://127.0.0.1:7777".into()],
        );
        assert!(grades.iter().any(|(g, w)| *g == Grade::Warn
            && w.contains("don't match kuma.toml")
            && w.contains("my-share.brainstick.wtf")
            && w.contains("127.0.0.1:7777")
            && w.contains("systemctl --user cat")));

        // The local relay the image bakes is part of the expected set
        // only when the layer arms it — the caller adds it; a
        // declaration without relay.enable judging its absence would
        // warn every machine that never chose the relay.
        let grades = wire_grades(
            &["wss://relay.nip46.com".into()],
            &["wss://relay.nip46.com".into()],
            &["wss://relay.nip46.com".into()],
        );
        assert!(
            grades.iter().all(|(g, _)| *g == Grade::Ok),
            "no relay.enable, no local-relay warn"
        );
    }

    /// The vault line's conjunction (fix shape 5, #77): the connected
    /// list is the wire's last word, and the three shapes are all it
    /// can see. The 45.2.1 release graded the middle shape Ok — an
    /// open vault answering over no wire at all.
    #[test]
    fn an_unreadable_pairing_list_is_a_finding_and_silence_is_not() {
        let status = serde_json::json!({ "pairings_unreadable": "cannot read the list" });
        let (detail, _) = pairings_finding(&status).expect("a finding");
        assert!(detail.contains("cannot read the list"), "{detail}");
        assert!(pairings_finding(&serde_json::json!({ "shed": 0 })).is_none());
    }

    #[test]
    fn the_vault_grade_reads_the_wire_under_it() {
        // Status present, connected empty: the daemon answers and
        // signs nothing — Warn, not Ok.
        let (grade, wording) = signer_grade(Some(&[]));
        assert_eq!(grade, Grade::Warn);
        assert!(wording.contains("isn't connected to any relays"));

        // A live connection: the old Ok line, unchanged for the good
        // case — the wording is a pinned story.
        let (grade, wording) = signer_grade(Some(&["wss://relay.nip46.com".into()]));
        assert_eq!(grade, Grade::Ok);
        assert_eq!(wording, "The Nostr signer is unlocked and working");

        // No connected field at all (an older daemon across a dev
        // install): absent facts are not failing ones — Ok, silent.
        let (grade, _) = signer_grade(None);
        assert_eq!(grade, Grade::Ok);
    }

    /// The unit question's four answers (#83 lane 1): is-active speaks
    /// its state on stdout and carries its opinion on the exit status
    /// too, so the reader must be one that survives the exit code —
    /// and the state's own words are what the enum pins.
    #[test]
    fn the_unit_state_reads_the_words_is_active_prints() {
        assert_eq!(unit_state_from("active"), UnitState::Active);
        assert_eq!(unit_state_from("activating"), UnitState::Activating);
        assert_eq!(unit_state_from("inactive"), UnitState::Inactive);
        assert_eq!(unit_state_from("failed"), UnitState::Inactive);
        // is-active's answer for a unit that is not a unit at all.
        assert_eq!(unit_state_from("unknown"), UnitState::Inactive);
        // And whitespace rides along on the real answer.
        assert_eq!(unit_state_from("activating\n"), UnitState::Activating);
    }

    #[test]
    fn trust_apps_names_only_the_standing_grants() {
        let apps: serde_json::Value = serde_json::json!({
            "apps": [
                {"pubkey": "npub1basic", "level": "basic"},
                {"pubkey": "npub1trusted", "level": "trust"},
                {"pubkey": "npub1asking", "level": "ask"},
            ]
        });
        assert_eq!(trust_apps(&apps), vec!["npub1trusted".to_string()]);
        assert!(
            trust_apps(&serde_json::json!({})).is_empty(),
            "a broken answer invents no findings"
        );
        assert!(trust_apps(&serde_json::json!({"apps": []})).is_empty());
    }

    #[test]
    fn the_standing_grant_warning_is_one_line_however_many_apps_hold_it() {
        let one = vec!["npub1trusted".to_string()];
        assert_eq!(
            trust_warning_wording(&one),
            "1 app holds the Trust level, and can sign anything without asking: npub1trusted"
        );
        let three: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            trust_warning_wording(&three),
            "3 apps hold the Trust level, and can sign anything without asking: a, b, c"
        );
    }

    #[test]
    fn doctor_json_carries_findings_and_fixes() {
        let findings = vec![
            Finding {
                grade: Grade::Ok,
                name: "disk".into(),
                detail: "41% used, 280G free".into(),
                fix: None,
            },
            Finding {
                grade: Grade::Fail,
                name: "flathub".into(),
                detail: "remote missing".into(),
                fix: Some(Action::new(
                    "add-remote",
                    "sudo flatpak remote-add flathub",
                    "restore the remote",
                )),
            },
        ];
        let json = doctor_json(&findings);
        assert_eq!(json["ok"], false);
        assert_eq!(json["error"], "1 check(s) failed, 0 warning(s)");
        assert_eq!(json["checks"][0]["grade"], "ok");
        assert_eq!(json["checks"][0]["fix"], serde_json::Value::Null);
        assert_eq!(json["checks"][1]["grade"], "fail");
        assert_eq!(json["checks"][1]["fix"]["cmd"], "sudo flatpak remote-add flathub");
        assert!(json["checks"][1]["fix"]["why"].is_string());
        assert_eq!(json["summary"]["fails"], 1);
        assert_eq!(json["summary"]["warns"], 0);

        // A clean run reads the same shape with the verdict flipped and
        // no error at all: an absent error key is how the document says
        // there is nothing to read.
        let clean = doctor_json(&[]);
        assert_eq!(clean["ok"], true);
        assert!(clean.get("error").is_none());
    }

    #[test]
    fn signature_settings_that_replace_the_systems_must_ask_for_the_same_key() {
        let dir = tempfile::tempdir().unwrap();
        let repo = crate::published_repo();
        let key = crate::containerfile::COSIGN_PUB_PATH;
        let rule = |key: &str| {
            format!(
                r#"{{"default":[{{"type":"reject"}}],"transports":{{"docker":{{"{repo}":[
                {{"type":"sigstoreSigned","keyPath":"{key}"}}]}}}}}}"#
            )
        };
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let same = file("same", &rule(key));
        let other = file("other", &rule("/tmp/other.pub"));
        let open = file("open", r#"{"default":[{"type":"insecureAcceptAnything"}]}"#);
        let broken = file("broken", "not json");
        let missing = dir.path().join("missing");
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();

        let fine = vec![same.clone(), missing.clone()];
        assert!(weaker_policies(fine, repo, key).is_empty());
        let mixed = vec![
            same,
            other.clone(),
            open.clone(),
            open.clone(),
            broken.clone(),
            folder.clone(),
            missing,
        ];
        // Sorted by path, and each one only once.
        assert_eq!(weaker_policies(mixed, repo, key), [broken, folder, open, other]);
    }

    /// Doctor must read the policy kuma ships, and the two live in
    /// different modules, so this asserts them against each other rather
    /// than against a copy. Written after doctor reported "not required
    /// to be signed" while standing inside an image that required it.
    #[test]
    fn doctor_reads_the_policy_kuma_actually_ships() {
        let repo = crate::PUBLISHED_IMAGE.rsplit_once(':').unwrap().0;
        let shipped = crate::containerfile::signature_policy();
        assert_eq!(
            signature_key_for(&shipped, repo).as_deref(),
            Some(crate::containerfile::COSIGN_PUB_PATH),
            "doctor cannot find the requirement in kuma's own policy"
        );

        // A repository name is full of slashes, which is exactly what a
        // JSON Pointer treats as structure. Pinned so the fix cannot be
        // undone by a refactor that looks equivalent.
        assert!(repo.contains('/'), "the guard below only means something for a nested name");

        // Fedora's stock policy, and anything else with no rule for kuma.
        let permissive = r#"{"default":[{"type":"insecureAcceptAnything"}]}"#;
        assert_eq!(signature_key_for(permissive, repo), None);

        // A rule for a different repository must not be mistaken for ours.
        let other = r#"{"transports":{"docker":{"quay.io/other/image":
            [{"type":"sigstoreSigned","keyPath":"/k"}]}}}"#;
        assert_eq!(signature_key_for(other, repo), None);

        // Present but not a signature requirement.
        let unsigned = format!(
            r#"{{"transports":{{"docker":{{"{repo}":[{{"type":"insecureAcceptAnything"}}]}}}}}}"#
        );
        assert_eq!(signature_key_for(&unsigned, repo), None);

        assert_eq!(signature_key_for("not json", repo), None);
    }

    /// The whole point of the verb. A report is pasted into a bug tracker
    /// by somebody who will not read it first, so the hash has to be gone
    /// whichever way TOML let them write it.
    #[test]
    fn a_report_never_carries_the_password_hash() {
        for quoted in [
            r#"password_hash = "$6$abcdefgh$0123456789""#,
            r#"password_hash = '$6$abcdefgh$0123456789'"#,
            r#"password_hash="$6$abcdefgh$0123456789""#,
            r#"   password_hash   =   "$6$abcdefgh$0123456789"   "#,
        ] {
            let text = format!("schema_version = 1\n[user]\nname = \"mira\"\n{quoted}\n");
            let out = redact_declaration(&text).expect("a parseable declaration is redactable");
            assert!(!out.contains("$6$abcdefgh$"), "hash survived redaction of: {quoted}");
            assert!(out.contains("<redacted by kuma doctor --report>"));
            // The rest of the declaration is what makes the report useful,
            // so redaction must not be achieved by dropping everything.
            assert!(out.contains("mira"), "redaction ate the declaration: {quoted}");
            assert!(out.contains("schema_version"));
        }
    }

    /// The doc on `redact_declaration` promises that a key holding a
    /// secret cannot slip out by being added somewhere the walk does not
    /// look. It used to promise that while checking one key by name, so
    /// the promise was worth nothing the moment the schema grew. Both
    /// halves are asserted here: the walk reaches nested tables and
    /// inline ones, and the guard omits the whole declaration rather than
    /// publish a secret it failed to reach.
    #[test]
    fn a_report_never_carries_any_key_on_the_secret_list() {
        // Nested table, inline table, and a key that is not the one the
        // original check knew about.
        let text = concat!(
            "schema_version = 1\n",
            "[user]\n",
            "name = \"mira\"\n",
            "password_hash = \"$6$abc$def\"\n",
            "[announce]\n",
            "nsec = \"nsec1verysecret\"\n",
            "[deep.nested]\n",
            "secret = \"do not paste me\"\n",
        );
        let out = redact_declaration(text).expect("a parseable declaration is redactable");
        for leaked in ["$6$abc$def", "nsec1verysecret", "do not paste me"] {
            assert!(!out.contains(leaked), "{leaked} survived redaction");
        }
        assert!(out.contains("mira"), "redaction ate the declaration");

        // And the backstop: a secret the walk cannot reach costs the
        // report a field, never a published secret. An array of tables is
        // a shape this schema does not have and a later one might.
        let unreachable = "schema_version = 1\n[[machines]]\npassword = \"hunter2\"\n";
        assert!(
            redact_declaration(unreachable).is_none_or(|out| !out.contains("hunter2")),
            "a secret the walk missed was published anyway"
        );
    }

    /// containers/image scopes registries.d by prefix, so an entry for
    /// `ghcr.io` governs kuma's repository just as well as one naming it
    /// outright. Testing for the full repository string alone graded a
    /// machine whose broader entry works as `Fail: updates would be
    /// refused`, which sends somebody to fix a machine that is not
    /// broken.
    #[test]
    fn attachments_are_found_under_any_scope_that_covers_the_repo() {
        let repo = crate::published_repo();
        let (registry, _) = repo.split_once('/').unwrap();
        for scope in [repo, registry, repo.rsplit_once('/').unwrap().0, "default-docker"] {
            let text = format!("docker:\n  {scope}:\n    use-sigstore-attachments: true\n");
            assert!(
                sigstore_attachments_cover(&text, repo),
                "a {scope} scope covers {repo} and was not recognised"
            );
        }
        // A neighbour is not a cover, and neither is a scope with no
        // attachments turned on at all.
        assert!(!sigstore_attachments_cover(
            "docker:\n  ghcr.io/somebody-else:\n    use-sigstore-attachments: true\n",
            repo
        ));
        assert!(!sigstore_attachments_cover(&format!("docker:\n  {repo}:\n    x: y\n"), repo));
        // The value is the answer: an explicit false under a matching
        // scope is a refusal, not coverage — a contains() over the key
        // alone read exactly that as covered (adversarial review).
        assert!(!sigstore_attachments_cover(
            &format!("docker:\n  {repo}:\n    use-sigstore-attachments: false\n"),
            repo
        ));
        // A sibling registry's `use-sigstore-attachments: true` does
        // not cover our repo when our own scope disables or omits it.
        assert!(!sigstore_attachments_cover(
            &format!(
                "docker:\n  ghcr.io/somebody-else:\n    use-sigstore-attachments: true\n  {repo}:\n    use-sigstore-attachments: false\n"
            ),
            repo
        ));
        assert!(!sigstore_attachments_cover(
            &format!(
                "docker:\n  {repo}:\n    x: y\n  ghcr.io/somebody-else:\n    use-sigstore-attachments: true\n"
            ),
            repo
        ));
        // The shapes a real registries.d carries and the parser used
        // to grade as Fail: a scope line with a trailing comment, and
        // YAML's other boolean spellings. Both machines work.
        assert!(sigstore_attachments_cover(
            &format!(
                "docker:\n  {repo}: # the company registry\n    use-sigstore-attachments: true\n"
            ),
            repo
        ));
        for casing in ["True", "TRUE"] {
            assert!(sigstore_attachments_cover(
                &format!("docker:\n  {repo}:\n    use-sigstore-attachments: {casing}\n"),
                repo
            ));
        }
    }

    /// The file kuma actually ships has to satisfy the check kuma
    /// actually runs. These two live in different modules and are useless
    /// apart, which is how the pair went out broken once already.
    #[test]
    fn doctor_accepts_the_registries_d_file_kuma_ships() {
        assert!(sigstore_attachments_cover(
            &crate::containerfile::registries_d(),
            crate::published_repo()
        ));
    }

    /// bootc nests the digest inside the slot's image object, beside the
    /// reference rather than beside the slot. Read one level too shallow
    /// it is null on every machine, and null is exactly what a local
    /// image that never had a digest looks like, so the field reads as
    /// working. Every other digest lookup in the crate goes through
    /// `<slot>/image/imageDigest`; this one is pinned so the report
    /// cannot drift away from them again.
    #[test]
    fn a_report_reads_the_digest_where_bootc_writes_it() {
        let status = serde_json::json!({"status": {"booted": {"image": {
            "image": {"image": "ghcr.io/letdown2491/kuma:latest"},
            "imageDigest": "sha256:0123456789abcdef0123456789abcdef",
        }}}});
        let out = report_json(&[], Some(&status));
        assert_eq!(
            out.pointer("/machine/booted_digest").and_then(|v| v.as_str()),
            Some("sha256:0123456789abcdef0123456789abcdef"),
        );
        // The reference sits one level shallower than the digest, so a
        // test that only pinned the digest could be satisfied by moving
        // both.
        assert_eq!(
            out.pointer("/machine/booted_image").and_then(|v| v.as_str()),
            Some("ghcr.io/letdown2491/kuma:latest"),
        );
    }

    #[test]
    fn a_long_finding_is_cut_between_characters() {
        for (text, max, kept) in
            [("ab→cd", 3, "ab"), ("ab→cd", 4, "ab"), ("ab→cd", 5, "ab→"), ("ab", 300, "ab")]
        {
            let mut cut = text.to_string();
            truncate_to(&mut cut, max);
            assert_eq!(cut, kept, "{text} at {max}");
        }
    }

    /// Every way TOML can spell the same setting.
    #[test]
    fn a_report_never_carries_an_apps_environment_values() {
        for written in [
            "[overrides.\"org.example.App\"]\nenvironment = { API = \"hunter2\" }\n",
            "[overrides.\"org.example.App\".environment]\nAPI = 'hunter2' # note\n",
            "[overrides.\"org.example.App\"]\nenvironment.API = \"hunter2\"\n",
            "[overrides]\n\"org.example.App\" = { environment = { API = \"hunter2\" } }\n",
            "[overrides.\"org.example.App\".environment]\nAPI = \"\"\"\nhunter2\"\"\"\n",
        ] {
            let text = format!("schema_version = 1\n{written}");
            let out = redact_declaration(&text).expect("a parseable declaration is redactable");
            assert!(!out.contains("hunter2"), "a value survived redaction of: {written}");
            assert!(out.contains(REDACTED));
            assert!(out.contains("org.example.App") && out.contains("API"), "{out}");
        }

        let other = "[overrides.\"org.example.App\"]\nsockets = [\"wayland\"]\n";
        assert_eq!(redact_declaration(other).as_deref(), Some(other));

        let unreadable = "[[overrides.\"org.example.App\"]]\nenvironment = { API = \"hunter2\" }\n";
        assert!(redact_declaration(unreadable).is_none());
    }

    /// A declaration with no account is the published-image case, and it
    /// must come through whole rather than being treated as suspect.
    #[test]
    fn a_declaration_without_a_hash_is_untouched() {
        let text = "schema_version = 1\n[packages]\nrpm = [\"fish\"]\n";
        let out = redact_declaration(text).unwrap();
        assert!(out.contains("fish"));
        assert!(!out.contains("redacted"));
    }

    /// Fail closed. "Cannot parse" is not a reason to paste a file that
    /// may hold a hash, so the answer is nothing rather than the raw text.
    #[test]
    fn an_unparseable_declaration_is_omitted_rather_than_pasted() {
        let text = "this is not toml = = = \npassword_hash = \"$6$leak\"\n";
        assert!(redact_declaration(text).is_none());
    }

    #[test]
    fn diff_json_shape_is_stable_for_agents() {
        let sections = vec![
            DiffSection { name: "packages.rpm", entries: vec![], skipped: None },
            DiffSection {
                name: "packages.flatpak",
                entries: vec![DiffEntry {
                    change: "add",
                    item: "org.gnome.Loupe".into(),
                    note: "declared, not installed (convergence installs it)".into(),
                }],
                skipped: None,
            },
            DiffSection {
                name: "packages.brew",
                entries: vec![],
                skipped: Some("brew not bootstrapped yet; first boot installs it".into()),
            },
        ];
        let actions = [Action::new("sync", "kuma sync", "converge now")];
        let adhoc_brews = ["jq".to_string()];
        let adhoc_flatpaks = ["io.github.kolunmi.Bazaar".to_string()];
        let json = diff_json(
            Path::new("kuma.toml"),
            &sections,
            &adhoc_brews,
            &adhoc_flatpaks,
            false,
            true,
            &actions,
        );
        assert_eq!(json["config"], "kuma.toml");
        assert_eq!(json["drift"], true);
        // both ad-hoc lists are always present, so an agent can read
        // "nothing of mine is undeclared" from an empty array
        assert_eq!(json["adhoc_brews"][0], "jq");
        assert_eq!(json["adhoc_flatpaks"][0], "io.github.kolunmi.Bazaar");
        // the empty, unskipped section is elided; the skipped one is kept
        assert_eq!(json["sections"].as_array().unwrap().len(), 2);
        assert_eq!(json["sections"][0]["entries"][0]["change"], "add");
        assert_eq!(json["sections"][0]["entries"][0]["item"], "org.gnome.Loupe");
        assert!(json["sections"][1]["skipped"].is_string());
        assert_eq!(json["actions"][0]["cmd"], "kuma sync");
    }

    /// The check run against a sysroot, with its findings held so each
    /// phase of a test can assert and then move on.
    fn run_niri_shadow_check(root: &Path) -> Vec<(Grade, String, String)> {
        let mut found: Vec<(Grade, String, String)> = Vec::new();
        {
            let mut report = |grade: Grade, name: &str, detail: String, _: Option<Action>| {
                found.push((grade, name.to_string(), detail));
            };
            check_niri_shadow_at(root, &mut report);
        }
        found
    }

    /// Another account's config can't hang doctor, fill memory, or send
    /// control characters to an administrator's terminal.
    #[test]
    fn another_accounts_niri_config_is_not_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("etc/niri")).unwrap();
        std::fs::write(root.join("etc/niri/config.kdl"), "").unwrap();
        let niri = root.join("var/home/myuser/.config/niri");
        std::fs::create_dir_all(&niri).unwrap();
        let config = niri.join("config.kdl");

        let long = "x".repeat(5000);
        std::fs::write(&config, format!("spawn \"/gone\u{1b}]2;hi\u{7}{long}\"\n")).unwrap();
        let found = run_niri_shadow_check(root);
        assert!(found[0].2.contains("/gone]2;hi"), "{found:?}");
        assert!(!found[0].2.contains(char::is_control) && found[0].2.len() < 600);

        std::fs::write(&config, " ".repeat((1 << 20) + 1)).unwrap();
        assert!(read_untrusted(&config).is_none(), "too big");
        std::fs::remove_file(&config).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&config).status().unwrap();
        assert!(made.success());
        assert!(read_untrusted(&config).is_none(), "a FIFO");
        assert!(run_niri_shadow_check(root).is_empty(), "and it isn't called the image's config");
    }

    /// The extract has to see the binds the image actually ships, and to
    /// skip everything doctor cannot judge: bare names resolve through
    /// the session's PATH, `spawn-sh` lines are shell rather than a
    /// program, and commented lines name nothing.
    #[test]
    fn niri_spawn_targets_find_absolute_programs_only() {
        use crate::containerfile::{NIRI_MEDIA_BINDS, NIRI_MENU_BIND};

        // Every absolute program the image's media binds name must come
        // through, deduplicated. The media binds now go through the
        // shell's bare-name `kuma-shell msg` interface — doctor's blind
        // spot by design — so the record helper is the only absolute
        // path left in the set, and this pins that.
        assert_eq!(niri_spawn_targets(NIRI_MEDIA_BINDS), ["/usr/libexec/kuma-record".to_string()]);
        assert!(niri_spawn_targets(NIRI_MENU_BIND).is_empty());

        let text = "\
            // spawn \"/commented-out/lines/are-invisible\"\n\
            spawn-at-startup \"blueman-applet\"\n\
            spawn-at-startup \"/usr/libexec/kuma-clipboard-bridge\"\n\
            Mod+T hotkey-overlay-title=null { spawn \"kitty\"; }\n\
            Mod+X { spawn-sh \"/usr/bin/true && echo done\"; }\n\
            XF86AudioMute { spawn \"/usr/libexec/kuma-osd\" \"mute\"; }\n";
        assert_eq!(
            niri_spawn_targets(text),
            ["/usr/libexec/kuma-clipboard-bridge".to_string(), "/usr/libexec/kuma-osd".to_string()]
        );
    }

    /// The four states the check can meet. The dead-bind case is the one
    /// that wrote this check: a config copied out of the image before
    /// the last rename, whose volume keys spawned a binary the current
    /// image does not ship, and doctor said nothing while the keys did
    /// nothing.
    #[test]
    fn a_shadowing_niri_config_is_graded_by_what_its_binds_can_run() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };

        // Not a niri machine: the check has nothing to grade and says
        // nothing.
        let found = run_niri_shadow_check(root);
        assert!(found.is_empty());

        put("etc/niri/config.kdl", "the image's config\n");
        put("var/home/me/.config/niri/local.kdl", "");

        // A niri machine with no shadow: the good state, named.
        let found = run_niri_shadow_check(root);
        assert_eq!(
            found,
            vec![(
                Grade::Ok,
                "niri config".into(),
                "niri is using the settings that came with this system".into()
            )]
        );

        // The image's config running again under a shadow whose every
        // spawn resolves: staleness, not breakage.
        put("usr/bin/blue", "");
        put("var/home/me/.config/niri/config.kdl", "spawn-at-startup \"/usr/bin/blue\"\n");
        let found = run_niri_shadow_check(root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, Grade::Warn, "{:?}", found[0].2);
        assert!(found[0].2.contains("me has their own niri config"), "{:?}", found[0].2);

        // The case that matters: a stale copy binding keys to programs
        // this image does not ship.
        put(
            "var/home/me/.config/niri/config.kdl",
            "XF86AudioRaiseVolume { spawn \"/usr/libexec/lares-osd\" \"volume-up\"; }\n",
        );
        let found = run_niri_shadow_check(root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, Grade::Fail, "{:?}", found[0].2);
        assert!(found[0].2.contains("/usr/libexec/lares-osd"), "{:?}", found[0].2);

        // A second account with no shadow of its own changes nothing:
        // the check is per account, the grading is per shadow.
        put("var/home/x/.config/niri/local.kdl", "output \"eDP-1\" { scale 1 }\n");
        let found = run_niri_shadow_check(root);
        assert_eq!(found.len(), 1, "only the shadowing account is graded");
    }

    /// The escape strip is the rule the sudo-run report stands on: a
    /// user-crafted receipt field or mime handler arrives as report
    /// text, and ESC in it would be a terminal escape in root's
    /// terminal. Facts keep their names — UTF-8 included — control
    /// characters keep nothing.
    #[test]
    fn report_strings_carry_facts_not_escapes() {
        assert_eq!(plain("\u{1b}]2;pwned\u{7}clean"), "]2;pwnedclean");
        assert_eq!(plain("org.mozilla.firefox"), "org.mozilla.firefox");
        assert_eq!(plain("café.desktop"), "café.desktop", "UTF-8 names pass");
        assert_eq!(plain("two\r\nlines"), "twolines", "newline is control too");
    }

    /// The alignment check's collector: the deltas the test wants to
    /// name, nothing else.
    fn aligned(
        booted: &crate::deployment::Slot,
        release: Option<Option<(String, String)>>,
        lock_release: Option<&crate::lock::Release>,
    ) -> (Grade, String, Option<Action>) {
        let mut out: Option<(Grade, String, Option<Action>)> = None;
        check_release_alignment(booted, release, lock_release, &mut |grade, _name, detail, fix| {
            assert!(out.is_none(), "the alignment check speaks once");
            out = Some((grade, detail, fix));
        });
        out.expect("the delta lane always gets an answer")
    }

    fn slot(version: &str) -> crate::deployment::Slot {
        crate::deployment::Slot {
            image: Some("localhost/kuma:latest".into()),
            digest: Some("sha256:aaa".into()),
            timestamp: None,
            transport: Some("containers-storage".into()),
            version: Some(version.into()),
        }
    }

    #[test]
    fn the_alignment_rows() {
        let release = || ("45.8.0".to_string(), "sha256:rel".to_string());
        // The drift state the check exists for: a local build that has
        // never come home, with a newer release published.
        let (grade, detail, fix) = aligned(&slot("45.7.3"), Some(Some(release())), None);
        assert_eq!(grade, Grade::Warn);
        assert!(detail.contains("45.8.0") && detail.contains("45.7.3"), "{detail}");
        assert!(fix.is_some(), "drift carries the come-home command");
        // Same version, own build: the quiet healthy answer, with the
        // record note naming how it stops being Unknown.
        let (grade, detail, fix) = aligned(&slot("45.8.0"), Some(Some(release())), None);
        assert_eq!(grade, Grade::Ok, "{detail}");
        assert!(detail.contains("would record it as an upgrade"), "{detail}");
        assert!(fix.is_none());
        // A local build ahead of the tag is the dev machine's normal
        // state between bumps, not a warning about anything.
        let (grade, _detail, fix) = aligned(&slot("45.9.0"), Some(Some(release())), None);
        assert_eq!(grade, Grade::Ok);
        assert!(fix.is_none());
        // The lock's record answers before the versions do.
        let record = crate::lock::Release {
            reference: "ghcr.io/letdown2491/kuma:niri".into(),
            digest: "sha256:rel".into(),
            version: Some("45.8.0".into()),
        };
        let (grade, detail, fix) = aligned(&slot("45.8.0"), Some(Some(release())), Some(&record));
        assert_eq!(grade, Grade::Ok);
        assert!(detail.contains("latest kumaOS release (45.8.0)"), "{detail}");
        assert!(fix.is_none());
        // A moved tag with a record: Behind, even at the same version —
        // the same-release-republish shape --check names.
        let (grade, _detail, fix) = aligned(
            &slot("45.8.0"),
            Some(Some(("45.8.0".to_string(), "sha256:moved".to_string()))),
            Some(&record),
        );
        assert_eq!(grade, Grade::Warn);
        assert!(fix.is_some());
        // An unparseable label is no answer, never a wrong one — but
        // only where the parse failure decides: earlier parts compare
        // first, so a suffixed 45.7.3 label genuinely is behind 45.8.0.
        let (grade, detail, fix) = aligned(&slot("45.8.0+dev"), Some(Some(release())), None);
        assert_eq!(grade, Grade::Ok, "{detail}");
        assert!(detail.contains("can't be compared"), "{detail}");
        assert!(fix.is_none());
        // Could not ask: the offline posture, ungraded.
        let (grade, detail, fix) = aligned(&slot("45.7.3"), Some(None), None);
        assert_eq!(grade, Grade::Ok);
        assert!(detail.contains("Couldn't ask the registry"), "{detail}");
        assert!(fix.is_none());
        // Wrong lane: the fetch machine's currency is bootc's to say.
        let mut fetched = slot("45.7.3");
        fetched.image = Some("ghcr.io/letdown2491/kuma:niri".into());
        fetched.transport = Some("registry".into());
        let mut out: Option<(Grade, String, Option<Action>)> = None;
        check_release_alignment(
            &fetched,
            Some(Some(release())),
            None,
            &mut |grade, _name, detail, fix| {
                out = Some((grade, detail, fix));
            },
        );
        assert!(out.is_none(), "the fetch lane gets no alignment line");
    }

    #[test]
    fn version_labels_compare_in_parts() {
        use std::cmp::Ordering::*;
        assert_eq!(version_compare("45.7.3", "45.8.0"), Some(Less));
        assert_eq!(version_compare("45.8.0", "45.7.3"), Some(Greater));
        assert_eq!(version_compare("45.7.3", "45.7.3"), Some(Equal));
        assert_eq!(version_compare("45.7", "45.7.0"), Some(Equal), "a missing part is zero");
        assert_eq!(version_compare("45.7", "45.7.3"), Some(Less));
        // Earlier parts decide first: the suffix never even gets read
        // when they already differ.
        assert_eq!(version_compare("45.7.3+dev", "45.8.0"), Some(Less));
        // A suffix is no answer only when the earlier parts tie.
        assert_eq!(version_compare("45.8.0+dev", "45.8.0"), None, "a suffix is no answer");
        assert_eq!(version_compare("", "45.8.0"), None);
    }
}

#[cfg(test)]
mod home_copies_tests {
    use super::*;

    const PIN: &str = "44b9a82dd31e6dc597b65f2cd8ea0cf7cc686f1f";

    #[test]
    fn a_stamp_counts_only_when_every_one_names_the_pin() {
        assert!(bytes_stamped_with(b"\x00v\xff (g44b9a82)\x00", PIN));
        assert!(bytes_stamped_with(format!("x (g{PIN})y (g44b9a82)").as_bytes(), PIN));
        assert!(!bytes_stamped_with(b"v (g4d166b1)", PIN), "an older commit");
        assert!(!bytes_stamped_with(b"v (g44b9a82) v (g4d166b1)", PIN), "two commits");
        assert!(!bytes_stamped_with(b"v (gunknown)", PIN), "built without build.sh");
        assert!(!bytes_stamped_with(b"v (g44b9)", PIN), "too short to name a commit");
        assert!(!bytes_stamped_with(b"v (g44b9a82", PIN), "cut off");
        assert!(!bytes_stamped_with(b"no stamp", PIN));
    }

    #[test]
    fn a_program_is_not_read_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real"), dir.path().join("link"));
        std::fs::write(&real, "v (g44b9a82)").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(read_program(&real).is_ok());
        assert!(read_program(&link).is_err());
        assert!(read_program(dir.path()).is_err(), "a folder");
    }

    #[test]
    fn a_kumaui_build_at_the_pin_passes_and_an_older_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let (local, system) = (dir.path().join("local"), dir.path().join("system"));
        std::fs::create_dir_all(&local).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let put = |dir: &std::path::Path, name: &str, text: &str| {
            std::fs::write(dir.join(name), text).unwrap();
        };
        for name in DEV_BINARY_NAMES.iter().filter(|n| **n != "kuma-monitor") {
            put(&system, name, &format!("{name} from CI (g{PIN})"));
        }
        put(&local, "kuma-shell", "a local build (g44b9a82)");
        put(&local, "kuma-files", "an older build (g4d166b1)");
        put(&local, "kuma-term", &format!("kuma-term from CI (g{PIN})"));
        put(&local, "kuma-monitor", "a local build (g44b9a82)");
        // Only kumaui programs answer to the kumaui pin.
        put(&local, "kuma-nostr", "a local build (g44b9a82)");

        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            home_copies(&local, &system, Some(PIN)),
            HomeCopies {
                current: names(&["kuma-term"]),
                pinned: names(&["kuma-shell"]),
                drifted: names(&["kuma-files", "kuma-nostr"]),
                unshadowed: names(&["kuma-monitor"]),
            }
        );
        // No readable pin: nothing can be vouched for.
        assert_eq!(home_copies(&local, &system, None).pinned, names(&[]));
    }
}
