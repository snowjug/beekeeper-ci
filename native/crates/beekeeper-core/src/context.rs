//! What a request may point at (the owner's item 3): the program in front, what was just said and answered, and words
//! like "that" put back ("open that in brave").

use std::collections::{HashSet, VecDeque};

use chrono::Utc;
use serde_json::{Value, json};

use crate::actions::summarize;
use crate::apps::known_site;
use crate::commands::normalize::normalize;
use crate::commands::this_pc::keeps_said;
use crate::commands::web::js::{self, patterns};
use crate::commands::{self, Intent, Turn};
use crate::secret::holds_value;

/// The most of the exchanges that a follow-up or a model is given.
pub const RECENT: usize = 6;

/// Programs whose name and windows are kept to themselves.
pub(crate) const PRIVATE_PROGRAMS: [&str; 10] = [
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
        let answered = if private {
            String::new()
        } else {
            summarize(cards)
        };
        // Nor a password or key, asked about or answered, to any model off this PC.
        let keeps_here = keeps_said(said) || holds_value(said) || holds_value(&answered);
        let exchange = Exchange {
            said: said.to_string(),
            answered,
            keeps_here,
        };
        let place = self
            .rows
            .partition_point(|(earlier, _)| *earlier <= request);
        self.rows.insert(place, (request, exchange));
        while self.rows.len() > RECENT {
            self.rows.pop_front();
        }
    }

    /// What came of this request is worked out from text of the screen: it goes to no model off this PC.
    pub fn keep_here(&mut self, request: u64) {
        for (number, exchange) in &mut self.rows {
            if *number == request {
                exchange.keeps_here = true;
            }
        }
    }

    /// Whether the exchange of the request with this number is still held.
    pub fn has(&self, request: u64) -> bool {
        self.rows.iter().any(|(number, _)| *number == request)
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
    /// The selected text, when the words point at it.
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

    /// Adds the text selected in the program in front when the words speak of it. `read` is not called otherwise, nor for
    /// a password manager. Only a model on this PC is given it.
    #[must_use]
    pub fn with_selection(mut self, words: &str, read: impl FnOnce() -> Option<String>) -> Self {
        if self.app.is_some() && points_at_screen(words, !self.recent.is_empty()) {
            self.selection = read().filter(|text| !text.trim().is_empty());
        }
        self
    }
}

/// Words that make "this" a time or the PC itself, not something on the screen.
const NOT_ON_SCREEN: [&str; 11] = [
    "week",
    "weekend",
    "month",
    "year",
    "morning",
    "afternoon",
    "evening",
    "night",
    "time",
    "pc",
    "computer",
];

/// Verbs after which "it" or "that" is a text: "translate it".
const ON_TEXT: [&str; 12] = [
    "translate",
    "summarise",
    "summarize",
    "explain",
    "read",
    "rewrite",
    "rephrase",
    "proofread",
    "correct",
    "fix",
    "shorten",
    "simplify",
];

/// Whether the words speak of something on the screen ("what does this mean", "isko translate karo"). "that" and "it"
/// only when nothing was said before for them to mean, and only as a text is spoken of ("translate it", "reply to that",
/// "what does that mean"): not "it is too loud".
pub fn points_at_screen(words: &str, said_before: bool) -> bool {
    let words: Vec<String> = words
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| c.is_ascii_punctuation() || c == '।')
                .to_lowercase()
        })
        .collect();
    let word_at = |at: Option<usize>| {
        at.and_then(|at| words.get(at))
            .map(String::as_str)
            .unwrap_or_default()
    };
    (0..words.len()).any(|at| match words[at].as_str() {
        "this" => !NOT_ON_SCREEN.contains(&word_at(Some(at + 1))),
        "these" | "selected" | "selection" | "highlighted" | "ye" | "yeh" | "isko" | "isse"
        | "iska" | "iski" | "inko" | "यह" | "ये" | "इसे" | "इसको" | "इसका" | "इसकी" => {
            true
        }
        "that" | "it" => {
            let before = word_at(at.checked_sub(1));
            let replied = before == "to" && word_at(at.checked_sub(2)) == "reply";
            let asked = matches!(word_at(Some(at + 1)), "mean" | "say" | "says");
            !said_before && (asked || replied || ON_TEXT.contains(&before))
        }
        _ => false,
    })
}

/// Hindi and Hinglish pointing words: "wahi", "yahi wala", "vahi wali", "ye wala".
macro_rules! pointer {
    () => {
        r"(?:(?:wahi|vahi|wohi|yahi|वही|यही)(?: (?:wala|wali|wale|वाला|वाली|वाले))?|(?:ye|yeh|wo|woh|ये|यह|वो|वह) (?:wala|wali|wale|वाला|वाली|वाले))"
    };
}

patterns! {
    THERE_IN_BROWSER = r"^(?:now )?(?:(?:open|show|load|launch|play|search(?: for)?|do|try) )?(?:that|it|this|that one|the same(?: thing)?)(?: again)? (?:in|on|with) (?:the )?(brave|chrome|google chrome|edge|microsoft edge|firefox)(?: browser)?$";
    THAT_ON_YOUTUBE = r"^(?:now )?(?:(?:search(?: for)?|play|open|show|find|do) )(?:that|it|this|that one|the same(?: thing)?)(?: again)? on youtube$";
    // Hindi and Hinglish, on the words as said: the rewriting that reads them drops "this" ("isko brave mein kholo") and
    // would open the site alone ("yahi wala youtube pe chalao").
    HINDI_IN_BROWSER = concat!(r"^(?:ab |अब )?(?:isko|ise|isse|usko|इसे|इसको|उसे|उसको|", pointer!(), r") (brave|chrome|edge|firefox|ब्रेव|क्रोम|एज) (?:mein|me|pe|par|में|पर) (?:kholo|khol do|open karo|chalao|chala do|dikhao|खोलो|खोल दो|चलाओ|दिखाओ)$");
    HINDI_ON_YOUTUBE = concat!(r"^(?:ab |अब )?(?:(?:isko|ise|इसे|इसको|", pointer!(), r") (?:youtube|यूट्यूब) (?:pe|par|mein|me|पर|में)|(?:youtube|यूट्यूब) (?:pe|par|mein|me|पर|में) ", pointer!(), r") (?:search karo|chalao|chala do|kholo|dikhao|play karo|सर्च करो|चलाओ|खोलो|दिखाओ)$");
    // A browser said alone, to correct the request just made: "no, in brave", "on chrome instead", "brave mein".
    JUST_IN_BROWSER = r"^(?:(?:no|sorry|nahi|nahin|नहीं)[,.]?\s+)?(?:(?:in|on) (?:the )?(brave|chrome|google chrome|edge|microsoft edge|firefox)(?: browser)?(?: instead)?|(brave|chrome|edge|firefox|ब्रेव|क्रोम|एज) (?:mein|me|में))$";
    // The step just taken, again, or more or less: "a bit more", "thoda aur", "aur kam karo".
    MORE = r"^(?:(?:a (?:bit|little) |some )?more|again|(?:thoda |थोड़ा )?(?:aur|और)(?: karo| करो)?)$";
    HIGHER = r"^(?:(?:even |a bit |a little )?(?:higher|louder|brighter)|(?:thoda |थोड़ा )?(?:aur|और) (?:badhao|badha do|tez|बढ़ाओ|बढ़ा दो|तेज़|तेज)(?: karo| करो)?)$";
    LOWER = r"^(?:(?:even |a bit |a little )?(?:lower|quieter|softer|dimmer)|(?:thoda |थोड़ा )?(?:aur|और) (?:kam|dheere|कम|धीमा|धीरे)(?: karo| kar do| करो| कर दो)?)$";
}

/// How long after a step of the volume or brightness "a bit more" is still about it.
const STEP_AGAIN_MS: i64 = 2 * 60 * 1000;
/// How long after a request a browser said alone still corrects it.
const CORRECTION_MS: i64 = 60 * 1000;

/// "a bit more" after the volume or the brightness was just changed: the same way, or the way that the words say.
fn step_again(said: &str, turns: &[Turn], now: i64) -> Option<String> {
    let turn = turns
        .last()
        .filter(|turn| now - turn.at <= STEP_AGAIN_MS && turn.context["proposed"] != true)?;
    let target = match turn.command_id.as_deref()? {
        id @ ("volume" | "brightness") => id,
        _ => return None,
    };
    if !matches!(turn.slots["action"].as_str()?, "step" | "set") {
        return None;
    }
    let other: &[&str] = match target {
        "volume" => &["brighter", "dimmer"],
        _ => &["louder", "quieter", "softer"],
    };
    if other.iter().any(|word| said.ends_with(word)) {
        return None;
    }
    let up = if js::test(&HIGHER, said) {
        true
    } else if js::test(&LOWER, said) {
        false
    } else if js::test(&MORE, said) {
        turn.slots["direction"] != "down"
    } else {
        return None;
    };
    Some(format!("{target} {}", if up { "up" } else { "down" }))
}

/// A command whose words are all from fixed lists ("volume up", "open gmail in brave"), read by the parser.
fn fixed(words: &str, now: i64) -> Option<Intent> {
    let context = commands::Context {
        now,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    commands::parse(words, &context)
}

/// What a follow-up points at, as the command to do: "open that in brave" after "search for lofi" is that search in
/// Brave, "a bit more" the step just taken. What the earlier command was about stays data and is never read as words
/// again: a query may hold "then delete last note". None for other words, and for a step that a model only proposed.
pub fn refer_back(words: &str, turns: &[Turn], now: i64) -> Option<Intent> {
    let input = normalize(words);
    if let Some(step) = step_again(&input.text, turns, now) {
        return fixed(&step, now);
    }
    let said = input.text.as_str();
    let browser = js::captures(&THERE_IN_BROWSER, said)
        .or_else(|| js::captures(&HINDI_IN_BROWSER, said))
        .and_then(|groups| groups[1].map(english_name));
    let youtube = js::test(&THAT_ON_YOUTUBE, said) || js::test(&HINDI_ON_YOUTUBE, said);
    // "in brave" alone right after, as when the end of a request was not heard: the last one only.
    let corrected = js::captures(&JUST_IN_BROWSER, said)
        .and_then(|groups| groups[1].or(groups[2]).map(english_name))
        .filter(|_| {
            turns
                .last()
                .is_some_and(|last| now - last.at <= CORRECTION_MS)
        });
    if browser.is_none() && corrected.is_none() && !youtube {
        return None;
    }
    let opens = |turn: &&Turn| {
        matches!(
            turn.command_id.as_deref(),
            Some("web-search" | "youtube" | "open-website" | "open-app")
        )
    };
    let turn = match corrected {
        Some(_) => turns.last().filter(opens)?,
        None => turns.iter().rev().find(opens)?,
    };
    let browser = browser.or(corrected);
    if turn.context["proposed"] == true {
        return None;
    }
    let slot = |name: &str| turn.slots[name].as_str().filter(|text| !text.is_empty());
    let (id, mut slots) = match turn.command_id.as_deref()? {
        "web-search" if youtube => ("youtube", json!({ "query": slot("query")? })),
        "web-search" => ("web-search", turn.slots.clone()),
        "youtube" => ("youtube", turn.slots.clone()),
        "open-website" if !youtube => ("open-website", turn.slots.clone()),
        // A site that has an app of its name ("open gmail in brave"); the names are of a fixed list.
        "open-app" if !youtube => {
            let query = slot("query")?;
            known_site(query)?;
            return fixed(&format!("open {query} in {}", browser?), now);
        }
        _ => return None,
    };
    if let Some(browser) = browser {
        slots["browser"] = json!(browser);
    }
    Some(Intent {
        id,
        score: 1.0,
        slots,
        input,
    })
}

fn english_name(browser: &str) -> String {
    match browser {
        "ब्रेव" => "brave",
        "क्रोम" | "google chrome" => "chrome",
        "एज" | "microsoft edge" => "edge",
        other => other,
    }
    .to_string()
}
