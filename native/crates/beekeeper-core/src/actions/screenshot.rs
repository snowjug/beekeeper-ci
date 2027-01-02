//! `commands/system-control/screenshot.ts`: a picture of the screen under the pointer, saved in Pictures/Beekeeper.

use serde_json::{Value, json};

use super::{Outcome, Run};
use crate::cover;

/// "Circle to search": the overlay over the frozen screen, on which anything can be circled. "Copy text from screen"
/// copies what is circled at once.
pub(super) fn circle(slots: &Value, run: &Run) -> Outcome {
    if slots["text"] == true {
        if (run.read_only)() {
            return run.read_only_answer();
        }
        if !run.platform.open_circle_to_copy() {
            return run.not_in_this_version();
        }
        let detail = "Draw around the text to copy it.";
        return Outcome {
            cards: vec![run.status("neutral", "copy", "Copy text from screen", Some(detail))],
            close_now: true,
            ..Outcome::default()
        };
    }
    if !run.platform.open_circle() {
        return run.not_in_this_version();
    }
    let detail = "Circle, scribble or tap anything on your screen.";
    Outcome {
        cards: vec![run.status("neutral", "circle", "Circle to Search", Some(detail))],
        close_now: true,
        ..Outcome::default()
    }
}

pub(super) fn screenshot(slots: &Value, run: &Run) -> Outcome {
    if slots["part"] == true {
        // A picture of the whole screen would keep what is beside the part that was asked for.
        let title = "I can only take the whole screen";
        let card = run.card(
            "status",
            json!({
                "tone": "neutral",
                "icon": "screenshot",
                "title": title,
                "actions": [{ "type": "command", "label": "Whole screen", "text": "take a screenshot" }],
            }),
        );
        return Outcome {
            cards: vec![card],
            speech: Some(format!("{title}.")),
            ..Outcome::default()
        };
    }
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let taken = match run.cover_captures {
        Some(settings) => cover::take(settings, run.platform),
        None => run.platform.capture_screen(),
    };
    let picture = match taken {
        Ok(picture) => picture,
        Err(error) => return run.failure("take a screenshot", &error),
    };
    // Read-only mode may have been switched on, or the request stopped, while the screen was taken: nothing is written.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let taken = run.context.zone.local(run.context.now);
    let stem = format!("Screenshot {}", taken.format("%Y-%m-%d %H-%M-%S"));
    let path = match run.platform.save_picture(&stem, &picture.png) {
        Ok(path) => path,
        Err(error) => return run.failure("take a screenshot", &error),
    };
    // Stopped while it was written: nothing of it is kept, and what cannot be taken away is said.
    if run.ticket.ended() {
        return match run.platform.remove_picture(&path) {
            Ok(()) => Outcome::default(),
            Err(_) => {
                // The bar drops the answer of a stopped request, so it is said outside it too.
                run.platform.notify("A screenshot was left behind", &path);
                Outcome {
                    cards: vec![run.status(
                        "warning",
                        "screenshot",
                        "A screenshot was left behind",
                        Some(&path),
                    )],
                    ..Outcome::default()
                }
            }
        };
    }
    run.platform.preview_picture(&picture, &path);
    let card = run.card(
        "screenshot",
        json!({
            "path": path,
            "width": picture.width,
            "height": picture.height,
            "copyText": path,
            "actions": [
                { "type": "path", "label": "Open", "path": path, "mode": "open" },
                { "type": "path", "label": "Show in folder", "path": path, "mode": "reveal" },
            ],
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some("Screenshot saved.".into()),
        ..Outcome::default()
    }
}
