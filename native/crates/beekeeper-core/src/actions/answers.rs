//! "Repeat that" and "copy that": the last answer, said again or put on the clipboard (`repeat.ts`, `copyThat.ts`), and
//! "what can you do" (`settings-and-help.ts`).

use serde_json::{Value, json};

use super::notes::snippet;
use super::{Outcome, Run};
use crate::commands::gallery;

/// The most of an answer that is said again.
const MAX_SPOKEN_CHARS: usize = 3000;
const PREVIEW_CHARS: usize = 100;

/// What help leaves out: commands that are read but not run yet, settings-and-help, whose dashboard is not here, and
/// task-status, as no task runs here.
const NOT_LISTED: [&str; 13] = [
    "clipboard-history",
    "clipboard-writing",
    "find-duplicates",
    "organize-files",
    "paste-into",
    "rename-files",
    "search-everything",
    "settings-and-help",
    "suggest-organization",
    "summarize-document",
    "task-status",
    "undo-file-changes",
    "workspace",
];

/// "open settings" opens the app's settings window; the dashboard is not here yet, and help shows what the app does.
pub(super) fn help(slots: &Value, run: &Run) -> Outcome {
    match slots["action"].as_str() {
        // Stopped, or overtaken by a newer request: nothing opens.
        Some("settings") if run.ticket.ended() => Outcome::default(),
        Some("settings") if run.platform.open_app_settings(run.ticket.clone()) => Outcome {
            cards: vec![run.status("neutral", "settings", "Opening settings", None)],
            speech: Some("Opening settings.".to_string()),
            auto_close_ms: Some(1200),
            ..Outcome::default()
        },
        Some("help") => {
            // The clipboard history only where the app keeps one.
            let kept = run.platform.clipboard_history().is_some();
            let groups =
                gallery(|id| !NOT_LISTED.contains(&id) || (kept && id == "clipboard-history"));
            Outcome {
                cards: vec![run.card("gallery", json!({ "groups": groups }))],
                speech: Some("Here's what I can do.".to_string()),
                pin: true,
                ..Outcome::default()
            }
        }
        _ => run.not_in_this_version(),
    }
}

/// "What are you doing?" (`taskStatus.ts`): the Rust app runs no tasks of its own yet, so nothing is.
pub(super) fn task_status(run: &Run) -> Outcome {
    const WORDS: &str = "Nothing is running.";
    Outcome {
        cards: vec![run.status("neutral", "info", WORDS, None)],
        speech: Some(WORDS.to_string()),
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
