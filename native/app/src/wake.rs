//! The wake word: the microphone, on its own thread, is heard by the listener, and a wake shows the bar. It listens only
//! while the settings allow it and the bar is closed, and lets the microphone go as soon as they no longer do. Its model
//! is downloaded here too (`voice:model*`), into the app's own folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use beekeeper_core::listener::{WakeProblem, WakeReport, WakeWords, keep_listening};
use beekeeper_core::wake;
use beekeeper_core::wake_model::{ModelDownload, WAKE_MODEL};
use beekeeper_platform::Https;
use beekeeper_speech::model::{self, unpacked, unpacked_or_fetched};
use beekeeper_speech::vosk::{LIBRARY_NAME, Model, Vosk};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::desk;
use crate::dictation;
use crate::listen;
use crate::onboarding::ONBOARDING;
use crate::preferences::SETTINGS;
use crate::shell::{self, Shell};
use crate::watch;

/// How long after the microphone failed it is asked for again.
const RETRY: Duration = Duration::from_secs(10);

/// A listener: the phrase it was asked for and the words that wake beside it, what stops it and its thread, which ends
/// when it cannot listen.
struct Listener {
    phrase: String,
    also: Vec<&'static str>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub struct Wake {
    current: Mutex<Option<Listener>>,
    model: Arc<ModelDownload>,
    /// The model once loaded, which the bar's listening uses too; held while it loads, so that it is loaded once.
    loaded: Mutex<Option<Model>>,
    /// The last that was said of the listener, for a page that opens after.
    said: Mutex<Option<Value>>,
}

/// The pages hear how the download of the model goes; once it is there, a listener that gave up for want of it starts.
fn tell_pages(app: &AppHandle) {
    let status = app.state::<Wake>().model.status();
    for page in app.webview_windows().keys() {
        shell::send(app, page, "voice:modelProgress", status.clone());
    }
    if status["state"] == "ready" {
        app.state::<Wake>().retry(app);
    }
}

impl Wake {
    /// `models` is the app's models folder: the model is downloaded and unpacked there, and looked for there before the
    /// Electron app's.
    pub fn new(app: &AppHandle, models: &Path, electron_data: Option<PathBuf>) -> Self {
        let pages = app.clone();
        let model = ModelDownload::new(
            WAKE_MODEL.clone(),
            models.to_path_buf(),
            electron_data.map(|data| data.join("models")),
            Arc::new(Https::new()),
            move || shell::on_main(&pages, tell_pages),
        );
        Self {
            current: Mutex::new(None),
            model: Arc::new(model),
            loaded: Mutex::new(None),
            said: Mutex::new(None),
        }
    }

    /// The model, where it is loaded: nothing waits for it.
    pub fn loaded(&self) -> Option<Model> {
        self.loaded.try_lock().ok()?.clone()
    }

    /// The model, loaded from `folder` unless it is there already.
    fn load(
        &self,
        folder: impl FnOnce() -> Result<PathBuf, (WakeProblem, String)>,
    ) -> Result<Model, (WakeProblem, String)> {
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(model) = &*loaded {
            return Ok(model.clone());
        }
        let model = load_model(&folder()?)?;
        *loaded = Some(model.clone());
        Ok(model)
    }

    fn current(&self) -> MutexGuard<'_, Option<Listener>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn said(&self) -> MutexGuard<'_, Option<Value>> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells a page that has just come how the listener is (`voice:wakeStatus`).
    pub fn tell(&self, app: &AppHandle, page: &str) {
        if let Some(status) = self.said().clone() {
            shell::send(app, page, "voice:wakeStatus", status);
        }
    }

    /// Listens as these settings say (GU-01): starts, stops, or starts again with other words.
    pub fn apply(&self, app: &AppHandle, settings: &Value) {
        let wanted = wake::wanted(settings);
        let also = wake::also(settings);
        let mut current = self.current();
        let listening = current
            .as_ref()
            .map(|listener| (listener.phrase.as_str(), listener.also.as_slice()));
        if listening == wanted.map(|phrase| (phrase, also.as_slice())) {
            return;
        }
        if let Some(listener) = current.take() {
            listener.stop.store(true, Ordering::Release);
        }
        let Some(phrase) = wanted.map(str::to_string) else {
            report_status(app, "off", None);
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn(app.clone(), phrase.clone(), also.clone(), Arc::clone(&stop));
        *current = Some(Listener {
            phrase,
            also,
            stop,
            thread,
        });
    }

    fn stop(&self) {
        if let Some(listener) = self.current().take() {
            listener.stop.store(true, Ordering::Release);
        }
    }

    /// Starts again a listener that gave up, as for want of a model that has come since.
    fn retry(&self, app: &AppHandle) {
        self.current()
            .take_if(|listener| listener.thread.as_ref().is_none_or(JoinHandle::is_finished));
        self.apply(app, &app.state::<Shell>().settings());
    }

    pub fn model_status(&self) -> Value {
        self.model.status()
    }

    /// `voice:modelEnsure`: the download starts, or is joined; its progress comes as `voice:modelProgress`.
    pub fn ensure_model(&self, app: &AppHandle) -> Value {
        if self.model.ensure().is_none() {
            // It is there: a listener that gave up before it came is started.
            self.retry(app);
        }
        self.model.status()
    }

    /// `voice:modelCancel`.
    pub fn cancel_model(&self) -> Value {
        self.model.cancel();
        self.model.status()
    }

    /// `voice:modelRemove`: the app's own copy goes, and the wake word with it unless the Electron app's model is there.
    /// It waits for a download to end, so it is called off the main thread.
    pub fn remove_model(&self, app: &AppHandle) -> Result<Value, String> {
        self.stop();
        let removed = {
            let _unpacking = model::lock();
            self.model.remove()
        };
        *self.loaded.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.apply(app, &app.state::<Shell>().settings());
        removed.map_err(|error| format!("The model could not be removed: {}", error.kind()))?;
        Ok(self.model.status())
    }
}

fn spawn(
    app: AppHandle,
    phrase: String,
    also: Vec<&'static str>,
    stop: Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    let notices = app.clone();
    let spawned = std::thread::Builder::new()
        .name("wake".into())
        .spawn(move || listen(&app, &phrase, &also, &stop));
    spawned
        .inspect_err(|error| {
            eprintln!("The wake word is off: {error}");
            tell_off(&notices, WakeProblem::Recognizer);
        })
        .ok()
}

/// The user turned the wake word on: that it cannot listen is said in a notification, as the bar is closed.
fn tell_off(app: &AppHandle, problem: WakeProblem) {
    // While its model downloads, the listener starts again once it is there.
    if problem == WakeProblem::Model && app.state::<Wake>().model_status()["state"] == "downloading"
    {
        report_status(app, "loading", None);
        return;
    }
    report_status(app, "error", Some(problem.message()));
    desk::notify(app, "Wake word is off", problem.message());
}

/// What the first-run screen and the settings show of the listener (`voice:wakeStatus`, the app's `WorkerStatus`).
fn report_status(app: &AppHandle, state: &str, message: Option<&str>) {
    let mut status = json!({ "state": state });
    if let Some(message) = message {
        status["message"] = message.into();
    }
    *app.state::<Wake>().said() = Some(status.clone());
    for page in [ONBOARDING, SETTINGS] {
        if app.get_webview_window(page).is_some() {
            shell::send(app, page, "voice:wakeStatus", status.clone());
        }
    }
}

/// Lights the settings' preview of the wake word: it was heard `ago_ms` ago (`heardAt`, in ms since 1970).
fn tell_heard(app: &AppHandle, ago_ms: u32) {
    if app.get_webview_window(SETTINGS).is_none() {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let heard = now.saturating_sub(Duration::from_millis(ago_ms.into()));
    let status = json!({ "state": "armed", "heardAt": heard.as_millis() as u64 });
    shell::send(app, SETTINGS, "voice:wakeStatus", status);
}

/// libvosk (beside the program, or BEEKEEPER_VOSK_LIB) with the model of `folder`.
fn load_model(folder: &Path) -> Result<Model, (WakeProblem, String)> {
    let no_library = |why: String| (WakeProblem::Library, why);
    let library = match std::env::var_os("BEEKEEPER_VOSK_LIB") {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()
            .map_err(|error| no_library(error.to_string()))?
            .with_file_name(LIBRARY_NAME),
    };
    let vosk = Vosk::load(&library).map_err(|error| no_library(error.to_string()))?;
    vosk.model(folder)
        .map_err(|error| (WakeProblem::Model, error.to_string()))
}

/// The wake word's model: BEEKEEPER_VOSK_MODEL, or the app's or the Electron app's download unpacked into this app's
/// data, and downloaded where there is none.
fn model_of(app: &AppHandle) -> Result<Model, (WakeProblem, String)> {
    let wake = app.state::<Wake>();
    wake.load(|| match std::env::var_os("BEEKEEPER_VOSK_MODEL") {
        Some(path) => Ok(PathBuf::from(path)),
        None => unpacked_or_fetched(&WAKE_MODEL, &wake.model)
            .map_err(|error| (WakeProblem::Model, error.to_string())),
    })
}

/// Loads the model, where it is there, for the bar to show the words of what is said as they come: nothing is downloaded
/// for that.
pub fn load_for_preview(app: &AppHandle) {
    let wake = app.state::<Wake>();
    let loaded = wake.load(|| match std::env::var_os("BEEKEEPER_VOSK_MODEL") {
        Some(path) => Ok(PathBuf::from(path)),
        None => unpacked(&WAKE_MODEL, &wake.model.archive(), wake.model.own())
            .map_err(|error| (WakeProblem::Model, error.to_string())),
    });
    // Without it, the words come as the recogniser reads them.
    if let Err((problem @ WakeProblem::Library, why)) = loaded {
        eprintln!("{}: {why}", problem.message());
    }
}

fn listen(app: &AppHandle, phrase: &str, also: &[&'static str], stop: &Arc<AtomicBool>) {
    // While the bar is open its page has the microphone (and a dictation has it too), and what is said there is not a
    // wake word; nor is anything said to a locked PC.
    let paused =
        || shell::visible(app) || app.state::<dictation::State>().paused() || watch::locked();
    keep_listening(
        || model_of(app),
        WakeWords { phrase, also },
        || {
            let (audio, rate, guard) = app.state::<listen::Ears>().tap(50, 0)?.split();
            report_status(app, "armed", None);
            Ok((audio, rate, guard))
        },
        stop,
        &paused,
        RETRY,
        |report| match report {
            WakeReport::Woke(ago) => {
                // The listening that follows starts where the phrase ended.
                app.state::<listen::Ears>().woke(ago);
                tell_heard(app, ago);
                let stop = Arc::clone(stop);
                // The settings may have changed since: then nothing shows.
                shell::on_main(app, move |app| {
                    if !stop.load(Ordering::Acquire) {
                        shell::show(app, "wake");
                    }
                });
            }
            WakeReport::Paused => report_status(app, "paused", None),
            WakeReport::Off(problem) => tell_off(app, problem),
            WakeReport::Trouble(why) => eprintln!("The wake word: {why}"),
        },
    );
}
