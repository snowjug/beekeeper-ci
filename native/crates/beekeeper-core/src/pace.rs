//! How long the end of a request is waited for. It depends on what was said: a command that is complete ("volume up")
//! acts as soon as the speaker stops, one that may go on ("open youtube … in brave") waits a moment, and open text (a
//! search, a note, a question) or a dangling word waits longer. Destructive commands are never early.

use crate::apps::{InstalledApp, known_site, query_variants};

/// How long after the last word a request is taken as over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Complete, harmless and nothing more to say: the moment the speaker stops.
    Now,
    /// A web search: its page is to load within half a second of the last word (the owner, 2 January).
    Search,
    /// Complete, but more may follow.
    Soon,
    /// Open text, or an action that can't be taken back.
    Later,
    /// Words that need more after them.
    Unfinished,
}

impl Pace {
    /// The quiet after speech that ends the request, in milliseconds.
    pub fn quiet_ms(self) -> u32 {
        match self {
            Pace::Now => 100,
            Pace::Search => 250,
            Pace::Soon => 300,
            Pace::Later => 700,
            Pace::Unfinished => 1200,
        }
    }

    /// Words that stand unchanged this long end the request where the room never goes quiet (a fan, a television).
    pub fn standing_ms(self) -> u32 {
        match self {
            Pace::Now => 700,
            Pace::Search => 1000,
            Pace::Soon => 1200,
            Pace::Later => 2000,
            Pace::Unfinished => 3000,
        }
    }
}

/// Words after which a search goes on: "the best … laptop", "the nearest … pharmacy".
const SEARCH_GOES_ON: &[&str] = &[
    "best", "cheapest", "how", "latest", "nearest", "top", "what", "which",
];

/// Words after which a request goes on.
#[rustfmt::skip]
const DANGLING: &[&str] = &[
    "a", "an", "and", "at", "by", "for", "from", "into", "my", "of", "or", "the", "then", "to", "with",
];
/// "in" and "on" dangle unless they end a verb of these ("turn wifi on", "zoom in").
const PHRASAL: &[&str] = &["log", "plug", "power", "sign", "switch", "turn", "zoom"];

/// Verbs that need something after them.
#[rustfmt::skip]
const NEEDS_MORE: &[&str] = &[
    "call", "close", "convert", "define", "find", "go", "launch", "open", "play", "remind", "search", "set", "show",
    "start", "switch", "take", "turn", "write",
];

/// Commands that are complete as soon as they are said.
const NOW: &[&str] = &["media", "stop"];
/// Commands whose words are open text, or whose action is not to be taken back.
#[rustfmt::skip]
const LATER: &[&str] = &[
    "arrange-windows", "clipboard-writing", "close-app", "find-duplicates", "found-file", "notes", "organize-files",
    "paste-into", "power", "recycle-bin", "reminder", "rename-files", "routines", "search-everything", "search-files",
    "suggest-organization", "summarize-document", "undo-file-changes", "web-search", "workspace",
];

/// The pace of `text`, which the command `id` reads with `slots` (None: no command does).
pub fn pace(text: &str, id: Option<&str>, slots: &serde_json::Value) -> Pace {
    let lower = text.to_lowercase();
    // The recogniser punctuates: "What time is it?" ends in "it".
    let words: Vec<&str> = lower
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .collect();
    let Some(last) = words.last() else {
        return Pace::Unfinished;
    };
    let phrasal = words.iter().any(|word| PHRASAL.contains(word));
    let dangles = DANGLING.contains(last) || (matches!(*last, "in" | "on") && !phrasal);
    if dangles || (words.len() == 1 && NEEDS_MORE.contains(last)) {
        return Pace::Unfinished;
    }
    let Some(id) = id else {
        return Pace::Later;
    };
    let action = slots["action"].as_str().unwrap_or_default();
    match id {
        id if NOW.contains(&id) => Pace::Now,
        // A step or mute is complete; a level may go on ("fifty … five").
        "volume" | "brightness" if action != "set" => Pace::Now,
        _ if closed(id, &words) => Pace::Now,
        "window-control" if action == "close" => Pace::Later,
        // "on youtube", "in brave": where a search goes is said last.
        "youtube" if ends_with_place(&words) => Pace::Soon,
        "youtube" => Pace::Later,
        "web-search" if !SEARCH_GOES_ON.contains(last) => Pace::Search,
        id if LATER.contains(&id) => Pace::Later,
        _ => Pace::Soon,
    }
}

/// Browsers that may be named at the end.
const BROWSERS: &[&str] = &["brave", "chrome", "edge", "firefox"];

/// Whether `query` names an installed app that nothing still to be said would turn into another: no app's name goes on
/// from it ("visual studio" … "code"), and it is no website, which "… in Brave" would send elsewhere.
pub fn names_one_app(query: &str, apps: &[InstalledApp]) -> bool {
    let names = query_variants(query);
    // "the YouTube app" is the site too.
    std::iter::once(query)
        .chain(names.iter().map(String::as_str))
        .all(|name| known_site(name).is_none())
        && names.iter().any(|name| {
            apps.iter().any(|app| app.key == *name)
                && !apps.iter().any(|app| {
                    let rest = app.key.strip_prefix(name.as_str());
                    rest.is_some_and(|rest| rest.starts_with(' '))
                })
        })
}

/// Whether the last words close the request: nothing more would make it another. Not the time ("… in London"), a
/// screenshot ("… of this window") or the lock: a breath there must not cut them off.
fn closed(id: &str, words: &[&str]) -> bool {
    let last = words.last().copied().unwrap_or_default();
    match id {
        "battery" => matches!(last, "battery" | "charge" | "left" | "level" | "percentage"),
        // "… in Brave", "… in Chrome browser": the browser is said last.
        "open-app" | "open-website" | "youtube" => {
            matches!(words, [.., "in", browser] | [.., browser, "browser"] if BROWSERS.contains(browser))
        }
        _ => false,
    }
}

fn ends_with_place(words: &[&str]) -> bool {
    match words {
        [.., "on" | "in", "youtube"] => true,
        [.., "on" | "in", browser] => BROWSERS.contains(browser),
        _ => false,
    }
}
