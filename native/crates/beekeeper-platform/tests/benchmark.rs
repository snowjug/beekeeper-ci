//! Natural requests in English, Hindi and Hinglish, and the action that each means (`native/benchmark/requests.json`):
//! how often the instant path reads them, and how long that takes. `--nocapture` shows the report.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use beekeeper_core::commands::{self, Context};
use chrono::Utc;
use serde_json::{Value, json};

const REQUESTS: &str = include_str!("../../../benchmark/requests.json");
/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;

struct Case {
    say: String,
    lang: String,
    /// Command ids ("a|b": either) with the slots that must be there.
    actions: Vec<(String, Value)>,
}

fn cases() -> Vec<Case> {
    let file: Value = serde_json::from_str(REQUESTS).unwrap();
    file.as_array()
        .unwrap()
        .iter()
        .map(|case| Case {
            say: case["say"].as_str().unwrap().to_string(),
            lang: case["lang"].as_str().unwrap().to_string(),
            actions: case["do"]
                .as_array()
                .unwrap()
                .iter()
                .map(|action| (action[0].as_str().unwrap().to_string(), action[1].clone()))
                .collect(),
        })
        .collect()
}

/// Whether an action is the one expected: slots equal, "key~" contains, "key@" is that time of day.
fn is_action(expected: &(String, Value), id: &str, slots: &Value) -> bool {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_lowercase();
    expected.0.split('|').any(|wanted| wanted == id)
        && expected.1.as_object().unwrap().iter().all(|(key, value)| {
            if let Some(key) = key.strip_suffix('~') {
                text(&slots[key]).contains(&text(value))
            } else if let Some(key) = key.strip_suffix('@') {
                slots[key].as_i64().is_some_and(|ms| {
                    let minutes = ms / 60_000;
                    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
                        == value.as_str().unwrap()
                })
            } else if value.is_number() {
                slots[key].as_f64() == value.as_f64()
            } else if value.is_string() {
                text(&slots[key]) == text(value)
            } else {
                slots[key] == *value
            }
        })
}

#[test]
fn a_switch_that_is_expected_must_be_there() {
    let expected = ("stop".to_string(), json!({ "dismissal": true }));
    assert!(is_action(&expected, "stop", &json!({ "dismissal": true })));
    assert!(!is_action(
        &expected,
        "stop",
        &json!({ "dismissal": false })
    ));
    assert!(!is_action(&expected, "stop", &json!({})));
}

fn read(say: &str) -> Vec<(String, Value)> {
    let context = Context {
        now: NOW,
        zone: &Utc,
        heard: true,
        turns: &[],
    };
    commands::understand(say, &context)
        .0
        .map(|intent| (intent.id.to_string(), intent.slots))
        .into_iter()
        .collect()
}

fn right(case: &Case, got: &[(String, Value)]) -> bool {
    got.len() == case.actions.len()
        && case
            .actions
            .iter()
            .zip(got)
            .all(|(expected, (id, slots))| is_action(expected, id, slots))
}

#[test]
fn the_instant_path_reads_natural_requests() {
    let cases = cases();
    assert!(cases.len() >= 200, "{} requests", cases.len());
    commands::warm_up();
    let mut score: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut missed = Vec::new();
    let mut times = Vec::new();
    for case in &cases {
        let started = Instant::now();
        let got = read(&case.say);
        times.push((started.elapsed(), case.say.as_str()));
        let entry = score.entry(case.lang.clone()).or_default();
        entry.1 += 1;
        if right(case, &got) {
            entry.0 += 1;
        } else {
            missed.push(format!("  [{}] {:?} -> {got:?}", case.lang, case.say));
        }
    }
    times.sort();
    let at = |share: usize| -> Duration { times[(times.len() - 1) * share / 100].0 };
    println!("instant path: p50 {:?}, p95 {:?}", at(50), at(95));
    for (time, say) in times.iter().rev().take(3) {
        println!("  slowest: {time:?} {say:?}");
    }
    for (lang, (correct, total)) in &score {
        println!("{lang}: {correct}/{total} ({}%)", correct * 100 / total);
    }
    println!("missed:\n{}", missed.join("\n"));
    // Floors, so that a change does not lose what is read today: raise them as more is read.
    for (lang, floor) in [("en", 82), ("hinglish", 87), ("hi", 89)] {
        let (correct, total) = score[lang];
        assert!(
            correct * 100 / total >= floor,
            "{lang}: {correct}/{total} is under {floor}%"
        );
    }
}
