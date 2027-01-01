//! Recording a workflow by voice or typing (`crate::recorder`): what is said of it, what it notes of the commands that
//! run, and its save, after a yes in a window of the system.

use serde_json::{Value, json};

use super::steps::asks;
use super::{Outcome, Platform, Run, lock};
use crate::audit;
use crate::commands::{Context, Intent};
use crate::recorder::{self, Said, Status};
use crate::secret::holds_secret;
use crate::workflow_page::{self, Problem};

/// Commands about the conversation or Beekeeper itself: no step, and not said to be left out.
const ABOUT_ITSELF: [&str; 4] = ["repeat", "settings-and-help", "stop", "task-status"];

/// A recording that was kept as a workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: String,
    /// The same workflow was there already.
    pub unchanged: bool,
    pub name: String,
    /// Commands that a workflow can't hold.
    pub left_out: usize,
}

/// Why nothing is recorded or kept now.
fn barred(settings: &Value, private: &dyn Fn() -> bool) -> Option<&'static str> {
    if settings["workflows"]["enabled"] != true {
        Some("off")
    } else {
        private().then_some("private")
    }
}

/// A private session, or workflows switched off, throws a recording away.
pub(super) fn drop_if_barred(
    settings: &Value,
    private: &dyn Fn() -> bool,
    platform: &dyn Platform,
) {
    if barred(settings, private).is_some()
        && let Some(recording) = platform.recorder()
    {
        lock(recording).discard();
    }
}

pub(super) fn status(run: &Run) -> Option<Status> {
    lock(run.platform.recorder()?).status(run.context.now)
}

/// Notes a command that did what it was asked, while a recording is on.
pub(super) fn note(intent: &Intent, words: &str, outcome: &Outcome, by_model: bool, run: &Run) {
    let Some(recording) = run.platform.recorder() else {
        return;
    };
    if ABOUT_ITSELF.contains(&intent.id) || !done(outcome) {
        return;
    }
    let mut recording = lock(recording);
    if recording
        .status(run.context.now)
        .is_some_and(|held| held.on)
    {
        let step = recorder::step_of(intent.id, &intent.slots, words, run.context, by_model);
        recording.note(run.context.now, step);
    }
}

/// Whether a command did what it was asked: it said something, with no warning or error, and no question or button
/// waits.
fn done(outcome: &Outcome) -> bool {
    !outcome.cards.is_empty()
        && !outcome.cards.iter().any(|card| {
            card["kind"] == "confirm" || matches!(card["tone"].as_str(), Some("warning" | "error"))
        })
        && !asks(outcome.context.as_ref())
}

/// What a request added to the recording that was on as it began is said on a card of its own.
pub(super) fn say_noted(outcome: &mut Outcome, before: Option<Status>, run: &Run) {
    let (Some(before), Some(after)) = (before, status(run)) else {
        return;
    };
    let left_out = after.left_out > before.left_out;
    let card = if after.since != before.since {
        return;
    } else if after.steps > before.steps {
        let title = format!("Recording · step {}", after.steps);
        let rest = left_out.then_some("A workflow can't hold the rest.");
        run.status("neutral", "check", &title, rest)
    } else if left_out {
        let why = "A workflow can't hold that.";
        run.status("neutral", "info", "Not recorded", Some(why))
    } else {
        return;
    };
    outcome.cards.push(card);
}

/// What is said of a recording ("record a workflow", "save recording as Morning"), which no model or search is given.
pub(super) fn asked(
    words: &str,
    source: &str,
    settings: &Value,
    private: &dyn Fn() -> bool,
    run: &Run,
) -> Option<Outcome> {
    if !["text", "voice", "chip"].contains(&source) {
        return None;
    }
    let said = recorder::said(words)?;
    Some(answer(said, &|| barred(settings, private), run))
}

fn answer(said: Said, barred: &dyn Fn() -> Option<&'static str>, run: &Run) -> Outcome {
    let Some(recording) = run.platform.recorder() else {
        return run.not_in_this_version();
    };
    let waits = || {
        let detail = "Say “save recording” or “cancel recording”.";
        let mut card = run.status("neutral", "info", "A recording waits", Some(detail));
        card["actions"] = json!([
            button("Save", "save recording"),
            button("Cancel", "cancel recording")
        ]);
        Outcome {
            cards: vec![card],
            speech: Some("Save it or cancel it.".into()),
            pin: true,
            ..Outcome::default()
        }
    };
    match said {
        Said::Start => {
            if let Some(why) = barred() {
                return refusal(why, run);
            }
            match lock(recording).start(run.context.now) {
                Ok(()) => {
                    let detail = "Your commands become steps. Then say “save recording”.";
                    let mut card = run.status("neutral", "info", "Recording", Some(detail));
                    card["actions"] = json!([
                        button("Stop", "stop recording"),
                        button("Cancel", "cancel recording")
                    ]);
                    Outcome {
                        cards: vec![card],
                        speech: Some("Recording.".into()),
                        auto_close_ms: Some(4000),
                        ..Outcome::default()
                    }
                }
                Err(held) if held.on => told(run, "neutral", "Already recording", None),
                Err(_) => waits(),
            }
        }
        Said::Stop => {
            let mut recording = lock(recording);
            match recording.status(run.context.now) {
                None => refusal("not-recording", run),
                Some(held) if held.steps == 0 => {
                    recording.discard();
                    told(run, "neutral", "Nothing to save", None)
                }
                Some(_) => {
                    recording.end();
                    waits()
                }
            }
        }
        Said::Discard => {
            let mut recording = lock(recording);
            if recording.status(run.context.now).is_none() {
                return refusal("not-recording", run);
            }
            recording.discard();
            told(run, "neutral", "Recording cancelled", None)
        }
        Said::Save(name) => {
            // A stop may come while the window is open.
            let barred = || barred().or_else(|| run.ticket.ended().then_some("declined"));
            match save_recording(run.platform, name.as_deref(), run.context, &barred) {
                Ok(saved) => kept(&saved, run),
                Err(why) => refusal(why, run),
            }
        }
    }
}

fn button(label: &str, text: &str) -> Value {
    json!({ "type": "command", "label": label, "text": text })
}

fn told(run: &Run, tone: &str, title: &str, detail: Option<&str>) -> Outcome {
    let icon = if tone == "warning" { "warning" } else { "info" };
    Outcome {
        cards: vec![run.status(tone, icon, title, detail)],
        speech: Some(format!("{title}.")),
        pin: tone == "warning",
        ..Outcome::default()
    }
}

fn kept(saved: &Saved, run: &Run) -> Outcome {
    let title = if saved.unchanged {
        "You have this workflow already".to_string()
    } else {
        format!("Saved “{}”", saved.name)
    };
    let mut detail = "Give it a voice command in Settings > Workflows.".to_string();
    if saved.left_out > 0 {
        detail = format!("{detail} Left out: {}.", saved.left_out);
    }
    Outcome {
        cards: vec![run.status("success", "check", &title, Some(&detail))],
        speech: Some("Saved.".into()),
        pin: true,
        ..Outcome::default()
    }
}

fn refusal(why: &str, run: &Run) -> Outcome {
    let (title, detail) = match why {
        "off" => ("Workflows are off", "Turn them on in Settings > Workflows."),
        "private" => ("Not in a private session", "End it first."),
        "not-recording" => ("Nothing is being recorded", "Say “record a workflow”."),
        "nothing" => (
            "Nothing to save",
            "No command that a workflow can hold ran.",
        ),
        "declined" => ("Not saved", "Say “save recording” or “cancel recording”."),
        "changed" => ("Not saved", "Something changed. Try again."),
        "busy" => (
            "Close the old Beekeeper",
            "Then say “save recording” again.",
        ),
        "full" => ("Too many workflows", "Delete one, then save again."),
        "needs-repair" => ("Repair your workflows", "Settings > Workflows, then save."),
        "bad-name" => ("That name can't be used", "Save it with another one."),
        "not-runnable" => ("Can't be saved", "A step can't run as a workflow."),
        "too-long" => ("Too long to save", "Its steps don't fit in the window."),
        _ => ("Not saved", "Something went wrong."),
    };
    let tone = if matches!(why, "declined" | "not-recording") {
        "neutral"
    } else {
        "warning"
    };
    told(run, tone, title, Some(detail))
}

/// Keeps what was recorded as a workflow (`reviewRecording`): its steps are shown in a window of the system, and only a
/// yes writes them. `barred` is asked before, and again after the window. The refusals are the page's words
/// (`WorkflowRecordRefusal`), and "bad-name".
pub fn save_recording(
    platform: &dyn Platform,
    name: Option<&str>,
    context: &Context,
    barred: &dyn Fn() -> Option<&'static str>,
) -> Result<Saved, &'static str> {
    let recording = platform.recorder().ok_or("unavailable")?;
    let allowed = || {
        let Some(why) = barred() else {
            return Ok(());
        };
        if matches!(why, "off" | "private") {
            lock(recording).discard();
        }
        Err(why)
    };
    allowed()?;
    let (held, steps) = {
        let mut recording = lock(recording);
        let held = recording.status(context.now).ok_or("not-recording")?;
        recording.end();
        if held.steps == 0 {
            recording.discard();
            return Err("nothing");
        }
        (held, recording.steps())
    };
    let given = name.map(str::trim);
    if given.is_some_and(holds_secret) {
        return Err("bad-name");
    }
    let name = given.map_or_else(
        || recorder::default_name(held.since, context),
        str::to_string,
    );
    let workflow =
        workflow_page::parse_workflow(&recorder::workflow(&name, &steps)).map_err(|problem| {
            match problem {
                Problem::Invalid if given.is_some() => "bad-name",
                Problem::Invalid => "not-runnable",
                Problem::TooBig => "too-long",
            }
        })?;
    let questions = recorder::questions(&workflow, held.left_out, context)?;
    if !questions
        .iter()
        .all(|question| platform.ask_to_keep(question))
    {
        return Err("declined");
    }
    // The windows may have been open a while.
    allowed().map_err(|why| if why == "declined" { why } else { "changed" })?;
    if lock(recording)
        .status(context.now)
        .is_none_or(|now| now.since != held.since)
    {
        return Err("changed");
    }
    let (id, unchanged) = platform.keep_workflow(&workflow)?;
    if !unchanged {
        platform.record_model_step(&audit::workflow_saved("recorded", steps.len()));
    }
    let mut recording = lock(recording);
    if recording
        .status(context.now)
        .is_some_and(|now| now.since == held.since)
    {
        recording.discard();
    }
    Ok(Saved {
        id,
        unchanged,
        name,
        left_out: held.left_out,
    })
}
