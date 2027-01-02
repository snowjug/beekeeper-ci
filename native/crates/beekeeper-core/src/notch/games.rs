//! What the notch does while a program fills the screen, and what it says when a game ends or the PC runs hot. The
//! platform tells what is in front; `FullScreen` says when the glass goes away and when it comes back.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::time::{Duration, Instant};

use serde_json::Value;

use super::alerts::{Alert, Kind, Length, Open, capitalized};

/// Games mode's settings (`settings["notch"]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub hide_in_fullscreen: bool,
    pub call_from_edge: bool,
    pub playtime: bool,
    /// Degrees Celsius; 0 is off.
    pub gpu_alarm: u8,
    pub cpu_alarm: u8,
    /// How long its alerts stay.
    pub length: Length,
    /// Temperatures are said in Fahrenheit (`general.units`).
    pub fahrenheit: bool,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            hide_in_fullscreen: true,
            call_from_edge: true,
            playtime: true,
            gpu_alarm: 85,
            cpu_alarm: 90,
            length: Length::Normal,
            fahrenheit: false,
        }
    }
}

impl Rules {
    pub fn of(notch: &Value) -> Rules {
        let usual = Rules::default();
        let on = |key: &str, usual: bool| notch[key].as_bool().unwrap_or(usual);
        let degrees = |key: &str, usual: u8| {
            notch[key]
                .as_u64()
                .map_or(usual, |degrees| degrees.min(110) as u8)
        };
        Rules {
            hide_in_fullscreen: on("hideInFullscreen", usual.hide_in_fullscreen),
            call_from_edge: on("callFromEdge", usual.call_from_edge),
            playtime: on("playtime", usual.playtime),
            gpu_alarm: degrees("gpuAlarm", usual.gpu_alarm),
            cpu_alarm: degrees("cpuAlarm", usual.cpu_alarm),
            length: Length::of(notch),
            fahrenheit: false,
        }
    }

    /// `of` the notch's settings, with the units of the general ones.
    pub fn of_settings(settings: &Value) -> Rules {
        Rules {
            fahrenheit: settings["general"]["units"] == "imperial",
            ..Rules::of(&settings["notch"])
        }
    }
}

/// A temperature as it is said, from Celsius.
fn degrees(celsius: f32, fahrenheit: bool) -> f32 {
    if fahrenheit {
        celsius * 9.0 / 5.0 + 32.0
    } else {
        celsius
    }
}

/// What is in front, as the platform sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scene {
    /// A program fills the notch's screen and has the front.
    pub full: bool,
    /// Start, the taskbar or the like are in front of a program that still fills it.
    pub passing: bool,
    /// Beekeeper has the front, over a program that still fills it.
    pub ours: bool,
    /// What fills the screen is a game.
    pub game: bool,
}

/// What the app does with the glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Away: only the alerts that matter drop (`alerts::Room::full_screen`), and over a game they let clicks pass.
    /// `give_keys_back`: the notch had taken them from it (the platform gives them back).
    Hide { game: bool, give_keys_back: bool },
    /// As usual again.
    Show,
    /// Back over what fills the screen. `take_keys`: from a game that holds the pointer, so that the notch can be used.
    Bring { take_keys: bool },
}

/// How long the pointer pushes against the top before the notch comes.
const DWELL: Duration = Duration::from_millis(500);
/// How long a called notch stays once nobody uses it, and how long it waits to be used at first.
const IDLE: Duration = Duration::from_millis(720);
const GRACE: Duration = Duration::from_millis(1500);

/// The glass's place while something fills the screen. It is away; the shortcut, Start (the Windows key) or, over a
/// video, the top centre bring it back until it is no longer used.
#[derive(Debug, Default)]
pub struct FullScreen {
    rules: Rules,
    scene: Scene,
    /// Away, and whether from a game: what the app was told last.
    hidden: Option<bool>,
    called: Option<Called>,
    over: bool,
    busy: bool,
    /// Since when the pointer pushes against the top.
    pushing: Option<Instant>,
    /// It was sent away: the pointer must leave the top before that calls it again.
    spent: bool,
}

#[derive(Debug)]
struct Called {
    took_keys: bool,
    had_keys: bool,
    idle_since: Option<Instant>,
}

impl FullScreen {
    pub fn new(rules: Rules) -> FullScreen {
        FullScreen {
            rules,
            ..FullScreen::default()
        }
    }

    pub fn set_rules(&mut self, rules: Rules) -> Option<Order> {
        self.rules = rules;
        if !rules.hide_in_fullscreen {
            self.called = None;
        }
        self.settle()
    }

    pub fn scene(&mut self, scene: Scene) -> Option<Order> {
        self.scene = scene;
        if let Some(called) = &mut self.called {
            if scene.ours {
                called.had_keys = true;
            } else if called.had_keys && scene.full {
                // The keys went back to what fills the screen: done with it.
                return self.dismiss();
            } else if !scene.full && (called.had_keys || !(called.took_keys && scene.passing)) {
                self.called = None;
            }
        }
        self.settle()
    }

    /// Whether the pointer is on the notch's place.
    pub fn pointer(&mut self, over: bool, now: Instant) -> Option<Order> {
        self.over = over;
        if over && self.scene.passing && self.called.is_none() && self.rules.hide_in_fullscreen {
            // Start is open over what fills the screen: the notch takes the keys, so that a click does not give the
            // pointer back to a game.
            return Some(self.bring(true, now));
        }
        self.rest(now);
        None
    }

    /// The panel is open, or the voice listens or answers: while away, that brings it back, and it stays.
    pub fn busy(&mut self, busy: bool, now: Instant) -> Option<Order> {
        self.busy = busy;
        if busy && self.hidden.is_some() {
            return Some(self.bring(false, now));
        }
        self.rest(now);
        None
    }

    /// The pointer pushes against the top centre (no button held, the cursor shown), or no longer does.
    pub fn push(&mut self, pushing: bool, now: Instant) {
        if !pushing {
            (self.pushing, self.spent) = (None, false);
        } else if self.wants_push() && !self.spent {
            self.pushing.get_or_insert(now);
        }
    }

    /// The Windows key is held and the pointer reaches the notch.
    pub fn windows_key(&mut self, now: Instant) -> Option<Order> {
        self.hidden?;
        Some(self.bring(false, now))
    }

    /// The shortcut: brings it back over a full screen. Closing the panel sends it away (the glass), as does leaving
    /// it unused. None while nothing fills the screen or once called.
    pub fn call(&mut self, pointer_captured: bool, now: Instant) -> Option<Order> {
        if self.called.is_some() {
            return None;
        }
        self.hidden?;
        Some(self.bring(pointer_captured, now))
    }

    /// Closed on purpose (Esc): a called notch goes back.
    pub fn dismiss(&mut self) -> Option<Order> {
        let called = self.called.take()?;
        (self.pushing, self.spent, self.over, self.busy) = (None, true, false, false);
        let filled = self.scene.full || self.scene.ours;
        self.hidden = (self.rules.hide_in_fullscreen && filled).then_some(self.scene.game);
        let game = self.hidden?;
        Some(Order::Hide {
            game,
            give_keys_back: called.took_keys,
        })
    }

    /// When `tick` has something to do.
    pub fn due(&self) -> Option<Instant> {
        let push = self.pushing.map(|since| since + DWELL);
        let idle = self.called.as_ref().and_then(|called| called.idle_since);
        push.into_iter().chain(idle.map(|since| since + IDLE)).min()
    }

    pub fn tick(&mut self, now: Instant) -> Option<Order> {
        if self.pushing.is_some_and(|since| now >= since + DWELL) {
            self.spent = true;
            return Some(self.bring(false, now));
        }
        let idle = self.called.as_ref().and_then(|called| called.idle_since);
        if idle.is_some_and(|since| now >= since + IDLE) {
            return self.dismiss();
        }
        None
    }

    /// Whether the pointer's place matters now, so that the platform looks at it often.
    pub fn watches_pointer(&self) -> bool {
        self.called.is_some() || self.scene.passing && self.rules.hide_in_fullscreen
    }

    /// Whether the top centre calls it now: over a video, never over a game.
    pub fn wants_push(&self) -> bool {
        self.rules.call_from_edge && self.hidden == Some(false)
    }

    fn bring(&mut self, take_keys: bool, now: Instant) -> Order {
        let idle_since = (!(self.over || self.busy)).then(|| now + (GRACE - IDLE));
        self.called = Some(Called {
            took_keys: take_keys,
            had_keys: false,
            idle_since,
        });
        (self.hidden, self.pushing) = (None, None);
        Order::Bring { take_keys }
    }

    fn rest(&mut self, now: Instant) {
        let used = self.over || self.busy;
        if let Some(called) = &mut self.called {
            called.idle_since = if used {
                None
            } else {
                called.idle_since.or(Some(now))
            };
        }
    }

    fn settle(&mut self) -> Option<Order> {
        let away = self.rules.hide_in_fullscreen && self.scene.full && self.called.is_none();
        let hidden = away.then_some(self.scene.game);
        if hidden == self.hidden {
            return None;
        }
        self.hidden = hidden;
        if hidden != Some(false) {
            self.pushing = None;
        }
        Some(match hidden {
            Some(game) => Order::Hide {
                game,
                give_keys_back: false,
            },
            None => Order::Show,
        })
    }
}

/// Whether the program at `path` is a game: one that Windows' Game Bar knows (`known`, its exe paths) or one of Steam's
/// library, but not Wallpaper Engine. A video player or a browser is not.
pub fn is_game(path: &str, known: &[String]) -> bool {
    let path = path.to_lowercase();
    if path.contains("\\wallpaper_engine\\") {
        return false;
    }
    path.contains("\\steamapps\\common\\") || known.iter().any(|game| game.to_lowercase() == path)
}

/// The name to call a game by: Steam's folder, else the file's product name, else the file's own.
pub fn game_name(path: &str, product: Option<&str>) -> String {
    let parts: Vec<&str> = path.split('\\').collect();
    let steam = parts.windows(4).find(|part| {
        part[0].eq_ignore_ascii_case("steamapps") && part[1].eq_ignore_ascii_case("common")
    });
    if let Some(part) = steam {
        return part[2].to_string();
    }
    let good = |name: &&str| {
        let lower = name.to_lowercase();
        !name.is_empty()
            && name.chars().count() <= 40
            && !["unreal", "bootstrap", "unity", "microsoft"]
                .iter()
                .any(|engine| lower.contains(engine))
    };
    if let Some(product) = product.map(str::trim).filter(good) {
        return product.to_string();
    }
    let file = path.rsplit('\\').next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let stem = stem.split("-Win64").next().unwrap_or(stem);
    let name = capitalized(stem.trim_end_matches("Client"));
    if name.is_empty() { "Game".into() } else { name }
}

/// A game that runs: how long, and how hot the PC got, for what is said when it ends.
#[derive(Debug)]
pub struct Playtime {
    name: String,
    since: Instant,
    least: Duration,
    gpu: f32,
    cpu: f32,
}

impl Playtime {
    /// Shorter, it was only a start.
    pub const LEAST: Duration = Duration::from_secs(180);

    pub fn new(name: String, now: Instant) -> Playtime {
        Playtime {
            name,
            since: now,
            least: Self::LEAST,
            gpu: 0.0,
            cpu: 0.0,
        }
    }

    /// Counts a game from `least` on instead.
    pub fn at_least(mut self, least: Duration) -> Playtime {
        self.least = least;
        self
    }

    pub fn sample(&mut self, gpu: Option<f32>, cpu: Option<f32>) {
        self.gpu = self.gpu.max(gpu.unwrap_or(0.0));
        self.cpu = self.cpu.max(cpu.unwrap_or(0.0));
    }

    pub fn end(self, now: Instant) -> Option<Alert> {
        self.end_with(now, false)
    }

    /// `end`, with the temperatures in the units asked for.
    pub fn end_with(self, now: Instant, fahrenheit: bool) -> Option<Alert> {
        let played = now.duration_since(self.since);
        if played < self.least {
            return None;
        }
        let said = |most: f32| {
            if most > 0.0 {
                degrees(most, fahrenheit)
            } else {
                0.0
            }
        };
        let detail = summary(played, said(self.gpu), said(self.cpu));
        let alert = Alert::new(Kind::Playtime, "game-controller", self.name, detail);
        Some(alert.opening(Open::System))
    }
}

/// "1 h 24 min · GPU max 71° · CPU max 82°".
fn summary(played: Duration, gpu: f32, cpu: f32) -> String {
    let mut parts = vec![match played.as_secs() {
        seconds @ ..=59 => format!("{seconds} s"),
        seconds @ ..=3599 => format!("{} min", seconds / 60),
        seconds => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }];
    for (name, most) in [("GPU", gpu), ("CPU", cpu)] {
        if most > 0.0 {
            parts.push(format!("{name} max {most:.0}°"));
        }
    }
    parts.join(" · ")
}

/// Warns once a temperature stays at or above its limit, then again only once it has cooled and five minutes passed.
#[derive(Debug, Default)]
struct Alarm {
    hot: u8,
    sampled: Option<Instant>,
    fired: Option<Instant>,
    cooled: bool,
}

impl Alarm {
    fn sample(&mut self, temp: f32, limit: u8, now: Instant) -> bool {
        if limit == 0 || temp <= 0.0 {
            self.hot = 0;
            return false;
        }
        // Three readings a second or more apart, however often it is asked.
        if self
            .sampled
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(1))
        {
            return false;
        }
        self.sampled = Some(now);
        let limit = f32::from(limit);
        if temp < limit - 6.0 {
            self.cooled = true;
        }
        self.hot = if temp >= limit {
            (self.hot + 1).min(3)
        } else {
            0
        };
        let ready = self
            .fired
            .is_none_or(|at| self.cooled && now.duration_since(at) >= Duration::from_secs(300));
        if self.hot < 3 || !ready {
            return false;
        }
        (self.fired, self.cooled) = (Some(now), false);
        true
    }
}

/// The temperature alarms of the GPU and the CPU.
#[derive(Debug, Default)]
pub struct Heat {
    gpu: Alarm,
    cpu: Alarm,
}

impl Heat {
    /// Temperatures in Celsius, as `panel::Sensors` has them; None where it cannot be read.
    pub fn sample(
        &mut self,
        rules: &Rules,
        gpu: Option<f32>,
        cpu: Option<f32>,
        now: Instant,
    ) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for (kind, name, alarm, temp, limit) in [
            (Kind::GpuHot, "GPU", &mut self.gpu, gpu, rules.gpu_alarm),
            (Kind::CpuHot, "CPU", &mut self.cpu, cpu, rules.cpu_alarm),
        ] {
            let temp = temp.unwrap_or(0.0);
            if alarm.sample(temp, limit, now) {
                let title = format!("{name} at {:.0}°", degrees(temp, rules.fahrenheit));
                let limit = degrees(f32::from(limit), rules.fahrenheit);
                let detail = format!("Above your limit of {limit:.0}°");
                let mut alert = Alert::new(kind, "thermometer-hot", title, detail);
                alert.seconds *= rules.length.factor();
                alerts.push(alert.opening(Open::System));
            }
        }
        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    const VIDEO: Scene = Scene {
        full: true,
        passing: false,
        ours: false,
        game: false,
    };
    const GAME: Scene = Scene {
        game: true,
        ..VIDEO
    };
    const HIDE_GAME: Order = Order::Hide {
        game: true,
        give_keys_back: false,
    };

    #[test]
    fn games_and_their_names() {
        let known = [r"d:\games\call of duty\_retail_\cod.exe".to_string()];
        assert!(is_game(r"D:\Games\Call of Duty\_retail_\cod.exe", &known));
        let steam = r"D:\SteamLibrary\steamapps\common\ELDEN RING\Game\eldenring.exe";
        assert!(is_game(steam, &[]));
        let wallpaper = r"C:\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe";
        assert!(!is_game(wallpaper, &[]));
        assert!(!is_game(r"C:\Program Files\VLC\vlc.exe", &known));

        assert_eq!(game_name(steam, Some("Elden")), "ELDEN RING");
        let fortnite = r"Z:\x\FortniteClient-Win64-Shipping.exe";
        assert_eq!(
            game_name(fortnite, Some("BootstrapPackagedGame")),
            "Fortnite"
        );
        assert_eq!(
            game_name(r"C:\x\cod.exe", Some("Call of Duty")),
            "Call of Duty"
        );
    }

    #[test]
    fn a_game_says_how_it_went() {
        let t = Instant::now();
        let mut played = Playtime::new("Game".into(), t);
        played.sample(Some(71.2), None);
        played.sample(Some(60.0), Some(82.0));
        let said = played.end(ms(t, 5_040_000)).unwrap();
        assert_eq!(said.detail, "1 h 24 min · GPU max 71° · CPU max 82°");
        assert!(
            Playtime::new("Game".into(), t)
                .end(ms(t, 100_000))
                .is_none()
        );
    }

    #[test]
    fn an_alarm_rings_once() {
        let t = Instant::now();
        let rules = Rules::default();
        let mut heat = Heat::default();
        let mut hot = |s: u64, temp: f32| {
            let alerts = heat.sample(&rules, Some(temp), None, ms(t, s * 1000));
            !alerts.is_empty()
        };
        assert!(!hot(0, 90.0) && !hot(1, 80.0) && !hot(2, 90.0) && !hot(3, 90.0));
        assert!(hot(4, 91.0));
        assert!((5..900).all(|s| !hot(s, 92.0)), "stays hot: once is enough");
        hot(901, 60.0);
        assert!(!hot(902, 90.0) && !hot(903, 90.0) && hot(904, 90.0));
        let off = Rules {
            gpu_alarm: 0,
            ..rules
        };
        let mut heat = Heat::default();
        assert!((0..9).all(|s| {
            heat.sample(&off, Some(99.0), None, ms(t, s * 1000))
                .is_empty()
        }));
    }

    #[test]
    fn temperatures_are_said_in_the_units_of_the_settings() {
        let settings = serde_json::json!({
            "general": { "units": "imperial" },
            "notch": { "alertDuration": "short" },
        });
        let rules = Rules::of_settings(&settings);
        assert!(rules.fahrenheit);
        let t = Instant::now();
        let mut heat = Heat::default();
        let hot = (0..3).flat_map(|s| heat.sample(&rules, Some(90.0), None, ms(t, s * 1000)));
        let hot: Vec<Alert> = hot.collect();
        assert_eq!(hot[0].title, "GPU at 194°");
        assert_eq!(hot[0].detail, "Above your limit of 185°");
        assert!((hot[0].seconds - 8.0 * 0.65).abs() < 1e-3);
        let mut played = Playtime::new("Game".into(), t);
        played.sample(Some(70.0), None);
        let said = played.end_with(ms(t, 600_000), true).unwrap();
        assert_eq!(said.detail, "10 min · GPU max 158°");
    }

    #[test]
    fn over_a_video_the_top_calls_it_and_it_leaves_when_done() {
        let t = Instant::now();
        let mut screen = FullScreen::new(Rules::default());
        let hide = Order::Hide {
            game: false,
            give_keys_back: false,
        };
        assert_eq!(screen.scene(VIDEO), Some(hide));
        screen.push(true, t);
        assert_eq!(screen.tick(ms(t, 400)), None);
        let bring = Order::Bring { take_keys: false };
        assert_eq!(screen.tick(ms(t, 500)), Some(bring));
        screen.pointer(true, ms(t, 600));
        assert_eq!(screen.tick(ms(t, 5000)), None, "in use");
        screen.pointer(false, ms(t, 5000));
        assert_eq!(screen.tick(ms(t, 5720)), Some(hide));
        screen.push(true, ms(t, 5800));
        assert_eq!(screen.due(), None, "the pointer must leave the top first");
    }

    #[test]
    fn a_game_keeps_the_top_but_not_the_shortcut() {
        let t = Instant::now();
        let mut screen = FullScreen::new(Rules::default());
        assert_eq!(screen.scene(GAME), Some(HIDE_GAME));
        screen.push(true, t);
        assert_eq!(screen.due(), None);
        let bring = Order::Bring { take_keys: true };
        assert_eq!(screen.call(true, t), Some(bring));
        assert_eq!(screen.call(true, t), None, "again, it stays");
        assert_eq!(screen.busy(true, t), None);
        let ours = Scene {
            full: false,
            ours: true,
            ..GAME
        };
        assert_eq!(screen.scene(ours), None);
        assert_eq!(screen.busy(false, ms(t, 3000)), None);
        let back = Order::Hide {
            game: true,
            give_keys_back: true,
        };
        assert_eq!(screen.tick(ms(t, 3720)), Some(back));
        assert_eq!(screen.scene(GAME), None, "already away");
        // The voice brings it back without taking the keys.
        let bring = Order::Bring { take_keys: false };
        assert_eq!(screen.busy(true, ms(t, 9000)), Some(bring));
    }

    #[test]
    fn the_windows_key_calls_it_even_over_a_game() {
        let mut screen = FullScreen::new(Rules::default());
        screen.scene(GAME);
        let bring = Order::Bring { take_keys: false };
        assert_eq!(screen.windows_key(Instant::now()), Some(bring));
        assert_eq!(screen.windows_key(Instant::now()), None, "out already");
    }

    #[test]
    fn with_start_open_over_a_game_the_pointer_keeps_it() {
        let t = Instant::now();
        let mut screen = FullScreen::new(Rules::default());
        screen.scene(GAME);
        let start = Scene {
            full: false,
            passing: true,
            ..GAME
        };
        assert_eq!(screen.scene(start), Some(Order::Show));
        let bring = Order::Bring { take_keys: true };
        assert_eq!(screen.pointer(true, t), Some(bring));
        screen.scene(Scene {
            full: false,
            ours: true,
            ..GAME
        });
        // A click back into the game sends it away.
        let back = Order::Hide {
            game: true,
            give_keys_back: true,
        };
        assert_eq!(screen.scene(GAME), Some(back));
    }
}
