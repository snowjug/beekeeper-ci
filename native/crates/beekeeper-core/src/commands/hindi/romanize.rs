//! Devanagari to Latin (ITRANS-like, with Hindi schwa deletion) and the phonetic keys that the Hindi words are matched
//! with: the port of `romanize.ts`.

use super::script::{ANUSVARA, CHANDRABINDU, HALANT, NUKTA, VISARGA, is_devanagari};

fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'क' => "k",
        'ख' => "kh",
        'ग' => "g",
        'घ' => "gh",
        'ङ' | 'ञ' | 'ण' | 'न' => "n",
        'च' => "ch",
        'छ' => "chh",
        'ज' => "j",
        'झ' => "jh",
        'ट' | 'त' => "t",
        'ठ' | 'थ' => "th",
        'ड' | 'द' => "d",
        'ढ' | 'ध' => "dh",
        'प' => "p",
        'फ' => "ph",
        'ब' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' => "y",
        'र' => "r",
        'ल' | 'ळ' => "l",
        'व' => "v",
        'श' | 'ष' => "sh",
        'स' => "s",
        'ह' => "h",
        _ => return None,
    })
}

/// A consonant with a nukta; in keys the flaps ड़ and ढ़ are written as Hinglish is typed ("badhao", "jodo").
fn nukta_consonant(c: char, for_key: bool) -> Option<&'static str> {
    Some(match c {
        'क' => "q",
        'ख' => "kh",
        'ग' => "g",
        'ज' => "z",
        'ड' if for_key => "d",
        'ड' => "r",
        'ढ' if for_key => "dh",
        'ढ' => "rh",
        'फ' => "f",
        'य' => "y",
        _ => return None,
    })
}

/// The vowel of a vowel sign.
fn matra(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{93e}' => "a",
        '\u{93f}' | '\u{940}' => "i",
        '\u{941}' | '\u{942}' => "u",
        '\u{943}' => "ri",
        '\u{947}' | '\u{945}' | '\u{946}' => "e",
        '\u{948}' => "ai",
        '\u{94b}' | '\u{949}' | '\u{94a}' => "o",
        '\u{94c}' => "au",
        _ => return None,
    })
}

fn independent_vowel(c: char) -> Option<&'static str> {
    Some(match c {
        'अ' | 'आ' | 'ॲ' => "a",
        'इ' | 'ई' => "i",
        'उ' | 'ऊ' => "u",
        'ऋ' => "ri",
        'ए' | 'ऍ' | 'ऎ' => "e",
        'ऐ' => "ai",
        'ओ' | 'ऑ' | 'ऒ' => "o",
        'औ' => "au",
        _ => return None,
    })
}

#[derive(Default)]
struct Unit {
    consonant: &'static str,
    /// The vowel of a matra or an independent vowel; empty when there is none.
    vowel: &'static str,
    /// The consonant carries the inherent "a" (no matra, no halant).
    inherent: bool,
    halant: bool,
    independent: bool,
    nasal: bool,
    visarga: bool,
}

fn parse_units(word: &[char], for_key: bool) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut index = 0;
    let at = |index: usize| word.get(index).copied();
    while let Some(c) = at(index) {
        if let Some(roman) = consonant(c) {
            let mut unit = Unit {
                consonant: roman,
                ..Unit::default()
            };
            index += 1;
            if at(index) == Some(NUKTA) {
                unit.consonant = nukta_consonant(c, for_key).unwrap_or(roman);
                index += 1;
            }
            let next = at(index);
            if let Some(vowel) = next.and_then(matra) {
                unit.vowel = vowel;
                index += 1;
            } else if next == Some(HALANT) {
                unit.halant = true;
                index += 1;
                // ज्ञ is pronounced "gya", not "jna".
                if c == 'ज' && at(index) == Some('ञ') {
                    unit.consonant = "g";
                    unit.halant = false;
                    units.push(unit);
                    let mut pronounced = Unit {
                        consonant: "y",
                        ..Unit::default()
                    };
                    index += 1;
                    match at(index).and_then(matra) {
                        Some(vowel) => {
                            pronounced.vowel = vowel;
                            index += 1;
                        }
                        None => pronounced.inherent = true,
                    }
                    units.push(pronounced);
                    continue;
                }
            } else {
                unit.inherent = true;
            }
            units.push(unit);
            continue;
        }

        if let Some(vowel) = independent_vowel(c) {
            units.push(Unit {
                vowel,
                independent: true,
                ..Unit::default()
            });
        } else if c == ANUSVARA || c == CHANDRABINDU {
            if let Some(previous) = units.last_mut() {
                previous.nasal = true;
            }
        } else if c == VISARGA
            && let Some(previous) = units.last_mut()
        {
            previous.visarga = true;
        }
        index += 1;
    }
    units
}

/// Hindi drops the inherent "a" at the end of a word and in a VC_CV context ("kamal", "rohtak"), right to left; a
/// syllable closed by a nasal is heavy and keeps it.
fn kept_schwas(units: &[Unit]) -> Vec<bool> {
    let mut keep: Vec<bool> = units.iter().map(|unit| unit.inherent).collect();
    for index in (0..units.len()).rev() {
        if !units[index].inherent {
            continue;
        }
        if index == units.len() - 1 {
            if index > 0 {
                keep[index] = false;
            }
            continue;
        }
        if index == 0 {
            continue;
        }
        let (previous, next) = (&units[index - 1], &units[index + 1]);
        let next_vowel =
            !next.independent && (!next.vowel.is_empty() || (next.inherent && keep[index + 1]));
        if !previous.halant && !previous.nasal && next_vowel {
            keep[index] = false;
        }
    }
    keep
}

fn romanize_word(word: &[char], for_key: bool, out: &mut String) {
    let units = parse_units(word, for_key);
    let keep = kept_schwas(&units);
    for (index, unit) in units.iter().enumerate() {
        let next = units.get(index + 1);
        out.push_str(unit.consonant);
        if !unit.vowel.is_empty() {
            out.push_str(unit.vowel);
        } else if keep[index] {
            out.push('a');
        }
        if unit.nasal {
            let labial = next.is_some_and(|next| next.consonant.starts_with(['p', 'b', 'm']));
            out.push(if labial { 'm' } else { 'n' });
        }
        if unit.visarga {
            out.push('h');
        }
        // "लिए" is pronounced "liye": a glide joins i to the vowel that follows.
        if unit.vowel == "i" && next.is_some_and(|next| next.independent) {
            out.push('y');
        }
    }
}

/// Every Devanagari run of `text` romanised, the rest as it is. `for_key` writes ड़ and ढ़ as "d" and "dh".
pub fn romanize(text: &str, for_key: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = Vec::new();
    for c in text.chars() {
        if is_devanagari(c) {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            romanize_word(&word, for_key, &mut out);
            word.clear();
        }
        out.push(c);
    }
    if !word.is_empty() {
        romanize_word(&word, for_key, &mut out);
    }
    out
}

fn latin_letters(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect()
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Each pair of `pairs` found from the left replaced by `with`, as a global pattern of alternatives does.
fn replace_pairs(text: &str, pairs: &[&str], with: char) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if pairs.iter().any(|pair| rest.starts_with(pair)) {
            out.push(with);
            rest = &rest[2..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// An "h" after one of `consonants` dropped (`([...])h` -> `$1`).
fn drop_aspiration(text: &str, consonants: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if consonants.contains(c) && chars.peek() == Some(&'h') {
            chars.next();
        }
    }
    out
}

/// Runs of one letter collapsed (`([a-z])\1+` -> `$1`).
fn collapse_runs(text: &str) -> String {
    let mut out: Vec<char> = text.chars().collect();
    out.dedup_by(|a, b| a == b && a.is_ascii_lowercase());
    out.into_iter().collect()
}

/// The phonetic key of Hindi words in either script ("kholo", "खोलो"): aspirates, v/w, z/j, f/ph, the long vowels and
/// the diphthongs collapse, so the usual romanisations and recognitions of one word share a key.
pub fn roman_key(text: &str) -> String {
    let key = latin_letters(text)
        .replace("chh", "C")
        .replace("ch", "C")
        .replace("sh", "s")
        .replace('c', "k")
        .replace('C', "c");
    let key = drop_aspiration(&key, "kgjtdpbc")
        .replace("rh", "d")
        .replace('f', "p")
        .replace('w', "v")
        .replace('z', "j")
        .replace('q', "k")
        .replace('x', "ks")
        .replace("aa", "a");
    let key = replace_pairs(&key, &["ee", "ii"], 'i');
    let key = replace_pairs(&key, &["oo", "uu"], 'u');
    let key = replace_pairs(&key, &["ai", "ay", "ei", "ey", "ae"], 'e');
    let key = replace_pairs(&key, &["au", "ou", "aw", "ow"], 'o');
    let mut key = collapse_runs(&key);
    // A final "h" after a vowel, then every "h" between two vowels.
    if let [.., vowel, b'h'] = key.as_bytes()
        && is_vowel(*vowel)
    {
        key.pop();
    }
    let bytes = key.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        out.push(char::from(bytes[index]));
        let silent = is_vowel(bytes[index])
            && bytes.get(index + 1) == Some(&b'h')
            && bytes.get(index + 2).is_some_and(|&c| is_vowel(c));
        index += if silent { 2 } else { 1 };
    }
    out
}

/// The consonant skeleton of a word as spoken, for English words written in Devanagari ("क्रोम" and "chrome" are both
/// "krm"): vowels, y and h drop out, the dentals merge, English spellings (ph, ck, igh, kn-, chr) are folded in. A
/// leading vowel is kept as "a".
pub fn skeleton(text: &str) -> String {
    let letters = latin_letters(text);
    if letters.is_empty() {
        return String::new();
    }
    let body = match letters.strip_prefix("kn") {
        Some(rest) => format!("n{rest}"),
        None => letters.clone(),
    };
    let body = match body.strip_prefix("wr") {
        Some(rest) => format!("r{rest}"),
        None => body,
    };
    let body = body
        .replace("sch", "sk")
        .replace("tch", "C")
        .replace("dge", "j")
        .replace("chr", "kr")
        .replace("chh", "C")
        .replace("ch", "C")
        .replace("sh", "s")
        .replace("igh", "i")
        .replace("ph", "f")
        .replace("ck", "k");
    let body = drop_aspiration(&body, "kgjtdpbC")
        .replace("qu", "k")
        .replace('q', "k")
        .replace('x', "ks");
    let soft: String = body
        .char_indices()
        .map(|(at, c)| {
            if c == 'c' && body[at + 1..].starts_with(['e', 'i', 'y']) {
                's'
            } else {
                c
            }
        })
        .collect();
    let consonants: String = soft
        .replace('c', "k")
        .replace('C', "c")
        .replace('w', "v")
        .replace('z', "j")
        .replace('d', "t")
        .replace(['a', 'e', 'i', 'o', 'u', 'y', 'h'], "");
    let body = collapse_runs(&consonants);
    if letters.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("a{body}")
    } else {
        body
    }
}
