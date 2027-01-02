//! The settings file that the Electron app writes is read again when it changes, so that what is turned off there, the
//! microphone above all, is off here within a second or two.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Manager};

use crate::shell;

const LOOK: Duration = Duration::from_secs(1);

static LOCKED: AtomicBool = AtomicBool::new(false);

/// Whether the screen was locked at the last look.
pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

fn stamp(file: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub fn run(app: AppHandle, file: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("settings".into())
        .spawn(move || {
            let mut seen = None;
            // Locked only once it was seen unlocked: a desktop that this app can never open is not a lock.
            #[cfg(windows)]
            let mut unlocked = false;
            loop {
                std::thread::sleep(LOOK);
                // A locked screen hides the bar, which ends what listens and what is said, as in the Electron app; the
                // wake word waits for the unlock.
                #[cfg(windows)]
                {
                    let locked = beekeeper_platform::screen_locked();
                    unlocked |= !locked;
                    LOCKED.store(locked && unlocked, Ordering::Relaxed);
                    if locked && unlocked && shell::visible(&app) {
                        shell::on_main(&app, shell::hide_now);
                    }
                }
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
