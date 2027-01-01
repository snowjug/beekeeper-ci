//! Workspaces, "search everything" and the dashboard: off until switched on, what they open, keep and look in, and what
//! ends them.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use beekeeper_core::actions::{
    Battery, Confirmations, HistoryBook, Machine, NoteBook, Platform, Stops, SystemError, Ticket,
    TimerBook, Volume, WeatherCache, WorkspaceBook, confirm, submit,
};
use beekeeper_core::apps::{AppKind, InstalledApp, Started};
use beekeeper_core::arrange::{Arranged, Desktop, Monitor, Move, State, Target, Window};
use beekeeper_core::commands::Turn;
use beekeeper_core::context::{Exchange, Recent};
use beekeeper_core::file_search::{Files, Folder};
use beekeeper_core::focus::Focus;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::routines::Routines;
use beekeeper_core::scroll::engine::Area;
use beekeeper_core::workspaces::{Item, Workspace};
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;
const ID: &str = "6f9c1c2e-8a8e-4a0a-9a39-2c5e3a6c1f10";

/// What may change while a request runs.
#[derive(Default)]
struct World {
    /// The switches of Settings > Tools that are on.
    on: Mutex<Vec<&'static str>>,
    read_only: AtomicBool,
    private: AtomicBool,
    stops: Stops,
    workspaces: Mutex<WorkspaceBook>,
}

/// What happens as the first program is started, or the files are looked through.
#[derive(Debug, Clone, Copy)]
enum Meanwhile {
    Stop,
    ReadOnly,
    SwitchedOff,
    SettingsChanged,
}

#[derive(Default)]
struct Fake {
    world: World,
    log: RefCell<Vec<String>>,
    moves: RefCell<Vec<(Move, u64)>>,
    /// How often the windows or the files were looked at.
    looks: Cell<u32>,
    windows: RefCell<Vec<Window>>,
    /// The windows of started programs, which show at the next wait.
    coming: RefCell<Vec<Window>>,
    pauses: Cell<u32>,
    files: Files,
    meanwhile: Cell<Option<Meanwhile>>,
}

impl Fake {
    fn note(&self, what: String) {
        self.log.borrow_mut().push(what);
    }

    fn switch(&self, on: &[&'static str]) {
        *self.world.on.lock().unwrap() = on.to_vec();
    }

    fn happen(&self) {
        match self.meanwhile.take() {
            Some(Meanwhile::Stop) => self.world.stops.stop(),
            Some(Meanwhile::ReadOnly) => self.world.read_only.store(true, Ordering::SeqCst),
            Some(Meanwhile::SwitchedOff) => self.switch(&[]),
            Some(Meanwhile::SettingsChanged) => self.world.workspaces.lock().unwrap().halt(),
            None => {}
        }
    }
}

fn apps() -> Vec<InstalledApp> {
    [
        "Word",
        "Google Chrome",
        "Notepad",
        "Budget Planner",
        "Citrix Workspace",
    ]
    .iter()
    .map(|name| InstalledApp::new(*name, AppKind::Shortcut, format!(r"C:\Start\{name}.lnk")))
    .collect()
}

/// The program that an app starts.
fn program(app: &str) -> Option<&'static str> {
    match app {
        "Word" => Some("winword"),
        "Google Chrome" => Some("chrome"),
        "Notepad" => Some("notepad"),
        _ => None,
    }
}

fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

/// A window of half the screen's size, from `x`.
fn window(id: u64, app: &str, x: i32) -> Window {
    Window {
        id,
        pid: 1,
        app: app.to_string(),
        frame: area(x, 0, 960, 1040),
        state: State::Normal,
        resizable: true,
    }
}

impl Platform for Fake {
    fn open_url(&self, url: &str) -> bool {
        self.note(format!("url {url}"));
        true
    }
    fn volume(&self) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn set_volume(&self, _percent: u8) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn adjust_volume(&self, _delta: i16) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn set_muted(&self, _muted: bool) -> Result<Volume, SystemError> {
        unreachable!()
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        unreachable!()
    }
    fn set_brightness(&self, _percent: u8) -> Result<u8, SystemError> {
        unreachable!()
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        unreachable!()
    }
    fn lock(&self) -> Result<(), SystemError> {
        unreachable!()
    }
    fn installed_apps(&self) -> Result<Vec<InstalledApp>, SystemError> {
        Ok(apps())
    }
    fn app_started(&self, app: &InstalledApp) -> Option<Started> {
        program(&app.name).map(Started::itself)
    }
    fn launch_app(&self, app: &InstalledApp) -> Result<(), SystemError> {
        self.note(format!("launch {}", app.name));
        if let Some(program) = program(&app.name) {
            let id = self.windows.borrow().len() + self.coming.borrow().len() + 1;
            self.coming
                .borrow_mut()
                .push(window(id as u64, program, 200));
        }
        self.happen();
        Ok(())
    }
    fn desktop(&self) -> Result<Desktop, SystemError> {
        self.looks.set(self.looks.get() + 1);
        let screen = Monitor {
            bounds: area(0, 0, 1920, 1080),
            work: area(0, 0, 1920, 1040),
            dpi: 96,
        };
        Ok(Desktop {
            windows: self.windows.borrow().clone(),
            monitors: vec![screen],
            noted: None,
        })
    }
    fn arrange_together(&self, moves: &[Move], group: u64) -> Result<Arranged, SystemError> {
        let moved = moves.iter().map(|one| (*one, group));
        self.moves.borrow_mut().extend(moved);
        Ok(Arranged {
            fit: moves.len(),
            changed: moves.len(),
        })
    }
    fn pause(&self, _duration: Duration) {
        self.pauses.set(self.pauses.get() + 1);
        self.windows
            .borrow_mut()
            .append(&mut self.coming.borrow_mut());
    }
    fn user_files(&self) -> Files {
        self.looks.set(self.looks.get() + 1);
        self.happen();
        self.files.clone()
    }
    fn open_found(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap().to_string_lossy();
        self.note(format!("open-found {name}"));
        true
    }
    fn open_app_settings(&self, _ticket: Ticket) -> bool {
        self.note("settings".to_string());
        true
    }
}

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

/// The PC and what the app keeps between requests.
struct Pc {
    fake: Fake,
    weather: Mutex<WeatherCache>,
    timers: Mutex<TimerBook>,
    notes: Mutex<NoteBook>,
    history: Mutex<HistoryBook>,
    turns: Mutex<Vec<Turn>>,
    last_answer: Mutex<Option<(u64, String)>>,
    recent: Mutex<Recent>,
    memory: Mutex<Memory>,
    confirms: Mutex<Confirmations>,
    focus: Mutex<Focus>,
    routines: Mutex<Routines>,
    ids: Cell<u32>,
}

impl Pc {
    fn new(fake: Fake) -> Self {
        Self {
            fake,
            weather: Mutex::default(),
            timers: Mutex::default(),
            notes: Mutex::default(),
            history: Mutex::default(),
            turns: Mutex::default(),
            last_answer: Mutex::default(),
            recent: Mutex::default(),
            memory: Mutex::new(Memory::new(Box::new(Held::default()))),
            confirms: Mutex::default(),
            focus: Mutex::default(),
            routines: Mutex::default(),
            ids: Cell::default(),
        }
    }

    fn with_machine<T>(&self, ticket: &Ticket, answer: impl FnOnce(&Machine) -> T) -> T {
        let world = &self.fake.world;
        answer(&Machine {
            now: NOW,
            zone: &Utc,
            zone_name: "UTC",
            platform: &self.fake,
            new_id: &|| {
                self.ids.set(self.ids.get() + 1);
                self.ids.get().to_string()
            },
            weather: &self.weather,
            timers: &self.timers,
            notes: &self.notes,
            history: &self.history,
            keeps_history: &|| !world.private.load(Ordering::SeqCst),
            turns: &self.turns,
            last_answer: &self.last_answer,
            recent: &self.recent,
            memory: &self.memory,
            private_now: &|| world.private.load(Ordering::SeqCst),
            save: &|| true,
            read_only_now: &|| world.read_only.load(Ordering::SeqCst),
            confirms: &self.confirms,
            focus: &self.focus,
            routines: &self.routines,
            ticket,
            workspaces: &world.workspaces,
            switch_on: &|name: &str| world.on.lock().unwrap().iter().any(|on| *on == name),
            clipboard: &Mutex::default(),
            settings_now: &|| serde_json::Value::Null,
            journal: &Mutex::default(),
        })
    }

    fn say(&self, text: &str) -> Value {
        let world = &self.fake.world;
        let mut tools = serde_json::Map::new();
        for name in world.on.lock().unwrap().iter() {
            tools.insert((*name).to_string(), json!(true));
        }
        let read_only = world.read_only.load(Ordering::SeqCst);
        let settings = json!({ "tools": tools, "guardian": { "readOnly": read_only } });
        self.with_machine(&world.stops.request(), |machine| {
            submit(
                &json!({ "text": text, "source": "text" }),
                &settings,
                machine,
            )
        })
        .unwrap()
    }

    fn yes(&self, asked: &Value) -> Value {
        let id = cards(asked)
            .iter()
            .find_map(|card| card["confirmId"].as_str())
            .unwrap_or_else(|| panic!("no question: {asked}"));
        self.with_machine(&self.fake.world.stops.confirmed(), |machine| {
            confirm(id, machine)
        })
    }

    /// Keeps one workspace of these items, as the app's file holds them.
    fn keep(&self, name: &str, items: Value) {
        let workspaces = json!([{ "id": ID, "name": name, "items": items }]);
        let file = json!({ "version": 1, "workspaces": workspaces });
        *self.fake.world.workspaces.lock().unwrap() =
            WorkspaceBook::load(&file.to_string()).unwrap();
    }

    fn workspaces(&self) -> Vec<Workspace> {
        self.fake.world.workspaces.lock().unwrap().list().to_vec()
    }

    fn last_exchange(&self) -> Exchange {
        self.recent.lock().unwrap().exchanges().pop().unwrap()
    }
}

fn cards(answer: &Value) -> &[Value] {
    answer["cards"].as_array().unwrap()
}

fn titles(answer: &Value) -> Vec<&str> {
    cards(answer)
        .iter()
        .filter_map(|card| card["title"].as_str())
        .collect()
}

/// The places that the list of a search shows something of.
fn sections(answer: &Value) -> Vec<&str> {
    let markdown = cards(answer)
        .iter()
        .find_map(|card| card["markdown"].as_str());
    markdown
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("**"))
        .collect()
}

fn app(name: &str, slot: Option<&'static str>) -> Item {
    Item::App {
        app: name.to_string(),
        slot,
    }
}

/// A folder of the test's own under the build folder, as the only one that files are looked for in, with one file.
fn documents(test: &str, file: &str) -> (Files, PathBuf) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(file);
    std::fs::write(&path, "x").unwrap();
    let files = Files {
        folders: vec![Folder {
            name: "Documents".to_string(),
            path: folder,
        }],
        protected: Vec::new(),
    };
    (files, path)
}

#[test]
fn workspaces_do_nothing_while_they_are_off() {
    let pc = Pc::new(Fake::default());
    pc.keep("writing", json!([{ "kind": "app", "app": "Word" }]));
    for text in [
        "list my workspaces",
        "show my writing workspace",
        "start my writing workspace",
        "save my windows as reading",
    ] {
        let answer = pc.say(text);
        assert!(
            titles(&answer).contains(&"Workspaces are off"),
            "{text}: {answer}"
        );
    }
    assert!(pc.fake.log.borrow().is_empty());
    assert_eq!(pc.fake.looks.get(), 0);
    assert_eq!(pc.workspaces().len(), 1);
    // Words that name an app still open it.
    let opened = pc.say("open citrix workspace");
    assert_eq!(
        *pc.fake.log.borrow(),
        ["launch Citrix Workspace"],
        "{opened}"
    );
}

#[test]
fn the_open_windows_are_kept_only_when_nothing_stands_against_it() {
    let pc = Pc::new(Fake::default());
    *pc.fake.windows.borrow_mut() = vec![window(1, "WINWORD", 0), window(2, "chrome", 960)];
    let save = "save my windows as writing";
    pc.fake.switch(&["workspaces", "windows"]);
    pc.fake.world.private.store(true, Ordering::SeqCst);
    assert_eq!(titles(&pc.say(save)), ["A private session is on"]);
    pc.fake.world.private.store(false, Ordering::SeqCst);
    pc.fake.switch(&["workspaces"]);
    assert_eq!(titles(&pc.say(save)), ["Arranging windows is off"]);
    pc.fake.switch(&["workspaces", "windows"]);
    pc.fake.world.read_only.store(true, Ordering::SeqCst);
    pc.say(save);
    assert!(pc.workspaces().is_empty());
    assert_eq!(pc.fake.looks.get(), 0);
    pc.fake.world.read_only.store(false, Ordering::SeqCst);

    let saved = pc.say(save);
    assert_eq!(titles(&saved), ["Saved the writing workspace"], "{saved}");
    assert_eq!(
        saved["cards"][0]["detail"],
        "Word, on the left half; Google Chrome, on the right half."
    );
    assert!(pc.last_exchange().keeps_here);
    let first = pc.workspaces().remove(0);
    let both = [
        app("Word", Some("left")),
        app("Google Chrome", Some("right")),
    ];
    assert_eq!(first.items, both);
    // The Electron app's file, which is read back.
    let text = pc.fake.world.workspaces.lock().unwrap().dump();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], 1);
    assert_eq!(
        file["workspaces"][0]["items"][0],
        json!({ "kind": "app", "app": "Word", "slot": "left" })
    );
    assert_eq!(
        WorkspaceBook::load(&text).unwrap().list(),
        pc.workspaces().as_slice()
    );

    // The same name asks before it replaces, and the workspace keeps its id.
    *pc.fake.windows.borrow_mut() = vec![window(3, "notepad", 0)];
    let asked = pc.say(save);
    assert_eq!(
        titles(&asked),
        ["Replace the writing workspace?"],
        "{asked}"
    );
    assert_eq!(pc.workspaces()[0].items, both);
    let done = pc.yes(&asked);
    assert_eq!(
        done["card"]["title"], "Replaced the writing workspace",
        "{done}"
    );
    assert_eq!(pc.workspaces()[0].id, first.id);
    assert_eq!(pc.workspaces()[0].items, [app("Notepad", Some("left"))]);
}

#[test]
fn a_name_that_the_kept_file_could_not_hold_is_not_taken() {
    let pc = Pc::new(Fake::default());
    *pc.fake.windows.borrow_mut() = vec![window(1, "notepad", 0)];
    pc.fake.switch(&["workspaces", "windows"]);
    // A mark that cannot be seen: kept, it would set the whole file aside at the next start.
    let refused = pc.say("save my windows as wri\u{34f}ting");
    assert_eq!(titles(&refused), ["I can't use that name"], "{refused}");
    assert!(pc.workspaces().is_empty());
    // A form of a Han character, as Japanese names pick one, is kept and read back.
    pc.say("save my windows as \u{845b}\u{e0100}");
    let text = pc.fake.world.workspaces.lock().unwrap().dump();
    assert_eq!(
        WorkspaceBook::load(&text).unwrap().list()[0].name,
        "\u{845b}\u{e0100}"
    );
}

#[test]
fn a_start_asks_first_then_opens_each_thing_and_places_the_windows() {
    let (files, file) = documents("workspace-start", "notes.txt");
    let pc = Pc::new(Fake {
        files,
        ..Fake::default()
    });
    pc.keep(
        "writing",
        json!([
            { "kind": "app", "app": "Notepad", "slot": "left" },
            { "kind": "app", "app": "Word", "slot": "right" },
            { "kind": "file", "path": file.to_str().unwrap() },
            { "kind": "url", "url": "https://example.com/docs" },
        ]),
    );
    pc.fake.switch(&["workspaces", "windows", "files"]);
    let asked = pc.say("start my writing workspace");
    assert_eq!(titles(&asked), ["Start the writing workspace?"], "{asked}");
    assert!(pc.fake.log.borrow().is_empty());
    let done = pc.yes(&asked);
    assert_eq!(
        done["card"]["title"], "Opened the writing workspace",
        "{done}"
    );
    assert_eq!(
        *pc.fake.log.borrow(),
        [
            "launch Notepad",
            "launch Word",
            "open-found notes.txt",
            "url https://example.com/docs"
        ]
    );
    let half = |id, x| Move {
        id,
        target: Target::Place(area(x, 0, 960, 1040)),
    };
    assert_eq!(
        *pc.fake.moves.borrow(),
        [(half(1, 0), 1), (half(2, 960), 1)]
    );
    // The windows were not there at once.
    assert_eq!(pc.fake.pauses.get(), 1);

    // A file stays closed while finding files is off.
    pc.fake.switch(&["workspaces", "windows"]);
    pc.fake.log.borrow_mut().clear();
    let done = pc.yes(&pc.say("start my writing workspace"));
    assert_eq!(
        done["card"]["detail"], "Not opened: the file notes.txt (file search is off).",
        "{done}"
    );
    assert!(
        !pc.fake
            .log
            .borrow()
            .iter()
            .any(|line| line.contains("found"))
    );
}

#[test]
fn a_start_goes_no_further_once_something_turns() {
    for (meanwhile, why) in [
        (Meanwhile::Stop, "Stopped before the end."),
        (Meanwhile::ReadOnly, "Read-only mode stopped it."),
        (Meanwhile::SwitchedOff, "Workspaces were turned off."),
        (Meanwhile::SettingsChanged, "Stopped before the end."),
    ] {
        let pc = Pc::new(Fake::default());
        pc.keep(
            "writing",
            json!([
                { "kind": "app", "app": "Notepad", "slot": "left" },
                { "kind": "app", "app": "Word" },
                { "kind": "url", "url": "https://example.com/docs" },
            ]),
        );
        pc.fake.switch(&["workspaces", "windows"]);
        let asked = pc.say("start my writing workspace");
        pc.fake.meanwhile.set(Some(meanwhile));
        let done = pc.yes(&asked);
        assert_eq!(
            done["card"]["title"], "Opened 1 of 3 in writing",
            "{meanwhile:?} {done}"
        );
        assert_eq!(done["card"]["detail"], why, "{meanwhile:?}");
        assert_eq!(*pc.fake.log.borrow(), ["launch Notepad"], "{meanwhile:?}");
        assert!(pc.fake.moves.borrow().is_empty(), "{meanwhile:?}");
    }
}

#[test]
fn a_yes_opens_nothing_once_it_may_not_or_what_was_shown_changed() {
    let pc = Pc::new(Fake::default());
    pc.keep("writing", json!([{ "kind": "app", "app": "Word" }]));
    pc.fake.switch(&["workspaces"]);
    let asked = pc.say("start my writing workspace");
    pc.fake.world.read_only.store(true, Ordering::SeqCst);
    assert_eq!(pc.yes(&asked)["status"], "failed");
    pc.fake.world.read_only.store(false, Ordering::SeqCst);
    let asked = pc.say("start my writing workspace");
    pc.keep("writing", json!([{ "kind": "app", "app": "Notepad" }]));
    assert_eq!(
        pc.yes(&asked)["card"]["title"],
        "That changed after you asked"
    );
    assert!(pc.fake.log.borrow().is_empty());
}

#[test]
fn ones_own_list_can_be_emptied_whatever_the_switch_and_read_only_mode_say() {
    let pc = Pc::new(Fake::default());
    pc.keep("writing", json!([{ "kind": "app", "app": "Word" }]));
    pc.fake.world.read_only.store(true, Ordering::SeqCst);
    let asked = pc.say("delete the writing workspace");
    assert_eq!(titles(&asked), ["Delete the writing workspace?"], "{asked}");
    assert_eq!(pc.workspaces().len(), 1);
    let done = pc.yes(&asked);
    assert_eq!(
        done["card"]["title"], "Deleted the writing workspace",
        "{done}"
    );
    assert!(pc.workspaces().is_empty());
}

#[test]
fn a_file_that_holds_what_no_workspace_may_is_not_read() {
    for item in [
        json!({ "kind": "app", "app": "Word", "args": "/q" }),
        json!({ "kind": "app", "app": r"C:\Tools\x.exe" }),
        json!({ "kind": "url", "url": "http://example.com/" }),
        json!({ "kind": "file", "path": "notes.txt" }),
    ] {
        let workspaces = json!([{ "id": ID, "name": "writing", "items": [item] }]);
        let file = json!({ "version": 1, "workspaces": workspaces });
        assert!(WorkspaceBook::load(&file.to_string()).is_err(), "{file}");
    }
}

/// A PC where each place holds one thing with "budget" in it.
fn budget(test: &str) -> Pc {
    let (files, _) = documents(test, "budget.txt");
    let pc = Pc::new(Fake {
        files,
        ..Fake::default()
    });
    pc.say("take a note budget for the trip");
    pc.say("remind me in 10 minutes to send the budget");
    pc.say("open budget planner");
    pc.keep("budget review", json!([{ "kind": "app", "app": "Word" }]));
    pc.fake.log.borrow_mut().clear();
    pc
}

#[test]
fn each_place_is_searched_only_while_it_is_switched_on() {
    let pc = budget("search-places");
    let search = "search everything for budget";
    let nothing = pc.say(search);
    assert_eq!(titles(&nothing), ["Choose where to search"], "{nothing}");
    assert_eq!(pc.fake.looks.get(), 0);
    let places: [(&[&'static str], &str); 7] = [
        (&["searchFiles", "files"], "**Files**"),
        (&["searchNotes"], "**Notes**"),
        (&["searchReminders"], "**Reminders and timers**"),
        (&["searchApps"], "**Apps**"),
        (&["searchWorkspaces", "workspaces"], "**Workspaces**"),
        (&["searchHistory"], "**You asked before**"),
        (
            &["searchClipboard", "clipboardHistory"],
            "**Clipboard history**",
        ),
    ];
    for (on, section) in places {
        pc.fake.switch(on);
        let found = pc.say(search);
        assert_eq!(sections(&found), [section], "{found}");
    }
    // Files, workspaces and the clipboard history also need their own switches.
    let looked = pc.fake.looks.get();
    pc.fake
        .switch(&["searchFiles", "searchWorkspaces", "searchClipboard"]);
    let none = pc.say(search);
    assert!(sections(&none).is_empty(), "{none}");
    assert_eq!(pc.fake.looks.get(), looked);
    assert!(pc.fake.log.borrow().is_empty());
}

#[test]
fn what_is_found_keeps_to_this_pc_and_a_private_session_leaves_the_clipboard_out() {
    let pc = budget("search-private");
    pc.fake
        .switch(&["searchNotes", "searchClipboard", "clipboardHistory"]);
    let found = pc.say("search everything for budget");
    assert_eq!(
        found["cards"][1]["actions"],
        json!([{
            "type": "command",
            "label": "Search clipboard history",
            "text": "search my clipboard history for \"budget\"",
        }]),
        "{found}"
    );
    let exchange = pc.last_exchange();
    assert!(
        exchange.keeps_here && exchange.answered.is_empty(),
        "{exchange:?}"
    );
    pc.fake.world.private.store(true, Ordering::SeqCst);
    let found = pc.say("search everything for budget");
    assert_eq!(sections(&found), ["**Notes**"], "{found}");
    let detail = found["cards"][0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("clipboard history (private session)"),
        "{detail}"
    );
}

#[test]
fn a_search_is_dropped_when_stopped_and_forgets_places_switched_off_meanwhile() {
    let pc = budget("search-stopped");
    pc.fake.switch(&["searchFiles", "files", "searchNotes"]);
    pc.fake.meanwhile.set(Some(Meanwhile::Stop));
    let stopped = pc.say("search everything for budget");
    assert!(cards(&stopped).is_empty(), "{stopped}");
    pc.fake.meanwhile.set(Some(Meanwhile::SwitchedOff));
    let off = pc.say("search everything for budget");
    assert!(sections(&off).is_empty(), "{off}");
}

#[test]
fn looking_and_the_dashboard_go_on_in_read_only_mode() {
    let pc = budget("search-read-only");
    pc.fake.switch(&["searchNotes"]);
    pc.fake.world.read_only.store(true, Ordering::SeqCst);
    let found = pc.say("search everything for budget");
    assert_eq!(sections(&found), ["**Notes**"], "{found}");
    let opened = pc.say("open my dashboard");
    assert_eq!(titles(&opened), ["Opening settings"], "{opened}");
    assert_eq!(*pc.fake.log.borrow(), ["settings"]);
}
