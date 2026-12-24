//! The global shortcuts that the app registers and what each does.

use beekeeper_core::hotkeys::{
    self, Accelerator, SHORTCUTS, opens_circle, shortcut_of, takes_screenshot,
};
use beekeeper_core::settings;
use serde_json::{Value, json};

/// The system's shortcuts, faked: those in `others` belong to another app, and those in `stuck` cannot be let go.
#[derive(Default)]
struct Keys {
    held: Vec<String>,
    others: Vec<&'static str>,
    stuck: Vec<&'static str>,
}

impl hotkeys::Registry for Keys {
    fn holds(&self, accelerator: &Accelerator) -> bool {
        self.held.contains(&accelerator.shown())
    }

    fn register(&mut self, accelerator: &Accelerator) -> bool {
        let free = !self.others.contains(&accelerator.shown().as_str()) && !self.holds(accelerator);
        if free {
            self.held.push(accelerator.shown());
        }
        free
    }

    fn unregister(&mut self, accelerator: &Accelerator) -> bool {
        if self.stuck.contains(&accelerator.shown().as_str()) {
            return false;
        }
        self.held.retain(|held| *held != accelerator.shown());
        true
    }
}

fn registered() -> Keys {
    Keys {
        held: [
            "Ctrl+Shift+Space",
            "Alt+Shift+S",
            "Alt+Shift+D",
            "Alt+Shift+C",
        ]
        .map(String::from)
        .to_vec(),
        ..Keys::default()
    }
}

/// `hotkeys:set` on the defaults with `keys`, and what was saved.
fn set(id: &str, requested: &str, keys: &mut Keys) -> (Value, Option<String>) {
    let settings = settings::defaults();
    let mut saved = None;
    let answer = hotkeys::change(&settings, id, requested, keys, |shown| {
        saved = Some(shown.to_string());
        Ok(())
    })
    .unwrap();
    (answer, saved)
}

#[test]
fn a_shortcut_is_registered_before_it_is_saved_and_the_old_one_let_go() {
    let mut keys = registered();
    let (answer, saved) = set("assistant", "ctrl + alt + j", &mut keys);
    assert_eq!(answer, json!({ "ok": true, "accelerator": "Ctrl+Alt+J" }));
    assert_eq!(saved.as_deref(), Some("Ctrl+Alt+J"));
    assert!(keys.held.contains(&"Ctrl+Alt+J".to_string()));
    assert!(!keys.held.contains(&"Ctrl+Shift+Space".to_string()));
}

#[test]
fn a_shortcut_that_cannot_be_had_leaves_the_old_one_and_offers_a_free_one() {
    let mut keys = registered();
    keys.others = vec!["Ctrl+Alt+J", "Ctrl+Alt+Space"];
    let (answer, saved) = set("assistant", "Ctrl+Alt+J", &mut keys);
    assert_eq!(answer["reason"], "conflict");
    assert_eq!(answer["suggestion"], "Ctrl+Shift+B");
    assert_eq!(
        answer["message"],
        "Ctrl+Alt+J is already in use by another application. Try Ctrl+Shift+B."
    );
    assert_eq!(saved, None);
    assert_eq!(keys.held.len(), 4);
    assert!(keys.held.contains(&"Ctrl+Shift+Space".to_string()));
}

#[test]
fn a_shortcut_tried_to_see_whether_it_is_free_opens_nothing_and_a_stuck_one_is_not_offered() {
    let mut keys = registered();
    keys.others = vec!["Ctrl+Alt+J", "Ctrl+Alt+Space"];
    keys.stuck = vec!["Ctrl+Shift+B"];
    let (answer, _) = set("assistant", "Ctrl+Alt+J", &mut keys);
    let offered = answer["suggestion"].as_str().unwrap();
    assert_ne!(offered, "Ctrl+Shift+B");
    assert!(!keys.held.contains(&offered.to_string()));

    let settings = settings::defaults();
    let opens = |pressed: &str| hotkeys::opens_bar(&settings, |a| a == pressed);
    assert!(opens("Control+Shift+Space"));
    for probe in ["Control+Shift+B", "Control+Alt+Space", "Alt+Shift+S"] {
        assert!(!opens(probe), "{probe}");
    }
}

#[test]
fn a_shortcut_of_another_part_and_one_that_would_stop_typing_are_refused_untried() {
    for (id, requested, reason) in [
        ("assistant", "Alt+Shift+S", "conflict"),
        ("assistant", "Alt+Shift+C", "conflict"),
        ("assistant", "Shift+A", "reserved"),
        ("assistant", "Space", "invalid"),
        ("palette", "Ctrl+Alt+J", "invalid"),
    ] {
        let mut keys = registered();
        let (answer, saved) = set(id, requested, &mut keys);
        assert_eq!(answer["ok"], false, "{id} {requested}");
        assert_eq!(answer["reason"], reason, "{id} {requested}");
        assert_eq!(saved, None, "{id} {requested}");
        assert_eq!(keys.held, registered().held, "{id} {requested}");
    }
    // Circle to Search has its shortcut too.
    let mut keys = registered();
    assert_eq!(set("circle", "Ctrl+Alt+J", &mut keys).0["ok"], true);
    assert!(!keys.held.contains(&"Alt+Shift+C".to_string()));
}

#[test]
fn a_change_that_cannot_be_saved_puts_the_old_shortcut_back() {
    let mut keys = registered();
    let settings = settings::defaults();
    let failed = hotkeys::change(&settings, "dictation", "Ctrl+Alt+D", &mut keys, |_| {
        Err("disk".to_string())
    });
    assert_eq!(failed, Err("disk".to_string()));
    assert!(keys.held.contains(&"Alt+Shift+D".to_string()));
    assert!(!keys.held.contains(&"Ctrl+Alt+D".to_string()));
}

#[test]
fn says_which_shortcuts_are_registered() {
    let settings = settings::defaults();
    let status = hotkeys::status(&settings, |accelerator| accelerator != "Alt+Shift+S");
    assert_eq!(status["assistant"]["registered"], true);
    assert!(status["assistant"].get("error").is_none());
    assert_eq!(status["assistant"]["accelerator"], "Ctrl+Shift+Space");
    assert_eq!(status["capture"]["registered"], false);
    assert!(status["capture"]["error"].is_string());
    assert_eq!(status["circle"]["registered"], true);
    assert!(status["circle"].get("error").is_none());
    assert_eq!(
        hotkeys::taken_notice(&status).as_deref(),
        Some("Another app uses Alt+Shift+S. Change it in Settings > Hotkeys.")
    );
    assert_eq!(
        hotkeys::taken_notice(&hotkeys::status(&settings, |_| true)),
        None
    );
}

#[test]
fn the_capture_shortcut_is_registered_and_takes_a_screenshot_without_the_bar() {
    let settings = settings::defaults();
    let registered: Vec<String> = SHORTCUTS
        .iter()
        .filter_map(|name| shortcut_of(&settings, name))
        .map(|accelerator| accelerator.for_system())
        .collect();
    for wanted in ["Control+Shift+Space", "Alt+Shift+S", "Alt+Shift+C"] {
        assert!(registered.iter().any(|a| a == wanted), "{wanted}");
    }
    let screenshot = |pressed: &str| takes_screenshot(&settings, |a| a == pressed);
    assert!(screenshot("Alt+Shift+S"));
    assert!(!screenshot("Control+Shift+Space"));
    let circle = |pressed: &str| opens_circle(&settings, |a| a == pressed);
    assert!(circle("Alt+Shift+C"));
    assert!(!circle("Alt+Shift+S"));

    // One accelerator for both: the assistant's is registered first and keeps it.
    let same = json!({ "hotkeys": { "assistant": "Alt+Shift+S", "capture": "Alt+Shift+S", "circle": "Alt+Shift+S" } });
    assert!(!takes_screenshot(&same, |a| a == "Alt+Shift+S"));
    assert!(!opens_circle(&same, |a| a == "Alt+Shift+S"));
}
