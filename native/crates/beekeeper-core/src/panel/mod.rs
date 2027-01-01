//! The notch panel's data and actions. The app samples this PC and pushes a `Snapshot` to the glass
//! (`beekeeper-notch`, which depends on this crate alone); a click, drag or typed line there comes back through `Panel`.
//! Nothing here talks to Windows: the probes are in `beekeeper-platform`, and the app puts them together.

pub mod art;
pub mod cards;
pub mod downloads;
pub mod limits;
pub mod log;
pub mod lyrics;
pub mod pill;
pub mod playback;
pub mod sound;
pub mod timer;
pub mod tint;
pub mod weather;

use std::path::PathBuf;
use std::sync::Arc;

/// The panel's pages that show this data, in the order of its tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The picks, large, with their graphs, and the song that plays.
    Home,
    Controls,
    Media,
    System,
    Timer,
    /// The AI agents' limits; its tab shows only while there are some (`Snapshot::agents`).
    Agents,
}

/// What the app tells the glass. A section of a page that is not open is None: it is not sampled.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// The picks, in the person's order (at most four): large on Home.
    pub cards: Vec<Card>,
    /// The same picks next to the clock, a group of pieces each, ready to draw (`pill::pill`).
    pub pill: Vec<Vec<pill::Piece>>,
    /// The graphics card's and the processor's temperatures at the top of the open panel (`cards::heat`).
    pub heat: Option<[Heat; 2]>,
    pub controls: Option<Controls>,
    /// Some whenever something plays or is paused, whether or not a page shows it (the pill names the song).
    pub media: Option<Media>,
    pub system: Option<System>,
    pub timer: Timer,
    /// Files coming down into Downloads: the bubble next to the pill.
    pub downloads: Vec<Download>,
    /// The saved city's weather, for the forecast; None with no city or before it is read.
    pub forecast: Option<Forecast>,
    /// No city is saved for the weather: the System page's weather card asks for one.
    pub no_city: bool,
    /// Why the city typed last was not saved.
    pub city_problem: Option<CityProblem>,
    /// A line to show for a moment, as when a click could not be done.
    pub notice: Option<Notice>,
    /// The AI agents' limits, for the Agents page (its first six) and the AI pick's rings; empty with none read.
    pub agents: Vec<limits::AgentUsage>,
    /// The last window to pass 90% used, for the drop-down: one with a new `id` drops, and a click opens Agents.
    pub usage_alert: Option<limits::UsageAlert>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notice {
    /// Goes up with each notice.
    pub id: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CityProblem {
    /// "City not found: try the full name".
    NotFound,
    /// "Can't connect, try again".
    Offline,
    /// "Searching...", while the city typed is looked up.
    Searching,
}

/// Today and what is coming, in the person's unit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Forecast {
    pub city: String,
    pub temp: i16,
    pub feels_like: i16,
    pub low: i16,
    pub high: i16,
    /// Percent.
    pub humidity: u8,
    pub wind_kmh: u16,
    /// The WMO weather code (`cards::sky` names it).
    pub code: u8,
    pub day: bool,
    /// Every two hours from the next one.
    pub hours: Vec<Hour>,
    /// From tomorrow.
    pub days: Vec<Day>,
    /// Not read for a while (offline): drawn as old.
    pub stale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hour {
    /// Of the day, 0..=23.
    pub hour: u8,
    pub code: u8,
    pub day: bool,
    pub temp: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    /// From Sunday, 0.
    pub weekday: u8,
    pub code: u8,
    pub low: i16,
    pub high: i16,
}

/// One pick that the person chose to keep in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    GpuTemp,
    GpuLoad,
    CpuTemp,
    CpuLoad,
    Ram,
    Vram,
    GpuWatts,
    Network,
    Weather,
    Date,
    Battery,
    /// How much of the Claude Code and Codex limits is left.
    AiUsage,
}

impl Pick {
    const NAMES: [(Pick, &'static str); 12] = [
        (Pick::GpuTemp, "gpu"),
        (Pick::GpuLoad, "gpu-load"),
        (Pick::CpuTemp, "cpu"),
        (Pick::CpuLoad, "cpu-load"),
        (Pick::Ram, "ram"),
        (Pick::Vram, "vram"),
        (Pick::GpuWatts, "watts"),
        (Pick::Network, "network"),
        (Pick::Weather, "weather"),
        (Pick::Date, "date"),
        (Pick::Battery, "battery"),
        (Pick::AiUsage, "ai-usage"),
    ];

    /// The pick's name in the settings.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize].1
    }

    pub fn named(name: &str) -> Option<Pick> {
        Self::NAMES
            .iter()
            .find(|(_, own)| *own == name)
            .map(|(pick, _)| *pick)
    }
}

/// A pick ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub pick: Pick,
    /// "GPU".
    pub title: &'static str,
    /// The Phosphor icon beside the title; empty for the weather that shows its large `sky` icon instead.
    pub icon: &'static str,
    /// "62°", "45%", "12 Mb/s" without its unit; empty where the detail says that there is nothing to show.
    pub value: String,
    pub unit: &'static str,
    /// The value's colour.
    pub tint: [u8; 3],
    /// The smaller line under it, such as "Usage 45%".
    pub detail: String,
    /// Added after the detail where it fits, such as " · 118 W".
    pub extra: String,
    /// Drawn in the warning colour.
    pub hot: bool,
    /// The last samples, oldest first, each 0..=1; empty for a pick that has no graph.
    pub graph: Vec<f32>,
    /// 0..=1.
    pub bar: Option<f32>,
    /// The sky's large icon and its colour, for the weather.
    pub sky: Option<(&'static str, [u8; 3])>,
    /// Today's lowest and highest, at both ends of the weather's bar.
    pub range: Option<(String, String)>,
    /// The weather card without a city: a click asks for one (`Action::SetCity`).
    pub ask_city: bool,
}

/// One chip's temperature as the top of the open panel shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Heat {
    /// "GPU".
    pub label: &'static str,
    pub value: String,
    pub tint: [u8; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Level {
    /// 0..=1.
    pub level: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mic {
    pub name: String,
    pub sound: Level,
    /// What it hears now, 0..=1.
    pub peak: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub current: bool,
}

/// One program's own volume in the mixer.
#[derive(Debug, Clone, PartialEq)]
pub struct AppSound {
    pub pid: u32,
    pub name: String,
    pub sound: Level,
    /// It plays something now.
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Controls {
    pub volume: Level,
    /// What plays, in five bands, 0..=1.
    pub bands: [f32; 5],
    /// The output's peak now, 0..=1; 0 when muted.
    pub peak: f32,
    pub mic: Option<Mic>,
    /// 0..=1; None where this screen has none to set.
    pub brightness: Option<f32>,
    pub outputs: Vec<Device>,
    pub apps: Vec<AppSound>,
    /// None where it cannot be read.
    pub night_light: Option<bool>,
    pub do_not_disturb: bool,
    pub stay_awake: bool,
}

/// A cover picture, premultiplied BGRA, `width * height * 4` bytes; `id` changes with the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Art {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The program that plays it, as it calls itself.
    pub app: String,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub can_seek: bool,
    pub art: Option<Art>,
    /// The cover's main colour, for the glass.
    pub accent: [u8; 3],
    /// Lines with the second that each begins at, while lyrics are on.
    pub lyrics: Option<Arc<[(f32, String)]>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub temp_c: f32,
    /// 0..=1.
    pub load: f32,
    /// 0 where the card does not tell its power draw.
    pub watts: f32,
    pub vram_used: u64,
    /// 0 where the card does not tell its memory.
    pub vram_total: u64,
}

/// What the PC does now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sensors {
    /// 0..=1.
    pub cpu_load: f32,
    /// Only while MSI Afterburner tells it.
    pub cpu_temp_c: Option<f32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub gpu: Option<Gpu>,
    /// A laptop's graphics card that is powered down: it is not woken to be read.
    pub gpu_asleep: bool,
    /// Bytes a second.
    pub net_down: u64,
    pub net_up: u64,
    /// Percent, and whether it charges.
    pub battery: Option<(u8, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    /// "C:".
    pub name: String,
    pub free: u64,
    pub total: u64,
}

/// A program as the System page lists it: all its processes together, an interpreter's one tree of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub name: String,
    /// Share of all processors, 0..=1.
    pub cpu: f32,
    pub memory: u64,
    /// The process that holds the most of it, for the program's icon.
    pub pid: u32,
    /// Windows needs it, or it is Beekeeper: it is never closed.
    pub protected: bool,
    /// It is Beekeeper.
    pub own: bool,
    /// It has a window, which a click on its row brings forward.
    pub window: bool,
    pub closing: Closing,
}

/// What became of asking a program to close.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Closing {
    #[default]
    No,
    /// Asked, and it may still be saving.
    Asked,
    /// It stays open: it may be ended, once confirmed.
    Stuck,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub sensors: Sensors,
    pub disks: Vec<Disk>,
    /// The busiest first.
    pub programs: Vec<Program>,
    /// The network's last samples, each 0..=1 of the highest (`cards::History::network_graph`).
    pub network: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timer {
    pub running: bool,
    pub remaining_secs: u32,
    pub total_secs: u32,
    /// What it is for, as typed: "pizza".
    pub label: String,
    /// Goes up each time one ends, for the drop-down.
    pub done: u64,
}

impl Default for Timer {
    fn default() -> Self {
        Timer {
            running: false,
            remaining_secs: 25 * 60,
            total_secs: 25 * 60,
            label: String::new(),
            done: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    /// The name that the file will have; empty while the browser has not chosen one.
    pub name: String,
    pub bytes: u64,
    /// Bytes a second.
    pub speed: u64,
    /// For "show it in its folder".
    pub path: PathBuf,
}

/// A click, drag or typed line on the panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Volume(f32),
    /// The volume wheel: this much up or down on the 0..=1 scale, from the volume as it is; only a raise unmutes.
    VolumeStep(f32),
    ToggleMute,
    Brightness(f32),
    /// The output device by its id.
    Output(String),
    MicVolume(f32),
    ToggleMic,
    AppVolume(u32, f32),
    ToggleApp(u32),
    NightLight(bool),
    DoNotDisturb(bool),
    StayAwake(bool),
    /// The snipping tool's rectangle.
    Screenshot,
    PlayPause,
    Next,
    Previous,
    /// 0..=1 of the song.
    Seek(f32),
    /// Brings the player's window forward.
    OpenPlayer,
    /// Asks the program's windows to close; asked about first, as it may lose work.
    CloseProgram(String),
    /// Brings the window of the program, by its name as listed, forward.
    ShowProgram(String),
    /// Ends a program that did not close when asked; asked about first.
    ForceCloseProgram(String),
    TaskManager,
    /// The ring, or a preset.
    TimerStart {
        secs: u32,
        label: String,
    },
    TimerPause,
    TimerReset,
    TimerAddMinute,
    /// "20 pizza" or "18:30 call".
    TimerTyped(String),
    ShowDownload(PathBuf),
    /// A city typed for the weather: saved when Open-Meteo knows it (`Snapshot::city_problem` says why not).
    SetCity(String),
    /// The notch's page of the settings, as from a pill with no picks.
    OpenSettings,
    /// A click on an agent's card, by its `limits::AgentUsage::key`: pinned in the AI pick, or freed when it was.
    PinAgent(String),
}

/// What the glass calls. Called on the notch's own thread: each returns at once and does its work elsewhere.
pub trait Panel: Send + Sync {
    fn act(&self, action: Action);
    /// The page that is open, None once the panel closes: only what shows is sampled.
    fn showing(&self, page: Option<Page>);
}
