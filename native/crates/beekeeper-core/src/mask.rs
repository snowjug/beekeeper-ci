//! Passwords, card numbers, keys and ID numbers in a text, replaced by a label that says what they were
//! (`src/main/guardian/mask.ts`, held to it by generated cases). A value that is missed goes to a model.
//!
//! The patterns here have no lookarounds or backreferences, so that they read any text to its end in time that grows
//! with it: the boundaries and the values of the TypeScript's patterns are read by hand. Its `/i` without `u` folds
//! ASCII letters only, so those patterns read the text with them in small, whose places are those of the text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::commands::web::js;
use crate::text::{is_js_space, js_trim, strip_hidden};

/// Statics of patterns. They have no `\b`, `\w` or `\d` for `js::Regex` to translate, and no search of fancy-regex
/// gives up on them. `js::find_from` would read the whole text again at each search, in time that grows with the square
/// of a long text.
macro_rules! patterns {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());)*
    };
}

const NEVER_GIVES_UP: &str = "a pattern without lookarounds reads any text";

/// The first match at or after byte `from`, as (start, end).
fn find_from(pattern: &Regex, text: &str, from: usize) -> Option<(usize, usize)> {
    let found = pattern.find_from_pos(text, from).expect(NEVER_GIVES_UP);
    found.map(|found| (found.start(), found.end()))
}

/// A text with its values hidden.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hidden {
    /// The text with each value that was found replaced by a label.
    pub text: String,
    /// How many values were hidden.
    pub count: usize,
    /// How many of each kind: "card", "password", "key", "account" and "id".
    pub hidden: BTreeMap<&'static str, usize>,
}

#[derive(Clone, Copy)]
enum Kind {
    Card,
    Password,
    Key,
    Account,
    Id,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Card,
        Self::Password,
        Self::Key,
        Self::Account,
        Self::Id,
    ];

    /// The name that the kind is counted under, the label that takes the place of a value, and how one is said.
    const fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Card => ("card", "[card number hidden]", "card number"),
            Self::Password => ("password", "[password hidden]", "password"),
            Self::Key => ("key", "[key hidden]", "key"),
            Self::Account => ("account", "[account number hidden]", "account number"),
            Self::Id => ("id", "[ID number hidden]", "ID number"),
        }
    }

    const fn label(self) -> &'static str {
        self.words().1
    }
}

/// What has been hidden so far.
#[derive(Default)]
struct Tally {
    /// A value that spans lines keeps its line breaks, so that what follows stays on the line that it was on.
    keep_lines: bool,
    count: usize,
    hidden: BTreeMap<&'static str, usize>,
}

impl Tally {
    /// Counts a value that was found, and gives the label that takes its place.
    fn hide(&mut self, kind: Kind) -> &'static str {
        let (name, label, _) = kind.words();
        *self.hidden.entry(name).or_default() += 1;
        self.count += 1;
        label
    }
}

/// Each replaces one sort of value, in this order.
const PASSES: [fn(&str, &mut Tally) -> String; 13] = [
    hide_private_keys,
    hide_key_tails,
    hide_known_keys,
    hide_authorization,
    hide_bearer,
    hide_address_passwords,
    hide_after_names,
    hide_after_phrase_names,
    hide_after_json_names,
    hide_said_passwords,
    hide_cards,
    hide_accounts,
    hide_ids,
];

/// The text with its passwords, card numbers, keys and ID numbers replaced by labels.
pub fn hide_sensitive(text: &str) -> Hidden {
    hide(text, false)
}

/// The same, with as many lines as the text has (`keepLines`).
pub fn hide_sensitive_keeping_lines(text: &str) -> Hidden {
    hide(text, true)
}

fn hide(text: &str, keep_lines: bool) -> Hidden {
    let mut tally = Tally {
        keep_lines,
        ..Tally::default()
    };
    let text = PASSES
        .iter()
        .fold(text.to_string(), |now, pass| pass(&now, &mut tally));
    Hidden {
        text,
        count: tally.count,
        hidden: tally.hidden,
    }
}

/// Whether a text holds a label that stands for a value that was hidden.
pub fn has_hidden_label(text: &str) -> bool {
    Kind::ALL.iter().any(|kind| text.contains(kind.label()))
}

/// The text with each match replaced. `head` finds in `seen` where a match may begin; `read` gives where the match that
/// begins there ends and what takes its place (None: it stays), or None when no match begins there.
fn rewrite(
    text: &str,
    head: &Regex,
    seen: &str,
    mut read: impl FnMut(usize, usize) -> Option<(usize, Option<String>)>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut from) = (0, 0);
    while let Some((start, head_end)) = find_from(head, seen, from) {
        let Some((end, made)) = read(start, head_end) else {
            from = js::after(seen, start);
            continue;
        };
        if let Some(made) = made {
            out.push_str(&text[kept..start]);
            out.push_str(&made);
            kept = end;
        }
        from = end;
    }
    out.push_str(&text[kept..]);
    out
}

/// `\b` of JavaScript without the `u` flag: between an ASCII letter, digit or "_" and anything else.
fn at_word_edge(text: &str, at: usize) -> bool {
    let word = |byte: Option<&u8>| byte.is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_');
    let bytes = text.as_bytes();
    word(bytes[..at].last()) != word(bytes.get(at))
}

/// `\s` of JavaScript, as the members of a class.
macro_rules! spaces {
    () => {
        "\t\n\u{b}\u{c}\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}"
    };
}

/// The spaces that may stand between a name and its value on one line (`BLANK`).
macro_rules! blank {
    () => {
        "[ \t\u{a0}\u{1680}\u{2000}-\u{200a}\u{202f}\u{205f}\u{3000}]"
    };
}

fn is_blank(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

// Private keys.

/// The most of the body of a private key that is looked at for its last line, in units of UTF-16.
const MAX_KEY_CHARS: usize = 8_000;

patterns! {
    KEY_BEGINS = r"-----BEGIN [A-Z0-9 ]{0,30}PRIVATE KEY(?: BLOCK)?-----";
    KEY_END = r"-----END [A-Z0-9 ]{0,30}PRIVATE KEY(?: BLOCK)?-----";
    // The lines such as "Proc-Type: 4,ENCRYPTED" that may stand before the body.
    KEY_HEADERS = concat!("^(?:[", spaces!(), r"]*[A-Za-z][A-Za-z0-9-]*:[^\n]*)*");
}

/// From the first line of a key to its own last line, or, where that is missing, to the end of what reads as its body.
fn hide_private_keys(text: &str, tally: &mut Tally) -> String {
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for found in KEY_BEGINS.find_iter(text) {
        let found = found.expect(NEVER_GIVES_UP);
        let (start, from) = (found.start(), found.end());
        if start < kept {
            continue;
        }
        let footer = text[start..from].replacen("BEGIN", "END", 1);
        // A unit of UTF-16 takes three bytes at the most.
        let window = text.floor_char_boundary(from + 3 * MAX_KEY_CHARS + footer.len());
        let last = text[from..window]
            .find(&footer)
            .filter(|&at| text[from..from + at].encode_utf16().count() < MAX_KEY_CHARS);
        let stop = match last {
            Some(at) => from + at + footer.len(),
            None => {
                let body = body_end(text, from);
                let blanks = text[body..].chars().take(100);
                let blanks = blanks.take_while(|&c| is_js_space(c));
                let after = body + blanks.map(char::len_utf8).sum::<usize>();
                if text[after..].starts_with(&footer) {
                    after + footer.len()
                } else {
                    body
                }
            }
        };
        out.push_str(&text[kept..start]);
        out.push_str(tally.hide(Kind::Key));
        if tally.keep_lines {
            out.extend(text[start..stop].chars().filter(|&c| c == '\n'));
        }
        kept = stop;
    }
    out.push_str(&text[kept..]);
    out
}

/// Where the body of a private key that begins at `from` ends: after the last sign of it that is not a space.
fn body_end(text: &str, from: usize) -> usize {
    let headers = from + find_from(&KEY_HEADERS, &text[from..], 0).map_or(0, |(_, end)| end);
    let body = &text[headers..];
    let after_body = body.trim_start_matches(|c: char| {
        c.is_ascii_alphanumeric() || "+/=".contains(c) || is_js_space(c)
    });
    let end = headers + body.len() - after_body.len();
    from + text[from..end].trim_end_matches(is_js_space).len()
}

/// The end of a key whose first line is not there: the lines before it that read as its body go with it.
fn hide_key_tails(text: &str, tally: &mut Tally) -> String {
    if find_from(&KEY_END, text, 0).is_none() {
        return text.to_string();
    }
    // A line of the body of a key, or an empty one.
    let is_body = |line: &str| {
        js_trim(line)
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
    };
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    // What stands before an end that was dealt with is not walked over again.
    let mut floor = 0;
    for at in 0..lines.len() {
        let Some((start, end)) = find_from(&KEY_END, &lines[at], 0) else {
            continue;
        };
        if !is_body(&lines[at][..start]) {
            continue;
        }
        let mut first = at;
        while first > floor && is_body(&lines[first - 1]) {
            first -= 1;
        }
        let rest = lines[at].split_off(end);
        lines[first..=at].iter_mut().for_each(String::clear);
        lines[first].push_str(tally.hide(Kind::Key));
        lines[at].push_str(&rest);
        floor = at + 1;
    }
    lines.join("\n")
}

// Keys that have a shape of their own.

patterns! {
    AWS_KEY = "(?:AKIA|ASIA|AGPA|AIDA|AROA|ANPA)[0-9A-Z]{16}";
    GITHUB_TOKEN = "gh[pousr]_[A-Za-z0-9]{36,}";
    GITHUB_PAT = "github_pat_[A-Za-z0-9_]{22,}";
    SLACK_TOKEN = "xox[baprs]-[A-Za-z0-9-]{10,}";
    PAYMENT_KEY = "[sr]k_(?:live|test)_[A-Za-z0-9]{16,}";
    SECRET_KEY = "sk-(?:proj-|live-)?[A-Za-z0-9_-]{20,}";
    GOOGLE_KEY = "AIza[0-9A-Za-z_-]{35}";
}

/// Each shape begins and ends at a `\b`: where the longest run does not end at one, the key ends at the last one in it
/// that leaves it long enough.
fn hide_known_keys(text: &str, tally: &mut Tally) -> String {
    let shapes: [(&Regex, usize); 7] = [
        (&AWS_KEY, 20),
        (&GITHUB_TOKEN, 40),
        (&GITHUB_PAT, 33),
        (&SLACK_TOKEN, 15),
        (&PAYMENT_KEY, 24),
        (&SECRET_KEY, 23),
        (&GOOGLE_KEY, 39),
    ];
    let mut now = text.to_string();
    for (shape, shortest) in shapes {
        now = rewrite(&now, shape, &now, |start, end| {
            if !at_word_edge(&now, start) {
                return None;
            }
            let mut ends = (start + shortest..=end).rev();
            let end = ends.find(|&end| at_word_edge(&now, end))?;
            Some((end, Some(tally.hide(Kind::Key).to_string())))
        });
    }
    hide_web_tokens(&now, tally)
}

/// JSON Web Tokens. Only the first "eyJ" that begins a word in a run of the letters of base64url begins one (the
/// lookbehind of the pattern), so each run is read once.
fn hide_web_tokens(text: &str, tally: &mut Tally) -> String {
    // Where the run of those letters that goes on from `at` ends.
    let run = |at: usize| {
        let rest = text[at..]
            .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        text.len() - rest.len()
    };
    // One of the three parts, of 8 letters or more.
    let part = |from: usize| Some(run(from)).filter(|&end| end - from >= 8);
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut done) = (0, 0);
    for (start, _) in text.match_indices("eyJ") {
        if start < done || !at_word_edge(text, start) {
            continue;
        }
        done = run(start);
        let Some(end) = part(start + 3)
            .and_then(|end| text[end..].starts_with(".eyJ").then_some(end + 4))
            .and_then(part)
            .and_then(|end| text[end..].starts_with('.').then_some(end + 1))
            .and_then(part)
        else {
            continue;
        };
        out.push_str(&text[kept..start]);
        out.push_str(tally.hide(Kind::Key));
        (kept, done) = (end, end);
    }
    out.push_str(&text[kept..]);
    out
}

// Headers and addresses.

/// The kinds of credential that a header of authorization names before the credential.
const SCHEMES: [&str; 5] = ["bearer", "basic", "token", "digest", "negotiate"];

patterns! {
    AUTH_HEADER = concat!("(?:proxy-authorization|authorization)[\"']?", blank!(), "*[:=]", blank!(), "*");
    BEARER = concat!("(?:bearer|basic)[", spaces!(), "]+[a-z0-9._~+/=-]{20,}");
    ADDRESS_PASSWORD = concat!("[a-z][a-z0-9+.-]{1,20}://[^", spaces!(), "/:@]+:[^", spaces!(), "/@]+@");
}

/// A header of authorization, whatever its credential, which may be in quotes and may hold a label.
fn hide_authorization(text: &str, tally: &mut Tally) -> String {
    let lower = text.to_ascii_lowercase();
    let takes = |c: char| !(is_js_space(c) || "\"',;<>".contains(c));
    rewrite(text, &AUTH_HEADER, &lower, |start, head_end| {
        if !at_word_edge(text, start) {
            return None;
        }
        let quoted = head_end + usize::from(text[head_end..].starts_with(['"', '\'']));
        // The kind of credential, where one is named before it, and where the credential begins and ends.
        let named = SCHEMES.iter().find_map(|scheme| {
            lower[quoted..].strip_prefix(scheme)?;
            let after = quoted + scheme.len();
            let value = text.len() - text[after..].trim_start_matches(is_blank).len();
            let end = value_end(text, value, takes);
            (value > after && end > value).then_some((Some(&text[quoted..after]), value, end))
        });
        let (scheme, value, end) =
            named.unwrap_or_else(|| (None, quoted, value_end(text, quoted, takes)));
        if end == value {
            return None;
        }
        let credential = &text[value..end];
        // A kind of credential on its own is a word and not a credential.
        let word = scheme.is_none()
            && SCHEMES
                .iter()
                .any(|scheme| credential.eq_ignore_ascii_case(scheme));
        if word || is_a_label(credential) {
            return Some((end, None));
        }
        let scheme = scheme.map_or_else(String::new, |scheme| format!("{scheme} "));
        let label = tally.hide(Kind::Key);
        Some((
            end,
            Some(format!("{}{scheme}{label}", &text[start..quoted])),
        ))
    })
}

fn hide_bearer(text: &str, tally: &mut Tally) -> String {
    let lower = text.to_ascii_lowercase();
    rewrite(text, &BEARER, &lower, |start, end| {
        if !at_word_edge(text, start) {
            return None;
        }
        // The credential is what follows the last space.
        let value = start + text[start..end].trim_end_matches(|c| !is_js_space(c)).len();
        let label = tally.hide(Kind::Key);
        Some((end, Some(format!("{}{label}", &text[start..value]))))
    })
}

/// A password in an address: "postgres://user:secret@host".
fn hide_address_passwords(text: &str, tally: &mut Tally) -> String {
    let lower = text.to_ascii_lowercase();
    rewrite(text, &ADDRESS_PASSWORD, &lower, |start, end| {
        if !at_word_edge(text, start) {
            return None;
        }
        let user = start + text[start..end].find("://")? + 3;
        let colon = user + text[user..end].find(':')?;
        let label = tally.hide(Kind::Password);
        Some((end, Some(format!("{}{label}@", &text[start..=colon]))))
    })
}

// Values after a name.

macro_rules! password_name {
    () => {
        "password|passwd|pwd|passphrase|passcode|pin(?: code)?|otp|one[- ]time (?:code|password)|cvv2?|cvc2?|security code"
    };
}
macro_rules! key_name {
    () => {
        "(?:api|secret|access|auth|private|client|license|licence|product)[ _-]?(?:key|secret|token)|recovery (?:key|code)|secret|token"
    };
}
/// What is made of several words, which are one value: the words of a recovery phrase.
macro_rules! phrase_name {
    () => {
        "recovery phrase|seed phrase|secret phrase|backup phrase|wallet phrase|mnemonic(?: phrase)?"
    };
}
/// A colon or an equals sign between a name and its value.
macro_rules! sign {
    () => {
        concat!("[\"']?", blank!(), "*[:=]", blank!(), "*")
    };
}

patterns! {
    AFTER_A_NAME = concat!("(", password_name!(), "|", key_name!(), ")", sign!());
    AFTER_A_PHRASE_NAME = concat!("(", phrase_name!(), ")", sign!());
    AFTER_A_JSON_NAME = concat!(
        "(", password_name!(), "|", key_name!(), "|", phrase_name!(), ")[\"'][", spaces!(), "]*:[", spaces!(), "]*"
    );
    IS_A_PASSWORD = concat!("^(?:", password_name!(), ")$");
    SAID_PASSWORD = concat!("(?:", password_name!(), ")(?:", blank!(), "+is|'s)", blank!(), "+");
}

/// What stands where a value does, and is not one.
const NOT_A_VALUE: [&str; 20] = [
    "required",
    "optional",
    "incorrect",
    "invalid",
    "hidden",
    "redacted",
    "removed",
    "filtered",
    "empty",
    "none",
    "null",
    "undefined",
    "saved",
    "masked",
    "protected",
    "expired",
    "weak",
    "strong",
    "missing",
    "unknown",
];

/// Whether the value is one of those words, bare or in brackets ("[REDACTED]").
fn is_not_a_value(value: &str) -> bool {
    let inner = value
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .filter(|inner| !inner.contains(|c| c == ']' || is_js_space(c)))
        .unwrap_or(value);
    NOT_A_VALUE.contains(&inner.to_lowercase().as_str())
}

/// Whether the value is a label and nothing else.
fn is_a_label(value: &str) -> bool {
    Kind::ALL.iter().any(|kind| js_trim(value) == kind.label())
}

/// Where a value ends that takes every sign that `takes` allows, and a label that was put in it as one (`LABEL_UNIT`).
fn value_end(text: &str, from: usize, takes: impl Fn(char) -> bool) -> usize {
    let mut at = from;
    loop {
        let label = Kind::ALL.iter().map(|kind| kind.label()).find(|label| {
            let here = text.as_bytes()[at..].get(..label.len());
            here.is_some_and(|here| here.eq_ignore_ascii_case(label.as_bytes()))
        });
        match (label, text[at..].chars().next()) {
            (Some(label), _) => at += label.len(),
            (None, Some(c)) if takes(c) => at += c.len_utf8(),
            _ => return at,
        }
    }
}

/// Whether the text begins with three units of UTF-16 that `takes` allows (`{3}`: a picture such as "😀" counts two).
fn has_three_units(text: &str, takes: impl Fn(char) -> bool) -> bool {
    let mut units = 0;
    text.chars().take_while(|&c| takes(c)).any(|c| {
        units += c.len_utf16();
        units >= 3
    })
}

/// Where the value after a name is, and the quote that closes it.
struct Value {
    at: usize,
    end: usize,
    closer: &'static str,
}

/// A value in quotes at `at`, which runs to the closing quote, or to the end of the line when there is none.
fn in_quotes(text: &str, at: usize) -> Option<Value> {
    let (quote, closer) = match text.as_bytes().get(at)? {
        b'"' => ('"', "\""),
        b'\'' => ('\'', "'"),
        _ => return None,
    };
    let at = at + 1;
    let end = quoted_end(text, at, quote);
    let closer = if text[end..].starts_with(quote) {
        closer
    } else {
        ""
    };
    (end > at).then_some(Value { at, end, closer })
}

/// Where what stands in quotes ends: signs, and signs that a backslash escapes, never a newline (`IN_QUOTES`).
fn quoted_end(text: &str, from: usize, quote: char) -> usize {
    let mut signs = text[from..].char_indices();
    while let Some((at, c)) = signs.next() {
        let ends = match c {
            '\\' => signs.next().is_none_or(|(_, escaped)| escaped == '\n'),
            _ => c == quote || c == '\n',
        };
        if ends {
            return from + at;
        }
    }
    text.len()
}

/// The next sign that ends a stretch, kept until a place past it is asked about, so that a long stretch with many
/// beginnings in it is read once.
#[derive(Default)]
struct NextSign(Option<(usize, usize)>);

impl NextSign {
    /// Where the first sign at or after `from` that `ends` takes is, or the end of the text.
    fn find(&mut self, text: &str, from: usize, ends: impl Fn(char) -> bool) -> usize {
        if let Some((asked, found)) = self.0
            && asked <= from
            && from <= found
        {
            return found;
        }
        let found = text[from..].find(ends).map_or(text.len(), |at| from + at);
        self.0 = Some((from, found));
        found
    }
}

/// Whether a name may start at `at`: not inside a word, though inside a longer name ("DB_PASSWORD") and at a hump of
/// one in camel case ("dbPassword").
fn starts_a_name(text: &str, at: usize) -> bool {
    match text.as_bytes()[..at].last() {
        Some(before) if before.is_ascii_alphanumeric() => {
            (before.is_ascii_lowercase() || before.is_ascii_digit())
                && text.as_bytes()[at].is_ascii_uppercase()
        }
        _ => true,
    }
}

/// The values that stand after the names that `head` finds, each hidden to its end, its quotes kept. `value` reads the
/// one that begins where the sign after a name ends.
fn hide_after_names_of(
    text: &str,
    head: &Regex,
    mut value: impl FnMut(usize) -> Option<Value>,
    tally: &mut Tally,
) -> String {
    let lower = text.to_ascii_lowercase();
    rewrite(text, head, &lower, |start, head_end| {
        let Value { at, end, closer } = value(head_end)?;
        let name = head
            .captures(&lower[start..head_end])
            .expect(NEVER_GIVES_UP)?;
        let name = name.get(1)?.as_str();
        let value = &text[at..end];
        let after = end + closer.len();
        if !starts_a_name(text, start)
            || !value.bytes().any(|b| b.is_ascii_alphanumeric())
            || is_a_label(value)
            || is_not_a_value(value)
        {
            return Some((after, None));
        }
        let kind = if IS_A_PASSWORD.is_match(name).expect(NEVER_GIVES_UP) {
            Kind::Password
        } else {
            Kind::Key
        };
        let label = tally.hide(kind);
        Some((after, Some(format!("{}{label}{closer}", &text[start..at]))))
    })
}

fn hide_after_names(text: &str, tally: &mut Tally) -> String {
    // A value that is not in quotes stops at a space, a quote, a sign of punctuation or the end of a tag.
    let takes = |c: char| !(is_js_space(c) || "\"',;)}]<>".contains(c));
    let mut brackets = NextSign::default();
    let value = |at| {
        in_quotes(text, at).or_else(|| {
            // A bracket that opens the value is a part of it: "[demo]x".
            let bracket = text[at..]
                .starts_with('[')
                .then(|| brackets.find(text, at + 1, |c| c == ']' || is_js_space(c)))
                .filter(|&close| text[close..].starts_with(']'))
                .map(|close| close + 1);
            let begins = has_three_units(&text[at..], takes)
                || bracket.is_some_and(|end| text[end..].starts_with(takes));
            begins.then(|| Value {
                at,
                end: value_end(text, bracket.unwrap_or(at), takes),
                closer: "",
            })
        })
    };
    hide_after_names_of(text, &AFTER_A_NAME, value, tally)
}

fn hide_after_phrase_names(text: &str, tally: &mut Tally) -> String {
    let mut line_ends = NextSign::default();
    let value = |head_end| {
        in_quotes(text, head_end).or_else(|| {
            // The words of a phrase go to the end of the line or of the tag, three units of them at least: with fewer
            // left there, the spaces before them are a part of the value.
            let end = line_ends.find(text, head_end, |c| c == '\n' || c == '<');
            let words = text[head_end..end].chars().take(3);
            let mut units: usize = words.map(char::len_utf16).sum();
            let mut at = head_end;
            for blank in text[..head_end].chars().rev() {
                if units >= 3 || !is_blank(blank) {
                    break;
                }
                at -= blank.len_utf8();
                units += 1;
            }
            (units >= 3).then_some(Value {
                at,
                end,
                closer: "",
            })
        })
    };
    hide_after_names_of(text, &AFTER_A_PHRASE_NAME, value, tally)
}

/// A name and its value as JSON has them, which may stand on two lines: both are in quotes.
fn hide_after_json_names(text: &str, tally: &mut Tally) -> String {
    let value = |at| in_quotes(text, at).filter(|value| !value.closer.is_empty());
    hide_after_names_of(text, &AFTER_A_JSON_NAME, value, tally)
}

/// "the password is hunter2": a value that holds a digit, so that "the password is incorrect" is left as it is.
fn hide_said_passwords(text: &str, tally: &mut Tally) -> String {
    let lower = text.to_ascii_lowercase();
    let takes = |c: char| !(is_js_space(c) || "\"',;<>\u{201c}".contains(c));
    let mut curly = NextSign::default();
    rewrite(text, &SAID_PASSWORD, &lower, |start, head_end| {
        if !at_word_edge(text, start) {
            return None;
        }
        let value = match text[head_end..].chars().next()? {
            '"' => in_quotes(text, head_end).filter(|value| !value.closer.is_empty())?,
            '\u{201c}' => {
                let at = head_end + '\u{201c}'.len_utf8();
                let end = curly.find(text, at, |c| c == '\u{201d}' || c == '\n');
                let closer = "\u{201d}";
                (end > at && text[end..].starts_with(closer)).then_some(Value {
                    at,
                    end,
                    closer,
                })?
            }
            _ => has_three_units(&text[head_end..], takes).then(|| Value {
                at: head_end,
                end: value_end(text, head_end, takes),
                closer: "",
            })?,
        };
        let said = &text[value.at..value.end];
        let after = value.end + value.closer.len();
        if !said.bytes().any(|b| b.is_ascii_digit()) || is_a_label(said) {
            return Some((after, None));
        }
        // The marks that end a sentence stay.
        let tail = if value.closer.is_empty() {
            &said[said.trim_end_matches(['.', '!', '?', ')']).len()..]
        } else {
            value.closer
        };
        let label = tally.hide(Kind::Password);
        Some((
            after,
            Some(format!("{}{label}{tail}", &text[start..value.at])),
        ))
    })
}

// Numbers of cards, accounts and people.

/// `(?!\d|[.,]\d)`: no digit goes on from here, nor a point or a comma with one.
fn ends_a_number(bytes: &[u8], at: usize) -> bool {
    !matches!(
        bytes[at..],
        [b'0'..=b'9', ..] | [b'.' | b',', b'0'..=b'9', ..]
    )
}

/// Where a number written in `groups` of digits at `at` ends: one sign between all of them, or none, and up to three
/// digits more where it has a tail.
fn grouped_end(text: &str, at: usize, groups: &[usize], tail: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let digits = |at: usize, size: usize| {
        let group = bytes.get(at..at + size)?;
        group.iter().all(u8::is_ascii_digit).then_some(at + size)
    };
    let mut end = digits(at, groups[0])?;
    let sign = text[end..]
        .chars()
        .next()
        .filter(|c| matches!(c, ' ' | '-' | '\u{a0}' | '\u{202f}'));
    let after_sign = |at: usize| match sign {
        Some(sign) => text[at..].starts_with(sign).then(|| at + sign.len_utf8()),
        None => Some(at),
    };
    for &size in &groups[1..] {
        end = digits(after_sign(end)?, size)?;
    }
    if tail {
        end = after_sign(end)?;
        let more = bytes[end..].iter().take_while(|b| b.is_ascii_digit());
        let more = more.take(4).count();
        if !(1..=3).contains(&more) {
            return None;
        }
        end += more;
    }
    ends_a_number(bytes, end).then_some(end)
}

/// Where the number of a card that is written at `at` ends, in each of the ways that one is written (`CARD_SHAPES`).
fn card_ends(text: &str, at: usize) -> [Option<usize>; 5] {
    let begins = |starts: &[&str]| starts.iter().any(|start| text[at..].starts_with(start));
    let bytes = text.as_bytes();
    let run = bytes[at..].iter().take_while(|b| b.is_ascii_digit());
    let run = run.take(20).count();
    let amex = begins(&["34", "37"]);
    let diners = begins(&["30", "36", "38", "39"]);
    [
        grouped_end(text, at, &[4, 4, 4, 4], true),
        grouped_end(text, at, &[4, 4, 4, 4], false),
        grouped_end(text, at, &[4, 6, 5], false).filter(|_| amex),
        grouped_end(text, at, &[4, 6, 4], false).filter(|_| diners),
        Some(at + run).filter(|&end| (13..=19).contains(&run) && ends_a_number(bytes, end)),
    ]
}

/// Whether the digits of what is written begin as a card's do (`CARD_START`) and pass the check of the digits (Luhn).
fn is_a_card(written: &str) -> bool {
    let digits = written.bytes().filter(u8::is_ascii_digit);
    let digits: Vec<u8> = digits.map(|b| b - b'0').collect();
    let begins = matches!(
        digits[..],
        [4, ..]
            | [5, 0..=8, ..]
            | [2, 2..=7, ..]
            | [3, _, ..]
            | [6, 0, 1, 1, ..]
            | [6, 4, 4..=9, ..]
            | [6, 2 | 5 | 7, ..]
    );
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(place, &digit)| {
            let value = u32::from(digit) * if place % 2 == 1 { 2 } else { 1 };
            if value > 9 { value - 9 } else { value }
        })
        .sum();
    begins && sum.is_multiple_of(10)
}

/// The numbers of cards: the longest where one begins inside another.
fn hide_cards(text: &str, tally: &mut Tally) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for at in 0..bytes.len() {
        // A number is not read from the middle of its digits.
        if at < kept
            || !bytes[at].is_ascii_digit()
            || bytes[..at].last().is_some_and(u8::is_ascii_digit)
        {
            continue;
        }
        let ends = card_ends(text, at).into_iter().flatten();
        if let Some(end) = ends.filter(|&end| is_a_card(&text[at..end])).max() {
            out.push_str(&text[kept..at]);
            out.push_str(tally.hide(Kind::Card));
            kept = end;
        }
    }
    out.push_str(&text[kept..]);
    out
}

patterns! {
    // Groups of four after the first four, and what is left; what follows an IBAN is cut off by its country's length.
    IBAN_CANDIDATE = "[A-Z]{2}[0-9]{2}(?:[ \u{a0}]?[A-Z0-9]{4}){2,8}(?:[ \u{a0}]?[A-Z0-9]{1,3})?";
}

/// How long an IBAN is, by the country that its first two letters name.
fn iban_length(country: &str) -> Option<usize> {
    Some(match country {
        "NO" => 15,
        "BE" => 16,
        "DK" | "FI" | "FO" | "GL" | "NL" => 18,
        "MK" | "SI" => 19,
        "AT" | "BA" | "EE" | "KZ" | "LT" | "LU" | "XK" => 20,
        "CH" | "HR" | "LI" | "LV" => 21,
        "BG" | "BH" | "CR" | "DE" | "GB" | "GE" | "IE" | "ME" | "RS" | "VA" => 22,
        "AE" | "GI" | "IL" | "IQ" | "TL" => 23,
        "AD" | "CZ" | "ES" | "MD" | "PK" | "RO" | "SA" | "SE" | "SK" | "TN" | "VG" => 24,
        "PT" | "ST" => 25,
        "IS" | "TR" => 26,
        "FR" | "GR" | "IT" | "MC" | "MR" | "SM" => 27,
        "AL" | "AZ" | "BY" | "CY" | "DO" | "GT" | "HU" | "LB" | "PL" | "SV" => 28,
        "BR" | "EG" | "PS" | "QA" | "UA" => 29,
        "JO" | "KW" | "MU" => 30,
        "MT" | "SC" => 31,
        "LC" => 32,
        _ => return None,
    })
}

/// The check of the standard: the number, its letters written as 10 to 35, leaves 1 when divided by 97.
fn passes_iban(compact: &str) -> bool {
    let (head, rest) = compact.split_at(4);
    rest.chars().chain(head.chars()).try_fold(0, |left, c| {
        let value = c.to_digit(36)?;
        Some((left * if value > 9 { 100 } else { 10 } + value) % 97)
    }) == Some(1)
}

/// Where the IBAN that a candidate begins with ends in it (the spaces between its groups are not counted), when it is
/// as long as its country writes one, passes the check and is no part of a longer word.
fn iban_end(written: &str) -> Option<usize> {
    let signs = || {
        written
            .char_indices()
            .filter(|&(_, c)| c != ' ' && c != '\u{a0}')
    };
    let compact: String = signs().map(|(_, c)| c).collect();
    let length = iban_length(compact.get(..2)?)?;
    if !passes_iban(compact.get(..length)?) {
        return None;
    }
    let end = signs().nth(length - 1)?.0 + 1;
    (!written[end..].starts_with(|c: char| c.is_ascii_alphanumeric())).then_some(end)
}

fn hide_accounts(text: &str, tally: &mut Tally) -> String {
    rewrite(text, &IBAN_CANDIDATE, text, |start, end| {
        if !at_word_edge(text, start) {
            return None;
        }
        let made = iban_end(&text[start..end]).map(|length| {
            let label = tally.hide(Kind::Account);
            // What follows the IBAN in the candidate stays.
            format!("{label}{}", &text[start + length..end])
        });
        Some((end, made))
    })
}

/// Where the Social Security number that is written at `at` ends.
fn ssn_end(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at + 11;
    let number = bytes.get(at..end)?;
    let shaped = number.iter().enumerate().all(|(place, b)| match place {
        3 | 6 => *b == b'-',
        _ => b.is_ascii_digit(),
    });
    (shaped
        && !matches!(bytes[..at], [.., b'0'..=b'9' | b'-'])
        && !matches!(bytes[end..], [b'0'..=b'9' | b'-', ..])
        && !matches!(
            number,
            [b'0', b'0', b'0', ..] | [b'6', b'6', b'6', ..] | [b'9', ..]
        )
        && number[4..6] != *b"00"
        && number[7..] != *b"0000")
        .then_some(end)
}

/// Where the Aadhaar number that is written at `at` ends: twelve digits in groups of four, the first not 0 or 1.
fn aadhaar_end(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at + 14;
    let number = bytes.get(at..end)?;
    let shaped = number.iter().enumerate().all(|(place, b)| match place {
        0 => matches!(b, b'2'..=b'9'),
        4 | 9 => matches!(b, b' ' | b'-'),
        _ => b.is_ascii_digit(),
    });
    (shaped
        && !matches!(
            bytes[..at],
            [.., b'0'..=b'9' | b'-'] | [.., b'0'..=b'9', b' ']
        )
        && !matches!(
            bytes[end..],
            [b'0'..=b'9', ..] | [b' ' | b'-', b'0'..=b'9', ..]
        ))
    .then_some(end)
}

/// Each number that `read` finds replaced by the label of an ID.
fn hide_numbers(text: &str, read: fn(&[u8], usize) -> Option<usize>, tally: &mut Tally) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for at in 0..bytes.len() {
        if at >= kept
            && let Some(end) = read(bytes, at)
        {
            out.push_str(&text[kept..at]);
            out.push_str(tally.hide(Kind::Id));
            kept = end;
        }
    }
    out.push_str(&text[kept..]);
    out
}

fn hide_ids(text: &str, tally: &mut Tally) -> String {
    let text = hide_numbers(text, ssn_end, tally);
    hide_numbers(&text, aadhaar_end, tally)
}

// Texts of windows, pictures and files.

/// The most lines with words that a value is looked for over.
const MOST_LINES: usize = 8;
/// Fewer units of UTF-16 than this on a line: a window did not break it because it was full.
const FULL_LINE: usize = 12;

/// A text of a window or a picture, where a value may run over its lines or wide blanks: it is looked for in them
/// joined, and the text stays as it is where nothing is found.
pub fn hide_joined(text: &str) -> String {
    let joined = hide_sensitive(&js::single_spaces(&strip_hidden(text)));
    if joined.count == 0 {
        text.to_string()
    } else {
        joined.text
    }
}

/// The lines of each value that runs over lines (`linesOfSplitValues`).
pub fn lines_of_split_values(lines: &[&str]) -> BTreeSet<usize> {
    let joined = |parts: &[&str]| js_trim(&js::single_spaces(&parts.join(" "))).to_string();
    let mut seen = HashMap::<String, String>::new();
    let mut hidden = |run: &[&str]| {
        let text = seen.entry(joined(run));
        text.or_insert_with_key(|text| hide_sensitive(text).text)
            .clone()
    };
    let worded: Vec<usize> = (0..lines.len())
        .filter(|&at| !js_trim(lines[at]).is_empty())
        .collect();
    let mut found = BTreeSet::new();
    for (first, &start) in worded.iter().enumerate() {
        if hidden(&lines[start..=start]) != joined(&[&hide_sensitive(lines[start]).text]) {
            found.insert(start);
        }
        for end in first + 2..=worded.len().min(first + MOST_LINES) {
            let run: Vec<&str> = worded[first..end].iter().map(|&at| lines[at]).collect();
            let whole = hidden(&run);
            let mut cut_at = |at| {
                let (head, tail) = run.split_at(at);
                joined(&[&hidden(head), &hidden(tail)])
            };
            if whole != cut_at(1) && whole != cut_at(run.len() - 1) {
                found.extend(start..=worded[end - 1]);
            }
        }
    }
    found
}

/// The lines from `from` on with what is hidden from tasks hidden, as many lines as before; a value that runs over
/// lines has each of its lines hidden whole (`hideLines`).
pub fn hide_lines(lines: &[&str], from: usize) -> Vec<String> {
    let (mut start, mut words) = (from, 0);
    while start > 0 && words < MOST_LINES {
        let before = lines.get(start - 1);
        words += usize::from(before.is_some_and(|line| !js_trim(line).is_empty()));
        start -= 1;
    }
    let over = lines_of_split_values(lines.get(start..).unwrap_or_default());
    let whole = hide_sensitive_keeping_lines(&lines.join("\n")).text;
    whole
        .split('\n')
        .skip(from)
        .enumerate()
        .map(|(at, line)| {
            if over.contains(&(from - start + at)) {
                "[hidden]".to_string()
            } else {
                line.to_string()
            }
        })
        .collect()
}

/// The lines of each value that a window broke in the middle to wrap it (`linesOfWrappedValues`). `continues` says
/// whether the line at that place may be the rest of the one above it.
pub fn lines_of_wrapped_values(
    lines: &[&str],
    continues: impl Fn(usize) -> bool,
) -> BTreeSet<usize> {
    let mut seen = HashMap::<String, Hidden>::new();
    let mut hidden = |text: &str| {
        let told = seen.entry(text.to_string());
        told.or_insert_with(|| hide_sensitive(text)).clone()
    };
    let mut found = BTreeSet::new();
    for first in 0..lines.len() {
        let mut glued = js_trim(lines[first]).to_string();
        for end in first + 1..lines.len().min(first + MOST_LINES) {
            let next = js_trim(lines[end]);
            if js_trim(lines[end - 1]).encode_utf16().count() < FULL_LINE
                || next.is_empty()
                || !continues(end)
            {
                break;
            }
            let above = hidden(&glued);
            glued.push_str(next);
            let whole = hidden(&glued);
            let taken_in =
                !next.contains(is_js_space) && above.count > 0 && whole.text == above.text;
            // The run from the line below is looked at on its own when its turn comes.
            let below: String = lines[first + 1..=end].iter().map(|l| js_trim(l)).collect();
            let rest = hidden(&below);
            let more_together = whole.count > above.count + hidden(next).count
                && whole.count > hidden(js_trim(lines[first])).count + rest.count;
            if taken_in || more_together {
                found.extend(first..=end);
            }
        }
    }
    found
}

/// The words read on a picture with what is hidden from tasks hidden: as `hide_joined`, and each line of a value that
/// the window wrapped is hidden whole.
pub fn hide_picture(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let wrapped = lines_of_wrapped_values(&lines, |_| true);
    if wrapped.is_empty() {
        return hide_joined(text);
    }
    // What is found in the text as it was stays hidden: without its first lines, the rest of a key that the screen cut
    // off is no longer told for one.
    let told = hide_sensitive_keeping_lines(text).text;
    let covered: Vec<&str> = told
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            if wrapped.contains(&at) {
                "[hidden]"
            } else {
                line
            }
        })
        .collect();
    hide_joined(&covered.join("\n"))
}

/// What was hidden, for the audit log: how many of what, and nothing of the values.
pub fn describe_hidden(hidden: &BTreeMap<&'static str, usize>) -> String {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut count = 0;
    let mut parts = Vec::new();
    for kind in Kind::ALL {
        let (name, _, said) = kind.words();
        let n = hidden.get(name).copied().unwrap_or(0);
        if n > 0 {
            count += n;
            parts.push(format!("{n} {said}{}", plural(n)));
        }
    }
    if count == 0 {
        return "nothing hidden".to_string();
    }
    format!(
        "{count} value{} hidden ({})",
        plural(count),
        parts.join(", ")
    )
}
