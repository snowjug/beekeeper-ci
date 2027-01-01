//! Sorting, renaming, putting back and removing copies, asked and agreed to as the app does it, on real folders: off
//! until turned on, shown before anything is done, nothing replaced or deleted, and put back exactly as it was.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use beekeeper_core::actions::{
    Battery, Confirmations, Drive, ErrorKind, FileId, HistoryBook, Machine, MoveError, NoteBook,
    Platform, Stops, SystemError, Ticket, TimerBook, Volume, WeatherCache, confirm, submit,
};
use beekeeper_core::commands::Turn;
use beekeeper_core::context::Recent;
use beekeeper_core::file_changes::journal::{ChangeJournal, ChangeStore, Kept};
use beekeeper_core::file_search::{Files, Folder};
use beekeeper_core::focus::Focus;
use beekeeper_core::memory::{Keep, Memory, Stored};
use beekeeper_core::routines::Routines;
use chrono::Utc;
use serde_json::{Value, json};

/// 2026-06-15 10:30 UTC.
const NOW: i64 = 1_781_519_400_000;
/// When the files of the tests were last changed: a day before, so that none is taken for one being written.
const THEN: u64 = 1_781_433_000_000;
const FOLDERS: [&str; 4] = ["Documents", "Desktop", "Downloads", "Pictures"];

/// The user's folders, real ones, removed when dropped.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("file-changes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in FOLDERS {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::create_dir_all(root.join("bin")).unwrap();
        Home(root)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        let then = UNIX_EPOCH + Duration::from_millis(THEN);
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(then).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.0.join(name)).ok()
    }

    /// Every file and folder of the user's, by its name and with its text.
    fn tree(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut folders: Vec<PathBuf> = FOLDERS.iter().map(|name| self.0.join(name)).collect();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(&self.0).unwrap();
                let name = name.to_string_lossy().replace('\\', "/");
                if fs::symlink_metadata(&path).unwrap().is_dir() {
                    found.insert(format!("{name}/"), String::new());
                    folders.push(path);
                } else {
                    found.insert(name, fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
        found
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The record on the disk, which a restart of the app reads again.
#[derive(Clone, Default)]
struct Saved(Arc<Mutex<Record>>);

#[derive(Default)]
struct Record {
    text: Option<String>,
    /// How many more writes work; None: all of them.
    writes_left: Option<usize>,
}

impl Saved {
    fn text(&self) -> String {
        self.0.lock().unwrap().text.clone().unwrap_or_default()
    }

    fn writes_left(&self, writes: Option<usize>) {
        self.0.lock().unwrap().writes_left = writes;
    }
}

impl ChangeStore for Saved {
    fn load(&mut self) -> Kept {
        let text = self.0.lock().unwrap().text.clone();
        text.map_or(Kept::Absent, Kept::Text)
    }

    fn save(&mut self, text: &str) -> bool {
        let mut record = self.0.lock().unwrap();
        match &mut record.writes_left {
            Some(0) => return false,
            Some(left) => *left -= 1,
            None => {}
        }
        record.text = Some(text.to_string());
        true
    }

    fn set_aside(&mut self) -> bool {
        self.0.lock().unwrap().text = None;
        true
    }
}

/// A system that numbers files, moves them without replacing and keeps a bin, over real folders.
struct Fake {
    root: PathBuf,
    /// Settings > Tools and Guardian as they are now.
    allowed: Cell<bool>,
    /// What numbers each file and folder, by its path in small letters; moved with it.
    ids: RefCell<HashMap<String, u64>>,
    next: Cell<u64>,
    /// "stop" is pressed as this many more files have been moved.
    stop_after: Cell<usize>,
    stops: Stops,
    saved: Saved,
    /// Each move is looked up in the record first.
    recorded: Cell<bool>,
    bin: RefCell<Vec<String>>,
    /// A FAT volume numbers a file by where its entry lies: every move gives it a new number.
    fat: Cell<bool>,
    /// Never changed, as Beekeeper's own program is.
    protected: RefCell<Vec<PathBuf>>,
    /// Folders that another disk or share is mounted on.
    mounted: RefCell<Vec<PathBuf>>,
}

/// Names that differ only in case are one name on Windows.
fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

impl Platform for Fake {
    fn open_url(&self, _url: &str) -> bool {
        false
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

    fn user_files(&self) -> Files {
        Files {
            folders: FOLDERS
                .map(|name| Folder {
                    name: name.to_string(),
                    path: self.root.join(name),
                })
                .to_vec(),
            protected: self.protected.borrow().clone(),
        }
    }

    fn tool_allowed(&self, _switch: &str) -> bool {
        self.allowed.get()
    }

    fn file_id(&self, path: &Path) -> Option<FileId> {
        fs::symlink_metadata(path).ok()?;
        let index = *self.ids.borrow_mut().entry(key(path)).or_insert_with(|| {
            self.next.set(self.next.get() + 1);
            self.next.get()
        });
        let mounted = self
            .mounted
            .borrow()
            .iter()
            .any(|folder| path.starts_with(folder));
        Some(FileId {
            volume: if mounted { 2 } else { 1 },
            index,
            links: 1,
        })
    }

    fn drive_of(&self, _path: &Path) -> Drive {
        Drive::Fixed
    }

    fn move_new(&self, from: &Path, to: &Path) -> Result<(), MoveError> {
        if fs::symlink_metadata(from).is_err() {
            return Err(MoveError::NotFound);
        }
        if key(from) != key(to) && fs::symlink_metadata(to).is_ok() {
            return Err(MoveError::Exists);
        }
        if self.recorded.get() {
            let name = from.file_name().unwrap().to_string_lossy();
            assert!(
                self.saved.text().contains(name.as_ref()),
                "moved before it was written down: {name}"
            );
        }
        fs::rename(from, to).map_err(|_| MoveError::Failed)?;
        let mut ids = self.ids.borrow_mut();
        if let Some(id) = ids.remove(&key(from)) {
            if !self.fat.get() {
                ids.insert(key(to), id);
            }
        }
        if self.stop_after.get() > 0 {
            self.stop_after.set(self.stop_after.get() - 1);
            if self.stop_after.get() == 0 {
                self.stops.stop();
            }
        }
        Ok(())
    }

    fn make_folder(&self, path: &Path) -> std::io::Result<()> {
        fs::create_dir(path)
    }

    fn remove_empty_folder(&self, path: &Path) -> std::io::Result<()> {
        fs::remove_dir(path)?;
        self.ids.borrow_mut().remove(&key(path));
        Ok(())
    }

    fn recycle_file(&self, path: &Path) -> Result<(), SystemError> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bin = self.root.join("bin");
        let kept = bin.join(format!("{}-{name}", self.bin.borrow().len()));
        fs::rename(path, kept)
            .map_err(|error| SystemError::new(ErrorKind::Failed, error.to_string()))?;
        self.bin.borrow_mut().push(name);
        Ok(())
    }
}

struct NoMemory;

impl Keep for NoMemory {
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

struct App {
    home: Home,
    fake: Fake,
    journal: Mutex<ChangeJournal>,
    confirms: Mutex<Confirmations>,
    turns: Mutex<Vec<Turn>>,
    last_answer: Mutex<Option<(u64, String)>>,
    recent: Mutex<Recent>,
    memory: Mutex<Memory>,
    private: Cell<bool>,
    read_only: Cell<bool>,
    ids: Cell<u32>,
}

fn journal_of(saved: &Saved) -> Mutex<ChangeJournal> {
    Mutex::new(ChangeJournal::new(Box::new(saved.clone())))
}

impl App {
    fn new(name: &str) -> Self {
        let home = Home::new(name);
        let saved = Saved::default();
        let fake = Fake {
            root: home.0.clone(),
            allowed: Cell::new(true),
            ids: RefCell::default(),
            next: Cell::default(),
            stop_after: Cell::default(),
            stops: Stops::default(),
            saved: saved.clone(),
            recorded: Cell::new(true),
            bin: RefCell::default(),
            fat: Cell::default(),
            protected: RefCell::default(),
            mounted: RefCell::default(),
        };
        App {
            home,
            fake,
            journal: journal_of(&saved),
            confirms: Mutex::default(),
            turns: Mutex::default(),
            last_answer: Mutex::default(),
            recent: Mutex::default(),
            memory: Mutex::new(Memory::new(Box::new(NoMemory))),
            private: Cell::default(),
            read_only: Cell::default(),
            ids: Cell::default(),
        }
    }

    /// The app is closed and started again: only what is on the disk is left.
    fn restart(&mut self) {
        self.journal = journal_of(&self.fake.saved);
        self.confirms = Mutex::default();
        self.turns = Mutex::default();
    }

    fn with_machine<T>(&self, ticket: &Ticket, act: impl FnOnce(&Machine) -> T) -> T {
        let new_id = || {
            self.ids.set(self.ids.get() + 1);
            self.ids.get().to_string()
        };
        let private_now = || self.private.get();
        let read_only_now = || self.read_only.get();
        let weather = Mutex::<WeatherCache>::default();
        let timers = Mutex::<TimerBook>::default();
        let notes = Mutex::<NoteBook>::default();
        let history = Mutex::<HistoryBook>::default();
        let focus = Mutex::<Focus>::default();
        let routines = Mutex::<Routines>::default();
        act(&Machine {
            now: NOW,
            zone: &Utc,
            zone_name: "UTC",
            platform: &self.fake,
            new_id: &new_id,
            weather: &weather,
            timers: &timers,
            notes: &notes,
            history: &history,
            keeps_history: &|| false,
            turns: &self.turns,
            last_answer: &self.last_answer,
            recent: &self.recent,
            memory: &self.memory,
            private_now: &private_now,
            save: &|| true,
            read_only_now: &read_only_now,
            confirms: &self.confirms,
            focus: &focus,
            routines: &routines,
            ticket,
            journal: &self.journal,
            workspaces: &Mutex::default(),
            switch_on: &|_: &str| true,
            clipboard: &Mutex::default(),
            settings_now: &|| Value::Null,
        })
    }

    fn send(&self, text: &str, settings: &Value) -> Value {
        let ticket = self.fake.stops.request();
        self.with_machine(&ticket, |machine| {
            submit(
                &json!({ "text": text, "source": "text" }),
                settings,
                machine,
            )
        })
        .unwrap()
    }

    /// Presses the button of the question in `answer`.
    fn yes(&self, answer: &Value) -> Value {
        let question = confirm_of(answer).unwrap_or_else(|| panic!("no question: {answer}"));
        let id = question["confirmId"].as_str().unwrap();
        let ticket = self.fake.stops.confirmed();
        self.with_machine(&ticket, |machine| confirm(id, machine))
    }
}

fn on() -> Value {
    json!({ "tools": { "fileChanges": true, "duplicates": true } })
}

fn title_of(answer: &Value) -> &str {
    answer["cards"][0]["title"].as_str().unwrap_or_default()
}

fn confirm_of(answer: &Value) -> Option<&Value> {
    answer["cards"]
        .as_array()?
        .iter()
        .find(|card| card["kind"] == "confirm")
}

#[test]
fn nothing_is_looked_at_or_changed_until_it_is_turned_on() {
    let app = App::new("off");
    app.home.write("Downloads/a.txt", "a");
    let before = app.home.tree();
    let mut forbidden = on();
    forbidden["guardian"] = json!({ "fileAccess": "deny" });
    for (text, title) in [
        ("organize my downloads", "Organizing files is off"),
        (
            "rename my files in downloads to uppercase",
            "Organizing files is off",
        ),
        ("undo the sorting", "Organizing files is off"),
        (
            "how should i organize my downloads",
            "Organizing files is off",
        ),
        (
            "find duplicate files in downloads",
            "Finding duplicate files is off",
        ),
    ] {
        let answer = app.send(text, &json!({}));
        assert_eq!(title_of(&answer), title, "{text}: {answer}");
        assert!(confirm_of(&answer).is_none());
        let answer = app.send(text, &forbidden);
        assert_eq!(title_of(&answer), "Using your files is off", "{text}");
        assert!(confirm_of(&answer).is_none());
    }
    assert_eq!(app.home.tree(), before);
}

#[test]
fn read_only_mode_or_a_switch_turned_off_changes_nothing() {
    let app = App::new("read-only");
    app.home.write("Downloads/a.txt", "same");
    app.home.write("Downloads/a (2).txt", "same");
    let before = app.home.tree();
    let mut read_only = on();
    read_only["guardian"] = json!({ "readOnly": true });
    for text in [
        "organize my downloads",
        "rename my files in downloads to uppercase",
    ] {
        let answer = app.send(text, &read_only);
        assert_eq!(title_of(&answer), "Read-only mode is on", "{answer}");
    }
    let found = app.send("find duplicate files in downloads", &read_only);
    assert_eq!(title_of(&found), "1 copy in Downloads", "{found}");
    assert!(confirm_of(&found).is_none(), "{found}");

    // Read-only mode switched on, or the switch turned off, between the preview and the yes.
    let sorting = app.send("organize my downloads", &on());
    app.read_only.set(true);
    assert_eq!(app.yes(&sorting)["status"], "failed");
    app.read_only.set(false);
    let sorting = app.send("organize my downloads", &on());
    app.fake.allowed.set(false);
    let done = app.yes(&sorting);
    assert_eq!(done["card"]["title"], "Organizing files is off", "{done}");
    assert_eq!(app.home.tree(), before);
}

#[test]
fn a_sorting_is_shown_first_done_after_the_yes_and_put_back_as_it_was() {
    let mut app = App::new("sort");
    for name in ["report.pdf", "notes.txt", "photo.jpg", ".hidden"] {
        app.home.write(&format!("Downloads/{name}"), name);
    }
    app.home.write("Downloads/old/kept.txt", "kept");
    let before = app.home.tree();

    let asked = app.send("organize my downloads", &on());
    assert_eq!(
        title_of(&asked),
        "Sort Downloads by kind of file",
        "{asked}"
    );
    let question = confirm_of(&asked).unwrap();
    assert_eq!(
        question["title"],
        "Move 3 files into 2 folders in Downloads?"
    );
    assert_eq!(question["danger"], false);
    assert_eq!(app.home.tree(), before, "nothing moves before the yes");

    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "Moved 3 files", "{done}");
    assert_eq!(
        app.home.read("Downloads/Documents/report.pdf").as_deref(),
        Some("report.pdf")
    );
    assert_eq!(
        app.home.read("Downloads/Images/photo.jpg").as_deref(),
        Some("photo.jpg")
    );
    assert_eq!(
        app.home.read("Downloads/.hidden").as_deref(),
        Some(".hidden")
    );

    // Undo works after a restart, and leaves the folder as it was.
    app.restart();
    let asked = app.send("undo the sorting", &on());
    let question = confirm_of(&asked).unwrap();
    assert_eq!(
        question["title"], "Put back 3 files in Downloads?",
        "{asked}"
    );
    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "Put back 3 files", "{done}");
    assert_eq!(app.home.tree(), before);
    let again = app.send("undo the sorting", &on());
    assert_eq!(title_of(&again), "There is nothing to undo", "{again}");
}

#[test]
fn undo_works_where_a_move_gives_a_file_a_new_number() {
    let mut app = App::new("fat");
    app.fake.fat.set(true);
    for name in ["report.pdf", "photo.jpg"] {
        app.home.write(&format!("Downloads/{name}"), name);
    }
    let before = app.home.tree();
    app.yes(&app.send("organize my downloads", &on()));
    app.restart();
    let done = app.yes(&app.send("undo the sorting", &on()));
    assert_eq!(done["card"]["title"], "Put back 2 files", "{done}");
    assert_eq!(app.home.tree(), before);
}

#[test]
fn a_protected_file_and_a_mounted_folder_are_left_alone() {
    let app = App::new("left");
    for name in ["tool.exe", "notes.txt", "shared/notes (2).txt"] {
        app.home.write(&format!("Downloads/{name}"), "same words");
    }
    let downloads = app.home.0.join("Downloads");
    app.fake
        .protected
        .borrow_mut()
        .push(downloads.join("tool.exe"));
    app.fake.mounted.borrow_mut().push(downloads.join("shared"));

    let copies = app.send("find duplicate files in downloads", &on());
    assert!(confirm_of(&copies).is_none(), "{copies}");

    app.yes(&app.send("organize my downloads", &on()));
    assert!(app.home.read("Downloads/tool.exe").is_some());
    assert!(app.home.read("Downloads/Documents/notes.txt").is_some());
}

#[test]
fn nothing_is_ever_replaced_and_what_changed_since_the_preview_stays() {
    let app = App::new("replace");
    app.home.write("Downloads/report.pdf", "new");
    app.home.write("Downloads/Documents/report.pdf", "old");
    app.home.write("Downloads/notes.txt", "notes");
    app.home.write("Downloads/photo.jpg", "mine");
    let asked = app.send("organize my downloads", &on());

    app.home.write("Downloads/Images/photo.jpg", "theirs");
    app.home.write("Downloads/notes.txt", "notes, edited");
    let done = app.yes(&asked);
    let detail = done["card"]["detail"].as_str().unwrap_or_default();
    assert_eq!(done["card"]["title"], "Moved 1 file", "{done}");
    assert!(detail.contains("1 changed since the preview"), "{detail}");
    assert!(detail.contains("1 stayed: the name is taken"), "{detail}");
    for (name, text) in [
        ("Downloads/Documents/report.pdf", "old"),
        ("Downloads/Documents/report (2).pdf", "new"),
        ("Downloads/Images/photo.jpg", "theirs"),
        ("Downloads/photo.jpg", "mine"),
        ("Downloads/notes.txt", "notes, edited"),
    ] {
        assert_eq!(app.home.read(name).as_deref(), Some(text), "{name}");
    }

    // The way back replaces nothing either: a file now at the old place stays, and so does the moved one.
    app.home.write("Downloads/report.pdf", "another");
    let done = app.yes(&app.send("undo the sorting", &on()));
    assert_eq!(done["card"]["title"], "No file was put back", "{done}");
    assert_eq!(
        app.home.read("Downloads/report.pdf").as_deref(),
        Some("another")
    );
    assert_eq!(
        app.home
            .read("Downloads/Documents/report (2).pdf")
            .as_deref(),
        Some("new")
    );
}

#[test]
fn a_stop_midway_leaves_the_rest_and_what_was_moved_can_be_put_back() {
    let app = App::new("stop");
    for name in ["a.txt", "b.txt", "c.txt"] {
        app.home.write(&format!("Downloads/{name}"), name);
    }
    let before = app.home.tree();
    let asked = app.send("organize my downloads", &on());
    app.fake.stop_after.set(1);
    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "Moved 1 file", "{done}");
    assert_eq!(done["card"]["detail"], "Stopped after 1 of 3.", "{done}");
    assert!(app.home.read("Downloads/c.txt").is_some());

    let done = app.yes(&app.send("undo the sorting", &on()));
    assert_eq!(done["card"]["title"], "Put back 1 file", "{done}");
    assert_eq!(app.home.tree(), before);
}

#[test]
fn a_change_that_was_cut_off_is_put_back_from_what_was_written_first() {
    let mut app = App::new("cut");
    for name in ["a.txt", "b.txt", "c.txt"] {
        app.home.write(&format!("Downloads/{name}"), name);
    }
    let asked = app.send("organize my downloads", &on());
    // Only the record of what is about to be done is written: the app ends before anything else.
    app.fake.saved.writes_left(Some(1));
    app.yes(&asked);
    assert!(app.home.read("Downloads/Documents/c.txt").is_some());

    app.fake.saved.writes_left(None);
    app.restart();
    let done = app.yes(&app.send("undo the sorting", &on()));
    assert_eq!(done["card"]["title"], "Put back 3 files", "{done}");
    for name in ["a.txt", "b.txt", "c.txt"] {
        let path = format!("Downloads/{name}");
        assert_eq!(app.home.read(&path).as_deref(), Some(name));
    }
}

#[test]
fn nothing_moves_when_the_way_back_cannot_be_written() {
    let app = App::new("full");
    app.home.write("Downloads/a.txt", "a");
    let before = app.home.tree();
    let asked = app.send("organize my downloads", &on());
    app.fake.saved.writes_left(Some(0));
    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "I changed nothing", "{done}");
    assert_eq!(app.home.tree(), before);
}

#[test]
fn a_renaming_shows_old_and_new_names_and_is_taken_back() {
    let app = App::new("rename");
    for name in ["Report.TXT", "b.txt", "Notes.md"] {
        app.home.write(&format!("Downloads/{name}"), name);
    }
    let names = || -> Vec<String> { app.home.tree().into_keys().collect() };
    let before = names();

    let asked = app.send("rename my files in downloads to lowercase", &on());
    let lines = asked["cards"][1]["markdown"].as_str().unwrap_or_default();
    assert!(lines.contains("report.txt"), "{asked}");
    let question = confirm_of(&asked).unwrap();
    assert_eq!(question["title"], "Rename 2 files in Downloads?");
    assert_eq!(names(), before);
    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "Renamed 2 files", "{done}");
    assert_eq!(
        names(),
        [
            "Downloads/b.txt",
            "Downloads/notes.md",
            "Downloads/report.txt"
        ]
    );

    let done = app.yes(&app.send("undo the renaming", &on()));
    assert_eq!(done["card"]["title"], "Put back 2 files", "{done}");
    assert_eq!(names(), before);
}

#[test]
fn a_new_name_that_is_taken_is_never_given() {
    let app = App::new("taken");
    app.home.write("Downloads/report.txt", "first");
    app.home.write("Downloads/Report-1.txt", "second");
    let asked = app.send("rename my files in downloads: remove \"-1\"", &on());
    assert_eq!(title_of(&asked), "There is nothing to rename", "{asked}");

    // One taken only after the preview is not written over.
    let asked = app.send("rename my files in downloads: add \"x\" at the end", &on());
    app.home.write("Downloads/reportx.txt", "theirs");
    let done = app.yes(&asked);
    assert_eq!(done["card"]["title"], "Renamed 1 file", "{done}");
    assert_eq!(
        app.home.read("Downloads/reportx.txt").as_deref(),
        Some("theirs")
    );
    assert_eq!(
        app.home.read("Downloads/report.txt").as_deref(),
        Some("first")
    );
    assert_eq!(
        app.home.read("Downloads/Report-1x.txt").as_deref(),
        Some("second")
    );
}

#[test]
fn copies_are_listed_first_and_one_of_each_set_stays() {
    let app = App::new("copies");
    app.home.write("Downloads/a.txt", "hello");
    app.home.write("Downloads/a (2).txt", "hello");
    app.home.write("Downloads/old/a.txt", "hello");
    // Of the same size and not the same.
    app.home.write("Downloads/b.txt", "world");
    let before = app.home.tree();

    let found = app.send("find duplicate files in downloads", &on());
    assert_eq!(title_of(&found), "1 copy in Downloads", "{found}");
    let lines = found["cards"][1]["markdown"].as_str().unwrap_or_default();
    assert!(lines.contains("a (2).txt"), "{found}");
    let detail = found["cards"][0]["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("1 more in other folders stay"), "{detail}");
    assert_eq!(app.home.tree(), before);

    let found = app.send("find all duplicate files in downloads", &on());
    let question = confirm_of(&found).unwrap();
    assert_eq!(
        question["title"],
        "Move 2 copies in Downloads to the Recycle Bin?"
    );
    assert_eq!(question["danger"], true);
    let done = app.yes(&found);
    assert_eq!(
        done["card"]["title"], "Moved 2 files to the Recycle Bin",
        "{done}"
    );
    let left: Vec<String> = app
        .home
        .tree()
        .into_iter()
        .filter(|(_, text)| text == "hello")
        .map(|(name, _)| name)
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(app.home.read("Downloads/b.txt").as_deref(), Some("world"));
    assert_eq!(app.fake.bin.borrow().len(), 2);

    let undone = app.send("undo", &on());
    assert_eq!(
        title_of(&undone),
        "Those copies are in the Recycle Bin",
        "{undone}"
    );
}

#[test]
fn a_copy_stays_when_the_file_that_would_stay_changed() {
    let app = App::new("changed");
    app.home.write("Downloads/a.txt", "hello");
    app.home.write("Downloads/a (2).txt", "hello");
    let found = app.send("find duplicate files in downloads", &on());
    app.home.write("Downloads/a.txt", "HELLO");
    let done = app.yes(&found);
    assert_eq!(done["card"]["title"], "No file was removed", "{done}");
    assert_eq!(
        app.home.read("Downloads/a (2).txt").as_deref(),
        Some("hello")
    );
    assert!(app.fake.bin.borrow().is_empty());
}

#[test]
fn a_private_session_keeps_its_changes_off_the_disk_and_forgets_them_as_it_ends() {
    let app = App::new("private");
    app.home.write("Downloads/secret.txt", "s");
    app.private.set(true);
    app.fake.recorded.set(false);
    let done = app.yes(&app.send("organize my downloads", &on()));
    assert_eq!(done["card"]["title"], "Moved 1 file", "{done}");
    assert!(!app.fake.saved.text().contains("secret"));

    app.journal.lock().unwrap().session_end().end();
    app.private.set(false);
    let answer = app.send("undo the sorting", &on());
    assert_eq!(title_of(&answer), "There is nothing to undo", "{answer}");
}

#[cfg(unix)]
#[test]
fn a_link_is_never_followed_out_of_the_folder() {
    let app = App::new("link");
    app.home.write("Downloads/a.txt", "a");
    let link = app.home.0.join("Downloads/Documents");
    std::os::unix::fs::symlink(app.home.0.join("Desktop"), link).unwrap();
    let answer = app.send("organize my downloads", &on());
    assert_eq!(title_of(&answer), "There is nothing to sort", "{answer}");
    assert_eq!(app.home.read("Downloads/a.txt").as_deref(), Some("a"));
}
