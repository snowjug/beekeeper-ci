//! Capture Studio's window: the Electron app's page over the screen that was taken, with the picture in memory.
//!
//! A capture's preview comes first: the page gets it and shows it (`studio:ready`) before the picture is copied and
//! saved (`Delivery`), so that the preview never waits for the clipboard or the disk.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use beekeeper_core::actions::{Picture, Ticket};
use beekeeper_core::bar::{HideReason, Rect, pick_screen};
use beekeeper_core::circle::{self, Crop};
use beekeeper_core::ipc as contract;
use beekeeper_core::scroll::engine::ScrollEnd;
use beekeeper_core::scroll::service::{Outcome, Shown, Target, capture};
use beekeeper_core::security::own_page;
use beekeeper_core::studio::{
    Asked, Button, Delivered, Delivery, Dismiss, Press, Preview, SendTo, Session, cancellation,
    copy_read_text, lost_notice, result, save_chosen, search_read_text, sensitive_found,
    take_picture, text_found,
};
use beekeeper_platform::screen::png_size;
use beekeeper_platform::{SystemPlatform, guarded, ocr, picture_of, stopping};
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tauri_plugin_dialog::DialogExt as _;

use crate::desk::{self, Desk};
use crate::escape;
use crate::latency;
use crate::pins;
use crate::shell::{self, Shell};
use crate::webviews;

pub const STUDIO: &str = "studio";

/// How long a capture waits for its preview to be on screen before it is copied and saved all the same.
const SHOWN_WAIT: Duration = Duration::from_secs(2);
/// How long Esc goes on cancelling a preview that was late, before it is let go.
const LATE_WAIT: Duration = Duration::from_secs(10);
/// How often that wait looks whether the capture was ended.
const ENDED_LOOK: Duration = Duration::from_millis(20);

/// Whether a capture was ended: Esc, "stop", the Studio's closing or a later capture.
type Ended = Arc<dyn Fn() -> bool + Send + Sync>;

/// The work area that the Studio covers, and that screen's scaling.
#[derive(Clone, Copy)]
struct Area {
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

/// The preview that the Studio has.
struct Open {
    id: String,
    picture: Arc<Picture>,
    created_at: i64,
    /// The file that a command saved it in already.
    saved: Option<String>,
    area: Area,
    /// Its files: held by the capture while it writes them, then by one button at a time.
    files: Arc<Mutex<Session>>,
    /// Set when the page puts it on screen.
    shown: Arc<AtomicBool>,
    /// Ended before it is on screen, it never is.
    ended: Ended,
    /// Closing by itself: its page's close then ends no capture that is under way.
    expiring: bool,
}

/// The window under the picture, which "Scroll capture" scrolls.
fn target_of(picture: &Picture) -> Option<&Target> {
    picture.shows.as_ref()?.target.as_ref()
}

#[derive(Default)]
pub struct Studio {
    open: Mutex<Option<Open>>,
    /// Told when a preview came on screen or went.
    changed: Condvar,
    /// Held while a preview is put up or the window is made, so that previews reach the page in order and the window
    /// is made once. The main thread never takes it.
    publishing: Mutex<()>,
    /// Closes an idle preview; `dismissal_changed` wakes its clock, which the first preview starts.
    dismiss: Mutex<Dismiss>,
    dismissal_changed: Condvar,
    clock: Once,
    started: OnceLock<Instant>,
}

impl Studio {
    fn lock(&self) -> MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publishing(&self) -> MutexGuard<'_, ()> {
        self.publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn dismiss(&self) -> MutexGuard<'_, Dismiss> {
        self.dismiss.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The milliseconds of the dismiss clock.
    fn now(&self) -> u64 {
        let started = self.started.get_or_init(Instant::now);
        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn dismissal(&self, change: impl FnOnce(&mut Dismiss, u64)) {
        change(&mut self.dismiss(), self.now());
        self.dismissal_changed.notify_all();
    }
}

/// The preview does not close by itself while another capture runs.
struct Held(AppHandle);

impl Held {
    fn new(app: &AppHandle) -> Self {
        app.state::<Studio>().dismissal(|dismiss, _| dismiss.hold());
        Held(app.clone())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0
            .state::<Studio>()
            .dismissal(|dismiss, now| dismiss.release(now));
    }
}

/// How long the page has to leave before an idle preview is closed anyway (`CLOSE_FALLBACK_MS`).
const CLOSE_FALLBACK: Duration = Duration::from_millis(500);

/// Starts the idle time of the preview that the page shows (`capture.dismissAfterSeconds`).
fn arm(app: &AppHandle, id: &str) {
    let seconds = app.state::<Shell>().settings()["capture"]["dismissAfterSeconds"]
        .as_u64()
        .unwrap_or(0);
    let studio = app.state::<Studio>();
    studio.clock.call_once(|| {
        let app = app.clone();
        let clock = thread::Builder::new()
            .name("studio-dismiss".into())
            .spawn(move || run_dismissal(&app));
        if let Err(error) = clock {
            eprintln!("The preview will not close by itself: {error}");
        }
    });
    studio.dismissal(|dismiss, now| dismiss.arm(id, seconds, now));
}

/// Closes each preview whose idle time is over, until the app ends.
fn run_dismissal(app: &AppHandle) {
    let studio = app.state::<Studio>();
    let mut dismiss = studio.dismiss();
    loop {
        let now = studio.now();
        if let Some(id) = dismiss.fire(now) {
            drop(dismiss);
            expire(app, id);
            dismiss = studio.dismiss();
            continue;
        }
        let changed = &studio.dismissal_changed;
        dismiss = match dismiss.wait(now) {
            Some(ms) => {
                changed
                    .wait_timeout(dismiss, Duration::from_millis(ms))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => changed
                .wait(dismiss)
                .unwrap_or_else(PoisonError::into_inner),
        };
    }
}

/// Whether the preview of this session is the one that is open.
fn is_open(open: &Option<Open>, id: &str) -> bool {
    open.as_ref().is_some_and(|open| open.id == id)
}

/// The files of the preview that the page asks about, if it is the one that is open.
fn files_of(app: &AppHandle, input: &Value) -> Option<Arc<Mutex<Session>>> {
    let studio = app.state::<Studio>();
    let open = studio.lock();
    open.as_ref()
        .filter(|open| input["sessionId"] == open.id.as_str())
        .map(|open| open.files.clone())
}

/// Waits while the capture still writes them, or another button works on them.
fn lock_files(files: &Mutex<Session>) -> MutexGuard<'_, Session> {
    files.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The idle preview leaves as it does on Esc; one whose page does not answer is closed anyway.
fn expire(app: &AppHandle, id: String) {
    {
        let studio = app.state::<Studio>();
        let mut open = studio.lock();
        match open.as_mut().filter(|open| open.id == id) {
            Some(open) => open.expiring = true,
            None => return,
        }
    }
    let cancel = json!({ "reason": "api", "sessionId": id });
    shell::send(app, STUDIO, "studio:cancel", cancel);
    thread::sleep(CLOSE_FALLBACK);
    shell::on_main(app, move |app| {
        let studio = app.state::<Studio>();
        let mut open = studio.lock();
        if is_open(&open, &id) {
            close(app, &mut open);
        }
    });
}

/// Its window was asked to close (Alt+F4) or is gone: the preview closes, as when the user closes it.
pub fn window_closed(app: &AppHandle) {
    let studio = app.state::<Studio>();
    let mut open = studio.lock();
    if open.is_some() {
        close(app, &mut open);
    }
}

/// Closes the open preview. One that the user closes also ends a capture that is under way; one that closed by itself
/// ends none, which would be a new capture that was asked for meanwhile.
fn close(app: &AppHandle, open: &mut Option<Open>) {
    let by_user = open.as_ref().is_some_and(|open| !open.expiring);
    discard(app, open);
    // A "New capture" that still runs does not bring it back.
    if by_user {
        app.state::<SystemPlatform>().captures().close();
    }
}

/// Takes the preview off the screen.
fn discard(app: &AppHandle, open: &mut Option<Open>) {
    *open = None;
    let studio = app.state::<Studio>();
    studio.dismissal(|dismiss, _| dismiss.disarm());
    studio.changed.notify_all();
    match app.get_webview_window(STUDIO).map(|window| window.hide()) {
        Some(Err(error)) => eprintln!("The preview could not be closed: {error}"),
        _ => webviews::rest(app, STUDIO),
    }
}

/// A screenshot that a command took and saved: it is previewed and copied as the settings say.
pub fn taken(app: &AppHandle, picture: &Picture, path: &str) {
    let platform = app.state::<SystemPlatform>();
    // A capture that was asked for since it was taken keeps the Studio.
    let Some(asked) = platform.captures().follow(picture.asked) else {
        return;
    };
    let ticket = app.state::<Desk>().stops.confirmed();
    let app = app.clone();
    let picture = picture.clone();
    let path = path.to_string();
    // Off the command's thread, whose answer does not wait for the preview.
    tauri::async_runtime::spawn_blocking(move || {
        let ended = ending(&app, ticket.clone(), asked);
        let shell = app.state::<Shell>();
        let platform = app.state::<SystemPlatform>();
        let settings = shell.settings();
        let read_only = || shell.read_only();
        let delivery = Delivery {
            settings: &settings,
            platform: platform.inner(),
            captures: platform.captures(),
            asked,
            read_only: &read_only,
            ended: &*ended,
        };
        let (delivered, opened) = if settings["capture"]["openStudio"] == false {
            let cancelled = ended.clone();
            let delivered = writing_under_guard(
                &app,
                move || cancelled(),
                || delivery.unseen(&picture, None),
            );
            (delivered, None)
        } else {
            let arriving = Arriving {
                picture,
                saved: Some(path),
                stop: ticket,
                ended: ended.clone(),
            };
            let (delivered, opened) = preview(&app, delivery, arriving, None, ());
            (delivered, Some(opened))
        };
        report(&app, delivered, opened.as_deref());
    });
}

/// Runs `act`, which writes for the Studio: not once `cancelled`, nor in read-only mode, which the clipboard's own
/// thread asks again right before it writes.
fn writing_under_guard<T>(
    app: &AppHandle,
    cancelled: impl Fn() -> bool + Send + Sync + 'static,
    act: impl FnOnce() -> T,
) -> T {
    let app = app.clone();
    guarded(cancelled, move || app.state::<Shell>().read_only(), act)
}

/// Whether the capture `asked` for ends: by Esc or "stop" (`ticket`), the Studio's closing or a later capture.
fn ending(app: &AppHandle, ticket: Ticket, asked: Asked) -> Ended {
    let app = app.clone();
    Arc::new(move || ticket.ended() || app.state::<SystemPlatform>().captures().ended(asked))
}

/// What could not be kept of a capture is told; `preview` is the id of its preview, if it has one.
fn report(app: &AppHandle, delivered: Delivered, preview: Option<&str>) {
    match delivered {
        Delivered::Kept { unsaved: true, .. } => {
            desk::notify(app, "Screenshot not saved", "Use Save in the preview.");
        }
        Delivered::LeftBehind(path) => desk::notify(app, "A screenshot was left behind", &path),
        Delivered::Lost => {
            let open = app
                .state::<Studio>()
                .lock()
                .as_ref()
                .map(|open| (open.id.clone(), open.shown.load(Ordering::SeqCst)));
            let open = open.as_ref().map(|(id, shown)| (id.as_str(), *shown));
            let (title, body) = lost_notice(open, preview);
            desk::notify(app, title, body);
        }
        Delivered::Kept { .. } | Delivered::Ended => {}
    }
}

/// A capture whose picture is there, on its way to the preview.
struct Arriving {
    picture: Picture,
    /// Its file, when a command saved it already.
    saved: Option<String>,
    /// Esc and "stop", which cancel what is still to be written even once it is on screen.
    stop: Ticket,
    ended: Ended,
}

/// Puts up the preview of a capture, then copies and saves it as the settings say (`Delivery::previewed`). Its files are
/// held until they are written, so that no button of the preview writes them twice or has its copy overwritten.
/// `holds` are let go once it is on screen, or given up on. Gives how it went, and the preview's id.
fn preview(
    app: &AppHandle,
    delivery: Delivery<'_>,
    arriving: Arriving,
    name: Option<&str>,
    holds: impl Send + 'static,
) -> (Delivered, String) {
    let Arriving {
        picture,
        saved,
        stop,
        ended,
    } = arriving;
    let picture = Arc::new(picture);
    let session = Session::new(
        app.state::<Desk>().new_id(),
        picture.clone(),
        saved.clone(),
        Utc::now().timestamp_millis(),
    );
    let (id, created_at) = (session.id.clone(), session.created_at);
    let opened = id.clone();
    let files = Arc::new(Mutex::new(session));
    let mut writing = lock_files(&files);
    let shown = Arc::new(AtomicBool::new(false));
    let cancelled = cancellation(stop, shown.clone(), ended.clone());
    let delivery = Delivery {
        ended: &cancelled,
        ..delivery
    };
    let preview = || {
        let screen = picture.shows.as_ref().map(|shows| shows.screen);
        let pending = (shown.clone(), ended.clone());
        let up = match area_for(app, screen) {
            Ok(Some(area)) => put_up(
                app,
                Open {
                    id,
                    picture: picture.clone(),
                    created_at,
                    saved,
                    area,
                    files: files.clone(),
                    shown: shown.clone(),
                    ended,
                    expiring: false,
                },
            ),
            Ok(None) => Preview::Late,
            Err(error) => {
                eprintln!("The preview could not be opened: {error}");
                Preview::Late
            }
        };
        match up {
            // The page may still bring it up: Esc goes on cancelling it meanwhile.
            Preview::Late => {
                let (app, id, (shown, ended)) = (app.clone(), opened.clone(), pending);
                tauri::async_runtime::spawn_blocking(move || {
                    wait_shown(&app, &id, &shown, &*ended, LATE_WAIT);
                    drop(holds);
                });
            }
            Preview::Shown | Preview::Dropped => drop(holds),
        }
        up
    };
    let delivered = writing_under_guard(app, cancelled.clone(), || {
        delivery.previewed(&picture, name, preview)
    });
    if let Delivered::Kept {
        saved: Some(path), ..
    } = &delivered
    {
        writing.saved = Some(path.clone());
    }
    (delivered, opened)
}

/// Gives the preview to the page and waits until it is on screen.
fn put_up(app: &AppHandle, preview: Open) -> Preview {
    let id = preview.id.clone();
    let (shown, ended) = (preview.shown.clone(), preview.ended.clone());
    if let Err(error) = publish(app, preview) {
        eprintln!("The preview could not be opened: {error}");
        return Preview::Late;
    }
    wait_shown(app, &id, &shown, &*ended, SHOWN_WAIT)
}

/// Gives the preview to the page, unless its capture ended; the page shows it with `studio:ready`.
fn publish(app: &AppHandle, preview: Open) -> tauri::Result<()> {
    let studio = app.state::<Studio>();
    let _publishing = studio.publishing();
    let session = describe(app, &preview);
    {
        let mut current = studio.lock();
        // Closing takes this lock too: what ended meanwhile does not come back.
        if (preview.ended)() {
            return Ok(());
        }
        *current = Some(preview);
        studio.dismissal(|dismiss, _| dismiss.disarm());
        // Awake to decode the picture; under the lock, which closing it takes too.
        webviews::wake(app, STUDIO);
    }
    studio.changed.notify_all();
    // A page that is there listens; a new one asks for the session when it starts.
    if !made_window(app)? {
        shell::send(app, STUDIO, "studio:session", session);
    }
    Ok(())
}

/// Waits until the preview `id` is `shown`, or never will be, for at most `wait`.
fn wait_shown(
    app: &AppHandle,
    id: &str,
    shown: &AtomicBool,
    ended: &dyn Fn() -> bool,
    wait: Duration,
) -> Preview {
    let studio = app.state::<Studio>();
    let deadline = Instant::now() + wait;
    let mut open = studio.lock();
    loop {
        if shown.load(Ordering::SeqCst) {
            return Preview::Shown;
        }
        if ended() {
            if is_open(&open, id) {
                discard(app, &mut open);
            }
            return Preview::Dropped;
        }
        // Taken off the screen before it was on it, as when it could not be shown.
        if !is_open(&open, id) {
            return Preview::Late;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Preview::Late;
        }
        open = studio
            .changed
            .wait_timeout(open, left.min(ENDED_LOOK))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// Makes the Studio's window, hidden, if it is not there; whether it made it. Only while `publishing` is held.
fn made_window(app: &AppHandle) -> tauri::Result<bool> {
    if app.get_webview_window(STUDIO).is_some() {
        return Ok(false);
    }
    create(app)?;
    Ok(true)
}

/// Makes the window ahead of its first capture, whose preview would otherwise wait for it to load.
pub fn prepare(app: &AppHandle) {
    let studio = app.state::<Studio>();
    let _publishing = studio.publishing();
    if let Err(error) = made_window(app) {
        eprintln!("The preview window could not be made ahead: {error}");
    }
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    overlay(app, STUDIO, "studio/index.html", "Beekeeper Capture Studio")
}

/// A hidden, see-through window over the screen with one of the app's pages.
pub(crate) fn overlay(
    app: &AppHandle,
    label: &str,
    page: &str,
    title: &str,
) -> tauri::Result<WebviewWindow> {
    // What is sent to it waits until its page listens.
    shell::forget_page(app, label);
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title(title)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // GTK keeps a window that cannot be resized at its content's size: a pin is zoomed by resizing it.
        .resizable(cfg!(target_os = "linux") && contract::role_of(label) == "pin")
        .maximizable(false)
        .minimizable(false)
        // A pin comes up without taking the keyboard from the program in use.
        .focused(contract::role_of(label) != "pin")
        .visible(false)
        .initialization_script(shell::init_script(contract::role_of(label)))
        .on_navigation(|url| own_page(url.scheme(), url.host_str(), cfg!(windows)))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    #[cfg(windows)]
    beekeeper_platform::borderless(window.hwnd()?.0 as isize);
    Ok(window)
}

/// The screen that the picture is of, else the one that the pointer is on.
pub(crate) fn monitor_of(
    app: &AppHandle,
    screen: Option<beekeeper_core::scroll::engine::Area>,
) -> tauri::Result<Option<Monitor>> {
    let mut monitors = app.available_monitors()?;
    let screens: Vec<Rect> = monitors
        .iter()
        .map(|monitor| {
            let (position, size) = (monitor.position(), monitor.size());
            Rect {
                x: f64::from(position.x),
                y: f64::from(position.y),
                width: f64::from(size.width),
                height: f64::from(size.height),
            }
        })
        .collect();
    let taken = screen.and_then(|screen| {
        let screen = Rect {
            x: f64::from(screen.x),
            y: f64::from(screen.y),
            width: f64::from(screen.width),
            height: f64::from(screen.height),
        };
        screens.iter().position(|each| *each == screen)
    });
    let at = match taken {
        Some(at) => Some(at),
        None => {
            let cursor = app.cursor_position()?;
            pick_screen(&screens, cursor.x, cursor.y)
        }
    };
    Ok(at.map(|at| monitors.swap_remove(at)))
}

/// The work area of the screen that the picture is of, else of the one that the pointer is on.
fn area_for(
    app: &AppHandle,
    screen: Option<beekeeper_core::scroll::engine::Area>,
) -> tauri::Result<Option<Area>> {
    Ok(monitor_of(app, screen)?.map(|monitor| {
        let work = monitor.work_area();
        Area {
            position: work.position,
            size: work.size,
            scale: monitor.scale_factor(),
        }
    }))
}

/// The page's `StudioSession`.
fn describe(app: &AppHandle, open: &Open) -> Value {
    let Open {
        id,
        picture,
        created_at,
        saved,
        area,
        ..
    } = open;
    let look = shell::appearance(app);
    let capture = app.state::<Shell>().settings()["capture"].clone();
    let logical = |pixels: f64| (pixels / area.scale).round();
    json!({
        "id": id,
        "imageUrl": format!("data:image/png;base64,{}", STANDARD.encode(&picture.png)),
        "width": picture.width,
        "height": picture.height,
        "scaleFactor": area.scale,
        "savedPath": saved,
        "source": "voice",
        "createdAt": created_at,
        "display": { "id": 0, "bounds": {
            "x": logical(area.position.x.into()), "y": logical(area.position.y.into()),
            "width": logical(area.size.width.into()), "height": logical(area.size.height.into()),
        }},
        "aiAvailable": false,
        "glowFrame": capture["glowFrame"] != false,
        "dismissAfterSeconds": capture["dismissAfterSeconds"].as_u64().unwrap_or(0),
        "theme": look["theme"],
        "accent": look["accent"],
        "appearanceSeq": look["seq"],
        "scrollable": target_of(picture).is_some(),
    })
}

/// The channels that only look at the session or move the window; None for any other.
pub fn quick(app: &AppHandle, channel: &str, input: &Value) -> Option<Value> {
    let studio = app.state::<Studio>();
    let mut open = studio.lock();
    let ours = open
        .as_ref()
        .is_some_and(|open| input["sessionId"] == open.id.as_str());
    Some(match channel {
        "studio:getSession" => open
            .as_ref()
            .map_or(Value::Null, |open| describe(app, open)),
        "studio:ready" => {
            if ours {
                put_on_screen(app, &mut open);
            }
            Value::Null
        }
        "studio:activity" => {
            studio.dismissal(|dismiss, now| dismiss.activity(input["busy"] == true, now));
            Value::Null
        }
        "studio:close" => {
            if ours {
                close(app, &mut open);
            }
            Value::Null
        }
        _ => return None,
    })
}

/// The page is ready with the open preview: it is shown, unless its capture ended before it could be.
fn put_on_screen(app: &AppHandle, open: &mut Option<Open>) {
    let ended = open
        .as_ref()
        .is_some_and(|open| !open.shown.load(Ordering::SeqCst) && (open.ended)());
    if ended {
        discard(app, open);
        return;
    }
    let Some(preview) = open.as_mut() else {
        return;
    };
    let Some(window) = app.get_webview_window(STUDIO) else {
        return;
    };
    webviews::wake(app, STUDIO);
    match show(&window, preview.area) {
        Ok(()) => {
            if !preview.shown.load(Ordering::SeqCst) {
                latency::reached("studio-shown");
            }
        }
        Err(error) => {
            eprintln!("The preview could not be shown: {error}");
            // Not left open and unseen: it is kept as the settings say, as a preview that never came.
            desk::notify(app, "The preview could not be shown", "");
            discard(app, open);
            return;
        }
    }
    preview.shown.store(true, Ordering::SeqCst);
    app.state::<Studio>().changed.notify_all();
    arm(app, &preview.id);
}

fn show(window: &WebviewWindow, area: Area) -> tauri::Result<()> {
    // Twice: a move to a screen of another scaling takes two passes on Windows.
    for _ in 0..2 {
        window.set_position(area.position)?;
        window.set_size(area.size)?;
    }
    window.show()?;
    window.set_focus()
}

/// The page's bytes of an edited picture.
fn edit(input: &Value) -> Option<Vec<u8>> {
    let bytes = input["png"].as_array()?;
    Some(
        bytes
            .iter()
            .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
            .collect::<Option<Vec<u8>>>()
            .unwrap_or_default(),
    )
}

/// Capture Studio's file names, as the Electron app's ("Beekeeper 2026-12-24 15.30.00").
pub(crate) fn stem() -> String {
    Local::now()
        .format("Beekeeper %Y-%m-%d %H.%M.%S")
        .to_string()
}

/// "Save as": the system's dialog, on top of the preview, which does not close meanwhile. The Studio is not locked while
/// it is open. Esc or "stop" since it was asked for (`ticket`) ends the saving, while it waits for the preview's files
/// or while the dialog is open.
fn save_as(app: &AppHandle, input: &Value, ticket: Ticket) -> Value {
    let Some(files) = files_of(app, input) else {
        return result(false, "That screenshot is closed.");
    };
    let (png, written) = {
        let session = lock_files(&files);
        let edit = edit(input);
        let Some(png) = session.shown(edit.as_deref()) else {
            return result(false, "That image could not be used.");
        };
        let written = session.written(edit.is_some()).map(PathBuf::from);
        (png, written)
    };
    if ticket.ended() {
        return json!({ "ok": false });
    }
    let _held = Held::new(app);
    let suggested = written.or_else(|| {
        let folders = app.state::<SystemPlatform>().capture_folders();
        Some(folders.first()?.join(format!("{}.png", stem())))
    });
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Save screenshot")
        .add_filter("PNG image", &["png"]);
    if let Some(folder) = suggested.as_deref().and_then(Path::parent) {
        dialog = dialog.set_directory(folder);
    }
    if let Some(name) = suggested.as_deref().and_then(Path::file_name) {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    if let Some(window) = app.get_webview_window(STUDIO) {
        dialog = dialog.set_parent(&window);
    }
    // Cancelled: nothing is said.
    let Some(chosen) = dialog
        .blocking_save_file()
        .and_then(|chosen| chosen.into_path().ok())
    else {
        return json!({ "ok": false });
    };
    // The preview that asked may have been closed or replaced while the dialog was open.
    if files_of(app, input).is_none() {
        return result(false, "That screenshot is closed.");
    }
    save_chosen(
        &png,
        &chosen.to_string_lossy(),
        app.state::<SystemPlatform>().inner(),
        &|| app.state::<Shell>().read_only(),
        &|| ticket.ended(),
    )
}

/// "Pin to screen": the picture as the page shows it, in a window of its own on the screen that it was taken of. Not
/// once stopped (`pressed`), nor once its preview is closed or another one is up.
fn pin(app: &AppHandle, input: &Value, pressed: &Ticket) -> Value {
    let found = app
        .state::<Studio>()
        .lock()
        .as_ref()
        .filter(|open| input["sessionId"] == open.id.as_str())
        .map(|open| (open.id.clone(), open.picture.clone()));
    let Some((id, picture)) = found else {
        return result(false, "That screenshot is closed.");
    };
    let wanted = || {
        !pressed.ended()
            && app
                .state::<Studio>()
                .lock()
                .as_ref()
                .is_some_and(|open| open.id == id)
    };
    let png = edit(input).unwrap_or_else(|| picture.png.clone());
    let screen = picture.shows.as_ref().map(|shows| shows.screen);
    let pinned = match monitor_of(app, screen) {
        Ok(Some(monitor)) => pins::create(app, png, &monitor, &wanted),
        Ok(None) => Err("There is no screen to pin it on.".to_string()),
        Err(error) => Err(error.to_string()),
    };
    match pinned {
        Ok(()) => json!({ "ok": true }),
        Err(message) => result(false, &message),
    }
}

/// Photo assist: the picture as the page shows it, read by Windows' OCR, for its text or for what is personal in it.
fn assist(app: &AppHandle, input: &Value, pressed: &Ticket) -> Value {
    let failed = |message: &str| json!({ "ok": false, "task": input["task"], "message": message });
    let Some(task) = input["task"]
        .as_str()
        .filter(|task| ["text", "sensitive"].contains(task))
    else {
        return failed("Not in this version yet.");
    };
    let found = app
        .state::<Studio>()
        .lock()
        .as_ref()
        .filter(|open| input["sessionId"] == open.id.as_str())
        .map(|open| (open.picture.clone(), open.area.scale));
    let Some((picture, scale)) = found else {
        return failed("That screenshot is closed.");
    };
    let edited = edit(input);
    let png = edited.as_deref().unwrap_or(&picture.png);
    let Some((width, height)) = png_size(png) else {
        return failed("That image could not be used.");
    };
    let crop = Crop {
        x: 0,
        y: 0,
        width,
        height,
    };
    match ocr::read_text(png, crop, circle::upscale(crop, scale)) {
        _ if pressed.ended() => failed("Stopped"),
        Ok((lines, factor)) if task == "sensitive" => {
            sensitive_found(lines, factor, (width, height))
        }
        Ok((lines, _)) => text_found(&lines),
        Err(error) => failed(&error.message),
    }
}

/// The buttons that read or write files and the clipboard; `pressed` was taken as the request arrived, before it
/// waited for a worker.
pub fn answer(
    app: &AppHandle,
    channel: &str,
    input: &Value,
    pressed: Ticket,
) -> Result<Value, String> {
    let platform = app.state::<SystemPlatform>();
    Ok(match channel {
        "studio:openFolder" => json!(platform.open_pictures()),
        "studio:assist" => assist(app, input, &pressed),
        "studio:copyText" | "studio:searchText" => {
            let text = input["text"]
                .as_str()
                .filter(|text| text.encode_utf16().count() <= 100_000)
                .ok_or_else(|| format!("Invalid input for {channel}"))?;
            let shell = app.state::<Shell>();
            let read_only = || shell.read_only();
            let cancelled = {
                let pressed = pressed.clone();
                move || pressed.ended()
            };
            writing_under_guard(app, cancelled, || match channel {
                "studio:copyText" => copy_read_text(platform.inner(), &pressed, &read_only, text),
                _ => search_read_text(platform.inner(), &pressed, &read_only, text),
            })
        }
        "studio:save" if input["saveAs"] == true => save_as(app, input, pressed),
        "studio:copy" | "studio:save" | "studio:delete" | "studio:share" | "studio:wallpaper" => {
            let Some(files) = files_of(app, input) else {
                return Ok(result(false, "That screenshot is closed."));
            };
            let edit = edit(input);
            let stem = stem();
            let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
            let button = match channel {
                "studio:copy" => Button::Copy,
                "studio:save" => Button::Save { stem: &stem },
                "studio:delete" => Button::Delete,
                "studio:wallpaper" => Button::Wallpaper { stamp: &stamp },
                _ => {
                    let to = match input["target"].as_str() {
                        Some("reveal") => None,
                        Some("file") => Some(SendTo::File),
                        Some("openWith") => Some(SendTo::OpenWith),
                        Some("mail") => Some(SendTo::Mail),
                        _ => return Err(format!("Invalid input for {channel}")),
                    };
                    match to {
                        None => Button::Reveal { stem: &stem },
                        Some(to) => Button::Share { stem: &stem, to },
                    }
                }
            };
            let cancelled = {
                let pressed = pressed.clone();
                move || pressed.ended()
            };
            let press = Press {
                platform: platform.inner(),
                captures: platform.captures(),
                stop: pressed,
                open: &|| files_of(app, input).is_some(),
                read_only: &|| app.state::<Shell>().read_only(),
            };
            let run = || press.run(button, &files, edit.as_deref());
            match button {
                // The clipboard's thread and the bin ask the guard again. The others check for themselves, and "Show in
                // folder" works in read-only mode.
                Button::Copy | Button::Share { .. } | Button::Delete => {
                    writing_under_guard(app, cancelled, run)
                }
                _ => stopping(cancelled, run),
            }
        }
        "studio:scroll" => scroll(app, input, pressed),
        "studio:pin" => pin(app, input, &pressed),
        _ => return Err(format!("Not in the Rust app yet: {channel}")),
    })
}

/// "Scroll capture": the window under the picture is scrolled and everything that came into view opens as one long
/// picture. The preview steps aside meanwhile, and comes back as it was when nothing could be taken.
fn scroll(app: &AppHandle, input: &Value, ticket: Ticket) -> Value {
    let studio = app.state::<Studio>();
    let found = studio
        .lock()
        .as_ref()
        .filter(|open| input["sessionId"] == open.id.as_str())
        .map(|open| (open.picture.shows.clone(), open.area.scale));
    let Some((shows, scale)) = found else {
        return result(false, "That screenshot is closed.");
    };
    let Some(Shown {
        screen,
        target: Some(target),
    }) = shows
    else {
        return json!({ "ok": false });
    };
    let shell = app.state::<Shell>();
    if shell.read_only() {
        return result(false, "Read-only mode is on");
    }
    // A new capture, closing the Studio, Esc, "stop" or read-only mode ends it.
    let held = Held::new(app);
    let platform = app.state::<SystemPlatform>();
    let asked = platform.captures().scroll();
    let ended = {
        let app = app.clone();
        move || {
            let platform = app.state::<SystemPlatform>();
            ticket.ended()
                || platform.captures().ended(asked)
                || platform.captures().finishing(asked)
                || app.state::<Shell>().read_only()
        }
    };
    let window = app.get_webview_window(STUDIO);
    if let Some(window) = &window
        && let Err(error) = window.hide()
    {
        eprintln!("The preview may be in the picture: {error}");
    }
    shell::hide(app, HideReason::Api);
    let outcome = platform.scroll_system().map(|mut system| {
        let settings = || shell.settings();
        capture(system.as_mut(), &target, &settings, scale, &ended)
    });
    platform.captures().scrolled(asked);
    // Closed or replaced meanwhile: what was scrolled is not wanted any more.
    let replaced = || platform.captures().ended(asked);
    if replaced() {
        return json!({ "ok": false });
    }
    let message = match outcome {
        Ok(Outcome::Picture { frame, end }) => match picture_of(&frame) {
            Ok(mut picture) => {
                // It opens on the screen of the picture that was scrolled.
                picture.shows = Some(Shown {
                    screen,
                    target: None,
                });
                let opened = long_preview(app, picture, asked, held);
                let partial = matches!(
                    end,
                    ScrollEnd::Lost | ScrollEnd::Covered | ScrollEnd::Refused | ScrollEnd::Limit
                );
                let mut answer = if partial {
                    result(true, "Not the whole page")
                } else {
                    json!({ "ok": true })
                };
                answer["opened"] = Value::String(opened);
                return answer;
            }
            Err(error) => {
                eprintln!("The long picture could not be made: {}", error.message);
                Some("Could not scroll")
            }
        },
        // Stopped before anything moved: the picture is back, and there is nothing to say.
        Ok(Outcome::Stopped) => None,
        Ok(Outcome::Nothing) => Some("Nothing to scroll"),
        Ok(Outcome::NotAllowed) => Some("Not allowed here"),
        Ok(Outcome::Unavailable) => Some("Could not scroll"),
        Err(error) => {
            eprintln!("Scroll capture: {}", error.message);
            Some("Could not scroll")
        }
    };
    // It may have been closed, and rested, meanwhile.
    webviews::wake(app, STUDIO);
    if let Some(window) = &window
        && let Err(error) = window.show().and_then(|()| window.set_focus())
    {
        eprintln!("The preview could not be shown again: {error}");
    }
    message.map_or_else(|| json!({ "ok": false }), |message| result(false, message))
}

/// The long picture of a scroll capture goes to the preview, then is copied and saved as the settings say. Gives the
/// preview's id.
fn long_preview(app: &AppHandle, picture: Picture, asked: Asked, held: Held) -> String {
    // The scrolling is over: Esc or "stop" now ends the preview that is on its way. The ticket comes first, so that an
    // Esc heard while it is registered is not forgotten.
    let ticket = app.state::<Desk>().stops.confirmed();
    let escape = escape::Capture::arm(app);
    let shell = app.state::<Shell>();
    let platform = app.state::<SystemPlatform>();
    let settings = shell.settings();
    let read_only = || shell.read_only();
    let ended = ending(app, ticket.clone(), asked);
    let delivery = Delivery {
        settings: &settings,
        platform: platform.inner(),
        captures: platform.captures(),
        asked,
        read_only: &read_only,
        ended: &*ended,
    };
    let arriving = Arriving {
        picture,
        saved: None,
        stop: ticket,
        ended: ended.clone(),
    };
    let (delivered, opened) = preview(app, delivery, arriving, Some(&stem()), (held, escape));
    report(app, delivered, Some(&opened));
    opened
}

/// A "New capture" as it was asked for.
pub struct Admitted {
    /// Esc and "stop" since it was asked for.
    ticket: Ticket,
    /// Its place among the captures; none when it only finished the scroll capture that ran.
    asked: Option<Asked>,
}

/// Admits a "New capture" as it is asked for, before it waits for a worker.
pub fn admit(app: &AppHandle, ticket: Ticket) -> Admitted {
    latency::start("capture");
    let asked = app.state::<SystemPlatform>().captures().admit();
    Admitted { ticket, asked }
}

/// "New capture": a screenshot of the screen under the pointer, previewed, then copied and saved as the settings say.
/// Esc or "stop" since it was asked for ends it.
pub fn take(app: &AppHandle, admitted: Admitted) -> Result<(), String> {
    let Admitted {
        ticket,
        asked: Some(asked),
    } = admitted
    else {
        return Ok(());
    };
    // Stopped while it waited for a worker: the captures that came after it are left as they are.
    if ticket.ended() {
        return Ok(());
    }
    let platform = app.state::<SystemPlatform>();
    let held = Held::new(app);
    // Esc stops it while there is no preview of it to close.
    let escape = escape::Capture::arm(app);
    let ended = ending(app, ticket.clone(), asked);
    let shell = app.state::<Shell>();
    let settings = shell.settings();
    let read_only = || shell.read_only();
    let stopped = ended.clone();
    let taken = stopping(
        move || stopped(),
        || take_picture(&settings, platform.inner(), &read_only, &*ended),
    )?;
    let Some(picture) = taken else {
        return Ok(());
    };
    latency::reached("screen-read");
    let delivery = Delivery {
        settings: &settings,
        platform: platform.inner(),
        captures: platform.captures(),
        asked,
        read_only: &read_only,
        ended: &*ended,
    };
    let stem = stem();
    let (delivered, opened) = if settings["capture"]["openStudio"] == false {
        let cancelled = ended.clone();
        let delivered = writing_under_guard(
            app,
            move || cancelled(),
            || delivery.unseen(&picture, Some(&stem)),
        );
        (delivered, None)
    } else {
        let arriving = Arriving {
            picture,
            saved: None,
            stop: ticket,
            ended: ended.clone(),
        };
        let (delivered, opened) = preview(app, delivery, arriving, Some(&stem), (held, escape));
        (delivered, Some(opened))
    };
    report(app, delivered, opened.as_deref());
    Ok(())
}
