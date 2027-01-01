//! Focus mode's clock: it ends at its time, keeps the windows of the named programs minimized and tells the pages.

use std::sync::{MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::Platform;
use beekeeper_core::focus::{self, Focus, Keeping, Notice, Reason, ended_words};
use beekeeper_platform::SystemPlatform;
use chrono::Utc;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::desk::{self, Desk};
use crate::preferences::SETTINGS;
use crate::shell::{self, ASSISTANT, Shell};

const TICK: Duration = Duration::from_secs(2);

fn lock(desk: &Desk) -> MutexGuard<'_, Focus> {
    desk.focus.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `focus:status`: what a page may know; no name of a program.
pub fn status(app: &AppHandle) -> Value {
    match lock(&app.state::<Desk>()).view() {
        None => json!({ "active": false }),
        Some(view) => json!({
            "active": true,
            "endsAt": view.ends_at,
            "keeping": view.keeping.name(),
        }),
    }
}

/// Tells the pages when focus is not as they were last told.
pub fn changed(app: &AppHandle) {
    let now = status(app);
    let desk = app.state::<Desk>();
    let mut told = desk
        .focus_told
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if *told == now {
        return;
    }
    told.clone_from(&now);
    drop(told);
    for page in [ASSISTANT, SETTINGS] {
        if app.get_webview_window(page).is_some() {
            shell::send(app, page, "focus:changed", now.clone());
        }
    }
}

/// `focus:end`: the person's own button, which works whatever the switch and read-only mode say.
pub fn end(app: &AppHandle) -> Value {
    lock(&app.state::<Desk>()).end(Utc::now().timestamp_millis(), Reason::User);
    changed(app);
    status(app)
}

/// `focus:programs`: the programs that have a window, for the picker of Settings.
pub fn programs(app: &AppHandle) -> Value {
    let failed = |reason: &str| json!({ "ok": false, "reason": reason });
    if app.state::<Shell>().settings()["tools"]["windows"] != true {
        return failed("windows-off");
    }
    let Ok(desktop) = app.state::<SystemPlatform>().desktop() else {
        return failed("unavailable");
    };
    let mut names: Vec<String> = desktop.windows.into_iter().map(|w| w.app).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by_key(|name| name.to_lowercase());
    if names.is_empty() {
        return failed("no-windows");
    }
    json!({ "ok": true, "programs": names })
}

/// Looks at the time and the settings, and keeps the named programs' windows out of the way.
fn tick(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let settings = shell.settings();
    let refused = if settings["tools"]["focus"] != true {
        Some(Reason::Off)
    } else if shell.read_only() {
        Some(Reason::ReadOnly)
    } else {
        None
    };
    let desk = app.state::<Desk>();
    let now = Utc::now().timestamp_millis();
    let notice = lock(&desk).tick(now, refused, shell.private());
    match notice {
        Some(Notice::OneMinuteLeft) => desk::notify(
            app,
            "Focus has 1 minute left",
            "Say \"extend focus by 10 minutes\" to keep going.",
        ),
        Some(Notice::Ended(ended)) => {
            if let Some((title, body)) = ended_words(&ended) {
                desk::notify(app, title, &body);
            }
        }
        _ => {}
    }
    keep(app, &settings);
    changed(app);
}

fn keep(app: &AppHandle, settings: &Value) {
    let desk = app.state::<Desk>();
    let keeping = lock(&desk).view().map(|view| view.keeping);
    if keeping.is_none_or(|k| matches!(k, Keeping::None | Keeping::Stopped)) {
        return;
    }
    let windows_on = settings["tools"]["windows"] == true;
    let platform = app.state::<SystemPlatform>();
    // Not locked while Windows is asked: a request of the user must not wait for it.
    let desktop = windows_on.then(|| platform.desktop().ok()).flatten();
    let mut focus = lock(&desk);
    focus.keeping(windows_on, desktop.is_some());
    let minimize = desktop.map_or_else(Vec::new, |desktop| focus.to_minimize(&desktop.windows));
    let keeping = focus.keeping_of();
    drop(focus);
    // Looked at again before each window: a stop, read-only mode, another focus or a switch turned off ends it between
    // two.
    let shell = app.state::<Shell>();
    let go = || {
        let tools = &shell.settings()["tools"];
        tools["focus"] == true
            && tools["windows"] == true
            && !shell.read_only()
            && keeping.is_some()
            && lock(&desk).keeping_of() == keeping
    };
    let mut stuck = Vec::new();
    focus::keep(&minimize, go, |window| {
        let went = platform.keep_minimized(window);
        if !went {
            stuck.push(window);
        }
        went
    });
    if !stuck.is_empty() {
        let mut focus = lock(&desk);
        if focus.keeping_of() == keeping {
            stuck
                .into_iter()
                .for_each(|window| focus.not_minimized(window));
        }
    }
}

pub fn run(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("focus".into())
        .spawn(move || {
            loop {
                std::thread::sleep(TICK);
                tick(&app);
            }
        });
    if let Err(error) = spawned {
        eprintln!("Focus mode cannot end by itself: {error}");
    }
}
