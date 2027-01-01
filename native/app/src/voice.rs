//! The bar's listening: `voice:listen` starts one with the app's own microphone and recogniser (`listen`), or with what
//! the bar's page feeds it (`voice:feed`); what it hears goes to the bar (`voice:heard`), and `voice:endListen` ends it.
//! Where the app cannot listen, the bar's page does.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use beekeeper_core::actions::Ticket;
use beekeeper_core::listening::Feed;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::ask;
use crate::cloud;
use crate::desk::Desk;
use crate::latency;
use crate::listen::{self, Heard, Mode, Session};
use crate::notch;
use crate::shell::{self, ASSISTANT, Shell};

/// The listening under way: its number, what ends its getting ready early, and the feed of one that the page is the
/// microphone of.
type Current = (u64, Session, Ticket, Option<Feed>);

#[derive(Default)]
pub struct Voice {
    /// Dropping the listening cancels it.
    current: Mutex<Option<Current>>,
    count: AtomicU64,
}

impl Voice {
    fn current(&self) -> MutexGuard<'_, Option<Current>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The most of the page's audio that is taken at once: 5 s at 16 kHz.
const MOST_AT_ONCE: usize = 80_000;

fn samples(audio: &[Value]) -> Vec<f32> {
    audio
        .iter()
        .take(MOST_AT_ONCE)
        .map(|sample| sample.as_f64().unwrap_or_default() as f32)
        .collect()
}

/// `voice:listen`: the listening's number, or null where the page listens itself. With `audio` the page is the
/// microphone of it: what it heard already, at 16 kHz, and then what `voice:feed` brings.
pub fn listen(app: &AppHandle, mode: &str, audio: &Value) -> Result<Value, String> {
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
    // With Azure Speech chosen the page records and Azure hears; dictation still reads on this PC.
    if !listen::available(app) || cloud::azure_hears(app, &app.state::<Shell>().settings()) {
        return Ok(Value::Null);
    }
    let voice = app.state::<Voice>();
    let session = voice.count.fetch_add(1, Ordering::Relaxed) + 1;
    let pages = app.clone();
    let shown_words = AtomicBool::new(false);
    // What is got ready early ends with Esc or "stop", and with a listening that is dropped.
    let early = app.state::<Desk>().stops.confirmed();
    let ticket = early.clone();
    let told = move |heard: Heard| {
        // A listening that comes to nothing needs nothing got ready.
        if matches!(heard, Heard::Failed(_) | Heard::Nothing) {
            ticket.cancel();
        }
        // What the words so far will need is got ready while the rest is said.
        if matches!(mode, Mode::Command)
            && let Heard::Likely(words) = &heard
        {
            ask::prepare(&pages, words.clone(), ticket.clone());
        }
        if let Heard::Partial(words) | Heard::Preview(words) = &heard
            && !words.is_empty()
            && !shown_words.swap(true, Ordering::Relaxed)
        {
            latency::reached("words");
        }
        if let Heard::Level(level) = &heard {
            notch::level(*level);
        }
        if let Some(mut said) = payload(heard) {
            said["session"] = session.into();
            shell::send(&pages, ASSISTANT, "voice:heard", said);
        }
    };
    let (listening, feed) = match audio.as_array() {
        Some(audio) => {
            let (listening, mut feed) = listen::start_fed(app, mode, told);
            feed.push(&samples(audio));
            (listening, Some(feed))
        }
        None => (listen::start(app, mode, told), None),
    };
    if let Some((_, _, before, _)) = voice.current().replace((session, listening, early, feed)) {
        before.cancel();
    }
    Ok(json!({ "session": session }))
}

/// `voice:feed`: more of what the page hears, for the listening that it is the microphone of.
pub fn feed(app: &AppHandle, session: u64, audio: &Value) {
    let voice = app.state::<Voice>();
    let mut current = voice.current();
    if let Some((number, _, _, Some(feed))) = current.as_mut()
        && *number == session
        && let Some(audio) = audio.as_array()
    {
        feed.push(&samples(audio));
    }
}

/// What `voice:heard` says of it.
fn payload(heard: Heard) -> Option<Value> {
    Some(match heard {
        Heard::Level(level) => json!({ "kind": "level", "level": level }),
        Heard::Partial(text) | Heard::Preview(text) => json!({ "kind": "partial", "text": text }),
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
        Some((number, listening, early, _)) if *number == session => {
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
        && let Some((_, _, early, _)) = voice.current().take()
    {
        early.cancel();
    }
}
