//! Guardian's say about a step that a model chose (`decide`, src/main/guardian/policy.ts). The words of a command are the
//! user's own leave for it; what a model chose is not: a model acts only while "Plan tasks" is on, and a step runs on its
//! own only as far as the level of autonomy and the rules for apps let it. Read-only mode is the actions' own.

use serde_json::Value;

use crate::actions::changes;
use crate::apps::is_known_address;
use crate::commands::Intent;
use crate::commands::words::title_case;
use crate::guardian::{self, Access};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    Run,
    /// The user is asked first.
    Ask,
    /// "Suggest only": it is said, not done.
    Suggest,
    /// What is never touched.
    Refuse,
}

/// Whether a model may do anything at all.
pub fn may_act(settings: &Value) -> bool {
    settings["ai"]["agentEnabled"] == true
}

/// `app` holds the names of what a step opens, switches to or closes, none for a step that is no app's.
pub fn say(settings: &Value, intent: &Intent, app: &[String]) -> Say {
    if !changes(intent.id, &intent.slots) {
        return Say::Run;
    }
    let access = guardian::access(settings, app);
    // A snip is a screenshot of a part.
    let screenshot = matches!(intent.id, "screenshot" | "snip");
    let screen = &settings["guardian"]["screenAccess"];
    if access == Some(Access::Never) || (screenshot && screen == "deny") {
        return Say::Refuse;
    }
    let level = settings["guardian"]["autonomy"].as_str().unwrap_or("ask");
    if level == "suggest" {
        return Say::Suggest;
    }
    // Shut down, restart, sleep, emptying the Recycle Bin, sorting files and starting a workspace ask on their own: one
    // question, not two.
    let own_question = matches!(intent.id, "power" | "recycle-bin" | "organize-files")
        || (intent.id == "workspace" && intent.slots["action"] == "start");
    if own_question {
        return Say::Run;
    }
    if access == Some(Access::Ask) || (screenshot && screen != "allow") {
        return Say::Ask;
    }
    // A small step that is undone at once, in an app's window or not; None for the rest.
    let small = match intent.id {
        "volume" | "brightness" | "dark-mode" | "timer" | "alarm" | "reminder" | "focus"
        | "app-volume" | "audio-output" | "timer-control" => Some(false),
        // Turning the microphone on, or up, is asked about: others may hear.
        "quiet-toggle" if intent.slots["what"] != "mic" || intent.slots["on"] != true => {
            Some(false)
        }
        "mic-volume" if intent.slots["direction"] == "down" => Some(false),
        "notes" if intent.slots["action"] == "add" => Some(false),
        "open-app" | "window-control" | "settings-pages" | "download-status" => Some(true),
        "song" if intent.slots["action"] == "player" => Some(true),
        // A known site's front page is as opening an app; a search, video or page that a model wrote cannot be taken
        // back, and only a rule that allows the browser runs it.
        "open-website" if sent(intent).is_none() => Some(true),
        "open-website" | "web-search" | "youtube"
            if level == "allow-list" && access == Some(Access::Allow) =>
        {
            Some(true)
        }
        // A media key, a screenshot, closing an app, locking the PC and anything else.
        _ => None,
    };
    let runs = match (level, small) {
        ("ask-risky", Some(_)) => true,
        ("allow-list", Some(in_app)) => !in_app || access == Some(Access::Allow),
        _ => false,
    };
    if runs { Say::Run } else { Say::Ask }
}

/// The words that a call sends off this PC: a search, a video, a page that is not a known site's own, a place or a word.
/// Weather with no place still sends one, the saved city or where the internet address of this PC is, and counts too.
pub fn sent(intent: &Intent) -> Option<&str> {
    let slot = |name: &str| intent.slots[name].as_str();
    match intent.id {
        "web-search" | "youtube" => slot("query"),
        "open-website" => slot("url").filter(|url| !is_known_address(url)),
        "weather" => Some(slot("place").unwrap_or_default()),
        "define" => slot("word"),
        _ => None,
    }
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A figure of `pc-stats` in words.
fn figure_words(stat: &str) -> &str {
    match stat {
        "gpu" => "GPU",
        "cpu" => "CPU",
        "ram" => "RAM",
        "vram" => "video memory",
        "network" => "network speed",
        "gpu-temp" => "GPU temperature",
        "cpu-temp" => "CPU temperature",
        "temps" => "temperatures",
        "gpu-load" => "GPU usage",
        "cpu-load" => "CPU usage",
        "gpu-power" => "GPU power",
        "busiest-cpu" | "busiest-memory" => "busiest apps",
        other => other,
    }
}

/// A switch of `quiet-toggle` in words.
fn switch_words(what: &str) -> &str {
    match what {
        "stay-awake" => "staying awake",
        "night-light" => "night light",
        "do-not-disturb" => "do not disturb",
        "mic" => "the microphone",
        other => other,
    }
}

/// "5-minute", "90-second".
fn length(ms: i64) -> String {
    let seconds = ms / 1000;
    match seconds {
        _ if seconds % 3600 == 0 => format!("{}-hour", seconds / 3600),
        _ if seconds % 60 == 0 => format!("{}-minute", seconds / 60),
        _ => format!("{seconds}-second"),
    }
}

/// The step in words, as a question says it: all of what it does. `when` writes a time on this PC's clock.
pub fn describe(intent: &Intent, when: impl Fn(i64) -> String) -> String {
    let slot = |name: &str| intent.slots[name].as_str().unwrap_or_default();
    let time = || when(intent.slots["at"].as_i64().unwrap_or_default());
    // Alarms and reminders here ring once, whatever a workflow asks.
    let once = || {
        if intent.slots["repeating"] == true {
            ", once only"
        } else {
            ""
        }
    };
    let action = slot("action");
    let browser = intent.slots["browser"]
        .as_str()
        .map_or_else(String::new, |name| format!(" in {}", capitalized(name)));
    match intent.id {
        "open-app" => format!("open {}", slot("query")),
        "close-app" => format!("close {}", slot("query")),
        "window-control" => format!("switch to {}", slot("name")),
        "open-website" => format!("open {}{browser}", slot("url")),
        "web-search" => format!("search the web for \"{}\"{browser}", slot("query")),
        "youtube" => format!("search YouTube for \"{}\"{browser}", slot("query")),
        "volume" | "brightness" => {
            let what = intent.id;
            match action {
                "set" => {
                    let percent = intent.slots["percent"].as_f64().unwrap_or_default();
                    format!("set the {what} to {percent:.0}%")
                }
                "step" => {
                    // "turn it down" is 10%: only another step is said.
                    let by = intent.slots["amount"]
                        .as_u64()
                        .filter(|&by| by != 10)
                        .map_or_else(String::new, |by| format!(" by {by}%"));
                    format!("turn the {what} {}{by}", slot("direction"))
                }
                "get" => format!("check the {what}"),
                other => format!("{other} the sound"),
            }
        }
        "dark-mode" => format!("switch to {} mode", slot("mode")),
        "media" => match action {
            "next" => "skip to the next track".to_string(),
            "previous" => "go back a track".to_string(),
            other => format!("{other} what's playing"),
        },
        "screenshot" => "take a screenshot".to_string(),
        "lock" => "lock the PC".to_string(),
        "power" => match action {
            "shutdown" => "shut down the PC".to_string(),
            "restart" => "restart the PC".to_string(),
            _ => "put the PC to sleep".to_string(),
        },
        "recycle-bin" => "empty the Recycle Bin".to_string(),
        "settings-pages" => format!("open the {} settings", slot("page")),
        "timer" => {
            let ms = intent.slots["durationMs"].as_i64().unwrap_or_default();
            let label = slot("label");
            let what_for = if label.is_empty() {
                String::new()
            } else {
                format!(" for {label}")
            };
            format!("start a {} timer{what_for}", length(ms))
        }
        "alarm" => format!("set an alarm for {}{}", time(), once()),
        "reminder" => format!("remind you \"{}\" on {}{}", slot("text"), time(), once()),
        "calculate" => format!("calculate {}", slot("source")),
        "convert" => {
            let value = intent.slots["value"].as_f64().unwrap_or_default();
            format!("convert {value} {} to {}", slot("from"), slot("to"))
        }
        "datetime" => format!("tell the {}", slot("focus")),
        "weather" => match intent.slots["place"].as_str() {
            Some(place) => format!("look up the weather in {place}"),
            None => "look up the weather".to_string(),
        },
        "define" => format!("look up the word \"{}\"", slot("word")),
        "notes" => format!("save the note \"{}\"", slot("text")),
        "search-files" => format!("look for files: {}", slot("request")),
        "organize-files" => "sort your files".to_string(),
        "find-duplicates" => "look for duplicate files".to_string(),
        "summarize-document" => "summarize a file".to_string(),
        "clipboard-writing" => "work on what you copied".to_string(),
        "clipboard-history" => "show what you copied".to_string(),
        "search-everything" => format!("search everything for {}", slot("query")),
        "focus" if intent.slots["doNotDisturb"] == true => {
            let state = if action == "end" { "off" } else { "on" };
            format!("turn {state} do not disturb")
        }
        "focus" => match action {
            "end" => "end focus mode".to_string(),
            _ => "start focus mode".to_string(),
        },
        "pc-stats" => format!("check the {}", figure_words(slot("stat"))),
        "show-panel" => match action {
            "" => format!("show the {} page", slot("page")),
            other => format!("{other} the panel"),
        },
        "app-volume" => {
            let app = title_case(slot("app"));
            match action {
                "set" => {
                    let percent = intent.slots["percent"].as_f64().unwrap_or_default();
                    format!("set the volume of {app} to {percent:.0}%")
                }
                "step" => format!("turn {app} {}", slot("direction")),
                "get" => format!("check the volume of {app}"),
                other => format!("{other} {app}"),
            }
        }
        "mic-volume" => match action {
            "set" => {
                let percent = intent.slots["percent"].as_f64().unwrap_or_default();
                let unmuting = if percent > 0.0 { ", unmuting it" } else { "" };
                format!("set the microphone to {percent:.0}%{unmuting}")
            }
            "step" if slot("direction") == "up" => {
                "turn the microphone up, unmuting it".to_string()
            }
            "step" => "turn the microphone down".to_string(),
            _ => "check the microphone level".to_string(),
        },
        "audio-output" => match action {
            "list" => "list the audio outputs".to_string(),
            "next" => "switch the sound to the next output".to_string(),
            _ => format!("switch the sound to {}", slot("device")),
        },
        "quiet-toggle" => {
            let on = intent.slots["on"] == true;
            let state = if on { "on" } else { "off" };
            match slot("what") {
                what if action == "get" => format!("check {}", switch_words(what)),
                "stay-awake" if on => "keep the PC awake".to_string(),
                "stay-awake" => "let the PC sleep".to_string(),
                "mic" if on => "unmute the microphone".to_string(),
                "mic" => "mute the microphone".to_string(),
                what => format!("turn {state} {}", switch_words(what)),
            }
        }
        "song" => match action {
            "name" => "say what's playing".to_string(),
            "lyrics" => "show the lyrics".to_string(),
            "hide-lyrics" => "hide the lyrics".to_string(),
            "restart" => "start the song again".to_string(),
            "seek" => "move to another place in the song".to_string(),
            _ => "bring the player forward".to_string(),
        },
        "timer-control" => match action {
            "add" => {
                let seconds = intent.slots["ms"].as_i64().unwrap_or_default() / 1000;
                if seconds >= 60 && seconds % 60 == 0 {
                    format!("add {} min to the timer", seconds / 60)
                } else {
                    format!("add {seconds} s to the timer")
                }
            }
            other => format!("{other} the timer"),
        },
        "download-status" if action == "show" => "show the download".to_string(),
        "download-status" => "check your downloads".to_string(),
        "snip" => "snip a part of the screen".to_string(),
        "workspace" => {
            let name = slot("name");
            match action {
                "capture" => format!("save your windows as \"{name}\""),
                "list" => "list your workspaces".to_string(),
                _ => format!("{action} the \"{name}\" workspace"),
            }
        }
        other => format!("run {other}"),
    }
}
