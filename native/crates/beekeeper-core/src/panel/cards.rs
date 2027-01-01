// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The picks as cards ready to draw (`casa.rs`), and the samples behind their graphs.

use std::collections::VecDeque;

use chrono::{Datelike, NaiveDate};

use super::{Card, Pick, Sensors};

/// From these on a card is drawn in the warning colour. The temperatures (°C) are LiquidNotch's default alarms.
const CPU_HOT_C: f32 = 90.0;
const GPU_HOT_C: f32 = 85.0;
const FULL_PERCENT: u32 = 90;
const LOW_BATTERY: u8 = 20;
/// The lowest tops of the graphs of watts and of the network (Mb/s), which grow with a sample above them.
const WATTS_TOP: f32 = 100.0;
const NETWORK_TOP: f32 = 8.0;
/// The most cards that there is room for.
const MOST: usize = 4;

/// The weather now, for its card. Temperatures in °C.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherNow {
    pub temp_c: f32,
    /// Today's lowest and highest.
    pub low_c: f32,
    pub high_c: f32,
    /// The sky as a WMO weather code, as Open-Meteo gives it.
    pub code: u8,
}

/// The sky of a WMO weather code in a word or two.
pub fn sky(code: u8) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 | 63 | 65 => "Rain",
        66 | 67 => "Freezing rain",
        71 | 73 | 75 | 77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Mixed",
    }
}

/// The last samples of what the graphs show, oldest first: the app adds each reading.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// Loads are 0..=1.
    cpu: VecDeque<f32>,
    gpu: VecDeque<f32>,
    watts: VecDeque<f32>,
    /// Megabits a second, down and up together.
    network: VecDeque<f32>,
}

impl History {
    /// How many samples each graph keeps.
    pub const SAMPLES: usize = 32;

    pub fn push(&mut self, sensors: &Sensors) {
        let gpu = sensors.gpu.as_ref();
        keep(&mut self.cpu, sensors.cpu_load);
        keep(&mut self.gpu, gpu.map_or(0.0, |gpu| gpu.load));
        keep(&mut self.watts, gpu.map_or(0.0, |gpu| gpu.watts));
        let network = megabits(sensors.net_down) + megabits(sensors.net_up);
        keep(&mut self.network, network);
    }
}

/// The cards of `picks` in their order, ready to draw. The temperature and the load of one chip make one card, the
/// first of the two deciding what it shows large, and a pick that cannot be read has none. Temperatures are in °F with
/// `fahrenheit` (the imperial units of the settings).
pub fn cards(
    picks: &[Pick],
    sensors: &Sensors,
    history: &History,
    weather: Option<&WeatherNow>,
    today: NaiveDate,
    fahrenheit: bool,
) -> Vec<Card> {
    let mut seen: Vec<Pick> = Vec::new();
    picks
        .iter()
        .copied()
        .filter(|&pick| {
            let chip = match pick {
                Pick::GpuLoad => Pick::GpuTemp,
                Pick::CpuLoad => Pick::CpuTemp,
                other => other,
            };
            let new = !seen.contains(&chip);
            seen.push(chip);
            new
        })
        .filter_map(|pick| card(pick, sensors, history, weather, today, fahrenheit))
        .take(MOST)
        .collect()
}

fn card(
    pick: Pick,
    sensors: &Sensors,
    history: &History,
    weather: Option<&WeatherNow>,
    today: NaiveDate,
    fahrenheit: bool,
) -> Option<Card> {
    let degrees = |celsius: f32| {
        let shown = if fahrenheit {
            celsius * 1.8 + 32.0
        } else {
            celsius
        };
        format!("{}°", shown.round() as i32)
    };
    let plain = |title: &'static str, value: String| Card {
        pick,
        title,
        value,
        unit: "",
        detail: String::new(),
        hot: false,
        graph: Vec::new(),
        bar: None,
    };
    Some(match pick {
        Pick::GpuTemp | Pick::GpuLoad => {
            let gpu = sensors.gpu.as_ref()?;
            let load = gpu.load.clamp(0.0, 1.0);
            let usage = format!("{}%", percent(load));
            let (value, detail, hot) = if pick == Pick::GpuTemp {
                let detail = format!("Usage {usage}");
                (degrees(gpu.temp_c), detail, gpu.temp_c >= GPU_HOT_C)
            } else {
                // A graphics card at full load is no warning: games do that.
                (usage, degrees(gpu.temp_c), false)
            };
            Card {
                detail,
                hot,
                graph: graph(&history.gpu, 1.0),
                bar: Some(load),
                ..plain("GPU", value)
            }
        }
        Pick::CpuTemp | Pick::CpuLoad => {
            let load = sensors.cpu_load.clamp(0.0, 1.0);
            let used = percent(load);
            let full = used >= FULL_PERCENT;
            let (value, detail, hot) = match sensors.cpu_temp_c {
                Some(temp) if pick == Pick::CpuTemp => {
                    (degrees(temp), format!("Usage {used}%"), temp >= CPU_HOT_C)
                }
                Some(temp) => (format!("{used}%"), degrees(temp), full),
                // Without MSI Afterburner there is only the load.
                None => (format!("{used}%"), "CPU load".to_string(), full),
            };
            Card {
                detail,
                hot,
                graph: graph(&history.cpu, 1.0),
                bar: Some(load),
                ..plain("CPU", value)
            }
        }
        Pick::Ram => memory(
            plain("RAM", String::new()),
            sensors.ram_used,
            sensors.ram_total,
        )?,
        Pick::Vram => {
            let gpu = sensors.gpu.as_ref()?;
            memory(plain("VRAM", String::new()), gpu.vram_used, gpu.vram_total)?
        }
        Pick::GpuWatts => {
            // Cards that tell no power draw read zero.
            let gpu = sensors.gpu.as_ref().filter(|gpu| gpu.watts > 0.0)?;
            Card {
                unit: "W",
                detail: gpu.name.clone(),
                graph: graph(&history.watts, WATTS_TOP),
                ..plain("GPU power", format!("{:.0}", gpu.watts))
            }
        }
        Pick::Network => {
            let rate = |bytes| {
                let rate = megabits(bytes);
                if rate >= 10.0 {
                    format!("{rate:.0}")
                } else {
                    format!("{rate:.1}")
                }
            };
            Card {
                unit: "Mb/s",
                detail: format!("↑ {} Mb/s", rate(sensors.net_up)),
                graph: graph(&history.network, NETWORK_TOP),
                ..plain("Network", rate(sensors.net_down))
            }
        }
        Pick::Weather => {
            let weather = weather?;
            let span = (weather.high_c - weather.low_c).max(1.0);
            let (low, high) = (degrees(weather.low_c), degrees(weather.high_c));
            Card {
                detail: format!("{} · {low} / {high}", sky(weather.code)),
                // Where now is between today's lowest and highest.
                bar: Some(((weather.temp_c - weather.low_c) / span).clamp(0.0, 1.0)),
                ..plain("Weather", degrees(weather.temp_c))
            }
        }
        Pick::Date => Card {
            detail: today.format("%a · %b").to_string(),
            ..plain("Date", today.day().to_string())
        },
        Pick::Battery => {
            let (level, charging) = sensors.battery?;
            Card {
                detail: if charging { "Charging" } else { "On battery" }.to_string(),
                hot: !charging && level <= LOW_BATTERY,
                bar: Some(f32::from(level.min(100)) / 100.0),
                ..plain("Battery", format!("{level}%"))
            }
        }
        // Nothing here tells how much of the AI limits is left.
        Pick::AiUsage => return None,
    })
}

/// RAM's or VRAM's card: the share of it in use, and how many of its gigabytes.
fn memory(card: Card, used: u64, total: u64) -> Option<Card> {
    if total == 0 {
        return None;
    }
    let share = (used as f64 / total as f64).clamp(0.0, 1.0) as f32;
    let in_use = percent(share);
    let gigabytes = |bytes: u64| bytes as f64 / f64::from(1u32 << 30);
    Some(Card {
        value: format!("{in_use}%"),
        detail: format!("{:.1} of {:.0} GB", gigabytes(used), gigabytes(total)),
        hot: in_use >= FULL_PERCENT,
        bar: Some(share),
        ..card
    })
}

fn percent(share: f32) -> u32 {
    (share * 100.0).round() as u32
}

fn megabits(bytes_a_second: u64) -> f32 {
    bytes_a_second as f32 * 8.0 / 1_000_000.0
}

fn keep(samples: &mut VecDeque<f32>, sample: f32) {
    if samples.len() >= History::SAMPLES {
        samples.pop_front();
    }
    samples.push_back(if sample.is_finite() {
        sample.max(0.0)
    } else {
        0.0
    });
}

/// The samples as parts of the graph's height: of `top`, or of the highest sample once one passes it.
fn graph(samples: &VecDeque<f32>, top: f32) -> Vec<f32> {
    let top = samples.iter().copied().fold(top, f32::max);
    samples
        .iter()
        .map(|sample| (sample / top).clamp(0.0, 1.0))
        .collect()
}
