//! Whether words are, or hold, a credential: what the memory never keeps (`src/shared/guardian/secret.ts` and
//! `src/shared/looksSecret.ts`, held to them by generated cases).

use crate::commands::web::js::{self, patterns};
use crate::text::{as_matched, as_read};

/// How many times a string may have been put into another one (JSON in JSON) for its escapes to be read at each level.
const MAX_ESCAPE_LEVELS: usize = 3;
/// How long a value that is not in quotes is at the least to be taken for one.
const SHORTEST_VALUE: usize = 6;

/// What may stand between the two words of the name of a credential.
macro_rules! gap {
    () => {
        "[^A-Za-z0-9=:]{0,8}"
    };
}

patterns! {
    SECRET_NAME = r"(?i)pass[^a-z0-9]*(word|code|phrase)|secret|(?<![a-z])(pin|cvv|cvc|otp)(?![a-z])|pin[^a-z0-9]*(code|number)|security[^a-z0-9]*code|card[^a-z0-9]*number|api[^a-z0-9]*key|token|recovery[^a-z0-9]*(key|code|phrase)|private[^a-z0-9]*key|seed[^a-z0-9]*(phrase|words?)|mnemonic|backup[^a-z0-9]*(code|key)|one[^a-z0-9]*time[^a-z0-9]*(code|pass)|verification[^a-z0-9]*code|auth(entication)?[^a-z0-9]*(code|key)|credential";
    CREDENTIAL_KEY = r"(?i)(?:wi[^a-z0-9]*fi|wlan|network|security|encryption|licen[cs]e|product|activation|serial|registration|access|secret|ssh|gpg|pgp|master|session|bitlocker|vpn)[^a-z0-9]*keys?(?![a-z])";
    BEARER = r"(?i)\b(?:Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{12,}";
    AUTHORIZATION_HEADER = r#"(?i)\b(?:proxy-)?authorization\b[\s"'\\]*[=:][\s"'\\]*[^\s"'\\]"#;
    OPENAI_STYLE = r"\bsk-[A-Za-z0-9_-]{16,}\b";
    // The tokens that services give, secret with no name beside them. Without lookarounds, so that they are read in time
    // that grows with the text.
    KNOWN_TOKEN = r"\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{20,}|\b(?:AKIA|ASIA)[0-9A-Z]{16}(?:[^0-9A-Z]|$)|\bxox[abprs]-[A-Za-z0-9-]{10,}|\bAIza[0-9A-Za-z_-]{35}(?:[^0-9A-Za-z_-]|$)|\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.|-{5}BEGIN [A-Z ]{0,30}PRIVATE KEY(?: BLOCK)?-{5}";
    HEX_KEY = r"(?i)\b[a-f0-9]{32}\b";
    NAME_WORD = concat!(
        r"(?i)(?:(?:subscription|api|access|private|secret|signing|encryption|master|auth|account|shared|license|product|client|consumer|backup|recovery)", gap!(), "key|",
        r"(?:security|verification|backup|recovery|auth(?:entication)?)", gap!(), "code|",
        "one", gap!(), "time", gap!(), r"(?:code|pass(?:word)?)|(?:recovery|seed)", gap!(), r"(?:phrase|words?)|pin", gap!(), r"(?:code|number)|",
        "secret|password|passwd|passphrase|passcode|mnemonic|token|credential)"
    );
    SHORT_WORD = r"(?i)pin|otp|cvv|cvc";
    SHORT_VALUE_WORD = concat!(
        r"(?i)^(?:pin|otp|cvv|cvc|pin", gap!(), r"(?:code|number)|(?:security|verification|backup|recovery|auth(?:entication)?)",
        gap!(), "code|one", gap!(), "time", gap!(), r"(?:code|pass(?:word)?))$"
    );
    PASSWORD_NAME = r"(?i)pass(?:word|wd|phrase|code)";
    // What a redaction of an earlier time left in the place of a value.
    HIDDEN_ALREADY = r#"\[redacted\][\]})>,;&"'\\]*(?=\s|$)"#;
}

/// Whether the words name a secret, name the key of a network, a licence or a machine, or look like one.
pub fn holds_secret(words: &str) -> bool {
    // A pattern that gave up: taken for a secret.
    js::completed(|| {
        let matched = as_matched(words);
        js::test(&SECRET_NAME, &matched)
            || js::test(&SECRET_NAME, &camel_apart(&matched))
            || js::test(&CREDENTIAL_KEY, &matched)
            || looks_secret(words)
    })
    .unwrap_or(true)
}

/// The words of a name in camel case written apart: "txtPin" is "txt Pin" and "PINCode" is "PIN Code".
fn camel_apart(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    for (at, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && at > 0 {
            let before = chars[at - 1];
            let after_small = before.is_ascii_lowercase() || before.is_ascii_digit();
            let ends_capitals = before.is_ascii_uppercase()
                && chars.get(at + 1).is_some_and(char::is_ascii_lowercase);
            if after_small || ends_capitals {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// Whether the words have a credential's value in them (a token, or a password or key given with its name, also as said:
/// "my password is …"): such words are sent to no model off this PC and no search engine. A question that only names one
/// ("how do I reset my password") holds none. A pattern that gives up is taken for one.
pub fn holds_value(words: &str) -> bool {
    js::completed(|| looks_secret(words) || says_a_value(&as_read(words))).unwrap_or(true)
}

/// A credential's name as a person says it.
macro_rules! said_name {
    () => {
        r"(?:pass[\s-]*(?:word|code|phrase)|passwd|pwd|pin(?:[\s-]*(?:code|number))?|otp|cvv|cvc|one[\s-]*time[\s-]*(?:password|code|pin)|(?:security|verification|recovery|backup|auth(?:entication)?)[\s-]*(?:code|key|phrase)|seed[\s-]*phrase|(?:api|access|secret|private|license|licence|product|encryption|wi-?fi|network)[\s-]*key|client[\s-]*secret|(?:api|access|auth|bearer)[\s-]*token|credentials?|पासवर्ड|पिन|ओटीपी)"
    };
}

/// Words that may stand between a name and its value: what follows them is judged.
const LEAD_INS: &[&str] = &[
    "a",
    "an",
    "the",
    "my",
    "our",
    "your",
    "his",
    "her",
    "their",
    "this",
    "that",
    "now",
    "just",
    "actually",
    "literally",
    "simply",
    "number",
    "word",
    "phrase",
    "um",
    "uh",
    "er",
    "erm",
    "hmm",
    "like",
    "well",
    "so",
    "okay",
    "ok",
];

/// A word that is said after a name without being its value ("my password is wrong").
const NOT_VALUES: &[&str] = &[
    "a",
    "an",
    "the",
    "my",
    "your",
    "our",
    "his",
    "her",
    "their",
    "its",
    "it",
    "this",
    "that",
    "these",
    "those",
    "what",
    "why",
    "how",
    "where",
    "when",
    "which",
    "who",
    "whose",
    "not",
    "no",
    "never",
    "always",
    "usually",
    "just",
    "only",
    "also",
    "still",
    "already",
    "probably",
    "maybe",
    "actually",
    "really",
    "now",
    "here",
    "there",
    "about",
    "in",
    "on",
    "at",
    "for",
    "with",
    "from",
    "to",
    "of",
    "by",
    "and",
    "or",
    "but",
    "so",
    "because",
    "if",
    "then",
    "too",
    "very",
    "wrong",
    "incorrect",
    "invalid",
    "expired",
    "expiring",
    "working",
    "broken",
    "locked",
    "blocked",
    "disabled",
    "forgotten",
    "lost",
    "weak",
    "strong",
    "long",
    "short",
    "required",
    "needed",
    "missing",
    "empty",
    "optional",
    "mandatory",
    "compromised",
    "leaked",
    "stolen",
    "hacked",
    "changed",
    "changing",
    "reset",
    "resetting",
    "saved",
    "stored",
    "shown",
    "hidden",
    "visible",
    "case",
    "be",
    "being",
    "been",
    "going",
    "getting",
    "supposed",
    "used",
    "using",
    "safe",
    "secure",
    "unsafe",
    "old",
    "new",
    "different",
    "same",
    "sent",
    "coming",
    "received",
    "arriving",
    "delayed",
    "pending",
    "available",
    "unavailable",
    "valid",
    "ready",
    "unknown",
    "private",
    "public",
    "important",
    "default",
    "something",
    "anything",
    "nothing",
    "someone",
    "rejected",
    "refused",
    "accepted",
    "denied",
    "showing",
    "asking",
    "asked",
    "giving",
    "given",
    "returning",
    "returned",
    "failing",
    "failed",
    "as",
    "up",
    "us",
    "we",
    "me",
    "i",
    "he",
    "is",
    "am",
    "do",
    "go",
    "off",
    "out",
];

/// Words after a number that make it a length ("4 digits long").
const COUNTED: [&str; 9] = [
    "digit",
    "digits",
    "character",
    "characters",
    "char",
    "chars",
    "letter",
    "letters",
    "long",
];

const OPENING_QUOTES: [char; 4] = ['"', '\'', '“', '‘'];
const CLOSING_QUOTES: [char; 4] = ['"', '\'', '”', '’'];

/// What a sentence may end with after its last word, which is no part of it when the word is looked up.
const SENTENCE_MARKS: &[char] = &[
    '.', ',', ';', ':', '?', '!', '"', '\'', '”', '’', ')', ']', '…',
];

// A value is a whole word, punctuation and all ("!Secret", "ab!cd"); "!" and "?" make a word look like a secret only
// where more follows them ("help! is my password strong?" asks a question).
macro_rules! secretish {
    () => {
        r"(?=\S*?(?:[0-9_@#$%^&*]|[!?](?=\S)))"
    };
}

patterns! {
    // "my password is …", "the PIN for my card is …", "the key has been changed to …".
    SAID_IS = concat!(
        r"(?i)(?<![\p{L}\p{N}])", said_name!(),
        r"(?:\s+(?:for|of|on|to|at|in)(?:\s+\S+){1,5}?)?",
        r"(?:\s*(?:(?:is|was|are|equals)(?![\p{L}'’])|=|:)|\s+(?:(?:is|has\s+been|have\s+been|was)\s+)?(?:set|changed|reset|updated)\s+to(?![\p{L}])|\s+will\s+be(?![\p{L}]))",
        r#"[\s:,.…]*["'“‘]?(\S+)"#
    );
    // "set my password to …".
    SAID_SET = concat!(
        r"(?i)(?<![\p{L}])(?:set|change|update|reset|make)\s+(?:(?:my|the|our)\s+)?(?:[\p{L}-]+\s+)?",
        said_name!(),
        r#"\s+(?:to|as)(?![\p{L}])[\s:,.…]*["'“‘]?(\S+)"#
    );
    // "hunter2 is my password", "mera password hunter2 hai", "pin 4937": a word that looks like a secret beside the name.
    SAID_BEFORE = concat!(
        r"(?i)(?<!\S)", secretish!(), r"\S+\s+(?:is|was)\s+(?:my|our|the)\s+(?:[\p{L}-]+\s+)?", said_name!()
    );
    SAID_NEXT = concat!(
        r"(?i)(?<![\p{L}\p{N}])", said_name!(), r"\s+(?:(?:hai|है)\s+)?", secretish!(), r"\S{3,}"
    );
    // A name that is also an everyday word needs a value that looks like one.
    SAID_WEAK = concat!(
        r"(?i)(?<![\p{L}])(?:token|secret|key)\s+(?:is|was)\s+", secretish!(), r"\S{4,}"
    );
}

/// Whether a credential's value is said with its name.
fn says_a_value(text: &str) -> bool {
    if [&SAID_BEFORE, &SAID_NEXT, &SAID_WEAK]
        .iter()
        .any(|pattern| js::test(pattern, text))
    {
        return true;
    }
    [&SAID_IS, &SAID_SET].iter().any(|pattern| {
        js::match_all(pattern, text)
            .into_iter()
            .any(|(start, end)| {
                let value = js::captures(pattern, &text[start..end])
                    .and_then(|groups| groups.get(1).copied().flatten())
                    .unwrap_or_default();
                // Opened with a quote ("my password is \"not working\""), it is the value whatever it holds, marks and all
                // ("!!!"); only "" holds none.
                let quoted = text[..end]
                    .strip_suffix(value)
                    .is_some_and(|before| before.ends_with(OPENING_QUOTES));
                (quoted && !value.starts_with(CLOSING_QUOTES)) || gives_a_value(value, &text[end..])
            })
    })
}

/// Whether the words from `first` on give the value: the first that does not only lead up to one ("the number 4821"), one
/// in quotes or spelled out ("4 9 3 8"), or a later one of the same sentence that looks like one ("my pin is not working,
/// it was 4938").
fn gives_a_value(first: &str, rest: &str) -> bool {
    let words = || std::iter::once(first).chain(rest.split_whitespace());
    let mut after = words();
    let said = after
        .by_ref()
        .find(|word| !leads_up(word))
        .unwrap_or_default();
    // In a quote, the value whatever it holds, after a lead-in too ("the number \"!!!\"").
    let quotes = said.strip_prefix(OPENING_QUOTES).is_some_and(|inside| {
        let inside = if inside.is_empty() {
            after.clone().next().unwrap_or_default()
        } else {
            inside
        };
        !inside.is_empty() && !inside.starts_with(CLOSING_QUOTES)
    });
    if quotes {
        return true;
    }
    let word = said.trim_end_matches(SENTENCE_MARKS).to_lowercase();
    let quoted = said
        .trim_end_matches(['.', ',', '?', '!', ';', ':', ')', ']', '…'])
        .ends_with(['"', '\'', '”', '’']);
    // However short ("z", "7", "#", "!"): the words said without a value are listed, and a counted number is a length.
    if exclaimed(said.trim_end_matches(['.', ',', ';', ':', '?', '…'])) {
        return true;
    }
    let length = word.chars().all(|c| c.is_ascii_digit())
        && after.next().is_some_and(|next| {
            let next = next.trim_matches(|c| SENTENCE_MARKS.contains(&c) || c == '-');
            COUNTED.contains(&next.to_lowercase().as_str())
        });
    let value = !length && !NOT_VALUES.contains(&word.as_str());
    if !word.is_empty() && (quoted || value) {
        return true;
    }
    for word in words() {
        if looks_like_value(word) {
            return true;
        }
        if word.ends_with(['.', '?', '!']) {
            break;
        }
    }
    false
}

fn leads_up(word: &str) -> bool {
    // A quoted word is the value ("the \"number\""), and so may a lone "!" be.
    if word.starts_with(OPENING_QUOTES) || exclaimed(word) {
        return false;
    }
    let word = word.trim_matches(|c| SENTENCE_MARKS.contains(&c) || matches!(c, '-'));
    word.is_empty() || LEAD_INS.contains(&word.to_lowercase().as_str())
}

/// "!" or "!!!", which only a password is after its name.
fn exclaimed(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c == '!')
}

/// A PIN ("4938") or letters with digits or signs ("hunter2"); "401" after "error" is neither.
fn looks_like_value(word: &str) -> bool {
    let word = word.trim_matches(|c| SENTENCE_MARKS.contains(&c) || matches!(c, '“' | '‘' | '-'));
    let count = word.chars().count();
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let mixed = word.chars().any(char::is_alphabetic)
        && word
            .chars()
            .any(|c| c.is_ascii_digit() || "@#$%^&*".contains(c));
    (digits >= 4 && digits == count) || (mixed && count >= 5)
}

/// Whether the text, as a person reads it, has a token, a header or a name of a credential with its value.
fn looks_secret(text: &str) -> bool {
    let plain = as_read(text);
    if looks_secret_as_read(&plain) {
        return true;
    }
    // An accent on a letter or a stroke through it ("pássword=...") hides no name.
    if !plain.is_ascii() && looks_secret_as_read(&as_matched(&plain)) {
        return true;
    }
    // Nor do the escapes of JSON ("\u0070assword").
    let unescaped = unescaped(&plain);
    unescaped != plain
        && (looks_secret_as_read(&unescaped)
            || (!unescaped.is_ascii() && looks_secret_as_read(&as_matched(&unescaped))))
}

fn looks_secret_as_read(text: &str) -> bool {
    [
        &BEARER,
        &AUTHORIZATION_HEADER,
        &OPENAI_STYLE,
        &KNOWN_TOKEN,
        &HEX_KEY,
    ]
    .iter()
    .any(|pattern| js::test(pattern, text))
        || names_a_value(text)
}

/// The text with its `\uXXXX` escapes written as what they stand for, at every level of a string in a string.
fn unescaped(input: &str) -> String {
    let mut units: Vec<u16> = input.encode_utf16().collect();
    for _ in 0..MAX_ESCAPE_LEVELS {
        let next = unescaped_once(&units);
        if next == units {
            break;
        }
        units = next;
    }
    String::from_utf16_lossy(&units)
}

fn unescaped_once(units: &[u16]) -> Vec<u16> {
    let code = |four: &[u16]| {
        four.iter().try_fold(0u16, |code, &unit| {
            let digit = char::from_u32(u32::from(unit))?.to_digit(16)?;
            Some(code * 16 + u16::try_from(digit).ok()?)
        })
    };
    let mut out = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        if units[at] == u16::from(b'\\')
            && units.get(at + 1) == Some(&u16::from(b'u'))
            && let Some(unit) = units.get(at + 2..at + 6).and_then(code)
        {
            out.push(unit);
            at += 6;
            continue;
        }
        out.push(units[at]);
        at += 1;
    }
    out
}

/// A name of a credential that something stands after: where its value begins, and whether any value is one.
struct Found {
    value_at: usize,
    short: bool,
}

/// Whether the name of a credential has a value after it, anywhere in the text.
fn names_a_value(text: &str) -> bool {
    let mut names = NameFinder::default();
    let mut from = 0;
    while let Some(found) = names.find(text, from) {
        if has_a_value(text, &found) {
            return true;
        }
        from = found.value_at;
    }
    false
}

/// The next word of one kind: what was found is kept until a place past it is asked about, so that a kind with no word
/// left is not looked for again and again to the end of the text.
#[derive(Default)]
struct WordFinder {
    looked: Option<(usize, Option<(usize, usize)>)>,
}

impl WordFinder {
    fn next(
        &mut self,
        from: usize,
        find: impl FnOnce(usize) -> Option<(usize, usize)>,
    ) -> Option<(usize, usize)> {
        if let Some((looked, hit)) = self.looked
            && looked <= from
            && hit.is_none_or(|(start, _)| start >= from)
        {
            return hit;
        }
        let hit = find(from);
        self.looked = Some((from, hit));
        hit
    }
}

#[derive(Default)]
struct NameFinder {
    long: WordFinder,
    short: WordFinder,
}

impl NameFinder {
    /// The first name of a credential at or after `from` that has something between it and a value.
    fn find(&mut self, text: &str, from: usize) -> Option<Found> {
        // The rest of the name that was read last, and where its value would begin.
        let mut read = (usize::MAX, 0);
        let mut value_at = None;
        let mut cursor = from;
        loop {
            let long = self
                .long
                .next(cursor, |at| js::find_from(&NAME_WORD, text, at));
            let short = self.short.next(cursor, |at| find_short_word(text, at));
            let (start, end) = match (long, short) {
                (Some(long), Some(short)) if long.0 > short.0 => short,
                (Some(long), _) => long,
                (None, short) => short?,
            };
            cursor = end;
            if end < read.0 || end > read.1 {
                let rest = text[end..]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c)))
                    .map_or(text.len(), |at| end + at);
                read = (end, rest);
                value_at = name_end(text, rest);
            }
            if let Some(value_at) = value_at {
                let name = &text[start..read.1];
                return Some(Found {
                    value_at,
                    short: js::test(&PASSWORD_NAME, name)
                        || js::test(&SHORT_VALUE_WORD, &text[start..end]),
                });
            }
        }
    }
}

/// The first `pin`, `otp`, `cvv` or `cvc` at or after `from` that is a word of its own (not in "shipping").
fn find_short_word(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut at = from;
    loop {
        let (start, end) = js::find_from(&SHORT_WORD, text, at)?;
        if stands_alone(text, start, end) {
            return Some((start, end));
        }
        at = end;
    }
}

fn stands_alone(text: &str, start: usize, end: usize) -> bool {
    let first = text[start..end].chars().next();
    let last = text[start..end].chars().next_back();
    let before = text[..start].chars().next_back();
    let mut following = text[end..].chars();
    let (after, next) = (following.next(), following.next());
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic());
    let upper = |c: Option<char>| c.is_some_and(|c| c.is_ascii_uppercase());
    let lower = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase());
    let starts = !letter(before) || (lower(before) && upper(first));
    let ends = !letter(after) || (upper(after) && (lower(last) || lower(next)));
    starts && ends
}

/// Where a value begins after a name that ends at `at`: past its closing quote, the colon or equals sign, and spaces.
fn name_end(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    let rest = rest
        .trim_start_matches('\\')
        .strip_prefix(['"', '\''])
        .unwrap_or(rest);
    let rest = rest
        .trim_start_matches(js::is_space)
        .strip_prefix(['=', ':'])?;
    Some(text.len() - rest.trim_start_matches(js::is_space).len())
}

/// A quoted value is one when it is not empty; another when it is long enough, or anything after a name of what a person
/// chooses or is sent.
fn has_a_value(text: &str, found: &Found) -> bool {
    let rest = text[found.value_at..].trim_start_matches('\\');
    let at = text.len() - rest.len();
    let Some(first) = rest.chars().next() else {
        return false;
    };
    if first == '"' || first == '\'' {
        return match rest[1..].find(first) {
            // `""x` goes on from the quotes; `""` then the end of a field is no value.
            Some(0) => !rest[2..]
                .chars()
                .next()
                .is_none_or(|c| js::is_space(c) || ",;&)]}>".contains(c)),
            Some(_) => true,
            None => rest[1..]
                .chars()
                .next()
                .is_some_and(|c| c != '\n' && c != '\r'),
        };
    }
    if rest.starts_with("[redacted]")
        && js::find_from(&HIDDEN_ALREADY, text, at).is_some_and(|(start, _)| start == at)
    {
        return false;
    }
    if found.short {
        text[found.value_at..]
            .chars()
            .next()
            .is_some_and(|c| !js::is_space(c))
    } else {
        has_a_word_of_a_value(&text[found.value_at..])
    }
}

/// Whether enough characters of a value stand at the start: it ends at a space, a quote or what ends a field.
fn has_a_word_of_a_value(text: &str) -> bool {
    let mut count = 0;
    let mut chars = text.chars().peekable();
    while count < SHORTEST_VALUE {
        let Some(c) = chars.next() else { break };
        if c == '\\' {
            let mut run = 1;
            while chars.next_if_eq(&'\\').is_some() {
                run += 1;
            }
            if matches!(chars.peek(), Some('"' | '\'')) {
                break;
            }
            count += run;
            continue;
        }
        if js::is_space(c) || "\"',;&".contains(c) {
            break;
        }
        count += c.len_utf16();
    }
    count >= SHORTEST_VALUE
}
