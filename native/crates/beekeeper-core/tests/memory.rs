//! The memory: what words mean to it (generated cases of the app's grammar), and what it keeps, shows and forgets.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use beekeeper_core::memory::{
    Asked, Keep, Kind, Memory, NotUnderstood, Refusal, Request, Stored, parse,
};
use serde_json::{Value, json};

#[test]
fn words_are_read_as_the_app_reads_them() {
    let cases: Vec<(String, Value)> =
        serde_json::from_str(include_str!("../generated/memory-cases.json")).unwrap();
    let ours = |text: &str| match parse(text) {
        None => Value::Null,
        Some(Request::Remember(text)) => json!({ "type": "remember", "text": text }),
        Some(Request::ForgetThat) => json!({ "type": "forget-that" }),
        Some(Request::ForgetNumber(number)) => {
            json!({ "type": "forget-number", "number": number })
        }
        Some(Request::ForgetExact { id, version }) => {
            json!({ "type": "forget-exact", "id": id, "version": version })
        }
        Some(Request::ForgetAll) => json!({ "type": "forget-all" }),
        Some(Request::Show) => json!({ "type": "show" }),
        Some(Request::NotUnderstood(why)) => {
            let why = match why {
                NotUnderstood::Empty => "empty",
                NotUnderstood::Compound => "compound",
                NotUnderstood::Secret => "secret",
                NotUnderstood::Unsupported => "unsupported",
            };
            json!({ "type": "not-understood", "why": why })
        }
    };
    let wrong: Vec<(&String, &Value, Value)> = cases
        .iter()
        .map(|(text, app)| (text, app, ours(text)))
        .filter(|(_, app, rust)| *app != rust)
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}: {wrong:#?}",
        wrong.len(),
        cases.len()
    );
}

/// The file, and whether saving fails.
#[derive(Default)]
struct File {
    bytes: Option<Vec<u8>>,
    locked: bool,
    full: bool,
}

#[derive(Clone, Default)]
struct Held(Arc<Mutex<File>>);

impl Keep for Held {
    fn load(&mut self) -> Stored {
        let file = self.0.lock().unwrap();
        if file.locked {
            return Stored::Locked;
        }
        file.bytes.clone().map_or(Stored::Absent, Stored::File)
    }
    fn save(&mut self, bytes: &[u8]) -> bool {
        let mut file = self.0.lock().unwrap();
        if !file.full {
            file.bytes = Some(bytes.to_vec());
        }
        !file.full
    }
    fn set_aside(&mut self) -> bool {
        *self.0.lock().unwrap() = File::default();
        true
    }
}

/// The request is stopped while the memory is read.
struct StopsOnLoad(Held, Arc<AtomicBool>);

impl Keep for StopsOnLoad {
    fn load(&mut self) -> Stored {
        self.1.store(true, Ordering::SeqCst);
        self.0.load()
    }
    fn save(&mut self, bytes: &[u8]) -> bool {
        self.0.save(bytes)
    }
    fn set_aside(&mut self) -> bool {
        self.0.set_aside()
    }
}

#[test]
fn a_stop_while_the_memory_is_read_changes_nothing() {
    let file = Held::default();
    asked(
        &mut Memory::new(Box::new(file.clone())),
        "remember that A is one",
        1,
    )
    .unwrap();
    let kept = file.0.lock().unwrap().bytes.clone().unwrap();
    let written: Value = serde_json::from_slice(&kept).unwrap();
    let id = written["items"][0]["id"].as_str().unwrap().to_string();
    for request in [
        parse("remember that B is two").unwrap(),
        Request::ForgetExact { id, version: 1 },
    ] {
        let stopped = Arc::new(AtomicBool::new(false));
        let ended = || stopped.load(Ordering::SeqCst);
        let mut memory = Memory::new(Box::new(StopsOnLoad(file.clone(), Arc::clone(&stopped))));
        memory.answer(
            &request,
            &Asked {
                now: 2,
                enabled: true,
                private: false,
                read_only: false,
                new_id: &|| "9".to_string(),
                ended: &ended,
            },
        );
        assert!(stopped.load(Ordering::SeqCst));
        assert_eq!(
            file.0.lock().unwrap().bytes.as_deref(),
            Some(kept.as_slice()),
            "{request:?}"
        );
    }
}

fn asked(memory: &mut Memory, words: &str, now: i64) -> Option<String> {
    let ids = std::cell::Cell::new(0);
    let new_id = || {
        ids.set(ids.get() + 1);
        format!("{}", ids.get())
    };
    let request = parse(words).unwrap_or_else(|| panic!("{words}"));
    let answer = memory.answer(
        &request,
        &Asked {
            now,
            enabled: true,
            private: false,
            read_only: false,
            new_id: &new_id,
            ended: &|| false,
        },
    )?;
    Some(answer.cards[0].to_string())
}

#[test]
fn a_model_is_given_the_memories_that_share_words_with_a_request() {
    let file = Held::default();
    let mut memory = Memory::new(Box::new(file));
    asked(
        &mut memory,
        "remember that my sister Maya likes <b>tea</b>",
        1,
    );
    asked(&mut memory, "remember that I park on level B2", 2);
    let on = json!({ "memory": { "enabled": true } });
    let given = memory.for_model("order tea for Maya", &on, true);
    assert_eq!(given, ["my sister Maya likes &lt;b&gt;tea&lt;/b&gt;"]);
    assert!(
        memory
            .for_model("what is the weather", &on, true)
            .is_empty()
    );
    // A model off this PC only when the user allowed it, and none while the memory is off.
    assert!(
        memory
            .for_model("order tea for Maya", &on, false)
            .is_empty()
    );
    let cloud = json!({ "memory": { "enabled": true, "useWithCloud": true } });
    assert_eq!(
        memory.for_model("order tea for Maya", &cloud, false).len(),
        1
    );
    assert!(
        memory
            .for_model("order tea for Maya", &json!({}), true)
            .is_empty()
    );
}

#[test]
fn a_request_stopped_while_it_waited_changes_and_shows_nothing() {
    let file = Held::default();
    let mut memory = Memory::new(Box::new(file.clone()));
    asked(&mut memory, "remember that A is one", 1);
    asked(&mut memory, "what do you remember", 2);
    let kept = file.0.lock().unwrap().bytes.clone();
    for words in [
        "forget number 1",
        "remember that B is two",
        "what do you remember",
    ] {
        let answer = memory.answer(
            &parse(words).unwrap(),
            &Asked {
                now: 3,
                enabled: true,
                private: false,
                read_only: false,
                new_id: &|| "1".to_string(),
                ended: &|| true,
            },
        );
        assert_eq!(
            answer.map(|answer| answer.cards),
            Some(Vec::new()),
            "{words}"
        );
    }
    assert_eq!(file.0.lock().unwrap().bytes, kept);
}

#[test]
fn a_switch_that_no_request_saw_still_ends_what_was_shown() {
    let mut memory = Memory::new(Box::new(Held::default()));
    asked(&mut memory, "remember that A is one", 1).unwrap();
    // A private session began and ended with nothing asked of the memory in between.
    memory.forget_shown();
    assert_eq!(asked(&mut memory, "forget that", 2), None);
    let list = asked(&mut memory, "what do you remember", 3).unwrap();
    assert!(list.contains("A is one"), "{list}");
}

#[test]
fn what_was_kept_is_there_after_a_restart_and_forgotten_by_its_number() {
    let file = Held::default();
    let mut memory = Memory::new(Box::new(file.clone()));
    for (at, words) in ["remember that A is one", "remember that B is two"]
        .iter()
        .enumerate()
    {
        assert!(
            asked(&mut memory, words, at as i64 + 1)
                .unwrap()
                .contains("Remembered")
        );
    }
    let mut memory = Memory::new(Box::new(file.clone()));
    // The newest first; the numbers are of the list that was shown.
    let list = asked(&mut memory, "what do you remember", 10).unwrap();
    assert!(list.contains("1. B is two\\n2. A is one"), "{list}");
    // "forget that" with two shown asks which.
    let which = asked(&mut memory, "forget that", 11).unwrap();
    assert!(which.contains("Which one?"), "{which}");
    assert!(
        asked(&mut memory, "forget number 2", 12)
            .unwrap()
            .contains("Forgotten")
    );
    let list = asked(&mut memory, "what do you remember", 13).unwrap();
    assert!(
        !list.contains("A is one") && list.contains("B is two"),
        "{list}"
    );
    // Five minutes later the list is stale: nothing to forget by a number, and "forget that" is left to a dismissal.
    assert!(
        asked(&mut memory, "forget number 1", 400_000)
            .unwrap()
            .contains("Which one?")
    );
    assert_eq!(asked(&mut memory, "forget that", 400_001), None);
    // A second browser is offered for forgetting, not kept beside the first.
    asked(&mut memory, "remember that my browser is Brave", 400_002);
    let second = asked(
        &mut memory,
        "remember that I use Chrome as my browser",
        400_003,
    )
    .unwrap();
    assert!(
        second.contains("I remember a different browser"),
        "{second}"
    );
    let view = memory.book.view(true, false);
    assert_eq!(view["items"].as_array().unwrap().len(), 2, "{view}");
    assert_eq!(view["items"][1]["value"], "Brave");
}

#[test]
fn nothing_is_changed_that_cannot_be_saved_or_opened() {
    let file = Held::default();
    let mut memory = Memory::new(Box::new(file.clone()));
    asked(&mut memory, "remember that A is one", 1);
    file.0.lock().unwrap().full = true;
    assert!(
        asked(&mut memory, "remember that B is two", 2)
            .unwrap()
            .contains("I could not save that")
    );
    assert!(
        !memory
            .book
            .view(true, false)
            .to_string()
            .contains("B is two")
    );
    file.0.lock().unwrap().locked = true;
    let mut memory = Memory::new(Box::new(file.clone()));
    let locked = asked(&mut memory, "what do you remember", 3).unwrap();
    assert!(locked.contains("I cannot open my memory"), "{locked}");
    assert_eq!(memory.book.start_fresh(false), Ok(()));
    assert_eq!(memory.book.view(true, false)["state"], "absent");
    // A private session neither keeps nor forgets.
    assert_eq!(
        memory
            .book
            .remember("x", Kind::Fact, None, "m-12345678".into(), 1, (true, true)),
        Err(Refusal::Private)
    );
    assert_eq!(
        memory.book.forget("m-12345678", 1, true),
        Err(Refusal::Private)
    );
}
