//! Shared pieces of the command rules (`rules/common.ts`).

use super::super::pipeline::Tok;
use super::super::script::{RawKind, light_key};
use super::super::utterance::{NOISE, Utterance, latin_name};

/// A song, a track or a video: a media key's where it is stopped or skipped, and a name where it is opened or closed.
pub const SONG: &str =
    "गाना गाने गीत संगीत म्यूज़िक सॉन्ग ट्रैक वीडियो gaana gaane gane geet sangeet music song track video";

/// Whether `key` (a `light_key`) is one of the space-separated `words`, which are matched as spelled, not as concepts.
pub fn among(words: &str, key: &str) -> bool {
    words.split(' ').any(|word| light_key(word) == key)
}

/// The English spelling of a name token: the known city or app, a Latin word, or romanised Devanagari.
pub fn name_of(token: &Tok) -> String {
    match &token.payload {
        Some(payload) if matches!(token.sym, "CITY" | "APP") => payload.clone(),
        _ if token.kind == RawKind::Dev => latin_name(&token.text),
        _ => token.text.to_lowercase(),
    }
}

pub struct Place {
    /// English name of the place ("mumbai").
    pub name: String,
    /// The tokens of the place and of the word that links it ("में", "का").
    pub indices: Vec<usize>,
}

pub const PLACE_LINKS: &[&str] = &["IN", "KA", "I"];
const MAX_PLACE_WORDS: usize = 3;

/// The tokens from `start` that may name a place: at most three city or unknown words.
fn place_end(u: &Utterance, start: usize) -> usize {
    let mut end = start;
    while end - start < MAX_PLACE_WORDS && matches!(u.sym(end), "CITY" | "W") {
        end += 1;
    }
    end
}

fn place(u: &Utterance, names: std::ops::Range<usize>, used: std::ops::Range<usize>) -> Place {
    let name: Vec<String> = u.toks[names].iter().map(name_of).collect();
    Place {
        name: name.join(" "),
        indices: used.collect(),
    }
}

/// "मुंबई में", "टोक्यो का", "नई दिल्ली में": city or unknown words before a linking word (`links`), or in English order
/// ("in दिल्ली"). Unknown words are romanised.
pub fn find_place(u: &Utterance, links: &[&str]) -> Option<Place> {
    for start in 0..u.toks.len() {
        let end = place_end(u, start);
        if end > start && links.contains(&u.sym(end)) {
            return Some(place(u, start..end, start..end + 1));
        }
    }
    for (at, preposition) in u.toks.iter().enumerate() {
        if preposition.sym != "IN" || !matches!(preposition.text.as_str(), "in" | "इन") {
            continue;
        }
        let end = place_end(u, at + 1);
        if end > at + 1 {
            return Some(place(u, at + 1..end, at..end));
        }
    }
    None
}

/// Whether every token is noise, one of `allowed`, or one of `used`.
pub fn accounted(u: &Utterance, allowed: &[&str], used: &[usize]) -> bool {
    u.toks.iter().enumerate().all(|(index, token)| {
        NOISE.contains(&token.sym) || allowed.contains(&token.sym) || used.contains(&index)
    })
}

/// "कंप्यूटर बंद है": a statement about a state. A request has a "करो" (or no verb), a question a question word.
pub fn is_statement(u: &Utterance) -> bool {
    u.has(&["BE", "HOTA"])
        && !u.has(&[
            "DO", "GIVE", "WHAT", "HOW", "HOWMUCH", "WHEN", "WHICH", "WHO", "WHERE",
        ])
}

/// The texts of `tokens`, spaced.
pub fn words_of<'a>(tokens: impl IntoIterator<Item = &'a Tok>) -> String {
    let texts: Vec<&str> = tokens
        .into_iter()
        .map(|token| token.text.as_str())
        .collect();
    texts.join(" ")
}
