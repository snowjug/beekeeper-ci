//! What a request may point at (the owner's item 3): the program in front, what was just said and answered, and words
//! like "that" put back ("open that in brave").

use std::collections::{HashSet, VecDeque};

use serde_json::Value;

use crate::actions::summarize;
use crate::apps::known_site;
use crate::commands::Turn;
use crate::commands::normalize::normalize;
use crate::commands::this_pc::keeps_said;
use crate::commands::web::js::{self, patterns};

/// The most of the exchanges that a follow-up or a model is given.
pub const RECENT: usize = 6;

/// Programs whose name and windows are kept to themselves.
const PRIVATE_PROGRAMS: [&str; 10] = [
    "1password",
    "bitwarden",
    "dashlane",
    "enpass",
    "keepass",
    "keepassxc",
    "lastpass",
    "nordpass",
    "proton pass",
    "seahorse",
];

/// The program that was in front when the bar was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveApp {
    pub name: String,
}

impl ActiveApp {
    /// None for a password manager.
    pub fn new(name: &str) -> Option<Self> {
        let plain = name.to_lowercase();
        let plain = plain.strip_suffix(".exe").unwrap_or(&plain);
        (!PRIVATE_PROGRAMS.contains(&plain)).then(|| Self {
            name: name.to_string(),
        })
    }
}

/// A request and what it was answered, in one line each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    pub said: String,
    /// Empty for an answer that holds something private.
    pub answered: String,
    /// The words are about things of this PC that no search engine or cloud model should be told.
    pub keeps_here: bool,
}

/// What was asked and answered lately in this session, the oldest first. Cleared with the history and when a private
/// session ends: a request that runs meanwhile is left out of it, and of everything else a follow-up may use.
#[derive(Debug, Default)]
pub struct Recent {
    /// With the number of each request.
    rows: VecDeque<(u64, Exchange)>,
    cleared: u64,
}

impl Recent {
    /// How often it was cleared: what began before the last time is not kept.
    pub fn cleared(&self) -> u64 {
        self.cleared
    }

    /// The exchange of the request with this number, in the order asked.
    pub fn push(&mut self, request: u64, said: &str, cards: &[Value]) {
        let private = cards.iter().any(|card| card["sensitive"] == true);
        let exchange = Exchange {
            said: said.to_string(),
            answered: if private {
                String::new()
            } else {
                summarize(cards)
            },
            keeps_here: keeps_said(said),
        };
        let place = self
            .rows
            .partition_point(|(earlier, _)| *earlier <= request);
        self.rows.insert(place, (request, exchange));
        while self.rows.len() > RECENT {
            self.rows.pop_front();
        }
    }

    /// Those of these requests are dropped.
    pub fn forget(&mut self, requests: &HashSet<u64>) {
        self.rows.retain(|(request, _)| !requests.contains(request));
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.cleared += 1;
    }

    pub fn exchanges(&self) -> Vec<Exchange> {
        self.rows.iter().map(|(_, row)| row.clone()).collect()
    }
}

/// What a request is given besides its words.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub app: Option<ActiveApp>,
    pub recent: Vec<Exchange>,
    /// The selected text, when the words point at it (not read yet).
    pub selection: Option<String>,
}

impl Snapshot {
    /// The context of a request asked now; `front` is the program in front.
    pub fn take(front: Option<&str>, recent: &Recent) -> Self {
        Self {
            app: front.and_then(ActiveApp::new),
            recent: recent.exchanges(),
            selection: None,
        }
    }
}

patterns! {
    THERE_IN_BROWSER = r"^(?:now )?(?:(?:open|show|load|launch|play|search(?: for)?|do|try) )?(?:that|it|this|that one|the same(?: thing)?)(?: again)? (?:in|on|with) (?:the )?(brave|chrome|google chrome|edge|microsoft edge|firefox)(?: browser)?$";
    THAT_ON_YOUTUBE = r"^(?:now )?(?:(?:search(?: for)?|play|open|show|find|do) )(?:that|it|this|that one|the same(?: thing)?)(?: again)? on youtube$";
}

/// "open that in brave" after "search for lofi" is "search for lofi in brave": the words with what "that" was put in,
/// from the latest request that had something to open. None for other words.
pub fn refer_back(words: &str, turns: &[Turn]) -> Option<String> {
    let said = normalize(words).text;
    let browser =
        js::captures(&THERE_IN_BROWSER, &said).and_then(|groups| groups[1].map(str::to_string));
    let youtube = js::test(&THAT_ON_YOUTUBE, &said);
    if browser.is_none() && !youtube {
        return None;
    }
    let turn = turns.iter().rev().find(|turn| {
        matches!(
            turn.command_id.as_deref(),
            Some("web-search" | "youtube" | "open-website" | "open-app")
        )
    })?;
    let slot = |name: &str| turn.slots[name].as_str().filter(|text| !text.is_empty());
    let what = match turn.command_id.as_deref()? {
        "web-search" if youtube => format!("search youtube for {}", slot("query")?),
        "youtube" => format!("play {} on youtube", slot("query")?),
        "web-search" if slot("engine") == Some("google") => {
            format!("search google for {}", slot("query")?)
        }
        "web-search" => format!("search for {}", slot("query")?),
        "open-website" if !youtube => format!("open {}", slot("url")?),
        "open-app" if !youtube => {
            let query = slot("query")?;
            known_site(query)?;
            format!("open {query}")
        }
        _ => return None,
    };
    Some(match browser {
        Some(browser) => format!("{what} in {browser}"),
        None => what,
    })
}
