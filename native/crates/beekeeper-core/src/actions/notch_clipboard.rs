//! The clipboard history by its words while the tool (Settings > Tools) is off and the notch keeps its own, which its
//! Clipboard tab shows (`notch::clipboard`): listed, copied again, deleted or cleared. What was copied is on a card
//! marked sensitive, and the exchange keeps to this PC.

use serde_json::{Value, json};

use super::confirm::Done;
use super::files::{code_span, shown};
use super::{Outcome, Pending, Run, count};
use crate::notch::clipboard::{Clips, Content, Entry, Keeping};

/// The most of a copied text on one row of the list.
const ROW_CHARS: usize = 150;

/// None where the notch keeps no history, or for what only the tool does (pinning).
pub(super) fn history(slots: &Value, run: &Run) -> Option<Outcome> {
    let clips = run.platform.clipboard_history()?;
    let action = slots["action"].as_str().unwrap_or_default();
    match clips.keeping() {
        Keeping::Off => return None,
        // What was kept can still be forgotten in a private session.
        Keeping::Private if action != "clear" => return Some(paused(run)),
        _ => {}
    }
    let number = slots["number"].as_u64().unwrap_or_default();
    let number = usize::try_from(number).unwrap_or(usize::MAX);
    match action {
        "list" => Some(list(
            clips,
            slots["query"].as_str().unwrap_or_default(),
            run,
        )),
        "recopy" => Some(recopy(clips, number, run)),
        "delete" => Some(delete(clips, number, run)),
        "clear" => Some(clear(clips, run)),
        "restore" => Some(restore(clips, run)),
        // Nothing is pinned: the notch's history lasts no longer than Beekeeper runs.
        _ => None,
    }
}

/// Undoes the panel's "clear all" for as long as its drop-down does.
fn restore(clips: &Clips, run: &Run) -> Outcome {
    let back = clips.restore(run.context.now);
    if back == 0 {
        return nothing_to_restore(run);
    }
    let title = format!("Brought back {}", count(back as u64, "copied item"));
    let card = run.status("success", "copy", &title, None);
    run.reply(card, format!("{title}."), 4000)
}

pub(super) fn nothing_to_restore(run: &Run) -> Outcome {
    let title = "Nothing to bring back to the clipboard history";
    let card = run.status("neutral", "info", title, None);
    run.reply(card, format!("{title}."), 5000)
}

fn paused(run: &Run) -> Outcome {
    let detail = "A private session is on, so nothing is kept and nothing is shown.";
    let card = run.status(
        "neutral",
        "lock",
        "The clipboard history is paused",
        Some(detail),
    );
    run.reply(card, "The clipboard history is paused.", 5000)
}

fn list(clips: &Clips, query: &str, run: &Run) -> Outcome {
    let now = run.context.now;
    let (found, total) = {
        let mut history = clips.history();
        let found: Vec<Entry> = history.find(query).into_iter().cloned().collect();
        let ids = found.iter().map(|entry| entry.id).collect();
        history.list(ids, now);
        (found, history.entries().len())
    };
    let searching = !query.is_empty();
    let icon = if searching { "search" } else { "copy" };
    if found.is_empty() {
        let (title, detail) = if total > 0 {
            let looked = format!("I looked through {}.", count(total as u64, "item"));
            ("Nothing in the history has those words", looked)
        } else {
            let detail = "What you copy from now on is listed here until Beekeeper closes.";
            ("Nothing has been copied yet", detail.to_string())
        };
        let card = run.status("neutral", icon, title, Some(&detail));
        return run.reply(card, format!("{title}."), 5000);
    }
    let rows: Vec<String> = found
        .iter()
        .enumerate()
        .map(|(at, entry)| row(at + 1, entry, now))
        .collect();
    let items = count(found.len() as u64, "item");
    let title = if searching {
        format!("Found {items}")
    } else {
        "Your clipboard history".to_string()
    };
    let status = run.status(
        "success",
        icon,
        &title,
        Some(&format!("{items}, newest first.")),
    );
    let actions = json!([
        { "type": "command", "label": "Copy 1", "text": "copy clipboard item 1" },
        { "type": "command", "label": "Delete 1", "text": "delete clipboard item 1" },
        { "type": "command", "label": "Clear the history", "text": "clear my clipboard history" },
    ]);
    // Sensitive: read when gone to, not announced, and never what "copy that" or "repeat that" take.
    let list = run.card(
        "text",
        json!({
            "markdown": rows.join("\n"),
            "announce": format!("Clipboard history, {items}."),
            "sensitive": true,
            "actions": actions,
        }),
    );
    let said = match found.len() {
        1 => "One clipboard item is on the screen.".to_string(),
        n => format!("{n} clipboard items are on the screen."),
    };
    Outcome {
        cards: vec![status, list],
        speech: Some(said),
        ..Outcome::default()
    }
}

/// Numbered as a person says them: the text as it is, never as markdown, then how old it is and how long.
fn row(number: usize, entry: &Entry, now: i64) -> String {
    let (what, size) = match &entry.content {
        Content::Text(text) => {
            let size = count(text.chars().count() as u64, "character");
            (
                code_span(&shown(&entry.preview, ROW_CHARS)),
                format!(" · {size}"),
            )
        }
        Content::Picture { .. } => (format!("Picture, {}", entry.preview), String::new()),
    };
    // Two spaces end the line without ending the item.
    format!("{number}. {what}  \n   {}{size}", age(entry.at, now))
}

fn age(at: i64, now: i64) -> String {
    match now.saturating_sub(at).max(0) / 60_000 {
        0 => "just now".to_string(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes => format!("{} h ago", minutes / 60),
    }
}

/// Which it was and of what kind, never a word of it.
fn about(number: usize, entry: &Entry) -> String {
    let what = match &entry.content {
        Content::Text(text) => {
            let size = count(text.chars().count() as u64, "character");
            format!("text, {size}")
        }
        Content::Picture { .. } => format!("a picture, {}", entry.preview),
    };
    format!("Item {number}: {what}.")
}

fn numbered(clips: &Clips, number: usize, run: &Run) -> Option<Entry> {
    clips.history().numbered(number, run.context.now).cloned()
}

fn missing(run: &Run) -> Outcome {
    let detail = "Say “clipboard history” to see what is kept.";
    let mut card = run.status("neutral", "info", "That item is not there", Some(detail));
    card["actions"] = json!([
        { "type": "command", "label": "Show the history", "text": "show my clipboard history" },
    ]);
    run.reply(card, "That item is not there.", 5000)
}

fn recopy(clips: &Clips, number: usize, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let Some(entry) = numbered(clips, number, run) else {
        return missing(run);
    };
    if !run.platform.copy_again(&entry.content) {
        let detail = "The clipboard is not available right now. Try again in a moment.";
        let card = run.status("error", "error", "I couldn't copy that", Some(detail));
        return run.reply(card, "I couldn't copy that.", 4000);
    }
    let card = run.status(
        "success",
        "copy",
        "Copied to the clipboard",
        Some(&about(number, &entry)),
    );
    run.reply(card, "Copied.", 2500)
}

fn delete(clips: &Clips, number: usize, run: &Run) -> Outcome {
    if run.ticket.ended() {
        return Outcome::default();
    }
    let Some(entry) = numbered(clips, number, run) else {
        return missing(run);
    };
    clips.remove(entry.id);
    let card = run.status(
        "success",
        "trash",
        "Deleted from the history",
        Some(&about(number, &entry)),
    );
    run.reply(card, "Deleted.", 2500)
}

/// Asked first, as in the Electron app: what is forgotten is gone for good.
fn clear(clips: &Clips, run: &Run) -> Outcome {
    let kept = clips.history().entries().len();
    if kept == 0 {
        let card = run.status("neutral", "check", "The history is empty already", None);
        return run.reply(card, "There is nothing to clear.", 2500);
    }
    let items = count(kept as u64, "copied item");
    run.ask_first(
        Pending::ClearNotchClipboard,
        "clipboard-history",
        &format!("Clear {items}?"),
        Some("They are forgotten. This cannot be undone."),
        "Clear the history",
        format!("Clear {items}? Please confirm on the screen."),
    )
}

/// The yes to `clear`.
pub(super) fn clear_asked(run: &Run) -> Done {
    let Some(clips) = run.platform.clipboard_history() else {
        return Done::Failed("The history is not there any more.".to_string());
    };
    let forgotten = count(clips.clear() as u64, "item");
    let card = run.status(
        "success",
        "check",
        "The clipboard history is cleared",
        Some(&format!("{forgotten} forgotten.")),
    );
    Done::Executed(Some(card))
}
