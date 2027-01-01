// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The picks as cards ready to draw (`casa.rs`), the samples behind their graphs, and how the panel writes what this PC
//! does (`pannelli.rs`, `theme.rs`).

use std::collections::VecDeque;

use chrono::{Datelike, NaiveDate};

use super::pill::{MAX_PICKS, possible};
use super::{Card, Disk, Heat, Pick, Sensors, tint};

/// From these on a card is drawn in the warning colour. The temperatures (°C) are LiquidNotch's default alarms.
const CPU_HOT_C: f32 = 90.0;
const GPU_HOT_C: f32 = 85.0;
const FULL_PERCENT: u32 = 90;
const LOW_BATTERY: u8 = 20;
/// The lowest tops of the graphs of watts and of the network (Mb/s), which grow with a sample above them.
const WATTS_TOP: f32 = 100.0;
const NETWORK_TOP: f32 = 8.0;

/// The weather now, for its card and the pill. Temperatures in °C.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherNow {
    pub temp_c: f32,
    /// Today's lowest and highest.
    pub low_c: f32,
    pub high_c: f32,
    /// The sky as a WMO weather code, as Open-Meteo gives it.
    pub code: u8,
    pub is_day: bool,
    /// Not renewed for a long while (offline): shown as old.
    pub stale: bool,
}

/// What there is of the saved city's weather.
#[derive(Debug, Clone, Copy)]
pub enum Weather<'a> {
    /// No city is saved, so nothing is asked of anyone.
    NoCity,
    /// Not read yet, or not reachable.
    Unknown,
    Known(&'a WeatherNow),
}

impl<'a> From<Option<&'a WeatherNow>> for Weather<'a> {
    fn from(now: Option<&'a WeatherNow>) -> Self {
        now.map_or(Weather::Unknown, Weather::Known)
    }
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

/// The Phosphor icon of a sky and its colour.
pub fn sky_icon(code: u8, is_day: bool) -> (&'static str, [u8; 3]) {
    let pale = [235, 240, 255];
    match code {
        0 if is_day => ("sun", tint::YELLOW),
        0 => ("moon-stars", [206, 200, 255]),
        1 | 2 if is_day => ("cloud-sun", pale),
        1 | 2 => ("cloud-moon", pale),
        45 | 48 => ("cloud-fog", pale),
        51..=57 | 61..=67 | 80..=82 => ("cloud-rain", pale),
        71..=77 | 85 | 86 => ("cloud-snow", pale),
        95.. => ("cloud-lightning", pale),
        _ => ("cloud", pale),
    }
}

/// An hour of the forecast: "14:00", or "2 PM" on a 12-hour clock.
pub fn hour_label(hour: u8, twelve: bool) -> String {
    if twelve {
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{} {half}", (hour + 11) % 12 + 1)
    } else {
        format!("{hour}:00")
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

    /// The network's samples as parts of its graph on the System page.
    pub fn network_graph(&self) -> Vec<f32> {
        graph(&self.network, 1.0)
    }
}

/// The cards of `picks` in their order, ready to draw. The temperature and the load of one chip make one card, the
/// first of the two deciding what it shows large, and a pick that this PC cannot read has none; the weather one says
/// that there is no city or no forecast. Temperatures are in °F with `fahrenheit` (the imperial units of the settings).
pub fn cards<'a>(
    picks: &[Pick],
    sensors: &Sensors,
    history: &History,
    weather: impl Into<Weather<'a>>,
    today: NaiveDate,
    fahrenheit: bool,
) -> Vec<Card> {
    let weather = weather.into();
    let mut seen: Vec<Pick> = Vec::new();
    picks
        .iter()
        .copied()
        .filter(|&pick| possible(pick, sensors))
        .filter(|&pick| {
            let new = !seen.contains(&chip(pick));
            seen.push(chip(pick));
            new
        })
        .filter_map(|pick| card(pick, picks, sensors, history, weather, today, fahrenheit))
        .take(MAX_PICKS)
        .collect()
}

/// The graphics card's and the processor's temperatures in the header of the open panel: without a graphics card the
/// first is "--", and without MSI Afterburner the second is the processor's load.
pub fn heat(sensors: &Sensors, fahrenheit: bool) -> [Heat; 2] {
    let gpu = match &sensors.gpu {
        Some(gpu) => Heat {
            label: "GPU",
            value: degrees(gpu.temp_c, fahrenheit),
            tint: tint::gpu(gpu.temp_c.round() as i32),
        },
        None => Heat {
            label: "GPU",
            value: if sensors.gpu_asleep { "off" } else { "--" }.to_string(),
            tint: tint::GREY,
        },
    };
    let cpu = match sensors.cpu_temp_c {
        Some(temp) => Heat {
            label: "CPU",
            value: degrees(temp, fahrenheit),
            tint: tint::cpu(temp.round() as i32),
        },
        None => Heat {
            label: "CPU",
            value: format!("{}%", percent(sensors.cpu_load)),
            tint: [235, 235, 245],
        },
    };
    [gpu, cpu]
}

/// A program's share of the processors, 0..=1: "4.5%" below 10, "45%" from there.
pub fn share_text(share: f32) -> String {
    let percent = share * 100.0;
    if percent < 9.95 {
        format!("{percent:.1}%")
    } else {
        format!("{percent:.0}%")
    }
}

/// A program's memory: "1.5 GB" from 1000 MB, else "640 MB".
pub fn memory_text(bytes: u64) -> String {
    let megabytes = bytes as f64 / f64::from(1u32 << 20);
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{megabytes:.0} MB")
    }
}

/// A network speed of the System page: "12.3 Mb", "940 Mb".
pub fn speed_text(bytes_a_second: u64) -> String {
    let speed = megabits(bytes_a_second);
    if speed >= 100.0 {
        format!("{speed:.0} Mb")
    } else {
        format!("{speed:.1} Mb")
    }
}

/// "C: 412 GB" free; the System page shows each disk for four seconds in turn.
pub fn drive_text(disk: &Disk) -> String {
    format!("{} {:.0} GB", disk.name, gigabytes(disk.free))
}

fn card(
    pick: Pick,
    picks: &[Pick],
    sensors: &Sensors,
    history: &History,
    weather: Weather,
    today: NaiveDate,
    fahrenheit: bool,
) -> Option<Card> {
    let plain = |title: &'static str, icon: &'static str, value: String| Card {
        pick,
        title,
        icon,
        value,
        unit: "",
        tint: tint::WHITE,
        detail: String::new(),
        extra: String::new(),
        hot: false,
        graph: Vec::new(),
        bar: None,
        sky: None,
        range: None,
        ask_city: false,
    };
    Some(match pick {
        Pick::GpuTemp | Pick::GpuLoad => {
            if sensors.gpu_asleep {
                return Some(Card {
                    tint: tint::GREY,
                    detail: "Asleep to save battery".to_string(),
                    ..plain("GPU", "graphics-card", "off".to_string())
                });
            }
            let gpu = sensors.gpu.as_ref()?;
            let load = gpu.load.clamp(0.0, 1.0);
            let usage = format!("{}%", percent(load));
            let [heat, _] = heat(sensors, fahrenheit);
            let card = if pick == Pick::GpuTemp {
                Card {
                    tint: heat.tint,
                    detail: format!("Usage {usage}"),
                    hot: gpu.temp_c.round() >= GPU_HOT_C,
                    ..plain("GPU", "graphics-card", heat.value)
                }
            } else {
                // A graphics card at full load is no warning: games do that.
                Card {
                    detail: heat.value,
                    ..plain("GPU", "graphics-card", usage)
                }
            };
            let extra = if !picks.contains(&Pick::GpuWatts) && gpu.watts > 0.0 {
                format!(" · {:.0} W", gpu.watts)
            } else {
                String::new()
            };
            Card {
                extra,
                graph: graph(&history.gpu, 1.0),
                bar: Some(load),
                ..card
            }
        }
        Pick::CpuTemp | Pick::CpuLoad => {
            let load = sensors.cpu_load.clamp(0.0, 1.0);
            let used = percent(load);
            let usage = format!("{used}%");
            let full = used >= FULL_PERCENT;
            let [_, heat] = heat(sensors, fahrenheit);
            let (value, colour, detail, hot) = match sensors.cpu_temp_c {
                Some(temp) if pick == Pick::CpuTemp => {
                    let hot = temp.round() >= CPU_HOT_C;
                    (heat.value, heat.tint, format!("Usage {usage}"), hot)
                }
                Some(_) => (usage, tint::share(used), heat.value, full),
                // Without MSI Afterburner there is only the load.
                None => (usage, tint::share(used), "CPU load".to_string(), full),
            };
            Card {
                tint: colour,
                detail,
                hot,
                graph: graph(&history.cpu, 1.0),
                bar: Some(load),
                ..plain("CPU", "cpu", value)
            }
        }
        Pick::Ram => {
            if sensors.ram_total == 0 {
                return None;
            }
            let used = memory_load(sensors.ram_used, sensors.ram_total);
            Card {
                tint: tint::share(used),
                detail: of_gigabytes(sensors.ram_used, sensors.ram_total),
                hot: used >= FULL_PERCENT,
                bar: Some(used as f32 / 100.0),
                ..plain("RAM", "memory", format!("{used}%"))
            }
        }
        Pick::Vram => {
            let gpu = sensors.gpu.as_ref().filter(|gpu| gpu.vram_total > 0)?;
            let share = share_of(gpu.vram_used, gpu.vram_total);
            let used = percent(share);
            Card {
                tint: tint::share(used),
                detail: of_gigabytes(gpu.vram_used, gpu.vram_total),
                hot: used >= FULL_PERCENT,
                bar: Some(share),
                ..plain("VRAM", "stack", format!("{used}%"))
            }
        }
        Pick::GpuWatts => {
            // Cards that tell no power draw read zero.
            let gpu = sensors.gpu.as_ref().filter(|gpu| gpu.watts > 0.0)?;
            Card {
                unit: "W",
                detail: gpu.name.clone(),
                graph: graph(&history.watts, WATTS_TOP),
                ..plain("GPU power", "lightning", format!("{:.0}", gpu.watts))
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
                ..plain("Network", "arrows-down-up", rate(sensors.net_down))
            }
        }
        Pick::Weather => {
            let empty = plain("Weather", "cloud-sun", String::new());
            match weather {
                Weather::NoCity => Card {
                    detail: "Choose\na city".to_string(),
                    ask_city: true,
                    ..empty
                },
                Weather::Unknown => Card {
                    detail: "No\nweather".to_string(),
                    ..empty
                },
                Weather::Known(now) => {
                    let (name, colour) = sky_icon(now.code, now.is_day);
                    let span = (now.high_c - now.low_c).max(1.0);
                    let low = degrees(now.low_c, fahrenheit);
                    let high = degrees(now.high_c, fahrenheit);
                    let card = Card {
                        icon: "",
                        value: degrees(now.temp_c, fahrenheit),
                        detail: sky(now.code).to_string(),
                        // Where now is between today's lowest and highest.
                        bar: Some(((now.temp_c - now.low_c) / span).clamp(0.0, 1.0)),
                        sky: Some((name, colour)),
                        range: Some((low, high)),
                        ..empty
                    };
                    if now.stale {
                        // Old weather says so, in grey.
                        Card {
                            detail: format!("{} · old", card.detail),
                            tint: tint::GREY,
                            sky: Some((name, tint::GREY)),
                            ..card
                        }
                    } else {
                        card
                    }
                }
            }
        }
        Pick::Date => Card {
            detail: today.format("%a · %b").to_string(),
            ..plain("Date", "calendar-blank", today.day().to_string())
        },
        Pick::Battery => {
            let (level, charging) = sensors.battery?;
            Card {
                tint: battery_tint(level, charging),
                detail: if charging { "Charging" } else { "On battery" }.to_string(),
                hot: !charging && level <= LOW_BATTERY,
                bar: Some(f32::from(level.min(100)) / 100.0),
                ..plain(
                    "Battery",
                    battery_icon(level, charging),
                    format!("{level}%"),
                )
            }
        }
        // Nothing here tells how much of the AI limits is left.
        Pick::AiUsage => return None,
    })
}

/// The chip that a pick reads, by its temperature pick.
pub(super) fn chip(pick: Pick) -> Pick {
    match pick {
        Pick::GpuLoad => Pick::GpuTemp,
        Pick::CpuLoad => Pick::CpuTemp,
        other => other,
    }
}

/// "62°", or in °F: whole degrees, converted as the forecast's are.
pub(super) fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let shown = if fahrenheit {
        celsius * 1.8 + 32.0
    } else {
        celsius
    };
    format!("{}°", shown.round() as i32)
}

/// A share 0..=1 in whole percent.
pub(super) fn percent(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 100.0).round() as u32
}

pub(super) fn share_of(used: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (used as f64 / total as f64).clamp(0.0, 1.0) as f32
}

/// RAM's load in percent as Windows tells it (`dwMemoryLoad`): whole, rounded down.
pub(super) fn memory_load(used: u64, total: u64) -> u32 {
    used.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0) as u32
}

pub(super) fn megabits(bytes_a_second: u64) -> f32 {
    bytes_a_second as f32 * 8.0 / 1_000_000.0
}

pub(super) fn battery_icon(level: u8, charging: bool) -> &'static str {
    match level {
        _ if charging => "battery-charging",
        0..=20 => "battery-low",
        21..=60 => "battery-medium",
        61..=90 => "battery-high",
        _ => "battery-full",
    }
}

pub(super) fn battery_tint(level: u8, charging: bool) -> [u8; 3] {
    if charging {
        tint::GREEN
    } else if level <= LOW_BATTERY {
        tint::ORANGE
    } else {
        tint::WHITE
    }
}

fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

/// "7.9 of 16 GB".
fn of_gigabytes(used: u64, total: u64) -> String {
    format!("{:.1} of {:.0} GB", gigabytes(used), gigabytes(total))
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
