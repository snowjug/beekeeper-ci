//! Meetings and the routine of a day by the words of the user (`commands/tools/routines.ts`). No model is used and
//! nothing is sent; nothing is scheduled that the user did not say.

use std::sync::{MutexGuard, PoisonError};

use chrono::NaiveDateTime;
use serde_json::{Value, json};

use super::notes::snippet;
use super::scheduled::format_duration;
use super::{Outcome, Run, TimerKind, TimerRecord, count, lock};
use crate::routines::{Added, Line, MAX_LINES, MAX_MEETING_MS, Meeting, Routines};

const SWITCH_LABEL: &str = "Meetings and daily routines";
const MAX_REMINDER_BUTTONS: usize = 5;
const MAX_REMINDER_WORDS: usize = 200;
const MAX_LISTED: usize = 5;
/// A note has up to this many characters.
const MAX_NOTE: usize = 2000;

fn meetings<'a>(run: &Run<'a>) -> MutexGuard<'a, Routines> {
    run.routines.lock().unwrap_or_else(PoisonError::into_inner)
}

fn local(run: &Run, at: i64) -> NaiveDateTime {
    run.context.zone.local(at)
}

/// "3:00 PM".
fn clock(run: &Run, at: i64) -> String {
    local(run, at).format("%-I:%M %p").to_string()
}

fn end_button() -> Value {
    json!({ "type": "command", "label": "End the meeting", "text": "end the meeting" })
}

#[derive(Default)]
struct Status {
    warning: bool,
    speech: Option<String>,
    actions: Vec<Value>,
}

fn status(run: &Run, title: &str, detail: &str, more: Status) -> Outcome {
    let tone = if more.warning { "warning" } else { "success" };
    let mut fields = json!({ "tone": tone, "icon": "note", "title": title, "detail": detail });
    let buttons = !more.actions.is_empty();
    if buttons {
        fields["actions"] = Value::Array(more.actions);
    }
    Outcome {
        cards: vec![run.card("status", fields)],
        speech: Some(more.speech.unwrap_or_else(|| format!("{title}."))),
        pin: buttons,
        auto_close_ms: (!buttons).then_some(4000),
        ..Outcome::default()
    }
}

fn warning(run: &Run, title: &str, detail: &str) -> Outcome {
    status(
        run,
        title,
        detail,
        Status {
            warning: true,
            ..Status::default()
        },
    )
}

fn text_card(
    run: &Run,
    title: &str,
    markdown: &str,
    speech: String,
    actions: Vec<Value>,
) -> Outcome {
    let mut fields = json!({
        "title": title,
        "markdown": markdown,
        "copyText": markdown.replace("**", ""),
    });
    if !actions.is_empty() {
        fields["actions"] = Value::Array(actions);
    }
    Outcome {
        cards: vec![run.card("text", fields)],
        speech: Some(speech),
        pin: true,
        ..Outcome::default()
    }
}

fn start(duration: Option<i64>, run: &Run) -> Outcome {
    let now = run.context.now;
    let mut routines = meetings(run);
    // Stop may have come while the meetings were waited for: no meeting begins, timed or not.
    if run.ticket.ended() {
        return Outcome::default();
    }
    if let Some(running) = routines.meeting(now) {
        let detail = format!("It began at {}.", clock(run, running.started_at));
        let more = Status {
            warning: true,
            actions: vec![end_button()],
            ..Status::default()
        };
        return status(run, "A meeting is already on", &detail, more);
    }
    if duration.is_some_and(|ms| !(60_000..=MAX_MEETING_MS).contains(&ms)) {
        return warning(
            run,
            "That is no length of a meeting",
            "Say between a minute and 12 hours.",
        );
    }
    let mut timer = None;
    let mut timer_note = String::new();
    if let Some(ms) = duration {
        let id = (run.new_id)();
        let mut timers = lock(run.timers);
        // Stop or read-only mode may have come while the timers were waited for.
        if let Some(refused) = run.refused_now() {
            return refused;
        }
        let record = timers.start_timer(id, ms as f64, Some("Meeting ends"), now);
        drop(timers);
        timer_note = match record {
            Some(record) => {
                timer = Some(record.id);
                format!(
                    " I'll tell you when the {} are up.",
                    format_duration(ms as f64)
                )
            }
            None => " I could not set a timer for its end: the file of your timers is in use."
                .to_string(),
        };
    }
    routines.start(now, duration, timer);
    drop(routines);
    let mut actions = Vec::new();
    // Focus lasts eight hours at the most: a longer meeting offers none.
    if let Some(ms) = duration.filter(|&ms| ms <= crate::focus::MAX_MS) {
        let length = format_duration(ms as f64);
        actions.push(json!({
            "type": "command",
            "label": format!("Start focus mode for {length}"),
            "text": format!("focus for {length}"),
        }));
    }
    actions.push(end_button());
    let detail = format!(
        "Say \"meeting note ...\" or \"action item ...\", and \"end the meeting\" for the summary.{timer_note}"
    );
    let more = Status {
        speech: Some("Meeting started.".to_string()),
        actions,
        ..Status::default()
    };
    status(run, "Meeting started", &detail, more)
}

fn note(line: Line, body: &str, run: &Run) -> Outcome {
    let now = run.context.now;
    let id = (run.new_id)();
    let mut notes = lock(run.notes);
    let mut routines = meetings(run);
    // Stop or read-only mode may have come while the books were waited for.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let began = routines.meeting(now).map(|meeting| meeting.started_at);
    let text = match (line, began.map(|at| clock(run, at))) {
        (Line::Action, None) => format!("Action: {body}"),
        (Line::Note, None) => format!("Meeting note: {body}"),
        (Line::Action, Some(at)) => format!("Action (meeting {at}): {body}"),
        (Line::Note, Some(at)) => format!("Meeting {at}: {body}"),
    };
    if text.encode_utf16().count() > MAX_NOTE {
        let detail = format!("A note has up to {MAX_NOTE} characters.");
        return warning(run, "That is too long", &detail);
    }
    let added = routines.add(now, line, body);
    drop(routines);
    let saved = notes.add(id, &text, now).is_some();
    drop(notes);
    let what = match line {
        Line::Action => "Action item",
        Line::Note => "Meeting note",
    };
    if !saved {
        let kept = if added == Added::Added {
            " It is kept for the summary of this meeting."
        } else {
            ""
        };
        let detail = format!("The file of your notes is in use by another program.{kept}");
        return warning(run, &format!("{what} not saved to your notes"), &detail);
    }
    if added == Added::Full {
        let detail =
            format!("The summary of this meeting holds {MAX_LINES} lines and has them all.");
        let title = format!("{what} saved to your notes");
        return status(run, &title, &detail, Status::default());
    }
    let detail = if added == Added::NoMeeting {
        format!("{body} (no meeting is on, so it is a note)")
    } else {
        body.to_string()
    };
    let more = Status {
        speech: Some("Noted.".to_string()),
        ..Status::default()
    };
    status(run, &format!("{what} noted"), &detail, more)
}

fn of(meeting: &Meeting, line: Line) -> Vec<&str> {
    meeting
        .lines
        .iter()
        .filter(|(kind, _)| *kind == line)
        .map(|(_, text)| text.as_str())
        .collect()
}

fn listed(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| format!("- {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sections(meeting: &Meeting) -> Vec<String> {
    let (notes, actions) = (of(meeting, Line::Note), of(meeting, Line::Action));
    let mut sections = Vec::new();
    if !notes.is_empty() {
        sections.push(format!("**Notes**\n{}", listed(&notes)));
    }
    // Numbered as the buttons of the summary are.
    if !actions.is_empty() {
        let numbered: Vec<String> = actions
            .iter()
            .enumerate()
            .map(|(at, line)| format!("{}. {line}", at + 1))
            .collect();
        sections.push(format!("**Action items**\n{}", numbered.join("\n")));
    }
    if meeting.lines.is_empty() {
        sections.push("Nothing was noted.".to_string());
    }
    sections
}

fn show(run: &Run) -> Outcome {
    let meeting = meetings(run).meeting(run.context.now).cloned();
    let Some(meeting) = meeting else {
        let more = Status {
            warning: true,
            actions: vec![json!({
                "type": "command",
                "label": "Show meeting notes",
                "text": "search notes for meeting",
            })],
            ..Status::default()
        };
        return status(
            run,
            "No meeting is on",
            "What was noted in one is in your notes.",
            more,
        );
    };
    let mut markdown = vec![format!(
        "**Meeting since {}**",
        clock(run, meeting.started_at)
    )];
    markdown.extend(sections(&meeting));
    let speech = format!("{} so far.", count(meeting.lines.len() as u64, "line"));
    text_card(
        run,
        "Meeting notes",
        &markdown.join("\n\n"),
        speech,
        vec![end_button()],
    )
}

/// Cancels the timer of the meeting's planned end; true when it may still go off (read-only mode, or a held file).
fn timer_left(run: &Run, meeting: &Meeting) -> bool {
    let Some(id) = meeting.timer_id.as_deref() else {
        return false;
    };
    let still_due = meeting
        .planned_ms
        .is_some_and(|planned| run.context.now < meeting.started_at + planned);
    if (run.read_only)() {
        return still_due;
    }
    let mut timers = lock(run.timers);
    if run.refused_now().is_some() || !timers.readable() {
        return still_due;
    }
    timers.cancel(id);
    false
}

fn end(run: &Run) -> Outcome {
    let now = run.context.now;
    let mut routines = meetings(run);
    let began = routines.meeting(now).map(|meeting| {
        let at = local(run, meeting.started_at);
        at.format("%b %-d %-I:%M %p").to_string()
    });
    let ended = began.and_then(|began| routines.end(now, &began));
    drop(routines);
    let Some((meeting, reference)) = ended else {
        return warning(
            run,
            "No meeting is on",
            "Say \"start a meeting\" to begin one.",
        );
    };
    let still_rings = if timer_left(run, &meeting) {
        "The timer for its end could not be cancelled, so it may still go off."
    } else {
        ""
    };
    let actions = of(&meeting, Line::Action);
    let minutes = ((now - meeting.started_at + 30_000) / 60_000).max(1);
    let mut markdown = vec![format!(
        "**Meeting** {} to {} ({})",
        clock(run, meeting.started_at),
        clock(run, now),
        format_duration(minutes as f64 * 60_000.0)
    )];
    markdown.extend(sections(&meeting));
    if actions.len() > MAX_REMINDER_BUTTONS {
        markdown.push(format!(
            "Only the first {MAX_REMINDER_BUTTONS} action items have a reminder button."
        ));
    }
    if !still_rings.is_empty() {
        markdown.push(still_rings.to_string());
    }
    let buttons = actions
        .iter()
        .take(MAX_REMINDER_BUTTONS)
        .enumerate()
        .map(|(at, action)| {
            let number = at + 1;
            // The number and not the words: a reminder would lose "daily", and a time in them would be its time.
            json!({
                "type": "command",
                "label": format!("Remind me tomorrow (item {number}): {}", snippet(action, 32)),
                "text": format!("remind me about action item {number} of the {reference} meeting"),
            })
        })
        .collect();
    let notes = of(&meeting, Line::Note).len() as u64;
    let mut speech = format!(
        "The meeting is over: {} and {}.",
        count(notes, "note"),
        count(actions.len() as u64, "action item")
    );
    if !still_rings.is_empty() {
        speech = format!("{speech} {still_rings}");
    }
    text_card(
        run,
        "Meeting summary",
        &markdown.join("\n\n"),
        speech,
        buttons,
    )
}

fn remind(item: usize, reference: &str, run: &Run) -> Outcome {
    // Held until the reminder is marked as set, so that two clicks of a button set one.
    let mut routines = meetings(run);
    let Some((text, set)) = routines.action_item(reference, item) else {
        return warning(
            run,
            "I no longer have that action item",
            "It is in your notes.",
        );
    };
    let zone = run.context.zone;
    let tomorrow = local(run, run.context.now).date().succ_opt();
    let Some(nine) = tomorrow.and_then(|day| day.and_hms_opt(9, 0, 0)) else {
        return run.crashed();
    };
    let at = zone.epoch_ms(nine);
    let words = snippet(&text, MAX_REMINDER_WORDS);
    if set {
        return status(
            run,
            "That reminder is set already",
            &words,
            Status::default(),
        );
    }
    let id = (run.new_id)();
    let mut timers = lock(run.timers);
    // Stop or read-only mode may have come while the timers were waited for.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let scheduled = timers.schedule(id, TimerKind::Reminder, at as f64, &words, run.context.now);
    drop(timers);
    if scheduled.is_none() {
        return warning(
            run,
            "The reminder was not set",
            "The file of your timers is in use.",
        );
    }
    routines.reminded(reference, item);
    drop(routines);
    let title = format!("I'll remind you tomorrow at {}", clock(run, at));
    status(run, &title, &words, Status::default())
}

fn describe(run: &Run, record: &TimerRecord) -> String {
    let name = match record.label.trim() {
        "" if record.kind == TimerKind::Timer => "Timer",
        "" => "Reminder",
        label => label,
    };
    format!("{name} at {}", clock(run, record.ends_at as i64))
}

/// A heading and the first of its lines, when there are any.
fn section(heading: &str, lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let mut shown: Vec<&str> = lines.iter().take(MAX_LISTED).map(String::as_str).collect();
    let more;
    if lines.len() > MAX_LISTED {
        more = format!("and {} more", lines.len() - MAX_LISTED);
        shown.push(&more);
    }
    Some(format!("**{heading}**\n{}", listed(&shown)))
}

/// What waits tomorrow and what was noted today.
fn wrap(run: &Run) -> Outcome {
    let now = run.context.now;
    let zone = run.context.zone;
    let day = local(run, now).date();
    let midnight = |days: u64| {
        day.checked_add_days(chrono::Days::new(days))
            .and_then(|day| day.and_hms_opt(0, 0, 0))
            .map(|at| zone.epoch_ms(at) as f64)
    };
    let (Some(today), Some(tomorrow), Some(after)) = (midnight(0), midnight(1), midnight(2)) else {
        return run.crashed();
    };
    let running = {
        let mut timers = lock(run.timers);
        timers.readable().then(|| timers.list(now))
    };
    let noted = {
        let notes = lock(run.notes);
        notes.readable().then(|| {
            let (mut all, _) = notes.list(None, 1000);
            all.retain(|note| note.created_at >= today);
            // Action items first.
            all.sort_by_key(|note| !note.text.starts_with("Action"));
            all
        })
    };
    let meeting = meetings(run).meeting(now).map(|meeting| meeting.started_at);
    let due = |from: f64, to: f64| -> Vec<String> {
        running
            .iter()
            .flatten()
            .filter(|record| record.ends_at >= from && record.ends_at < to)
            .map(|record| describe(run, record))
            .collect()
    };
    let tomorrows = due(tomorrow, after);
    let later = due(now as f64, tomorrow);
    let today_notes: Vec<String> = noted
        .iter()
        .flatten()
        .map(|note| snippet(&note.text, 100))
        .collect();
    let mut parts: Vec<String> = [
        section("Tomorrow", &tomorrows),
        section("Still to come today", &later),
        section("Noted today", &today_notes),
    ]
    .into_iter()
    .flatten()
    .collect();
    if running.is_none() {
        parts.push("I could not read your reminders: their file is in use.".to_string());
    }
    if noted.is_none() {
        parts.push("I could not read your notes: their file is in use.".to_string());
    }
    if let Some(at) = meeting {
        parts.push(format!("A meeting has been on since {}.", clock(run, at)));
    }
    let mut speech = vec![match (&running, tomorrows.len()) {
        (None, _) => "I could not read your reminders.".to_string(),
        (_, 0) => "Nothing is set for tomorrow.".to_string(),
        (_, 1) => "1 reminder or timer for tomorrow.".to_string(),
        (_, many) => format!("{many} reminders or timers for tomorrow."),
    }];
    if noted.is_some() {
        speech.push(format!(
            "{} today.",
            count(today_notes.len() as u64, "note")
        ));
    }
    let markdown = if parts.is_empty() {
        "Nothing is waiting, and nothing was noted today.".to_string()
    } else {
        parts.join("\n\n")
    };
    let mut actions = vec![
        json!({ "type": "command", "label": "My reminders", "text": "show my reminders" }),
        json!({ "type": "command", "label": "My notes", "text": "show my notes" }),
    ];
    if meeting.is_some() {
        actions.push(end_button());
    }
    text_card(
        run,
        "Your day, wrapped up",
        &markdown,
        speech.join(" "),
        actions,
    )
}

pub(super) fn routines(slots: &Value, run: &Run) -> Outcome {
    let action = slots["action"].as_str().unwrap_or_default();
    // A meeting under way can still be ended and looked at, and the buttons of an ended one work, whatever the switch.
    let underway =
        matches!(action, "end" | "show") && meetings(run).meeting(run.context.now).is_some();
    if run.tools["routines"] != true && !underway && action != "remind" {
        let title = format!("{SWITCH_LABEL} is off");
        let detail = format!("Turn on \"{SWITCH_LABEL}\" in Settings > Tools.");
        let more = Status {
            warning: true,
            speech: Some("Meetings and daily routines are off.".to_string()),
            ..Status::default()
        };
        return status(run, &title, &detail, more);
    }
    let body = slots["body"].as_str().unwrap_or_default();
    match action {
        "start" => start(slots["durationMs"].as_f64().map(|ms| ms as i64), run),
        "note" => note(Line::Note, body, run),
        "action" => note(Line::Action, body, run),
        "show" => show(run),
        "end" => end(run),
        "wrap" => wrap(run),
        "remind" => {
            let item = slots["item"].as_u64().unwrap_or_default() as usize;
            remind(item, slots["meeting"].as_str().unwrap_or_default(), run)
        }
        _ => run.not_in_this_version(),
    }
}
