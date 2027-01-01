//! The notch's global shortcuts (`notch.keyPanel`…): each off, or its Ctrl or its Win combination. The one that calls
//! the notch over a full screen is on by default, and registered only while something fills the screen.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use serde_json::Value;

use crate::hotkeys::{self, Accelerator};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Opens the panel, or closes it.
    Panel,
    /// Opens the panel on the notifications, or closes them.
    Notifications,
    /// Copies text from the screen.
    CopyText,
    /// Mutes or unmutes the microphone.
    Microphone,
    /// Goes to the agent that waits.
    Agents,
    /// Calls the notch over a full screen, or sends it away.
    Call,
}

/// Each chosen shortcut's setting, and what its "ctrl" and "win" are.
const CHOSEN: [(Key, &str, &str, &str); 5] = [
    (Key::Panel, "keyPanel", "Ctrl+Alt+N", "Win+Alt+N"),
    (
        Key::Notifications,
        "keyNotifications",
        "Ctrl+Alt+M",
        "Win+Alt+J",
    ),
    (Key::CopyText, "keyCopyText", "Ctrl+Alt+T", "Win+Alt+C"),
    (Key::Microphone, "keyMicrophone", "Ctrl+Alt+V", "Win+Alt+V"),
    (Key::Agents, "keyAgents", "Ctrl+Alt+A", "Win+Alt+A"),
];

/// The shortcuts to register now, each combination once: one that the app's own shortcuts hold stays theirs.
pub fn bindings(settings: &Value, full_screen: bool) -> Vec<(Key, Accelerator)> {
    let notch = &settings["notch"];
    if notch["enabled"] == false {
        return Vec::new();
    }
    let on = |key: &str| notch[key].as_bool() != Some(false);
    let chosen = CHOSEN.iter().filter_map(|&(key, setting, ctrl, win)| {
        let used = match key {
            Key::Notifications => on("notifications"),
            Key::CopyText => on("copyText"),
            Key::Agents => notch["agents"] == true,
            _ => true,
        };
        let combo = match notch[setting].as_str() {
            Some("ctrl") => ctrl,
            Some("win") => win,
            _ => return None,
        };
        used.then_some((key, combo))
    });
    // The panel's Ctrl+Alt+N calls it too.
    let call = (full_screen && on("keyFullScreen")).then_some((Key::Call, "Ctrl+Alt+N"));
    let mut held: Vec<Accelerator> = hotkeys::SHORTCUTS
        .iter()
        .filter_map(|name| hotkeys::shortcut_of(settings, name))
        .collect();
    chosen
        .chain(call)
        .filter_map(|(key, combo)| {
            let combo = Accelerator::parse(combo)?;
            if held.contains(&combo) {
                return None;
            }
            held.push(combo.clone());
            Some((key, combo))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn shown(settings: &Value, full_screen: bool) -> Vec<(Key, String)> {
        bindings(settings, full_screen)
            .into_iter()
            .map(|(key, combo)| (key, combo.shown()))
            .collect()
    }

    #[test]
    fn nothing_but_the_call_over_a_full_screen_by_default() {
        assert!(shown(&json!({}), false).is_empty());
        assert_eq!(shown(&json!({}), true), [(Key::Call, "Ctrl+Alt+N".into())]);
    }

    #[test]
    fn copy_text_switched_off_takes_its_key_away() {
        let on = json!({ "notch": { "keyCopyText": "ctrl" } });
        assert_eq!(shown(&on, false), [(Key::CopyText, "Ctrl+Alt+T".into())]);
        let off = json!({ "notch": { "keyCopyText": "ctrl", "copyText": false } });
        assert!(shown(&off, false).is_empty());
    }

    #[test]
    fn a_combination_is_registered_once_and_not_over_the_apps_own() {
        let settings = json!({
            "hotkeys": { "capture": "Ctrl+Alt+M" },
            "notch": {
                "keyPanel": "ctrl", "keyNotifications": "ctrl", "keyCopyText": "win",
                "keyMicrophone": "off", "keyAgents": "win",
            },
        });
        // The panel's key calls it over a full screen too; the agents are off.
        assert_eq!(
            shown(&settings, true),
            [
                (Key::Panel, "Ctrl+Alt+N".into()),
                (Key::CopyText, "Alt+Win+C".into()),
            ]
        );
    }
}
