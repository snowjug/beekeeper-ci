//! Which programs Beekeeper never scrolls (`isOffLimits` in `src/shared/guardian/policy.ts`): the built-in list (password
//! managers, shells, the registry editor) and the user's rules that say "never"; and what those rules say of an app that
//! a model asks to open or close.

use serde_json::Value;

use crate::apps::{normalize_app_name, programs_of};
use crate::processes::is_blocked;
use crate::text::as_matched;

/// What the user's rules say of an app that is opened, switched to or closed by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Never touched: a password manager, a shell, or a rule that says so.
    Never,
    Ask,
    Allow,
}

/// What is said of an app by its `names` (its name and what starts it), its window not yet known: "never" and "ask" also
/// hold when the rule is for windows with some words in their title, "allow" only when it is for all of them.
pub fn access(settings: &Value, names: &[String]) -> Option<Access> {
    let programs = |name: &str| {
        let mut programs = programs_of(name);
        programs.push(name.to_string());
        programs.into_iter().map(|name| program(&name))
    };
    let named: Vec<String> = names.iter().flat_map(|name| programs(name)).collect();
    if named.iter().any(|name| is_blocked(name)) {
        return Some(Access::Never);
    }
    let rules = settings["guardian"]["appRules"].as_array();
    let rules: Vec<&Value> = rules
        .into_iter()
        .flatten()
        .filter(|rule| {
            programs(rule["app"].as_str().unwrap_or_default()).any(|name| named.contains(&name))
        })
        .collect();
    let any = |access: &str| rules.iter().any(|rule| rule["access"] == access);
    if any("never") {
        Some(Access::Never)
    } else if any("ask") {
        Some(Access::Ask)
    } else {
        rules
            .iter()
            .any(|rule| {
                rule["access"] == "allow"
                    && words(rule["title"].as_str().unwrap_or_default()).is_empty()
            })
            .then_some(Access::Allow)
    }
}

/// "C:\Program Files\Notepad\Notepad.EXE" -> "notepad".
pub(crate) fn program(value: &str) -> String {
    let base = value.trim().rsplit(['\\', '/']).next().unwrap_or_default();
    let base = base.to_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_string()
}

/// A title, or the words of a rule, as they are matched: nothing unseen, no look-alike forms, lower case.
fn words(text: &str) -> String {
    as_matched(text).to_lowercase()
}

/// The captions of the Control Panel's pages on an English Windows, as File Explorer, which draws it, titles them.
const CONTROL_PANEL_CAPTIONS: [&str; 25] = [
    "control panel",
    "all control panel items",
    "system and security",
    "network and internet",
    "network and sharing center",
    "hardware and sound",
    "programs",
    "default programs",
    "installed updates",
    "user accounts",
    "appearance and personalization",
    "clock and region",
    "ease of access",
    "programs and features",
    "security and maintenance",
    "power options",
    "devices and printers",
    "credential manager",
    "windows defender firewall",
    "bitlocker drive encryption",
    "backup and restore (windows 7)",
    "storage spaces",
    "sync center",
    "administrative tools",
    "windows tools",
];

/// Whether a window of File Explorer with this title (as `words` reads it) is the Control Panel: its whole caption, or
/// its path, never a folder that only has such words in its name.
fn is_control_panel(title: &str) -> bool {
    let caption = title
        .strip_suffix("file explorer")
        .filter(|rest| rest.ends_with(char::is_whitespace))
        .and_then(|rest| rest.trim_end().strip_suffix('-'))
        .filter(|rest| rest.ends_with(char::is_whitespace))
        .unwrap_or(title)
        .trim();
    CONTROL_PANEL_CAPTIONS.contains(&caption) || caption.starts_with("control panel\\")
}

/// Whether the window of `app` with `title` is one that is never touched. A rule with words of a title that cannot be
/// read, or not in full (`title_cut`), holds: it only makes things stricter.
pub fn off_limits(settings: &Value, app: &str, title: &str, title_cut: bool) -> bool {
    ruled_out(settings, app, title, title_cut, &["never"])
}

/// `off_limits`, where the rules that say "ask" hold too: for what is done with no question to put (a copy is kept).
pub(crate) fn held_back(settings: &Value, app: &str, title: &str, title_cut: bool) -> bool {
    ruled_out(settings, app, title, title_cut, &["never", "ask"])
}

fn ruled_out(settings: &Value, app: &str, title: &str, title_cut: bool, holds: &[&str]) -> bool {
    let name = program(app);
    if is_blocked(&name) {
        return true;
    }
    let title = words(title);
    let control_panel = name == "explorer" && is_control_panel(&title);
    let rules = settings["guardian"]["appRules"].as_array();
    rules.into_iter().flatten().any(|rule| {
        if !rule["access"]
            .as_str()
            .is_some_and(|access| holds.contains(&access))
        {
            return false;
        }
        let ruled = rule["app"].as_str().unwrap_or_default();
        let named = program(ruled) == name
            // "Google Chrome" holds for "chrome".
            || crate::apps::programs_of(ruled).iter().any(|other| program(other) == name)
            || (control_panel
                && ["control panel", "control"].contains(&normalize_app_name(ruled).as_str()));
        let wanted = words(rule["title"].as_str().unwrap_or_default());
        named && (wanted.is_empty() || title.is_empty() || title_cut || title.contains(&wanted))
    })
}
