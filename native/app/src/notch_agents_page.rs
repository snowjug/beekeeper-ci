//! The AI agents of Settings > Notch (`notch:agents`, `notch:switchAgent`): which of them are on this PC and connected,
//! and connecting or disconnecting one. A hook is written only after a yes in a window of the system, and every change is
//! put on Guardian's record (`beekeeper_platform::notch::agents`).

use beekeeper_core::notch::agents::Tool;
use serde_json::{Value, json};
use tauri::AppHandle;

#[cfg(windows)]
use on_windows::{list, switch};

/// The page's channels, on a blocking thread; only the settings window may call them.
pub fn answer(app: &AppHandle, channel: &str, input: &Value) -> Result<Value, String> {
    let invalid = || format!("Invalid input for {channel}");
    match channel {
        "notch:agents" if input.is_null() => Ok(json!({ "agents": list(app) })),
        "notch:agents" => Err(invalid()),
        "notch:switchAgent" => {
            let (tool, on, answers) = wanted(input).ok_or_else(invalid)?;
            Ok(switch(app, tool, on, answers))
        }
        _ => Err(format!("Not in the Rust app yet: {channel}")),
    }
}

/// The agent, whether to connect it, and whether the notch may answer it.
fn wanted(input: &Value) -> Option<(Tool, bool, bool)> {
    Some((
        Tool::named(input["tool"].as_str()?)?,
        input["on"].as_bool()?,
        input["answers"].as_bool()?,
    ))
}

/// The notch, and so its agents, is of Windows alone.
#[cfg(not(windows))]
fn list(_: &AppHandle) -> Vec<Value> {
    Vec::new()
}

#[cfg(not(windows))]
fn switch(_: &AppHandle, _: Tool, _: bool, _: bool) -> Value {
    json!({ "ok": false, "message": "The notch is on Windows only.", "agents": [] })
}

#[cfg(windows)]
mod on_windows {
    use std::sync::Mutex;

    use beekeeper_core::notch::agents::Tool;
    use beekeeper_core::notch::agents::hooks::{Status, SwitchError};
    use beekeeper_platform::notch::agents;
    use serde_json::{Value, json};
    use tauri::{AppHandle, Manager};

    use crate::desk::Desk;
    use crate::guardian_page;
    use crate::shell::{self, Shell};

    fn agents_on(app: &AppHandle) -> bool {
        app.state::<Shell>().settings()["notch"]["agents"] == true
    }

    /// Each supported agent; none while AI agents are off, so that nothing of theirs is read then.
    pub(super) fn list(app: &AppHandle) -> Vec<Value> {
        if !agents_on(app) {
            return Vec::new();
        }
        Tool::ALL
            .into_iter()
            .map(|tool| {
                let (status, answers) = match agents::status(tool) {
                    Status::Missing => ("missing", false),
                    Status::Off => ("off", false),
                    Status::On { answers } => ("on", answers),
                    Status::Unreadable => ("unreadable", false),
                };
                json!({
                    "tool": tool.key(),
                    "name": tool.name(),
                    "status": status,
                    "answers": answers,
                    "canAnswer": tool.can_answer(),
                })
            })
            .collect()
    }

    pub(super) fn switch(app: &AppHandle, tool: Tool, on: bool, answers: bool) -> Value {
        // One window of the system at a time.
        static ASKING: Mutex<()> = Mutex::new(());
        let done = match ASKING.try_lock() {
            Ok(_asking) => change(app, tool, on, answers),
            Err(_) => Err("Answer the window that is already open.".to_string()),
        };
        match done {
            Ok(()) => json!({ "ok": true, "agents": list(app) }),
            Err(message) => json!({ "ok": false, "message": message, "agents": list(app) }),
        }
    }

    fn change(app: &AppHandle, tool: Tool, on: bool, answers: bool) -> Result<(), String> {
        const OFF: &str = "Turn on AI agents first.";
        // Nothing of the agents is read while AI agents are off.
        if !agents_on(app) {
            return Err(OFF.to_string());
        }
        let before = agents::status(tool);
        // Taking the hook out, or the notch's answers away, only narrows what Beekeeper does.
        let narrows = !on || (!answers && before == Status::On { answers: true });
        let stop = app.state::<Desk>().stops.confirmed();
        let _running = guardian_page::running(app);
        // Looked at again after the window: a switch, read-only mode or a stop may have come while it was up.
        let may = || -> Result<(), &'static str> {
            if narrows {
                Ok(())
            } else if stop.ended() {
                Err("Stopped, so nothing changed.")
            } else if !agents_on(app) {
                Err(OFF)
            } else if app.state::<Shell>().read_only() {
                Err("Read-only mode is on, so nothing changed.")
            } else {
                Ok(())
            }
        };
        may()?;
        let done = agents::switch(
            tool,
            on,
            answers,
            &mut |consent| {
                shell::confirmed_in_a_window(app, &consent.text, consent.button) && may().is_ok()
            },
            &mut |record| guardian_page::write(app, record),
        );
        match done {
            Ok(_) => Ok(()),
            Err(error) => {
                if error == SwitchError::Declined {
                    may()?;
                    // Only the notch's answers were asked for: it stays connected.
                    if matches!(before, Status::On { .. }) {
                        return Err("Nothing changed.".to_string());
                    }
                }
                Err(error.to_string())
            }
        }
    }
}
