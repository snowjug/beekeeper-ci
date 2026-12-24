//! What may be done with words that are still being said, so that a command runs without waiting for silence: the
//! recognizer asks with each stable partial. Only words that close a request act, and only for what changes nothing that
//! cannot be taken back at once; the rest may at most be prepared. Pure: preparing and doing are the app's.

use super::{Context, Intent, parse};
use crate::apps::known_site;

/// What may be done now.
#[derive(Debug, Clone)]
pub enum Early {
    /// A request that more words would not turn into another, and that is taken back at once if it was wrong: do it.
    Act(Intent),
    /// The words may go on: only the harmless part may be started.
    Prepare(Preparation),
    /// Nothing before the end of speech: open text, anything destructive or hard to undo, or no request yet.
    Wait,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preparation {
    /// Find the app in the app index; it is not started.
    App(String),
    /// A site or a search is coming: have the browser ready that was named, or the default one.
    Browser(Option<String>),
    /// The site was named: a connection to its host may be opened.
    Site {
        host: String,
        browser: Option<String>,
    },
}

const BROWSERS: [&str; 5] = ["brave", "browser", "chrome", "edge", "firefox"];

/// Whether the command of `intent` is closed by `last`, the last word said.
fn closed(intent: &Intent, last: &str) -> bool {
    let action = intent.slots["action"].as_str().unwrap_or_default();
    let words: &[&str] = match (intent.id, action) {
        ("volume", "mute" | "unmute") => &[
            "audio", "computer", "mute", "pc", "sound", "speakers", "unmute", "volume",
        ],
        ("volume", "step") => &[
            "down", "louder", "quieter", "softer", "sound", "up", "volume",
        ],
        ("brightness", "step") => &["brighter", "brightness", "dimmer", "down", "screen", "up"],
        // "play" or "pause" alone may go on ("play despacito", "pause the timer").
        ("media", _) => &["media", "music", "song", "track", "video"],
        ("datetime", _) if intent.slots.get("place").is_none() => {
            &["date", "day", "it", "now", "time", "today"]
        }
        ("battery", _) => &["battery", "charge", "left", "level", "percentage"],
        ("screenshot", _) if intent.slots["part"] != true => &["screen", "screenshot"],
        ("notes", "list") | ("timer", "list") if intent.slots.get("query").is_none() => {
            &["notes", "timers"]
        }
        ("stop", _) if intent.slots["dismissal"] != true => &["quiet", "stop"],
        _ => return false,
    };
    words.contains(&last)
}

/// The host of `url`, which is an address of the app's list of sites or of a parsed request.
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string()
}

pub fn early(partial: &str, context: &Context) -> Early {
    let Some(intent) = parse(partial, context) else {
        return Early::Wait;
    };
    let Some(last) = intent.input.tokens.last().cloned() else {
        return Early::Wait;
    };
    let browser = intent.slots["browser"].as_str().map(str::to_string);
    match intent.id {
        "open-app" => match intent.slots["query"].as_str() {
            Some(query) => Early::Prepare(match known_site(query) {
                Some(site) => Preparation::Site {
                    host: host_of(&site.url),
                    browser: None,
                },
                None => Preparation::App(query.to_string()),
            }),
            None => Early::Wait,
        },
        "open-website" => match intent.slots["url"].as_str() {
            // "open youtube in brave": nothing more is to come.
            Some(_) if browser.is_some() && BROWSERS.contains(&last.as_str()) => Early::Act(intent),
            Some(url) => Early::Prepare(Preparation::Site {
                host: host_of(url),
                browser,
            }),
            None => Early::Wait,
        },
        "web-search" | "youtube" => Early::Prepare(Preparation::Browser(browser)),
        _ if closed(&intent, &last) => Early::Act(intent),
        _ => Early::Wait,
    }
}
