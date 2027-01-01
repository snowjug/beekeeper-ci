//! Hindi and Hinglish: the port of `src/main/commands/hindi`, without `localize`, which words the replies. An utterance
//! such as "5 मिनट का टाइमर लगाओ" or "volume badha do" is rewritten into the English that the command matchers read
//! ("set a timer for 5 minutes", "volume up"); English is handed back as it is.
//!
//! The words (vocabulary, places, apps and number words) are generated from the TypeScript (gen/contract.ts), and
//! tests/hindi.rs holds the port to the app on thousands of utterances. Within `words::exactly` no typo is forgiven, as
//! the app reads Latin words that were heard.

mod gloss;
mod lexicon;
mod numbers;
mod pipeline;
mod romanize;
mod rules;
mod script;
mod utterance;

use std::collections::HashSet;
use std::sync::LazyLock;

use super::normalize;
use super::time::find_duration;
use super::web::js::{self, patterns};
use utterance::Utterance;

/// A word that the rules set aside ("yaar", "zara"): a workflow's phrase ignores it at its ends.
pub(crate) fn is_filler(word: &str) -> bool {
    Utterance::read(word)
        .toks
        .first()
        .is_some_and(|token| token.sym == "FILLER")
}

/// What a number word says: "तीस" and "tees" are 30.
pub(crate) fn number_word(word: &str) -> Option<f64> {
    numbers::lookup_number_word(word, has_devanagari(word)).map(|number| number.value)
}

/// The app reads heard words that have no Devanagari with no typo tolerance (`words::exactly`).
pub use script::has_devanagari;

/// Commands are short: a longer utterance is a question or a dictation for the AI, not worth rewriting. In UTF-16
/// units, as JavaScript counts.
const MAX_COMMAND_LENGTH: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    /// Hindi, Hinglish and English written in Devanagari.
    Hi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    /// What the English command matchers should read: the utterance itself when nothing changed.
    pub text: String,
    /// The language the user spoke.
    pub locale: Locale,
    pub changed: bool,
}

patterns! {
    LATIN_WORD = r"[a-z]+(?:['’-][a-z]+)*";
    // A text in double quotes, straight or curly.
    QUOTED = r#"["“”]([^"“”]+)["“”]"#;
    // What stands for a quoted text while the rest is rewritten: a free word of its own length, which no rule knows.
    STAND_IN = r"qzq(x*)z";
    // Hinglish that has no marker: a romanised number of time ("paanch minute"; "minute" is English), "ruk jao" ("ruk"
    // alone is no stop), "next gaana" ("open gaana", the app, is English), "alarm hata do", "phir se bolo" and "notepad
    // par jao".
    ROMAN_PHRASE = r"(?i)^\s*(?:(?:ek|do|teen|chaar|paanch|panch|paach|chhe|chhah|saat|aath|nau|das|dus|pandrah|bees|tees)\s+(?:minutes?|mins?|seconds?|secs?|hours?|ghanta|ghante)(?:\s+(?:ke\s+liye|ka|baad))?|ruk\s+(?:jao|ja|jaiye)|(?:next|previous)\s+(?:gaana|gaane)|(?:alarm|timer|reminder)s?\s+hata(?:\s+(?:do|dijiye|dena))?|(?:phir|fir)\s+se\s+bolo|[a-z]+\s+(?:par|pe)\s+jao)[\s.!?]*$";
}

/// A `ROMAN_PHRASE` without the wake words, politeness and fillers around it ("Hey Beekeeper, ruk jao please" and "ruk
/// jao yaar" are "ruk jao").
fn roman_phrase(text: &str) -> Option<String> {
    let input = normalize::normalize(text);
    let filler = |word: &&str| {
        lexicon::lookup_word(word, false).is_some_and(|concept| concept.sym == "FILLER")
    };
    let words: Vec<&str> = input
        .text
        .split([' ', ','])
        .filter(|word| !word.is_empty())
        .collect();
    let start = words.iter().position(|word| !filler(word))?;
    let end = words.iter().rposition(|word| !filler(word))?;
    let phrase = words[start..=end].join(" ");
    js::test(&ROMAN_PHRASE, &phrase).then_some(phrase)
}

/// 'Hi' for Devanagari, for Latin text with a romanised Hindi word and for a `ROMAN_PHRASE`, otherwise 'En'.
fn detect_locale(text: &str) -> Locale {
    static MARKERS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        lexicon::tables()
            .markers
            .iter()
            .map(String::as_str)
            .collect()
    });
    if script::has_devanagari(text) || roman_phrase(text).is_some() {
        return Locale::Hi;
    }
    let lower = text.to_lowercase();
    let hindi = js::match_all(&LATIN_WORD, &lower)
        .into_iter()
        .any(|(start, end)| MARKERS.contains(&lower[start..end]));
    if hindi { Locale::Hi } else { Locale::En }
}

fn is_long(text: &str) -> bool {
    text.encode_utf16().count() > MAX_COMMAND_LENGTH
}

fn unchanged(text: &str, locale: Locale) -> Normalized {
    Normalized {
        text: text.to_string(),
        locale,
        changed: false,
    }
}

fn rewrite(text: &str) -> Normalized {
    let locale = detect_locale(text);
    if locale == Locale::En || is_long(text) {
        return unchanged(text, locale);
    }
    // A markerless phrase is read without its framing, which may be English ("can you next gaana").
    let phrase = roman_phrase(text);
    let utterance = Utterance::read(phrase.as_deref().unwrap_or(text));
    match rules::translate(&utterance).or_else(|| gloss::gloss_utterance(&utterance)) {
        Some(english) if english != text => Normalized {
            text: english,
            locale: Locale::Hi,
            changed: true,
        },
        _ => unchanged(text, Locale::Hi),
    }
}

/// A length or a time of day that Hindi or Hinglish words say, in the English that the time reader takes.
pub(crate) enum Said {
    /// "10 minutes", "1 hour 30 minutes".
    Length(String),
    /// "at 7 pm", "tomorrow at 9:30 am".
    Time(String),
}

/// The words of a timer that only join its time to what it is for, or ask for it.
const JOINING: &[&str] = &[
    "TIMER", "SET", "START", "PLAY", "DO", "GIVE", "BE", "FILLER", "ME", "MY", "NEW", "NOW", "FOR",
    "KA", "KO", "IN", "ON", "AFTER",
];

/// The first length or time of day in the words, and the other words as written, without those that only join it to
/// them. Times with "am" or "pm" are left to the English reader, which refuses "13pm".
pub(crate) fn said_time(text: &str) -> Option<(Said, Vec<String>)> {
    let toks = Utterance::read(text).toks;
    let at = toks.iter().position(|token| {
        matches!(token.sym, "DUR" | "CLK")
            && token.text.chars().any(char::is_alphabetic)
            && !token
                .text
                .split(' ')
                .any(|word| word.eq_ignore_ascii_case("am") || word.eq_ignore_ascii_case("pm"))
    })?;
    let token = &toks[at];
    let said = if token.sym == "DUR" {
        Said::Length(token.payload.clone()?)
    } else {
        let day = token.day.map(|day| format!("{day} ")).unwrap_or_default();
        Said::Time(format!("{day}at {}", token.time.as_deref()?))
    };
    let rest = toks
        .iter()
        .enumerate()
        .filter(|&(index, token)| index != at && !JOINING.contains(&token.sym))
        .map(|(_, token)| token.text.clone())
        .collect();
    Some((said, rest))
}

/// Whether the words say how long, or when: "5 minutes", "पाँच मिनट", "7 बजे".
fn says_when(text: &str) -> bool {
    find_duration(&normalize::normalize(text).tokens, 0).is_some()
        || Utterance::read(text).has(&["DUR", "CLK"])
}

/// Rewrites a Hindi or Hinglish utterance into the English command it means. When the words say how long or when
/// outside their quotes, what is in the quotes is a name (of a timer): it is neither read as the time nor translated.
pub fn normalize_utterance(text: &str) -> Normalized {
    let quoted = js::match_all(&QUOTED, text);
    if quoted.is_empty() || is_long(text) || !says_when(&js::replace_all(&QUOTED, text, " ")) {
        return rewrite(text);
    }
    let mut names = Vec::new();
    let mut masked = String::new();
    let mut last = 0;
    for (start, end) in quoted {
        let mut inside = text[start..end].chars();
        inside.next();
        inside.next_back();
        masked.push_str(&text[last..start]);
        masked.push_str(&format!(" qzq{}z ", "x".repeat(names.len())));
        names.push(inside.as_str());
        last = end;
    }
    masked.push_str(&text[last..]);
    let read = rewrite(&masked);
    if !read.changed {
        return unchanged(text, read.locale);
    }
    let english = js::replace_each(&STAND_IN, &read.text, |word| {
        names
            .get(word.len() - "qzqz".len())
            .map_or_else(String::new, |name| name.to_string())
    });
    Normalized {
        text: english,
        ..read
    }
}

/// Whether the words that the commands read as a stop end what is going on, so that the question of a task takes them
/// as the stop of the user and not as its answer (`ending.ts`): a word for stop, cancel, "be quiet" or "never mind", or
/// for close, quit, exit or kill. A word for off alone ("बंद") is an answer. English is read by the stop command's own
/// words, and has no such words.
pub fn ends_what_is_going_on(text: &str) -> bool {
    if detect_locale(text) == Locale::En {
        return true;
    }
    let utterance = Utterance::read(text);
    utterance.has(&["STOPW", "QUIET", "CANCEL", "NEVERMIND"])
        || utterance
            .toks
            .iter()
            .any(|token| token.sym == "OFF" && token.payload.as_deref() == Some("exit"))
}
