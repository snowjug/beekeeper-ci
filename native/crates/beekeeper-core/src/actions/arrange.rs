//! Arranging windows (`commands/tools/arrangeWindows.ts`), while it is on in Settings > Tools: snap, maximize,
//! minimize, move to another monitor, tile, and put back.

use serde_json::{Value, json};

use super::{Outcome, Run, control};
use crate::arrange::{self, Arranged, Desktop, Failure, State, Window};
use crate::processes::RunningProcess;

/// How long the bar stays after windows were moved or put back.
const AUTO_CLOSE_MS: u32 = 3000;
/// The most windows that "all" takes.
const MOST: usize = 40;

pub(super) fn arrange(slots: &Value, run: &Run) -> Outcome {
    // "show desktop" is done as a key of the keyboard is, whatever Settings > Tools says, and can be put back.
    let everywhere = slots["action"] == "desktop";
    // Putting back moves only what is still kept, and what was kept before a switch-off is forgotten with it.
    if !run.arrange_on && !everywhere && slots["action"] != "undo" {
        return switched_off(run);
    }
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if slots["action"] == "undo" {
        return match run.platform.undo_arrange() {
            Ok(0) => said(run, "neutral", "There is no arrangement to put back"),
            Ok(_) => done(run, "Put back".to_string(), false),
            Err(error) => run.failure("put the windows back", &error),
        };
    }
    let all = json!({ "operation": { "kind": "state", "state": "minimize" }, "subject": { "kind": "everything" } });
    let request = if everywhere { &all } else { &slots["request"] };
    let desktop = match run.platform.desktop() {
        Ok(desktop) => desktop,
        Err(error) => return run.failure("arrange windows", &error),
    };
    let (windows, missing) = subject(&request["subject"], &desktop);
    if everywhere && windows.is_empty() {
        return said(run, "neutral", "The desktop is already showing");
    }
    if windows.is_empty() && request["subject"]["kind"] == "this" {
        return said(run, "warning", "I do not know which window you mean");
    }
    if windows.is_empty() && !missing.is_empty() {
        let title = format!("I found no window of {}", listed(&missing));
        return said(run, "warning", &title);
    }
    let operation = &request["operation"];
    let moves = match arrange::plan(operation, &windows, &desktop.monitors) {
        Ok(moves) if moves.is_empty() => {
            return noting(said(run, "neutral", "Already there"), &missing);
        }
        Ok(moves) => moves,
        Err(failure) => return noting(said(run, "warning", why(failure)), &missing),
    };
    // Looking took a moment.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    // Switched off meanwhile: a record made now would outlive the switch.
    if !everywhere && !(run.switch_on)("windows") {
        return switched_off(run);
    }
    let what = match operation["kind"].as_str() {
        Some("snap") => "Snapped",
        Some("monitor") => "Moved",
        Some("tile") => "Tiled",
        _ => match operation["state"].as_str() {
            Some("maximize") => "Maximized",
            Some("minimize") => "Minimized",
            _ => "Restored",
        },
    };
    let title = match windows.as_slice() {
        _ if everywhere => "Showing the desktop".to_string(),
        [one] => format!("{what} {}", one.app),
        _ => format!("{what} {} windows", moves.len()),
    };
    let outcome = match run.platform.arrange_windows(&moves) {
        Ok(Arranged { fit: 0, changed: 0 }) => {
            said(run, "warning", "Windows did not let me move it")
        }
        Ok(Arranged { fit, changed }) if fit < moves.len() => {
            partly(run, fit, moves.len(), changed > 0)
        }
        Ok(_) => done(run, title, true),
        Err(error) => return run.failure("arrange windows", &error),
    };
    noting(outcome, &missing)
}

fn switched_off(run: &Run) -> Outcome {
    let card = run.status(
        "warning",
        "app",
        "Arranging windows is off",
        Some("Turn it on in Settings > Tools to move and size windows by voice."),
    );
    Outcome {
        cards: vec![card],
        speech: Some("Arranging windows is off.".to_string()),
        ..Outcome::default()
    }
}

/// The names of programs, as a sentence says them.
fn listed(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
        [] => String::new(),
    }
}

/// Says which of the named programs had no window.
fn noting(mut outcome: Outcome, missing: &[String]) -> Outcome {
    if missing.is_empty() {
        return outcome;
    }
    let names = listed(missing);
    if let Some(card) = outcome.cards.first_mut() {
        let note = format!("There is no window of {names} to arrange.");
        let detail = match card["detail"].as_str() {
            Some(detail) => format!("{detail} {note}"),
            None => note,
        };
        card["tone"] = "warning".into();
        card["detail"] = detail.into();
    }
    let said = outcome.speech.take().unwrap_or_default();
    outcome.speech = Some(format!("{said} I found no window of {names}."));
    outcome.pin = true;
    outcome.auto_close_ms = None;
    outcome
}

/// The windows that the request is about, the one on top first, and the named programs that have none.
fn subject(subject: &Value, desktop: &Desktop) -> (Vec<Window>, Vec<String>) {
    let mut missing = Vec::new();
    let windows = windows_of(subject, desktop, &mut missing);
    (windows, missing)
}

fn windows_of(subject: &Value, desktop: &Desktop, missing: &mut Vec<String>) -> Vec<Window> {
    let noted = desktop
        .windows
        .iter()
        .find(|window| Some(window.id) == desktop.noted);
    match subject["kind"].as_str() {
        // The window on top of each program named.
        Some("apps") => {
            let running: Vec<RunningProcess> = desktop
                .windows
                .iter()
                .map(|window| RunningProcess {
                    pid: window.pid,
                    name: window.app.clone(),
                    title: String::new(),
                })
                .collect();
            let mut chosen: Vec<Window> = Vec::new();
            for name in subject["names"].as_array().into_iter().flatten() {
                let Some(name) = name.as_str() else {
                    continue;
                };
                let next = control::target(name, &running).and_then(|found| {
                    desktop.windows.iter().find(|window| {
                        window.app == found.name && !chosen.iter().any(|c| c.id == window.id)
                    })
                });
                match next {
                    Some(window) => chosen.push(window.clone()),
                    None => missing.push(name.to_string()),
                }
            }
            chosen
        }
        // Those on the monitor of the window in front.
        Some("all") => {
            let shown = |window: &&Window| window.state != State::Minimized;
            let front = noted.or_else(|| desktop.windows.iter().find(shown));
            let home = front
                .filter(|_| !desktop.monitors.is_empty())
                .map(|window| arrange::monitor_of(window.frame, &desktop.monitors));
            desktop
                .windows
                .iter()
                .filter(shown)
                .filter(|window| {
                    home.is_none_or(|home| {
                        arrange::monitor_of(window.frame, &desktop.monitors) == home
                    })
                })
                .take(MOST)
                .cloned()
                .collect()
        }
        // Every window that shows, on every monitor ("show desktop").
        Some("everything") => desktop
            .windows
            .iter()
            .filter(|window| window.state != State::Minimized)
            .cloned()
            .collect(),
        _ => noted.cloned().into_iter().collect(),
    }
}

fn why(failure: Failure) -> &'static str {
    match failure {
        Failure::NoWindows => "There is no window to arrange",
        Failure::NoMonitor => "I could not tell where your monitors are",
        Failure::TooMany => "That is more windows than fit one layout",
        Failure::OneMonitor => "You have only one monitor",
        Failure::NoMonitorThatWay => "There is no monitor that way",
    }
}

fn said(run: &Run, tone: &str, title: &str) -> Outcome {
    let card = run.status(tone, "app", title, None);
    Outcome {
        cards: vec![card],
        speech: Some(format!("{title}.")),
        ..Outcome::default()
    }
}

fn done(run: &Run, title: String, undo: bool) -> Outcome {
    let mut fields = json!({ "tone": "success", "icon": "app", "title": title });
    if undo {
        fields["actions"] = put_back();
    }
    let card = run.card("status", fields);
    run.reply(card, "Done.", AUTO_CLOSE_MS)
}

/// Some windows did not go where they were sent: an administrator's program refuses, and a window can hold to a size.
fn partly(run: &Run, fit: usize, asked: usize, undo: bool) -> Outcome {
    let title = if fit == 0 {
        "I could not put it where you asked".to_string()
    } else {
        format!("Moved {fit} of {asked} windows")
    };
    let mut fields = json!({
        "tone": "warning",
        "icon": "app",
        "title": title,
        "detail": "A program run as administrator can't be moved, and some keep a size of their own.",
    });
    if undo {
        fields["actions"] = put_back();
    }
    let card = run.card("status", fields);
    Outcome {
        cards: vec![card],
        speech: Some("I could not move all of them.".to_string()),
        pin: true,
        ..Outcome::default()
    }
}

fn put_back() -> Value {
    json!([{ "type": "command", "label": "Put them back", "text": "put my windows back" }])
}
