// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! What the pill shows next to the clock (`voci.rs`): the picks as icons and short texts, ready to draw.

use chrono::NaiveDate;
use serde_json::Value;

use super::cards::{
    Weather, battery_icon, battery_tint, chip, degrees, heat, megabits, memory_load, percent,
    share_of, sky_icon,
};
use super::limits::{AgentUsage, UsageWindow};
use super::{Pick, Sensors, tint};

/// The size of its text; a chip's name is smaller.
pub const SIZE: f32 = 14.5;
const LABEL: f32 = 0.70;
/// The AI pick's double ring.
const RING: f32 = 23.0;

/// The picks of a new install, and the most that stay.
pub const DEFAULT_PICKS: [Pick; 3] = [Pick::GpuTemp, Pick::CpuTemp, Pick::Weather];
pub const MAX_PICKS: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum Glyph {
    /// A Phosphor icon by its name; one that ends in "!" is its bold stroke alone, for small signs.
    Icon(&'static str),
    Text(String),
    /// An AI agent's quota as a double ring: the counting window outside, the second one inside. With `left`, the
    /// rings are filled with what is left.
    Ring {
        outer: Quota,
        inner: Option<Quota>,
        left: bool,
    },
}

/// One ring of a quota: how much of it is filled, and the share used, which colours it; both 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quota {
    pub fill: f32,
    pub used: f32,
}

/// One icon or text, with the space that parts it from the one before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub glyph: Glyph,
    pub size: f32,
    pub tint: [u8; 3],
    /// 0..=1.
    pub alpha: f32,
    pub before: f32,
}

/// What a picker calls the pick, and its icon.
pub fn offered(pick: Pick) -> (&'static str, &'static str) {
    match pick {
        Pick::GpuTemp => ("GPU temperature", "thermometer-hot"),
        Pick::CpuTemp => ("CPU temperature", "thermometer-simple"),
        Pick::GpuLoad => ("GPU load", "graphics-card"),
        Pick::CpuLoad => ("CPU load", "cpu"),
        Pick::Ram => ("RAM", "memory"),
        Pick::Vram => ("VRAM", "stack"),
        Pick::GpuWatts => ("GPU watts", "lightning"),
        Pick::Network => ("Network", "arrows-down-up"),
        Pick::Weather => ("Weather", "cloud-sun"),
        Pick::Date => ("Date", "calendar-blank"),
        Pick::Battery => ("Battery", "battery-high"),
        Pick::AiUsage => ("AI agent", "robot"),
    }
}

/// Puts the pick in or takes it out, as one click does: a new one goes last, and no more than `MAX_PICKS` stay.
pub fn toggle(picks: &mut Vec<Pick>, pick: Pick) {
    match picks.iter().position(|&other| other == pick) {
        Some(i) => {
            picks.remove(i);
        }
        None if picks.len() < MAX_PICKS => picks.push(pick),
        None => {}
    }
}

/// The picks of the settings' `notch.picks`: the default ones where there are none.
pub fn saved(names: &Value) -> Vec<Pick> {
    names.as_array().map_or_else(
        || DEFAULT_PICKS.to_vec(),
        |names| {
            let named: Vec<Pick> = names
                .iter()
                .filter_map(|name| name.as_str().and_then(Pick::named))
                .collect();
            tidy(&named)
        },
    )
}

/// The picks of the settings without repeats, and no more than `MAX_PICKS` of them.
pub fn tidy(picks: &[Pick]) -> Vec<Pick> {
    let mut kept = Vec::new();
    for &pick in picks {
        if kept.len() < MAX_PICKS && !kept.contains(&pick) {
            kept.push(pick);
        }
    }
    kept
}

/// Whether this PC has what the pick reads, so that offering it makes sense.
pub fn possible(pick: Pick, sensors: &Sensors) -> bool {
    match pick {
        Pick::GpuTemp | Pick::GpuLoad | Pick::Vram | Pick::GpuWatts => {
            sensors.gpu.is_some() || sensors.gpu_asleep
        }
        Pick::Battery => sensors.battery.is_some(),
        // Nothing here tells how much of the AI limits is left.
        Pick::AiUsage => false,
        _ => true,
    }
}

/// The groups of pieces of the picks, in the person's order: what has nothing to say now leaves no gap, and a chip's two
/// picks side by side name it once. The AI pick has a group for each agent of `agents` that it shows. Temperatures are
/// in °F with `fahrenheit`.
pub fn pill<'a>(
    picks: &[Pick],
    sensors: &Sensors,
    weather: impl Into<Weather<'a>>,
    agents: &[AgentUsage],
    today: NaiveDate,
    fahrenheit: bool,
) -> Vec<Vec<Piece>> {
    let weather = weather.into();
    let mut picks = tidy(picks);
    // Without a forecast there is no weather: something useful takes its place.
    if !matches!(weather, Weather::Known(_))
        && !picks.contains(&Pick::Ram)
        && let Some(pick) = picks.iter_mut().find(|pick| **pick == Pick::Weather)
    {
        *pick = Pick::Ram;
    }
    // Without MSI Afterburner the temperature is the load: once is enough.
    if sensors.cpu_temp_c.is_none() && picks.contains(&Pick::CpuLoad) {
        picks.retain(|&pick| pick != Pick::CpuTemp);
    }
    picks.retain(|&pick| pick == Pick::AiUsage || ready(pick, sensors, weather));
    let mut groups: Vec<Vec<Piece>> = Vec::new();
    for (i, &pick) in picks.iter().enumerate() {
        if pick == Pick::AiUsage {
            groups.extend(agent_groups(agents));
            continue;
        }
        let mut pieces = pieces(pick, sensors, weather, today, fahrenheit);
        let twin = i > 0 && chip(picks[i - 1]) == chip(pick);
        match groups.last_mut() {
            Some(group) if twin => {
                // "GPU 52° 34%"
                pieces.remove(0);
                if let Some(first) = pieces.first_mut() {
                    first.before = 7.0;
                }
                group.append(&mut pieces);
            }
            _ => groups.push(pieces),
        }
    }
    groups
}

/// Each agent that the AI pick shows, as its rings (the session outside, the week inside) and the number that counts
/// now, named when there are two or more.
fn agent_groups(agents: &[AgentUsage]) -> Vec<Vec<Piece>> {
    let shown: Vec<&AgentUsage> = agents.iter().filter(|agent| agent.shown).collect();
    let named = shown.len() > 1;
    shown
        .into_iter()
        .filter_map(|agent| {
            let counting = agent.windows.get(agent.counting)?;
            let quota = |window: &UsageWindow| Quota {
                fill: window.fill,
                used: window.used,
            };
            let mut pieces = Vec::new();
            if named {
                let name = if agent.group.is_empty() {
                    &agent.name
                } else {
                    &agent.group
                };
                pieces.push(label(name));
            }
            pieces.push(Piece {
                glyph: Glyph::Ring {
                    outer: quota(counting),
                    inner: agent.windows.get(1).map(quota),
                    left: agent.left,
                },
                size: RING,
                tint: tint::WHITE,
                alpha: 1.0,
                before: 5.0,
            });
            let used = (counting.used * 100.0).round() as i32;
            let colour = if used >= 80 {
                tint::quota(used)
            } else {
                tint::WHITE
            };
            pieces.push(Piece {
                before: 5.0,
                ..number(counting.number.clone(), colour)
            });
            Some(pieces)
        })
        .collect()
}

/// Whether there is something to write now.
fn ready(pick: Pick, sensors: &Sensors, weather: Weather) -> bool {
    let gpu = sensors.gpu.as_ref();
    match pick {
        Pick::Weather => matches!(weather, Weather::Known(_)),
        Pick::Ram => sensors.ram_total > 0,
        Pick::Vram => gpu.is_some_and(|gpu| gpu.vram_total > 0),
        // Cards that tell no power draw read zero.
        Pick::GpuWatts => gpu.is_some_and(|gpu| gpu.watts > 0.0),
        _ => possible(pick, sensors),
    }
}

fn pieces(
    pick: Pick,
    sensors: &Sensors,
    weather: Weather,
    today: NaiveDate,
    fahrenheit: bool,
) -> Vec<Piece> {
    let share = |name: &str, percent: u32| {
        vec![
            label(name),
            number(format!("{percent}%"), tint::share(percent)),
        ]
    };
    let temperature = |i: usize| {
        let heats = heat(sensors, fahrenheit);
        let heat = &heats[i];
        vec![label(heat.label), number(heat.value.clone(), heat.tint)]
    };
    let gpu = sensors.gpu.as_ref();
    match pick {
        Pick::GpuTemp => temperature(0),
        Pick::CpuTemp => temperature(1),
        Pick::GpuLoad => share("GPU", percent(gpu.map_or(0.0, |gpu| gpu.load))),
        Pick::CpuLoad => share("CPU", percent(sensors.cpu_load)),
        Pick::Ram => share("RAM", memory_load(sensors.ram_used, sensors.ram_total)),
        Pick::Vram => {
            let vram = gpu.map_or(0.0, |gpu| share_of(gpu.vram_used, gpu.vram_total));
            share("VRAM", percent(vram))
        }
        Pick::GpuWatts => {
            let watts = gpu.map_or(0.0, |gpu| gpu.watts);
            vec![
                number(format!("{watts:.0}"), tint::WHITE),
                Piece {
                    before: 2.0,
                    ..label("W")
                },
            ]
        }
        Pick::Network => {
            let arrow = |name, before| Piece {
                size: SIZE * LABEL,
                alpha: 0.62,
                before,
                ..icon(name, tint::WHITE)
            };
            let rate = |bytes| Piece {
                before: 1.5,
                ..number(format!("{:.0}", megabits(bytes)), tint::WHITE)
            };
            vec![
                arrow("arrow-down!", 0.0),
                rate(sensors.net_down),
                arrow("arrow-up!", 6.0),
                rate(sensors.net_up),
            ]
        }
        Pick::Weather => {
            let Weather::Known(now) = weather else {
                return Vec::new();
            };
            let (name, colour) = sky_icon(now.code, now.is_day);
            let temp = degrees(now.temp_c, fahrenheit);
            if now.stale {
                vec![icon(name, tint::GREY), number(temp, tint::GREY)]
            } else {
                vec![icon(name, colour), number(temp, tint::WHITE)]
            }
        }
        Pick::Date => vec![Piece {
            size: SIZE * 0.9,
            alpha: 0.80,
            ..number(today.format("%a %-d %b").to_string(), tint::WHITE)
        }],
        Pick::Battery => {
            let Some((level, charging)) = sensors.battery else {
                return Vec::new();
            };
            let colour = battery_tint(level, charging);
            let text = if charging { tint::WHITE } else { colour };
            vec![
                icon(battery_icon(level, charging), colour),
                number(format!("{level}%"), text),
            ]
        }
        Pick::AiUsage => Vec::new(),
    }
}

fn label(text: &str) -> Piece {
    Piece {
        glyph: Glyph::Text(text.to_string()),
        size: SIZE * LABEL,
        tint: tint::WHITE,
        alpha: 0.62,
        before: 0.0,
    }
}

fn icon(name: &'static str, tint: [u8; 3]) -> Piece {
    Piece {
        glyph: Glyph::Icon(name),
        size: SIZE,
        tint,
        alpha: 1.0,
        before: 0.0,
    }
}

fn number(text: String, tint: [u8; 3]) -> Piece {
    Piece {
        glyph: Glyph::Text(text),
        size: SIZE,
        tint,
        alpha: 0.97,
        before: 4.0,
    }
}
