//! The panel behind the glass: one thread samples what the pages that show need and does what a click there asks, so
//! that the glass never waits; another reads the weather, which may take seconds.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{Platform, SystemError, TimerKind, TimerRecord};
use beekeeper_core::panel::cards::{History, WeatherNow};
use beekeeper_core::panel::downloads;
use beekeeper_core::panel::timer::{self, Dial};
use beekeeper_core::panel::weather::{self, PanelWeather};
use beekeeper_core::panel::{
    Action, CityProblem, Controls, Forecast, Notice, Page, Panel, Pick, Sensors, Snapshot, System,
    cards, log, pill,
};
use beekeeper_platform::panel::mixer::Mixer;
use beekeeper_platform::panel::player::Player;
use beekeeper_platform::panel::{PanelUi, programs, quiet};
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
const PROGRAMS_SHOWN: usize = 12;
const WEATHER_TIMEOUT_MS: u64 = 7000;
const WEATHER_LOOK: Duration = Duration::from_secs(5);
const RING_FOR: Duration = Duration::from_secs(60);
const RING_EVERY: Duration = Duration::from_secs(3);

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
    /// What opens, closes and pins the glass when voice asks.
    glass_ui: OnceLock<GlassUi>,
    /// Goes up to start a ring, and again to stop it.
    rings: AtomicU64,
}

type GlassUi = Box<dyn Fn(PanelUi) -> bool + Send + Sync>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the glass calls, once: its clicks wait until `run` answers them.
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
        city_problem: Mutex::default(),
        glass_ui: OnceLock::new(),
        rings: AtomicU64::new(0),
    });
    let ui = app.clone();
    app.state::<SystemPlatform>()
        .panel_ui(move |ask| match ask {
            PanelUi::Lyrics(on) => {
                let patch = json!({ "notch": { "lyrics": on } });
                shell::change_settings(&ui, SETTINGS, &patch)
                    .is_ok_and(|settings| settings["notch"]["lyrics"] == on)
            }
            _ => ui
                .state::<Kept>()
                .glass_ui
                .get()
                .is_some_and(|glass| glass(ask)),
        });
    Arc::new(Glass(sender))
}

/// The glass's own answer to voice ("open the controls", "close the panel", "keep it open").
pub fn glass_ui(app: &AppHandle, ui: impl Fn(PanelUi) -> bool + Send + Sync + 'static) {
    if let Some(kept) = app.try_state::<Kept>() {
        let _ = kept.glass_ui.set(Box::new(ui));
    }
}

/// A timer of Beekeeper's fired: the panel shows it done, and a timer or an alarm rings until the notch is opened or
/// clicked.
pub fn fired(app: &AppHandle, record: &TimerRecord) {
    if let Some(kept) = app.try_state::<Kept>() {
        lock(&kept.dial).note(record);
        if record.kind != TimerKind::Reminder {
            ring(app);
        }
    }
}

/// Windows' sound every few seconds, for at most a minute, but not under Quiet.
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

/// Samples and hands every change to `show`, until the app ends.
pub fn run(app: &AppHandle, show: impl Fn(Snapshot) + Send + 'static) {
    let Some(jobs) = app
        .try_state::<Kept>()
        .and_then(|kept| lock(&kept.jobs).take())
    else {
        return;
    };
    let weather = app.clone();
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("panel".into())
        .spawn(move || Worker::new(app, show).serve(&jobs))
        .and_then(|_| {
            std::thread::Builder::new()
                .name("panel-weather".into())
                .spawn(move || read_weather(&weather))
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
    settings["notch"]["picks"].as_array().map_or_else(
        || pill::DEFAULT_PICKS.to_vec(),
        |names| {
            let named: Vec<Pick> = names
                .iter()
                .filter_map(|name| name.as_str().and_then(Pick::named))
                .collect();
            pill::tidy(&named)
        },
    )
}

fn read_weather(app: &AppHandle) {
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
}

struct Worker<S> {
    app: AppHandle,
    show: S,
    mixer: Mixer,
    player: Player,
    history: History,
    sensors: Sensors,
    page: Option<Page>,
    settings: Value,
    looked: Looked,
    snapshot: Snapshot,
    changed: bool,
    /// The System page's list by memory instead of by the processors.
    by_memory: bool,
    /// The notices shown so far.
    notices: u64,
    /// Quiet and Stay awake: as the settings last had them, and as the switches were at that look.
    kept_switches: Option<((bool, bool), (bool, bool))>,
}

impl<S: Fn(Snapshot)> Worker<S> {
    fn new(app: AppHandle, show: S) -> Self {
        Worker {
            app,
            show,
            mixer: Mixer::new(),
            player: Player::new(),
            history: History::default(),
            sensors: Sensors::default(),
            page: None,
            settings: Value::Null,
            looked: Looked::default(),
            snapshot: Snapshot::default(),
            changed: true,
            by_memory: false,
            notices: 0,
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
        self.pc();
        self.timer();
        self.downloads();
        self.weather();
        if std::mem::take(&mut self.changed) {
            (self.show)(self.snapshot.clone());
        }
        wait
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
        if before.is_none_or(|((saved, _), _)| saved != quiet) {
            switches.set_do_not_disturb(quiet);
        }
        if before.is_none_or(|((_, saved), _)| saved != awake) {
            let _ = switches.set_stay_awake(awake);
        }
        let live = (switches.do_not_disturb(), switches.stay_awake());
        let mut saved = (quiet, awake);
        if let Some(((was_quiet, was_awake), seen)) = before {
            // Moved since the last look, by a click or by voice, and not by the settings just now.
            let mut patch = serde_json::Map::new();
            if quiet == was_quiet && live.0 != seen.0 {
                patch.insert("quiet".into(), live.0.into());
                saved.0 = live.0;
            }
            if awake == was_awake && live.1 != seen.1 {
                patch.insert("stayAwake".into(), live.1.into());
                saved.1 = live.1;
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
        }
        self.kept_switches = Some((saved, live));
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
        // The second slider is the microphone's unless the settings choose the screen's brightness, which is then asked
        // of the monitor, and that takes a while.
        if self.settings["notch"]["brightnessSlider"] != true {
            controls.brightness = None;
        } else if due(&mut self.looked.brightness, BRIGHTNESS_EVERY) {
            let read = self.app.state::<SystemPlatform>().brightness();
            match &read {
                Err(error) => log::why("brightness", &error.message),
                Ok(None) => log::why("brightness", "this screen's brightness cannot be set"),
                Ok(Some(_)) => {}
            }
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

    /// The picks, the header's temperatures and the System page.
    fn pc(&mut self) {
        if !due(&mut self.looked.sensors, SENSORS_EVERY) {
            return;
        }
        let picks = picks(&self.settings);
        // The header of every page shows the temperatures.
        if self.page.is_none() && picks.is_empty() {
            if !self.snapshot.cards.is_empty() || !self.snapshot.pill.is_empty() {
                self.snapshot.cards.clear();
                self.snapshot.pill.clear();
                self.changed = true;
            }
            return;
        }
        let platform = self.app.state::<SystemPlatform>();
        self.sensors = platform.panel_probes().sensors();
        self.history.push(&self.sensors);
        let now = lock(&self.app.state::<Kept>().weather).now;
        let weather = match saved_city(&self.settings) {
            Some(_) => cards::Weather::from(now.as_ref()),
            None => cards::Weather::NoCity,
        };
        let (today, fahrenheit) = (Local::now().date_naive(), fahrenheit(&self.settings));
        let cards = cards::cards(
            &picks,
            &self.sensors,
            &self.history,
            weather,
            today,
            fahrenheit,
        );
        let pill = pill::pill(&picks, &self.sensors, weather, today, fahrenheit);
        let heat = Some(cards::heat(&self.sensors, fahrenheit));
        if cards != self.snapshot.cards || pill != self.snapshot.pill || heat != self.snapshot.heat
        {
            self.snapshot.cards = cards;
            self.snapshot.pill = pill;
            self.snapshot.heat = heat;
            self.changed = true;
        }
        if self.page == Some(Page::System) {
            let mut system = self.snapshot.system.clone().unwrap_or_default();
            system.sensors = self.sensors.clone();
            system.disks = platform.panel_probes().disks();
            system.network = self.history.network_graph();
            if due(&mut self.looked.programs, PROGRAMS_EVERY) {
                let probes = platform.panel_probes();
                system.programs = if self.by_memory {
                    probes.heaviest(PROGRAMS_SHOWN)
                } else {
                    probes.busiest(PROGRAMS_SHOWN)
                };
            }
            if self.snapshot.system.as_ref() != Some(&system) {
                self.snapshot.system = Some(system);
                self.changed = true;
            }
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
        // Taken so that they do not pile up; the glass's drop-down for them comes with its alerts.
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
        if forecast != self.snapshot.forecast || problem != self.snapshot.city_problem {
            self.snapshot.forecast = forecast;
            self.snapshot.city_problem = problem;
            self.changed = true;
        }
    }

    fn act(&mut self, action: Action) {
        let action = match action {
            // A setting of the person's own, which read-only mode leaves them to change, as Settings does.
            Action::SetCity(city) => return self.set_city(city),
            // Only which programs the list shows.
            Action::SortPrograms { by_memory } => {
                self.by_memory = by_memory;
                self.looked.sensors = None;
                self.looked.programs = None;
                return;
            }
            Action::OpenSettings => {
                if let Err(error) = preferences::open(&self.app, Some("notch")) {
                    log::why("settings", &format!("they could not be opened: {error}"));
                }
                return;
            }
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
                match platform.set_brightness(percent) {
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
            Action::Screenshot => note("snip", quiet::snip()),
            Action::TaskManager => note("task manager", quiet::task_manager()),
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
                    self.notices += 1;
                    self.snapshot.notice = Some(Notice {
                        id: self.notices,
                        text: format!("{name} has no open windows"),
                    });
                    self.changed = true;
                }
            }
            Action::ShowDownload(path) => {
                platform.reveal_found(&path);
            }
            sound => {
                match self.mixer.act(&sound) {
                    Some(done) => note("sound", done),
                    None => {
                        if let Some(done) = self.player.act(&sound) {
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
        }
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
                log::why("weather", &format!("the city could not be saved: {error}"));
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
