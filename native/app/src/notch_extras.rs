//! What the glass notch shows beyond the voice and the panel, and what its clicks on them do: Windows notifications,
//! the shelf, the clipboard history, live alerts and games (`beekeeper_core::notch`, `beekeeper_platform::notch`). The
//! glass draws them; it hides in full screen itself, so games only add their alerts, hold back the passing ones and
//! keep a game's screen from being captured.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::actions::{NotchItem, Platform as _};
use beekeeper_core::hotkeys::{self, Accelerator};
use beekeeper_core::notch::agents::request::Kind;
use beekeeper_core::notch::agents::watch::{Confirm, Options, Pressed};
use beekeeper_core::notch::agents::{Bubble, ChoiceKind, Question, State};
use beekeeper_core::notch::alerts::{self, Alert, Length, Open, Queue, Room, Wanted};
use beekeeper_core::notch::clipboard::{Content, Entry};
use beekeeper_core::notch::games::{Order, Rules};
use beekeeper_core::notch::keys::{self, Key, Show};
use beekeeper_core::notch::notifications::{
    self, Activation, Center, Notification, Rules as ToastRules, Toast,
};
use beekeeper_core::notch::shelf::{self, Shelf};
use beekeeper_core::panel::{Page as Data, Sensors, Snapshot};
use beekeeper_notch::{Notch, view};
use beekeeper_platform::SystemPlatform;
use beekeeper_platform::notch as system;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Shortcut, ShortcutState};

use crate::escape;
use crate::notch::Recorder;
use crate::shell::{self, ASSISTANT, Shell};

/// A drop-down of an AI agent's news is told from a live alert's by this bit of its id.
const AGENT: u64 = 1 << 62;
/// How often the agents are looked at, while they are on (LiquidNotch's).
const AGENTS_LOOK: Duration = Duration::from_millis(900);
/// The glass's green and red (`theme.rs`), for how an agent ended.
const DONE_GREEN: [u8; 3] = [140, 224, 186];
const FAILED_RED: [u8; 3] = [255, 132, 122];
/// How long a change of the panel's size shows it (LiquidNotch's).
const PREVIEW: Duration = Duration::from_millis(1600);
/// A web view's microphone stays its own this long after it stops recording.
const CLOSING: Duration = Duration::from_secs(3);
/// A panel that shows this soon after a shortcut was opened by it, so that Esc closes it.
const BY_KEY: Duration = Duration::from_secs(2);
/// The files of the app's data that keep the last version seen, the one being installed, and the newest update said.
const VERSION: &str = "notch-version.txt";
const UPDATING: &str = "notch-updating.txt";
const UPDATE_SAID: &str = "notch-update.txt";

struct Extras {
    app: AppHandle,
    notch: &'static Notch,
    shelf: Arc<Shelf>,
    notifications: Mutex<Notices>,
    queue: Mutex<Queue>,
    woken: Condvar,
    room: Mutex<Room>,
    alerts: Mutex<Option<system::alerts::Watcher>>,
    games: Mutex<Option<system::games::Watcher>>,
    /// While the agents are on: what their thread is asked.
    agents: Mutex<Option<mpsc::Sender<AgentAsk>>>,
    /// The bubble that each drop-down of news is about.
    agent_news: Mutex<HashMap<u64, String>>,
    /// A window asks for an agent's yes: one at a time.
    confirming: AtomicBool,
    /// What of the agents shows, and how long their drop-downs stay.
    agent_settings: Mutex<(Options, Length)>,
    /// A game fills the screen: toasts wait in the list (LiquidNotch drops them over games).
    gaming: AtomicBool,
    /// The notch's shortcuts as registered now.
    keys: Mutex<Vec<(Key, Accelerator)>>,
    /// Those of another program, which could not be registered at the last try, and the combinations already said.
    taken: Mutex<Vec<Key>>,
    said_taken: Mutex<Vec<String>>,
    /// When a shortcut last opened or closed the panel.
    by_key: Mutex<Option<Instant>>,
    /// Whether the last sample of the PC had a graphics card's and the processor's temperature.
    sensed: Mutex<Option<(bool, bool)>>,
    /// Something fills the screen: the shortcut that calls the notch is on.
    full_screen: AtomicBool,
    /// The agents' bubbles, while they are watched.
    bubbles: Mutex<Option<Vec<Bubble>>>,
    /// The panel's size as last set, and how many previews of it there were.
    panel_scale: AtomicU64,
    previews: AtomicU64,
    /// Which of Beekeeper's own parts record now, one bit each, and how often that changed.
    recording: AtomicU8,
    recordings: AtomicU64,
}

enum AgentAsk {
    /// A press of a card's choice, by its id.
    Answer(String),
    /// What the window that asks for a yes said.
    Confirmed(Confirm, bool),
    Open(String),
    /// The shortcut: to the next one that waits.
    Go,
}

struct Notices {
    center: Center,
    watcher: Option<system::notifications::Watcher>,
}

static EXTRAS: OnceLock<Extras> = OnceLock::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Once the glass shows, and the clipboard history has begun.
pub fn start(app: &AppHandle, notch: &'static Notch) {
    // Nothing of a notification stays on the disk after a crash, on or off.
    system::notifications::forget_copies();
    let data = app.path().app_data_dir().unwrap_or_default();
    // Copies stay with the app's own data, on this PC only: Windows and the PC doctor clear the temporary folder.
    let local = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| data.clone());
    let shelf = Arc::new(Shelf::open(
        data.join("shelf.json"),
        local.join("shelf"),
        std::env::temp_dir(),
    ));
    let extras = Extras {
        app: app.clone(),
        notch,
        shelf,
        notifications: Mutex::new(Notices {
            center: center(app),
            watcher: None,
        }),
        queue: Mutex::default(),
        woken: Condvar::new(),
        room: Mutex::default(),
        alerts: Mutex::new(None),
        games: Mutex::new(None),
        agents: Mutex::new(None),
        agent_news: Mutex::default(),
        confirming: AtomicBool::new(false),
        agent_settings: Mutex::default(),
        gaming: AtomicBool::new(false),
        keys: Mutex::default(),
        taken: Mutex::default(),
        said_taken: Mutex::default(),
        by_key: Mutex::default(),
        sensed: Mutex::default(),
        full_screen: AtomicBool::new(false),
        bubbles: Mutex::new(None),
        panel_scale: AtomicU64::new(0),
        previews: AtomicU64::new(0),
        recording: AtomicU8::new(0),
        recordings: AtomicU64::new(0),
    };
    if EXTRAS.set(extras).is_err() {
        return;
    }
    let Some(extras) = EXTRAS.get() else { return };
    answer_commands(&app.state::<SystemPlatform>());
    extras.shelf.on_change(push_shelf);
    push_shelf();
    if let Some(clips) = app.state::<SystemPlatform>().clipboard_history() {
        clips.on_change(push_clips);
        push_clips();
    }
    if let Err(error) = thread::Builder::new()
        .name("notch-queue".into())
        .spawn(pump)
    {
        eprintln!("The notch's alerts could not be started: {error}");
    }
    let first = !data.join(VERSION).exists();
    settings_changed(&app.state::<Shell>().settings());
    say_updated(&data, &app.package_info().version.to_string());
    // At its first start the notch follows Windows' "Animation effects", as LiquidNotch does.
    if first && !system::animations() {
        let off = json!({ "notch": { "animations": false } });
        if let Err(error) = shell::change_settings(app, ASSISTANT, &off) {
            eprintln!("The notch's animations could not follow Windows': {error}");
        }
    }
}

/// The voice and typed commands about the notch are answered from these.
fn answer_commands(platform: &SystemPlatform) {
    platform.notifications_with(|act| {
        let Some(extras) = EXTRAS.get() else {
            return false;
        };
        if lock(&extras.notifications).watcher.is_none() {
            return false;
        }
        change_notifications(extras, |center| act(center));
        true
    });
    platform.shelf_with(|| {
        let extras = EXTRAS.get()?;
        if !shelf::enabled(&extras.app.state::<Shell>().settings()) {
            return None;
        }
        // As when the tab opens: what was deleted or moved leaves it.
        extras.shelf.prune();
        Some(extras.shelf.clone())
    });
    platform.agents_with(|| lock(&EXTRAS.get()?.bubbles).clone());
    platform.agent_press_with(|choice| {
        EXTRAS
            .get()
            .is_some_and(|extras| ask_agents(extras, AgentAsk::Answer(choice.to_string())))
    });
    platform.agent_confirming_with(|| {
        EXTRAS
            .get()
            .is_some_and(|extras| extras.confirming.load(Ordering::SeqCst))
    });
    platform.notch_open_with(|item| {
        let Some(extras) = EXTRAS.get() else {
            return false;
        };
        // As a click on the glass, with its asking first.
        let event = match item {
            NotchItem::Notification(id) => view::Event::Notification(*id, view::ItemAction::Open),
            NotchItem::Shelf(id) => view::Event::Shelf(*id, view::ItemAction::Open),
            NotchItem::Agent(id) => view::Event::Agent(id.clone()),
        };
        heard(&extras.app, event).is_none()
    });
    platform.alerts_with(|alert| {
        let Some(extras) = EXTRAS.get() else { return };
        // While notifications are read, the update's own Windows notification drops from the notch already. Each
        // version is said once (LiquidNotch's).
        if alert.kind == beekeeper_core::notch::alerts::Kind::UpdateReady
            && (lock(&extras.notifications).watcher.is_some() || said(extras, &alert.title))
        {
            return;
        }
        push_own(alert);
    });
}

/// Whether the drop-down of the update `title` showed before.
fn said(extras: &Extras, title: &str) -> bool {
    let data = extras.app.path().app_data_dir().unwrap_or_default();
    std::fs::read_to_string(data.join(UPDATE_SAID)).is_ok_and(|said| said == title)
}

fn keep_said(extras: &Extras, title: &str) {
    write_data(&extras.app, UPDATE_SAID, title);
}

fn write_data(app: &AppHandle, name: &str, text: &str) {
    let data = app.path().app_data_dir().unwrap_or_default();
    if let Err(error) =
        std::fs::create_dir_all(&data).and_then(|()| std::fs::write(data.join(name), text))
    {
        eprintln!("{name} could not be kept: {error}");
    }
}

/// An installer of `version` runs: at the next start the notch says if it did not take.
pub fn updating(app: &AppHandle, version: &str) {
    write_data(app, UPDATING, version);
}

/// "Updated to X · Click to see what's new" once after an update, or "X didn't start" when an update did not take.
fn say_updated(data: &Path, version: &str) {
    let updating = data.join(UPDATING);
    if let Ok(wanted) = std::fs::read_to_string(&updating) {
        if let Err(error) = std::fs::remove_file(&updating) {
            eprintln!("{UPDATING} could not be removed: {error}");
        }
        let wanted = wanted.trim();
        if !wanted.is_empty() && wanted != version {
            push_own(Alert::update_failed(wanted));
        }
    }
    let file = data.join(VERSION);
    let before = std::fs::read_to_string(&file).ok();
    if before.as_deref() == Some(version) {
        return;
    }
    if let Err(error) = std::fs::create_dir_all(data).and_then(|()| std::fs::write(&file, version))
    {
        eprintln!("The version could not be kept: {error}");
    }
    if before.is_some() {
        push_own(Alert::updated(version));
    }
}

/// Beekeeper's own web views use the microphone, which is not another program's. Their streams close a moment after
/// they say so.
pub fn records(who: Recorder, active: bool) {
    let Some(extras) = EXTRAS.get() else { return };
    let bit = 1u8 << who as u8;
    let turn = extras.recordings.fetch_add(1, Ordering::SeqCst) + 1;
    if active {
        extras.recording.fetch_or(bit, Ordering::SeqCst);
        if let Some(watcher) = lock(&extras.alerts).as_ref() {
            watcher.set_recording(true);
        }
        return;
    }
    if extras.recording.fetch_and(!bit, Ordering::SeqCst) & !bit != 0 {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        thread::sleep(CLOSING);
        if extras.recordings.load(Ordering::SeqCst) == turn
            && let Some(watcher) = lock(&extras.alerts).as_ref()
        {
            watcher.set_recording(false);
        }
    });
}

/// Starts, stops and retunes what watches, as the settings say.
pub fn settings_changed(settings: &Value) {
    let Some(extras) = EXTRAS.get() else { return };
    let notch = &settings["notch"];
    // Do not disturb as saved; the panel's live switch follows in `panel`.
    if let Some(quiet) = notch["quiet"].as_bool() {
        lock(&extras.room).quiet = quiet;
        wake(extras);
    }
    watch_notifications(extras, notifications::enabled(settings));
    let wanted = Wanted::of(notch);
    let mut alerts = lock(&extras.alerts);
    match alerts.as_ref() {
        Some(watcher) => watcher.set_wanted(wanted),
        None => {
            *alerts = system::alerts::Watcher::start(wanted, |told| match told {
                system::alerts::Told::Alert(alert) => push_alert(alert),
                system::alerts::Told::InUse(in_use) => {
                    if let Some(extras) = EXTRAS.get() {
                        extras.notch.in_use(view::InUse {
                            microphone: in_use.microphone,
                            camera: in_use.camera,
                        });
                    }
                }
            })
            .inspect_err(|error| eprintln!("The live alerts could not be started: {error}"))
            .ok()
            .inspect(|watcher| {
                watcher.set_recording(extras.recording.load(Ordering::SeqCst) != 0);
            });
        }
    }
    drop(alerts);
    let rules = Rules::of_settings(settings);
    let mut games = lock(&extras.games);
    match games.as_ref() {
        Some(watcher) => watcher.set_rules(rules),
        None => {
            *games = system::games::Watcher::start(rules, |told| match told {
                system::games::Told::Alert(alert) => push_alert(alert),
                // The glass hides and comes back by itself; only what may drop changes.
                system::games::Told::Order(order) => set_full_screen(order),
                system::games::Told::Game(game) => set_game(game),
                // Already heard.
                system::games::Told::Sound => {}
            })
            .inspect_err(|error| eprintln!("Games mode could not be started: {error}"))
            .ok()
            .inspect(|watcher| watcher.set_glass(extras.notch.window()));
        }
    }
    drop(games);
    *lock(&extras.agent_settings) = (Options::of(notch), Length::of(notch));
    watch_agents(extras, notch["agents"] == true);
    register_keys(extras, settings.clone());
    preview_size(extras, notch);
    // Kept open, it stays open: Esc goes back to the programs.
    if notch["pinned"] == true {
        escape::panel(&extras.app, false);
    }
}

/// A game fills the screen, or no longer: nothing of it is captured, also while the notch is called over it.
fn set_game(game: bool) {
    if let Some(extras) = EXTRAS.get() {
        crate::notch::game(&extras.app, game);
    }
}

/// As the panel's size is changed, it shows for a moment, as LiquidNotch previews it.
fn preview_size(extras: &'static Extras, notch: &Value) {
    let size = notch["panelScale"].as_u64().unwrap_or(100);
    let before = extras.panel_scale.swap(size, Ordering::Relaxed);
    if before == 0 || before == size || notch["pinned"] == true {
        return;
    }
    let turn = extras.previews.fetch_add(1, Ordering::Relaxed) + 1;
    extras.notch.open(None);
    tauri::async_runtime::spawn_blocking(move || {
        thread::sleep(PREVIEW);
        // A later change keeps it open for its own time.
        if extras.previews.load(Ordering::Relaxed) == turn {
            extras.notch.close();
        }
    });
}

/// Each snapshot of the panel: the song for its alert, and do not disturb.
pub fn panel(snapshot: &Snapshot) {
    let Some(extras) = EXTRAS.get() else { return };
    if let Some(controls) = &snapshot.controls {
        // Do not disturb (the panel's switch): only the urgent alerts drop.
        lock(&extras.room).quiet = controls.do_not_disturb;
        wake(extras);
    }
    if let Some(media) = &snapshot.media
        && let Some(alerts) = lock(&extras.alerts).as_ref()
    {
        alerts.media(media.playing, &media.title, &media.artist, &media.app);
    }
}

/// The temperatures of each sample of the PC, for the alarms and the game summary, also with the panel closed while
/// `wants_temperatures`.
pub fn sensors(sensors: &Sensors) {
    let Some(extras) = EXTRAS.get() else { return };
    *lock(&extras.sensed) = Some((sensors.gpu.is_some(), sensors.cpu_temp_c.is_some()));
    if let Some(games) = lock(&extras.games).as_ref() {
        let gpu = sensors.gpu.as_ref().map(|gpu| gpu.temp_c);
        games.temperatures(gpu, sensors.cpu_temp_c);
    }
}

/// Whether the temperatures should be sampled even with the panel closed.
pub fn wants_temperatures() -> bool {
    EXTRAS.get().is_some_and(|extras| {
        lock(&extras.games)
            .as_ref()
            .is_some_and(|games| games.wants_temperatures())
    })
}

/// The panel, at any page or list, opened or closed (`view::Event::Shown`): alerts wait for it, and a called notch stays.
fn showing(open: bool) {
    let Some(extras) = EXTRAS.get() else { return };
    lock(&extras.room).panel_open = open;
    wake(extras);
    if let Some(games) = lock(&extras.games).as_ref() {
        games.busy(open);
    }
    if !open {
        *lock(&extras.by_key) = None;
        escape::panel(&extras.app, false);
    } else if lock(&extras.by_key).is_some_and(|at| at.elapsed() < BY_KEY) {
        arm_escape(extras);
    }
}

/// Esc closes a panel that a shortcut opened (LiquidNotch leaves it open), unless it is kept open.
fn arm_escape(extras: &Extras) {
    if extras.app.state::<Shell>().settings()["notch"]["pinned"] != true {
        escape::panel(&extras.app, true);
    }
}

/// Tells the queue's thread that the room changed, under the queue's lock so that it is not missed.
fn wake(extras: &Extras) {
    let _queue = lock(&extras.queue);
    extras.woken.notify_one();
}

/// A click or a drop on the glass: none back when it was about these.
pub fn heard(app: &AppHandle, event: view::Event) -> Option<view::Event> {
    let Some(extras) = EXTRAS.get() else {
        return Some(event);
    };
    match event {
        view::Event::Notification(id, view::ItemAction::Open) => open_notification(app, id),
        view::Event::Notification(id, view::ItemAction::Remove) => {
            change_notifications(extras, |center| center.dismiss(id));
        }
        view::Event::Notification(_, view::ItemAction::Clear) => {
            let mut cleared = 0;
            change_notifications(extras, |center| {
                cleared = center.items().len();
                center.clear();
            });
            if cleared > 0 {
                push_own(Alert::cleared(
                    Open::NotificationsBack,
                    "Notifications cleared",
                ));
            }
        }
        view::Event::Alert(id) if id & AGENT != 0 => {
            let bubble = lock(&extras.agent_news).get(&id).cloned();
            if let Some(bubble) = bubble {
                ask_agents(extras, AgentAsk::Open(bubble));
            }
        }
        view::Event::Alert(id) if lock(&extras.queue).gave(id) => {
            let open = lock(&extras.queue).clicked(id);
            wake(extras);
            match open {
                Some(Open::Controls) => {
                    extras.notch.open(Some(view::Page::Data(Data::Controls)));
                }
                Some(Open::System) => extras.notch.open(Some(view::Page::Data(Data::System))),
                Some(Open::Home) => extras.notch.open(Some(view::Page::Data(Data::Home))),
                Some(Open::Clipboard) => extras.notch.open(Some(view::Page::Clipboard)),
                Some(Open::Update) => open_settings(app, "about"),
                // The song's player comes forward, on its own browser tab (the panel's providers).
                Some(Open::Player) => crate::notch::open_player(),
                Some(Open::ShelfBack) => {
                    extras.shelf.restore();
                }
                Some(Open::NotificationsBack) => change_notifications(extras, |center| {
                    center.restore();
                }),
                Some(Open::ClipboardBack) => {
                    if let Some(clips) = app.state::<SystemPlatform>().clipboard_history() {
                        clips.restore(now_ms());
                    }
                }
                None => {}
                Some(open) => {
                    tauri::async_runtime::spawn_blocking(move || system::alerts::open(&open));
                }
            }
        }
        view::Event::Shelf(id, view::ItemAction::Open) => {
            if let Some(item) = extras.shelf.get(id) {
                tauri::async_runtime::spawn_blocking(move || system::shelf::open(&item.path));
            }
        }
        view::Event::Shelf(id, view::ItemAction::Remove) => extras.shelf.remove(id),
        view::Event::Shelf(_, view::ItemAction::Clear) => {
            let cleared = extras.shelf.items().len();
            extras.shelf.clear();
            if cleared > 0 {
                push_own(Alert::cleared(Open::ShelfBack, "Shelf cleared"));
            }
        }
        view::Event::Dropped(paths) => {
            // Before the drop handler returns: what the source removes afterwards is copied first.
            if shelf::enabled(&app.state::<Shell>().settings()) {
                extras.shelf.drop_files(&paths);
            }
        }
        // Files that are only inside the program they were dragged from (a browser's picture): kept as copies.
        view::Event::DroppedBytes(files) => {
            if shelf::enabled(&app.state::<Shell>().settings()) {
                let files = files.into_iter().map(|file| (file.name, file.data));
                extras.shelf.drop_bytes(files.collect());
            }
        }
        view::Event::Agent(id) => {
            ask_agents(extras, AgentAsk::Open(id));
        }
        view::Event::AgentAnswer(_, choice) => {
            ask_agents(extras, AgentAsk::Answer(choice));
        }
        view::Event::Clipboard(id, action) => clipboard(app, id, action),
        // Looked at: the toasts are read, and the files that went leave the shelf.
        view::Event::Opened(view::Page::Notifications) => {
            change_notifications(extras, Center::mark_read);
        }
        view::Event::Opened(view::Page::Shelf) => {
            let shelf = extras.shelf.clone();
            tauri::async_runtime::spawn_blocking(move || shelf.prune());
        }
        view::Event::Shown(open) => showing(open),
        view::Event::Opened(_) => {}
        view::Event::CopyText => crate::circle::copy_from_screen(app),
        view::Event::Settings => open_settings(app, "notch"),
        other => return Some(other),
    }
    None
}

fn open_settings(app: &AppHandle, section: &'static str) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = crate::preferences::open(&app, Some(section)) {
            eprintln!("The settings could not be opened: {error}");
        }
    });
}

/// The agents' thread runs only while they are on; switched off, their hooks are taken out again.
fn watch_agents(extras: &'static Extras, on: bool) {
    let mut agents = lock(&extras.agents);
    match (on, agents.is_some()) {
        (true, false) => {
            let (ask, asked) = mpsc::channel();
            match thread::Builder::new()
                .name("notch-agents".into())
                .spawn(move || agents_thread(extras, &asked))
            {
                Ok(_) => *agents = Some(ask),
                Err(error) => eprintln!("The agents could not be watched: {error}"),
            }
        }
        (false, true) => {
            *agents = None;
            drop(agents);
            let app = extras.app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let failed = system::agents::disconnect_all(&mut |record| {
                    crate::guardian_page::write(&app, record)
                });
                for (tool, error) in failed {
                    eprintln!("{} could not be disconnected: {error:?}", tool.name());
                }
            });
        }
        _ => {}
    }
}

/// False while the agents are not watched.
fn ask_agents(extras: &Extras, ask: AgentAsk) -> bool {
    lock(&extras.agents)
        .as_ref()
        .is_some_and(|agents| agents.send(ask).is_ok())
}

/// Looks at the agents once a second and answers the presses, until the sender is dropped.
fn agents_thread(extras: &'static Extras, asked: &mpsc::Receiver<AgentAsk>) {
    let Some(mut watcher) = system::agents::Watcher::new() else {
        eprintln!("The agents cannot be watched on this PC.");
        return;
    };
    let app = extras.app.clone();
    // After an update or a move, the connected hooks still name the old program.
    for (tool, error) in
        system::agents::refresh(&mut |record| crate::guardian_page::write(&app, record))
    {
        eprintln!("{} could not be connected again: {error:?}", tool.name());
    }
    let mut looked: Option<Instant> = None;
    let mut news = 0;
    loop {
        let wait = looked.map_or(Duration::ZERO, |at| {
            AGENTS_LOOK.saturating_sub(at.elapsed())
        });
        let (options, length) = *lock(&extras.agent_settings);
        watcher.set_options(options);
        match asked.recv_timeout(wait) {
            Ok(AgentAsk::Open(bubble)) => watcher.open(&bubble),
            Ok(AgentAsk::Answer(choice)) => press(extras, &mut watcher, &choice),
            Ok(AgentAsk::Confirmed(confirm, yes)) => {
                watcher.confirm(confirm, yes, &mut |record| {
                    crate::guardian_page::write(&app, record)
                });
            }
            Ok(AgentAsk::Go) => {
                if !watcher.go() {
                    toast(extras.notch, "No agent is waiting for you", length);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if looked.is_some_and(|at| at.elapsed() < AGENTS_LOOK) {
            continue;
        }
        looked = Some(Instant::now());
        let look = watcher.look();
        *lock(&extras.bubbles) = Some(look.bubbles.clone());
        extras
            .notch
            .agents(look.bubbles.iter().map(agent).collect());
        for item in look.news {
            // The glass drops the card of one that waits by itself; an end is news here, badged as the glass does.
            let (kind, accent) = match item.state {
                State::Done => (view::AlertKind::AgentDone, DONE_GREEN),
                State::Failed => (view::AlertKind::AgentFailed, FAILED_RED),
                State::Working | State::Waiting => continue,
            };
            news += 1;
            let id = AGENT | news;
            lock(&extras.agent_news).insert(id, item.bubble);
            extras.notch.alert(view::Alert {
                id,
                app: logo(item.logo),
                title: item.title,
                detail: item.detail,
                accent,
                seconds: item.seconds * length.factor(),
                clickable: true,
                kind,
                ..view::Alert::default()
            });
        }
    }
    *lock(&extras.bubbles) = None;
    extras.notch.agents(Vec::new());
}

/// The glass's name for an agent's logo.
fn logo(key: &str) -> String {
    format!("logo:{}", if key == "codex" { "openai" } else { key })
}

/// A no goes at once; a yes is asked once more in a window of the system, on a thread of its own so that the agents
/// stay watched, and recorded before it is sent.
fn press(extras: &'static Extras, watcher: &mut system::agents::Watcher, choice: &str) {
    let app = extras.app.clone();
    match watcher.press(choice) {
        Pressed::Done(Some(record)) => {
            crate::guardian_page::write(&app, record);
        }
        Pressed::Done(None) => {}
        // While a window is up, another yes does nothing: its card stays, and the window is answered first.
        Pressed::Confirm(confirm) => {
            if extras.confirming.swap(true, Ordering::SeqCst) {
                let length = lock(&extras.agent_settings).1;
                toast(extras.notch, "Answer the open window first", length);
            } else {
                tauri::async_runtime::spawn_blocking(move || {
                    let yes = shell::confirmed_in_a_window(&app, &confirm.text, confirm.button);
                    extras.confirming.store(false, Ordering::SeqCst);
                    ask_agents(extras, AgentAsk::Confirmed(confirm, yes));
                });
            }
        }
    }
}

fn agent(bubble: &Bubble) -> view::Agent {
    view::Agent {
        id: bubble.id.clone(),
        name: bubble.name.clone(),
        logo: bubble.logo.into(),
        state: match bubble.state {
            State::Working => view::AgentState::Working,
            State::Waiting => view::AgentState::Waiting,
            State::Done => view::AgentState::Done,
            State::Failed => view::AgentState::Failed,
        },
        detail: bubble.title.clone(),
        seconds: bubble.seconds,
        took: bubble.took,
        quiet: bubble.quiet,
        ask: bubble.question.as_ref().map(ask),
    }
}

/// A question as the glass's card: "Open" is not a choice of it (a click on the row opens the agent).
fn ask(question: &Question) -> view::Ask {
    view::Ask {
        kind: match question.kind {
            Kind::Command => view::AskKind::Command,
            Kind::File => view::AskKind::File,
            Kind::Other => view::AskKind::Other,
            Kind::Question => view::AskKind::Question,
        },
        body: question.body.clone(),
        choices: question
            .choices
            .iter()
            .filter_map(|choice| {
                let reply = match choice.kind {
                    ChoiceKind::Allow => view::Reply::Allow,
                    ChoiceKind::Deny => view::Reply::Deny,
                    ChoiceKind::Pick => view::Reply::Pick,
                    ChoiceKind::Open => return None,
                };
                Some(view::Choice {
                    id: choice.id.clone(),
                    label: choice.label.clone(),
                    reply,
                })
            })
            .collect(),
    }
}

fn clipboard(app: &AppHandle, id: u64, action: view::ItemAction) {
    let platform = app.state::<SystemPlatform>();
    let Some(clips) = platform.clipboard_history() else {
        return;
    };
    match action {
        view::ItemAction::Open => {
            if let Some(content) = clips.content(id) {
                tauri::async_runtime::spawn_blocking(move || {
                    system::clipboard::copy_again(&content);
                });
            }
        }
        view::ItemAction::Remove => {
            clips.remove(id);
        }
        // As the shelf's: a click brings it back for a while (LiquidNotch has no way back).
        view::ItemAction::Clear => {
            if clips.set_aside(now_ms()) > 0 {
                push_own(Alert::cleared(Open::ClipboardBack, "Clipboard cleared"));
            }
        }
    }
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

fn open_notification(app: &AppHandle, id: u64) {
    let Some(extras) = EXTRAS.get() else { return };
    let mut activation = None;
    change_notifications(extras, |center| activation = center.open(id));
    let Some(activation) = activation else { return };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ask = |address: &str| ask_to_open(&app, &activation, address);
        if !system::notifications::open(&activation, &ask) {
            let detail = format!("{} could not be opened.", activation.app);
            if let Some(extras) = EXTRAS.get() {
                // It comes back, as it was not opened.
                change_notifications(extras, |center| {
                    center.put_back(id);
                });
                extras.notch.alert(view::Alert {
                    id: 0,
                    icon: "x-circle".into(),
                    title: "Not opened".into(),
                    detail,
                    ..view::Alert::default()
                });
            }
        }
    });
}

/// A notification's address of a kind that is not opened at once.
fn ask_to_open(app: &AppHandle, activation: &Activation, address: &str) -> bool {
    let text = format!("Open this from {}?\n\n{address}", activation.app);
    shell::confirmed_in_a_window(app, &text, "Open")
}

fn watch_notifications(extras: &'static Extras, on: bool) {
    let mut notices = lock(&extras.notifications);
    if !on {
        let had = notices.watcher.take().is_some();
        notices.center = center(&extras.app);
        drop(notices);
        if had {
            extras.notch.notifications(Vec::new());
        }
        return;
    }
    if notices.watcher.is_none() {
        notices.center = center(&extras.app);
        // The glass drops down only what comes after the first list it got: on a PC with no toasts yet, the watcher's
        // first list would be the first toast.
        extras.notch.notifications(Vec::new());
        let data = extras.app.path().app_data_dir().unwrap_or_default();
        notices.watcher = system::notifications::watch(arrived, move |why| log_trouble(&data, why));
    }
}

/// A list that remembers what was dismissed (Windows' ids only) between runs.
fn center(app: &AppHandle) -> Center {
    let data = app.path().app_data_dir().unwrap_or_default();
    Center::new(SystemTime::now()).remembering(data.join("notifications-dismissed.json"))
}

/// What Windows has now: the list. The glass drops down the newest of what is new to it and not read, and holds T3
/// Code's own toast while the agents say the same (LiquidNotch's).
fn arrived(toasts: Vec<Toast>) {
    let Some(extras) = EXTRAS.get() else { return };
    let settings = extras.app.state::<Shell>().settings();
    let notch = &settings["notch"];
    let rules = ToastRules {
        quiet: lock(&extras.room).quiet,
        banners: notch["notificationBanners"] != false,
        screenshots: Wanted::of(notch).allows(alerts::Kind::Screenshot),
        game: extras.gaming.load(Ordering::Relaxed),
    };
    let lists = {
        let mut notices = lock(&extras.notifications);
        // Switched off while this read was on its way.
        if notices.watcher.is_none() {
            return;
        }
        notices.center.arrive(&toasts, rules, unix_now())
    };
    for list in lists {
        extras
            .notch
            .notifications(list.iter().map(notification).collect());
    }
}

fn change_notifications(extras: &Extras, change: impl FnOnce(&mut Center)) {
    let items = {
        let mut notices = lock(&extras.notifications);
        change(&mut notices.center);
        notices.center.view(unix_now(), &[])
    };
    extras
        .notch
        .notifications(items.iter().map(notification).collect());
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Why Windows' notifications cannot be read: nothing of what they say.
fn log_trouble(data: &Path, why: &str) {
    write_log(data, "notifications", why);
}

fn log(app: &AppHandle, area: &str, why: &str) {
    write_log(&app.path().app_data_dir().unwrap_or_default(), area, why);
}

/// `notch.log` of the app's folder, which can be sent: why something of the notch does not work.
fn write_log(data: &Path, area: &str, why: &str) {
    eprintln!("The notch's {area}: {why}");
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let written = std::fs::create_dir_all(data).and_then(|()| {
        let file = data.join("notch.log");
        let mut log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        writeln!(log, "{now} {area}: {why}")
    });
    if let Err(error) = written {
        eprintln!("notch.log could not be written: {error}");
    }
}

fn notification(item: &Notification) -> view::Notification {
    view::Notification {
        id: item.id,
        app_id: item.app_id.clone(),
        app: item.app.clone(),
        accent: item.accent,
        title: item.title.clone(),
        body: item.body.clone(),
        time: item.time.clone(),
        read: item.read,
        arrived: item.arrived,
    }
}

fn push_shelf() {
    let Some(extras) = EXTRAS.get() else { return };
    let items = extras
        .shelf
        .items()
        .into_iter()
        .map(|item| view::ShelfItem {
            id: item.id,
            name: item.name,
            path: item.path,
            folder: item.folder,
        })
        .collect();
    extras.notch.shelf(items);
}

fn push_clips() {
    let Some(extras) = EXTRAS.get() else { return };
    let platform = extras.app.state::<SystemPlatform>();
    let Some(clips) = platform.clipboard_history() else {
        return;
    };
    extras
        .notch
        .clipboard(clips.entries().iter().map(clip).collect());
}

fn clip(entry: &Entry) -> view::Clip {
    let (text, picture) = match &entry.content {
        Content::Text(_) => (entry.preview.to_string(), None),
        Content::Picture {
            width,
            height,
            thumbnail,
            ..
        } => (
            format!("{width} × {height}"),
            Some(view::Picture {
                width: thumbnail.width,
                height: thumbnail.height,
                bgra: thumbnail.bgra.clone(),
            }),
        ),
    };
    view::Clip {
        id: entry.id,
        text,
        picture,
        copied: Some(entry.at / 1000),
    }
}

/// Each kind of alert moves in its own way on the glass.
fn gesture(kind: beekeeper_core::notch::alerts::Kind) -> view::AlertKind {
    use beekeeper_core::notch::alerts::Kind as Of;
    match kind {
        Of::Track => view::AlertKind::Track,
        Of::AudioOutput => view::AlertKind::AudioOutput,
        Of::Controller => view::AlertKind::Controller,
        Of::ControllerGone => view::AlertKind::ControllerGone,
        Of::Drive => view::AlertKind::Drive,
        Of::DriveGone => view::AlertKind::DriveGone,
        Of::Download => view::AlertKind::Download,
        Of::Microphone => view::AlertKind::Microphone,
        Of::Camera => view::AlertKind::Camera,
        Of::Screenshot => view::AlertKind::Screenshot,
        Of::Playtime => view::AlertKind::Playtime,
        Of::GpuHot | Of::CpuHot => view::AlertKind::Hot,
        Of::Charging => view::AlertKind::Charging,
        Of::OnBattery => view::AlertKind::OnBattery,
        Of::BatteryLow => view::AlertKind::BatteryLow,
        Of::MicOn => view::AlertKind::MicOn,
        Of::MicOff => view::AlertKind::MicOff,
        Of::CapsOn => view::AlertKind::CapsOn,
        Of::CapsOff => view::AlertKind::CapsOff,
        Of::Unlock => view::AlertKind::Unlock,
        Of::TextCopied => view::AlertKind::TextCopied,
        Of::NoText => view::AlertKind::NoText,
        Of::UpdateReady | Of::UpdateFailed => view::AlertKind::Update,
        Of::Updated => view::AlertKind::Updated,
        Of::Undo => view::AlertKind::Other,
    }
}

fn push_alert(alert: Alert) {
    let Some(extras) = EXTRAS.get() else { return };
    lock(&extras.queue).push(alert, Instant::now());
    extras.woken.notify_one();
}

/// A drop-down of the app's own stays as long as the others (Short, Normal, Long).
fn push_own(mut alert: Alert) {
    let Some(extras) = EXTRAS.get() else { return };
    alert.seconds *= Length::of(&extras.app.state::<Shell>().settings()["notch"]).factor();
    push_alert(alert);
}

/// A few words with a green check for 2.1 s, as LiquidNotch's toasts.
fn toast(notch: &Notch, title: &str, length: Length) {
    notch.alert(view::Alert {
        icon: "check-circle".into(),
        title: title.into(),
        accent: [140, 224, 186],
        seconds: 2.1 * length.factor(),
        ..view::Alert::default()
    });
}

/// Only the passing alerts care about a full screen; the toasts also about a game.
fn set_full_screen(order: Order) {
    let Some(extras) = EXTRAS.get() else { return };
    let (full, game) = match order {
        Order::Hide { game, .. } => (true, game),
        Order::Show | Order::Bring { .. } => (false, false),
    };
    lock(&extras.room).full_screen = full;
    extras.gaming.store(game, Ordering::Relaxed);
    // Over a game the glass lets clicks through and does not come at a push on the top edge.
    extras.notch.game(game);
    wake(extras);
    // The call's key stays on while the notch is called, so that it can close it again.
    let keyed = match order {
        Order::Hide { .. } => true,
        Order::Show => false,
        Order::Bring { take_keys } => {
            if take_keys {
                tauri::async_runtime::spawn_blocking(move || {
                    // Once the glass shows.
                    thread::sleep(Duration::from_millis(150));
                    if let Some(games) = lock(&extras.games).as_ref() {
                        games.take_keys();
                    }
                });
            }
            return;
        }
    };
    if extras.full_screen.swap(keyed, Ordering::Relaxed) != keyed {
        register_keys(extras, extras.app.state::<Shell>().settings());
    }
}

/// The notch's shortcuts follow the settings, and what fills the screen. They are registered on the main thread, where
/// the system asks them to be.
fn register_keys(extras: &'static Extras, settings: Value) {
    let app = extras.app.clone();
    let done = extras
        .app
        .run_on_main_thread(move || register_now(&app, extras, &settings));
    if let Err(error) = done {
        eprintln!("The notch's shortcuts could not be set: {error}");
    }
}

/// `register_keys`, on the main thread: one that another program holds is said once, and kept in `taken`.
fn register_now(app: &AppHandle, extras: &Extras, settings: &Value) {
    let wanted = keys::bindings(settings, extras.full_screen.load(Ordering::Relaxed));
    let apps: Vec<_> = hotkeys::SHORTCUTS
        .iter()
        .filter_map(|name| hotkeys::shortcut_of(settings, name))
        .collect();
    let shortcuts = app.global_shortcut();
    let mut held = lock(&extras.keys);
    for (_, old) in held.drain(..) {
        // One that the app's own shortcuts took over stays registered, for them.
        if !wanted.iter().any(|(_, w)| *w == old)
            && !apps.contains(&old)
            && let Err(error) = shortcuts.unregister(old.for_system().as_str())
        {
            eprintln!("The shortcut {} could not be let go: {error}", old.shown());
        }
    }
    let mut taken = Vec::new();
    let mut said = Vec::new();
    for (key, combo) in wanted {
        let name = combo.for_system();
        if !shortcuts.is_registered(name.as_str())
            && let Err(error) = shortcuts.on_shortcut(name.as_str(), |app, pressed, event| {
                if event.state() == ShortcutState::Pressed {
                    key_pressed(app, pressed);
                }
            })
        {
            eprintln!("The shortcut {} could not be had: {error}", combo.shown());
            taken.push(key);
            said.push(combo.shown());
            continue;
        }
        held.push((key, combo));
    }
    drop(held);
    *lock(&extras.taken) = taken;
    let mut already = lock(&extras.said_taken);
    said.retain(|combo| !already.contains(combo));
    if !said.is_empty() {
        already.extend(said.iter().cloned());
        let words = format!(
            "Another program uses {}. Choose other keys in Settings > Notch.",
            said.join(", ")
        );
        log(app, "keys", &words);
        crate::desk::notify(app, "Shortcut not working", &words);
    }
}

/// `notch:status`: each shortcut setting that does not work, `taken` by another program or held by `beekeeper`'s own, and
/// whether the last sample had a graphics card's and the processor's temperature.
pub fn status(app: &AppHandle) -> (Value, Option<bool>, Option<bool>) {
    let Some(extras) = EXTRAS.get() else {
        return (json!({}), None, None);
    };
    let (answer, answered) = mpsc::channel();
    let handle = app.clone();
    let asked = app.run_on_main_thread(move || {
        let settings = handle.state::<Shell>().settings();
        // One that another program let go meanwhile is taken now.
        register_now(&handle, extras, &settings);
        let _ = answer.send(key_status(&handle, extras, &settings));
    });
    let keys = asked
        .ok()
        .and_then(|()| answered.recv_timeout(Duration::from_secs(2)).ok())
        .unwrap_or_else(|| json!({}));
    let sensed = *lock(&extras.sensed);
    (keys, sensed.map(|(gpu, _)| gpu), sensed.map(|(_, cpu)| cpu))
}

fn key_status(app: &AppHandle, extras: &Extras, settings: &Value) -> Value {
    let mut status = serde_json::Map::new();
    let mut say = |key: Key, why: &str| {
        status.insert(key.setting().to_string(), Value::from(why));
    };
    for &key in lock(&extras.taken).iter() {
        say(key, "taken");
    }
    // The call's key is registered only over a full screen: it is tried for a moment, so that it is said before then.
    if !extras.full_screen.load(Ordering::Relaxed)
        && settings["notch"]["hideInFullscreen"] != false
        && let Some((_, combo)) = keys::bindings(settings, true)
            .into_iter()
            .find(|&(key, _)| key == Key::Call)
    {
        let shortcuts = app.global_shortcut();
        let name = combo.for_system();
        if !shortcuts.is_registered(name.as_str()) {
            match shortcuts.register(name.as_str()) {
                Ok(()) => {
                    let _ = shortcuts.unregister(name.as_str());
                }
                Err(_) => say(Key::Call, "taken"),
            }
        }
    }
    for key in keys::held_by_app(settings, true) {
        say(key, "beekeeper");
    }
    Value::Object(status)
}

fn key_pressed(app: &AppHandle, pressed: &Shortcut) {
    let Some(extras) = EXTRAS.get() else { return };
    let key = lock(&extras.keys)
        .iter()
        .find(|(_, combo)| {
            let combo = combo.for_system().parse::<Shortcut>();
            combo.is_ok_and(|combo| combo == *pressed)
        })
        .map(|&(key, _)| key);
    match key {
        Some(Key::CopyText) => crate::circle::copy_from_screen(app),
        Some(Key::Microphone) => toggle_microphone(extras),
        Some(Key::Agents) => {
            if !ask_agents(extras, AgentAsk::Go) {
                let length = lock(&extras.agent_settings).1;
                toast(extras.notch, "No agent is waiting for you", length);
            }
        }
        Some(key) => panel_key(extras, key),
        None => {}
    }
}

/// The panel's, the notifications' and the call's shortcuts (`keys::press`).
fn panel_key(extras: &Extras, key: Key) {
    let asking = lock(&extras.bubbles)
        .iter()
        .flatten()
        .any(|bubble| bubble.question.is_some());
    let full_screen = extras.full_screen.load(Ordering::Relaxed);
    let Some(press) = keys::press(key, full_screen, asking) else {
        return;
    };
    if press.call
        && let Some(games) = lock(&extras.games).as_ref()
    {
        games.call();
    }
    *lock(&extras.by_key) = Some(Instant::now());
    // One that shows already stays open (the notifications' list over it) or closes, which lets Esc go.
    if lock(&extras.room).panel_open {
        arm_escape(extras);
    }
    extras.notch.toggle(match press.show {
        Show::Panel => None,
        Show::Notifications => Some(view::Page::Notifications),
        Show::Request => Some(view::Page::Agents),
    });
}

/// The microphone's key, in games too; the live alert says what it did, unless it is off.
fn toggle_microphone(extras: &'static Extras) {
    tauri::async_runtime::spawn_blocking(move || {
        let muted = system::alerts::toggle_microphone();
        let wanted = Wanted::of(&extras.app.state::<Shell>().settings()["notch"]);
        let Some(title) = alerts::microphone_key(muted, &wanted) else {
            return;
        };
        let (icon, kind) = match muted {
            None => return toast(extras.notch, title, wanted.length),
            Some(true) => ("microphone-slash", view::AlertKind::MicOff),
            Some(false) => ("microphone", view::AlertKind::MicOn),
        };
        extras.notch.alert(view::Alert {
            icon: icon.into(),
            title: title.into(),
            kind,
            seconds: 2.1 * wanted.length.factor(),
            ..view::Alert::default()
        });
    });
}

/// A few words from the notch, as its own toasts.
pub fn say(app: &AppHandle, words: &str) {
    if let Some(extras) = EXTRAS.get() {
        let length = Length::of(&app.state::<Shell>().settings()["notch"]);
        toast(extras.notch, words, length);
    }
}

/// Drops the alerts down in their turn; it sleeps until there is one.
fn pump() {
    let Some(extras) = EXTRAS.get() else { return };
    let mut queue = lock(&extras.queue);
    loop {
        queue.set_private(extras.app.state::<Shell>().private());
        let room = *lock(&extras.room);
        if let Some(alert) = queue.next(room, Instant::now()) {
            drop(queue);
            if alert.kind == beekeeper_core::notch::alerts::Kind::UpdateReady {
                keep_said(extras, &alert.title);
            }
            // A screenshot's alert shows it.
            let picture = match &alert.open {
                Some(Open::Picture(path)) => system::alerts::preview(path),
                _ => None,
            };
            extras.notch.alert(view::Alert {
                id: alert.id,
                icon: alert.icon.into(),
                title: alert.title.clone(),
                detail: alert.detail.clone(),
                accent: alert.accent,
                progress: alert.progress,
                seconds: alert.seconds,
                clickable: alert.clickable(),
                picture: picture.map(|(width, height, bgra)| view::Picture {
                    width,
                    height,
                    bgra: bgra.into(),
                }),
                kind: gesture(alert.kind),
                ..view::Alert::default()
            });
            queue = lock(&extras.queue);
            continue;
        }
        queue = match queue.wake() {
            Some(at) => {
                let left = at.saturating_duration_since(Instant::now());
                extras
                    .woken
                    .wait_timeout(queue, left)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => extras
                .woken
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner),
        };
    }
}
