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
    /// Calls the notch over a full screen.
    Call,
}

/// Each shortcut's setting, what its "ctrl" and "win" are, and what it is when not set.
const CHOSEN: [(Key, &str, &str, &str, &str); 6] = [
    (Key::Panel, "keyPanel", "Ctrl+Alt+N", "Win+Alt+N", "off"),
    (
        Key::Notifications,
        "keyNotifications",
        "Ctrl+Alt+M",
        "Win+Alt+J",
        "off",
    ),
    (
        Key::CopyText,
        "keyCopyText",
        "Ctrl+Alt+T",
        "Win+Alt+C",
        "off",
    ),
    (
        Key::Microphone,
        "keyMicrophone",
        "Ctrl+Alt+V",
        "Win+Alt+V",
        "off",
    ),
    (Key::Agents, "keyAgents", "Ctrl+Alt+A", "Win+Alt+A", "off"),
    // The panel's Ctrl+Alt+N calls it too.
    (
        Key::Call,
        "keyFullScreen",
        "Ctrl+Alt+N",
        "Win+Alt+N",
        "ctrl",
    ),
];

impl Key {
    /// Its name in `settings.notch`.
    pub fn setting(self) -> &'static str {
        CHOSEN
            .iter()
            .find(|(key, ..)| *key == self)
            .map_or("", |&(_, setting, ..)| setting)
    }
}

/// What a press of the panel's, the notifications' or the call's shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    /// Calls the notch over what fills the screen, taking a captured mouse; closing the panel sends it back.
    pub call: bool,
    pub show: Show,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Panel,
    Notifications,
    /// The card of the agent that asks, over a full screen.
    Request,
}

/// As LiquidNotch: over a full screen each of these calls the notch, and an agent that asks comes first, with its card
/// rather than the panel. None for the other shortcuts.
pub fn press(key: Key, full_screen: bool, asking: bool) -> Option<Press> {
    let show = match key {
        Key::Panel | Key::Call if full_screen && asking => Show::Request,
        Key::Panel | Key::Call => Show::Panel,
        Key::Notifications => Show::Notifications,
        Key::CopyText | Key::Microphone | Key::Agents => return None,
    };
    let call = full_screen || key == Key::Call;
    Some(Press { call, show })
}

/// The shortcuts that the settings choose, of what is switched on; the call's only while something fills the screen.
fn chosen(settings: &Value, full_screen: bool) -> Vec<(Key, Accelerator)> {
    let notch = &settings["notch"];
    if notch["enabled"] == false {
        return Vec::new();
    }
    let on = |key: &str| notch[key].as_bool() != Some(false);
    CHOSEN
        .iter()
        .filter_map(|&(key, setting, ctrl, win, otherwise)| {
            let used = match key {
                Key::Notifications => on("notifications"),
                Key::CopyText => on("copyText"),
                Key::Agents => notch["agents"] == true,
                Key::Call => full_screen,
                _ => true,
            };
            let combo = match notch[setting].as_str().unwrap_or(otherwise) {
                "ctrl" => ctrl,
                "win" => win,
                _ => return None,
            };
            used.then_some((key, Accelerator::parse(combo)?))
        })
        .collect()
}

/// The shortcuts of Beekeeper itself, which the notch's leave to it.
fn apps(settings: &Value) -> Vec<Accelerator> {
    hotkeys::SHORTCUTS
        .iter()
        .filter_map(|name| hotkeys::shortcut_of(settings, name))
        .collect()
}

/// The shortcuts to register now, each combination once: one that the app's own shortcuts hold stays theirs.
pub fn bindings(settings: &Value, full_screen: bool) -> Vec<(Key, Accelerator)> {
    let mut held = apps(settings);
    chosen(settings, full_screen)
        .into_iter()
        .filter(|(_, combo)| {
            let free = !held.contains(combo);
            held.push(combo.clone());
            free
        })
        .collect()
}

/// The chosen shortcuts that Beekeeper's own shortcuts take, so that theirs do nothing.
pub fn held_by_app(settings: &Value, full_screen: bool) -> Vec<Key> {
    let apps = apps(settings);
    chosen(settings, full_screen)
        .into_iter()
        .filter(|(_, combo)| apps.contains(combo))
        .map(|(key, _)| key)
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
    fn over_a_full_screen_the_keys_call_the_notch_and_an_asking_agent_first() {
        let pressed = |key, full_screen, asking| {
            press(key, full_screen, asking).map(|press| (press.call, press.show))
        };
        assert_eq!(pressed(Key::Panel, false, true), Some((false, Show::Panel)));
        assert_eq!(pressed(Key::Panel, true, false), Some((true, Show::Panel)));
        assert_eq!(pressed(Key::Call, true, true), Some((true, Show::Request)));
        let list = pressed(Key::Notifications, true, true);
        assert_eq!(list, Some((true, Show::Notifications)));
        assert_eq!(pressed(Key::Microphone, true, false), None);
    }

    #[test]
    fn every_key_is_off_until_chosen_and_takes_its_ctrl_or_its_win_combination() {
        for which in ["ctrl", "win"] {
            let settings = json!({ "notch": {
                "keyPanel": which, "keyNotifications": which, "keyCopyText": which,
                "keyMicrophone": which, "keyAgents": which, "keyFullScreen": "off", "agents": true,
            }});
            let combos: Vec<String> = shown(&settings, true).into_iter().map(|(_, c)| c).collect();
            let expected: &[&str] = match which {
                "ctrl" => &[
                    "Ctrl+Alt+N",
                    "Ctrl+Alt+M",
                    "Ctrl+Alt+T",
                    "Ctrl+Alt+V",
                    "Ctrl+Alt+A",
                ],
                _ => &[
                    "Alt+Win+N",
                    "Alt+Win+J",
                    "Alt+Win+C",
                    "Alt+Win+V",
                    "Alt+Win+A",
                ],
            };
            assert_eq!(combos, expected);
        }
        // The call over a full screen can take the other combination, and shows only over one.
        let win = json!({ "notch": { "keyFullScreen": "win" } });
        assert!(shown(&win, false).is_empty());
        assert_eq!(shown(&win, true), [(Key::Call, "Alt+Win+N".into())]);
    }

    #[test]
    fn a_combination_of_beekeepers_own_shortcuts_is_left_to_them_and_said() {
        let settings = json!({
            "hotkeys": { "capture": "Ctrl+Alt+M" },
            "notch": { "keyNotifications": "ctrl", "keyPanel": "ctrl" },
        });
        assert_eq!(held_by_app(&settings, true), [Key::Notifications]);
        assert_eq!(Key::Notifications.setting(), "keyNotifications");
        // The panel's key, which calls it over a full screen too, is its own.
        assert_eq!(shown(&settings, true), [(Key::Panel, "Ctrl+Alt+N".into())]);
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
