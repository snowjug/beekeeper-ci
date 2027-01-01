//! What the app keeps between requests: the timers and notes with their files, the latest requests and the weather that
//! was fetched; and the clock that fires what is due.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::{
    Confirmations, Fired, HistoryBook, NoteBook, Stops, Ticket, TimerBook, TimerKind, WeatherCache,
    WorkspaceBook, forget,
};
use beekeeper_core::audit;
use beekeeper_core::clipboard::Clipboard;
use beekeeper_core::commands::Turn;
use beekeeper_core::context::Recent;
use beekeeper_core::file_changes::journal::{ChangeJournal, SessionEnd};
use beekeeper_core::focus::Focus;
use beekeeper_core::memory::Memory;
use beekeeper_core::routines::Routines;
use beekeeper_platform::seal::SealedFile;
use beekeeper_platform::{ChangeFile, documents};
use chrono::Utc;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::shell::{self, ASSISTANT};

/// The clock looks at least this often, so that a change of the time or a wake from sleep is soon seen.
const LOOK: i64 = 30_000;
/// A wait that took this much longer than asked is a PC that slept: what came due meanwhile is missed.
const SLEPT: i64 = 60_000;

pub struct Desk {
    pub weather: Mutex<WeatherCache>,
    pub timers: Mutex<TimerBook>,
    pub notes: Mutex<NoteBook>,
    pub history: Mutex<HistoryBook>,
    pub turns: Mutex<Vec<Turn>>,
    pub last_answer: Mutex<Option<(u64, String)>>,
    pub recent: Mutex<Recent>,
    pub memory: Mutex<Memory>,
    pub confirms: Mutex<Confirmations>,
    /// Focus mode, and what the pages were last told of it.
    pub focus: Mutex<Focus>,
    pub focus_told: Mutex<Value>,
    /// The meeting under way.
    pub routines: Mutex<Routines>,
    /// The kept workspaces (`workspaces.json`).
    pub workspaces: Mutex<WorkspaceBook>,
    /// The clipboard history, which the watcher fills while it is on.
    pub clipboard: Mutex<Clipboard>,
    /// The changes of the user's files, which "undo" takes back.
    pub journal: Mutex<ChangeJournal>,
    /// Tells it that a private session ended, also while a change is being made.
    session_end: SessionEnd,
    /// The user's stops and requests.
    pub stops: Stops,
    timers_file: PathBuf,
    notes_file: PathBuf,
    history_file: PathBuf,
    workspaces_file: PathBuf,
    /// The Electron app's data folder, whose books are copied once.
    electron: Option<PathBuf>,
    /// Wakes the clock after a change.
    clock: Sender<()>,
    started: i64,
    ids: AtomicU64,
    /// Quit was stopped once because a change was not on the disk.
    quit_warned: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> i64 {
    Utc::now().timestamp_millis()
}

fn load_timers(file: &Path, earlier: Option<&Path>) -> TimerBook {
    let at = now();
    documents::open(
        file,
        earlier,
        at,
        |text| TimerBook::load(text, at),
        TimerBook::unreadable,
    )
}

fn load_notes(file: &Path, earlier: Option<&Path>) -> NoteBook {
    documents::open(file, earlier, now(), NoteBook::load, NoteBook::unreadable)
}

fn load_history(file: &Path, earlier: Option<&Path>) -> HistoryBook {
    documents::open(
        file,
        earlier,
        now(),
        HistoryBook::load,
        HistoryBook::unreadable,
    )
}

fn load_workspaces(file: &Path, earlier: Option<&Path>) -> WorkspaceBook {
    documents::open(
        file,
        earlier,
        now(),
        WorkspaceBook::load,
        WorkspaceBook::unreadable,
    )
}

fn write(file: &Path, revision: u64, text: &str) -> Option<u64> {
    match documents::write(file, text) {
        Ok(()) => Some(revision),
        Err(error) => {
            eprintln!("A file of Beekeeper could not be saved: {error}");
            None
        }
    }
}

/// The Electron app's books that `Desk::open` copies.
pub fn copied(keeps_history: bool) -> &'static [&'static str] {
    if keeps_history {
        &[
            "timers.json",
            "notes.json",
            "workspaces.json",
            "file-changes.json",
            "history.json",
        ]
    } else {
        &[
            "timers.json",
            "notes.json",
            "workspaces.json",
            "file-changes.json",
        ]
    }
}

impl Desk {
    /// The books of the app's data folder; the Electron app's are copied there the first time, its history only when
    /// `keeps_history` says that history is saved.
    pub fn open(data: &Path, electron: Option<&Path>, keeps_history: bool) -> (Desk, Receiver<()>) {
        let timers_file = data.join("timers.json");
        let notes_file = data.join("notes.json");
        let history_file = data.join("history.json");
        let workspaces_file = data.join("workspaces.json");
        let earlier = |name: &str| electron.map(|folder| folder.join(name));
        let earlier_history = earlier("history.json").filter(|_| keeps_history);
        let mut journal = ChangeJournal::new(Box::new(ChangeFile::new(
            data.join("file-changes.json"),
            earlier("file-changes.json"),
        )));
        // Read now, which copies the Electron app's.
        journal.load();
        let (clock, wake) = channel();
        let desk = Desk {
            weather: Mutex::default(),
            timers: Mutex::new(load_timers(&timers_file, earlier("timers.json").as_deref())),
            notes: Mutex::new(load_notes(&notes_file, earlier("notes.json").as_deref())),
            history: Mutex::new(load_history(&history_file, earlier_history.as_deref())),
            workspaces: Mutex::new(load_workspaces(
                &workspaces_file,
                earlier("workspaces.json").as_deref(),
            )),
            turns: Mutex::default(),
            last_answer: Mutex::default(),
            recent: Mutex::default(),
            memory: Mutex::new(Memory::new(Box::new(SealedFile::new(
                data.join("memory.bin"),
            )))),
            confirms: Mutex::new(Confirmations::audited(data.join(audit::FOLDER))),
            focus: Mutex::default(),
            focus_told: Mutex::new(json!({ "active": false })),
            // The start time tells this run's meetings from those of an earlier one.
            routines: Mutex::new(Routines::new(now() as u32)),
            clipboard: Mutex::default(),
            session_end: journal.session_end(),
            journal: Mutex::new(journal),
            stops: Stops::default(),
            timers_file,
            notes_file,
            history_file,
            workspaces_file,
            electron: electron.map(Path::to_path_buf),
            clock,
            started: now(),
            ids: AtomicU64::new(1),
            quit_warned: AtomicBool::new(false),
        };
        (desk, wake)
    }

    /// An id that does not repeat after a restart: timers and notes keep theirs.
    pub fn new_id(&self) -> String {
        format!(
            "r{:x}-{}",
            self.started,
            self.ids.fetch_add(1, Ordering::Relaxed)
        )
    }

    /// A book that another program held is read again.
    pub fn reread(&self) {
        let earlier = |name: &str| self.electron.as_ref().map(|folder| folder.join(name));
        let mut timers = lock(&self.timers);
        if !timers.readable() {
            *timers = load_timers(&self.timers_file, earlier("timers.json").as_deref());
        }
        drop(timers);
        let mut notes = lock(&self.notes);
        if !notes.readable() {
            *notes = load_notes(&self.notes_file, earlier("notes.json").as_deref());
        }
        drop(notes);
        let mut history = lock(&self.history);
        if !history.readable() {
            // What was not copied at the start stays in the Electron app.
            *history = load_history(&self.history_file, None);
        }
        drop(history);
        let mut workspaces = lock(&self.workspaces);
        if !workspaces.readable() {
            *workspaces =
                load_workspaces(&self.workspaces_file, earlier("workspaces.json").as_deref());
        }
    }

    /// Workspaces were switched off, read-only mode was switched on, or a private session began or ended.
    pub fn halt_workspaces(&self) {
        lock(&self.workspaces).halt();
    }

    /// `privacy:clearNotes`: how many notes were deleted, once that is on the disk.
    pub fn clear_notes(&self) -> Result<usize, String> {
        self.reread();
        let count = {
            let mut notes = lock(&self.notes);
            if !notes.readable() {
                return Err("Another program holds your notes. Try again.".to_string());
            }
            notes.clear()
        };
        if !self.save() {
            return Err("Not saved yet. Beekeeper keeps trying.".to_string());
        }
        self.remove_earlier("notes.json")?;
        Ok(count)
    }

    fn save_books(&self) -> bool {
        let mut saved = true;
        let mut timers = lock(&self.timers);
        if let Some((revision, text)) = timers.unsaved() {
            match write(&self.timers_file, revision, &text) {
                Some(revision) => timers.saved(revision),
                None => saved = false,
            }
        }
        drop(timers);
        let mut notes = lock(&self.notes);
        if let Some((revision, text)) = notes.unsaved() {
            match write(&self.notes_file, revision, &text) {
                Some(revision) => notes.saved(revision),
                None => saved = false,
            }
        }
        drop(notes);
        let mut workspaces = lock(&self.workspaces);
        if let Some((revision, text)) = workspaces.unsaved() {
            match write(&self.workspaces_file, revision, &text) {
                Some(revision) => workspaces.saved(revision),
                None => saved = false,
            }
        }
        drop(workspaces);
        let mut history = lock(&self.history);
        if let Some((revision, text)) = history.unsaved() {
            match write(&self.history_file, revision, &text) {
                Some(revision) => history.saved(revision),
                None => saved = false,
            }
        }
        saved
    }

    /// Writes what changed; false when some of it is still not on the disk.
    pub fn save(&self) -> bool {
        let saved = self.save_books();
        if saved {
            self.quit_warned.store(false, Ordering::Release);
        }
        saved
    }

    /// The clock looks at the books again, and writes what is not written.
    pub fn wake_clock(&self) {
        let _ = self.clock.send(());
    }

    /// After a button changed a book: it is written, and the clock looks at the new times.
    pub fn changed(&self) -> bool {
        let saved = self.save();
        self.wake_clock();
        saved
    }

    /// Esc: what runs is stopped, and what waits for a yes is dropped. Focus goes on, as Esc is also how the bar is
    /// closed.
    pub fn stop(&self) {
        self.stops.stop();
        lock(&self.confirms).cancel(None);
    }

    /// The bar was put away: see `Confirmations::disarm_power`.
    pub fn disarm_power(&self) {
        lock(&self.confirms).disarm_power();
    }

    /// See `Confirmations::claim_countdown`.
    pub fn claim_countdown(&self, id: &str) -> Option<Ticket> {
        lock(&self.confirms).claim_countdown(id)
    }

    /// Drops the question, or all of them; how many.
    pub fn cancel_pending(&self, id: Option<&str>) -> usize {
        lock(&self.confirms).cancel(id)
    }

    /// `assistant:history`.
    pub fn history_list(&self, input: &Value) -> Value {
        let query = input["query"].as_str();
        let limit = input["limit"].as_u64().map(|limit| limit.min(200) as usize);
        let (entries, total) = lock(&self.history).list(query, limit);
        json!({ "entries": entries, "total": total })
    }

    /// `assistant:recall`: what the Up arrow brings back.
    pub fn recall(&self, input: &Value) -> Value {
        let offset = input["offset"].as_u64().unwrap_or_default() as usize;
        json!(lock(&self.history).recall(offset))
    }

    /// `assistant:clearHistory`: how many rows there were.
    pub fn clear_history(&self) -> Result<usize, String> {
        let count = lock(&self.history)
            .clear()
            .ok_or("The history could not be read.")?;
        self.forget_conversation();
        if !self.changed() {
            return Err("The history could not be saved.".to_string());
        }
        self.remove_earlier("history.json")?;
        Ok(count)
    }

    /// The copy that the Electron app kept goes with what is cleared: this app takes its place.
    fn remove_earlier(&self, name: &str) -> Result<(), String> {
        let Some(folder) = &self.electron else {
            return Ok(());
        };
        documents::remove_copy(folder, name).map_err(|error| {
            eprintln!("The old {name} could not be removed: {error}");
            "The old app's copy could not be removed. Try again.".to_string()
        })
    }

    /// `assistant:deleteHistory`.
    pub fn delete_history(&self, input: &Value) -> Result<Value, String> {
        let ids: Vec<&str> = input["ids"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let (removed, requests) = lock(&self.history)
            .remove(&ids)
            .ok_or("The history could not be read.")?;
        forget(&self.turns, &self.last_answer, &self.recent, &requests);
        lock(&self.confirms).cancel(None);
        Ok(json!({ "removed": removed, "saved": self.changed() }))
    }

    /// A private session ended: what was said in it and what it changed are forgotten.
    pub fn end_private_session(&self) {
        self.session_end.end();
        self.forget_conversation();
    }

    /// The turns, the last answer, the recent exchanges and a question that waits are dropped: a cleared history or an
    /// ended private session leaves nothing for a follow-up.
    pub fn forget_conversation(&self) {
        // First: a request that still runs keeps nothing of itself from now on.
        lock(&self.recent).clear();
        lock(&self.turns).clear();
        *lock(&self.last_answer) = None;
        lock(&self.confirms).cancel(None);
    }

    /// "forget that" and the numbers of a list that was shown mean nothing any more.
    pub fn forget_shown_memories(&self) {
        lock(&self.memory).forget_shown();
    }

    pub fn running(&self) -> Value {
        let running = lock(&self.timers).list(now());
        Value::Array(running.iter().map(|record| record.to_json()).collect())
    }

    /// Whether it was cancelled, and whether that is on the disk.
    pub fn cancel(&self, id: &str) -> (bool, bool) {
        let cancelled = lock(&self.timers).cancel(id);
        (cancelled, self.changed())
    }
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        eprintln!("The notification could not be shown: {error}");
    }
}

/// Quit writes what is not on the disk yet. When that fails it says so, and the next Quit goes anyway.
pub fn quit(app: &AppHandle) {
    leave(app, "Quit again to close anyway.", |app| app.exit(0));
}

/// Restarts, after writing as `quit` does: asked through the event loop, so that the app's end is as when it quits.
pub fn restart(app: &AppHandle) {
    leave(
        app,
        "Restart again to restart anyway.",
        AppHandle::request_restart,
    );
}

fn leave(app: &AppHandle, again: &str, how: impl FnOnce(&AppHandle)) {
    let desk = app.state::<Desk>();
    if desk.save() || desk.quit_warned.swap(true, Ordering::AcqRel) {
        how(app);
    } else {
        notify(app, "Not saved yet", again);
    }
}

/// A notification, the bar with the finished card and its chime (`timers.onFire` of the app).
fn tell(app: &AppHandle, fired: Fired) {
    let title = match fired.record.kind {
        TimerKind::Timer => "Time's up",
        TimerKind::Alarm => "Alarm",
        TimerKind::Reminder => "Reminder",
    };
    notify(app, title, &fired.record.label);
    let event = json!({ "timer": fired.record.to_json(), "missed": fired.missed });
    shell::on_main(app, move |app| {
        // A bar that is up keeps what it holds (typed words, cards of other timers): only a hidden one is shown.
        if !shell::visible(app) {
            shell::show(app, "api");
        }
        shell::send(app, ASSISTANT, "assistant:timerFired", event);
    });
}

/// Fires what is due, on a thread of its own, until the app ends.
pub fn run_clock(app: AppHandle, wake: Receiver<()>) {
    let spawned = std::thread::Builder::new()
        .name("clock".into())
        .spawn(move || {
            let desk = app.state::<Desk>();
            // What came due while the app was not running is missed.
            let mut fired = lock(&desk.timers).start(now());
            loop {
                for timer in fired {
                    #[cfg(windows)]
                    crate::notch_panel::fired(&app, &timer.record);
                    tell(&app, timer);
                }
                desk.save();
                let asked = lock(&desk.timers)
                    .next_due()
                    .map_or(LOOK, |due| (due - now()).clamp(0, LOOK));
                let before = now();
                let wait = Duration::from_millis(u64::try_from(asked).unwrap_or_default());
                if wake.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
                desk.reread();
                let at = now();
                // A change that is being made keeps the record to itself; the clock looks again.
                if let Ok(mut journal) = desk.journal.try_lock() {
                    journal.expire(at);
                }
                let mut timers = lock(&desk.timers);
                fired = if at - before > asked + SLEPT {
                    timers.start(at)
                } else {
                    timers.fire_due(at)
                };
            }
        });
    if let Err(error) = spawned {
        eprintln!("Timers and alarms cannot fire: {error}");
    }
}
