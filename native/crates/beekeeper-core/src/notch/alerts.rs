//! The live alerts that drop from the notch: what each says, how long it stays, what a click opens and which may drop
//! over a full screen, their queue, and the rules that make them of what Windows tells. The app maps an `Alert` onto the
//! glass's `view::Alert`, and `InUse` onto its `view::InUse`.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeZone};
use serde_json::Value;

// LiquidNotch's tints, with the sky of `tokens.css` for its ice and its violet.
const BLUE: [u8; 3] = [91, 184, 255];
const GREEN: [u8; 3] = [140, 224, 186];
const ORANGE: [u8; 3] = [255, 200, 128];
const RED: [u8; 3] = [255, 132, 122];
const GREY: [u8; 3] = [150, 150, 165];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Track,
    AudioOutput,
    Controller,
    ControllerGone,
    Drive,
    DriveGone,
    Download,
    Microphone,
    Camera,
    Screenshot,
    Playtime,
    GpuHot,
    CpuHot,
    Charging,
    OnBattery,
    BatteryLow,
    /// The microphone was muted or unmuted (`Microphone` is a program using it).
    MicOn,
    MicOff,
    CapsOn,
    CapsOff,
    Unlock,
    /// The text copied off the screen, or none was found.
    TextCopied,
    NoText,
    UpdateReady,
    Updated,
    UpdateFailed,
    /// A way back from a "clear all".
    Undo,
}

/// Which alerts drop over a full screen, and how long one waits for its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Importance {
    /// Stale in a moment, and never over a full screen.
    Passing,
    /// Stale in a moment, but drops over a full screen too.
    Notable,
    /// Drops over anything, later if need be: a temperature, the battery, the end of a game.
    Urgent,
}

impl Importance {
    pub fn waits(self) -> Duration {
        Duration::from_secs(if self == Importance::Urgent { 900 } else { 4 })
    }
}

/// How long one that matters waits for the panel to close.
const HELD: Duration = Duration::from_secs(60);

impl Kind {
    pub fn importance(self) -> Importance {
        match self {
            Kind::Playtime
            | Kind::GpuHot
            | Kind::CpuHot
            | Kind::Charging
            | Kind::OnBattery
            | Kind::BatteryLow => Importance::Urgent,
            Kind::Controller
            | Kind::ControllerGone
            | Kind::Screenshot
            | Kind::MicOn
            | Kind::MicOff
            | Kind::TextCopied
            | Kind::NoText
            | Kind::Undo => Importance::Notable,
            _ => Importance::Passing,
        }
    }

    /// News of an update: as good later, though never over a full screen.
    fn is_news(self) -> bool {
        matches!(self, Kind::UpdateReady | Kind::Updated | Kind::UpdateFailed)
    }

    /// How long one waits for its turn.
    fn waits(self) -> Duration {
        if self.is_news() {
            Importance::Urgent.waits()
        } else {
            self.importance().waits()
        }
    }

    /// Whether it drops down while do not disturb is on: LiquidNotch's temperature, microphone and Caps Lock, and what
    /// answers his own click.
    fn breaks_quiet(self) -> bool {
        matches!(
            self,
            Kind::GpuHot
                | Kind::CpuHot
                | Kind::MicOn
                | Kind::MicOff
                | Kind::CapsOn
                | Kind::CapsOff
                | Kind::Undo
        )
    }

    /// Alerts of one group are about the same thing: a new one takes the old one's place.
    fn group(self) -> u8 {
        match self {
            Kind::Track => 0,
            Kind::AudioOutput => 1,
            Kind::Controller | Kind::ControllerGone => 2,
            Kind::Drive | Kind::DriveGone => 3,
            Kind::Download => 4,
            Kind::Microphone => 5,
            Kind::Camera => 6,
            Kind::Screenshot => 7,
            Kind::Playtime => 8,
            Kind::GpuHot => 9,
            Kind::CpuHot => 10,
            Kind::Charging | Kind::OnBattery | Kind::BatteryLow => 11,
            Kind::MicOn | Kind::MicOff => 12,
            Kind::CapsOn | Kind::CapsOff => 13,
            Kind::Unlock => 14,
            Kind::TextCopied | Kind::NoText => 15,
            Kind::UpdateReady | Kind::Updated | Kind::UpdateFailed => 16,
            Kind::Undo => 17,
        }
    }

    fn seconds(self) -> f32 {
        match self {
            Kind::Playtime => 12.0,
            Kind::GpuHot
            | Kind::CpuHot
            | Kind::BatteryLow
            | Kind::UpdateReady
            | Kind::Updated
            | Kind::UpdateFailed => 8.0,
            Kind::Screenshot | Kind::Undo => 6.0,
            Kind::Download => 4.5,
            Kind::TextCopied | Kind::NoText => 4.0,
            Kind::Track | Kind::AudioOutput | Kind::Controller | Kind::Drive | Kind::Unlock => 3.0,
            Kind::MicOn | Kind::MicOff | Kind::CapsOn | Kind::CapsOff => 1.5,
            _ => 2.4,
        }
    }

    fn accent(self) -> [u8; 3] {
        match self {
            Kind::Track => [0; 3],
            Kind::AudioOutput
            | Kind::Controller
            | Kind::Playtime
            | Kind::Download
            | Kind::Screenshot
            | Kind::OnBattery
            | Kind::TextCopied
            | Kind::UpdateReady
            | Kind::Undo => BLUE,
            Kind::Drive
            | Kind::Camera
            | Kind::Charging
            | Kind::CapsOn
            | Kind::Unlock
            | Kind::Updated => GREEN,
            Kind::Microphone | Kind::BatteryLow | Kind::MicOn | Kind::UpdateFailed => ORANGE,
            Kind::GpuHot | Kind::CpuHot | Kind::MicOff => RED,
            Kind::ControllerGone | Kind::DriveGone | Kind::CapsOff | Kind::NoText => GREY,
        }
    }
}

/// What a click on an alert opens. The app does `Player`, `Controls`, `System`, `Home`, `Clipboard` and `Update` itself,
/// the platform's `notch::alerts::open` the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// The window of what plays.
    Player,
    /// The Controls page: the audio outputs.
    Controls,
    /// The System page.
    System,
    /// The Home page.
    Home,
    /// The Clipboard page.
    Clipboard,
    /// The app's update.
    Update,
    /// A folder, such as a drive's.
    Folder(PathBuf),
    /// A file, shown in its folder, never run.
    Reveal(PathBuf),
    /// A screenshot; a temporary one is saved first.
    Picture(PathBuf),
    /// The program that uses the microphone or camera, as the ConsentStore names it.
    Program {
        key: String,
        camera: bool,
    },
    /// A page of Windows' Settings.
    Settings(&'static str),
    /// What the last "clear all" took off the shelf, the notifications or the clipboard history comes back.
    ShelfBack,
    NotificationsBack,
    ClipboardBack,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Given by the queue; a click comes back with it.
    pub id: u64,
    pub kind: Kind,
    /// A Phosphor icon's name.
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    /// [0; 3] for the usual colour.
    pub accent: [u8; 3],
    pub progress: Option<f32>,
    pub seconds: f32,
    pub open: Option<Open>,
}

impl Alert {
    pub fn new(
        kind: Kind,
        icon: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> Alert {
        Alert {
            id: 0,
            kind,
            icon,
            title: title.into(),
            detail: detail.into(),
            accent: kind.accent(),
            progress: None,
            seconds: kind.seconds(),
            open: None,
        }
    }

    pub fn opening(mut self, open: Open) -> Alert {
        self.open = Some(open);
        self
    }

    pub fn clickable(&self) -> bool {
        self.open.is_some()
    }

    pub fn importance(&self) -> Importance {
        self.kind.importance()
    }

    /// "Welcome back" with the date and the time, as the PC is unlocked; a click opens Home.
    pub fn unlocked<Zone: TimeZone>(at: DateTime<Zone>, hour12: bool) -> Alert
    where
        Zone::Offset: std::fmt::Display,
    {
        let time = if hour12 { "%-I:%M %p" } else { "%H:%M" };
        let detail = format!("{} · {}", at.format("%a %-d %b"), at.format(time));
        Alert::new(Kind::Unlock, "lock-open", "Welcome back", detail).opening(Open::Home)
    }

    /// `unlocked` now, in this PC's time.
    pub fn welcome_back(hour12: bool) -> Alert {
        Alert::unlocked(chrono::Local::now(), hour12)
    }

    /// The text copied off the screen, with its first words; a click opens the clipboard history.
    pub fn text_copied(text: &str) -> Alert {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut first: String = words.chars().take(80).collect();
        if first.len() < words.len() {
            first.push('…');
        }
        Alert::new(Kind::TextCopied, "text-aa", "Text copied", first).opening(Open::Clipboard)
    }

    pub fn no_text() -> Alert {
        Alert::new(Kind::NoText, "text-aa", "No text found", "Try a wider box")
    }

    /// Windows has no language that it can read; a click opens where one is added (LiquidNotch's click runs Explorer on
    /// the address, which opens nothing).
    pub fn cannot_read_text() -> Alert {
        let alert = Alert::new(
            Kind::NoText,
            "text-aa",
            "Windows can't read text yet",
            "A language is missing: click to add it",
        );
        alert.opening(Open::Settings("ms-settings:regionlanguage"))
    }

    /// A newer version waits; said once per version by whoever knows of it.
    pub fn update_ready(version: &str) -> Alert {
        let title = format!("Beekeeper {version} is out");
        let alert = Alert::new(
            Kind::UpdateReady,
            "download-simple",
            title,
            "Click to update",
        );
        alert.opening(Open::Update)
    }

    pub fn updated(version: &str) -> Alert {
        let title = format!("Updated to {version}");
        let alert = Alert::new(
            Kind::Updated,
            "check-circle",
            title,
            "Click to see what's new",
        );
        alert.opening(Open::Update)
    }

    pub fn update_failed(version: &str) -> Alert {
        let title = format!("Beekeeper {version} didn't start");
        let detail = "You're still on the previous one";
        let alert = Alert::new(Kind::UpdateFailed, "download-simple", title, detail);
        alert.opening(Open::Update)
    }

    /// A way back from the glass's "clear all", which LiquidNotch has none of.
    pub fn cleared(back: Open, title: impl Into<String>) -> Alert {
        Alert::new(
            Kind::Undo,
            "arrow-counter-clockwise!",
            title,
            "Click to undo",
        )
        .opening(back)
    }
}

/// What the microphone's shortcut says by itself, as LiquidNotch's: "No microphone", or what it did while the live
/// alerts (which say it otherwise) are off.
pub fn microphone_key(muted: Option<bool>, wanted: &Wanted) -> Option<&'static str> {
    match muted {
        None => Some("No microphone"),
        Some(_) if wanted.alerts && wanted.keys => None,
        Some(true) => Some("Microphone off"),
        Some(false) => Some("Microphone on"),
    }
}

/// How long the drop-downs stay (`notch.alertDuration`): LiquidNotch's Short, Normal and Long.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Length {
    Short,
    #[default]
    Normal,
    Long,
}

impl Length {
    pub fn of(notch: &Value) -> Length {
        match notch["alertDuration"].as_str() {
            Some("short") => Length::Short,
            Some("long") => Length::Long,
            _ => Length::Normal,
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Length::Short => 0.65,
            Length::Normal => 1.0,
            Length::Long => 1.8,
        }
    }
}

/// Which alerts the person wants (`settings["notch"]`). A game's end and the temperature alarms have their own settings
/// (`games::Rules`); the news of updates and of copied text have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub alerts: bool,
    pub tracks: bool,
    pub devices: bool,
    pub downloads: bool,
    pub privacy: bool,
    pub screenshots: bool,
    pub battery: bool,
    /// The microphone's mute and Caps Lock.
    pub keys: bool,
    /// "Welcome back" on unlock.
    pub greeting: bool,
    pub length: Length,
    /// The clock of the greeting.
    pub hour12: bool,
}

impl Wanted {
    /// A switch that is not set is on, but the battery's, which LiquidNotch leaves off.
    pub fn of(notch: &Value) -> Wanted {
        let on = |key: &str| notch[key].as_bool() != Some(false);
        Wanted {
            alerts: on("alerts"),
            tracks: on("alertTracks"),
            devices: on("alertDevices"),
            downloads: on("alertDownloads"),
            privacy: on("alertPrivacy"),
            screenshots: on("alertScreenshots"),
            battery: notch["alertBattery"] == true,
            keys: on("alertKeys"),
            greeting: on("alertGreeting"),
            length: Length::of(notch),
            hour12: notch["hour12"] == true,
        }
    }

    pub fn allows(&self, kind: Kind) -> bool {
        let own = match kind {
            Kind::Playtime
            | Kind::GpuHot
            | Kind::CpuHot
            | Kind::TextCopied
            | Kind::NoText
            | Kind::UpdateReady
            | Kind::Updated
            | Kind::UpdateFailed
            | Kind::Undo => return true,
            // As in LiquidNotch, the battery's own switch alone.
            Kind::Charging | Kind::OnBattery | Kind::BatteryLow => return self.battery,
            Kind::Track => self.tracks,
            Kind::AudioOutput
            | Kind::Controller
            | Kind::ControllerGone
            | Kind::Drive
            | Kind::DriveGone => self.devices,
            Kind::Download => self.downloads,
            Kind::Microphone | Kind::Camera => self.privacy,
            Kind::Screenshot => self.screenshots,
            Kind::MicOn | Kind::MicOff | Kind::CapsOn | Kind::CapsOff => self.keys,
            Kind::Unlock => self.greeting,
        };
        self.alerts && own
    }
}

/// What the glass has room for now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Room {
    /// Something fills the screen (`games::Order::Hide`).
    pub full_screen: bool,
    /// The panel is open, which shows what happens.
    pub panel_open: bool,
    /// Do not disturb.
    pub quiet: bool,
}

impl Room {
    fn lets(self, kind: Kind) -> bool {
        !(self.full_screen && kind.importance() < Importance::Notable)
            && !(self.quiet && !kind.breaks_quiet())
    }
}

/// The alerts that wait for their turn under the pill. All in memory; in a private session nothing is kept of one that
/// has left.
#[derive(Debug, Default)]
pub struct Queue {
    last_id: u64,
    waiting: Vec<(Alert, Instant, bool)>,
    /// The one shown, and until when.
    shown: Option<(Alert, Instant)>,
    /// The one shown before it, for a click that comes as it leaves.
    before: Option<Alert>,
    private: bool,
}

impl Queue {
    const WAITING: usize = 6;

    /// Adds one and gives its id. One of the same group that still waits is dropped for it, and one that says what the
    /// one shown says is not said again.
    pub fn push(&mut self, mut alert: Alert, now: Instant) -> u64 {
        self.waiting
            .retain(|(other, ..)| other.kind.group() != alert.kind.group());
        if let Some((shown, until)) = &self.shown
            && now < *until
            && (shown.kind, &shown.title, &shown.detail)
                == (alert.kind, &alert.title, &alert.detail)
        {
            return shown.id;
        }
        self.last_id += 1;
        alert.id = self.last_id;
        self.waiting.push((alert, now, false));
        if self.waiting.len() > Self::WAITING {
            // The oldest of the least important goes.
            let least = self.waiting.iter().map(|(a, ..)| a.importance()).min();
            let at = self
                .waiting
                .iter()
                .position(|(a, ..)| Some(a.importance()) == least);
            self.waiting.remove(at.unwrap_or(0));
        }
        self.last_id
    }

    /// The alert to show now, if any: once the one shown has left, or at once for a newer one of its group, or an
    /// urgent one behind a passing one. Ask after each push, at `wake`, and when the room changes.
    pub fn next(&mut self, room: Room, now: Instant) -> Option<Alert> {
        self.waiting.retain(|(alert, since, held)| {
            let waits = alert.kind.waits();
            let patience = if *held { waits.max(HELD) } else { waits };
            // News of an update waits for a full screen or do not disturb to end.
            now.duration_since(*since) <= patience
                && (room.lets(alert.kind) || alert.kind.is_news())
        });
        if self
            .shown
            .as_ref()
            .is_some_and(|(alert, until)| now >= *until || !room.lets(alert.kind))
        {
            self.leave();
        }
        if room.panel_open {
            // The panel shows what is passing; the rest waits for it to close (LiquidNotch loses all but the urgent).
            self.waiting.retain(|(alert, ..)| {
                alert.importance() > Importance::Passing
                    || alert.kind.waits() > Importance::Passing.waits()
            });
            for (.., held) in &mut self.waiting {
                *held = true;
            }
            return None;
        }
        let shown = self.shown.as_ref().map(|(alert, _)| alert.kind);
        // Those that the room lets through now, by place.
        let ready: Vec<(usize, Kind)> = self
            .waiting
            .iter()
            .map(|(a, ..)| a.kind)
            .enumerate()
            .filter(|&(_, kind)| room.lets(kind))
            .collect();
        let top = ready.iter().map(|(_, kind)| kind.importance()).max()?;
        let &(at, _) = match shown {
            None => ready.iter().find(|(_, kind)| kind.importance() == top)?,
            Some(shown) => ready.iter().find(|(_, kind)| {
                let cuts_in = kind.importance() == Importance::Urgent
                    && shown.importance() == Importance::Passing;
                kind.group() == shown.group() || cuts_in
            })?,
        };
        let (alert, ..) = self.waiting.remove(at);
        self.leave();
        let until = now + Duration::from_secs_f32(alert.seconds);
        self.shown = Some((alert.clone(), until));
        Some(alert)
    }

    fn leave(&mut self) {
        if let Some((alert, _)) = self.shown.take() {
            self.before = (!self.private).then_some(alert);
        }
    }

    /// When `next` should be asked again, while something waits behind the one shown.
    pub fn wake(&self) -> Option<Instant> {
        self.shown
            .as_ref()
            .filter(|_| !self.waiting.is_empty())
            .map(|(_, until)| *until)
    }

    /// What a click on the alert `id` opens (`view::Event::Alert`).
    pub fn click(&self, id: u64) -> Option<Open> {
        let shown = self.shown.iter().map(|(alert, _)| alert);
        shown
            .chain(&self.before)
            .find(|alert| alert.id == id)?
            .open
            .clone()
    }

    /// Whether `id` is one that `push` gave: the glass's clicks on other parts' alerts are theirs.
    pub fn gave(&self, id: u64) -> bool {
        (1..=self.last_id).contains(&id)
    }

    /// `click`; the glass takes the clicked one away, so the next may come.
    pub fn clicked(&mut self, id: u64) -> Option<Open> {
        let open = self.click(id);
        if self.shown.as_ref().is_some_and(|(alert, _)| alert.id == id) {
            self.leave();
        }
        open
    }

    pub fn set_private(&mut self, private: bool) {
        self.private = private;
        if private {
            self.before = None;
        }
    }
}

/// A new song, said once its title has held for a moment, as players fill it in piece by piece. The first one seen is no
/// news.
#[derive(Debug, Default)]
pub struct Tracks {
    known: Option<String>,
    settling: Option<(String, Instant)>,
}

impl Tracks {
    const SETTLE: Duration = Duration::from_millis(500);

    /// What plays now (`panel::Media`). Ask again at `due`, with the same values.
    pub fn observe(
        &mut self,
        playing: bool,
        title: &str,
        artist: &str,
        app: &str,
        now: Instant,
    ) -> Option<Alert> {
        if !playing || title.is_empty() || self.known.as_deref() == Some(title) {
            self.settling = None;
            return None;
        }
        match &self.settling {
            Some((settling, since)) if settling == title => {
                if now.duration_since(*since) < Self::SETTLE {
                    return None;
                }
            }
            _ => {
                self.settling = Some((title.to_string(), now));
                return None;
            }
        }
        self.settling = None;
        self.known.replace(title.to_string())?;
        let by = if artist.is_empty() { app } else { artist };
        Some(Alert::new(Kind::Track, "music-notes", title, by).opening(Open::Player))
    }

    pub fn due(&self) -> Option<Instant> {
        self.settling
            .as_ref()
            .map(|(_, since)| *since + Self::SETTLE)
    }
}

/// The default audio output, said when it changes: headphones plugged in or connected.
#[derive(Debug, Default)]
pub struct Output(Option<String>);

impl Output {
    pub fn observe(&mut self, name: &str) -> Option<Alert> {
        if name.is_empty() || self.0.as_deref() == Some(name) {
            return None;
        }
        self.0.replace(name.to_string())?;
        let alert = Alert::new(Kind::AudioOutput, output_icon(name), name, "Audio output");
        Some(alert.opening(Open::Controls))
    }
}

fn output_icon(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["monitor", "odyssey", "tv", "hdmi", "display"]) {
        "monitor"
    } else if has(&["dualsense", "controller", "xbox"]) {
        "game-controller"
    } else if has(&["speaker", "altoparlant", "realtek"]) {
        "speaker-hifi"
    } else {
        "headphones"
    }
}

/// A well known controller by its USB ids.
pub fn controller_name(vendor: u32, product: u32) -> Option<&'static str> {
    Some(match (vendor, product) {
        (0x054C, 0x0CE6) => "DualSense",
        (0x054C, 0x0DF2) => "DualSense Edge",
        (0x054C, 0x05C4 | 0x09CC) => "DualShock 4",
        (0x045E, _) => "Xbox Controller",
        (0x057E, 0x2009) => "Switch Pro Controller",
        _ => return None,
    })
}

/// The game controllers plugged in, by device path. Those there at the start are no news.
#[derive(Debug, Default)]
pub struct Controllers(Option<HashMap<String, String>>);

impl Controllers {
    pub fn observe(&mut self, now: HashMap<String, String>) -> Option<Alert> {
        let before = self.0.replace(now)?;
        let now = self.0.as_ref()?;
        let new = |a: &HashMap<String, String>, b: &HashMap<String, String>| {
            a.iter()
                .find(|(path, _)| !b.contains_key(*path))
                .map(|(_, name)| name.clone())
        };
        if let Some(name) = new(now, &before) {
            return Some(Alert::new(
                Kind::Controller,
                "game-controller",
                name,
                "Connected",
            ));
        }
        let name = new(&before, now)?;
        Some(Alert::new(
            Kind::ControllerGone,
            "game-controller",
            name,
            "Disconnected",
        ))
    }
}

/// The drives that were plugged in, by letter, to name them when they go.
#[derive(Debug, Default)]
pub struct Drives(HashMap<char, String>);

impl Drives {
    /// One that was there at the start: no news until it goes.
    pub fn there(&mut self, letter: char, label: &str) {
        self.0.insert(letter, drive_name(label).to_string());
    }

    pub fn arrived(&mut self, letter: char, label: &str) -> Alert {
        let name = drive_name(label);
        self.0.insert(letter, name.to_string());
        let root = PathBuf::from(format!("{letter}:\\"));
        let detail = format!("Connected as {letter}:");
        Alert::new(Kind::Drive, "hard-drive", name, detail).opening(Open::Folder(root))
    }

    pub fn removed(&mut self, letter: char) -> Option<Alert> {
        let name = self.0.remove(&letter)?;
        Some(Alert::new(Kind::DriveGone, "eject", name, "Disconnected"))
    }

    /// Whether `letter` is known to be there, so that it is not said twice.
    pub fn has(&self, letter: char) -> bool {
        self.0.contains_key(&letter)
    }
}

fn drive_name(label: &str) -> &str {
    if label.is_empty() { "USB drive" } else { label }
}

/// The default microphone's mute, said when it changes: from a key, a headset's button or a program. Its first state is
/// no news, and none is known while there is no microphone.
#[derive(Debug, Default)]
pub struct Mute(Option<bool>);

impl Mute {
    pub fn observe(&mut self, muted: Option<bool>) -> Option<Alert> {
        let muted = muted?;
        if self.0.replace(muted)? == muted {
            return None;
        }
        let (kind, icon, title) = if muted {
            (Kind::MicOff, "microphone-slash", "Microphone off")
        } else {
            (Kind::MicOn, "microphone", "Microphone on")
        };
        Some(Alert::new(kind, icon, title, "").opening(Open::Controls))
    }
}

/// Caps Lock, said when it changes; the first state seen is no news.
#[derive(Debug, Default)]
pub struct CapsLock(Option<bool>);

impl CapsLock {
    pub fn observe(&mut self, on: bool) -> Option<Alert> {
        if self.0.replace(on)? == on {
            return None;
        }
        Some(if on {
            Alert::new(Kind::CapsOn, "arrow-fat-line-up+", "Caps Lock on", "")
        } else {
            Alert::new(Kind::CapsOff, "arrow-fat-line-up", "Caps Lock off", "")
        })
    }
}

/// The charger and the battery, as `panel::Sensors::battery` has them: percent and whether it is plugged in. None on a
/// desktop.
#[derive(Debug, Default)]
pub struct Power(Option<(u8, bool)>);

impl Power {
    pub fn observe(&mut self, now: Option<(u8, bool)>) -> Option<Alert> {
        let (before, now) = (std::mem::replace(&mut self.0, now)?, now?);
        let (kind, icon, title) = match (before, now) {
            ((_, false), (_, true)) => (Kind::Charging, "battery-charging", "Charging"),
            ((_, true), (_, false)) => (Kind::OnBattery, "battery-medium", "On battery"),
            ((was, false), (is, false)) if [20, 10].iter().any(|&low| was > low && is <= low) => {
                (Kind::BatteryLow, "battery-low", "Battery running low")
            }
            _ => return None,
        };
        let mut alert = Alert::new(kind, icon, title, format!("{}%", now.0))
            .opening(Open::Settings("ms-settings:batterysaver"));
        alert.progress = Some(f32::from(now.0.min(100)) / 100.0);
        Some(alert)
    }
}

/// Who uses the microphone and the camera now, by program name: the pill's dots.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InUse {
    pub microphone: Option<String>,
    pub camera: Option<String>,
}

#[derive(Debug, Default)]
pub struct Privacy(InUse);

impl Privacy {
    /// The ConsentStore keys of the programs that use them now. None when nothing changed, else the new dots and an
    /// alert for each program that started.
    pub fn observe(
        &mut self,
        microphone: Option<&str>,
        camera: Option<&str>,
    ) -> Option<(InUse, Vec<Alert>)> {
        let now = InUse {
            microphone: microphone.map(program_name),
            camera: camera.map(program_name),
        };
        if now == self.0 {
            return None;
        }
        let mut alerts = Vec::new();
        for (kind, key, name, before) in [
            (
                Kind::Microphone,
                microphone,
                &now.microphone,
                &self.0.microphone,
            ),
            (Kind::Camera, camera, &now.camera, &self.0.camera),
        ] {
            if let (Some(key), Some(name)) = (key, name)
                && before.as_ref() != Some(name)
            {
                let camera = kind == Kind::Camera;
                let (icon, detail) = if camera {
                    ("video-camera", "Is using the camera")
                } else {
                    ("microphone", "Is using the microphone")
                };
                let key = key.to_string();
                let open = Open::Program { key, camera };
                alerts.push(Alert::new(kind, icon, name.as_str(), detail).opening(open));
            }
        }
        self.0 = now.clone();
        Some((now, alerts))
    }
}

/// A program's name from its ConsentStore key: "C:#…#Discord.exe", or a package such as
/// "Microsoft.WindowsCamera_8wekyb3d8bbwe".
pub fn program_name(key: &str) -> String {
    let Some((_, exe)) = key.rsplit_once('#') else {
        let package = key.split('_').next().unwrap_or(key);
        let last = package.rsplit('.').next().unwrap_or(package);
        return last
            .strip_prefix("Windows")
            .filter(|name| !name.is_empty())
            .unwrap_or(last)
            .to_string();
    };
    let stem = match exe.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("exe") => stem,
        _ => exe,
    };
    match stem.to_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "msedgewebview2" => "Edge WebView2".into(),
        "discord" | "discordptb" | "discordcanary" => "Discord".into(),
        "obs64" | "obs32" => "OBS Studio".into(),
        "code" => "VS Code".into(),
        "ms-teams" => "Teams".into(),
        _ => capitalized(stem),
    }
}

pub(crate) fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Whether a ConsentStore key is Beekeeper: its own program or helpers, or a web view while its pages record.
pub fn is_own(key: &str, own_program: &str, recording: bool) -> bool {
    let path = key.replace('#', "\\").to_lowercase();
    let file = path.rsplit('\\').next().unwrap_or(&path);
    path == own_program.to_lowercase()
        || program_name(key).eq_ignore_ascii_case("beekeeper")
        || file.starts_with("beekeeper-")
        || recording && file == "msedgewebview2.exe"
}

/// Whether the program at `path` is the one that a ConsentStore key names.
pub fn uses(key: &str, path: &str) -> bool {
    let path = path.to_lowercase();
    if key.contains('#') {
        return path == key.replace('#', "\\").to_lowercase();
    }
    // A package "Publisher.App_hash" is installed in "…\WindowsApps\Publisher.App_version_arch__hash\".
    let package = key
        .rsplit_once('_')
        .map_or(key, |(name, _)| name)
        .to_lowercase();
    !package.is_empty() && path.contains(&format!("\\windowsapps\\{package}_"))
}

/// A name that is not a finished file: a download that still comes, or a hidden or temporary one.
pub fn unfinished(name: &str) -> bool {
    const PARTIAL: [&str; 8] = [
        ".crdownload",
        ".part",
        ".partial",
        ".download",
        ".opdownload",
        ".aria2",
        ".!ut",
        ".tmp",
    ];
    let name = name.to_lowercase();
    name == "desktop.ini"
        || name.starts_with('~')
        || name.starts_with('.')
        || PARTIAL.iter().any(|end| name.ends_with(end))
}

/// Downloads that have just finished. A file that appears in the folder is said once it has bytes and the mark of the
/// web (`Zone.Identifier`), which browsers give and copies or files unzipped there do not get.
#[derive(Debug, Default)]
pub struct Arrivals(HashMap<PathBuf, Instant>);

impl Arrivals {
    const PATIENCE: Duration = Duration::from_secs(20);

    /// `path` was made in the folder, or renamed to it from `from`.
    pub fn appeared(&mut self, path: PathBuf, from: Option<&str>, now: Instant) {
        let finished = |name: &str| !unfinished(name);
        let name = path.file_name().map(|name| name.to_string_lossy());
        // A finished file that is renamed is the person's doing, not a download.
        if name.is_some_and(|name| finished(&name)) && !from.is_some_and(finished) {
            self.0.insert(path, now);
        }
    }

    /// The alerts for those that are finished. `look` gives a file's size and whether it came from the internet, None
    /// once it is gone. Ask again in a second while `waiting`.
    pub fn check(
        &mut self,
        now: Instant,
        mut look: impl FnMut(&Path) -> Option<(u64, bool)>,
    ) -> Vec<Alert> {
        let mut done = Vec::new();
        self.0.retain(|path, since| match look(path) {
            Some((bytes, true)) if bytes > 0 => {
                done.push(downloaded(path, bytes));
                false
            }
            Some(_) => now.duration_since(*since) < Self::PATIENCE,
            None => false,
        });
        done
    }

    pub fn waiting(&self) -> bool {
        !self.0.is_empty()
    }
}

fn downloaded(path: &Path, bytes: u64) -> Alert {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let detail = format!("Downloaded · {}", size(bytes));
    let open = Open::Reveal(path.to_path_buf());
    Alert::new(Kind::Download, "download-simple", name, detail).opening(open)
}

fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1_048_576.0;
    if megabytes >= 1024.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else if megabytes >= 1.0 {
        format!("{megabytes:.0} MB")
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

/// Screenshots: a picture is copied and a PNG appears in a screenshot folder at about the same time. A picture copied
/// from a page makes no file, so is none.
#[derive(Debug, Default)]
pub struct Screenshots {
    copied: Option<Instant>,
    /// The file, whether it is in the screenshots folder (not the Snipping Tool's temporary one), and when.
    file: Option<(PathBuf, bool, Instant)>,
    said: Option<PathBuf>,
}

impl Screenshots {
    const TOGETHER: Duration = Duration::from_secs(5);
    /// The Snipping Tool's temporary copy comes first: the saved file gets this long to follow it.
    const FOR_SAVED: Duration = Duration::from_millis(800);

    pub fn copied(&mut self, now: Instant) {
        self.file = self
            .file
            .take()
            .filter(|(.., at)| now.duration_since(*at) < Self::TOGETHER);
        self.copied = Some(now);
    }

    pub fn appeared(&mut self, path: PathBuf, saved: bool, now: Instant) {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            return;
        }
        self.copied = self
            .copied
            .filter(|at| now.duration_since(*at) < Self::TOGETHER);
        let keep = !saved
            && self
                .file
                .as_ref()
                .is_some_and(|(_, saved, at)| *saved && now.duration_since(*at) < Self::TOGETHER);
        if !keep {
            self.file = Some((path, saved, now));
        }
    }

    /// When `take` has something.
    pub fn due(&self) -> Option<Instant> {
        let ((_, saved, at), copied) = (self.file.as_ref()?, self.copied?);
        Some(if *saved {
            copied.max(*at)
        } else {
            *at + Self::FOR_SAVED
        })
    }

    pub fn take(&mut self, now: Instant) -> Option<Alert> {
        if self.due().is_none_or(|due| now < due) {
            return None;
        }
        self.copied = None;
        let (path, saved, _) = self.file.take()?;
        if self.said.as_ref() == Some(&path) {
            return None;
        }
        self.said = Some(path.clone());
        let detail = if saved {
            "Saved to Pictures · click to view"
        } else {
            "On the clipboard · click to save"
        };
        let alert = Alert::new(Kind::Screenshot, "image", "Screenshot taken", detail);
        Some(alert.opening(Open::Picture(path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` after `base`, exact to the millisecond (`from_secs_f32` of 20.8 falls just short of it).
    fn seconds(base: Instant, seconds: f32) -> Instant {
        base + Duration::from_millis((seconds * 1000.0).round() as u64)
    }

    fn alert(kind: Kind, title: &str) -> Alert {
        Alert::new(kind, "bell", title, "")
    }

    #[test]
    fn the_microphones_key_speaks_for_itself_only_where_no_live_alert_would() {
        let on = Wanted::of(&serde_json::json!({}));
        let off = Wanted::of(&serde_json::json!({ "alertKeys": false }));
        let none = Wanted::of(&serde_json::json!({ "alerts": false }));
        assert_eq!(microphone_key(Some(true), &on), None);
        assert_eq!(microphone_key(Some(true), &off), Some("Microphone off"));
        assert_eq!(microphone_key(Some(false), &none), Some("Microphone on"));
        assert_eq!(microphone_key(None, &on), Some("No microphone"));
    }

    #[test]
    fn a_newer_alert_of_the_same_thing_replaces_and_an_urgent_one_cuts_in() {
        let t = Instant::now();
        let room = Room::default();
        let mut queue = Queue::default();
        queue.push(alert(Kind::Track, "one"), t);
        assert_eq!(queue.next(room, t).unwrap().title, "one");
        // The same again is not said twice.
        queue.push(alert(Kind::Track, "one"), seconds(t, 0.1));
        assert_eq!(queue.next(room, seconds(t, 0.1)), None);
        queue.push(alert(Kind::Track, "two"), seconds(t, 0.2));
        assert_eq!(queue.next(room, seconds(t, 0.2)).unwrap().title, "two");
        queue.push(alert(Kind::Drive, "stick"), seconds(t, 0.3));
        assert_eq!(queue.next(room, seconds(t, 0.3)), None, "waits its turn");
        assert_eq!(queue.wake(), Some(seconds(t, 0.2) + Duration::from_secs(3)));
        queue.push(alert(Kind::GpuHot, "hot"), seconds(t, 0.4));
        assert_eq!(queue.next(room, seconds(t, 0.4)).unwrap().title, "hot");
        assert_eq!(
            queue.next(room, seconds(t, 9.0)),
            None,
            "the drive is stale"
        );
    }

    #[test]
    fn over_a_full_screen_only_what_matters_drops() {
        let t = Instant::now();
        let full = Room {
            full_screen: true,
            ..Room::default()
        };
        let mut queue = Queue::default();
        queue.push(alert(Kind::Download, "file"), t);
        queue.push(alert(Kind::Controller, "pad"), t);
        assert_eq!(queue.next(full, t).unwrap().title, "pad");
        assert_eq!(queue.next(Room::default(), seconds(t, 3.5)), None);
        // A game's end waits for the panel to close.
        let open = Room {
            panel_open: true,
            ..Room::default()
        };
        queue.push(alert(Kind::Playtime, "game"), seconds(t, 4.0));
        assert_eq!(queue.next(open, seconds(t, 4.0)), None);
        assert_eq!(
            queue
                .next(Room::default(), seconds(t, 300.0))
                .unwrap()
                .title,
            "game"
        );
    }

    #[test]
    fn the_panel_holds_what_matters_for_a_minute_and_the_undo_of_a_clear_all() {
        let t = Instant::now();
        let open = Room {
            panel_open: true,
            ..Room::default()
        };
        let mut queue = Queue::default();
        queue.push(alert(Kind::Track, "song"), t);
        queue.push(Alert::cleared(Open::ShelfBack, "Shelf cleared"), t);
        assert_eq!(queue.next(open, t), None);
        let closed = queue.next(Room::default(), seconds(t, 30.0)).unwrap();
        assert_eq!(closed.title, "Shelf cleared");
        assert_eq!(queue.click(closed.id), Some(Open::ShelfBack));
        queue.push(alert(Kind::Controller, "pad"), seconds(t, 40.0));
        assert_eq!(queue.next(open, seconds(t, 40.0)), None);
        assert_eq!(queue.next(Room::default(), seconds(t, 101.0)), None);
    }

    #[test]
    fn a_click_opens_the_alert_and_a_private_session_forgets_it() {
        let t = Instant::now();
        let mut queue = Queue::default();
        let drive = alert(Kind::Drive, "stick").opening(Open::Controls);
        let id = queue.push(drive.clone(), t);
        queue.next(Room::default(), t);
        queue.push(alert(Kind::Track, "song"), t);
        queue.next(Room::default(), seconds(t, 3.5));
        assert_eq!(queue.click(id), Some(Open::Controls), "just left");

        queue.set_private(true);
        assert_eq!(queue.click(id), None);
        let id = queue.push(drive, seconds(t, 20.0));
        queue.next(Room::default(), seconds(t, 20.0));
        assert_eq!(queue.click(id), Some(Open::Controls), "on screen");
        queue.push(alert(Kind::Track, "other"), seconds(t, 24.0));
        queue.next(Room::default(), seconds(t, 24.0));
        assert_eq!(queue.click(id), None);
    }

    #[test]
    fn the_battery_is_off_until_switched_on_and_needs_no_live_alerts() {
        assert!(!Wanted::of(&serde_json::json!({})).allows(Kind::BatteryLow));
        let notch = serde_json::json!({ "alerts": false, "alertBattery": true });
        let wanted = Wanted::of(&notch);
        assert!(wanted.allows(Kind::Charging) && !wanted.allows(Kind::Drive));
    }

    #[test]
    fn update_news_waits_for_do_not_disturb_and_a_full_screen_to_end() {
        let t = Instant::now();
        let mut queue = Queue::default();
        queue.push(Alert::update_ready("9.9.9"), t);
        let full = Room {
            full_screen: true,
            ..Room::default()
        };
        assert_eq!(queue.next(full, t), None);
        let quiet = Room {
            quiet: true,
            ..Room::default()
        };
        assert_eq!(queue.next(quiet, seconds(t, 60.0)), None);
        let shown = queue.next(Room::default(), seconds(t, 300.0));
        assert_eq!(shown.map(|alert| alert.kind), Some(Kind::UpdateReady));
    }

    #[test]
    fn a_new_output_and_the_controllers_are_said() {
        let mut output = Output::default();
        assert_eq!(output.observe("Speakers (Realtek(R) Audio)"), None);
        let said = output.observe("Headphones (WH-1000XM5)").unwrap();
        assert_eq!(said.detail, "Audio output");
        assert_eq!((said.icon, said.open), ("headphones", Some(Open::Controls)));
        for (name, icon) in [
            ("LG TV (NVIDIA High Definition Audio)", "monitor"),
            ("Speakers (Realtek(R) Audio)", "speaker-hifi"),
            ("Headset (DualSense Wireless Controller)", "game-controller"),
        ] {
            assert_eq!(output.observe(name).unwrap().icon, icon, "{name}");
        }

        let mut pads = Controllers::default();
        assert_eq!(pads.observe(HashMap::new()), None);
        let name = controller_name(0x054C, 0x0CE6).unwrap().to_string();
        let said = pads
            .observe(HashMap::from([("hid#1".to_string(), name)]))
            .unwrap();
        assert_eq!(
            (said.title, said.detail),
            ("DualSense".into(), "Connected".into())
        );
        let said = pads.observe(HashMap::new()).unwrap();
        assert_eq!(said.kind, Kind::ControllerGone);
    }

    #[test]
    fn a_clicked_alert_makes_way_for_the_next_at_once() {
        let t = Instant::now();
        let mut queue = Queue::default();
        let id = queue.push(alert(Kind::Drive, "stick").opening(Open::Controls), t);
        queue.next(Room::default(), t);
        queue.push(alert(Kind::CapsOn, "caps"), seconds(t, 0.5));
        assert_eq!(queue.next(Room::default(), seconds(t, 0.5)), None);
        assert!(queue.gave(id) && !queue.gave(0x0E02 << 48) && !queue.gave(0));
        assert_eq!(queue.clicked(id), Some(Open::Controls));
        let next = queue.next(Room::default(), seconds(t, 0.6));
        assert_eq!(next.map(|alert| alert.title), Some("caps".into()));
    }

    #[test]
    fn switches() {
        let notch = serde_json::json!({ "alerts": false, "alertTracks": true });
        let off = Wanted::of(&notch);
        assert!(!off.allows(Kind::Track) && !off.allows(Kind::BatteryLow));
        assert!(off.allows(Kind::GpuHot), "its own switch");
        let on = Wanted::of(&serde_json::json!({ "alertDevices": false }));
        assert!(on.allows(Kind::Track) && !on.allows(Kind::Drive));
    }

    #[test]
    fn do_not_disturb_lets_the_temperature_and_the_keys_through() {
        let t = Instant::now();
        let quiet = Room {
            quiet: true,
            ..Room::default()
        };
        let mut queue = Queue::default();
        queue.push(alert(Kind::Playtime, "game"), t);
        queue.push(alert(Kind::MicOff, "off"), t);
        assert_eq!(queue.next(quiet, t).unwrap().title, "off");
        assert_eq!(queue.next(Room::default(), seconds(t, 2.0)), None);
        // News of an update waits like the urgent ones, but never drops over a full screen.
        let full = Room {
            full_screen: true,
            ..Room::default()
        };
        queue.push(Alert::update_ready("9.9.9"), seconds(t, 3.0));
        assert_eq!(queue.next(full, seconds(t, 3.0)), None);
        let wanted = Wanted::of(&serde_json::json!({ "alerts": false, "alertDuration": "long" }));
        assert!(wanted.allows(Kind::TextCopied) && !wanted.allows(Kind::CapsOn));
        assert_eq!(wanted.length.factor(), 1.8);
    }

    #[test]
    fn the_keys_say_only_changes() {
        let mut mute = Mute::default();
        assert_eq!(mute.observe(Some(false)), None, "as found");
        assert_eq!(mute.observe(None), None);
        assert_eq!(mute.observe(Some(true)).unwrap().title, "Microphone off");
        assert_eq!(mute.observe(Some(true)), None);
        assert_eq!(mute.observe(Some(false)).unwrap().kind, Kind::MicOn);
        let mut caps = CapsLock::default();
        assert_eq!(caps.observe(true), None);
        assert_eq!(caps.observe(false).unwrap().title, "Caps Lock off");
        assert_eq!(caps.observe(false), None);
        let mut drives = Drives::default();
        drives.there('E', "");
        assert_eq!(drives.removed('E').unwrap().title, "USB drive");
    }

    #[test]
    fn the_greeting_and_the_copied_text_say_when_and_what() {
        let at = chrono::DateTime::from_timestamp(13 * 3600 + 5 * 60, 0).unwrap();
        let greeting = Alert::unlocked(at, false);
        assert_eq!(greeting.detail, "Thu 1 Jan · 13:05");
        assert_eq!(greeting.open, Some(Open::Home));
        assert_eq!(Alert::unlocked(at, true).detail, "Thu 1 Jan · 1:05 PM");
        let copied = Alert::text_copied(&format!("one\n\n two {}", "x".repeat(100)));
        assert!(copied.detail.starts_with("one two x") && copied.detail.ends_with('…'));
        assert_eq!(copied.open, Some(Open::Clipboard));
        let unread = Alert::cannot_read_text();
        assert_eq!(
            (unread.open, unread.title.as_str()),
            (
                Some(Open::Settings("ms-settings:regionlanguage")),
                "Windows can't read text yet"
            )
        );
    }

    #[test]
    fn a_new_track_once_its_title_holds() {
        let t = Instant::now();
        let mut tracks = Tracks::default();
        assert_eq!(tracks.observe(true, "First", "A", "Spotify", t), None);
        assert_eq!(
            tracks.observe(true, "First", "A", "Spotify", seconds(t, 0.6)),
            None
        );
        assert_eq!(
            tracks.observe(true, "Sec", "", "Spotify", seconds(t, 5.0)),
            None
        );
        assert_eq!(
            tracks.observe(true, "Second", "", "Spotify", seconds(t, 5.2)),
            None
        );
        assert_eq!(tracks.due(), Some(seconds(t, 5.2) + Tracks::SETTLE));
        let said = tracks.observe(true, "Second", "", "Spotify", seconds(t, 5.8));
        assert_eq!(
            said.map(|a| (a.title, a.detail)),
            Some(("Second".into(), "Spotify".into()))
        );
        assert_eq!(
            tracks.observe(false, "Third", "", "", seconds(t, 9.0)),
            None
        );
    }

    #[test]
    fn battery_news_only_when_it_matters() {
        let mut power = Power::default();
        let mut kind = |now| power.observe(now).map(|alert| alert.kind);
        assert_eq!(kind(Some((50, false))), None);
        assert_eq!(kind(Some((50, true))), Some(Kind::Charging));
        assert_eq!(kind(Some((50, false))), Some(Kind::OnBattery));
        assert_eq!(kind(Some((21, false))), None);
        assert_eq!(kind(Some((20, false))), Some(Kind::BatteryLow));
        assert_eq!(kind(Some((19, false))), None, "once");
        assert_eq!(kind(Some((9, false))), Some(Kind::BatteryLow));
        assert_eq!(kind(None), None);
    }

    #[test]
    fn who_uses_the_microphone() {
        let discord = "C:#Users#x#AppData#Local#Discord#app-1#Discord.exe";
        let camera = "Microsoft.WindowsCamera_8wekyb3d8bbwe";
        let mut privacy = Privacy::default();
        let (dots, alerts) = privacy.observe(Some(discord), Some(camera)).unwrap();
        assert_eq!(dots.microphone.as_deref(), Some("Discord"));
        assert_eq!(dots.camera.as_deref(), Some("Camera"));
        assert_eq!(alerts.len(), 2);
        assert_eq!(privacy.observe(Some(discord), Some(camera)), None);
        let (dots, alerts) = privacy.observe(None, Some(camera)).unwrap();
        assert!(dots.microphone.is_none() && alerts.is_empty());

        let own = r"C:\Apps\Beekeeper\Beekeeper.exe";
        assert!(is_own("C:#Apps#Beekeeper#beekeeper.exe", own, false));
        assert!(!is_own("C:#x#Beekeeper Studio.exe", own, false));
        assert!(!is_own("C:#x#msedgewebview2.exe", own, false));
        assert!(is_own("C:#x#msedgewebview2.exe", own, true));

        assert!(uses("C:#App#Discord.exe", r"C:\App\discord.exe"));
        let packaged =
            r"C:\Program Files\WindowsApps\Microsoft.WindowsCamera_2026.1_x64__8wekyb3d8bbwe\x.exe";
        assert!(uses(camera, packaged) && !uses(camera, r"C:\App\discord.exe"));
    }

    #[test]
    fn a_download_is_said_when_it_has_the_mark_of_the_web() {
        let t = Instant::now();
        let mut arrivals = Arrivals::default();
        let path = |name: &str| PathBuf::from("/Downloads").join(name);
        arrivals.appeared(path("film.zip.crdownload"), None, t);
        arrivals.appeared(path("renamed.txt"), Some("old.txt"), t);
        assert!(!arrivals.waiting(), "not downloads");
        arrivals.appeared(path("film.zip"), Some("film.zip.crdownload"), t);
        assert!(arrivals.check(t, |_| Some((5 << 20, false))).is_empty());
        let done = arrivals.check(seconds(t, 1.0), |_| Some((5 << 20, true)));
        assert_eq!(done[0].title, "film.zip");
        assert_eq!(done[0].detail, "Downloaded · 5 MB");
        assert_eq!(done[0].open, Some(Open::Reveal(path("film.zip"))));
        arrivals.appeared(path("copy.txt"), None, t);
        assert!(
            arrivals
                .check(seconds(t, 30.0), |_| Some((1, false)))
                .is_empty()
        );
        assert!(!arrivals.waiting(), "given up");
    }

    #[test]
    fn a_screenshot_is_a_copied_picture_with_its_file() {
        let t = Instant::now();
        let mut shots = Screenshots::default();
        shots.copied(t);
        assert_eq!(shots.due(), None, "a picture from a page");
        let temp = PathBuf::from("/Temp/Snips/a.png");
        let saved = PathBuf::from("/Pictures/Screenshots/a.png");
        shots.appeared(temp, false, seconds(t, 10.0));
        assert_eq!(shots.take(seconds(t, 11.0)), None, "the copy was long ago");
        shots.copied(seconds(t, 10.1));
        shots.appeared(saved.clone(), true, seconds(t, 10.3));
        let said = shots.take(seconds(t, 10.3)).unwrap();
        assert_eq!(said.open, Some(Open::Picture(saved)));
        shots.copied(seconds(t, 20.0));
        shots.appeared(PathBuf::from("/Temp/Snips/b.png"), false, seconds(t, 20.0));
        assert_eq!(
            shots.take(seconds(t, 20.5)),
            None,
            "the saved one may follow"
        );
        assert_eq!(
            shots.take(seconds(t, 20.8)).unwrap().detail,
            "On the clipboard · click to save"
        );
    }
}
