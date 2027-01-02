//! Circle to Search: the app's overlay page over the frozen screen under the pointer, and what is done with a selection of
//! it (`src/main/circle`). The page shows itself with `circle:ready`; what it asks of a selection is mapped by the core
//! (`circle`), read by Windows' OCR, copied, saved or searched.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use beekeeper_core::actions::{ErrorKind, Picture, Platform, SystemError, Ticket, TimerKind};
use beekeeper_core::bar::{HideReason, Rect};
use beekeeper_core::circle::{self, Crop, Gate, Geometry, Line};
use beekeeper_core::notch::alerts::Alert;
use beekeeper_core::studio::take_picture;
use beekeeper_core::translation::{self, Reading};
use beekeeper_core::vision::{self, Question, Told};
use beekeeper_platform::{SystemPlatform, guarded, ocr, stopping};
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::desk::{self, Desk};
use crate::escape;
use crate::latency;
use crate::models::Models;
use crate::shell::{self, Shell};
use crate::studio;
use crate::webviews;

pub const CIRCLE: &str = "circle";

/// How long the page has to come up, and to leave before the overlay is closed anyway.
const SHOWN_WAIT: Duration = Duration::from_secs(5);
const CLOSE_FALLBACK: Duration = Duration::from_millis(500);
/// How long a lost focus may come back before the overlay closes.
const BLUR_GRACE: Duration = Duration::from_millis(200);

/// Whether an opening was ended: Esc, "stop" or a later opening.
type Ended = Arc<dyn Fn() -> bool + Send + Sync>;

/// The overlay's screen.
struct Open {
    id: String,
    picture: Arc<Picture>,
    geometry: Geometry,
    scale: f64,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    /// Until it is on screen: ended meanwhile, it never is.
    pending: Option<Ended>,
    /// Esc and "stop" since it was asked for, which end what its actions have still to do.
    stop: Ticket,
    /// Told to close: nothing more is done for it.
    leaving: bool,
    /// Done with the first text read of it, in place of the setting's default action.
    auto: Option<&'static str>,
    /// The model that the overlay was told would translate, and whether it runs on this PC.
    translator: Option<(String, bool)>,
    /// What was read of it: the words that looked secret in any reading, which stay held back, and the words of each line
    /// that the overlay was given, the last reading first.
    secrets: HashSet<String>,
    readings: Vec<Reading>,
}

#[derive(Default)]
pub struct Circle {
    open: Mutex<Option<Open>>,
    /// Told when the overlay came on screen or went.
    changed: Condvar,
    /// Held while an overlay is put up or the window is made. The main thread never takes it.
    publishing: Mutex<()>,
    /// Counts the openings: a later one ends the one before.
    asked: AtomicU64,
    /// Counts the questions to a model and their stops: a later one ends the answer before.
    asking: AtomicU64,
    /// Counts the translations and their stops: a later one ends the one before.
    translating: AtomicU64,
}

impl Circle {
    fn lock(&self) -> MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publishing(&self) -> MutexGuard<'_, ()> {
        self.publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The Circle to Search shortcut and "circle to search": opens the overlay, or closes it when it is up.
pub fn toggle(app: &AppHandle) {
    if up(app) {
        cancel(app, "hotkey");
        return;
    }
    raise(app, None);
}

/// "Copy text from screen": the overlay, where the text of what is circled is copied at once. One that is up stays.
pub fn copy_from_screen(app: &AppHandle) {
    if !up(app) {
        raise(app, Some("copy"));
    }
}

fn up(app: &AppHandle) -> bool {
    let circle = app.state::<Circle>();
    let open = circle.lock();
    open.as_ref().is_some_and(|open| open.pending.is_none())
}

fn raise(app: &AppHandle, auto: Option<&'static str>) {
    let circle = app.state::<Circle>();
    latency::start("circle");
    // Taken now: a "stop" or another opening while it waits for a worker ends this one.
    let ticket = app.state::<Desk>().stops.confirmed();
    let asked = circle.asked.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(why) = start(&app, ticket, asked, auto) {
            desk::notify(&app, "Circle to Search could not start", &why);
        }
    });
}

/// Takes the picture and puts the overlay over it, unless `ticket` or a later opening than `asked` ended it.
fn start(
    app: &AppHandle,
    ticket: Ticket,
    asked: u64,
    auto: Option<&'static str>,
) -> Result<(), String> {
    // Esc stops it while there is no overlay of it to close.
    let _escape = escape::Capture::arm(app);
    let ended: Ended = {
        let (app, ticket) = (app.clone(), ticket.clone());
        Arc::new(move || {
            ticket.ended() || app.state::<Circle>().asked.load(Ordering::SeqCst) != asked
        })
    };
    let settings = app.state::<Shell>().settings();
    let platform = app.state::<SystemPlatform>();
    let stopped = ended.clone();
    // Only looked at: read-only mode still lets it, and refuses what would be written.
    let picture = stopping(
        move || stopped(),
        || take_picture(&settings, platform.inner(), &|| false, &*ended),
    )?;
    let Some(picture) = picture else {
        return Ok(());
    };
    latency::reached("screen-read");
    shell::hide(app, HideReason::Api);
    let screen = picture.shows.as_ref().map(|shows| shows.screen);
    let Some(monitor) = studio::monitor_of(app, screen).map_err(|error| error.to_string())? else {
        return Ok(());
    };
    let scale = monitor.scale_factor();
    let size = *monitor.size();
    let id = app.state::<Desk>().new_id();
    let translator = translation::usable(
        app.state::<Models>().word_providers(app, &settings),
        &settings,
        false,
    )
    .into_iter()
    .next()
    .map(|provider| (provider.model, provider.local));
    let open = Open {
        id: id.clone(),
        geometry: Geometry {
            width: f64::from(size.width) / scale,
            height: f64::from(size.height) / scale,
            image_width: picture.width,
            image_height: picture.height,
        },
        picture: Arc::new(picture),
        scale,
        position: *monitor.position(),
        size,
        pending: Some(ended.clone()),
        stop: ticket,
        leaving: false,
        auto,
        translator,
        secrets: HashSet::new(),
        readings: Vec::new(),
    };
    publish(app, open).map_err(|error| error.to_string())?;
    wait_shown(app, &id, &*ended)
}

/// Gives the overlay to the page, unless its opening ended; the page shows it with `circle:ready`.
fn publish(app: &AppHandle, open: Open) -> tauri::Result<()> {
    let circle = app.state::<Circle>();
    let _publishing = circle.publishing();
    let session = describe(app, &open);
    let id = open.id.clone();
    {
        let mut current = circle.lock();
        if open.pending.as_ref().is_some_and(|ended| ended()) {
            return Ok(());
        }
        *current = Some(open);
        // Awake to decode the picture; under the lock, which closing it takes too.
        webviews::wake(app, CIRCLE);
    }
    // A page that is there listens; a new one asks for the session when it starts.
    if app.get_webview_window(CIRCLE).is_some() {
        shell::send(app, CIRCLE, "circle:session", session);
    } else if let Err(error) = create(app) {
        // No page will show it: its picture goes.
        let mut current = circle.lock();
        if current.as_ref().is_some_and(|open| open.id == id) {
            *current = None;
        }
        return Err(error);
    }
    Ok(())
}

/// Waits until the overlay `id` is on screen or ended; one whose page does not come up is closed.
fn wait_shown(app: &AppHandle, id: &str, ended: &dyn Fn() -> bool) -> Result<(), String> {
    let circle = app.state::<Circle>();
    let deadline = Instant::now() + SHOWN_WAIT;
    let mut open = circle.lock();
    loop {
        let pending = open
            .as_ref()
            .is_some_and(|open| open.id == id && open.pending.is_some());
        if !pending {
            return Ok(());
        }
        let late = Instant::now() >= deadline;
        if ended() || late {
            discard(app, &mut open);
            return match late && !ended() {
                true => Err("The overlay did not respond in time.".to_string()),
                false => Ok(()),
            };
        }
        open = circle
            .changed
            .wait_timeout(open, Duration::from_millis(20))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    studio::overlay(
        app,
        CIRCLE,
        "circle/index.html",
        "Beekeeper Circle to Search",
    )
}

/// Makes the window ahead of the first time, which would otherwise wait for it to load.
pub fn prepare(app: &AppHandle) {
    let circle = app.state::<Circle>();
    let _publishing = circle.publishing();
    if app.get_webview_window(CIRCLE).is_none()
        && let Err(error) = create(app)
    {
        eprintln!("Circle to Search's window could not be made ahead: {error}");
    }
}

/// The page's `CircleSession`.
fn describe(app: &AppHandle, open: &Open) -> Value {
    let all = app.state::<Shell>().settings();
    let can_ask = !app.state::<Models>().vision_providers(&all).is_empty();
    let settings = &all["circle"];
    let text = |name: &str, or: &str| settings[name].as_str().unwrap_or(or).to_string();
    json!({
        "id": open.id,
        "imageUrl": format!("data:image/png;base64,{}", STANDARD.encode(&open.picture.png)),
        "width": open.picture.width,
        "height": open.picture.height,
        "scaleFactor": open.scale,
        "display": { "id": 0, "bounds": {
            "x": f64::from(open.position.x) / open.scale, "y": f64::from(open.position.y) / open.scale,
            "width": open.geometry.width, "height": open.geometry.height,
        }},
        "aiAvailable": can_ask,
        "translator": open
            .translator
            .as_ref()
            .map(|(model, local)| json!({ "model": model, "local": local })),
        "defaultAction": open.auto.map_or_else(|| text("defaultAction", "show"), str::to_string),
        "translateTo": text("translateTo", "hi"),
    })
}

/// The channels that only look at the session or move the window; None for any other.
pub fn quick(app: &AppHandle, channel: &str, input: &Value) -> Option<Value> {
    let circle = app.state::<Circle>();
    let mut open = circle.lock();
    Some(match channel {
        "circle:getSession" => open
            .as_ref()
            .map_or(Value::Null, |open| describe(app, open)),
        "circle:ready" => {
            if open
                .as_ref()
                .is_some_and(|open| input["sessionId"] == open.id.as_str())
            {
                put_on_screen(app, &mut open);
            }
            Value::Null
        }
        // The page starts to leave: nothing more is done for it, though it is on screen until its animation ends.
        "circle:closing" => {
            if let Some(current) = open
                .as_mut()
                .filter(|current| input["sessionId"] == current.id.as_str())
            {
                current.leaving = true;
            }
            Value::Null
        }
        // The page closes whatever it shows.
        "circle:close" => {
            discard(app, &mut open);
            Value::Null
        }
        "circle:stopAi" => {
            circle.asking.fetch_add(1, Ordering::SeqCst);
            Value::Null
        }
        "circle:stopTranslate" => {
            circle.translating.fetch_add(1, Ordering::SeqCst);
            Value::Null
        }
        _ => return None,
    })
}

/// The page is ready with the overlay: it is shown over the whole screen, unless its opening ended before it could be.
fn put_on_screen(app: &AppHandle, open: &mut Option<Open>) {
    let ended = open
        .as_ref()
        .and_then(|open| open.pending.as_ref())
        .is_some_and(|ended| ended());
    if ended {
        discard(app, open);
        return;
    }
    let Some(current) = open.as_mut() else {
        return;
    };
    let Some(window) = app.get_webview_window(CIRCLE) else {
        return;
    };
    webviews::wake(app, CIRCLE);
    match show(&window, current.position, current.size) {
        Ok(()) => {
            if current.pending.is_some() {
                latency::reached("circle-shown");
            }
            if current.auto == Some("copy") {
                crate::notch::selecting(app, true);
            }
        }
        Err(error) => {
            eprintln!("Circle to Search could not be shown: {error}");
            // Not taken for up: the next shortcut opens a new one.
            desk::notify(app, "Circle to Search could not start", &error.to_string());
            discard(app, open);
            return;
        }
    }
    current.pending = None;
    app.state::<Circle>().changed.notify_all();
}

fn show(
    window: &WebviewWindow,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
) -> tauri::Result<()> {
    // Twice: a move to a screen of another scaling takes two passes on Windows.
    for _ in 0..2 {
        window.set_position(position)?;
        window.set_size(size)?;
    }
    window.show()?;
    window.set_focus()
}

/// Takes the overlay and its picture away.
fn discard(app: &AppHandle, open: &mut Option<Open>) {
    *open = None;
    app.state::<Circle>().changed.notify_all();
    crate::notch::selecting(app, false);
    match app.get_webview_window(CIRCLE).map(|window| window.hide()) {
        Some(Err(error)) => eprintln!("Circle to Search could not be closed: {error}"),
        _ => webviews::rest(app, CIRCLE),
    }
}

/// The overlay leaves with its animation; one whose page does not answer is closed anyway.
pub fn cancel(app: &AppHandle, reason: &str) {
    let Some(id) = app.state::<Circle>().lock().as_mut().map(|open| {
        open.leaving = true;
        open.id.clone()
    }) else {
        return;
    };
    shell::send(app, CIRCLE, "circle:cancel", json!({ "reason": reason }));
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(CLOSE_FALLBACK);
        shell::on_main(&app, move |app| {
            let circle = app.state::<Circle>();
            let mut open = circle.lock();
            if open.as_ref().is_some_and(|open| open.id == id) {
                discard(app, &mut open);
            }
        });
    });
}

/// Its window was asked to close (Alt+F4) or is gone: so is the overlay, and the next shortcut opens a new one.
pub fn window_closed(app: &AppHandle) {
    let circle = app.state::<Circle>();
    let mut open = circle.lock();
    if open.is_some() {
        discard(app, &mut open);
    }
}

/// The overlay lost the keys: it closes unless it has them back a moment later.
pub fn blurred(app: &AppHandle) {
    let up = app
        .state::<Circle>()
        .lock()
        .as_ref()
        .is_some_and(|open| open.pending.is_none());
    if !up {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(BLUR_GRACE);
        // A list that the page opened takes the keys while it is up, as a `<select>` does on Linux: they come back a
        // moment after it closes.
        let mut listed = false;
        while open_id(&app).is_some() && list_open(&app) {
            listed = true;
            thread::sleep(BLUR_GRACE);
        }
        if listed {
            thread::sleep(BLUR_GRACE);
        }
        let focused = app
            .get_webview_window(CIRCLE)
            .is_some_and(|window| window.is_focused().unwrap_or(false));
        if !focused {
            cancel(&app, "blur");
        }
    });
}

/// Whether a list of the page's is open: GTK holds the input for it.
#[cfg(not(any(windows, target_os = "macos")))]
fn list_open(app: &AppHandle) -> bool {
    let (tell, told) = std::sync::mpsc::channel();
    shell::on_main(app, move |_| {
        let _ = tell.send(gtk::grab_get_current().is_some());
    });
    told.recv_timeout(Duration::from_secs(1)).unwrap_or(false)
}

#[cfg(any(windows, target_os = "macos"))]
fn list_open(_: &AppHandle) -> bool {
    false
}

/// The picture of the overlay that the page asks about.
fn session(app: &AppHandle, input: &Value) -> Result<(Arc<Picture>, Geometry, f64), String> {
    app.state::<Circle>()
        .lock()
        .as_ref()
        .filter(|open| input["sessionId"] == open.id.as_str())
        .map(|open| (open.picture.clone(), open.geometry, open.scale))
        .ok_or_else(|| "Circle to Search is not active.".to_string())
}

fn number(value: &Value) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|number| number.is_finite())
        .ok_or_else(|| "Invalid input".to_string())
}

fn crop_of(geometry: Geometry, rect: &Value) -> Result<Crop, String> {
    let selection = Rect {
        x: number(&rect["x"])?,
        y: number(&rect["y"])?,
        width: number(&rect["width"])?,
        height: number(&rect["height"])?,
    };
    geometry
        .crop(selection)
        .ok_or_else(|| "The selection is outside the screen.".to_string())
}

/// What is read in a part of the picture, placed in the overlay.
fn read(
    picture: &Picture,
    geometry: Geometry,
    scale: f64,
    crop: Crop,
) -> Result<Vec<Line>, SystemError> {
    let factor = circle::upscale(crop, scale);
    let (lines, factor) = ocr::read_text(&picture.png, crop, factor)?;
    Ok(circle::placed(lines, crop, factor, geometry))
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The selection cut out of the picture, as a PNG.
fn cut(app: &AppHandle, input: &Value) -> Result<Vec<u8>, String> {
    let (picture, geometry, _) = session(app, input)?;
    let crop = crop_of(geometry, &input["rect"])?;
    ocr::cut(&picture.png, crop).map_err(|error| error.message)
}

/// The overlay `about` that the request was about when it arrived, the one that `input` names too when it names one:
/// its id and the stops that end what is asked of it.
fn overlay(
    app: &AppHandle,
    about: Option<&str>,
    input: &Value,
) -> Result<(String, Ticket), String> {
    app.state::<Circle>()
        .lock()
        .as_ref()
        .filter(|open| about == Some(open.id.as_str()))
        .filter(|open| {
            input["sessionId"]
                .as_str()
                .is_none_or(|session| session == open.id)
        })
        .map(|open| (open.id.clone(), open.stop.clone()))
        .ok_or_else(|| "Circle to Search is not active.".to_string())
}

/// Whether the overlay `id` is open and not leaving.
fn still_open(app: &AppHandle, id: &str) -> bool {
    app.state::<Circle>()
        .lock()
        .as_ref()
        .is_some_and(|open| open.id == id && !open.leaving)
}

/// "Ask about this": a model that can look at pictures is asked about the selection, and its answer goes to the overlay
/// as it comes, until it is stopped, another question is asked or the overlay goes. Its turn is taken as it is asked, so
/// that a stop while the selection is cut out ends it too.
pub fn ask_ai(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let asked = app.state::<Circle>().asking.fetch_add(1, Ordering::SeqCst) + 1;
    let stream = input["streamId"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 120)
        .ok_or("Invalid input for circle:askAi")?
        .to_string();
    let words = input["question"]
        .as_str()
        .map(str::trim)
        .filter(|words| words.encode_utf16().count() <= 1000)
        .map(str::to_string);
    let (picture, geometry, _) = session(app, input)?;
    let crop = crop_of(geometry, &input["rect"])?;
    let (id, stop) = overlay(app, open_id(app).as_deref(), input)?;
    let app = app.clone();
    thread::spawn(move || {
        let ended = {
            let (app, id) = (app.clone(), id.clone());
            move || {
                stop.ended()
                    || app.state::<Circle>().asking.load(Ordering::SeqCst) != asked
                    || !still_open(&app, &id)
            }
        };
        let mut tell = |told: Told| {
            let mut chunk = match told {
                Told::Delta(delta) => json!({ "delta": delta }),
                Told::Notice(notice) => json!({ "notice": notice }),
                Told::Done => json!({ "done": true }),
                Told::Error(error) => json!({ "error": error }),
            };
            chunk["streamId"] = stream.clone().into();
            shell::send(&app, CIRCLE, "circle:aiChunk", chunk);
        };
        let png = match ocr::cut(&picture.png, crop) {
            Ok(png) if !ended() => png,
            Ok(_) => return,
            Err(error) => return tell(Told::Error(error.message)),
        };
        let settings = app.state::<Shell>().settings();
        let image = format!("data:image/png;base64,{}", STANDARD.encode(&png));
        let question = Question {
            image: &image,
            words: words.as_deref(),
            settings: &settings,
        };
        let platform = app.state::<SystemPlatform>();
        vision::ask(
            app.state::<Models>().vision_providers(&settings),
            &question,
            // Asked again before each model: the settings may have changed while one before it was asked.
            &|provider| {
                let now = app.state::<Shell>().settings();
                app.state::<Models>()
                    .vision_providers(&now)
                    .contains(provider)
                    && vision::may_send(provider, &now)
            },
            |provider, post, line| {
                // Also while the picture is sent: a setting that keeps it here ends the request.
                let stopped = {
                    let (app, provider, ended) = (app.clone(), provider.clone(), ended.clone());
                    move || {
                        ended() || !vision::may_send(&provider, &app.state::<Shell>().settings())
                    }
                };
                guarded(stopped, || false, || platform.post_lines(post, line))
            },
            &ended,
            &mut tell,
        );
    });
    Ok(Value::Null)
}

/// Runs `act` with the gate of the overlay `about` that the request was about when it arrived, the one that `input`
/// names too when it names one (`circle::Gate`). The clipboard's thread asks the gate again before it writes.
fn gated<T>(
    app: &AppHandle,
    about: Option<&str>,
    input: &Value,
    act: impl FnOnce(&Gate<'_>) -> T,
) -> Result<T, String> {
    let (id, stop) = overlay(app, about, input)?;
    let open = {
        let app = app.clone();
        move || still_open(&app, &id)
    };
    let read_only = {
        let app = app.clone();
        move || app.state::<Shell>().read_only()
    };
    let gate = Gate {
        stop: &stop,
        open: &open,
        read_only: &read_only,
    };
    let cancelled = {
        let (stop, open) = (stop.clone(), open.clone());
        move || stop.ended() || !open()
    };
    Ok(guarded(cancelled, read_only.clone(), || act(&gate)))
}

/// The id of the overlay that is open: what a request that arrives now is about.
pub fn open_id(app: &AppHandle) -> Option<String> {
    app.state::<Circle>()
        .lock()
        .as_ref()
        .map(|open| open.id.clone())
}

/// Whether the overlay `about` was raised by "Copy text from screen", which is done once the text is copied.
fn copies_text(app: &AppHandle, about: Option<&str>) -> bool {
    app.state::<Circle>()
        .lock()
        .as_ref()
        .is_some_and(|open| about == Some(open.id.as_str()) && open.auto == Some("copy"))
}

/// A reading that failed, as the page is told it. "Copy text from screen" ends when Windows has no language that it can
/// read, and the notch says where one is added.
fn unread(app: &AppHandle, about: Option<&str>, error: SystemError) -> String {
    if error.kind == ErrorKind::NotFound && copies_text(app, about) {
        app.state::<SystemPlatform>()
            .inner()
            .notch_alert(Alert::cannot_read_text());
        cancel(app, "api");
    }
    error.message
}

/// The channels that read, write or open something; `about` is the overlay that was open when the request arrived.
pub fn answer(
    app: &AppHandle,
    channel: &str,
    input: &Value,
    about: Option<&str>,
) -> Result<Value, String> {
    let platform = app.state::<SystemPlatform>();
    Ok(match channel {
        "circle:ocr" => {
            let started = Instant::now();
            latency::start("ocr");
            let (picture, geometry, scale) = session(app, input)?;
            let crop = crop_of(geometry, &input["rect"])?;
            let lines =
                read(&picture, geometry, scale, crop).map_err(|error| unread(app, about, error))?;
            latency::reached("text-read");
            remember(app, input, &lines, Some(&lines));
            // "Copy text from screen" ends at once with nothing read, as LiquidNotch's selection does.
            if lines.is_empty() && copies_text(app, about) {
                platform.inner().notch_alert(Alert::no_text());
                cancel(app, "api");
            }
            circle::reading(&lines, millis(started))
        }
        "circle:tap" => {
            let started = Instant::now();
            let (picture, geometry, scale) = session(app, input)?;
            let (x, y) = (number(&input["point"]["x"])?, number(&input["point"]["y"])?);
            let band = circle::tap_band(x, y, geometry);
            let crop = geometry
                .crop(band)
                .ok_or("The selection is outside the screen.")?;
            let lines =
                read(&picture, geometry, scale, crop).map_err(|error| unread(app, about, error))?;
            let whole = input["whole"] == "line";
            let picked = circle::tapped(&lines, x, y)
                .and_then(|hit| circle::picked(&lines, hit, whole, geometry));
            // The whole line around the tap is looked at for secrets: the label of a value that is picked stands there.
            remember(
                app,
                input,
                &lines,
                picked.as_ref().map(|(_, picked)| &picked[..]),
            );
            picked.map_or(Value::Null, |(rect, picked)| {
                json!({
                    "rect": circle::rect_json(rect),
                    "result": circle::reading(&picked, millis(started)),
                })
            })
        }
        "circle:copyImage" => {
            let png = cut(app, input)?;
            gated(app, about, input, |gate| {
                circle::copy_image(platform.inner(), gate, &png)
            })??;
            json!(true)
        }
        // The overlay's `app:copyText`: of what was read.
        "app:copyText" => {
            let text = input["text"]
                .as_str()
                .filter(|text| text.encode_utf16().count() <= 100_000)
                .ok_or("Invalid input for app:copyText")?;
            // Windows' line ends, as LiquidNotch copies them.
            let text = match cfg!(windows) {
                true => text.replace("\r\n", "\n").replace('\n', "\r\n"),
                false => text.to_string(),
            };
            let copy_only = copies_text(app, about);
            gated(app, about, input, |gate| {
                circle::copy_text(platform.inner(), gate, &text)
            })??;
            platform.inner().notch_alert(Alert::text_copied(&text));
            if copy_only {
                cancel(app, "api");
            }
            Value::Null
        }
        // A link of an answer.
        "app:openExternal" => {
            let url = input["url"]
                .as_str()
                .ok_or("Invalid input for app:openExternal")?;
            json!(gated(app, about, input, |gate| {
                circle::open_link(platform.inner(), gate, url)
            })??)
        }
        "circle:saveImage" => {
            let png = cut(app, input)?;
            let now = Local::now().naive_local();
            let path = gated(app, about, input, |gate| {
                circle::save_image(platform.inner(), gate, &png, now)
            })??;
            json!({ "path": path })
        }
        "circle:searchImage" => {
            let png = cut(app, input)?;
            json!(gated(app, about, input, |gate| {
                circle::search_image(platform.inner(), gate, &png)
            })??)
        }
        "circle:openText" => {
            let kind = input["kind"].as_str().unwrap_or_default();
            let text = input["text"].as_str().ok_or("Invalid input")?;
            json!(gated(app, about, input, |gate| {
                circle::open_text(platform.inner(), gate, kind, text)
            })??)
        }
        "circle:smartAction" => smart(app, about, input)?,
        _ => return Err(format!("Not in the Rust app yet: {channel}")),
    })
}

/// Keeps what a reading of the overlay that `input` names showed: its secrets, and the words that the overlay was
/// `given`, which may be translated.
fn remember(app: &AppHandle, input: &Value, read: &[Line], given: Option<&[Line]>) {
    let secrets = translation::secrets_of_reading(read);
    let given = given.map(translation::words_by_line);
    let circle = app.state::<Circle>();
    let mut open = circle.lock();
    if let Some(open) = open
        .as_mut()
        .filter(|open| input["sessionId"] == open.id.as_str())
    {
        open.secrets.extend(secrets);
        if let Some(given) = given {
            open.readings.insert(0, given);
            open.readings.truncate(translation::MAX_READINGS);
        }
    }
}

/// A translation as it was asked for: its place among the translations and their stops, and whether a private session
/// was on.
pub struct Translation {
    asked: u64,
    private: bool,
}

/// Admits a translation as it is asked for, before it waits for a worker: a stop from here on ends it.
pub fn admit_translation(app: &AppHandle) -> Translation {
    Translation {
        asked: app
            .state::<Circle>()
            .translating
            .fetch_add(1, Ordering::SeqCst)
            + 1,
        private: app.state::<Shell>().private(),
    }
}

/// "Translate here": the pieces of the selection's text that were read from this capture, but for those that look like
/// they hold a secret, are put to a model, and its answer comes back one for each piece. A later one, or its stop, ends
/// it.
pub fn translate(
    app: &AppHandle,
    about: Option<&str>,
    input: &Value,
    admitted: Translation,
) -> Result<Value, String> {
    let circle = app.state::<Circle>();
    let invalid = "Invalid input for circle:translate";
    let pieces: Vec<String> = serde_json::from_value(input["segments"].clone())
        .ok()
        .filter(|pieces: &Vec<String>| translation::within_limits(pieces))
        .ok_or(invalid)?;
    let language = input["language"]
        .as_str()
        .filter(|code| translation::language(code).is_some())
        .ok_or(invalid)?;
    let (id, stop) = overlay(app, about, input)?;
    let shell = app.state::<Shell>();
    // The language that was picked is offered first the next time; a private session keeps nothing.
    if !admitted.private
        && !shell.private()
        && shell.settings()["circle"]["translateTo"] != language
        && let Err(error) = shell::change_settings(
            app,
            CIRCLE,
            &json!({ "circle": { "translateTo": language } }),
        )
    {
        eprintln!("The language picked for translating was not kept: {error}");
    }
    let secrets_now = || {
        circle
            .lock()
            .as_ref()
            .filter(|open| open.id == id)
            .map(|open| open.secrets.iter().cloned().collect::<Vec<String>>())
    };
    let (readings, on_this_pc) = {
        let open = circle.lock();
        let open = open
            .as_ref()
            .filter(|open| open.id == id)
            .ok_or("Circle to Search is not active.")?;
        let on_this_pc = open.translator.as_ref().is_none_or(|(_, local)| *local);
        (open.readings.clone(), on_this_pc)
    };
    let texts: Vec<String> = pieces
        .iter()
        .map(|piece| translation::spaced(piece))
        .collect();
    let from: Vec<&Reading> = readings
        .iter()
        .filter(|lines| {
            texts
                .iter()
                .all(|text| translation::is_read_from(text, lines))
        })
        .collect();
    let refused = |message: &str| Ok(json!({ "ok": false, "message": message }));
    if from.is_empty() {
        return refused(translation::NOT_READ);
    }
    let held_now = || {
        secrets_now().map(|mut secrets| {
            secrets.extend(translation::secrets_of_pieces(&texts));
            translation::held(&texts, &secrets, &from)
        })
    };
    let held = held_now().ok_or("Circle to Search is not active.")?;
    let sent: Vec<String> = texts
        .iter()
        .enumerate()
        .filter(|(at, _)| !held.contains(at))
        .map(|(_, text)| text.clone())
        .collect();
    if sent.is_empty() {
        return refused(translation::ALL_SECRET);
    }
    let ended = {
        let (app, id, asked) = (app.clone(), id.clone(), admitted.asked);
        move || {
            stop.ended()
                || app.state::<Circle>().translating.load(Ordering::SeqCst) != asked
                || !still_open(&app, &id)
        }
    };
    let settings = shell.settings();
    let models = app.state::<Models>();
    let providers =
        translation::usable(models.word_providers(app, &settings), &settings, on_this_pc);
    if providers.is_empty() {
        return refused("No model can translate now. Add one in Settings > AI.");
    }
    let platform = app.state::<SystemPlatform>();
    let replied = translation::ask(
        &providers,
        &sent,
        translation::language(language).unwrap_or_default(),
        // Asked again before each model: the settings may have changed, or another reading may have shown that
        // something of what would be sent is a secret.
        &|provider| {
            let now = app.state::<Shell>().settings();
            translation::usable(models.word_providers(app, &now), &now, on_this_pc)
                .contains(provider)
                && held_now().is_some_and(|held_now| held_now.is_subset(&held))
        },
        |_, post, line| {
            // Also while the words are sent: any change of the AI settings ends the request.
            let stopped = {
                let (app, ended, ai) = (app.clone(), ended.clone(), settings["ai"].clone());
                move || ended() || app.state::<Shell>().settings()["ai"] != ai
            };
            guarded(stopped, || false, || platform.post_lines(post, line))
        },
        &ended,
    );
    Ok(match replied {
        Ok(replied) => {
            let mut next = replied.translations.into_iter();
            let translations: Vec<Option<String>> = (0..texts.len())
                .map(|at| match held.contains(&at) {
                    true => None,
                    false => next.next().flatten(),
                })
                .collect();
            let mut answer = json!({
                "ok": true,
                "translations": translations,
                "model": replied.model,
                "local": replied.local,
                "cut": replied.cut,
                "held": held.len(),
            });
            if let Some(notice) = replied.notice {
                answer["notice"] = notice.into();
            }
            answer
        }
        Err(message) => json!({ "ok": false, "message": message }),
    })
}

/// A smart action of the read text (`circle:smartAction`).
fn smart(app: &AppHandle, about: Option<&str>, input: &Value) -> Result<Value, String> {
    let kind = input["type"].as_str().ok_or("Invalid input")?;
    let value = input["value"]
        .as_str()
        .filter(|value| value.len() <= 8000)
        .ok_or("Invalid input")?;
    let now = Utc::now().timestamp_millis();
    let smart = circle::smart_action(kind, value, now, &Local);
    let platform = app.state::<SystemPlatform>();
    gated(app, about, input, |gate| {
        circle::perform(platform.inner(), gate, smart, |at, still| {
            remind(app, at, now, still)
        })
    })
}

/// The reminder of a date in the text, unless `still` says no once the list of timers is at hand.
fn remind(app: &AppHandle, at: i64, now: i64, still: &dyn Fn() -> bool) -> bool {
    let desk = app.state::<Desk>();
    desk.reread();
    let added = {
        let mut timers = desk.timers.lock().unwrap_or_else(PoisonError::into_inner);
        still()
            && timers
                .schedule(
                    desk.new_id(),
                    TimerKind::Reminder,
                    at as f64,
                    "Reminder from Circle to Search",
                    now,
                )
                .is_some()
    };
    let saved = added && desk.save();
    if saved {
        desk.wake_clock();
    }
    saved
}
