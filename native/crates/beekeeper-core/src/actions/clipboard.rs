//! The clipboard history by its words (`commands/tools/clipboardHistory.ts`, `hive/tools/clipboard/present.ts`):
//! listing, searching, copying again, pinning, deleting and clearing; and the copy that rewriting and pasting read. What
//! was copied is shown as text, on the screen only, and keeps to this PC.

use std::sync::{MutexGuard, PoisonError};

use serde_json::{Value, json};

use super::files::code_span;
use super::{Done, Outcome, Pending, Platform, Run, count};
use crate::clipboard::rules::{self, CopyRefusal};
use crate::clipboard::{Clipboard, Entry, Failure, Listing};

pub(super) fn book<'a>(run: &Run<'a>) -> MutexGuard<'a, Clipboard> {
    run.clipboard.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A card and its title said; what it says of the clipboard keeps to this PC.
pub(super) fn told(
    run: &Run,
    tone: &str,
    icon: &str,
    title: &str,
    detail: Option<&str>,
) -> Outcome {
    let speech = if title.ends_with(['.', '?', '!']) {
        title.to_string()
    } else {
        format!("{title}.")
    };
    Outcome {
        cards: vec![run.status(tone, icon, title, detail)],
        speech: Some(speech),
        keeps_here: true,
        ..Outcome::default()
    }
}

/// Why a copy is not taken to be rewritten or pasted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unread {
    Unreadable,
    Excluded,
    UnknownSource,
    PasswordProgram,
    ReadFailed,
    Changed,
    Blank,
    Secret,
    HistoryOff,
    Private,
    Stale,
    NoItem,
}

impl Unread {
    /// The title and the sentence of its card.
    pub(super) fn words(self) -> (&'static str, Option<&'static str>) {
        const LEFT: &str = "That copy is left alone";
        const HISTORY: &str = "Show your clipboard history again.";
        let (title, detail) = match self {
            Self::Unreadable => (
                "I could not look at the clipboard",
                "Ask again in a moment.",
            ),
            Self::Excluded => (LEFT, "The program that made it marked it as private."),
            Self::UnknownSource => (
                "I cannot tell where that was copied from",
                "Copy it again and ask right away.",
            ),
            Self::PasswordProgram => (LEFT, "It was copied from a password manager."),
            Self::ReadFailed => ("Another program had the clipboard open", "Ask again."),
            Self::Changed => ("The clipboard changed", "Ask again."),
            Self::Blank => return ("There is no text on the clipboard", None),
            Self::Secret => (LEFT, "It looks like a password, a key or a card number."),
            Self::HistoryOff => (
                "There are no numbered items",
                "Turn the clipboard history on in Settings > Tools.",
            ),
            Self::Private => (
                "The clipboard history is not shown",
                "A private session is on.",
            ),
            Self::Stale => ("Which item?", HISTORY),
            Self::NoItem => ("That item is not there any more", HISTORY),
        };
        (title, Some(detail))
    }
}

/// The copy on the clipboard now, read once (`readCurrentCopy`): only one that may be read, and only when the clipboard
/// did not change while it was looked at. Its text, and the clipboard's number then.
pub(super) fn current_copy(platform: &dyn Platform) -> Result<(String, u32), Unread> {
    let sequence = platform.clipboard_sequence().ok_or(Unread::Unreadable)?;
    let source = platform.clipboard_source();
    rules::check_copy_source(&source, std::process::id()).map_err(|why| match why {
        CopyRefusal::Unreadable => Unread::Unreadable,
        CopyRefusal::Excluded => Unread::Excluded,
        CopyRefusal::UnknownSource => Unread::UnknownSource,
        CopyRefusal::PasswordProgram => Unread::PasswordProgram,
    })?;
    let text = platform.clipboard_text().map_err(|_| Unread::ReadFailed)?;
    if platform.clipboard_sequence() != Some(sequence) {
        return Err(Unread::Changed);
    }
    Ok((text.unwrap_or_default(), sequence))
}

/// The text of the item that a number of the list names.
pub(super) fn item_copy(number: u64, run: &Run) -> Result<String, Unread> {
    let mut clipboard = book(run);
    if !clipboard.status().enabled {
        return Err(Unread::HistoryOff);
    }
    if clipboard.is_private() {
        return Err(Unread::Private);
    }
    clipboard
        .find(number, run.platform, run.context.now)
        .map(|found| found.text)
        .map_err(|why| match why {
            Failure::Stale => Unread::Stale,
            _ => Unread::NoItem,
        })
}

pub(super) fn history(slots: &Value, run: &Run) -> Outcome {
    let action = slots["action"].as_str().unwrap_or_default();
    // The notch keeps a history of its own. It answers while this one is off, and "clear" where this one has nothing
    // to forget; where both keep something, the yes forgets both.
    let notch = match action {
        "clear" => !something_to_forget(run),
        // Only the notch keeps what it cleared, for a while.
        "restore" => true,
        _ => run.tools["clipboardHistory"] != true,
    };
    if notch && let Some(outcome) = super::notch_clipboard::history(slots, run) {
        return outcome;
    }
    if action == "clear" {
        return clear(run);
    }
    if action == "restore" {
        return super::notch_clipboard::nothing_to_restore(run);
    }
    if run.tools["clipboardHistory"] != true {
        return off(run);
    }
    if book(run).is_private() {
        let detail = "A private session is on, so nothing is kept or shown.";
        return told(
            run,
            "neutral",
            "lock",
            "The clipboard history is paused",
            Some(detail),
        );
    }
    let number = slots["number"].as_u64().unwrap_or_default();
    match action {
        "list" => list(slots["query"].as_str().unwrap_or_default(), run),
        "recopy" => recopy(number, run),
        "pin" | "unpin" => pin(number, action == "pin", run),
        "delete" => delete(number, run),
        _ => run.crashed(),
    }
}

fn off(run: &Run) -> Outcome {
    let detail = "Turn it on in Settings > Tools.";
    told(
        run,
        "neutral",
        "settings",
        "The clipboard history is off",
        Some(detail),
    )
}

/// How long ago, as a person says it.
fn age(at: i64, now: i64) -> String {
    let minutes = (now - at).max(0) / 60_000;
    if minutes == 0 {
        "just now".to_string()
    } else if minutes < 60 {
        format!("{minutes} min ago")
    } else if minutes < 24 * 60 {
        format!("{} h ago", minutes / 60)
    } else {
        format!("{} ago", count((minutes / (24 * 60)) as u64, "day"))
    }
}

fn kind_words(kind: &str) -> &str {
    match kind {
        "url" => "link",
        "email" => "e-mail address",
        other => other,
    }
}

/// One item as two lines of the list: its text in a code span, never as markdown, and what is known of it.
fn row(entry: &Entry, now: i64) -> String {
    let mut facts = vec![
        kind_words(entry.kind).to_string(),
        entry
            .app
            .clone()
            .unwrap_or_else(|| "unknown program".to_string()),
        age(entry.at, now),
        count(entry.chars as u64, "character"),
    ];
    if entry.pinned {
        facts.push("pinned".to_string());
    }
    // Two spaces end the line without ending the item.
    format!(
        "{}. {}  \n   {}",
        entry.number,
        code_span(&entry.preview),
        facts.join(" \u{b7} ")
    )
}

fn list(query: &str, run: &Run) -> Outcome {
    if run.ticket.ended() {
        return Outcome::default();
    }
    let now = run.context.now;
    let Listing {
        entries,
        matches,
        total,
    } = book(run).list(query, run.platform, now);
    let searching = !query.trim().is_empty();
    let icon = if searching { "search" } else { "copy" };
    if entries.is_empty() {
        let (title, detail) = if searching {
            let detail = format!("I looked through {}.", count(total as u64, "item"));
            ("Nothing in the history holds those words", detail)
        } else {
            let detail = "What you copy from now on is kept here for a day.";
            ("Nothing has been copied yet", detail.to_string())
        };
        return Outcome {
            cards: vec![run.status("neutral", icon, title, Some(&detail))],
            speech: Some("There is nothing in your clipboard history.".to_string()),
            keeps_here: true,
            ..Outcome::default()
        };
    }
    let rows: Vec<String> = entries.iter().map(|entry| row(entry, now)).collect();
    let actions: Vec<Value> = [
        ("Copy 1", "copy clipboard item 1"),
        ("Pin 1", "pin clipboard item 1"),
        ("Delete 1", "delete clipboard item 1"),
        ("Clear the history", "clear my clipboard history"),
    ]
    .iter()
    .map(|(label, text)| json!({ "type": "command", "label": label, "text": text }))
    .collect();
    let shown = count(entries.len() as u64, "item");
    let list = run.card(
        "text",
        json!({ "markdown": rows.join("\n"), "announce": format!("Clipboard history, {shown}."),
            "sensitive": true, "actions": actions }),
    );
    let title = match (searching, matches) {
        (false, _) => "Your clipboard history".to_string(),
        (true, 1) => "1 copy holds those words".to_string(),
        (true, _) => format!("{matches} copies hold those words"),
    };
    let order = if entries.iter().any(|entry| entry.pinned) {
        "pinned first, then the newest"
    } else {
        "newest first"
    };
    let more = if matches > entries.len() {
        format!(" Showing the first {}.", entries.len())
    } else {
        String::new()
    };
    let counted = count(if searching { matches } else { total } as u64, "item");
    let detail = format!("{counted}, {order}.{more}");
    let speech = match entries.len() {
        1 => "One clipboard item is on the screen.".to_string(),
        many => format!("{many} clipboard items are on the screen."),
    };
    Outcome {
        cards: vec![run.status("success", icon, &title, Some(&detail)), list],
        speech: Some(speech),
        keeps_here: true,
        ..Outcome::default()
    }
}

/// What a change says of its item: the number, the kind and how long it is, never a word of it.
fn about(entry: &Entry) -> String {
    let from = entry
        .app
        .as_ref()
        .map_or_else(String::new, |app| format!(", from {app}"));
    format!(
        "Item {}: {}, {}{from}.",
        entry.number,
        kind_words(entry.kind),
        count(entry.chars as u64, "character")
    )
}

fn changed(run: &Run, icon: &str, title: &str, detail: &str, said: &str) -> Outcome {
    let card = run.status("success", icon, title, Some(detail));
    Outcome {
        keeps_here: true,
        ..run.reply(card, said, 2500)
    }
}

fn failed(failure: Failure, run: &Run) -> Outcome {
    let (tone, icon, title, detail) = match failure {
        Failure::Stale => (
            "neutral",
            "info",
            "I have no list to take that number from",
            "Say \"clipboard history\" first.",
        ),
        Failure::NotFound => (
            "neutral",
            "info",
            "That item is not there",
            "Say \"clipboard history\" to see what is kept.",
        ),
        Failure::TooManyPinned => (
            "warning",
            "warning",
            "Five items are pinned already",
            "Unpin one first.",
        ),
    };
    let mut outcome = told(run, tone, icon, title, Some(detail));
    if failure == Failure::Stale
        && let Some(card) = outcome.cards.first_mut()
    {
        card["actions"] = json!([{ "type": "command", "label": "Show the history",
            "text": "show my clipboard history" }]);
    }
    outcome
}

fn recopy(number: u64, run: &Run) -> Outcome {
    let now = run.context.now;
    let found = book(run).find(number, run.platform, now);
    let found = match found {
        Ok(found) => found,
        Err(why) => return failed(why, run),
    };
    // Esc or read-only mode may have come while it waited for the history.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if !run.platform.copy_text(&found.text) {
        return run.refused_now().unwrap_or_else(|| {
            let detail = "Another program may have it open.";
            told(
                run,
                "error",
                "error",
                "I could not put it on the clipboard",
                Some(detail),
            )
        });
    }
    book(run).bring_forward(&found, run.platform, now);
    changed(
        run,
        "copy",
        "Copied to the clipboard",
        &about(&found.entry),
        "Copied.",
    )
}

fn pin(number: u64, pinned: bool, run: &Run) -> Outcome {
    let mut clipboard = book(run);
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let entry = clipboard.pin(number, pinned, run.platform, run.context.now);
    drop(clipboard);
    match entry {
        Err(why) => failed(why, run),
        Ok(entry) if pinned => {
            let detail = format!("{} Pinned items are kept for a week.", about(&entry));
            changed(run, "check", "Pinned", &detail, "Pinned.")
        }
        Ok(entry) => changed(run, "check", "Unpinned", &about(&entry), "Unpinned."),
    }
}

/// Deleting what Beekeeper kept is allowed in read-only mode; Esc still ends it.
fn delete(number: u64, run: &Run) -> Outcome {
    let mut clipboard = book(run);
    if run.ticket.ended() {
        return Outcome::default();
    }
    let removed = clipboard.remove(number, run.platform, run.context.now);
    let keeping = clipboard.status().keep_on_disk;
    drop(clipboard);
    match removed {
        Err(why) => failed(why, run),
        Ok((entry, true)) => changed(
            run,
            "trash",
            "Deleted from the history",
            &about(&entry),
            "Deleted.",
        ),
        Ok((entry, false)) => {
            let left = if keeping {
                "It may be back after a restart; clearing the history removes the file."
            } else {
                "An old file still holds it; clearing the history tries to remove it."
            };
            let detail = format!("{} {left}", about(&entry));
            let title = "Deleted from the list, but not from the disk";
            Outcome {
                cards: vec![run.status("warning", "warning", title, Some(&detail))],
                speech: Some("Deleted, but the file on the disk could not be updated.".into()),
                keeps_here: true,
                ..Outcome::default()
            }
        }
    }
}

/// An empty list is not an empty disk.
fn something_to_forget(run: &Run) -> bool {
    let status = book(run).status();
    status.count > 0 || status.disk_problem || status.save_problem
}

/// What was kept is forgotten for good, so it is asked first.
fn clear(run: &Run) -> Outcome {
    let status = book(run).status();
    if !something_to_forget(run) {
        let mut outcome = if status.enabled {
            told(
                run,
                "neutral",
                "check",
                "The history is empty already",
                None,
            )
        } else {
            off(run)
        };
        outcome.speech = Some("There is nothing to clear.".to_string());
        return outcome;
    }
    let title = if status.count == 0 {
        "Clear what is kept on the disk?".to_string()
    } else {
        format!("Clear {}?", count(status.count as u64, "copied item"))
    };
    let mut outcome = run.ask_first(
        Pending::ClearClipboard,
        "clipboard-history",
        &title,
        Some("This can't be undone."),
        "Clear the history",
        title.clone(),
    );
    if let Some(card) = outcome.cards.first_mut() {
        card["danger"] = json!(false);
    }
    outcome.keeps_here = true;
    outcome
}

/// The yes to that question. Read-only mode does not hold back forgetting; Esc does.
pub(super) fn clear_asked(run: &Run) -> Done {
    let mut clipboard = book(run);
    if run.ticket.ended() {
        return Done::Stopped;
    }
    let (cleared, gone) = clipboard.clear(run.platform);
    drop(clipboard);
    if let Some(notch) = run.platform.clipboard_history() {
        notch.clear();
    }
    let card = if !gone {
        let detail = "Another program may have it open; clear again to retry.";
        run.status(
            "warning",
            "warning",
            "Cleared, but a file is still there",
            Some(detail),
        )
    } else if cleared == 0 {
        run.status("success", "check", "The history was empty", None)
    } else {
        let detail = format!("{} forgotten.", count(cleared as u64, "item"));
        run.status(
            "success",
            "check",
            "The clipboard history is cleared",
            Some(&detail),
        )
    };
    Done::Executed(Some(card))
}
