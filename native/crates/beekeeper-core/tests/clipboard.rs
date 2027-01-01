//! The clipboard history, rewriting what was copied and pasting it into an app, with a clipboard, windows and models of
//! the test's own.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Mutex;

use beekeeper_core::actions::{
    Battery, Confirmations, ErrorKind, FetchError, HistoryBook, Machine, NoteBook, Platform, Stops,
    SystemError, Ticket, TimerBook, Volume, WeatherCache, confirm, submit,
};
use beekeeper_core::clipboard::{
    self, AppWindow, Clipboard, CopyApp, CopySource, KeptCopies, Pressed, Shortcut,
};
use beekeeper_core::commands::Turn;
use beekeeper_core::context::Recent;
use beekeeper_core::focus::Focus;
use beekeeper_core::llm::Provider;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::routines::Routines;
use beekeeper_core::smart::Post;
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;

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
    /// What was read and done, in order.
    log: RefCell<Vec<String>>,
    sequence: Cell<u32>,
    text: RefCell<Option<String>>,
    owner: RefCell<Option<CopyApp>>,
    /// The copy is marked as not to be recorded.
    excluded: Cell<bool>,
    /// The history as it is on the disk.
    disk: RefCell<Option<Vec<u8>>>,
    windows: Vec<AppWindow>,
    front: Cell<u64>,
    /// The window noted as the bar opened.
    noted: Option<u64>,
    /// What is selected in the window in front.
    selection: Option<&'static str>,
    providers: Vec<Provider>,
    /// What the models answer, in order.
    answers: RefCell<VecDeque<&'static str>>,
    posts: RefCell<Vec<String>>,
    /// The verdicts written down before a model was asked.
    records: RefCell<Vec<String>>,
    stop_on_record: Option<Stops>,
    stop_on_activate: Option<Stops>,
}

impl Fake {
    fn note(&self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }

    /// Another program copies this.
    fn copied(&self, text: &str, by: CopyApp) {
        *self.text.borrow_mut() = Some(text.to_string());
        *self.owner.borrow_mut() = Some(by);
        self.sequence.set(self.sequence.get() + 1);
    }

    fn done(&self, what: &str) -> bool {
        self.log.borrow().iter().any(|line| line.starts_with(what))
    }

    fn reads(&self) -> usize {
        self.log
            .borrow()
            .iter()
            .filter(|line| line.as_str() == "read")
            .count()
    }
}

fn program(name: &str, pid: u32) -> CopyApp {
    CopyApp {
        pid,
        name: Some(format!("{name}.exe")),
        title: format!("Document - {name}"),
        title_cut: false,
    }
}

fn window(id: u64, app: &str, class: &str, title: &str) -> AppWindow {
    AppWindow {
        id,
        pid: 1000 + id as u32,
        app: app.to_string(),
        title: title.to_string(),
        title_cut: false,
        class: class.to_string(),
        minimized: false,
        own: false,
    }
}

fn windows() -> Vec<AppWindow> {
    vec![
        window(1, "wordpad", "WordPadClass", "Letter - WordPad"),
        window(2, "notepad", "Notepad", "Untitled - Notepad"),
        window(3, "cmd", "ConsoleWindowClass", "Command Prompt"),
    ]
}

fn unsupported() -> SystemError {
    SystemError::new(ErrorKind::Unsupported, "no")
}

impl Platform for Fake {
    fn open_url(&self, _: &str) -> bool {
        false
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        Err(unsupported())
    }
    fn set_volume(&self, _: u8) -> Result<Volume, SystemError> {
        Err(unsupported())
    }
    fn adjust_volume(&self, _: i16) -> Result<Volume, SystemError> {
        Err(unsupported())
    }
    fn set_muted(&self, _: bool) -> Result<Volume, SystemError> {
        Err(unsupported())
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Err(unsupported())
    }
    fn set_brightness(&self, _: u8) -> Result<u8, SystemError> {
        Err(unsupported())
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Err(unsupported())
    }
    fn lock(&self) -> Result<(), SystemError> {
        Err(unsupported())
    }
    fn copy_text(&self, text: &str) -> bool {
        self.note(format!("copy {text}"));
        self.copied(text, program("beekeeper", std::process::id()));
        true
    }
    fn clipboard_sequence(&self) -> Option<u32> {
        Some(self.sequence.get())
    }
    fn clipboard_source(&self) -> CopySource {
        CopySource {
            owner: self.owner.borrow().clone(),
            front: None,
            excluded: Some(self.excluded.get()),
        }
    }
    fn clipboard_text(&self) -> Result<Option<String>, SystemError> {
        self.note("read");
        Ok(self.text.borrow().clone())
    }
    fn load_clipboard(&self) -> KeptCopies {
        self.disk
            .borrow()
            .clone()
            .map_or(KeptCopies::Nothing, KeptCopies::Opened)
    }
    fn save_clipboard(&self, kept: &[u8]) -> bool {
        *self.disk.borrow_mut() = Some(kept.to_vec());
        true
    }
    fn erase_clipboard(&self) -> bool {
        *self.disk.borrow_mut() = None;
        true
    }
    fn app_windows(&self) -> Option<Vec<AppWindow>> {
        Some(self.windows.clone())
    }
    fn front_app_window(&self) -> Option<AppWindow> {
        let front = self.front.get();
        self.windows
            .iter()
            .find(|window| window.id == front)
            .cloned()
    }
    fn noted_app_window(&self) -> Option<AppWindow> {
        self.windows
            .iter()
            .find(|window| Some(window.id) == self.noted)
            .cloned()
    }
    fn blocks_keys(&self, _: &AppWindow) -> bool {
        false
    }
    fn activate_window(&self, window: &AppWindow) -> Result<(), SystemError> {
        self.note(format!("activate {}", window.app));
        self.front.set(window.id);
        if let Some(stops) = &self.stop_on_activate {
            stops.stop();
        }
        Ok(())
    }
    fn press_keys(&self, keys: Shortcut, go_on: &dyn Fn() -> bool) -> Pressed {
        if !go_on() {
            return Pressed::Interrupted;
        }
        match keys {
            Shortcut::Copy => {
                self.note("ctrl+c");
                if let (Some(selected), Some(window)) = (self.selection, self.front_app_window()) {
                    let by = CopyApp {
                        pid: window.pid,
                        name: Some(format!("{}.exe", window.app)),
                        title: window.title,
                        title_cut: false,
                    };
                    self.copied(selected, by);
                }
            }
            Shortcut::Paste => {
                let text = self.text.borrow().clone().unwrap_or_default();
                self.note(format!("ctrl+v {text}"));
            }
        }
        Pressed::Done
    }
    fn providers(&self, _: &Value) -> Vec<Provider> {
        self.providers.clone()
    }
    fn record_model_step(&self, step: &Value) -> bool {
        let verdict = step["verdict"].as_str().unwrap_or_default();
        self.records.borrow_mut().push(verdict.to_string());
        if let Some(stops) = &self.stop_on_record {
            stops.stop();
        }
        true
    }
    fn post_lines(
        &self,
        post: &Post,
        line: &mut dyn FnMut(&str) -> bool,
    ) -> Result<u16, FetchError> {
        self.note(format!("post {}", post.url));
        self.posts.borrow_mut().push(post.body.clone());
        let words = self
            .answers
            .borrow_mut()
            .pop_front()
            .ok_or(FetchError::Network)?;
        let said =
            json!({ "choices": [{ "delta": { "content": words }, "finish_reason": "stop" }] });
        for text in [
            format!("data: {said}"),
            String::new(),
            "data: [DONE]".to_string(),
            String::new(),
        ] {
            if !line(&text) {
                break;
            }
        }
        Ok(200)
    }
}

fn local() -> Provider {
    Provider {
        id: "local".into(),
        base_url: "http://127.0.0.1:8080/v1".into(),
        model: "small".into(),
        key: None,
        local: true,
    }
}

fn cloud() -> Provider {
    Provider {
        id: "cloud".into(),
        base_url: "https://api.example.com/v1".into(),
        model: "big".into(),
        key: Some("key".into()),
        local: false,
    }
}

/// The app's state, kept from one request to the next.
struct Pc {
    fake: Fake,
    stops: Stops,
    clipboard: Mutex<Clipboard>,
    confirms: Mutex<Confirmations>,
    turns: Mutex<Vec<Turn>>,
    last_answer: Mutex<Option<(u64, String)>>,
    recent: Mutex<Recent>,
    memory: Mutex<Memory>,
    weather: Mutex<WeatherCache>,
    timers: Mutex<TimerBook>,
    notes: Mutex<NoteBook>,
    history: Mutex<HistoryBook>,
    focus: Mutex<Focus>,
    routines: Mutex<Routines>,
    private: Cell<bool>,
    read_only: Cell<bool>,
    /// When it is asked, after `NOW`.
    at: Cell<i64>,
    ids: Cell<u32>,
}

impl Pc {
    fn new(fake: Fake) -> Self {
        Self::with_stops(fake, Stops::default())
    }

    fn with_stops(fake: Fake, stops: Stops) -> Self {
        Pc {
            fake,
            stops,
            clipboard: Mutex::default(),
            confirms: Mutex::default(),
            turns: Mutex::default(),
            last_answer: Mutex::default(),
            recent: Mutex::default(),
            memory: Mutex::new(Memory::new(Box::new(Held::default()))),
            weather: Mutex::default(),
            timers: Mutex::default(),
            notes: Mutex::default(),
            history: Mutex::default(),
            focus: Mutex::default(),
            routines: Mutex::default(),
            private: Cell::new(false),
            read_only: Cell::new(false),
            at: Cell::new(0),
            ids: Cell::new(0),
        }
    }

    fn new_id(&self) -> String {
        self.ids.set(self.ids.get() + 1);
        self.ids.get().to_string()
    }

    fn with<T>(&self, ticket: &Ticket, act: impl FnOnce(&Machine) -> T) -> T {
        act(&Machine {
            now: NOW + self.at.get(),
            zone: &Utc,
            zone_name: "UTC",
            platform: &self.fake,
            new_id: &|| self.new_id(),
            weather: &self.weather,
            timers: &self.timers,
            notes: &self.notes,
            history: &self.history,
            keeps_history: &|| false,
            turns: &self.turns,
            last_answer: &self.last_answer,
            recent: &self.recent,
            memory: &self.memory,
            private_now: &|| self.private.get(),
            save: &|| true,
            read_only_now: &|| self.read_only.get(),
            confirms: &self.confirms,
            focus: &self.focus,
            routines: &self.routines,
            ticket,
            clipboard: &self.clipboard,
            workspaces: &Mutex::default(),
            switch_on: &|_: &str| true,
            settings_now: &|| Value::Null,
            journal: &Mutex::default(),
        })
    }

    fn say(&self, text: &str, settings: &Value) -> Value {
        let input = json!({ "text": text, "source": "text" });
        self.with(&self.stops.request(), |machine| {
            submit(&input, settings, machine)
        })
        .unwrap()
    }

    /// The yes to the question of an answer.
    fn yes(&self, answer: &Value) -> Value {
        let id = answer["cards"][0]["confirmId"]
            .as_str()
            .unwrap_or_else(|| panic!("no question: {answer}"));
        self.with(&self.stops.confirmed(), |machine| confirm(id, machine))
    }

    /// The watcher's look.
    fn look(&self, settings: &Value) {
        let now = NOW + self.at.get();
        let private = self.private.get();
        clipboard::watch(&self.clipboard, &self.fake, settings, private, now, &|| {
            self.new_id()
        });
    }

    /// Another program copies this, and the watcher looks.
    fn copies(&self, text: &str, by: &str, settings: &Value) {
        self.fake.copied(text, program(by, 500));
        self.look(settings);
    }
}

fn title(answer: &Value) -> &str {
    answer["cards"][0]["title"].as_str().unwrap_or_default()
}

/// The rows of the list that an answer shows.
fn rows(answer: &Value) -> &str {
    answer["cards"][1]["markdown"].as_str().unwrap_or_default()
}

fn history() -> Value {
    json!({ "tools": { "clipboardHistory": true } })
}

fn writing(cloud_text: bool) -> Value {
    json!({ "tools": { "clipboardAi": true, "cloudText": cloud_text } })
}

fn transfer() -> Value {
    json!({ "tools": { "transfer": true } })
}

#[test]
fn off_by_default_nothing_is_read_or_done() {
    let pc = Pc::new(Fake {
        providers: vec![cloud(), local()],
        windows: windows(),
        ..Fake::default()
    });
    pc.look(&json!({}));
    pc.copies("Meet me at noon", "notepad", &json!({}));
    for (asked, said) in [
        ("show my clipboard history", "The clipboard history is off"),
        ("summarize my clipboard", "Rewriting what you copy is off"),
        (
            "paste my clipboard into notepad",
            "Pasting into other apps is off",
        ),
    ] {
        assert_eq!(title(&pc.say(asked, &json!({}))), said, "{asked}");
    }
    assert!(
        pc.fake.log.borrow().is_empty(),
        "{:?}",
        pc.fake.log.borrow()
    );
}

#[test]
fn copies_are_listed_copied_again_pinned_deleted_expired_and_cleared() {
    let pc = Pc::new(Fake::default());
    let on = history();
    pc.look(&on);
    pc.copies("quarterly report draft", "notepad", &on);
    pc.copies("https://example.com/docs", "chrome", &on);

    let listed = pc.say("show my clipboard history", &on);
    assert_eq!(title(&listed), "Your clipboard history", "{listed}");
    assert_eq!(listed["cards"][1]["sensitive"], true, "{listed}");
    assert!(
        rows(&listed).starts_with("1. `https://example.com/docs`"),
        "{listed}"
    );
    assert!(
        rows(&listed).contains("2. `quarterly report draft`"),
        "{listed}"
    );
    // What the screen shows is not what "copy that" means.
    pc.say("copy that", &on);
    assert!(!pc.fake.done("copy "));

    let copied = pc.say("copy clipboard item 2", &on);
    assert_eq!(title(&copied), "Copied to the clipboard", "{copied}");
    assert!(pc.fake.done("copy quarterly report draft"));
    // Beekeeper's own copy is not kept twice.
    pc.look(&on);
    assert_eq!(title(&pc.say("pin clipboard item 1", &on)), "Pinned");
    let listed = pc.say("show my clipboard history", &on);
    assert!(
        rows(&listed).starts_with("1. `https://example.com/docs`"),
        "{listed}"
    );
    assert!(rows(&listed).contains("pinned"), "{listed}");
    assert!(!rows(&listed).contains("3."), "{listed}");
    assert_eq!(
        title(&pc.say("delete clipboard item 2", &on)),
        "Deleted from the history"
    );

    let found = pc.say("find example in my clipboard history", &on);
    assert!(rows(&found).contains("example.com"), "{found}");
    // Unpinned copies go after a day.
    pc.copies("gone tomorrow", "notepad", &on);
    pc.at.set(25 * 60 * 60 * 1000);
    let later = pc.say("show my clipboard history", &on);
    assert!(!rows(&later).contains("gone tomorrow"), "{later}");
    assert!(rows(&later).contains("example.com"), "{later}");

    let asked = pc.say("clear my clipboard history", &on);
    assert_eq!(title(&asked), "Clear 1 copied item?", "{asked}");
    let done = pc.yes(&asked);
    assert_eq!(
        done["card"]["title"], "The clipboard history is cleared",
        "{done}"
    );
    assert_eq!(
        title(&pc.say("show my clipboard history", &on)),
        "Nothing has been copied yet"
    );
}

#[test]
fn what_looks_secret_or_is_marked_or_from_a_password_manager_is_never_kept() {
    let pc = Pc::new(Fake::default());
    let on = history();
    pc.look(&on);
    for secret in [
        "my password is hunter22",
        "4111 1111 1111 1111",
        "Tr7$kLm9!qZ",
    ] {
        pc.copies(secret, "notepad", &on);
    }
    pc.copies("from the vault", "1password", &on);
    pc.fake.excluded.set(true);
    pc.copies("marked as private", "notepad", &on);
    // The password manager's copy and the marked one are not even read.
    assert_eq!(pc.fake.reads(), 3);
    assert_eq!(
        title(&pc.say("show my clipboard history", &on)),
        "Nothing has been copied yet"
    );
}

#[test]
fn nothing_is_read_kept_or_shown_in_a_private_session() {
    let pc = Pc::new(Fake::default());
    let on = history();
    pc.look(&on);
    pc.private.set(true);
    pc.copies("said in private", "notepad", &on);
    assert_eq!(
        title(&pc.say("show my clipboard history", &on)),
        "The clipboard history is paused"
    );
    pc.private.set(false);
    pc.look(&on);
    assert_eq!(pc.fake.reads(), 0);
    assert_eq!(
        title(&pc.say("show my clipboard history", &on)),
        "Nothing has been copied yet"
    );
}

#[test]
fn read_only_changes_no_clipboard_but_may_forget() {
    let pc = Pc::new(Fake::default());
    let on = history();
    pc.look(&on);
    pc.copies("quarterly report draft", "notepad", &on);
    pc.say("show my clipboard history", &on);
    let mut locked = history();
    locked["guardian"] = json!({ "readOnly": true });
    assert_eq!(
        title(&pc.say("copy clipboard item 1", &locked)),
        "Read-only mode is on"
    );
    assert!(!pc.fake.done("copy "));
    let asked = pc.say("clear my clipboard history", &locked);
    pc.read_only.set(true);
    assert_eq!(pc.yes(&asked)["status"], "executed");
}

#[test]
fn it_is_on_the_disk_only_while_keeping_is_on() {
    let on_disk = json!({ "tools": { "clipboardHistory": true, "clipboardKeepOnDisk": true } });
    let pc = Pc::new(Fake::default());
    pc.look(&on_disk);
    pc.copies("remember the milk", "notepad", &on_disk);
    let kept = pc.fake.disk.borrow().clone().expect("kept");

    // After a restart it is read back, and goes when the history is switched off.
    let restarted = Pc::new(Fake {
        disk: RefCell::new(Some(kept)),
        ..Fake::default()
    });
    let listed = restarted.say("show my clipboard history", &on_disk);
    assert!(rows(&listed).contains("remember the milk"), "{listed}");
    restarted.look(&json!({}));
    assert!(restarted.fake.disk.borrow().is_none());

    pc.look(&history());
    assert!(pc.fake.disk.borrow().is_none());
}

#[test]
fn a_model_on_this_pc_writes_without_a_question() {
    let pc = Pc::new(Fake {
        providers: vec![cloud(), local()],
        answers: RefCell::new(VecDeque::from(["The cat sat."])),
        ..Fake::default()
    });
    pc.fake.copied("teh cat sat", program("notepad", 500));
    let answer = pc.say("proofread my clipboard", &writing(true));
    let card = &answer["cards"][0];
    assert_eq!(card["title"], "Proofread", "{answer}");
    assert_eq!(card["markdown"], "The cat sat.", "{answer}");
    assert_eq!(card["copyText"], "The cat sat.", "{answer}");
    assert_eq!(*pc.fake.records.borrow(), ["run"]);
    assert!(pc.fake.done("post http://127.0.0.1:8080/"));
    assert_eq!(pc.fake.text.borrow().as_deref(), Some("teh cat sat"));
}

#[test]
fn a_model_on_this_pc_is_given_no_more_than_it_can_answer() {
    let pc = Pc::new(Fake {
        providers: vec![local()],
        ..Fake::default()
    });
    // About 2,700 tokens: its new wording would not fit the model's 4,096 with it.
    let long = "word ".repeat(2_000);
    pc.fake.copied(&long, program("notepad", 500));
    let answer = pc.say("rewrite my clipboard", &writing(false));
    assert_eq!(title(&answer), "That is too long", "{answer}");
    assert!(pc.fake.posts.borrow().is_empty());
}

#[test]
fn the_cloud_is_given_a_copy_only_with_the_switch_and_a_yes() {
    let pc = Pc::new(Fake {
        providers: vec![cloud()],
        answers: RefCell::new(VecDeque::from(["Bonjour"])),
        ..Fake::default()
    });
    pc.fake.copied("Hello", program("notepad", 500));
    let asked = "translate my clipboard into french";
    assert_eq!(
        title(&pc.say(asked, &writing(false))),
        "Needs a model on this PC"
    );
    let mut stays = writing(true);
    stays["ai"] = json!({ "localOnly": true });
    assert_eq!(title(&pc.say(asked, &stays)), "Needs a model on this PC");

    let question = pc.say(asked, &writing(true));
    assert_eq!(
        question["cards"][0]["action"], "send-to-cloud",
        "{question}"
    );
    assert_eq!(question["cards"][0]["sensitive"], true, "{question}");
    assert!(pc.fake.posts.borrow().is_empty());
    let done = pc.yes(&question);
    assert_eq!(done["card"]["markdown"], "Bonjour", "{done}");
    assert_eq!(*pc.fake.records.borrow(), ["approved"]);
    pc.say("copy that", &writing(true));
    assert_eq!(pc.fake.text.borrow().as_deref(), Some("Bonjour"));
}

#[test]
fn read_only_stop_or_a_secret_send_nothing_to_a_model() {
    let pc = Pc::new(Fake {
        providers: vec![cloud()],
        ..Fake::default()
    });
    pc.fake.copied("Hello", program("notepad", 500));
    let question = pc.say("summarize my clipboard", &writing(true));
    pc.read_only.set(true);
    assert_eq!(pc.yes(&question)["status"], "failed");
    assert_eq!(
        title(&pc.say("summarize my clipboard", &writing(true))),
        "Read-only mode is on"
    );
    pc.read_only.set(false);
    pc.fake
        .copied("my password is hunter22", program("notepad", 500));
    assert_eq!(
        title(&pc.say("summarize my clipboard", &writing(true))),
        "That copy is left alone"
    );
    assert!(pc.fake.posts.borrow().is_empty());

    let stops = Stops::default();
    let pc = Pc::with_stops(
        Fake {
            providers: vec![local()],
            stop_on_record: Some(stops.clone()),
            ..Fake::default()
        },
        stops,
    );
    pc.fake.copied("Hello", program("notepad", 500));
    let answer = pc.say("summarize my clipboard", &writing(false));
    assert_eq!(answer["cards"], json!([]), "{answer}");
    assert!(pc.fake.posts.borrow().is_empty());
}

#[test]
fn a_paste_is_asked_first_and_looked_at_again_at_the_yes() {
    let pc = Pc::new(Fake {
        windows: windows(),
        ..Fake::default()
    });
    pc.fake.copied("Meet at noon", program("chrome", 500));
    let asked = pc.say("paste my clipboard into notepad", &transfer());
    let question = &asked["cards"][0];
    assert_eq!(question["title"], "Paste into notepad?", "{asked}");
    assert_eq!(question["action"], "content-transfer");
    assert_eq!(question["sensitive"], true);
    let detail = question["detail"].as_str().unwrap();
    assert!(detail.contains("Meet at noon"), "{asked}");
    assert!(!pc.fake.done("activate"));
    let done = pc.yes(&asked);
    assert_eq!(done["card"]["title"], "Sent to notepad", "{done}");
    assert_eq!(
        *pc.fake.log.borrow(),
        ["read", "activate notepad", "ctrl+v Meet at noon"]
    );

    pc.fake.log.borrow_mut().clear();
    let asked = pc.say("paste my clipboard into notepad", &transfer());
    pc.fake.copied("something else", program("chrome", 500));
    let done = pc.yes(&asked);
    assert_eq!(done["card"]["title"], "The clipboard changed", "{done}");

    assert_eq!(
        title(&pc.say("paste my clipboard into cmd", &transfer())),
        "I do not paste into a terminal"
    );
    let mut ruled = transfer();
    ruled["guardian"] = json!({ "appRules": [{ "app": "notepad", "access": "never" }] });
    assert_eq!(
        title(&pc.say("paste my clipboard into notepad", &ruled)),
        "Guardian does not allow this"
    );
    let mut locked = transfer();
    locked["guardian"] = json!({ "readOnly": true });
    assert_eq!(
        title(&pc.say("paste my clipboard into notepad", &locked)),
        "Read-only mode is on"
    );
    assert!(!pc.fake.done("activate") && !pc.fake.done("ctrl"));
}

#[test]
fn a_history_item_is_put_on_the_clipboard_and_pasted() {
    let pc = Pc::new(Fake {
        windows: windows(),
        ..Fake::default()
    });
    let on = json!({ "tools": { "clipboardHistory": true, "transfer": true } });
    pc.look(&on);
    pc.copies("older words", "chrome", &on);
    pc.copies("newer words", "chrome", &on);
    pc.say("show my clipboard history", &on);
    let asked = pc.say("paste clipboard item 2 into notepad", &on);
    assert!(!pc.fake.done("copy "), "{asked}");
    let done = pc.yes(&asked);
    assert_eq!(done["card"]["title"], "Sent to notepad", "{done}");
    assert!(pc.fake.done("copy older words"));
    assert!(pc.fake.done("ctrl+v older words"));
}

#[test]
fn a_stop_after_the_yes_pastes_nothing() {
    let stops = Stops::default();
    let pc = Pc::with_stops(
        Fake {
            windows: windows(),
            stop_on_activate: Some(stops.clone()),
            ..Fake::default()
        },
        stops,
    );
    pc.fake.copied("Meet at noon", program("chrome", 500));
    let asked = pc.say("paste my clipboard into notepad", &transfer());
    let done = pc.yes(&asked);
    assert_eq!(
        done,
        json!({ "status": "stopped", "message": "Nothing was pasted." })
    );
    assert!(!pc.fake.done("ctrl"));
}

#[test]
fn selected_text_is_copied_from_the_window_in_front_and_pasted() {
    let pc = Pc::new(Fake {
        windows: windows(),
        noted: Some(1),
        selection: Some("picked words"),
        ..Fake::default()
    });
    let asked = pc.say("copy the selected text into notepad", &transfer());
    let detail = asked["cards"][0]["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("picked words"), "{asked}");
    assert_eq!(
        *pc.fake.log.borrow(),
        ["activate wordpad", "ctrl+c", "read"]
    );
    let done = pc.yes(&asked);
    assert_eq!(done["card"]["title"], "Sent to notepad", "{done}");
    assert!(pc.fake.done("ctrl+v picked words"));
}
