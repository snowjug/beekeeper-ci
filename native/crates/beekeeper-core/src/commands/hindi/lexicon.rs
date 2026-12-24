//! The compiled lexicon (`lexicon.ts`): a Hindi, Hinglish or English-in-Devanagari word or phrase to its concept, by
//! spelling, by phonetic key (so "मोसम", "मौसम" and "mausam" are one word) or, for longer words, with a typo or two.
//! The words are generated from the TypeScript (gen/contract.ts).

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::LazyLock;

use serde::Deserialize;

use super::gloss::GlossTables;
use super::numbers::NumberTables;
use super::romanize::{roman_key, romanize, skeleton};
use super::script::{final_vowel_variant, has_devanagari, light_key};
use crate::commands::web::js::is_space;
use crate::commands::words::{fuzzy_word, levenshtein};

/// A symbol (with `=payload`) and its spellings, as the app writes them: separated by spaces, `_` between the words of
/// a phrase, `!` for no typo tolerance and `!!` for the exact spelling only.
type Vocabulary = Vec<(String, String)>;

#[derive(Deserialize)]
pub struct Tables {
    /// Romanised Hindi words that make a Latin-script utterance Hinglish.
    pub markers: Vec<String>,
    vocabulary: Vocabulary,
    places: Vocabulary,
    apps: Vocabulary,
    pub numbers: NumberTables,
    pub gloss: GlossTables,
}

pub fn tables() -> &'static Tables {
    static TABLES: LazyLock<Tables> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../generated/hindi-lexicon.json"))
            .expect("the generated Hindi words")
    });
    &TABLES
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Concept {
    pub sym: &'static str,
    /// English value of the concept: unit name, city, app, weekday.
    pub payload: Option<&'static str>,
}

fn concept_of(symbol: &'static str) -> Concept {
    match symbol.split_once('=') {
        Some((sym, payload)) => Concept {
            sym,
            payload: Some(payload),
        },
        None => Concept {
            sym: symbol,
            payload: None,
        },
    }
}

/// The Latin form of a word for matching ("मौसम" -> "mausam").
fn latin_of(word: &str) -> Cow<'_, str> {
    if has_devanagari(word) {
        Cow::Owned(romanize(word, true))
    } else {
        Cow::Borrowed(word)
    }
}

/// Phonetic key of a (possibly mixed-script) phrase, spaces ignored.
fn phrase_key(words: &[&str]) -> String {
    roman_key(&words.iter().map(|word| latin_of(word)).collect::<String>())
}

/// Where two concepts claim a spelling, the first keeps it.
#[derive(Default)]
struct Lexicon {
    exact: HashMap<String, Concept>,
    keyed: HashMap<String, Concept>,
    fuzzy: Vec<(String, Concept)>,
    loan_skeletons: HashMap<String, Concept>,
    loan_list: Vec<(String, Concept)>,
}

impl Lexicon {
    fn add_entry(&mut self, concept: Concept, spellings: &str) {
        for raw in spellings.split(is_space).filter(|raw| !raw.is_empty()) {
            let exact = raw.starts_with("!!");
            let strict = exact || raw.starts_with('!');
            let spelling = raw.trim_start_matches('!');
            let words: Vec<&str> = spelling.split('_').collect();
            if exact && words.len() == 1 {
                let key = if has_devanagari(spelling) {
                    light_key(spelling)
                } else {
                    spelling.to_lowercase()
                };
                self.exact.entry(key).or_insert(concept);
                continue;
            }
            let key = phrase_key(&words);
            if key.is_empty() {
                continue;
            }
            if !strict && key.len() >= 5 {
                self.fuzzy.push((key.clone(), concept));
            }
            self.keyed.entry(key).or_insert(concept);
        }
    }

    fn add_loanwords(&mut self, concept: Concept, spellings: &str) {
        let names = std::iter::once(concept.payload.unwrap_or("")).chain(spellings.split(is_space));
        for name in names {
            let latin: String = name
                .trim_start_matches('!')
                .split(['_', ' '])
                .map(latin_of)
                .collect();
            let key = skeleton(&latin);
            if key.len() < 4 {
                continue;
            }
            if let Entry::Vacant(slot) = self.loan_skeletons.entry(key.clone()) {
                slot.insert(concept);
                self.loan_list.push((key, concept));
            }
        }
    }

    /// The concept by spelling or phonetic key, and that key.
    fn find_strict(&self, text: &str, devanagari: bool) -> (Option<Concept>, String) {
        let exact = if devanagari {
            self.exact.get(&light_key(text))
        } else {
            self.exact.get(text)
        };
        let key = roman_key(&latin_of(text));
        let found = exact.or_else(|| self.keyed.get(&key).filter(|_| !key.is_empty()));
        (found.copied(), key)
    }

    /// The concept of a longer word with a typo or two, when the words that are near it mean one thing.
    fn find_fuzzy(&self, key: &str) -> Option<Concept> {
        if key.len() < 4 {
            return None;
        }
        let mut found = None;
        // A typo never changes the first letter, so only the words with it are compared.
        let near = self
            .fuzzy
            .iter()
            .filter(|(word, _)| word.as_bytes()[0] == key.as_bytes()[0]);
        for (word, concept) in near {
            if !fuzzy_word(key, word) {
                continue;
            }
            if found.is_some_and(|found| found != *concept) {
                return None;
            }
            found = Some(*concept);
        }
        found
    }
}

static LEXICON: LazyLock<Lexicon> = LazyLock::new(|| {
    let words = tables();
    let mut lexicon = Lexicon::default();
    for (symbol, spellings) in words
        .vocabulary
        .iter()
        .chain(&words.places)
        .chain(&words.apps)
    {
        lexicon.add_entry(concept_of(symbol), spellings);
    }
    for (symbol, spellings) in &words.apps {
        lexicon.add_loanwords(concept_of(symbol), spellings);
    }
    lexicon
});

/// The concept of one word. A Devanagari word that is not known as written is tried with the vowel at its end read the
/// other way ("मेरै" for "मेरे") before typos are allowed.
pub fn lookup_word(text: &str, devanagari: bool) -> Option<Concept> {
    let (found, key) = LEXICON.find_strict(text, devanagari);
    found
        .or_else(|| {
            let variant = final_vowel_variant(text).filter(|_| devanagari)?;
            LEXICON.find_strict(&variant, devanagari).0
        })
        .or_else(|| LEXICON.find_fuzzy(&key))
}

/// A phrase of several words ("कौन सा", "के लिए") that the vocabulary has as one concept.
pub fn lookup_phrase(words: &[&str]) -> Option<Concept> {
    let key = phrase_key(words);
    LEXICON.keyed.get(&key).copied().filter(|_| !key.is_empty())
}

/// App, site and brand names written in Devanagari, by their consonant skeletons. A word may differ by a typo, a phrase
/// must match.
pub fn lookup_loanword(words: &[&str]) -> Option<Concept> {
    let key = skeleton(&words.iter().map(|word| latin_of(word)).collect::<String>());
    let phrase = words.len() > 1;
    if key.len() < if phrase { 6 } else { 4 } {
        return None;
    }
    if let Some(direct) = LEXICON.loan_skeletons.get(&key) {
        return Some(*direct);
    }
    if phrase || key.len() < 5 {
        return None;
    }
    let budget = if key.len() >= 7 { 2 } else { 1 };
    let mut best = None;
    for (name, concept) in &LEXICON.loan_list {
        if name.as_bytes()[0] != key.as_bytes()[0]
            || name.len().abs_diff(key.len()) > budget
            || levenshtein(&key, name, budget) > budget
        {
            continue;
        }
        if best.is_some_and(|best| best != *concept) {
            return None;
        }
        best = Some(*concept);
    }
    best
}
