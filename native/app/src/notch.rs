//! The liquid glass notch (Windows). The bar's page stays the brain, with its window made invisible and click-through
//! (it keeps the keyboard, so typing and Esc work as before): the glass shows what the page shows (`notch:voice`) and
//! the microphone's level, and its clicks go back to the page (`notch:action`). Elsewhere the bar is as before.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::Platform as _;
use beekeeper_platform::SystemPlatform;
use beekeeper_platform::notch::usage::Meter;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(windows)]
mod glass {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};

    use beekeeper_core::panel::{Action, Panel};
    use beekeeper_notch::{Notch, view};
    use serde_json::{Value, json};
    use tauri::{AppHandle, Manager, WebviewWindow};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW,
        GetWindowThreadProcessId, IsWindowVisible, LWA_ALPHA, PostMessageW,
        SetLayeredWindowAttributes, SetWindowLongPtrW, WM_KEYDOWN, WS_EX_LAYERED,
        WS_EX_TRANSPARENT,
    };

    use crate::notch_panel;
    use crate::shell::{self, ASSISTANT, Shell};
    use crate::{desk, escape};

    static GLASS: OnceLock<Notch> = OnceLock::new();
    /// The panel's data and actions, once the glass shows.
    static PANEL: OnceLock<Arc<dyn Panel>> = OnceLock::new();
    /// The glass stopped drawing for good, so the bar stays.
    static BROKEN: AtomicBool = AtomicBool::new(false);
    /// "Copy text from screen" is selecting (`selecting`).
    static SELECTING: AtomicBool = AtomicBool::new(false);
    /// A game fills the screen (`game`).
    static GAME: AtomicBool = AtomicBool::new(false);
    /// The bar window's style before the cloak, to go back to.
    static PLAIN: AtomicIsize = AtomicIsize::new(0);

    /// The app's bar is shown in the glass unless the settings switch it off (`BEEKEEPER_NOTCH=0` too, for tests).
    fn wanted(settings: &Value) -> bool {
        settings["notch"]["enabled"] != false
            && std::env::var_os("BEEKEEPER_NOTCH").is_none_or(|v| v != "0")
    }

    pub fn start(app: &AppHandle) {
        let settings = app.state::<Shell>().settings();
        if !wanted(&settings) {
            return;
        }
        let handle = app.clone();
        let events = Arc::new(move |event| heard(&handle, event));
        let panel = PANEL.get_or_init(|| notch_panel::new(app)).clone();
        match beekeeper_notch::start(panel, events) {
            Ok(notch) => {
                notch.config(config(&settings));
                if GLASS.set(notch).is_ok()
                    && let Some(notch) = GLASS.get()
                {
                    notch_panel::start(app, notch.clone());
                    // Notifications, shelf, clipboard, alerts, games and agents; off this thread, as they read the disk.
                    let app = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        crate::notch_extras::start(&app, notch);
                    });
                }
            }
            Err(error) => eprintln!("The notch could not be shown, so the bar is: {error}"),
        }
    }

    pub fn settings_changed(settings: &Value) {
        if let Some(notch) = GLASS.get() {
            notch.config(config(settings));
            crate::notch_extras::settings_changed(settings);
        }
    }

    /// The glass's settings of `settings`, with what only the app reads of them: the AI agents' bubbles and tab apart
    /// from the agents themselves.
    pub fn glass_config(settings: &Value) -> view::Config {
        let notch = &settings["notch"];
        let mut config = view::Config::from_settings(notch);
        config.bubbles.agents &= notch["bubbleAgents"] != false;
        config.pages.agents &= notch["pageAgents"] != false;
        config
    }

    /// The glass's settings: a panel kept open is not while "Copy text from screen" selects, and over a game nothing
    /// of the screen is captured.
    fn config(settings: &Value) -> view::Config {
        let mut config = glass_config(settings);
        config.pinned &= !SELECTING.load(Ordering::Acquire);
        config.live_glass &= !GAME.load(Ordering::Acquire);
        config
    }

    pub fn selecting(app: &AppHandle, on: bool) {
        if SELECTING.swap(on, Ordering::AcqRel) != on {
            reconfigure(app);
        }
    }

    pub fn game(app: &AppHandle, on: bool) {
        if GAME.swap(on, Ordering::AcqRel) != on {
            reconfigure(app);
        }
    }

    fn reconfigure(app: &AppHandle) {
        if let Some(notch) = GLASS.get() {
            notch.config(config(&app.state::<Shell>().settings()));
        }
    }

    /// Whether the glass shows the bar.
    pub fn shown() -> bool {
        GLASS.get().is_some()
    }

    /// Waits, at most `most`, until the glass's first picture is on the screen.
    pub fn wait_drawn(most: Duration) {
        let until = Instant::now() + most;
        while GLASS.get().is_some_and(|notch| !notch.drawn())
            && !BROKEN.load(Ordering::Acquire)
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Liquid glass along the screen's sides while it is awake, which is the notch's; false where there is no notch to
    /// draw it.
    pub fn rim(on: bool) -> bool {
        let Some(notch) = GLASS.get() else {
            return false;
        };
        notch.rim(on);
        true
    }

    /// The tray's one "Show notch" or "Hide notch" entry, as LiquidNotch's.
    pub fn show_or_hide() {
        let Some(notch) = GLASS.get() else { return };
        if notch.hidden() {
            notch.show();
        } else {
            notch.hide();
        }
    }

    /// A newer version: the notch's menu offers it and the panel's gear gets a dot.
    pub fn update(version: Option<String>) {
        if let Some(notch) = GLASS.get() {
            notch.update(version);
        }
    }

    /// Brings back a notch that its menu hid (LiquidNotch's "Show"): opening it unhides it, and it closes again unless
    /// it is kept open.
    pub fn show_again(app: &AppHandle) {
        let Some(notch) = GLASS.get() else { return };
        // SAFETY: a handle that may be gone, which this answers.
        if unsafe { IsWindowVisible(notch.window() as HWND) } != 0 {
            return;
        }
        notch.open(None);
        if app.state::<Shell>().settings()["notch"]["pinned"] != true {
            notch.close();
        }
    }

    /// Esc for a panel that its keys opened: typed into the glass (a timer's words, a notch called over a full screen)
    /// it goes to the glass, else the panel closes.
    pub fn escape() {
        const VK_ESCAPE: usize = 0x1B;
        let Some(notch) = GLASS.get() else { return };
        // SAFETY: no arguments; the window in front, if any, is asked for its process and class, with their room.
        let front = unsafe { GetForegroundWindow() };
        let mut process = 0;
        let mut class = [0u16; 32];
        let length = unsafe {
            GetWindowThreadProcessId(front, &mut process);
            GetClassNameW(front, class.as_mut_ptr(), class.len() as i32)
        };
        let own = process == std::process::id()
            && String::from_utf16_lossy(&class[..length.max(0) as usize]) == "BeekeeperNotch";
        if own {
            // SAFETY: a key posted to a window of this process.
            unsafe { PostMessageW(front, WM_KEYDOWN, VK_ESCAPE, 0) };
        } else {
            notch.close();
        }
    }

    /// Brings the song's player forward, on the song's own browser tab.
    pub fn open_player() {
        if let Some(panel) = PANEL.get() {
            panel.act(Action::OpenPlayer);
        }
    }

    fn act(app: &AppHandle, action: Value) {
        shell::send(app, ASSISTANT, "notch:action", action);
    }

    /// "Keep open" switched on the glass is saved; off the glass's thread, as it writes the file.
    fn save_pinned(app: &AppHandle, pinned: bool) {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let change = json!({ "notch": { "pinned": pinned } });
            if let Err(error) = shell::change_settings(&app, ASSISTANT, &change) {
                eprintln!("\"Keep open\" could not be saved: {error}");
            }
        });
    }

    fn heard(app: &AppHandle, event: view::Event) {
        // What is on the extras (a notification, the shelf, a clip, an agent, a drop) is theirs.
        let Some(event) = crate::notch_extras::heard(app, event) else {
            return;
        };
        match event {
            view::Event::Button(id) => {
                notch_panel::dismissed(app);
                act(app, json!({ "type": "button", "id": id }));
            }
            view::Event::Cancel => {
                notch_panel::dismissed(app);
                act(app, json!({ "type": "cancel" }));
            }
            view::Event::Listen => act(app, json!({ "type": "listen" })),
            view::Event::Pinned(pinned) => {
                // Esc does not unpin what is kept open on purpose.
                if pinned {
                    escape::panel(app, false);
                }
                save_pinned(app, pinned);
            }
            view::Event::Settings => {
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(error) = crate::preferences::open(&app, Some("notch")) {
                        eprintln!("The settings could not be opened: {error}");
                    }
                });
            }
            view::Event::Broken => uncloak(app),
            view::Event::Hidden(hidden) => shell::notch_hidden(app, hidden),
            view::Event::Update => shell::check_for_updates(app),
            view::Event::Restart => desk::restart(app),
            view::Event::Quit => desk::quit(app),
            view::Event::Alert(id) if notch_panel::clicked(app, id) => {}
            other => eprintln!("The notch asked for what is not built yet: {other:?}"),
        }
    }

    /// `notch:voice`: what the bar's page shows.
    pub fn voice(input: &Value) -> Result<(), String> {
        if let Some(notch) = GLASS.get() {
            let voice = serde_json::from_value(input.clone()).map_err(|error| error.to_string())?;
            notch.voice(voice);
        }
        Ok(())
    }

    /// The microphone's loudness (RMS) while it listens: speech is around 0.02 to 0.2, as the bar's orb scales it.
    pub fn level(rms: f32) {
        if let Some(notch) = GLASS.get() {
            notch.level((rms * 6.0).min(1.0));
        }
    }

    /// Keeps the bar's window out of sight while the glass shows what it says: fully transparent and click-through, so
    /// it keeps running at full speed and keeps the keyboard.
    pub fn cloak(window: &WebviewWindow) {
        if GLASS.get().is_none() || BROKEN.load(Ordering::Acquire) {
            return;
        }
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = hwnd.0;
        // SAFETY: the handle is the bar window's, which lives as long as the app.
        let _ = PLAIN.compare_exchange(
            0,
            unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) },
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        // Also told to Tauri, whose own changes of the window's style would otherwise undo it.
        if let Err(error) = window.set_ignore_cursor_events(true) {
            eprintln!("The bar could not be made click-through: {error}");
        }
        // SAFETY: as above; only its style and alpha change.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let hidden = style | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
            if hidden != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, hidden);
            }
            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        }
    }

    /// The glass is broken for good: the bar shows again, as it was.
    fn uncloak(app: &AppHandle) {
        BROKEN.store(true, Ordering::Release);
        eprintln!("The notch can no longer draw: the bar shows instead");
        let handle = app.clone();
        let shown = app.run_on_main_thread(move || {
            let Some(window) = handle.get_webview_window(ASSISTANT) else {
                return;
            };
            if let Err(error) = window.set_ignore_cursor_events(false) {
                eprintln!("The bar could not take the mouse again: {error}");
            }
            let plain = PLAIN.load(Ordering::Acquire);
            if let Ok(hwnd) = window.hwnd()
                && plain != 0
            {
                // SAFETY: the handle is the bar window's; the style is the one it had before it was cloaked.
                unsafe {
                    SetLayeredWindowAttributes(hwnd.0, 0, 255, LWA_ALPHA);
                    SetWindowLongPtrW(hwnd.0, GWL_EXSTYLE, plain);
                }
            }
        });
        if let Err(error) = shown {
            eprintln!("The bar could not be shown again: {error}");
        }
    }
}

#[cfg(windows)]
pub fn start(app: &AppHandle) {
    glass::start(app);
}

#[cfg(not(windows))]
pub fn start(_: &AppHandle) {}

#[cfg(windows)]
pub fn settings_changed(settings: &Value) {
    glass::settings_changed(settings);
}

#[cfg(not(windows))]
pub fn settings_changed(_: &Value) {}

/// Returns once the glass's first picture is on the screen, or at once without a notch; at most after `most`.
#[cfg(windows)]
pub fn wait_drawn(most: Duration) {
    glass::wait_drawn(most);
}

#[cfg(not(windows))]
pub fn wait_drawn(_: Duration) {}

/// While "Copy text from screen" selects, a panel kept open gets out of the way and comes back after, as in
/// LiquidNotch; the glass alone only hides over it while "hide in full screen" is on.
#[cfg(windows)]
pub fn selecting(app: &AppHandle, on: bool) {
    glass::selecting(app, on);
}

#[cfg(not(windows))]
pub fn selecting(_: &AppHandle, _: bool) {}

/// A game fills the screen, or no longer: nothing of it is captured, also while the notch is called over it.
#[cfg(windows)]
pub fn game(app: &AppHandle, on: bool) {
    glass::game(app, on);
}

/// `notch:voice`.
#[cfg(windows)]
pub fn voice(input: &Value) -> Result<(), String> {
    glass::voice(input)
}

#[cfg(not(windows))]
pub fn voice(_: &Value) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn level(rms: f32) {
    glass::level(rms);
}

#[cfg(not(windows))]
pub fn level(_: f32) {}

#[cfg(windows)]
pub fn cloak(window: &WebviewWindow) {
    glass::cloak(window);
}

#[cfg(not(windows))]
pub fn cloak(_: &WebviewWindow) {}

/// The parts of Beekeeper that record through a web view: the alerts must not take that for another program using the
/// microphone.
#[derive(Debug, Clone, Copy)]
pub enum Recorder {
    Page,
    Dictation,
}

#[cfg(windows)]
pub fn records(who: Recorder, active: bool) {
    crate::notch_extras::records(who, active);
}

#[cfg(not(windows))]
pub fn records(_: Recorder, _: bool) {}

/// The song's drop-down was clicked.
#[cfg(windows)]
pub fn open_player() {
    glass::open_player();
}

/// An installer of `version` is running: the notch says at the next start if it did not take.
#[cfg(windows)]
pub fn updating(app: &AppHandle, version: &str) {
    crate::notch_extras::updating(app, version);
}

#[cfg(not(windows))]
pub fn updating(_: &AppHandle, _: &str) {}

/// `notch:screens`: the screens it can stay on, for the settings.
pub fn screens() -> Value {
    #[cfg(windows)]
    let screens: Vec<Value> = beekeeper_notch::screens()
        .into_iter()
        .map(|(id, name)| json!({ "id": id, "name": name }))
        .collect();
    #[cfg(not(windows))]
    let screens: Vec<Value> = Vec::new();
    json!({ "screens": screens })
}

/// `notch:usage`: what Beekeeper and the programs it runs use now, for the settings.
pub fn usage() -> Value {
    static METER: LazyLock<Mutex<Meter>> = LazyLock::new(Mutex::default);
    let usage = METER.lock().unwrap_or_else(PoisonError::into_inner).read();
    json!({ "cpu": usage.cpu, "mb": usage.mb })
}

/// `notch:status`: which of the notch's shortcuts are not its own, and what this PC has, for the settings.
pub fn status(app: &AppHandle) -> Value {
    let battery = app.state::<SystemPlatform>().battery().ok();
    #[cfg(windows)]
    let (keys, gpu, cpu) = crate::notch_extras::status(app);
    #[cfg(not(windows))]
    let (keys, gpu, cpu) = (json!({}), None::<bool>, None::<bool>);
    json!({
        "keys": keys,
        "battery": battery.map(|battery| battery.has_battery),
        "gpuSensor": gpu,
        "cpuSensor": cpu,
    })
}

#[cfg(windows)]
pub fn shown() -> bool {
    glass::shown()
}

#[cfg(not(windows))]
pub fn shown() -> bool {
    false
}

#[cfg(windows)]
pub fn rim(on: bool) -> bool {
    glass::rim(on)
}

#[cfg(not(windows))]
pub fn rim(_: bool) -> bool {
    false
}

#[cfg(windows)]
pub fn show_again(app: &AppHandle) {
    glass::show_again(app);
}

#[cfg(not(windows))]
pub fn show_again(_: &AppHandle) {}

#[cfg(windows)]
pub fn show_or_hide() {
    glass::show_or_hide();
}

#[cfg(not(windows))]
pub fn show_or_hide() {}

#[cfg(windows)]
pub fn update(version: Option<String>) {
    glass::update(version);
}

#[cfg(not(windows))]
pub fn update(_: Option<String>) {}

#[cfg(windows)]
pub fn escape() {
    glass::escape();
}

#[cfg(not(windows))]
pub fn escape() {}

/// A few words from the notch, as its own toasts.
#[cfg(windows)]
pub fn say(app: &AppHandle, words: &str) {
    crate::notch_extras::say(app, words);
}

#[cfg(not(windows))]
pub fn say(_: &AppHandle, _: &str) {}
