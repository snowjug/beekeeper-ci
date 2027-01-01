//! The notch panel's features by voice (`crate::panel`): this PC's figures, the panel's pages, one program's volume, the
//! output device and the quiet toggles. The answers are figures and names more than words, and what they tell of this PC
//! stays on it (`shows_saved`).

use serde_json::{Value, json};

use super::info::format_bytes;
use super::{ErrorKind, Outcome, Run, SystemError, focus, system, vetted};
use crate::commands::words::{format_number, title_case};
use crate::panel::{AppSound, Device, Gpu, Level, Page, Sensors};
use crate::processes::{RunningProcess, match_processes};

/// How long a change stays in view.
const CLOSE_AFTER_MS: u32 = 2_500;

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

fn watts(gpu: &Gpu) -> String {
    format!("{:.0} W", gpu.watts)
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
const NO_CPU_TEMP: Missing = (
    "CPU temperature unknown",
    "It needs MSI Afterburner running.",
);
const NO_FIGURE: Missing = ("No figure", "Not available here.");

fn figure(stat: &str, sensors: &Sensors) -> Result<Figure, Missing> {
    let cpu = percent(sensors.cpu_load);
    let cpu_temp = sensors.cpu_temp_c.map(degrees);
    let gpu = sensors.gpu.as_ref();
    Ok(match stat {
        "gpu-temp" => {
            let gpu = gpu.ok_or(NO_GPU)?;
            let temp = degrees(gpu.temp_c);
            (
                format!("GPU {temp}°C"),
                Some(format!("{}% · {}", percent(gpu.load), watts(gpu))),
                format!("GPU {temp} degrees."),
            )
        }
        "gpu-load" => {
            let gpu = gpu.ok_or(NO_GPU)?;
            let load = percent(gpu.load);
            (
                format!("GPU {load}%"),
                Some(format!("{}°C · {}", degrees(gpu.temp_c), watts(gpu))),
                format!("GPU at {load} percent."),
            )
        }
        "gpu" => {
            let gpu = gpu.ok_or(NO_GPU)?;
            let (load, temp) = (percent(gpu.load), degrees(gpu.temp_c));
            let memory = share_of(gpu.vram_used, gpu.vram_total);
            (
                format!("GPU {load}% · {temp}°C"),
                Some(format!("VRAM {memory} · {}", watts(gpu))),
                format!("GPU at {load} percent, {temp} degrees."),
            )
        }
        "gpu-power" => {
            let gpu = gpu.ok_or(NO_GPU)?;
            (
                format!("GPU {}", watts(gpu)),
                Some(format!(
                    "{}% · {}°C",
                    percent(gpu.load),
                    degrees(gpu.temp_c)
                )),
                format!("GPU {:.0} watts.", gpu.watts),
            )
        }
        "vram" => {
            let gpu = gpu.filter(|gpu| gpu.vram_total > 0).ok_or(NO_GPU)?;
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
    let sensors = match run.platform.sensors() {
        Ok(sensors) => sensors,
        Err(error) => return run.failure("read your PC's figures", &error),
    };
    // Reading them takes a moment, in which Esc or "stop" may have come.
    if run.ticket.ended() {
        return Outcome::default();
    }
    let stat = slots["stat"].as_str().unwrap_or_default();
    let icon = if stat == "network" { "globe" } else { "cpu" };
    match figure(stat, &sensors) {
        Ok((title, detail, speech)) => {
            card(run, "neutral", icon, &title, detail.as_deref(), speech)
        }
        Err((title, why)) => card(run, "warning", icon, title, Some(why), format!("{title}.")),
    }
}

/// "Show my music": the panel opens at that page.
pub(super) fn show_panel(slots: &Value, run: &Run) -> Outcome {
    let (page, name) = match slots["page"].as_str() {
        Some("controls") => (Page::Controls, "Controls"),
        Some("media") => (Page::Media, "Media"),
        Some("system") => (Page::System, "System"),
        Some("timer") => (Page::Timer, "Timer"),
        _ => (Page::Home, "Home"),
    };
    // Esc, "stop" or a newer request ended this one: nothing more is shown for it.
    if run.ticket.ended() {
        return Outcome::default();
    }
    if !run.platform.show_panel(page) {
        return card(
            run,
            "warning",
            "dashboard",
            "No panel here",
            Some("Not available here."),
            "The panel isn't available here.".to_string(),
        );
    }
    // The panel is the answer: the bar makes way for it.
    Outcome {
        cards: vec![run.status("success", "dashboard", name, None)],
        close_now: true,
        ..Outcome::default()
    }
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

/// The mixer's programs that the name means, found as "close" finds the running ones.
pub(super) fn sounds_of<'a>(name: &str, sounds: &'a [AppSound]) -> Vec<&'a AppSound> {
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

/// Does to one program's sound what the slots say; how it is then.
fn change(slots: &Value, sound: &AppSound, run: &Run) -> Result<Level, SystemError> {
    let (pid, Level { level, muted }) = (sound.pid, sound.sound);
    let platform = run.platform;
    Ok(match slots["action"].as_str() {
        Some(action @ ("mute" | "unmute")) => {
            let muted = action == "mute";
            platform.set_app_muted(pid, muted)?;
            Level { level, muted }
        }
        Some("set") => {
            let wanted = slots["percent"].as_f64().unwrap_or_default() / 100.0;
            let level = wanted.clamp(0.0, 1.0) as f32;
            platform.set_app_volume(pid, level)?;
            Level { level, muted }
        }
        Some("step") => {
            let up = slots["direction"] != "down";
            let by = slots["amount"].as_f64().unwrap_or(10.0) / 100.0;
            let level = f64::from(level) + if up { by } else { -by };
            let level = level.clamp(0.0, 1.0) as f32;
            platform.set_app_volume(pid, level)?;
            // Turning it up is to hear it, as with the volume keys: it is unmuted.
            if up && muted {
                platform.set_app_muted(pid, false)?;
            }
            Level {
                level,
                muted: muted && !up,
            }
        }
        _ => sound.sound,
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
        match change(slots, sound, run) {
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

/// "Switch audio to headphones", "use the speakers", "list audio devices".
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
    let wanted = slots["device"].as_str().unwrap_or_default();
    let Some(device) = output_named(wanted, &outputs) else {
        let title = format!("No {wanted} found");
        let speech = format!("I can't find {wanted}.");
        return outputs_card(run, "warning", &title, &outputs, speech);
    };
    if device.current {
        let title = format!("Already on {}", device.name);
        let speech = format!("Already on {}.", short(&device.name));
        return card(run, "neutral", "speaker", &title, None, speech);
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

/// Night light "on", "off" or "toggle": switched where it can be, else the Display settings, which have it, are opened.
pub(super) fn night_light(state: &str, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    let on = match state {
        "on" => Some(true),
        "off" => Some(false),
        _ => run.platform.night_light().ok().flatten().map(|lit| !lit),
    };
    match on.map(|on| (on, run.platform.set_night_light(on))) {
        Some((on, Ok(()))) => {
            let title = if on {
                "Night light on"
            } else {
                "Night light off"
            };
            done(run, "moon", title)
        }
        Some((_, Err(error))) if error.kind != ErrorKind::Unsupported => {
            run.failure("change Night light", &error)
        }
        _ => system::settings_page(&json!({ "page": "display" }), run),
    }
}

/// Windows' own Do Not Disturb, where it can be switched from here; None where it cannot.
pub(super) fn do_not_disturb(on: bool, run: &Run) -> Option<Outcome> {
    if matches!(run.platform.do_not_disturb(), Err(error) if error.kind == ErrorKind::Unsupported) {
        return None;
    }
    if let Some(refused) = run.refused_now() {
        return Some(refused);
    }
    match run.platform.set_do_not_disturb(on) {
        Ok(()) if on => {
            let mut outcome = done(run, "moon", "Do not disturb on");
            outcome.cards[0]["detail"] = json!("Say \"do not disturb off\" to end it.");
            Some(outcome)
        }
        Ok(()) => Some(done(run, "moon", "Do not disturb off")),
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

/// "Keep my PC awake", "mute my mic" and the other switches.
pub(super) fn quiet_toggle(slots: &Value, run: &Run) -> Outcome {
    let on = slots["on"] == true;
    match slots["what"].as_str() {
        Some("stay-awake") => stay_awake(on, run),
        Some("night-light") => night_light(if on { "on" } else { "off" }, run),
        // As "do not disturb on" is read.
        Some("do-not-disturb") => {
            let action = if on { "start" } else { "end" };
            focus::focus(&json!({ "action": action, "doNotDisturb": true }), run)
        }
        Some("mic") => microphone(on, run),
        _ => run.crashed(),
    }
}
