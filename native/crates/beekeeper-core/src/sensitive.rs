//! Personal data in the words read from a screenshot, for Photo assist to blur (`src/main/studio/sensitive.ts`, held to
//! it by generated cases): e-mail addresses, phone numbers, card numbers (Luhn checked), ID numbers, keys and tokens,
//! and what is written after "password:", "otp", "cvv" and the like. It leans to finding too much, as each box is looked
//! over before anything is blurred.

use serde_json::{Value, json};

use crate::bar::Rect;
use crate::circle::{Line, Word};
use crate::commands::web::js::{self, patterns};

/// Added around every box, in pixels: the glyphs are wider than the boxes the text recognition reports.
pub const PADDING: f64 = 4.0;

const MIN_CARD_DIGITS: usize = 13;
const MAX_CARD_DIGITS: usize = 19;
const MIN_TOKEN_LENGTH: usize = 24;
/// "Bearer <token>" needs no delimiter, but the value must be long enough to be a token.
const MIN_BEARER_LENGTH: usize = 12;

/// In the order that wins where two overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Card,
    Id,
    Email,
    Secret,
    Phone,
}

/// A part of a line's text (byte offsets).
#[derive(Debug)]
struct Match {
    kind: Kind,
    label: &'static str,
    start: usize,
    end: usize,
}

/// Where a word lies in its line's text.
struct Span<'a> {
    word: &'a Word,
    start: usize,
    end: usize,
}

patterns! {
    DIGITS = r"\d+";
    GROUPED_ID = r"(?<![\d-])(?<!\d[ -])[2-9]\d{3}[ -]\d{4}[ -]\d{4}(?!\d|[ -]\d)";
    PLAIN_ID = r"(?<!\d)[2-9]\d{11}(?!\d)";
    EMAIL = r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,24}";
    // +<country code> followed by 7-13 more digits in any common grouping.
    PHONE_INTERNATIONAL = r"(?<![\w+])\+\d[\d ().-]{7,18}\d(?!\w)";
    // India: 10 digits starting 6-9, optional +91 or 0, optional 5-5 grouping.
    PHONE_INDIA = r"(?<![\w+])(?:\+?91[ -]?)?0?[6-9]\d{4}[ -]?\d{5}(?!\d)";
    // North America: (415) 555-2671, 415.555.2671, +1 415 555 2671.
    PHONE_AMERICA = r"(?<![\w+])(?:\+?1[ .-]?)?\(?[2-9]\d{2}\)?[ .-]?\d{3}[ .-]?\d{4}(?!\d)";
    PROVIDER_KEY = r"^(?:sk|pk|rk)[-_](?:live|test|proj)?[-_]?[A-Za-z0-9_-]{16,}$";
    GITHUB_TOKEN = r"^gh[pousr]_[A-Za-z0-9]{20,}$";
    GITHUB_PAT = r"^github_pat_[A-Za-z0-9_]{20,}$";
    SLACK_TOKEN = r"^xox[abprs]-[A-Za-z0-9-]{10,}$";
    AWS_KEY = r"^AKIA[0-9A-Z]{16}$";
    GOOGLE_KEY = r"^AIza[0-9A-Za-z_-]{30,}$";
    WEB_TOKEN = r"^eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{4,}$";
    TOKEN_SHAPE = r"^[A-Za-z0-9+/_=-]+$";
    NAME_PART = r"^[A-Za-z]+\d{0,2}$";
    DELIMITER_WORD = r"(?i)^(?:is|[:=-]+|is:)$";
    LABEL_WITH_VALUE = r"^([A-Za-z_-]+?)([:=]+)(.+)$";
    LABEL_WITH_DELIMITER = r"^([A-Za-z_-]+?)([:=]+)$";
}

/// The boxes of what holds personal data in `lines`, top to bottom, as the page takes them: kept inside the picture of
/// `size`, `padding` pixels around each.
pub fn regions(lines: &[Line], size: Option<(u32, u32)>, padding: f64) -> Vec<Value> {
    let mut regions = Vec::new();
    for line in lines {
        let (text, spans) = spans_of(line);
        if text.is_empty() {
            continue;
        }
        let mut found = cards(&text);
        found.extend(ids(&text));
        found.extend(emails(&text));
        found.extend(labelled_secrets(&spans));
        found.extend(tokens(&spans));
        found.extend(phones(&text));
        for found in resolve(found) {
            let Some(rect) =
                rect_of(&found, &text, &spans).filter(|rect| rect.width > 0.0 && rect.height > 0.0)
            else {
                continue;
            };
            let [x, y, width, height] = pad(rect, size, padding);
            let kind = match found.kind {
                Kind::Card => "card",
                Kind::Id => "id",
                Kind::Email => "email",
                Kind::Secret => "secret",
                Kind::Phone => "phone",
            };
            regions.push((
                (y, x),
                json!({
                    "rect": { "x": x, "y": y, "width": width, "height": height },
                    "kind": kind,
                    "label": found.label,
                }),
            ));
        }
    }
    regions.sort_by_key(|(at, _)| *at);
    regions.into_iter().map(|(_, region)| region).collect()
}

fn found(kind: Kind, label: &'static str, start: usize, end: usize) -> Match {
    Match {
        kind,
        label,
        start,
        end,
    }
}

fn passes_luhn(digits: &str) -> bool {
    let sum: u32 = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(at, byte)| {
            let value = u32::from(byte.wrapping_sub(b'0'));
            match at % 2 {
                0 => value,
                _ if value > 4 => value * 2 - 9,
                _ => value * 2,
            }
        })
        .sum();
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) && sum.is_multiple_of(10)
}

/// Runs of digits joined by a single space or dash ("4111 1111 1111 1111", "3782-822463-10005").
fn digit_chains(text: &str) -> Vec<Vec<(usize, usize)>> {
    let mut chains: Vec<Vec<(usize, usize)>> = Vec::new();
    for (start, end) in js::match_all(&DIGITS, text) {
        match chains.last_mut() {
            Some(chain)
                if chain
                    .last()
                    .is_some_and(|&(_, before)| matches!(&text[before..start], " " | "-")) =>
            {
                chain.push((start, end));
            }
            _ => chains.push(vec![(start, end)]),
        }
    }
    chains
}

fn cards(text: &str) -> Vec<Match> {
    let mut cards = Vec::new();
    for chain in digit_chains(text) {
        let mut from = 0;
        while from < chain.len() {
            let mut best = None;
            let mut digits = String::new();
            for (to, &(start, end)) in chain.iter().enumerate().skip(from) {
                digits.push_str(&text[start..end]);
                if digits.len() > MAX_CARD_DIGITS {
                    break;
                }
                let one_digit = digits.bytes().all(|byte| byte == digits.as_bytes()[0]);
                if digits.len() >= MIN_CARD_DIGITS && !one_digit && passes_luhn(&digits) {
                    best = Some(to);
                }
            }
            match best {
                Some(to) => {
                    cards.push(found(Kind::Card, "Card number", chain[from].0, chain[to].1));
                    from = to + 1;
                }
                None => from += 1,
            }
        }
    }
    cards
}

fn ids(text: &str) -> Vec<Match> {
    let mut ids: Vec<Match> = js::match_all(&GROUPED_ID, text)
        .into_iter()
        .map(|(start, end)| found(Kind::Id, "ID number", start, end))
        .collect();
    ids.extend(
        js::match_all(&PLAIN_ID, text)
            .into_iter()
            .map(|(start, end)| {
                // A plain number that starts as India's +91 mobiles do.
                let digits = &text.as_bytes()[start..end];
                if digits.starts_with(b"91") && matches!(digits[2], b'6'..=b'9') {
                    found(Kind::Phone, "Phone number", start, end)
                } else {
                    found(Kind::Id, "ID number", start, end)
                }
            }),
    );
    ids
}

fn emails(text: &str) -> Vec<Match> {
    js::match_all(&EMAIL, text)
        .into_iter()
        .map(|(start, end)| found(Kind::Email, "Email address", start, end))
        .collect()
}

fn phones(text: &str) -> Vec<Match> {
    let mut phones = Vec::new();
    for pattern in [&PHONE_INTERNATIONAL, &PHONE_INDIA, &PHONE_AMERICA] {
        for (start, end) in js::match_all(pattern, text) {
            let candidate = &text[start..end];
            let digits = candidate.bytes().filter(u8::is_ascii_digit).count();
            if !(8..=15).contains(&digits) {
                continue;
            }
            let kept = candidate.trim_end_matches(|c| js::is_space(c) || c == '.' || c == '-');
            phones.push(found(
                Kind::Phone,
                "Phone number",
                start,
                start + kept.len(),
            ));
        }
    }
    phones
}

/// A word without the quotes, brackets and punctuation around it.
fn trimmed(word: &str) -> &str {
    word.trim_start_matches(['(', '"', '\'', '[', '{', '<'])
        .trim_end_matches([')', '"', '\'', ']', '}', '>', ',', ';', ':', '.'])
}

/// Snake or kebab-case constants and slugs are long and contain digits but are not secrets.
fn looks_like_name(token: &str) -> bool {
    let parts: Vec<&str> = token.split(['-', '_']).collect();
    parts.len() >= 3
        && parts
            .iter()
            .all(|part| part.len() <= 14 && js::test(&NAME_PART, part))
}

fn is_token(token: &str) -> bool {
    let provider = [
        &PROVIDER_KEY,
        &GITHUB_TOKEN,
        &GITHUB_PAT,
        &SLACK_TOKEN,
        &AWS_KEY,
        &GOOGLE_KEY,
        &WEB_TOKEN,
    ];
    if provider.iter().any(|pattern| js::test(pattern, token)) {
        return true;
    }
    token.len() >= MIN_TOKEN_LENGTH
        && js::test(&TOKEN_SHAPE, token)
        && token.bytes().any(|byte| byte.is_ascii_digit())
        && token.bytes().any(|byte| byte.is_ascii_alphabetic())
        && !looks_like_name(token)
}

fn tokens(spans: &[Span]) -> Vec<Match> {
    spans
        .iter()
        .filter_map(|span| {
            let token = trimmed(&span.word.text);
            if token.is_empty() || !is_token(token) {
                return None;
            }
            let start = span.start + span.word.text.find(token)?;
            Some(found(
                Kind::Secret,
                "Token or key",
                start,
                start + token.len(),
            ))
        })
        .collect()
}

/// What a label asks of the value after it.
#[derive(Clone, Copy)]
enum Label {
    /// A ":", "=" or "is" between them.
    Delimited,
    /// Or digits alone.
    Digits,
    /// Or a long enough token.
    Bare,
}

fn label(name: &str) -> Option<Label> {
    Some(match name {
        "password" | "passwd" | "passcode" | "secret" | "token" | "apikey" | "api_key"
        | "api-key" | "pwd" => Label::Delimited,
        "bearer" => Label::Bare,
        "pin" | "otp" | "cvv" | "cvv2" | "cvc" => Label::Digits,
        _ => return None,
    })
}

/// The values after "password:", "pwd=…", "OTP 482913", "CVV: 123" and the like.
fn labelled_secrets(spans: &[Span]) -> Vec<Match> {
    let secret = |start, end| found(Kind::Secret, "Password or secret", start, end);
    let mut secrets = Vec::new();
    for (at, span) in spans.iter().enumerate() {
        let text = span.word.text.as_str();
        // "password:hunter2" or "pwd=abc": the value is inside the same word.
        if let Some(groups) = js::captures(&LABEL_WITH_VALUE, text)
            && let [_, Some(name), Some(mark), Some(rest)] = groups[..]
            && label(&name.to_ascii_lowercase()).is_some()
        {
            let value = trimmed(rest);
            if !value.is_empty() {
                let start =
                    span.start + name.len() + mark.len() + rest.find(value).unwrap_or_default();
                secrets.push(secret(start, start + value.len()));
            }
            continue;
        }
        let attached =
            js::captures(&LABEL_WITH_DELIMITER, text).and_then(|groups| groups.get(1).copied()?);
        let name: String = match attached {
            Some(name) => name.to_string(),
            None => text
                .chars()
                .filter(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                .collect(),
        };
        let Some(kind) = label(&name.to_ascii_lowercase()) else {
            continue;
        };
        let mut delimited = attached.is_some();
        let mut next = at + 1;
        while spans
            .get(next)
            .is_some_and(|span| js::test(&DELIMITER_WORD, &span.word.text))
        {
            delimited = true;
            next += 1;
        }
        let Some(value) = spans.get(next) else {
            continue;
        };
        let plain = trimmed(&value.word.text);
        let wanted = match kind {
            Label::Delimited => delimited,
            Label::Digits => {
                delimited
                    || ((3..=8).contains(&plain.len())
                        && plain.bytes().all(|byte| byte.is_ascii_digit()))
            }
            Label::Bare => plain.encode_utf16().count() >= MIN_BEARER_LENGTH,
        };
        if !plain.is_empty() && wanted {
            secrets.push(secret(value.start, value.end));
        }
    }
    secrets
}

/// Matches that overlap become one that covers them all, of the kind that wins among them: an e-mail address inside a
/// password does not leave the rest of the password uncovered.
fn resolve(mut matches: Vec<Match>) -> Vec<Match> {
    matches.sort_by_key(|found| (found.start, found.kind));
    let mut merged: Vec<Match> = Vec::new();
    for candidate in matches {
        match merged.last_mut() {
            Some(last) if candidate.start < last.end => {
                if candidate.kind < last.kind {
                    last.kind = candidate.kind;
                    last.label = candidate.label;
                }
                last.end = last.end.max(candidate.end);
            }
            _ => merged.push(candidate),
        }
    }
    merged
}

/// The line's text, its words a space apart, and where each lies in it.
fn spans_of(line: &Line) -> (String, Vec<Span<'_>>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    for word in &line.words {
        if word.text.trim_matches(js::is_space).is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        let start = text.len();
        text.push_str(&word.text);
        spans.push(Span {
            word,
            start,
            end: text.len(),
        });
    }
    (text, spans)
}

/// The box of a match: a word it covers in part counts for the share of its characters.
fn rect_of(found: &Match, text: &str, spans: &[Span]) -> Option<Rect> {
    let mut all: Option<Rect> = None;
    for span in spans {
        if span.end <= found.start || span.start >= found.end {
            continue;
        }
        let characters = |to: usize| text[span.start..to].chars().count() as f64;
        let length = characters(span.end).max(1.0);
        let from = characters(found.start.max(span.start));
        let to = characters(found.end.min(span.end));
        let bbox = span.word.bbox;
        let part = if from == 0.0 && to == length {
            bbox
        } else {
            Rect {
                x: bbox.x + bbox.width * from / length,
                y: bbox.y,
                width: bbox.width * (to - from) / length,
                height: bbox.height,
            }
        };
        all = Some(match all {
            None => part,
            Some(all) => {
                let (x, y) = (all.x.min(part.x), all.y.min(part.y));
                Rect {
                    x,
                    y,
                    width: (all.x + all.width).max(part.x + part.width) - x,
                    height: (all.y + all.height).max(part.y + part.height) - y,
                }
            }
        });
    }
    all
}

/// `[x, y, width, height]`, padded and kept inside the picture, rounded as JavaScript's `Math.round` does.
fn pad(rect: Rect, size: Option<(u32, u32)>, padding: f64) -> [i64; 4] {
    let (width, height) = size.map_or((f64::INFINITY, f64::INFINITY), |(width, height)| {
        (f64::from(width), f64::from(height))
    });
    let left = (rect.x - padding).max(0.0);
    let top = (rect.y - padding).max(0.0);
    let right = (rect.x + rect.width + padding).min(width);
    let bottom = (rect.y + rect.height + padding).min(height);
    let round = |value: f64| (value + 0.5).floor() as i64;
    [
        round(left),
        round(top),
        round(right - left).max(1),
        round(bottom - top).max(1),
    ]
}
