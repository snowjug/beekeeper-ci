//! The clipboard history's watcher: about twice a second while the history is on, a new copy is kept
//! (`beekeeper_core::clipboard`); and what the settings page sees and clears of it.

use std::sync::{MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::clipboard::{self, Clipboard};
use beekeeper_platform::SystemPlatform;
use chrono::Utc;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::desk::Desk;
use crate::shell::Shell;

const TICK: Duration = Duration::from_millis(500);

fn lock(desk: &Desk) -> MutexGuard<'_, Clipboard> {
    desk.clipboard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Takes up the switches and the private session as they are now: what is switched off goes at once.
pub fn follow(app: &AppHandle) {
    let (Some(desk), Some(platform)) = (app.try_state::<Desk>(), app.try_state::<SystemPlatform>())
    else {
        return;
    };
    let shell = app.state::<Shell>();
    let now = Utc::now().timestamp_millis();
    lock(&desk).follow(&shell.settings(), shell.private(), platform.inner(), now);
}

/// `clipboard:status`: a count and a few flags, never a word of what was copied.
pub fn status(app: &AppHandle) -> Value {
    follow(app);
    lock(&app.state::<Desk>()).status().to_json()
}

/// `clipboard:clear`: the person's own button in Settings, which read-only mode does not hold back.
pub fn clear(app: &AppHandle, input: &Value) -> Result<Value, String> {
    if input["confirm"] != true {
        return Err("Invalid input for clipboard:clear".to_string());
    }
    follow(app);
    let platform = app.state::<SystemPlatform>();
    let (cleared, gone) = lock(&app.state::<Desk>()).clear(platform.inner());
    Ok(json!({ "cleared": cleared, "diskCleared": gone }))
}

fn look(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let desk = app.state::<Desk>();
    let platform = app.state::<SystemPlatform>();
    let new_id = || desk.new_id();
    clipboard::watch(
        &desk.clipboard,
        platform.inner(),
        &shell.settings(),
        shell.private(),
        Utc::now().timestamp_millis(),
        &new_id,
    );
}

pub fn run(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            loop {
                std::thread::sleep(TICK);
                look(&app);
            }
        });
    if let Err(error) = spawned {
        eprintln!("The clipboard history cannot be kept: {error}");
    }
}
