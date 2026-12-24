//! Devanagari, romanised Hindi (Hinglish) and mixed text: the port of `script.ts`.

use icu_normalizer::ComposingNormalizerBorrowed;

use crate::commands::web::js::{self, patterns};

pub const NUKTA: char = '\u{93c}';
pub const HALANT: char = '\u{94d}';
pub const ANUSVARA: char = '\u{902}';
pub const CHANDRABINDU: char = '\u{901}';
pub const VISARGA: char = '\u{903}';

patterns! {
    HYPHEN_IN_A_WORD = r"(?<=[\p{L}\p{M}])-(?=[\p{L}\p{M}])";
    // A web address, a Devanagari word, a Latin word, a number or an operator; `\s` is written out as JavaScript's.
    TOKEN = concat!(
        r"(https?://[^\t\n\x0B\x0C\r \xA0\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]+",
        r"|(?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,}",
        r"(?:/[^\t\n\x0B\x0C\r \xA0\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]*)?)",
        r"|([\u{900}-\u{963}\u{966}-\u{97F}]+)",
        r"|([A-Za-z]+(?:['’-][A-Za-z]+)*)",
        r"|([0-9]{1,3}(?:,[0-9]{3})+(?:\.[0-9]+)?|[0-9]+(?:[.:][0-9]+)*)",
        r"|([%+\-*/^×÷=])",
    );
}

/// A character of the Devanagari block, without the danda marks.
pub fn is_devanagari(c: char) -> bool {
    matches!(c, '\u{900}'..='\u{963}' | '\u{966}'..='\u{97f}')
}

pub fn has_devanagari(text: &str) -> bool {
    text.chars().any(is_devanagari)
}

fn is_zero_width(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}'
    )
}

/// NFC (which also splits the precomposed nukta letters), no zero-width characters, ASCII digits, the danda as a break
/// and no hyphen inside a word.
pub fn clean_script(text: &str) -> String {
    let cleaned: String = ComposingNormalizerBorrowed::new_nfc()
        .normalize(text)
        .chars()
        .filter(|&c| !is_zero_width(c))
        .map(|c| match c {
            '\u{966}'..='\u{96f}' => char::from(b'0' + (u32::from(c) - 0x966) as u8),
            '\u{964}' | '\u{965}' => ' ',
            other => other,
        })
        .collect();
    js::replace_all(&HYPHEN_IN_A_WORD, &cleaned, " ")
}

/// The matching form of a Devanagari word without the slips that speech recognisers make: nukta, chandrabindu for
/// anusvara, long for short i and u, the English vowels ऑ and ऍ, and a final halant.
pub fn light_key(word: &str) -> String {
    let mut key: String = ComposingNormalizerBorrowed::new_nfc()
        .normalize(word)
        .chars()
        .filter(|&c| !is_zero_width(c) && c != NUKTA)
        .map(|c| match c {
            CHANDRABINDU => ANUSVARA,
            '\u{940}' => '\u{93f}',
            '\u{942}' => '\u{941}',
            '\u{908}' => '\u{907}',
            '\u{90a}' => '\u{909}',
            '\u{949}' => '\u{94b}',
            '\u{945}' => '\u{947}',
            '\u{911}' => '\u{913}',
            '\u{90d}' => '\u{90f}',
            other => other,
        })
        .collect();
    if key.ends_with(HALANT) {
        key.pop();
    }
    key
}

/// The word with the vowel sign at its end read the other way (ै and े, ौ and ो): recognisers write "बजै" for "बजे".
pub fn final_vowel_variant(word: &str) -> Option<String> {
    let mut chars = word.chars();
    let other = match chars.next_back()? {
        '\u{948}' => '\u{947}',
        '\u{947}' => '\u{948}',
        '\u{94c}' => '\u{94b}',
        '\u{94b}' => '\u{94c}',
        _ => return None,
    };
    Some(format!("{}{other}", chars.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Dev,
    Lat,
    Num,
    Sym,
    Url,
}

#[derive(Debug, Clone)]
pub struct RawToken {
    /// Matching form: Latin words in lower case, numbers without thousands commas.
    pub text: String,
    /// The word as it was spoken or typed.
    pub orig: String,
    pub kind: RawKind,
}

/// Cleaned text split into web addresses, Devanagari words, Latin words, numbers ("7:30", "2.5", "1,000") and operator
/// symbols; everything else separates. Digits glued to letters ("5min") are split.
pub fn tokenize(text: &str) -> Vec<RawToken> {
    js::match_all(&TOKEN, text)
        .into_iter()
        .filter_map(|(start, end)| {
            let groups = js::captures(&TOKEN, &text[start..end])?;
            let (at, orig) = groups
                .into_iter()
                .enumerate()
                .skip(1)
                .find_map(|(at, group)| Some((at, group?)))?;
            let (kind, text) = match at {
                1 => (RawKind::Url, orig.to_lowercase()),
                2 => (RawKind::Dev, orig.to_string()),
                3 => (RawKind::Lat, orig.to_lowercase()),
                4 => (RawKind::Num, orig.replace(',', "")),
                _ => (RawKind::Sym, orig.to_string()),
            };
            Some(RawToken {
                text,
                orig: orig.to_string(),
                kind,
            })
        })
        .collect()
}
