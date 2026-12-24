//! The settings file that the Electron app writes is read again when it changes, so that what is turned off there, the
//! microphone above all, is off here within a second or two.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Manager};

use crate::shell;

const LOOK: Duration = Duration::from_secs(1);

fn stamp(file: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub fn run(app: AppHandle, file: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("settings".into())
        .spawn(move || {
            let mut seen = None;
            loop {
                std::thread::sleep(LOOK);
                let now = stamp(&file);
                if seen == Some(now) {
                    continue;
                }
                // None: another program holds it; it is looked at again.
                let shell = app.state::<shell::Shell>();
                let taken = shell.settings_file().is_some_and(|settings| {
                    settings.read(|settings| shell::apply_later(&app, &settings))
                });
                if taken {
                    seen = Some(now);
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("Changes of the settings will not be seen: {error}");
    }
}
