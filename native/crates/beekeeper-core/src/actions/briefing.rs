//! The daily briefing (`commands/info/briefing.ts`): the date, the weather, today's timers and reminders, and the notes.

use std::sync::PoisonError;

use chrono::Timelike;
use serde_json::json;

use super::{Outcome, Run, TimerKind, TimerRecord, count, lock, weather};
use crate::text::js_trim;

const MAX_LISTED: usize = 3;

/// A part of the briefing: its lines on the card and what is said of it.
type Section = (String, String);

pub(super) fn briefing(run: &Run) -> Outcome {
    let now = run.context.zone.local(run.context.now);
    let date = now.format("%A, %B %-d").to_string();
    let greeting = match now.hour() {
        0..12 => "Good morning",
        12..17 => "Good afternoon",
        _ => "Good evening",
    };
    // What cannot be had (no network, no place) is left out.
    let sections: Vec<Section> = [weather::today(run), agenda(run), notes(run)]
        .into_iter()
        .flatten()
        .collect();
    // Esc, "stop" or a newer request ended it while the weather was fetched: nothing is shown or said.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let markdown = std::iter::once(format!("**{date}**"))
        .chain(sections.iter().map(|(markdown, _)| markdown.clone()))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut speech = vec![format!("{greeting}! It's {date}.")];
    if sections.is_empty() {
        speech.push("Your day looks clear.".to_string());
    }
    speech.extend(sections.into_iter().map(|(_, speech)| speech));
    let closing = if now.hour() < 12 {
        "Have a great day!"
    } else {
        "Anything else I can do?"
    };
    speech.push(closing.to_string());
    let card = run.card(
        "text",
        json!({
            "title": greeting,
            "markdown": markdown,
            "copyText": markdown.replace("**", ""),
            "actions": [
                { "type": "command", "label": "Weather", "text": "weather" },
                { "type": "command", "label": "My notes", "text": "show my notes" },
            ],
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(speech.join(" ")),
        pin: true,
        context: Some(json!({ "briefing": true })),
        ..Outcome::default()
    }
}

/// The timers, alarms and reminders that are due before midnight.
fn agenda(run: &Run) -> Option<Section> {
    let zone = run.context.zone;
    let tomorrow = zone.local(run.context.now).date().succ_opt()?;
    let midnight = zone.epoch_ms(tomorrow.and_hms_opt(0, 0, 0)?) as f64;
    let mut book = run.timers.lock().unwrap_or_else(PoisonError::into_inner);
    // A file that cannot be read says nothing of the day: it is not a clear one.
    if !book.readable() {
        let said = "I couldn't read your timers and reminders.";
        return Some((format!("**Today** — {said}"), said.to_string()));
    }
    let mut due = book.list(run.context.now);
    drop(book);
    due.retain(|record| record.ends_at <= midnight);
    if due.is_empty() {
        return None;
    }
    let listed: Vec<String> = due
        .iter()
        .take(MAX_LISTED)
        .map(|record| described(record, run))
        .collect();
    let extra = due.len() - listed.len();
    let what = if due.len() == 1 {
        "1 reminder or timer".to_string()
    } else {
        format!("{} reminders or timers", due.len())
    };
    let mut lines = vec![format!("**Today** — {what}")];
    lines.extend(listed.iter().map(|one| format!("- {one}")));
    let mut said = format!("You have {what} today: {}", listed.join(", then "));
    if extra > 0 {
        lines.push(format!("- and {extra} more"));
        said.push_str(&format!(", and {extra} more"));
    }
    said.push('.');
    Some((lines.join("\n"), said))
}

fn described(record: &TimerRecord, run: &Run) -> String {
    let label = js_trim(&record.label);
    let when = run
        .context
        .zone
        .local(record.ends_at as i64)
        .format("%-I:%M %p");
    match record.kind {
        TimerKind::Timer if label.is_empty() => format!("Timer (ends {when})"),
        TimerKind::Timer => format!("{label} (ends {when})"),
        TimerKind::Alarm if label.is_empty() => format!("Alarm at {when}"),
        TimerKind::Reminder if label.is_empty() => format!("Reminder at {when}"),
        _ => format!("{label} at {when}"),
    }
}

fn notes(run: &Run) -> Option<Section> {
    let (_, total) = lock(run.notes).list(None, 1);
    (total > 0).then(|| {
        let what = count(total as u64, "saved note");
        (format!("**Notes** — {what}"), format!("You have {what}."))
    })
}
