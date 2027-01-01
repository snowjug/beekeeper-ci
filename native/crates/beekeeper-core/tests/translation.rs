use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use beekeeper_core::actions::FetchError;
use beekeeper_core::bar::Rect;
use beekeeper_core::circle::{Line, Word};
use beekeeper_core::llm::{Provider, providers, word_providers};
use beekeeper_core::settings::{defaults, patched};
use beekeeper_core::smart::Post;
use beekeeper_core::translation::{
    Reading, ask, held, is_read_from, messages, parse_translations, secrets_of_pieces,
    secrets_of_reading, sensitive_pieces, usable, within_limits, words_by_line,
};
use serde_json::{Value, json};

const CASES: &str = include_str!("../generated/translation-cases.json");

fn cases(name: &str) -> Vec<Value> {
    // What has the shape of a token stands as a name in the file (`gen/translation-cases.ts`).
    let dashes = "-".repeat(5);
    let text = CASES
        .replace("{KEY}", &format!("sk-{}", "a1B2c3D4".repeat(5)))
        .replace("{BEGIN}", &format!("{dashes}BEGIN PRIVATE KEY{dashes}"))
        .replace("{END}", &format!("{dashes}END PRIVATE KEY{dashes}"));
    let all: Value = serde_json::from_str(&text).unwrap();
    let cases = all[name].as_array().unwrap().clone();
    assert!(!cases.is_empty(), "{name}");
    cases
}

fn strings(value: &Value) -> Vec<String> {
    serde_json::from_value(value.clone()).unwrap()
}

fn lines(value: &Value) -> Vec<Line> {
    let number = |at: &Value| at.as_f64().unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|line| Line {
            words: line
                .as_array()
                .unwrap()
                .iter()
                .map(|word| Word {
                    text: word[0].as_str().unwrap().to_string(),
                    bbox: Rect {
                        x: number(&word[1]),
                        y: number(&word[2]),
                        width: number(&word[3]),
                        height: number(&word[4]),
                    },
                })
                .collect(),
        })
        .collect()
}

/// The first few cases that differ, so that a failure shows what differs.
fn agree(wrong: &[String], total: usize) {
    assert!(
        wrong.is_empty(),
        "{} of {total} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(5)].join("\n")
    );
}

#[test]
fn the_model_is_asked_what_the_electron_app_asks() {
    for case in cases("messages") {
        let code = case["code"].as_str().unwrap();
        let language = beekeeper_core::translation::language(code).unwrap();
        assert_eq!(
            messages(&strings(&case["pieces"]), language),
            case["messages"],
            "{code}"
        );
    }
    for case in cases("limits") {
        let pieces = strings(&case["pieces"]);
        assert_eq!(
            within_limits(&pieces),
            case["within"] == true,
            "{}",
            pieces.len()
        );
    }
    assert!(!within_limits(&[]));
    assert!(!within_limits(&[String::new()]));
}

#[test]
fn a_reading_shows_the_secrets_and_the_words_that_the_electron_app_finds() {
    let all = cases("readings");
    let wrong: Vec<String> = all
        .iter()
        .filter_map(|case| {
            let reading = lines(&case["lines"]);
            let found = secrets_of_reading(&reading);
            let by_line = words_by_line(&reading);
            (found != strings(&case["secrets"]) || json!(by_line) != case["byLine"])
                .then(|| format!("{case}: {found:?} {by_line:?}"))
        })
        .collect();
    agree(&wrong, all.len());
    let all = cases("piecesSecrets");
    let wrong: Vec<String> = all
        .iter()
        .filter_map(|case| {
            let found = secrets_of_pieces(&strings(&case["pieces"]));
            (found != strings(&case["secrets"])).then(|| format!("{case}: {found:?}"))
        })
        .collect();
    agree(&wrong, all.len());
}

#[test]
fn what_is_held_back_is_what_the_electron_app_holds_back() {
    let all = cases("held");
    let wrong: Vec<String> = all
        .iter()
        .filter_map(|case| {
            let found = sensitive_pieces(
                &strings(&case["pieces"]),
                &strings(&case["secrets"]),
                &strings(&case["read"]),
            );
            let expected: BTreeSet<usize> = serde_json::from_value(case["held"].clone()).unwrap();
            (found != expected).then(|| format!("{case}: {found:?}"))
        })
        .collect();
    agree(&wrong, all.len());
}

#[test]
fn each_reading_is_looked_at_by_itself_for_what_is_held() {
    let pieces = vec!["abc".to_string()];
    let secrets = vec!["abcdef".to_string()];
    let reading = |line: &str| -> Reading { vec![line.split(' ').map(str::to_string).collect()] };
    let (one, other) = (reading("abc de"), reading("abc f"));
    assert!(held(&pieces, &secrets, &[&one, &other]).is_empty());
    let both = reading("abc de f");
    assert_eq!(held(&pieces, &secrets, &[&one, &both]), BTreeSet::from([0]));
}

#[test]
fn a_piece_was_read_where_the_electron_app_says_so() {
    for case in cases("readFrom") {
        let reading: Reading = serde_json::from_value(case["lines"].clone()).unwrap();
        for piece in case["pieces"].as_array().unwrap() {
            let (text, expected) = (piece[0].as_str().unwrap(), piece[1] == true);
            assert_eq!(
                is_read_from(text, &reading),
                expected,
                "{text:?} of {reading:?}"
            );
        }
    }
}

#[test]
fn a_reply_gives_what_the_electron_app_takes_from_it() {
    let all = cases("replies");
    let wrong: Vec<String> = all
        .iter()
        .filter_map(|case| {
            let reply = case["reply"].as_str().unwrap();
            let count = usize::try_from(case["count"].as_u64().unwrap()).unwrap();
            let found = parse_translations(reply, count);
            (json!(found) != case["expected"]).then(|| format!("{case}: {found:?}"))
        })
        .collect();
    agree(&wrong, all.len());
}

// ---- asking -----------------------------------------------------------------------------------

fn provider(model: &str, local: bool) -> Provider {
    Provider {
        id: model.into(),
        base_url: if local {
            "http://127.0.0.1:1/v1".into()
        } else {
            "https://api.example.com/v1".into()
        },
        model: model.into(),
        key: (!local).then(|| "k".into()),
        local,
    }
}

fn settings(ai: Value) -> Value {
    patched(&defaults(), &json!({ "ai": ai })).unwrap()
}

#[test]
fn only_a_model_on_this_pc_may_translate_where_the_words_stay_here() {
    let both = || vec![provider("cloud", false), provider("here", true)];
    let names = |found: Vec<Provider>| -> Vec<String> {
        found.into_iter().map(|provider| provider.model).collect()
    };
    assert_eq!(
        names(usable(both(), &settings(json!({})), false)),
        ["cloud", "here"]
    );
    for ai in [
        json!({ "localOnly": true }),
        json!({ "monthlyLimitUsd": 5 }),
    ] {
        assert_eq!(
            names(usable(both(), &settings(ai.clone()), false)),
            ["here"],
            "{ai}"
        );
    }
    // The overlay was told that the words would stay here.
    assert_eq!(names(usable(both(), &settings(json!({})), true)), ["here"]);
}

/// The request posted to each model asked, as "model body".
type Asked = Rc<RefCell<Vec<String>>>;
type Sender =
    Box<dyn FnMut(&Provider, &Post, &mut dyn FnMut(&str) -> bool) -> Result<u16, FetchError>>;

/// `send` that streams `replies` in turn, each as one event.
fn streaming(replies: Vec<(u16, Value)>) -> (Sender, Asked) {
    let asked = Asked::default();
    let seen = asked.clone();
    let mut replies = replies.into_iter();
    let send = move |provider: &Provider, post: &Post, line: &mut dyn FnMut(&str) -> bool| {
        seen.borrow_mut()
            .push(format!("{} {}", provider.model, post.body));
        let (status, chunk) = replies.next().unwrap();
        if status == 200 {
            line(&format!("data: {chunk}"));
            line("");
            line("data: [DONE]");
            line("");
        }
        Ok(status)
    };
    (Box::new(send), asked)
}

fn delta(content: &str, finish: &str) -> Value {
    json!({ "choices": [{ "delta": { "content": content }, "finish_reason": finish }] })
}

#[test]
fn a_reply_comes_from_the_first_model_that_answers() {
    let pieces = vec!["Save".to_string(), "Open".to_string()];
    let providers = [provider("broken", false), provider("good", false)];
    let (send, asked) = streaming(vec![
        (500, Value::Null),
        (200, delta(r#"{"0":"Guardar","1":"Abrir"}"#, "stop")),
    ]);
    let replied = ask(&providers, &pieces, "Spanish", &|_| true, send, &|| false).unwrap();
    assert_eq!(
        replied.translations,
        [Some("Guardar".to_string()), Some("Abrir".to_string())]
    );
    assert_eq!((replied.model.as_str(), replied.cut), ("good", false));
    assert_eq!(
        replied.notice.as_deref(),
        Some("Switched from broken to good: it had a problem.")
    );
    assert_eq!(asked.borrow().len(), 2);
    assert!(asked.borrow()[1].contains("into Spanish"));
}

#[test]
fn a_model_that_may_not_be_asked_is_not_and_a_bad_reply_is_told() {
    let pieces = vec!["Save".to_string()];
    let providers = [provider("first", false), provider("second", false)];
    let failing = |content: &str, finish: &str| {
        let (send, asked) = streaming(vec![(200, delta(content, finish))]);
        let message = ask(
            &providers,
            &pieces,
            "Spanish",
            &|provider| provider.model == "second",
            send,
            &|| false,
        )
        .unwrap_err();
        assert_eq!(asked.borrow().len(), 1);
        assert!(asked.borrow()[0].starts_with("second"));
        message
    };
    assert_eq!(
        failing("sorry", "stop"),
        "The reply of the model could not be read as a translation."
    );
    assert_eq!(
        failing(r#"{"0":"Gu"#, "length"),
        "The model ran out of room before it finished. Select less text and try again."
    );
    assert_eq!(
        failing("no", "content_filter"),
        "The model declined to translate this text."
    );
    let long = "x".repeat(32_001);
    assert_eq!(
        failing(&long, "stop"),
        "The model wrote far more than a translation needs, so it was stopped."
    );
}

#[test]
fn a_model_that_took_the_request_is_not_followed_by_another() {
    let pieces = vec!["Save".to_string()];
    let providers = [provider("first", false), provider("second", false)];
    for (status, chunk, message) in [
        (400, Value::Null, "first did not accept the request."),
        (422, Value::Null, "first did not accept the request."),
        (
            200,
            delta("", "stop"),
            "The reply of the model could not be read as a translation.",
        ),
    ] {
        let (send, asked) = streaming(vec![(status, chunk), (200, delta(r#"{"0":"x"}"#, "stop"))]);
        let refused = ask(&providers, &pieces, "Spanish", &|_| true, send, &|| false).unwrap_err();
        assert_eq!(refused, message, "{status}");
        assert_eq!(asked.borrow().len(), 1, "{status}");
    }
}

#[test]
fn models_that_may_not_be_asked_are_not_counted_as_attempts() {
    let pieces = vec!["Save".to_string()];
    let providers: Vec<Provider> = ["a", "b", "c", "d"]
        .iter()
        .map(|model| provider(model, false))
        .collect();
    let (send, _) = streaming(vec![(200, delta(r#"{"0":"Guardar"}"#, "stop"))]);
    let allowed = |provider: &Provider| provider.model == "d";
    let replied = ask(&providers, &pieces, "Spanish", &allowed, send, &|| false).unwrap();
    assert_eq!(replied.model, "d");
}

#[test]
fn a_model_that_cannot_call_tools_translates() {
    let ai = json!({ "llmProviders": [
        { "id": "plain", "label": "Plain", "model": "plain", "baseUrl": "http://127.0.0.1:1/v1", "tools": false },
    ] });
    let settings = settings(ai);
    let ids = |found: Vec<Provider>| -> Vec<String> {
        found.into_iter().map(|provider| provider.id).collect()
    };
    assert_eq!(ids(word_providers(&settings, |_, _| None, None)), ["plain"]);
    assert!(providers(&settings, |_, _| None, None).is_empty());
}

#[test]
fn nothing_is_sent_once_ended() {
    let pieces = vec!["Save".to_string()];
    let (send, asked) = streaming(vec![(200, delta("{}", "stop"))]);
    let providers = [provider("one", true)];
    let ended = ask(&providers, &pieces, "Spanish", &|_| true, send, &|| true);
    assert_eq!(ended.unwrap_err(), "Stopped.");
    assert!(asked.borrow().is_empty());
}

/// The rules are a heuristic, as PARITY.md and SECURITY.md say: a password that nothing marks as one is not held back,
/// and goes to the model with the other words.
#[test]
fn a_password_that_nothing_marks_as_one_is_sent() {
    let marked = vec!["Password: hunter2!x9".to_string()];
    let unmarked = vec!["2345 Winter2024! hunter2!x9".to_string()];
    // As the app does: the secrets of the pieces, and the reading that they are of.
    let held_of = |pieces: &[String]| {
        let reading: Reading = vec![pieces[0].split(' ').map(str::to_string).collect()];
        held(pieces, &secrets_of_pieces(pieces), &[&reading])
    };
    assert_eq!(held_of(&marked), BTreeSet::from([0]));
    assert!(held_of(&unmarked).is_empty());
    let (send, asked) = streaming(vec![(200, delta(r#"{"0":"x"}"#, "stop"))]);
    let providers = [provider("cloud", false)];
    ask(&providers, &unmarked, "Spanish", &|_| true, send, &|| false).unwrap();
    assert!(
        asked.borrow()[0].contains("Winter2024! hunter2!x9"),
        "{:?}",
        asked.borrow()
    );
}
