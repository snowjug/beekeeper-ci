//! Pictures of the looks of the rows under "## tools:" in `native/NOTCH-PARITY.md` that no other scene shows. A child of
//! `banco`, which draws these with its own: the closed glass goes into its `pill` and `bubbles` sheets, the open panel,
//! at half size, into `notch-tools-*.png`.

use beekeeper_core::panel::cards::{self, History, Weather, WeatherNow};
use beekeeper_core::panel::limits;

use super::*;
use crate::animation::{Rullo, Spring, TransientHudKind};
use crate::eventi::Scarico;

/// Panel pictures on one sheet, so that each stays under CI's 2 MB.
const PER_SHEET: usize = 10;

const SUN: WeatherNow = WeatherNow {
    temp_c: 31.0,
    low_c: 24.0,
    high_c: 34.0,
    code: 0,
    is_day: true,
    stale: false,
};

pub(super) fn scenes() -> Vec<Scene> {
    let mut all = pills();
    all.extend(beside());
    all.extend(pages());
    all
}

/// The names of these scenes that `banco`'s sheet `sheet` takes.
pub(super) fn cells(sheet: &str) -> Vec<&'static str> {
    let scenes = match sheet {
        "pill" => pills(),
        "bubbles" => beside(),
        _ => return Vec::new(),
    };
    scenes.iter().map(|s| s.name).collect()
}

pub(super) fn save_pages(dir: &Path, shots: &HashMap<&'static str, Vec<u8>>, width: usize) {
    let cells: Vec<Vec<u8>> = pages()
        .iter()
        .map(|s| halve(&crop(&shots[s.name], width, 510), CROP))
        .collect();
    for (i, sheet) in cells.chunks(PER_SHEET).enumerate() {
        let (picture, size) = grid(sheet, CROP / 2, 255);
        save(dir, &format!("tools-{}", i + 1), &picture, size);
    }
}

// ── Made-up data ─────────────────────────────────────────────────────────────

/// The cards of `picks` as the app builds them, with a graph behind.
fn cards_for(picks: &[Pick], sensors: &panel::Sensors, weather: Weather) -> Vec<Card> {
    let mut history = History::default();
    let mut sample = sensors.clone();
    for i in 0..History::SAMPLES {
        let wave = 1.0 + 0.5 * (i as f32 * 0.45).sin();
        sample.cpu_load = sensors.cpu_load * wave;
        if let (Some(gpu), Some(base)) = (&mut sample.gpu, &sensors.gpu) {
            (gpu.load, gpu.watts) = (base.load * wave, base.watts * wave);
        }
        sample.net_down = (sensors.net_down as f32 * wave) as u64;
        history.push(&sample);
    }
    cards::cards(picks, sensors, &history, weather, Default::default(), false)
}

/// The pill of `picks`, as the app formats it.
fn set_pill(
    d: &mut AppData,
    picks: &[Pick],
    sensors: &panel::Sensors,
    weather: Weather,
    agents: &[limits::AgentUsage],
) {
    let mut s = snapshot();
    s.pill = panel::pill::pill(picks, sensors, weather, agents, Default::default(), false);
    feed::panel(d, s);
}

/// An agent that the AI pick shows, by what is left.
fn limit(name: &str, used: f32) -> limits::AgentUsage {
    let window = |label: &str, used: f32| limits::UsageWindow {
        label: label.into(),
        fill: 1.0 - used,
        used,
        number: format!("{:.0}%", (1.0 - used) * 100.0),
        resets: String::new(),
    };
    limits::AgentUsage {
        name: name.into(),
        group: String::new(),
        key: name.into(),
        shown: true,
        left: true,
        windows: vec![window("5 hours", used), window("Week", used * 0.5)],
        counting: 0,
    }
}

fn downloads(d: &mut AppData, files: &[(&str, u64)]) {
    d.scarichi = files
        .iter()
        .map(|&(name, bytes)| Scarico {
            nome: name.into(),
            percorso: name.into(),
            byte: bytes,
            al_secondo: (3u64 << 20) as f32,
        })
        .collect();
}

fn timer(d: &mut AppData, running: bool, remaining: u32, total: u32) {
    (d.timer.running, d.timer.remaining_secs, d.timer.total_secs) = (running, remaining, total);
}

fn typed(m: &mut MotionState, text: &str, no: bool) {
    m.scrive = Some(Scrive {
        testo: text.into(),
        no,
        citta: false,
    });
}

/// A full PC with a second disk and no weather city saved.
fn full_pc(d: &mut AppData) {
    let mut s = snapshot();
    if let Some(system) = &mut s.system {
        system.sensors.ram_used = gib(30.6);
        system.sensors.net_down = 19_000_000;
        system.disks.push(panel::Disk {
            name: "D:".into(),
            free: gib(1204.0),
            total: gib(2000.0),
        });
    }
    s.forecast = None;
    s.cards.retain(|c| c.pick != Pick::Weather);
    s.no_city = true;
    feed::panel(d, s);
}

/// Waits for a moment when the System page shows disk `which` of two; they take turns every four seconds.
fn turn_of(which: i64) {
    while crate::t3::adesso() / 4 % 2 != which || crate::t3::adesso() % 4 > 1 {
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ── Scenes ───────────────────────────────────────────────────────────────────

/// The closed pill with other picks.
fn pills() -> Vec<Scene> {
    vec![
        // T3, T4, T5
        pill("t-pill-hot", |d, _| {
            let mut s = sensors();
            if let Some(gpu) = &mut s.gpu {
                (gpu.temp_c, gpu.load) = (84.0, 0.95);
            }
            (s.cpu_temp_c, s.ram_used) = (Some(78.0), gib(29.6));
            let picks = [Pick::GpuTemp, Pick::GpuLoad, Pick::CpuTemp, Pick::Ram];
            set_pill(d, &picks, &s, Weather::NoCity, &[]);
        }),
        // T8 (sun), T15 (low)
        pill("t-pill-battery-low", |d, _| {
            let mut s = sensors();
            s.battery = Some((15, false));
            let picks = [Pick::Weather, Pick::Battery, Pick::Vram, Pick::GpuWatts];
            set_pill(d, &picks, &s, Weather::Known(&SUN), &[]);
        }),
        // T15 (charging)
        pill("t-pill-charging", |d, _| {
            let mut s = sensors();
            s.battery = Some((64, true));
            let picks = [Pick::Battery, Pick::CpuLoad, Pick::Network];
            set_pill(d, &picks, &s, Weather::NoCity, &[]);
        }),
        // T8 (no city: RAM), T10, T11
        pill("t-pill-no-sensors", |d, _| {
            let mut s = sensors();
            (s.gpu, s.cpu_temp_c) = (None, None);
            let picks = [Pick::CpuTemp, Pick::GpuTemp, Pick::Weather, Pick::Battery];
            set_pill(d, &picks, &s, Weather::NoCity, &[]);
        }),
        // T13, T14 (named with two)
        pill("t-pill-agents", |d, _| {
            let picks = [Pick::CpuTemp, Pick::AiUsage];
            let agents = [limit("Claude", 0.85), limit("Codex", 0.30)];
            set_pill(d, &picks, &sensors(), Weather::NoCity, &agents);
        }),
        // T12: too wide, the last picks give way to the agents
        pill("t-pill-too-wide", |d, _| {
            let picks = [Pick::GpuTemp, Pick::CpuTemp, Pick::Network, Pick::AiUsage];
            let agents = [
                limit("Claude", 0.44),
                limit("Codex", 0.12),
                limit("Gemini", 0.04),
            ];
            set_pill(d, &picks, &sensors(), Weather::NoCity, &agents);
        }),
        // T16 with "My picks"
        pill("t-pill-my-picks", |d, _| {
            music(d, false);
            d.config.musica_davanti = false;
        }),
        // T17: the microphone and the camera in use
        pill("t-pill-privacy", |d, _| {
            d.in_uso = [Some("Discord".into()), Some("Camera".into())];
        }),
    ]
}

/// The closed glass's bars, toasts and bubbles.
fn beside() -> Vec<Scene> {
    vec![
        // T66
        pill("t-hud-volume", |_, m| {
            m.trigger_hud(TransientHudKind::Volume, 30.0);
        }),
        // T67
        pill("t-hud-brightness", |_, m| {
            m.trigger_hud(TransientHudKind::Brightness, 30.0);
        }),
        // T68
        pill("t-toast", |d, m| {
            d.action_toast = "Output: Odyssey G5".into();
            m.trigger_hud(TransientHudKind::Toast, 30.0);
        }),
        // T116
        pill("t-timer-done", |_, m| {
            m.trigger_hud(TransientHudKind::TimerDone, 30.0);
        }),
        pill("t-timer-done-label", |d, m| {
            d.timer.etichetta = "pizza".into();
            m.trigger_hud(TransientHudKind::TimerDone, 30.0);
        }),
        // T117: "2h" past 99 minutes, and what the pointer shows
        pill("t-bubble-timer", |d, _| timer(d, true, 7200, 9000)),
        pill("t-bubble-timer-hover", |d, _| {
            timer(d, true, 754, 900);
            d.timer.etichetta = "pizza".into();
        })
        .hover(HitId::Bolla),
        // T119, T120
        pill("t-bubble-downloads", |d, _| {
            downloads(d, &[("film.mkv", 420 << 20), ("setup.exe", 12 << 20)]);
        }),
        pill("t-bubble-download-hover", |d, _| {
            downloads(d, &[("film.mkv", 420 << 20)]);
        })
        .hover(HitId::Bolla),
        pill("t-bubble-downloads-hover", |d, _| {
            downloads(d, &[("film.mkv", 420 << 20), ("setup.exe", 12 << 20)]);
        })
        .hover(HitId::Bolla),
    ]
}

/// The pages of the open panel.
fn pages() -> Vec<Scene> {
    let mut all = home();
    all.extend(controls());
    all.extend(media_and_system());
    all.extend(timers_and_agents());
    all
}

fn home() -> Vec<Scene> {
    vec![
        // T38
        page("t-home-no-picks", ActiveTab::Casa, |d, _| d.picks.clear()),
        // T24, T26, T28, T29, T30
        page("t-home-pc", ActiveTab::Casa, |d, _| {
            let mut s = sensors();
            s.cpu_temp_c = None;
            let picks = [Pick::CpuTemp, Pick::Ram, Pick::GpuWatts, Pick::Network];
            d.picks = cards_for(&picks, &s, Weather::NoCity);
        }),
        // T29, T32 ("Choose a city"), T33, T36 (on battery)
        page("t-home-no-city", ActiveTab::Casa, |d, _| {
            let mut s = sensors();
            s.battery = Some((15, false));
            let picks = [Pick::Weather, Pick::Vram, Pick::Date, Pick::Battery];
            d.picks = cards_for(&picks, &s, Weather::NoCity);
        }),
        // T27, T32 ("No weather"), T36 (charging)
        page("t-home-no-weather", ActiveTab::Casa, |d, _| {
            let mut s = sensors();
            s.battery = Some((64, true));
            let picks = [Pick::GpuTemp, Pick::Weather, Pick::Battery];
            d.picks = cards_for(&picks, &s, Weather::Unknown);
        }),
        // T34
        page("t-home-agent", ActiveTab::Casa, |d, _| {
            usage(d, &[("Claude", "", 44.0, 57.0)]);
            d.config.in_vista = vec![Voce::Cpu, Voce::Agente];
            d.picks = cards_for(&[Pick::CpuTemp], &sensors(), Weather::NoCity);
        }),
        // T35
        page("t-home-agents", ActiveTab::Casa, |d, _| {
            let limits = [
                ("Claude", "", 44.0, 57.0),
                ("Codex", "", 12.0, 30.0),
                ("Antigravity", "Gemini", 4.0, 1.0),
            ];
            usage(d, &limits);
            d.config.in_vista = vec![Voce::Gpu, Voce::Agente];
            d.picks = cards_for(&[Pick::GpuTemp], &sensors(), Weather::NoCity);
        }),
        // T39 with its lyric
        page("t-home-lyric", ActiveTab::Casa, |d, _| music(d, true)),
        // T26: a card that opens something lifts under the pointer
        page("t-home-hover", ActiveTab::Casa, |d, _| {
            let picks = [Pick::GpuTemp, Pick::CpuTemp, Pick::Ram];
            d.picks = cards_for(&picks, &sensors(), Weather::NoCity);
        })
        .hover(HitId::Casa0),
    ]
}

fn controls() -> Vec<Scene> {
    vec![
        // T42, T44 (muted), T59, T60, T61, T62: everything on
        page("t-controls-on", ActiveTab::ControlCenter, |d, _| {
            d.audio.muted = true;
            d.in_uso[0] = Some("Discord".into());
            d.notturna = Some(true);
            (d.silenzio, d.sveglio) = (true, true);
        }),
        // T48, T59 ("Off"), T60 ("Open")
        page("t-controls-mic-off", ActiveTab::ControlCenter, |d, _| {
            d.mic.muted = true;
            d.notturna = None;
        }),
        // T49
        page("t-controls-brightness", ActiveTab::ControlCenter, |d, _| {
            d.config.luminosita = true;
            d.brightness.level = 0.3;
        }),
        // T50
        page(
            "t-controls-brightness-none",
            ActiveTab::ControlCenter,
            |d, _| {
                d.config.luminosita = true;
                d.brightness.available = false;
            },
        ),
        // T43: every toggle halfway: the moon turns in, the bell wiggles, the eye dips, the mic pops, the snip is held
        page("t-controls-switching", ActiveTab::ControlCenter, |d, _| {
            d.notturna = Some(true);
            (d.silenzio, d.sveglio) = (true, true);
        })
        .each(|m| {
            for switch in &mut m.interruttori {
                switch.pos = 0.5;
            }
            m.mic_on.pos = 0.5;
            m.press[HitId::ActSnip as usize] = 1.0;
        }),
        // T54, T55, T56 (empty)
        page("t-mixer-no-apps", ActiveTab::ControlCenter, |d, _| {
            d.audio.sessions.clear();
        })
        .mixer(),
    ]
}

fn media_and_system() -> Vec<Scene> {
    vec![
        // T73, T76 (paused), T79
        page("t-media-paused-no-art", ActiveTab::Media, |d, _| {
            let mut s = snapshot();
            let mut media = song(false);
            (media.art, media.playing, media.position_secs) = (None, false, 74.0);
            s.media = Some(media);
            feed::panel(d, s);
        }),
        // T77
        page("t-media-nothing", ActiveTab::Media, |_, _| {}),
        // T87, T88, T89, T91 ("Choose a city")
        page("t-system-full", ActiveTab::Monitor, |d, _| {
            full_pc(d);
            turn_of(0);
        }),
        page("t-system-other-disk", ActiveTab::Monitor, |d, _| {
            full_pc(d);
            turn_of(1);
        }),
        // T18, T91 ("No weather")
        page("t-system-no-nvidia", ActiveTab::Monitor, |d, _| {
            let mut no_card = sensors();
            (no_card.gpu, no_card.cpu_temp_c) = (None, None);
            let mut s = snapshot();
            s.heat = Some(cards::heat(&no_card, false));
            if let Some(system) = &mut s.system {
                system.sensors = no_card;
                system.programs.clear();
            }
            s.forecast = None;
            s.cards.retain(|c| c.pick != Pick::Weather);
            feed::panel(d, s);
        }),
        // T93, T94, T95, T98, T133 (no icon)
        page("t-programs-ram", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, false);
            m.per_ram = Spring::new(1.0, 0.0, 0.0);
            let mut no_icon = program("msedgewebview2", 3.0, 1340.0, false, Fase::Niente);
            no_icon.pid = 0;
            let mut own = program("beekeeper", 0.4, 210.0, true, Fase::Niente);
            own.proprio = true;
            d.processi = vec![
                program("cod", 31.0, 9120.0, false, Fase::Niente),
                no_icon,
                program("msmpeng", 0.8, 290.0, true, Fase::Niente),
                own,
            ];
        }),
        // T94
        page("t-programs-sampling", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, false);
            d.processi.clear();
        }),
        // T100
        page("t-forecast-coming", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, true);
            let mut s = snapshot();
            s.forecast = None;
            feed::panel(d, s);
        }),
        // T104, T105 (offline)
        page("t-forecast-offline", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, true);
            d.weather.stale = true;
            d.citta_problema = Some(panel::CityProblem::Offline);
        }),
        // T105: the city typed is looked up
        page("t-forecast-searching", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, true);
            d.citta_problema = Some(panel::CityProblem::Searching);
        }),
    ]
}

fn timers_and_agents() -> Vec<Scene> {
    vec![
        // T106, T108 (paused, over an hour)
        page("t-timer-paused", ActiveTab::Timer, |d, _| {
            timer(d, false, 5100, 7200);
        }),
        // T106, T107 (knob), T109 (preset lit)
        page("t-timer-ready", ActiveTab::Timer, |d, _| {
            timer(d, false, 900, 900);
        })
        .hover(HitId::TimerAnello),
        // T112: the end of a long line, and what it means
        page("t-timer-long", ActiveTab::Timer, |d, m| {
            timer(d, false, 1500, 1500);
            typed(m, "20 pizza with extra basil for the whole family", false);
        }),
        // T114
        page("t-timer-not-understood", ActiveTab::Timer, |d, m| {
            timer(d, false, 1500, 1500);
            typed(m, "pizza", true);
        }),
        // T116 with the panel open
        page("t-timer-done-open", ActiveTab::Timer, |d, m| {
            timer(d, false, 1500, 1500);
            d.timer.etichetta = "pizza".into();
            m.trigger_hud(TransientHudKind::TimerDone, 30.0);
        }),
        // T40: the digits on their way
        page("t-timer-rolling", ActiveTab::Timer, |d, m| {
            timer(d, true, 1187, 1500);
            m.conto = Rullo {
                prima: "19:48".into(),
                ora: "19:47".into(),
                giu: true,
                t: Spring::new(0.4, 0.0, 0.0),
            };
        }),
        // T124, T125, T127 ("used"), T132
        page("t-agents-six", ActiveTab::Agenti, |d, _| {
            let limits = [
                ("Kilo", "", 44.0, 57.0),
                ("Qwen", "", 12.0, 30.0),
                ("Cursor", "", 83.0, 40.0),
                ("Grok", "", 4.0, 1.0),
                ("OpenCode", "", 61.0, 22.0),
                ("Copilot", "", 96.0, 75.0),
            ];
            usage(d, &limits);
            d.config.quota_rimasta = false;
            d.config.in_vista = vec![Voce::Gpu, Voce::Agente];
            d.config.agente = "Qwen".into();
        }),
        // T126
        page("t-agents-none", ActiveTab::Agenti, |_, _| {}),
        // T34 with the song strip: the shorter card
        page("t-home-agent-song", ActiveTab::Casa, |d, _| {
            music(d, false);
            usage(d, &[("Claude", "", 44.0, 57.0)]);
            d.config.in_vista = vec![Voce::Cpu, Voce::Agente];
            d.picks = cards_for(&[Pick::CpuTemp], &sensors(), Weather::NoCity);
        }),
    ]
}
