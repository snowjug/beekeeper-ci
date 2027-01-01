//! The channels of the PC doctor's page (`main/doctor/handlers.ts`): the figures while it is open, one check when asked,
//! what the checks found, remembered in this app's data folder, and what a finding offers: a page of Windows Settings,
//! or emptying the temporary files, which is asked first and put on record. Nothing leaves this PC but, while the
//! internet checks are on, their probes.

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use beekeeper_core::actions::Platform as _;
use beekeeper_core::audit::{self, Confirmation, Outcome};
use beekeeper_core::doctor::history::{self, History};
use beekeeper_core::doctor::{self, Check, Fix, Os, Reading, Refusal, cleanup};
use beekeeper_platform::{SystemPlatform, documents, health, seal};
use chrono::{Local, NaiveDate, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::desk::Desk;
use crate::guardian_page;
use crate::preferences::SETTINGS;
use crate::shell::{self, Shell};

/// What the checks found, in this app's data folder; on Windows sealed for this user, as the memory is.
const FILE: &str = "doctor-memory.bin";
const SEALED: &[u8] = b"BKDOC\x01";

#[derive(Default)]
struct Doctor {
    checks: Mutex<Checks>,
    finished: Condvar,
    cpu: Mutex<health::Cpu>,
    /// One reading or writing of the file at a time.
    file: Mutex<()>,
    /// One emptying of the temporary files at a time.
    fixing: Mutex<()>,
}

#[derive(Default)]
struct Checks {
    started: u64,
    running: Option<Running>,
    /// What the last one found, for a page that comes back; only in memory.
    last: Option<Last>,
}

struct Running {
    id: u64,
    /// What it finds is told to nobody: a switch turned, or it was forgotten, while it ran.
    let_go: bool,
}

struct Last {
    result: Value,
    until: i64,
    private: bool,
}

/// Ends the check under way when it is done, or fell over, and wakes who waits for it.
struct UnderWay<'a> {
    doctor: &'a Doctor,
    id: u64,
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        let mut checks = lock(&self.doctor.checks);
        if checks
            .running
            .as_ref()
            .is_some_and(|running| running.id == self.id)
        {
            checks.running = None;
        }
        drop(checks);
        self.doctor.finished.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn state(app: &AppHandle) -> State<'_, Doctor> {
    // Made at its first use: nothing else of the app holds it.
    if app.try_state::<Doctor>().is_none() {
        app.manage(Doctor::default());
    }
    app.state::<Doctor>()
}

fn os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Linux
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn allowed(app: &AppHandle) -> Result<(), Refusal> {
    doctor::allowed(&app.state::<Shell>().settings())
}

/// A `doctor:` channel of the settings, on a blocking thread.
pub fn answer(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    let invalid = || format!("Invalid input for {channel}");
    if channel == "doctor:fix" {
        return Ok(fix(app, doctor::fix_request(input).ok_or_else(invalid)?));
    }
    if !input.is_null() {
        return Err(invalid());
    }
    Ok(match channel {
        "doctor:live" => live(app),
        "doctor:check" => check(app),
        "doctor:checkUnderWay" => under_way(app),
        "doctor:pendingCheck" => pending(app),
        "doctor:memory" => memory(app),
        "doctor:forgetMemory" => forget(app),
        // This app keeps no history of how busy the PC is, so none is left to delete.
        "doctor:history" => json!({ "left": false }),
        "doctor:removeHistory" => json!({ "ok": true }),
        _ => return Err(format!("Not in the Rust app yet: {channel}")),
    })
}

/// A switch of the doctor turned, or Guardian's word on reading what runs on this PC: what a check found goes.
pub fn settings_changed(app: &AppHandle, old: &Value, new: &Value) {
    let held = |settings: &Value| (doctor::allowed(settings), doctor::remembers(settings));
    if held(old) != held(new) {
        let_go(app);
    }
}

/// A private session began or ended: what a check found goes.
pub fn private_changed(app: &AppHandle) {
    let_go(app);
}

/// What the check under way, or the last one, found is shown to no page from now on (`letGo`).
fn let_go(app: &AppHandle) {
    let doctor = state(app);
    let mut checks = lock(&doctor.checks);
    if let Some(running) = &mut checks.running {
        running.let_go = true;
    }
    checks.last = None;
}

fn live(app: &AppHandle) -> Value {
    if let Err(refusal) = allowed(app) {
        return refusal.json();
    }
    let cpu = lock(&state(app).cpu).busy();
    let Some(memory) = health::memory() else {
        return Refusal::Failed.json();
    };
    let drive = doctor::system_drive(os(), &health::mounts(), &health::system_mount());
    // Switched off or set to Never while it was read: nothing of it is shown.
    match allowed(app) {
        Ok(()) => doctor::live_json(cpu, memory, drive, health::uptime()),
        Err(refusal) => refusal.json(),
    }
}

/// What the probes read of this PC, one after the other, so that none of them measures the others; the internet checks
/// end between any two when `go_on` no longer holds.
fn read(app: &AppHandle, go_on: &dyn Fn() -> bool) -> Reading {
    let activity = health::activity();
    let os = os();
    let internet = app.state::<Shell>().settings()["doctor"]["internetChecks"] == true;
    Reading {
        os,
        cpu_percent: activity.cpu_percent,
        cores: activity.cores,
        memory: health::memory(),
        drives: doctor::drives(os, &health::mounts(), &health::system_mount()),
        uptime_seconds: health::uptime(),
        programs: doctor::programs(&activity.processes),
        startup: health::startup(),
        battery: app.state::<SystemPlatform>().battery().ok(),
        temp: health::temp(),
        now: Utc::now().timestamp_millis(),
        network: health::network(internet, go_on),
        services: health::services(),
        system_log: health::system_log(),
        app_log: health::app_log(),
        graphics: health::graphics(),
    }
}

/// A page of Windows Settings, or emptying the temporary files; neither while read-only mode is on.
fn fix(app: &AppHandle, wanted: Fix) -> Value {
    if let Err(refusal) = allowed(app) {
        return refusal.json();
    }
    if app.state::<Shell>().read_only() {
        return Refusal::ReadOnly.json();
    }
    match wanted.page() {
        Some(page) if health::open_page(page) => doctor::fixed_json(None),
        Some(_) => Refusal::Failed.json(),
        None => empty_temp(app),
    }
}

/// Asked in a window of the system first; the question, the answer and what came of it are put on record.
fn empty_temp(app: &AppHandle) -> Value {
    let doctor = state(app);
    let Ok(_fixing) = doctor.fixing.try_lock() else {
        return Refusal::Busy.json();
    };
    let Some(folder) = health::temp_to_empty() else {
        return Refusal::Failed.json();
    };
    let stop = app.state::<Desk>().stops.confirmed();
    let _running = guardian_page::running(app);
    // Nothing is asked, or done, that cannot be put on record.
    let record = |event| guardian_page::write(app, audit::temp_cleanup(event));
    if !record(Confirmation::Asked) {
        return Refusal::Failed.json();
    }
    let yes = shell::confirmed_in_a_window(app, cleanup::QUESTION, "Delete");
    // Esc, read-only mode or a switch may have come while the question was up.
    let refused = if !yes {
        Some((Confirmation::Declined, Refusal::Declined))
    } else if stop.ended() {
        Some((Confirmation::Withdrawn, Refusal::Stopped))
    } else if app.state::<Shell>().read_only() {
        Some((Confirmation::Withdrawn, Refusal::ReadOnly))
    } else {
        allowed(app)
            .err()
            .map(|refusal| (Confirmation::Withdrawn, refusal))
    };
    if let Some((event, refusal)) = refused {
        record(event);
        return refusal.json();
    }
    if !record(Confirmation::Approved) {
        return Refusal::Failed.json();
    }
    let go_on = || !stop.ended() && !app.state::<Shell>().read_only();
    let cleaned = health::empty_temp(&folder, SystemTime::now(), &go_on);
    let outcome = if !go_on() {
        Outcome::Cancelled
    } else if cleaned.files == 0 && cleaned.left > 0 {
        Outcome::Failed
    } else {
        Outcome::Ok
    };
    record(Confirmation::Answered(outcome));
    // What the last check counted is not there any more.
    lock(&doctor.checks).last = None;
    doctor::fixed_json(Some(cleanup::said(cleaned)))
}

fn check(app: &AppHandle) -> Value {
    if let Err(refusal) = allowed(app) {
        return refusal.json();
    }
    let doctor = state(app);
    let id = {
        let mut checks = lock(&doctor.checks);
        if checks.running.is_some() {
            return Refusal::Busy.json();
        }
        checks.started += 1;
        checks.last = None;
        checks.running = Some(Running {
            id: checks.started,
            let_go: false,
        });
        checks.started
    };
    let _under_way = UnderWay {
        doctor: &doctor,
        id,
    };
    let private = app.state::<Shell>().private();
    let stop = app.state::<Desk>().stops.confirmed();
    let _running = guardian_page::running(app);
    let judged = doctor::check(&read(app, &|| !stop.ended()));
    // Esc, or a switch turned while it ran.
    let mut found = if stop.ended() {
        Err(Refusal::Stopped)
    } else {
        allowed(app).map(|()| judged)
    };
    // Held from before the note until it is written, so that a forgetting that comes now waits and deletes it too.
    let _file = lock(&doctor.file);
    let private = private || app.state::<Shell>().private();
    let wanted = lock(&doctor.checks)
        .running
        .as_ref()
        .is_some_and(|running| !running.let_go);
    if let Ok(found) = &mut found
        && wanted
        && !private
    {
        remember(app, found);
    }
    let mut checks = lock(&doctor.checks);
    // What was let go of meanwhile is told to nobody, also not to who asked for it.
    if checks.running.take().is_none_or(|running| running.let_go) {
        return Refusal::Stopped.json();
    }
    let now = Utc::now().timestamp_millis();
    let result = match found {
        Ok(found) => found.json(now),
        Err(refusal) => refusal.json(),
    };
    checks.last = Some(Last {
        result: result.clone(),
        until: now + doctor::KEPT_MS,
        private: app.state::<Shell>().private(),
    });
    result
}

fn under_way(app: &AppHandle) -> Value {
    let doctor = state(app);
    let running = lock(&doctor.checks).running.is_some();
    Value::Bool(running)
}

/// Waits for the check under way, or else gives what the last one found; null when that was let go of meanwhile.
fn pending(app: &AppHandle) -> Value {
    let doctor = state(app);
    let checks = lock(&doctor.checks);
    let waited = checks.running.as_ref().map(|running| running.id);
    let mut checks = doctor
        .finished
        .wait_while(checks, |checks| {
            checks
                .running
                .as_ref()
                .is_some_and(|running| Some(running.id) == waited)
        })
        .unwrap_or_else(PoisonError::into_inner);
    let now = Utc::now().timestamp_millis();
    let private = app.state::<Shell>().private();
    if checks
        .last
        .as_ref()
        .is_some_and(|last| now >= last.until || last.private != private)
    {
        checks.last = None;
    }
    match &checks.last {
        Some(last) if allowed(app).is_ok() => last.result.clone(),
        _ => Value::Null,
    }
}

fn file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|folder| folder.join(FILE))
}

/// What is remembered; none when the file is there and cannot be read, which leaves it as it is.
fn load(path: &Path) -> Option<History> {
    let size = match std::fs::metadata(path) {
        Ok(file) => file.len(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Some(History::default()),
        Err(_) => return None,
    };
    if size > 2 * history::FILE_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let plain = if cfg!(windows) {
        seal::unseal(bytes.strip_prefix(SEALED)?).ok()?
    } else {
        bytes
    };
    History::parse(&plain)
}

/// Writes it beside and renames it over, so that a write cut short leaves the old one.
fn store(path: &Path, remembered: &History) -> bool {
    let mut bytes = remembered.to_bytes();
    if cfg!(windows) {
        match seal::seal(&bytes) {
            Ok(sealed) => bytes = [SEALED, &sealed].concat(),
            Err(error) => {
                eprintln!(
                    "What the doctor remembers could not be sealed: {}",
                    error.message
                );
                return false;
            }
        }
    }
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| documents::replace(path, |file| file.write_all(&bytes)));
    if let Err(error) = &written {
        eprintln!("What the doctor remembers could not be saved: {error}");
    }
    written.is_ok()
}

fn tell(app: &AppHandle) {
    if app.get_webview_window(SETTINGS).is_some() {
        shell::send(app, SETTINGS, "doctor:memoryChanged", json!({}));
    }
}

/// Says in the problems of a check on how many other days they were found, and notes today's, while "Remember what the
/// doctor finds" is on.
fn remember(app: &AppHandle, found: &mut Check) {
    if !doctor::remembers(&app.state::<Shell>().settings()) {
        return;
    }
    let Some(path) = file_path(app) else {
        return;
    };
    let Some(mut remembered) = load(&path) else {
        return;
    };
    let today = today();
    remembered.recall(&mut found.findings, today);
    if remembered.note(&found.findings, today) && store(&path, &remembered) {
        tell(app);
    }
}

fn memory(app: &AppHandle) -> Value {
    if app.state::<Shell>().private() {
        return history::view("private", &[]);
    }
    let doctor = state(app);
    let _file = lock(&doctor.file);
    let opened = file_path(app).and_then(|path| load(&path).map(|remembered| (path, remembered)));
    let Some((path, mut remembered)) = opened else {
        return history::view("unreadable", &[]);
    };
    let today = today();
    // What is over goes from the file too, not only from what is shown.
    if remembered.prune(today) {
        store(&path, &remembered);
    }
    // Shown while the switch is off too, so that it can be forgotten.
    let shown = if doctor::remembers(&app.state::<Shell>().settings()) {
        "ready"
    } else {
        "off"
    };
    history::view(shown, &remembered.problems(today))
}

fn forget(app: &AppHandle) -> Value {
    // What was shown with it elsewhere goes now, whatever comes of the forgetting.
    let_go(app);
    let doctor = state(app);
    let _file = lock(&doctor.file);
    let done = match file_path(app).map(std::fs::remove_file) {
        Some(Ok(())) => true,
        Some(Err(error)) if error.kind() == ErrorKind::NotFound => true,
        Some(Err(error)) => {
            eprintln!("What the doctor remembers could not be deleted: {error}");
            false
        }
        None => false,
    };
    if done {
        tell(app);
    }
    json!({ "ok": done })
}
