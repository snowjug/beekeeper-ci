//! The panel behind the glass: one thread samples what the pages that show need and does what a click there asks, so
//! that the glass never waits; another reads the weather, which may take seconds.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{Platform, TimerRecord};
use beekeeper_core::panel::cards::{History, WeatherNow, cards};
use beekeeper_core::panel::downloads::{self, Downloads};
use beekeeper_core::panel::limits::{self, Agent, Alerts, UsageAlert, Use};
use beekeeper_core::panel::timer::{self, Dial};
use beekeeper_core::panel::weather::{self, PanelWeather};
use beekeeper_core::panel::{
    Action, Card, CityProblem, Controls, Forecast, Page, Panel, Pick, Sensors, Snapshot, System,
};
use beekeeper_platform::panel::limits::{Places, Reader};
use beekeeper_platform::panel::mixer::Mixer;
use beekeeper_platform::panel::player::Player;
use beekeeper_platform::panel::programs::{self, Programs};
use beekeeper_platform::panel::quiet;
use beekeeper_platform::panel::sensors::Sampler;
use beekeeper_platform::{SystemPlatform, holding};
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt as _, MessageDialogButtons};

use crate::desk::Desk;
use crate::preferences::SETTINGS;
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
const PROGRAMS_SHOWN: usize = 12;
const WEATHER_TIMEOUT_MS: u64 = 7000;
const WEATHER_LOOK: Duration = Duration::from_secs(5);
/// How often the AI agents' files are read, as LiquidNotch reads them, and how often what they say is laid out again.
const USAGE_EVERY: Duration = Duration::from_secs(5);
const USAGE_LAID_EVERY: Duration = Duration::from_millis(500);

enum Job {
    Act(Action),
    Showing(Option<Page>),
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
    /// Why the city typed last was not saved.
    city_problem: Mutex<Option<CityProblem>>,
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

/// What the glass calls, once: its clicks wait until `run` answers them.
pub fn new(app: &AppHandle) -> Arc<dyn Panel> {
    let (sender, jobs) = mpsc::channel();
    app.manage(Kept {
        jobs: Mutex::new(Some(jobs)),
        dial: Mutex::default(),
        weather: Mutex::default(),
        city_problem: Mutex::default(),
        usage: Mutex::default(),
    });
    Arc::new(Glass(sender))
}

/// A timer of Beekeeper's fired: the panel shows it done.
pub fn fired(app: &AppHandle, record: &TimerRecord) {
    if let Some(kept) = app.try_state::<Kept>() {
        lock(&kept.dial).note(record);
    }
}

/// Samples and hands every change to `show`, until the app ends.
pub fn run(app: &AppHandle, show: impl Fn(Snapshot) + Send + 'static) {
    let Some(jobs) = app
        .try_state::<Kept>()
        .and_then(|kept| lock(&kept.jobs).take())
    else {
        return;
    };
    let weather = app.clone();
    let usage = app.clone();
    let app = app.clone();
    let (opened, opens) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("panel".into())
        .spawn(move || Worker::new(app, show, opened).serve(&jobs))
        .and_then(|_| {
            std::thread::Builder::new()
                .name("panel-weather".into())
                .spawn(move || read_weather(&weather))
        })
        .and_then(|_| {
            std::thread::Builder::new()
                .name("panel-usage".into())
                .spawn(move || read_usage(&usage, &opens))
        });
    if let Err(error) = spawned {
        eprintln!("The panel cannot show this PC: {error}");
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
    settings["notch"]["picks"].as_array().map_or_else(
        || vec![Pick::GpuTemp, Pick::CpuTemp, Pick::Weather],
        |names| {
            names
                .iter()
                .filter_map(|name| name.as_str().and_then(Pick::named))
                .take(4)
                .collect()
        },
    )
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

fn read_weather(app: &AppHandle) {
    let mut weather = PanelWeather::default();
    loop {
        let settings = app.state::<Shell>().settings();
        let platform = app.state::<SystemPlatform>();
        let get = |url: &str| platform.get_json(url, WEATHER_TIMEOUT_MS).ok();
        let now = Utc::now().timestamp_millis();
        weather.refresh(saved_city(&settings).as_deref(), now, &get);
        *lock(&app.state::<Kept>().weather) = Weather {
            now: weather.now_weather(),
            forecast: weather.forecast(fahrenheit(&settings), now),
        };
        std::thread::sleep(WEATHER_LOOK);
    }
}

/// Whether `at` is old enough to look again; it is noted as looked at.
fn due(at: &mut Option<Instant>, every: Duration) -> bool {
    let due = at.is_none_or(|at| at.elapsed() >= every);
    if due {
        *at = Some(Instant::now());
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

struct Worker<S> {
    app: AppHandle,
    show: S,
    /// Tells the reader of the AI limits that the panel opened or closed.
    opened: Sender<bool>,
    sampler: Sampler,
    programs: Programs,
    mixer: Mixer,
    player: Player,
    history: History,
    downloads: Option<Downloads>,
    sensors: Sensors,
    /// The cards of this PC and the AI pick's, which `lay_cards` puts together.
    pc_cards: Vec<Card>,
    ai_card: Option<Card>,
    page: Option<Page>,
    settings: Value,
    looked: Looked,
    snapshot: Snapshot,
    changed: bool,
}

impl<S: Fn(Snapshot)> Worker<S> {
    fn new(app: AppHandle, show: S, opened: Sender<bool>) -> Self {
        let downloads = app
            .state::<SystemPlatform>()
            .user_files()
            .folders
            .iter()
            .find(|folder| folder.name.eq_ignore_ascii_case("downloads"))
            .map(|folder| Downloads::new(folder.path.clone()));
        Worker {
            app,
            show,
            opened,
            sampler: Sampler::new(),
            programs: Programs::new(),
            mixer: Mixer::new(),
            player: Player::new(),
            history: History::default(),
            downloads,
            sensors: Sensors::default(),
            pc_cards: Vec::new(),
            ai_card: None,
            page: None,
            settings: Value::Null,
            looked: Looked::default(),
            snapshot: Snapshot::default(),
            changed: true,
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
            (self.show)(self.snapshot.clone());
        }
        wait
    }

    fn media(&mut self) {
        if !due(&mut self.looked.media, Player::EVERY) {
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
        // Reading the screen's brightness asks the monitor, which takes a while.
        if due(&mut self.looked.brightness, BRIGHTNESS_EVERY) {
            let read = self.app.state::<SystemPlatform>().brightness();
            controls.brightness = read
                .ok()
                .flatten()
                .map(|percent| f32::from(percent) / 100.0);
        }
        if self.page == Some(Page::Controls) && due(&mut self.looked.night_light, NIGHT_LIGHT_EVERY)
        {
            controls.night_light = quiet::night_light();
        }
        let switches = quiet::switches();
        controls.do_not_disturb = switches.do_not_disturb();
        controls.stay_awake = switches.stay_awake();
    }

    /// The picks, and the System page.
    fn pc(&mut self) {
        if !due(&mut self.looked.sensors, SENSORS_EVERY) {
            return;
        }
        let picks = picks(&self.settings);
        let shows = matches!(self.page, Some(Page::Home | Page::System));
        if !shows && picks.is_empty() {
            return;
        }
        self.sensors = self.sampler.sample();
        self.history.push(&self.sensors);
        let weather = lock(&self.app.state::<Kept>().weather).now;
        self.pc_cards = cards(
            &picks,
            &self.sensors,
            &self.history,
            weather.as_ref(),
            Local::now().date_naive(),
            fahrenheit(&self.settings),
        );
        self.lay_cards(&picks);
        if self.page == Some(Page::System) {
            let mut system = self.snapshot.system.clone().unwrap_or_default();
            system.sensors = self.sensors.clone();
            system.disks = self.sampler.disks();
            if due(&mut self.looked.programs, PROGRAMS_EVERY) {
                system.programs = self.programs.busiest(PROGRAMS_SHOWN);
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
        let (page, card, alert) = {
            let kept = self.app.state::<Kept>();
            let usage = lock(&kept.usage);
            let shown = if picks.contains(&Pick::AiUsage) {
                let pinned = pinned_agent(&self.settings);
                limits::shown(&usage.agents, pinned, &usage.uses, now)
            } else {
                Vec::new()
            };
            let page = limits::page(&usage.agents, &shown, left, now);
            (page, limits::card(&shown, left, now), usage.alert.clone())
        };
        if page != self.snapshot.agents || alert != self.snapshot.usage_alert {
            self.snapshot.agents = page;
            self.snapshot.usage_alert = alert;
            self.changed = true;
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
        let Some(tracker) = &mut self.downloads else {
            return;
        };
        if !due(&mut self.looked.downloads, downloads::EVERY) {
            return;
        }
        let coming = tracker.sample(Instant::now());
        // Taken so that they do not pile up; the glass's drop-down for them comes with its alerts.
        tracker.arrived();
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
        if forecast != self.snapshot.forecast || problem != self.snapshot.city_problem {
            self.snapshot.forecast = forecast;
            self.snapshot.city_problem = problem;
            self.changed = true;
        }
    }

    fn act(&mut self, action: Action) {
        // A setting of the person's own, which read-only mode leaves them to change, as Settings does.
        if let Action::SetCity(city) = action {
            self.set_city(city);
            return;
        }
        if let Action::PinAgent(key) = &action {
            self.pin_agent(key);
            return;
        }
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
                if let Ok(percent) = platform.set_brightness(percent)
                    && let Some(controls) = &mut self.snapshot.controls
                {
                    controls.brightness = Some(f32::from(percent) / 100.0);
                    self.changed = true;
                }
            }
            Action::NightLight(on) => {
                let _ = quiet::set_night_light(on);
                self.looked.night_light = None;
            }
            Action::DoNotDisturb(on) => quiet::switches().set_do_not_disturb(on),
            Action::StayAwake(on) => {
                let _ = quiet::switches().set_stay_awake(on);
            }
            Action::Screenshot => {
                let _ = quiet::snip();
            }
            Action::TaskManager => {
                let _ = quiet::task_manager();
            }
            Action::CloseProgram(name) => self.ask_to_close(name),
            Action::ShowProgram(name) => {
                if self.mixer.show_app(&name).is_none() {
                    programs::show(platform.inner(), &name);
                }
            }
            Action::ShowDownload(path) => {
                platform.reveal_found(&path);
            }
            sound => {
                if self.mixer.act(&sound).is_none() && self.player.act(&sound).is_some() {
                    self.looked.media = None;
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
            eprintln!("The AI agent could not be pinned: {error}");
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
        let app = self.app.clone();
        std::thread::spawn(move || {
            let platform = app.state::<SystemPlatform>();
            let get = |url: &str| platform.get_json(url, WEATHER_TIMEOUT_MS).ok();
            let found = weather::lookup(&city, &get);
            *lock(&app.state::<Kept>().city_problem) = found.err();
            if found.is_err() {
                return;
            }
            let location = json!({ "mode": "manual", "city": city.trim() });
            let patch = json!({ "general": { "weatherLocation": location } });
            if let Err(error) = shell::change_settings(&app, SETTINGS, &patch) {
                eprintln!("The city could not be saved: {error}");
            }
        });
    }

    /// Asked first, as closing may lose work; the windows are asked to close, nothing is ended.
    fn ask_to_close(&self, name: String) {
        let app = self.app.clone();
        self.app
            .dialog()
            .message(format!("Close {name}?"))
            .title("Beekeeper")
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Close".into(),
                "Cancel".into(),
            ))
            .show(move |yes| {
                if !yes || app.state::<Shell>().read_only() {
                    return;
                }
                std::thread::spawn(move || {
                    let platform = app.state::<SystemPlatform>();
                    let read_only = app.clone();
                    let closed = holding(
                        move || read_only.state::<Shell>().read_only(),
                        || programs::close(platform.inner(), &name),
                    );
                    if let Err(error) = closed {
                        eprintln!("{name} was not asked to close: {}", error.message);
                    }
                });
            });
    }
}
