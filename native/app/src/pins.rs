//! "Pin to screen" (`src/main/studio/pins.ts`): a screenshot in a small window of its own above the others, moved,
//! zoomed, made see-through and, if asked, letting clicks pass through, its picture held in memory until it is closed.
//! A window that lets clicks through is told nothing of the mouse, so the pointer is watched meanwhile: the window takes
//! it again over the lock in its corner.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use beekeeper_core::actions::{Platform, Ticket};
use beekeeper_core::bar::Rect;
use beekeeper_core::pin::{self, Action, Display, Entry};
use beekeeper_platform::screen::png_size;
use beekeeper_platform::{SystemPlatform, guarded};
use serde_json::{Value, json};
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, Wry};

use crate::desk::{self, Desk};
use crate::glow;
use crate::shell::{self, Shell};
use crate::studio;

const PREFIX: &str = "pin-";
/// How often the pointer is looked at while a pin lets clicks through.
const WATCH: Duration = Duration::from_millis(80);

#[derive(Clone)]
struct Pin {
    png: Arc<Vec<u8>>,
    width: u32,
    height: u32,
    scale: f64,
    opacity: f64,
    /// Whether clicks pass through it.
    through: bool,
    /// Whether its window takes the pointer now.
    taking: bool,
}

/// The pinned screenshots, by the labels of their windows.
#[derive(Default)]
pub struct Pins {
    open: Mutex<HashMap<String, Pin>>,
    made: AtomicU32,
    /// Whether the pointer is being watched for the pins that let clicks through.
    watching: AtomicBool,
}

impl Pins {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Pin>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, label: &str) -> Option<Pin> {
        self.lock().get(label).cloned()
    }

    fn through(&self) -> Vec<String> {
        self.lock()
            .iter()
            .filter(|(_, pin)| pin.through)
            .map(|(label, _)| label.clone())
            .collect()
    }
}

/// A monitor as the geometry reads it, in units of `factor` pixels.
fn display(monitor: &Monitor, factor: f64) -> Display {
    let (position, size, work) = (monitor.position(), monitor.size(), monitor.work_area());
    let rect = |x: i32, y: i32, width: u32, height: u32| Rect {
        x: f64::from(x) / factor,
        y: f64::from(y) / factor,
        width: f64::from(width) / factor,
        height: f64::from(height) / factor,
    };
    Display {
        bounds: rect(position.x, position.y, size.width, size.height),
        work_area: rect(
            work.position.x,
            work.position.y,
            work.size.width,
            work.size.height,
        ),
        scale_factor: factor,
    }
}

fn displays(app: &AppHandle, factor: f64) -> tauri::Result<Vec<Display>> {
    Ok(app
        .available_monitors()?
        .iter()
        .map(|monitor| display(monitor, factor))
        .collect())
}

fn bounds_of(window: &WebviewWindow, factor: f64) -> tauri::Result<Rect> {
    let (position, size) = (window.outer_position()?, window.inner_size()?);
    Ok(Rect {
        x: f64::from(position.x) / factor,
        y: f64::from(position.y) / factor,
        width: f64::from(size.width) / factor,
        height: f64::from(size.height) / factor,
    })
}

fn place(window: &WebviewWindow, bounds: Rect, factor: f64) -> tauri::Result<()> {
    let pixels = |value: f64| (value * factor).round();
    let position = PhysicalPosition::new(pixels(bounds.x) as i32, pixels(bounds.y) as i32);
    let size = PhysicalSize::new(
        pixels(bounds.width).max(1.0) as u32,
        pixels(bounds.height).max(1.0) as u32,
    );
    // Twice: a move to a screen of another scaling takes two passes on Windows.
    for _ in 0..2 {
        window.set_position(position)?;
        window.set_size(size)?;
    }
    Ok(())
}

/// Pins `png` on `monitor`: at most 40 % of it, in its middle, each a little down and right of the one before, without
/// taking the keyboard. None is shown once `wanted` says no (Stop, or its preview closed or replaced meanwhile).
pub fn create(
    app: &AppHandle,
    png: Vec<u8>,
    monitor: &Monitor,
    wanted: &dyn Fn() -> bool,
) -> Result<(), String> {
    if !wanted() {
        return Err("Stopped.".to_string());
    }
    let (width, height) = png_size(&png).ok_or("That image could not be used.")?;
    let pins = app.state::<Pins>();
    let factor = monitor.scale_factor();
    let display = display(monitor, factor);
    let image = (f64::from(width), f64::from(height));
    let scale = pin::initial_scale(image.0, image.1, &display);
    let size = pin::window_size(image.0, image.1, scale, factor);
    let label = format!("{PREFIX}{}", pins.made.fetch_add(1, Ordering::SeqCst) + 1);
    let bounds = {
        let mut open = pins.lock();
        let bounds = pin::cascaded(
            size,
            &display,
            u32::try_from(open.len()).unwrap_or_default(),
        );
        let png = Arc::new(png);
        let opacity = 1.0;
        open.insert(
            label.clone(),
            Pin {
                png,
                width,
                height,
                scale,
                opacity,
                through: false,
                taking: true,
            },
        );
        bounds
    };
    let window = studio::overlay(app, &label, "pin/index.html", "Beekeeper pin")
        .and_then(|window| place(&window, bounds, factor).map(|()| window));
    let window = match window {
        Ok(window) => window,
        Err(error) => {
            close(app, &label);
            return Err(error.to_string());
        }
    };
    // Stop, or the preview's closing, may have come while the window was made.
    if !wanted() {
        close(app, &label);
        return Err("Stopped.".to_string());
    }
    if let Err(error) = glow::show_inactive(&window) {
        close(app, &label);
        return Err(error.to_string());
    }
    Ok(())
}

/// What the page shows; the picture is sent once, and an update leaves it as it is.
fn describe(label: &str, pin: &Pin, with_picture: bool) -> Value {
    let image = match with_picture {
        true => format!(
            "data:image/png;base64,{}",
            STANDARD.encode(pin.png.as_slice())
        ),
        false => String::new(),
    };
    json!({
        "id": label,
        "imageUrl": image,
        "width": pin.width,
        "height": pin.height,
        "scale": pin.scale,
        "opacity": pin.opacity,
        "clickThrough": pin.through,
    })
}

/// `pin:getInfo` of the window `label`: null when it has no pin.
pub fn info(app: &AppHandle, label: &str) -> Value {
    app.state::<Pins>()
        .get(label)
        .map_or(Value::Null, |pin| describe(label, &pin, true))
}

/// `pin:action` of the window `label`; `pressed` was taken as the request arrived.
pub fn act(app: &AppHandle, label: &str, input: &Value, pressed: &Ticket) -> Result<Value, String> {
    let action = pin::action(input).ok_or("Invalid input for pin:action")?;
    run(app, label, action, pressed)?;
    Ok(Value::Null)
}

/// Runs `act`, which writes: not once stopped, nor in read-only mode, nor once its pin is closed, also while it
/// waits for the clipboard.
fn write<T>(
    app: &AppHandle,
    label: &str,
    pressed: &Ticket,
    act: impl FnOnce() -> T,
) -> Result<T, String> {
    if app.state::<Shell>().read_only() {
        return Err("Read-only mode is on".to_string());
    }
    if pressed.ended() {
        return Err("Stopped".to_string());
    }
    let (stopped, label) = (pressed.clone(), label.to_string());
    let (closing, app) = (app.clone(), app.clone());
    Ok(guarded(
        move || stopped.ended() || closing.state::<Pins>().get(&label).is_none(),
        move || app.state::<Shell>().read_only(),
        act,
    ))
}

fn run(app: &AppHandle, label: &str, action: Action, pressed: &Ticket) -> Result<(), String> {
    let Some(pin) = app.state::<Pins>().get(label) else {
        return Ok(());
    };
    let platform = app.state::<SystemPlatform>();
    let failed = |error: tauri::Error| error.to_string();
    match action {
        Action::Close => close(app, label),
        Action::Copy => write(app, label, pressed, || platform.copy_image(&pin.png))?
            .map_err(|error| error.message)?,
        Action::Save => {
            let path = write(app, label, pressed, || {
                platform.save_capture(&studio::stem(), &pin.png)
            })?
            .map_err(|error| error.message)?;
            desk::notify(app, "Pinned screenshot saved", &path);
        }
        Action::Opacity(value) => update(app, label, |pin| pin.opacity = value),
        Action::Scale { value, anchor } => zoom(app, label, value, anchor).map_err(failed)?,
        Action::ResetScale => zoom(app, label, 1.0, None).map_err(failed)?,
        Action::ClickThrough(value) => set_through(app, label, value).map_err(failed)?,
        Action::ToggleClickThrough => set_through(app, label, !pin.through).map_err(failed)?,
        // The pointer is watched here.
        Action::Interactive => {}
        Action::Move { x, y } => move_to(app, label, (x, y)).map_err(failed)?,
        Action::Menu => menu(app, label, &pin).map_err(failed)?,
    }
    Ok(())
}

/// Lets clicks pass through the pin, or takes them again. On the main thread, as `look` is, so that neither undoes
/// the other.
fn set_through(app: &AppHandle, label: &str, through: bool) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(label) else {
        return Ok(());
    };
    window.set_ignore_cursor_events(through)?;
    update(app, label, |pin| {
        pin.through = through;
        pin.taking = !through;
    });
    if through {
        watch(app);
    }
    Ok(())
}

/// Looks at the pointer for as long as some pin lets clicks through.
fn watch(app: &AppHandle) {
    if app.state::<Pins>().watching.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(WATCH);
            let pins = app.state::<Pins>();
            {
                let open = pins.lock();
                if !open.values().any(|pin| pin.through) {
                    // Under the lock: one that starts to let clicks through after this is watched anew.
                    pins.watching.store(false, Ordering::SeqCst);
                    break;
                }
            }
            let looking = app.clone();
            if app.run_on_main_thread(move || look(&looking)).is_err() {
                pins.watching.store(false, Ordering::SeqCst);
                break;
            }
        }
    });
}

/// Each pin that lets clicks through takes the pointer while it is over its lock.
fn look(app: &AppHandle) {
    for label in app.state::<Pins>().through() {
        let Some(window) = app.get_webview_window(&label) else {
            continue;
        };
        let Ok(over) = pointer_on_lock(&window) else {
            continue;
        };
        let changed = app
            .state::<Pins>()
            .lock()
            .get_mut(&label)
            .filter(|pin| pin.through && pin.taking != over)
            .map(|pin| pin.taking = over)
            .is_some();
        if changed && let Err(error) = window.set_ignore_cursor_events(!over) {
            eprintln!("A pinned screenshot could not change what its clicks do: {error}");
        }
    }
}

fn pointer_on_lock(window: &WebviewWindow) -> tauri::Result<bool> {
    let factor = window.scale_factor()?;
    let (pointer, position, size) = (
        window.cursor_position()?,
        window.outer_position()?,
        window.inner_size()?,
    );
    let local = (
        (pointer.x - f64::from(position.x)) / factor,
        (pointer.y - f64::from(position.y)) / factor,
    );
    Ok(pin::over_lock(local, f64::from(size.width) / factor))
}

/// Changes the pin and tells its page.
fn update(app: &AppHandle, label: &str, change: impl FnOnce(&mut Pin)) {
    let pin = {
        let pins = app.state::<Pins>();
        let mut open = pins.lock();
        let Some(pin) = open.get_mut(label) else {
            return;
        };
        change(pin);
        pin.clone()
    };
    shell::send(app, label, "pin:update", describe(label, &pin, false));
}

/// Zooms to `value` with the point `anchor` of the window where it is, kept on a screen.
fn zoom(app: &AppHandle, label: &str, value: f64, anchor: Option<(f64, f64)>) -> tauri::Result<()> {
    let (Some(window), Some(pin)) = (
        app.get_webview_window(label),
        app.state::<Pins>().get(label),
    ) else {
        return Ok(());
    };
    let factor = window.scale_factor()?;
    let image = (f64::from(pin.width), f64::from(pin.height));
    let scale = pin::clamp_scale(value, image.0, image.1, factor);
    let next = pin::window_size(image.0, image.1, scale, factor);
    let zoomed = pin::zoomed(bounds_of(&window, factor)?, next, anchor);
    place(
        &window,
        pin::kept_on_screen(zoomed, &displays(app, factor)?),
        factor,
    )?;
    update(app, label, |pin| pin.scale = scale);
    Ok(())
}

/// Moves the window's top left to `target`, kept on a screen.
fn move_to(app: &AppHandle, label: &str, target: (f64, f64)) -> tauri::Result<()> {
    let (Some(window), Some(pin)) = (
        app.get_webview_window(label),
        app.state::<Pins>().get(label),
    ) else {
        return Ok(());
    };
    let factor = window.scale_factor()?;
    let current = bounds_of(&window, factor)?;
    let image = (f64::from(pin.width), f64::from(pin.height));
    let size = (current.width, current.height);
    let moved = pin::moved(size, target, image, pin.scale, &displays(app, factor)?);
    place(&window, moved, factor)
}

/// Closes the pin of the window `label`, or forgets it once the window is gone.
pub fn close(app: &AppHandle, label: &str) {
    if app.state::<Pins>().lock().remove(label).is_none() {
        return;
    }
    if let Some(window) = app.get_webview_window(label)
        && let Err(error) = window.destroy()
    {
        eprintln!("A pinned screenshot could not be closed: {error}");
    }
    shell::forget_page(app, label);
}

/// The labels of the pins' windows.
pub fn labels(app: &AppHandle) -> Vec<String> {
    app.state::<Pins>().lock().keys().cloned().collect()
}

fn close_all(app: &AppHandle) {
    for label in labels(app) {
        close(app, &label);
    }
}

type Item = Box<dyn IsMenuItem<Wry>>;

/// The menu's entries, their ids after the pin's label, as every menu event of the app reaches one handler.
fn items(app: &AppHandle, label: &str, entries: &[Entry]) -> tauri::Result<Vec<Item>> {
    let id = |entry: &str| format!("{label}|{entry}");
    entries
        .iter()
        .map(|entry| {
            Ok(match entry {
                Entry::Item { id: of, label } => {
                    Box::new(MenuItem::with_id(app, id(of), label, true, None::<&str>)?) as Item
                }
                Entry::Check {
                    id: of,
                    label,
                    checked,
                } => Box::new(CheckMenuItem::with_id(
                    app,
                    id(of),
                    label,
                    true,
                    *checked,
                    None::<&str>,
                )?) as Item,
                Entry::Submenu {
                    label: title,
                    entries,
                } => {
                    let items = items(app, label, entries)?;
                    let items: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(Box::as_ref).collect();
                    Box::new(Submenu::with_items(app, title, true, &items)?) as Item
                }
                Entry::Separator => Box::new(PredefinedMenuItem::separator(app)?) as Item,
            })
        })
        .collect()
}

fn menu(app: &AppHandle, label: &str, pin: &Pin) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(label) else {
        return Ok(());
    };
    let count = app.state::<Pins>().lock().len();
    let items = items(
        app,
        label,
        &pin::menu(pin.scale, pin.opacity, pin.through, count),
    )?;
    let items: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(Box::as_ref).collect();
    window.popup_menu(&Menu::with_items(app, &items)?)
}

/// A choice in a pin's menu; other menus' events are left alone.
pub fn menu_event(app: &AppHandle, event: MenuEvent) {
    let Some((label, id)) = event.id().as_ref().split_once('|') else {
        return;
    };
    if !label.starts_with(PREFIX) {
        return;
    }
    if id == "pin:close-all" {
        close_all(app);
        return;
    }
    let Some(action) = pin::chosen(id) else {
        return;
    };
    let pressed = app.state::<Desk>().stops.confirmed();
    let (app, label) = (app.clone(), label.to_string());
    let writes = matches!(action, Action::Copy | Action::Save);
    let act = move || {
        // A closed pin's copy that was held back is not told of.
        if let Err(why) = run(&app, &label, action, &pressed)
            && app.state::<Pins>().get(&label).is_some()
        {
            desk::notify(&app, "Pinned screenshot", &why);
        }
    };
    // Copy and Save write to the clipboard and the disk: off the main thread. The rest stays in its order.
    if writes {
        tauri::async_runtime::spawn_blocking(act);
    } else {
        act();
    }
}
