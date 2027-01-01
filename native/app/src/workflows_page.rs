//! The Workflows page of Settings (`workflows:*`, `src/main/workflows`): the Electron app's files, read and written as
//! it does; every change that can't be taken back is asked about in a window of the system; and a run goes as its voice
//! command does.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use beekeeper_core::actions::{self, Machine, Outcome, Platform, Verdict};
use beekeeper_core::audit;
use beekeeper_core::commands::Context;
use beekeeper_core::recorder::Recorder;
use beekeeper_core::settings;
use beekeeper_core::workflow_edit::{self, Change};
use beekeeper_core::workflow_page::{
    self as page, Edit, HistoryWrite, Kept, Loaded, Problem, Question, Unimportable,
    Write as ListWrite,
};
use beekeeper_platform::{SystemPlatform, documents};
use chrono::{Local, Utc};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{DialogExt as _, FileDialogBuilder};

use crate::ask;
use crate::desk::{self, Desk};
use crate::guardian_page;
use crate::preferences::SETTINGS;
use crate::shell::{self, Shell};

/// The Electron app's files, in its data folder.
const LIST: &str = "workflows/workflows.json";
const HISTORY: &str = "workflows/workflow-history.json";
const PHRASES: &str = "workflow-phrases.json";
const TIMES: &str = "workflow-schedules.json";
const TRIGGERS: &str = "workflow-triggers.json";

/// Held for each change of the files, with what was last seen of the list, for its revision.
static SEEN: Mutex<Seen> = Mutex::new(Seen {
    revision: 0,
    list: None,
});

struct Seen {
    revision: u64,
    list: Option<String>,
}

fn lock() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A window of the page, or a run of it, is under way: one at a time.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The page is told as it is taken and let go, so take it only while `SEEN` is not held.
struct Busy<'a>(&'a AppHandle);

impl<'a> Busy<'a> {
    fn take(app: &'a AppHandle) -> Option<Self> {
        if BUSY.swap(true, Ordering::SeqCst) {
            return None;
        }
        publish(app);
        Some(Self(app))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
        publish(self.0);
    }
}

/// The page's channels, on a blocking thread; only the settings window may call them.
pub fn answer(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    let invalid = || format!("Invalid input for {channel}");
    let id = || input["id"].as_str().filter(|id| page::is_id(id));
    Ok(match channel {
        "workflows:view" => view(app),
        "workflows:run" => {
            let values = input["values"]
                .as_object()
                .filter(|values| values.len() <= 12)
                .ok_or_else(invalid)?;
            run(app, id().ok_or_else(invalid)?, values)
        }
        "workflows:delete" | "workflows:clear" | "workflows:repair" | "workflows:startFresh" => {
            let revision = input["revision"].as_u64().ok_or_else(invalid)?;
            let edit = match channel {
                "workflows:delete" => Edit::Delete(id().ok_or_else(invalid)?.to_string()),
                "workflows:clear" => Edit::Clear,
                "workflows:repair" => Edit::Repair,
                _ => Edit::StartFresh,
            };
            change(app, &edit, revision)
        }
        "workflows:clearHistory" | "workflows:startFreshHistory" => {
            let stamp = input["stamp"]
                .as_str()
                .filter(|stamp| stamp.len() <= 80)
                .ok_or_else(invalid)?;
            change_history(app, channel == "workflows:startFreshHistory", stamp)
        }
        "workflows:setPhrase" => {
            let phrase = match input.get("phrase") {
                Some(Value::Null) => None,
                Some(Value::String(text)) if text.encode_utf16().count() <= 200 => {
                    Some(text.as_str())
                }
                _ => return Err(invalid()),
            };
            set_phrase(app, id().ok_or_else(invalid)?, phrase)
        }
        "workflows:export" => export(app, id().ok_or_else(invalid)?),
        "workflows:import" => import(app),
        "workflows:record" => start_recording(app),
        "workflows:reviewRecording" => keep_recording(app),
        "workflows:discardRecording" => discard_recording(app),
        "workflows:editable" => editable(app, id().ok_or_else(invalid)?),
        "workflows:edit" => {
            let wanted = workflow_edit::parse(input).ok_or_else(invalid)?;
            edit_workflow(app, &wanted)
        }
        _ => return Err(format!("Not in the Rust app yet: {channel}")),
    })
}

fn done() -> Value {
    json!({ "ok": true })
}

fn refused(reason: &str) -> Value {
    json!({ "ok": false, "reason": reason })
}

fn answered(result: Result<(), &str>) -> Value {
    result.map_or_else(refused, |()| done())
}

/// The Electron app's data folder, as the voice commands read it (`shell.rs`).
fn data_folder() -> Option<PathBuf> {
    settings::electron_data(std::env::var_os("BEEKEEPER_USER_DATA"), dirs::config_dir())
}

fn read(data: Option<&Path>, name: &str, most: usize) -> page::File {
    data.map_or(page::File::Unavailable, |data| {
        read_file(&data.join(name), most)
    })
}

/// Reads a file as the Electron app looks at one, with a few tries while another program has it.
fn read_file(path: &Path, most: usize) -> page::File {
    let mut tries = 0;
    loop {
        let mut bytes = Vec::new();
        let read =
            File::open(path).and_then(|file| file.take(most as u64 + 1).read_to_end(&mut bytes));
        match read {
            Ok(_) => return page::File::Bytes(bytes),
            Err(error) if error.kind() == ErrorKind::NotFound => return page::File::Absent,
            Err(error) if in_use(&error) && tries < 4 => {
                tries += 1;
                sleep(Duration::from_millis(50 * tries));
            }
            Err(error) if in_use(&error) => return page::File::Locked,
            Err(_) => return page::File::Unavailable,
        }
    }
}

/// Another program has it, or the user may not read it.
fn in_use(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ResourceBusy | ErrorKind::WouldBlock
    )
        // A sharing or a lock violation of Windows.
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)))
}

fn look_list(seen: &mut Seen, data: Option<&Path>) -> Loaded<page::Store> {
    let store = page::load_store(read(data, LIST, page::STORE_BYTES));
    let signature = store.signature();
    if seen.list.as_ref().is_some_and(|list| *list != signature) {
        seen.revision += 1;
    }
    seen.list = Some(signature);
    store
}

fn look_history(data: Option<&Path>) -> Loaded<page::History> {
    page::load_history(read(data, HISTORY, page::HISTORY_BYTES))
}

fn view(app: &AppHandle) -> Value {
    let data = data_folder();
    let data = data.as_deref();
    let shell = app.state::<Shell>();
    let settings = shell.settings();
    let mut seen = lock();
    let store = look_list(&mut seen, data);
    let phrases = match read(data, PHRASES, page::SIDE_BYTES) {
        page::File::Bytes(bytes) => page::read_phrases(&bytes).unwrap_or_default(),
        _ => BTreeMap::new(),
    };
    let switches = page::Switches {
        enabled: settings["workflows"]["enabled"] == true,
        history: settings["workflows"]["history"] == true,
        private: shell.private(),
        confirming: BUSY.load(Ordering::SeqCst),
        revision: seen.revision,
        recording: with_recorder(app, |held| held.status(Utc::now().timestamp_millis())).flatten(),
    };
    page::view(&store, &look_history(data), &phrases, &switches)
}

/// The page is shown the workflows again, while there is one. Workflows switched off, or a private session, throw a
/// recording away.
pub fn changed(app: &AppHandle) {
    if barred(app).is_some() {
        with_recorder(app, Recorder::discard);
    }
    if app.get_webview_window(SETTINGS).is_some() {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || publish(&app));
    }
}

fn publish(app: &AppHandle) {
    if app.get_webview_window(SETTINGS).is_some() {
        shell::send(app, SETTINGS, "workflows:changed", view(app));
    }
}

/// `workflows:run`: as its voice command runs it (Guardian for each step, the window of the system, never in a private
/// session).
fn run(app: &AppHandle, id: &str, values: &Map<String, Value>) -> Value {
    let enabled = || app.state::<Shell>().settings()["workflows"]["enabled"] == true;
    if !enabled() {
        return refused("off");
    }
    if app.state::<Shell>().private() {
        return refused("private");
    }
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let store = look_list(&mut lock(), data_folder().as_deref());
    let Some(record) = store.ready().and_then(|held| held.get(id)) else {
        return refused("missing");
    };
    let Some(values) = page::values_of(&record.workflow["params"], values) else {
        return refused("values");
    };
    // The run is a yes to a question: only a stop ends it.
    let ticket = app.state::<Desk>().stops.confirmed();
    let _running = guardian_page::running(app);
    let settings = app.state::<Shell>().settings();
    let (verdict, outcome) = ask::with_machine(app, &ticket, |machine| {
        // The switch turned off while the window is open ends it, as a private session does.
        let off = || (machine.private_now)() || !enabled();
        let machine = Machine {
            private_now: &off,
            ..*machine
        };
        actions::run_workflow(id, &record.workflow, &values, &settings, &machine)
    });
    let name = record.workflow["name"].as_str().unwrap_or_default();
    match verdict {
        // The steps' cards are for no bar here: a notification says how it went.
        Verdict::Done => {
            desk::notify(app, name, &came_to(&outcome));
            json!({ "ok": true, "taskId": app.state::<Desk>().new_id() })
        }
        Verdict::NotRunnable => {
            desk::notify(app, name, &came_to(&outcome));
            refused("not-runnable")
        }
        Verdict::Off => refused("off"),
        Verdict::Private => refused("private"),
        Verdict::TooLong => refused("too-long"),
        Verdict::Declined => refused("declined"),
        Verdict::Changed => refused("changed"),
    }
}

/// The first warning of a run's cards, else what it says.
fn came_to(outcome: &Outcome) -> String {
    let warned = outcome
        .cards
        .iter()
        .find(|card| matches!(card["tone"].as_str(), Some("warning" | "error")));
    match warned {
        Some(card) => [card["title"].as_str(), card["detail"].as_str()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(": "),
        None => outcome
            .speech
            .clone()
            .unwrap_or_else(|| "Done.".to_string()),
    }
}

/// A change of the list that can't be taken back, asked about in a window of the system.
fn change(app: &AppHandle, edit: &Edit, revision: u64) -> Value {
    if app.state::<Shell>().private() {
        return refused("private");
    }
    // The Electron app writes its files anew from what it holds: a change made while it runs would be undone.
    if shell::electron_runs() {
        return refused("busy");
    }
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let Some(data) = data_folder() else {
        return refused("unreadable");
    };
    let (seen_revision, question) = {
        let mut seen = lock();
        let store = look_list(&mut seen, Some(&data));
        (seen.revision, page::question(edit, &store))
    };
    if seen_revision != revision {
        return refused("changed");
    }
    let done = question
        .and_then(|question| asked(app, &question))
        .and_then(|()| {
            let mut seen = lock();
            let store = look_list(&mut seen, Some(&data));
            if seen.revision != revision {
                return Err("changed");
            }
            commit(app, &mut seen, &data, page::apply(edit, &store)?)
        });
    answered(done.and_then(|()| {
        let _files = lock();
        match edit {
            Edit::Delete(id) => forget(&data, Some(id)),
            Edit::Clear => forget(&data, None),
            Edit::Repair | Edit::StartFresh => Ok(()),
        }
    }))
}

/// Writes what the yes to a change came to.
fn commit(
    app: &AppHandle,
    seen: &mut Seen,
    data: &Path,
    change: ListWrite,
) -> Result<(), &'static str> {
    let path = data.join(LIST);
    match change {
        ListWrite::Nothing => Ok(()),
        ListWrite::PutAside(hash) => put_aside(&path, page::STORE_BYTES, &hash),
        ListWrite::List { records, backup } => {
            let text = page::store_text(&records);
            if text.len() > page::STORE_BYTES || (backup && copy_aside(&path).is_err()) {
                return Err("failed");
            }
            save(app, seen, &path, &text)
        }
    }
}

/// Writes the list, while no private session is on.
fn save(app: &AppHandle, seen: &mut Seen, path: &Path, text: &str) -> Result<(), &'static str> {
    let saved = write(path, text, &|| !app.state::<Shell>().private()).answer();
    // What the file holds is not known: the page must look again.
    if saved == Err("unknown") {
        seen.revision += 1;
        seen.list = None;
    }
    saved
}

fn change_history(app: &AppHandle, start_fresh: bool, stamp: &str) -> Value {
    if app.state::<Shell>().private() {
        return refused("private");
    }
    if shell::electron_runs() {
        return refused("busy");
    }
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let Some(data) = data_folder() else {
        return refused("unreadable");
    };
    let history = look_history(Some(&data));
    if page::stamp(&history) != stamp {
        return refused("changed");
    }
    answered(
        page::history_question(start_fresh, &history)
            .and_then(|question| asked(app, &question))
            .and_then(|()| {
                let _files = lock();
                let history = look_history(Some(&data));
                if page::stamp(&history) != stamp {
                    return Err("changed");
                }
                let path = data.join(HISTORY);
                match page::apply_history(start_fresh, &history)? {
                    HistoryWrite::Nothing => Ok(()),
                    HistoryWrite::PutAside(hash) => put_aside(&path, page::HISTORY_BYTES, &hash),
                    HistoryWrite::Empty => {
                        let empty = page::history_text(&[]);
                        write(&path, &empty, &|| !app.state::<Shell>().private()).answer()
                    }
                }
            }),
    )
}

/// Asks, and says why nothing is done: the user's no, or what changed while the window was open.
fn asked(app: &AppHandle, question: &Question) -> Result<(), &'static str> {
    let enabled = || app.state::<Shell>().settings()["workflows"]["enabled"] == true;
    let was = enabled();
    let ticket = app.state::<Desk>().stops.confirmed();
    let yes = shell::confirmed_in_a_window(
        app,
        &format!("{}\n\n{}", question.title, question.detail),
        question.ok,
    );
    if app.state::<Shell>().private() || enabled() != was {
        return Err("changed");
    }
    if !yes || ticket.ended() {
        return Err("declined");
    }
    Ok(())
}

/// `workflows:setPhrase`: nothing is asked, as a voice command runs nothing by itself.
fn set_phrase(app: &AppHandle, id: &str, phrase: Option<&str>) -> Value {
    if app.state::<Shell>().private() {
        return refused("private");
    }
    if shell::electron_runs() {
        return refused("unavailable");
    }
    let done = give_phrase(app, id, phrase);
    publish(app);
    answered(done)
}

fn give_phrase(app: &AppHandle, id: &str, phrase: Option<&str>) -> Result<(), &'static str> {
    let data = data_folder().ok_or("unavailable")?;
    let mut seen = lock();
    let store = look_list(&mut seen, Some(&data));
    let held = store
        .ready()
        .filter(|held| held.get(id).is_some())
        .ok_or("missing")?;
    let path = data.join(PHRASES);
    let (phrases, broken) = match read_file(&path, page::SIDE_BYTES) {
        page::File::Absent => (BTreeMap::new(), false),
        page::File::Bytes(bytes) => {
            page::read_phrases(&bytes).map_or((BTreeMap::new(), true), |phrases| (phrases, false))
        }
        _ => return Err("unavailable"),
    };
    let now = Utc::now().timestamp_millis();
    let context = Context {
        now,
        zone: &Local,
        heard: false,
        turns: &[],
    };
    let next = page::with_phrase(&phrases, id, phrase, &held.records, &context)?;
    if next != phrases {
        // As `JsonStore` does, a file that is not what it should be is kept beside before it is written anew.
        if broken && fs::rename(&path, beside(&path, &format!(".corrupt-{now}"))).is_err() {
            return Err("unavailable");
        }
        match write(&path, &page::phrases_text(&next), &|| {
            !app.state::<Shell>().private()
        }) {
            Written::Done => {}
            Written::Refused => return Err("private"),
            Written::Failed | Written::Unknown => return Err("unavailable"),
        }
    }
    if phrase.is_none() && !remove(&beside(&path, ".exit.tmp")) {
        return Err("unsaved");
    }
    Ok(())
}

/// Takes the phrases, times and triggers of deleted workflows away (all of them for None), and says what is left.
fn forget(data: &Path, id: Option<&str>) -> Result<(), &'static str> {
    let phrases = forget_in(data, PHRASES, "phrases", id);
    forget_in(data, TIMES, "schedules", id);
    let triggers = forget_in(data, TRIGGERS, "triggers", id);
    if !phrases {
        Err("phrase-kept")
    } else if !triggers {
        Err("trigger-kept")
    } else {
        Ok(())
    }
}

/// False while what one of these files holds of them may still be there.
fn forget_in(data: &Path, name: &str, section: &str, id: Option<&str>) -> bool {
    let path = data.join(name);
    let done = match read_file(&path, page::SIDE_BYTES) {
        page::File::Absent => true,
        page::File::Bytes(bytes) => page::without(&bytes, section, id)
            .is_none_or(|text| write(&path, &text, &|| true) == Written::Done),
        _ => false,
    };
    // The copy that the Electron app made as it ended holds them too (`assertNoExitSnapshot`).
    done && remove(&beside(&path, ".exit.tmp"))
}

fn remove(path: &Path) -> bool {
    fs::remove_file(path).map_or_else(|error| error.kind() == ErrorKind::NotFound, |()| true)
}

/// A window of the system for a workflow's file, over the settings.
fn file_dialog(app: &AppHandle, title: &str) -> FileDialogBuilder<Wry> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter("Beekeeper workflow", &["json"]);
    if let Some(window) = app.get_webview_window(SETTINGS) {
        dialog = dialog.set_parent(&window);
    }
    dialog
}

/// `workflows:export`: to a file that the user names; the page learns only whether it was written.
fn export(app: &AppHandle, id: &str) -> Value {
    let enabled = || app.state::<Shell>().settings()["workflows"]["enabled"] == true;
    if !enabled() {
        return refused("off");
    }
    let store = look_list(&mut lock(), data_folder().as_deref());
    let Some(record) = store.ready().and_then(|held| held.get(id)) else {
        return refused("missing");
    };
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let ticket = app.state::<Desk>().stops.confirmed();
    let name = record.workflow["name"].as_str().unwrap_or_default();
    let chosen = file_dialog(app, "Export a workflow")
        .set_file_name(page::file_name(name))
        .blocking_save_file()
        .and_then(|chosen| chosen.into_path().ok());
    if !enabled() {
        return refused("changed");
    }
    let Some(path) = chosen.filter(|_| !ticket.ended()) else {
        return refused("declined");
    };
    let text = page::export_text(&record.workflow);
    match documents::replace(&path, |file| file.write_all(text.as_bytes())) {
        Ok(()) => done(),
        Err(error) => {
            eprintln!("A workflow could not be exported: {error}");
            refused("failed")
        }
    }
}

/// `workflows:import`: a file that the user names, kept when they say yes to every step of it. The page sends and learns
/// nothing of the file.
fn import(app: &AppHandle) -> Value {
    let allowed = || {
        let shell = app.state::<Shell>();
        !shell.private() && shell.settings()["workflows"]["enabled"] == true
    };
    if app.state::<Shell>().settings()["workflows"]["enabled"] != true {
        return refused("off");
    }
    if app.state::<Shell>().private() {
        return refused("private");
    }
    if shell::electron_runs() {
        return refused("busy");
    }
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let ticket = app.state::<Desk>().stops.confirmed();
    let chosen = file_dialog(app, "Import a workflow")
        .blocking_pick_file()
        .and_then(|chosen| chosen.into_path().ok());
    // What was chosen after a private session began or the switch was turned off is not read.
    if !allowed() {
        return refused("changed");
    }
    let Some(path) = chosen.filter(|_| !ticket.ended()) else {
        return refused("declined");
    };
    match bring_in(app, &path, &allowed) {
        Ok((id, kept)) => json!({ "ok": true, "id": id, "kept": kept }),
        Err(why) => refused(why),
    }
}

fn bring_in(
    app: &AppHandle,
    path: &Path,
    allowed: &dyn Fn() -> bool,
) -> Result<(String, &'static str), &'static str> {
    if !fs::metadata(path).is_ok_and(|file| file.is_file()) {
        return Err("unreadable");
    }
    let page::File::Bytes(bytes) = read_file(path, page::IMPORT_BYTES) else {
        return Err("unreadable");
    };
    if bytes.len() > page::IMPORT_BYTES {
        return Err("too-large");
    }
    let text = String::from_utf8(bytes).map_err(|_| "unreadable")?;
    let workflow = page::parse_file(&text).map_err(|problem| match problem {
        Problem::TooBig => "too-large",
        Problem::Invalid => "not-a-workflow",
    })?;
    let now = Utc::now().timestamp_millis();
    let context = Context {
        now,
        zone: &Local,
        heard: false,
        turns: &[],
    };
    let questions = page::import_questions(&workflow, &context).map_err(|why| match why {
        Unimportable::NotRunnable => "not-runnable",
        Unimportable::TooLong => "too-long",
    })?;
    for question in &questions {
        asked(app, question)?;
    }
    if !allowed() {
        return Err("changed");
    }
    let data = data_folder().ok_or("failed")?;
    let (id, unchanged) = add_to_list(app, &data, workflow, now)?;
    Ok((id, if unchanged { "unchanged" } else { "saved" }))
}

/// Adds a workflow to the list as it is, unless it is there already: its id, and whether it was.
fn add_to_list(
    app: &AppHandle,
    data: &Path,
    workflow: Value,
    now: i64,
) -> Result<(String, bool), &'static str> {
    let id = new_id();
    let mut seen = lock();
    let store = look_list(&mut seen, Some(data));
    match page::keep(
        &store,
        workflow,
        &id,
        u64::try_from(now).unwrap_or_default(),
    )? {
        Kept::Unchanged(id) => Ok((id, true)),
        Kept::Added(records) => {
            save(
                app,
                &mut seen,
                &data.join(LIST),
                &page::store_text(&records),
            )?;
            Ok((id, false))
        }
    }
}

/// Why nothing is recorded or changed now.
fn barred(app: &AppHandle) -> Option<&'static str> {
    let shell = app.state::<Shell>();
    if shell.settings()["workflows"]["enabled"] != true {
        Some("off")
    } else {
        shell.private().then_some("private")
    }
}

/// What `read` makes of the recording, once the app keeps one.
fn with_recorder<T>(app: &AppHandle, read: impl FnOnce(&mut Recorder) -> T) -> Option<T> {
    let platform = app.try_state::<SystemPlatform>()?;
    let recorder = platform.recorder()?;
    let mut recorder = recorder.lock().unwrap_or_else(PoisonError::into_inner);
    Some(read(&mut recorder))
}

/// Goes up at each change of the recording that the page shows.
pub fn recording_changes(app: &AppHandle) -> u64 {
    with_recorder(app, |held| held.changes()).unwrap_or_default()
}

/// A press of Stop ends the noting; what was noted waits.
pub fn stop_recording(app: &AppHandle) {
    with_recorder(app, Recorder::end);
    changed(app);
}

/// `workflows:record`: from here on, the commands that run are noted. Nothing else is watched.
fn start_recording(app: &AppHandle) -> Value {
    if let Some(why) = barred(app) {
        return refused(why);
    }
    let now = Utc::now().timestamp_millis();
    let started = with_recorder(app, |held| held.start(now).is_ok());
    publish(app);
    match started {
        Some(true) => done(),
        Some(false) => refused("busy"),
        None => refused("unavailable"),
    }
}

/// `workflows:reviewRecording`: what was noted is kept when they say yes to every step of it.
fn keep_recording(app: &AppHandle) -> Value {
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    let platform = app.state::<SystemPlatform>();
    let ticket = app.state::<Desk>().stops.confirmed();
    let barred = || barred(app).or_else(|| ticket.ended().then_some("declined"));
    match actions::save_recording(platform.inner(), None, &context(), &barred) {
        Ok(saved) => {
            let kept = if saved.unchanged {
                "unchanged"
            } else {
                "saved"
            };
            json!({ "ok": true, "id": saved.id, "kept": kept })
        }
        Err(why) => refused(why),
    }
}

/// `Platform::keep_workflow`: a recorded workflow, which the user said yes to, in the Electron app's file.
pub fn keep_new(app: &AppHandle, workflow: &Value) -> Result<(String, bool), &'static str> {
    if let Some(why) = barred(app) {
        return Err(why);
    }
    if shell::electron_runs() {
        return Err("busy");
    }
    let data = data_folder().ok_or("failed")?;
    let kept = add_to_list(app, &data, workflow.clone(), Utc::now().timestamp_millis())?;
    changed(app);
    Ok(kept)
}

fn discard_recording(app: &AppHandle) -> Value {
    with_recorder(app, Recorder::discard);
    publish(app);
    Value::Null
}

fn context() -> Context<'static> {
    Context {
        now: Utc::now().timestamp_millis(),
        zone: &Local,
        heard: false,
        turns: &[],
    }
}

/// `workflows:editable`: the steps as the page edits them; nothing is changed.
fn editable(app: &AppHandle, id: &str) -> Value {
    if let Some(why) = barred(app) {
        return refused(why);
    }
    let store = look_list(&mut lock(), data_folder().as_deref());
    let Some(record) = store.ready().and_then(|held| held.get(id)) else {
        return refused("missing");
    };
    json!({ "ok": true, "workflow": workflow_edit::editable(record, &context()) })
}

/// `workflows:edit`: kept when they say yes to every step of it, while nothing else changed meanwhile.
fn edit_workflow(app: &AppHandle, wanted: &Change) -> Value {
    if let Some(why) = barred(app) {
        return refused(why);
    }
    // The Electron app writes its files anew from what it holds: a change made while it runs would be undone.
    if shell::electron_runs() {
        return refused("busy");
    }
    let Some(_busy) = Busy::take(app) else {
        return refused("busy");
    };
    match save_edit(app, wanted) {
        Ok(kept) => json!({ "ok": true, "kept": kept }),
        Err(why) => refused(why),
    }
}

fn save_edit(app: &AppHandle, wanted: &Change) -> Result<&'static str, &'static str> {
    let data = data_folder().ok_or("unreadable")?;
    let store = look_list(&mut lock(), Some(&data));
    let record = store
        .ready()
        .and_then(|held| held.get(&wanted.id))
        .ok_or("missing")?;
    let Some((workflow, questions)) = workflow_edit::edited(record, wanted, &context())? else {
        return Ok("unchanged");
    };
    for question in &questions {
        asked(app, question)?;
    }
    if barred(app).is_some() {
        return Err("changed");
    }
    let now = u64::try_from(Utc::now().timestamp_millis()).unwrap_or_default();
    let steps = workflow["steps"].as_array().map_or(0, Vec::len);
    let mut seen = lock();
    let store = look_list(&mut seen, Some(&data));
    let Some(records) = page::replace(&store, &wanted.id, workflow, &wanted.digest, now)? else {
        return Ok("unchanged");
    };
    save(
        app,
        &mut seen,
        &data.join(LIST),
        &page::store_text(&records),
    )?;
    app.state::<SystemPlatform>()
        .record_model_step(&audit::workflow_saved("edited", steps));
    Ok("saved")
}

/// Keeps a run in the history, while it is on and no private session is (`WorkflowHistory`); `run` is
/// `workflow_page::run_record`'s.
pub fn record(app: &AppHandle, run: &Value) {
    let keeps = || {
        let shell = app.state::<Shell>();
        !shell.private() && shell.settings()["workflows"]["history"] == true
    };
    let Some(data) = data_folder() else { return };
    // The Electron app, while it runs, writes the history anew from what it holds.
    if !keeps() || shell::electron_runs() {
        return;
    }
    {
        let _files = lock();
        let Loaded::Ready(history) = look_history(Some(&data)) else {
            eprintln!("A run was not kept: the history can't be read.");
            return;
        };
        let Some(runs) = page::add_run(&history, run, &new_id()) else {
            return;
        };
        if write(&data.join(HISTORY), &page::history_text(&runs), &keeps) != Written::Done {
            eprintln!("A run could not be kept in the history.");
        }
    }
    changed(app);
}

#[derive(Debug, PartialEq, Eq)]
enum Written {
    Done,
    /// No was said right before the file would be replaced.
    Refused,
    Failed,
    /// Replaced, but not known to be kept.
    #[cfg_attr(windows, allow(dead_code))]
    Unknown,
}

impl Written {
    fn answer(self) -> Result<(), &'static str> {
        match self {
            Written::Done => Ok(()),
            Written::Refused => Err("private"),
            Written::Failed => Err("failed"),
            Written::Unknown => Err("unknown"),
        }
    }
}

/// Replaces the file as `diskFiles.ts` does: a new file beside it, flushed and renamed over it, asking `may` right
/// before.
fn write(path: &Path, text: &str, may: &dyn Fn() -> bool) -> Written {
    let Some(folder) = path.parent() else {
        return Written::Failed;
    };
    // The name that the Electron app clears away, should a write be cut off.
    let temporary = beside(path, &format!(".{:012x}.tmp", random() >> 16));
    if make_folder(folder)
        .and_then(|()| create(&temporary, text.as_bytes()))
        .is_err()
    {
        return Written::Failed;
    }
    let mut waits = [20, 40, 80, 160, 320, 320, 320].into_iter();
    loop {
        if !may() {
            let _ = fs::remove_file(&temporary);
            return Written::Refused;
        }
        let Err(error) = fs::rename(&temporary, path) else {
            break;
        };
        let Some(wait) = waits.next().filter(|_| in_use(&error)) else {
            let _ = fs::remove_file(&temporary);
            eprintln!("A file of the workflows could not be written: {error}");
            return Written::Failed;
        };
        sleep(Duration::from_millis(wait));
    }
    #[cfg(unix)]
    if File::open(folder)
        .and_then(|folder| folder.sync_all())
        .is_err()
    {
        return Written::Unknown;
    }
    Written::Done
}

fn make_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// A new file of these bytes, for the user alone, flushed; nothing is left behind when that fails.
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A copy of the file as it is, before it is written over (`copyAside`): `<name>.<time>-<n>.bak`.
fn copy_aside(path: &Path) -> io::Result<()> {
    let bytes = match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        read => read?,
    };
    let time = Utc::now().format("%Y-%m-%dT%H-%M-%SZ");
    for n in 1..=1000 {
        match create(&beside(path, &format!(".{time}-{n}.bak")), &bytes) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            written => return written,
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Puts the damaged file aside as `<name>.<time>-<n>.old` (`moveAside`), only while it is still the one that was seen;
/// it is never deleted.
fn put_aside(path: &Path, most: usize, hash: &str) -> Result<(), &'static str> {
    match read_file(path, most) {
        page::File::Absent => return Ok(()),
        page::File::Bytes(bytes) if page::sha256_hex(&bytes) != hash => return Err("changed"),
        page::File::Bytes(_) => {}
        page::File::Locked | page::File::Unavailable => return Err("failed"),
    }
    let time = Utc::now().format("%Y-%m-%dT%H-%M-%S-%3fZ");
    for n in 1..=1000 {
        let aside = beside(path, &format!(".{time}-{n}.old"));
        // The name is taken first, so that nothing is written over.
        match create(&aside, &[]) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("failed"),
            Ok(()) => {}
        }
        if let Err(error) = fs::rename(path, &aside) {
            let _ = fs::remove_file(&aside);
            return match error.kind() {
                ErrorKind::NotFound => Ok(()),
                _ => Err("failed"),
            };
        }
        let moved = read_file(&aside, most);
        if matches!(moved, page::File::Bytes(bytes) if page::sha256_hex(&bytes) == hash) {
            return Ok(());
        }
        // Another file came in its place: it gets its name back, unless a file has that by now.
        if fs::hard_link(&aside, path).is_ok() {
            let _ = fs::remove_file(&aside);
        }
        return Err("changed");
    }
    Err("failed")
}

/// A new id, of a form that the Electron app's ids have.
fn new_id() -> String {
    format!("{:016x}{:016x}", random(), random())
}

fn random() -> u64 {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    RandomState::new().hash_one((now, COUNT.fetch_add(1, Ordering::Relaxed)))
}
