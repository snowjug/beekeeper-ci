//! Dictation in the app: the controller of beekeeper-core, the pill's window, its shortcut and Esc, and typing through
//! beekeeper-platform.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::bar::Rect;
use beekeeper_core::dictation::controller::{
    Alarm, Cancel, Dictation, Ports, Source, Target, Typed,
};
use beekeeper_core::dictation::{PILL_SIZE, listening_reads, pill_bounds};
use beekeeper_core::hotkeys::Accelerator;
use beekeeper_core::security::own_page;
use beekeeper_platform::typing::TypingSystem;
use beekeeper_platform::{SystemPlatform, copy_text, lend_text, put_back};
use serde_json::{Value, json};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::desk::Desk;
use crate::escape;
use crate::listen::{self, Heard, Mode};
use crate::microphone;
use crate::shell::{self, ASSISTANT, Shell};
use crate::speech::{self, Speech};

pub const PILL: &str = "dictation";
/// How long the pill's page may take to come up.
const READY_WAIT: Duration = Duration::from_secs(10);
/// How long a window may take to read what was pasted into it, before the clipboard is put back.
const PASTE_READ: Duration = Duration::from_millis(600);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct AppPorts {
    app: AppHandle,
    /// Asked which window has the keyboard, also while the other types.
    looker: Mutex<Option<Box<dyn TypingSystem>>>,
    typist: Mutex<Option<Box<dyn TypingSystem>>>,
    /// Held while the pill's window is made: the warm-up and a first dictation can both ask for it.
    making: Mutex<()>,
    ready: (Mutex<bool>, Condvar),
    /// The wake word waits while a dictation has the microphone.
    paused: AtomicBool,
    /// The pill's page records: only then is it given the microphone.
    recording: AtomicBool,
    /// Puts the clipboard back after a paste: the next paste waits for it, so that what was there is what comes back.
    restoring: Mutex<Option<thread::JoinHandle<()>>>,
    /// What the app hears of a dictation; dropping it ends the hearing.
    hearing: Mutex<Option<listen::Session>>,
    started: Instant,
}

/// The app's one dictation, managed by Tauri.
pub struct State(Arc<Dictation<AppPorts>>);

pub fn state(app: &AppHandle) -> State {
    let platform = app.state::<SystemPlatform>();
    State(Arc::new(Dictation::new(AppPorts {
        app: app.clone(),
        looker: Mutex::new(platform.typing_system()),
        typist: Mutex::new(platform.typing_system()),
        making: Mutex::new(()),
        ready: (Mutex::new(false), Condvar::new()),
        paused: AtomicBool::new(false),
        recording: AtomicBool::new(false),
        restoring: Mutex::new(None),
        hearing: Mutex::new(None),
        started: Instant::now(),
    })))
}

impl State {
    /// Whether a dictation has the microphone.
    pub fn paused(&self) -> bool {
        self.0.ports().paused.load(Ordering::Acquire)
    }

    /// Whether the pill's page records now.
    pub fn recording(&self) -> bool {
        self.0.ports().recording.load(Ordering::Acquire)
    }
}

/// Gives the dictation `session` what the app hears of it. The listening's thread ends once nothing more is heard of
/// it, and with it the channel: that is the end of the hearing.
fn take_words(app: &AppHandle, session: u64, heard: mpsc::Receiver<Heard>) {
    let dictation = Arc::clone(&app.state::<State>().0);
    let mut failed = None;
    for said in heard {
        match said {
            Heard::Level(level) => dictation.heard_level(session, level),
            Heard::Partial(words) => dictation.heard_partial(session, &words),
            Heard::Preview(words) => dictation.heard_ahead(session, &words),
            Heard::Final { text, .. } => dictation.heard_phrase(session, &text),
            Heard::Failed(why) => failed = Some(why),
            Heard::Likely(_) | Heard::Nothing => {}
        }
    }
    dictation.heard_end(session, failed.map_or(Ok(()), Err));
}

/// Runs off the main thread: starting waits for the pill's page, which needs that thread.
fn off_main(app: &AppHandle, work: impl FnOnce(&Dictation<AppPorts>) + Send + 'static) {
    let dictation = Arc::clone(&app.state::<State>().0);
    let spawned = thread::Builder::new()
        .name("dictation".into())
        .spawn(move || work(&dictation));
    if let Err(error) = spawned {
        eprintln!("Dictation could not run: {error}");
    }
}

/// Makes the pill's window ahead of its first use, while dictation can be used: WebView2 takes about a second to make
/// one, which a dictation must not wait for.
pub fn warm(app: &AppHandle) {
    let settings = app.state::<Shell>().settings();
    if app.get_webview_window(PILL).is_some()
        || settings["dictation"]["enabled"] == false
        || settings["voice"]["microphoneAllowed"] == false
    {
        return;
    }
    off_main(app, |dictation| {
        dictation.ports().pill();
    });
}

pub fn toggle(app: &AppHandle, source: Source) {
    off_main(app, move |dictation| dictation.toggle(source));
}

pub fn cancel(app: &AppHandle, why: Cancel) {
    off_main(app, move |dictation| {
        dictation.cancel(why);
        // GU-01: closing the window is the sure way to let go of the microphone.
        if why == Cancel::MicOff {
            dictation.ports().destroy_pill();
        }
    });
}

pub fn abort(app: &AppHandle, reason: String) {
    off_main(app, move |dictation| dictation.abort(&reason));
}

/// `dictation:finish`: the pill's button, where the app hears the dictation itself.
pub fn finish(app: &AppHandle) {
    off_main(app, |dictation| dictation.finish());
}

/// `dictation:submit`, which waits for the words to be heard and typed: call it off the main thread.
pub fn submit(app: &AppHandle, samples: &[f32]) -> Value {
    app.state::<State>().0.submit(samples)
}

/// `dictation:ready`: the pill's page listens.
pub fn ready(app: &AppHandle) {
    let ports = app.state::<State>();
    let (flag, waiting) = &ports.0.ports().ready;
    *lock(flag) = true;
    waiting.notify_all();
}

/// The dictation shortcut of the settings, as the system registers it.
pub fn shortcut(settings: &Value) -> Option<Shortcut> {
    Accelerator::parse(settings["hotkeys"]["dictation"].as_str()?)?
        .for_system()
        .parse()
        .ok()
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    // What is sent to it waits until its page listens.
    shell::forget_page(app, PILL);
    let window =
        WebviewWindowBuilder::new(app, PILL, WebviewUrl::App("dictation/index.html".into()))
            .title("Beekeeper Dictation")
            .inner_size(PILL_SIZE.0, PILL_SIZE.1)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            // GTK sizes a fixed window from its content, which is taller than the pill. It has no frame to drag.
            .resizable(!cfg!(any(windows, target_os = "macos")))
            .maximizable(false)
            .minimizable(false)
            .focusable(false)
            .focused(false)
            .visible(false)
            .initialization_script(shell::init_script(PILL))
            .on_navigation(|url| own_page(url.scheme(), url.host_str(), cfg!(windows)))
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_permission_request(|webview, kind| {
                microphone::permission(webview.app_handle(), webview.label(), kind)
            })
            .build()?;
    #[cfg(windows)]
    beekeeper_platform::borderless(window.hwnd()?.0 as isize);
    microphone::prepare(&window);
    Ok(window)
}

/// At the bottom of the screen that the pointer is on, as the bar appears.
fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let cursor = app.cursor_position()?;
    let Some(monitor) = app
        .monitor_from_point(cursor.x, cursor.y)?
        .or(app.primary_monitor()?)
    else {
        return Ok(());
    };
    let work = monitor.work_area();
    let bounds = pill_bounds(
        Rect {
            x: f64::from(work.position.x),
            y: f64::from(work.position.y),
            width: f64::from(work.size.width),
            height: f64::from(work.size.height),
        },
        monitor.scale_factor(),
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (position, size) = (
        PhysicalPosition::new(bounds.x as i32, bounds.y as i32),
        PhysicalSize::new(bounds.width as u32, bounds.height as u32),
    );
    // Twice: a move to a screen of another scaling takes two passes on Windows.
    for _ in 0..2 {
        window.set_position(position)?;
        window.set_size(size)?;
    }
    Ok(())
}

impl AppPorts {
    /// Pastes `text` and puts back what was on the clipboard once the window has read it; none where the clipboard could
    /// not be borrowed, so that it is typed.
    fn paste(&self, text: &str, go_on: &dyn Fn() -> bool) -> Option<Typed> {
        if let Some(earlier) = lock(&self.restoring).take() {
            let _ = earlier.join();
        }
        let before = lend_text(text)?;
        let pasted = go_on()
            && lock(&self.typist)
                .as_mut()
                .is_some_and(|typist| typist.paste(go_on));
        if !pasted {
            put_back(text, before);
            return Some(Typed::Stopped(0));
        }
        let text = text.to_string();
        let restoring = thread::Builder::new()
            .name("dictation-paste".into())
            .spawn(move || {
                thread::sleep(PASTE_READ);
                put_back(&text, before);
            });
        match restoring {
            Ok(restoring) => *lock(&self.restoring) = Some(restoring),
            Err(error) => eprintln!("The clipboard could not be put back: {error}"),
        }
        Some(Typed::All)
    }

    /// The pill's window, made if there is none.
    fn pill(&self) -> Option<WebviewWindow> {
        let _making = lock(&self.making);
        if let Some(window) = self.app.get_webview_window(PILL) {
            return Some(window);
        }
        *lock(&self.ready.0) = false;
        create(&self.app)
            .inspect_err(|error| eprintln!("The dictation pill could not be made: {error}"))
            .ok()
    }
}

impl Ports for AppPorts {
    fn settings(&self) -> Value {
        self.app.state::<Shell>().settings()
    }

    fn foreground(&self) -> Option<Target> {
        lock(&self.looker).as_mut()?.front()
    }

    fn can_type(&self) -> bool {
        lock(&self.looker).is_some()
    }

    fn is_own(&self, target: &Target, _source: Source) -> bool {
        target.pid == std::process::id()
    }

    fn blocks_input(&self, target: &Target) -> bool {
        lock(&self.looker)
            .as_mut()
            .is_some_and(|looker| looker.blocks_input(target))
    }

    fn release_own_focus(&self) {
        shell::hide_now(&self.app);
    }

    fn sleep(&self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }

    fn stop_assistant_listening(&self) {
        shell::send(
            &self.app,
            ASSISTANT,
            "assistant:stopListening",
            json!({ "submit": false }),
        );
    }

    fn pause_wake(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    fn mic_active(&self, active: bool) {
        crate::notch::records(crate::notch::Recorder::Dictation, active);
        self.recording.store(active, Ordering::Release);
    }

    fn show_pill(&self, _target: Option<&Target>) -> bool {
        let Some(window) = self.pill() else {
            return false;
        };
        let (flag, waiting) = &self.ready;
        let (ready, _) = waiting
            .wait_timeout_while(lock(flag), READY_WAIT, |ready| !*ready)
            .unwrap_or_else(PoisonError::into_inner);
        if !*ready {
            return false;
        }
        drop(ready);
        if let Err(error) = place(&self.app, &window).and_then(|()| window.show()) {
            eprintln!("The dictation pill could not be shown: {error}");
            return false;
        }
        true
    }

    fn look(&self) -> Value {
        let look = shell::appearance(&self.app);
        let hotkey = self.settings()["hotkeys"]["dictation"]
            .as_str()
            .and_then(Accelerator::parse)
            .filter(|accelerator| {
                self.app
                    .global_shortcut()
                    .is_registered(accelerator.for_system().as_str())
            })
            .map(|accelerator| accelerator.shown());
        json!({ "theme": look["theme"], "accent": look["accent"], "appearanceSeq": look["seq"],
            "hotkey": hotkey })
    }

    fn pill_start(&self, payload: Value) {
        shell::send(&self.app, PILL, "dictation:start", payload);
    }

    fn pill_stop(&self, submit: bool) {
        shell::send(
            &self.app,
            PILL,
            "dictation:stop",
            json!({ "submit": submit }),
        );
    }

    fn pill_status(&self, status: Value) {
        shell::send(&self.app, PILL, "dictation:status", status);
    }

    fn hide_pill(&self) {
        if let Some(window) = self.app.get_webview_window(PILL)
            && let Err(error) = window.hide()
        {
            eprintln!("The dictation pill could not be hidden: {error}");
        }
    }

    fn destroy_pill(&self) {
        *lock(&self.ready.0) = false;
        shell::forget_page(&self.app, PILL);
        if let Some(window) = self.app.get_webview_window(PILL)
            && let Err(error) = window.destroy()
        {
            eprintln!("The dictation pill could not be closed: {error}");
        }
    }

    fn renew_pill(&self) {
        let Some(window) = self.app.get_webview_window(PILL) else {
            return;
        };
        *lock(&self.ready.0) = false;
        shell::forget_page(&self.app, PILL);
        if let Err(error) = window.reload() {
            eprintln!("The dictation pill could not be loaded anew: {error}");
            self.destroy_pill();
        }
    }

    /// The app hears a dictation itself wherever it can listen in the dictation's language; else the pill records it.
    fn hears_itself(&self) -> bool {
        listen::available(&self.app)
            && listening_reads(&self.settings(), self.app.state::<Speech>().hears())
    }

    fn listen(&self, session: u64, _language: &str) -> Result<(), String> {
        let (tell, heard) = mpsc::channel();
        let app = self.app.clone();
        // Typing takes a while and the listening must not wait for it, so the words are taken on their own thread.
        thread::Builder::new()
            .name("dictation-words".into())
            .spawn(move || take_words(&app, session, heard))
            .map_err(|error| error.to_string())?;
        let listening = listen::start(&self.app, Mode::Dictation, move |said| {
            let _ = tell.send(said);
        });
        *lock(&self.hearing) = Some(listening);
        Ok(())
    }

    fn finish_listening(&self) {
        if let Some(listening) = lock(&self.hearing).as_ref() {
            listening.finish();
        }
    }

    fn cancel_listening(&self) {
        *lock(&self.hearing) = None;
    }

    fn escape(&self, armed: bool) {
        escape::dictating(&self.app, armed);
    }

    fn stop_running(&self) {
        self.app.state::<Desk>().stop();
    }

    fn transcribe(&self, samples: &[f32], language: &str) -> Result<String, String> {
        let heard = speech::transcribe(&self.app, samples, Some(language))?;
        Ok(heard["text"].as_str().unwrap_or_default().to_string())
    }

    fn type_text(
        &self,
        _target: &Target,
        text: &str,
        paste: bool,
        go_on: &dyn Fn() -> bool,
    ) -> Typed {
        if paste && let Some(typed) = self.paste(text, go_on) {
            return typed;
        }
        let typed = lock(&self.typist)
            .as_mut()
            .map_or(0, |typist| typist.type_text(text, go_on));
        if typed >= text.chars().count() {
            Typed::All
        } else {
            Typed::Stopped(typed)
        }
    }

    fn copy(&self, text: &str) -> bool {
        copy_text(text)
    }

    fn alarm(&self, ms: u64, alarm: Alarm) {
        let app = self.app.clone();
        let spawned = thread::Builder::new()
            .name("dictation-alarm".into())
            .spawn(move || {
                thread::sleep(Duration::from_millis(ms));
                app.state::<State>().0.expired(alarm);
            });
        if let Err(error) = spawned {
            eprintln!("Dictation cannot keep time: {error}");
        }
    }

    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}
