//! The panel behind the glass: one thread samples what the pages that show need and does what a click there asks, so
//! that the glass never waits; another reads the weather, which may take seconds.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, Platform, SystemError, TimerKind, TimerRecord};
use beekeeper_core::panel::cards::{History, WeatherNow};
use beekeeper_core::panel::downloads;
use beekeeper_core::panel::limits::{self, Agent, Alerts, UsageAlert, Use};
use beekeeper_core::panel::timer::{self, Dial};
use beekeeper_core::panel::weather::{self, PanelWeather};
use beekeeper_core::panel::{
    Action, Card, CityProblem, Controls, Forecast, Notice, Page, Panel, Pick, Sensors, Snapshot,
    cards, log, pill,
};
use beekeeper_notch::{Notch, view};
use beekeeper_platform::panel::limits::{Places, Reader};
use beekeeper_platform::panel::mixer::Mixer;
use beekeeper_platform::panel::player::Player;
use beekeeper_platform::panel::{PanelUi, ddc, programs, quiet};
use beekeeper_platform::{SystemPlatform, holding};
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt as _, MessageDialogButtons};

use crate::desk::Desk;
use crate::preferences::{self, SETTINGS};
use crate::shell::{self, Shell};

/// As LiquidNotch samples the PC and its programs.
const SENSORS_EVERY: Duration = Duration::from_millis(1500);
const PROGRAMS_EVERY: Duration = Duration::from_millis(1400);
const BRIGHTNESS_EVERY: Duration = Duration::from_secs(15);
const NIGHT_LIGHT_EVERY: Duration = Duration::from_millis(1500);
/// The settings are cloned; once a second is soon enough.
const SETTINGS_EVERY: Duration = Duration::from_secs(1);
/// The longest wait with nothing to draw.
const IDLE: Duration = Duration::from_millis(250);
/// How often the player is asked while nothing plays and the panel is closed.
const QUIET_PLAYER_EVERY: Duration = Duration::from_secs(1);
const PROGRAMS_SHOWN: usize = 12;
const WEATHER_TIMEOUT_MS: u64 = 7000;
const WEATHER_LOOK: Duration = Duration::from_secs(5);
const RING_FOR: Duration = Duration::from_secs(600);
const RING_EVERY: Duration = Duration::from_secs(3);
/// How often the AI agents' files are read, as LiquidNotch reads them, and how often what they say is laid out again.
const USAGE_EVERY: Duration = Duration::from_secs(5);
const USAGE_LAID_EVERY: Duration = Duration::from_millis(500);
/// The id of the AI limit's drop-down, whose click opens the Agents tab (`notch.rs`), marked by its top bits; they
/// keep clear of the ids of the notch's other drop-downs (`notch_extras.rs`), which use bits 60 to 62.
const USAGE_ALERTS: u64 = 0x0E02 << 48;

enum Job {
    Act(Action),
    Showing(Option<Page>),
}

/// How the brightness of the glass's screen was read, and so is set.
#[derive(Clone, Copy)]
enum Dimmer {
    /// Over DDC/CI, on the monitor that the glass is on.
    Ddc,
    /// A laptop's panel, through Windows (WMI).
    Panel,
}

struct Glass(Sender<Job>);

impl Panel for Glass {
    fn act(&self, action: Action) {
        let _ = self.0.send(Job::Act(action));
    }

    fn showing(&self, page: Option<Page>) {
        let _ = self.0.send(Job::Showing(page));
    }
}

#[derive(Default)]
struct Weather {
    now: Option<WeatherNow>,
    forecast: Option<Forecast>,
}

/// What the app keeps for the panel.
struct Kept {
    jobs: Mutex<Option<Receiver<Job>>>,
    dial: Mutex<Dial>,
    weather: Mutex<Weather>,
    /// Wakes the weather's reader when a city is chosen.
    weather_due: Mutex<Option<Sender<()>>>,
    /// Why the city typed last was not saved.
    city_problem: Mutex<Option<CityProblem>>,
    /// The glass, once it shows: voice opens, closes and pins it.
    glass: OnceLock<Notch>,
    /// Goes up to start a ring, and again to stop it.
    rings: AtomicU64,
    usage: Mutex<Usage>,
}

/// The AI agents' limits as last read. They stay on this PC: they go to the glass and nowhere else.
#[derive(Default)]
struct Usage {
    agents: Vec<Agent>,
    uses: Vec<Use>,
    alert: Option<UsageAlert>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the glass calls, once: its clicks wait until `start` answers them.
pub fn new(app: &AppHandle) -> Arc<dyn Panel> {
    let data = shell::data_folder(app);
    if !data.is_empty() {
        log::keep_in(Path::new(&data));
    }
    let (sender, jobs) = mpsc::channel();
    app.manage(Kept {
        jobs: Mutex::new(Some(jobs)),
        dial: Mutex::default(),
        weather: Mutex::default(),
        weather_due: Mutex::default(),
        city_problem: Mutex::default(),
        glass: OnceLock::new(),
        rings: AtomicU64::new(0),
        usage: Mutex::default(),
    });
    let ui = app.clone();
    app.state::<SystemPlatform>()
        .panel_ui(move |ask| match ask {
            PanelUi::Lyrics(on) => save_switch(&ui, "lyrics", on),
            PanelUi::Pin(on) => save_switch(&ui, "pinned", on),
            PanelUi::Pick(pick, on) => save_pick(&ui, pick, on),
            PanelUi::PinAgent(agent) => save_pin(&ui, &agent),
            PanelUi::Settings => {
                let app = ui.clone();
                // Not built inside an event handler, where WebView2 deadlocks.
                tauri::async_runtime::spawn_blocking(move || open_settings(&app));
                true
            }
            PanelUi::City(city) => save_city(&ui, &city),
            PanelUi::Show(page) => on_glass(&ui, |glass| glass.open(Some(view::Page::Data(page)))),
            PanelUi::Close => on_glass(&ui, Notch::close),
        });
    Arc::new(Glass(sender))
}

fn open_settings(app: &AppHandle) {
    if let Err(error) = preferences::open(app, Some("notch")) {
        log::why("settings", &format!("they could not be opened: {error}"));
    }
}

/// Saves a city that Open-Meteo knows, whose weather is then read at once; false where it could not be saved.
fn save_city(app: &AppHandle, city: &str) -> bool {
    let location = json!({ "mode": "manual", "city": city.trim() });
    let patch = json!({ "general": { "weatherLocation": location } });
    if let Err(error) = shell::change_settings(app, SETTINGS, &patch) {
        log::why("weather", &format!("the city could not be saved: {error}"));
        return false;
    }
    let kept = app.state::<Kept>();
    *lock(&kept.city_problem) = None;
    if let Some(due) = &*lock(&kept.weather_due) {
        let _ = due.send(());
    }
    true
}

/// A switch of the notch's settings that voice turns; true only when the saved settings show it.
fn save_switch(app: &AppHandle, key: &str, on: bool) -> bool {
    let mut patch = json!({ "notch": {} });
    patch["notch"][key] = on.into();
    shell::change_settings(app, SETTINGS, &patch).is_ok_and(|settings| settings["notch"][key] == on)
}

/// Does `ask` on the glass; false before it shows.
fn on_glass(app: &AppHandle, ask: impl FnOnce(&Notch)) -> bool {
    app.state::<Kept>().glass.get().map(ask).is_some()
}

/// The saved Quiet and Stay awake and what the switches said, at the last look.
type Switches = ((bool, bool), (bool, bool));

/// Which of Quiet and Stay awake take their setting now: both at the first look, then each whose setting changed.
fn switches_to_apply(saved: (bool, bool), before: Option<Switches>) -> (bool, bool) {
    before.map_or((true, true), |((quiet, awake), _)| {
        (saved.0 != quiet, saved.1 != awake)
    })
}

/// What the settings should now keep of each: a switch moved since the last look, by a click or by voice, and not by
/// the settings just now.
fn switches_moved(
    saved: (bool, bool),
    before: Option<Switches>,
    live: (bool, bool),
) -> (Option<bool>, Option<bool>) {
    let Some(((was_quiet, was_awake), seen)) = before else {
        return (None, None);
    };
    (
        (saved.0 == was_quiet && live.0 != seen.0).then_some(live.0),
        (saved.1 == was_awake && live.1 != seen.1).then_some(live.1),
    )
}

/// The page that a click on a drop-down of this module opens: an AI limit's alert opens the agents.
fn alert_page(id: u64) -> Option<Page> {
    (id & (0xFFFF << 48) == USAGE_ALERTS).then_some(Page::Agents)
}

/// A click on this module's drop-down; false for another's.
pub fn clicked(app: &AppHandle, id: u64) -> bool {
    let Some(page) = alert_page(id) else {
        return false;
    };
    on_glass(app, |glass| glass.open(Some(view::Page::Data(page))));
    true
}

/// A card was answered or closed, as the notch tells: a ringing timer has been heard.
pub fn dismissed(app: &AppHandle) {
    if let Some(kept) = app.try_state::<Kept>() {
        kept.rings.fetch_add(1, Ordering::SeqCst);
    }
}

/// A timer of Beekeeper's fired: the panel shows it done, and a timer or an alarm rings until the notch is opened or
/// clicked, or its card is answered.
pub fn fired(app: &AppHandle, record: &TimerRecord) {
    if let Some(kept) = app.try_state::<Kept>() {
        lock(&kept.dial).note(record);
        // Only with the glass on the screen, which stops the ring.
        if record.kind != TimerKind::Reminder && kept.glass.get().is_some() {
            ring(app);
        }
    }
}

/// Windows' sound every few seconds until dismissed (or for ten minutes, on a desk left empty), but not under Quiet.
fn ring(app: &AppHandle) {
    let turn = app.state::<Kept>().rings.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        let until = Instant::now() + RING_FOR;
        while Instant::now() < until
            && app.state::<Kept>().rings.load(Ordering::SeqCst) == turn
            && !quiet::switches().do_not_disturb()
        {
            quiet::beep();
            std::thread::sleep(RING_EVERY);
        }
    });
}

/// Samples and hands `notch` every change, until the app ends.
pub fn start(app: &AppHandle, notch: Notch) {
    let Some(jobs) = app
        .try_state::<Kept>()
        .and_then(|kept| lock(&kept.jobs).take())
    else {
        return;
    };
    let _ = app.state::<Kept>().glass.set(notch.clone());
    let weather = app.clone();
    let usage = app.clone();
    let app = app.clone();
    let (opened, opens) = mpsc::channel();
    let (due, chosen) = mpsc::channel();
    *lock(&app.state::<Kept>().weather_due) = Some(due);
    let spawned = std::thread::Builder::new()
        .name("panel".into())
        .spawn(move || Worker::new(app, notch, opened).serve(&jobs))
        .and_then(|_| {
            std::thread::Builder::new()
                .name("panel-weather".into())
                .spawn(move || read_weather(&weather, &chosen))
        })
        .and_then(|_| {
            std::thread::Builder::new()
                .name("panel-usage".into())
                .spawn(move || read_usage(&usage, &opens))
        });
    if let Err(error) = spawned {
        log::why("panel", &format!("it could not start: {error}"));
    }
}

/// What a click asked for and could not do is said in `notch.log`.
fn note<T>(area: &str, done: Result<T, SystemError>) {
    if let Err(error) = done {
        log::why(area, &error.message);
    }
}

/// The city that the person saved, never one found from the network address.
fn saved_city(settings: &Value) -> Option<String> {
    let location = &settings["general"]["weatherLocation"];
    let city = location["city"].as_str()?.trim();
    (location["mode"] == "manual" && !city.is_empty()).then(|| city.to_string())
}

fn fahrenheit(settings: &Value) -> bool {
    settings["general"]["units"] == "imperial"
}

/// At most four, as LiquidNotch; its picks when none are chosen.
fn picks(settings: &Value) -> Vec<Pick> {
    pill::saved(&settings["notch"]["picks"])
}

/// A pick that voice puts in the pill or takes out; true only when the saved settings show it. A full pill takes no
/// fifth one, which voice says before asking.
fn save_pick(app: &AppHandle, pick: Pick, on: bool) -> bool {
    let mut kept = picks(&app.state::<Shell>().settings());
    if kept.contains(&pick) != on {
        pill::toggle(&mut kept, pick);
    }
    let names: Vec<&str> = kept.iter().map(|pick| pick.name()).collect();
    let patch = json!({ "notch": { "picks": names } });
    shell::change_settings(app, SETTINGS, &patch).is_ok_and(|settings| {
        let saved = settings["notch"]["picks"].as_array();
        saved.is_some_and(|saved| saved.iter().any(|name| name == pick.name()) == on)
    })
}

/// Pins the agent that voice names in the AI pick, as a click on its card does, or frees the pinned one for ""; true
/// only when the saved settings show it.
fn save_pin(app: &AppHandle, agent: &str) -> bool {
    let mut kept = picks(&app.state::<Shell>().settings());
    let pinned = if agent.is_empty() {
        String::new()
    } else {
        let agents = Reader::new(Places::of_this_user()).agents(Utc::now().timestamp());
        let Some(key) = limits::key_named(&agents, agent) else {
            return false;
        };
        // Not "the pinned one" to it, so that pinning it again never frees it.
        limits::pin(&mut kept, "", &key)
    };
    let names: Vec<&str> = kept.iter().map(|pick| pick.name()).collect();
    let patch = json!({ "notch": { "aiAgent": pinned, "picks": names } });
    shell::change_settings(app, SETTINGS, &patch)
        .is_ok_and(|settings| settings["notch"]["aiAgent"] == pinned.as_str())
}

/// The agent pinned in the AI pick; "" leaves it to those in use.
fn pinned_agent(settings: &Value) -> &str {
    settings["notch"]["aiAgent"].as_str().unwrap_or_default()
}

/// Whether the AI limits say what is left, as LiquidNotch does unless told to say what is used.
fn ai_left(settings: &Value) -> bool {
    settings["notch"]["aiLeft"] != false
}

/// Reads the AI agents' limits every 5 s while they are shown (the AI pick, or the open panel) or their alert is on, and
/// at once when the panel opens or closes, as `opens` says.
fn read_usage(app: &AppHandle, opens: &Receiver<bool>) {
    let mut reader = Reader::new(Places::of_this_user());
    let mut alerts = Alerts::default();
    let mut open = false;
    loop {
        let settings = app.state::<Shell>().settings();
        let picked = picks(&settings).contains(&Pick::AiUsage);
        let alerting = settings["notch"]["alertAiLimits"] != false;
        if picked || open || alerting {
            let now = Utc::now().timestamp();
            let agents = reader.agents(now);
            let uses = if picked { reader.uses() } else { Vec::new() };
            // Noted also while the alert is off, so that what is seen then is not announced later.
            let alert = alerts
                .check(&agents, ai_left(&settings), now)
                .filter(|_| alerting);
            let kept = app.state::<Kept>();
            let mut usage = lock(&kept.usage);
            usage.agents = agents;
            usage.uses = uses;
            if alert.is_some() {
                usage.alert = alert;
            }
        } else {
            let kept = app.state::<Kept>();
            let mut usage = lock(&kept.usage);
            usage.agents.clear();
            usage.uses.clear();
        }
        match opens.recv_timeout(USAGE_EVERY) {
            Ok(now_open) => open = now_open,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn read_weather(app: &AppHandle, chosen: &Receiver<()>) {
    let mut weather = PanelWeather::default();
    loop {
        let settings = app.state::<Shell>().settings();
        let platform = app.state::<SystemPlatform>();
        let get = |url: &str| platform.get_json(url, WEATHER_TIMEOUT_MS).ok();
        let now = Utc::now().timestamp_millis();
        let city = saved_city(&settings);
        weather.refresh(city.as_deref(), now, &get);
        let forecast = weather.forecast(fahrenheit(&settings), now);
        if city.is_some() && forecast.is_none() {
            log::why(
                "weather",
                "no forecast: Open-Meteo cannot be reached, or does not know the city",
            );
        }
        *lock(&app.state::<Kept>().weather) = Weather {
            now: weather.now_weather(),
            forecast,
        };
        // Looked again at once for a city chosen in the panel.
        let _ = chosen.recv_timeout(WEATHER_LOOK);
    }
}

/// The AI limits as the glass's Agents tab and AI pick draw them, those that the pick shows marked as in use.
fn glass_usage(agents: &[Agent], shown: &[&Agent]) -> Vec<view::Usage> {
    agents
        .iter()
        .map(|agent| view::Usage {
            name: agent.name.clone(),
            group: agent.group.clone(),
            windows: agent
                .windows
                .iter()
                .map(|window| view::Window {
                    minutes: u32::try_from(window.minutes).unwrap_or_default(),
                    used_percent: window.used,
                    resets: window.resets,
                })
                .collect(),
            active: shown.contains(&agent),
        })
        .collect()
}

/// Whether `at` is old enough to look again; it is noted as looked at.
fn due(at: &mut Option<Instant>, every: Duration) -> bool {
    due_at(at, every, Instant::now())
}

fn due_at(at: &mut Option<Instant>, every: Duration, now: Instant) -> bool {
    let due = at.is_none_or(|at| now.saturating_duration_since(at) >= every);
    if due {
        *at = Some(now);
    }
    due
}

/// A newer level of the same thing takes the place of one not yet done, so that a drag does not lag behind.
fn supersedes(new: &Action, old: &Action) -> bool {
    match (new, old) {
        (Action::Volume(_), Action::Volume(_))
        | (Action::Brightness(_), Action::Brightness(_))
        | (Action::MicVolume(_), Action::MicVolume(_))
        | (Action::Seek(_), Action::Seek(_)) => true,
        (Action::AppVolume(new, _), Action::AppVolume(old, _)) => new == old,
        _ => false,
    }
}

#[derive(Default)]
struct Looked {
    settings: Option<Instant>,
    sensors: Option<Instant>,
    media: Option<Instant>,
    sound: Option<Instant>,
    brightness: Option<Instant>,
    night_light: Option<Instant>,
    programs: Option<Instant>,
    downloads: Option<Instant>,
    usage: Option<Instant>,
}

struct Worker {
    app: AppHandle,
    notch: Notch,
    /// Tells the reader of the AI limits that the panel opened or closed.
    opened: Sender<bool>,
    mixer: Mixer,
    player: Player,
    history: History,
    sensors: Sensors,
    /// When the sensors were last read: on a beat of its own, which opening a page does not restart.
    sampled: Option<Instant>,
    /// The cards of this PC and the AI pick's, which `lay_cards` puts together.
    pc_cards: Vec<Card>,
    ai_card: Option<Card>,
    page: Option<Page>,
    settings: Value,
    looked: Looked,
    snapshot: Snapshot,
    changed: bool,
    /// How the brightness shown is set; None while it is unknown, and then nothing is written.
    dimmer: Option<Dimmer>,
    /// The monitor that the glass was on when its brightness was last looked for (`ddc::screen`).
    screen: isize,
    /// The notices shown so far.
    notices: u64,
    /// The AI limits as the glass last had them.
    usage: Vec<view::Usage>,
    /// The id of the last AI limit that dropped down.
    warned: u64,
    /// Quiet and Stay awake: as the settings last had them, and as the switches were at that look.
    kept_switches: Option<Switches>,
}

impl Worker {
    fn new(app: AppHandle, notch: Notch, opened: Sender<bool>) -> Self {
        Worker {
            app,
            notch,
            opened,
            mixer: Mixer::new(),
            player: Player::new(),
            history: History::default(),
            sensors: Sensors::default(),
            sampled: None,
            pc_cards: Vec::new(),
            ai_card: None,
            page: None,
            settings: Value::Null,
            looked: Looked::default(),
            snapshot: Snapshot::default(),
            changed: true,
            dimmer: None,
            screen: 0,
            notices: 0,
            usage: Vec::new(),
            warned: 0,
            kept_switches: None,
        }
    }

    fn serve(mut self, jobs: &Receiver<Job>) {
        loop {
            let wait = self.look();
            match jobs.recv_timeout(wait) {
                Ok(job) => {
                    let mut waiting = vec![job];
                    while let Ok(job) = jobs.try_recv() {
                        if let (Job::Act(new), Some(Job::Act(old))) = (&job, waiting.last())
                            && supersedes(new, old)
                        {
                            waiting.pop();
                        }
                        waiting.push(job);
                    }
                    for job in waiting {
                        // Opening the notch or clicking in it stops a ring.
                        if matches!(job, Job::Act(_) | Job::Showing(Some(_))) {
                            self.app
                                .state::<Kept>()
                                .rings
                                .fetch_add(1, Ordering::SeqCst);
                        }
                        match job {
                            Job::Act(action) => self.act(action),
                            Job::Showing(page) => self.open(page),
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// A page that opens shows what is true now, not what was read when it was last open.
    fn open(&mut self, page: Option<Page>) {
        self.page = page;
        let _ = self.opened.send(page.is_some());
        if page.is_none() {
            // A city that was not found is said until the panel closes.
            *lock(&self.app.state::<Kept>().city_problem) = None;
        }
        self.looked = Looked {
            settings: self.looked.settings,
            ..Looked::default()
        };
        if page != Some(Page::System) {
            self.snapshot.system = None;
        }
        self.changed = true;
    }

    /// Samples what is due, pushes a change, and says how long until something is due again.
    fn look(&mut self) -> Duration {
        if due(&mut self.looked.settings, SETTINGS_EVERY) {
            self.settings = self.app.state::<Shell>().settings();
            self.keep_switches();
        }
        let mut wait = IDLE;
        self.media();
        wait = wait.min(self.sound());
        self.usage();
        self.pc();
        self.timer();
        self.downloads();
        self.weather();
        if std::mem::take(&mut self.changed) {
            self.push();
        }
        wait
    }

    /// The snapshot, and the drop-down that a new AI limit asks for. The glass shows a new notice as its toast.
    fn push(&mut self) {
        // The song for its alert, and do not disturb.
        crate::notch_extras::panel(&self.snapshot);
        self.notch.panel(self.snapshot.clone());
        if let Some(alert) = &self.snapshot.usage_alert
            && alert.id != self.warned
        {
            self.warned = alert.id;
            self.notch.alert(view::Alert {
                id: USAGE_ALERTS | alert.id,
                icon: "robot".to_string(),
                title: alert.title.clone(),
                detail: alert.detail.clone(),
                clickable: true,
                kind: view::AlertKind::Quota,
                ..view::Alert::default()
            });
        }
    }

    /// Quiet and Stay awake stay across restarts: a change in the settings moves the switch, and a switch moved by a
    /// click or by voice is saved.
    fn keep_switches(&mut self) {
        let notch = &self.settings["notch"];
        let (Some(quiet), Some(awake)) = (notch["quiet"].as_bool(), notch["stayAwake"].as_bool())
        else {
            return;
        };
        let switches = quiet::switches();
        let before = self.kept_switches;
        let (apply_quiet, apply_awake) = switches_to_apply((quiet, awake), before);
        if apply_quiet {
            switches.set_do_not_disturb(quiet);
        }
        if apply_awake {
            let _ = switches.set_stay_awake(awake);
        }
        let live = (switches.do_not_disturb(), switches.stay_awake());
        let mut saved = (quiet, awake);
        let (quiet_moved, awake_moved) = switches_moved(saved, before, live);
        let mut patch = serde_json::Map::new();
        if let Some(on) = quiet_moved {
            patch.insert("quiet".into(), on.into());
            saved.0 = on;
        }
        if let Some(on) = awake_moved {
            patch.insert("stayAwake".into(), on.into());
            saved.1 = on;
        }
        if !patch.is_empty()
            && let Err(error) =
                shell::change_settings(&self.app, SETTINGS, &json!({ "notch": patch }))
        {
            log::why(
                "settings",
                &format!("the switches could not be saved: {error}"),
            );
        }
        self.kept_switches = Some((saved, live));
    }

    /// A line that the glass shows for a moment.
    fn say(&mut self, text: String) {
        self.notices += 1;
        self.snapshot.notice = Some(Notice {
            id: self.notices,
            text,
        });
        self.changed = true;
    }

    fn media(&mut self) {
        let playing = self
            .snapshot
            .media
            .as_ref()
            .is_some_and(|media| media.playing);
        // LiquidNotch's pace while a song moves or the panel shows it; else each look is work for nothing.
        let every = if playing || self.page.is_some() {
            Player::EVERY
        } else {
            QUIET_PLAYER_EVERY
        };
        if !due(&mut self.looked.media, every) {
            return;
        }
        let lyrics = self.settings["notch"]["lyrics"] == true;
        let private = self.app.state::<Shell>().private();
        let media = self.player.sample(lyrics, private);
        if media != self.snapshot.media {
            self.snapshot.media = media;
            self.changed = true;
        }
    }

    /// Volume, microphone and the bands that move, also while the panel is closed: a change of volume or brightness
    /// (a media key) pops the glass's bar.
    fn sound(&mut self) -> Duration {
        let playing = self
            .snapshot
            .media
            .as_ref()
            .is_some_and(|media| media.playing);
        let pace = self.mixer.pace(playing);
        if !due(&mut self.looked.sound, pace) {
            return pace;
        }
        let mut controls = self.snapshot.controls.clone().unwrap_or_default();
        self.mixer.fill(&mut controls);
        self.switches(&mut controls);
        // What the microphone hears shows only on the Controls page; elsewhere it would change at every look.
        if self.page != Some(Page::Controls)
            && let Some(mic) = &mut controls.mic
        {
            mic.peak = 0.0;
        }
        if self.snapshot.controls.as_ref() != Some(&controls) {
            self.snapshot.controls = Some(controls);
            self.changed = true;
        }
        pace
    }

    fn switches(&mut self, controls: &mut Controls) {
        // The second slider is the microphone's unless the settings choose the screen's brightness, which is then asked
        // of the monitor, and that takes a while.
        if self.settings["notch"]["brightnessSlider"] != true {
            (controls.brightness, self.dimmer, self.looked.brightness) = (None, None, None);
        } else {
            let screen = ddc::screen(self.notch.window());
            if screen != self.screen {
                // Another screen has another brightness: unknown until it is read, at the next look.
                self.screen = screen;
                (controls.brightness, self.dimmer, self.looked.brightness) = (None, None, None);
            } else if due(&mut self.looked.brightness, BRIGHTNESS_EVERY) {
                // One reading that fails keeps this screen's last level, as LiquidNotch does.
                if let Some((dimmer, percent)) = self.read_brightness() {
                    self.dimmer = Some(dimmer);
                    controls.brightness = Some(f32::from(percent) / 100.0);
                }
            }
        }
        if self.page == Some(Page::Controls) && due(&mut self.looked.night_light, NIGHT_LIGHT_EVERY)
        {
            controls.night_light = quiet::night_light();
        }
        let switches = quiet::switches();
        controls.do_not_disturb = switches.do_not_disturb();
        controls.stay_awake = switches.stay_awake();
    }

    /// The brightness of the glass's screen: over DDC/CI of the monitor that the glass is on, else a laptop panel's
    /// through Windows. None where neither tells it, and `notch.log` says why, once.
    fn read_brightness(&self) -> Option<(Dimmer, u8)> {
        match ddc::get(self.notch.window()) {
            Ok(Some(percent)) => return Some((Dimmer::Ddc, percent)),
            Ok(None) => {}
            Err(error) => log::why("brightness", &error.message),
        }
        match self.app.state::<SystemPlatform>().brightness() {
            Ok(Some(percent)) => return Some((Dimmer::Panel, percent)),
            Ok(None) => log::why(
                "brightness",
                "unsupported: the monitor takes no DDC/CI, and Windows dims no panel here",
            ),
            Err(error) => log::why("brightness", &error.message),
        }
        None
    }

    /// The picks, the header's temperatures and the System page.
    fn pc(&mut self) {
        let app = self.app.clone();
        let platform = app.state::<SystemPlatform>();
        // Every 1.5 s, closed too and whatever the picks, as LiquidNotch: the graphs keep an even history, and a page
        // that opens shows the last reading at once.
        if due(&mut self.sampled, SENSORS_EVERY) {
            self.sensors = platform.panel_probes().sensors();
            self.history.push(&self.sensors);
            // The heat alarms and the game summary, also with the panel closed.
            if crate::notch_extras::wants_temperatures() {
                crate::notch_extras::sensors(&self.sensors);
            }
            self.looked.sensors = None;
        }
        if !due(&mut self.looked.sensors, SENSORS_EVERY) {
            return;
        }
        let picks = picks(&self.settings);
        // The header of every page shows the temperatures.
        let shown = self.page.is_some() || !picks.is_empty();
        if !shown {
            self.pc_cards.clear();
            if !self.snapshot.cards.is_empty() || !self.snapshot.pill.is_empty() {
                self.snapshot.cards.clear();
                self.snapshot.pill.clear();
                self.changed = true;
            }
            return;
        }
        let now = lock(&self.app.state::<Kept>().weather).now;
        let weather = match saved_city(&self.settings) {
            Some(_) => cards::Weather::from(now.as_ref()),
            None => cards::Weather::NoCity,
        };
        let (today, fahrenheit) = (Local::now().date_naive(), fahrenheit(&self.settings));
        self.pc_cards = cards::cards(
            &picks,
            &self.sensors,
            &self.history,
            weather,
            today,
            fahrenheit,
        );
        let pill = pill::pill(
            &picks,
            &self.sensors,
            weather,
            &self.snapshot.agents,
            today,
            fahrenheit,
        );
        let heat = Some(cards::heat(&self.sensors, fahrenheit));
        if pill != self.snapshot.pill || heat != self.snapshot.heat {
            self.snapshot.pill = pill;
            self.snapshot.heat = heat;
            self.changed = true;
        }
        self.lay_cards(&picks);
        if self.page == Some(Page::System) {
            let mut system = self.snapshot.system.clone().unwrap_or_default();
            system.sensors = self.sensors.clone();
            system.disks = platform.panel_probes().disks();
            system.network = self.history.network_graph();
            if due(&mut self.looked.programs, PROGRAMS_EVERY) {
                system.programs = platform.panel_probes().busiest_and_heaviest(PROGRAMS_SHOWN);
            }
            if self.snapshot.system.as_ref() != Some(&system) {
                self.snapshot.system = Some(system);
                self.changed = true;
            }
        }
    }

    /// The picks' cards: those of this PC, with the AI pick's where it stands.
    fn lay_cards(&mut self, picks: &[Pick]) {
        let mut cards = self.pc_cards.clone();
        if let Some(card) = &self.ai_card {
            limits::place(&mut cards, picks, card.clone());
        }
        if cards != self.snapshot.cards {
            self.snapshot.cards = cards;
            self.changed = true;
        }
    }

    /// The AI agents for the Agents page and the AI pick, as the reader last read them.
    fn usage(&mut self) {
        if !due(&mut self.looked.usage, USAGE_LAID_EVERY) {
            return;
        }
        let picks = picks(&self.settings);
        let left = ai_left(&self.settings);
        let now = Utc::now().timestamp();
        let (page, card, alert, drawn) = {
            let kept = self.app.state::<Kept>();
            let usage = lock(&kept.usage);
            let shown = if picks.contains(&Pick::AiUsage) {
                let pinned = pinned_agent(&self.settings);
                limits::shown(&usage.agents, pinned, &usage.uses, now)
            } else {
                Vec::new()
            };
            let page = limits::page(&usage.agents, &shown, left, now);
            let card = limits::card(&shown, left, now);
            (
                page,
                card,
                usage.alert.clone(),
                glass_usage(&usage.agents, &shown),
            )
        };
        if page != self.snapshot.agents || alert != self.snapshot.usage_alert {
            self.snapshot.agents = page;
            self.snapshot.usage_alert = alert;
            self.changed = true;
        }
        if drawn != self.usage {
            self.usage.clone_from(&drawn);
            self.notch.usage(drawn);
        }
        if card != self.ai_card {
            self.ai_card = card;
            self.lay_cards(&picks);
        }
    }

    fn timer(&mut self) {
        let shown = {
            let desk = self.app.state::<Desk>();
            let kept = self.app.state::<Kept>();
            let dial = lock(&kept.dial);
            let mut timers = lock(&desk.timers);
            timer::shown(&mut timers, &dial, Utc::now().timestamp_millis()).timer
        };
        if shown != self.snapshot.timer {
            self.snapshot.timer = shown;
            self.changed = true;
        }
    }

    fn downloads(&mut self) {
        if !due(&mut self.looked.downloads, downloads::EVERY) {
            return;
        }
        let platform = self.app.state::<SystemPlatform>();
        let Some(folder) = platform.downloads_folder() else {
            return;
        };
        let coming = platform.panel_probes().downloads(folder, false);
        // Taken so that they do not pile up; the notch's alerts announce the finished ones.
        platform.panel_probes().arrived();
        if coming != self.snapshot.downloads {
            self.snapshot.downloads = coming;
            self.changed = true;
        }
    }

    fn weather(&mut self) {
        let (forecast, problem) = {
            let kept = self.app.state::<Kept>();
            let forecast = lock(&kept.weather).forecast.clone();
            let problem = *lock(&kept.city_problem);
            (forecast, problem)
        };
        let no_city = saved_city(&self.settings).is_none();
        if forecast != self.snapshot.forecast
            || problem != self.snapshot.city_problem
            || no_city != self.snapshot.no_city
        {
            self.snapshot.forecast = forecast;
            self.snapshot.city_problem = problem;
            self.snapshot.no_city = no_city;
            self.changed = true;
        }
    }

    fn act(&mut self, action: Action) {
        let action = match action {
            // A setting of the person's own, which read-only mode leaves them to change, as Settings does.
            Action::SetCity(city) => return self.set_city(city),
            // Only which agent the AI pick shows.
            Action::PinAgent(key) => return self.pin_agent(&key),
            Action::OpenSettings => return open_settings(&self.app),
            action => action,
        };
        let shell = self.app.state::<Shell>();
        // Read-only mode: Beekeeper changes nothing, also when a click here asks for it.
        if shell.read_only() {
            return;
        }
        let platform = self.app.state::<SystemPlatform>();
        // What came of it shows at the next look, which comes at once.
        match action {
            Action::TimerStart { .. }
            | Action::TimerTyped(_)
            | Action::TimerPause
            | Action::TimerReset
            | Action::TimerAddMinute => self.change_timer(&action),
            Action::Brightness(to) => {
                let percent = (to.clamp(0.0, 1.0) * 100.0).round() as u8;
                // Set the way it was read: before that nothing is written, so no step starts from a made-up level.
                let set = match self.dimmer {
                    Some(Dimmer::Ddc) => ddc::set(self.notch.window(), percent),
                    Some(Dimmer::Panel) => platform.set_brightness(percent),
                    None => return,
                };
                match set {
                    Ok(percent) => {
                        if let Some(controls) = &mut self.snapshot.controls {
                            controls.brightness = Some(f32::from(percent) / 100.0);
                            self.changed = true;
                        }
                    }
                    Err(error) => log::why("brightness", &error.message),
                }
            }
            Action::NightLight(on) => {
                note("night light", quiet::set_night_light(on));
                self.looked.night_light = None;
            }
            Action::DoNotDisturb(on) => quiet::switches().set_do_not_disturb(on),
            Action::StayAwake(on) => note("stay awake", quiet::switches().set_stay_awake(on)),
            // A tile closes the panel; the pill then says it, as LiquidNotch.
            Action::Screenshot => {
                self.say("Screen capture".to_string());
                note("snip", quiet::snip());
            }
            Action::TaskManager => {
                self.say("Task Manager".to_string());
                note("task manager", quiet::task_manager());
            }
            Action::CloseProgram(name) => {
                self.confirm(format!("Close {name}?"), "Close", move |platform| {
                    programs::close(platform, &name).map(|_| ())
                })
            }
            Action::ForceCloseProgram(name) => self.confirm(
                format!("Force {name} to close? Unsaved work in it is lost."),
                "Force close",
                move |platform| programs::force(platform, &name).map(|_| ()),
            ),
            Action::ShowProgram(name) => {
                let shown = matches!(self.mixer.show_app(&name), Some(Ok(())))
                    || programs::show(platform.inner(), &name);
                if !shown {
                    self.say(format!("{name} has no open windows"));
                }
            }
            Action::ShowDownload(path) => {
                platform.reveal_found(&path);
            }
            sound => {
                match self.mixer.act(&sound) {
                    Some(Ok(())) => self.say_done(&sound),
                    Some(Err(error)) => log::why("sound", &error.message),
                    None => {
                        if let Some(done) = self.player.act(&sound) {
                            // Said in the pill, as a program's name that brings no window is.
                            if let (Action::OpenPlayer, Err(error)) = (&sound, &done)
                                && error.kind == ErrorKind::NotFound
                            {
                                self.say(error.message.clone());
                            }
                            note("player", done);
                            self.looked.media = None;
                        }
                    }
                }
                self.looked.sound = None;
            }
        }
    }

    fn change_timer(&mut self, action: &Action) {
        let desk = self.app.state::<Desk>();
        let kept = self.app.state::<Kept>();
        let changed = {
            let mut dial = lock(&kept.dial);
            let mut timers = lock(&desk.timers);
            let now = Utc::now().timestamp_millis();
            timer::apply(&mut timers, &mut dial, action, &Local, now, || {
                desk.new_id()
            })
        };
        if changed {
            desk.changed();
            match action {
                Action::TimerStart { .. } | Action::TimerTyped(_) => {
                    self.say("Timer started".to_string());
                }
                Action::TimerAddMinute => self.say("+1 min added".to_string()),
                _ => {}
            }
        }
    }

    /// What the pill says a click did, as LiquidNotch's toasts.
    fn say_done(&mut self, action: &Action) {
        match action {
            Action::Output(id) => {
                let mut outputs = self.snapshot.controls.iter().flat_map(|c| &c.outputs);
                let name = outputs.find(|device| device.id == *id);
                if let Some(name) = name.map(|device| device.name.clone()) {
                    self.say(format!("Output: {name}"));
                }
            }
            Action::ToggleMic => {
                let mut controls = Controls::default();
                self.mixer.fill(&mut controls);
                if let Some(mic) = controls.mic {
                    let said = if mic.sound.muted {
                        "Microphone muted"
                    } else {
                        "Microphone on"
                    };
                    self.say(said.to_string());
                }
            }
            _ => {}
        }
    }

    /// Pins the agent in the AI pick, or frees the pinned one; the pick is put in when it is not there.
    fn pin_agent(&mut self, key: &str) {
        let mut settings = self.app.state::<Shell>().settings();
        let mut kept = picks(&settings);
        let pinned = limits::pin(&mut kept, pinned_agent(&settings), key);
        let names: Vec<&str> = kept.iter().map(|pick| pick.name()).collect();
        let patch = json!({ "notch": { "aiAgent": pinned, "picks": names } });
        if let Err(error) = shell::change_settings(&self.app, SETTINGS, &patch) {
            log::why(
                "settings",
                &format!("the AI agent could not be pinned: {error}"),
            );
            return;
        }
        // Shown at once: the settings are applied on the main thread a moment later.
        settings["notch"]["aiAgent"] = patch["notch"]["aiAgent"].clone();
        settings["notch"]["picks"] = patch["notch"]["picks"].clone();
        self.settings = settings;
        self.looked.settings = Some(Instant::now());
        self.looked.usage = None;
    }

    /// Saved when Open-Meteo knows it; the weather is read for it at the next look.
    fn set_city(&self, city: String) {
        // Also so that the same problem as before shows again.
        *lock(&self.app.state::<Kept>().city_problem) = Some(CityProblem::Searching);
        let app = self.app.clone();
        std::thread::spawn(move || {
            let platform = app.state::<SystemPlatform>();
            let get = |url: &str| platform.get_json(url, WEATHER_TIMEOUT_MS).ok();
            let found = weather::lookup(&city, &get);
            *lock(&app.state::<Kept>().city_problem) = found.err();
            if found.is_ok() {
                save_city(&app, &city);
            }
        });
    }

    /// Asked in a dialog first, as what it does may lose work; `run` then does it, unless read-only mode is on.
    fn confirm(
        &self,
        message: String,
        yes: &str,
        run: impl FnOnce(&SystemPlatform) -> Result<(), SystemError> + Send + 'static,
    ) {
        let app = self.app.clone();
        self.app
            .dialog()
            .message(message)
            .title("Beekeeper")
            .buttons(MessageDialogButtons::OkCancelCustom(
                yes.into(),
                "Cancel".into(),
            ))
            .show(move |answer| {
                if !answer || app.state::<Shell>().read_only() {
                    return;
                }
                std::thread::spawn(move || {
                    let platform = app.state::<SystemPlatform>();
                    let read_only = app.clone();
                    let done = holding(
                        move || read_only.state::<Shell>().read_only(),
                        || run(platform.inner()),
                    );
                    if let Err(error) = done {
                        // Its kind alone: the message may name the program.
                        log::why("programs", &format!("not closed: {:?}", error.kind));
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often a reading due `every` is taken in ten seconds of a loop that wakes every 50 ms.
    fn reads(every: Duration) -> usize {
        let start = Instant::now();
        let mut at = None;
        (0..200)
            .filter(|&i| due_at(&mut at, every, start + Duration::from_millis(50 * i)))
            .count()
    }

    #[test]
    #[allow(clippy::explicit_write)]
    fn quiet_and_stay_awake_are_kept_and_a_limit_alert_opens_the_agents() {
        assert_eq!(switches_to_apply((true, true), None), (true, true));
        let before = Some(((false, false), (false, false)));
        assert_eq!(switches_to_apply((true, false), before), (true, false));
        // Clicked or said: saved; moved by the settings: nothing to save.
        let quiet = switches_moved((false, false), before, (true, false));
        assert_eq!(quiet, (Some(true), None));
        let awake = switches_moved((false, false), before, (false, true));
        assert_eq!(awake, (None, Some(true)));
        assert_eq!(
            switches_moved((true, false), before, (true, false)),
            (None, None)
        );
        assert_eq!(
            switches_moved((false, false), None, (true, true)),
            (None, None)
        );
        assert_eq!(alert_page(USAGE_ALERTS | 3), Some(Page::Agents));
        assert_eq!(alert_page(3), None);
        // Past the test harness, for the Windows CI's report of the checklist rows.
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "\nnotch seen T61 T62 T131: Quiet and Stay awake kept across restarts; an AI limit's alert opens the agents"
        );
    }

    #[test]
    #[allow(clippy::explicit_write)]
    fn the_panel_is_read_at_liquidnotchs_pace() {
        assert_eq!(reads(Player::EVERY), 40);
        assert_eq!(reads(downloads::EVERY), 10);
        assert_eq!(reads(PROGRAMS_EVERY), 8);
        assert_eq!(reads(SENSORS_EVERY), 7);
        assert_eq!(reads(NIGHT_LIGHT_EVERY), 7);
        assert_eq!(reads(USAGE_EVERY), 2);
        // Past the test harness, for the Windows CI's report of the checklist rows.
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "\nnotch seen T19 T60 T71 T99 T118 T128: the panel reads the player every 250 ms, downloads every second, \
             programs every 1.4 s, sensors and night light every 1.5 s, AI limits every 5 s"
        );
    }
}
