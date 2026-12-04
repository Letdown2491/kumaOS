//! How kuma talks to people: the small pieces every command's prose is
//! made of, so a headline, a list of suggested commands, a count or a
//! path reads the same whichever command printed it. `--json` output
//! never passes through here.

use crate::inspect::Grade;
use crate::state::Action;
use std::path::Path;

pub(crate) fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A sentence for people: capitalized, ending in punctuation.
pub(crate) fn sentence(text: &str) -> String {
    let text = text.trim().to_string();
    if text.ends_with(['.', '!', '?', ':']) {
        text
    } else {
        format!("{text}.")
    }
}

/// df's "299G" as "299 GB".
pub(crate) fn human_size(df: &str) -> String {
    match df.char_indices().last() {
        Some((at, unit @ ('K' | 'M' | 'G' | 'T' | 'P'))) if at > 0 => {
            format!("{} {unit}B", &df[..at])
        }
        _ => df.to_string(),
    }
}

/// "a", "a and b", "a, b and c".
pub(crate) fn and_list<S: AsRef<str>>(items: &[S]) -> String {
    let items: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// "1 problem", "2 problems".
pub(crate) fn counted(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Terminal styling for kuma's prose: on only when stdout is a
/// terminal, and off when NO_COLOR is set or TERM is dumb. The basic
/// sixteen colours, so the terminal's own theme decides the shades.
#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub(crate) color: bool,
}

impl Style {
    pub(crate) fn for_stdout() -> Self {
        use std::io::IsTerminal;
        let color = std::io::stdout().is_terminal()
            && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
            && std::env::var("TERM").is_ok_and(|t| t != "dumb")
            || std::env::var_os("TERM").is_none();
        Style { color }
    }

    pub(crate) fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub(crate) fn grade(self, grade: &Grade) -> String {
        match grade {
            Grade::Ok => format!("{}  ", self.paint("32", "ok")),
            Grade::Warn => self.paint("33", "warn"),
            Grade::Fail => self.paint("1;31", "fail"),
        }
    }
}

/// A path as people read it: the home directory as `~`.
pub(crate) fn tilde(path: &Path) -> String {
    let shown = path.display().to_string();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && shown.starts_with(&format!("{home}/")) => {
            format!("~{}", &shown[home.len()..])
        }
        _ => shown,
    }
}

/// Suggested commands under a heading: each command, then what it does
/// as a sentence. Doctor's `Fix:` is for repairs; this is for what to
/// do next.
pub(crate) fn next(heading: &str, actions: &[Action], style: Style) -> String {
    if actions.is_empty() {
        return String::new();
    }
    let width = actions.iter().map(|a| a.cmd.chars().count()).max().unwrap_or(0);
    let mut out = format!("{heading}\n");
    for action in actions {
        let pad = " ".repeat(width - action.cmd.chars().count());
        out.push_str(&format!(
            "  {}{pad}   {}\n",
            style.paint("1", &action.cmd),
            sentence(&upper_first(&action.why))
        ));
    }
    out
}

/// A length of time in the largest whole unit: "4 hours", "1 day".
pub fn human_age(secs: u64) -> String {
    match secs {
        s if s < 60 => counted(s as usize, "second", "seconds"),
        s if s < 3600 => counted((s / 60) as usize, "minute", "minutes"),
        s if s < 86400 => counted((s / 3600) as usize, "hour", "hours"),
        s => counted((s / 86400) as usize, "day", "days"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_aligns_commands_and_writes_sentences() {
        let actions = [
            Action::new("update", "kuma update", "builds your system again"),
            Action::new("doctor", "kuma doctor", "checks this computer's health in detail"),
        ];
        assert_eq!(
            next("Next", &actions, Style { color: false }),
            "Next\n  kuma update   Builds your system again.\n  \
             kuma doctor   Checks this computer's health in detail.\n"
        );
        assert_eq!(next("Next", &[], Style { color: false }), "");
    }

    #[test]
    fn counts_and_lists_read_as_words() {
        assert_eq!(counted(1, "app", "apps"), "1 app");
        assert_eq!(counted(3, "app", "apps"), "3 apps");
        assert_eq!(and_list(&["a", "b", "c"]), "a, b and c");
        assert_eq!(human_size("299G"), "299 GB");
    }
}
