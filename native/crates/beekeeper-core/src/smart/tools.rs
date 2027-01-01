//! The commands as tools of a model, and the intent that a call becomes: the same slots that the command matchers
//! give, run by the same actions, with their confirmations and read-only mode. A model's words are not trusted (they may
//! follow words that it was given): every argument is checked, and a call that does not check out is dropped.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::commands::web::parse_website;
use crate::commands::{self, Context, Intent, normalize::normalize};

const BROWSERS: [&str; 4] = ["brave", "chrome", "edge", "firefox"];

fn tool(name: &str, description: &str, parameters: Value, required: &[&str]) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": { "type": "object", "properties": parameters, "required": required },
        },
    })
}

static CATALOG: LazyLock<Value> = LazyLock::new(|| {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let one_of = |choices: &[&str]| json!({ "type": "string", "enum": choices });
    let number = |description: &str| json!({ "type": "number", "description": description });
    let browser = one_of(&BROWSERS);
    let level_actions = one_of(&["up", "down", "set", "mute", "unmute"]);
    json!([
        tool(
            "open_app",
            "Open an app.",
            json!({ "name": text("App name") }),
            &["name"]
        ),
        tool(
            "close_app",
            "Close an app.",
            json!({ "name": text("App name") }),
            &["name"]
        ),
        tool(
            "switch_window",
            "Bring an open app's window to the front.",
            json!({ "name": text("App name") }),
            &["name"]
        ),
        tool(
            "open_website",
            "Open a website.",
            json!({ "address": text("Like youtube.com"), "browser": browser }),
            &["address"]
        ),
        tool(
            "web_search",
            "Search the web.",
            json!({ "query": text("Words to search"), "browser": browser }),
            &["query"]
        ),
        tool(
            "youtube",
            "Search or play on YouTube.",
            json!({ "query": text("Song or video"), "browser": browser }),
            &["query"]
        ),
        tool(
            "volume",
            "Change the sound volume: down when it is too loud, up or unmute when nothing is heard.",
            json!({ "action": level_actions, "level": number("Percent, for set") }),
            &["action"]
        ),
        tool(
            "app_volume",
            "Mute, unmute or change the volume of one app, or the level of the microphone (app: microphone).",
            json!({ "app": text("App name"), "action": level_actions, "level": number("Percent, for set") }),
            &["app", "action"]
        ),
        tool(
            "audio_output",
            "Play the sound on other speakers or headphones; next: the next output.",
            json!({ "device": text("Like headphones, or next") }),
            &["device"]
        ),
        tool(
            "brightness",
            "Change the screen brightness: down when too bright (screen tez hai), up when too dim.",
            json!({ "action": one_of(&["up", "down", "set"]), "level": number("Percent, for set") }),
            &["action"]
        ),
        tool(
            "theme",
            "Dark or light mode.",
            json!({ "mode": one_of(&["dark", "light"]) }),
            &["mode"]
        ),
        tool(
            "quiet_toggle",
            "Switch on or off keeping the PC awake, night light, Do Not Disturb or the microphone; leave on out to ask whether it is on.",
            json!({ "what": one_of(&SWITCHES), "on": { "type": "boolean" } }),
            &["what"]
        ),
        tool(
            "media",
            "Control music or video: play (chalao, chalu karo), pause (roko), next, previous, restart; song says what plays, lyrics shows its lyrics.",
            json!({ "action": one_of(&["play", "pause", "next", "previous", "restart", "song", "lyrics"]) }),
            &["action"]
        ),
        tool(
            "screenshot",
            "Take a screenshot; region: snip a part of the screen.",
            json!({ "region": { "type": "boolean" } }),
            &[]
        ),
        tool("lock_pc", "Lock the PC.", json!({}), &[]),
        tool(
            "power",
            "Shut down, restart or sleep the PC.",
            json!({ "action": one_of(&["shutdown", "restart", "sleep"]) }),
            &["action"]
        ),
        tool(
            "empty_recycle_bin",
            "Empty the recycle bin.",
            json!({}),
            &[]
        ),
        tool(
            "open_settings",
            "Open a Windows settings page.",
            json!({ "page": one_of(&["wifi", "bluetooth", "display", "sound"]) }),
            &["page"]
        ),
        tool(
            "timer",
            "Start a countdown timer.",
            json!({ "seconds": number("Length in seconds"), "name": text("What for") }),
            &["seconds"]
        ),
        tool(
            "timer_control",
            "Pause, resume, reset or restart the running timer, or add time to it.",
            json!({ "action": one_of(&TIMER_ACTIONS), "seconds": number("Time to add") }),
            &["action"]
        ),
        tool(
            "alarm",
            "Set an alarm.",
            json!({ "time": text("24-hour HH:MM"), "day": one_of(&["today", "tomorrow"]) }),
            &["time"]
        ),
        tool(
            "reminder",
            "Remind the user of something.",
            json!({ "text": text("What to do"), "time": text("24-hour HH:MM"), "in_minutes": number("From now"), "day": one_of(&["today", "tomorrow"]) }),
            &["text"]
        ),
        tool(
            "note",
            "Save a note.",
            json!({ "text": text("The note") }),
            &["text"]
        ),
        tool(
            "tell",
            "Say the time, date, day, battery or PC details.",
            json!({ "what": one_of(&["time", "date", "day", "battery", "system"]) }),
            &["what"]
        ),
        tool(
            "pc_stats",
            "How hot the PC is, its usage, memory and network speed now, the busiest apps, or downloads still running.",
            json!({ "what": one_of(&FIGURES) }),
            &["what"]
        ),
        tool(
            "show_panel",
            "Show a page of Beekeeper's panel, or close, pin or unpin it.",
            json!({ "page": one_of(&PAGES) }),
            &["page"]
        ),
        tool(
            "weather",
            "Weather forecast.",
            json!({ "place": text("City, empty for here"), "tomorrow": { "type": "boolean" } }),
            &[]
        ),
        tool(
            "calculate",
            "Work out arithmetic.",
            json!({ "expression": text("Like 15% of 2000") }),
            &["expression"]
        ),
        tool(
            "convert",
            "Convert units.",
            json!({ "amount": number("How much"), "from": text("Unit"), "to": text("Unit") }),
            &["amount", "from", "to"]
        ),
        tool(
            "define",
            "Define an English word.",
            json!({ "word": text("One word") }),
            &["word"]
        ),
        tool(
            "find_files",
            "Find files on this PC by name, kind or date.",
            json!({ "query": text("Like tax pdfs from last month") }),
            &["query"]
        ),
        tool(
            "organize_files",
            "Tidy up a folder: sort its files into folders.",
            json!({ "folder": one_of(&FOLDERS) }),
            &["folder"]
        ),
        tool(
            "find_duplicates",
            "Find copies of the same file in a folder.",
            json!({ "folder": one_of(&FOLDERS) }),
            &["folder"]
        ),
        tool(
            "summarize_file",
            "Summarize a document file.",
            json!({ "name": text("File name") }),
            &["name"]
        ),
        tool(
            "copied_text",
            "Summarize, proofread, reword or translate what the user copied.",
            json!({ "action": one_of(&COPIED_ACTIONS), "language": text("To translate into") }),
            &["action"]
        ),
        tool(
            "clipboard_history",
            "Show what was copied before.",
            json!({}),
            &[]
        ),
        tool(
            "workspace",
            "Start, save or list a named set of apps and windows.",
            json!({ "action": one_of(&["start", "save", "list"]), "name": text("Its name") }),
            &["action"]
        ),
        tool(
            "focus",
            "Focus mode for a while, or end it.",
            json!({ "minutes": number("How long"), "end": { "type": "boolean" } }),
            &[]
        ),
        tool(
            "search_everything",
            "Look through the user's files, notes, reminders, past requests and apps.",
            json!({ "query": text("Words") }),
            &["query"]
        ),
    ])
});

const FOLDERS: [&str; 4] = ["downloads", "documents", "desktop", "pictures"];
const FIGURES: [&str; 9] = [
    "temps",
    "gpu",
    "cpu",
    "ram",
    "vram",
    "network",
    "busiest_cpu",
    "busiest_memory",
    "downloads",
];
const PAGES: [&str; 9] = [
    "home", "controls", "media", "system", "timer", "agents", "close", "pin", "unpin",
];
const SWITCHES: [&str; 4] = ["stay_awake", "night_light", "do_not_disturb", "microphone"];
const TIMER_ACTIONS: [&str; 5] = ["pause", "resume", "reset", "restart", "add"];
const COPIED_ACTIONS: [&str; 7] = [
    "summarize",
    "proofread",
    "rewrite",
    "polite",
    "formal",
    "shorter",
    "translate",
];

/// The command that the user would have said for this, when these words read as it.
fn as_said(id: &'static str, words: &str, context: &Context) -> Option<(&'static str, Value)> {
    let read = commands::parse(words, context)?;
    (read.id == id).then_some((id, read.slots))
}

/// The tools as the chat API takes them.
pub fn catalog() -> &'static Value {
    &CATALOG
}

/// A line of words of at most `limit` characters, or none.
fn words(args: &Value, name: &str, limit: usize) -> Option<String> {
    let text = args[name].as_str()?.trim();
    let plain =
        !text.is_empty() && text.chars().count() <= limit && !text.chars().any(char::is_control);
    plain.then(|| text.to_string())
}

fn choice<'a>(args: &Value, name: &str, choices: &[&'a str]) -> Option<&'a str> {
    let value = args[name].as_str()?.trim().to_lowercase();
    choices.iter().find(|choice| **choice == value).copied()
}

/// A number in the range, written as one or as words of digits ("30").
fn number(args: &Value, name: &str, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    let value = match &args[name] {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().trim_end_matches('%').parse().ok(),
        _ => None,
    }?;
    range.contains(&value).then_some(value)
}

/// true or false, also written as words ("on", "off").
fn flag(args: &Value, name: &str) -> Option<bool> {
    match &args[name] {
        Value::Bool(on) => Some(*on),
        _ => choice(args, name, &["on", "off", "true", "false"])
            .map(|said| matches!(said, "on" | "true")),
    }
}

/// The browser, when one of the four is named; anything else is the default one.
fn with_browser(mut slots: Value, args: &Value) -> Value {
    if let Some(browser) = choice(args, "browser", &BROWSERS) {
        slots["browser"] = browser.into();
    }
    slots
}

fn level(args: &Value) -> Option<Value> {
    match choice(args, "action", &["up", "down", "set", "mute", "unmute"])? {
        "set" => {
            Some(json!({ "action": "set", "percent": number(args, "level", 0.0..=100.0)?.round() }))
        }
        direction @ ("up" | "down") => {
            Some(json!({ "action": "step", "direction": direction, "amount": 10 }))
        }
        action => Some(json!({ "action": action })),
    }
}

/// The time of "HH:MM" (today, or tomorrow when asked or when it has passed), as the alarm command reads it.
fn time_at(args: &Value, context: &Context) -> Option<i64> {
    let time = words(args, "time", 5)?;
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
    if hours > 23 || minutes > 59 {
        return None;
    }
    let day = choice(args, "day", &["today", "tomorrow"]);
    let tomorrow = if day == Some("tomorrow") {
        " tomorrow"
    } else {
        ""
    };
    let said = format!("set an alarm for {hours:02}:{minutes:02}{tomorrow}");
    commands::parse(&said, context)?.slots["at"].as_i64()
}

/// The command id and the slots of a call, or None where the tool or an argument does not check out.
fn call(name: &str, args: &Value, context: &Context) -> Option<(&'static str, Value)> {
    let app = || words(args, "name", 100);
    Some(match name {
        "open_app" => ("open-app", json!({ "query": app()? })),
        "close_app" => ("close-app", json!({ "query": app()? })),
        "switch_window" => (
            "window-control",
            json!({ "action": "switch", "name": app()? }),
        ),
        "open_website" => {
            let address = words(args, "address", 300)?;
            // Nothing may be carried off in an address that a model wrote: no query, no fragment.
            if address.contains(['?', '#']) {
                return None;
            }
            let site = parse_website(&address)?;
            let slots = json!({ "url": site.url, "host": site.host });
            ("open-website", with_browser(slots, args))
        }
        "web_search" => {
            let slots = json!({ "engine": "bing", "query": words(args, "query", 200)? });
            ("web-search", with_browser(slots, args))
        }
        "youtube" => {
            let slots = json!({ "query": words(args, "query", 200)? });
            ("youtube", with_browser(slots, args))
        }
        "volume" => ("volume", level(args)?),
        "app_volume" => {
            let app = words(args, "app", 100)?.to_lowercase();
            let mut slots = level(args)?;
            if matches!(app.as_str(), "mic" | "microphone" | "mike") {
                let on = match slots["action"].as_str() {
                    Some("mute") => Some(false),
                    Some("unmute") => Some(true),
                    _ => None,
                };
                match on {
                    Some(on) => ("quiet-toggle", json!({ "what": "mic", "on": on })),
                    None => ("mic-volume", slots),
                }
            } else if commands::panel::is_system_sound(&app) {
                return None;
            } else {
                slots["app"] = app.into();
                ("app-volume", slots)
            }
        }
        "audio_output" => {
            let device = words(args, "device", 100)?.to_lowercase();
            let slots = if matches!(device.as_str(), "next" | "next output") {
                json!({ "action": "next" })
            } else {
                json!({ "action": "switch", "device": device })
            };
            ("audio-output", slots)
        }
        "quiet_toggle" => {
            let what = match choice(args, "what", &SWITCHES)? {
                "stay_awake" => "stay-awake",
                "night_light" => "night-light",
                "do_not_disturb" => "do-not-disturb",
                _ => "mic",
            };
            let slots = match &args["on"] {
                Value::Null => json!({ "what": what, "action": "get" }),
                _ => json!({ "what": what, "on": flag(args, "on")? }),
            };
            ("quiet-toggle", slots)
        }
        "pc_stats" => match choice(args, "what", &FIGURES)? {
            "downloads" => ("download-status", json!({ "action": "status" })),
            what => ("pc-stats", json!({ "stat": what.replace('_', "-") })),
        },
        "show_panel" => match choice(args, "page", &PAGES)? {
            action @ ("close" | "pin" | "unpin") => ("show-panel", json!({ "action": action })),
            page => ("show-panel", json!({ "page": page })),
        },
        "timer_control" => {
            let action = choice(args, "action", &TIMER_ACTIONS)?;
            let mut slots = json!({ "action": action });
            if action == "add" {
                let seconds = match &args["seconds"] {
                    Value::Null => 60.0,
                    _ => number(args, "seconds", 1.0..=86_400.0)?,
                };
                slots["ms"] = ((seconds.round() * 1000.0) as i64).into();
            }
            ("timer-control", slots)
        }
        "brightness" => {
            let slots = level(args)
                .filter(|slots| !matches!(slots["action"].as_str(), Some("mute" | "unmute")))?;
            ("brightness", slots)
        }
        "theme" => (
            "dark-mode",
            json!({ "mode": choice(args, "mode", &["dark", "light"])? }),
        ),
        "media" => {
            let actions = [
                "play", "pause", "next", "previous", "restart", "song", "lyrics",
            ];
            match choice(args, "action", &actions)? {
                "song" => ("song", json!({ "action": "name" })),
                action @ ("restart" | "lyrics") => ("song", json!({ "action": action })),
                action => ("media", json!({ "action": action })),
            }
        }
        "screenshot" if flag(args, "region") == Some(true) => ("snip", json!({})),
        "screenshot" => ("screenshot", json!({})),
        "lock_pc" => ("lock", json!({})),
        "power" => (
            "power",
            json!({ "action": choice(args, "action", &["shutdown", "restart", "sleep"])? }),
        ),
        "empty_recycle_bin" => ("recycle-bin", json!({})),
        "open_settings" => (
            "settings-pages",
            json!({ "page": choice(args, "page", &["wifi", "bluetooth", "display", "sound"])? }),
        ),
        "timer" => {
            let ms = (number(args, "seconds", 1.0..=86_400.0)?.round() * 1000.0) as i64;
            let mut slots = json!({ "action": "start", "durationMs": ms });
            if let Some(label) = words(args, "name", 60) {
                slots["label"] = label.into();
            }
            ("timer", slots)
        }
        "alarm" => ("alarm", json!({ "at": time_at(args, context)? })),
        "reminder" => {
            let text = words(args, "text", 300)?;
            let at = match number(args, "in_minutes", 1.0..=525_600.0) {
                Some(minutes) => context.now + (minutes * 60_000.0).round() as i64,
                None => time_at(args, context)?,
            };
            ("reminder", json!({ "text": text, "at": at }))
        }
        "note" => (
            "notes",
            json!({ "action": "add", "text": words(args, "text", 500)? }),
        ),
        "tell" => match choice(args, "what", &["time", "date", "day", "battery", "system"])? {
            "battery" => ("battery", json!({ "focus": "level" })),
            "system" => ("system-info", json!({ "focus": "overview" })),
            focus => ("datetime", json!({ "focus": focus })),
        },
        "weather" => {
            let day = i64::from(args["tomorrow"] == true);
            let mut slots = json!({ "day": day, "question": "general" });
            if let Some(place) = words(args, "place", 80) {
                slots["place"] = place.into();
            }
            ("weather", slots)
        }
        "calculate" => (
            "calculate",
            json!({ "source": words(args, "expression", 200)? }),
        ),
        "convert" => {
            let amount = number(args, "amount", -1e15..=1e15)?;
            let (from, to) = (words(args, "from", 30)?, words(args, "to", 30)?);
            let read = commands::parse(&format!("convert {amount} {from} to {to}"), context)?;
            (read.id == "convert").then_some(("convert", read.slots))?
        }
        "define" => ("define", json!({ "word": words(args, "word", 40)? })),
        "find_files" => (
            "search-files",
            json!({ "request": words(args, "query", 200)? }),
        ),
        "organize_files" => {
            let folder = choice(args, "folder", &FOLDERS)?;
            as_said("organize-files", &format!("organize my {folder}"), context)?
        }
        "find_duplicates" => {
            let folder = choice(args, "folder", &FOLDERS)?;
            let said = format!("find duplicate files in {folder}");
            as_said("find-duplicates", &said, context)?
        }
        "summarize_file" => {
            let said = format!("summarize {}", words(args, "name", 150)?);
            as_said("summarize-document", &said, context)?
        }
        "copied_text" => {
            let said = match choice(args, "action", &COPIED_ACTIONS)? {
                "translate" => {
                    let language = words(args, "language", 30)?;
                    format!("translate my clipboard into {language}")
                }
                "polite" => "make my clipboard more polite".into(),
                "formal" => "make my clipboard more formal".into(),
                "shorter" => "make my clipboard shorter".into(),
                action => format!("{action} my clipboard"),
            };
            as_said("clipboard-writing", &said, context)?
        }
        "clipboard_history" => as_said("clipboard-history", "show my clipboard history", context)?,
        "workspace" => {
            let said = match choice(args, "action", &["start", "save", "list"])? {
                "start" => format!("start my {} workspace", words(args, "name", 40)?),
                "save" => format!("save my windows as {}", words(args, "name", 40)?),
                _ => "list my workspaces".into(),
            };
            as_said("workspace", &said, context)?
        }
        "focus" => {
            let said = if args["end"] == true {
                "end focus".to_string()
            } else {
                match number(args, "minutes", 1.0..=480.0) {
                    Some(minutes) => format!("focus for {} minutes", minutes.round()),
                    None => "start focus mode".to_string(),
                }
            };
            as_said("focus", &said, context)?
        }
        "search_everything" => {
            let said = format!("search everything for {}", words(args, "query", 200)?);
            as_said("search-everything", &said, context)?
        }
        _ => return None,
    })
}

/// The intent of a call of the tool `name`, or None.
pub fn intent(name: &str, args: &Value, context: &Context) -> Option<Intent> {
    let (id, slots) = call(name, args, context)?;
    Some(Intent {
        id,
        score: 1.0,
        slots,
        input: normalize(name),
    })
}
