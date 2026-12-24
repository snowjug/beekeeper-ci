//! The Hindi port against the app's `normalizeUtterance` on the generated cases (gen/contract.ts): typed, heard (no
//! typo forgiven) where that reads differently, and `endsWhatIsGoingOn`.

use std::collections::BTreeMap;

use beekeeper_core::commands::hindi::{
    Locale, Normalized, ends_what_is_going_on, normalize_utterance,
};
use beekeeper_core::commands::words::exactly;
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
