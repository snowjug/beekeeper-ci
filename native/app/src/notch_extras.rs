//! What the glass notch shows beyond the voice and the panel, and what its clicks on them do: Windows notifications,
//! the shelf, the clipboard history, live alerts and games (`beekeeper_core::notch`, `beekeeper_platform::notch`). The
//! glass draws them; it hides in full screen itself, so games only add their alerts and hold back the passing ones.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::actions::Platform as _;
use beekeeper_core::notch::agents::request::Kind;
use beekeeper_core::notch::agents::watch::Pressed;
use beekeeper_core::notch::agents::{Bubble, ChoiceKind, Question, State};
use beekeeper_core::notch::alerts::{Alert, Open, Queue, Room, Wanted};
use beekeeper_core::notch::clipboard::{Content, Entry};
use beekeeper_core::notch::games::{Order, Rules};
use beekeeper_core::notch::notifications::{self, Activation, Center, Notification, Toast};
use beekeeper_core::notch::shelf::{self, Shelf};
use beekeeper_notch::{Notch, view};
use beekeeper_platform::SystemPlatform;
use beekeeper_platform::notch as system;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::shell::{self, Shell};

/// A drop-down of a notification is told from a live alert's by this bit of its id.
const NOTIFICATION: u64 = 1 << 63;
/// And one of an AI agent's news by this one.
const AGENT: u64 = 1 << 62;
/// How long a notification drops down, as LiquidNotch shows them.
const NOTIFICATION_SECONDS: f32 = 5.0;
const AGENT_SECONDS: f32 = 7.0;
/// How often the agents are looked at, while they are on.
const AGENTS_LOOK: Duration = Duration::from_secs(1);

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
}

enum AgentAsk {
    /// A press of a card's choice, by its id.
    Answer(String),
    Open(String),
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
    let shelf = Arc::new(Shelf::open(
        data.join("shelf.json"),
        shelf::copies_folder(),
        std::env::temp_dir(),
    ));
    let extras = Extras {
        app: app.clone(),
        notch,
        shelf,
        notifications: Mutex::new(Notices {
            center: Center::new(SystemTime::now()),
            watcher: None,
        }),
        queue: Mutex::default(),
        woken: Condvar::new(),
        room: Mutex::default(),
        alerts: Mutex::new(None),
        games: Mutex::new(None),
        agents: Mutex::new(None),
        agent_news: Mutex::default(),
    };
    if EXTRAS.set(extras).is_err() {
        return;
    }
    let Some(extras) = EXTRAS.get() else { return };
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
    settings_changed(&app.state::<Shell>().settings());
}

/// Starts, stops and retunes what watches, as the settings say.
pub fn settings_changed(settings: &Value) {
    let Some(extras) = EXTRAS.get() else { return };
    let notch = &settings["notch"];
    // Do not disturb (the panel's switch): only the urgent alerts drop.
    lock(&extras.room).quiet = notch["quiet"] == true;
    extras.woken.notify_one();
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
            .ok();
        }
    }
    let rules = Rules::of(notch);
    let mut games = lock(&extras.games);
    match games.as_ref() {
        Some(watcher) => watcher.set_rules(rules),
        None => {
            *games = system::games::Watcher::start(rules, |told| match told {
                system::games::Told::Alert(alert) => push_alert(alert),
                // The glass hides and comes back by itself; only what may drop changes.
                system::games::Told::Order(order) => set_full_screen(match order {
                    Order::Hide { .. } => true,
                    Order::Show | Order::Bring { .. } => false,
                }),
            })
            .inspect_err(|error| eprintln!("Games mode could not be started: {error}"))
            .ok()
            .inspect(|watcher| watcher.set_glass(extras.notch.window()));
        }
    }
    drop(games);
    watch_agents(extras, notch["agents"] == true);
}

/// A click, drop or key on one of these; false for what is not one of them.
pub fn heard(app: &AppHandle, event: &view::Event) -> bool {
    let Some(extras) = EXTRAS.get() else {
        return false;
    };
    match event {
        view::Event::Notification(id, view::ItemAction::Open) => open_notification(app, *id),
        view::Event::Notification(id, view::ItemAction::Remove) => {
            change_notifications(extras, |center| center.dismiss(*id));
        }
        view::Event::Notification(_, view::ItemAction::Clear) => {
            change_notifications(extras, Center::clear);
        }
        view::Event::Alert(id) if id & NOTIFICATION != 0 => {
            open_notification(app, id & !NOTIFICATION);
        }
        view::Event::Alert(id) if id & AGENT != 0 => {
            let bubble = lock(&extras.agent_news).get(id).cloned();
            if let Some(bubble) = bubble {
                ask_agents(extras, AgentAsk::Open(bubble));
            }
        }
        view::Event::Alert(id) => {
            let open = lock(&extras.queue).click(*id);
            // The player, the Controls and the System pages are the panel's.
            if let Some(open) = open.filter(|open| {
                !matches!(open, Open::Player | Open::Controls | Open::System)
            }) {
                tauri::async_runtime::spawn_blocking(move || system::alerts::open(&open));
            }
        }
        view::Event::Shelf(id, view::ItemAction::Open) => {
            if let Some(item) = extras.shelf.get(*id) {
                tauri::async_runtime::spawn_blocking(move || system::shelf::open(&item.path));
            }
        }
        view::Event::Shelf(id, view::ItemAction::Remove) => extras.shelf.remove(*id),
        view::Event::Shelf(_, view::ItemAction::Clear) => extras.shelf.clear(),
        view::Event::Dropped(paths) => {
            // Before the drop handler returns: what the source removes afterwards is copied first.
            if shelf::enabled(&app.state::<Shell>().settings()) {
                extras.shelf.drop_files(paths);
            }
        }
        // Files that are only inside the program they were dragged from (a browser's picture): kept as copies.
        view::Event::DroppedBytes(files) => {
            if shelf::enabled(&app.state::<Shell>().settings()) {
                let copies = shelf::copies_folder();
                let paths: Vec<_> = files
                    .iter()
                    .filter_map(|file| shelf::save_virtual(&copies, &file.name, &file.data))
                    .collect();
                extras.shelf.drop_files(&paths);
            }
        }
        view::Event::Agent(id) => ask_agents(extras, AgentAsk::Open(id.clone())),
        view::Event::AgentAnswer(_, choice) => {
            ask_agents(extras, AgentAsk::Answer(choice.clone()));
        }
        view::Event::Clipboard(id, action) => clipboard(app, *id, *action),
        view::Event::CopyText => crate::circle::copy_from_screen(app),
        view::Event::Settings => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = crate::preferences::open(&app, Some("notch")) {
                    eprintln!("The settings could not be opened: {error}");
                }
            });
        }
        _ => return false,
    }
    true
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

fn ask_agents(extras: &Extras, ask: AgentAsk) {
    if let Some(agents) = lock(&extras.agents).as_ref() {
        let _ = agents.send(ask);
    }
}

/// Looks at the agents once a second and answers the presses, until the sender is dropped.
fn agents_thread(extras: &'static Extras, asked: &mpsc::Receiver<AgentAsk>) {
    let Some(mut watcher) = system::agents::Watcher::new() else {
        eprintln!("The agents cannot be watched on this PC.");
        return;
    };
    let mut looked: Option<Instant> = None;
    let mut news = 0;
    loop {
        let wait = looked.map_or(Duration::ZERO, |at| AGENTS_LOOK.saturating_sub(at.elapsed()));
        match asked.recv_timeout(wait) {
            Ok(AgentAsk::Open(bubble)) => watcher.open(&bubble),
            Ok(AgentAsk::Answer(choice)) => press(extras, &mut watcher, &choice),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if looked.is_some_and(|at| at.elapsed() < AGENTS_LOOK) {
            continue;
        }
        looked = Some(Instant::now());
        let look = watcher.look();
        extras.notch.agents(look.bubbles.iter().map(agent).collect());
        for item in look.news {
            news += 1;
            let id = AGENT | news;
            lock(&extras.agent_news).insert(id, item.bubble);
            extras.notch.alert(view::Alert {
                id,
                app: item.logo.into(),
                title: item.title,
                detail: item.detail,
                seconds: AGENT_SECONDS,
                clickable: true,
                ..view::Alert::default()
            });
        }
    }
    extras.notch.agents(Vec::new());
}

/// A no goes at once; a yes is asked once more in a window of the system, and recorded before it is sent.
fn press(extras: &Extras, watcher: &mut system::agents::Watcher, choice: &str) {
    let app = extras.app.clone();
    match watcher.press(choice) {
        Pressed::Done(Some(record)) => {
            crate::guardian_page::write(&app, record);
        }
        Pressed::Done(None) => {}
        Pressed::Confirm(confirm) => {
            let yes = shell::confirmed_in_a_window(&app, &confirm.text, confirm.button);
            watcher.confirm(confirm, yes, &mut |record| {
                crate::guardian_page::write(&app, record)
            });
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
        detail: bubble
            .question
            .as_ref()
            .map_or_else(|| bubble.detail.clone(), |question| question.title.clone()),
        seconds: bubble.seconds,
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
        view::ItemAction::Clear => {
            clips.clear();
        }
    }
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
                extras.notch.alert(view::Alert {
                    id: 0,
                    icon: "warning".into(),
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
        notices.center = Center::new(SystemTime::now());
        drop(notices);
        if had {
            extras.notch.notifications(Vec::new());
        }
        return;
    }
    if notices.watcher.is_none() {
        notices.center = Center::new(SystemTime::now());
        notices.watcher = system::notifications::watch(arrived);
    }
}

/// What Windows has now: the list, and a drop-down for what has just arrived.
fn arrived(toasts: Vec<Toast>) {
    let Some(extras) = EXTRAS.get() else { return };
    let mut new = Vec::new();
    change_notifications(extras, |center| new = center.update(&toasts));
    let screenshots = Wanted::of(&extras.app.state::<Shell>().settings()["notch"]).screenshots;
    // Do not disturb holds the drop-downs; the list and the bell still show them.
    if extras.app.state::<Shell>().settings()["notch"]["quiet"] == true {
        return;
    }
    let shown = new
        .into_iter()
        .find(|item| !(screenshots && item.is_screenshot()));
    if let Some(item) = shown {
        extras.notch.alert(view::Alert {
            id: NOTIFICATION | item.id,
            icon: "bell".into(),
            app: item.app_id,
            title: item.title,
            detail: item.body,
            accent: item.accent,
            seconds: NOTIFICATION_SECONDS,
            clickable: true,
            ..view::Alert::default()
        });
    }
}

fn change_notifications(extras: &Extras, change: impl FnOnce(&mut Center)) {
    let items = {
        let mut notices = lock(&extras.notifications);
        change(&mut notices.center);
        notices.center.items().iter().map(notification).collect()
    };
    extras.notch.notifications(items);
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
    extras.notch.clipboard(clips.entries().iter().map(clip).collect());
}

fn clip(entry: &Entry) -> view::Clip {
    let (text, picture) = match &entry.content {
        Content::Text(_) => (entry.preview.to_string(), None),
        Content::Picture { thumbnail, .. } => (
            String::new(),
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
    }
}

fn push_alert(alert: Alert) {
    let Some(extras) = EXTRAS.get() else { return };
    lock(&extras.queue).push(alert, Instant::now());
    extras.woken.notify_one();
}

fn set_full_screen(full_screen: bool) {
    let Some(extras) = EXTRAS.get() else { return };
    lock(&extras.room).full_screen = full_screen;
    extras.woken.notify_one();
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
            extras.notch.alert(view::Alert {
                id: alert.id,
                icon: alert.icon.into(),
                title: alert.title.clone(),
                detail: alert.detail.clone(),
                accent: alert.accent,
                progress: alert.progress,
                seconds: alert.seconds,
                clickable: alert.clickable(),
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
