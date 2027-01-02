//! The bridge's rules, the settings and the shortcuts.

use std::path::PathBuf;

use beekeeper_core::hotkeys::Accelerator;
use beekeeper_core::{ipc, schema, settings};
use serde_json::json;

#[test]
fn every_pin_is_a_pin() {
    for label in ["pin-1", "pin-12"] {
        assert_eq!(ipc::role_of(label), "pin", "{label}");
        assert!(ipc::can_invoke(ipc::role_of(label), "pin:action"));
    }
    // Other labels are their own roles, which are refused when they are none.
    for label in ["studio", "pin", "pin-", "pin-1x"] {
        assert_eq!(ipc::role_of(label), label);
    }
    assert!(!ipc::can_invoke(ipc::role_of("pin-1x"), "pin:action"));
}

#[test]
fn each_window_may_call_and_receive_only_its_own_channels() {
    assert!(ipc::can_invoke("assistant", "assistant:submit"));
    assert!(!ipc::can_invoke("settings", "assistant:submit"));
    assert!(!ipc::can_invoke("assistant", "ai:setKey"));
    assert!(!ipc::can_invoke("assistant", "made:up"));
    assert!(ipc::can_receive("assistant", "assistant:show"));
    assert!(!ipc::can_receive("settings", "assistant:show"));
    let events = ipc::events_of("assistant");
    assert!(
        events
            .iter()
            .any(|(channel, _)| *channel == "assistant:show")
    );
    assert!(
        events
            .iter()
            .all(|(channel, _)| ipc::can_receive("assistant", channel))
    );
}

#[test]
fn every_kept_page_that_may_hear_the_settings_or_the_look_is_told() {
    // The bar is told first; the glow's window is made anew each time; pins are told by their windows' labels; this
    // version has no worker window yet.
    let elsewhere = ["assistant", "edgeGlow", "pin", "worker"];
    let roles = [
        "assistant",
        "circle",
        "studio",
        "onboarding",
        "settings",
        "dictation",
        "edgeGlow",
        "pin",
        "worker",
    ];
    for event in ["settings:changed", "theme:changed"] {
        for role in roles {
            assert!(
                !ipc::can_receive(role, event)
                    || elsewhere.contains(&role)
                    || ipc::KEPT_PAGES.contains(&role),
                "{role} misses {event}"
            );
        }
    }
}

#[test]
fn a_window_is_given_only_the_settings_that_its_page_reads() {
    let all = settings::defaults();
    let hint = |key: &str| (key == "speechKey").then(|| "••••••••abcd".to_string());
    let view = settings::view_for("assistant", &all, hint);
    assert_eq!(view["voice"]["ttsEnabled"], all["voice"]["ttsEnabled"]);
    assert!(view["voice"].get("wakePhrase").is_none());
    assert!(view.get("general").is_none());
    assert_eq!(
        view["keysSaved"],
        json!({ "speechKey": true, "elevenLabsKey": false })
    );
    // The settings window has all of them, and the key hints its page reads.
    let mut whole = settings::view_for("settings", &all, |_| None);
    let secrets = whole.as_object_mut().unwrap().remove("secrets").unwrap();
    assert_eq!(whole, all);
    assert_eq!(secrets["elevenLabsKey"], json!(null));
    assert_eq!(secrets["llmKeys"], json!({}));
    let hinted = settings::view_for("settings", &all, hint);
    assert_eq!(hinted["secrets"]["speechKey"], "••••••••abcd");
    assert_eq!(hinted["secrets"]["elevenLabsKey"], json!(null));
}

#[test]
fn a_change_from_a_page_is_taken_where_every_value_fits_its_field() {
    let current = settings::read_stored(Some(&json!({ "voice": { "ttsEnabled": false } })));
    let change = json!({ "voice": { "wakeWord": true, "nothing": 1 },
        "onboarding": { "completed": true } });
    let next = settings::patched(&current, &change).expect("a change");
    assert_eq!(next["voice"]["wakeWord"], true);
    assert_eq!(next["voice"]["ttsEnabled"], false);
    assert_eq!(next["voice"].get("nothing"), None);
    assert_eq!(next["onboarding"]["completed"], true);
    for change in [
        json!({ "voice": { "wakeWord": "yes" } }),
        json!({ "voice": { "ttsRate": 9 } }),
        json!({ "voice": null }),
        json!({ "hotkeys": { "assistant": "Alt+A" } }),
        json!({ "nothing": {} }),
        json!({ "ai": { "openAiEndpoint": "http://example.com" } }),
    ] {
        assert!(settings::patched(&current, &change).is_err(), "{change}");
    }
}

#[test]
fn turning_off_what_the_notch_reads_or_shows_holds_for_the_session() {
    let turned = |key: &str, on: bool| settings::restricts(&json!({ "notch": { key: on } }));
    for key in [
        "enabled",
        "notifications",
        "clipboard",
        "agents",
        "capturable",
    ] {
        assert!(turned(key, false), "{key}");
        assert!(!turned(key, true), "{key}");
    }
    assert!(!turned("shelf", false));
}

#[test]
fn a_window_changes_only_what_the_electron_app_lets_it() {
    let writes: serde_json::Value =
        serde_json::from_str(include_str!("../generated/settings-writes.json")).unwrap();
    let cases = writes["cases"].as_array().unwrap();
    assert!(cases.len() > 10);
    for case in cases {
        let role = case[0].as_str().unwrap();
        let mut refused = settings::refused_fields(role, &case[1]);
        refused.sort();
        let mut expected: Vec<String> = serde_json::from_value(case[2].clone()).unwrap();
        expected.sort();
        assert_eq!(refused, expected, "{role} {}", case[1]);
    }
    assert_eq!(
        settings::refused_fields("onboarding", &json!(null)),
        ["settings"]
    );
}

#[test]
fn only_the_settings_window_changes_the_start_at_sign_in() {
    let patch = json!({ "general": { "startWithWindows": true } });
    assert!(ipc::can_invoke("settings", "settings:update"));
    assert!(settings::refused_fields("settings", &patch).is_empty());
    assert_eq!(
        settings::refused_fields("onboarding", &patch),
        ["general.startWithWindows"]
    );
    for role in ["assistant", "studio", "dictation", "edge-glow"] {
        assert!(!ipc::can_invoke(role, "settings:update"), "{role}");
    }
}

#[test]
fn a_microphone_chosen_in_the_electron_app_is_left_to_the_system() {
    let stored =
        json!({ "voice": { "micDeviceId": "an-id-of-the-electron-page", "language": "hi" } });
    let read = settings::for_native(settings::read_stored(Some(&stored)));
    // Neither the assistant's page nor what dictation sends to its pill names a device that these pages cannot open.
    let view = settings::view_for("assistant", &read, |_| None);
    assert_eq!(view["voice"]["micDeviceId"], "default");
    assert_eq!(read["voice"]["micDeviceId"], "default");
    assert_eq!(read["voice"]["language"], "hi");
}

#[test]
fn the_electron_apps_data_is_where_beekeeper_user_data_says() {
    let app_data = PathBuf::from("/home/u/.config");
    let at = |chosen: Option<&str>| {
        settings::electron_data(chosen.map(Into::into), Some(app_data.clone()))
    };
    assert_eq!(at(Some("/mnt/share/bee")), Some("/mnt/share/bee".into()));
    for unset in [None, Some("")] {
        assert_eq!(at(unset), Some(app_data.join("Beekeeper")), "{unset:?}");
    }
    assert_eq!(settings::electron_data(None, None), None);
}

#[test]
fn a_stored_file_is_read_as_the_app_reads_it() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../generated/settings-cases.json")).unwrap();
    assert!(cases.len() > 20);
    for case in cases {
        let mut expected = settings::defaults();
        for (section, value) in case["read"].as_object().unwrap() {
            expected[section] = value.clone();
        }
        assert_eq!(
            settings::read_stored(Some(&case["stored"])),
            expected,
            "{}",
            case["stored"]
        );
    }
}

/// A build whose schema had no notch section read every one of his notch choices as the default.
#[test]
fn the_notch_choices_are_kept() {
    let chosen = json!({
        "enabled": false, "shape": "bezel", "glass": "crystal", "pillScale": 90,
        "capturable": true, "quiet": true, "otherWindows": "desktopOnly"
    });
    let read = settings::read_stored(Some(&json!({ "notch": chosen.clone() })));
    for (key, value) in chosen.as_object().unwrap() {
        assert_eq!(&read["notch"][key], value, "{key}");
    }
}

#[test]
fn every_pattern_of_the_settings_schema_is_read_by_the_engine() {
    fn walk(node: &serde_json::Value, seen: &mut usize) {
        if let Some(pattern) = schema::pattern(node) {
            assert!(pattern.is_ok(), "{node}");
            *seen += 1;
        }
        for child in node.as_object().into_iter().flat_map(|o| o.values()) {
            walk(child, seen);
        }
        for child in node.as_array().into_iter().flatten() {
            walk(child, seen);
        }
    }
    let mut seen = 0;
    let written = include_str!("../generated/settings-schema.json");
    walk(&serde_json::from_str(written).unwrap(), &mut seen);
    assert!(seen > 10);
}

#[test]
fn shortcuts_are_read_as_the_app_reads_them() {
    for (input, shown) in [
        ("ctrl+shift+space", Some("Ctrl+Shift+Space")),
        ("\u{feff}Ctrl+Space", Some("Ctrl+Space")),
        ("\u{85}Ctrl+Space", None),
        ("Shift+Ctrl+a", Some("Ctrl+Shift+A")),
        ("alt+shift+c", Some("Alt+Shift+C")),
        ("win+f5", Some("Win+F5")),
        ("cmd+;", Some("Win+;")),
        ("ctrl+f25", None),
        ("ctrl+f05", None),
        ("space", None),
        ("ctrl+shift", None),
        ("ctrl+a+b", None),
        ("ctrl++a", None),
        ("", None),
    ] {
        assert_eq!(
            Accelerator::parse(input).map(|a| a.shown()).as_deref(),
            shown,
            "{input:?}"
        );
    }
    assert!(Accelerator::parse("shift+a").unwrap().is_typing_combo());
    assert!(!Accelerator::parse("ctrl+a").unwrap().is_typing_combo());
    assert!(!Accelerator::parse("shift+space").unwrap().is_typing_combo());
}
