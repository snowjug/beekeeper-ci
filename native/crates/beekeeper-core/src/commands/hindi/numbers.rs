//! Hindi, Hinglish and English-in-Devanagari number words and the compound reader (`numbers.ts`): "एक सौ बीस" is 120,
//! "साढ़े तीन सौ" 350, "डेढ़" 1.5 and "पौने आठ" 7.75.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::lexicon::tables;
use super::script::{final_vowel_variant, light_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fraction {
    Dedh,
    Dhai,
    Half,
    Sava,
    Paun,
    Paune,
    Sadhe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// "7", "2.5".
    Digits,
    /// A word from 0 to 99.
    Word,
    /// सौ, हज़ार, लाख, करोड़.
    Scale,
    /// डेढ़, ढाई, आधा, सवा ...
    Frac(Fraction),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberInfo {
    pub kind: Kind,
    pub value: f64,
    /// "एक" and "दो" are also an article and a verb: numbers only in number context.
    pub ambiguous: bool,
    /// Spoken in English ("ट्वेंटी फाइव"): tens and units combine without a scale word.
    pub english: bool,
}

impl NumberInfo {
    fn new(kind: Kind, value: f64) -> Self {
        NumberInfo {
            kind,
            value,
            ambiguous: false,
            english: false,
        }
    }
}

/// The app's tables as it writes them: a value and its spellings, `*` after a word that is something else as well.
#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct NumberTables {
    hindi_words: Vec<(f64, String)>,
    scales: Vec<(f64, String)>,
    english_words: Vec<(f64, String)>,
    english_scales: Vec<(f64, String)>,
    fractions: Vec<(Fraction, f64, String)>,
    roman_words: Vec<(f64, String)>,
    roman_scales: Vec<(f64, String)>,
    latin_english: Vec<(f64, String)>,
    latin_scales: Vec<(f64, String)>,
    roman_fractions: Vec<(Fraction, f64, String)>,
}

type Words = HashMap<String, NumberInfo>;

fn add_words(
    table: &mut Words,
    entries: &[(f64, String)],
    kind: Kind,
    english: bool,
    key: fn(&str) -> String,
) {
    for (value, spellings) in entries {
        for spelling in spellings.split(' ') {
            let ambiguous = spelling.ends_with('*');
            let word = if ambiguous {
                &spelling[..spelling.len() - 1]
            } else {
                spelling
            };
            let info = NumberInfo {
                ambiguous,
                english,
                ..NumberInfo::new(kind, *value)
            };
            table.insert(key(word), info);
        }
    }
}

fn add_fractions(table: &mut Words, entries: &[(Fraction, f64, String)], key: fn(&str) -> String) {
    for (fraction, value, spellings) in entries {
        for spelling in spellings.split(' ') {
            table.insert(
                key(spelling),
                NumberInfo::new(Kind::Frac(*fraction), *value),
            );
        }
    }
}

/// The Devanagari words by their `light_key`.
static DEVANAGARI: LazyLock<Words> = LazyLock::new(|| {
    let numbers = &tables().numbers;
    let mut words = Words::new();
    add_words(
        &mut words,
        &numbers.hindi_words,
        Kind::Word,
        false,
        light_key,
    );
    add_words(&mut words, &numbers.scales, Kind::Scale, false, light_key);
    add_words(
        &mut words,
        &numbers.english_words,
        Kind::Word,
        true,
        light_key,
    );
    add_words(
        &mut words,
        &numbers.english_scales,
        Kind::Scale,
        true,
        light_key,
    );
    add_fractions(&mut words, &numbers.fractions, light_key);
    words
});

/// The Latin words as they are written.
static LATIN: LazyLock<Words> = LazyLock::new(|| {
    let numbers = &tables().numbers;
    let mut words = Words::new();
    let same: fn(&str) -> String = str::to_string;
    add_words(&mut words, &numbers.roman_words, Kind::Word, false, same);
    add_words(&mut words, &numbers.roman_scales, Kind::Scale, false, same);
    add_words(&mut words, &numbers.latin_english, Kind::Word, true, same);
    add_words(&mut words, &numbers.latin_scales, Kind::Scale, true, same);
    add_fractions(&mut words, &numbers.roman_fractions, same);
    words
});

/// The number a Devanagari or Latin word stands for ("पाँच", "paanch", "टेन").
pub fn lookup_number_word(word: &str, devanagari: bool) -> Option<NumberInfo> {
    if !devanagari {
        return LATIN.get(word).copied();
    }
    DEVANAGARI
        .get(&light_key(word))
        .or_else(|| DEVANAGARI.get(&light_key(&final_vowel_variant(word)?)))
        .copied()
}

/// A plain number ("7", "2.5"); clock times such as "7:30" are not numbers.
pub fn digits_info(text: &str) -> Option<NumberInfo> {
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || fraction.is_some_and(|fraction| !digits(fraction)) {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    value
        .is_finite()
        .then(|| NumberInfo::new(Kind::Digits, value))
}

fn joins_english_tens(previous: Option<NumberInfo>, info: NumberInfo) -> bool {
    previous.is_some_and(|previous| {
        previous.english
            && previous.kind == Kind::Word
            && previous.value >= 20.0
            && previous.value % 10.0 == 0.0
    }) && info.english
        && info.kind == Kind::Word
        && (1.0..=9.0).contains(&info.value)
}

/// "साढ़े तीन", "सवा सात", "पौने आठ", "डेढ़", "ढाई", "आधा", optionally times a scale ("डेढ़ सौ").
fn read_fraction(
    numbers: &[Option<NumberInfo>],
    start: usize,
    value: f64,
    fraction: Fraction,
) -> Option<(f64, usize)> {
    let at = |index: usize| numbers.get(index).copied().flatten();
    let scaled = |index: usize, value: f64| match at(index) {
        Some(next) if next.kind == Kind::Scale => (value * next.value, index + 1),
        _ => (value, index),
    };
    let after = start + 1;
    let operand = at(after).filter(|n| matches!(n.kind, Kind::Word | Kind::Digits));
    match fraction {
        Fraction::Dedh | Fraction::Dhai | Fraction::Half | Fraction::Paun => {
            Some(scaled(after, value))
        }
        Fraction::Sava => Some(match operand {
            Some(operand) => scaled(after + 1, operand.value + 0.25),
            None => scaled(after, value),
        }),
        Fraction::Sadhe | Fraction::Paune => {
            operand.map(|operand| scaled(after + 1, operand.value + value))
        }
    }
}

/// The number that starts at `start` (digits, a word, a compound with scale words, or a fraction word) and the index
/// after it. `numbers` holds what each token is as a number. "एक" and "दो" are read here; the caller decides whether
/// they are numbers where they are.
pub fn read_number(numbers: &[Option<NumberInfo>], start: usize) -> Option<(f64, usize)> {
    let at = |index: usize| numbers.get(index).copied().flatten();
    let first = at(start)?;
    if let Kind::Frac(fraction) = first.kind {
        return read_fraction(numbers, start, first.value, fraction);
    }

    let (mut total, mut current) = (0.0_f64, 0.0_f64);
    let mut index = start;
    let mut previous: Option<NumberInfo> = None;
    while let Some(info) = at(index) {
        if matches!(info.kind, Kind::Frac(_)) {
            break;
        }
        if info.kind == Kind::Scale {
            // Scales descend: "दो हज़ार पाँच सौ", never "सौ हज़ार".
            if previous.is_some_and(|p| p.kind == Kind::Scale && p.value <= info.value) {
                break;
            }
            let count = if current == 0.0 { 1.0 } else { current };
            if info.value == 100.0 {
                current = count * 100.0;
            } else {
                total += count * info.value;
                current = 0.0;
            }
        } else if index == start {
            current = info.value;
        } else if previous.is_some_and(|p| p.kind == Kind::Scale)
            || joins_english_tens(previous, info)
        {
            current += info.value;
        } else {
            break;
        }
        previous = Some(info);
        index += 1;
    }
    (index != start).then_some((total + current, index))
}
