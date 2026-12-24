//! The Hindi port against the app's `normalizeUtterance` on the generated cases (gen/contract.ts): typed, heard (no
//! typo forgiven) where that reads differently, and `endsWhatIsGoingOn`.

use std::collections::BTreeMap;

use beekeeper_core::actions::commands_in_turn;
use beekeeper_core::commands::hindi::{
    Locale, Normalized, ends_what_is_going_on, normalize_utterance,
};
use beekeeper_core::commands::natural::understand_naturally;
use beekeeper_core::commands::words::exactly;
use beekeeper_core::commands::{Context, Intent};
use chrono::Utc;
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    /// Utterances rewritten into English.
    changed: BTreeMap<String, String>,
    /// Utterances returned as they were said.
    unchanged: Unchanged,
    /// What is heard reads differently: text, locale and whether it changed.
    heard: BTreeMap<String, (String, String, bool)>,
    endings: BTreeMap<String, bool>,
}

#[derive(Deserialize)]
struct Unchanged {
    en: Vec<String>,
    hi: Vec<String>,
}

fn normalized(text: &str, locale: Locale, changed: bool) -> Normalized {
    Normalized {
        text: text.to_string(),
        locale,
        changed,
    }
}

#[test]
fn utterances_are_rewritten_as_the_app_rewrites_them() {
    let cases: Cases = serde_json::from_str(include_str!("../generated/hindi-cases.json")).unwrap();
    let rewritten = cases
        .changed
        .iter()
        .map(|(said, english)| (said, normalized(english, Locale::Hi, true)));
    let english = cases
        .unchanged
        .en
        .iter()
        .map(|said| (said, normalized(said, Locale::En, false)));
    let hindi = cases
        .unchanged
        .hi
        .iter()
        .map(|said| (said, normalized(said, Locale::Hi, false)));

    let mut checked = 0;
    let mut wrong = Vec::new();
    for (said, typed) in rewritten.chain(english).chain(hindi) {
        let heard = cases.heard.get(said).map(|(text, locale, changed)| {
            let locale = if locale == "hi" {
                Locale::Hi
            } else {
                Locale::En
            };
            normalized(text, locale, *changed)
        });
        for (is_heard, app) in [(false, &typed), (true, heard.as_ref().unwrap_or(&typed))] {
            checked += 1;
            let ours = exactly(is_heard, || normalize_utterance(said));
            if ours != *app {
                let how = if is_heard { " (heard)" } else { "" };
                wrong.push(format!("{said:?}{how}: app {app:?} / rust {ours:?}"));
            }
        }
    }
    for (said, &app) in &cases.endings {
        checked += 1;
        let ours = ends_what_is_going_on(said);
        if ours != app {
            wrong.push(format!(
                "{said:?} ends what is going on: app {app} / rust {ours}"
            ));
        }
    }
    assert!(checked > 0);
    assert!(
        wrong.is_empty(),
        "{} of {checked} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Each command that a request is done in turn as, with what it names.
type Steps = Vec<(&'static str, String)>;

/// The request as the bar reads it, and the commands that it is done in turn as.
fn read(said: &str) -> (Option<Intent>, Option<Steps>) {
    let context = Context {
        now: 0,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    let (intent, _) = understand_naturally(said, &context);
    let steps = commands_in_turn(said, intent.as_ref(), &context, |_| false);
    let steps = steps.map(|steps| {
        steps
            .into_iter()
            .map(|(_, step)| {
                let named = step.slots["query"].as_str();
                let named = named.or_else(|| step.slots["host"].as_str());
                (step.id, named.unwrap_or_default().to_string())
            })
            .collect()
    });
    (intent, steps)
}

#[test]
fn two_things_to_open_are_opened_in_turn_and_neither_is_searched() {
    for (said, opened) in [
        (
            "youtube kholo aur github.com chalao",
            [("open-app", "youtube"), ("open-website", "github.com")],
        ),
        (
            "google kholo aur github.com kholo",
            [("open-app", "google"), ("open-website", "github.com")],
        ),
        (
            "youtube kholo aur chrome chalao",
            [("open-app", "youtube"), ("open-app", "chrome")],
        ),
    ] {
        let (_, steps) = read(said);
        let opened = opened.map(|(id, named)| (id, named.to_string()));
        assert_eq!(steps.as_deref(), Some(&opened[..]), "{said}");
    }
}

#[test]
fn an_app_named_in_a_search_is_searched_for_in_the_browser() {
    let (intent, steps) = read("brave kholo aur firefox ke features search karo");
    let intent = intent.unwrap();
    assert_eq!(
        (
            intent.id,
            intent.slots["query"].as_str(),
            intent.slots["browser"].as_str()
        ),
        ("web-search", Some("firefox ke features"), Some("brave"))
    );
    assert_eq!(steps, None);
}

#[test]
fn words_about_a_request_run_none_of_it() {
    for said in [
        "translate youtube kholo aur lofi chalao",
        "what is the translation of youtube kholo aur lofi chalao",
    ] {
        let (intent, steps) = read(said);
        assert_ne!(intent.map(|intent| intent.id), Some("youtube"), "{said}");
        assert_eq!(steps, None, "{said}");
    }
}
