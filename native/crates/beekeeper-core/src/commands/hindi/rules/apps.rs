//! Rules for apps and the web: open or close an app or site, web search and YouTube (`rules/apps.ts`).

use super::super::pipeline::Tok;
use super::super::script::RawKind;
use super::super::utterance::{NOISE, Utterance};
use super::common::{accounted, is_statement, name_of, words_of};
use crate::apps::known_site;
use crate::commands::web::js;

/// Words that may stand beside an app, a site or what is searched for.
const OBJECT_GLUE: [&str; 10] = [
    "KO", "KA", "ME", "MY", "ON", "IN", "FOR", "NOW", "THAT", "PUT",
];

/// The browser that a word names ("brave mein youtube kholo"); "edge" alone is no app of the vocabulary, but before
/// "mein" it is the browser.
fn browser_of(token: &Tok) -> Option<&str> {
    if token.sym == "APP" {
        return token
            .payload
            .as_deref()
            .filter(|app| matches!(*app, "chrome" | "edge" | "firefox" | "brave"));
    }
    (token.text.to_lowercase() == "edge").then_some("edge")
}

/// The last word of "kholo", "khol ke" or "open karo aur phir" before what follows ("phir bhi …" is a title).
fn past_glue(u: &Utterance, open: usize) -> usize {
    let mut end = open;
    while let Some(next) = u.toks.get(end + 1) {
        let title = u
            .toks
            .get(end + 2)
            .is_some_and(|after| matches!(after.text.to_lowercase().as_str(), "bhi" | "भी"));
        let then = matches!(next.text.to_lowercase().as_str(), "phir" | "fir" | "फिर") && !title;
        if !(NOISE.contains(&next.sym) || matches!(next.sym, "AND" | "KA") || then) {
            break;
        }
        end += 1;
    }
    end
}

/// "brave kholo aur youtube chalao", "chrome khol ke … search karo": the browser is opened for the web page or search that
/// follows, so it is read as that in the browser. Not for another app ("chrome kholo aur notepad kholo" is two commands).
fn opened_first(u: &Utterance) -> Option<(&str, Utterance)> {
    let (at, browser) = u
        .toks
        .iter()
        .enumerate()
        .find_map(|(at, token)| Some((at, browser_of(token)?)))?;
    let open = at + if is_browser_word(u, at + 1) { 2 } else { 1 };
    if u.sym(open) != "OPEN" {
        return None;
    }
    let rest = &u.toks[past_glue(u, open) + 1..];
    let site = |token: &Tok| token.payload.as_deref().and_then(known_site).is_some();
    let web = rest.iter().any(|token| {
        matches!(token.sym, "SEARCH" | "DOMAIN") || (token.sym == "APP" && site(token))
    });
    if !web || rest.iter().any(|token| token.sym == "APP" && !site(token)) {
        return None;
    }
    let toks = u.toks[..at].iter().chain(rest).cloned().collect();
    Some((browser, Utterance { toks }))
}

/// Whether the word at `at` is "browser".
fn is_browser_word(u: &Utterance, at: usize) -> bool {
    u.toks
        .get(at)
        .is_some_and(|token| matches!(token.text.as_str(), "browser" | "ब्राउज़र" | "ब्राउजर"))
}

/// What `rule` reads of the words without "<browser> mein/par", in that browser; else what it reads of all of them.
fn in_browser(u: &Utterance, rule: fn(&Utterance) -> Option<String>) -> Option<String> {
    if let Some((browser, rest)) = opened_first(u) {
        return rule(&rest).map(|read| format!("{read} in {browser}"));
    }
    let after = |at: usize| at + if is_browser_word(u, at + 1) { 2 } else { 1 };
    // The first browser that a place follows: "firefox ke features chrome mein …" is Chrome.
    let Some((at, browser)) = u.toks.iter().enumerate().find_map(|(at, token)| {
        let browser = browser_of(token)?;
        matches!(u.sym(after(at)), "IN" | "ON").then_some((at, browser))
    }) else {
        return rule(u);
    };
    let toks = u.toks[..at].iter().chain(&u.toks[after(at) + 1..]);
    let rest = Utterance {
        toks: toks.cloned().collect(),
    };
    match rule(&rest) {
        Some(read) => Some(format!("{read} in {browser}")),
        // The browser alone ("chrome mein kholo") is what is opened. With something else said, the browser is not read
        // as it: "brave mein youtube search karo" searches for no "brave".
        None if rest
            .toks
            .iter()
            .any(|token| matches!(token.sym, "APP" | "W" | "DOMAIN" | "SEARCH")) =>
        {
            None
        }
        None => rule(u),
    }
}

// Open and close: "यूट्यूब खोलो", "ओपन क्रोम", "क्रोम बंद करो", "github.com खोलो"

fn of_sym<'a>(u: &'a Utterance, sym: &str) -> Vec<&'a Tok> {
    u.toks.iter().filter(|token| token.sym == sym).collect()
}

/// "chrome pe switch karo": that app is brought to the front.
fn switched_to(u: &Utterance) -> Option<String> {
    let at = u
        .toks
        .iter()
        .position(|token| matches!(token.text.to_lowercase().as_str(), "switch" | "स्विच"))?;
    if !u.has(&["ON", "KO"]) {
        return None;
    }
    let apps = of_sym(u, "APP");
    let rest = u.toks.iter().enumerate();
    let mut rest = rest.filter(|(index, token)| *index != at && token.sym != "APP");
    if rest.any(|(_, token)| !NOISE.contains(&token.sym) && !OBJECT_GLUE.contains(&token.sym)) {
        return None;
    }
    match apps.as_slice() {
        [app] => Some(format!(
            "switch to {}",
            app.payload.as_deref().unwrap_or("")
        )),
        _ => None,
    }
}

fn open_target(u: &Utterance) -> Option<String> {
    let goes = u.has(&["GO"]) && u.has(&["ON", "KO"]);
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    if let Some(switched) = switched_to(u) {
        return Some(switched);
    }
    if !(u.has(&["OPEN", "START", "PLAY"]) || goes) {
        return None;
    }
    let apps = of_sym(u, "APP");
    let words = of_sym(u, "W");
    let allowed = [
        &[
            "OPEN", "START", "PLAY", "GO", "APP", "APPW", "W", "DOMAIN", "DOT", "PHOTO",
        ],
        &OBJECT_GLUE[..],
    ]
    .concat();
    if !accounted(u, &allowed, &[]) {
        return None;
    }

    if let Some(domain) = u.find("DOMAIN") {
        return Some(format!(
            "open {}",
            domain.payload.as_ref().unwrap_or(&domain.text)
        ));
    }
    if let Some(dot) = u.find("DOT") {
        let name: String = u
            .toks
            .iter()
            .filter(|token| matches!(token.sym, "APP" | "W"))
            .map(name_of)
            .collect();
        let name: String = name.chars().filter(|&c| !js::is_space(c)).collect();
        let ending = dot.payload.as_deref().unwrap_or("");
        return (!name.is_empty()).then(|| format!("open {name}{ending}"));
    }
    if let [app] = apps.as_slice()
        && words.is_empty()
    {
        return Some(format!("open {}", app.payload.as_deref().unwrap_or("")));
    }
    if apps.is_empty() && u.has(&["PHOTO"]) && words.is_empty() {
        return Some("open photos".to_string());
    }
    if u.has(&["OPEN"]) && apps.is_empty() && (1..=3).contains(&words.len()) {
        let names: Vec<String> = words.into_iter().map(name_of).collect();
        return Some(format!("open {}", names.join(" ")));
    }
    None
}

pub fn close(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || is_statement(u) || !u.has(&["OFF"]) {
        return None;
    }
    let apps = of_sym(u, "APP");
    let words = of_sym(u, "W");
    let allowed = [&["OFF", "APP", "APPW", "W"], &OBJECT_GLUE[..]].concat();
    if !accounted(u, &allowed, &[]) {
        return None;
    }
    if let [app] = apps.as_slice()
        && words.is_empty()
    {
        return Some(format!("close {}", app.payload.as_deref().unwrap_or("")));
    }
    // An unknown Devanagari word could be anything ("दरवाज़ा"): only Latin names are closed.
    let latin =
        (1..=2).contains(&words.len()) && words.iter().all(|word| word.kind == RawKind::Lat);
    (apps.is_empty() && latin).then(|| {
        let names: Vec<String> = words.iter().map(|word| word.text.to_lowercase()).collect();
        format!("close {}", names.join(" "))
    })
}

// Search: "गूगल पर X सर्च करो", "यूट्यूब पर X चलाओ", "X सर्च करो"

/// Sentence frame words that never belong to what is searched for, besides the noise words except "to be".
const QUERY_FRAME: &[&str] = &[
    "ME", "MY", "ON", "KO", "KA", "IN", "FOR", "SEARCH", "PLAY", "SET", "START", "AND", "THAT",
    "NOW", "ABOUT", "TELL", "GO",
];

fn is_query_edge(sym: &str) -> bool {
    (!matches!(sym, "BE" | "HOTA") && NOISE.contains(&sym)) || QUERY_FRAME.contains(&sym)
}

/// The words searched for: all but the `used` ones and the frame words at both ends. Searching notes, reminders or the
/// screen is a job for other commands.
fn query_of(u: &Utterance, used: impl Fn(usize) -> bool) -> Option<String> {
    let mut kept: Vec<&Tok> = u
        .toks
        .iter()
        .enumerate()
        .filter(|&(index, _)| !used(index))
        .map(|(_, token)| token)
        .skip_while(|token| is_query_edge(token.sym))
        .collect();
    while kept.last().is_some_and(|token| is_query_edge(token.sym)) {
        kept.pop();
    }
    if kept.iter().any(|token| {
        matches!(
            token.sym,
            "NOTE" | "NOTES" | "TIMER" | "ALARM" | "REMINDER" | "REMIND" | "SCREEN" | "CIRCLE"
        )
    }) {
        return None;
    }
    let text = words_of(kept);
    let text = text.trim_matches(js::is_space);
    (!text.is_empty()).then(|| text.to_string())
}

/// "youtube kholo aur lofi chalao", "youtube khol ke gaane bajao": the site is opened to play what comes after.
fn played_once_open(u: &Utterance, engine_at: usize) -> Option<String> {
    let open_at = (engine_at + 1..u.toks.len()).find(|&at| u.toks[at].sym == "OPEN")?;
    let glue = |sym: &str| OBJECT_GLUE.contains(&sym) || NOISE.contains(&sym);
    if !u.toks[engine_at + 1..open_at]
        .iter()
        .all(|token| glue(token.sym))
    {
        return None;
    }
    // What is played, not another app to start ("youtube kholo aur chrome chalao").
    let after = &u.toks[open_at + 1..];
    let last = after.iter().rfind(|token| !NOISE.contains(&token.sym));
    if after.iter().any(|token| token.sym == "APP") || last.is_none_or(|token| token.sym != "PLAY")
    {
        return None;
    }
    let past = past_glue(u, open_at);
    let query = query_of(u, |at| at <= past)?;
    Some(format!("play {query} on youtube"))
}

fn search_words(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    // "youtube band karo" stops or closes it: not a search for "band" ("band baaja baraat chalao" plays).
    let off = u
        .toks
        .windows(2)
        .any(|pair| pair[0].sym == "OFF" && pair[1].sym == "DO");
    if off && !u.has(&["PLAY", "SEARCH"]) {
        return None;
    }
    let engine = u.toks.iter().enumerate().find_map(|(at, token)| {
        let app = token.payload.as_deref().filter(|_| token.sym == "APP")?;
        matches!(app, "youtube" | "google" | "bing").then_some((at, app))
    });
    if u.has(&["OPEN"]) {
        return match engine {
            Some((at, "youtube")) => played_once_open(u, at),
            _ => None,
        };
    }
    let query = query_of(u, |index| engine.is_some_and(|(at, _)| at == index));

    match engine {
        Some((_, "youtube")) => {
            let query = query?;
            Some(if points(&query) {
                "open youtube".to_string()
            } else if u.has(&["SEARCH"]) {
                format!("search youtube for {query}")
            } else if u.has(&["PLAY", "SET", "START"]) {
                format!("play {query} on youtube")
            } else {
                format!("youtube {query}")
            })
        }
        Some((_, engine)) => query.filter(|_| u.has(&["SEARCH", "ON"])).map(|query| {
            if points(&query) {
                format!("open {engine}")
            } else {
                format!("{engine} {query}")
            }
        }),
        None if u.has(&["SEARCH"]) => query.map(|query| format!("search for {query}")),
        None => None,
    }
}

/// "wahi youtube pe chalao", "yahi wala …" only point; with nothing to point at, the site is just opened.
fn points(query: &str) -> bool {
    query.to_lowercase().split(' ').all(|word| {
        matches!(
            word,
            "wahi" | "vahi" | "wohi" | "yahi" | "wala" | "wali" | "wale"
        ) || matches!(word, "वही" | "यही" | "वाला" | "वाली" | "वाले")
    })
}

pub fn open(u: &Utterance) -> Option<String> {
    in_browser(u, open_target)
}

pub fn search(u: &Utterance) -> Option<String> {
    in_browser(u, search_words)
}
