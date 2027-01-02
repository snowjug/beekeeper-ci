//! The notch panel's features by voice (`crate::panel`): this PC's figures, the panel's pages, one program's volume, the
//! output device, the quiet toggles and the pill's picks. The answers are figures and names more than words, and what
//! they tell of this PC stays on it (`shows_saved`).

use std::cmp::Reverse;

use serde_json::{Value, json};

use super::info::format_bytes;
use super::{ErrorKind, Outcome, Run, SystemError, focus, lock, scheduled, system, vetted};
use crate::commands::words::{format_number, title_case};
use crate::panel::{
    AppSound, CityProblem, Device, Gpu, Level, Media, Page, Pick, Sensors, limits, pill, weather,
};
use crate::processes::{RunningProcess, match_processes};

/// How long a change stays in view.
const CLOSE_AFTER_MS: u32 = 2_500;

/// How long the city that voice names is looked up.
const CITY_TIMEOUT_MS: u64 = 7_000;

fn card(
    run: &Run,
    tone: &str,
    icon: &str,
    title: &str,
    detail: Option<&str>,
    speech: String,
) -> Outcome {
    Outcome {
        cards: vec![run.status(tone, icon, title, detail)],
        speech: Some(speech),
        ..Outcome::default()
    }
}

/// A change that was made, said as its title.
fn done(run: &Run, icon: &str, title: &str) -> Outcome {
    Outcome {
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..card(run, "success", icon, title, None, format!("{title}."))
    }
}

/// A share of 0 to 1 in whole percent.
fn percent(share: f32) -> u8 {
    (share * 100.0).round().clamp(0.0, 100.0) as u8
}

fn degrees(temp: f32) -> i32 {
    temp.round() as i32
}

/// None where the card does not tell its power draw, which reads zero.
fn watts(gpu: &Gpu) -> Option<String> {
    (gpu.watts > 0.0).then(|| format!("{:.0} W", gpu.watts))
}

/// What the card tells of `parts`, as "61°C · 120 W"; None where it tells none.
fn joined<const N: usize>(parts: [Option<String>; N]) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// "6.1 GB / 8 GB".
fn share_of(used: u64, total: u64) -> String {
    format!("{} / {}", format_bytes(used), format_bytes(total))
}

/// Bytes a second as bits a second: "12", "Mb/s" and "megabits".
fn speed(bytes: u64) -> (String, &'static str, &'static str) {
    let bits = bytes as f64 * 8.0;
    let (value, unit, spoken) = if bits >= 1e6 {
        (bits / 1e6, "Mb/s", "megabits")
    } else {
        (bits / 1e3, "Kb/s", "kilobits")
    };
    (
        format_number(value, usize::from(value < 10.0)),
        unit,
        spoken,
    )
}

/// A figure's card title, the line under it and the words that are said.
type Figure = (String, Option<String>, String);
/// The card of a figure that this PC does not tell: its title and why.
type Missing = (&'static str, &'static str);

const NO_GPU: Missing = ("No GPU figures", "The graphics card does not tell them.");
const GPU_ASLEEP: Missing = ("The GPU is asleep", "It is powered down to save battery.");
const NO_GPU_POWER: Missing = ("GPU power unknown", "The graphics card does not tell it.");
const NO_CPU_TEMP: Missing = (
    "CPU temperature unknown",
    "It needs MSI Afterburner running.",
);
const NO_FIGURE: Missing = ("No figure", "Not available here.");
const NO_BATTERY: Missing = ("No battery here", "This PC has no battery.");

fn figure(stat: &str, sensors: &Sensors) -> Result<Figure, Missing> {
    let cpu = percent(sensors.cpu_load);
    let cpu_temp = sensors.cpu_temp_c.map(degrees);
    let gpu = sensors.gpu.as_ref();
    let no_gpu = if sensors.gpu_asleep {
        GPU_ASLEEP
    } else {
        NO_GPU
    };
    Ok(match stat {
        "gpu-temp" => {
            let gpu = gpu.ok_or(no_gpu)?;
            let temp = degrees(gpu.temp_c);
            (
                format!("GPU {temp}°C"),
                joined([Some(format!("{}%", percent(gpu.load))), watts(gpu)]),
                format!("GPU {temp} degrees."),
            )
        }
        "gpu-load" => {
            let gpu = gpu.ok_or(no_gpu)?;
            let load = percent(gpu.load);
            (
                format!("GPU {load}%"),
                joined([Some(format!("{}°C", degrees(gpu.temp_c))), watts(gpu)]),
                format!("GPU at {load} percent."),
            )
        }
        "gpu" => {
            let gpu = gpu.ok_or(no_gpu)?;
            let (load, temp) = (percent(gpu.load), degrees(gpu.temp_c));
            let memory = (gpu.vram_total > 0)
                .then(|| format!("VRAM {}", share_of(gpu.vram_used, gpu.vram_total)));
            (
                format!("GPU {load}% · {temp}°C"),
                joined([memory, watts(gpu)]),
                format!("GPU at {load} percent, {temp} degrees."),
            )
        }
        "gpu-power" => {
            let gpu = gpu.ok_or(no_gpu)?;
            let power = watts(gpu).ok_or(NO_GPU_POWER)?;
            (
                format!("GPU {power}"),
                Some(format!(
                    "{}% · {}°C",
                    percent(gpu.load),
                    degrees(gpu.temp_c)
                )),
                format!("GPU {:.0} watts.", gpu.watts),
            )
        }
        "vram" => {
            let gpu = gpu.filter(|gpu| gpu.vram_total > 0).ok_or(no_gpu)?;
            let (used, total) = (gpu.vram_used, gpu.vram_total);
            (
                format!("VRAM {}", share_of(used, total)),
                Some(format!("{}%", percent((used as f64 / total as f64) as f32))),
                format!("VRAM {} of {}.", format_bytes(used), format_bytes(total)),
            )
        }
        "ram" => {
            let (used, total) = (sensors.ram_used, sensors.ram_total);
            if total == 0 {
                return Err(NO_FIGURE);
            }
            (
                format!("RAM {}", share_of(used, total)),
                Some(format!("{}%", percent((used as f64 / total as f64) as f32))),
                format!("RAM {} of {}.", format_bytes(used), format_bytes(total)),
            )
        }
        "cpu-temp" => {
            let temp = cpu_temp.ok_or(NO_CPU_TEMP)?;
            (
                format!("CPU {temp}°C"),
                Some(format!("{cpu}%")),
                format!("CPU {temp} degrees."),
            )
        }
        "cpu-load" => (
            format!("CPU {cpu}%"),
            cpu_temp.map(|temp| format!("{temp}°C")),
            format!("CPU at {cpu} percent."),
        ),
        "cpu" => match cpu_temp {
            Some(temp) => (
                format!("CPU {cpu}% · {temp}°C"),
                None,
                format!("CPU at {cpu} percent, {temp} degrees."),
            ),
            None => (
                format!("CPU {cpu}%"),
                None,
                format!("CPU at {cpu} percent."),
            ),
        },
        "temps" => match (cpu_temp, gpu.map(|gpu| degrees(gpu.temp_c))) {
            (Some(processor), Some(card)) => (
                format!("CPU {processor}°C · GPU {card}°C"),
                None,
                format!("CPU {processor} degrees, GPU {card}."),
            ),
            (Some(processor), None) => (
                format!("CPU {processor}°C"),
                None,
                format!("CPU {processor} degrees."),
            ),
            (None, Some(card)) => (
                format!("GPU {card}°C"),
                Some(format!("CPU: {}", NO_CPU_TEMP.1)),
                format!("GPU {card} degrees."),
            ),
            (None, None) => return Err(NO_CPU_TEMP),
        },
        "network" => {
            let (down, down_unit, down_spoken) = speed(sensors.net_down);
            let (up, up_unit, up_spoken) = speed(sensors.net_up);
            (
                format!("↓ {down} {down_unit} · ↑ {up} {up_unit}"),
                None,
                format!("Down {down} {down_spoken} a second, up {up} {up_spoken}."),
            )
        }
        _ => return Err(NO_FIGURE),
    })
}

/// "How hot is my GPU": a figure of this PC, now.
pub(super) fn pc_stats(slots: &Value, run: &Run) -> Outcome {
    let stat = slots["stat"].as_str().unwrap_or_default();
    if let Some(by) = stat.strip_prefix("busiest-") {
        return busiest(by == "memory", run);
    }
    let sensors = match run.platform.sensors() {
        Ok(sensors) => sensors,
        Err(error) => return run.failure("read your PC's figures", &error),
    };
    // Reading them takes a moment, in which Esc or "stop" may have come.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let icon = if stat == "network" { "globe" } else { "cpu" };
    match figure(stat, &sensors) {
        Ok((title, detail, speech)) => {
            card(run, "neutral", icon, &title, detail.as_deref(), speech)
        }
        Err((title, why)) => card(run, "warning", icon, title, Some(why), format!("{title}.")),
    }
}

/// How many programs the card of the busiest ones names.
const BUSIEST_SHOWN: usize = 3;

/// "Which app is using the most": the busiest programs, with a button that asks the first to close.
fn busiest(by_memory: bool, run: &Run) -> Outcome {
    let mut programs = match run.platform.busiest_programs() {
        Ok(programs) => programs,
        Err(error) => return run.failure("see which programs are busy", &error),
    };
    // Windows' own and Beekeeper are never offered to be closed.
    programs.retain(|program| !program.protected);
    // Reading them takes a moment, in which Esc or "stop" may have come.
    if run.ticket.ended() {
        return Outcome::default();
    }
    if by_memory {
        programs.sort_by_key(|program| Reverse(program.memory));
    }
    let Some(first) = programs.first() else {
        let (title, why) = NO_FIGURE;
        return card(run, "warning", "cpu", title, Some(why), format!("{title}."));
    };
    // An interpreter's row names its process ("Python · 1234"), which is not read out.
    let name = spoken_name(&first.name);
    let (used, speech) = if by_memory {
        let used = format_bytes(first.memory);
        let speech = format!("{name} uses the most memory: {used}.");
        (used, speech)
    } else {
        let used = format!("{}%", percent(first.cpu));
        let busy = percent(first.cpu);
        let speech = format!("{name} is the busiest, at {busy} percent.");
        (used, speech)
    };
    let detail = programs
        .iter()
        .take(BUSIEST_SHOWN)
        .map(|program| {
            let cpu = percent(program.cpu);
            let memory = format_bytes(program.memory);
            format!("{} {cpu}% {memory}", spoken_name(&program.name))
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let mut content = json!({
        "tone": "neutral",
        "icon": "cpu",
        "title": format!("{name} · {used}"),
        "detail": detail,
    });
    // As a click on its row in the panel: it is asked to close, never ended. One interpreter of several is closed from
    // its row alone, as its name would close them all.
    if name == first.name {
        let (label, text) = (format!("Close {name}"), format!("close {name}"));
        content["actions"] = json!([{ "type": "command", "label": label, "text": text }]);
    }
    let card = run.card("status", content);
    Outcome {
        cards: vec![card],
        speech: Some(speech),
        ..Outcome::default()
    }
}

fn spoken_name(name: &str) -> &str {
    name.split(" · ").next().unwrap_or(name)
}

/// The card of what this PC's panel does, where the app has none.
fn no_panel(run: &Run) -> Outcome {
    let title = "No panel here";
    let speech = "The panel isn't available here.".to_string();
    card(
        run,
        "warning",
        "dashboard",
        title,
        Some("Not available here."),
        speech,
    )
}

/// The panel opens at this page and is the answer: the bar makes way for it.
fn open_page(page: Page, name: &str, run: &Run) -> Outcome {
    // Esc, "stop" or a newer request ended this one: nothing more is shown for it.
    if run.ticket.ended() {
        return Outcome::default();
    }
    if !run.platform.show_panel(page) {
        return no_panel(run);
    }
    Outcome {
        cards: vec![run.status("success", "dashboard", name, None)],
        close_now: true,
        aside: true,
        ..Outcome::default()
    }
}

/// "Show my music", "close the panel", "pin the notch".
pub(super) fn show_panel(slots: &Value, run: &Run) -> Outcome {
    let (page, name) = match slots["page"].as_str() {
        Some("controls") => (Page::Controls, "Controls"),
        Some("media") => (Page::Media, "Media"),
        Some("system") => (Page::System, "System"),
        Some("timer") => (Page::Timer, "Timer"),
        Some("agents") => (Page::Agents, "AI agents"),
        _ => (Page::Home, "Home"),
    };
    // Esc, "stop" or a newer request ended this one: nothing more is done for it.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let (did, title) = match slots["action"].as_str() {
        Some("close") => (run.platform.close_panel(), "Panel closed"),
        Some("pin") => (run.platform.pin_panel(true), "Panel pinned"),
        Some("unpin") => (run.platform.pin_panel(false), "Panel unpinned"),
        Some("settings") => {
            if !run.platform.open_panel_settings() {
                return no_panel(run);
            }
            return Outcome {
                cards: vec![run.status("success", "dashboard", "Notch settings", None)],
                close_now: true,
                aside: true,
                ..Outcome::default()
            };
        }
        _ => return open_page(page, name, run),
    };
    if did {
        done(run, "dashboard", title)
    } else {
        no_panel(run)
    }
}

/// "Set my weather city to Pune": looked up and saved, as the panel's city field does.
pub(super) fn weather_city(slots: &Value, run: &Run) -> Outcome {
    let typed = slots["city"].as_str().unwrap_or_default().trim();
    if typed.is_empty() || run.ticket.ended() {
        return Outcome::default();
    }
    let get = |url: &str| run.platform.get_json(url, CITY_TIMEOUT_MS).ok();
    let city = title_case(typed);
    let (title, why) = match weather::lookup(typed, &get) {
        Ok(()) if run.ticket.ended() => return Outcome::default(),
        Ok(()) if run.platform.set_weather_city(&city) => {
            return done(run, "dashboard", &format!("Weather city: {city}"));
        }
        Ok(()) => ("Couldn't save the city", "The setting could not be saved."),
        Err(CityProblem::Offline) => ("Couldn't look the city up", "Can't connect, try again."),
        Err(_) => ("City not found", "Try the full name, or City, Country."),
    };
    card(
        run,
        "warning",
        "dashboard",
        title,
        Some(why),
        format!("{title}."),
    )
}

/// "Spotify.exe" is "Spotify".
fn program(name: &str) -> &str {
    match name.rfind('.') {
        Some(at) if name[at..].eq_ignore_ascii_case(".exe") => &name[..at],
        _ => name,
    }
}

/// A program's name as a card shows it: "spotify.exe" is "Spotify", and one with capitals is kept.
fn shown(name: &str) -> String {
    let name = program(name);
    if name.chars().any(char::is_uppercase) {
        name.to_string()
    } else {
        title_case(name)
    }
}

/// Names that people say for programs that the mixer calls otherwise.
const SAID_AS: [(&str, &str); 7] = [
    ("code", "vs code"),
    ("visual code", "vs code"),
    ("visual studio code", "vs code"),
    ("edge browser", "edge"),
    ("microsoft edge", "edge"),
    ("ms edge", "edge"),
    ("obs", "obs studio"),
];

/// The mixer's programs that the name means, found as "close" finds the running ones.
pub(super) fn sounds_of<'a>(name: &str, sounds: &'a [AppSound]) -> Vec<&'a AppSound> {
    let name = SAID_AS
        .iter()
        .find(|(said, _)| *said == name)
        .map_or(name, |&(_, own)| own);
    let programs: Vec<RunningProcess> = sounds
        .iter()
        .map(|sound| RunningProcess {
            pid: sound.pid,
            name: program(&sound.name).to_string(),
            title: sound.name.clone(),
        })
        .collect();
    let found = match_processes(name, &programs, std::process::id());
    sounds
        .iter()
        .filter(|sound| found.matches.iter().any(|one| one.pid == sound.pid))
        .collect()
}

/// No program of that name is in the mixer: those that are, are named.
fn silent(wanted: &str, sounds: &[AppSound], run: &Run) -> Outcome {
    let title = format!("{} has no sound now", title_case(wanted));
    let mut others: Vec<String> = Vec::new();
    for sound in sounds {
        let name = shown(&sound.name);
        if !others.contains(&name) {
            others.push(name);
        }
    }
    others.truncate(4);
    let detail = (!others.is_empty()).then(|| others.join(" · "));
    let speech = format!("{title}.");
    card(run, "neutral", "volume", &title, detail.as_deref(), speech)
}

/// A new level of a sound that is set, turned up or down, muted or unmuted, and how it is then. `set` unmutes above
/// zero, as the panel's sliders do; `level_only` leaves the mute, so that turning a muted sound down never lets it
/// sound, or hear, for a moment.
fn adjust(
    slots: &Value,
    sound: Level,
    set: impl Fn(f32) -> Result<(), SystemError>,
    level_only: impl Fn(f32) -> Result<(), SystemError>,
    mute: impl Fn(bool) -> Result<(), SystemError>,
) -> Result<Level, SystemError> {
    let Level { level, muted } = sound;
    Ok(match slots["action"].as_str() {
        Some(action @ ("mute" | "unmute")) => {
            let muted = action == "mute";
            mute(muted)?;
            Level { level, muted }
        }
        Some("set") => {
            let wanted = slots["percent"].as_f64().unwrap_or_default() / 100.0;
            let level = wanted.clamp(0.0, 1.0) as f32;
            set(level)?;
            Level {
                level,
                muted: muted && percent(level) == 0,
            }
        }
        Some("step") => {
            let up = slots["direction"] != "down";
            let by = slots["amount"].as_f64().unwrap_or(10.0) / 100.0;
            let level = f64::from(level) + if up { by } else { -by };
            let level = level.clamp(0.0, 1.0) as f32;
            if muted && !up {
                level_only(level)?;
            } else {
                set(level)?;
                // Turning it up is to hear it, as with the volume keys.
                if muted {
                    mute(false)?;
                }
            }
            Level {
                level,
                muted: muted && !up,
            }
        }
        _ => sound,
    })
}

/// "Mute Spotify", "turn Chrome down": one program's own volume.
pub(super) fn app_volume(slots: &Value, run: &Run) -> Outcome {
    let action = slots["action"].as_str().unwrap_or("get");
    let changing = action != "get";
    if changing && let Some(refused) = run.refused_now() {
        return refused;
    }
    let wanted = slots["app"].as_str().unwrap_or_default();
    let doing = format!(
        "{} the volume of {}",
        if changing { "change" } else { "read" },
        title_case(wanted)
    );
    let sounds = match run.platform.app_sounds() {
        Ok(sounds) => sounds,
        Err(error) => return run.failure(&doing, &error),
    };
    // A model's step changes only what Guardian judged it by.
    let ours: Vec<&AppSound> = sounds_of(wanted, &sounds)
        .into_iter()
        .filter(|sound| vetted(slots, &sound.name))
        .collect();
    let Some(first) = ours.first() else {
        return silent(wanted, &sounds, run);
    };
    // Listing them takes a moment, in which Esc, "stop" or read-only mode may have come.
    if changing && let Some(refused) = run.refused_now() {
        return refused;
    }
    let mut now = first.sound;
    for (at, sound) in ours.iter().enumerate() {
        let pid = sound.pid;
        let changed = adjust(
            slots,
            sound.sound,
            |level| run.platform.set_app_volume(pid, level),
            |level| run.platform.set_app_level(pid, level),
            |muted| run.platform.set_app_muted(pid, muted),
        );
        match changed {
            Ok(level) if at == 0 => now = level,
            Ok(_) => {}
            Err(error) => return run.failure(&doing, &error),
        }
    }
    let name = shown(&first.name);
    let level = percent(now.level);
    let (title, speech) = if now.muted {
        (format!("{name} muted"), format!("{name} muted."))
    } else if action == "unmute" {
        let speech = format!("{name} unmuted, {level} percent.");
        (format!("{name} {level}%"), speech)
    } else {
        (
            format!("{name} {level}%"),
            format!("{name} {level} percent."),
        )
    };
    let icon = if now.muted || level == 0 {
        "mute"
    } else {
        "volume"
    };
    let tone = if changing { "success" } else { "neutral" };
    Outcome {
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..card(run, tone, icon, &title, None, speech)
    }
}

/// Kinds of outputs: a device named with any word of a kind is of it.
const KINDS: [&[&str]; 3] = [
    &[
        "headphone",
        "headset",
        "earphone",
        "earbud",
        "bud",
        "airpod",
    ],
    &["speaker"],
    &["tv", "television", "hdmi", "monitor", "display"],
];

/// The words of a device's name, each in its singular.
fn name_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.strip_suffix('s').unwrap_or(word).to_string())
        .collect()
}

/// The first output whose name has every word (or one of its kind), the one that plays before the others.
fn fitting<'a>(words: &[String], outputs: &'a [Device]) -> Option<&'a Device> {
    let fits = |device: &&Device| {
        let named = name_words(&device.name);
        !words.is_empty()
            && words.iter().all(|word| {
                named.contains(word)
                    || KINDS.iter().any(|kind| {
                        kind.contains(&word.as_str())
                            && named.iter().any(|one| kind.contains(&one.as_str()))
                    })
            })
    };
    outputs
        .iter()
        .filter(fits)
        .find(|device| device.current)
        .or_else(|| outputs.iter().find(fits))
}

/// The output that the words name: by its whole name, else by its words, else with how it is connected left out
/// ("bluetooth headphones").
fn output_named<'a>(wanted: &str, outputs: &'a [Device]) -> Option<&'a Device> {
    let whole = |device: &&Device| device.name.eq_ignore_ascii_case(wanted);
    let mut words = name_words(wanted);
    outputs
        .iter()
        .find(whole)
        .or_else(|| fitting(&words, outputs))
        .or_else(|| {
            words.retain(|word| !["bluetooth", "wireless", "usb", "bt"].contains(&word.as_str()));
            fitting(&words, outputs)
        })
}

/// "Speakers (Realtek(R) Audio)" is said as "Speakers".
fn short(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}

/// Buttons that switch to these outputs; none where there are none.
fn switches<'a>(outputs: impl Iterator<Item = &'a Device>) -> Option<Vec<Value>> {
    let buttons: Vec<Value> = outputs
        .take(4)
        .map(|device| {
            let text = format!("switch audio to {}", device.name);
            json!({ "type": "command", "label": device.name, "text": text })
        })
        .collect();
    (!buttons.is_empty()).then_some(buttons)
}

/// The outputs on a card, with buttons to the others.
fn outputs_card(run: &Run, tone: &str, title: &str, outputs: &[Device], speech: String) -> Outcome {
    let names: Vec<&str> = outputs.iter().map(|device| device.name.as_str()).collect();
    let card = run.card(
        "status",
        json!({
            "tone": tone,
            "icon": "speaker",
            "title": title,
            "detail": (!names.is_empty()).then(|| names.join(" · ")),
            "actions": switches(outputs.iter().filter(|device| !device.current)),
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(speech),
        ..Outcome::default()
    }
}

/// Plays the sound on this device.
fn switch_to(device: &Device, outputs: &[Device], run: &Run) -> Outcome {
    if device.current {
        let title = format!("Already on {}", device.name);
        let speech = format!("Already on {}.", short(&device.name));
        return outputs_card(run, "neutral", &title, outputs, speech);
    }
    // Listing them takes a moment.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if let Err(error) = run.platform.set_audio_output(&device.id) {
        return run.failure("switch the sound", &error);
    }
    let title = format!("Sound on {}", device.name);
    let speech = format!("Switched to {}.", short(&device.name));
    Outcome {
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..card(run, "success", "speaker", &title, None, speech)
    }
}

/// "Switch audio to headphones", "use the speakers", "next audio device", "list audio devices".
pub(super) fn audio_output(slots: &Value, run: &Run) -> Outcome {
    let listing = slots["action"] == "list";
    if !listing && let Some(refused) = run.refused_now() {
        return refused;
    }
    let outputs = match run.platform.audio_outputs() {
        Ok(outputs) => outputs,
        Err(error) => {
            let doing = if listing {
                "list the speakers"
            } else {
                "switch the sound"
            };
            return run.failure(doing, &error);
        }
    };
    if listing {
        let (title, speech) = match outputs.iter().find(|device| device.current) {
            Some(device) => (
                format!("Sound on {}", device.name),
                format!("Sound is on {}.", short(&device.name)),
            ),
            None => (
                "Audio outputs".to_string(),
                "These are the audio outputs.".to_string(),
            ),
        };
        return outputs_card(run, "neutral", &title, &outputs, speech);
    }
    // As a click on the panel's output tile: the one after what plays, around to the first.
    if slots["action"] == "next" {
        let next = match outputs.iter().position(|device| device.current) {
            Some(at) => outputs
                .get((at + 1) % outputs.len())
                .filter(|device| !device.current),
            None => outputs.first(),
        };
        return match next {
            Some(device) => switch_to(device, &outputs, run),
            None => {
                let title = "No other output";
                let speech = format!("{title}.");
                outputs_card(run, "neutral", title, &outputs, speech)
            }
        };
    }
    let wanted = slots["device"].as_str().unwrap_or_default();
    let Some(device) = output_named(wanted, &outputs) else {
        let title = format!("No {wanted} found");
        let speech = format!("I can't find {wanted}.");
        return outputs_card(run, "warning", &title, &outputs, speech);
    };
    switch_to(device, &outputs, run)
}

fn stay_awake(on: bool, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if let Err(error) = run.platform.set_stay_awake(on) {
        let doing = if on {
            "keep your PC awake"
        } else {
            "let your PC sleep"
        };
        return run.failure(doing, &error);
    }
    if on {
        done(run, "sun", "Staying awake")
    } else {
        done(run, "sleep", "Your PC can sleep")
    }
}

/// Night light "on", "off" or "toggle": switched where it can be, else its settings are opened.
pub(super) fn night_light(state: &str, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let lit = match run.platform.night_light() {
        Ok(lit) => lit,
        // No switch here: the Display settings have it.
        Err(error) if error.kind == ErrorKind::Unsupported => {
            return system::settings_page(&json!({ "page": "display" }), run);
        }
        Err(error) => return run.failure("change Night light", &error),
    };
    let on = match state {
        "on" => true,
        "off" => false,
        _ => !lit.unwrap_or(false),
    };
    match run.platform.set_night_light(on) {
        Ok(()) if on => done(run, "moon", "Night light on"),
        Ok(()) => done(run, "moon", "Night light off"),
        // Its page was opened instead.
        Err(error) if error.kind == ErrorKind::Unsupported => {
            let title = "Switch it in Settings";
            let speech = "Switch night light in Settings.".to_string();
            card(run, "neutral", "moon", title, None, speech)
        }
        Err(error) => run.failure("change Night light", &error),
    }
}

/// The panel's Do Not Disturb, which holds back its own alerts; None where there is none.
pub(super) fn do_not_disturb(on: bool, run: &Run) -> Option<Outcome> {
    if matches!(run.platform.do_not_disturb(), Err(error) if error.kind == ErrorKind::Unsupported) {
        return None;
    }
    if let Some(refused) = run.refused_now() {
        return Some(refused);
    }
    match run.platform.set_do_not_disturb(on) {
        Ok(()) if on => {
            let mut outcome = done(run, "moon", "Notch quiet");
            outcome.cards[0]["detail"] = json!("Windows still shows its own notifications.");
            Some(outcome)
        }
        Ok(()) => Some(done(run, "moon", "Notch alerts back")),
        Err(error) if error.kind == ErrorKind::Unsupported => None,
        Err(error) => Some(run.failure("change Do Not Disturb", &error)),
    }
}

fn microphone(on: bool, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if let Err(error) = run.platform.set_mic_muted(!on) {
        let doing = if on {
            "unmute your microphone"
        } else {
            "mute your microphone"
        };
        return run.failure(doing, &error);
    }
    done(run, "mic", if on { "Mic on" } else { "Mic muted" })
}

/// "Set mic volume to 50", "turn my mic down": the microphone's own level.
pub(super) fn mic_volume(slots: &Value, run: &Run) -> Outcome {
    let changing = slots["action"] != "get";
    if changing && let Some(refused) = run.refused_now() {
        return refused;
    }
    let mic = match run.platform.mic() {
        Ok(mic) => mic,
        Err(error) => return run.failure("reach your microphone", &error),
    };
    // Reading it takes a moment, in which Esc, "stop" or read-only mode may have come.
    if changing && let Some(refused) = run.refused_now() {
        return refused;
    }
    let now = match adjust(
        slots,
        mic.sound,
        |level| run.platform.set_mic_volume(level),
        |level| run.platform.set_mic_level(level),
        |muted| run.platform.set_mic_muted(muted),
    ) {
        Ok(now) => now,
        Err(error) => return run.failure("change your microphone", &error),
    };
    let level = percent(now.level);
    let (title, speech) = if now.muted {
        ("Mic muted".to_string(), "Mic muted.".to_string())
    } else {
        (format!("Mic {level}%"), format!("Mic {level} percent."))
    };
    let tone = if changing { "success" } else { "neutral" };
    Outcome {
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..card(run, tone, "mic", &title, Some(&mic.name), speech)
    }
}

/// "Is night light on": how a switch is now.
fn state(what: &str, run: &Run) -> Outcome {
    let (name, read) = match what {
        "stay-awake" => ("Stay awake", run.platform.stay_awake().map(Some)),
        "night-light" => ("Night light", run.platform.night_light()),
        "do-not-disturb" => ("Do not disturb", run.platform.do_not_disturb().map(Some)),
        _ => ("Mic", run.platform.mic().map(|mic| Some(!mic.sound.muted))),
    };
    let on = match read {
        Ok(on) => on,
        Err(error) => return run.failure(&format!("check {}", name.to_lowercase()), &error),
    };
    let title = match on {
        Some(false) if name == "Mic" => "Mic muted".to_string(),
        Some(true) => format!("{name} on"),
        Some(false) => format!("{name} off"),
        None => format!("{name} can't be read"),
    };
    let speech = format!("{title}.");
    card(run, "neutral", "dashboard", &title, None, speech)
}

/// "Keep my PC awake", "mute my mic" and the other switches.
pub(super) fn quiet_toggle(slots: &Value, run: &Run) -> Outcome {
    let what = slots["what"].as_str().unwrap_or_default();
    if slots["action"] == "get" {
        return state(what, run);
    }
    let on = slots["on"] == true;
    match what {
        "stay-awake" => stay_awake(on, run),
        "night-light" => night_light(if on { "on" } else { "off" }, run),
        // As "do not disturb on" is read.
        "do-not-disturb" => {
            let action = if on { "start" } else { "end" };
            focus::focus(&json!({ "action": action, "doNotDisturb": true }), run)
        }
        "mic" => microphone(on, run),
        _ => run.crashed(),
    }
}

/// A place in a song: "1:30".
fn clock(secs: f32) -> String {
    let secs = secs.round().max(0.0) as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// What `act` makes of what plays now.
fn with_media(run: &Run, act: impl FnOnce(Media) -> Outcome) -> Outcome {
    match run.platform.media() {
        Err(error) => run.failure("see what's playing", &error),
        // Reading it takes a moment.
        _ if run.ticket.ended() => Outcome::default(),
        Ok(Some(media)) => act(media),
        Ok(None) => {
            let title = "Nothing is playing";
            card(run, "neutral", "youtube", title, None, format!("{title}."))
        }
    }
}

/// "What song is this".
fn now_playing(media: &Media, run: &Run) -> Outcome {
    let title = if media.title.is_empty() {
        &media.app
    } else {
        &media.title
    };
    let paused = if media.playing { "" } else { "Paused" };
    let detail = [media.artist.as_str(), media.app.as_str(), paused]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let speech = if media.artist.is_empty() {
        format!("{title}.")
    } else {
        format!("{title} by {}.", media.artist)
    };
    let card = run.card(
        "status",
        json!({
            "tone": "neutral",
            "icon": "youtube",
            "title": title,
            "detail": detail,
            "actions": [
                { "type": "command", "label": "Lyrics", "text": "show lyrics" },
                { "type": "command", "label": "Player", "text": "show the player" },
            ],
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(speech),
        ..Outcome::default()
    }
}

/// Moves to where `to` says in the song, 0..=1; None past its end. Nothing is said: it would talk over the song.
fn move_in_song(run: &Run, to: impl FnOnce(&Media) -> Option<f32>) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    with_media(run, |media| {
        let refusal = |title: &str| Outcome {
            cards: vec![run.status("neutral", "youtube", title, None)],
            auto_close_ms: Some(CLOSE_AFTER_MS),
            ..Outcome::default()
        };
        if !media.can_seek {
            return refusal("This song can't be moved in");
        }
        let Some(to) = to(&media) else {
            return refusal(&format!("The song is only {}", clock(media.duration_secs)));
        };
        if let Some(refused) = run.refused_now() {
            return refused;
        }
        if let Err(error) = run.platform.seek_media(to) {
            return run.failure("move in the song", &error);
        }
        let title = format!("At {}", clock(to * media.duration_secs));
        Outcome {
            cards: vec![run.status("success", "youtube", &title, None)],
            auto_close_ms: Some(CLOSE_AFTER_MS),
            ..Outcome::default()
        }
    })
}

/// Where "skip to 1:30" or "seek to 50 percent" goes, as a share of the song.
fn place(slots: &Value, media: &Media) -> Option<f32> {
    if let Some(percent) = slots["percent"].as_f64() {
        return Some((percent / 100.0).clamp(0.0, 1.0) as f32);
    }
    let seconds = slots["seconds"].as_f64()? as f32;
    (media.duration_secs > 0.0 && seconds <= media.duration_secs)
        .then_some(seconds / media.duration_secs)
}

/// The panel's lyrics, on its Media page.
fn lyrics(on: bool, run: &Run) -> Outcome {
    if run.ticket.ended() {
        return Outcome::default();
    }
    if !run.platform.set_lyrics(on) {
        return no_panel(run);
    }
    if on {
        open_page(Page::Media, "Lyrics", run)
    } else {
        done(run, "youtube", "Lyrics off")
    }
}

/// What plays: its name, its lyrics, moving in it and its player.
pub(super) fn song(slots: &Value, run: &Run) -> Outcome {
    match slots["action"].as_str() {
        Some("name") => with_media(run, |media| now_playing(&media, run)),
        Some(action @ ("lyrics" | "hide-lyrics")) => lyrics(action == "lyrics", run),
        Some("restart") => move_in_song(run, |_| Some(0.0)),
        Some("seek") => move_in_song(run, |media| place(slots, media)),
        Some("player") => {
            if let Some(refused) = run.refused_now() {
                return refused;
            }
            match run.platform.open_player() {
                Ok(()) => Outcome {
                    cards: vec![run.status("success", "youtube", "Player", None)],
                    close_now: true,
                    aside: true,
                    ..Outcome::default()
                },
                Err(error) => run.failure("bring the player forward", &error),
            }
        }
        _ => run.crashed(),
    }
}

/// "Is my download done": the files still coming into Downloads, or the largest shown in its folder.
pub(super) fn download_status(slots: &Value, run: &Run) -> Outcome {
    let show = slots["action"] == "show";
    if show && let Some(refused) = run.refused_now() {
        return refused;
    }
    let downloads = match run.platform.downloads() {
        Ok(downloads) => downloads,
        Err(error) => return run.failure("look at your downloads", &error),
    };
    // Looking takes a moment.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let Some(first) = downloads.first() else {
        let title = "No download running";
        let card = run.card(
            "status",
            json!({
                "tone": "neutral",
                "icon": "folder",
                "title": title,
                "actions": [{ "type": "command", "label": "Downloads", "text": "open downloads" }],
            }),
        );
        return Outcome {
            cards: vec![card],
            speech: Some(format!("{title}.")),
            ..Outcome::default()
        };
    };
    if show {
        if let Some(refused) = run.refused_now() {
            return refused;
        }
        if !run.platform.reveal_found(&first.path) {
            let title = "Couldn't show the download";
            let speech = format!("{title}.");
            return card(run, "warning", "folder", title, Some(&first.name), speech);
        }
        return Outcome {
            cards: vec![run.status("success", "folder", &first.name, None)],
            close_now: true,
            aside: true,
            ..Outcome::default()
        };
    }
    let so_far = format_bytes(first.bytes);
    let pace = match first.speed {
        0 => "paused".to_string(),
        speed => format!("{}/s", format_bytes(speed)),
    };
    let detail = match downloads.len() - 1 {
        0 => pace,
        more => format!("{pace} · {more} more"),
    };
    let speech = format!("{} is still downloading, {so_far} so far.", first.name);
    let title = format!("{} · {so_far}", first.name);
    card(run, "neutral", "folder", &title, Some(&detail), speech)
}

/// The snipping tool's rectangle, as the panel's button takes it: the bar makes way for it.
pub(super) fn snip(run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    match run.platform.snip_screen() {
        Ok(()) => Outcome {
            cards: vec![run.status("success", "screenshot", "Snip", None)],
            close_now: true,
            ..Outcome::default()
        },
        Err(error) => run.failure("start a snip", &error),
    }
}

/// "Pause the timer", "add a minute": what the panel's timer buttons do, on the timer that voice means.
pub(super) fn timer_control(slots: &Value, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let action = slots["action"].as_str().unwrap_or_default();
    let now = run.context.now;
    let mut book = lock(run.timers);
    if !book.readable() {
        let title = "Timers are in use";
        let detail = "Another program has the file of your timers.";
        let speech = format!("{title}.");
        return card(run, "error", "timer", title, Some(detail), speech);
    }
    let found = if action == "resume" {
        book.paused().into_iter().next()
    } else {
        crate::panel::timer::current(&mut book, now)
    };
    let Some(found) = found else {
        let running = !book.list(now).is_empty();
        drop(book);
        // "Add 10 minutes" while only focus mode runs is meant for it.
        if action == "add" && lock(run.focus).view().is_some() {
            let extended = json!({ "action": "extend", "durationMs": slots["ms"] });
            return focus::focus(&extended, run);
        }
        let title = match action {
            "resume" if running => "Already running",
            "resume" => "No paused timer",
            _ => "No timer running",
        };
        return card(run, "neutral", "timer", title, None, format!("{title}."));
    };
    let (record, state, speech) = match action {
        "pause" => match book.pause(&found.id, now) {
            Some(record) => (record, "paused", "Paused."),
            None => (found, "paused", "It's already paused."),
        },
        "resume" => match book.resume(&found.id, now) {
            Some(record) => (record, "running", "Resumed."),
            None => (found, "running", "It's already running."),
        },
        "add" => {
            let ms = slots["ms"].as_f64().unwrap_or(60_000.0);
            let state = if found.paused_ms.is_some() {
                "paused"
            } else {
                "running"
            };
            match book.extend(&found.id, ms, now) {
                Some(record) => (record, state, "Added."),
                None => (found, state, "It can't run longer than a day."),
            }
        }
        "reset" => {
            book.cancel(&found.id);
            (found, "cancelled", "Timer cancelled.")
        }
        "restart" => {
            let label = (found.label != "Timer").then_some(found.label.as_str());
            book.cancel(&found.id);
            match book.start_timer((run.new_id)(), found.duration_ms, label, now) {
                Some(record) => (record, "running", "Restarted."),
                None => return run.crashed(),
            }
        }
        _ => return run.crashed(),
    };
    drop(book);
    Outcome {
        cards: vec![scheduled::timer_card(run, &record, state)],
        speech: Some(speech.to_string()),
        auto_close_ms: Some(CLOSE_AFTER_MS),
        ..Outcome::default()
    }
}

/// Why a pick would show nothing on this PC: no graphics card that tells its figures, or no battery.
fn missing_here(pick: Pick, run: &Run) -> Option<Missing> {
    let of_hardware = matches!(
        pick,
        Pick::GpuTemp | Pick::GpuLoad | Pick::Vram | Pick::GpuWatts | Pick::Battery
    );
    if !of_hardware {
        return None;
    }
    let sensors = run.platform.sensors().ok()?;
    (!pill::possible(pick, &sensors)).then_some(if pick == Pick::Battery {
        NO_BATTERY
    } else {
        NO_GPU
    })
}

/// The pill keeps four: the card offers to take one out.
fn full_pill(name: &str, saved: &[Pick], run: &Run) -> Outcome {
    let remove: Vec<Value> = saved
        .iter()
        .map(|&pick| {
            let (kept, _) = pill::offered(pick);
            let text = format!("remove {kept} from the pill");
            json!({ "type": "command", "label": format!("Remove {kept}"), "text": text })
        })
        .collect();
    let title = "The pill is full";
    let detail = format!("It keeps four. Remove one to add {name}.");
    let card = run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "dashboard",
            "title": title,
            "detail": detail,
            "actions": remove,
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(format!("{title}. Remove one first.")),
        ..Outcome::default()
    }
}

/// "Show RAM in the pill", "remove the date from the notch": the person's own picks, which read-only mode leaves them to
/// change, as Settings does.
pub(super) fn pill_pick(slots: &Value, run: &Run) -> Outcome {
    let Some(pick) = slots["pick"].as_str().and_then(Pick::named) else {
        return run.crashed();
    };
    // Esc, "stop" or a newer request ended this one: nothing more is done for it.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let on = slots["on"] == true;
    let (name, _) = pill::offered(pick);
    let saved = pill::saved(&run.notch["picks"]);
    if saved.contains(&pick) == on {
        let title = if on {
            format!("{name} is in the pill already")
        } else {
            format!("{name} isn't in the pill")
        };
        return card(
            run,
            "neutral",
            "dashboard",
            &title,
            None,
            format!("{title}."),
        );
    }
    if on {
        if saved.len() >= pill::MAX_PICKS {
            return full_pill(name, &saved, run);
        }
        if let Some((title, why)) = missing_here(pick, run) {
            return card(
                run,
                "warning",
                "dashboard",
                title,
                Some(why),
                format!("{title}."),
            );
        }
        // Reading the PC's figures takes a moment.
        if run.ticket.ended() {
            return Outcome::default();
        }
    }
    if !run.platform.set_pick(pick, on) {
        let title = "Couldn't change the pill";
        let why = Some("The setting could not be saved.");
        return card(run, "warning", "dashboard", title, why, format!("{title}."));
    }
    let title = if on {
        format!("{name} in the pill")
    } else {
        format!("{name} off the pill")
    };
    let mut outcome = done(run, "dashboard", &title);
    // The panel's forecast is of the saved city only.
    let location = &run.general["weatherLocation"];
    let city = location["city"].as_str().unwrap_or_default().trim();
    if on && pick == Pick::Weather && (location["mode"] != "manual" || city.is_empty()) {
        outcome.cards[0]["detail"] = json!("Set your city in the panel to see it.");
    }
    outcome
}

/// An agent as it is said back: "GPT", "Claude".
fn agent_name(said: &str) -> String {
    if said == "gpt" {
        "GPT".to_string()
    } else {
        title_case(said)
    }
}

/// "Pin Claude in the pill", "unpin the agent": which agent the AI pick shows, as a click on its card does.
pub(super) fn agent_pin(slots: &Value, run: &Run) -> Outcome {
    if run.ticket.ended() {
        return Outcome::default();
    }
    let said = slots["agent"].as_str().unwrap_or_default();
    let name = agent_name(said);
    let pinned = run.notch["aiAgent"].as_str().unwrap_or_default();
    let saved = pill::saved(&run.notch["picks"]);
    let there = saved.contains(&Pick::AiUsage);
    let told = |tone: &str, title: &str, why: Option<&str>| {
        card(run, tone, "dashboard", title, why, format!("{title}."))
    };
    if slots["on"] != true {
        if pinned.is_empty() {
            return told("neutral", "No agent is pinned", None);
        }
        if !said.is_empty() && !limits::calls(pinned, said) {
            return told("neutral", &format!("{name} isn't pinned"), None);
        }
        if !run.platform.pin_agent("") {
            let why = Some("The setting could not be saved.");
            return told("warning", "Couldn't unpin it", why);
        }
        let mut outcome = done(run, "dashboard", "Agent unpinned");
        outcome.cards[0]["detail"] = json!("The pill follows the agents in use.");
        return outcome;
    }
    if there && !pinned.is_empty() && limits::calls(pinned, said) {
        return told("neutral", &format!("{name} is pinned already"), None);
    }
    if !run.platform.pin_agent(said) {
        let why = Some("Its usage isn't known on this PC.");
        return told("warning", &format!("Couldn't pin {name}"), why);
    }
    let mut outcome = done(run, "dashboard", &format!("{name} pinned"));
    // A full pill: the AI pick takes the last one's place, as a click on the agent's card does.
    if !there
        && saved.len() >= pill::MAX_PICKS
        && let Some(&last) = saved.last()
    {
        let (last, _) = pill::offered(last);
        outcome.cards[0]["detail"] = json!(format!("It took {last}'s place in the pill."));
    }
    outcome
}
