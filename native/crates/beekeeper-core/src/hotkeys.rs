//! The global shortcuts as the settings write them ("Ctrl+Shift+Space"): the port of `parseAccelerator` of
//! `src/shared/hotkeys.ts`.

use serde_json::{Value, json};

use crate::text::js_trim;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

impl Modifier {
    const ORDER: [Modifier; 4] = [
        Modifier::Ctrl,
        Modifier::Alt,
        Modifier::Shift,
        Modifier::Win,
    ];

    fn named(name: &str) -> Option<Modifier> {
        Some(match name {
            "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => Modifier::Ctrl,
            "alt" | "option" => Modifier::Alt,
            "shift" => Modifier::Shift,
            "win" | "windows" | "super" | "meta" | "cmd" => Modifier::Win,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
            Modifier::Win => "Win",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accelerator {
    pub modifiers: Vec<Modifier>,
    pub key: String,
}

/// The shortcuts of `settings.hotkeys` that the app registers, in this order: of two with one accelerator, the first
/// keeps it.
pub const SHORTCUTS: [&str; 4] = ["assistant", "dictation", "capture", "circle"];

/// The accelerator of the shortcut `name` in these settings.
pub fn shortcut_of(settings: &Value, name: &str) -> Option<Accelerator> {
    settings["hotkeys"][name]
        .as_str()
        .and_then(Accelerator::parse)
}

/// Whether a pressed shortcut is the assistant's, which opens the bar. Others that the system sends, such as one that is
/// only tried to see whether it is free, open nothing.
pub fn opens_bar(settings: &Value, pressed: impl Fn(&str) -> bool) -> bool {
    shortcut_of(settings, "assistant").is_some_and(|accelerator| pressed(&accelerator.for_system()))
}

/// Whether a pressed shortcut other than dictation's takes a screenshot instead of opening the bar; `pressed` tells
/// whether an accelerator, as `for_system` writes it, is the one.
pub fn takes_screenshot(settings: &Value, pressed: impl Fn(&str) -> bool) -> bool {
    let is = |name| {
        shortcut_of(settings, name).is_some_and(|accelerator| pressed(&accelerator.for_system()))
    };
    is("capture") && !is("assistant")
}

/// Whether a pressed shortcut other than dictation's opens Circle to Search.
pub fn opens_circle(settings: &Value, pressed: impl Fn(&str) -> bool) -> bool {
    let is = |name| {
        shortcut_of(settings, name).is_some_and(|accelerator| pressed(&accelerator.for_system()))
    };
    is("circle") && !is("assistant") && !is("capture")
}

/// `hotkeys:status`: each shortcut of the settings and whether it is registered (`registered` is given an accelerator as
/// `for_system` writes it).
pub fn status(settings: &Value, registered: impl Fn(&str) -> bool) -> Value {
    let entries = ["assistant", "circle", "capture", "dictation"].map(|name| {
        let held = shortcut_of(settings, name)
            .is_some_and(|accelerator| registered(&accelerator.for_system()));
        let accelerator = settings["hotkeys"][name].as_str().unwrap_or_default();
        let mut entry = json!({ "accelerator": accelerator, "registered": held });
        if !held {
            entry["error"] = "Already in use by another application.".into();
        }
        (name.to_string(), entry)
    });
    Value::Object(entries.into_iter().collect())
}

/// What is said about the shortcuts that `status` shows as not registered (`takenNotice`, src/main/hotkeys.ts): without a
/// word, their keys would just do nothing.
pub fn taken_notice(status: &Value) -> Option<String> {
    let taken: Vec<&str> = SHORTCUTS
        .iter()
        .filter(|name| status[**name]["registered"] != true)
        .filter_map(|name| status[*name]["accelerator"].as_str())
        .filter(|accelerator| !accelerator.is_empty())
        .collect();
    (!taken.is_empty()).then(|| {
        format!(
            "Another app uses {}. Change it in Settings > Hotkeys.",
            taken.join(", ")
        )
    })
}

/// The combinations offered when the chosen one is taken (`suggestAlternative`, src/shared/hotkeys.ts).
const ALTERNATIVES: [&str; 6] = [
    "Ctrl+Alt+Space",
    "Ctrl+Shift+B",
    "Alt+Shift+Space",
    "Ctrl+Alt+B",
    "Ctrl+Shift+F9",
    "Ctrl+Alt+F10",
];

/// The system's global shortcuts, as the app holds them.
pub trait Registry {
    fn holds(&self, accelerator: &Accelerator) -> bool;
    /// Registers one for the app; whether the system gave it.
    fn register(&mut self, accelerator: &Accelerator) -> bool;
    /// Lets one go; whether it did.
    fn unregister(&mut self, accelerator: &Accelerator) -> bool;
}

/// `hotkeys:set` (`HotkeyManager.set`): the shortcut `id` of these settings becomes `requested`, registered first and
/// then saved by `save`, which is given the accelerator as it is shown; what was held is taken back when either fails.
/// The answer is the page's `HotkeySetResult`; an error is a change that could not be saved.
pub fn change(
    settings: &Value,
    id: &str,
    requested: &str,
    system: &mut impl Registry,
    save: impl FnOnce(&str) -> Result<(), String>,
) -> Result<Value, String> {
    let refused = |reason: &str, message: &str| {
        Ok(json!({ "ok": false, "reason": reason, "message": message }))
    };
    if !SHORTCUTS.contains(&id) {
        return refused("invalid", "Beekeeper has no such shortcut.");
    }
    let Some(chosen) = Accelerator::parse(requested) else {
        return refused(
            "invalid",
            "Use at least one modifier (Ctrl, Alt, Shift or Win) plus one key.",
        );
    };
    if chosen.is_typing_combo() {
        return refused(
            "reserved",
            "Shift plus a letter or digit would interfere with typing. Add Ctrl or Alt.",
        );
    }
    let shown = chosen.shown();
    let used = ["assistant", "circle", "capture", "dictation"]
        .map(|other| (other, shortcut_of(settings, other)));
    let taken: Vec<String> = used
        .iter()
        .filter_map(|(_, held)| held.as_ref().map(Accelerator::shown))
        .collect();
    if let Some((other, _)) = used
        .iter()
        .find(|(other, held)| *other != id && held.as_ref() == Some(&chosen))
    {
        let label = match *other {
            "assistant" => "the assistant",
            "circle" => "Circle to Search",
            "capture" => "Capture Studio",
            _ => "dictation",
        };
        return Ok(conflict(
            format!("{shown} is already used for {label}."),
            &taken,
            system,
        ));
    }
    let previous = shortcut_of(settings, id).filter(|previous| system.holds(previous));
    if let Some(previous) = &previous {
        system.unregister(previous);
    }
    if !system.register(&chosen) {
        // What worked before comes back, so that the user is never left without the shortcut.
        if let Some(previous) = &previous {
            system.register(previous);
        }
        let mut taken = taken;
        taken.push(shown.clone());
        return Ok(conflict(
            format!("{shown} is already in use by another application."),
            &taken,
            system,
        ));
    }
    if let Err(error) = save(&shown) {
        system.unregister(&chosen);
        if let Some(previous) = &previous {
            system.register(previous);
        }
        return Err(error);
    }
    Ok(json!({ "ok": true, "accelerator": shown }))
}

/// A refusal that offers the first of `ALTERNATIVES` that nothing holds.
fn conflict(message: String, taken: &[String], system: &mut impl Registry) -> Value {
    let free = ALTERNATIVES.iter().find(|candidate| {
        if taken.iter().any(|held| held == *candidate) {
            return false;
        }
        let Some(accelerator) = Accelerator::parse(candidate) else {
            return false;
        };
        // One that cannot be let go again is not offered: it would stay held.
        system.register(&accelerator) && system.unregister(&accelerator)
    });
    let mut refused = json!({ "ok": false, "reason": "conflict", "message": message });
    if let Some(free) = free {
        refused["message"] = format!("{message} Try {free}.").into();
        refused["suggestion"] = (*free).into();
    }
    refused
}

fn key_named(raw: &str) -> Option<String> {
    let lower = raw.to_lowercase();
    let named = match lower.as_str() {
        "space" | "spacebar" => "Space",
        "enter" | "return" => "Enter",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" | "del" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "plus" => "Plus",
        "minus" => "Minus",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "quote" => "'",
        "backquote" => "`",
        "esc" | "escape" => "Escape",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    let function = lower
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok().filter(|_| !n.starts_with('0')));
    if function.is_some_and(|n| (1..=24).contains(&n)) {
        return Some(lower.to_uppercase());
    }
    let mut chars = lower.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        if only.is_ascii_alphanumeric() {
            return Some(only.to_ascii_uppercase().to_string());
        }
        if ",./\\;'`[]=-".contains(only) && raw.len() == 1 {
            return Some(raw.to_string());
        }
    }
    None
}

impl Accelerator {
    /// At least one modifier and exactly one key, or None.
    pub fn parse(input: &str) -> Option<Accelerator> {
        let parts: Vec<&str> = input.split('+').map(js_trim).collect();
        if parts.len() < 2 || parts.iter().any(|part| part.is_empty()) {
            return None;
        }
        let mut chosen = Vec::new();
        let mut key = None;
        for part in parts {
            if let Some(modifier) = Modifier::named(&part.to_lowercase()) {
                chosen.push(modifier);
                continue;
            }
            if key.is_some() {
                return None;
            }
            key = Some(key_named(part)?);
        }
        let key = key?;
        if chosen.is_empty() {
            return None;
        }
        let modifiers = Modifier::ORDER
            .into_iter()
            .filter(|modifier| chosen.contains(modifier))
            .collect();
        Some(Accelerator { modifiers, key })
    }

    /// "Ctrl+Shift+Space".
    pub fn shown(&self) -> String {
        self.joined(|modifier| modifier.name(), &self.key)
    }

    /// The names that the global shortcuts of the systems are registered with ("Control+Shift+Space").
    pub fn for_system(&self) -> String {
        let key = match self.key.as_str() {
            "Plus" => "=",
            "Minus" => "-",
            other => other,
        };
        self.joined(
            |modifier| match modifier {
                Modifier::Ctrl => "Control",
                Modifier::Win => "Super",
                other => other.name(),
            },
            key,
        )
    }

    fn joined(&self, name: impl Fn(Modifier) -> &'static str, key: &str) -> String {
        self.modifiers
            .iter()
            .map(|&modifier| name(modifier))
            .chain(std::iter::once(key))
            .collect::<Vec<_>>()
            .join("+")
    }

    /// Shift with a letter or digit alone would stop the user from typing it.
    pub fn is_typing_combo(&self) -> bool {
        self.modifiers == [Modifier::Shift]
            && self.key.len() == 1
            && self
                .key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    }
}
