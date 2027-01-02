//! The app's updates (core's `update`): GitHub is asked a while after the start and every six hours while "Update
//! automatically" is on, or when the Updates page asks. A newer installer is downloaded, checked and kept until "Restart
//! to update" runs it. Only the released build updates itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::Platform as _;
use beekeeper_core::download::{self, Wanted};
use beekeeper_core::notch::alerts::Alert;
use beekeeper_core::update::{self, Installer, Next, NotInstalled};
use beekeeper_platform::{Https, SystemPlatform};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::desk::{self, Desk};
use crate::preferences::SETTINGS;
use crate::shell::{self, ASSISTANT, Shell};

/// The product name that a release is built with (.github/workflows/release.yml).
const RELEASED_AS: &str = "Beekeeper Rust";
const FIRST_AFTER: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

pub struct Updates {
    folder: PathBuf,
    inner: Mutex<Inner>,
}

struct Inner {
    /// What the pages are told (`UpdateState`).
    state: Value,
    /// Downloaded and waiting for "Restart to update".
    ready: Option<Installer>,
    /// A check or a download is under way.
    busy: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why this build does not update itself.
fn off(app: &AppHandle) -> Option<&'static str> {
    if !cfg!(windows) {
        Some("Get new versions from GitHub.")
    } else if cfg!(debug_assertions) || app.package_info().name != RELEASED_AS {
        Some("This build does not update itself.")
    } else {
        None
    }
}

impl Updates {
    pub fn open(app: &AppHandle, data: &Path) -> Self {
        let state = match off(app) {
            Some(why) => json!({ "status": "disabled", "message": why }),
            None => json!({ "status": "idle" }),
        };
        Self {
            folder: data.join("updates"),
            inner: Mutex::new(Inner {
                state,
                ready: None,
                busy: false,
            }),
        }
    }

    pub fn state(&self) -> Value {
        lock(&self.inner).state.clone()
    }
}

fn tell(app: &AppHandle, inner: &mut Inner, state: Value) {
    inner.state = state;
    // On the main thread, later: the menu would wait for it, and it may wait for this lock.
    let state = inner.state.clone();
    shell::on_main(app, move |app| shell::update_offered(app, &state));
    for page in [SETTINGS, ASSISTANT] {
        if app.get_webview_window(page).is_some() {
            shell::send(app, page, "updates:state", inner.state.clone());
        }
    }
}

fn failed(message: &str) -> Value {
    json!({ "status": "error", "message": message })
}

/// Checks by itself, while the setting says so.
pub fn start(app: &AppHandle) {
    if off(app).is_some() {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("updates".into())
        .spawn(move || {
            remove_spent(&app);
            std::thread::sleep(FIRST_AFTER);
            loop {
                if app.state::<Shell>().settings()["updates"]["autoUpdate"] != false {
                    check(&app);
                }
                std::thread::sleep(EVERY);
            }
        });
    if let Err(error) = spawned {
        eprintln!("Updates are not checked for by themselves: {error}");
    }
}

/// The installer that brought this version, and older ones.
fn remove_spent(app: &AppHandle) {
    let current = app.package_info().version.to_string();
    let folder = &app.state::<Updates>().folder;
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if update::spent(&entry.file_name().to_string_lossy(), &current)
            && let Err(error) = fs::remove_file(entry.path())
        {
            eprintln!("An old installer stays: {error}");
        }
    }
}

/// Asks GitHub for the newest release, and downloads its installer when that is newer. The answer is where that stands
/// once the release is known; the download goes on after it.
pub fn check(app: &AppHandle) -> Value {
    let updates = app.state::<Updates>();
    if off(app).is_some() {
        return updates.state();
    }
    {
        let mut inner = lock(&updates.inner);
        if inner.busy {
            return inner.state.clone();
        }
        inner.busy = true;
        if inner.ready.is_none() {
            tell(app, &mut inner, json!({ "status": "checking" }));
        }
    }
    let current = app.package_info().version.to_string();
    let found = app
        .state::<SystemPlatform>()
        .get_json(update::LATEST, 20_000)
        .map(|release| update::newer(&release, &current));
    let mut inner = lock(&updates.inner);
    match update::next(found, inner.ready.as_ref()) {
        Next::Download(installer) => {
            let version = installer.version.clone();
            // An older one that was ready is not offered while this one comes.
            inner.ready = None;
            tell(
                app,
                &mut inner,
                json!({ "status": "available", "version": version }),
            );
            let answer = inner.state.clone();
            drop(inner);
            download(app, installer);
            return answer;
        }
        Next::Keep => {}
        Next::Nothing => {
            inner.ready = None;
            tell(app, &mut inner, json!({ "status": "none" }));
        }
        Next::Failed => tell(
            app,
            &mut inner,
            failed("Could not check for updates. Are you online?"),
        ),
    }
    inner.busy = false;
    inner.state.clone()
}

fn download(app: &AppHandle, installer: Installer) {
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("update-download".into())
        .spawn(move || fetch(&handle, installer));
    if let Err(error) = spawned {
        eprintln!("The update could not be downloaded: {error}");
        let updates = app.state::<Updates>();
        let mut inner = lock(&updates.inner);
        inner.busy = false;
        tell(
            app,
            &mut inner,
            failed("The update could not be downloaded."),
        );
    }
}

fn fetch(app: &AppHandle, installer: Installer) {
    let updates = app.state::<Updates>();
    let target = updates.folder.join(installer.file_name());
    remove_others(&updates.folder, &installer.file_name());
    let done = if download::verified(&target, installer.bytes, &installer.sha256) {
        Ok(())
    } else {
        let urls = [installer.url.clone()];
        let wanted = Wanted {
            urls: &urls,
            target: &target,
            bytes: installer.bytes,
            sha256: &installer.sha256,
            patient: true,
            backoff: Duration::from_secs(2),
            stall: download::STALL,
        };
        let mut shown = None;
        download::fetch(
            &Https::new(),
            &wanted,
            &AtomicBool::new(false),
            &mut |progress| {
                let percent = progress.received.saturating_mul(100) / installer.bytes;
                if shown != Some(percent) {
                    shown = Some(percent);
                    let state = json!({ "status": "downloading", "version": installer.version,
                        "progress": percent });
                    tell(app, &mut lock(&updates.inner), state);
                }
            },
        )
    };
    let mut inner = lock(&updates.inner);
    inner.busy = false;
    if let Err(failure) = done {
        eprintln!("The update could not be downloaded: {failure:?}");
        tell(
            app,
            &mut inner,
            failed("The update could not be downloaded."),
        );
        return;
    }
    let version = installer.version.clone();
    inner.ready = Some(installer);
    tell(
        app,
        &mut inner,
        json!({ "status": "ready", "version": version }),
    );
    drop(inner);
    announce(app, &version);
}

/// Installers of other versions, and their parts, are not kept.
fn remove_others(folder: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(keep)
            && let Err(error) = fs::remove_file(entry.path())
        {
            eprintln!("An old installer stays: {error}");
        }
    }
}

/// In a notification, not in the bar: a toast that waited there covered the buttons of its questions (c-ui 111039 F2).
fn announce(app: &AppHandle, version: &str) {
    // Focus mode holds back what arrives by itself; Settings still says that the update is ready.
    let desk = app.state::<Desk>();
    if desk
        .focus
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .hold()
    {
        return;
    }
    let marker = app
        .state::<Updates>()
        .folder
        .with_file_name("update-said.txt");
    if said_before(&marker, version) {
        return;
    }
    let words = format!("Beekeeper {version} is downloaded. Install it in Settings > Updates.");
    desk::notify(app, "Update ready", &words);
    app.state::<SystemPlatform>()
        .notch_alert(Alert::update_ready(version));
}

/// Whether the news of this version was said before; remembered, so that it is said once, across restarts too.
fn said_before(marker: &Path, version: &str) -> bool {
    if fs::read_to_string(marker).is_ok_and(|said| said == version) {
        return true;
    }
    if let Err(error) = fs::write(marker, version) {
        eprintln!("The update's news may be said again: {error}");
    }
    false
}

/// "Restart to update": the downloaded installer runs and the app ends for it, once all it holds is on the disk.
pub fn install(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let Some(installer) = lock(&updates.inner).ready.clone() else {
        // A newer one may be on its way, which cleared the one that was ready.
        desk::notify(
            app,
            "Not updated",
            "The update is not ready yet. Settings > Updates shows how far it is.",
        );
        return;
    };
    let target = updates.folder.join(installer.file_name());
    let done = update::install(
        // Checked again: the file may have changed since.
        || download::verified(&target, installer.bytes, &installer.sha256),
        // As Quit does: the installer ends the app, so what is not written yet must be first.
        || app.state::<Desk>().save(),
        // Only its progress is shown, the shortcuts are kept and the app starts again.
        || match Command::new(&target).args(["/P", "/R", "/UPDATE"]).spawn() {
            Ok(_) => {
                crate::notch::updating(app, &installer.version);
                true
            }
            Err(error) => {
                eprintln!("The update could not be started: {error}");
                false
            }
        },
    );
    let Err(why) = done else {
        app.exit(0);
        return;
    };
    let said = match why {
        NotInstalled::Changed => "The update could not be installed. Check for updates again.",
        NotInstalled::Unsaved => {
            "Your notes, timers or history are not saved yet. Restart to update once they are."
        }
        NotInstalled::NotStarted => "The update could not be started. Try again.",
    };
    // The installer stays ready but for one that changed.
    if why == NotInstalled::Changed {
        let mut inner = lock(&updates.inner);
        inner.ready = None;
        tell(app, &mut inner, failed(said));
    }
    // In a notification: the Updates page may be closed by now.
    desk::notify(app, "Not updated", said);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_of_a_version_is_said_once() {
        let name = format!("bk-update-said-{}.txt", std::process::id());
        let marker = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&marker);
        assert!(!said_before(&marker, "0.2.0"));
        assert!(said_before(&marker, "0.2.0"));
        assert!(!said_before(&marker, "0.3.0"));
        fs::remove_file(&marker).unwrap();
    }
}
