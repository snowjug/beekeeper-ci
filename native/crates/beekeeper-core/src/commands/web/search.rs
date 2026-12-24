//! Web and YouTube searches (`apps-web/web-search.ts`, `youtube.ts`, `tidyQuery` of `cards.ts`).

use icu_normalizer::ComposingNormalizerBorrowed;
use serde_json::json;

use super::browsers::{
    Asked, browser_named, open_browser, opened_in_browser, search_browser, youtube_in_browser,
};
use super::domain::{parse_website, without_descriptor};
use super::js::{self, patterns};
use crate::apps::known_site;
use crate::commands::this_pc::mask_quotes;
use crate::commands::words::match_leading_verb;
use crate::commands::{Context, Found, Input};

/// The length of the longest search, in the UTF-16 units that the app counts.
const MAX_QUERY_UNITS: usize = 200;
/// The longest name that "open … in chrome" searches for.
const MAX_OPENED_WORDS: usize = 6;

/// Words that start another step after "then" or a full stop, or after "and" whatever follows.
macro_rules! step_verbs {
    () => {
        r"open|copy|send|e-?mail|save|tell|show|read|download|click|summari[sz]e"
    };
}
/// More of them, which after a bare "and" may be part of what is searched for ("hotels and check availability"): they
/// count there only with a thing to act on.
macro_rules! more_verbs {
    () => {
        r"close|quit|exit|kill|launch|start|run|play|pause|stop|set|turn|mute|unmute|take|lock|remind|add|make|create|write|delete|remove|move|attach|share|print|upload|post|translate|go|switch|check|minimi[sz]e|maximi[sz]e"
    };
}
/// Something of the PC, a timer however long it is said to be, or a thing of theirs.
macro_rules! command_object {
    () => {
        r"(?:(?:up|down|on|off)\s+)?(?:(?:(?:the|my|a|an)\s+)?(?:chrome|edge|firefox|browser|notepad|calculator|spotify|word|excel|settings|volume|brightness|sound|music|timer|alarm|reminder|note|screenshot|pc|computer|window|app|tab|bluetooth|wi-?fi|lights?)|(?:[\w-]+\s+){0,4}?(?:timer|alarm|reminder|stopwatch)|(?:my|our)\s+(?:[\w-]+\s+){0,2}(?:notes?|documents?|docs?|files?|photos?|pictures?|pdfs?|downloads?|desktop|folders?|e-?mails?|mail|screenshots?|clipboard|history|videos?|music|contacts|calendar))\b"
    };
}
/// Verbs that a question names together ("open and close", "how to start and stop"): that "and" starts no step.
const PAIRED_VERBS: [(&str, &str); 13] = [
    (r"open(?:s|ing)?", r"clos(?:e|es|ing)|shut"),
    (r"start(?:s|ing)?", r"stop(?:s|ping)?"),
    (r"turn(?:ing)?\s+on", r"(?:turn(?:ing)?\s+)?off"),
    (r"enabl(?:e|es|ing)", r"disabl(?:e|es|ing)"),
    (r"connect(?:s|ing)?", r"disconnect(?:s|ing)?"),
    (r"add(?:s|ing)?", r"remov(?:e|es|ing)|delet(?:e|es|ing)"),
    (r"install(?:s|ing)?", r"uninstall(?:s|ing)?"),
    (r"cop(?:y|ies|ying)", r"past(?:e|es|ing)"),
    (r"mut(?:e|es|ing)", r"unmut(?:e|es|ing)"),
    (r"lock(?:s|ing)?", r"unlock(?:s|ing)?"),
    (r"zip(?:s|ping)?", r"unzip(?:s|ping)?"),
    (r"paus(?:e|es|ing)", r"resum(?:e|es|ing)|play(?:s|ing)?"),
    (r"minimi[sz](?:e|es|ing)", r"maximi[sz](?:e|es|ing)"),
];

/// No pair of verbs at this "and".
fn not_a_pair() -> String {
    PAIRED_VERBS
        .iter()
        .map(|(first, second)| {
            format!(r"(?!(?<=\b(?:{first})(?:\s+\w+)?\s)and\s+(?:then\s+)?(?:{second})\b)")
        })
        .collect()
}

/// Closing or silencing anything, and "remind me", are another step ("… and close discord"): not where the words go on
/// what is searched for ("close to", "how to quit smoking", "close contacts", "songs that remind me of summer").
fn always_a_step() -> String {
    [
        &not_a_pair(),
        r"\band\s+(?:(?:then|please)\s+)?(?:remind\s+me(?!\s+of\b)\b|(?<!\b(?:how\s+(?:to|do\s+(?:i|you))|tips\s+(?:to|for)|ways?\s+to)\s+(?:close|quit|exit|kill|mute|unmute)\b[^.?!]*)(?:close|quit|exit|kill|mute|unmute)\s+(?!(?:to|by|enough|together|up|down|early|late|smoking|drinking|vaping|signs?|strateg\w*|interviews?|polls?|routes?|doors?|contacts?|friends?|family|calls?|range|matches|encounters?|combat|ties|relationships?|proximity)\b)\S)",
    ]
    .concat()
}

/// A request that goes on to another step ("search for cats and email them to sam", "… cats then close chrome",
/// "… cats. save it") is not only a search.
fn more_steps() -> String {
    [
        r"(?:\bthen\s+|[.?!;]\s+)(?:(?:then|please|and)\s+)?(?:",
        step_verbs!(),
        "|",
        more_verbs!(),
        r")\b|",
        &not_a_pair(),
        r"\band\s+(?:(?:then|please)\s+)?(?:(?:",
        step_verbs!(),
        r")\b|(?:",
        more_verbs!(),
        r")\s+(?:it\b|",
        command_object!(),
        "))|",
        &always_a_step(),
    ]
    .concat()
}

patterns! {
    // "google best pizza", "bing weather paris", "google search for cats".
    ENGINE_FIRST = r"^(google|bing)\s+(?:search\s+)?(?:for\s+|about\s+)?(.+)$";
    // "search for cats", "look up electron docs", "search the web for x", "find x on google".
    VERB_FIRST = r"^(?:(?:do|run|perform)\s+a\s+)?(?:(?:web|internet|online)\s+)?(search|look\s?up|find)\s+(.+)$";
    LEADING_ENGINE = r"^(?:(?:on|in|using|with|via|through)\s+)?(?:the\s+)?(web|internet|net|online|google|bing|youtube)(?:\s+(?:for|about))?\s+(.+)$";
    ONLY_AN_ENGINE = r"^(?:the\s+)?(?:web|internet|net|online|google|bing)$";
    TRAILING_ENGINE = r"^(.+?)\s+(?:(?:on|in|using|with|via|through)\s+(?:the\s+)?(web|internet|net|google|bing|youtube)|online)$";
    // Searching these is a job for other commands (notes, screen search, definitions).
    NOT_A_WEB_QUERY = r"^(?:for|about|up|the|a|an|me|something|anything|this|that|it|these|those|the screen|my screen|screen|the image|this image|what'?s on (?:my )?screen)$|^(?:(?:my|the)\s+)?(?:notes?|reminders?|timers?|alarms?|history)(?:\s|$)";
    DEFINITION_QUERY = r"^(?:the\s+)?(?:meaning|definitions?)\s+of\b";
    LEADING_PREPOSITION = r"^(?:for|about|up)\s+";

    // "play despacito on youtube", "watch cat videos on youtube".
    PLAY_ON_YOUTUBE = r"^(?:play|watch|put on|stream|show me|show)\s+(.+?)\s+(?:on|in|from|via|using|at)\s+youtube$";
    // "search for cats on youtube", "look up lofi on youtube".
    SEARCH_ON_YOUTUBE = r"^(?:search|find|look\s?up)\s+(?:for\s+)?(.+?)\s+(?:on|in|from|via|using|at)\s+youtube$";
    // "search youtube for cats", "find on youtube cats".
    SEARCH_YOUTUBE = r"^(?:search|find|look\s?up)\s+(?:on\s+|in\s+)?youtube(?:\s+for)?\s+(.+)$";
    // "youtube lofi beats", "youtube search cats".
    YOUTUBE_FIRST = r"^youtube\s+(?:search\s+)?(?:for\s+)?(.+)$";
    FILLER = r"^(?:some|a|an|the|any)\s+";
    // "open youtube and search for cats", "go to youtube and play despacito".
    OPEN_THEN = r"^(?:open|go\s+to|launch|take\s+me\s+to)\s+you\s?tube\s+(?:and\s+(?:then\s+)?|then\s+)?(?:search|look\s?up|find|play|watch|put\s+on)\s+(?:(?:for|up)\s+)?(.+)$";
    // "open chrome and …", "take me to bing then …": a browser (or a search site) opened for what follows.
    BROWSER_PREFIX = concat!("^", open_browser!());
    // "open google and search for cats", "open chrome and search cats": the search is made in the browser, when one is
    // named.
    BROWSER_THEN = concat!("^", open_browser!(), r"(search|look\s?up|find|google)\s+(.+)$");
    // "search on chrome for cats": the browser is where the search is made.
    LEADING_BROWSER = r"^(?:in|on|using|with)\s+(?:(?:the|my)\s+)?((?:google\s+)?chrome|(?:microsoft\s+)?edge|firefox|brave)(?:\s+browser)?\s+for\s+(.+)$";
    THE_BROWSER = r"^(?:(?:the|my)\s+)?browser$";
    // Things of a browser, words that name nothing, the user's own things and files: "open … in chrome" searches for
    // none of them.
    NOTHING_TO_SEARCH = r"\b(?:tabs?|windows?|incognito|private|settings|downloads|history|bookmarks|extensions)\b|^(?:my|our)\b|^(?:it|that|this|them|something|anything|the\s+(?:app|page|link)|app|page|link)$|^(?:the\s+)?(?:file|folder)\b|\bfiles?$|\\|\.[a-z0-9]{1,8}(?=\s|$)";
    // The quotes around words ("my statement.pdf" names a file too), apostrophes inside them aside.
    QUOTES = r#"["“”]|(?<![a-z0-9])['‘’]|['‘’](?![a-z0-9])"#;
    // A request that goes on to another step ("search for cats and email them to sam", "… cats then close chrome",
    // "… cats. save it") is not only a search.
    MORE_STEPS = &more_steps();
    ANOTHER_STEP = &always_a_step();
    // A search of how something is done.
    HOW_TO = r"(?i)\bhow\s+(?:to|(?:do|can|could|should|would)\s+(?:i|you|we))\b";
    STEP_AT = &format!("(?i){}", more_steps());
    // What leads from a search into its step, at the end of the one and the start of the other.
    STEP_END = r"(?i)[\s,;.?!]+(?:(?:and|then|please)\b\s*)*$";
    STEP_START = r"(?i)^[\s,;.?!]*(?:(?:and|then|please)\b\s*)*";
    LINKED = r"(?i)\bthen\b|[.?!;]";
}

/// Whether words ask how something is done.
pub fn asks_how(words: &str) -> bool {
    js::test(&HOW_TO, words)
}

/// Whether words go on to another step, a quoted title's own words aside ('play "Mr. Show"'), and not as part of a
/// how-to that goes on with "and" ("how to set a timer and lock my computer"), which is one search. Closing, silencing
/// and "remind me" are another step after a how-to too.
fn goes_on(words: &str) -> bool {
    let masked = mask_quotes(words);
    if !js::test(&MORE_STEPS, &masked) {
        return false;
    }
    js::test(&ANOTHER_STEP, &masked)
        || split_step(words).is_none_or(|split| !split.bare || !asks_how(&mask_quotes(split.head)))
}

/// The words in the form that the commands read them in (NFKC, straight quotes), and where each of its bytes was
/// written.
fn as_read(words: &str) -> (String, Vec<usize>) {
    let nfkc = ComposingNormalizerBorrowed::new_nfkc();
    let mut plain = String::new();
    let mut at = Vec::new();
    for (written, c) in words.char_indices() {
        let read: String = nfkc
            .normalize(c.encode_utf8(&mut [0; 4]))
            .chars()
            .map(|c| match c {
                '\u{201c}' | '\u{201d}' => '"',
                '\u{2018}' | '\u{2019}' | '\u{201b}' => '\'',
                other => other,
            })
            .collect();
        at.extend(std::iter::repeat_n(written, read.len()));
        plain.push_str(&read);
    }
    at.push(words.len());
    (plain, at)
}

/// The words up to the step that they go on to, and that step ("search for cats" and "close discord"), both as they were
/// written (an address and a note keep their capitals).
pub struct Split<'a> {
    pub head: &'a str,
    pub step: &'a str,
    /// Only "and" leads to it: no "then", no mark.
    pub bare: bool,
}

/// None when the words go on to no other step.
pub fn split_step(words: &str) -> Option<Split<'_>> {
    let (plain, at) = as_read(words);
    let (found, _) = js::find_from(&STEP_AT, &mask_quotes(&plain), 0)?;
    let head = js::replace_first(&STEP_END, &plain[..found], "");
    let step = js::replace_first(&STEP_START, &plain[found..], "");
    if head.is_empty() || step.is_empty() {
        return None;
    }
    let from = plain.len() - step.len();
    Some(Split {
        head: &words[..at[head.len()]],
        step: &words[at[from]..],
        bare: !js::test(&LINKED, &plain[head.len()..from]),
    })
}

/// Whitespace collapsed, and no longer than a search may be.
fn tidy_query(text: &str) -> String {
    let mut units = 0;
    js::single_spaces(text)
        .trim_matches(' ')
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MAX_QUERY_UNITS
        })
        .collect()
}

struct Search {
    engine: &'static str,
    /// The words say where to search.
    named: bool,
    query: String,
    score: f64,
    browser: Asked,
}

fn engine_of(word: &str) -> Option<&'static str> {
    match word {
        "google" => Some("google"),
        "bing" => Some("bing"),
        _ => None,
    }
}

fn finish(engine: Option<&'static str>, query: &str, score: f64) -> Option<Search> {
    let query = tidy_query(query);
    if query.is_empty() || js::test(&NOT_A_WEB_QUERY, &query) {
        return None;
    }
    // Another command (define) is the better home for "look up the meaning of ...".
    let score = if js::test(&DEFINITION_QUERY, &query) {
        score.min(0.55)
    } else {
        score
    };
    Some(Search {
        engine: engine.unwrap_or("bing"),
        named: engine.is_some(),
        query,
        score,
        browser: None,
    })
}

fn parse_search(text: &str) -> Option<Search> {
    if let Some(then) = js::captures(&BROWSER_THEN, text) {
        let browser = then[1].unwrap_or_default();
        let verb = then[2].unwrap_or_default();
        let rest = then[3].unwrap_or_default();
        if goes_on(rest) {
            return None;
        }
        // What follows is read as a search of its own, its destination too; the browser says where only when it does
        // not.
        let verb = if verb == "google" { "google" } else { "search" };
        let inner = parse_search(&format!("{verb} {rest}"))?;
        let engine = if inner.named || js::test(&THE_BROWSER, browser) {
            inner.engine
        } else if browser.contains("bing") || browser.contains("edge") {
            "bing"
        } else {
            "google"
        };
        return Some(Search {
            engine,
            score: 0.95,
            browser: browser_named(browser).or(inner.browser),
            ..inner
        });
    }
    if let Some(first) = js::captures(&ENGINE_FIRST, text) {
        return finish(
            first[1].and_then(engine_of),
            first[2].unwrap_or_default(),
            0.95,
        );
    }
    let found = js::captures(&VERB_FIRST, text)?;
    let verb = found[1].unwrap_or_default();
    let mut rest = found[2].unwrap_or_default();
    let mut engine = None;
    let mut explicit = false;

    // "search on chrome for cats"
    let mut browser = None;
    if let Some(leading) = js::captures(&LEADING_BROWSER, rest) {
        browser = browser_named(leading[1].unwrap_or_default());
        explicit = true;
        rest = leading[2].unwrap_or_default();
    }

    if let Some(leading) = js::captures(&LEADING_ENGINE, rest) {
        if leading[1] == Some("youtube") {
            return None;
        }
        engine = leading[1].and_then(engine_of);
        explicit = true;
        rest = leading[2].unwrap_or_default();
    } else if js::test(&ONLY_AN_ENGINE, rest) {
        return None;
    }

    if let Some(trailing) = js::captures(&TRAILING_ENGINE, rest) {
        if trailing[2] == Some("youtube") {
            return None;
        }
        engine = engine.or_else(|| trailing[2].and_then(engine_of));
        explicit = true;
        rest = trailing[1].unwrap_or_default();
    }

    if verb == "find" && !explicit {
        return None;
    }
    let score = if explicit {
        0.95
    } else if verb == "search" {
        0.9
    } else {
        0.85
    };
    let mut search = finish(
        engine,
        &js::replace_first(&LEADING_PREPOSITION, rest, ""),
        score,
    )?;
    search.browser = browser;
    Some(search)
}

/// "open amazon prime in brave": a thing that is no site by its name and no address is searched for in that browser.
fn opened_unknown(text: &str) -> Option<Found> {
    let asked = opened_in_browser(text, &BROWSER_PREFIX)?;
    let browser = asked.browser.filter(|_| asked.exact)?;
    let target = tidy_query(&without_descriptor(&asked.target));
    let words = target.split(' ').count();
    if target.is_empty() || words > MAX_OPENED_WORDS || goes_on(&target) {
        return None;
    }
    let bare = tidy_query(&js::replace_all(&QUOTES, &target, " "));
    if js::test(&NOTHING_TO_SEARCH, &bare) || known_site(&target).is_some() {
        return None;
    }
    if !target.contains(' ') && parse_website(&target).is_some() {
        return None;
    }
    // Above opening an app of that name (0.93): a browser was named.
    Some(Found {
        score: 0.94,
        slots: json!({ "engine": "bing", "query": target, "browser": browser }),
    })
}

/// The slots, with the browser when one is named.
fn with_browser(mut slots: serde_json::Value, browser: Asked) -> serde_json::Value {
    if let Some(browser) = browser {
        slots["browser"] = browser.into();
    }
    slots
}

pub fn web_search(input: &Input, _context: &Context) -> Option<Found> {
    if let Some(found) = opened_unknown(&input.text) {
        return Some(found);
    }
    let split = search_browser(&input.text);
    let text = split
        .as_ref()
        .map_or(input.text.as_str(), |split| &split.rest);
    let search = parse_search(text).or_else(|| {
        // "serach for cats": a typo in the verb is forgiven, with less confidence.
        let fixed = match_leading_verb(text, &["search"]).filter(|fixed| !fixed.exact)?;
        let mut retry = parse_search(format!("search {}", fixed.rest).trim())?;
        retry.score = retry.score.min(0.8);
        Some(retry)
    })?;
    let browser = split.and_then(|split| split.browser).or(search.browser);
    Some(Found {
        score: search.score,
        slots: with_browser(
            json!({ "engine": search.engine, "query": search.query }),
            browser,
        ),
    })
}

pub fn youtube(input: &Input, _context: &Context) -> Option<Found> {
    let mut text = input.text.clone();
    let mut browser = None;
    for split in [youtube_in_browser, search_browser] {
        if let Some(found) = split(&text) {
            browser = found.browser.or(browser);
            text = found.rest;
        }
    }
    // "open chrome and search cats on youtube": the browser is where YouTube is searched.
    let mut prefixed = false;
    if let Some(prefix) = js::captures(&BROWSER_PREFIX, &text) {
        browser = browser.or_else(|| browser_named(prefix[1].unwrap_or_default()));
        let len = prefix[0].unwrap_or_default().len();
        text = text[len..].to_string();
        prefixed = true;
    }
    let opened = js::captures(&OPEN_THEN, &text).and_then(|found| found[1]);
    // Another step after what was opened or searched in a browser is not only a search.
    let after = opened.unwrap_or(if prefixed { &text } else { "" });
    if goes_on(after) {
        return None;
    }
    [
        &OPEN_THEN,
        &PLAY_ON_YOUTUBE,
        &SEARCH_ON_YOUTUBE,
        &SEARCH_YOUTUBE,
        &YOUTUBE_FIRST,
    ]
    .into_iter()
    .find_map(|pattern| {
        let found = js::captures(pattern, &text)?[1]?;
        // "play despacito in brave on youtube"
        let inside = search_browser(found);
        let words = inside.as_ref().map_or(found, |split| &split.rest);
        let query = tidy_query(&js::replace_first(&FILLER, words, ""));
        (!query.is_empty()).then(|| Found {
            score: 0.95,
            slots: with_browser(
                json!({ "query": query }),
                browser.or(inside.and_then(|split| split.browser)),
            ),
        })
    })
}
