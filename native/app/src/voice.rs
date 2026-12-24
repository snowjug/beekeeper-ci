//! The bar's listening: `voice:listen` starts one with the app's own microphone and recogniser (`listen`), what it hears
//! goes to the bar (`voice:heard`), and `voice:endListen` ends it. Where the app cannot listen, the bar's page does.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use beekeeper_core::actions::Ticket;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::ask;
use crate::desk::Desk;
use crate::latency;
use crate::listen::{self, Heard, Mode, Session};
use crate::shell::{self, ASSISTANT};

#[derive(Default)]
pub struct Voice {
    /// The listening under way, its number, and what ends its getting ready early; dropping it cancels it.
    current: Mutex<Option<(u64, Session, Ticket)>>,
    count: AtomicU64,
}

impl Voice {
    fn current(&self) -> MutexGuard<'_, Option<(u64, Session, Ticket)>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The most of the page's own audio that a listening reads first: 5 s at 16 kHz.
const MOST_ALREADY: usize = 80_000;

/// `voice:listen`: the listening's number, or null where the page listens itself. `already` is what the page heard of
/// it at 16 kHz, when a voice cut an answer.
pub fn listen(app: &AppHandle, mode: &str, already: &Value) -> Result<Value, String> {
    let mode = match mode {
        "command" => Mode::Command,
        "answer" => Mode::Answer,
        "held" => Mode::Held,
        _ => return Err("Invalid input for voice:listen".to_string()),
    };
    // Nothing is listened to for a bar that is not seen (GU-01).
    if !shell::visible(app) {
        return Err("The bar is not shown.".to_string());
    }
    if !listen::available(app) {
        return Ok(Value::Null);
    }
    let already = already.as_array().map_or_else(Vec::new, |samples| {
        samples
            .iter()
            .take(MOST_ALREADY)
            .map(|sample| sample.as_f64().unwrap_or_default() as f32)
            .collect()
    });
    let voice = app.state::<Voice>();
    let session = voice.count.fetch_add(1, Ordering::Relaxed) + 1;
    let pages = app.clone();
    let shown_words = AtomicBool::new(false);
    // What is got ready early ends with Esc or "stop", and with a listening that is dropped.
    let early = app.state::<Desk>().stops.confirmed();
    let ticket = early.clone();
    let listening = listen::start_after(app, mode, already, move |heard| {
        // What the words so far will need is got ready while the rest is said.
        if matches!(mode, Mode::Command)
            && let Heard::Likely(words) = &heard
        {
            ask::prepare(&pages, words.clone(), ticket.clone());
        }
        if let Heard::Partial(words) = &heard
            && !words.is_empty()
            && !shown_words.swap(true, Ordering::Relaxed)
        {
            latency::reached("words");
        }
        if let Some(mut said) = payload(heard) {
            said["session"] = session.into();
            shell::send(&pages, ASSISTANT, "voice:heard", said);
        }
    });
    if let Some((_, _, before)) = voice.current().replace((session, listening, early)) {
        before.cancel();
    }
    Ok(json!({ "session": session }))
}

/// What `voice:heard` says of it.
fn payload(heard: Heard) -> Option<Value> {
    Some(match heard {
        Heard::Level(level) => json!({ "kind": "level", "level": level }),
        Heard::Partial(text) => json!({ "kind": "partial", "text": text }),
        Heard::Final { text, lang } => json!({ "kind": "final", "text": text, "lang": lang }),
        Heard::Nothing => json!({ "kind": "nothing" }),
        Heard::Failed(message) => json!({ "kind": "failed", "message": message }),
        // The bar is shown nothing of words that already make a command (`ask::prepare` has them).
        Heard::Likely(_) => return None,
    })
}

/// `voice:endListen`: with `submit` its words are still read.
pub fn end_listen(app: &AppHandle, session: u64, submit: bool) {
    let voice = app.state::<Voice>();
    let mut current = voice.current();
    match current.as_ref() {
        Some((number, listening, early)) if *number == session => {
            if submit {
                listening.finish();
            } else {
                early.cancel();
                *current = None;
            }
        }
        _ => {}
    }
}

/// The bar is hidden: nothing is listened to for it.
pub fn stop(app: &AppHandle) {
    if let Some(voice) = app.try_state::<Voice>()
        && let Some((_, _, early)) = voice.current().take()
    {
        early.cancel();
    }
}
