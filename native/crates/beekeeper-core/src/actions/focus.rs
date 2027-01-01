//! Focus mode by the words of the user (`commands/tools/focus.ts`): start, extend, ask what is left and end. Starting
//! is immediate, and "end focus" is the way back at any time.

use serde_json::{Value, json};

use super::scheduled::at_phrase;
use super::{Outcome, Run, lock, panel};
use crate::focus::{DEFAULT_MS, Keeping, Refusal, View, held_words, left_words};

const CLOSE_AFTER_MS: u32 = 6_000;
/// A program's name as much as a card shows of it.
const MOST_NAME: usize = 80;

fn on(run: &Run) -> bool {
    run.tools["focus"] == true
}

/// The programs that Settings > Tools names.
fn apps(run: &Run) -> Vec<String> {
    run.tools["focusApps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

fn end_button() -> Value {
    json!([{ "type": "command", "label": "End focus", "text": "end focus" }])
}

fn card(run: &Run, tone: &str, icon: &str, title: &str, fields: Value) -> Value {
    let mut card = json!({ "tone": tone, "icon": icon, "title": title });
    if let (Value::Object(card), Value::Object(fields)) = (&mut card, fields) {
        card.extend(fields);
    }
    run.card("status", card)
}

fn said(card: Value, speech: impl Into<String>) -> Outcome {
    Outcome {
        cards: vec![card],
        speech: Some(speech.into()),
        ..Outcome::default()
    }
}

fn shown(card: Value) -> Outcome {
    Outcome {
        cards: vec![card],
        ..Outcome::default()
    }
}

/// "`slack` and `Discord`": the user's own names, shown as text and never as markup.
fn names(apps: &[String]) -> String {
    let names: Vec<String> = apps
        .iter()
        .map(|app| {
            let plain: String = app
                .chars()
                .filter(|c| *c != '`' && !c.is_control())
                .take(MOST_NAME)
                .collect();
            format!("`{plain}`")
        })
        .collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

fn keeping_words(view: &View) -> String {
    match view.keeping {
        Keeping::Keeping => format!(
            "{} {} kept minimized: bring a window back yourself and it is left alone.",
            names(&view.apps),
            if view.apps.len() == 1 { "is" } else { "are" }
        ),
        Keeping::WindowsOff => "Arranging windows is off, so no program is kept minimized (turn on \"Arrange my windows\" in Settings > Tools).".to_string(),
        Keeping::CannotLook => "The windows cannot be looked at now, so no program is kept minimized for the moment.".to_string(),
        Keeping::Stopped => "Keeping windows out of the way was stopped. Say \"focus for 25 minutes\" to begin again.".to_string(),
        Keeping::None => "Name the programs to keep minimized in Settings > Tools > Focus.".to_string(),
    }
}

fn refusal(run: &Run) -> Outcome {
    let detail = "Turn on \"Focus mode\" in Settings > Tools > Focus. It holds Beekeeper's own notices that arrive by themselves, and keeps the windows of programs that you name minimized, for a time that you say.";
    shown(card(
        run,
        "neutral",
        "settings",
        "Focus mode is off",
        json!({ "detail": detail }),
    ))
}

fn not_on(run: &Run, do_not_disturb: bool) -> Value {
    let detail = if do_not_disturb {
        "Beekeeper does not change the Do Not Disturb of Windows: it is in Settings > System > Notifications. Say \"focus for 25 minutes\" to begin focus mode, which holds Beekeeper's own notices."
    } else {
        "Say \"focus for 25 minutes\" to begin one."
    };
    card(
        run,
        "neutral",
        "moon",
        "Focus is not on",
        json!({ "detail": detail }),
    )
}

/// "Do not disturb" where it cannot be switched from here: why, and focus mode instead.
fn do_not_disturb(duration: Option<i64>, run: &Run) -> Outcome {
    const TITLE: &str = "I cannot switch on Do Not Disturb in Windows";
    let length = duration
        .filter(|&ms| (crate::focus::MIN_MS..=crate::focus::MAX_MS).contains(&ms))
        .unwrap_or(DEFAULT_MS);
    let why = if !on(run) {
        " Turn on \"Focus mode\" in Settings > Tools > Focus to use it."
    } else if (run.read_only)() {
        " Read-only mode is on, so it cannot begin now."
    } else {
        ""
    };
    let detail = format!(
        "Windows keeps it in Settings > System > Notifications, and no program can switch it on for you. Focus mode holds Beekeeper's own notices and keeps the programs that you named minimized, for a time that you say. It does not stop the notices of other programs.{why}"
    );
    let mut fields = json!({ "detail": detail, "summary": TITLE });
    if why.is_empty() {
        let minutes = (length + 59_999) / 60_000;
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        fields["actions"] = json!([{
            "type": "command",
            "label": format!("Start focus for {}", left_words(length)),
            "text": format!("focus for {minutes} {unit}"),
        }]);
    }
    said(
        card(run, "neutral", "moon", TITLE, fields),
        "I cannot switch on Do Not Disturb, but focus mode can hold my notices.",
    )
}

fn start(duration: Option<i64>, run: &Run) -> Outcome {
    if !on(run) {
        return refusal(run);
    }
    let apps = apps(run);
    let mut focus = lock(run.focus);
    // Stop or read-only mode may have come while focus was waited for.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let started = focus.start(run.context.now, duration, apps, run.arrange_on);
    drop(focus);
    let (view, restarted) = match started {
        Ok(started) => started,
        Err(why) => {
            let title = if why == Refusal::Short {
                "Focus lasts a minute at the least"
            } else {
                "Focus lasts eight hours at the most"
            };
            let detail =
                "Say how long, for example \"focus for 25 minutes\" or \"focus for an hour\".";
            return shown(card(
                run,
                "warning",
                "warning",
                title,
                json!({ "detail": detail }),
            ));
        }
    };
    let length = left_words(view.ends_at - view.started_at);
    let title = if restarted {
        format!("Focus started again for {length}")
    } else {
        format!("Focus is on for {length}")
    };
    let detail = format!(
        "Beekeeper's own notices that arrive by themselves are held back. Windows' Do Not Disturb is not switched on: it is in Settings > System > Notifications. {} Say \"end focus\" to stop.",
        keeping_words(&view)
    );
    // The history keeps the title: the programs that were named are not among its words.
    let fields = json!({ "detail": detail, "actions": end_button(), "summary": title });
    let card = card(run, "success", "moon", &title, fields);
    Outcome {
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..said(card, format!("Focus is on for {length}."))
    }
}

fn end(slots: &Value, run: &Run) -> Outcome {
    let ended = lock(run.focus).end(run.context.now, crate::focus::Reason::User);
    let Some(ended) = ended else {
        return said(
            not_on(run, slots["doNotDisturb"] == true),
            "Focus is not on.",
        );
    };
    let title = if ended.ran_ms < 30_000 {
        "Focus ended".to_string()
    } else {
        format!("Focus ended after {}", left_words(ended.ran_ms))
    };
    let detail = held_words(ended.held);
    let card = card(run, "neutral", "check", &title, json!({ "detail": detail }));
    said(card, "Focus ended.")
}

fn status(run: &Run) -> Outcome {
    let view = lock(run.focus).view();
    let Some(view) = view else {
        return said(not_on(run, false), "Focus is not on.");
    };
    let left = left_words(view.ends_at - run.context.now);
    let mut detail = format!("It ends {}.", at_phrase(view.ends_at as f64, run));
    if view.keeping == Keeping::Stopped {
        detail = format!("{detail} {}", keeping_words(&view));
    }
    let fields = json!({ "detail": detail, "actions": end_button() });
    let card = card(
        run,
        "neutral",
        "moon",
        &format!("{left} of focus left"),
        fields,
    );
    said(card, format!("{left} of focus left."))
}

fn extend(extra: i64, run: &Run) -> Outcome {
    if !on(run) {
        return refusal(run);
    }
    let mut focus = lock(run.focus);
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let extended = focus.extend(run.context.now, extra);
    drop(focus);
    let view = match extended {
        Ok(view) => view,
        Err(why) => {
            let (tone, icon, title, detail) = match why {
                Refusal::NotOn => (
                    "neutral",
                    "moon",
                    "Focus is not on",
                    "There is nothing to extend. Say \"focus for 25 minutes\" to begin one.",
                ),
                Refusal::Short => (
                    "warning",
                    "warning",
                    "Focus is extended by a minute at the least",
                    "Say how long, for example \"extend focus by 10 minutes\".",
                ),
                Refusal::Long => (
                    "warning",
                    "warning",
                    "That is too long",
                    "A focus is eight hours at the most, all of it together.",
                ),
            };
            return shown(card(run, tone, icon, title, json!({ "detail": detail })));
        }
    };
    let left = left_words(view.ends_at - run.context.now);
    let detail = format!("It ends {}.", at_phrase(view.ends_at as f64, run));
    let fields = json!({ "detail": detail, "actions": end_button() });
    let title = format!("Focus has {left} left");
    let card = card(run, "success", "moon", &title, fields);
    said(card, format!("Focus has {left} left."))
}

pub(super) fn focus(slots: &Value, run: &Run) -> Outcome {
    let duration = slots["durationMs"].as_f64().map(|ms| ms as i64);
    let dnd = slots["doNotDisturb"] == true;
    match slots["action"].as_str() {
        // Windows' own where it can be switched from here; else it is said why not, and focus mode offered.
        Some("start") if dnd => {
            panel::do_not_disturb(true, run).unwrap_or_else(|| do_not_disturb(duration, run))
        }
        Some("start") => start(duration, run),
        Some("end") if dnd => end_do_not_disturb(slots, run),
        Some("end") => end(slots, run),
        Some("extend") => extend(duration.unwrap_or(0), run),
        _ => status(run),
    }
}

/// "Turn off do not disturb": Windows' own where it can be switched, and focus mode, which holds Beekeeper's notices.
fn end_do_not_disturb(slots: &Value, run: &Run) -> Outcome {
    let Some(mut off) = panel::do_not_disturb(false, run) else {
        return end(slots, run);
    };
    let focusing = lock(run.focus).view().is_some();
    if focusing {
        let ended = end(slots, run);
        off.cards.extend(ended.cards);
        off.speech = [off.speech, ended.speech]
            .into_iter()
            .flatten()
            .reduce(|said, more| format!("{said} {more}"));
    }
    off
}
