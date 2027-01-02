//! The command engine: the port of `src/main/commands`. Every ported matcher reads the normalised request; the best
//! score wins, then the higher priority, then the lower command number, as in the app (numbers and priorities are
//! generated from the TypeScript). Slots are the app's JSON.
//!
//! The parity test (tests/commands.rs) holds the matchers to the TypeScript engine on thousands of sentences: a matcher
//! gives the app's slots for the sentences that the app reads as its command, and nothing for any other.

pub mod assistant;
pub mod datetime;
pub mod hindi;
pub mod info;
pub mod natural;
pub mod normalize;
pub mod notch;
pub mod panel;
pub mod productivity;
pub mod system;
pub mod this_pc;
pub mod time;
pub mod tools;
pub mod web;
pub mod words;

use std::sync::LazyLock;

use chrono::{DateTime, NaiveDateTime, Offset, TimeDelta, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

pub use normalize::Input;
use web::js::{self, patterns};

/// The user's time zone: instants are read as its local time and back, as JavaScript's `Date` does.
pub trait Zone {
    fn local(&self, epoch_ms: i64) -> NaiveDateTime;
    fn epoch_ms(&self, local: NaiveDateTime) -> i64;
}

/// Any zone of chrono (`Utc` in the tests, `Local` in the app).
impl<Tz: TimeZone> Zone for Tz {
    fn local(&self, epoch_ms: i64) -> NaiveDateTime {
        DateTime::from_timestamp_millis(epoch_ms)
            .unwrap_or_default()
            .with_timezone(self)
            .naive_local()
    }

    fn epoch_ms(&self, local: NaiveDateTime) -> i64 {
        // As JavaScript: a time that happens twice is the first one, one that is skipped is after the gap. Worked out
        // from the offsets a day either side, as chrono's `Local` misreads the ends of a change.
        let offset = |utc: NaiveDateTime| self.offset_from_utc_datetime(&utc).fix();
        let before = offset(local - TimeDelta::days(1));
        let after = offset(local + TimeDelta::days(1));
        let utc = [before, after]
            .into_iter()
            .map(|by| local - by)
            .find(|&utc| utc + offset(utc) == local)
            .unwrap_or(local - before);
        utc.and_utc().timestamp_millis()
    }
}

/// An earlier request, which a follow-up may refer to.
#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub command_id: Option<String>,
    pub slots: Value,
    pub context: Value,
    /// When it was made, in milliseconds since the epoch.
    pub at: i64,
    /// The number of the request among the requests: the turns are in that order.
    pub request: u64,
}

pub struct Context<'a> {
    /// Now, in milliseconds since the epoch.
    pub now: i64,
    pub zone: &'a dyn Zone,
    /// The words were heard: a near miss of a command never runs it (no typo tolerance).
    pub heard: bool,
    /// The requests so far, the most recent last.
    pub turns: &'a [Turn],
}

/// What a matcher made of a request.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// 0 to 1: how sure it is.
    pub score: f64,
    pub slots: Value,
}

pub type Matcher = fn(&Input, &Context) -> Option<Found>;

/// The ported matchers, by command id.
pub fn matchers() -> impl Iterator<Item = (&'static str, Matcher)> {
    [
        web::MATCHERS,
        info::MATCHERS,
        productivity::MATCHERS,
        system::MATCHERS,
        assistant::MATCHERS,
        tools::MATCHERS,
    ]
    .into_iter()
    .flatten()
    .copied()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    number: u32,
    priority: i32,
    sends_words: bool,
    group: String,
    title: String,
    icon: String,
    examples: Vec<String>,
}

static REGISTRY: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../generated/command-registry.json"))
        .expect("generated/command-registry.json is written by gen/generate.mjs")
});

/// The groups of "what can you do" (`buildGallery`), with the commands that `listed` takes, in the app's order.
pub fn gallery(listed: impl Fn(&str) -> bool) -> Value {
    const GROUPS: [(&str, &str); 5] = [
        ("apps-web", "Apps & web"),
        ("info", "Info"),
        ("productivity", "Productivity"),
        ("system", "System"),
        ("assistant", "Assistant"),
    ];
    let groups = GROUPS.iter().filter_map(|(group, title)| {
        let mut members: Vec<&Entry> = REGISTRY
            .iter()
            .filter(|entry| entry.group == *group && !entry.examples.is_empty())
            .filter(|entry| listed(&entry.id))
            .collect();
        members.sort_by_key(|entry| entry.number);
        let commands: Vec<Value> = members
            .into_iter()
            .map(|entry| {
                json!({ "title": entry.title, "icon": entry.icon, "examples": entry.examples })
            })
            .collect();
        (!commands.is_empty()).then(|| json!({ "title": title, "commands": commands }))
    });
    Value::Array(groups.collect())
}

#[derive(Debug, Clone)]
pub struct Intent {
    pub id: &'static str,
    pub score: f64,
    pub slots: Value,
    pub input: Input,
}

/// Matches scoring below this are ignored.
const MIN_SCORE: f64 = 0.5;

/// A score from which a command is sure of the words.
const SURE: f64 = 0.9;

/// Compiles the patterns that the matchers read with, which are made when first used, so that the first request is
/// answered as fast as the next one (most of a second on a fast PC).
pub fn warm_up() {
    let context = Context {
        now: 0,
        zone: &Utc,
        heard: false,
        turns: &[],
    };
    for text in [
        "what time is it",
        "set a timer for 5 minutes",
        "remind me to call mom tomorrow at 5",
        "open notepad",
        "turn the volume up",
        "search the web for bees",
        "take a note buy milk",
        "weather in london",
        "tell me something",
        "what is 2 plus 2",
        "convert 5 km to miles",
        "add \"x\" to the start of the names of my files in downloads",
    ] {
        parse(text, &context);
    }
    // The Hindi words and the readings of other scripts.
    for text in ["volume badha do", "नोटपैड खोलो"] {
        understand(text, &context);
    }
    // Words that were heard are read exactly, and words that nothing reads are put another way.
    let heard = Context {
        heard: true,
        ..context
    };
    for text in ["what time is it", "shut chrome down"] {
        natural::understand_naturally(text, &heard);
    }
}

/// How long a question of a command waits for its answer.
const ANSWER_WINDOW_MS: i64 = 2 * 60 * 1000;

/// Whether the last request asked a question whose answer is welcome (`awaitsAnswer`).
pub fn awaits_answer(turns: &[Turn], now: i64) -> bool {
    turns.last().is_some_and(|turn| {
        turn.context["awaiting"].is_string() && now - turn.at <= ANSWER_WINDOW_MS
    })
}

/// The command whose question waits for words, if one does.
fn asking<'a>(context: &'a Context) -> Option<&'a str> {
    let turn = context.turns.last()?;
    turn.context.get("awaiting")?;
    turn.command_id.as_deref()
}

/// A command that reads the words, with what decides between two of them.
struct Candidate {
    id: &'static str,
    found: Found,
    priority: i32,
    number: u32,
}

impl Candidate {
    /// The higher score, then the higher priority, then the lower number.
    fn beats(&self, other: &Candidate) -> bool {
        if (self.found.score - other.found.score).abs() > 1e-9 {
            self.found.score > other.found.score
        } else if self.priority != other.priority {
            self.priority > other.priority
        } else {
            self.number < other.number
        }
    }
}

/// Commands that take the words in quotes letter for letter, so that quoted words are not rewritten for them.
const READS_QUOTED_TEXT: [&str; 4] = [
    "clipboard-history",
    "rename-files",
    "search-everything",
    "summarize-document",
];

patterns! {
    QUOTED_TEXT = r#"["“”][^"“”]+["“”]"#;
}

/// What a request means, as the app's `matchOf` reads it: the command of its English rewriting when the words are Hindi
/// or Hinglish, else of the words as said. The rewritten words are given too, for what reads the words again.
pub fn understand(text: &str, context: &Context) -> (Option<Intent>, Option<String>) {
    understand_keeping(text, context, false)
}

/// `understand`, where `keep` says that the words keep to this PC whatever these readings of them say.
fn understand_keeping(
    text: &str,
    context: &Context,
    keep: bool,
) -> (Option<Intent>, Option<String>) {
    // Latin words that were heard are not rewritten by their likeness to a Hindi word; Devanagari keeps the slack.
    let spoken = words::exactly(context.heard && !hindi::has_devanagari(text), || {
        hindi::normalize_utterance(text)
    });
    if !spoken.changed {
        return (parse_keeping(text, context, keep, None), None);
    }
    // The rewriting drops words that say whose a thing is: what the words as said keep to this PC, both readings keep.
    let kept = keep || this_pc::keeps_said(text);
    let rewritten = || parse_keeping(&spoken.text, context, kept, None);
    let said_as_is = || parse_keeping(text, context, keep, None);
    let intent = if js::test(&QUOTED_TEXT, text) {
        let said = said_as_is();
        if said
            .as_ref()
            .is_some_and(|said| READS_QUOTED_TEXT.contains(&said.id))
        {
            said
        } else {
            rewritten().or(said)
        }
    } else {
        // The words as said are read only when the rewriting reads nothing: reading Devanagari takes longer. The notch's
        // own Hindi is read first, as the rewriting knows none of its words ("फ़ाइल खोलो" comes out "open … fail").
        notch_as_said(text, context)
            .or_else(rewritten)
            .or_else(said_as_is)
    };
    (intent, Some(spoken.text))
}

/// The notch's command that words in Devanagari ask for as they are.
fn notch_as_said(text: &str, context: &Context) -> Option<Intent> {
    if !hindi::has_devanagari(text) {
        return None;
    }
    let input = normalize::normalize(text);
    let (id, found) = notch::MATCHERS
        .iter()
        .filter_map(|&(id, matcher)| Some((id, matcher(&input, context)?)))
        .max_by(|(_, a), (_, b)| a.score.total_cmp(&b.score))?;
    Some(Intent {
        id,
        score: found.score,
        slots: found.slots,
        input,
    })
}

/// The command of a request, or None (the fallback's).
pub fn parse(text: &str, context: &Context) -> Option<Intent> {
    parse_keeping(text, context, false, None)
}

/// `parse` without the command `except`: what the words would come to had it not been there (`handOn`).
pub fn parse_without(text: &str, context: &Context, except: &str) -> Option<Intent> {
    parse_keeping(text, context, false, Some(except))
}

/// `parse`, where `keep` says that the words keep to this PC whatever this reading of them says.
fn parse_keeping(
    text: &str,
    context: &Context,
    keep: bool,
    except: Option<&str>,
) -> Option<Intent> {
    let input = normalize::normalize(text);
    // Words that are only politeness ("okay", "thank you") are no command, but they may be the words that a command asked
    // for: it alone is given them.
    let answering = (input.text.is_empty() && !input.raw.trim().is_empty())
        .then(|| asking(context))
        .flatten();
    if input.text.is_empty() && answering.is_none() {
        return None;
    }
    // A search of the user's own things on this PC is never taken by a command that sends words out of it.
    let local = keep || this_pc::keeps_said(&input.raw);
    let read = |input: &Input, only: Option<&str>| {
        words::exactly(context.heard, || {
            if let Some(found) = web::apps::offered_choice(input, context) {
                let entry = REGISTRY.iter().find(|entry| entry.id == "open-app")?;
                return Some(Candidate {
                    id: "open-app",
                    found,
                    priority: entry.priority,
                    number: entry.number,
                });
            }
            let mut best: Option<Candidate> = None;
            for (id, matcher) in matchers() {
                if only.is_some_and(|asked| asked != id) || except == Some(id) {
                    continue;
                }
                let Some(entry) = REGISTRY.iter().find(|entry| entry.id == id) else {
                    continue;
                };
                if local && entry.sends_words {
                    continue;
                }
                let Some(mut found) = matcher(input, context) else {
                    continue;
                };
                if found.score.is_nan() || found.score < MIN_SCORE {
                    continue;
                }
                found.score = found.score.min(1.0);
                let candidate = Candidate {
                    id,
                    found,
                    priority: entry.priority,
                    number: entry.number,
                };
                if best.as_ref().is_none_or(|other| candidate.beats(other)) {
                    best = Some(candidate);
                }
            }
            // The Rust app's own, which the registry of the app's commands does not have.
            for (number, &(id, matcher)) in (1000..).zip(notch::MATCHERS) {
                if only.is_some_and(|asked| asked != id) {
                    continue;
                }
                let Some(found) = matcher(input, context) else {
                    continue;
                };
                let candidate = Candidate {
                    id,
                    found,
                    priority: 0,
                    number,
                };
                if best.as_ref().is_none_or(|other| candidate.beats(other)) {
                    best = Some(candidate);
                }
            }
            best
        })
    };
    let mut best = read(&input, answering);
    let mut used = None;
    let sure = |found: &Option<Candidate>| found.as_ref().is_some_and(|c| c.found.score >= SURE);
    if !sure(&best) {
        // What a greeting was said before is read as if said without it: "hey, remind me the code is 48291" asks when,
        // and keeps its words.
        let base = ungreeted(&input);
        // Only politeness is left ("hey, thank you"): it is the answer of the command that asked, as without the
        // greeting.
        let waiting = base
            .as_ref()
            .is_some_and(|base| base.text.is_empty())
            .then(|| asking(context))
            .flatten();
        // On a tie the words without the greeting are taken: an answer ("hey, buy milk") is saved without it.
        if let Some(base) = &base
            && (!base.text.is_empty() || waiting.is_some())
            && let Some(again) = read(base, waiting.or(answering))
            && best.as_ref().is_none_or(|best| !best.beats(&again))
        {
            (best, used) = (Some(again), Some(base.clone()));
        }
        // "now" is read off only if that is not enough, and then only to be sure or to answer a question ("five now"): a
        // note keeps its "now".
        let base = base.unwrap_or_else(|| input.clone());
        let bare = js::replace_first(&NOW_AFTER, &base.text, "");
        if !sure(&best) && bare != base.text && !bare.is_empty() {
            let plain = Input {
                raw: base.raw.clone(),
                ..normalize::normalize(&bare)
            };
            if let Some(again) = read(&plain, answering)
                && (again.found.score >= SURE
                    || (best.is_none() && asking(context) == Some(again.id)))
            {
                (best, used) = (Some(again), Some(plain));
            }
        }
    }
    best.map(|Candidate { id, found, .. }| Intent {
        id,
        score: found.score,
        slots: found.slots,
        input: used.unwrap_or(input),
    })
}

/// The words without the greetings before them, as read and as written ("Hey Beekeeper, alright, Rename my files" as
/// "Rename my files"); None when nothing is taken off.
fn ungreeted(input: &Input) -> Option<Input> {
    // Off the words as said first: normalizing "hey, thank you" leaves only the greeting.
    let said = js::replace_first(&GREETING, &input.raw, "");
    let mut text = normalize::normalize(&said).text;
    for _ in 0..3 {
        // Normalized again each time: what a greeting or a wake phrase hid ("please beekeeper, …", "hey, said …") is
        // read as at the start.
        let next = normalize::normalize(&js::replace_first(&GREETING, &text, "")).text;
        if next == text {
            break;
        }
        text = next;
    }
    if text == input.text {
        return None;
    }
    // As written from the first word that is read the same, so that what a command takes from them keeps its capitals.
    let mut starts = said
        .char_indices()
        .filter(|&(at, c)| {
            !js::is_space(c) && said[..at].chars().next_back().is_none_or(js::is_space)
        })
        .map(|(at, _)| at)
        .take(16);
    let raw = starts
        .find(|&at| normalize::normalize(&said[at..]).text == text)
        .map_or(said.as_str(), |at| &said[at..])
        .to_string();
    let tokens = text
        .split(' ')
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    Some(Input { raw, text, tokens })
}

/// The words without greetings before them and "now" after them, however one hides another ("alright, hey beekeeper,
/// stop it, now").
pub(crate) fn plain_request(words: &str) -> String {
    let mut text = normalize::normalize(&js::replace_first(&GREETING, words, "")).text;
    for _ in 0..3 {
        let bare = js::replace_first(&NOW_AFTER, &js::replace_first(&GREETING, &text, ""), "");
        let next = normalize::normalize(&bare).text;
        if next == text {
            break;
        }
        text = next;
    }
    text
}

patterns! {
    // Greetings before a request ("hey there, open chrome"), and "now" after it ("take a screenshot now"): read without
    // them when no command is sure with them.
    GREETING = r"(?i)^\s*(?:(?:hey|hi|hello|yo|alright|all right)(?:\s+there)?[\s,]+)+";
    NOW_AFTER = r"\s+now$";
}
