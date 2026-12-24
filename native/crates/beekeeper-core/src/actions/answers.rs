//! "Repeat that" and "copy that": the last answer, said again or put on the clipboard (`repeat.ts`, `copyThat.ts`), and
//! "what can you do" (`settings-and-help.ts`).

use serde_json::{Value, json};

use super::notes::snippet;
use super::{Outcome, Run};
use crate::commands::gallery;

/// The most of an answer that is said again.
const MAX_SPOKEN_CHARS: usize = 3000;
const PREVIEW_CHARS: usize = 100;

/// Commands that are read but not run yet: help leaves them out, and settings-and-help, which opens what is not here.
const NOT_LISTED: [&str; 20] = [
    "arrange-windows",
    "briefing",
    "circle-to-search",
    "clipboard-history",
    "clipboard-writing",
    "find-duplicates",
    "focus",
    "found-file",
    "organize-files",
    "paste-into",
    "rename-files",
    "routines",
    "search-everything",
    "search-files",
    "settings-and-help",
    "suggest-organization",
    "summarize-document",
    "task-status",
    "undo-file-changes",
    "workspace",
];

/// The settings and the dashboard are not here yet; help shows what the app does.
pub(super) fn help(slots: &Value, run: &Run) -> Outcome {
    if slots["action"] != "help" {
        return run.not_in_this_version();
    }
    let groups = gallery(|id| !NOT_LISTED.contains(&id));
    Outcome {
        cards: vec![run.card("gallery", json!({ "groups": groups }))],
        speech: Some("Here's what I can do.".to_string()),
        pin: true,
        ..Outcome::default()
    }
}

pub(super) fn repeat(run: &Run) -> Outcome {
    let said: String = run
        .last_answer
        .as_deref()
        .unwrap_or_default()
        .chars()
        .take(MAX_SPOKEN_CHARS)
        .collect();
    if said.trim().is_empty() {
        return Outcome {
            cards: vec![run.status(
                "neutral",
                "info",
                "Nothing to repeat yet",
                Some("Ask me something first."),
            )],
            speech: Some("I haven't said anything yet.".into()),
            ..Outcome::default()
        };
    }
    // The page cleans what it says of its markup.
    Outcome {
        cards: vec![run.status("neutral", "volume", "Saying that again", None)],
        speech: Some(said),
        ..Outcome::default()
    }
}

pub(super) fn copy_that(run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let Some(answer) = run.last_answer.as_deref().filter(|a| !a.trim().is_empty()) else {
        let card = run.status(
            "neutral",
            "copy",
            "Nothing to copy yet",
            Some("Ask me something first, then say \"copy that\"."),
        );
        return run.reply(card, "There is nothing to copy yet.", 2500);
    };
    if !run.platform.copy_text(answer) {
        let card = run.status(
            "error",
            "error",
            "I couldn't copy that",
            Some("The clipboard is not available right now. Try again in a moment."),
        );
        return run.reply(card, "I couldn't copy that.", 4000);
    }
    let mut card = run.status(
        "success",
        "copy",
        "Copied to clipboard",
        Some(&snippet(answer, PREVIEW_CHARS)),
    );
    // The history keeps no word of what was copied.
    card["summary"] = json!("Copied the last answer");
    run.reply(card, "Copied to clipboard", 1200)
}
