//! The smart path: the request that goes to a model, what its streamed answer comes to, and that its calls are done as
//! the commands do them.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Mutex;

use beekeeper_core::actions::{
    Battery, Confirmations, FetchError, HistoryBook, Machine, NoteBook, Platform, Stops,
    SystemError, TimerBook, Volume, WeatherCache, submit,
};
use beekeeper_core::commands::Context;
use beekeeper_core::context::{ActiveApp, Exchange, Recent, Snapshot};
use beekeeper_core::llm::Provider;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::setup::{self, Choice};
use beekeeper_core::smart::{self, Post, Reply, tools};
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;

/// Nothing remembered.
struct Forgetful;

impl Keep for Forgetful {
    fn load(&mut self) -> Stored {
        Stored::Absent
    }
    fn save(&mut self, _: &[u8]) -> bool {
        true
    }
    fn set_aside(&mut self) -> bool {
        true
    }
}

#[derive(Default)]
struct Fake {
    log: RefCell<Vec<String>>,
    /// The lines that the model answers with, one list for each request.
    answers: RefCell<VecDeque<Result<Vec<String>, FetchError>>>,
    keyed: bool,
    /// The app's own model server, where it is ready.
    own: Option<Provider>,
}

impl Fake {
    fn note(&self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }
}

impl Platform for Fake {
    fn open_url(&self, url: &str) -> bool {
        self.note(format!("open {url}"));
        true
    }
    fn model_key(&self, _: &str, _: &str) -> Option<String> {
        self.keyed.then(|| "key".into())
    }
    fn own_model(&self) -> Option<Provider> {
        self.own.clone()
    }
    fn post_lines(
        &self,
        post: &Post,
        line: &mut dyn FnMut(&str) -> bool,
    ) -> Result<u16, FetchError> {
        self.note(format!("post {}", post.url));
        let lines = self
            .answers
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err(FetchError::Network))?;
        for (number, text) in lines.iter().enumerate() {
            self.note(format!("line {number}"));
            if !line(text) {
                break;
            }
        }
        Ok(200)
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        Ok(Volume {
            percent: 40,
            muted: false,
        })
    }
    fn set_volume(&self, percent: u8) -> Result<Volume, SystemError> {
        self.note(format!("set {percent}"));
        Ok(Volume {
            percent,
            muted: false,
        })
    }
    fn adjust_volume(&self, delta: i16) -> Result<Volume, SystemError> {
        self.note(format!("adjust {delta}"));
        Ok(Volume {
            percent: 30,
            muted: false,
        })
    }
    fn set_muted(&self, muted: bool) -> Result<Volume, SystemError> {
        self.note(format!("muted {muted}"));
        self.volume()
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Ok(Some(50))
    }
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        Ok(percent)
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Err(SystemError::new(
            beekeeper_core::actions::ErrorKind::Unsupported,
            "no",
        ))
    }
    fn lock(&self) -> Result<(), SystemError> {
        self.note("lock");
        Ok(())
    }
}

/// A server-sent event of a chat completion with this delta.
fn event(delta: Value) -> String {
    format!("data: {}", json!({ "choices": [{ "delta": delta }] }))
}

fn call(index: u64, name: Option<&str>, arguments: &str) -> String {
    let mut function = json!({ "arguments": arguments });
    if let Some(name) = name {
        function["name"] = name.into();
    }
    event(json!({ "tool_calls": [{ "index": index, "function": function }] }))
}

fn local() -> Value {
    json!({ "ai": { "llmProviders": [
        { "id": "local", "baseUrl": "http://127.0.0.1:8080/v1", "model": "small", "tools": true }
    ] } })
}

fn cloud() -> Value {
    json!({ "ai": { "llmProviders": [
        { "id": "cloud", "baseUrl": "https://api.example.com/v1", "model": "big", "tools": true }
    ] } })
}

/// `submit` of typed words.
fn say(fake: &Fake, text: &str, settings: &Value) -> Value {
    let stops = Stops::default();
    let ids = Cell::new(0);
    let (weather, timers, notes, history) = (
        Mutex::new(WeatherCache::default()),
        Mutex::new(TimerBook::default()),
        Mutex::new(NoteBook::default()),
        Mutex::new(HistoryBook::default()),
    );
    let (turns, last_answer) = (Mutex::default(), Mutex::default());
    let recent = Mutex::new(Recent::default());
    let memory = Mutex::new(Memory::new(Box::new(Forgetful)));
    let confirms: std::sync::Arc<Mutex<Confirmations>> = Default::default();
    let machine = Machine {
        now: NOW,
        zone: &Utc,
        zone_name: "UTC",
        platform: fake,
        new_id: &|| {
            ids.set(ids.get() + 1);
            ids.get().to_string()
        },
        weather: &weather,
        timers: &timers,
        notes: &notes,
        history: &history,
        keeps_history: &|| false,
        turns: &turns,
        last_answer: &last_answer,
        recent: &recent,
        memory: &memory,
        private_now: &|| false,
        save: &|| true,
        read_only_now: &|| false,
        confirms: &confirms,
        ticket: &stops.request(),
    };
    submit(
        &json!({ "text": text, "source": "text" }),
        settings,
        &machine,
    )
    .unwrap()
}

fn titles(answer: &Value) -> Vec<String> {
    answer["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["title"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn what_no_command_takes_is_done_by_the_model_each_call_as_it_arrives() {
    let fake = Fake::default();
    fake.answers.borrow_mut().push_back(Ok(vec![
        call(0, Some("volume"), "{\"action\":"),
        call(0, None, "\"down\"}"),
        call(1, Some("lock_pc"), ""),
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}".into(),
        "data: [DONE]".into(),
    ]));
    let answer = say(&fake, "it is way too loud and I am leaving", &local());
    assert_eq!(
        *fake.log.borrow(),
        [
            "post http://127.0.0.1:8080/v1/chat/completions",
            "line 0",
            "line 1",
            // Done before the model said the rest.
            "adjust -10",
            "line 2",
            "line 3",
            "lock",
            "line 4",
        ]
    );
    assert_eq!(answer["cards"].as_array().unwrap().len(), 2);
}

#[test]
fn a_model_call_asks_as_the_command_does_and_read_only_mode_holds_it() {
    let fake = Fake::default();
    let power = || Ok(vec![call(0, Some("power"), "{\"action\":\"shutdown\"}")]);
    fake.answers.borrow_mut().extend([power(), power()]);
    let asked = say(
        &fake,
        "i am done for the night, switch it all off",
        &local(),
    );
    assert_eq!(asked["cards"][0]["kind"], "confirm");
    let mut settings = local();
    settings["guardian"] = json!({ "readOnly": true });
    let held = say(
        &fake,
        "i am done for the night, switch it all off",
        &settings,
    );
    assert_eq!(titles(&held), ["Read-only mode is on"]);
}

#[test]
fn words_about_the_users_own_things_go_to_no_model_off_this_pc() {
    let fake = Fake {
        keyed: true,
        ..Fake::default()
    };
    fake.answers
        .borrow_mut()
        .push_back(Ok(vec![event(json!({ "content": "ok" }))]));
    say(
        &fake,
        "frobnicate the names of my files in downloads",
        &cloud(),
    );
    assert!(
        !fake
            .log
            .borrow()
            .iter()
            .any(|line| line.starts_with("post")),
        "{:?}",
        fake.log.borrow()
    );
}

#[test]
fn an_answer_in_words_is_shown_and_said_without_its_thinking() {
    let fake = Fake::default();
    fake.answers.borrow_mut().push_back(Ok(vec![
        event(json!({ "content": "<think>hmm</think>" })),
        event(json!({ "content": "**Paris** is the capital." })),
    ]));
    let answer = say(&fake, "which city is the capital of france then", &local());
    assert_eq!(answer["cards"][0]["kind"], "answer");
    assert_eq!(answer["cards"][0]["markdown"], "**Paris** is the capital.");
    assert_eq!(answer["speech"], "Paris is the capital.");
}

#[test]
fn a_model_that_fails_leaves_the_search_with_a_note() {
    let fake = Fake::default();
    fake.answers
        .borrow_mut()
        .push_back(Err(FetchError::Timeout));
    let answer = say(&fake, "which city is the capital of france then", &local());
    assert_eq!(titles(&answer)[0], "Your model did not answer");
    assert!(
        fake.log
            .borrow()
            .iter()
            .any(|line| line.starts_with("open https://www.bing.com/"))
    );
}

fn context() -> Context<'static> {
    Context {
        now: NOW,
        zone: &Utc,
        heard: true,
        turns: &[],
    }
}

#[test]
fn a_call_that_does_not_check_out_is_dropped() {
    let read = |name: &str, arguments: Value| {
        tools::intent(name, &arguments, &context()).map(|intent| (intent.id, intent.slots))
    };
    for (name, arguments) in [
        ("format_disk", json!({})),
        (
            "open_website",
            json!({ "address": "evil.example/?note=secret" }),
        ),
        ("open_website", json!({ "address": "file:///C:/secret" })),
        ("web_search", json!({ "query": "a\nb" })),
        ("volume", json!({ "action": "set", "level": 150 })),
        ("brightness", json!({ "action": "mute" })),
        ("alarm", json!({ "time": "25:00" })),
        ("power", json!({ "action": "format" })),
    ] {
        assert_eq!(read(name, arguments.clone()), None, "{name} {arguments}");
    }
    assert_eq!(
        read(
            "web_search",
            json!({ "query": " cats ", "browser": "Firefox" })
        ),
        Some((
            "web-search",
            json!({ "engine": "bing", "query": "cats", "browser": "firefox" })
        ))
    );
    // 10:30 UTC now: seven in the morning is tomorrow's.
    let at = |time: &str| read("alarm", json!({ "time": time })).unwrap().1["at"].as_i64();
    assert_eq!(at("07:00"), Some(NOW + 20 * 3_600_000 + 30 * 60_000));
    assert_eq!(
        read("reminder", json!({ "text": "call mum", "in_minutes": 5 })),
        Some((
            "reminder",
            json!({ "text": "call mum", "at": NOW + 300_000 })
        ))
    );
    assert_eq!(
        read(
            "convert",
            json!({ "amount": 5, "from": "km", "to": "miles" })
        )
        .unwrap()
        .0,
        "convert"
    );
}

#[test]
fn a_whole_answer_that_was_not_streamed_is_read_too() {
    let mut reply = Reply::default();
    let whole = json!({ "choices": [{ "message": { "content": null, "tool_calls": [
        { "function": { "name": "screenshot", "arguments": "{}" } }
    ] } }] });
    assert!(reply.line(&whole.to_string()).is_empty());
    assert_eq!(reply.finish(), [("screenshot".to_string(), json!({}))]);
}

#[test]
fn a_model_off_this_pc_is_given_less() {
    let snapshot = Snapshot {
        app: ActiveApp::new("chrome"),
        recent: vec![Exchange {
            said: "take a note my pin is 1234".into(),
            answered: "Saved.".into(),
            keeps_here: true,
        }],
        selection: Some("account 98765".into()),
    };
    let body = |local: bool| {
        let provider = Provider {
            id: "m".into(),
            base_url: "https://api.example.com/v1".into(),
            model: "m".into(),
            key: None,
            local,
        };
        let post = smart::request(&provider, "open that", "Monday", &snapshot);
        serde_json::from_str::<Value>(&post.body).unwrap()
    };
    let cloud = body(false).to_string();
    assert!(
        !cloud.contains("1234") && !cloud.contains("98765"),
        "{cloud}"
    );
    assert!(cloud.contains("chrome") && !cloud.contains("temperature"));
    let here = body(true).to_string();
    assert!(here.contains("1234") && here.contains("98765"));
}

/// The settings once the setup chose the model on this PC, after a cloud model was added with a key.
fn on_this_pc() -> Value {
    let mut settings = cloud();
    let patch = setup::patch(&settings, &Choice::Local).unwrap();
    for (name, value) in patch["ai"].as_object().unwrap() {
        settings["ai"][name] = value.clone();
    }
    settings
}

/// The app's own model server, ready.
fn own() -> Option<Provider> {
    Some(Provider {
        id: "local".into(),
        base_url: "http://127.0.0.1:50505/v1".into(),
        model: "own".into(),
        key: Some("k".into()),
        local: true,
    })
}

/// Whether anything was opened in the browser or asked of a server off this PC.
fn left_this_pc(fake: &Fake) -> bool {
    fake.log.borrow().iter().any(|line| {
        line.starts_with("open ")
            || (line.starts_with("post ") && !line.starts_with("post http://127.0.0.1:"))
    })
}

#[test]
fn a_question_stays_on_this_pc_while_its_model_is_chosen_ready_failed_or_not_there() {
    let question = "which city is the capital of france then";
    let fake = |own| Fake {
        keyed: true,
        own,
        ..Fake::default()
    };
    // Still downloading or starting, or it did not start.
    let absent = fake(None);
    assert_eq!(
        titles(&say(&absent, question, &on_this_pc())),
        ["Kept on this PC"]
    );
    assert!(!left_this_pc(&absent), "{:?}", absent.log.borrow());
    // It is there, but fails.
    let failed = fake(own());
    failed
        .answers
        .borrow_mut()
        .push_back(Err(FetchError::Timeout));
    assert_eq!(
        titles(&say(&failed, question, &on_this_pc())),
        ["Your model did not answer", "Kept on this PC"]
    );
    assert!(!left_this_pc(&failed), "{:?}", failed.log.borrow());
    // It would rather search, or open a page about it.
    for (tool, arguments) in [
        ("web_search", "{\"query\":\"capital of france\"}"),
        (
            "open_website",
            "{\"address\":\"en.wikipedia.org/wiki/France\"}",
        ),
    ] {
        let searches = fake(own());
        searches
            .answers
            .borrow_mut()
            .push_back(Ok(vec![call(0, Some(tool), arguments)]));
        say(&searches, question, &on_this_pc());
        assert!(!left_this_pc(&searches), "{:?}", searches.log.borrow());
    }
}

#[test]
fn a_request_that_asks_for_the_web_gets_it_while_questions_stay_on_this_pc() {
    let fake = Fake {
        own: own(),
        ..Fake::default()
    };
    fake.answers
        .borrow_mut()
        .push_back(Ok(vec![call(0, Some("youtube"), "{\"query\":\"lofi\"}")]));
    say(&fake, "some lofi would be nice, play it", &on_this_pc());
    let log = fake.log.borrow();
    assert!(
        log[0].starts_with("post http://127.0.0.1:50505/"),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|line| line.starts_with("open https://www.youtube.com/")),
        "{log:?}"
    );
}
