// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Pictures of the glass in its states, drawn off screen with the data of the original's bench (its `src/banco.rs`),
//! so that each can be set beside `docs/*.png`; the states it does not have are Beekeeper's voice. The test fails when a
//! state draws nothing or the glass does not swell for the voice. On the CI runner the pictures are saved with the other
//! screenshots; elsewhere, into `BEEKEEPER_NOTCH_PICTURES` when it is set.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use beekeeper_core::panel::{self, Card, Pick, Snapshot};

use crate::animation::{HitId, MotionState, Scrive, TransientHudKind};
use crate::backdrop::process_backdrop;
use crate::eventi::{Evento, Scarico, Tipo};
use crate::feed;
use crate::processi::{Fase, Processo};
use crate::renderer::Renderer;
use crate::richiesta::{Che, Richiesta};
use crate::ripiano;
use crate::state::{
    ActiveTab, AppData, BackdropFrame, GlassTheme, NotchStyle, NotificationItem, TimerState,
};
use crate::t3::{Finita, Lavoro};
use crate::theme::{CANVAS_H, CANVAS_W};
use crate::view::{self, AgentState, AskKind, Button, Reply, Tone, VoiceState};
use crate::voci::Voce;

#[path = "banco_dati.rs"]
mod dati;
#[path = "banco_moto.rs"]
mod moto;

/// Twice the size at 96 dpi, as the original's pictures are.
const SCALE: f32 = 2.0;
const HZ: f32 = 164.0;

/// Coloured light on a dark wall, so that the glass has something to bend.
fn wall(w: u32, h: u32) -> Vec<u8> {
    let lights = [
        (0.18, 0.05, [62.0, 88.0, 190.0]),
        (0.85, 0.05, [178.0, 78.0, 132.0]),
        (0.5, 0.9, [70.0, 50.0, 140.0]),
    ];
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut colour: [f32; 3] = [22.0, 24.0, 46.0];
            for (lx, ly, light) in lights {
                let near = (1.0 - ((fx - lx) * 2.4_f32).hypot((fy - ly) * 1.4)).max(0.0);
                for (c, l) in colour.iter_mut().zip(light) {
                    *c += (l - *c) * near * near;
                }
            }
            px.extend_from_slice(&[colour[2] as u8, colour[1] as u8, colour[0] as u8, 255]);
        }
    }
    px
}

/// Slanted black and white stripes above colour blocks, so that the lens and its colour fringes show.
fn textured(w: u32, h: u32) -> Vec<u8> {
    const BLOCKS: [[u8; 3]; 6] = [
        [220, 40, 40],
        [40, 170, 60],
        [40, 90, 220],
        [235, 200, 40],
        [30, 190, 200],
        [190, 60, 200],
    ];
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = if y < h / 5 {
                if (x + y) / 14 % 2 == 0 {
                    [240, 240, 240]
                } else {
                    [20, 20, 20]
                }
            } else {
                BLOCKS[((x / 56 + y / 56) % 6) as usize]
            };
            px.extend_from_slice(&[b, g, r, 255]);
        }
    }
    px
}

fn frame(wall: Vec<u8>) -> (Vec<u8>, BackdropFrame) {
    // The renderer takes a new picture only for a new id
    static ID: AtomicU64 = AtomicU64::new(1);
    let (w, h) = ((CANVAS_W * SCALE) as u32, (CANVAS_H * SCALE) as u32);
    let p = process_backdrop(
        &wall,
        (w * 4) as usize,
        w,
        h,
        0,
        0,
        w,
        h,
        4,
        16.0 * w as f32 / CANVAS_W,
        1.35,
    );
    let frame = BackdropFrame {
        id: ID.fetch_add(1, Ordering::Relaxed),
        origin_x: 0,
        origin_y: 0,
        phys_w: w,
        phys_h: h,
        width: p.width,
        height: p.height,
        bgra_premul: Arc::new(p.bgra_premul),
        sharp_w: p.sharp_w,
        sharp_h: p.sharp_h,
        sharp_bgra: Arc::new(p.sharp_bgra),
        avg_luma: p.avg_luma,
    };
    (wall, frame)
}

fn card(pick: Pick, title: &'static str, value: &str, detail: &str, bar: Option<f32>) -> Card {
    let graph = (0..32)
        .map(|i| 0.4 + 0.25 * (i as f32 * 0.5).sin())
        .collect();
    let icon = match pick {
        Pick::GpuTemp | Pick::GpuLoad => "graphics-card",
        Pick::CpuTemp | Pick::CpuLoad => "cpu",
        Pick::Network => "arrows-down-up",
        _ => "",
    };
    let weather = pick == Pick::Weather;
    Card {
        pick,
        title,
        icon,
        value: value.into(),
        unit: if pick == Pick::Network { "Mb/s" } else { "" },
        tint: [255, 255, 255],
        detail: detail.into(),
        extra: String::new(),
        hot: false,
        graph,
        bar: if weather { Some(0.625) } else { bar },
        // The original's night in Rome: the moon, and today's range with now on it
        sky: weather.then_some(("moon-stars", [196, 220, 255])),
        range: weather.then(|| ("1°".to_string(), "9°".to_string())),
        ask_city: false,
    }
}

fn gib(n: f64) -> u64 {
    (n * 1024.0 * 1024.0 * 1024.0) as u64
}

fn sensors() -> panel::Sensors {
    panel::Sensors {
        cpu_load: 0.23,
        cpu_temp_c: Some(56.0),
        ram_used: gib(14.2),
        ram_total: gib(32.0),
        gpu: Some(panel::Gpu {
            name: "RTX 5070".into(),
            temp_c: 52.0,
            load: 0.37,
            watts: 118.0,
            vram_used: gib(4.8),
            vram_total: gib(12.0),
        }),
        gpu_asleep: false,
        net_down: 6_000_000,
        net_up: 750_000,
        battery: None,
    }
}

fn forecast() -> panel::Forecast {
    let sky = [0, 1, 3, 45, 61, 80, 95, 71];
    let hours = (0..8u8)
        .map(|i| panel::Hour {
            hour: (22 + 2 * i) % 24,
            code: sky[usize::from(i)],
            day: i > 4,
            temp: 6 - i16::from(i),
        })
        .collect();
    let days = [
        (4, 61, 2, 9),
        (5, 0, -1, 11),
        (6, 3, 4, 12),
        (0, 95, 6, 14),
        (1, 71, -4, 1),
    ]
    .map(|(weekday, code, low, high)| panel::Day {
        weekday,
        code,
        low,
        high,
    });
    panel::Forecast {
        city: "Rome".into(),
        temp: 6,
        feels_like: 4,
        low: 1,
        high: 9,
        humidity: 70,
        wind_kmh: 12,
        hours,
        days: days.into(),
        ..Default::default()
    }
}

fn snapshot() -> Snapshot {
    let device = |id: &str, name: &str, current| panel::Device {
        id: id.into(),
        name: name.into(),
        current,
    };
    let program = |name: &str, cpu, memory| panel::Program {
        name: name.into(),
        cpu,
        memory,
        pid: 0,
        protected: false,
        own: false,
        window: true,
        closing: panel::Closing::No,
    };
    Snapshot {
        cards: vec![
            card(Pick::GpuTemp, "GPU", "52°", "Load 37%", Some(0.37)),
            card(Pick::CpuTemp, "CPU", "56°", "Load 23%", Some(0.23)),
            card(Pick::Weather, "Weather", "6°", "Clear", None),
            card(Pick::Network, "Network", "48", "↑ 6.0 Mb/s", None),
        ],
        controls: Some(panel::Controls {
            volume: panel::Level {
                level: 0.62,
                muted: false,
            },
            bands: [0.5, 0.8, 0.4, 0.9, 0.6],
            peak: 0.5,
            mic: Some(panel::Mic {
                name: "PRO X 2".into(),
                sound: panel::Level {
                    level: 0.7,
                    muted: false,
                },
                peak: 0.0,
            }),
            brightness: Some(0.8),
            outputs: vec![
                device("a", "PRO X 2", true),
                device("b", "Odyssey G5", false),
            ],
            apps: vec![panel::AppSound {
                pid: std::process::id(),
                name: "Spotify".into(),
                sound: panel::Level {
                    level: 0.8,
                    muted: false,
                },
                active: true,
            }],
            night_light: Some(false),
            do_not_disturb: false,
            stay_awake: false,
        }),
        media: None,
        system: Some(panel::System {
            sensors: sensors(),
            disks: vec![panel::Disk {
                name: "C:".into(),
                free: gib(412.0),
                total: gib(1000.0),
            }],
            programs: vec![
                program("Editor", 0.31, gib(8.9)),
                program("Browser", 0.064, gib(2.2)),
                program("Discord", 0.021, gib(0.8)),
            ],
            network: (0..60)
                .map(|i| 0.3 + 0.2 * (i as f32 * 0.3).sin())
                .collect(),
        }),
        timer: panel::Timer::default(),
        downloads: Vec::new(),
        forecast: Some(forecast()),
        ..Default::default()
    }
}

/// The original's made-up song, with lyrics when asked.
fn song(lyrics: bool) -> panel::Media {
    let n = 96u32;
    // A disc on a pink to violet cover.
    let art: Vec<u8> = (0..n * n)
        .flat_map(|i| {
            let (fx, fy) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
            let disc = (fx - 0.62).hypot(fy - 0.4) < 0.24;
            let (r, g, b) = if disc {
                (255.0, 214.0, 150.0)
            } else {
                (210.0 - 120.0 * fy, 60.0 + 40.0 * fx, 130.0 + 90.0 * fy)
            };
            [b as u8, g as u8, r as u8, 255]
        })
        .collect();
    let lines: Arc<[(f32, String)]> = Arc::from(vec![
        (1.0, "City lights are fading out behind us".to_string()),
        (30.0, "Later".to_string()),
    ]);
    panel::Media {
        playing: true,
        title: "Midnight Harbour".into(),
        artist: "The Example Band".into(),
        album: "Banco".into(),
        app: "Spotify".into(),
        position_secs: 12.0,
        duration_secs: 212.0,
        can_seek: true,
        art: Some(panel::Art {
            id: 1,
            width: n,
            height: n,
            bgra: art.into(),
        }),
        accent: [232, 96, 160],
        lyrics: lyrics.then_some(lines),
    }
}

fn music(d: &mut AppData, lyrics: bool) {
    let mut s = snapshot();
    s.media = Some(song(lyrics));
    feed::panel(d, s);
}

fn thumbnail(blue: u8) -> view::Picture {
    let bgra: Vec<u8> = (0..160 * 90u32)
        .flat_map(|i| [(i % 160) as u8 + 60, (i / 160) as u8 * 2, blue, 255])
        .collect();
    view::Picture {
        width: 160,
        height: 90,
        bgra: bgra.into(),
    }
}

fn agent(name: &str, state: AgentState, detail: &str, seconds: u32) -> view::Agent {
    view::Agent {
        id: detail.into(),
        name: name.into(),
        logo: name.to_lowercase(),
        state,
        detail: detail.into(),
        seconds,
        ..Default::default()
    }
}

/// A working, a finished and, with `waiting`, a waiting agent, as the original's bubbles.
fn bubbles(d: &mut AppData, waiting: bool) {
    let mut agents = vec![
        agent(
            "Claude",
            AgentState::Working,
            "Refactor the settings page",
            754,
        ),
        agent("Gemini", AgentState::Done, "Landing page", 90),
    ];
    if waiting {
        agents.push(agent(
            "Codex",
            AgentState::Waiting,
            "Fix the checkout page",
            754,
        ));
    }
    feed::agents(d, agents);
}

/// Claude asks on the card that drops under the pill.
fn asks(d: &mut AppData, kind: AskKind, body: &str, picks: &[&str]) {
    let choice = |label: &str, reply| view::Choice {
        id: label.into(),
        label: label.into(),
        reply,
    };
    let choices = if picks.is_empty() {
        vec![choice("allow", Reply::Allow), choice("deny", Reply::Deny)]
    } else {
        picks.iter().map(|p| choice(p, Reply::Pick)).collect()
    };
    let mut waiting = agent("Claude", AgentState::Waiting, "Landing page", 260);
    waiting.ask = Some(view::Ask {
        kind,
        body: body.into(),
        choices,
    });
    feed::agents(d, vec![waiting]);
}

fn usage(d: &mut AppData, limits: &[(&str, &str, f32, f32)]) {
    let now = crate::t3::adesso();
    let window = |minutes, used_percent, resets| view::Window {
        minutes,
        used_percent,
        resets: (used_percent > 0.0).then_some(resets),
    };
    let agents = limits
        .iter()
        .map(|&(name, group, session, week)| view::Usage {
            name: name.into(),
            group: group.into(),
            windows: vec![
                window(300, session, now + 10_230),
                window(10_080, week, now + 446_000),
            ],
            active: true,
        })
        .collect();
    feed::usage(d, agents);
}

fn clips(d: &mut AppData) {
    let texts = [
        "See you at 9 in front of the cinema?",
        "184 726",
        "https://example.com/a/long/page?with=parameters",
        "fn main() {\n    println!(\"hello\");\n}",
        "Last one",
    ];
    let mut clips: Vec<view::Clip> = (1u64..)
        .zip(texts)
        .map(|(id, text)| view::Clip {
            id,
            text: text.into(),
            picture: None,
            copied: None,
        })
        .collect();
    clips.insert(
        1,
        view::Clip {
            id: 20,
            text: "2560 × 1440".into(),
            picture: Some(thumbnail(180)),
            copied: None,
        },
    );
    feed::clipboard(d, clips);
}

fn program(name: &str, cpu: f32, mb: f32, protetto: bool, fase: Fase) -> Processo {
    Processo {
        nome: name.into(),
        pid: std::process::id(),
        cpu,
        mb,
        protetto,
        proprio: false,
        finestra: !protetto,
        fase,
    }
}

fn voice(d: &mut AppData, state: VoiceState, words: &str, answer: Option<view::Answer>) {
    let voice = view::Voice {
        state,
        words: words.into(),
        answer,
        ..Default::default()
    };
    feed::voice(d, voice);
    if state == VoiceState::Listening {
        feed::level(d, 0.65);
    }
}

fn button(id: &str, label: &str, tone: Tone) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        tone,
    }
}

struct Scene {
    name: &'static str,
    /// The page of the open panel; none while the pill is closed.
    tab: Option<ActiveTab>,
    /// The panel shows the notifications.
    notif: bool,
    /// What the pointer is on.
    hover: Option<HitId>,
    /// The Controls page shows its mixer.
    mixer: bool,
    set: fn(&mut AppData, &mut MotionState),
    /// Before every step: a drag, or a pointer that stays where it is.
    each: fn(&mut MotionState),
    /// Steps before the picture; fewer for what goes away by itself.
    steps: u32,
    /// Over sharp stripes and colour blocks instead of the soft wall.
    textured: bool,
    /// Where the window's top is on the screen, in pixels.
    win_y: i32,
}

impl Scene {
    fn at(mut self, win_y: i32) -> Self {
        self.win_y = win_y;
        self
    }

    fn hover(mut self, on: HitId) -> Self {
        self.hover = Some(on);
        self
    }

    fn notifications(mut self) -> Self {
        self.notif = true;
        self
    }

    fn mixer(mut self) -> Self {
        self.mixer = true;
        self
    }

    fn each(mut self, each: fn(&mut MotionState)) -> Self {
        self.each = each;
        self
    }

    fn steps(mut self, steps: u32) -> Self {
        self.steps = steps;
        self
    }

    fn textured(mut self) -> Self {
        self.textured = true;
        self
    }
}

fn pill(name: &'static str, set: fn(&mut AppData, &mut MotionState)) -> Scene {
    Scene {
        name,
        tab: None,
        notif: false,
        hover: None,
        mixer: false,
        set,
        each: |_| {},
        steps: 400,
        textured: false,
        win_y: 0,
    }
}

fn page(name: &'static str, tab: ActiveTab, set: fn(&mut AppData, &mut MotionState)) -> Scene {
    Scene {
        tab: Some(tab),
        ..pill(name, set)
    }
}

/// The pill as the app builds it: a chip's two picks named once, the network's two rates, the date.
fn app_pill(d: &mut AppData) {
    let mut s = snapshot();
    s.pill = panel::pill::pill(
        &[Pick::GpuTemp, Pick::GpuLoad, Pick::Network, Pick::Date],
        &sensors(),
        panel::cards::Weather::NoCity,
        &[],
        Default::default(),
        false,
    );
    feed::panel(d, s);
}

/// More outputs and apps than the mixer shows at once.
fn many_sounds(d: &mut AppData) {
    let mut s = snapshot();
    if let Some(controls) = &mut s.controls {
        for name in ["TV", "Dock", "USB DAC"] {
            controls.outputs.push(panel::Device {
                id: name.into(),
                name: name.into(),
                current: false,
            });
        }
        for name in ["Chrome", "Discord", "VLC"] {
            controls.apps.push(panel::AppSound {
                pid: std::process::id(),
                name: name.into(),
                sound: panel::Level {
                    level: 0.5,
                    muted: false,
                },
                active: false,
            });
        }
    }
    feed::panel(d, s);
}

/// The original's states: `pill.png`, `bubbles.png`, `answer.png`, then the panel's pages.
fn original() -> Vec<Scene> {
    vec![
        pill("base", |_, _| {}),
        pill("attached", |d, _| d.config.style = NotchStyle::BezelNotch),
        pill("musica", |d, _| music(d, false)),
        pill("insieme", |d, _| {
            d.config.in_vista = vec![Voce::Gpu, Voce::Cpu, Voce::Meteo, Voce::Agente];
            usage(d, &[("Claude", "", 44.0, 57.0), ("Antigravity", "Gemini", 23.0, 6.0)]);
        }),
        pill("rete", |d, _| {
            d.config.in_vista = vec![Voce::Rete, Voce::Ram, Voce::Watt];
        }),
        pill("testo", |d, _| music(d, true)),
        pill("spia_musica", |d, _| {
            music(d, false);
            d.config.in_vista = vec![Voce::Gpu, Voce::Cpu];
            feed::in_use(
                d,
                view::InUse {
                    microphone: Some("Discord".into()),
                    camera: Some("Camera".into()),
                },
            );
        }),
        pill("ev_schermata", |d, _| {
            feed::alert(
                d,
                view::Alert {
                    id: 1,
                    icon: "image".into(),
                    title: "Screenshot taken".into(),
                    detail: "On the clipboard · click to save".into(),
                    seconds: 8.0,
                    clickable: true,
                    picture: Some(thumbnail(120)),
                    kind: view::AlertKind::Screenshot,
                    ..Default::default()
                },
            );
        }),
        pill("bolle", |d, _| bubbles(d, false)),
        pill("bolle_su", |d, _| bubbles(d, false)).hover(HitId::Bolla1),
        pill("bolle_musica", |d, _| {
            music(d, false);
            bubbles(d, true);
        }),
        pill("t3_terminale_sbircia", |d, _| {
            let claude = agent(
                "Claude Code",
                AgentState::Waiting,
                "Claude Code · website",
                42,
            );
            feed::agents(d, vec![claude]);
        })
        .hover(HitId::Bolla),
        pill("ch_comando", |d, _| {
            asks(d, AskKind::Command, "git push origin main", &[]);
        })
        .hover(HitId::RispSi),
        pill("ch_file", |d, _| {
            // As the app sends a change: everything that would happen, or no Allow (NOTCH-PARITY G201).
            let change = "Edit\nfile_path: C:\\Users\\Alex\\projects\\website\\src\\pages\\checkout.tsx\n\
                          − const total = price;\n+ const total = price + tax(price);";
            asks(d, AskKind::File, change, &[]);
        })
        .hover(HitId::RispNo),
        pill("ch_domanda", |d, _| {
            let picks = ["Keep the current layout", "Two columns", "Start over"];
            let question = "Which layout should the pricing page use?";
            asks(d, AskKind::Question, question, &picks);
        })
        .hover(HitId::Scelta1),
        page("casa_brano", ActiveTab::Casa, |d, _| {
            music(d, false);
            d.config.in_vista = vec![Voce::Gpu, Voce::Agente, Voce::Rete, Voce::Meteo];
            usage(d, &[("Claude", "", 44.0, 57.0)]);
        }),
        page("aperta_media", ActiveTab::Media, |d, _| music(d, true)),
        page("centro", ActiveTab::ControlCenter, |_, _| {}),
        page("sistema", ActiveTab::Monitor, |d, _| {
            d.primo_processo = Some(program("Discord", 6.4, 812.0, false, Fase::Niente));
        })
        .hover(HitId::ProcApri),
        page("processi", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, false);
            d.processi = vec![
                program("cod", 31.0, 9120.0, false, Fase::Niente),
                program("chrome", 6.4, 2210.0, false, Fase::Chiede),
                program("Discord", 2.1, 812.0, false, Fase::Forza),
                program("dwm", 1.4, 190.0, true, Fase::Niente),
            ];
        })
        .hover(HitId::ProcVia0),
        page("previsioni", ActiveTab::Monitor, |_, m| {
            (m.dentro, m.previsioni) = (true, true);
        }),
        // What the app adds: its pill, every device and app in the mixer, and the city typed in the forecast
        pill("dell_app", |d, _| app_pill(d)),
        page("centro_mixer", ActiveTab::ControlCenter, |d, _| many_sounds(d)).mixer(),
        page("citta_scrive", ActiveTab::Monitor, |_, m| {
            (m.dentro, m.previsioni) = (true, true);
            m.scrive = Some(Scrive {
                testo: "Pune".into(),
                citta: true,
                ..Default::default()
            });
        }),
        page("citta_no", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, true);
            d.citta_problema = Some(panel::CityProblem::NotFound);
        }),
        page("bolle_elenco", ActiveTab::ControlCenter, |d, _| {
            bubbles(d, true);
        })
        .notifications(),
        page("appunti", ActiveTab::Appunti, |d, _| clips(d)).hover(HitId::Rit1),
        page("timer_scrive", ActiveTab::Timer, |_, m| {
            m.scrive = Some(Scrive {
                testo: "20 pizza".into(),
                no: false,
                citta: false,
            });
        }),
        page("timer_corre", ActiveTab::Timer, |d, _| {
            (d.timer.running, d.timer.remaining_secs, d.timer.total_secs) = (true, 1187, 1500);
        }),
        page("agenti", ActiveTab::Agenti, |d, _| {
            usage(
                d,
                &[
                    ("Claude", "", 44.0, 57.0),
                    ("Codex", "", 0.0, 21.0),
                    ("Antigravity", "Gemini", 4.0, 1.0),
                ],
            );
        }),
    ]
}

/// What the original does not have: the glass listening, thinking, answering and asking.
fn spoken() -> Vec<Scene> {
    vec![
        pill("voice-listening", |d, _| {
            voice(d, VoiceState::Listening, "what time is it in Tokyo", None);
        }),
        pill("voice-thinking", |d, _| {
            voice(d, VoiceState::Thinking, "what time is it in Tokyo", None);
        }),
        pill("voice-answer", |d, _| {
            let answer = view::Answer {
                id: "a".into(),
                icon: "clock".into(),
                title: "6:47 AM".into(),
                detail: "Monday, 28 December · Tokyo".into(),
                buttons: vec![button("copy", "Copy", Tone::Neutral)],
                ..Default::default()
            };
            voice(
                d,
                VoiceState::Speaking,
                "what time is it in Tokyo",
                Some(answer),
            );
        }),
        pill("voice-confirm", |d, _| {
            let answer = view::Answer {
                id: "c".into(),
                icon: "warning".into(),
                tone: Tone::Warning,
                title: "Shut down this PC?".into(),
                buttons: vec![
                    button("confirm", "Shut down", Tone::Danger),
                    button("deny", "Cancel", Tone::Neutral),
                ],
                ..Default::default()
            };
            voice(d, VoiceState::Open, "shut down the computer", Some(answer));
        }),
        pill("voice-typing", |d, _| {
            let typed = view::Voice {
                state: VoiceState::Open,
                input: "open the dow".into(),
                hint: "Ask Beekeeper".into(),
                ..Default::default()
            };
            feed::voice(d, typed);
        }),
    ]
}

/// A live alert, as the app's alerts reach the glass.
fn drop_down(d: &mut AppData, tipo: Tipo, title: &str, detail: &str) {
    d.eventi_seq += 1;
    d.eventi = vec![Evento {
        id: d.eventi_seq,
        tipo,
        titolo: title.into(),
        sotto: detail.into(),
        apri: String::new(),
        quando: Instant::now(),
        mini: None,
        altro: None,
    }];
}

fn agent_alert(d: &mut AppData, kind: view::AlertKind, detail: &str) {
    let alert = view::Alert {
        kind,
        app: "logo:claude".into(),
        title: "Landing page".into(),
        detail: detail.into(),
        seconds: 12.0,
        clickable: true,
        ..Default::default()
    };
    feed::alert(d, alert);
}

fn work(thread: &str, who: &str, seconds: i64, waits: bool) -> Lavoro {
    Lavoro {
        thread: thread.into(),
        titolo: thread.into(),
        chi: who.into(),
        inizio: crate::t3::adesso() - seconds,
        aspetta: waits,
    }
}

fn finished(thread: &str, who: &str, failed: bool) -> Finita {
    Finita {
        lavoro: work(thread, who, 754, false),
        fine: crate::t3::adesso() - 90,
        errore: failed,
    }
}

fn download(name: &str, mb: u64) -> Scarico {
    Scarico {
        nome: name.into(),
        percorso: name.into(),
        byte: mb << 20,
        al_secondo: 12.4e6,
    }
}

fn programs() -> Vec<Processo> {
    vec![
        program("cod", 31.0, 9120.0, false, Fase::Niente),
        program("chrome", 6.4, 2210.0, false, Fase::Chiede),
        program("Discord", 2.1, 812.0, false, Fase::Forza),
        program("dwm", 1.4, 190.0, true, Fase::Niente),
    ]
}

fn files(d: &mut AppData) {
    let names = [
        "holiday-photos.zip",
        "Quarterly report.pdf",
        "Notes",
        "song.mp3",
    ];
    d.ripiano = (1u64..)
        .zip(names)
        .map(|(id, name)| ripiano::Voce {
            id,
            percorso: format!("C:\\Users\\Alex\\{name}"),
            nome: name.into(),
        })
        .collect();
}

fn message(id: u64, app: &str, title: &str, body: &str, read: bool) -> NotificationItem {
    NotificationItem {
        id,
        app_id: app.into(),
        app_name: app.into(),
        app_accent_rgb: [88, 101, 242],
        title: title.into(),
        body: body.into(),
        time_hhmm: "21:47".into(),
        arrival_unix: crate::t3::adesso() - 30 - id as i64 * 400,
        read,
        attiva: String::new(),
        protocollo: false,
    }
}

/// Eight from three apps, which stack.
fn messages() -> Vec<NotificationItem> {
    let apps = [
        "Discord", "WhatsApp", "Discord", "Discord", "WhatsApp", "Discord", "Edge", "Discord",
    ];
    let names = [
        "Alex", "Sam", "Jordan", "Riley", "Casey", "Robin", "Morgan", "Jamie",
    ];
    (100u64..)
        .zip(apps.iter().zip(names))
        .map(|(id, (app, name))| {
            let body = "Here are the notes from this morning, tell me what you think";
            message(id, app, name, body, id > 102)
        })
        .collect()
}

/// Three of different apps, the middle one pulled aside.
fn three_messages() -> Vec<NotificationItem> {
    vec![
        message(
            50,
            "Discord",
            "Alex",
            "Are we still on for tonight at 8?",
            true,
        ),
        message(
            51,
            "Edge",
            "Order shipped",
            "Your parcel arrives tomorrow",
            true,
        ),
        message(52, "WhatsApp", "Sam", "Sent you the photos", true),
    ]
}

/// A new notification, whose banner drops.
fn banner(d: &mut AppData) {
    d.notifications.latest_seq += 1;
    d.notifications.items = vec![message(
        9,
        "Discord",
        "Alex",
        "Are we still on for tonight at 8? The table is booked, bring the tickets",
        false,
    )];
}

fn hud(kind: TransientHudKind) -> fn(&mut AppData, &mut MotionState) {
    match kind {
        TransientHudKind::Brightness => |_, m| m.trigger_hud(TransientHudKind::Brightness, 1.85),
        _ => |_, m| m.trigger_hud(TransientHudKind::Volume, 1.85),
    }
}

/// What the pill shows, what passes over it, and the bubbles beside it.
fn states() -> Vec<Scene> {
    let volume = hud(TransientHudKind::Volume);
    vec![
        pill("clock_only", |d, _| {
            d.config.in_vista = Vec::new();
            d.picks.clear();
        }),
        pill("agent_hot", |d, _| {
            d.config.in_vista = vec![Voce::Gpu, Voce::Agente];
            usage(d, &[("Claude", "", 91.0, 97.0)]);
        }),
        pill("wide", |d, _| {
            d.config.in_vista = vec![
                Voce::Data,
                Voce::Rete,
                Voce::Ram,
                Voce::Vram,
                Voce::Watt,
                Voce::Gpu,
                Voce::Cpu,
                Voce::Meteo,
            ];
        }),
        pill("mine_music", |d, _| {
            music(d, false);
            d.config.musica_davanti = false;
        }),
        pill("long_title", |d, _| {
            music(d, false);
            d.media.title = "A song with a very long name that never fits the pill".into();
        }),
        pill("volume", volume).steps(180),
        pill("volume_low", |d, m| {
            d.audio.volume = 0.2;
            m.trigger_hud(TransientHudKind::Volume, 1.85);
        })
        .steps(180),
        pill("muted", |d, m| {
            d.audio.muted = true;
            m.trigger_hud(TransientHudKind::Volume, 1.85);
        })
        .steps(180),
        pill("brightness", hud(TransientHudKind::Brightness)).steps(180),
        pill("toast", |d, _| {
            d.action_toast = "Copied".into();
            d.toast_seq += 1;
        })
        .steps(180),
        pill("timer_done", |d, _| {
            d.timer = TimerState {
                running: false,
                remaining_secs: 0,
                total_secs: 1500,
                finished_seq: 1,
                etichetta: "Pizza".into(),
            };
        })
        .steps(250),
        pill("hover_pill", |_, _| {}).each(|m| m.set_cursor(440.0, 25.0, true)),
        pill("bolle_tante", |d, _| {
            music(d, false);
            d.t3 = vec![
                work("Refactor the settings page", "Claude", 754, false),
                work("Fix the checkout page", "Codex", 754, true),
                work("Docs", "Claude", 60, false),
                work("Tests", "Claude", 30, false),
            ];
            d.finite = vec![
                finished("Landing page", "Gemini", false),
                finished("Release", "Codex", true),
            ];
        }),
        pill("bolle_scarica", |d, _| {
            (d.timer.running, d.timer.remaining_secs) = (true, 1187);
            d.scarichi = vec![download("holiday-photos.zip", 184), download("", 40)];
        }),
        pill("scarica_su", |d, _| {
            d.scarichi = vec![download("holiday-photos.zip", 184)];
        })
        .hover(HitId::Bolla),
        pill("aspetta", |d, _| {
            d.t3 = vec![work("Fix the checkout page", "Codex", 754, true)];
        }),
        pill("aspetta_su", |d, _| {
            d.t3 = vec![work("Fix the checkout page", "Codex", 754, true)];
        })
        .hover(HitId::Bolla),
        pill("finito_su", |d, _| {
            d.finite = vec![finished("Landing page", "Gemini", true)];
        })
        .hover(HitId::Bolla),
        pill("bolle_posta", |d, _| {
            d.config.bolla.ripiano = true;
            files(d);
            d.notifications.items = three_messages();
            d.notifications
                .items
                .iter_mut()
                .for_each(|n| n.read = false);
            d.notifications.unread_count = 3;
        }),
        pill("bolle_notch", |d, _| {
            d.config.style = NotchStyle::BezelNotch;
            bubbles(d, false);
        }),
    ]
}

/// Every live alert, and a banner.
fn alerts() -> Vec<Scene> {
    let all = [
        pill("ev_finito", |d, _| {
            drop_down(
                d,
                Tipo::T3Finito,
                "Refactor the settings page",
                "Finished · 12 min",
            );
        }),
        pill("ev_errore", |d, _| {
            drop_down(d, Tipo::T3Errore, "Landing page", "Stopped with an error");
        }),
        // The app's own drop-downs about its agents, as it sends them
        pill("ev_agente_finito", |d, _| {
            agent_alert(d, view::AlertKind::AgentDone, "Finished · 12 min");
        }),
        pill("ev_agente_aspetta", |d, _| {
            agent_alert(d, view::AlertKind::AgentWaiting, "Waiting for your reply");
        }),
        pill("ev_partita", |d, _| {
            drop_down(
                d,
                Tipo::Partita,
                "ELDEN RING",
                "1 h 24 min · GPU max 71° · CPU max 82°",
            );
        }),
        pill("ev_allarme", |d, _| {
            drop_down(d, Tipo::Allarme, "GPU at 86°", "Above your limit of 85°");
        }),
        pill("ev_testo", |d, _| {
            drop_down(d, Tipo::Testo, "Text copied", "Invoice 4821 · total 96.00");
        }),
        pill("ev_testo_no", |d, _| {
            drop_down(d, Tipo::TestoNo, "No text found", "Try a wider box");
        }),
        pill("ev_brano", |d, _| {
            music(d, false);
            drop_down(d, Tipo::Brano, "Midnight Harbour", "The Example Band");
        }),
        pill("ev_audio", |d, _| {
            drop_down(d, Tipo::Audio, "PRO X 2 LIGHTSPEED", "Audio output");
        }),
        pill("ev_controller", |d, _| {
            drop_down(d, Tipo::Controller, "DualSense Edge", "Connected");
        }),
        pill("ev_disco", |d, _| {
            drop_down(d, Tipo::Disco, "KINGSTON", "Connected as E:");
        }),
        pill("ev_scaricato", |d, _| {
            drop_down(
                d,
                Tipo::Scaricato,
                "holiday-photos.zip",
                "Downloaded · 184 MB",
            );
        }),
        pill("ev_mic_spento", |d, _| {
            drop_down(d, Tipo::MicSpento, "Microphone off", "");
        }),
        pill("ev_maiusc", |d, _| {
            drop_down(d, Tipo::Maiusc, "Caps Lock on", "");
        }),
        pill("ev_sblocco", |d, _| {
            drop_down(d, Tipo::Sblocco, "Welcome back", "Sun 27 Dec · 21:47");
        }),
        pill("ev_usa_mic", |d, _| {
            d.in_uso = [Some("Discord".into()), None];
            drop_down(d, Tipo::UsaMic, "Discord", "Is using the microphone");
        }),
        pill("ev_carica", |d, _| {
            drop_down(d, Tipo::InCarica, "Charging", "58%");
        }),
        pill("ev_scarica", |d, _| {
            drop_down(d, Tipo::Scarica, "Battery low", "12%");
        }),
        pill("banner", |d, _| banner(d)),
        // Another from the same app, under the pointer: the count, and the close button
        pill("banner_again", |d, _| banner(d))
            .each(|m| m.raffica = 3)
            .hover(HitId::NotifPopupOpen),
    ];
    all.into_iter().map(|scene| scene.steps(220)).collect()
}

/// The waiting rows and cards, and the other states of the panel's pages.
fn pages() -> Vec<Scene> {
    vec![
        pill("ev_aspetta_due", |d, m| {
            d.t3 = vec![
                work("Landing page", "Claude", 42, true),
                work("Codex · shop-api", "Codex", 3900, true),
                work(
                    "Write the release notes for the next version",
                    "Antigravity",
                    9,
                    true,
                ),
            ];
            m.mostra_attese(d, None);
        })
        .hover(HitId::Attesa1)
        .steps(220),
        pill("ev_aspetta_tanti", |d, m| {
            d.t3 = ["Landing page", "Tests", "Docs", "Release", "Blog", "Shop"]
                .map(|t| work(t, "Claude", 90, true))
                .to_vec();
            m.mostra_attese(d, None);
        })
        .steps(220),
        pill("ch_lungo", |d, _| {
            let command = "cargo test --locked && cargo build --release && pack.ps1 ".repeat(12);
            asks(d, AskKind::Command, &command, &[]);
        })
        .hover(HitId::RispNo)
        .steps(220),
        pill("ch_guarda", |d, _| {
            d.t3 = vec![work("cli:x:1", "Claude", 260, true)];
            let request = Richiesta::nuova(Che::Comando, "git push origin main");
            d.richieste = vec![("cli:x:1".into(), Arc::new(request))];
        })
        .steps(220),
        page("centro_acceso", ActiveTab::ControlCenter, |d, _| {
            (d.notturna, d.silenzio, d.sveglio) = (Some(true), true, true);
            (d.mic.muted, d.audio.volume, d.brightness.level) = (true, 1.0, 0.9);
        })
        .hover(HitId::ActNightLight),
        page("tira_barra", ActiveTab::ControlCenter, |d, _| {
            d.audio.volume = 1.0;
        })
        .hover(HitId::CcVolSlider)
        .each(|m| m.tiro[0].snap(9.0)),
        page("media_pausa", ActiveTab::Media, |d, _| {
            music(d, false);
            d.media.playing = false;
        }),
        page("processi_nome", ActiveTab::Monitor, |d, m| {
            (m.dentro, m.previsioni) = (true, false);
            d.processi = programs();
        })
        .hover(HitId::ProcNome1),
        page("timer_ora", ActiveTab::Timer, |_, m| {
            m.scrive = Some(Scrive {
                testo: "a very long note about the call with Anna 18:30 ".into(),
                no: false,
                citta: false,
            });
        }),
        page("timer_no", ActiveTab::Timer, |_, m| {
            m.scrive = Some(Scrive {
                testo: "pizza".into(),
                no: true,
                citta: false,
            });
        })
        .each(|m| m.scossa = 0.03),
        page("timer_lungo", ActiveTab::Timer, |d, _| {
            d.timer = TimerState {
                running: true,
                remaining_secs: 5025,
                total_secs: 5400,
                finished_seq: 0,
                etichetta: "Sunday roast".into(),
            };
        }),
        page("copiato", ActiveTab::Appunti, |d, m| {
            clips(d);
            m.copiato = Some((1, -0.72));
        }),
        page("gruppi", ActiveTab::ControlCenter, |d, _| {
            d.notifications.items = messages();
        })
        .notifications(),
        page("gruppo_aperto", ActiveTab::ControlCenter, |d, m| {
            d.notifications.items = messages();
            (m.pile.aperta, m.pile.in_cima) = (Some("Discord".into()), true);
        })
        .notifications(),
        page("tira_via", ActiveTab::ControlCenter, |d, _| {
            d.notifications.items = three_messages();
        })
        .notifications()
        .hover(HitId::NotifCard1)
        .each(|m| m.pile.tira(51, 120.0)),
        page("vuote", ActiveTab::ControlCenter, |_, _| {}).notifications(),
        page("ripiano", ActiveTab::File, |d, _| files(d)),
        page("trascina", ActiveTab::File, |d, m| {
            files(d);
            m.trascina = true;
        }),
        page("agenti_molti", ActiveTab::Agenti, |d, _| {
            usage(
                d,
                &[
                    ("Claude", "", 44.0, 57.0),
                    ("Codex", "", 0.0, 21.0),
                    ("Antigravity", "Gemini", 4.0, 1.0),
                    ("Cursor", "", 63.0, 82.0),
                    ("Antigravity", "Claude + GPT", 12.0, 100.0),
                ],
            );
        }),
        page("da_leggere", ActiveTab::Casa, |d, _| {
            d.notifications.unread_count = 12;
            (d.silenzio, d.config.pinned) = (true, true);
        }),
    ]
}

/// The glass over sharp stripes and colour blocks, in each of its looks.
fn glass() -> Vec<Scene> {
    let crystal: fn(&mut AppData, &mut MotionState) =
        |d, _| d.config.glass_theme = GlassTheme::Crystal;
    vec![
        pill("glass_smoked", |_, _| {}).textured(),
        pill("glass_crystal", crystal).textured(),
        page("glass_smoked_open", ActiveTab::Casa, |_, _| {}).textured(),
        page("glass_crystal_open", ActiveTab::Casa, crystal).textured(),
        pill("glass_flat", |d, _| {
            (d.backdrop.available, d.backdrop.frame) = (false, None);
        }),
        pill("glass_attached_banner", |d, _| {
            d.config.style = NotchStyle::BezelNotch;
            banner(d);
        })
        .textured()
        .steps(220),
        page("glass_attached_open", ActiveTab::Casa, |d, _| {
            d.config.style = NotchStyle::BezelNotch;
        })
        .textured(),
        page("glass_cursor", ActiveTab::ControlCenter, |_, _| {})
            .textured()
            .each(|m| m.set_cursor(260.0, 150.0, true)),
    ]
}

/// Lets the motion settle without drawing, then draws it.
fn shoot(r: &mut Renderer, m: &mut MotionState, d: &AppData, scene: &Scene) -> Vec<u8> {
    let tab = scene.tab.unwrap_or(ActiveTab::Casa);
    for _ in 0..scene.steps {
        (scene.each)(m);
        m.sync_targets(
            scene.tab.is_some(),
            tab,
            scene.notif,
            scene.mixer,
            false,
            false,
            false,
            d,
            None,
            None,
            None,
            None,
        );
        m.step_dt(1.0 / HZ, scene.hover, m.cursore_dentro, d);
    }
    (scene.each)(m);
    // Twice: pictures such as covers arrive from another thread.
    r.render_and_present(0, scene.win_y, tab, scene.notif, scene.mixer, None, m, d);
    std::thread::sleep(Duration::from_millis(100));
    r.render_and_present(0, scene.win_y, tab, scene.notif, scene.mixer, None, m, d);
    r.leggi_pixel()
}

/// The glass (premultiplied BGRA) over the wall, as straight RGBA.
fn over(wall: &[u8], glass: &[u8]) -> Vec<u8> {
    wall.as_chunks::<4>()
        .0
        .iter()
        .zip(glass.as_chunks::<4>().0)
        .flat_map(|(under, s)| {
            let clear = 255 - u32::from(s[3]);
            let mix = |c: usize| {
                (u32::from(s[c]) + (u32::from(under[c]) * clear + 127) / 255).min(255) as u8
            };
            [mix(2), mix(1), mix(0), 255]
        })
        .collect()
}

pub(crate) fn pictures() -> Option<PathBuf> {
    let dir = std::env::var_os("BEEKEEPER_NOTCH_PICTURES")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("GITHUB_WORKSPACE")
                .map(|repo| PathBuf::from(repo).join("native-result").join("shots"))
        })?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub(crate) fn save(dir: &Path, name: &str, rgba: &[u8], (w, h): (i32, i32)) {
    let path = dir.join(format!("notch-{name}.png"));
    // CI keeps only pictures under 2 MB: coarser colours until it fits, as the glass's dither compresses badly
    for keep in [0xFF, 0xFC, 0xF8, 0xF0] {
        let pixels: Vec<u8> = rgba
            .iter()
            .enumerate()
            .map(|(i, &c)| if i % 4 == 3 { c } else { c & keep })
            .collect();
        let file = std::fs::File::create(&path).expect("picture file");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        encoder
            .write_header()
            .and_then(|mut out| out.write_image_data(&pixels))
            .expect("picture");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() < 2_000_000) {
            return;
        }
    }
    // Or the CI would leave it out without a word
    panic!("notch-{name}.png is over 2 MB");
}

/// The width of the original's pictures.
const CROP: usize = 1232;

/// States side by side in rows of two, as in the original's `docs/` (one picture each would be over the 60 the CI keeps,
/// so states of a kind share one), each cut from the top middle of the canvas at this height.
const SHEETS: [(&str, usize, &[&str]); 6] = [
    // The first three rows are the original's pill.png
    (
        "pill",
        140,
        &[
            "base",
            "insieme",
            "rete",
            "testo",
            "spia_musica",
            "ev_schermata",
            "dell_app",
            "attached",
            "musica",
        ],
    ),
    (
        "bubbles",
        140,
        &["bolle", "bolle_su", "bolle_musica", "t3_terminale_sbircia"],
    ),
    (
        "answer",
        510,
        &[
            "ch_comando",
            "ch_domanda",
            "ch_file",
            "timer_scrive",
            "timer_corre",
            "agenti",
        ],
    ),
    (
        "home",
        510,
        &[
            "casa_brano",
            "aperta_media",
            "centro",
            "sistema",
            "centro_mixer",
        ],
    ),
    (
        "system",
        510,
        &["processi", "previsioni", "citta_scrive", "citta_no"],
    ),
    (
        "lists",
        510,
        &[
            "bolle_elenco",
            "appunti",
            "voice-listening",
            "voice-thinking",
            "voice-answer",
            "voice-confirm",
            "voice-typing",
        ],
    ),
];

/// The top middle of a picture of the canvas, at the width of the original's and this height.
fn crop(picture: &[u8], width: usize, height: usize) -> Vec<u8> {
    let left = (width - CROP) / 2 * 4;
    picture
        .chunks_exact(width * 4)
        .take(height)
        .flat_map(|line| line[left..left + CROP * 4].iter().copied())
        .collect()
}

/// Cells of one size in rows of two.
pub(crate) fn grid(cells: &[Vec<u8>], width: usize, height: usize) -> (Vec<u8>, (i32, i32)) {
    let rows = cells.len().div_ceil(2);
    let mut out = [0, 0, 0, 255].repeat(2 * width * height * rows);
    for (i, cell) in cells.iter().enumerate() {
        for (y, line) in cell.chunks_exact(width * 4).enumerate() {
            let at = ((i / 2 * height + y) * 2 * width + (i % 2) * width) * 4;
            out[at..at + width * 4].copy_from_slice(line);
        }
    }
    (out, (2 * width as i32, (height * rows) as i32))
}

/// Every other pixel each way.
fn halve(picture: &[u8], width: usize) -> Vec<u8> {
    picture
        .chunks_exact(width * 4)
        .step_by(2)
        .flat_map(|line| {
            let pairs = line.as_chunks::<8>().0.iter();
            pairs.flat_map(|p| [p[0], p[1], p[2], p[3]])
        })
        .collect()
}

/// Glass in its first state: smoked, floating, the fake wall behind it.
fn start(frame: &BackdropFrame) -> AppData {
    let mut d = AppData::default();
    d.config.style = NotchStyle::FloatingPill;
    d.config.glass_theme = GlassTheme::Smoked;
    d.backdrop.available = true;
    d.backdrop.frame = Some(frame.clone());
    d.clock_hhmm = "21:47".into();
    d.date_short = "Sun 27 Dec".into();
    feed::panel(&mut d, snapshot());
    d
}

/// The toggle tiles' gestures, a pause, files held over the shelf, and the pointer on a round button.
fn tile_films() -> Vec<Film> {
    vec![
        film(
            |d, _, v| {
                (v.open, v.tab) = (true, ActiveTab::ControlCenter);
                (d.mic.muted, d.notturna) = (true, Some(false));
            },
            |d, _, _| {
                (d.mic.muted, d.notturna) = (false, Some(true));
                (d.silenzio, d.sveglio) = (true, true);
            },
            [40, 100, 180, 400],
        ),
        film(
            |d, _, v| {
                music(d, false);
                (v.open, v.tab) = (true, ActiveTab::Media);
            },
            |d, _, _| d.media.playing = false,
            [40, 90, 160, 400],
        ),
        film(
            |_, _, v| (v.open, v.tab) = (true, ActiveTab::File),
            |_, m, _| m.trascina = true,
            [60, 200, 340, 480],
        ),
        Film {
            hover: Some(HitId::PinToggle),
            ..film(|_, _, v| v.open = true, |_, _, _| {}, [20, 60, 130, 300])
        },
        Film {
            hover: Some(HitId::Ingranaggio),
            ..film(|_, _, v| v.open = true, |_, _, _| {}, [20, 60, 130, 300])
        },
    ]
}

/// Each live alert's own gesture: a card flip, a slide, a ring that closes into a tick, a flash.
fn gesture_films() -> Vec<Film> {
    vec![
        film(
            |_, _, _| {},
            |d, _, _| {
                music(d, false);
                drop_down(d, Tipo::Brano, "Midnight Harbour", "The Example Band");
            },
            [40, 200, 420, 700],
        ),
        film(
            |_, _, _| {},
            |d, _, _| drop_down(d, Tipo::Disco, "KINGSTON", "Connected as E:"),
            [60, 150, 260, 500],
        ),
        film(
            |_, _, _| {},
            |d, _, _| drop_down(d, Tipo::Scaricato, "holiday-photos.zip", "Downloaded"),
            [150, 420, 700, 950],
        ),
        film(
            |_, _, _| {},
            |d, _, _| {
                feed::alert(
                    d,
                    view::Alert {
                        id: 1,
                        icon: "image".into(),
                        title: "Screenshot taken".into(),
                        detail: "On the clipboard · click to save".into(),
                        seconds: 8.0,
                        clickable: true,
                        picture: Some(thumbnail(120)),
                        kind: view::AlertKind::Screenshot,
                        ..Default::default()
                    },
                );
            },
            [60, 160, 300, 600],
        ),
    ]
}

/// Pressed: the skip icon nudges, the snip tile and the round timer buttons shrink.
fn press_films() -> Vec<Film> {
    const AT: (f32, f32) = (CANVAS_W * 0.5, 120.0);
    vec![
        film(
            |d, _, v| {
                music(d, false);
                (v.open, v.tab) = (true, ActiveTab::Media);
            },
            |_, m, _| m.trigger_press(HitId::MediaNext, AT.0, AT.1),
            [10, 60, 130, 300],
        ),
        film(
            |_, _, v| (v.open, v.tab) = (true, ActiveTab::ControlCenter),
            |_, m, _| m.trigger_press(HitId::ActSnip, AT.0, AT.1),
            [10, 60, 130, 300],
        ),
        film(
            |_, _, v| (v.open, v.tab) = (true, ActiveTab::Timer),
            |_, m, _| m.trigger_press(HitId::TimerStartPause, AT.0, AT.1),
            [10, 60, 130, 300],
        ),
    ]
}

/// Where the panel is, for a moving picture.
#[derive(Clone, Copy)]
struct Vista {
    open: bool,
    tab: ActiveTab,
    notif: bool,
}

type Passo = fn(&mut AppData, &mut MotionState, &mut Vista);

/// A change drawn at moments on its way: where it starts, what changes, and when (ms).
struct Film {
    before: Passo,
    change: Passo,
    moments: [u32; 4],
    /// What the pointer is on after the change.
    hover: Option<HitId>,
}

fn film(before: Passo, change: Passo, moments: [u32; 4]) -> Film {
    Film {
        before,
        change,
        moments,
        hover: None,
    }
}

/// The panel opening, a bubble budding, the glass swelling for the voice, an alert arriving, a HUD taking over another,
/// and digits rolling.
fn films() -> Vec<Film> {
    vec![
        film(|_, _, _| {}, |_, _, v| v.open = true, [40, 90, 160, 320]),
        film(
            |_, _, _| {},
            |d, _, _| bubbles(d, false),
            [60, 130, 210, 420],
        ),
        film(
            |_, _, _| {},
            |d, _, _| voice(d, VoiceState::Listening, "set a timer", None),
            [60, 130, 240, 600],
        ),
        film(
            |_, _, _| {},
            |d, _, _| drop_down(d, Tipo::Controller, "DualSense Edge", "Connected"),
            [40, 100, 200, 420],
        ),
        film(
            |_, m, _| m.trigger_hud(TransientHudKind::Volume, 10.0),
            |_, m, _| m.trigger_hud(TransientHudKind::Brightness, 10.0),
            [30, 90, 160, 400],
        ),
        film(
            |_, _, _| {},
            |d, _, _| {
                d.gpu.temp_c = 61;
                d.clock_hhmm = "21:48".into();
            },
            [40, 90, 150, 320],
        ),
    ]
}

/// Privacy dots popping, a tab change, a sub-page, a toggle's gesture, the notifications coming into view, and a banner
/// ringing the bell.
fn more_films() -> Vec<Film> {
    vec![
        film(
            |_, _, _| {},
            |d, _, _| {
                let in_use = view::InUse {
                    microphone: Some("Discord".into()),
                    camera: Some("Camera".into()),
                };
                feed::in_use(d, in_use);
            },
            [40, 90, 160, 320],
        ),
        film(
            |d, _, v| {
                music(d, false);
                v.open = true;
            },
            |_, _, v| v.tab = ActiveTab::Media,
            [40, 90, 150, 320],
        ),
        film(
            |_, _, v| (v.open, v.tab) = (true, ActiveTab::Monitor),
            |d, m, _| {
                (m.dentro, m.previsioni) = (true, false);
                d.processi = programs();
            },
            [40, 90, 150, 320],
        ),
        film(
            |_, _, v| (v.open, v.tab) = (true, ActiveTab::ControlCenter),
            |d, _, _| d.notturna = Some(true),
            [60, 130, 210, 420],
        ),
        film(
            |d, _, v| {
                d.notifications.items = messages();
                v.open = true;
            },
            |_, _, v| v.notif = true,
            [40, 100, 180, 360],
        ),
        film(
            |_, _, v| v.open = true,
            |d, _, _| banner(d),
            [60, 150, 260, 420],
        ),
    ]
}

fn motion(
    r: &mut Renderer,
    wall: &[u8],
    frame: &BackdropFrame,
    width: usize,
    films: &[Film],
) -> Vec<Vec<u8>> {
    let sync = |m: &mut MotionState, d: &AppData, v: Vista| {
        m.sync_targets(
            v.open, v.tab, v.notif, false, false, false, false, d, None, None, None, None,
        );
    };
    let mut frames = Vec::new();
    for film in films {
        let mut d = start(frame);
        let mut m = MotionState::new();
        let mut v = Vista {
            open: false,
            tab: ActiveTab::Casa,
            notif: false,
        };
        sync(&mut m, &d, v);
        (film.before)(&mut d, &mut m, &mut v);
        for _ in 0..400 {
            sync(&mut m, &d, v);
            m.step_dt(1.0 / HZ, None, false, &d);
        }
        (film.change)(&mut d, &mut m, &mut v);
        let mut elapsed = 0.0;
        for at in film.moments {
            while elapsed < at as f32 {
                sync(&mut m, &d, v);
                m.step_dt(1.0 / HZ, film.hover, false, &d);
                elapsed += 1000.0 / HZ;
            }
            r.render_and_present(0, 0, v.tab, v.notif, false, None, &m, &d);
            let glass = r.leggi_pixel();
            frames.push(halve(&crop(&over(wall, &glass), width, 510), CROP));
        }
    }
    frames
}

/// A state drawn: how much of the canvas the glass covers, the glass alone (premultiplied BGRA) and over its wall
/// (straight RGBA).
struct Drawn {
    solid: usize,
    glass: Vec<u8>,
    shot: Vec<u8>,
}

/// A state over its wall; it fails when nothing is drawn.
fn draw(r: &mut Renderer, walls: &[(Vec<u8>, BackdropFrame); 2], scene: &Scene) -> Drawn {
    let (wall, frame) = &walls[usize::from(scene.textured)];
    let mut d = start(frame);
    let mut m = MotionState::new();
    // What comes after the first look is new, so it drops down.
    let tab = scene.tab.unwrap_or(ActiveTab::Casa);
    m.sync_targets(
        false, tab, false, false, false, false, false, &d, None, None, None, None,
    );
    (scene.set)(&mut d, &mut m);
    if !d.richieste.is_empty() {
        m.mostra_attese(&d, None);
    }
    let glass = shoot(r, &mut m, &d, scene);
    let solid = glass
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 128)
        .count();
    assert!(
        solid > 2_000,
        "{} drew almost nothing ({solid} pixels)",
        scene.name
    );
    let shot = over(wall, &glass);
    Drawn { solid, glass, shot }
}

#[test]
fn the_glass_draws_each_state_and_swells_for_the_voice() {
    let _shared = crate::ALONE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (w, h) = ((CANVAS_W * SCALE) as u32, (CANVAS_H * SCALE) as u32);
    let walls = [frame(wall(w, h)), frame(textured(w, h))];
    let mut r = Renderer::new((96.0 * SCALE) as u32, 100, 100).expect("renderer");
    let width = r.phys_size().0 as usize;
    let mut covered = HashMap::new();
    let mut shots = HashMap::new();
    for scene in original().into_iter().chain(spoken()).chain(dati::scenes()) {
        let drawn = draw(&mut r, &walls, &scene);
        covered.insert(scene.name, drawn.solid);
        shots.insert(scene.name, drawn.shot);
    }
    // Name, height, halved, states
    let groups = [
        ("states", 140, false, states()),
        ("alerts", 180, false, alerts()),
        ("pages", 510, true, pages()),
        ("glass", 510, true, glass()),
    ];
    let dir = pictures();
    for (name, height, halved, scenes) in groups {
        let cells: Vec<Vec<u8>> = scenes
            .iter()
            .map(|scene| {
                let cell = crop(&draw(&mut r, &walls, scene).shot, width, height);
                if halved { halve(&cell, CROP) } else { cell }
            })
            .collect();
        if let Some(dir) = &dir {
            let (w, h) = if halved {
                (CROP / 2, height / 2)
            } else {
                (CROP, height)
            };
            let (picture, size) = grid(&cells, w, h);
            save(dir, name, &picture, size);
        }
    }
    if let Some(dir) = &dir {
        for (name, height, parts) in SHEETS {
            let cells: Vec<Vec<u8>> = parts
                .iter()
                .chain(&dati::cells(name))
                .map(|p| crop(&shots[p], width, height))
                .collect();
            let (picture, size) = grid(&cells, CROP, height);
            save(dir, name, &picture, size);
        }
        // Before the films, whose size has stopped the pictures after them before.
        dati::save_pages(dir, &shots, width);
        for (name, films) in [
            ("motion", films()),
            ("motion2", more_films()),
            ("motion3", tile_films()),
            (
                "motion4",
                gesture_films().into_iter().chain(press_films()).collect(),
            ),
        ] {
            let (soft, frame) = &walls[0];
            let frames = motion(&mut r, soft, frame, width, &films);
            let (picture, size) = grid(&frames, CROP / 2, 255);
            save(dir, name, &picture, size);
        }
    }
    assert!(
        covered["voice-listening"] > covered["base"],
        "the glass did not swell for the voice"
    );
    assert!(
        covered["casa_brano"] > covered["base"] * 3,
        "the panel did not open"
    );
}

/// The pixels of a state, by canvas point in DIP.
struct Pixels {
    drawn: Drawn,
    width: usize,
}

impl Pixels {
    fn at(x: f32) -> usize {
        (x * SCALE).round() as usize
    }

    /// Red, green and blue over the wall.
    fn colour(&self, x: usize, y: usize) -> [i32; 3] {
        let p = &self.drawn.shot[(y * self.width + x) * 4..];
        [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]
    }

    fn light(&self, x: usize, y: usize) -> i32 {
        let [r, g, b] = self.colour(x, y);
        (299 * r + 587 * g + 114 * b) / 1000
    }

    fn solid(&self, x: usize, y: usize) -> bool {
        self.drawn.glass[(y * self.width + x) * 4 + 3] > 128
    }

    /// The left and right ends of the shape on a row.
    fn span(&self, y: usize) -> (usize, usize) {
        let solid = |x: &usize| self.solid(*x, y);
        let left = (0..self.width).find(solid).unwrap_or(0);
        let right = (0..self.width).rev().find(solid).unwrap_or(0);
        (left, right)
    }

    /// The lowest row of the shape in a column.
    fn bottom(&self, x: usize) -> usize {
        let rows = self.drawn.shot.len() / 4 / self.width;
        (0..rows).rev().find(|y| self.solid(x, *y)).unwrap_or(0)
    }
}

/// What the shader says it does, read off its pixels: nothing a picture can show for sure.
#[test]
fn the_shader_lights_bends_and_dithers_the_glass() {
    let _shared = crate::ALONE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (w, h) = ((CANVAS_W * SCALE) as u32, (CANVAS_H * SCALE) as u32);
    let walls = [frame(wall(w, h)), frame(textured(w, h))];
    let mut r = Renderer::new((96.0 * SCALE) as u32, 100, 100).expect("renderer");
    let width = r.phys_size().0 as usize;
    let mut look = |scene: Scene| Pixels {
        drawn: draw(&mut r, &walls, &scene),
        width,
    };
    let mut lines = Vec::new();
    let mut failed = false;
    let mut check = |rows: &str, what: String, ok: bool| {
        let seen = if ok { "seen" } else { "FAILED" };
        lines.push(format!("notch {seen} {rows}: {what}"));
        failed |= !ok;
    };

    // The closed pill with no live picture: its top edge at 7, 36 high
    let flat = look(pill("flat", |d, _| {
        (d.backdrop.available, d.backdrop.frame) = (false, None);
    }));
    let (left, _) = flat.span(Pixels::at(25.0));
    let x = left + Pixels::at(40.0);
    let shades = (x..x + 120)
        .map(|x| flat.colour(x, Pixels::at(13.0)))
        .collect::<std::collections::HashSet<_>>()
        .len();
    check(
        "G56",
        format!("a flat row of glass is dithered: {shades} shades"),
        (2..=8).contains(&shades),
    );
    // Below the clock and date, which are centred at 25
    let [red, green, blue] = flat.colour(x, Pixels::at(36.0));
    check(
        "G40",
        format!("without a live picture the glass is flat and bluish ({red}, {green}, {blue})"),
        blue > red && blue > green && blue < 110,
    );
    let (top, under) = (
        flat.light(x, Pixels::at(16.0)),
        flat.light(x, Pixels::at(36.0)),
    );
    check(
        "G45",
        format!("the light comes from the top ({top} above, {under} below)"),
        top >= under + 4,
    );
    let [_, g, b] = flat.colour(x, Pixels::at(10.5));
    let [_, deep_g, deep_b] = flat.colour(x, Pixels::at(18.5));
    check(
        "G53",
        format!(
            "a band of colour just inside the edge (green over blue {} there, {} deeper)",
            g - b,
            deep_g - deep_b
        ),
        (g - b) - (deep_g - deep_b) >= 4,
    );

    // The crystal theme lets more light through than the smoked
    let smoked = look(pill("smoked", |_, _| {}));
    let crystal = look(pill("crystal", |d, _| {
        d.config.glass_theme = GlassTheme::Crystal;
    }));
    let mean = |p: &Pixels| {
        (0..100)
            .map(|i| p.light(x + i, Pixels::at(12.0)))
            .sum::<i32>()
            / 100
    };
    check(
        "G42 G76",
        format!(
            "crystal is lighter than smoked ({} to {})",
            mean(&crystal),
            mean(&smoked)
        ),
        mean(&crystal) >= mean(&smoked) + 8,
    );

    // Over black and white stripes, the lens at the edge splits the colours
    let striped = look(pill("striped", |_, _| {}).textured());
    let (left, right) = striped.span(Pixels::at(25.0));
    let fringe = |from: usize, to: usize, top: f32, bottom: f32| {
        (Pixels::at(top)..Pixels::at(bottom))
            .flat_map(|y| (from..to).map(move |x| (x, y)))
            .map(|(x, y)| {
                let [r, g, _] = striped.colour(x, y);
                (r - g).abs()
            })
            .max()
            .unwrap_or(0)
    };
    // Inside, only across the middle: the top and bottom edges are lenses too
    let (edge, middle) = (
        fringe(left + 2, left + 30, 9.0, 41.0),
        fringe((left + right) / 2 - 20, (left + right) / 2 + 20, 23.0, 27.0),
    );
    check(
        "G38 G39",
        format!(
            "the edge lens splits black and white into colours ({edge} at the edge, {middle} inside)"
        ),
        edge >= 30 && edge >= middle + 20,
    );

    // A ripple bends the stripes behind
    let rippled = look(
        pill("rippled", |_, m| m.onda_da(CANVAS_W * 0.5, 25.0, 1.0))
            .textured()
            .steps(33),
    );
    let still = look(pill("still", |_, _| {}).textured().steps(33));
    let moved = (Pixels::at(9.0)..Pixels::at(41.0))
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| (rippled.light(x, y) - still.light(x, y)).abs() > 12)
        .count();
    check(
        "G48",
        format!("a ripple bends what is behind ({moved} pixels moved)"),
        moved > 200,
    );

    // The music bulges the bottom edge
    let quiet = look(pill("quiet", |d, _| {
        music(d, false);
        d.audio.bands = [0.0; 5];
    }));
    let loud = look(pill("loud", |d, _| {
        music(d, false);
        d.audio.bands = [1.0; 5];
    }));
    let centre = Pixels::at(CANVAS_W * 0.5);
    check(
        "G32",
        format!(
            "the music bulges the bottom edge ({} loud, {} quiet)",
            loud.bottom(centre),
            quiet.bottom(centre)
        ),
        loud.bottom(centre) > quiet.bottom(centre),
    );

    // The light inside the glass and on its rim follows the pointer, in the open panel
    let plain = look(page("plain", ActiveTab::Casa, |_, _| {}));
    let pointed = look(
        page("pointed", ActiveTab::Casa, |_, _| {}).each(|m| m.set_cursor(200.0, 238.0, true)),
    );
    let (cx, cy) = (Pixels::at(200.0), Pixels::at(238.0));
    let inside = pointed.light(cx, cy) - plain.light(cx, cy);
    check(
        "G46",
        format!("a light follows the pointer inside the glass (+{inside})"),
        inside >= 5,
    );
    let rim = (cy..cy + Pixels::at(12.0))
        .map(|y| pointed.light(cx, y) - plain.light(cx, y))
        .max()
        .unwrap_or(0);
    check("G54", format!("and on the rim by it (+{rim})"), rim >= 20);

    // Only the rows down to the shape are drawn: nothing of a bigger one stays behind
    look(page("big", ActiveTab::Casa, |_, _| {}));
    let after = look(pill("after", |_, _| {}));
    let left_behind = (Pixels::at(100.0)..Pixels::at(270.0))
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| after.drawn.glass[(y * width + x) * 4 + 3] != 0)
        .count();
    check(
        "G5",
        format!("nothing of the open panel stays under the pill ({left_behind} pixels)"),
        left_behind == 0,
    );

    // However far a spring goes, the body stays within 120..676 by 24..278, its corners rounded
    let huge = look(pill("huge", |_, _| {}).each(|m| {
        m.w.snap(900.0);
        m.h.snap(400.0);
    }));
    let tiny = look(pill("tiny", |_, _| {}).each(|m| {
        m.w.snap(10.0);
        m.h.snap(2.0);
        m.bottom_r.snap(0.0);
    }));
    let (hl, hr) = huge.span(Pixels::at(150.0));
    let (tl, tr) = tiny.span(Pixels::at(19.0));
    let (hb, tb) = (huge.bottom(centre), tiny.bottom(centre));
    check(
        "G71",
        format!("clamped to {}x{hb} and {}x{tb} pixels", hr - hl, tr - tl),
        (Pixels::at(670.0)..=Pixels::at(677.0)).contains(&(hr - hl))
            && (Pixels::at(118.0)..=Pixels::at(122.0)).contains(&(tr - tl))
            && hb <= Pixels::at(7.0 + 279.0)
            && tb >= Pixels::at(7.0 + 22.0)
            && !tiny.solid(tl + 2, tb - 2),
    );

    // Something arriving flashes an accent halo around the pill
    let calm = look(pill("calm", |_, _| {}));
    let arriving = look(pill("arriving", |_, _| {}).each(|m| m.notif_wave_t = 0.1));
    let (x, y) = (Pixels::at(CANVAS_W * 0.5 + 20.0), Pixels::at(46.0));
    let halo = arriving
        .colour(x, y)
        .iter()
        .zip(calm.colour(x, y))
        .map(|(a, b)| a - b)
        .sum::<i32>();
    check(
        "G151",
        format!("an accent halo flashes as something arrives (+{halo})"),
        halo >= 10,
    );

    // Over one flat colour the grade can be worked out: saturation 1.35 in the soft layer and 1.28 in the glass, then
    // the theme's veil and the light from above
    let red = frame([60, 60, 200, 255].repeat((w * h) as usize));
    let reds = [red.clone(), red];
    fn bare(d: &mut AppData) {
        (d.clock_hhmm, d.date_short) = (String::new(), String::new());
        d.config.in_vista.clear();
        d.picks.clear();
    }
    let mut graded = |scene: Scene| {
        let drawn = draw(&mut r, &reds, &scene);
        Pixels { drawn, width }.colour(Pixels::at(CANVAS_W * 0.5), Pixels::at(25.0))
    };
    let smoked = graded(pill("graded", |d, _| bare(d)));
    let crystal = graded(pill("graded crystal", |d, _| {
        bare(d);
        d.config.glass_theme = GlassTheme::Crystal;
    }));
    let near = |a: [i32; 3], b: [i32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= 10);
    check(
        "G41 G42",
        format!("over red the glass is {smoked:?} smoked and {crystal:?} crystal"),
        near(smoked, [133, 27, 31]) && near(crystal, [209, 42, 45]),
    );

    // A new picture of the screen fades in over the one before
    let green = frame([60, 200, 60, 255].repeat((w * h) as usize));
    let greens = [green.clone(), green];
    draw(&mut r, &reds, &pill("before", |d, _| bare(d)));
    let fading = pill("fading", |d, _| bare(d)).each(|m| m.backdrop_fade = 0.5);
    let fading = Pixels {
        drawn: draw(&mut r, &greens, &fading),
        width,
    };
    let [red, green, _] = fading.colour(Pixels::at(CANVAS_W * 0.5), Pixels::at(25.0));
    check(
        "G40 G64",
        format!("halfway through a crossfade both pictures show ({red}, {green})"),
        red > 45 && green > 45,
    );

    // The picture behind stays put on the screen as the window moves, as in the full screen slide
    let bands: Vec<u8> = (0..h)
        .flat_map(|y| {
            let colour: [u8; 4] = if y < 100 {
                [60, 60, 200, 255]
            } else {
                [200, 60, 60, 255]
            };
            colour.repeat(w as usize)
        })
        .collect();
    let bands = frame(bands);
    let bands = [bands.clone(), bands];
    fn tall(m: &mut MotionState) {
        m.w.snap(500.0);
        m.h.snap(200.0);
    }
    let mut seen = |win_y: i32| Pixels {
        drawn: draw(
            &mut r,
            &bands,
            &pill("tall", |d, _| bare(d)).each(tall).at(win_y),
        ),
        width,
    };
    let (still, moved) = (seen(0), seen(-80));
    let x = Pixels::at(CANVAS_W * 0.5);
    let off = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    // Window row 140 of the moved one is over screen row 60, as row 60 of the still one
    let together = off(still.colour(x, 60), moved.colour(x, 140));
    let apart = off(still.colour(x, 140), moved.colour(x, 140));
    check(
        "G69",
        format!("the picture behind stays put as the window moves ({together} against {apart})"),
        together < 30 && apart > 60,
    );

    // The waiting light: a deeper amber over a bright screen, and faint while the panel is open
    let white = frame([235, 235, 235, 255].repeat((w * h) as usize));
    let whites = [white.clone(), white];
    fn waiting(d: &mut AppData) {
        d.t3 = vec![work("Fix the checkout page", "Codex", 754, true)];
    }
    // Red and green of the light just below the shape (premultiplied)
    let glow = |drawn: Drawn, y: usize| {
        let p = &drawn.glass[(y * width + Pixels::at(CANVAS_W * 0.5)) * 4..];
        [f32::from(p[2]), f32::from(p[1])]
    };
    let under_pill = Pixels::at(46.0);
    let scene = || pill("waits", |d, _| waiting(d));
    let [dark_r, dark_g] = glow(draw(&mut r, &walls, &scene()), under_pill);
    let [white_r, white_g] = glow(draw(&mut r, &whites, &scene()), under_pill);
    let open = page("waits open", ActiveTab::Casa, |d, _| waiting(d));
    let [open_r, _] = glow(draw(&mut r, &walls, &open), Pixels::at(248.0));
    let (dark, bright) = (dark_g / dark_r.max(1.0), white_g / white_r.max(1.0));
    check(
        "G159",
        format!(
            "amber {bright:.2} green to red over a bright screen, {dark:.2} over a dark one; {open_r} open, {dark_r} closed"
        ),
        dark_r > 20.0 && bright < dark - 0.05 && open_r < dark_r * 0.55,
    );

    // A soft dark shadow under the text, stronger over a bright screen and on the crystal glass
    let mut shadows = [0.0; 4];
    for (i, (walls, crystal)) in [
        (&whites, false),
        (&whites, true),
        (&walls, true),
        (&walls, false),
    ]
    .into_iter()
    .enumerate()
    {
        let theme: fn(&mut AppData, &mut MotionState) = if crystal {
            |d, _| d.config.glass_theme = GlassTheme::Crystal
        } else {
            |_, _| {}
        };
        draw(&mut r, walls, &pill("shadow", theme));
        shadows[i] = r.ombra_testi;
    }
    check(
        "G176",
        format!("text shadow {shadows:?}: bright smoked and crystal, dark crystal and smoked"),
        shadows
            .iter()
            .zip([0.30, 0.60, 0.16, 0.0])
            .all(|(a, b)| (a - b).abs() < 0.01),
    );

    // A newer version of the app puts an accent dot on the gear, and changes nothing else
    let plain = draw(&mut r, &walls, &page("gear", ActiveTab::Casa, |_, _| {}));
    let newer = draw(
        &mut r,
        &walls,
        &page("gear newer", ActiveTab::Casa, |d, _| {
            feed::update(d, Some("9.9.9".into()));
        }),
    );
    let changed: Vec<&[u8; 4]> = plain
        .shot
        .as_chunks::<4>()
        .0
        .iter()
        .zip(newer.shot.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40))
        .map(|(_, b)| b)
        .collect();
    let blue = changed
        .iter()
        .filter(|p| i32::from(p[2]) > i32::from(p[0]) + 20)
        .count();
    check(
        "G120",
        format!(
            "a newer version puts a dot on the gear ({} pixels, {blue} blue)",
            changed.len()
        ),
        (40..800).contains(&changed.len()) && blue * 10 >= changed.len() * 8,
    );

    // Another DPI (as after a lost graphics device) builds the drawing anew, which goes on drawing
    r.misura((96.0 * 1.5) as u32, 100, 100);
    let again = draw(&mut r, &walls, &pill("rebuilt", |_, _| {}));
    let (wide, high) = r.phys_size();
    check(
        "G16",
        format!("drawn anew at another DPI ({} pixels)", again.solid),
        again.glass.len() == (wide * high * 4) as usize && again.solid > 2_000,
    );

    // The pill and the panel have sizes of their own, each zoomed about the top centre
    r.misura((96.0 * SCALE) as u32, 80, 150);
    let small = draw(&mut r, &walls, &pill("small", |_, _| {}));
    let small = Pixels {
        width: r.phys_size().0 as usize,
        drawn: small,
    };
    let (left, right) = small.span(Pixels::at(25.0 * 0.8));
    let (was_left, was_right) = flat.span(Pixels::at(25.0));
    let ratio = (right - left) as f32 / (was_right - was_left) as f32;
    check(
        "G77",
        format!("an 80% pill beside a 150% panel is {ratio:.2} as wide, and centred"),
        (ratio - 0.8).abs() < 0.02 && ((left + right) / 2).abs_diff(small.width / 2) <= 2,
    );

    let text = lines.join("\n");
    println!("{text}");
    if let Some(repo) = std::env::var_os("GITHUB_WORKSPACE") {
        let dir = PathBuf::from(repo).join("native-result");
        let _ = std::fs::create_dir_all(&dir);
        let name = if cfg!(debug_assertions) {
            "notch-glass.txt"
        } else {
            "notch-glass-release.txt"
        };
        let _ = std::fs::write(dir.join(name), &text);
    }
    assert!(!failed, "\n{text}");
}
