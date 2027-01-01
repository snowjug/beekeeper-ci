//! Natural requests in English, Hindi and Hinglish, and the action that each means (`native/benchmark/requests.json`):
//! how often the instant path reads them, and how long that takes; and, with `BEEKEEPER_SMART_URL` set, what a model
//! makes of those it does not. `--nocapture` shows the report.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{self, Platform};
use beekeeper_core::commands::{self, Context};
use beekeeper_core::context::Snapshot;
use beekeeper_core::llm::Provider;
use beekeeper_core::smart::{self, Reply, tools};
use beekeeper_platform::SystemPlatform;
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

/// What the instant path does with the words, as `submit` reads them: one command, or several said in one request.
fn read(say: &str) -> Vec<(String, Value)> {
    let context = Context {
        now: NOW,
        zone: &Utc,
        heard: true,
        turns: &[],
    };
    let intent = commands::natural::understand_naturally(say, &context).0;
    // A guess at an app's name is taken: the PC of the person has the apps that he names.
    if let Some(steps) = actions::commands_in_turn(say, intent.as_ref(), &context, |_| true) {
        return steps
            .into_iter()
            .map(|(_, step)| (step.id.to_string(), step.slots))
            .collect();
    }
    intent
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

/// The requests that the instant path reads nothing in go to the model at `BEEKEEPER_SMART_URL` (the app's llama-server
/// or another OpenAI-compatible address), as the app sends them: how often it calls what was meant, and how long until
/// the first call. Nothing is done. Not run without that address. With `BEEKEEPER_SMART_ALL` set every request goes to
/// the model, to compare models.
#[test]
fn the_smart_path_reads_what_the_instant_path_does_not() {
    let Ok(url) = std::env::var("BEEKEEPER_SMART_URL") else {
        return;
    };
    let all = std::env::var_os("BEEKEEPER_SMART_ALL").is_some();
    let provider = Provider {
        id: "local".into(),
        base_url: url,
        model: "local".into(),
        key: std::env::var("BEEKEEPER_SMART_KEY").ok(),
        local: true,
    };
    let platform = SystemPlatform::new(std::env::temp_dir().join("bk-smart-bench"), None);
    let ok = |status: &Result<u16, _>| matches!(status, Ok(200..300));
    let warmed = platform.post_lines(&smart::warm_up(&provider, true), &mut |_| true);
    assert!(ok(&warmed), "the model does not answer: {warmed:?}");
    let context = Context {
        now: NOW,
        zone: &Utc,
        heard: true,
        turns: &[],
    };
    let cases = cases();
    let mut score: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    let mut missed = Vec::new();
    let mut first_calls = Vec::new();
    let mut replies = Vec::new();
    let (mut asked, mut read_right) = (0, 0);
    for case in &cases {
        let instant = read(&case.say);
        let entry = score.entry(case.lang.clone()).or_default();
        entry.2 += 1;
        if right(case, &instant) {
            entry.0 += 1;
        }
        // Only what no command reads reaches a model.
        if !instant.is_empty() && !all {
            continue;
        }
        let post = smart::request(
            &provider,
            &case.say,
            "Monday 2026-06-15 10:30",
            &Snapshot::default(),
            true,
        );
        let mut reply = Reply::default();
        let mut got: Vec<(String, Value)> = Vec::new();
        let mut first = None;
        let started = Instant::now();
        let mut add = |calls: Vec<(String, Value)>| {
            for (name, args) in calls {
                if let Some(intent) = tools::intent(&name, &args, &context) {
                    let call = (intent.id.to_string(), intent.slots);
                    if !got.contains(&call) {
                        first.get_or_insert(started.elapsed());
                        got.push(call);
                    }
                }
            }
        };
        let status = platform.post_lines(&post, &mut |line| {
            add(reply.line(line));
            true
        });
        add(reply.finish());
        let whole = started.elapsed();
        assert!(ok(&status), "{:?}: {status:?}", case.say);
        asked += 1;
        replies.push(whole);
        if right(case, &got) {
            entry.1 += 1;
            read_right += 1;
            first_calls.extend(first);
        } else {
            let answer = reply.answer().unwrap_or_default();
            missed.push(format!(
                "  [{}] {:?} -> {got:?} {answer:?} ({status:?}, {whole:?})",
                case.lang, case.say
            ));
        }
    }
    first_calls.sort();
    replies.sort();
    let of = |times: &[Duration], share: usize| {
        times
            .get(times.len().saturating_sub(1) * share / 100)
            .copied()
            .unwrap_or_default()
    };
    let at = |share: usize| of(&first_calls, share);
    println!("first call: p50 {:?}, p95 {:?}", at(50), at(95));
    let (whole50, whole95) = (of(&replies, 50), of(&replies, 95));
    println!("whole answer: p50 {whole50:?}, p95 {whole95:?}");
    for (lang, (instant, model, total)) in &score {
        if all {
            println!("{lang}: {model}/{total} by the model alone, {instant} instantly");
        } else {
            println!(
                "{lang}: {instant}/{total} instantly, {model} more by the model: {}%",
                (instant + model) * 100 / total
            );
        }
    }
    println!("missed by the model:\n{}", missed.join("\n"));
    // The floors are well under what Qwen3-1.7B measured (52% of the misses; a first call in seconds under load).
    assert!(
        asked > 0 && read_right * 100 >= asked * 40,
        "the model read {read_right} of the {asked} requests that reached it"
    );
    assert!(
        at(50) <= Duration::from_secs(30),
        "half the first calls took over {:?}",
        at(50)
    );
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
    for (lang, floor) in [("en", 95), ("hinglish", 91), ("hi", 93)] {
        let (correct, total) = score[lang];
        assert!(
            correct * 100 / total >= floor,
            "{lang}: {correct}/{total} is under {floor}%"
        );
    }
}
