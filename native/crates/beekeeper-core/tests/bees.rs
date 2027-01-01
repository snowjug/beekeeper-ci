//! A request in several steps: the model is told what came of each step and goes on, within Guardian's rules, the
//! privacy rules and the task's limits.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Mutex;

use beekeeper_core::actions::{
    Battery, Confirmations, FetchError, HistoryBook, Machine, NoteBook, Platform, Stops,
    SystemError, TimerBook, Volume, WeatherCache, submit,
};
use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::commands::productivity::in_several_steps;
use beekeeper_core::llm::{self, Provider};
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::smart::Post;
use chrono::Utc;
use serde_json::{Value, json};

/// Monday 15 June 2026, 10:30 UTC.
const NOW: i64 = 1_781_519_400_000;

const DOWN: &str = r#"{"action":"down"}"#;
const MUTE: &str = r#"{"action":"mute"}"#;
const BATTERY: &str = r#"{"what":"battery"}"#;

#[derive(Default)]
struct Held(Option<Vec<u8>>);

impl Keep for Held {
    fn load(&mut self) -> Stored {
        self.0.clone().map_or(Stored::Absent, Stored::File)
    }
    fn save(&mut self, file: &[u8]) -> bool {
        self.0 = Some(file.to_vec());
        true
    }
    fn set_aside(&mut self) -> bool {
        self.0 = None;
        true
    }
}

#[derive(Default)]
struct Fake {
    /// What was done on the PC.
    done: RefCell<Vec<String>>,
    /// The bodies of the requests to the model.
    posts: RefCell<Vec<Value>>,
    /// The lines that the model answers each request with.
    answers: RefCell<VecDeque<Vec<String>>>,
    /// Stop comes while the volume is changed.
    stop_on_volume: Option<Stops>,
    /// Stop comes as the request of this number is sent.
    stop_at_post: Option<(usize, Stops)>,
}

impl Fake {
    fn answering(answers: Vec<Vec<String>>) -> Self {
        Self {
            answers: RefCell::new(answers.into()),
            ..Self::default()
        }
    }

    fn note(&self, what: impl Into<String>) {
        self.done.borrow_mut().push(what.into());
    }

    fn done(&self) -> Vec<String> {
        self.done.borrow().clone()
    }
}

fn volume_at(percent: u8) -> Result<Volume, SystemError> {
    Ok(Volume {
        percent,
        muted: false,
    })
}

impl Platform for Fake {
    fn open_url(&self, url: &str) -> bool {
        self.note(format!("open {url}"));
        true
    }
    fn providers(&self, settings: &Value) -> Vec<Provider> {
        llm::providers(settings, |_, _| Some("key".into()), None)
    }
    fn installed_apps(&self) -> Result<Vec<InstalledApp>, SystemError> {
        let chrome = InstalledApp::new("Google Chrome", AppKind::Shortcut, "app.lnk");
        Ok(vec![chrome])
    }
    fn launch_app(&self, app: &InstalledApp) -> Result<(), SystemError> {
        self.note(format!("launch {}", app.name));
        Ok(())
    }
    fn get_json(&self, url: &str, _: u64) -> Result<Value, FetchError> {
        Ok(match url {
            "https://ipwho.is/" => json!({ "success": false }),
            "https://get.geojs.io/v1/ip/geo.json" => json!({
                "city": "Pune", "country": "India", "latitude": "18.52", "longitude": "73.86"
            }),
            _ if url.starts_with("https://api.open-meteo.com") => json!({
                "utc_offset_seconds": 7200,
                "current": {
                    "temperature_2m": 18.5, "apparent_temperature": 17.0,
                    "relative_humidity_2m": 60, "weather_code": 2, "is_day": 1,
                    "wind_speed_10m": 11.2
                },
                "daily": {
                    "time": ["2026-06-15", "2026-06-16"],
                    "weather_code": [1, 63],
                    "temperature_2m_max": [21.4, 17.5],
                    "temperature_2m_min": [12, 11],
                    "precipitation_probability_max": [10, 80]
                }
            }),
            _ => return Err(FetchError::Network),
        })
    }
    fn post_lines(
        &self,
        post: &Post,
        line: &mut dyn FnMut(&str) -> bool,
    ) -> Result<u16, FetchError> {
        let body: Value = serde_json::from_str(&post.body).unwrap();
        self.posts.borrow_mut().push(body);
        if let Some((at, stops)) = &self.stop_at_post
            && self.posts.borrow().len() == *at
        {
            stops.stop();
        }
        let lines = self.answers.borrow_mut().pop_front();
        for text in lines.ok_or(FetchError::Network)? {
            if !line(&text) {
                break;
            }
        }
        Ok(200)
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        volume_at(40)
    }
    fn set_volume(&self, percent: u8) -> Result<Volume, SystemError> {
        self.note(format!("set {percent}"));
        volume_at(percent)
    }
    fn adjust_volume(&self, delta: i16) -> Result<Volume, SystemError> {
        self.note(format!("adjust {delta}"));
        if let Some(stops) = &self.stop_on_volume {
            stops.stop();
        }
        volume_at(30)
    }
    fn set_muted(&self, muted: bool) -> Result<Volume, SystemError> {
        self.note(format!("muted {muted}"));
        volume_at(40)
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Ok(Some(50))
    }
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        self.note(format!("brightness {percent}"));
        Ok(percent)
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Ok(Battery {
            has_battery: true,
            percent: Some(15),
            charging: false,
            on_ac: false,
            minutes_remaining: None,
        })
    }
    fn lock(&self) -> Result<(), SystemError> {
        self.note("lock");
        Ok(())
    }
}

/// An answer that calls these tools.
fn calls(tools: &[(&str, &str)]) -> Vec<String> {
    tools
        .iter()
        .enumerate()
        .map(|(index, (name, arguments))| {
            let call = json!({
                "index": index,
                "id": format!("{name}-{index}"),
                "function": { "name": name, "arguments": arguments },
            });
            let choices = json!([{ "delta": { "tool_calls": [call] } }]);
            format!("data: {}", json!({ "choices": choices }))
        })
        .collect()
}

/// An answer in words.
fn says(words: &str) -> Vec<String> {
    let choices = json!([{ "delta": { "content": words } }]);
    vec![format!("data: {}", json!({ "choices": choices }))]
}

/// A model that plans tasks ("Plan tasks"), its small steps on their own.
fn planning(id: &str, base_url: &str) -> Value {
    json!({
        "ai": { "agentEnabled": true, "llmProviders": [
            { "id": id, "baseUrl": base_url, "model": "m", "tools": true }
        ] },
        "guardian": { "autonomy": "ask-risky" },
    })
}

fn local() -> Value {
    planning("local", "http://127.0.0.1:8080/v1")
}

fn memory() -> Mutex<Memory> {
    Mutex::new(Memory::new(Box::new(Held::default())))
}

/// `submit` of typed words.
fn say_in(
    fake: &Fake,
    stops: &Stops,
    memory: &Mutex<Memory>,
    text: &str,
    settings: &Value,
) -> Value {
    let ids = Cell::new(0);
    let ticket = stops.request();
    let machine = Machine {
        now: NOW,
        zone: &Utc,
        zone_name: "UTC",
        platform: fake,
        new_id: &|| {
            ids.set(ids.get() + 1);
            ids.get().to_string()
        },
        weather: &Mutex::new(WeatherCache::default()),
        timers: &Mutex::new(TimerBook::default()),
        notes: &Mutex::new(NoteBook::default()),
        history: &Mutex::new(HistoryBook::default()),
        keeps_history: &|| false,
        turns: &Mutex::default(),
        last_answer: &Mutex::default(),
        recent: &Mutex::default(),
        memory,
        private_now: &|| false,
        save: &|| true,
        read_only_now: &|| false,
        confirms: &Mutex::new(Confirmations::default()),
        focus: &Mutex::default(),
        routines: &Mutex::default(),
        ticket: &ticket,
        workspaces: &Mutex::default(),
        switch_on: &|_: &str| false,
        clipboard: &Mutex::default(),
        settings_now: &|| serde_json::Value::Null,
        journal: &Mutex::default(),
    };
    submit(
        &json!({ "text": text, "source": "text" }),
        settings,
        &machine,
    )
    .unwrap()
}

fn say(fake: &Fake, text: &str, settings: &Value) -> Value {
    say_in(fake, &Stops::default(), &memory(), text, settings)
}

/// What the model was told of each call, in the request of this number.
fn told(fake: &Fake, request: usize) -> Vec<String> {
    let posts = fake.posts.borrow();
    let messages = posts[request]["messages"].as_array().unwrap();
    messages
        .iter()
        .filter(|message| message["role"] == "tool")
        .map(|message| message["content"].as_str().unwrap().to_string())
        .collect()
}

fn cards(answer: &Value) -> &[Value] {
    answer["cards"].as_array().unwrap()
}

#[test]
fn the_words_that_ask_for_several_steps() {
    for said in [
        "find my resume and open it",
        "check the battery and if it is low turn on battery saver",
        "if it will rain remind me to take an umbrella",
        "turn on battery saver if the battery is low",
        "open Notepad then Word",
        "open Word and write an e-mail to Priya",
        "hey beekeeper, set my volume to 30 and mute the mic",
    ] {
        assert!(in_several_steps(said), "{said}");
    }
    for said in [
        "open notepad",
        "open notepad and then",
        "open Mail and Calendar",
        "take a note buy milk and eggs",
        "how do I copy and paste in Excel",
        "tell me if it will rain",
        "if i delete a file can i get it back",
    ] {
        assert!(!in_several_steps(said), "{said}");
    }
}

#[test]
fn a_task_goes_on_with_what_each_step_came_to() {
    let fake = Fake::answering(vec![
        calls(&[("tell", BATTERY)]),
        says("At 15 percent: plug it in."),
    ]);
    let words = "see how the juice is holding up, then decide about it";
    let answer = say(&fake, words, &local());
    assert!(told(&fake, 1)[0].contains("15%"), "{:?}", fake.posts);
    let posts = fake.posts.borrow();
    assert_eq!(posts.len(), 2);
    // What a task is told goes after the system prompt, in each of its requests.
    assert_eq!(posts[0]["messages"][1]["role"], "system");
    assert_eq!(posts[1]["messages"][1], posts[0]["messages"][1]);
    let messages = posts[1]["messages"].as_array().unwrap();
    let call = &messages[messages.len() - 2]["tool_calls"][0];
    assert_eq!(call["id"], "tell-0");
    assert_eq!(call["function"]["name"], "tell");
    assert_eq!(messages[messages.len() - 1]["tool_call_id"], "tell-0");
    let kinds: Vec<&Value> = cards(&answer).iter().map(|card| &card["kind"]).collect();
    assert_eq!(kinds, ["battery", "answer"]);
    assert_eq!(answer["speech"], "At 15 percent: plug it in.");
}

#[test]
fn what_was_looked_up_makes_every_change_after_it_asked_about() {
    let fake = Fake::answering(vec![
        calls(&[("tell", BATTERY)]),
        calls(&[("volume", DOWN)]),
    ]);
    let words = "see how the juice is holding up, then act on it";
    let answer = say(&fake, words, &local());
    assert!(fake.done().is_empty(), "{:?}", fake.done());
    assert_eq!(fake.posts.borrow().len(), 2);
    let last = cards(&answer).last().unwrap();
    assert_eq!(last["title"], "Turn the volume down?");
}

#[test]
fn steps_that_read_nothing_run_on_and_a_repeat_ends_it() {
    let fake = Fake::answering(vec![
        calls(&[("volume", DOWN)]),
        calls(&[("volume", MUTE)]),
        calls(&[("volume", MUTE)]),
        says("never asked for"),
    ]);
    let words = "sort out this racket for me, then finish it off";
    say(&fake, words, &local());
    assert_eq!(fake.done(), ["adjust -10", "muted true"]);
    assert_eq!(fake.posts.borrow().len(), 3);
    assert_eq!(told(&fake, 2), ["Done.", "Done."]);
}

#[test]
fn a_step_on_a_condition_waits_for_what_it_depends_on() {
    // Both at once: the mute is not done before the battery was seen, and then it is asked about.
    let fake = Fake::answering(vec![
        calls(&[("tell", BATTERY), ("volume", MUTE)]),
        calls(&[("volume", MUTE)]),
    ]);
    let words = "check the juice and if it is low hush everything";
    let answer = say(&fake, words, &local());
    assert!(fake.done().is_empty(), "{:?}", fake.done());
    assert!(
        told(&fake, 1)[1].starts_with("Not done yet"),
        "{:?}",
        fake.posts
    );
    let last = cards(&answer).last().unwrap();
    assert_eq!(last["title"], "Mute the sound?");
}

#[test]
fn a_change_named_before_its_look_up_waits_for_it_too() {
    let fake = Fake::answering(vec![
        calls(&[("volume", MUTE), ("tell", BATTERY)]),
        calls(&[("volume", MUTE)]),
    ]);
    let words = "check the juice and if it is low hush everything";
    let answer = say(&fake, words, &local());
    assert!(fake.done().is_empty(), "{:?}", fake.done());
    assert!(
        told(&fake, 1)[0].starts_with("Not done yet"),
        "{:?}",
        fake.posts
    );
    let last = cards(&answer).last().unwrap();
    assert_eq!(last["title"], "Mute the sound?");
}

#[test]
fn a_model_off_this_pc_is_told_neither_what_was_opened_nor_where_the_pc_is() {
    let fake = Fake::answering(vec![
        calls(&[("open_app", r#"{"name":"my browser"}"#), ("weather", "{}")]),
        says("Opened it; rain is likely tomorrow."),
    ]);
    let mut settings = planning("cloud", "https://api.example.com/v1");
    settings["memory"] = json!({ "enabled": true });
    let memory = memory();
    let stops = Stops::default();
    let kept = "remember that my browser is Chrome";
    say_in(&fake, &stops, &memory, kept, &settings);
    let words = "the usual window to the web, then see what the sky is doing";
    say_in(&fake, &stops, &memory, words, &settings);
    assert_eq!(fake.done(), ["launch Google Chrome"]);
    let told = told(&fake, 1);
    assert_eq!(told[0], "Done.");
    assert!(told[1].contains("80% chance of rain"), "{told:?}");
    // For a server off this PC, what a task is told is part of the system prompt.
    let system = fake.posts.borrow()[0]["messages"][0]["content"].to_string();
    assert!(system.contains("several steps"), "{system}");
    let second = fake.posts.borrow()[1].to_string();
    assert!(
        !second.contains("Google Chrome") && !second.contains("Pune"),
        "{second}"
    );
}

#[test]
fn stop_ends_it_and_nothing_is_run_after_it() {
    let words = "sort out this racket for me, then finish it off";
    // While a step runs: the next call of the same answer is not run, and nothing more is asked.
    let stops = Stops::default();
    let fake = Fake {
        stop_on_volume: Some(stops.clone()),
        ..Fake::answering(vec![
            calls(&[("volume", DOWN), ("volume", MUTE)]),
            says("Done."),
        ])
    };
    let answer = say_in(&fake, &stops, &memory(), words, &local());
    assert_eq!(fake.done(), ["adjust -10"]);
    assert_eq!(fake.posts.borrow().len(), 1);
    assert!(cards(&answer).is_empty(), "{answer}");

    // As the next answer is asked for: what it calls is not run.
    let stops = Stops::default();
    let fake = Fake {
        stop_at_post: Some((2, stops.clone())),
        ..Fake::answering(vec![calls(&[("volume", DOWN)]), calls(&[("volume", MUTE)])])
    };
    say_in(&fake, &stops, &memory(), words, &local());
    assert_eq!(fake.done(), ["adjust -10"]);
    assert_eq!(fake.posts.borrow().len(), 2);
}

#[test]
fn the_step_limit_ends_it() {
    let set = |level: u8| {
        let arguments = format!(r#"{{"action":"set","level":{level}}}"#);
        calls(&[("brightness", arguments.as_str())])
    };
    let fake = Fake::answering((1..=5).map(|step| set(step * 10)).collect());
    let mut settings = local();
    settings["ai"]["agentMaxSteps"] = json!(4);
    let words = "walk the lamp through its levels, then be done with it";
    let answer = say(&fake, words, &settings);
    assert_eq!(
        fake.done(),
        [
            "brightness 10",
            "brightness 20",
            "brightness 30",
            "brightness 40"
        ]
    );
    assert_eq!(fake.posts.borrow().len(), 5);
    let last = cards(&answer).last().unwrap();
    assert_eq!(last["title"], "Not finished");
}

#[test]
fn ordinary_words_and_plan_tasks_off_take_one_answer() {
    let fake = Fake::answering(vec![calls(&[("volume", DOWN)])]);
    say(&fake, "it is way too loud", &local());
    assert_eq!(fake.done(), ["adjust -10"]);
    assert_eq!(fake.posts.borrow().len(), 1);
    assert_eq!(fake.posts.borrow()[0]["messages"][1]["role"], "user");

    // Off unless the user turns it on.
    let fake = Fake::answering(vec![calls(&[("volume", DOWN)])]);
    let mut off = local();
    off["ai"].as_object_mut().unwrap().remove("agentEnabled");
    let words = "see how the juice is holding up, then act on it";
    say(&fake, words, &off);
    assert!(
        !fake.done().iter().any(|line| line.starts_with("adjust")),
        "{:?}",
        fake.done()
    );
    assert_eq!(fake.posts.borrow().len(), 1);
    assert!(fake.posts.borrow()[0].get("tools").is_none());
}
