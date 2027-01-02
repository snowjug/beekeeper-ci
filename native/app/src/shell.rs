//! The app around the pages: the assistant's window, the shortcut, the tray and what is said to the pages.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{Platform, Ticket, files_allowed, tool_allowed};
use beekeeper_core::bar::{
    Bar, HIDE_FALLBACK_MS, HideReason, Rect, Work, accent_hex, assistant_bounds, numbered,
    own_voice, pick_screen, theme,
};
use beekeeper_core::dictation::controller::{Cancel, Source};
use beekeeper_core::file_search::Folder;
use beekeeper_core::hotkeys::{
    self, Accelerator, SHORTCUTS, opens_bar, opens_circle, shortcut_of, takes_screenshot,
};
use beekeeper_core::login::{self, LoginItem};
#[cfg(windows)]
use beekeeper_core::notch::clipboard::{Clips, Keeping};
use beekeeper_core::security::own_page;
use beekeeper_core::studio::capture_folder;
use beekeeper_core::{commands, ipc, settings, update};
use beekeeper_platform::SystemPlatform;
use beekeeper_platform::documents::SettingsFile;
use beekeeper_platform::keys::KeyStore;
use beekeeper_platform::seal;
use beekeeper_platform::takeover;
use chrono::Utc;
use serde_json::{Value, json};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent, Wry,
};
#[cfg(not(windows))]
use tauri_plugin_autostart::ManagerExt as _;
#[cfg(not(windows))]
use tauri_plugin_dialog::MessageDialogResult;
use tauri_plugin_dialog::{DialogExt as _, MessageDialogButtons};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::circle::{self, CIRCLE};
use crate::clipboard_watch;
use crate::cloud::{self, CloudKeys};
use crate::desk::{self, Desk};
use crate::dictation;
use crate::escape;
use crate::focus_mode;
use crate::glow;
use crate::latency;
use crate::listen;
use crate::live;
use crate::microphone;
use crate::models::{self, Models};
use crate::notch;
use crate::onboarding::{self, ONBOARDING};
use crate::pins;
use crate::preferences::{self, SETTINGS};
use crate::speech::Speech;
use crate::studio::{self, STUDIO, Studio};
use crate::updates;
use crate::voice;
use crate::wake::Wake;
use crate::watch;
use crate::webviews;
use crate::workflows_page;

pub const ASSISTANT: &str = "assistant";
/// How often a hidden bar is asked whether its page is loaded anew yet.
const RENEW_LOOK: Duration = Duration::from_millis(500);

/// How long after the start the windows that are made ahead of their first use are made.
const PREPARE_AFTER: Duration = Duration::from_secs(2);
/// How long the loading of what would hold the notch back waits for its first picture at most.
const DRAWN_WITHIN: Duration = Duration::from_secs(5);

/// A page that has said it listens gets events at once; until then they wait for it.
#[derive(Default)]
struct Page {
    ready: bool,
    waiting: Vec<(String, Value)>,
}

pub struct Shell {
    started: Instant,
    bar: Mutex<Bar>,
    settings: Mutex<Value>,
    pages: Mutex<HashMap<String, Page>>,
    /// Goes up at each change of the look, so that a page never paints an older one over it.
    looks: AtomicU64,
    /// The bar is off the screen for a picture: losing the keys does not close it.
    aside: AtomicBool,
    /// A private session is on: nothing that is asked is saved in the history.
    private: AtomicBool,
    /// The Electron app's settings file, where there is a folder for it.
    file: Option<SettingsFile>,
    /// A reload of the hidden bar's page is being waited for.
    renewing: AtomicBool,
}

/// Work for the bar's page that may end with something for it to say: its request is answered, or its voice made.
pub struct Replying<'a> {
    bar: &'a Mutex<Bar>,
    work: Work,
    made: bool,
}

impl Replying<'_> {
    /// It made something to say: an answer with words, or a voice's audio.
    pub fn made(&mut self) {
        self.made = true;
    }
}

impl Drop for Replying<'_> {
    fn drop(&mut self) {
        lock(self.bar).request_ended(self.work, self.made);
    }
}

/// A lock that a panic elsewhere cannot make unusable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The Electron app's data folder: the Rust app starts with what the user chose and downloaded there.
fn electron_data() -> Option<PathBuf> {
    // `dirs` gives the folder that Electron calls `appData`: on Windows the known folder, also without %APPDATA%.
    settings::electron_data(std::env::var_os("BEEKEEPER_USER_DATA"), dirs::config_dir())
}

/// This app's data folder (notes, timers, history, memory and models), as About shows it.
pub fn data_folder(app: &AppHandle) -> String {
    app.path()
        .app_data_dir()
        .map(|folder| folder.display().to_string())
        .unwrap_or_default()
}

/// The Electron app's settings file.
fn settings_file() -> Option<SettingsFile> {
    electron_data().map(|folder| SettingsFile::new(folder.join("settings.json")))
}

fn read_settings(file: Option<&SettingsFile>) -> Value {
    let Some(file) = file else {
        return settings::for_native(settings::read_stored(None));
    };
    // While another program holds it, nothing that reaches out, changes or listens.
    let mut read = settings::locked();
    file.read(|stored| read = stored);
    settings::for_native(read)
}

impl Shell {
    pub fn new() -> Self {
        let file = settings_file();
        Shell {
            started: Instant::now(),
            bar: Mutex::new(Bar::default()),
            settings: Mutex::new(read_settings(file.as_ref())),
            file,
            pages: Mutex::new(HashMap::new()),
            looks: AtomicU64::new(1),
            aside: AtomicBool::new(false),
            private: AtomicBool::new(false),
            renewing: AtomicBool::new(false),
        }
    }

    pub fn settings_file(&self) -> Option<&SettingsFile> {
        self.file.as_ref()
    }

    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub fn settings(&self) -> Value {
        lock(&self.settings).clone()
    }

    pub fn read_only(&self) -> bool {
        lock(&self.settings)["guardian"]["readOnly"] == true
    }

    /// Whether a tool that changes files may be used, read in place: it is asked before every file.
    pub fn tool_allowed(&self, switch: &str) -> bool {
        tool_allowed(&lock(&self.settings), switch)
    }

    pub fn private(&self) -> bool {
        self.private.load(Ordering::Acquire)
    }

    /// Whether it was on before.
    pub fn set_private(&self, on: bool) -> bool {
        self.private.swap(on, Ordering::AcqRel)
    }

    /// Whether a request may be saved in the history now.
    pub fn keeps_history(&self) -> bool {
        !self.private() && lock(&self.settings)["privacy"]["saveHistory"] != false
    }

    fn replace_settings(&self, settings: Value) -> Value {
        std::mem::replace(&mut *lock(&self.settings), settings)
    }

    pub fn set_pinned(&self, pinned: bool) {
        lock(&self.bar).set_pinned(pinned);
    }

    /// The bar's page was given the microphone.
    pub fn gave_microphone(&self) {
        lock(&self.bar).gave_microphone();
    }

    /// A reply may be on its way until what is returned is dropped.
    pub fn replying(&self) -> Replying<'_> {
        let work = lock(&self.bar).request_started();
        self.under_way(work)
    }

    /// A voice, a reply's it may be, is being made until what is returned is dropped.
    pub fn voicing(&self) -> Replying<'_> {
        let work = lock(&self.bar).synthesis_started();
        self.under_way(work)
    }

    fn under_way(&self, work: Work) -> Replying<'_> {
        Replying {
            bar: &self.bar,
            work,
            made: false,
        }
    }

    pub fn set_speaking(&self, speaking: bool) {
        lock(&self.bar).set_speaking(speaking);
    }

    /// Whether a reply is on its way or being said. It takes the bar's lock.
    fn busy(&self) -> bool {
        lock(&self.bar).busy()
    }
}

/// The window's script before its page: the role, the events it may receive, and `window.beekeeper`.
pub fn init_script(role: &str) -> String {
    let events = json!(ipc::events_of(role));
    format!(
        "window.__BEEKEEPER__ = {{ role: {}, events: {events} }};\n{}",
        json!(role),
        include_str!("../../ui/bridge.js")
    )
}

/// Sends an event to a window, or keeps it until its page listens.
pub fn send(app: &AppHandle, label: &str, channel: &str, payload: Value) {
    if !ipc::can_receive(ipc::role_of(label), channel) {
        return;
    }
    let shell = app.state::<Shell>();
    {
        let mut pages = lock(&shell.pages);
        let page = pages.entry(label.to_string()).or_default();
        if !page.ready {
            page.waiting.push((channel.to_string(), payload));
            return;
        }
    }
    if let Err(error) = app.emit_to(label, channel, payload) {
        eprintln!("Could not tell {label} of {channel}: {error}");
    }
}

pub fn page_ready(app: &AppHandle, label: &str) {
    // A bar's page that loaded again knows nothing of a conversation: none goes on unheard.
    if label == ASSISTANT {
        live::stop(app, &Value::Null);
    }
    let shell = app.state::<Shell>();
    let waiting = {
        let mut pages = lock(&shell.pages);
        let page = pages.entry(label.to_string()).or_default();
        page.ready = true;
        std::mem::take(&mut page.waiting)
    };
    for (channel, payload) in waiting {
        send(app, label, &channel, payload);
    }
    // A screen that is opened again learns how the wake word is, which it was not there to hear.
    if label == ONBOARDING || label == SETTINGS {
        app.state::<Wake>().tell(app, label);
    }
    // A capture overlay made ahead of its first use rests until then.
    if matches!(label, CIRCLE | STUDIO) {
        webviews::follow(app, label);
    }
}

/// The page is drawn and its start is done.
pub fn page_usable(app: &AppHandle, label: &str) {
    if label == ASSISTANT {
        latency::started("ready");
        // Made now, so that the start does not wait for it.
        glow::create_once(app);
    }
}

fn assistant(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(ASSISTANT)
}

/// A window that is made or loaded anew: what is sent to it waits for its page again.
pub fn forget_page(app: &AppHandle, label: &str) {
    lock(&app.state::<Shell>().pages).remove(label);
}

fn create_assistant(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(
        app,
        ASSISTANT,
        WebviewUrl::App("assistant/index.html".into()),
    )
    .title("Beekeeper")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .visible(false)
    .focused(false)
    .initialization_script(init_script(ASSISTANT))
    // The bar has no frame and stays on top: it shows the app's own pages only, and opens no window.
    .on_navigation(|url| own_page(url.scheme(), url.host_str(), cfg!(windows)))
    .on_new_window(|_, _| NewWindowResponse::Deny)
    .on_permission_request(|webview, kind| {
        microphone::permission(webview.app_handle(), webview.label(), kind)
    })
    .build()?;
    // Else Windows 11 draws a box around the see-through window.
    #[cfg(windows)]
    beekeeper_platform::borderless(window.hwnd()?.0 as isize);
    microphone::prepare(&window);
    Ok(window)
}

/// GU-01: a page that records keeps its stream whatever it is told, so it is hidden and loaded anew, which ends it.
fn revoke_microphone(app: &AppHandle) {
    hide(app, HideReason::Api);
    hide_window(app);
    // At once, whatever it was saying or was given.
    reload_bar_page(app);
    for page in [ONBOARDING, SETTINGS] {
        if let Some(window) = app.get_webview_window(page) {
            forget_page(app, page);
            if let Err(error) = window.reload() {
                eprintln!("The {page} page could not be loaded anew: {error}");
            }
        }
    }
    // Loaded anew, the settings come back where the switch is (kept for the page until it is ready).
    if app.get_webview_window(SETTINGS).is_some() {
        send(
            app,
            SETTINGS,
            "settings:navigate",
            json!({ "section": "guardian" }),
        );
    }
}

/// Puts the window on the screen that the pointer is on, or nearest to it.
fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let cursor = app.cursor_position()?;
    let monitors = app.available_monitors()?;
    let rect = |x: i32, y: i32, width: u32, height: u32| Rect {
        x: f64::from(x),
        y: f64::from(y),
        width: f64::from(width),
        height: f64::from(height),
    };
    let screens: Vec<Rect> = monitors
        .iter()
        .map(|m| {
            let (position, size) = (m.position(), m.size());
            rect(position.x, position.y, size.width, size.height)
        })
        .collect();
    let Some(at) = pick_screen(&screens, cursor.x, cursor.y) else {
        return Ok(());
    };
    let (monitor, screen) = (&monitors[at], screens[at]);
    let work = monitor.work_area();
    let bounds = assistant_bounds(
        screen,
        rect(
            work.position.x,
            work.position.y,
            work.size.width,
            work.size.height,
        ),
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

/// `width` × `height` logical pixels, or as much of it as the main screen holds with a title bar: a 1920 × 1080 screen
/// at 150 % has a work area of only 1280 × 672.
pub fn fitted(app: &AppHandle, width: f64, height: f64) -> (f64, f64) {
    let Ok(Some(monitor)) = app.primary_monitor() else {
        return (width, height);
    };
    let work = monitor
        .work_area()
        .size
        .to_logical::<f64>(monitor.scale_factor());
    fit((width, height), (work.width, work.height))
}

/// Room for the title bar and the window's frame.
fn fit((width, height): (f64, f64), (work_width, work_height): (f64, f64)) -> (f64, f64) {
    (width.min(work_width - 16.0), height.min(work_height - 48.0))
}

/// Runs on the main thread, where every show and hide runs, so that none comes between another's check and its act.
pub fn on_main(app: &AppHandle, act: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || act(&handle)) {
        eprintln!("Beekeeper is closing: {error}");
    }
}

pub fn show(app: &AppHandle, source: &str) {
    show_view(app, source, None);
}

/// Shows the bar, on its notes or timers when `view` names one of them; it does not listen then.
fn show_view(app: &AppHandle, source: &str, view: Option<&str>) {
    latency::start(source);
    let Some(window) = assistant(app) else {
        return;
    };
    let shell = app.state::<Shell>();
    // "This window" is the one that has the keys before the bar takes them.
    if !visible(app) {
        app.state::<SystemPlatform>().note_front();
    }
    if let Err(error) = place(app, &window) {
        eprintln!("The bar could not be placed: {error}");
    }
    lock(&shell.bar).show(shell.now());
    if let Err(error) = window.show() {
        // Nothing is told to listen, or may record, where nothing shows.
        eprintln!("The bar could not be shown: {error}");
        lock(&shell.bar).not_shown();
        return;
    }
    if let Err(error) = window.set_focus() {
        eprintln!("The bar could not take the keyboard: {error}");
    }
    latency::reached("shown");
    notch::cloak(&window);
    // A pack that was installed while Beekeeper runs is heard of before the page listens.
    if let Some(state) = app.state::<Speech>().news_for(ASSISTANT) {
        send(app, ASSISTANT, "speech:state", state);
    }
    // The shortcut, the tray and the wake word open it to be spoken to, where the app can listen or its page can (with a
    // Whisper model, or Azure Speech).
    let listen = view.is_none()
        && matches!(source, "hotkey" | "tray" | "wake")
        && (listen::available(app)
            || app.state::<Speech>().hears()
            || cloud::azure_hears(app, &shell.settings()));
    let mut event = json!({ "listen": listen, "source": source });
    if let Some(view) = view {
        event["view"] = json!(view);
    }
    send(app, ASSISTANT, "assistant:show", event);
    if glow::demo() {
        glow::set(app, true);
    }
}

pub fn hide(app: &AppHandle, reason: HideReason) {
    let shell = app.state::<Shell>();
    let settings = shell.settings();
    let speaks = app.state::<Speech>().speaks() || cloud::speaks(app, &settings);
    let own_voice = own_voice(&settings["voice"], speaks);
    lock(&shell.bar).set_own_voice(own_voice);
    let busy = shell.busy();
    let Some(turn) = lock(&shell.bar).hide(busy) else {
        return;
    };
    // The Cancel of a countdown goes with the bar, however it went, so nothing that counts down to a shutdown stays
    // armed.
    if let Some(desk) = app.try_state::<Desk>() {
        desk.disarm_power();
    }
    send(
        app,
        ASSISTANT,
        "assistant:hide",
        json!({ "reason": reason.name() }),
    );
    // A glow never outlives the bar that listens, nor does its listening, nor a live conversation.
    glow::set(app, false);
    voice::stop(app);
    live::stop(app, &Value::Null);
    // Esc and the hotkey are stops: nothing more of a reply is said.
    if matches!(reason, HideReason::Escape | HideReason::Hotkey) {
        lock(&shell.bar).stop();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(HIDE_FALLBACK_MS));
        on_main(&app, move |app| {
            if lock(&app.state::<Shell>().bar).still_hides(turn) {
                hide_window(app);
            }
        });
    });
}

/// Takes the bar off the screen at once, so that another window can have the keyboard.
pub fn hide_now(app: &AppHandle) {
    if visible(app) {
        hide(app, HideReason::Api);
        hide_window(app);
    }
}

fn hide_window(app: &AppHandle) {
    let Some(window) = assistant(app) else {
        return;
    };
    if let Err(error) = window.hide() {
        eprintln!("The bar could not be hidden: {error}");
    }
    renew_bar_page(app);
}

/// GU-01: a page keeps a stream that it holds, hidden or not. One that recorded is loaded anew once its replies are
/// done (`Bar::renewal`), which ends it.
fn renew_bar_page(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let busy = shell.busy();
    let renewal = lock(&shell.bar).renewal(shell.now(), busy);
    match renewal {
        None => {}
        Some(true) => reload_bar_page(app),
        Some(false) => {
            // One wait at a time, however often the page says that it is hidden.
            if shell.renewing.swap(true, Ordering::AcqRel) {
                return;
            }
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(RENEW_LOOK);
                on_main(&app, |app| {
                    app.state::<Shell>()
                        .renewing
                        .store(false, Ordering::Release);
                    renew_bar_page(app);
                });
            });
        }
    }
}

fn reload_bar_page(app: &AppHandle) {
    lock(&app.state::<Shell>().bar).new_page();
    forget_page(app, ASSISTANT);
    if let Some(window) = assistant(app)
        && let Err(error) = window.reload()
    {
        eprintln!("The page that may record could not be loaded anew: {error}");
    }
}

/// The page has left: the window goes, unless the bar was shown again.
pub fn finish_hide(app: &AppHandle) {
    if !lock(&app.state::<Shell>().bar).visible() {
        hide_window(app);
    }
}

pub fn toggle(app: &AppHandle, source: &str) {
    if visible(app) {
        hide(app, HideReason::Hotkey);
    } else {
        show(app, source);
    }
}

/// Whether the bar is up.
pub fn visible(app: &AppHandle) -> bool {
    lock(&app.state::<Shell>().bar).visible()
}

/// What the bar is painted with (`Appearance`).
pub fn appearance(app: &AppHandle) -> Value {
    let shell = app.state::<Shell>();
    let (seq, mut look) = numbered(&shell.looks, || {
        let general = shell.settings()["general"].clone();
        let chosen = |name: &str| general[name].as_str().unwrap_or_default();
        let dark = assistant(app).is_some_and(|window| matches!(window.theme(), Ok(Theme::Dark)));
        json!({
            "theme": theme(chosen("theme"), dark),
            "accent": accent_hex(chosen("accent"), chosen("accentCustom")),
        })
    });
    look["seq"] = seq.into();
    look
}

/// The pages paint the look of now.
fn repaint(app: &AppHandle) {
    app.state::<Shell>().looks.fetch_add(1, Ordering::SeqCst);
    send(app, ASSISTANT, "theme:changed", appearance(app));
    for page in other_pages(app) {
        send(app, page, "theme:changed", appearance(app));
    }
    for pin in pins::labels(app) {
        send(app, &pin, "theme:changed", appearance(app));
    }
}

fn other_pages(app: &AppHandle) -> impl Iterator<Item = &'static str> {
    ipc::KEPT_PAGES
        .into_iter()
        .filter(|page| app.get_webview_window(page).is_some())
}

/// `settings:update`, also for the tray's wake-word switch: written into the settings file and applied at once; the
/// settings as the window of `role` sees them.
pub fn change_settings(app: &AppHandle, role: &str, patch: &Value) -> Result<Value, String> {
    let shell = app.state::<Shell>();
    let file = shell
        .settings_file()
        .ok_or("There is no folder for the settings.")?;
    let now = Utc::now().timestamp_millis();
    let next = file.change(patch, now, |next| apply_later(app, next))?;
    // Turned on, the wake word gets its model, which it can't listen without.
    if patch["voice"]["wakeWord"] == true {
        app.state::<Wake>().ensure_model(app);
    }
    Ok(view_of(app, role, &settings::for_native(next)))
}

/// The settings as the window of `role` sees them, with the saved speech keys masked (or only whether they are there).
pub fn view_of(app: &AppHandle, role: &str, settings: &Value) -> Value {
    let keys = app.try_state::<CloudKeys>();
    settings::view_for(role, settings, |field| keys.as_ref()?.hint(field, settings))
}

/// Sends every page its part of the settings.
fn tell_views(app: &AppHandle, settings: &Value) {
    send(
        app,
        ASSISTANT,
        "settings:changed",
        view_of(app, ASSISTANT, settings),
    );
    for page in other_pages(app) {
        send(app, page, "settings:changed", view_of(app, page, settings));
    }
}

/// A speech key was saved or removed: every page hears of it, and that of `role` is given the settings.
pub fn keys_changed(app: &AppHandle, role: &str) -> Value {
    let settings = app.state::<Shell>().settings();
    let view = view_of(app, role, &settings);
    on_main(app, move |app| tell_views(app, &settings));
    view
}

/// Applies settings on the main thread, in the order that they are given.
pub fn apply_later(app: &AppHandle, settings: &Value) {
    let settings = settings.clone();
    on_main(app, move |app| apply_settings(app, settings));
}

/// `hotkeys:status`: each shortcut of the settings and whether it is registered.
pub fn hotkey_status(app: &AppHandle) -> Value {
    let settings = app.state::<Shell>().settings();
    let held = |accelerator: &str| app.global_shortcut().is_registered(accelerator);
    hotkeys::status(&settings, held)
}

struct Keys<'a>(&'a AppHandle);

impl hotkeys::Registry for Keys<'_> {
    fn holds(&self, accelerator: &Accelerator) -> bool {
        self.0
            .global_shortcut()
            .is_registered(accelerator.for_system().as_str())
    }

    fn register(&mut self, accelerator: &Accelerator) -> bool {
        self.0
            .global_shortcut()
            .register(accelerator.for_system().as_str())
            .is_ok()
    }

    fn unregister(&mut self, accelerator: &Accelerator) -> bool {
        let accelerator = accelerator.for_system();
        self.0
            .global_shortcut()
            .unregister(accelerator.as_str())
            .inspect_err(|error| {
                eprintln!("The shortcut {accelerator} could not be let go: {error}");
            })
            .is_ok()
    }
}

/// `hotkeys:set`: the shortcut is registered, written into the settings file and applied.
pub fn set_shortcut(app: &AppHandle, id: &str, requested: &str) -> Result<Value, String> {
    let shell = app.state::<Shell>();
    let file = shell
        .settings_file()
        .ok_or("There is no folder for the settings.")?;
    let settings = shell.settings();
    hotkeys::change(&settings, id, requested, &mut Keys(app), |shown| {
        let now = Utc::now().timestamp_millis();
        file.set_shortcut(id, shown, now, |next| apply_later(app, next))
            .map(|_| ())
    })
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    // A pinned screenshot whose window is gone is forgotten.
    if ipc::role_of(window.label()) == "pin" && matches!(event, WindowEvent::Destroyed) {
        pins::close(window.app_handle(), window.label());
    }
    if window.label() == CIRCLE && matches!(event, WindowEvent::Focused(false)) {
        circle::blurred(window.app_handle());
    }
    // Alt+F4 on an overlay closes what it shows, and keeps the window for the next time.
    if let close @ (CIRCLE | STUDIO) = window.label()
        && matches!(
            event,
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
        )
    {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
        }
        match close {
            CIRCLE => circle::window_closed(window.app_handle()),
            _ => studio::window_closed(window.app_handle()),
        }
    }
    if window.label() != ASSISTANT {
        return;
    }
    if matches!(event, WindowEvent::ThemeChanged(_)) {
        repaint(window.app_handle());
    }
    if matches!(event, WindowEvent::Focused(false)) {
        let app = window.app_handle();
        let shell = app.state::<Shell>();
        let hides = !shell.aside.load(Ordering::SeqCst) && lock(&shell.bar).blur_hides(shell.now());
        if hides {
            hide(app, HideReason::Blur);
        }
    }
}

/// Keeps the bar up while something of its own takes the keys; what it returns gives them back to it.
fn keep_bar(app: &AppHandle) -> Box<dyn FnOnce()> {
    lock(&app.state::<Shell>().bar).hold();
    let app = app.clone();
    Box::new(move || {
        let back = app.clone();
        // Behind the loss of the keys that was told meanwhile, which is on the main thread's queue first.
        let _ = app.run_on_main_thread(move || {
            if let Some(bar) = back.get_webview_window(ASSISTANT)
                && bar.is_visible().unwrap_or(false)
            {
                let _ = bar.set_focus();
            }
            lock(&back.state::<Shell>().bar).release();
        });
    })
}

/// A question in a window of the system, which no page can press: true only for the button that does `action`. The bar
/// stays under it.
fn ask_in_a_window(app: &AppHandle, text: &str, action: &str) -> bool {
    let release = keep_bar(app);
    let yes = confirmed_in_a_window(app, text, action);
    release();
    yes
}

/// A question in a window of the system, which no page can press: true only for the button that does `action`.
#[cfg(windows)]
pub fn confirmed_in_a_window(_: &AppHandle, text: &str, action: &str) -> bool {
    beekeeper_platform::ask_ok_cancel("Beekeeper", &format!("{text}\n\nOK: {action}."))
}

/// A question in a window of the system, which no page can press: true only for the button that does `action`.
#[cfg(not(windows))]
pub fn confirmed_in_a_window(app: &AppHandle, text: &str, action: &str) -> bool {
    // macOS gives Return to the first button, so Cancel goes there. Linux answers a closed window with the second.
    let (first, second) = if cfg!(target_os = "macos") {
        ("Cancel", action)
    } else {
        (action, "Cancel")
    };
    let pressed = app
        .dialog()
        .message(text)
        .title("Beekeeper")
        .buttons(MessageDialogButtons::OkCancelCustom(
            first.to_string(),
            second.to_string(),
        ))
        .blocking_show_with_result();
    pressed == MessageDialogResult::Custom(action.to_string())
}

/// Takes Beekeeper's own windows out of a picture of the screen; what it returns brings them back. Windows and macOS
/// can leave them out of the picture where they are; on X11 those that show are hidden a moment.
fn step_aside(app: &AppHandle) -> Box<dyn FnOnce()> {
    let shown: Vec<WebviewWindow> = app
        .webview_windows()
        .into_values()
        .filter(|window| window.is_visible().unwrap_or(false))
        .collect();
    if shown.is_empty() {
        return Box::new(|| {});
    }
    let in_place = cfg!(any(windows, target_os = "macos"));
    if !in_place {
        app.state::<Shell>().aside.store(true, Ordering::SeqCst);
    }
    for window in &shown {
        let gone = if in_place {
            window.set_content_protected(true)
        } else {
            window.hide()
        };
        if let Err(error) = gone {
            eprintln!("Beekeeper may be in the picture: {error}");
        }
    }
    // The screen is drawn without them a moment later.
    #[cfg(windows)]
    {
        // The main thread changes them: once it has answered a question asked after, they are changed.
        if let Some(window) = shown.last() {
            let _ = window.is_visible();
        }
        beekeeper_platform::composed();
    }
    #[cfg(not(windows))]
    std::thread::sleep(Duration::from_millis(if in_place { 100 } else { 250 }));
    let app = app.clone();
    Box::new(move || {
        if in_place {
            for window in &shown {
                let _ = window.set_content_protected(false);
            }
            return;
        }
        on_main(&app, move |app| {
            for window in shown.iter().filter(|window| window.label() != ASSISTANT) {
                let _ = window.show();
            }
            // The bar comes back only if it was not closed meanwhile.
            if visible(app)
                && let Some(window) = assistant(app)
                && let Err(error) = window.show().and_then(|()| window.set_focus())
            {
                eprintln!("The bar could not be shown: {error}");
            }
            app.state::<Shell>().aside.store(false, Ordering::SeqCst);
        });
    })
}

pub fn shortcuts() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, pressed, event| {
            let settings = app.state::<Shell>().settings();
            let is_pressed = |accelerator: &str| {
                accelerator
                    .parse::<Shortcut>()
                    .is_ok_and(|shortcut| shortcut == *pressed)
            };
            // Esc is registered only while a dictation or a capture can be cancelled.
            let esc = escape::is_escape(pressed);
            let dictating = dictation::shortcut(&settings).as_ref() == Some(pressed);
            let screenshot = takes_screenshot(&settings, is_pressed);
            let circling = opens_circle(&settings, is_pressed);
            let opens = opens_bar(&settings, is_pressed);
            if event.state() == ShortcutState::Released {
                // Push-to-talk: the key that opened the bar was let go.
                if opens && !dictating && settings["voice"]["pushToTalk"] == true {
                    on_main(app, |app| {
                        if visible(app) {
                            let submit = json!({ "submit": true });
                            send(app, ASSISTANT, "assistant:stopListening", submit);
                        }
                    });
                }
            } else if esc {
                escape::pressed(app);
            } else if dictating {
                dictation::toggle(app, Source::Hotkey);
            } else if screenshot {
                capture(app);
            } else if circling {
                circle::toggle(app);
            } else if opens {
                on_main(app, |app| toggle(app, "hotkey"));
            }
        })
        .build()
}

/// The capture shortcut and the tray's "Capture screen": Capture Studio's "New capture", without the bar.
fn capture(app: &AppHandle) {
    // Admitted now: a "stop" while it waits for a worker ends it too, and a later one is not overtaken by it.
    let admitted = studio::admit(app, app.state::<Desk>().stops.confirmed());
    let app = app.clone();
    // Off the main thread: taking the picture waits for it to move the windows out of the way.
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(why) = studio::take(&app, admitted) {
            desk::notify(&app, "Screenshot not taken", &why);
        }
    });
}

fn register_shortcut(app: &AppHandle) {
    let settings = app.state::<Shell>().settings();
    for name in SHORTCUTS {
        let Some(accelerator) = shortcut_of(&settings, name) else {
            let chosen = settings["hotkeys"][name].as_str().unwrap_or_default();
            eprintln!("The {name} shortcut is not one that can be registered: {chosen}");
            continue;
        };
        let accelerator = accelerator.for_system();
        // One that `hotkeys:set` has registered already is not asked for again.
        if app.global_shortcut().is_registered(accelerator.as_str()) {
            continue;
        }
        if let Err(error) = app.global_shortcut().register(accelerator.as_str()) {
            eprintln!("The {name} shortcut could not be registered: {error}");
        }
    }
}

/// Says which shortcuts could not be had, if any.
fn tell_taken(app: &AppHandle) {
    if let Some(words) = hotkeys::taken_notice(&hotkey_status(app)) {
        desk::notify(app, "Shortcut not working", &words);
    }
}

/// Lets go of the shortcuts of these settings.
fn unregister_shortcuts(app: &AppHandle, settings: &Value) {
    for name in SHORTCUTS {
        if let Some(accelerator) = shortcut_of(settings, name)
            && app
                .global_shortcut()
                .is_registered(accelerator.for_system().as_str())
            && let Err(error) = app
                .global_shortcut()
                .unregister(accelerator.for_system().as_str())
        {
            eprintln!("The old {name} shortcut could not be let go: {error}");
        }
    }
}

/// The tray's switches, kept in step with the settings, its update item and the notch's Show or Hide.
struct TraySwitches {
    wake: CheckMenuItem<Wry>,
    login: CheckMenuItem<Wry>,
    /// "Keep notch open", while the glass shows.
    keep: Option<CheckMenuItem<Wry>>,
    /// "Show notch" or "Hide notch", while the glass shows.
    #[cfg_attr(not(windows), allow(dead_code))]
    show: Option<MenuItem<Wry>>,
    updates: MenuItem<Wry>,
}

fn wake_word_on(settings: &Value) -> bool {
    settings["voice"]["wakeWord"] == true
}

fn starts_at_login(settings: &Value) -> bool {
    settings["general"]["startWithWindows"] == true
}

fn show_switches(app: &AppHandle, settings: &Value) {
    let Some(switches) = app.try_state::<TraySwitches>() else {
        return;
    };
    let keep = switches.keep.as_ref();
    let keep = keep.map(|keep| (keep, settings["notch"]["pinned"] == true));
    for (switch, on) in [
        (&switches.wake, wake_word_on(settings)),
        (&switches.login, starts_at_login(settings)),
    ]
    .into_iter()
    .chain(keep)
    {
        if let Err(error) = switch.set_checked(on) {
            eprintln!("The tray could not show a setting: {error}");
        }
    }
}

/// The tray's update item names the version that waits, as LiquidNotch's menu does; so do the notch's menu and gear.
pub fn update_offered(app: &AppHandle, state: &Value) {
    notch::update(update::offered(state).map(str::to_owned));
    if let Some(switches) = app.try_state::<TraySwitches>()
        && let Err(error) = switches.updates.set_text(update::menu_label(state))
    {
        eprintln!("The tray could not name the update: {error}");
    }
}

/// The tray's notch item says what a click would do, as LiquidNotch's menu does.
#[cfg(windows)]
pub fn notch_hidden(app: &AppHandle, hidden: bool) {
    on_main(app, move |app| {
        let words = if hidden { "Show notch" } else { "Hide notch" };
        if let Some(switches) = app.try_state::<TraySwitches>()
            && let Some(show) = &switches.show
            && let Err(error) = show.set_text(words)
        {
            eprintln!("The tray could not name the notch's item: {error}");
        }
    });
}

/// "Keep notch open", as the notch's own pin: saved, brought out and said.
fn keep_notch_open(app: &AppHandle) {
    let Some(on) = app
        .try_state::<TraySwitches>()
        .and_then(|switches| switches.keep.as_ref()?.is_checked().ok())
    else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let patch = json!({ "notch": { "pinned": on } });
        if let Err(why) = change_settings(&app, ASSISTANT, &patch) {
            desk::notify(&app, "Beekeeper", &why);
        }
        // Queued after the change is applied.
        on_main(&app, |app| {
            let settings = app.state::<Shell>().settings();
            show_switches(app, &settings);
            let on = settings["notch"]["pinned"] == true;
            if on {
                notch::show_again(app);
            }
            notch::say(app, if on { "Kept open" } else { "Closes by itself" });
        });
    });
}

/// The menu has ticked or cleared the box already: the choice is written as the settings window writes it.
fn switch_setting(
    app: &AppHandle,
    switch: &CheckMenuItem<Wry>,
    section: &'static str,
    field: &'static str,
) {
    let on = switch.is_checked().unwrap_or(false);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let patch = json!({ section: { field: on } });
        if let Err(why) = change_settings(&app, ASSISTANT, &patch) {
            desk::notify(&app, "Beekeeper", &why);
        }
        // Queued after the change is applied: the box shows what holds.
        on_main(&app, |app| {
            show_switches(app, &app.state::<Shell>().settings())
        });
    });
}

/// The system's registration of this app's start at sign-in.
#[cfg_attr(windows, allow(dead_code))]
struct SignIn<'a>(&'a AppHandle);

#[cfg(not(windows))]
impl LoginItem for SignIn<'_> {
    fn is_on(&self) -> bool {
        self.0.autolaunch().is_enabled().unwrap_or(false)
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let autostart = self.0.autolaunch();
        let done = if on {
            autostart.enable()
        } else {
            autostart.disable()
        };
        done.map_err(|error| error.to_string())
    }
}

/// For this user only, as the Electron app registers: the autostart plugin writes it for all users where the app runs
/// elevated, and the uninstaller would leave it there.
#[cfg(windows)]
fn login_entry() -> Result<auto_launch::AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name(crate::LOGIN_NAME)
        .set_app_path(&exe.display().to_string())
        .set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser)
        .build()
        .map_err(|error| error.to_string())
}

#[cfg(windows)]
impl LoginItem for SignIn<'_> {
    fn is_on(&self) -> bool {
        login_entry().is_ok_and(|entry| entry.is_enabled().unwrap_or(false))
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let entry = login_entry()?;
        let done = if on { entry.enable() } else { entry.disable() };
        done.map_err(|error| error.to_string())
    }

    fn turned_off_in_windows(&self) -> bool {
        takeover::login_turned_off(crate::LOGIN_NAME)
    }
}

/// A start at sign-in that was switched off in Windows' own list stays off, and the setting says so: true when it was.
/// A debug build registers nothing.
pub fn sync_login(app: &AppHandle) -> bool {
    let settings = app.state::<Shell>().settings();
    if cfg!(debug_assertions) || !login::turned_off(&settings, &SignIn(app)) {
        return false;
    }
    let patch = json!({ "general": { "startWithWindows": false } });
    if let Err(why) = change_settings(app, SETTINGS, &patch) {
        eprintln!("Start at sign-in couldn't be shown as off: {why}");
    }
    true
}

/// The start at sign-in follows the setting. A debug build registers nothing: it would replace the installed app's.
fn follow_login(app: &AppHandle, settings: &Value) {
    if cfg!(debug_assertions) {
        return;
    }
    if let Err(why) = login::follow(settings, &SignIn(app)) {
        let why = format!("Start at sign-in couldn't be changed: {why}");
        desk::notify(app, "Beekeeper", &why);
    }
}

/// Release builds on Windows take the Electron app's place.
fn takes_over() -> bool {
    cfg!(windows) && !cfg!(debug_assertions)
}

/// Whether the Electron app runs.
#[cfg(windows)]
pub fn electron_runs() -> bool {
    let own = std::env::current_exe().unwrap_or_default();
    takeover::running(|path| takeover::is_electron_app(path, &own))
}

#[cfg(not(windows))]
pub fn electron_runs() -> bool {
    false
}

/// The Electron app saves what it holds back for sure only when it is quit, so it is never ended from here: until it is
/// quit, none of its books are copied. This app says so, and starts again by itself once it is gone.
fn wait_for_the_old_app(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .message("Quit the old Beekeeper: right-click its icon by the clock, then Quit. This one then starts.")
        .title("Beekeeper")
        .buttons(MessageDialogButtons::OkCustom("Not now".to_string()))
        .show(move |_| handle.exit(0));
    let app = app.clone();
    std::thread::spawn(move || {
        while electron_runs() {
            std::thread::sleep(Duration::from_secs(1));
        }
        app.restart();
    });
}

/// The Electron app is not left to start at sign-in (once this app does, if it is to). One that runs anyway may hold the
/// shortcuts: the user is asked to quit it, and they are taken then. Looked at again every minute, as it may also be
/// started later by hand, and would then listen for the wake word too.
#[cfg(windows)]
fn take_over(app: &AppHandle) {
    if !takes_over() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let settings = app.state::<Shell>().settings();
        if !starts_at_login(&settings) || SignIn(&app).is_on() {
            takeover::remove_electron_login();
        }
        let waits = [0, 15].into_iter().chain(std::iter::repeat(60));
        for (look, wait) in waits.enumerate() {
            std::thread::sleep(Duration::from_secs(wait));
            let old = electron_runs();
            if old {
                let why = "The old Beekeeper is running too. Quit it: right-click its icon by the clock, then Quit.";
                desk::notify(&app, "Beekeeper", why);
                while electron_runs() {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
            // The first looks register also where it was quit before they looked: it may have held them while this app
            // started (c-cor 081924 F2).
            if old || look < 3 {
                on_main(&app, move |app| {
                    register_shortcut(app);
                    // What another app holds is said at the first look, and after the old one that held some is quit.
                    if look == 0 || old {
                        tell_taken(app);
                    }
                });
            }
        }
    });
}

#[cfg(not(windows))]
fn take_over(_: &AppHandle) {}

/// The settings window, unless the request that asked for it has ended. It is not built inside an event handler, where
/// WebView2 deadlocks.
fn open_settings(app: &AppHandle, ticket: Option<Ticket>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if ticket.is_some_and(|ticket| ticket.ended()) {
            return;
        }
        if let Err(error) = preferences::open(&app, None) {
            not_opened(&app, "The settings", &error);
        }
    });
}

/// Opens the settings at the page that BEEKEEPER_SETTINGS_PAGE names, to photograph it in CI (debug builds only).
fn show_page_for_a_picture(app: &AppHandle) {
    let Ok(page) = std::env::var("BEEKEEPER_SETTINGS_PAGE") else {
        return;
    };
    if !cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = preferences::open(&app, Some(&page)) {
            not_opened(&app, "The settings", &error);
        }
    });
}

/// Said, as the user was told it is opening, or clicked in the tray and nothing came.
fn not_opened(app: &AppHandle, what: &str, error: &tauri::Error) {
    eprintln!("{what} could not be opened: {error}");
    desk::notify(app, "Beekeeper", &format!("{what} could not be opened."));
}

/// The first-run screen again, from the tray or the settings.
fn open_tour(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = onboarding::open(&app) {
            not_opened(&app, "The welcome tour", &error);
        }
    });
}

/// Settings > Updates, which shows where a look for a newer version stands.
pub(crate) fn check_for_updates(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = preferences::open(&app, Some("updates")) {
            not_opened(&app, "The settings", &error);
        }
        updates::check(&app);
    });
}

fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let search = MenuItem::with_id(app, "circle", "Circle to Search", true, None::<&str>)?;
    let screenshot = MenuItem::with_id(app, "capture", "Capture screen", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start dictation", true, None::<&str>)?;
    let settings = app.state::<Shell>().settings();
    let wake = CheckMenuItem::with_id(
        app,
        "wake",
        "Listen for the wake word",
        true,
        wake_word_on(&settings),
        None::<&str>,
    )?;
    let notes = MenuItem::with_id(app, "notes", "Notes", true, None::<&str>)?;
    let timers = MenuItem::with_id(app, "timers", "Timers", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let tour = MenuItem::with_id(app, "tour", "Welcome tour", true, None::<&str>)?;
    let at_login = CheckMenuItem::with_id(
        app,
        "autostart",
        if cfg!(windows) {
            "Start with Windows"
        } else {
            "Start at login"
        },
        true,
        starts_at_login(&settings),
        None::<&str>,
    )?;
    let newer = MenuItem::with_id(app, "updates", "Check for updates", true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", "Restart Beekeeper", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    // The notch's own items, as in LiquidNotch's menu.
    let notch_items = if notch::shown() {
        let show = MenuItem::with_id(app, "notch-show", "Hide notch", true, None::<&str>)?;
        let keep = CheckMenuItem::with_id(
            app,
            "notch-keep",
            "Keep notch open",
            true,
            settings["notch"]["pinned"] == true,
            None::<&str>,
        )?;
        Some((show, keep, PredefinedMenuItem::separator(app)?))
    } else {
        None
    };
    let separators = [
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
    ];
    let mut items: Vec<&dyn IsMenuItem<Wry>> = vec![
        &open,
        &search,
        &screenshot,
        &dictate,
        &separators[0],
        &notes,
        &timers,
        &wake,
        &settings_item,
        &tour,
        &at_login,
        &newer,
        &separators[1],
    ];
    if let Some((show, keep, after)) = &notch_items {
        items.extend([
            show as &dyn IsMenuItem<Wry>,
            keep as &dyn IsMenuItem<Wry>,
            after as &dyn IsMenuItem<Wry>,
        ]);
    }
    items.extend([
        &restart as &dyn IsMenuItem<Wry>,
        &quit as &dyn IsMenuItem<Wry>,
    ]);
    let menu = Menu::with_items(app, &items)?;
    app.manage(TraySwitches {
        wake,
        login: at_login,
        keep: notch_items.as_ref().map(|(_, keep, _)| keep.clone()),
        show: notch_items.as_ref().map(|(show, ..)| show.clone()),
        updates: newer,
    });
    // Not the default window icon: Tauri takes the largest frame of icon.ico for it, whose detail is lost at tray size.
    let tray = TrayIconBuilder::new()
        .icon(tauri::include_image!("../../assets/icons/icon-32.png"))
        .tooltip("Beekeeper")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => toggle(app, "tray"),
            "circle" => circle::toggle(app),
            "capture" => capture(app),
            "dictate" => dictation::toggle(app, Source::Tray),
            list @ ("notes" | "timers") => show_view(app, "tray", Some(list)),
            "wake" => {
                let wake = &app.state::<TraySwitches>().wake;
                switch_setting(app, wake, "voice", "wakeWord");
            }
            "settings" => open_settings(app, None),
            "tour" => open_tour(app),
            "updates" => check_for_updates(app),
            "autostart" => {
                let login = &app.state::<TraySwitches>().login;
                switch_setting(app, login, "general", "startWithWindows");
            }
            "notch-show" => notch::show_or_hide(),
            "notch-keep" => keep_notch_open(app),
            "restart" => desk::restart(app),
            "quit" => desk::quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Also brings back a notch hidden from its menu, as LiquidNotch's tray does.
                notch::show_again(tray.app_handle());
                toggle(tray.app_handle(), "tray");
            }
        });
    tray.build(app)?;
    Ok(())
}

/// Settings that changed take effect at once: the shortcut, the wake word and what the pages are shown.
pub fn apply_settings(app: &AppHandle, settings: Value) {
    let settings = settings::for_native(settings);
    let old = app.state::<Shell>().replace_settings(settings.clone());
    if old == settings {
        return;
    }
    crate::doctor::settings_changed(app, &old, &settings);
    crate::guardian_page::settings_changed(app, &old, &settings);
    notch::settings_changed(&settings);
    // The Workflows page shows whether they, and their history, are on.
    if old["workflows"] != settings["workflows"] {
        workflows_page::changed(app);
    }
    let changed = |name: &str| old["hotkeys"][name] != settings["hotkeys"][name];
    if SHORTCUTS.iter().any(|name| changed(name)) {
        unregister_shortcuts(app, &old);
        register_shortcut(app);
    }
    app.state::<SystemPlatform>()
        .set_capture_folder(capture_folder(&settings));
    // Only as it is switched off: what "show desktop" keeps while it is off stays through other changes.
    if old["tools"]["windows"] == true && settings["tools"]["windows"] != true {
        app.state::<SystemPlatform>().forget_arrangements();
    }
    // Switched off, the notch's clipboard history is forgotten at once.
    if old["notch"] != settings["notch"]
        && let Some(clips) = app.state::<SystemPlatform>().clipboard_history()
    {
        clips.keeping();
    }
    // A question about a workspace opens nothing once this came, even when it is switched back meanwhile.
    if (settings["tools"]["workspaces"] != true || settings["guardian"]["readOnly"] == true)
        && let Some(desk) = app.try_state::<Desk>()
    {
        desk.halt_workspaces();
    }
    // A clipboard history that was switched off is gone at once.
    clipboard_watch::follow(app);
    app.state::<Wake>().apply(app, &settings);
    let ai = old["ai"] != settings["ai"];
    if (ai || old["guardian"]["autonomy"] != settings["guardian"]["autonomy"])
        && let Some(models) = app.try_state::<Models>()
    {
        if ai {
            models.follow(app, &settings);
        }
        // The setup's switches follow the settings, whichever window changed them (c-wire 085402 F3).
        models::tell(app);
    }
    if old["memory"]["enabled"] != settings["memory"]["enabled"]
        && let Some(desk) = app.try_state::<Desk>()
    {
        desk.forget_shown_memories();
    }
    if starts_at_login(&old) != starts_at_login(&settings) {
        follow_login(app, &settings);
    }
    show_switches(app, &settings);
    if old["voice"]["microphoneAllowed"] != false && settings["voice"]["microphoneAllowed"] == false
    {
        revoke_microphone(app);
        dictation::cancel(app, Cancel::MicOff);
    }
    // Dictation or the microphone switched on: the pill is made ready.
    dictation::warm(app);
    if old["voice"] != settings["voice"] {
        listen::warm(app);
        app.state::<Speech>().warm(app);
    }
    let look = |settings: &Value| {
        ["theme", "accent", "accentCustom"].map(|name| settings["general"][name].clone())
    };
    if look(&old) != look(&settings) {
        repaint(app);
    }
    tell_views(app, &settings);
}

/// The Electron app's saved keys come over once (PRIVACY.md); after a file that cannot be read or a key that cannot be
/// opened, at the next start.
fn import_keys(data: &Path, electron: Option<&Path>, settings: &Value) {
    let marker = data.join("keys-imported");
    let Some(electron) = electron.filter(|_| !marker.exists()) else {
        return;
    };
    let store = KeyStore::new(data.to_path_buf());
    let imported = store.import_electron(electron, settings, |sealed| seal::unseal(sealed).ok());
    let marked = imported.and_then(|saved| {
        fs::create_dir_all(data)?;
        fs::write(&marker, saved.to_string())
    });
    if let Err(error) = marked {
        eprintln!("The old app's keys are taken at the next start: {error}");
    }
}

/// The folders that a file search looks in, by the names that Windows knows them by.
fn user_folders(app: &AppHandle) -> Vec<Folder> {
    let path = app.path();
    [
        ("Documents", path.document_dir()),
        ("Desktop", path.desktop_dir()),
        ("Downloads", path.download_dir()),
        ("Pictures", path.picture_dir()),
    ]
    .into_iter()
    .filter_map(|(name, folder)| {
        Some(Folder {
            name: name.to_string(),
            path: folder.ok()?,
        })
    })
    .collect()
}

/// The notch's clipboard history: what is copied from now on, while it is on and no private session is.
#[cfg(windows)]
fn keep_clipboard(app: &AppHandle) {
    let keeping = app.clone();
    let clips = Arc::new(Clips::new(move || {
        let shell = keeping.state::<Shell>();
        Keeping::of(&shell.settings(), shell.private())
    }));
    if beekeeper_platform::notch::clipboard::watch(clips.clone()) {
        app.state::<SystemPlatform>().clipboard_with(clips);
    } else {
        eprintln!("The clipboard history could not be started.");
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let data = app.path().app_data_dir()?;
    // Where the app downloads and unpacks the speech models.
    let models = data.join("models");
    let keeps_history = app.state::<Shell>().keeps_history();
    // The Electron app's books are copied only while it is not running, so that what it held back is in them.
    if takes_over() && !takeover::taken_over(&data) && electron_runs() {
        wait_for_the_old_app(app);
        return Ok(());
    }
    let (desk, wake_clock) = Desk::open(&data, electron_data().as_deref(), keeps_history);
    if takes_over() {
        let first = !takeover::taken_over(&data);
        let electron = electron_data();
        let books = desk::copied(keeps_history);
        if let Err(error) = takeover::mark_taken_over(&data, electron.as_deref(), books) {
            eprintln!("The old app is waited for again at the next start: {error}");
        }
        let settings = app.state::<Shell>().settings();
        // The settings name the keys' addresses: while another program holds them, the keys wait for the next start.
        let stored = app.state::<Shell>().settings_file().and_then(|file| {
            let mut stored = None;
            file.read(|read| stored = Some(read));
            stored
        });
        if let Some(stored) = stored {
            import_keys(&data, electron.as_deref(), &stored);
        }
        // Once: without a window or a tour, the install would seem to have done nothing.
        if first && let Some(words) = beekeeper_core::setup::welcome(&settings) {
            desk::notify(app, "Beekeeper", words);
        }
    }
    let pictures = app
        .path()
        .picture_dir()
        .or_else(|_| app.path().home_dir().map(|home| home.join("Pictures")))
        .map(|folder| folder.join("Beekeeper"))
        .ok();
    app.manage(
        SystemPlatform::new(data.clone(), pictures)
            .with_workflows(electron_data())
            .with_user_folders(user_folders(app)),
    );
    app.manage(desk);
    app.manage(Studio::default());
    app.manage(pins::Pins::default());
    app.manage(circle::Circle::default());
    app.manage(voice::Voice::default());
    app.manage(escape::Escape::default());
    app.manage(Wake::new(app, &models, electron_data()));
    app.manage(CloudKeys::open(&data));
    app.manage(Speech::open(app, &models, electron_data().as_deref()));
    app.manage(Models::open(app, &data, &models));
    app.manage(updates::Updates::open(app, &data));
    updates::start(app);
    let asking = app.clone();
    app.state::<SystemPlatform>()
        .models_with(move |settings| asking.state::<Models>().providers(&asking, settings));
    // Writing with the clipboard and summaries need words alone: a model that cannot call tools does them too.
    let words = app.clone();
    app.state::<SystemPlatform>()
        .word_models_with(move |settings| words.state::<Models>().word_providers(&words, settings));
    let waiting = app.clone();
    app.state::<SystemPlatform>()
        .pending_with(move |settings| waiting.state::<Models>().pending(settings));
    if app
        .state::<Models>()
        .choose_for_the_old_apps_user(app, electron_data().as_deref())
    {
        let words =
            "I'm downloading a model (1.8 GB) so that I can answer you. Settings > AI can stop it.";
        desk::notify(app, "Beekeeper", words);
    }
    let settings = app.state::<Shell>().settings();
    app.state::<Models>().follow(app, &settings);
    app.state::<Models>().resume(app, &settings);
    app.manage(listen::Ears::new(app, &models));
    app.manage(dictation::state(app));
    let dictating = app.clone();
    app.state::<SystemPlatform>()
        .dictate_with(move || dictation::toggle(&dictating, Source::Voice));
    let preferences = app.clone();
    app.state::<SystemPlatform>()
        .settings_with(move |ticket| open_settings(&preferences, Some(ticket)));
    let circling = app.clone();
    app.state::<SystemPlatform>()
        .circle_with(move || circle::toggle(&circling));
    let copying = app.clone();
    app.state::<SystemPlatform>()
        .circle_copies_with(move || circle::copy_from_screen(&copying));
    #[cfg(windows)]
    keep_clipboard(app);
    // The notch before the bar's web view, which can take seconds to start.
    notch::start(app);
    create_assistant(app)?;
    let windows = app.clone();
    app.state::<SystemPlatform>()
        .step_aside_for_pictures(move || step_aside(&windows));
    let preview = app.clone();
    app.state::<SystemPlatform>()
        .preview_with(move |picture, path| studio::taken(&preview, picture, path));
    let notices = app.clone();
    app.state::<SystemPlatform>()
        .notify_with(move |title, body| desk::notify(&notices, title, body));
    let asks = app.clone();
    app.state::<SystemPlatform>()
        .asks_with(move |question, steps| {
            ask_in_a_window(&asks, &format!("{question}\n\n{steps}"), "Run")
        });
    let keeping = app.clone();
    app.state::<SystemPlatform>()
        .asks_to_keep_with(move |text, ok| ask_in_a_window(&keeping, text, ok));
    let workflows = app.clone();
    app.state::<SystemPlatform>()
        .keeps_workflows_with(move |workflow| workflows_page::keep_new(&workflows, workflow));
    let recording = app.clone();
    app.state::<SystemPlatform>()
        .keeps_runs_with(move |run| workflows_page::record(&recording, run));
    let arranging = app.clone();
    app.state::<SystemPlatform>()
        .hold_while_arranging(move || keep_bar(&arranging));
    let files = app.clone();
    app.state::<SystemPlatform>()
        .files_allowed_while(move || files_allowed(&files.state::<Shell>().settings()));
    let changing = app.clone();
    app.state::<SystemPlatform>()
        .tools_allowed_while(move |switch| changing.state::<Shell>().tool_allowed(switch));
    register_shortcut(app);
    // Where the old app may hold them, `take_over` says it instead.
    if !takes_over() {
        tell_taken(app);
    }
    create_tray(app)?;
    if !sync_login(app) {
        follow_login(app, &app.state::<Shell>().settings());
    }
    take_over(app);
    desk::run_clock(app.clone(), wake_clock);
    focus_mode::run(app.clone());
    clipboard_watch::run(app.clone());
    show_page_for_a_picture(app);
    let platform = app.clone();
    let warm_up = std::thread::Builder::new()
        .name("warm-up".into())
        .spawn(move || {
            notch::wait_drawn(DRAWN_WITHIN);
            commands::warm_up();
            // The first look at the time zone loads the system's calendar, which the first request would wait for.
            let _ = iana_time_zone::get_timezone();
            // The list of apps takes Windows a second or two.
            let _ = platform.state::<SystemPlatform>().installed_apps();
        });
    if let Err(error) = warm_up {
        eprintln!("The first request may be slow: {error}");
    }
    // After the start, which they would slow: the overlays' windows, so that the first screenshot or Circle to Search
    // does not wait for them, and the dictation pill, so that the first dictation does not.
    let overlays = app.clone();
    let prepare = std::thread::Builder::new()
        .name("prepare-overlays".into())
        .spawn(move || {
            std::thread::sleep(PREPARE_AFTER);
            studio::prepare(&overlays);
            circle::prepare(&overlays);
            dictation::warm(&overlays);
            // Also here, should the bar's page never say that it can be used.
            glow::create_once(&overlays);
        });
    if let Err(error) = prepare {
        eprintln!("The first screenshot may be slow: {error}");
    }
    app.state::<SystemPlatform>()
        .set_capture_folder(capture_folder(&app.state::<Shell>().settings()));
    // Hot at sign-in: the wake word, the recogniser and what reads again are loaded before they are asked for, once the
    // notch is drawn, as reading and starting them would hold it back.
    let loading = app.clone();
    let loaded = std::thread::Builder::new()
        .name("load-models".into())
        .spawn(move || {
            notch::wait_drawn(DRAWN_WITHIN);
            let settings = loading.state::<Shell>().settings();
            loading.state::<Wake>().apply(&loading, &settings);
            listen::warm(&loading);
            loading.state::<Speech>().warm(&loading);
        });
    if let Err(error) = loaded {
        eprintln!("The wake word and speech are not loaded yet: {error}");
    }
    if app.state::<Shell>().settings()["onboarding"]["completed"] != true
        && let Err(error) = onboarding::open(app)
    {
        eprintln!("The first-run screen could not be opened: {error}");
    }
    let file = app
        .state::<Shell>()
        .settings_file()
        .map(|file| file.path().to_path_buf());
    if let Some(file) = file {
        watch::run(app.clone(), file);
    }
    latency::started("setup");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_fits_a_small_screen() {
        assert_eq!(
            super::fit((1020.0, 720.0), (1280.0, 672.0)),
            (1020.0, 624.0)
        );
        assert_eq!(super::fit((900.0, 660.0), (1920.0, 1032.0)), (900.0, 660.0));
    }
}
