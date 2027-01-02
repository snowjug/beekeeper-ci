//! The notch's commands: its notifications, its shelf and the AI agents, answered from what is on this PC. What names
//! apps, files or projects is on cards marked sensitive and is never spoken, as a voice may be a service off the PC.

use serde_json::{Value, json};

use super::files::{code_span, shown};
use super::{Outcome, Run, count};
use crate::notch::agents::{Bubble, Choice, ChoiceKind, Question, State};

/// The most rows of one list.
const ROWS: usize = 10;

pub(super) fn notifications(slots: &Value, run: &Run) -> Outcome {
    let new_only = slots["newOnly"] == true;
    let now = run.context.now / 1000;
    let mut rows = Vec::new();
    let mut total = 0;
    let read = run.platform.notch_notifications(&mut |center| {
        for item in center.items().iter().filter(|n| !new_only || !n.read) {
            total += 1;
            if rows.len() < ROWS {
                rows.push(format!(
                    "{}. {} · {}: {}",
                    rows.len() + 1,
                    code_span(&shown(&item.app, 40)),
                    item.when(now),
                    code_span(&shown(&format!("{}: {}", item.title, item.body), 160)),
                ));
            }
        }
        // Asked for, as the list opened.
        center.mark_read();
    });
    if !read {
        return off(run, "Notifications");
    }
    let kind = if new_only {
        "new notification"
    } else {
        "notification"
    };
    if total == 0 {
        let title = format!("No {kind}s");
        let card = run.status("neutral", "bell", &title, None);
        return run.reply(card, format!("{title}."), 5000);
    }
    let what = count(total, kind);
    if total > ROWS as u64 {
        rows.push(format!("…and {} more.", total - ROWS as u64));
    }
    let actions = json!([
        { "type": "command", "label": "Clear them", "text": "clear my notifications" },
    ]);
    listed(run, "bell", &what, rows, actions)
}

pub(super) fn clear_notifications(run: &Run) -> Outcome {
    let mut cleared = 0;
    let read = run.platform.notch_notifications(&mut |center| {
        cleared = center.items().len() as u64;
        center.clear();
    });
    if !read {
        return off(run, "Notifications");
    }
    let title = match cleared {
        0 => "No notifications to clear".to_string(),
        n => format!("Cleared {}", count(n, "notification")),
    };
    let detail = (cleared > 0).then_some(
        "From the notch only; Windows keeps them. Say “bring back my notifications” to undo.",
    );
    let card = run.status("success", "trash", &title, detail);
    run.reply(card, format!("{title}."), 5000)
}

pub(super) fn restore_notifications(run: &Run) -> Outcome {
    let mut back = 0;
    let read = run
        .platform
        .notch_notifications(&mut |center| back = center.restore() as u64);
    if !read {
        return off(run, "Notifications");
    }
    let title = match back {
        0 => "No notifications to bring back".to_string(),
        n => format!("Brought back {}", count(n, "notification")),
    };
    let card = run.status("success", "bell", &title, None);
    run.reply(card, format!("{title}."), 5000)
}

pub(super) fn shelf(run: &Run) -> Outcome {
    let Some(shelf) = run.platform.notch_shelf() else {
        return off(run, "The shelf");
    };
    let items = shelf.items();
    if items.is_empty() {
        let detail = "Drag files onto the notch to keep them at hand.";
        let card = run.status("neutral", "copy", "The shelf is empty", Some(detail));
        return run.reply(card, "The shelf is empty.", 5000);
    }
    let rows = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let kind = if item.folder { " (folder)" } else { "" };
            format!("{}. {}{kind}", at + 1, code_span(&shown(&item.name, 120)))
        })
        .collect();
    let what = format!("{} on the shelf", count(items.len() as u64, "file"));
    let actions = json!([
        { "type": "command", "label": "Clear the shelf", "text": "clear the shelf" },
    ]);
    listed(run, "copy", &what, rows, actions)
}

pub(super) fn clear_shelf(run: &Run) -> Outcome {
    let Some(shelf) = run.platform.notch_shelf() else {
        return off(run, "The shelf");
    };
    let items = shelf.items().len() as u64;
    if items == 0 {
        let card = run.status("neutral", "trash", "The shelf is empty", None);
        return run.reply(card, "The shelf is already empty.", 5000);
    }
    shelf.clear();
    let title = format!("Cleared {} from the shelf", count(items, "file"));
    let detail = "The files themselves are untouched. Say “restore the shelf” to undo.";
    let card = run.status("success", "trash", &title, Some(detail));
    run.reply(card, format!("{title}."), 6000)
}

pub(super) fn restore_shelf(run: &Run) -> Outcome {
    let Some(shelf) = run.platform.notch_shelf() else {
        return off(run, "The shelf");
    };
    let title = match shelf.restore() {
        0 => "Nothing to restore to the shelf".to_string(),
        n => format!("Put {} back on the shelf", count(n as u64, "file")),
    };
    let card = run.status("success", "copy", &title, None);
    run.reply(card, format!("{title}."), 5000)
}

pub(super) fn agents(run: &Run) -> Outcome {
    let Some(bubbles) = run.platform.notch_agents() else {
        return off(run, "AI agents");
    };
    if bubbles.is_empty() {
        let card = run.status("neutral", "info", "No agent is working or waiting", None);
        return run.reply(card, "No agent is working or waiting.", 5000);
    }
    let summary = summary(&bubbles);
    let rows = bubbles.iter().take(ROWS).map(agent).collect();
    listed(run, "info", &summary, rows, json!([]))
}

/// "Allow the agent" or "deny the agent": the button of its card is pressed, so a yes is still asked in the window of
/// the system, which shows all of what it asks.
pub(super) fn answer_agent(slots: &Value, run: &Run) -> Outcome {
    let Some(bubbles) = run.platform.notch_agents() else {
        return off(run, "AI agents");
    };
    let allow = slots["allow"] == true;
    let who = slots["who"].as_str().unwrap_or_default();
    let (question, choice) = match button(&bubbles, allow, who) {
        Ok(found) => found,
        Err(why) => {
            let card = run.status("neutral", "info", why, None);
            return run.reply(card, format!("{why}."), 5000);
        }
    };
    // The open window asks about something else: its OK must not be taken for this one.
    if allow && run.platform.notch_confirming() {
        let why = "Answer the open window first";
        let card = run.status("neutral", "info", why, None);
        return run.reply(card, format!("{why}."), 5000);
    }
    if !run.platform.notch_press(&choice.id) {
        return off(run, "AI agents");
    }
    let title = &question.title;
    if !allow {
        let card = run.status("success", "info", &format!("Denied: {title}"), None);
        return run.reply(card, "Denied.", 5000);
    }
    // What is asked is on the card, never spoken; the window asks for the yes.
    let longest = question.body.split(|c| c != '`').map(str::len).max();
    let fence = "`".repeat(longest.unwrap_or(0).max(2) + 1);
    let asked = run.card(
        "text",
        json!({
            "markdown": format!("{fence}\n{}\n{fence}", question.body),
            "announce": format!("{title}."),
            "sensitive": true,
            "actions": [],
        }),
    );
    let detail = Some("Press OK in the window to allow it.");
    let status = run.status("neutral", "info", title, detail);
    Outcome {
        cards: vec![status, asked],
        speech: Some(format!("{title}. Press OK in the window to allow it.")),
        ..Outcome::default()
    }
}

/// The button that "allow" or "deny" presses: on the card of the agent (`who`, when one is named) that has waited
/// longest and can be answered from here.
fn button<'a>(
    bubbles: &'a [Bubble],
    allow: bool,
    who: &str,
) -> Result<(&'a Question, &'a Choice), &'static str> {
    let mut waiting = bubbles
        .iter()
        .filter(|b| b.state == State::Waiting && (who.is_empty() || b.logo == who))
        .peekable();
    if waiting.peek().is_none() {
        return Err("No agent is waiting for you");
    }
    let question = waiting
        .filter_map(|b| b.question.as_ref())
        .find(|q| q.choices.iter().any(|c| c.kind != ChoiceKind::Open))
        .ok_or("It can only be answered in its own window")?;
    let (kind, why) = if allow {
        (
            ChoiceKind::Allow,
            "That can't be allowed from here, only read",
        )
    } else {
        (ChoiceKind::Deny, "That question takes one of its answers")
    };
    let choice = question.choices.iter().find(|c| c.kind == kind);
    choice.map(|c| (question, c)).ok_or(why)
}

/// "1 agent waiting, 2 working".
fn summary(bubbles: &[Bubble]) -> String {
    let of = |states: &[State]| bubbles.iter().filter(|b| states.contains(&b.state)).count();
    [
        (of(&[State::Waiting]), "waiting for you"),
        (of(&[State::Working]), "working"),
        (of(&[State::Done, State::Failed]), "finished"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|&(n, what)| format!("{} {what}", count(n as u64, "agent")))
    .collect::<Vec<_>>()
    .join(", ")
}

fn agent(bubble: &Bubble) -> String {
    let state = match bubble.state {
        State::Waiting => "waiting for you",
        State::Working => "working",
        State::Done => "finished",
        State::Failed => "stopped with an error",
    };
    let time = match bubble.seconds {
        s if s < 60 => format!("{s} s"),
        s => format!("{} min", s / 60),
    };
    format!(
        "- {} {state} · {time}: {}",
        code_span(&bubble.name),
        code_span(&shown(&bubble.detail, 160))
    )
}

/// A count said aloud, and the rows on a card that is read when gone to, and never what "copy that" takes.
fn listed(run: &Run, icon: &str, what: &str, rows: Vec<String>, actions: Value) -> Outcome {
    let status = run.status("success", icon, what, None);
    let list = run.card(
        "text",
        json!({
            "markdown": rows.join("\n"),
            "announce": format!("{what}."),
            "sensitive": true,
            "actions": actions,
        }),
    );
    Outcome {
        cards: vec![status, list],
        speech: Some(format!("{what}.")),
        ..Outcome::default()
    }
}

fn off(run: &Run, what: &str) -> Outcome {
    let title = format!(
        "{what} {} off",
        if what.ends_with('s') { "are" } else { "is" }
    );
    let detail = "Turn it on in the notch's settings.";
    let card = run.status("neutral", "info", &title, Some(detail));
    run.reply(card, format!("{title}."), 5000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::agents::request::Kind;

    fn bubble(logo: &'static str, choices: &[ChoiceKind]) -> Bubble {
        let choices = choices.iter().map(|&kind| Choice {
            id: format!("{logo}#{kind:?}"),
            label: String::new(),
            kind,
        });
        Bubble {
            id: logo.into(),
            name: logo.into(),
            logo,
            state: State::Waiting,
            title: String::new(),
            detail: String::new(),
            seconds: 0,
            took: None,
            quiet: false,
            question: Some(Question {
                id: logo.into(),
                kind: Kind::Command,
                title: format!("{logo} wants to run"),
                detail: String::new(),
                body: "ls".into(),
                footnote: String::new(),
                choices: choices.collect(),
            }),
        }
    }

    #[test]
    fn a_voice_answer_presses_a_button_that_the_card_shows() {
        use ChoiceKind::{Allow, Deny, Open};
        let waiting = [
            bubble("gemini", &[Open]),
            bubble("codex", &[Deny, Open]),
            bubble("claude", &[Allow, Deny, Open]),
        ];
        let pressed = |allow, who: &str| button(&waiting, allow, who).map(|(_, c)| c.id.clone());
        assert_eq!(pressed(false, ""), Ok("codex#Deny".into()));
        assert_eq!(pressed(true, "claude"), Ok("claude#Allow".into()));
        // The longest waiting one that can be answered can only be read.
        assert!(pressed(true, "").is_err());
        assert!(pressed(true, "gemini").is_err());
        assert!(button(&[], false, "").is_err());
    }
}
