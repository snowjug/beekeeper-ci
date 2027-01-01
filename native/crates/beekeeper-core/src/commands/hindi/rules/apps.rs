//! Rules for apps and the web: open or close an app or site, web search and YouTube (`rules/apps.ts`).

use super::super::pipeline::Tok;
use super::super::script::{RawKind, light_key};
use super::super::utterance::{NOISE, Utterance};
use super::common::{SONG, accounted, among, is_statement, name_of, words_of};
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

/// "phir" joining two requests ("phir bhi …" is a title).
fn is_then(toks: &[Tok], at: usize) -> bool {
    let lower = |at: usize| toks.get(at).map(|token| token.text.to_lowercase());
    lower(at).is_some_and(|word| matches!(word.as_str(), "phir" | "fir" | "फिर"))
        && !lower(at + 1).is_some_and(|next| matches!(next.as_str(), "bhi" | "भी"))
}

/// The last word of "kholo", "khol ke" or "open karo aur phir" before what follows.
fn past_glue(u: &Utterance, open: usize) -> usize {
    let mut end = open;
    while let Some(next) = u.toks.get(end + 1) {
        if !(NOISE.contains(&next.sym)
            || matches!(next.sym, "AND" | "KA")
            || is_then(&u.toks, end + 1))
        {
            break;
        }
        end += 1;
    }
    end
}

const LEAD_SYMS: [&str; 4] = ["AND", "AGAIN", "THODA", "TODAY"];

/// Whether the words before `end` only lead up to a request ("please", "chalo", "jaldi se", "ek kaam karo", "kya
/// aap"), and are not about it ("translate youtube kholo …").
fn framed(toks: &[Tok], end: usize) -> bool {
    toks[..end].iter().enumerate().all(|(at, token)| {
        let word = token.text.to_lowercase();
        let next = toks.get(at + 1).map_or("", |next| next.sym);
        let after_jaldi = || {
            at.checked_sub(1).is_some_and(|before| {
                matches!(toks[before].text.to_lowercase().as_str(), "jaldi" | "जल्दी")
            })
        };
        NOISE.contains(&token.sym)
            || OBJECT_GLUE.contains(&token.sym)
            || LEAD_SYMS.contains(&token.sym)
            || matches!(
                word.as_str(),
                "chalo" | "phir" | "fir" | "jaldi" | "sabse" | "pehle"
            )
            || matches!(word.as_str(), "चलो" | "फिर" | "जल्दी" | "सबसे" | "पहले")
            || (token.sym == "FROM" && after_jaldi())
            || (matches!(word.as_str(), "kaam" | "kam" | "काम") && next == "DO")
            || (token.sym == "WHAT" && next == "YOU")
    })
}

/// Verbs that open or run what is named before them ("chrome chalao", "github pe jao").
fn is_launch(sym: &str) -> bool {
    matches!(sym, "OPEN" | "START" | "PLAY" | "GO")
}

fn is_site(token: &Tok) -> bool {
    token.payload.as_deref().and_then(known_site).is_some()
}

/// What is asked between "aur", "phir" and the verbs: "chrome aur notepad kholo" is "chrome" and "notepad".
fn parts_of(toks: &[Tok]) -> Vec<Vec<&Tok>> {
    let mut parts = vec![Vec::new()];
    for (at, token) in toks.iter().enumerate() {
        if token.sym == "AND" || is_launch(token.sym) || is_then(toks, at) {
            parts.push(Vec::new());
        } else if !NOISE.contains(&token.sym)
            && token.sym != "APPW"
            && let Some(part) = parts.last_mut()
        {
            part.push(token);
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// The words of a part that only says what to open ("chrome", "github.com", "github dot com"). "youtube pe chrome"
/// searches YouTube for it; "brave mein github.com" opens it in Brave.
fn to_open<'a>(part: &[&'a Tok]) -> Option<Vec<&'a Tok>> {
    let placed = |at: usize| {
        part.get(at + 1)
            .is_some_and(|next| matches!(next.sym, "ON" | "IN"))
    };
    let named: Vec<&Tok> = part
        .iter()
        .enumerate()
        .filter(|&(at, token)| {
            !OBJECT_GLUE.contains(&token.sym) && !(browser_of(token).is_some() && placed(at))
        })
        .map(|(_, &token)| token)
        .collect();
    let searched = part
        .iter()
        .enumerate()
        .any(|(at, token)| token.sym == "APP" && browser_of(token).is_none() && placed(at));
    if named.is_empty() || (searched && named.len() > 1) {
        return None;
    }
    let kinds: &[&str] = if named.iter().any(|token| token.sym == "DOT") {
        &["APP", "W", "DOT"]
    } else {
        &["APP", "DOMAIN"]
    };
    named
        .iter()
        .all(|token| kinds.contains(&token.sym))
        .then_some(named)
}

/// "brave kholo aur youtube chalao", "chrome khol ke … search karo": the browser is opened for the web page or search that
/// follows, so it is read as that in the browser. Not for another app to start ("chrome kholo aur notepad kholo" is two
/// commands); an app named in what is searched for is none ("… aur firefox ke features search karo").
fn opened_first(u: &Utterance) -> Option<(&str, Utterance)> {
    let (at, browser) = u
        .toks
        .iter()
        .enumerate()
        .find_map(|(at, token)| Some((at, browser_of(token)?)))?;
    if !framed(&u.toks, at) {
        return None;
    }
    let open = at + if is_browser_word(u, at + 1) { 2 } else { 1 };
    if u.sym(open) != "OPEN" {
        return None;
    }
    let rest = &u.toks[past_glue(u, open) + 1..];
    let web = rest.iter().any(|token| {
        matches!(token.sym, "SEARCH" | "DOMAIN") || (token.sym == "APP" && is_site(token))
    });
    let another = parts_of(rest).iter().any(|part| {
        to_open(part).is_some_and(|named| {
            named
                .iter()
                .any(|token| token.sym == "APP" && !is_site(token))
        })
    });
    if !web || another {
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

/// The first browser that a place follows ("brave mein", "edge browser par"): where it was said, its name, and the
/// words without the two.
fn placed_in(u: &Utterance) -> Option<(usize, &str, Utterance)> {
    let after = |at: usize| at + if is_browser_word(u, at + 1) { 2 } else { 1 };
    let (at, browser) = u.toks.iter().enumerate().find_map(|(at, token)| {
        let browser = browser_of(token)?;
        matches!(u.sym(after(at)), "IN" | "ON").then_some((at, browser))
    })?;
    let toks = u.toks[..at].iter().chain(&u.toks[after(at) + 1..]);
    let toks = toks.cloned().collect();
    Some((at, browser, Utterance { toks }))
}

/// What `rule` reads of the words without "<browser> mein/par", in that browser; else what it reads of all of them.
fn in_browser(u: &Utterance, rule: fn(&Utterance) -> Option<String>) -> Option<String> {
    if let Some((browser, rest)) = opened_first(u) {
        return rule(&rest).map(|read| format!("{read} in {browser}"));
    }
    // The first browser that a place follows: "firefox ke features chrome mein …" is Chrome.
    let Some((_, browser, rest)) = placed_in(u) else {
        return rule(u);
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

/// The words with a song word ("gaana kholo") read as a name: its sound makes it a unit or a sum in the vocabulary.
fn song_named(u: &Utterance) -> Utterance {
    let toks = u.toks.iter().map(|token| {
        let mut token = token.clone();
        if among(SONG, &light_key(&token.text.to_lowercase())) {
            token.sym = "W";
        }
        token
    });
    Utterance {
        toks: toks.collect(),
    }
}

fn open_target(u: &Utterance) -> Option<String> {
    let u = &song_named(u);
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
    let u = &song_named(u);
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
        || !framed(&u.toks, engine_at)
    {
        return None;
    }
    // What is played, not another app or site to open ("youtube kholo aur chrome chalao").
    let mut start = past_glue(u, open_at) + 1;
    let after = &u.toks[start..];
    let last = after.iter().rfind(|token| !NOISE.contains(&token.sym));
    if last.is_none_or(|token| token.sym != "PLAY")
        || parts_of(after).iter().any(|part| to_open(part).is_some())
    {
        return None;
    }
    // "youtube kholo aur youtube pe lofi chalao": said again, it only says where.
    let again = u
        .toks
        .get(start)
        .is_some_and(|token| token.payload.as_deref() == Some("youtube"));
    if again && matches!(u.sym(start + 1), "ON" | "IN") {
        start += 2;
    }
    let query = query_of(u, |at| at < start)?;
    Some(format!("play {query} on youtube"))
}

fn is_engine(token: &Tok) -> bool {
    token.sym == "APP"
        && matches!(
            token.payload.as_deref(),
            Some("youtube" | "google" | "bing")
        )
}

/// "youtube kholo aur github.com chalao", "google kholo aur notepad kholo": two things to open. As said it would be a
/// search of the first site ("youtube …"), so it is read as the openings, which are done in turn. A browser said with
/// them ("brave mein …") opens each page in it; one said after an opening ("… aur brave mein github.com …"), the pages
/// after it.
pub fn open_two(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    // "brave mein" only says where.
    let placed = placed_in(u);
    let toks = placed.as_ref().map_or(&u.toks, |(_, _, rest)| &rest.toks);
    let browser = placed.as_ref().map(|&(at, browser, _)| {
        let later = u.toks[..at].iter().any(|token| is_launch(token.sym));
        (if later { at } else { 0 }, browser)
    });
    let at = toks.iter().position(is_engine)?;
    if !framed(toks, at) {
        return None;
    }
    let rest = &toks[at..];
    let last = rest.iter().rfind(|token| !NOISE.contains(&token.sym));
    if !last.is_some_and(|token| is_launch(token.sym)) {
        return None;
    }
    let parts = parts_of(rest);
    if parts.len() < 2 {
        return None;
    }
    let opened: Vec<Vec<&Tok>> = parts
        .iter()
        .map(|part| to_open(part))
        .collect::<Option<_>>()?;
    let said_at = |wanted: &Tok| {
        toks.iter()
            .position(|token| std::ptr::eq(token, wanted))
            .unwrap_or(0)
    };
    // Each opening: its name, whether it is a page, and where it was said.
    let names: Vec<(String, bool, usize)> = opened
        .into_iter()
        .flat_map(
            |named| match named.iter().find(|token| token.sym == "DOT") {
                Some(dot) => {
                    let name: String = named
                        .iter()
                        .filter(|token| token.sym != "DOT")
                        .map(|token| name_of(token))
                        .collect();
                    let name: String = name.chars().filter(|&c| !js::is_space(c)).collect();
                    let name = format!("{name}{}", dot.payload.as_deref().unwrap_or(""));
                    vec![(name, true, said_at(named[0]))]
                }
                None => named
                    .iter()
                    .map(|token| {
                        let name = token.payload.clone().unwrap_or_else(|| token.text.clone());
                        (
                            name,
                            token.sym == "DOMAIN" || is_site(token),
                            said_at(token),
                        )
                    })
                    .collect(),
            },
        )
        .collect();
    let any_after =
        browser.is_some_and(|(from, _)| names.iter().any(|&(_, page, at)| page && at >= from));
    let said: Vec<String> = names
        .into_iter()
        .map(|(name, page, at)| match browser {
            Some((from, browser)) if page && (at >= from || !any_after) => {
                format!("open {name} in {browser}")
            }
            _ => format!("open {name}"),
        })
        .collect();
    Some(said.join(" and "))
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
    let engine = u
        .toks
        .iter()
        .position(is_engine)
        .and_then(|at| Some((at, u.toks[at].payload.as_deref()?)));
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
