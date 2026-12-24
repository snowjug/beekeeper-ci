//! What a request may point at: words like "that" put back, and what is kept of the latest requests.

use std::cell::Cell;
use std::collections::HashSet;

use beekeeper_core::commands::{Context, Turn, parse};
use beekeeper_core::context::{ActiveApp, RECENT, Recent, Snapshot, points_at_screen, refer_back};
use chrono::Utc;
use serde_json::json;

/// The turn that the parser's intent for `words` leaves.
fn turn(words: &str) -> Turn {
    let context = Context {
        now: 0,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    let intent = parse(words, &context).unwrap_or_else(|| panic!("{words}"));
    Turn {
        command_id: Some(intent.id.to_string()),
        slots: intent.slots,
        context: serde_json::Value::Null,
        at: 0,
        request: 0,
    }
}

/// What `words` stand for after the requests `before`: the command and its slots.
fn after(before: &[&str], words: &str) -> Option<(&'static str, serde_json::Value)> {
    let turns: Vec<Turn> = before.iter().map(|words| turn(words)).collect();
    refer_back(words, &turns, 0).map(|intent| (intent.id, intent.slots))
}

#[test]
fn that_is_what_was_just_searched_played_or_opened() {
    let (id, slots) = after(&["search for lofi beats"], "open that in brave").unwrap();
    assert_eq!(id, "web-search");
    assert_eq!(slots["query"], "lofi beats");
    assert_eq!(slots["browser"], "brave");

    // The engine stays, and a command that opens nothing is passed over.
    let (id, slots) = after(
        &["search google for rust traits", "what time is it"],
        "do the same in chrome",
    )
    .unwrap();
    assert_eq!(
        (id, slots["engine"].as_str()),
        ("web-search", Some("google"))
    );
    assert_eq!(slots["query"], "rust traits");

    let (id, slots) = after(&["search for lofi"], "play that on youtube").unwrap();
    assert_eq!((id, slots["query"].as_str()), ("youtube", Some("lofi")));

    let (id, slots) = after(&["play jazz on youtube"], "open it in edge").unwrap();
    assert_eq!(id, "youtube");
    assert_eq!(slots["browser"], "edge");

    let (id, slots) = after(&["open github.com/anthropics"], "open that in firefox").unwrap();
    assert_eq!(id, "open-website");
    assert_eq!(slots["url"], "https://github.com/anthropics");

    let (id, slots) = after(&["open gmail"], "open it in brave").unwrap();
    assert_eq!(id, "open-website");
    assert_eq!(slots["host"], "mail.google.com");
}

#[test]
fn other_words_are_left_as_they_are() {
    assert_eq!(after(&["search for lofi"], "open notepad in brave"), None);
    assert_eq!(after(&["search for lofi"], "open that"), None);
    assert_eq!(after(&["what time is it"], "open that in brave"), None);
    // Nothing to open in a browser: an app that is no site.
    assert_eq!(after(&["open notepad"], "open that in brave"), None);
    assert!(refer_back("open that in brave", &[], 0).is_none());
    // What a model only proposed is nothing to point at.
    let mut proposed = turn("search for lofi");
    proposed.context = json!({ "proposed": true });
    assert!(refer_back("open that in brave", &[proposed], 0).is_none());
}

#[test]
fn a_browser_said_alone_corrects_the_request_just_made() {
    for (before, words, id, browser) in [
        ("open youtube", "no, in brave", "open-website", "brave"),
        (
            "search for lofi",
            "on chrome instead",
            "web-search",
            "chrome",
        ),
        ("youtube par lofi chalao", "brave mein", "youtube", "brave"),
        (
            "search for lofi",
            "in the edge browser",
            "web-search",
            "edge",
        ),
    ] {
        let (found, slots) = after(&[before], words).unwrap_or_else(|| panic!("{words}"));
        assert_eq!(
            (found, slots["browser"].as_str()),
            (id, Some(browser)),
            "{words}"
        );
    }
    // Only the request just made, and not for long.
    assert_eq!(
        after(&["open youtube", "what time is it"], "in brave"),
        None
    );
    assert!(refer_back("in brave", &[turn("open youtube")], 60_001).is_none());
    assert_eq!(after(&["open youtube"], "brave mein kholo"), None);
}

#[test]
fn hindi_and_hinglish_point_back_the_same_way() {
    let (id, slots) = after(&["search for lofi"], "isko brave mein kholo").unwrap();
    assert_eq!(
        (id, slots["browser"].as_str()),
        ("web-search", Some("brave"))
    );
    let (id, slots) = after(&["search for lofi"], "इसे क्रोम में खोलो").unwrap();
    assert_eq!(
        (id, slots["browser"].as_str()),
        ("web-search", Some("chrome"))
    );
    for words in ["wahi youtube pe chalao", "वही यूट्यूब पर चलाओ"] {
        let (id, slots) = after(&["search for lofi"], words).unwrap();
        assert_eq!(
            (id, slots["query"].as_str()),
            ("youtube", Some("lofi")),
            "{words}"
        );
    }
    for words in [
        "vahi youtube pe chalao",
        "yahi wala youtube pe chalao",
        "wahi wali youtube par chalao",
        "ye wala youtube pe chalao",
        "वही वाला यूट्यूब पर चलाओ",
        "youtube pe wahi wala chalao",
    ] {
        let (id, slots) =
            after(&["play lofi on youtube"], words).unwrap_or_else(|| panic!("{words}"));
        assert_eq!(
            (id, slots["query"].as_str()),
            ("youtube", Some("lofi")),
            "{words}"
        );
    }
    let (id, slots) = after(&["search for lofi"], "wahi wala brave mein kholo").unwrap();
    assert_eq!(
        (id, slots["browser"].as_str()),
        ("web-search", Some("brave"))
    );
    // With nothing to point at, the site is opened.
    assert_eq!(
        after(&["what time is it"], "yahi wala youtube pe chalao"),
        None
    );
}

#[test]
fn a_bit_more_is_the_step_just_taken() {
    let step = |before: &str, words: &str| {
        after(&[before], words).map(|(id, slots)| (id, slots["direction"].clone()))
    };
    for (before, words, direction) in [
        ("volume down", "a bit more", "down"),
        ("volume up", "more", "up"),
        ("volume 30", "thoda aur", "up"),
        ("volume up", "even quieter", "down"),
        ("volume down", "थोड़ा और बढ़ाओ", "up"),
        ("brightness up", "aur kam karo", "down"),
    ] {
        let target = before.split(' ').next().unwrap();
        assert_eq!(
            step(before, words),
            Some((target, json!(direction))),
            "{before} / {words}"
        );
    }
    // Only right after a step of its own kind.
    assert_eq!(step("what time is it", "a bit more"), None);
    assert_eq!(step("volume down", "even brighter"), None);
    assert!(refer_back("more", &[turn("volume up")], 3 * 60 * 1000).is_none());
}

#[test]
fn the_latest_exchanges_are_kept_in_the_order_asked() {
    let mut recent = Recent::default();
    let card = json!([{ "kind": "text", "title": "Done", "sensitive": false }]);
    let cards = card.as_array().unwrap();
    for request in [2, 1, 3] {
        recent.push(request, &format!("request {request}"), cards);
    }
    let said: Vec<String> = recent.exchanges().into_iter().map(|row| row.said).collect();
    assert_eq!(said, ["request 1", "request 2", "request 3"]);
    for request in 4..=20 {
        recent.push(request, "more", cards);
    }
    assert_eq!(recent.exchanges().len(), RECENT);

    let private = json!([{ "kind": "text", "title": "Secret", "sensitive": true }]);
    recent.push(
        21,
        "Search my PC for the payroll file",
        private.as_array().unwrap(),
    );
    let last = recent.exchanges().pop().unwrap();
    assert_eq!((last.answered.as_str(), last.keeps_here), ("", true));

    recent.forget(&HashSet::from([21]));
    assert_eq!(recent.exchanges().pop().unwrap().said, "more");
    let cleared = recent.cleared();
    recent.clear();
    assert!(recent.exchanges().is_empty());
    assert_ne!(recent.cleared(), cleared);
}

#[test]
fn a_password_manager_in_front_is_not_named() {
    let recent = Recent::default();
    for front in ["KeePassXC", "1Password.exe", "Bitwarden"] {
        assert_eq!(ActiveApp::new(front), None, "{front}");
    }
    let shot = Snapshot::take(Some("Code"), &recent);
    assert_eq!(shot.app.map(|app| app.name), Some("Code".to_string()));
    assert_eq!(Snapshot::take(None, &recent).app, None);
}

#[test]
fn the_selection_is_read_only_when_the_words_point_at_the_screen() {
    for words in [
        "what does this mean?",
        "summarise the selected text",
        "isko translate karo",
        "इसे हिंदी में बताओ।",
        "translate that",
    ] {
        assert!(points_at_screen(words, false), "{words}");
    }
    for words in [
        "what's the weather this week",
        "shut down this pc",
        "open youtube",
        "it is way too loud and I am leaving",
    ] {
        assert!(!points_at_screen(words, false), "{words}");
    }
    assert!(points_at_screen("reply to that", false));
    assert!(points_at_screen("what does it mean", false));
    // Something was said before: "that" means it, not the screen.
    assert!(!points_at_screen("translate that", true));

    let read = |front: &str, words: &str| {
        let calls = Cell::new(0);
        let shot = Snapshot::take(Some(front), &Recent::default()).with_selection(words, || {
            calls.set(calls.get() + 1);
            Some("bonjour".to_string())
        });
        (calls.get(), shot.selection)
    };
    assert_eq!(
        read("Code", "what does this mean"),
        (1, Some("bonjour".into()))
    );
    assert_eq!(read("Code", "open youtube"), (0, None));
    assert_eq!(read("KeePassXC", "what does this mean"), (0, None));
}
