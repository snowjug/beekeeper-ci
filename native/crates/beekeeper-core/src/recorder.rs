//! A workflow recorded by voice or typing: while a recording is on, each command that ran and that a workflow can hold
//! becomes a step, as the Electron app's tool of it takes it (`crate::workflows`). Nothing with a secret is noted, and
//! nothing is written until the user says yes in a window of the system (`actions`).

use serde_json::{Map, Value, json};

use crate::actions::changes;
use crate::commands::Context;
use crate::commands::web::js::{self, patterns};
use crate::secret::{holds_secret, holds_value};
use crate::text::js_trim;
use crate::workflow_page::{self as page, Question};
use crate::{workflow_edit, workflows};

/// A recording ends by itself after this long (`RECORDING_LIMITS.ms`); what it noted waits to be saved.
pub const MOST_MS: i64 = 10 * 60 * 1000;

/// The recording, kept between requests.
#[derive(Debug, Default)]
pub struct Recorder {
    session: Option<Session>,
    /// Goes up at each change of what the Workflows page shows of it.
    changes: u64,
}

#[derive(Debug)]
struct Session {
    since: i64,
    ended: bool,
    steps: Vec<Value>,
    left_out: usize,
}

/// A recording as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Commands are noted; else it waits to be saved.
    pub on: bool,
    pub since: i64,
    pub steps: usize,
    /// Commands that ran and that it can't hold.
    pub left_out: usize,
}

impl Recorder {
    pub fn status(&mut self, now: i64) -> Option<Status> {
        let session = self.session.as_mut()?;
        if !session.ended && now.saturating_sub(session.since) >= MOST_MS {
            session.ended = true;
            self.changes += 1;
        }
        Some(Status {
            on: !session.ended,
            since: session.since,
            steps: session.steps.len(),
            left_out: session.left_out,
        })
    }

    /// Begins to note, unless a recording is on or holds steps that wait, which it gives back.
    pub fn start(&mut self, now: i64) -> Result<(), Status> {
        if let Some(status) = self.status(now).filter(|held| held.on || held.steps > 0) {
            return Err(status);
        }
        self.session = Some(Session {
            since: now,
            ended: false,
            steps: Vec::new(),
            left_out: 0,
        });
        self.changes += 1;
        Ok(())
    }

    /// Stops noting; what was noted waits.
    pub fn end(&mut self) {
        if let Some(session) = &mut self.session
            && !session.ended
        {
            session.ended = true;
            self.changes += 1;
        }
    }

    pub fn discard(&mut self) {
        if self.session.take().is_some() {
            self.changes += 1;
        }
    }

    /// A command that ran while the recording was on: its step, or None when a workflow can't hold it.
    pub fn note(&mut self, now: i64, step: Option<Value>) {
        if !self.status(now).is_some_and(|held| held.on) {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        match step {
            Some(step) if session.steps.len() < workflows::MOST_STEPS => session.steps.push(step),
            _ => session.left_out += 1,
        }
        self.changes += 1;
    }

    pub fn steps(&self) -> Vec<Value> {
        self.session
            .as_ref()
            .map(|session| session.steps.clone())
            .unwrap_or_default()
    }

    pub fn changes(&self) -> u64 {
        self.changes
    }
}

/// What is said of a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Start,
    Stop,
    /// With the name to give it, as written.
    Save(Option<String>),
    Discard,
}

patterns! {
    START = r"^(?:(?:start|begin)(?: a| the)?(?: new)?(?: work ?flow)? recording(?: (?:a|the)(?: new)? work ?flow)?|record(?: a| the| this)?(?: new)? work ?flow|(?:work ?flow )?recording (?:shuru|start|chalu) karo|work ?flow record karo|(?:वर्कफ्लो )?रिकॉर्डिंग (?:शुरू|चालू) करो)$";
    STOP = r"^(?:(?:stop|end|finish)(?: the| my| this)?(?: work ?flow)? recording(?: (?:the )?work ?flow)?|(?:work ?flow )?recording (?:band karo|band kar do|roko|rok do|khatam karo)|रिकॉर्डिंग (?:बंद करो|रोको))$";
    SAVE = r"^(?:(?:(?:stop|end|finish)(?: the| my| this)?(?: work ?flow)? recording and )?save(?: the| my| this)?(?: work ?flow)? (?:recording|work ?flow)|(?:stop|end|finish)(?: the| my| this)?(?: work ?flow)? recording and save(?: it)?|recording save karo|रिकॉर्डिंग सेव करो)(?: (?:as|called|named) (.+))?$";
    DISCARD = r"^(?:(?:cancel|discard|delete|throw away)(?: the| my| this)?(?: work ?flow)? recording|(?:work ?flow )?recording (?:cancel|delete) karo|रिकॉर्डिंग (?:रद्द करो|हटाओ))$";
}

/// What the words ask of a recording: a closed list of phrases in English and Hindi, read before any command.
pub fn said(words: &str) -> Option<Said> {
    let key = workflows::phrase_key(words);
    if js::test(&START, &key) {
        return Some(Said::Start);
    }
    if js::test(&STOP, &key) {
        return Some(Said::Stop);
    }
    if js::test(&DISCARD, &key) {
        return Some(Said::Discard);
    }
    let found = js::captures(&SAVE, &key)?;
    let name = found.get(1).copied().flatten();
    Some(Said::Save(name.map(|name| as_written(words, name))))
}

/// The name as it was written ("Morning Routine"), where the words as said hold it.
fn as_written(words: &str, name: &str) -> String {
    let written: Vec<&str> = words.split_whitespace().collect();
    written
        .windows(name.split(' ').count())
        .rev()
        .map(|window| {
            let joined = window.join(" ");
            js_trim(joined.trim_matches([',', '.', '!', '?', ';', ':', '"', '\''])).to_string()
        })
        .find(|window| workflows::phrase_key(window) == name)
        .unwrap_or_else(|| {
            let mut chars = name.chars();
            let first = chars.next().into_iter().flat_map(char::to_uppercase);
            first.chain(chars).collect()
        })
}

/// The step that does what `command` did with `slots`, as the Electron app's tool takes it; None where a workflow can't
/// hold it: a command or a value that is no tool's, a browser that was named, an alarm of one moment, or a secret.
pub fn step_of(
    command: &str,
    slots: &Value,
    words: &str,
    context: &Context,
    by_model: bool,
) -> Option<Value> {
    if holds_value(words) || slots.get("browser").is_some() {
        return None;
    }
    let text = |name: &str| {
        slots[name]
            .as_str()
            .map(js_trim)
            .filter(|text| !text.is_empty())
    };
    let (tool, args) = match command {
        // The app that was picked from a question, else the one that was named.
        "open-app" => (
            "open_app",
            json!({ "name": text("pick").or_else(|| text("query"))? }),
        ),
        "open-website" => ("open_website", json!({ "address": text("url")? })),
        "web-search" => (
            "search_web",
            json!({ "query": text("query")?, "engine": text("engine").unwrap_or("bing") }),
        ),
        "youtube" => ("play_youtube", json!({ "query": text("query")? })),
        "settings-pages" => ("open_windows_settings", json!({ "page": text("page")? })),
        "volume" => ("set_volume", level(slots)?),
        "brightness" => ("set_brightness", level(slots)?),
        "dark-mode" => ("set_dark_mode", json!({ "mode": text("mode")? })),
        "timer" => ("start_timer", timer(slots)?),
        "notes" if slots["action"] == "add" => ("add_note", json!({ "text": text("text")? })),
        "calculate" => ("calculate", json!({ "expression": text("source")? })),
        "convert" => (
            "convert_units",
            json!({ "value": slots["value"].as_f64()?, "from": text("from")?, "to": text("to")? }),
        ),
        "datetime" if slots.get("place").is_none() => (
            "get_time",
            json!({ "focus": text("focus").unwrap_or("time") }),
        ),
        _ => return None,
    };
    let map = args.as_object()?;
    let secret = map
        .values()
        .filter_map(Value::as_str)
        .any(|value| holds_secret(value) || holds_value(value));
    if secret || !workflow_edit::accepts(tool, map, context) {
        return None;
    }
    // Only what runs here again as it ran.
    let (again, replayed) = workflows::command(tool, &args, context)?;
    if again != command || (command == "open-website" && replayed["url"] != slots["url"]) {
        return None;
    }
    let derived: Vec<String> = map
        .iter()
        .filter(|(key, value)| by_model && workflow_edit::is_free(tool, key, value))
        .map(|(key, _)| format!("/{key}"))
        .collect();
    let risk = if changes(command, slots) {
        "low"
    } else {
        "observe"
    };
    Some(json!({ "tool": tool, "args": args, "intent": "", "maxRisk": risk, "derived": derived }))
}

fn level(slots: &Value) -> Option<Value> {
    let whole = |name: &str| slots[name].as_f64().map(|n| n.round() as i64);
    Some(match slots["action"].as_str()? {
        "set" => json!({ "action": "set", "percent": whole("percent")? }),
        "step" => json!({ "action": slots["direction"].as_str()?, "amount": whole("amount")? }),
        action @ ("get" | "mute" | "unmute") => json!({ "action": action }),
        _ => return None,
    })
}

/// A timer that was started, in whole seconds.
fn timer(slots: &Value) -> Option<Value> {
    let ms = slots["durationMs"]
        .as_f64()
        .filter(|ms| slots["action"] == "start" && ms % 1000.0 == 0.0)?;
    let mut args = Map::new();
    args.insert("seconds".into(), ((ms / 1000.0) as i64).into());
    if let Some(label) = slots["label"].as_str() {
        args.insert("label".into(), label.into());
    }
    Some(Value::Object(args))
}

/// The workflow of a recording: its steps in the order that they ran, named `name`.
pub fn workflow(name: &str, steps: &[Value]) -> Value {
    let steps: Vec<Value> = (1..)
        .zip(steps)
        .map(|(at, step)| {
            let mut step = step.clone();
            step["id"] = format!("s{at}").into();
            step
        })
        .collect();
    json!({
        "format": "beekeeper-workflow",
        "version": 1,
        "name": name,
        "description": "",
        "params": [],
        "steps": steps,
        "source": "recorded",
    })
}

/// "Recorded on 1 January at 09:26", as the Electron app names what it recorded.
pub fn default_name(since: i64, context: &Context) -> String {
    let when = context.zone.local(since).format("%-d %B at %H:%M");
    format!("Recorded on {when}")
}

/// The windows that show every step before a recording is kept (`recordConfirmation`).
pub fn questions(
    workflow: &Value,
    left_out: usize,
    context: &Context,
) -> Result<Vec<Question>, &'static str> {
    let planned = workflows::chosen("", workflow, &Map::new(), context)
        .steps
        .map_err(|_| "not-runnable")?;
    let mut lines = page::wrapped("These commands ran while you recorded. Nothing runs now.");
    lines.push("Name:".to_string());
    lines.extend(page::data(workflow["name"].as_str().unwrap_or_default()));
    if left_out > 0 {
        let commands = if left_out == 1 { "command" } else { "commands" };
        let words = format!("Left out: {left_out} {commands} that a workflow can't hold.");
        lines.extend(page::wrapped(&words));
    }
    let count = planned.len();
    let steps = workflow["steps"].as_array().into_iter().flatten();
    for (at, ((id, slots), step)) in (1..).zip(planned.into_iter().zip(steps)) {
        lines.push(format!("Step {at} of {count}:"));
        lines.extend(page::data(&page::in_words(id, slots, context)));
        lines.extend(page::not_yours(step, false));
    }
    page::paged(&lines, "Save what you did as a workflow?", "Save workflow").ok_or("too-long")
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    const CONTEXT: Context<'static> = Context {
        now: 1_000_000,
        zone: &Utc,
        heard: false,
        turns: &[],
    };

    fn step(command: &str, slots: Value) -> Option<(Value, Value)> {
        step_of(command, &slots, "do it", &CONTEXT, false)
            .map(|step| (step["tool"].clone(), step["args"].clone()))
    }

    #[test]
    fn a_command_becomes_the_step_that_does_it_again() {
        let made = |tool: &str, args: Value| Some((json!(tool), args));
        for (command, slots, expected) in [
            (
                "open-app",
                json!({ "query": "vs", "from": "vs", "pick": "visual studio code" }),
                made("open_app", json!({ "name": "visual studio code" })),
            ),
            (
                "volume",
                json!({ "action": "step", "direction": "down", "amount": 10 }),
                made("set_volume", json!({ "action": "down", "amount": 10 })),
            ),
            (
                "timer",
                json!({ "action": "start", "durationMs": 300_000, "label": "Tea" }),
                made("start_timer", json!({ "seconds": 300, "label": "Tea" })),
            ),
            (
                "notes",
                json!({ "action": "add", "text": "buy milk" }),
                made("add_note", json!({ "text": "buy milk" })),
            ),
        ] {
            assert_eq!(step(command, slots), expected, "{command}");
        }
        for (command, slots) in [
            ("lock", json!({})),
            ("notes", json!({ "action": "clear", "confirmed": true })),
            ("alarm", json!({ "at": 2_000_000 })),
            ("datetime", json!({ "focus": "time", "place": "london" })),
            ("web-search", json!({ "query": "cats", "browser": "brave" })),
            ("brightness", json!({ "action": "mute" })),
            (
                "notes",
                json!({ "action": "add", "text": "my password is hunter2" }),
            ),
        ] {
            assert_eq!(step(command, slots.clone()), None, "{command} {slots}");
        }
    }

    #[test]
    fn a_step_of_a_model_marks_what_it_chose() {
        let slots = json!({ "engine": "bing", "query": "bees" });
        let made = step_of("web-search", &slots, "find bees", &CONTEXT, true).unwrap();
        assert_eq!(made["derived"], json!(["/query"]));
        assert_eq!(made["maxRisk"], "low");
    }

    #[test]
    fn a_recording_ends_by_itself_and_keeps_its_steps() {
        let mut recorder = Recorder::default();
        recorder.note(0, Some(json!({})));
        assert_eq!(recorder.status(0), None);
        assert!(recorder.start(0).is_ok());
        recorder.note(1, Some(json!({ "tool": "add_note" })));
        recorder.note(2, None);
        let held = recorder.status(MOST_MS).unwrap();
        assert_eq!((held.on, held.steps, held.left_out), (false, 1, 1));
        recorder.note(MOST_MS + 1, Some(json!({})));
        assert_eq!(recorder.start(MOST_MS + 1).unwrap_err().steps, 1);
        recorder.discard();
        assert!(recorder.start(MOST_MS + 2).is_ok());
    }

    #[test]
    fn only_the_phrases_of_a_recording_are_read() {
        let save = |name: &str| Some(Said::Save(Some(name.to_string())));
        for (words, expected) in [
            ("Hey Beekeeper, record a workflow", Some(Said::Start)),
            ("start recording", Some(Said::Start)),
            ("stop the recording please", Some(Said::Stop)),
            ("save recording", Some(Said::Save(None))),
            (
                "Save the workflow as Morning Routine.",
                save("Morning Routine"),
            ),
            ("stop recording and save it as Work", save("Work")),
            ("cancel recording", Some(Said::Discard)),
            ("recording band karo", Some(Said::Stop)),
            ("record a video", None),
            ("stop", None),
            ("save a note", None),
            ("start screen recording", None),
        ] {
            assert_eq!(said(words), expected, "{words}");
        }
    }
}
