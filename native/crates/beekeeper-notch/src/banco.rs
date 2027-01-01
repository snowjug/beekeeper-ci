// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Pictures of the glass in its states, drawn off screen with the data of the original's bench (its `src/banco.rs`),
//! so that each can be set beside `docs/*.png`; the states it does not have are Beekeeper's voice. The test fails when a
//! state draws nothing or the glass does not swell for the voice. On the CI runner the pictures are saved with the other
//! screenshots; elsewhere, into `BEEKEEPER_NOTCH_PICTURES` when it is set.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use beekeeper_core::panel::{self, Card, Pick, Snapshot};

use crate::animation::{HitId, MotionState, Scrive};
use crate::backdrop::process_backdrop;
use crate::feed;
use crate::processi::{Fase, Processo};
use crate::renderer::Renderer;
use crate::state::{ActiveTab, AppData, BackdropFrame, GlassTheme, NotchStyle};
use crate::theme::{CANVAS_H, CANVAS_W};
use crate::view::{self, AgentState, AskKind, Button, Reply, Tone, VoiceState};
use crate::voci::Voce;

#[path = "banco_dati.rs"]
mod dati;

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

fn frame() -> (Vec<u8>, BackdropFrame) {
    let (w, h) = ((CANVAS_W * SCALE) as u32, (CANVAS_H * SCALE) as u32);
    let wall = wall(w, h);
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
        id: 1,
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
        sky: weather.then_some(("moon-stars", [206, 200, 255])),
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
        ask: None,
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
}

impl Scene {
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
}

fn pill(name: &'static str, set: fn(&mut AppData, &mut MotionState)) -> Scene {
    Scene {
        name,
        tab: None,
        notif: false,
        hover: None,
        mixer: false,
        set,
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

/// Lets the motion settle without drawing, then draws it.
fn shoot(r: &mut Renderer, m: &mut MotionState, d: &AppData, scene: &Scene) -> Vec<u8> {
    let tab = scene.tab.unwrap_or(ActiveTab::Casa);
    for _ in 0..400 {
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
        m.step_dt(1.0 / HZ, scene.hover, false, d);
    }
    // Twice: pictures such as covers arrive from another thread.
    r.render_and_present(0, 0, tab, scene.notif, scene.mixer, None, m, d);
    std::thread::sleep(Duration::from_millis(100));
    r.render_and_present(0, 0, tab, scene.notif, scene.mixer, None, m, d);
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
    let file = std::fs::File::create(dir.join(format!("notch-{name}.png"))).expect("picture file");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // CI keeps only pictures under 2 MB.
    encoder.set_compression(png::Compression::High);
    encoder
        .write_header()
        .and_then(|mut out| out.write_image_data(rgba))
        .expect("picture");
}

/// The width of the original's pictures.
const CROP: usize = 1232;

/// States side by side in rows of two, as in the original's `docs/` (one picture each would be over the CI's 60), each
/// cut from the top middle of the canvas at this height.
const SHEETS: [(&str, usize, &[&str]); 9] = [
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
    ("answer", 440, &["ch_comando", "ch_domanda", "ch_file"]),
    ("home", 510, &["casa_brano", "aperta_media"]),
    ("controls", 510, &["centro", "sistema", "centro_mixer"]),
    (
        "system",
        510,
        &["processi", "previsioni", "citta_scrive", "citta_no"],
    ),
    ("lists", 510, &["bolle_elenco", "appunti"]),
    ("timer", 510, &["timer_scrive", "timer_corre", "agenti"]),
    (
        "voice",
        340,
        &[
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

/// A change drawn at moments on its way, as the original's film shows its motion: the panel opening, a bubble budding
/// from the pill, and the glass swelling for the voice.
fn motion(r: &mut Renderer, wall: &[u8], frame: &BackdropFrame, width: usize) -> Vec<Vec<u8>> {
    type Change = fn(&mut AppData, &mut MotionState);
    let changes: [(Change, bool, [u32; 4]); 3] = [
        (|_, _| {}, true, [40, 90, 160, 320]),
        (|d, _| bubbles(d, false), false, [60, 130, 210, 420]),
        (
            |d, _| voice(d, VoiceState::Listening, "set a timer", None),
            false,
            [60, 130, 240, 600],
        ),
    ];
    let mut frames = Vec::new();
    for (change, open, moments) in changes {
        let mut d = start(frame);
        let mut m = MotionState::new();
        let tab = ActiveTab::Casa;
        let sync = |m: &mut MotionState, d: &AppData, open: bool| {
            m.sync_targets(
                open, tab, false, false, false, false, false, d, None, None, None, None,
            );
        };
        for _ in 0..400 {
            sync(&mut m, &d, false);
            m.step_dt(1.0 / HZ, None, false, &d);
        }
        change(&mut d, &mut m);
        let mut elapsed = 0.0;
        for at in moments {
            while elapsed < at as f32 {
                sync(&mut m, &d, open);
                m.step_dt(1.0 / HZ, None, false, &d);
                elapsed += 1000.0 / HZ;
            }
            r.render_and_present(0, 0, tab, false, false, None, &m, &d);
            let glass = r.leggi_pixel();
            frames.push(halve(&crop(&over(wall, &glass), width, 510), CROP));
        }
    }
    frames
}

#[test]
fn the_glass_draws_each_state_and_swells_for_the_voice() {
    let (wall, frame) = frame();
    let mut r = Renderer::new((96.0 * SCALE) as u32, 100, 100).expect("renderer");
    let mut covered = HashMap::new();
    let mut shots = HashMap::new();
    for scene in original().into_iter().chain(spoken()).chain(dati::scenes()) {
        let mut d = start(&frame);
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
        let glass = shoot(&mut r, &mut m, &d, &scene);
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
        covered.insert(scene.name, solid);
        shots.insert(scene.name, over(&wall, &glass));
    }
    let width = r.phys_size().0 as usize;
    if let Some(dir) = pictures() {
        for (name, height, parts) in SHEETS {
            let cells: Vec<Vec<u8>> = parts
                .iter()
                .chain(&dati::cells(name))
                .map(|p| crop(&shots[p], width, height))
                .collect();
            let (picture, size) = grid(&cells, CROP, height);
            save(&dir, name, &picture, size);
        }
        dati::save_pages(&dir, &shots, width);
        let frames = motion(&mut r, &wall, &frame, width);
        let (picture, size) = grid(&frames, CROP / 2, 255);
        save(&dir, "motion", &picture, size);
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
