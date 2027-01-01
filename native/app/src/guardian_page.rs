//! Settings > Guardian in the Rust app: the audit log (`guardian:audit`, `guardian:verifyAudit`, `guardian:clearAudit`),
//! the emergency stop (`guardian:stop`), and what else the app puts on record: stops, private sessions and changes of the
//! Guardian settings. What a model and a saved workflow do, and what is asked first, the core puts on record itself.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use beekeeper_core::audit::{self, AuditLog, PrivateHold, Record};
use beekeeper_core::commands::Context;
use beekeeper_core::commands::natural::understand_naturally;
use beekeeper_core::dictation::controller::Cancel;
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::circle;
use crate::desk::Desk;
use crate::dictation;
use crate::focus_mode;
use crate::shell::{self, ASSISTANT, Shell};
use crate::voice;
use crate::workflows_page;

/// The requests under way, and how many stops have counted them: what a stop ended is not counted again.
static RUNNING: Mutex<(u64, usize)> = Mutex::new((0, 0));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A request or a yes under way, until this is dropped.
pub struct Running {
    since: u64,
    _private: Option<PrivateHold>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut running = lock(&RUNNING);
        if running.0 == self.since {
            running.1 = running.1.saturating_sub(1);
        }
    }
}

fn take_running() -> usize {
    let mut running = lock(&RUNNING);
    running.0 += 1;
    std::mem::take(&mut running.1)
}

/// Counts a request or a yes that is under way for a stop; what one that began in a private session was about stays out
/// of the log until it is over.
pub fn running(app: &AppHandle) -> Running {
    let private = log(app)
        .ok()
        .filter(|_| app.state::<Shell>().private())
        .map(|log| log.hold_private());
    let mut running = lock(&RUNNING);
    running.1 += 1;
    Running {
        since: running.0,
        _private: private,
    }
}

/// `running`, for a request of the bar: "stop", and the words that only close the bar, are put on record as a stop.
pub fn heard(app: &AppHandle, input: &Value) -> Running {
    if let Some(dismissal) = stop_words(input) {
        record_stop_words(app, dismissal);
    }
    running(app)
}

/// Whether the words are the "stop" command, and if so whether they only close the bar ("never mind").
fn stop_words(input: &Value) -> Option<bool> {
    let text = input["text"].as_str()?;
    let context = Context {
        now: Utc::now().timestamp_millis(),
        zone: &Local,
        heard: input["source"] == "voice",
        turns: &[],
    };
    let intent = understand_naturally(text, &context).0?;
    (intent.id == "stop").then_some(intent.slots["dismissal"] == true)
}

/// What the "stop" command finds under way; the command itself ends it.
fn record_stop_words(app: &AppHandle, dismissal: bool) {
    let started = Instant::now();
    let commands = take_running();
    let desk = app.state::<Desk>();
    let waiting = lock(&desk.confirms).waiting(Utc::now().timestamp_millis());
    // The words that only close the bar leave focus mode its windows; a private session's focus is not recorded.
    let focus =
        !dismissal && lock(&desk.focus).keeping_of().is_some() && !app.state::<Shell>().private();
    let ended = [
        ("confirmations", usize::from(waiting)),
        ("commands", commands),
        ("focus", usize::from(focus)),
    ];
    record_stop(app, "voice", &ended, started);
}

/// The app's log, in its own data folder: the Electron app keeps another in its own.
fn log(app: &AppHandle) -> Result<Arc<AuditLog>, String> {
    let data = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    Ok(audit::shared(&data.join(audit::FOLDER)))
}

/// Writes down what happened; false when it could not be written. Most do not wait for it, and it is only told.
pub fn write(app: &AppHandle, record: Record) -> bool {
    let written = log(app).and_then(|log| log.record(&[record]).map_err(|error| error.to_string()));
    written
        .inspect_err(|error| eprintln!("Guardian's audit log could not be written: {error}"))
        .is_ok()
}

/// Puts a stop on record when it ended something; how long it took.
fn record_stop(
    app: &AppHandle,
    source: &'static str,
    ended: &[(&str, usize)],
    started: Instant,
) -> u64 {
    let duration = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(record) = audit::stopped(source, ended, duration) {
        write(app, record);
    }
    duration
}

/// Esc: what `Desk::stop` ends (requests and yeses under way, and what waits for a yes), put on record when it ended
/// something.
pub fn stop(app: &AppHandle, source: &'static str) {
    let started = Instant::now();
    let commands = take_running();
    let desk = app.state::<Desk>();
    // Counted before the stop, which drops them too.
    let confirmations = desk.cancel_pending(None);
    desk.stop();
    let ended = [("confirmations", confirmations), ("commands", commands)];
    record_stop(app, source, &ended, started);
}

/// `guardian:stop`: ends at once, without asking a model, all that runs for the user: requests and yeses under way, what
/// waits for a yes or counts down, a dictation, listening, speaking, Circle to Search's answers and focus mode's keeping
/// of windows (as the Electron app's Stop button).
fn stop_everything(app: &AppHandle) -> Value {
    let started = Instant::now();
    let commands = take_running();
    let desk = app.state::<Desk>();
    let confirmations = desk.cancel_pending(None);
    desk.stop();
    let dictating = app
        .try_state::<dictation::State>()
        .is_some_and(|state| state.paused());
    if dictating {
        // As Esc does: it ends the typing too.
        dictation::cancel(app, Cancel::Escape);
    }
    voice::stop(app);
    shell::send(app, ASSISTANT, "assistant:stopSpeaking", json!({}));
    for channel in ["circle:stopAi", "circle:stopTranslate"] {
        circle::quick(app, channel, &Value::Null);
    }
    let kept = {
        let mut focus = lock(&desk.focus);
        let kept = focus.keeping_of().is_some();
        focus.stop_keeping();
        kept
    };
    focus_mode::changed(app);
    // A recording of a workflow stops noting too; what it noted waits.
    workflows_page::stop_recording(app);
    let focus = kept && !app.state::<Shell>().private();
    let ended = [
        ("confirmations", confirmations),
        ("commands", commands),
        ("dictation", usize::from(dictating)),
        ("focus", usize::from(focus)),
    ];
    let cancelled: usize = ended.iter().map(|(_, count)| count).sum();
    let duration = record_stop(app, "ui", &ended, started);
    json!({ "cancelled": cancelled, "incomplete": false, "durationMs": duration })
}

/// A change of the Guardian settings or of the microphone's switch, from a page, the tray or the Electron app's file.
pub fn settings_changed(app: &AppHandle, old: &Value, new: &Value) {
    if let Some(record) = audit::settings_changed(old, new) {
        write(app, record);
    }
}

/// A private session started or ended. While it is on, what a step was about is left out of the log.
pub fn private_changed(app: &AppHandle, on: bool) {
    if let Ok(log) = log(app) {
        log.set_private(on);
    }
    write(app, audit::private_session(on));
}

/// `{ limit?: 1..=200 }`, 50 when it does not say.
fn limit(input: &Value) -> Option<usize> {
    let fields = input.as_object()?;
    if fields.keys().any(|key| key != "limit") {
        return None;
    }
    let limit = match fields.get("limit") {
        Some(limit) => limit.as_u64().filter(|limit| (1..=200).contains(limit))?,
        None => 50,
    };
    usize::try_from(limit).ok()
}

/// The channels of `ipc_slow`, already allowed for the window.
pub fn answer(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    if channel == "guardian:stop" {
        return Ok(stop_everything(app));
    }
    let log = log(app)?;
    let unreadable = |error: std::io::Error| {
        eprintln!("Guardian's audit log could not be read: {error}");
        "The audit log could not be read.".to_string()
    };
    match channel {
        "guardian:audit" => {
            let limit = limit(input).ok_or("Invalid input for guardian:audit")?;
            let entries = log.recent(limit).map_err(unreadable)?;
            let status = log.status().map_err(unreadable)?;
            Ok(json!({ "entries": entries, "status": status }))
        }
        "guardian:verifyAudit" => Ok(log.verify().map_err(unreadable)?.to_json()),
        "guardian:clearAudit" => {
            let question = "Clear Guardian's audit log?\n\nWhat it holds is deleted for good.";
            if !shell::confirmed_in_a_window(app, question, "Clear") {
                return Ok(json!({ "removed": 0 }));
            }
            let removed = log.clear().map_err(|error| {
                eprintln!("Guardian's audit log could not be cleared: {error}");
                "The audit log could not be cleared.".to_string()
            })?;
            Ok(json!({ "removed": removed }))
        }
        _ => Err(format!("Not in the Rust app yet: {channel}")),
    }
}
