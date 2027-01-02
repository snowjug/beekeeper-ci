//! What requests come to: the app's cards and words, with a platform that only notes what it is asked.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use beekeeper_core::actions::{
    Battery, Browser, Confirmations, ErrorKind, FetchError, HistoryBook, Machine, MediaAction,
    MediaOutcome, NotchItem, NoteBook, Outcome, Pending, Picture, Platform, PowerAction, Run,
    SettingsPage, Stops, SystemError, SystemInfo, Ticket, TimerBook, Volume, WeatherCache, answer,
    confirm, counted_down, forget, prepare, submit, to_prepare,
};
use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::arrange::{Arranged, Desktop, Monitor, Move, Window};
use beekeeper_core::bar::Rect;
use beekeeper_core::circle::{
    Gate, Line, Smart, Word, copy_image, copy_text, open_link, open_text, perform, save_image,
    search_image,
};
use beekeeper_core::commands::{Context, Intent, Turn, normalize::normalize};
use beekeeper_core::context::Recent;
use beekeeper_core::file_search::{Files, Folder};
use beekeeper_core::focus::Focus;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::notch::agents::{self, Bubble, Choice, ChoiceKind, State, request};
use beekeeper_core::notch::clipboard::{Clips, Content, Keeping};
use beekeeper_core::notch::notifications::{Center, Toast};
use beekeeper_core::notch::shelf::Shelf;
use beekeeper_core::processes::RunningProcess;
use beekeeper_core::recorder::Recorder;
use beekeeper_core::routines::Routines;
use beekeeper_core::scroll::engine::Area;
use beekeeper_core::scroll::service::{Screen, Shown};
use beekeeper_core::scroll::target::ScreenWindow;
use beekeeper_core::studio::{
    Button, Captures, Delivered, Delivery, Dismiss, Press, Preview, SendTo, Session, cancellation,
    capture_folder, copy_read_text, lost_notice, save_chosen, search_read_text, take_picture,
    text_found,
};
use beekeeper_core::workflow_page::Question;
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC, a Monday.
const NOW: i64 = 1_781_519_400_000;

#[derive(Default)]
struct Fake {
    log: RefCell<Vec<String>>,
    /// How many pictures were saved for Capture Studio (`save_capture`).
    studio_saves: Cell<usize>,
    /// Esc, pressed while the apps are listed, the windows asked to close or the first program is ended.
    esc: Option<Stops>,
    /// The card's Cancel, pressed while the question "c" ends a program.
    cancel: Option<Arc<Mutex<Confirmations>>>,
    /// An app called "Browser" is installed too.
    browser_app: bool,
    /// Two apps with names of five words are installed too.
    long_named_apps: bool,
    /// The Store's apps could not be listed.
    unlisted: bool,
    /// Stops while a picture is saved, which then cannot be taken away.
    stuck: Option<Stops>,
    /// The clipboard refuses pictures.
    no_copy: bool,
    /// Read-only mode is switched on while the bin is counted.
    read_only_while_counting: Option<Arc<AtomicBool>>,
    /// Read-only mode is switched on while the browser or the screen is looked for, which then is not changed.
    read_only_while_looking: Option<Arc<AtomicBool>>,
    /// The browser that is named is not installed.
    no_named_browser: bool,
    /// Read-only mode is switched on while a picture is saved or moved to the bin, or copied as a file.
    read_only_while_writing: Option<Arc<AtomicBool>>,
    /// Esc is pressed while an app is started, which then does not start.
    launch_stopped: Option<Stops>,
    /// The saved workflows and their phrases, as the Electron app's files say them.
    workflows: Option<(String, String)>,
    /// The yes in the window of the system that asks before steps run.
    yes_in_window: bool,
    /// How long that window stays open before it is answered.
    window_open_ms: u64,
    /// The windows and monitors that can be arranged.
    desktop: Option<Desktop>,
    /// A window that Windows does not let be moved.
    refused_window: Option<u64>,
    /// The refused window moves, but not to the size it was sent.
    keeps_size: bool,
    /// Apps do not start.
    launch_fails: bool,
    /// The screen and its windows, as they are told while a picture is taken of it.
    on_screen: Option<(Area, Vec<ScreenWindow>)>,
    /// The folders that a file search looks in.
    files: Option<Files>,
    /// Looking for files is switched off while the files are looked at.
    switched_off_while_looking: bool,
    files_off: Cell<bool>,
    /// How long an app takes to start.
    launch_ms: u64,
    /// One more installed app, by this name.
    extra_app: Option<&'static str>,
    /// A workflow that is being recorded.
    recording: Mutex<Recorder>,
    /// The yes in the windows that ask before a recorded workflow is kept.
    keeps: bool,
    /// The recorded workflows that were kept.
    kept_workflows: RefCell<Vec<Value>>,
    /// The notch's clipboard history, where a test keeps one.
    clips: Option<Clips>,
    /// The AI agents' bubbles, where the notch watches them.
    agents: Option<Vec<Bubble>>,
    /// A window of the system that asks for a yes to an agent is open.
    agent_window: bool,
    notices: Option<RefCell<Center>>,
    shelf: Option<Arc<Shelf>>,
    /// Google Chrome is installed.
    chrome: bool,
}

impl Fake {
    fn note(&self, what: String) {
        self.log.borrow_mut().push(what);
    }

    fn press_esc(&self) {
        if let Some(stops) = &self.esc {
            stops.stop();
        }
    }

    fn lock_while_writing(&self) {
        if let Some(locked) = &self.read_only_while_writing {
            locked.store(true, Ordering::SeqCst);
        }
    }
}

impl Platform for Fake {
    fn user_files(&self) -> Files {
        if self.switched_off_while_looking {
            self.files_off.set(true);
        }
        self.files.clone().unwrap_or_default()
    }
    fn may_use_files(&self) -> bool {
        !self.files_off.get()
    }
    fn open_found(&self, path: &std::path::Path) -> bool {
        let name = path.file_name().unwrap().to_string_lossy();
        self.note(format!("open-found {name}"));
        true
    }
    fn reveal_found(&self, path: &std::path::Path) -> bool {
        let name = path.file_name().unwrap().to_string_lossy();
        self.note(format!("reveal-found {name}"));
        true
    }
    fn open_url(&self, url: &str) -> bool {
        self.note(format!("open {url}"));
        true
    }
    fn open_mail(&self, link: &str) -> bool {
        self.note(format!("mail {link}"));
        true
    }
    fn open_mail_draft(&self) -> bool {
        self.note("mail draft".into());
        true
    }
    fn saved_workflows(&self) -> Option<(String, String)> {
        self.workflows.clone()
    }
    fn recorder(&self) -> Option<&Mutex<Recorder>> {
        Some(&self.recording)
    }
    fn ask_to_keep(&self, question: &Question) -> bool {
        self.note(format!("ask {} {}", question.title, question.detail));
        self.keeps
    }
    fn keep_workflow(&self, workflow: &Value) -> Result<(String, bool), &'static str> {
        self.kept_workflows.borrow_mut().push(workflow.clone());
        Ok(("recorded-1".to_string(), false))
    }
    fn ask_to_run(&self, question: &str, steps: &str) -> bool {
        self.note(format!("ask {question} {steps}"));
        std::thread::sleep(std::time::Duration::from_millis(self.window_open_ms));
        self.yes_in_window
    }
    fn desktop(&self) -> Result<Desktop, SystemError> {
        Ok(self.desktop.clone().unwrap_or_default())
    }
    fn arrange_windows(&self, moves: &[Move]) -> Result<Arranged, SystemError> {
        for Move { id, target } in moves {
            self.note(format!("move {id} {target:?}"));
        }
        let fit = moves
            .iter()
            .filter(|m| Some(m.id) != self.refused_window)
            .count();
        Ok(Arranged {
            fit,
            // A refused window moves in part when it keeps a size of its own.
            changed: fit + usize::from(self.keeps_size),
        })
    }
    fn undo_arrange(&self) -> Result<usize, SystemError> {
        self.note("undo".into());
        Ok(1)
    }
    fn copy_file(&self, path: &str) -> bool {
        self.note(format!("copy file {path}"));
        self.lock_while_writing();
        !self.no_copy
    }
    fn open_with(&self, path: &str) -> bool {
        self.note(format!("open with {path}"));
        true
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
        self.note(format!("set_muted {muted}"));
        Ok(Volume { percent: 30, muted })
    }
    fn brightness(&self) -> Result<Option<u8>, SystemError> {
        Ok(None)
    }
    fn set_brightness(&self, percent: u8) -> Result<u8, SystemError> {
        if let Some(read_only) = &self.read_only_while_looking {
            read_only.store(true, Ordering::SeqCst);
            return Err(SystemError::new(
                ErrorKind::ReadOnly,
                "Read-only mode is on.",
            ));
        }
        self.note(format!("brightness {percent}"));
        Err(SystemError::new(ErrorKind::Unsupported, "no"))
    }
    fn has_browser(&self, browser: Browser) -> bool {
        self.chrome && browser == Browser::Chrome
    }
    fn warm_browser(&self, browser: Browser) {
        self.note(format!("warm {}", browser.title()));
    }
    fn open_in(&self, browser: Browser, url: &str) -> bool {
        if let Some(read_only) = &self.read_only_while_looking {
            read_only.store(true, Ordering::SeqCst);
            return false;
        }
        self.note(format!("open in {} {url}", browser.title()));
        !self.no_named_browser
    }
    fn battery(&self) -> Result<Battery, SystemError> {
        Ok(Battery {
            has_battery: true,
            percent: Some(62),
            charging: false,
            on_ac: false,
            minutes_remaining: Some(135),
        })
    }
    fn system_info(&self) -> Result<SystemInfo, SystemError> {
        Ok(SystemInfo {
            os: "Windows 11 Pro (build 26100)".into(),
            cpu_name: "Test CPU".into(),
            cores: 8,
            cpu_percent: 12.4,
            memory_total: 16 << 30,
            memory_used: 13 << 29,
            drive: "C:".into(),
            disk_total: 2 << 40,
            disk_free: 512 << 30,
            uptime_seconds: 3 * 86_400 + 4 * 3600 + 59,
        })
    }
    fn set_dark_mode(&self, dark: Option<bool>) -> Result<bool, SystemError> {
        self.note(format!("dark {dark:?}"));
        Ok(dark.unwrap_or(true))
    }
    fn lock(&self) -> Result<(), SystemError> {
        self.note("lock".into());
        Ok(())
    }
    fn open_windows(&self) -> Result<Vec<RunningProcess>, SystemError> {
        let window = |pid: u32, name: &str, title: &str| RunningProcess {
            pid,
            name: name.to_string(),
            title: title.to_string(),
        };
        Ok(vec![
            window(10, "chrome", "New Tab - Google Chrome"),
            window(20, "WINWORD", "Report - Word"),
        ])
    }
    /// Word does not close: it asks to save.
    fn close_windows(&self, programs: &[RunningProcess]) -> Result<Vec<u32>, SystemError> {
        self.press_esc();
        for program in programs {
            self.note(format!("close {}", program.name));
        }
        Ok(programs
            .iter()
            .filter(|program| program.name == "WINWORD")
            .map(|program| program.pid)
            .collect())
    }
    fn end_process(&self, program: &RunningProcess) -> Result<(), SystemError> {
        self.note(format!("end {}", program.name));
        self.press_esc();
        if let Some(confirms) = &self.cancel {
            assert_eq!(confirms.lock().unwrap().cancel(Some("c")), 1);
        }
        Ok(())
    }
    fn get_json(&self, url: &str, _: u64) -> Result<Value, FetchError> {
        let Some(word) = url.strip_prefix("https://api.dictionaryapi.dev/api/v2/entries/en/")
        else {
            return Err(FetchError::Network);
        };
        self.note(format!("define {word}"));
        match word {
            "serendipity" => Ok(json!([{
                "word": "serendipity",
                "phonetics": [{}, { "text": "/ˌsɛɹ.ən.ˈdɪp.ɪ.ti/" }],
                "meanings": [{ "partOfSpeech": "noun", "synonyms": ["chance"],
                    "definitions": [{ "definition": " Finding good things by chance. " }] }],
                "sourceUrls": ["file:///x", "https://en.wiktionary.org/wiki/serendipity"]
            }])),
            "zzqxv" => Err(FetchError::Status(404)),
            _ => Err(FetchError::Timeout),
        }
    }
    fn set_wallpaper(
        &self,
        png: &[u8],
        stamp: &str,
        allowed: &dyn Fn() -> bool,
    ) -> Result<(), SystemError> {
        if !allowed() {
            return Err(SystemError::new(ErrorKind::Failed, "Read-only mode is on"));
        }
        self.note(format!(
            "wallpaper {stamp} {}",
            png.last().copied().unwrap_or(0)
        ));
        Ok(())
    }
    fn save_picture_at(&self, path: &str, _: &[u8]) -> Result<(), SystemError> {
        self.note(format!("write {path}"));
        Ok(())
    }
    fn open_app_settings(&self, ticket: Ticket) -> bool {
        self.note("settings".into());
        assert!(!ticket.ended());
        true
    }
    fn open_circle(&self) -> bool {
        self.note("circle".into());
        true
    }
    fn open_circle_to_copy(&self) -> bool {
        self.note("circle to copy".into());
        true
    }
    fn clipboard_history(&self) -> Option<&Clips> {
        self.clips.as_ref()
    }
    fn notch_notifications(&self, act: &mut dyn FnMut(&mut Center)) -> bool {
        let Some(center) = &self.notices else {
            return false;
        };
        act(&mut center.borrow_mut());
        true
    }
    fn notch_shelf(&self) -> Option<Arc<Shelf>> {
        self.shelf.clone()
    }
    fn notch_open(&self, item: &NotchItem) -> bool {
        self.note(format!("open {item:?}"));
        true
    }
    fn notch_agents(&self) -> Option<Vec<Bubble>> {
        self.agents.clone()
    }
    fn notch_press(&self, choice: &str) -> bool {
        self.note(format!("press {choice}"));
        true
    }
    fn notch_confirming(&self) -> bool {
        self.agent_window
    }
    fn copy_again(&self, content: &Content) -> bool {
        if let Content::Text(text) = content {
            self.note(format!("copy again {text}"));
        }
        true
    }
    fn start_dictation(&self) -> bool {
        self.note("dictate".into());
        true
    }
    fn empty_bin(&self, go_on: &dyn Fn() -> bool) -> Result<(), SystemError> {
        if let Some(read_only) = &self.read_only_while_counting {
            read_only.store(true, Ordering::SeqCst);
        }
        if !go_on() {
            return Err(SystemError::new(ErrorKind::Failed, "Stopped."));
        }
        self.note("empty bin".into());
        Ok(())
    }
    fn power(&self, action: PowerAction) -> Result<(), SystemError> {
        self.note(format!("power {action:?}"));
        Ok(())
    }
    fn open_settings_page(&self, page: SettingsPage) -> Result<(), SystemError> {
        self.note(format!("settings {page:?}"));
        Ok(())
    }
    fn control_media(&self, action: MediaAction) -> Result<MediaOutcome, SystemError> {
        self.note(format!("media {action:?}"));
        Ok(MediaOutcome::Done)
    }
    fn close_noted(&self) -> Result<String, SystemError> {
        self.note("close noted".into());
        Ok("notepad".to_string())
    }
    fn activate(&self, program: &RunningProcess) -> Result<(), SystemError> {
        self.note(format!("activate {}", program.name));
        Ok(())
    }
    fn capture_screen(&self) -> Result<Picture, SystemError> {
        self.note("capture".into());
        self.press_esc();
        Ok(Picture {
            png: vec![1],
            width: 1920,
            height: 1080,
            shows: self.on_screen.as_ref().map(|(screen, _)| Shown {
                screen: *screen,
                target: None,
            }),
            asked: 0,
        })
    }
    fn visible_windows(&self) -> Option<Screen> {
        self.on_screen.as_ref().map(|(screen, windows)| Screen {
            monitor: *screen,
            work: *screen,
            windows: windows.clone(),
            front: None,
        })
    }
    fn black_out(&self, png: &[u8], boxes: &[Area]) -> Result<Vec<u8>, SystemError> {
        let boxes: Vec<String> = boxes
            .iter()
            .map(|a| format!("{},{} {}x{}", a.x, a.y, a.width, a.height))
            .collect();
        self.note(format!("black out {}", boxes.join(" ")));
        Ok(png.to_vec())
    }
    fn save_picture(&self, stem: &str, _png: &[u8]) -> Result<String, SystemError> {
        self.note(format!("save {stem}"));
        self.lock_while_writing();
        if let Some(stops) = &self.stuck {
            stops.stop();
        }
        Ok(format!("/pictures/{stem}.png"))
    }
    fn save_capture(&self, stem: &str, png: &[u8]) -> Result<String, SystemError> {
        self.studio_saves.set(self.studio_saves.get() + 1);
        self.save_picture(stem, png)
    }
    fn overwrite_picture(&self, path: &str, _png: &[u8]) -> Result<(), SystemError> {
        self.note(format!("overwrite {path}"));
        Ok(())
    }
    fn remove_picture(&self, path: &str) -> Result<(), SystemError> {
        self.note(format!("remove {path}"));
        match self.stuck {
            Some(_) => Err(SystemError::new(ErrorKind::Failed, "In use.")),
            None => Ok(()),
        }
    }
    fn notify(&self, title: &str, body: &str) {
        self.note(format!("notify {title}: {body}"));
    }
    fn copy_text(&self, text: &str) -> bool {
        self.note(format!("copy text {text}"));
        !self.no_copy
    }
    fn copy_image(&self, _png: &[u8]) -> Result<(), SystemError> {
        self.note("copy".into());
        match self.no_copy {
            true => Err(SystemError::new(ErrorKind::Failed, "In use.")),
            false => Ok(()),
        }
    }
    fn trash_picture(&self, path: &str) -> Result<(), SystemError> {
        self.note(format!("trash {path}"));
        self.press_esc();
        self.lock_while_writing();
        Ok(())
    }
    fn installed_apps(&self) -> Result<Vec<InstalledApp>, SystemError> {
        self.press_esc();
        let shortcut =
            |name: &str| InstalledApp::new(name, AppKind::Shortcut, format!("{name}.lnk"));
        let mut apps = [
            "Google Chrome",
            "Visual Studio 2022",
            "Visual Studio Installer",
        ]
        .map(shortcut)
        .to_vec();
        if self.browser_app {
            apps.push(shortcut("Browser"));
        }
        if let Some(name) = self.extra_app {
            apps.push(shortcut(name));
        }
        if self.long_named_apps {
            apps.push(shortcut("Review Suite Dashboard Enterprise Alpha"));
            apps.push(shortcut("Review Suite Dashboard Enterprise Beta"));
        }
        Ok(apps)
    }
    fn apps_unlisted(&self) -> Option<SystemError> {
        self.unlisted
            .then(|| SystemError::new(ErrorKind::Failed, "The Store apps could not be listed."))
    }
    fn launch_app(&self, app: &InstalledApp) -> Result<(), SystemError> {
        self.note(format!("launch {}", app.target));
        std::thread::sleep(std::time::Duration::from_millis(self.launch_ms));
        if self.launch_fails {
            return Err(SystemError::new(ErrorKind::Failed, "It did not start."));
        }
        if let Some(stops) = &self.launch_stopped {
            stops.stop();
            return Err(SystemError::new(ErrorKind::Failed, "Stopped."));
        }
        Ok(())
    }
}

fn ask(
    fake: &Fake,
    text: &str,
    command: Option<(&'static str, Value)>,
    heard: bool,
    read_only: bool,
) -> Outcome {
    let context = Context {
        now: NOW,
        zone: &Utc,
        heard,
        turns: &[],
    };
    let intent = command.map(|(id, slots)| Intent {
        id,
        score: 1.0,
        slots,
        input: normalize(text),
    });
    let general = json!({ "units": "metric", "weatherLocation": { "mode": "auto", "city": "" } });
    let weather = Mutex::new(WeatherCache::default());
    let run = Run {
        context: &context,
        zone_name: "UTC",
        read_only: &move || read_only,
        local_only: false,
        model_here: false,
        cover_captures: None,
        platform: fake,
        notch: &Value::Null,
        new_id: &|| "1".to_string(),
        general: &general,
        weather: &weather,
        timers: &Mutex::default(),
        notes: &Mutex::default(),
        confirms: &Mutex::default(),
        ticket: &Stops::default().request(),
        last_answer: None,
        recent: &Mutex::default(),
        conversation: 0,
        memory: &Mutex::default(),
        memory_on: false,
        arrange_on: false,
        tools: &Value::Null,
        focus: &Mutex::default(),
        routines: &Mutex::default(),
        files_on: false,
        files_denied: false,
        workspaces: &Mutex::default(),
        history: &Mutex::default(),
        private_now: &|| false,
        switch_on: &|_: &str| true,
        clipboard: &Mutex::default(),
        settings_now: &|| Value::Null,
        journal: &Mutex::default(),
    };
    answer(text, intent.as_ref(), &run)
}

fn said(outcome: &Outcome) -> &str {
    outcome.speech.as_deref().unwrap_or_default()
}

#[test]
fn the_time_in_a_named_place() {
    let fake = Fake::default();
    let tokyo = ask(
        &fake,
        "what time is it in tokyo",
        Some(("datetime", json!({ "focus": "time", "place": "tokyo" }))),
        false,
        false,
    );
    assert_eq!(tokyo.cards[0]["timeText"], "7:30 PM");
    assert_eq!(tokyo.cards[0]["zone"], "Asia/Tokyo");
    assert_eq!(tokyo.cards[0]["iso"], "2026-06-15T10:30:00.000Z");
    assert_eq!(said(&tokyo), "It's 7:30 PM in Tokyo.");

    let today = ask(
        &fake,
        "what's the date",
        Some(("datetime", json!({ "focus": "date" }))),
        false,
        false,
    );
    assert_eq!(said(&today), "Today is Monday, June 15, 2026.");

    let narnia = ask(
        &fake,
        "time in narnia",
        Some(("datetime", json!({ "focus": "time", "place": "narnia" }))),
        false,
        false,
    );
    assert_eq!(
        narnia.cards[0]["actions"][0]["url"],
        "https://www.bing.com/search?q=time%20in%20narnia"
    );
}

#[test]
fn volume_brightness_and_battery() {
    let fake = Fake::default();
    let down = ask(
        &fake,
        "volume down",
        Some((
            "volume",
            json!({ "action": "step", "direction": "down", "amount": 10 }),
        )),
        false,
        false,
    );
    assert_eq!(*fake.log.borrow(), ["adjust -10"]);
    assert_eq!(down.cards[0]["title"], "Volume 30%");
    assert_eq!(down.auto_close_ms, Some(2500));

    let dim = ask(
        &fake,
        "dim the screen",
        Some((
            "brightness",
            json!({ "action": "step", "direction": "down", "amount": 10 }),
        )),
        false,
        false,
    );
    assert_eq!(dim.cards[0]["title"], "Brightness can't be changed here");

    let battery = ask(
        &fake,
        "battery status",
        Some(("battery", json!({ "focus": "level" }))),
        false,
        false,
    );
    assert_eq!(
        said(&battery),
        "Your battery is at 62 percent, about 2 hours and 15 minutes left."
    );
}

#[test]
fn read_only_refuses_changes_and_answers_questions() {
    let fake = Fake::default();
    let set = ask(
        &fake,
        "set volume to 10",
        Some(("volume", json!({ "action": "set", "percent": 10 }))),
        false,
        true,
    );
    assert_eq!(set.cards[0]["title"], "Read-only mode is on");
    let search = ask(&fake, "something unknown", None, false, true);
    assert_eq!(search.cards[0]["title"], "Read-only mode is on");
    assert!(fake.log.borrow().is_empty());

    let read = ask(
        &fake,
        "what's the volume",
        Some(("volume", json!({ "action": "get" }))),
        false,
        true,
    );
    assert_eq!(read.cards[0]["title"], "Volume 40%");
}

#[derive(Clone, Copy)]
enum Meanwhile {
    /// Saving is switched off.
    Off,
    /// Saving is switched on: the private session ends.
    On,
    /// The history is cleared.
    Clear,
    /// The conversation is forgotten while the words are still being read: as the request begins.
    Forget,
}

/// A memory kept in the test.
struct Remembered(Mutex<Memory>);

impl Default for Remembered {
    fn default() -> Self {
        Self(Mutex::new(Memory::new(Box::new(Held::default()))))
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

/// What the app keeps between requests.
#[derive(Default)]
struct Kept {
    weather: Mutex<WeatherCache>,
    timers: Mutex<TimerBook>,
    notes: Mutex<NoteBook>,
    history: Mutex<HistoryBook>,
    /// "Save conversation history" switched off, or a private session.
    history_off: Cell<bool>,
    history_asks: Cell<u32>,
    /// What happens while the next request runs.
    meanwhile: Cell<Option<Meanwhile>>,
    turns: Mutex<Vec<Turn>>,
    last_answer: Mutex<Option<(u64, String)>>,
    recent: Mutex<Recent>,
    memory: Remembered,
    /// A private session is on.
    private: bool,
    /// A private session ends while the next request is answered.
    forgotten_during: Cell<bool>,
    confirms: Arc<Mutex<Confirmations>>,
    focus: Mutex<Focus>,
    routines: Mutex<Routines>,
    stops: Stops,
    ids: Cell<u32>,
    /// When the next request is asked, after `NOW`.
    at: Cell<i64>,
    /// Writes that fail: all of them, or only the first.
    full_disk: bool,
    held_once: Cell<bool>,
    /// Read-only mode is switched on right after the next request is let through.
    switched_on: Option<Cell<bool>>,
    /// A switch of Settings > Tools that was turned off after the request began.
    switched_off: Option<&'static str>,
}

/// The machine that answers a request or a button with what is kept.
fn with_machine<T>(
    fake: &Fake,
    kept: &Kept,
    ticket: &Ticket,
    read_only_now: &dyn Fn() -> bool,
    answer: impl FnOnce(&Machine) -> T,
) -> T {
    kept.history_asks.set(0);
    answer(&Machine {
        now: NOW + kept.at.get(),
        zone: &Utc,
        zone_name: "UTC",
        platform: fake,
        new_id: &|| {
            // The cards of an answer take their ids while it is made: the conversation is forgotten right then.
            if kept.forgotten_during.replace(false) {
                kept.recent.lock().unwrap().clear();
                kept.turns.lock().unwrap().clear();
                *kept.last_answer.lock().unwrap() = None;
                kept.confirms.lock().unwrap().cancel(None);
            }
            kept.ids.set(kept.ids.get() + 1);
            kept.ids.get().to_string()
        },
        weather: &kept.weather,
        timers: &kept.timers,
        notes: &kept.notes,
        history: &kept.history,
        keeps_history: &|| {
            // What the test set up happens as the request ends, at its second ask; forgetting, at its first.
            let ask = kept.history_asks.replace(kept.history_asks.get() + 1);
            if ask == 0 && matches!(kept.meanwhile.get(), Some(Meanwhile::Forget)) {
                kept.meanwhile.set(None);
                kept.recent.lock().unwrap().clear();
            }
            if ask == 1 {
                match kept.meanwhile.take() {
                    Some(Meanwhile::Off) => kept.history_off.set(true),
                    Some(Meanwhile::On) => kept.history_off.set(false),
                    Some(Meanwhile::Clear) => {
                        kept.history.lock().unwrap().clear();
                    }
                    Some(Meanwhile::Forget) | None => {}
                }
            }
            !kept.history_off.get()
        },
        turns: &kept.turns,
        last_answer: &kept.last_answer,
        recent: &kept.recent,
        memory: &kept.memory.0,
        private_now: &|| kept.private,
        save: &|| !kept.full_disk && !kept.held_once.replace(false),
        read_only_now,
        confirms: &kept.confirms,
        focus: &kept.focus,
        routines: &kept.routines,
        ticket,
        workspaces: &Mutex::default(),
        switch_on: &|name: &str| kept.switched_off != Some(name),
        clipboard: &Mutex::default(),
        settings_now: &|| Value::Null,
        journal: &Mutex::default(),
    })
}

/// What `assistant:submit` does with the bar's input and the settings of the moment.
fn send_from(fake: &Fake, kept: &Kept, source: &str, text: &str, settings: &Value) -> Value {
    let switched_on = || kept.switched_on.as_ref().is_some_and(|on| on.replace(true));
    with_machine(fake, kept, &kept.stops.request(), &switched_on, |machine| {
        submit(
            &json!({ "text": text, "source": source }),
            settings,
            machine,
        )
    })
    .unwrap()
}

fn send(fake: &Fake, kept: &Kept, text: &str, settings: &Value) -> Value {
    send_from(fake, kept, "text", text, settings)
}

/// What `assistant:confirm` does.
fn yes(fake: &Fake, kept: &Kept, id: &str, read_only: bool) -> Value {
    with_machine(
        fake,
        kept,
        &kept.stops.confirmed(),
        &|| read_only,
        |machine| confirm(id, machine),
    )
}

/// What the app does when a countdown ends.
fn count_out(fake: &Fake, kept: &Kept, id: &str, read_only: bool) -> Value {
    with_machine(
        fake,
        kept,
        &kept.stops.confirmed(),
        &|| read_only,
        |machine| counted_down(id, machine),
    )
}

/// Asks for a shutdown and presses its button: the countdown's answer.
fn shut_down(fake: &Fake, kept: &Kept) -> (String, Value) {
    let asked = send(fake, kept, "shut down", &json!({}));
    let card = &asked["cards"][0];
    assert_eq!(card["title"], "Shut down this PC?", "{asked}");
    assert_eq!(card["countdownSeconds"], 10);
    let id = card["confirmId"].as_str().unwrap().to_string();
    let counting = yes(fake, kept, &id, false);
    assert_eq!(counting["status"], "countdown", "{counting}");
    (id, counting)
}

#[test]
fn help_lists_only_what_this_app_does() {
    let fake = Fake::default();
    let help = send(&fake, &Kept::default(), "what can you do", &json!({}));
    let groups = help["cards"][0]["groups"].as_array().unwrap();
    let examples: Vec<&str> = groups
        .iter()
        .flat_map(|group| group["commands"].as_array().unwrap())
        .flat_map(|command| command["examples"].as_array().unwrap())
        .filter_map(Value::as_str)
        .collect();
    assert!(examples.len() > 40, "{help}");
    for example in examples {
        let answer = send(&Fake::default(), &Kept::default(), example, &json!({}));
        let title = &answer["cards"][0]["title"];
        assert_ne!(title, "Not in this version yet", "{example}");
    }
}

#[test]
fn circle_to_search_opens_the_overlay_and_closes_the_bar() {
    let fake = Fake::default();
    let answer = send(&fake, &Kept::default(), "circle to search", &json!({}));
    assert_eq!(answer["closeNow"], true, "{answer}");
    assert_eq!(*fake.log.borrow(), ["circle"]);
}

#[test]
fn copy_text_from_the_screen_opens_circle_to_search_to_copy() {
    for said in [
        "copy text from screen",
        "screen se text copy karo",
        "स्क्रीन से टेक्स्ट कॉपी करो",
    ] {
        let fake = Fake::default();
        let answer = send(&fake, &Kept::default(), said, &json!({}));
        assert_eq!(answer["closeNow"], true, "{said}: {answer}");
        assert_eq!(*fake.log.borrow(), ["circle to copy"], "{said}");
    }
}

#[test]
fn the_clipboard_history_is_listed_copied_again_searched_and_cleared() {
    let clips = Clips::new(|| Keeping::On);
    for copied in ["alpha invoice", "beta"] {
        clips.keep(Content::Text(copied.into()), NOW);
    }
    let fake = Fake {
        clips: Some(clips),
        ..Fake::default()
    };
    let kept = Kept::default();
    let list = send(&fake, &kept, "clipboard history", &json!({}));
    assert_eq!(list["cards"][1]["sensitive"], true, "{list}");
    let rows = list["cards"][1]["markdown"].as_str().unwrap();
    assert!(
        rows.starts_with("1. `beta`") && rows.contains("2. `alpha invoice`"),
        "{rows}"
    );
    send(&fake, &kept, "copy clipboard item 2", &json!({}));
    assert_eq!(*fake.log.borrow(), ["copy again alpha invoice"]);

    let found = send(
        &fake,
        &kept,
        "find invoice in my clipboard history",
        &json!({}),
    );
    let rows = found["cards"][1]["markdown"].as_str().unwrap();
    assert!(!rows.contains("beta"), "{found}");
    // Item 1 of the search.
    send(&fake, &kept, "delete clipboard item 1", &json!({}));
    let entries = fake.clips.as_ref().unwrap().entries();
    let left: Vec<&str> = entries.iter().map(|entry| &*entry.preview).collect();
    assert_eq!(left, ["beta"]);

    // Nothing that was copied is kept for a follow-up or saved, and no model off this PC is given these exchanges.
    let exchanges = kept.recent.lock().unwrap().exchanges();
    assert!(
        exchanges
            .iter()
            .all(|e| e.keeps_here && !e.answered.contains("alpha")),
        "{exchanges:?}"
    );
    assert!(!kept.history.lock().unwrap().dump().contains("alpha"));

    // Asked first; forgetting is allowed in read-only mode.
    let asked = send(&fake, &kept, "clear my clipboard history", &json!({}));
    let id = asked["cards"][0]["confirmId"].as_str().unwrap();
    assert_eq!(fake.clips.as_ref().unwrap().entries().len(), 1);
    let done = yes(&fake, &kept, id, true);
    assert_eq!(done["status"], "executed", "{done}");
    assert!(fake.clips.as_ref().unwrap().entries().is_empty());
}

#[test]
fn a_spoken_yes_presses_nothing_while_the_window_of_another_yes_is_open() {
    let choice = |id: &str, kind| Choice {
        id: id.into(),
        label: String::new(),
        kind,
    };
    let codex = Bubble {
        id: "cli:codex".into(),
        name: "Codex".into(),
        logo: "codex",
        state: State::Waiting,
        title: "Codex".into(),
        detail: String::new(),
        seconds: 0,
        took: None,
        quiet: false,
        question: Some(agents::Question {
            id: "codex".into(),
            kind: request::Kind::Command,
            title: "Codex wants to run".into(),
            detail: String::new(),
            body: "cargo test".into(),
            footnote: String::new(),
            choices: vec![
                choice("yes", ChoiceKind::Allow),
                choice("no", ChoiceKind::Deny),
            ],
        }),
    };
    let fake = Fake {
        agents: Some(vec![codex]),
        agent_window: true,
        ..Fake::default()
    };
    let refused = send(&fake, &Kept::default(), "allow codex", &json!({}));
    assert_eq!(
        refused["cards"][0]["title"], "Answer the open window first",
        "{refused}"
    );
    assert!(fake.log.borrow().is_empty());
    // A no needs no window.
    send(&fake, &Kept::default(), "deny codex", &json!({}));
    assert_eq!(*fake.log.borrow(), ["press no"]);
}

#[test]
fn what_the_notch_shows_is_opened_or_removed_by_voice() {
    // Newest first: Slack (3), WhatsApp (2), Slack (1).
    let mut center = Center::new(std::time::SystemTime::UNIX_EPOCH);
    let toast = |id: u64, app: &str| Toast {
        id,
        arrived: (11_644_473_600_000 + NOW + id as i64 * 1000) * 10_000,
        app_id: app.into(),
        app_name: Some(app.into()),
        payload: "<toast><visual><binding><text>hello</text></binding></visual></toast>".into(),
        silent: false,
    };
    center.update(&[toast(1, "Slack"), toast(2, "WhatsApp"), toast(3, "Slack")]);
    let root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("voice-shelf-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let files = ["a.txt", "b.txt"].map(|name| root.join(name));
    for file in &files {
        std::fs::write(file, "x").unwrap();
    }
    let shelf = Arc::new(Shelf::open(
        root.join("shelf.json"),
        root.join("copies"),
        root.join("temporary"),
    ));
    shelf.clear();
    shelf.drop_files(&files);
    let ids: Vec<u64> = shelf.items().iter().map(|item| item.id).collect();
    let agent = |logo: &'static str, state| Bubble {
        id: format!("cli:{logo}"),
        name: logo.into(),
        logo,
        state,
        title: logo.into(),
        detail: String::new(),
        seconds: 0,
        took: None,
        quiet: false,
        question: None,
    };
    let fake = Fake {
        notices: Some(RefCell::new(center)),
        shelf: Some(shelf.clone()),
        agents: Some(vec![
            agent("claude", State::Working),
            agent("codex", State::Waiting),
        ]),
        ..Fake::default()
    };
    let kept = Kept::default();
    let title = |said: &str| {
        let answer = send(&fake, &kept, said, &json!({}));
        answer["cards"][0]["title"].as_str().unwrap().to_string()
    };
    let opened = || std::mem::take(&mut *fake.log.borrow_mut());

    title("open the second notification");
    title("open the slack notification");
    assert_eq!(opened(), ["open Notification(2)", "open Notification(3)"]);
    assert_eq!(
        title("dismiss the whatsapp notification"),
        "Dismissed 1 notification"
    );
    assert_eq!(
        title("clear the slack notifications"),
        "Dismissed 2 notifications"
    );
    assert_eq!(
        title("open the first notification"),
        "That notification is not there"
    );

    title("open the second file on my shelf");
    // Newest first, and the later of one drop is newer: the first is b.txt.
    title("remove the first file from the shelf");
    assert_eq!(opened(), [format!("open Shelf({})", ids[1])]);
    let names: Vec<String> = shelf.items().into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["a.txt"]);
    assert_eq!(
        title("open file 3 on the shelf"),
        "That file is not on the shelf"
    );

    title("show me claude code's window");
    title("go to the agent's window");
    assert_eq!(
        opened(),
        ["open Agent(\"cli:claude\")", "open Agent(\"cli:codex\")"]
    );
}

#[test]
fn a_spoken_search_opens_google_in_chrome_when_it_is_installed() {
    let spoken = |chrome: bool, said: &str| {
        let fake = Fake {
            chrome,
            ..Fake::default()
        };
        send_from(&fake, &Kept::default(), "voice", said, &json!({}));
        fake.log.take()
    };
    assert_eq!(
        spoken(true, "search for banana bread"),
        ["open in Chrome https://www.google.com/search?q=banana%20bread"]
    );
    assert_eq!(
        spoken(false, "search for banana bread"),
        ["open https://www.google.com/search?q=banana%20bread"]
    );
    // Hinglish, and Bing and another browser when he names them.
    assert_eq!(
        spoken(true, "banana bread search karo"),
        ["open in Chrome https://www.google.com/search?q=banana%20bread"]
    );
    assert_eq!(
        spoken(true, "search bing for cats"),
        ["open in Chrome https://www.bing.com/search?q=cats"]
    );
    // "plumbing" does not ask for Bing.
    assert_eq!(
        spoken(true, "search for plumbing courses"),
        ["open in Chrome https://www.google.com/search?q=plumbing%20courses"]
    );
    assert_eq!(
        spoken(true, "search for cats in brave"),
        ["open in Brave https://www.google.com/search?q=cats"]
    );

    // The browser is started as soon as the words read as a search.
    let fake = Fake {
        chrome: true,
        ..Fake::default()
    };
    let words = to_prepare("search for banana", NOW, &Utc);
    assert_eq!(words.map(|intent| intent.id), Some("web-search"));
    with_machine(
        &fake,
        &Kept::default(),
        &Stops::default().confirmed(),
        &|| false,
        |machine| prepare("search for banana", &json!({}), machine),
    );
    assert_eq!(*fake.log.borrow(), ["warm Chrome"]);
}

#[test]
fn a_private_session_shows_nothing_of_the_clipboard_history() {
    let clips = Clips::new(|| Keeping::Private);
    let fake = Fake {
        clips: Some(clips),
        ..Fake::default()
    };
    let paused = send(&fake, &Kept::default(), "clipboard history", &json!({}));
    let title = &paused["cards"][0]["title"];
    assert_eq!(title, "The clipboard history is paused", "{paused}");
}

#[test]
fn asked_what_it_is_doing_it_says_that_nothing_runs() {
    let said = send(
        &Fake::default(),
        &Kept::default(),
        "what are you doing",
        &json!({}),
    );
    assert_eq!(said["speech"], "Nothing is running.");
    assert_eq!(said["cards"][0]["title"], "Nothing is running.");
}

#[test]
fn requests_are_saved_with_what_the_answer_said_unless_saving_is_off() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "what is 6 times 7", &json!({}));
    kept.history_off.set(true);
    send(&fake, &kept, "what is 1 plus 1", &json!({}));
    kept.history_off.set(false);
    send(&fake, &kept, "lock my pc", &json!({}));
    let (rows, total) = kept.history.lock().unwrap().list(None, None);
    assert_eq!(total, 2, "{rows:?}");
    assert_eq!(rows[0]["text"], "lock my pc");
    assert_eq!(rows[1]["text"], "what is 6 times 7");
    assert_eq!(rows[1]["commandId"], "calculate");
    assert!(
        rows[1]["summary"].as_str().unwrap().contains("42"),
        "{rows:?}"
    );

    // Switched off or on, or cleared, while the request ran: it is not kept.
    for meanwhile in [Meanwhile::Off, Meanwhile::On, Meanwhile::Clear] {
        kept.history_off.set(matches!(meanwhile, Meanwhile::On));
        kept.meanwhile.set(Some(meanwhile));
        send(&fake, &kept, "what is 2 plus 2", &json!({}));
        let (rows, _) = kept.history.lock().unwrap().list(Some("2 plus 2"), None);
        assert!(rows.is_empty(), "{rows:?}");
    }
}

#[test]
fn a_deleted_row_takes_its_turn_and_its_answer_with_it() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "what is 6 times 7", &json!({}));
    let row = kept.history.lock().unwrap().list(None, None).0[0]["id"].clone();
    let (count, requests) = kept
        .history
        .lock()
        .unwrap()
        .remove(&[row.as_str().unwrap()])
        .unwrap();
    assert_eq!(count, 1);
    forget(&kept.turns, &kept.last_answer, &kept.recent, &requests);
    assert!(kept.turns.lock().unwrap().is_empty());
    assert!(kept.recent.lock().unwrap().exchanges().is_empty());
    let copied = send(&fake, &kept, "copy that", &json!({}));
    assert_eq!(copied["cards"][0]["title"], "Nothing to copy yet");
}

#[test]
fn words_to_remember_are_never_searched_or_kept_in_the_history() {
    let on = json!({ "memory": { "enabled": true } });
    for (words, source) in [
        ("hey beekeeper remember that my PIN is 1234", "text"),
        ("hey beekeeper remember that I prefer tea", "text"),
        ("mute and remember that I prefer tea", "text"),
        ("beekeeper remember that I prefer tea", "voice"),
        ("ok, could u remember my password is hunter22", "text"),
        (
            "play jazz then remember that the safe code is 9911",
            "voice",
        ),
        ("do you remember that movie", "text"),
    ] {
        let fake = Fake::default();
        let kept = Kept::default();
        let answer = send_from(&fake, &kept, source, words, &on);
        assert!(
            fake.log.borrow().is_empty(),
            "{words}: {:?}",
            fake.log.borrow()
        );
        assert!(
            !answer.to_string().contains("bing.com"),
            "{words}: {answer}"
        );
        assert!(
            kept.history.lock().unwrap().list(None, None).0.is_empty(),
            "{words}"
        );
        assert!(
            kept.recent.lock().unwrap().exchanges().is_empty(),
            "{words}"
        );
    }
    // A note keeps its words, "remember" and all, and a question about remembering is still asked of the web.
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "note remember that the gate sticks", &on);
    let notes = send(&fake, &kept, "show my notes", &on);
    assert!(notes.to_string().contains("gate sticks"), "{notes}");
    send(&fake, &kept, "how to remember names", &on);
    assert!(
        fake.log
            .borrow()
            .iter()
            .any(|line| line.contains("bing.com"))
    );
}

#[test]
fn my_browser_is_the_one_that_was_said() {
    let fake = Fake {
        browser_app: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let on = json!({ "memory": { "enabled": true } });
    let unknown = send(&fake, &kept, "open my browser", &on);
    assert_eq!(
        unknown["cards"][0]["title"],
        "I do not know your browser yet"
    );
    send(&fake, &kept, "remember that my browser is Chrome", &on);
    fake.log.borrow_mut().clear();
    let opened = send(&fake, &kept, "open my browser", &on);
    assert_eq!(
        opened["cards"][0]["title"], "Opening Google Chrome",
        "{opened}"
    );
    assert_eq!(opened["speech"], "Opening your browser.");
    assert!(
        fake.log
            .borrow()
            .iter()
            .any(|line| line.contains("Google Chrome")),
        "{:?}",
        fake.log.borrow()
    );
    // Off: nothing of the memory is read.
    let off = send(&fake, &kept, "open my browser", &json!({}));
    assert_eq!(off["cards"][0]["title"], "I do not know your browser yet");
}

#[test]
fn in_my_browser_is_the_remembered_one_and_it_is_never_said() {
    let fake = Fake {
        browser_app: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let on = json!({ "memory": { "enabled": true } });
    let unknown = send(&fake, &kept, "search for cats in my browser", &on);
    assert_eq!(
        unknown["cards"][0]["title"], "Nothing was opened",
        "{unknown}"
    );
    assert!(fake.log.borrow().is_empty());
    send(&fake, &kept, "remember that my browser is Edge", &on);
    fake.log.borrow_mut().clear();
    let searched = send(&fake, &kept, "search for cats in my browser", &on);
    let site = send(&fake, &kept, "open youtube in my browser", &on);
    let log = fake.log.take();
    assert_eq!(
        log[0], "open in Edge https://www.bing.com/search?q=cats",
        "{log:?}"
    );
    assert!(
        log[1].starts_with("open in Edge https://www.youtube.com"),
        "{log:?}"
    );
    for answer in [&searched, &site] {
        let said = answer["speech"].as_str().unwrap();
        assert!(!said.contains("Edge"), "{answer}");
    }
    // Their cards name it, so neither goes to a model off this PC.
    let exchanges = kept.recent.lock().unwrap().exchanges();
    assert!(
        exchanges[exchanges.len() - 2..]
            .iter()
            .all(|exchange| exchange.keeps_here),
        "{exchanges:?}"
    );

    let broken = Fake {
        launch_fails: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    send(&broken, &kept, "remember that my browser is Chrome", &on);
    let failed = send(&broken, &kept, "open my browser", &on);
    assert_eq!(
        failed["speech"], "Sorry, I couldn't open your browser.",
        "{failed}"
    );
    assert!(kept.recent.lock().unwrap().exchanges()[0].keeps_here);
}

#[test]
fn what_is_said_to_the_memory_goes_nowhere_else() {
    let fake = Fake::default();
    let kept = Kept::default();
    let on = json!({ "memory": { "enabled": true } });
    let saved = send(&fake, &kept, "remember that I park on level B2", &on);
    assert_eq!(saved["cards"][0]["title"], "Remembered", "{saved}");
    let shown = send(&fake, &kept, "what do you remember", &on);
    assert!(
        shown["cards"][0]["markdown"]
            .as_str()
            .unwrap()
            .contains("I park on level B2"),
        "{shown}"
    );
    assert!(kept.turns.lock().unwrap().is_empty());
    assert!(kept.recent.lock().unwrap().exchanges().is_empty());
    assert!(kept.history.lock().unwrap().list(None, None).0.is_empty());
    // "forget that" is about the list of one; it is also "stop", which a question that waits gets first.
    let forgot = send(&fake, &kept, "forget that", &on);
    assert_eq!(forgot["cards"][0]["title"], "Forgotten", "{forgot}");
    send(&fake, &kept, "remember that the kettle is blue", &on);
    let asked = send(&fake, &kept, "shut down", &on);
    let id = asked["cards"][0]["confirmId"].as_str().unwrap();
    send(&fake, &kept, "forget that", &on);
    assert_eq!(yes(&fake, &kept, id, false)["status"], "unknown");
    let still = send(&fake, &kept, "what do you remember", &on);
    assert!(still.to_string().contains("kettle"), "{still}");
    // Off: nothing is kept or shown.
    let off = send(&fake, &kept, "remember that tea is at five", &json!({}));
    assert_eq!(off["cards"][0]["title"], "Memory is off");

    // Ended while it waited for the memory (Esc, or a newer request): nothing is forgotten.
    let ticket = kept.stops.request();
    kept.stops.stop();
    let words = json!({ "text": "forget number 1", "source": "text" });
    let late = with_machine(&fake, &kept, &ticket, &|| false, |machine| {
        submit(&words, &on, machine)
    })
    .unwrap();
    assert_eq!(late["cards"], json!([]), "{late}");
    let still = send(&fake, &kept, "what do you remember", &on);
    assert!(still.to_string().contains("kettle"), "{still}");
}

#[test]
fn a_conversation_forgotten_while_a_request_is_read_keeps_none_of_it() {
    let fake = Fake::default();
    let kept = Kept::default();
    kept.meanwhile.set(Some(Meanwhile::Forget));
    send(&fake, &kept, "search for lofi", &json!({}));
    assert!(kept.recent.lock().unwrap().exchanges().is_empty());
    assert!(kept.turns.lock().unwrap().is_empty());
    assert!(kept.last_answer.lock().unwrap().is_none());
}

#[test]
fn a_request_holds_one_lock_at_a_time() {
    let fake = Fake::default();
    let kept = Kept::default();
    // A button reaches what a request runs with, without having taken `recent` first as a request does.
    let asked = send(&fake, &kept, "empty the recycle bin", &json!({}));
    let id = asked["cards"][0]["confirmId"].as_str().unwrap().to_string();
    let (recent, last_answer) = (&kept.recent, &kept.last_answer);
    let (held, locked) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        // Holds `recent`, as the end of another request does, and then wants `last_answer`: that must be free.
        let other = scope.spawn(move || {
            let _recent = recent.lock().unwrap();
            held.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            last_answer.try_lock().is_ok()
        });
        locked.recv().unwrap();
        yes(&fake, &kept, &id, false);
        assert!(other.join().unwrap(), "both locks were held at once");
    });
}

#[test]
fn a_history_cleared_while_a_request_is_read_stays_cleared() {
    let fake = Fake::default();
    let kept = Kept::default();
    let first = Cell::new(true);
    with_machine(&fake, &kept, &kept.stops.request(), &|| false, |machine| {
        // Cleared as the request first asks whether it is kept, before anything is read.
        let keeps = || {
            if first.replace(false) {
                kept.history.lock().unwrap().clear();
                kept.recent.lock().unwrap().clear();
            }
            true
        };
        let machine = Machine {
            keeps_history: &keeps,
            ..*machine
        };
        submit(
            &json!({ "text": "calculate 9 plus 9", "source": "text" }),
            &json!({}),
            &machine,
        )
        .unwrap();
    });
    assert!(kept.history.lock().unwrap().list(None, None).0.is_empty());
    assert!(kept.turns.lock().unwrap().is_empty());
}

#[test]
fn a_repeated_yes_starts_no_second_wait_for_a_countdown() {
    let fake = Fake::default();
    let kept = Kept::default();
    let (id, _) = shut_down(&fake, &kept);
    assert_eq!(yes(&fake, &kept, &id, false)["status"], "countdown");
    let mut confirms = kept.confirms.lock().unwrap();
    assert!(confirms.claim_countdown(&id).is_some());
    assert!(confirms.claim_countdown(&id).is_none());
}

#[test]
fn a_cancel_after_a_second_yes_stops_the_countdown_that_is_waited_out() {
    // The button pressed twice, and the second press is the one that waits.
    let fake = Fake::default();
    let kept = Kept::default();
    let (id, _) = shut_down(&fake, &kept);
    assert_eq!(yes(&fake, &kept, &id, false)["status"], "countdown");
    let waiting = kept.confirms.lock().unwrap().claim_countdown(&id).unwrap();
    // Cancelled once the countdown is over, at the last look before the PC would be shut down.
    let cancel = || {
        if let Ok(mut confirms) = kept.confirms.try_lock() {
            confirms.cancel(Some(&id));
        }
        false
    };
    let answer = with_machine(&fake, &kept, &waiting, &cancel, |machine| {
        counted_down(&id, machine)
    });
    assert_eq!(answer["title"], "Stopped", "{answer}");
    assert!(
        !fake.log.take().iter().any(|line| line.starts_with("power")),
        "the PC was shut down"
    );
}

#[test]
fn a_search_first_request_and_a_replay_lose_none_of_their_commands() {
    let fake = Fake::default();
    let kept = Kept::default();
    let found = "open https://www.bing.com/search?q=cats";
    send(
        &fake,
        &kept,
        "search for cats and mute and lock my pc",
        &json!({}),
    );
    assert_eq!(fake.log.take(), [found, "set_muted true", "lock"]);
    send(
        &fake,
        &kept,
        "search for cats and set a timer for 5 minutes and mute",
        &json!({}),
    );
    assert_eq!(fake.log.take(), [found, "set_muted true"]);
    assert_eq!(kept.timers.lock().unwrap().list(NOW).len(), 1);
    // One question stays one question.
    send(
        &fake,
        &kept,
        "search for how to mute and lock my pc",
        &json!({}),
    );
    assert_eq!(fake.log.take().len(), 1);
    // "Run again" replays both commands, a search and what follows it too.
    send_from(&fake, &kept, "chip", "mute and lock my pc", &json!({}));
    assert_eq!(fake.log.take(), ["set_muted true", "lock"]);
    let again = "search for cats and mute and lock my pc";
    send_from(&fake, &kept, "chip", again, &json!({}));
    assert_eq!(fake.log.take(), [found, "set_muted true", "lock"]);
    // A quoted term leaves the commands after it, and stays one search whatever words it holds.
    for (said, searched, done) in [
        ("search for \"cats\" and mute and lock my pc", "cats", 3),
        (
            "search for \"mute and lock my pc\" and mute",
            "mute%20and%20lock",
            2,
        ),
    ] {
        send(&fake, &kept, said, &json!({}));
        let log = fake.log.take();
        assert_eq!(log.len(), done, "{said}: {log:?}");
        assert!(log[0].contains(searched), "{said}: {log:?}");
        assert_eq!(log[1], "set_muted true", "{said}: {log:?}");
    }
    // A button's own search, never asked before, only searches, however often it is pressed.
    for _ in 0..2 {
        let button = "search for dogs and mute and lock my pc";
        send_from(&fake, &kept, "chip", button, &json!({}));
        let done = fake.log.take();
        assert_eq!(done.len(), 1, "{done:?}");
        assert!(done[0].contains("dogs%20and%20mute"), "{done:?}");
    }
}

#[test]
fn a_stop_among_commands_drops_what_was_asked() {
    let fake = Fake::default();
    let kept = Kept::default();
    let answer = send(&fake, &kept, "set a timer and stop", &json!({}));
    assert_eq!(answer["closeNow"], true, "{answer}");
    send(&fake, &kept, "5 minutes", &json!({}));
    assert!(kept.timers.lock().unwrap().list(NOW).is_empty(), "{answer}");
}

#[test]
fn several_commands_in_one_request_are_done_in_turn() {
    let fake = Fake::default();
    let kept = Kept::default();
    let both = send(&fake, &kept, "mute and lock my pc", &json!({}));
    assert_eq!(*fake.log.borrow(), ["set_muted true", "lock"], "{both}");
    assert_eq!(both["cards"].as_array().unwrap().len(), 2, "{both}");
    // A note keeps its "and", and a part that is no command leaves the request as it was.
    fake.log.borrow_mut().clear();
    send(&fake, &kept, "note buy milk and eggs", &json!({}));
    let notes = send(&fake, &kept, "show my notes", &json!({}));
    assert!(notes.to_string().contains("buy milk and eggs"), "{notes}");
    send(&fake, &kept, "mute and fold the laundry", &json!({}));
    assert!(!fake.log.borrow().contains(&"set_muted true".to_string()));
}

#[test]
fn no_command_of_a_request_is_lost_or_answered_for_another() {
    let fake = Fake::default();
    let kept = Kept::default();
    let timers = || kept.timers.lock().unwrap().list(NOW).len();
    // A timer reads only its own part; a note keeps all of its words.
    send(
        &fake,
        &kept,
        "set a timer for 5 minutes and mute",
        &json!({}),
    );
    assert_eq!(timers(), 1);
    assert_eq!(*fake.log.borrow(), ["set_muted true"]);
    fake.log.borrow_mut().clear();
    send(&fake, &kept, "note call mom and lock my pc", &json!({}));
    assert!(!fake.log.borrow().contains(&"lock".to_string()));
    // An app that is installed but has no alias is one of two commands.
    send(
        &fake,
        &kept,
        "open Visual Studio Installer and mute",
        &json!({}),
    );
    assert_eq!(
        *fake.log.borrow(),
        ["launch Visual Studio Installer.lnk", "set_muted true"]
    );
    // A question of an earlier step stays the one that the next words answer.
    send(
        &fake,
        &kept,
        "mute and set a timer and what time is it",
        &json!({}),
    );
    send(&fake, &kept, "7 minutes", &json!({}));
    assert_eq!(timers(), 2);
    // "copy that" means what the step before answered, and after the request what its last step did.
    fake.log.borrow_mut().clear();
    send(&fake, &kept, "calculate 1 plus 1", &json!({}));
    send(&fake, &kept, "calculate 2 plus 2 and copy that", &json!({}));
    send(
        &fake,
        &kept,
        "calculate 2 plus 2 and calculate 3 plus 3",
        &json!({}),
    );
    send(&fake, &kept, "copy that", &json!({}));
    let copied: Vec<String> = fake
        .log
        .borrow()
        .iter()
        .filter(|entry| entry.starts_with("copy text"))
        .cloned()
        .collect();
    assert_eq!(copied, ["copy text 4", "copy text 6"]);
}

/// "Open in browser" on a card of a request that named a browser opens that one again.
#[test]
fn a_result_card_keeps_the_browser_that_was_named() {
    for (words, browser) in [
        ("search for cats in firefox", "firefox"),
        ("play lofi on youtube in brave", "brave"),
        ("open github.com in edge", "edge"),
    ] {
        let fake = Fake::default();
        let answer = send(&fake, &Kept::default(), words, &json!({}));
        assert_eq!(answer["cards"][0]["openIn"], browser, "{words}: {answer}");
    }
    let answer = send(
        &Fake::default(),
        &Kept::default(),
        "search for cats",
        &json!({}),
    );
    assert!(answer["cards"][0].get("openIn").is_none(), "{answer}");
    // A browser that did not open is not tried again by the button.
    let fake = Fake {
        no_named_browser: true,
        ..Fake::default()
    };
    let words = "search for cats in firefox";
    let answer = send(&fake, &Kept::default(), words, &json!({}));
    assert!(answer["cards"][0].get("openIn").is_none(), "{answer}");
}

#[test]
fn a_shared_verb_hindi_request_opens_each_thing() {
    let both = ["open https://www.youtube.com/", "open https://github.com/"];
    for (words, opened) in [
        ("youtube aur github.com kholo", both),
        ("youtube kholo aur github.com chalao", both),
        (
            "brave mein youtube aur github.com kholo",
            [
                "open in Brave https://www.youtube.com/",
                "open in Brave https://github.com/",
            ],
        ),
    ] {
        let fake = Fake::default();
        let answer = send(&fake, &Kept::default(), words, &json!({}));
        assert_eq!(*fake.log.borrow(), opened, "{words}: {answer}");
    }
}

#[test]
fn hindi_and_hinglish_requests_of_several_steps_and_follow_ups_are_done() {
    for words in [
        "awaaz band karo aur pc lock karo",
        "pehle mute karo phir lock karo",
        "म्यूट करो और लॉक करो",
    ] {
        let fake = Fake::default();
        send(&fake, &Kept::default(), words, &json!({}));
        assert_eq!(*fake.log.borrow(), ["set_muted true", "lock"], "{words}");
    }
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "search for lofi beats", &json!({}));
    send(&fake, &kept, "isko brave mein kholo", &json!({}));
    send(&fake, &kept, "volume kam karo", &json!({}));
    send(&fake, &kept, "thoda aur", &json!({}));
    assert_eq!(
        fake.log.borrow()[1..],
        [
            "open in Brave https://www.bing.com/search?q=lofi%20beats",
            "adjust -10",
            "adjust -10"
        ]
    );
}

/// The fast path on natural follow-ups and requests of several steps, in English, Hindi and Hinglish (the owner's item 3):
/// every one does what was meant. Prints how many and how long each took (`--release --nocapture` for real times).
#[test]
fn natural_follow_ups_and_several_steps_do_what_was_meant() {
    type Case = (
        &'static [&'static str],
        &'static str,
        &'static [&'static str],
    );
    // As the app does at start.
    beekeeper_core::commands::warm_up();
    let cases: &[Case] = &[
        (&[], "mute and lock my pc", &["set_muted true", "lock"]),
        (
            &[],
            "turn up the volume, then open visual studio installer",
            &["adjust 10", "launch Visual Studio Installer"],
        ),
        (
            &[],
            "close chrome then mute",
            &["close chrome", "set_muted true"],
        ),
        (
            &[],
            "set volume to 20 and set brightness to 50",
            &["set 20", "brightness 50"],
        ),
        (
            &[],
            "take a screenshot and copy it",
            &["capture", "save Screenshot", "copy text"],
        ),
        (
            &[],
            "open google chrome and take a screenshot",
            &["launch Google Chrome", "capture", "save Screenshot"],
        ),
        (
            &[],
            "pause the music and lock my pc",
            &["media Pause", "lock"],
        ),
        (&[], "what time is it and mute", &["set_muted true"]),
        (
            &[],
            "mute, then dark mode on",
            &["set_muted true", "dark Some(true)"],
        ),
        (
            &[],
            "awaaz band karo aur pc lock karo",
            &["set_muted true", "lock"],
        ),
        (
            &[],
            "pehle mute karo phir lock karo",
            &["set_muted true", "lock"],
        ),
        (&[], "म्यूट करो और लॉक करो", &["set_muted true", "lock"]),
        (
            &[],
            "chrome kholo aur screenshot lo",
            &["launch Google Chrome", "capture", "save Screenshot"],
        ),
        (
            &[],
            "dark mode on karo aur volume 30 karo",
            &["dark Some(true)", "set 30"],
        ),
        (
            &["search for lofi beats"],
            "open that in brave",
            &["open in Brave https://www.bing.com/search?q=lofi%20beats"],
        ),
        (
            &["search for lofi beats"],
            "play that on youtube",
            &["open https://www.youtube.com/results?search_query=lofi%20beats"],
        ),
        (
            &["search for lofi beats"],
            "isko brave mein kholo",
            &["open in Brave https://www.bing.com/search?q=lofi%20beats"],
        ),
        (
            &["search for lofi beats"],
            "इसे क्रोम में खोलो",
            &["open in Chrome https://www.bing.com/search?q=lofi%20beats"],
        ),
        (
            &["search for lofi beats"],
            "wahi youtube pe chalao",
            &["open https://www.youtube.com/results?search_query=lofi%20beats"],
        ),
        (
            &["search for lofi beats", "what time is it"],
            "do the same in edge",
            &["open in Edge https://www.bing.com/search?q=lofi%20beats"],
        ),
        (
            &["play despacito on youtube"],
            "open that in chrome",
            &["open in Chrome https://www.youtube.com/results?search_query=despacito"],
        ),
        (
            &["open github.com"],
            "open that in edge",
            &["open in Edge https://github.com/"],
        ),
        (
            &["open gmail"],
            "open it in brave",
            &["open in Brave https://mail.google.com"],
        ),
        (&["volume down"], "a bit more", &["adjust -10"]),
        (&["volume up"], "even quieter", &["adjust -10"]),
        (&["volume kam karo"], "thoda aur", &["adjust -10"]),
        (&["volume down"], "थोड़ा और बढ़ाओ", &["adjust 10"]),
        (&["what is 6 times 7"], "copy that", &["copy text 42"]),
        (&["search for lofi beats"], "open notepad", &[]),
    ];
    let mut wrong = Vec::new();
    let mut times = Vec::new();
    for (before, words, expected) in cases {
        let fake = Fake::default();
        let kept = Kept::default();
        for earlier in *before {
            send(&fake, &kept, earlier, &json!({}));
        }
        fake.log.borrow_mut().clear();
        let started = std::time::Instant::now();
        send(&fake, &kept, words, &json!({}));
        times.push(started.elapsed());
        let log = fake.log.borrow();
        let right = log.len() == expected.len()
            && log
                .iter()
                .zip(*expected)
                .all(|(did, meant)| did.starts_with(meant));
        if !right {
            wrong.push(format!("{before:?} {words}: {log:?}"));
        }
    }
    times.sort();
    println!(
        "{} of {} right; median {:?}, slowest tenth from {:?}",
        cases.len() - wrong.len(),
        cases.len(),
        times[times.len() / 2],
        times[times.len() * 9 / 10]
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_is_forgotten_while_a_request_runs_does_not_come_back() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "what is 6 times 7", &json!({}));
    for words in ["what is 8 times 8", "shut down"] {
        kept.forgotten_during.set(true);
        let answer = send(&fake, &kept, words, &json!({}));
        assert!(kept.turns.lock().unwrap().is_empty(), "{words}");
        assert!(
            kept.recent.lock().unwrap().exchanges().is_empty(),
            "{words}"
        );
        let copied = send(&fake, &kept, "copy that", &json!({}));
        assert_eq!(
            copied["cards"][0]["title"], "Nothing to copy yet",
            "{words}"
        );
        // The question of a shutdown that was asked for before is not left waiting for a yes.
        for card in answer["cards"].as_array().unwrap() {
            if let Some(id) = card["confirmId"].as_str() {
                assert_eq!(yes(&fake, &kept, id, false)["status"], "unknown");
            }
        }
    }
}

#[test]
fn open_settings_opens_the_settings_window() {
    let fake = Fake::default();
    let kept = Kept::default();
    let opened = send(&fake, &kept, "open settings", &json!({}));
    assert_eq!(opened["cards"][0]["title"], "Opening settings", "{opened}");
    assert_eq!(*fake.log.borrow(), ["settings"]);

    // Stopped before it was answered: nothing opens.
    let ticket = kept.stops.request();
    kept.stops.stop();
    let request = json!({ "text": "open settings", "source": "text" });
    let stopped = with_machine(&fake, &kept, &ticket, &|| false, |machine| {
        submit(&request, &json!({}), machine)
    })
    .unwrap();
    assert_eq!(stopped["cards"], json!([]), "{stopped}");
    assert_eq!(*fake.log.borrow(), ["settings"]);
}

#[test]
fn a_word_is_looked_up_in_the_dictionary() {
    let fake = Fake::default();
    let kept = Kept::default();
    let found = send(&fake, &kept, "define serendipity", &json!({}));
    let card = &found["cards"][0];
    assert_eq!(card["kind"], "definition", "{found}");
    assert_eq!(
        card["sourceUrl"],
        "https://en.wiktionary.org/wiki/serendipity"
    );
    assert_eq!(
        card["copyText"],
        "serendipity /ˌsɛɹ.ən.ˈdɪp.ɪ.ti/\nnoun: Finding good things by chance."
    );
    assert_eq!(
        found["speech"],
        "serendipity, noun. Finding good things by chance."
    );
    let missing = send(&fake, &kept, "what does zzqxv mean", &json!({}));
    assert_eq!(missing["cards"][0]["title"], "I couldn't find \"zzqxv\"");
    let offline = send(&fake, &kept, "define resilient", &json!({}));
    assert_eq!(
        offline["cards"][0]["title"],
        "I couldn't reach the dictionary"
    );
    assert_eq!(
        *fake.log.borrow(),
        ["define serendipity", "define zzqxv", "define resilient"]
    );
}

#[test]
fn a_shutdown_waits_out_a_countdown_after_the_yes() {
    let fake = Fake::default();
    let kept = Kept::default();
    let (id, counting) = shut_down(&fake, &kept);
    let card = &counting["card"];
    let seconds = |name: &str| card[name].as_i64().unwrap() / 1000;
    assert_eq!(seconds("endsAt") - seconds("startedAt"), 10);
    // A second click gets the same answer, and nothing is done yet.
    assert_eq!(yes(&fake, &kept, &id, false), counting);
    assert!(fake.log.borrow().is_empty());
    assert_eq!(count_out(&fake, &kept, &id, false)["title"], "Done");
    assert_eq!(*fake.log.borrow(), ["power Shutdown"]);
}

#[test]
fn cancel_stop_or_read_only_mode_during_a_countdown_keeps_the_pc_on() {
    let fake = Fake::default();
    let kept = Kept::default();
    let (id, _) = shut_down(&fake, &kept);
    assert_eq!(kept.confirms.lock().unwrap().cancel(Some(&id)), 1);
    assert_eq!(count_out(&fake, &kept, &id, false)["title"], "Cancelled");
    assert_eq!(yes(&fake, &kept, &id, false)["status"], "unknown");

    let (id, _) = shut_down(&fake, &kept);
    send(&fake, &kept, "stop", &json!({}));
    assert_eq!(count_out(&fake, &kept, &id, false)["title"], "Cancelled");

    let (id, _) = shut_down(&fake, &kept);
    let held = count_out(&fake, &kept, &id, true);
    assert!(
        held["detail"].as_str().unwrap().contains("Read-only"),
        "{held}"
    );
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn putting_the_bar_away_disarms_a_shutdown_and_nothing_else() {
    let fake = Fake::default();
    let kept = Kept::default();
    let (id, _) = shut_down(&fake, &kept);
    let bin = send(&fake, &kept, "empty the recycle bin", &json!({}));
    assert_eq!(kept.confirms.lock().unwrap().disarm_power(), 1);
    assert_eq!(count_out(&fake, &kept, &id, false)["title"], "Cancelled");
    assert!(fake.log.borrow().is_empty());
    // A question that shuts nothing down still waits.
    let bin = bin["cards"][0]["confirmId"].as_str().unwrap();
    assert_eq!(yes(&fake, &kept, bin, false)["status"], "executed");
}

#[test]
fn the_bin_is_emptied_only_after_a_yes_and_settings_pages_open() {
    let fake = Fake::default();
    let kept = Kept::default();
    let asked = send(&fake, &kept, "empty the recycle bin", &json!({}));
    let card = &asked["cards"][0];
    assert_eq!(card["title"], "Empty the Recycle Bin?");
    assert_eq!(card.get("countdownSeconds"), None);
    assert!(fake.log.borrow().is_empty());
    let id = card["confirmId"].as_str().unwrap();
    assert_eq!(yes(&fake, &kept, id, false)["status"], "executed");

    let opened = send(&fake, &kept, "open bluetooth settings", &json!({}));
    assert_eq!(opened["cards"][0]["title"], "Opening Bluetooth settings");
    let read_only = json!({ "guardian": { "readOnly": true } });
    send(&fake, &kept, "sound settings", &read_only);
    assert_eq!(*fake.log.borrow(), ["empty bin", "settings Bluetooth"]);
}

#[test]
fn read_only_switched_on_while_the_bin_is_counted_keeps_it() {
    let read_only = Arc::new(AtomicBool::new(false));
    let fake = Fake {
        read_only_while_counting: Some(Arc::clone(&read_only)),
        ..Fake::default()
    };
    let kept = Kept::default();
    let asked = send(&fake, &kept, "empty the recycle bin", &json!({}));
    let id = asked["cards"][0]["confirmId"].as_str().unwrap();
    let answer = with_machine(
        &fake,
        &kept,
        &kept.stops.confirmed(),
        &|| read_only.load(Ordering::SeqCst),
        |machine| confirm(id, machine),
    );
    assert_eq!(answer["status"], "failed", "{answer}");
    let message = answer["message"].as_str().unwrap();
    assert!(message.contains("Read-only mode is on"), "{message}");
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn a_file_named_from_the_root_of_a_drive_is_never_searched() {
    let fake = Fake::default();
    let result = send(
        &fake,
        &Kept::default(),
        r"read \Users\Alice\payroll.csv",
        &json!({}),
    );
    assert!(fake.log.borrow().is_empty(), "{result}");
}

#[test]
fn a_screenshot_is_saved_unless_the_request_is_stopped_or_read_only_mode_comes_on() {
    let fake = Fake::default();
    let shot = send(&fake, &Kept::default(), "take a screenshot", &json!({}));
    assert_eq!(shot["speech"], "Screenshot saved.");
    let stem = fake.log.borrow()[1].trim_start_matches("save ").to_string();
    assert!(stem.starts_with("Screenshot 2026-06-15 "), "{stem}");
    assert_eq!(shot["cards"][0]["path"], format!("/pictures/{stem}.png"));

    let fake = Fake::default();
    let part = send(
        &fake,
        &Kept::default(),
        "take a screenshot of this window",
        &json!({}),
    );
    assert_eq!(
        part["cards"][0]["title"],
        "I can only take the whole screen"
    );
    assert!(fake.log.borrow().is_empty());

    // Read-only mode comes on while the screen is taken: nothing is written.
    let (fake, kept) = (Fake::default(), Kept::default());
    let after_the_capture = || !fake.log.borrow().is_empty();
    let ticket = kept.stops.request();
    let request = json!({ "text": "take a screenshot", "source": "text" });
    let answer = with_machine(&fake, &kept, &ticket, &after_the_capture, |machine| {
        submit(&request, &json!({}), machine)
    })
    .unwrap();
    assert_eq!(answer["cards"][0]["title"], "Read-only mode is on");
    assert_eq!(*fake.log.borrow(), ["capture"]);

    // Esc while the screen is taken: nothing is written either.
    let kept = Kept::default();
    let fake = Fake {
        esc: Some(kept.stops.clone()),
        ..Fake::default()
    };
    let answer = send(&fake, &kept, "take a screenshot", &json!({}));
    assert_eq!(answer["cards"], json!([]));
    assert_eq!(*fake.log.borrow(), ["capture"]);
}

#[test]
fn a_stop_while_an_app_is_started_tells_no_failure() {
    let kept = Kept::default();
    let fake = Fake {
        launch_stopped: Some(kept.stops.clone()),
        ..Fake::default()
    };
    let answer = send(&fake, &kept, "open chrome", &json!({}));
    assert_eq!(answer["cards"], json!([]));
    assert_eq!(fake.log.borrow().len(), 1, "{:?}", fake.log.borrow());
}

#[test]
fn a_screenshot_blacks_out_the_programs_that_are_never_touched() {
    let covered = json!({ "guardian": { "coverInCaptures": true } });
    // Nothing is taken where the windows cannot be told.
    let fake = Fake::default();
    let result = send(&fake, &Kept::default(), "take a screenshot", &covered);
    assert_eq!(result["cards"][0]["title"], "I couldn't take a screenshot");
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
    // A password manager over a browser is painted over; the browser is not. The screen is left of the main one.
    let screen = Area {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let window = |app: &str, bounds| ScreenWindow {
        id: 1,
        pid: 1,
        app: app.to_string(),
        title: "Vault".to_string(),
        title_cut: false,
        bounds,
        own: false,
        click_through: false,
        topmost: false,
        shell: false,
    };
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    let fake = Fake {
        on_screen: Some((
            screen,
            vec![
                window("KeePass", area(-2000, 100, 300, 200)),
                window("", area(-100, 1000, 500, 500)),
                window("msedge", area(-1920, 0, 1920, 1080)),
                // A desktop that cannot be named is no program's.
                ScreenWindow {
                    shell: true,
                    ..window("", area(-1920, 0, 1920, 1080))
                },
            ],
        )),
        ..Fake::default()
    };
    let result = send(&fake, &Kept::default(), "take a screenshot", &covered);
    assert_eq!(result["speech"], "Screenshot saved.");
    let box_of = |x, y, width, height| format!("{x},{y} {width}x{height}");
    // Before and after the picture, both as they were.
    let boxes = [box_of(0, 100, 220, 200), box_of(1820, 1000, 100, 80)].join(" ");
    let log = fake.log.borrow();
    assert_eq!(log[0], "capture");
    assert_eq!(log[1], format!("black out {boxes} {boxes}"));
    assert!(log[2].starts_with("save Screenshot"), "{log:?}");
}

#[test]
fn a_screenshot_that_cannot_be_taken_away_is_told_outside_the_bar() {
    let kept = Kept::default();
    let fake = Fake {
        stuck: Some(kept.stops.clone()),
        ..Fake::default()
    };
    send(&fake, &kept, "take a screenshot", &json!({}));
    let log = fake.log.borrow();
    assert!(
        log.last()
            .is_some_and(|line| line.starts_with("notify A screenshot was left behind: /pictures/")),
        "{log:?}"
    );
}

/// A screenshot as the app takes it for Capture Studio and delivers it as the settings say, its preview shown at once.
fn deliver_new(
    fake: &Fake,
    settings: &Value,
    captures: &Captures,
    ended: &dyn Fn() -> bool,
) -> Delivered {
    let never = || false;
    let asked = captures.ask();
    let Some(picture) = take_picture(settings, fake, &never, ended).unwrap() else {
        return Delivered::Ended;
    };
    let delivery = Delivery {
        settings,
        platform: fake,
        captures,
        asked,
        read_only: &never,
        ended,
    };
    if settings["capture"]["openStudio"] != false {
        delivery.previewed(&picture, Some("Shot"), || Preview::Shown)
    } else {
        delivery.unseen(&picture, Some("Shot"))
    }
}

/// A picture that is delivered to the preview, which comes up after `up` runs.
fn deliver_to_preview(
    fake: &Fake,
    settings: &Value,
    name: Option<&str>,
    read_only: &dyn Fn() -> bool,
    up: impl FnOnce() -> Preview,
) -> Delivered {
    let captures = Captures::default();
    let delivery = Delivery {
        settings,
        platform: fake,
        captures: &captures,
        asked: captures.ask(),
        read_only,
        ended: &|| false,
    };
    delivery.previewed(&small_picture(), name, up)
}

fn small_picture() -> Picture {
    Picture {
        png: b"\x89PNG\r\n\x1a\n".to_vec(),
        width: 1,
        height: 1,
        shows: None,
        asked: 0,
    }
}

#[test]
fn new_capture_saves_only_what_the_settings_say() {
    let log_of = |capture: Value| {
        let fake = Fake::default();
        let settings = json!({ "capture": capture });
        let delivered = deliver_new(&fake, &settings, &Captures::default(), &|| false);
        let Delivered::Kept { saved, .. } = delivered else {
            panic!("{delivered:?}");
        };
        (saved, fake.log.into_inner())
    };
    // "Save automatically" off: the picture stays in memory.
    let kept_in_memory = (None, vec!["capture".to_string()]);
    assert_eq!(log_of(json!({ "autoSave": false })), kept_in_memory);
    // Unless there is neither a preview nor a copy of it: it would be lost.
    let (saved, log) = log_of(json!({ "autoSave": false, "openStudio": false }));
    assert_eq!(saved.as_deref(), Some("/pictures/Shot.png"));
    assert_eq!(log, ["capture", "save Shot"]);
    assert_eq!(log_of(json!({})).1, ["capture", "save Shot"]);
}

#[test]
fn a_screenshot_that_would_be_nowhere_is_told_of_and_not_saved_against_the_settings() {
    let never = || false;
    // A preview that does not come up, with saving and copying off: nothing is written.
    let fake = Fake::default();
    let settings = json!({ "capture": { "autoSave": false, "autoCopy": false } });
    let lost = deliver_to_preview(&fake, &settings, Some("Shot"), &never, || Preview::Late);
    assert_eq!(lost, Delivered::Lost);
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
    // The clipboard refuses the only copy of it, with a preview that never came and without one.
    let refusing = || Fake {
        no_copy: true,
        ..Fake::default()
    };
    let settings = json!({ "capture": { "autoSave": false, "autoCopy": true } });
    let fake = refusing();
    let lost = deliver_to_preview(&fake, &settings, Some("Shot"), &never, || Preview::Late);
    assert_eq!(lost, Delivered::Lost);
    let mut unopened = settings.clone();
    unopened["capture"]["openStudio"] = json!(false);
    let lost = deliver_new(&refusing(), &unopened, &Captures::default(), &never);
    assert_eq!(lost, Delivered::Lost);
    // With the preview on screen, its Copy is still there.
    let fake = refusing();
    let kept = deliver_to_preview(&fake, &settings, Some("Shot"), &never, || Preview::Shown);
    assert!(matches!(kept, Delivered::Kept { .. }), "{kept:?}");
    assert!(
        fake.log
            .borrow()
            .iter()
            .any(|line| line.starts_with("notify Screenshot not copied")),
        "{:?}",
        fake.log.borrow()
    );
}

#[test]
fn a_refused_copy_is_told_of_also_when_the_preview_is_late_or_there_is_none() {
    let never = || false;
    let refusing = || Fake {
        no_copy: true,
        ..Fake::default()
    };
    let settings = json!({ "capture": { "autoSave": true, "autoCopy": true } });
    let late = refusing();
    deliver_to_preview(&late, &settings, Some("Shot"), &never, || Preview::Late);
    let unopened =
        json!({ "capture": { "autoSave": true, "autoCopy": true, "openStudio": false } });
    let unseen = refusing();
    deliver_new(&unseen, &unopened, &Captures::default(), &never);
    for fake in [late, unseen] {
        let log = fake.log.into_inner();
        let told: Vec<&String> = log
            .iter()
            .filter(|line| line.starts_with("notify"))
            .collect();
        assert_eq!(told.len(), 1, "{log:?}");
        assert!(
            told[0].starts_with("notify Screenshot not copied"),
            "{log:?}"
        );
    }
}

#[test]
fn a_copy_that_read_only_mode_held_back_leaves_nothing_of_the_picture() {
    let fake = Fake::default();
    let settings = json!({ "capture": { "autoSave": false, "autoCopy": true } });
    let read_only = Cell::new(false);
    let locked = || read_only.get();
    let lost = deliver_to_preview(&fake, &settings, Some("Shot"), &locked, || {
        read_only.set(true);
        Preview::Late
    });
    assert_eq!(lost, Delivered::Lost);
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());

    // Without a preview too.
    let fake = Fake::default();
    let captures = Captures::default();
    let settings =
        json!({ "capture": { "autoSave": false, "autoCopy": true, "openStudio": false } });
    let delivery = Delivery {
        settings: &settings,
        platform: &fake,
        captures: &captures,
        asked: captures.ask(),
        read_only: &|| true,
        ended: &|| false,
    };
    assert_eq!(
        delivery.unseen(&small_picture(), Some("Shot")),
        Delivered::Lost
    );
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn a_late_preview_that_came_up_meanwhile_is_told_of_as_there() {
    // Its own preview, on screen by now or still on its way.
    let (_, body) = lost_notice(Some(("late", true)), Some("late"));
    assert!(body.contains("in the preview"), "{body}");
    let (_, body) = lost_notice(Some(("late", false)), Some("late"));
    assert!(body.contains("slow to open"), "{body}");
    // Another capture's preview is no help, nor is none.
    for open in [Some(("other", true)), None] {
        let (_, body) = lost_notice(open, Some("late"));
        assert!(body.contains("no preview is up"), "{open:?}: {body}");
    }
}

#[test]
fn new_capture_writes_nothing_once_ended_or_read_only() {
    let never = || false;
    // Ended before the screen is read: it is not read.
    let fake = Fake::default();
    let ended = take_picture(&json!({}), &fake, &never, &|| true);
    assert!(matches!(ended, Ok(None)), "{ended:?}");
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());

    let fake = Fake::default();
    let after_the_capture = || !fake.log.borrow().is_empty();
    let ended = take_picture(&json!({}), &fake, &never, &after_the_capture);
    assert!(matches!(ended, Ok(None)), "{ended:?}");
    assert_eq!(*fake.log.borrow(), ["capture"]);

    let fake = Fake::default();
    let after_the_capture = || !fake.log.borrow().is_empty();
    let refused = take_picture(&json!({}), &fake, &after_the_capture, &never);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(*fake.log.borrow(), ["capture"]);

    // Ended while it was written, without a preview: the file is taken away again.
    let fake = Fake::default();
    let after_the_save = || fake.log.borrow().len() > 1;
    let settings = json!({ "capture": { "openStudio": false } });
    let ended = deliver_new(&fake, &settings, &Captures::default(), &after_the_save);
    assert_eq!(ended, Delivered::Ended);
    assert_eq!(
        *fake.log.borrow(),
        ["capture", "save Shot", "remove /pictures/Shot.png"]
    );
}

#[test]
fn the_preview_comes_before_the_clipboard_and_the_file() {
    let fake = Fake::default();
    let never = || false;
    let settings = json!({ "capture": { "autoCopy": true } });
    let kept = deliver_to_preview(&fake, &settings, Some("Shot"), &never, || {
        fake.note("preview".into());
        Preview::Shown
    });
    assert_eq!(
        kept,
        Delivered::Kept {
            saved: Some("/pictures/Shot.png".into()),
            unsaved: false
        }
    );
    assert_eq!(*fake.log.borrow(), ["preview", "copy", "save Shot"]);

    // Ended before it was on screen: nothing of it is kept.
    fake.log.borrow_mut().clear();
    let dropped = deliver_to_preview(&fake, &settings, Some("Shot"), &never, || Preview::Dropped);
    assert_eq!(dropped, Delivered::Ended);
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());

    // A preview that does not come up in time keeps it all the same.
    deliver_to_preview(&fake, &settings, Some("Shot"), &never, || Preview::Late);
    assert_eq!(*fake.log.borrow(), ["copy", "save Shot"]);

    // A command saved it already: it is only copied.
    fake.log.borrow_mut().clear();
    deliver_to_preview(&fake, &settings, None, &never, || Preview::Shown);
    assert_eq!(*fake.log.borrow(), ["copy"]);
}

#[test]
fn a_slow_capture_does_not_take_the_clipboard_from_a_newer_one() {
    let fake = Fake::default();
    let never = || false;
    let captures = Captures::default();
    let settings = json!({ "capture": { "autoCopy": true } });
    let delivery = Delivery {
        settings: &settings,
        platform: &fake,
        captures: &captures,
        asked: captures.ask(),
        read_only: &never,
        ended: &never,
    };
    delivery.previewed(&small_picture(), Some("Long"), || {
        captures.ask();
        Preview::Shown
    });
    assert_eq!(*fake.log.borrow(), ["save Long"]);
}

#[test]
fn a_preview_that_never_came_keeps_nothing_once_cancelled() {
    let fake = Fake::default();
    let settings = json!({ "capture": { "autoCopy": true } });
    let captures = Captures::default();
    let stopped = Cell::new(false);
    let ended = || stopped.get();
    let delivery = Delivery {
        settings: &settings,
        platform: &fake,
        captures: &captures,
        asked: captures.ask(),
        read_only: &|| false,
        ended: &ended,
    };
    // There is no screen to show it on, and "stop" came meanwhile.
    let delivered = delivery.previewed(&small_picture(), Some("Shot"), || {
        stopped.set(true);
        Preview::Late
    });
    assert_eq!(delivered, Delivered::Ended);
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn stop_cancels_what_a_preview_on_screen_has_still_to_write_but_closing_it_does_not() {
    let settings = json!({ "capture": { "autoCopy": true } });
    // The preview comes up while another copy has the clipboard's turn; "stop" or its closing comes before that ends.
    let deliver = |stop_it: bool| {
        let fake = Fake::default();
        let captures = Arc::new(Captures::default());
        let stops = Stops::default();
        let stop = stops.confirmed();
        let asked = captures.ask();
        let shown = Arc::new(AtomicBool::new(false));
        let ended = {
            let (stop, captures) = (stop.clone(), captures.clone());
            Arc::new(move || stop.ended() || captures.ended(asked))
        };
        let cancelled = cancellation(stop, shown.clone(), ended);
        let delivery = Delivery {
            settings: &settings,
            platform: &fake,
            captures: &captures,
            asked,
            read_only: &|| false,
            ended: &cancelled,
        };
        let delivered = std::thread::scope(|threads| {
            let (held, holding) = std::sync::mpsc::channel();
            let (up, coming_up) = std::sync::mpsc::channel::<()>();
            let (captures, stops) = (&captures, &stops);
            threads.spawn(move || {
                captures.copy_if(
                    || true,
                    || {
                        held.send(()).unwrap();
                        coming_up.recv().unwrap();
                        if stop_it {
                            stops.stop();
                        } else {
                            captures.close();
                        }
                    },
                );
            });
            delivery.previewed(&small_picture(), Some("Shot"), || {
                holding.recv().unwrap();
                shown.store(true, Ordering::SeqCst);
                up.send(()).unwrap();
                Preview::Shown
            })
        });
        (delivered, fake.log.into_inner())
    };
    assert_eq!(deliver(true), (Delivered::Ended, Vec::<String>::new()));
    let kept = Delivered::Kept {
        saved: Some("/pictures/Shot.png".into()),
        unsaved: false,
    };
    assert_eq!(
        deliver(false),
        (kept, vec!["copy".into(), "save Shot".into()])
    );
}

#[test]
fn a_capture_cancelled_while_it_waits_for_the_clipboard_is_not_copied() {
    let captures = Captures::default();
    let cancelled = AtomicBool::new(false);
    let (held, holding) = std::sync::mpsc::channel();
    let (cancel, cancelling) = std::sync::mpsc::channel::<()>();
    let fake = Fake::default();
    std::thread::scope(|threads| {
        let (captures, cancelled) = (&captures, &cancelled);
        // Another copy has the clipboard's turn, and "stop" comes before it lets go.
        threads.spawn(move || {
            captures.copy_if(
                || true,
                || {
                    held.send(()).unwrap();
                    cancelling.recv().unwrap();
                    cancelled.store(true, Ordering::SeqCst);
                },
            );
        });
        holding.recv().unwrap();
        let asks = Cell::new(0);
        // Asked at the start, after the (unwanted) save, and again once the copy has its turn.
        let ended = || {
            asks.set(asks.get() + 1);
            if asks.get() == 2 {
                cancel.send(()).unwrap();
                return false;
            }
            cancelled.load(Ordering::SeqCst)
        };
        let settings =
            json!({ "capture": { "autoCopy": true, "autoSave": false, "openStudio": false } });
        let delivery = Delivery {
            settings: &settings,
            platform: &fake,
            captures,
            asked: captures.ask(),
            read_only: &|| false,
            ended: &ended,
        };
        assert_eq!(
            delivery.unseen(&small_picture(), Some("Shot")),
            Delivered::Ended
        );
    });
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn circle_saves_its_picture_in_pictures_not_in_the_screenshot_folder() {
    let fake = Fake::default();
    let now = chrono::NaiveDate::from_ymd_opt(2026, 6, 15)
        .and_then(|day| day.and_hms_opt(10, 30, 5))
        .unwrap();
    let stop = Stops::default().confirmed();
    let gate = Gate {
        stop: &stop,
        open: &|| true,
        read_only: &|| false,
    };
    let path = save_image(&fake, &gate, &small_picture().png, now).unwrap();
    assert_eq!(path, "/pictures/Circle-2026-06-15-10-30-05.png");
    assert_eq!(*fake.log.borrow(), ["save Circle-2026-06-15-10-30-05"]);
    // Capture Studio's folder, which may be set elsewhere, is not where it goes.
    assert_eq!(fake.studio_saves.get(), 0);
}

/// Every action of the overlay, the automatic ones too, with a `gate`; what the page was told of each smart action.
fn every_circle_action(fake: &Fake, gate: &Gate<'_>) -> (Vec<bool>, Vec<Value>) {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 6, 15)
        .and_then(|day| day.and_hms_opt(10, 30, 5))
        .unwrap();
    let png = small_picture().png;
    let done = vec![
        copy_image(fake, gate, &png).is_ok(),
        copy_text(fake, gate, "read").is_ok(),
        save_image(fake, gate, &png, now).is_ok(),
        search_image(fake, gate, &png).is_ok(),
        open_text(fake, gate, "search", "read").is_ok(),
        open_link(fake, gate, "https://example.com/answer").is_ok(),
    ];
    let smart = [
        Smart::Open("https://example.com/".into()),
        Smart::CopyPhone("+91 98".into()),
        Smart::Remind(NOW + 60_000),
        Smart::Calculated {
            result: "4".into(),
            message: "2+2 = 4".into(),
        },
        Smart::Mail("mailto:a@b.com".into()),
    ];
    let told = smart
        .into_iter()
        .map(|smart| {
            perform(fake, gate, smart, |_, _| {
                fake.note("remind".into());
                true
            })
        })
        .collect();
    (done, told)
}

#[test]
fn circle_acts_on_nothing_once_stopped_or_closed_or_in_read_only_mode() {
    let stops = Stops::default();
    let stop = stops.confirmed();
    for (refusal, is_open, read_only) in [
        ("Read-only mode is on", true, true),
        ("Circle to Search was closed", false, false),
        ("Stopped", true, false),
    ] {
        if refusal == "Stopped" {
            stops.stop();
        }
        let fake = Fake::default();
        let gate = Gate {
            stop: &stop,
            open: &|| is_open,
            read_only: &|| read_only,
        };
        let (done, told) = every_circle_action(&fake, &gate);
        assert_eq!(done, [false; 6], "{refusal}");
        assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
        for (action, answer) in told.iter().enumerate() {
            // Read-only mode still shows a calculation, without copying it.
            if refusal == "Read-only mode is on" && action == 3 {
                assert_eq!(answer["message"], "2+2 = 4");
                assert_eq!(answer["resultText"], "4");
            } else {
                assert_eq!(answer["ok"], false, "{refusal} {answer}");
                assert_eq!(answer["message"], refusal);
            }
        }
    }
    let fake = Fake::default();
    let stop = Stops::default().confirmed();
    let gate = Gate {
        stop: &stop,
        open: &|| true,
        read_only: &|| false,
    };
    let (done, told) = every_circle_action(&fake, &gate);
    assert_eq!(done, [true; 6]);
    assert!(told.iter().all(|answer| answer["ok"] == true), "{told:?}");
    assert_eq!(told[3]["message"], "2+2 = 4 (copied)");
    // What is no web address is not opened.
    assert_eq!(open_link(&fake, &gate, "file:///etc/passwd"), Ok(false));

    // A sum that the clipboard did not take is not said to be copied.
    let fake = Fake {
        no_copy: true,
        ..Fake::default()
    };
    let (_, told) = every_circle_action(&fake, &gate);
    assert_eq!(told[3]["message"], "2+2 = 4");
}

#[test]
fn circle_stopped_while_the_part_is_copied_opens_no_browser() {
    let fake = Fake::default();
    let stop = Stops::default().confirmed();
    let asks = Cell::new(0);
    // Open as the copy is made, gone before the browser would be opened.
    let open = || {
        asks.set(asks.get() + 1);
        asks.get() == 1
    };
    let gate = Gate {
        stop: &stop,
        open: &open,
        read_only: &|| false,
    };
    assert!(search_image(&fake, &gate, &small_picture().png).is_err());
    assert_eq!(*fake.log.borrow(), ["copy"]);
}

#[test]
fn a_preview_button_that_waited_does_nothing_once_stopped() {
    let press = |button: Button<'_>, stop_it: bool| {
        let fake = Fake::default();
        let captures = Captures::default();
        let stops = Stops::default();
        let session = Session::new(
            "1".into(),
            small_picture(),
            Some("/pictures/a.png".into()),
            0,
        );
        let files = Mutex::new(session);
        let pressed = Press {
            platform: &fake,
            captures: &captures,
            stop: stops.confirmed(),
            open: &|| true,
            read_only: &|| false,
        };
        let answer = std::thread::scope(|threads| {
            let (held, holding) = std::sync::mpsc::channel();
            let (files, stops) = (&files, &stops);
            // The capture still writes its files; "stop" comes before it lets go of them.
            threads.spawn(move || {
                let _writing = files.lock().unwrap();
                held.send(()).unwrap();
                if stop_it {
                    stops.stop();
                }
            });
            holding.recv().unwrap();
            pressed.run(button, files, None)
        });
        (answer["ok"] == true, fake.log.into_inner())
    };
    for button in [
        Button::Copy,
        Button::Save { stem: "Shot" },
        Button::Delete,
        Button::Wallpaper { stamp: "now" },
        Button::Reveal { stem: "Shot" },
    ] {
        assert_eq!(press(button, true), (false, Vec::new()), "{button:?}");
    }
    assert_eq!(press(Button::Copy, false), (true, vec!["copy".to_string()]));
}

#[test]
fn stop_between_the_two_deleted_versions_keeps_the_second() {
    let stops = Stops::default();
    let fake = Fake {
        esc: Some(stops.clone()),
        ..Fake::default()
    };
    let saved = Some("/pictures/original.png".to_string());
    let mut session = Session::new("1".into(), small_picture(), saved, 0);
    let edit = small_picture().png;
    assert_eq!(session.save(Some(&edit), "edited", &fake)["ok"], true);
    fake.log.borrow_mut().clear();
    let press = Press {
        platform: &fake,
        captures: &Captures::default(),
        stop: stops.confirmed(),
        open: &|| true,
        read_only: &|| false,
    };
    let answer = press.run(Button::Delete, &Mutex::new(session), None);
    assert_eq!(
        answer,
        json!({ "ok": false, "message": "Stopped: one file was not deleted." })
    );
    assert_eq!(*fake.log.borrow(), ["trash /pictures/original.png"]);
}

#[test]
fn read_only_mode_keeps_a_preview_button_from_changing_anything() {
    let press = |button: Button<'_>, saved: Option<&str>| {
        let fake = Fake::default();
        let session = Session::new("1".into(), small_picture(), saved.map(str::to_string), 0);
        let pressed = Press {
            platform: &fake,
            captures: &Captures::default(),
            stop: Stops::default().confirmed(),
            open: &|| true,
            read_only: &|| true,
        };
        let answer = pressed.run(button, &Mutex::new(session), None);
        (answer, fake.log.into_inner())
    };
    for button in [
        Button::Copy,
        Button::Save { stem: "Shot" },
        Button::Delete,
        Button::Wallpaper { stamp: "now" },
        Button::Reveal { stem: "Shot" },
    ] {
        let (answer, log) = press(button, None);
        assert_eq!(answer["message"], "Read-only mode is on", "{button:?}");
        assert!(log.is_empty(), "{button:?} {log:?}");
    }
    // A file that is there may still be shown.
    let (answer, _) = press(Button::Reveal { stem: "Shot" }, Some("/pictures/a.png"));
    assert_ne!(answer["message"], "Read-only mode is on");
}

#[test]
fn read_only_mode_switched_on_while_a_button_writes_keeps_the_rest_from_changing() {
    let locked = Arc::new(AtomicBool::new(false));
    let fake = Fake {
        read_only_while_writing: Some(locked.clone()),
        ..Fake::default()
    };
    let saved = Some("/pictures/original.png".to_string());
    let mut session = Session::new("1".into(), small_picture(), saved, 0);
    let edit = small_picture().png;
    assert_eq!(session.save(Some(&edit), "edited", &fake)["ok"], true);
    let read_only = || locked.load(Ordering::SeqCst);
    let press = |button: Button<'_>, session: Session| {
        locked.store(false, Ordering::SeqCst);
        fake.log.borrow_mut().clear();
        let pressed = Press {
            platform: &fake,
            captures: &Captures::default(),
            stop: Stops::default().confirmed(),
            open: &|| true,
            read_only: &read_only,
        };
        let answer = pressed.run(button, &Mutex::new(session), None);
        (answer["message"].clone(), fake.log.borrow().clone())
    };
    // Between the two versions that "Delete" moves to the bin.
    let (message, log) = press(Button::Delete, session);
    assert_eq!(message, "Read-only mode is on: one file was not deleted.");
    assert_eq!(log, ["trash /pictures/original.png"]);
    // Between saving the file and opening it elsewhere, and between copying it and the new e-mail.
    let unsaved = || Session::new("2".into(), small_picture(), None, 0);
    for (to, done) in [
        (SendTo::OpenWith, vec!["save Shot"]),
        (SendTo::Mail, vec!["save Shot"]),
    ] {
        let (message, log) = press(Button::Share { stem: "Shot", to }, unsaved());
        assert_eq!(message, "Read-only mode is on", "{to:?}");
        assert_eq!(log, done, "{to:?}");
    }
    let saved = Session::new(
        "3".into(),
        small_picture(),
        Some("/pictures/a.png".into()),
        0,
    );
    let (message, log) = press(
        Button::Share {
            stem: "Shot",
            to: SendTo::Mail,
        },
        saved,
    );
    assert_eq!(message, "Read-only mode is on");
    assert_eq!(log, ["copy file /pictures/a.png"]);
}

#[test]
fn a_reminder_that_was_stopped_while_it_waited_is_not_set() {
    let stops = Stops::default();
    let stop = stops.confirmed();
    let gate = Gate {
        stop: &stop,
        open: &|| true,
        read_only: &|| false,
    };
    let kept = Cell::new(false);
    let answer = perform(
        &Fake::default(),
        &gate,
        Smart::Remind(NOW + 60_000),
        |_, still| {
            // "stop" comes while it waits for the list of timers.
            stops.stop();
            kept.set(still());
            kept.get()
        },
    );
    assert_eq!(answer, json!({ "ok": false, "message": "Stopped" }));
    assert!(!kept.get());
}

#[test]
fn studio_reads_copies_and_searches_the_text_of_the_picture() {
    let words = |texts: &[&str]| Line {
        words: texts
            .iter()
            .map(|text| Word {
                text: (*text).to_string(),
                bbox: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
            })
            .collect(),
    };
    let read = text_found(&[words(&["Order", "42"]), words(&["shipped"])]);
    assert_eq!(read["text"], "Order 42\nshipped");
    assert_eq!(
        text_found(&[])["message"],
        "No text found in this screenshot."
    );

    let stops = Stops::default();
    let stop = stops.confirmed();
    let fake = Fake::default();
    assert_eq!(copy_read_text(&fake, &stop, &|| false, "read")["ok"], true);
    assert_eq!(
        search_read_text(&fake, &stop, &|| false, "read")["ok"],
        true
    );
    assert_eq!(
        *fake.log.borrow(),
        ["copy text read", "open https://www.bing.com/search?q=read"]
    );
    fake.log.borrow_mut().clear();
    assert_eq!(
        copy_read_text(&fake, &stop, &|| true, "read")["message"],
        "Read-only mode is on"
    );
    assert_eq!(
        search_read_text(&fake, &stop, &|| true, "read")["ok"],
        false
    );
    stops.stop();
    assert_eq!(copy_read_text(&fake, &stop, &|| false, "read")["ok"], false);
    assert_eq!(
        search_read_text(&fake, &stop, &|| false, "read")["ok"],
        false
    );
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn share_sends_the_saved_file_and_nothing_once_stopped_or_read_only() {
    let share = |to: SendTo, read_only: bool, stop_while_saving: bool| {
        let stops = Stops::default();
        let fake = Fake {
            stuck: stop_while_saving.then(|| stops.clone()),
            ..Fake::default()
        };
        let session = Session::new("1".into(), small_picture(), None, 0);
        let press = Press {
            platform: &fake,
            captures: &Captures::default(),
            stop: stops.confirmed(),
            open: &|| true,
            read_only: &|| read_only,
        };
        let button = Button::Share { stem: "Shot", to };
        let answer = press.run(button, &Mutex::new(session), None);
        (answer, fake.log.into_inner())
    };
    let file = "/pictures/Shot.png";
    let (answer, log) = share(SendTo::File, false, false);
    assert_eq!(answer["message"], "Copied as a file");
    assert_eq!(log, ["save Shot", &format!("copy file {file}")]);
    let (answer, log) = share(SendTo::Mail, false, false);
    assert_eq!(answer["ok"], true);
    assert_eq!(
        log,
        ["save Shot", &format!("copy file {file}"), "mail draft"]
    );
    let (answer, log) = share(SendTo::OpenWith, false, false);
    assert_eq!(answer["ok"], true);
    assert_eq!(log, ["save Shot", &format!("open with {file}")]);
    for to in [SendTo::File, SendTo::OpenWith, SendTo::Mail] {
        let (answer, log) = share(to, true, false);
        assert_eq!(answer["message"], "Read-only mode is on");
        assert!(log.is_empty(), "{log:?}");
        // "stop" while the file is written: nothing is sent.
        let (answer, log) = share(to, false, true);
        assert_eq!(answer["ok"], false);
        assert_eq!(log, ["save Shot"], "{to:?}");
    }
}

#[test]
fn a_preview_copy_stopped_while_it_waits_for_the_clipboard_is_not_made() {
    let fake = Fake::default();
    let captures = Captures::default();
    let stops = Stops::default();
    let files = Mutex::new(Session::new("1".into(), small_picture(), None, 0));
    let pressed = Press {
        platform: &fake,
        captures: &captures,
        stop: stops.confirmed(),
        open: &|| true,
        read_only: &|| false,
    };
    let answer = std::thread::scope(|threads| {
        let (held, holding) = std::sync::mpsc::channel();
        let (captures, stops) = (&captures, &stops);
        threads.spawn(move || {
            captures.copy_if(
                || true,
                || {
                    held.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    stops.stop();
                },
            );
        });
        holding.recv().unwrap();
        pressed.run(Button::Copy, &files, None)
    });
    assert_eq!(answer, json!({ "ok": false }));
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn system_info_says_what_was_asked() {
    let fake = Fake::default();
    let kept = Kept::default();
    let ask = |text: &str| send(&fake, &kept, text, &json!({}));
    let overview = ask("system info");
    assert_eq!(
        overview["speech"],
        "CPU 12 percent, memory 41 percent, 512 GB free on drive C:."
    );
    let card = &overview["cards"][0];
    assert_eq!(card["kind"], "sysinfo");
    assert_eq!(card["memory"]["usagePercent"], 40.6);
    assert_eq!(card["disk"]["usagePercent"], 75.0);
    assert_eq!(
        ask("how much ram do i have")["speech"],
        "You're using 6.5 GB of 16 GB of memory, about 41 percent."
    );
    assert_eq!(
        ask("how much disk space is free")["speech"],
        "You have 512 GB free on drive C:, out of 2 TB."
    );
    assert_eq!(
        ask("cpu usage")["speech"],
        "CPU usage is 12 percent on your 8-core Test CPU."
    );
    assert_eq!(
        ask("how long has my pc been on")["speech"],
        "Your PC has been on for 3 days and 4 hours."
    );
}

#[test]
fn a_search_and_a_step_are_both_done() {
    let fake = Fake::default();
    let kept = Kept::default();
    let both = send(
        &fake,
        &kept,
        "Search for cats and set a timer for 5 minutes",
        &json!({}),
    );
    assert_eq!(
        fake.log.borrow()[0],
        "open https://www.bing.com/search?q=cats"
    );
    assert_eq!(both["cards"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        both["speech"],
        "Searching Bing for cats. Timer set for 5 minutes"
    );
    assert_eq!(kept.timers.lock().unwrap().list(NOW).len(), 1);
    // Nothing here emails, and no command takes the whole: the search is made, and the rest is said not to be done.
    let searched = send(
        &fake,
        &kept,
        "open google and search for dogs and email them to sam",
        &json!({}),
    );
    assert_eq!(
        fake.log.borrow()[1],
        "open https://www.google.com/search?q=dogs"
    );
    assert_eq!(
        searched["cards"][1]["detail"],
        "I did not do \"email them to sam\". Ask for it on its own."
    );
    // After a how-to, a step that deletes something kept here is neither done nor searched for.
    let kept_out = send(
        &fake,
        &kept,
        "search for how to sleep better and delete the reminder",
        &json!({}),
    );
    assert_eq!(
        fake.log.borrow()[2],
        "open https://www.bing.com/search?q=how%20to%20sleep%20better"
    );
    assert_eq!(
        kept_out["cards"][1]["detail"],
        "I did not do \"delete the reminder\". Ask for it on its own."
    );
}

#[test]
fn a_how_to_search_deletes_no_note_and_searches_only_the_question() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "take a note buy milk", &json!({}));
    let searched = send(
        &fake,
        &kept,
        "google how to create a note and delete a note",
        &json!({}),
    );
    assert_eq!(
        *fake.log.borrow(),
        ["open https://www.google.com/search?q=how%20to%20create%20a%20note"]
    );
    assert_eq!(searched["cards"][1]["title"], "I only searched");
    let listed = send(&fake, &kept, "show my notes", &json!({}));
    assert!(listed.to_string().contains("buy milk"), "{listed}");
}

#[test]
fn a_greeting_does_not_hide_a_said_for_set() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "hey, said volume two thirty", &json!({}));
    send(&fake, &kept, "hi said brightness to forty", &json!({}));
    assert_eq!(*fake.log.borrow(), ["set 30", "brightness 40"]);
}

#[test]
fn mute_heard_as_immute_mutes() {
    let fake = Fake::default();
    let kept = Kept::default();
    send(&fake, &kept, "Immute.", &json!({}));
    send(&fake, &kept, "hey beekeeper, immute the volume", &json!({}));
    assert_eq!(*fake.log.borrow(), ["set_muted true", "set_muted true"]);
}

#[test]
fn a_rung_alarm_and_short_answers_are_understood() {
    let fake = Fake::default();
    let kept = Kept::default();
    for stop in [
        "stop the alarm",
        "stop the alarm now",
        "hey, stop the alarm",
        "Please Beekeeper, stop the alarm",
        "stop the alarm, now",
        "stop the alarm please now",
        "alright, Hey Beekeeper, snooze",
    ] {
        let quiet = send(&fake, &kept, stop, &json!({}));
        let title = if stop.ends_with("snooze") {
            "I can't snooze"
        } else {
            "No alarm is ringing"
        };
        assert_eq!(quiet["cards"][0]["title"], title, "{stop}");
    }
    for (answer, minutes) in [("five", 5), ("hey, five", 5), ("ten minutes now", 10)] {
        send(&fake, &kept, "set a timer", &json!({}));
        let timer = send(&fake, &kept, answer, &json!({}));
        let speech = format!("Timer set for {minutes} minutes");
        assert_eq!(timer["speech"], speech, "{answer}");
    }
    for answer in ["tomorrow morning", "make it tomorrow morning"] {
        send(&fake, &kept, "remind me to call mom", &json!({}));
        let reminder = send(&fake, &kept, answer, &json!({}));
        let speech = reminder["speech"].as_str().unwrap();
        assert!(
            speech.contains("tomorrow at 9:00 AM"),
            "{answer}: {reminder}"
        );
    }
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn dark_mode_is_set_and_toggled() {
    let fake = Fake::default();
    let kept = Kept::default();
    let light = send(&fake, &kept, "switch to light mode", &json!({}));
    assert_eq!(light["speech"], "Light mode on.");
    let toggled = send(&fake, &kept, "toggle dark mode", &json!({}));
    assert_eq!(toggled["cards"][0]["title"], "Dark mode on");
    let read_only = json!({ "guardian": { "readOnly": true } });
    send(&fake, &kept, "dark mode", &read_only);
    assert_eq!(*fake.log.borrow(), ["dark Some(false)", "dark None"]);
}

#[test]
fn the_last_answer_is_said_again_and_copied() {
    let fake = Fake::default();
    let kept = Kept::default();
    let title = |result: &Value| result["cards"][0]["title"].clone();
    let nothing = send(&fake, &kept, "copy that", &json!({}));
    assert_eq!(title(&nothing), "Nothing to copy yet");
    let nothing = send(&fake, &kept, "repeat that", &json!({}));
    assert_eq!(title(&nothing), "Nothing to repeat yet");

    send(&fake, &kept, "what is 6 times 7", &json!({}));
    // A card with no text of its own leaves the answer before it.
    send(&fake, &kept, "lock my pc", &json!({}));
    let copied = send(&fake, &kept, "copy that", &json!({}));
    assert_eq!(title(&copied), "Copied to clipboard");
    assert_eq!(
        fake.log.borrow().last().map(String::as_str),
        Some("copy text 42")
    );
    let again = send(&fake, &kept, "say that again", &json!({}));
    assert_eq!(again["speech"], "42");
}

#[test]
fn a_long_picture_is_neither_saved_nor_copied_once_read_only() {
    let fake = Fake::default();
    let settings = json!({ "capture": { "autoCopy": true } });
    // Read-only mode came on while it scrolled.
    let kept = deliver_to_preview(&fake, &settings, Some("Long"), &|| true, || Preview::Shown);
    let nothing = Delivered::Kept {
        saved: None,
        unsaved: false,
    };
    assert_eq!(kept, nothing);
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());

    // Or while its preview was put up.
    let on = Cell::new(false);
    deliver_to_preview(&fake, &settings, Some("Long"), &|| on.get(), || {
        on.set(true);
        Preview::Shown
    });
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());

    // Or while it was copied.
    let after_the_copy = || !fake.log.borrow().is_empty();
    let kept = deliver_to_preview(&fake, &settings, Some("Long"), &after_the_copy, || {
        Preview::Shown
    });
    assert_eq!(kept, nothing);
    assert_eq!(*fake.log.borrow(), ["copy"]);

    fake.log.borrow_mut().clear();
    deliver_to_preview(&fake, &settings, Some("Long"), &|| false, || Preview::Shown);
    assert_eq!(*fake.log.borrow(), ["copy", "save Long"]);
}

#[test]
fn an_idle_preview_closes_after_the_set_time() {
    let mut dismiss = Dismiss::default();
    dismiss.arm("a", 3, 1_000);
    assert_eq!(dismiss.wait(1_000), Some(3_000));
    assert_eq!(dismiss.fire(3_999), None);
    // What the user does starts the time again.
    dismiss.activity(false, 3_500);
    assert_eq!(dismiss.fire(4_000), None);
    // It says whose time is over: a preview that has replaced it by then is left alone.
    assert_eq!(dismiss.fire(6_500).as_deref(), Some("a"));
    assert_eq!(dismiss.fire(10_000), None);
    // Closed or replaced, or never: nothing is due.
    dismiss.arm("b", 3, 0);
    dismiss.disarm();
    assert_eq!(dismiss.wait(0), None);
    dismiss.arm("c", 0, 0);
    assert_eq!(dismiss.wait(0), None);
}

#[test]
fn a_preview_stays_while_it_is_worked_at_or_another_capture_runs() {
    let mut dismiss = Dismiss::default();
    dismiss.arm("a", 1, 0);
    // A menu or an edit is open.
    dismiss.activity(true, 500);
    assert_eq!(dismiss.fire(60_000), None);
    dismiss.activity(false, 60_000);
    assert_eq!(dismiss.fire(61_000).as_deref(), Some("a"));
    // A scroll capture or "New capture" runs.
    dismiss.arm("b", 1, 0);
    dismiss.hold();
    dismiss.activity(false, 500);
    assert_eq!(dismiss.fire(60_000), None);
    dismiss.release(60_000);
    assert_eq!(dismiss.fire(60_999), None);
    assert_eq!(dismiss.fire(61_000).as_deref(), Some("b"));
}

#[test]
fn a_long_picture_that_cannot_be_copied_is_said_so() {
    let fake = Fake {
        no_copy: true,
        ..Fake::default()
    };
    let settings = json!({ "capture": { "autoCopy": true } });
    let kept = deliver_to_preview(&fake, &settings, Some("Long"), &|| false, || Preview::Shown);
    let saved = Delivered::Kept {
        saved: Some("/pictures/Long.png".into()),
        unsaved: false,
    };
    assert_eq!(kept, saved);
    assert_eq!(
        *fake.log.borrow(),
        [
            "copy",
            "notify Screenshot not copied: Use Copy in the preview.",
            "save Long"
        ]
    );
}

#[test]
fn a_later_capture_or_closing_the_studio_ends_a_capture() {
    let captures = Captures::default();
    // A screenshot is asked for by voice and taken, then "New capture": the voice one does not replace it.
    let seen = captures.latest();
    let newer = captures.ask();
    assert!(captures.follow(seen).is_none());
    assert!(!captures.ended(newer));
    // One taken after it takes its place.
    let voice = captures.follow(captures.latest()).unwrap();
    assert!(captures.ended(newer));
    // Closing an earlier preview ends "New capture", not the voice screenshot's preview.
    captures.close();
    assert!(!captures.ended(voice));
    let asked = captures.ask();
    assert!(captures.ended(voice));
    captures.close();
    assert!(captures.ended(asked));
}

#[test]
fn a_new_capture_takes_its_place_as_it_is_asked_for() {
    let captures = Captures::default();
    let scroll = captures.scroll();
    // While a window is scrolled, it only finishes the scrolling.
    assert!(captures.admit().is_none());
    assert!(captures.finishing(scroll));
    captures.scrolled(scroll);
    // In the order they are asked for, whatever order they are taken in.
    let first = captures.admit().unwrap();
    let second = captures.admit().unwrap();
    assert!(captures.ended(first));
    assert!(!captures.ended(second));
}

#[test]
fn new_capture_during_a_scroll_capture_ends_it_and_takes_none() {
    let captures = Captures::default();
    assert!(!captures.finish_scroll());
    let scroll = captures.scroll();
    assert!(!captures.finishing(scroll));
    // The screenshot key: the scrolling ends with what it has, and nothing supersedes it.
    assert!(captures.finish_scroll());
    assert!(captures.finishing(scroll));
    assert!(!captures.ended(scroll));
    captures.scrolled(scroll);
    assert!(!captures.finish_scroll());
}

#[test]
fn capture_studio_never_writes_over_the_picture_as_taken_and_deletes_what_it_wrote() {
    let fake = Fake::default();
    let png = |n: u8| [b"\x89PNG\r\n\x1a\n".as_slice(), &[n]].concat();
    let picture = Picture {
        png: png(0),
        width: 1,
        height: 1,
        shows: None,
        asked: 0,
    };
    let saved = Some("/pictures/shot.png".to_string());
    let mut session = Session::new("s".to_string(), picture, saved, NOW);
    let as_taken = session.save(None, "Beekeeper", &fake);
    assert_eq!(as_taken["path"], "/pictures/shot.png");
    // An edit gets a file of its own, which later edits write over.
    let edited = session.save(Some(&png(1)), "Beekeeper", &fake);
    assert_eq!(edited["path"], "/pictures/Beekeeper.png");
    assert_eq!(session.save(Some(&png(2)), "Beekeeper", &fake)["ok"], true);
    assert_eq!(
        session.save(Some(b"GIF89a"), "Beekeeper", &fake)["ok"],
        false
    );
    assert_eq!(session.delete(&fake, &|| false, &|| false)["ok"], true);
    assert_eq!(session.delete(&fake, &|| false, &|| false)["ok"], false);
    assert_eq!(
        *fake.log.borrow(),
        [
            "save Beekeeper",
            "overwrite /pictures/Beekeeper.png",
            "trash /pictures/shot.png",
            "trash /pictures/Beekeeper.png",
        ]
    );
    // "Set as wallpaper" takes the picture as the page shows it, and nothing that is none.
    let never = || false;
    assert_eq!(
        session.wallpaper(Some(&png(3)), "now", &fake, &never)["ok"],
        true
    );
    assert_eq!(
        session.wallpaper(Some(b"GIF89a"), "then", &fake, &never)["ok"],
        false
    );
    // In read-only mode nothing is set, also when it is switched on while the picture is written.
    assert_eq!(
        session.wallpaper(None, "later", &fake, &|| true)["ok"],
        false
    );
    let asked = Cell::new(false);
    let meanwhile = || asked.replace(true);
    assert_eq!(
        session.wallpaper(None, "later", &fake, &meanwhile)["ok"],
        false
    );
    assert_eq!(fake.log.borrow()[4..], ["wallpaper now 3"]);
    // "Save as" offers the file of the version shown, and writes only a .png that was chosen.
    assert_eq!(session.written(false), None);
    let shown = session.shown(Some(&png(4))).unwrap();
    assert_eq!(
        save_chosen(&shown, "/home/me/a.PNG", &fake, &never, &never)["ok"],
        true
    );
    assert_eq!(
        save_chosen(&shown, "/home/me/a.jpg", &fake, &never, &never)["ok"],
        false
    );
    // Read-only mode switched on, or "stop", while the dialog was open: nothing is written.
    let now = || true;
    assert_eq!(
        save_chosen(&shown, "/home/me/b.png", &fake, &now, &never)["ok"],
        false
    );
    assert_eq!(
        save_chosen(&shown, "/home/me/c.png", &fake, &never, &now)["ok"],
        false
    );
    assert_eq!(session.shown(Some(b"GIF89a")), None);
    assert_eq!(fake.log.borrow()[5..], ["write /home/me/a.PNG"]);
}

#[test]
fn capture_studio_saves_into_the_folder_set_for_screenshots_and_the_command_does_not() {
    let fake = Fake::default();
    send(&fake, &Kept::default(), "take a screenshot", &json!({}));
    assert_eq!(fake.studio_saves.get(), 0);
    deliver_new(&fake, &json!({}), &Captures::default(), &|| false);
    deliver_to_preview(&fake, &json!({}), Some("Long"), &|| false, || {
        Preview::Shown
    });
    let mut session = Session::new("s".to_string(), small_picture(), None, NOW);
    session.save(None, "Beekeeper", &fake);
    session.save(Some(&small_picture().png), "Beekeeper", &fake);
    assert_eq!(fake.studio_saves.get(), 4);

    // The folder of the settings is taken only when it is a usable absolute path.
    let folder = |text: &str| capture_folder(&json!({ "capture": { "saveFolder": text } }));
    let root = std::env::temp_dir();
    let shots = root.join("Shots");
    let spaced = format!(" {}{} ", shots.display(), std::path::MAIN_SEPARATOR);
    assert_eq!(folder(&spaced), Some(shots.clone()));
    let roundabout = root.join("a").join("..").join("Shots");
    assert_eq!(folder(&roundabout.display().to_string()), Some(shots));
    let control = format!("{}\u{1}x", root.join("a").display());
    for unusable in ["", "Shots", "..", control.as_str()] {
        assert_eq!(folder(unusable), None, "{unusable}");
    }
}

#[test]
fn a_file_at_a_root_is_never_searched_on_the_web() {
    for text in [
        r"read \a",
        r"open \x",
        "read /x",
        r"read \a:private",
        "read /$payroll",
        "open /+medical",
        "read /[payroll]",
        r"read \[payroll]",
        r"open \+medical",
        r"read \$payroll",
        "read /x/secret-payroll",
        "read /private-report.txt",
        "read /x:private-medical-records",
        r"read \x:private-medical-records",
        "read the file /[payroll]",
        "open file /$payroll",
        r#"read "/[payroll]""#,
        // c-sec 170127: words that describe the file, in a folder of the system, typed with its capitals.
        r"read the error log C:\ProgramData\Acme\deal-price-917.log",
        // c-adv 233842: names that look like a pattern's escapes are files when they are read.
        r"read the file at \u2026",
        r"read the file \t",
        r"open \d",
    ] {
        let fake = Fake::default();
        let result = send(&fake, &Kept::default(), text, &json!({}));
        assert!(fake.log.borrow().is_empty(), "{text}: {result}");
    }
    // A question about a pattern is still searched.
    let fake = Fake::default();
    send(&fake, &Kept::default(), r"explain \d+ in regex", &json!({}));
    assert_eq!(fake.log.borrow().len(), 1);
}

#[test]
fn keep_questions_on_this_pc_searches_nothing_that_was_not_asked_for() {
    let fake = Fake::default();
    let settings = json!({ "ai": { "localOnly": true } });
    let result = send(
        &fake,
        &Kept::default(),
        "explain the meaning of this confidential project codename",
        &settings,
    );
    assert_eq!(
        result["cards"][0]["title"],
        "Keep questions on this PC is on"
    );
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn a_search_of_the_users_own_things_is_never_the_webs() {
    let fake = Fake::default();
    // The app reads them as its local search (not ported yet: refused), a file search and a search of the notes.
    for text in [
        "search my pc for payroll",
        "find payroll in my documents",
        "search my private medical notes",
        // macOS and Linux paths.
        "summarize /home/alice/work/payroll.pdf",
        "summarize /Users/alice/work/payroll.pdf",
    ] {
        let result = send(&fake, &Kept::default(), text, &json!({}));
        assert_ne!(result["cards"][0]["kind"], "search", "{text}");
    }
    assert!(fake.log.borrow().is_empty());
    // The refusal suggests nothing that would only be refused again.
    let refused = send(
        &fake,
        &Kept::default(),
        "find my tax report on this PC",
        &json!({}),
    );
    let detail = refused["cards"][0]["detail"].as_str().unwrap_or_default();
    assert!(!detail.contains("search everything"), "{detail}");
}

#[test]
fn an_app_is_opened_asked_about_or_not_found() {
    let fake = Fake::default();
    let kept = Kept::default();
    let settings = json!({});
    let opened = send(&fake, &kept, "open chrome", &settings);
    assert_eq!(opened["cards"][0]["title"], "Opening Google Chrome");
    // Two apps are as close: a question, and its button picks among what was offered.
    let asked = send(&fake, &kept, "open visual studio", &settings);
    assert_eq!(asked["cards"][0]["title"], "Which one did you mean?");
    let button = &asked["cards"][0]["actions"][1];
    assert_eq!(button["label"], "Open Visual Studio Installer");
    let picked = send(&fake, &kept, button["text"].as_str().unwrap(), &settings);
    assert_eq!(
        picked["cards"][0]["title"],
        "Opening Visual Studio Installer"
    );
    // No app of the name: a site of it, or a web search offered.
    send(&fake, &kept, "open youtube", &settings);
    let missing = send(&fake, &kept, "open zzqxv", &settings);
    assert_eq!(missing["cards"][0]["title"], "I couldn't find \"zzqxv\"");
    assert_eq!(
        *fake.log.borrow(),
        [
            "launch Google Chrome.lnk",
            "launch Visual Studio Installer.lnk",
            "open https://www.youtube.com/",
        ]
    );
}

#[test]
fn an_offered_apps_button_still_means_it_after_other_requests_and_is_never_searched() {
    let fake = Fake {
        long_named_apps: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let asked = send(&fake, &kept, "open review suite", &json!({}));
    let button = &asked["cards"][0]["actions"][0];
    let text = button["text"].as_str().unwrap().to_string();
    let name = button["label"].as_str().unwrap().replace("Open ", "");
    send(&fake, &kept, "what time is it", &json!({}));
    send_from(&fake, &kept, "chip", &text, &json!({}));
    assert_eq!(*fake.log.borrow(), [format!("launch {name}.lnk")]);
    // Long after its question, the button opens nothing and searches nothing.
    kept.at.set(11 * 60_000);
    let old = send_from(&fake, &kept, "chip", &text, &json!({}));
    assert_eq!(old["cards"][0]["title"], "I can't find that app any more");
    assert_eq!(fake.log.borrow().len(), 1);
}

#[test]
fn an_app_is_not_called_absent_while_some_could_not_be_listed() {
    let fake = Fake {
        unlisted: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let missing = send(&fake, &kept, "open zzqxv", &json!({}));
    assert_eq!(
        missing["cards"][0]["title"], "I couldn't look through your apps",
        "{missing}"
    );
    send(&fake, &kept, "open chrome", &json!({}));
    assert_eq!(*fake.log.borrow(), ["launch Google Chrome.lnk"]);
}

#[test]
fn an_offered_app_called_browser_is_opened_by_its_button() {
    let fake = Fake {
        browser_app: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let offered = send(&fake, &kept, "open brow", &json!({}));
    let text = offered["cards"][0]["actions"][0]["text"].as_str().unwrap();
    assert_eq!(text, "open browser", "{offered}");
    send(&fake, &kept, text, &json!({}));
    assert_eq!(*fake.log.borrow(), ["launch Browser.lnk"]);
}

#[test]
fn a_spoken_choice_does_not_forgive_a_misheard_verb() {
    let fake = Fake::default();
    let kept = Kept::default();
    let asked = send(&fake, &kept, "open visual studio", &json!({}));
    assert_eq!(asked["cards"][0]["title"], "Which one did you mean?");
    send_from(
        &fake,
        &kept,
        "voice",
        "lunch visual studio installer",
        &json!({}),
    );
    assert!(fake.log.borrow().is_empty());
    send(&fake, &kept, "open visual studio", &json!({}));
    send(&fake, &kept, "lunch visual studio installer", &json!({}));
    assert_eq!(*fake.log.borrow(), ["launch Visual Studio Installer.lnk"]);
}

#[test]
fn an_app_that_does_not_close_is_ended_only_after_a_yes() {
    let fake = Fake::default();
    let kept = Kept::default();
    let settings = json!({});
    let closed = send(&fake, &kept, "close chrome", &settings);
    assert_eq!(closed["cards"][0]["title"], "Closed Google Chrome");
    let ask = || {
        let asked = send(&fake, &kept, "close word", &settings);
        assert_eq!(asked["cards"][0]["kind"], "confirm");
        assert_eq!(asked["cards"][0]["title"], "Word didn't close");
        asked["cards"][0]["confirmId"].as_str().unwrap().to_string()
    };
    let id = ask();
    let refused = yes(&fake, &kept, &id, true);
    assert_eq!(refused["status"], "failed");
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .contains("Read-only mode is on")
    );
    // The same question, answered twice, ends the app once.
    let id = ask();
    let executed = json!({ "status": "executed" });
    assert_eq!(yes(&fake, &kept, &id, false), executed);
    assert_eq!(yes(&fake, &kept, &id, false), executed);
    let id = ask();
    send(&fake, &kept, "stop", &settings);
    assert_eq!(
        yes(&fake, &kept, &id, false),
        json!({ "status": "unknown" })
    );
    let gone = send(&fake, &kept, "close zzqxv", &settings);
    assert_eq!(gone["cards"][0]["title"], "Zzqxv isn't running");
    assert_eq!(
        *fake.log.borrow(),
        [
            "close chrome",
            "close WINWORD",
            "close WINWORD",
            "end WINWORD",
            "close WINWORD",
        ]
    );
}

#[test]
fn esc_while_the_apps_are_listed_opens_nothing() {
    let kept = Kept::default();
    let fake = Fake {
        esc: Some(kept.stops.clone()),
        ..Fake::default()
    };
    let result = send(&fake, &kept, "open chrome", &json!({}));
    assert_eq!(result["cards"], json!([]));
    assert!(fake.log.borrow().is_empty());
}

/// A question whether to force close two programs, asked as "c".
fn ask_to_end_two(kept: &Kept) {
    let target = |pid| RunningProcess {
        pid,
        name: "WINWORD".to_string(),
        title: "Report - Word".to_string(),
    };
    kept.confirms.lock().unwrap().ask(
        "c".to_string(),
        NOW,
        Pending::ForceClose {
            name: "Word".to_string(),
            targets: vec![target(20), target(21)],
        },
    );
}

/// Only Esc, "stop" and its Cancel end a force close that was said yes to, as SECURITY.md says.
#[test]
fn a_newer_request_does_not_end_a_force_close_said_yes_to() {
    let kept = Kept::default();
    let fake = Fake::default();
    ask_to_end_two(&kept);
    // Another request comes before each program is ended.
    let a_request_comes = || {
        kept.stops.request();
        false
    };
    let answer = with_machine(
        &fake,
        &kept,
        &kept.stops.confirmed(),
        &a_request_comes,
        |machine| confirm("c", machine),
    );
    assert_eq!(answer["status"], "executed", "{answer}");
    assert_eq!(*fake.log.borrow(), ["end WINWORD", "end WINWORD"]);
}

#[test]
fn a_stop_during_a_force_close_ends_no_more_programs() {
    let kept = Kept::default();
    let fake = Fake {
        esc: Some(kept.stops.clone()),
        ..Fake::default()
    };
    ask_to_end_two(&kept);
    let answer = yes(&fake, &kept, "c", false);
    assert_eq!(answer["status"], "stopped");
    assert_eq!(*fake.log.borrow(), ["end WINWORD"]);
}

#[test]
fn cancel_ends_the_rest_of_a_force_close_that_runs() {
    let kept = Kept::default();
    let fake = Fake {
        cancel: Some(Arc::clone(&kept.confirms)),
        ..Fake::default()
    };
    ask_to_end_two(&kept);
    let answer = yes(&fake, &kept, "c", false);
    assert_eq!(answer["status"], "stopped", "{answer}");
    assert_eq!(*fake.log.borrow(), ["end WINWORD"]);
}

#[test]
fn a_close_that_was_stopped_leaves_no_question_behind() {
    let kept = Kept::default();
    let fake = Fake {
        esc: Some(kept.stops.clone()),
        ..Fake::default()
    };
    let result = send(&fake, &kept, "close word", &json!({}));
    assert_eq!(result["cards"], json!([]));
    assert_eq!(kept.confirms.lock().unwrap().cancel(None), 0);
}

#[test]
fn read_only_switched_on_during_a_force_close_ends_no_more_programs() {
    let kept = Kept::default();
    let fake = Fake::default();
    ask_to_end_two(&kept);
    let after_the_first = || !fake.log.borrow().is_empty();
    let ticket = kept.stops.confirmed();
    let answer = with_machine(&fake, &kept, &ticket, &after_the_first, |machine| {
        confirm("c", machine)
    });
    assert_eq!(answer["status"], "failed", "{answer}");
    assert_eq!(*fake.log.borrow(), ["end WINWORD"]);
}

#[test]
fn read_only_switched_on_while_a_yes_waits_for_a_book_changes_nothing() {
    let fake = Fake::default();
    let kept = Kept::default();
    let settings = json!({});
    send(&fake, &kept, "set a timer for 5 minutes", &settings);
    send(&fake, &kept, "take a note buy milk", &settings);
    let timers = send_from(&fake, &kept, "voice", "cancel all timers", &settings);
    let note = send_from(&fake, &kept, "voice", "delete my last note", &settings);
    // True only while a book is held: read-only mode came on while the yes waited for it.
    let held = || kept.timers.try_lock().is_err() || kept.notes.try_lock().is_err();
    for asked in [timers, note] {
        let id = asked["cards"][0]["confirmId"].as_str().unwrap();
        let ticket = kept.stops.confirmed();
        let answer = with_machine(&fake, &kept, &ticket, &held, |machine| confirm(id, machine));
        assert_eq!(answer["status"], "failed", "{answer}");
    }
    assert_eq!(kept.timers.lock().unwrap().list(NOW).len(), 1);
    assert_eq!(kept.notes.lock().unwrap().list(None, 9).1, 1);
}

#[test]
fn what_is_said_aloud_asks_before_it_deletes_a_note_or_cancels_every_timer() {
    let fake = Fake::default();
    let kept = Kept::default();
    let settings = json!({});
    let said = |text: &str| send_from(&fake, &kept, "voice", text, &settings);
    let id = |asked: &Value| {
        assert_eq!(asked["cards"][0]["kind"], "confirm", "{asked}");
        asked["cards"][0]["confirmId"].as_str().unwrap().to_string()
    };
    let timers = || kept.timers.lock().unwrap().list(NOW).len();
    said("set a timer for 5 minutes");
    said("set a timer for 10 minutes");
    let asked = said("cancel all timers");
    assert_eq!(asked["cards"][0]["title"], "Cancel all 2 timers?");
    assert_eq!(timers(), 2);
    // One set after the question stays.
    said("set a timer for 15 minutes");
    let done = yes(&fake, &kept, &id(&asked), false);
    assert_eq!(done["card"]["title"], "Cancelled 2 timers");
    assert_eq!(timers(), 1);

    said("take a note buy milk");
    let asked = said("delete my last note");
    assert_eq!(asked["cards"][0]["detail"], "buy milk");
    said("take a note call mom");
    let refused = yes(&fake, &kept, &id(&asked), false);
    assert_eq!(refused["status"], "failed");
    assert_eq!(kept.notes.lock().unwrap().list(None, 9).1, 2);
    let asked = said("delete my last note");
    let done = yes(&fake, &kept, &id(&asked), false);
    assert_eq!(done["card"]["detail"], "call mom");
    assert_eq!(kept.notes.lock().unwrap().list(None, 9).1, 1);

    // Typed, it is done at once.
    let typed = send(&fake, &kept, "cancel all timers", &settings);
    assert_eq!(typed["cards"][0]["title"], "Cancelled your timer");
}

#[test]
fn a_newer_request_ends_the_one_before_but_no_yes() {
    let stops = Stops::default();
    let first = stops.request();
    let yes = stops.confirmed();
    let second = stops.request();
    assert!(first.ended() && !second.ended() && !yes.ended());
    stops.stop();
    assert!(second.ended() && yes.ended());
}

#[test]
fn what_plays_is_controlled_and_windows_are_closed_and_gone_to() {
    let fake = Fake::default();
    let kept = Kept::default();
    let paused = send(&fake, &kept, "pause", &json!({}));
    assert_eq!(paused["cards"][0]["title"], "Paused");
    // Nothing is said over what plays.
    assert!(paused.get("speech").is_none());
    let closed = send(&fake, &kept, "close this window", &json!({}));
    assert_eq!(closed["cards"][0]["title"], "Closing notepad");
    let switched = send(&fake, &kept, "switch to chrome", &json!({}));
    assert_eq!(switched["cards"][0]["title"], "chrome");
    assert_eq!(switched["closeNow"], true);
    let missing = send(&fake, &kept, "switch to spotify", &json!({}));
    assert_eq!(missing["cards"][0]["title"], "spotify is not open");
    let read_only = json!({ "guardian": { "readOnly": true } });
    let refused = send(&fake, &kept, "next song", &read_only);
    assert_eq!(refused["cards"][0]["title"], "Read-only mode is on");
    assert_eq!(
        *fake.log.borrow(),
        ["media Pause", "close noted", "activate chrome"]
    );
}

#[test]
fn a_change_that_is_not_on_the_disk_is_not_called_done() {
    let fake = Fake::default();
    let kept = Kept {
        full_disk: true,
        ..Kept::default()
    };
    let titles = |result: &Value| {
        result["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| card["title"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>()
    };
    let note = send(&fake, &kept, "take a note buy milk", &json!({}));
    assert_eq!(titles(&note), ["Not saved yet"]);
    assert_eq!(note["speech"], "I couldn't save that yet.");
    // The timer counts down, and is said not to be saved.
    let timer = send(&fake, &kept, "set a timer for 5 minutes", &json!({}));
    assert_eq!(timer["cards"][0]["kind"], "timer");
    assert_eq!(titles(&timer).last().unwrap(), "Not saved yet");
    // What changes nothing needs no disk.
    let time = send(&fake, &kept, "what time is it", &json!({}));
    assert_ne!(time["speech"], "I couldn't save that yet.");
    // A lock that clears is no failure.
    let held = Kept {
        held_once: Cell::new(true),
        ..Kept::default()
    };
    let note = send(&fake, &held, "take a note buy bread", &json!({}));
    assert_eq!(titles(&note), ["Note saved"]);
}

#[test]
fn a_late_answer_does_not_become_the_latest_question() {
    let fake = Fake::default();
    let kept = Kept::default();
    // The time was asked before "take a note" and answered after it, both in the same millisecond.
    let older = kept.stops.request();
    let newer = kept.stops.request();
    for (ticket, text) in [(&newer, "take a note"), (&older, "what time is it")] {
        with_machine(&fake, &kept, ticket, &|| false, |machine| {
            submit(
                &json!({ "text": text, "source": "text" }),
                &json!({}),
                machine,
            )
        })
        .unwrap();
    }
    let answered = send(&fake, &kept, "buy milk", &json!({}));
    assert_eq!(answered["cards"][0]["title"], "Note saved");
}

#[test]
fn read_only_switched_on_while_a_change_is_looked_for_is_what_is_told() {
    for text in [
        "set brightness to 30",
        "open youtube in brave",
        "search for cats in firefox",
    ] {
        let read_only = Arc::new(AtomicBool::new(false));
        let fake = Fake {
            read_only_while_looking: Some(Arc::clone(&read_only)),
            ..Fake::default()
        };
        let kept = Kept::default();
        let now = || read_only.load(Ordering::SeqCst);
        let result = with_machine(&fake, &kept, &kept.stops.request(), &now, |machine| {
            submit(
                &json!({ "text": text, "source": "text" }),
                &json!({}),
                machine,
            )
        })
        .unwrap();
        let titles: Vec<&str> = result["cards"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|card| card["title"].as_str())
            .collect();
        assert_eq!(titles, ["Read-only mode is on"], "{text}");
        assert!(fake.log.borrow().is_empty(), "{text}");
    }
}

#[test]
fn read_only_switched_on_while_a_change_waits_stops_it() {
    let fake = Fake::default();
    let mut kept = Kept::default();
    let settings = json!({});
    send(&fake, &kept, "take a note buy milk", &settings);
    send(&fake, &kept, "set a timer for 10 minutes", &settings);
    send(&fake, &kept, "delete all my notes", &settings);
    for text in [
        "yes",
        "delete the last note",
        "take a note eggs",
        "cancel the timer",
        "open chrome",
        "close chrome",
        "set a timer for 5 minutes",
        "set an alarm for 7 am",
        "remind me in 10 minutes to call mom",
    ] {
        kept.switched_on = Some(Cell::new(false));
        let refused = send(&fake, &kept, text, &settings);
        assert_eq!(
            refused["cards"][0]["title"], "Read-only mode is on",
            "{text}"
        );
    }
    let notes = kept.notes.lock().unwrap().list(None, 10);
    assert_eq!((notes.0[0].text.as_str(), notes.1), ("buy milk", 1));
    assert_eq!(kept.timers.lock().unwrap().list(NOW).len(), 1);
}

/// The Electron app's files of one workflow of these steps, run by "morning routine".
fn saved_morning(steps: Value) -> (String, String) {
    let records = json!([{ "id": "w1", "workflow": {
        "name": "Morning", "params": [{ "name": "level", "default": 30 }], "steps": steps } }]);
    (
        json!({ "version": 1, "records": records }).to_string(),
        json!({ "version": 1, "phrases": { "w1": "Morning routine, please" } }).to_string(),
    )
}

#[test]
fn a_stopped_workflow_asks_nothing_and_leaves_no_skipped_step_to_follow() {
    let step = |tool: &str, args: Value| json!({ "id": tool, "tool": tool, "args": args, "maxRisk": "low" });
    let open = step("open_app", json!({ "name": "chrome" }));
    let on = json!({ "workflows": { "enabled": true } });

    // Stopped while the steps were judged: the window never comes up.
    let kept = Kept::default();
    let fake = Fake {
        workflows: Some(saved_morning(json!([open.clone()]))),
        yes_in_window: true,
        esc: Some(kept.stops.clone()),
        ..Fake::default()
    };
    send(&fake, &kept, "morning routine", &on);
    assert!(fake.log.take().is_empty());

    // Stopped by the first step: the second is nothing for "open that in brave" to open.
    let kept = Kept::default();
    let search = step("search_web", json!({ "query": "unreached tail" }));
    let fake = Fake {
        workflows: Some(saved_morning(json!([open, search]))),
        yes_in_window: true,
        launch_stopped: Some(kept.stops.clone()),
        ..Fake::default()
    };
    send(&fake, &kept, "morning routine", &on);
    send(&fake, &kept, "open that in brave", &on);
    // Asked about, and only the launch was done: the skipped search is nothing to open.
    assert_eq!(fake.log.take()[1..], ["launch Google Chrome.lnk"]);
}

#[test]
fn a_timer_of_a_later_step_starts_when_the_step_is_reached() {
    let step = |tool: &str, args: Value| json!({ "id": tool, "tool": tool, "args": args, "maxRisk": "low" });
    let kept = Kept::default();
    let fake = Fake {
        workflows: Some(saved_morning(json!([
            step("open_app", json!({ "name": "chrome" })),
            step("start_timer", json!({ "seconds": 60 })),
        ]))),
        yes_in_window: true,
        launch_ms: 60,
        ..Fake::default()
    };
    let on = json!({ "workflows": { "enabled": true } });
    send(&fake, &kept, "morning routine", &on);
    let timer = kept.timers.lock().unwrap().list(NOW).remove(0);
    assert!(
        timer.ends_at >= (NOW + 60 + 60_000) as f64,
        "{}",
        timer.ends_at
    );
}

#[test]
fn a_workflow_question_says_how_much_and_on_which_day() {
    let asked = |tool: &str, args: Value| {
        let step = json!({ "id": tool, "tool": tool, "args": args, "maxRisk": "low" });
        let fake = Fake {
            workflows: Some(saved_morning(json!([step]))),
            ..Fake::default()
        };
        let on = json!({ "workflows": { "enabled": true } });
        send(&fake, &Kept::default(), "morning routine", &on);
        let log = fake.log.take();
        log[0]
            .strip_prefix("ask Run \"Morning\"? ")
            .unwrap()
            .to_string()
    };
    for (amount, said) in [
        (1, "1. turn the volume up by 1%"),
        (100, "1. turn the volume up by 100%"),
    ] {
        let question = asked("set_volume", json!({ "action": "up", "amount": amount }));
        assert_eq!(question, said);
    }
    for (at, said) in [
        (
            "2026-06-22T11:00:00Z",
            "1. set an alarm for Mon 22 Jun 11:00",
        ),
        (
            "2026-07-20T11:00:00Z",
            "1. set an alarm for Mon 20 Jul 11:00",
        ),
        (
            "2027-06-21T11:00:00Z",
            "1. set an alarm for Mon 21 Jun 2027 11:00",
        ),
    ] {
        assert_eq!(asked("set_alarm", json!({ "at": at })), said);
    }
    let repeating = json!({ "at": "2026-06-22T07:00:00Z", "repeating": true });
    assert_eq!(
        asked("set_alarm", repeating),
        "1. set an alarm for Mon 22 Jun 07:00, once only"
    );
    assert_eq!(
        asked("calculate", json!({ "expression": "17 * 23" })),
        "1. calculate 17 * 23"
    );
}

#[test]
fn a_saved_workflow_runs_by_its_phrase_after_a_yes() {
    let saved = saved_morning;
    let step = |tool: &str, args: Value| json!({ "id": tool, "tool": tool, "args": args, "maxRisk": "low" });
    let volume = step(
        "set_volume",
        json!({ "action": "set", "percent": { "param": "level" } }),
    );
    let morning = |yes_in_window| Fake {
        workflows: Some(saved(json!([
            step("open_app", json!({ "name": "chrome" })),
            volume.clone(),
        ]))),
        yes_in_window,
        ..Fake::default()
    };
    let fake = morning(true);
    let kept = Kept::default();
    let on = json!({ "workflows": { "enabled": true } });

    let off = send(&fake, &kept, "morning routine", &json!({}));
    assert_eq!(off["cards"][0]["confirmId"], Value::Null, "{off}");
    fake.log.borrow_mut().clear();

    // Asked in a window of the system, not by a card that a page could press.
    let done = send(&fake, &kept, "morning routine", &on);
    let titles: Vec<&Value> = done["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["title"])
        .collect();
    assert_eq!(titles, ["Opening Google Chrome", "Volume 30%"], "{done}");
    let log = fake.log.take();
    assert!(log[0].starts_with("ask Run \"Morning\"? "), "{log:?}");
    assert_eq!(log[1..], ["launch Google Chrome.lnk", "set 30"]);

    let no = morning(false);
    let cancelled = send(&no, &kept, "morning routine", &on);
    assert_eq!(cancelled["cards"][0]["title"], "Cancelled", "{cancelled}");
    assert_eq!(no.log.borrow().len(), 1);

    // Guardian's "never" holds for every step: none is asked about or done.
    let never = json!({ "workflows": { "enabled": true },
        "guardian": { "appRules": [{ "app": "Google Chrome", "access": "never" }] } });
    let refused = send(&fake, &kept, "morning routine", &never);
    assert_eq!(
        refused["cards"][0]["title"], "I did not run \"Morning\"",
        "{refused}"
    );

    // Read-only mode: nothing is asked.
    let locked = json!({ "workflows": { "enabled": true }, "guardian": { "readOnly": true } });
    let read_only = send(&fake, &kept, "morning routine", &locked);
    assert_eq!(read_only["cards"][0]["title"], "Read-only mode is on");

    // A private session runs none.
    let private = Kept {
        private: true,
        ..Kept::default()
    };
    let hidden = send(&fake, &private, "morning routine", &on);
    assert_eq!(
        hidden["cards"][0]["title"], "I did not run \"Morning\"",
        "{hidden}"
    );
    assert!(fake.log.borrow().is_empty());

    // A tool that only the Electron app has.
    let other = Fake {
        workflows: Some(saved(json!([volume, step("run_command", json!({}))]))),
        yes_in_window: true,
        ..Fake::default()
    };
    let elsewhere = send(&other, &kept, "morning routine", &on);
    assert_eq!(
        elsewhere["cards"][0]["title"], "I did not run \"Morning\"",
        "{elsewhere}"
    );
    assert!(other.log.borrow().is_empty());

    // A step that was approved to look only changes nothing.
    let mut looking = volume;
    looking["maxRisk"] = "observe".into();
    let watcher = Fake {
        workflows: Some(saved(json!([looking]))),
        yes_in_window: true,
        ..Fake::default()
    };
    send(&watcher, &kept, "morning routine", &on);
    assert!(watcher.log.borrow().is_empty());

    // Text that would cut, break or turn around a line of the window: nothing is asked or run.
    for query in ["cats\u{0}", "cats\nOK runs these steps.", "\u{202e}cats"] {
        let hiding = Fake {
            workflows: Some(saved(json!([
                step("search_web", json!({ "query": query })),
                step("open_website", json!({ "address": "example.com" })),
            ]))),
            yes_in_window: true,
            ..Fake::default()
        };
        let answer = send(&hiding, &kept, "morning routine", &on);
        assert_eq!(answer["cards"][0]["title"], "I did not run \"Morning\"");
        assert!(hiding.log.borrow().is_empty(), "{query:?}");
    }

    // A timer starts at the yes, not at the question, and what a step keeps is saved before it is said to be done.
    let timed = Fake {
        workflows: Some(saved(json!([
            step("start_timer", json!({ "seconds": 60 })),
            step("add_note", json!({ "text": "tea" })),
        ]))),
        yes_in_window: true,
        window_open_ms: 40,
        ..Fake::default()
    };
    let slow = Kept {
        full_disk: true,
        ..Kept::default()
    };
    let answer = send(&timed, &slow, "morning routine", &on);
    let timer = &slow.timers.lock().unwrap().list(NOW)[0];
    assert!(
        timer.started_at >= (NOW + 40) as f64,
        "{}",
        timer.started_at
    );
    let titles: Vec<&str> = answer["cards"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|card| card["title"].as_str())
        .collect();
    assert!(titles.contains(&"Not saved yet"), "{answer}");
    // Each step's answer is kept: a calculation's result, a timer's card, and a second step's buttons.
    let both = Fake {
        workflows: Some(saved(json!([
            step("open_app", json!({ "name": "review suite" })),
            step("calculate", json!({ "expression": "6 * 7" })),
        ]))),
        yes_in_window: true,
        long_named_apps: true,
        ..Fake::default()
    };
    let fresh = Kept::default();
    let answer = send(&both, &fresh, "morning routine", &on);
    let cards = answer["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2, "{answer}");
    assert_eq!(cards[1]["resultText"], "42", "{answer}");
    let button = &cards[0]["actions"][0];
    send_from(
        &both,
        &fresh,
        "chip",
        button["text"].as_str().unwrap(),
        &json!({}),
    );
    assert!(
        both.log
            .borrow()
            .last()
            .is_some_and(|last| last.starts_with("launch Review Suite")),
        "{:?}",
        both.log.borrow()
    );

    // A stop during the first step: the website that never opened is not what "that" means.
    let kept = Kept::default();
    let halted = Fake {
        workflows: Some(saved(json!([
            step("open_app", json!({ "name": "chrome" })),
            step("open_website", json!({ "address": "example.com" })),
        ]))),
        yes_in_window: true,
        launch_stopped: Some(kept.stops.clone()),
        ..Fake::default()
    };
    send(&halted, &kept, "morning routine", &on);
    send(&halted, &kept, "open that in brave", &json!({}));
    let log = halted.log.borrow();
    assert!(
        log.iter()
            .all(|line| line.starts_with("ask ") || !line.contains("example.com")),
        "{log:?}"
    );
}

#[test]
fn a_recording_keeps_the_commands_that_ran_after_a_yes() {
    let on = json!({ "workflows": { "enabled": true } });
    let fake = Fake {
        keeps: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let started = send(&fake, &kept, "record a workflow", &on);
    assert_eq!(started["cards"][0]["title"], "Recording", "{started}");
    let volume = send(&fake, &kept, "set volume to 30", &on);
    assert_eq!(
        volume["cards"][1]["title"], "Recording · step 1",
        "{volume}"
    );
    send(&fake, &kept, "open chrome", &on);
    // A workflow can't lock the PC, and no secret is noted.
    let locked = send(&fake, &kept, "lock my pc", &on);
    assert_eq!(locked["cards"][1]["title"], "Not recorded", "{locked}");
    send(&fake, &kept, "take a note my password is hunter2", &on);
    fake.log.borrow_mut().clear();

    let saved = send(&fake, &kept, "save recording as Morning", &on);
    assert_eq!(saved["cards"][0]["title"], "Saved “Morning”", "{saved}");
    let asked = fake.log.borrow().join("\n");
    for line in [
        "| set the volume to 30%",
        "| open chrome",
        "Left out: 2 commands that a workflow can't hold.",
    ] {
        assert!(asked.contains(line), "{asked}");
    }
    assert!(!asked.contains("hunter2"), "{asked}");
    let workflow = fake.kept_workflows.borrow()[0].clone();
    assert_eq!(
        (&workflow["name"], &workflow["source"]),
        (&json!("Morning"), &json!("recorded"))
    );
    let steps: Vec<(&Value, &Value)> = workflow["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| (&step["tool"], &step["args"]))
        .collect();
    assert_eq!(
        steps,
        [
            (
                &json!("set_volume"),
                &json!({ "action": "set", "percent": 30 })
            ),
            (&json!("open_app"), &json!({ "name": "chrome" })),
        ]
    );
    let gone = send(&fake, &kept, "stop recording", &on);
    assert_eq!(gone["cards"][0]["title"], "Nothing is being recorded");
}

#[test]
fn a_saved_workflow_a_stop_or_a_private_session_adds_nothing_to_a_recording() {
    let on = json!({ "workflows": { "enabled": true } });
    let open =
        json!({ "id": "a", "tool": "open_app", "args": { "name": "chrome" }, "maxRisk": "low" });
    let fake = Fake {
        workflows: Some(saved_morning(json!([open]))),
        yes_in_window: true,
        ..Fake::default()
    };
    let kept = Kept::default();
    let off = send(&fake, &kept, "record a workflow", &json!({}));
    assert_eq!(off["cards"][0]["title"], "Workflows are off", "{off}");
    send(&fake, &kept, "record a workflow", &on);
    send(&fake, &kept, "morning routine", &on);
    assert!(fake.recording.lock().unwrap().steps().is_empty());
    send(&fake, &kept, "set volume to 30", &on);
    send(&fake, &kept, "stop", &on);
    send(&fake, &kept, "set volume to 50", &on);
    assert_eq!(fake.recording.lock().unwrap().steps().len(), 1);
    // Nothing is kept without a yes.
    let refused = send(&fake, &kept, "save recording", &on);
    assert_eq!(refused["cards"][0]["title"], "Not saved", "{refused}");
    assert!(fake.kept_workflows.borrow().is_empty());

    let private = Kept {
        private: true,
        ..Kept::default()
    };
    let refused = send(&fake, &private, "save recording", &on);
    assert_eq!(
        refused["cards"][0]["title"], "Not in a private session",
        "{refused}"
    );
    assert!(fake.recording.lock().unwrap().steps().is_empty());
}

#[test]
fn a_meeting_is_noted_summed_up_and_its_action_items_reminded() {
    let fake = Fake::default();
    let kept = Kept::default();
    let title = |answer: &Value| answer["cards"][0]["title"].as_str().unwrap().to_string();
    let off = send(&fake, &kept, "start a meeting", &json!({}));
    assert_eq!(title(&off), "Meetings and daily routines is off");
    let on = json!({ "tools": { "routines": true } });
    let started = send(&fake, &kept, "start a meeting for 30 minutes", &on);
    assert_eq!(title(&started), "Meeting started", "{started}");
    assert_eq!(
        started["cards"][0]["actions"][0]["text"],
        "focus for 30 minutes"
    );
    send(&fake, &kept, "meeting note: We ship on Friday", &on);
    let item = send(&fake, &kept, "action item: send the Report", &on);
    assert_eq!(item["cards"][0]["detail"], "send the Report", "{item}");
    let summary = send(&fake, &kept, "end the meeting", &on);
    let markdown = summary["cards"][0]["markdown"].as_str().unwrap();
    assert!(
        markdown.contains("- We ship on Friday") && markdown.contains("1. send the Report"),
        "{markdown}"
    );
    assert_eq!(
        summary["speech"],
        "The meeting is over: 1 note and 1 action item."
    );
    let button = summary["cards"][0]["actions"][0]["text"].as_str().unwrap();
    let reminded = send_from(&fake, &kept, "chip", button, &on);
    assert_eq!(
        title(&reminded),
        "I'll remind you tomorrow at 9:00 AM",
        "{reminded}"
    );
    let again = send_from(&fake, &kept, "chip", button, &on);
    assert_eq!(title(&again), "That reminder is set already");
    let day = send(&fake, &kept, "wrap up my day", &on);
    let markdown = day["cards"][0]["markdown"].as_str().unwrap();
    assert!(
        markdown.contains("**Tomorrow**\n- send the Report at 9:00 AM")
            && markdown.contains("Action (meeting"),
        "{markdown}"
    );
    assert_eq!(
        title(&send(&fake, &kept, "end the meeting", &on)),
        "No meeting is on"
    );
}

#[test]
fn read_only_switched_on_while_a_meeting_waits_for_a_book_writes_nothing() {
    let fake = Fake::default();
    let kept = Kept::default();
    let on = json!({ "tools": { "routines": true } });
    // True only while a book is held: read-only mode came on while the request waited for it.
    let held = || kept.timers.try_lock().is_err() || kept.notes.try_lock().is_err();
    let ask = |text: &str, source: &str| {
        with_machine(&fake, &kept, &kept.stops.request(), &held, |machine| {
            submit(&json!({ "text": text, "source": source }), &on, machine)
        })
        .unwrap()
    };
    let refused = "Read-only mode is on";
    for words in ["meeting note: the demo", "start a meeting for 30 minutes"] {
        assert_eq!(ask(words, "text")["cards"][0]["title"], refused, "{words}");
    }
    assert_eq!(kept.notes.lock().unwrap().list(None, 10).1, 0);
    assert!(kept.timers.lock().unwrap().list(NOW).is_empty());
    // The reminder of an action item, and the timer of a meeting that is ended.
    send(&fake, &kept, "start a meeting for 30 minutes", &on);
    send(&fake, &kept, "action item: send the report", &on);
    let ended = ask("end the meeting", "text");
    let speech = ended["speech"].as_str().unwrap();
    assert!(speech.contains("may still go off"), "{ended}");
    let button = ended["cards"][0]["actions"][0]["text"].as_str().unwrap();
    assert_eq!(ask(button, "chip")["cards"][0]["title"], refused);
    assert_eq!(kept.timers.lock().unwrap().list(NOW).len(), 1);
}

#[test]
fn a_stop_while_a_meeting_command_waits_writes_nothing() {
    let fake = Fake::default();
    let kept = Kept::default();
    let on = json!({ "tools": { "routines": true } });
    send(&fake, &kept, "start a meeting", &on);
    send(&fake, &kept, "action item: send the report", &on);
    let summary = send(&fake, &kept, "end the meeting", &on);
    let button = summary["cards"][0]["actions"][0]["text"].as_str().unwrap();
    for (words, source) in [
        ("meeting note: the demo", "text"),
        ("start a meeting for 30 minutes", "text"),
        ("start a meeting", "text"),
        (button, "chip"),
    ] {
        let ticket = kept.stops.request();
        let (taken, held) = std::sync::mpsc::channel();
        let (routines, stops) = (&kept.routines, &kept.stops);
        std::thread::scope(|scope| {
            // The meetings are held, so that "stop" comes while the command waits to make its change.
            scope.spawn(move || {
                let _meetings = routines.lock().unwrap();
                taken.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(300));
                stops.stop();
            });
            held.recv().unwrap();
            with_machine(&fake, &kept, &ticket, &|| false, |machine| {
                submit(&json!({ "text": words, "source": source }), &on, machine)
            })
            .unwrap();
        });
    }
    // Only the action item of before the stops is in the notes.
    assert_eq!(kept.notes.lock().unwrap().list(None, 10).1, 1);
    assert!(kept.timers.lock().unwrap().list(NOW).is_empty());
    assert!(kept.routines.lock().unwrap().meeting(NOW).is_none());
}

#[test]
fn focus_neither_starts_nor_grows_once_a_stop_or_read_only_mode_came_while_it_waited() {
    let fake = Fake::default();
    let kept = Kept::default();
    let on = json!({ "tools": { "focus": true } });
    // True only while focus is held: read-only mode came on while the request waited for it.
    let held = || kept.focus.try_lock().is_err();
    let read_only = |text: &str| {
        let answer = with_machine(&fake, &kept, &kept.stops.request(), &held, |machine| {
            submit(&json!({ "text": text, "source": "text" }), &on, machine)
        })
        .unwrap();
        assert_eq!(
            answer["cards"][0]["title"], "Read-only mode is on",
            "{text}"
        );
    };
    let stopped = |text: &str| {
        let ticket = kept.stops.request();
        let (taken, waits) = std::sync::mpsc::channel();
        let (focus, stops) = (&kept.focus, &kept.stops);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let _focus = focus.lock().unwrap();
                taken.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(300));
                stops.stop();
            });
            waits.recv().unwrap();
            with_machine(&fake, &kept, &ticket, &|| false, |machine| {
                submit(&json!({ "text": text, "source": "text" }), &on, machine)
            })
            .unwrap();
        });
    };
    let ends_at = || kept.focus.lock().unwrap().view().map(|view| view.ends_at);
    read_only("focus for 25 minutes");
    stopped("focus for 25 minutes");
    assert_eq!(ends_at(), None);
    send(&fake, &kept, "focus for 25 minutes", &on);
    let until = ends_at();
    read_only("extend focus by 10 minutes");
    stopped("extend focus by 10 minutes");
    assert_eq!(ends_at(), until);
}

#[test]
fn a_request_holds_no_book_while_it_waits_for_another() {
    let fake = Fake::default();
    let kept = Kept::default();
    let (taken, waits) = std::sync::mpsc::channel();
    let (notes, timers) = (&kept.notes, &kept.timers);
    let free = std::thread::scope(|scope| {
        // The notes are held, as by a meeting note; the timers must stay free for the other meeting commands.
        let looked = scope.spawn(move || {
            let _notes = notes.lock().unwrap();
            taken.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            timers.try_lock().is_ok()
        });
        waits.recv().unwrap();
        send(&fake, &kept, "what time is it", &json!({}));
        looked.join().unwrap()
    });
    assert!(free);
}

#[test]
fn focus_begins_is_asked_about_extended_and_ended_by_words() {
    let fake = Fake::default();
    let kept = Kept::default();
    let title = |answer: &Value| answer["cards"][0]["title"].as_str().unwrap().to_string();
    let off = send(&fake, &kept, "focus for 25 minutes", &json!({}));
    assert_eq!(title(&off), "Focus mode is off");
    let dnd = send(&fake, &kept, "turn on do not disturb", &json!({}));
    assert_eq!(title(&dnd), "I cannot switch on Do Not Disturb in Windows");
    assert!(dnd["cards"][0]["actions"].is_null(), "{dnd}");

    let on = json!({ "tools": { "focus": true, "focusApps": ["Slack.exe"], "windows": true } });
    let started = send(&fake, &kept, "focus for 25 minutes", &on);
    assert_eq!(title(&started), "Focus is on for 25 minutes", "{started}");
    let detail = started["cards"][0]["detail"].as_str().unwrap();
    assert!(detail.contains("`Slack.exe` is kept minimized"), "{detail}");
    let left = send(&fake, &kept, "how long is left in focus mode", &on);
    assert_eq!(title(&left), "25 minutes of focus left");
    let longer = send(&fake, &kept, "extend focus by 10 minutes", &on);
    assert_eq!(title(&longer), "Focus has 35 minutes left", "{longer}");
    let end = longer["cards"][0]["actions"][0]["text"].as_str().unwrap();
    assert_eq!(
        title(&send_from(&fake, &kept, "chip", end, &on)),
        "Focus ended"
    );
    assert_eq!(
        title(&send(&fake, &kept, "end focus", &on)),
        "Focus is not on"
    );

    let locked = json!({ "tools": { "focus": true }, "guardian": { "readOnly": true } });
    let refused = send(&fake, &kept, "start focus mode", &locked);
    assert_eq!(title(&refused), "Read-only mode is on");
    assert!(kept.focus.lock().unwrap().view().is_none());

    // A request that Esc ended begins no focus.
    let stopped = kept.stops.request();
    kept.stops.stop();
    let none = with_machine(&fake, &kept, &stopped, &|| false, |machine| {
        submit(
            &json!({ "text": "focus for 25 minutes", "source": "text" }),
            &on,
            machine,
        )
    })
    .unwrap();
    assert!(kept.focus.lock().unwrap().view().is_none(), "{none}");

    // "never mind" closes the bar; "stop" ends the keeping.
    send(&fake, &kept, "focus for 25 minutes", &on);
    send(&fake, &kept, "never mind", &on);
    assert!(kept.focus.lock().unwrap().keeping_of().is_some());
    send(&fake, &kept, "stop", &on);
    assert!(kept.focus.lock().unwrap().keeping_of().is_none());
    assert!(kept.focus.lock().unwrap().view().is_some());
    assert!(fake.log.borrow().is_empty(), "{:?}", fake.log.borrow());
}

#[test]
fn windows_are_arranged_while_that_is_on() {
    let window = |id: u64, app: &str| Window {
        id,
        pid: 100 + id as u32,
        app: app.into(),
        frame: Area {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        resizable: true,
        ..Window::default()
    };
    let screen = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let fake = Fake {
        desktop: Some(Desktop {
            windows: vec![window(1, "notepad"), window(2, "chrome")],
            monitors: vec![Monitor {
                bounds: screen,
                work: Area {
                    height: 1040,
                    ..screen
                },
                dpi: 96,
            }],
            noted: Some(2),
        }),
        ..Fake::default()
    };
    let kept = Kept::default();
    let on = json!({ "tools": { "windows": true } });

    let off = send(&fake, &kept, "snap this window left", &json!({}));
    assert_eq!(off["cards"][0]["title"], "Arranging windows is off");
    assert!(fake.log.borrow().is_empty());

    // Switched off while the windows were looked at: none is moved, and nothing is kept to put back.
    let switched_off = Kept {
        switched_off: Some("windows"),
        ..Kept::default()
    };
    let refused = send(&fake, &switched_off, "snap this window left", &on);
    assert_eq!(
        refused["cards"][0]["title"], "Arranging windows is off",
        "{refused}"
    );
    assert!(fake.log.borrow().is_empty());

    let left = send(&fake, &kept, "snap this window left", &on);
    assert_eq!(left["cards"][0]["title"], "Snapped chrome", "{left}");
    send(&fake, &kept, "put chrome and notepad side by side", &on);
    send(&fake, &kept, "put my windows back", &on);
    let half =
        |id, x| format!("move {id} Place(Area {{ x: {x}, y: 0, width: 960, height: 1040 }})");
    assert_eq!(
        fake.log.take(),
        [half(2, 0), half(2, 0), half(1, 960), "undo".to_string()]
    );

    // "show desktop" needs no switch, and can be put back.
    let shown = send(&fake, &kept, "show desktop", &json!({}));
    assert_eq!(shown["cards"][0]["title"], "Showing the desktop", "{shown}");
    let back = shown["cards"][0]["actions"][0]["text"].as_str().unwrap();
    send_from(&fake, &kept, "chip", back, &json!({}));
    assert_eq!(
        fake.log.take(),
        ["move 1 Minimize", "move 2 Minimize", "undo"]
    );

    let locked = json!({ "tools": { "windows": true }, "guardian": { "readOnly": true } });
    let refused = send(&fake, &kept, "maximize this window", &locked);
    assert_eq!(refused["cards"][0]["title"], "Read-only mode is on");
    assert!(fake.log.borrow().is_empty());

    let elevated = Fake {
        refused_window: Some(1),
        ..fake
    };
    let partly = send(&elevated, &kept, "put chrome and notepad side by side", &on);
    assert_eq!(
        partly["cards"][0]["title"], "Moved 1 of 2 windows",
        "{partly}"
    );

    let refusing = Fake {
        refused_window: Some(2),
        ..elevated
    };
    let none = send(&refusing, &kept, "snap this window left", &on);
    assert_eq!(none["cards"][0]["title"], "Windows did not let me move it");

    // One that moved only in part is offered back, though none went where it was sent.
    let stubborn = Fake {
        keeps_size: true,
        ..refusing
    };
    let one = send(&stubborn, &kept, "snap this window left", &on);
    assert_eq!(
        one["cards"][0]["title"], "I could not put it where you asked",
        "{one}"
    );
    assert_eq!(one["cards"][0]["actions"][0]["text"], "put my windows back");

    // A named program with no window is said, though the rest was done.
    let missed = send(&stubborn, &kept, "put chrome and word side by side", &on);
    let note = "There is no window of word to arrange.";
    assert!(missed["cards"].to_string().contains(note), "{missed}");
    let spoken = missed["speech"].as_str().unwrap();
    assert!(spoken.ends_with("I found no window of word."), "{missed}");

    let absent = send(&stubborn, &kept, "put word and excel side by side", &on);
    assert_eq!(
        absent["cards"][0]["title"], "I found no window of word or excel",
        "{absent}"
    );
}

#[test]
fn a_question_of_a_command_is_answered_by_the_next_request() {
    let fake = Fake::default();
    let kept = Kept::default();
    let settings = json!({});
    let asked = send(&fake, &kept, "set a timer", &settings);
    assert_eq!(asked["pin"], true);
    let set = send(&fake, &kept, "5 minutes", &settings);
    assert_eq!(set["cards"][0]["kind"], "timer");
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn an_unread_request_is_searched_only_when_typed() {
    let fake = Fake::default();
    let heard = ask(&fake, "  the  weather was nice ", None, true, false);
    assert!(fake.log.borrow().is_empty());
    assert_eq!(heard.cards[0]["title"], "“the weather was nice”");
    assert_eq!(
        heard.cards[0]["actions"][0]["url"],
        "https://www.google.com/search?q=the%20weather%20was%20nice"
    );
    assert_eq!(heard.speech, None);

    let typed = ask(&fake, "best pizza near me", None, false, false);
    assert_eq!(
        *fake.log.borrow(),
        ["open https://www.bing.com/search?q=best%20pizza%20near%20me"]
    );
    assert_eq!(typed.cards[0]["kind"], "search");
    assert_eq!(said(&typed), "Searching the web for best pizza near me");

    let empty = ask(&fake, "   ", None, false, false);
    assert_eq!(empty.cards[0]["title"], "I didn't catch that");
}

/// A home with these files in its Documents and Downloads, removed when dropped.
struct Home(std::path::PathBuf);

impl Home {
    fn new(tag: &str, files: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("bk-actions-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for folder in ["Documents", "Downloads"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in files {
            std::fs::write(root.join(file), "x").unwrap();
        }
        Home(root)
    }

    fn files(&self) -> Files {
        Files {
            folders: ["Documents", "Downloads"]
                .map(|name| Folder {
                    name: name.to_string(),
                    path: self.0.join(name),
                })
                .to_vec(),
            protected: Vec::new(),
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn files_switched_off_while_they_are_looked_at_are_neither_shown_nor_opened() {
    let home = Home::new("withdrawn", &["Documents/Resume.pdf"]);
    let on = json!({ "tools": { "files": true } });
    let fake = Fake {
        files: Some(home.files()),
        ..Fake::default()
    };
    let kept = Kept::default();
    send(&fake, &kept, "find files named resume", &on);
    let fake = Fake {
        switched_off_while_looking: true,
        ..fake
    };
    for words in ["open 1", "find files named resume"] {
        fake.files_off.set(false);
        let answer = send(&fake, &kept, words, &on);
        assert_eq!(
            answer["cards"][0]["title"], "Looking for files is off",
            "{words}: {answer}"
        );
        assert_eq!(answer["cards"].as_array().unwrap().len(), 1);
    }
    assert!(fake.log.take().is_empty());
}

#[test]
fn a_buttons_app_name_is_never_split_into_commands() {
    // "Open Chrome & lock", pressed once its question is gone, says the key of the app.
    let fake = Fake {
        extra_app: Some("Chrome & lock"),
        ..Fake::default()
    };
    send_from(
        &fake,
        &Kept::default(),
        "chip",
        "open chrome and lock",
        &json!({}),
    );
    assert_eq!(fake.log.take(), ["launch Chrome & lock.lnk"]);
}

#[test]
fn a_search_can_go_on_to_open_what_it_found() {
    let home = Home::new("then", &["Documents/Resume.pdf", "Documents/budget.csv"]);
    std::fs::write(home.0.join("Downloads/budget 2.txt"), "x").unwrap();
    let fake = Fake {
        files: Some(home.files()),
        ..Fake::default()
    };
    let kept = Kept::default();
    let on = json!({ "tools": { "files": true } });
    let opened = send(&fake, &kept, "find files named resume and open it", &on);
    assert_eq!(opened["cards"][0]["title"], "Found 1 match", "{opened}");
    assert_eq!(opened["cards"][2]["title"], "Opened Resume.pdf", "{opened}");
    assert_eq!(opened["speech"], "I found it and opened it.");
    assert_eq!(fake.log.take(), ["open-found Resume.pdf"]);
    // "it" of several is none of them.
    let asked = send(&fake, &kept, "find files named budget, then open it", &on);
    assert_eq!(asked["cards"].as_array().unwrap().len(), 2, "{asked}");
    assert!(fake.log.take().is_empty());
    assert!(
        asked["speech"]
            .as_str()
            .unwrap()
            .starts_with("I found 2 matches. Say")
    );
    let shown = send(
        &fake,
        &kept,
        "find files named budget and show the first one in explorer",
        &on,
    );
    assert_eq!(
        shown["speech"], "I found it and showed it in its folder.",
        "{shown}"
    );
    assert_eq!(fake.log.take().len(), 1);
    // And the list it showed is the one that the next words mean.
    let next = send(&fake, &kept, "open 2", &on);
    assert_eq!(
        next["cards"][0]["title"]
            .as_str()
            .unwrap()
            .split(' ')
            .next(),
        Some("Opened"),
        "{next}"
    );
    fake.log.take();
    // Words that keep to this PC are composed too: the search and what it opens stay here.
    let hindi = send(
        &fake,
        &kept,
        "mere downloads mein budget file dhundo aur kholo",
        &on,
    );
    assert_eq!(hindi["speech"], "I found it and opened it.", "{hindi}");
    assert_eq!(fake.log.take(), ["open-found budget 2.txt"]);
    // A quoted name keeps its words, and the rest is still done.
    let quoted = send(&fake, &kept, "find files named \"resume\" and open it", &on);
    assert_eq!(quoted["speech"], "I found it and opened it.", "{quoted}");
    assert_eq!(fake.log.take(), ["open-found Resume.pdf"]);
}

#[test]
fn files_are_found_and_shown_or_opened_by_their_number() {
    let home = Home::new(
        "find",
        &["Documents/Resume.pdf", "Downloads/resume-setup.exe"],
    );
    let fake = Fake {
        files: Some(home.files()),
        ..Fake::default()
    };
    let kept = Kept::default();
    let on = json!({ "tools": { "files": true } });
    let found = send(&fake, &kept, "find files named resume", &on);
    assert_eq!(found["cards"][0]["title"], "Found 2 matches", "{found}");
    assert_eq!(found["cards"][0]["detail"], "Files named \"resume\".");
    let list = found["cards"][1]["markdown"].as_str().unwrap();
    assert!(
        list.starts_with("1. `Resume.pdf` · `Documents` · 1 B · "),
        "{list}"
    );
    assert_eq!(found["cards"][1]["actions"][0]["text"], "open 1");
    assert!(fake.log.take().is_empty(), "the search opened something");

    let opened = send(&fake, &kept, "open 1", &on);
    assert_eq!(opened["cards"][0]["title"], "Opened Resume.pdf", "{opened}");
    // A program is listed and shown, never opened.
    let refused = send(&fake, &kept, "open 2", &on);
    assert_eq!(
        refused["cards"][0]["title"], "I couldn't open resume-setup.exe",
        "{refused}"
    );
    let shown = send(&fake, &kept, "show 2 in explorer", &on);
    assert_eq!(
        shown["cards"][0]["title"],
        "Showing resume-setup.exe in File Explorer"
    );
    assert_eq!(
        fake.log.take(),
        ["open-found Resume.pdf", "reveal-found resume-setup.exe"]
    );
    let none = send(&fake, &kept, "open 3", &on);
    assert_eq!(
        none["cards"][0]["title"],
        "There is no number 3 in that list"
    );
    // The history holds the words of the requests and no names of files; no model off this PC is told them.
    let saved = kept.history.lock().unwrap().list(None, None).0;
    assert_eq!(saved.len(), 5, "{saved:?}");
    assert!(
        !json!(saved).to_string().contains("Resume.pdf"),
        "{saved:?}"
    );
    assert!(
        !json!(saved).to_string().contains("resume-setup"),
        "{saved:?}"
    );
    let exchanges = kept.recent.lock().unwrap().exchanges();
    assert!(
        exchanges.iter().all(|exchange| exchange.keeps_here),
        "{exchanges:?}"
    );
    // As part of a request of several commands too.
    let kept = Kept::default();
    send(&fake, &kept, "find files named resume and mute", &on);
    assert!(kept.recent.lock().unwrap().exchanges()[0].keeps_here);
}

#[test]
fn no_file_is_looked_at_while_that_is_off_or_not_allowed() {
    let home = Home::new("off", &["Documents/Resume.pdf"]);
    let fake = Fake {
        files: Some(home.files()),
        ..Fake::default()
    };
    let on = json!({ "tools": { "files": true } });
    let denied = json!({ "tools": { "files": true }, "guardian": { "fileAccess": "deny" } });
    for (settings, title) in [
        (&json!({}), "Looking for files is off"),
        (&denied, "Reading your files is off"),
    ] {
        let answer = send(&fake, &Kept::default(), "find files named resume", settings);
        assert_eq!(answer["cards"][0]["title"], title);
        assert_eq!(answer["cards"].as_array().unwrap().len(), 1);
    }
    // Switched off after a search: its list is not opened either.
    let kept = Kept::default();
    send(&fake, &kept, "find files named resume", &on);
    let answer = send(&fake, &kept, "open 1", &json!({}));
    assert_eq!(answer["cards"][0]["title"], "Looking for files is off");
    assert!(fake.log.take().is_empty());
}
