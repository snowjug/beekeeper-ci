//! Words into concept tokens (`pipeline.ts`): looked up in the lexicon, number words into numbers, "सात बजे" into a
//! clock time and "5 मिनट" into a duration. The command rules work on these.

use super::lexicon::{Concept, lookup_loanword, lookup_phrase, lookup_word};
use super::numbers::{Kind, NumberInfo, digits_info, lookup_number_word, read_number};
use super::script::{RawKind, RawToken, clean_script, tokenize};
use crate::commands::words::js_string;

#[derive(Debug, Clone)]
pub struct Tok {
    /// Concept symbol (TIMER, OPEN, ...), a class (NUM, DUR, CLK, APP, CITY, UNIT, ...) or W for a free word.
    pub sym: &'static str,
    /// The words as spoken (merged tokens join theirs).
    pub text: String,
    pub kind: RawKind,
    /// English value: unit, app, city, weekday, duration ("1 hour 30 minutes"), number text.
    pub payload: Option<String>,
    pub value: Option<f64>,
    pub num: Option<NumberInfo>,
    /// CLK: "today" or "tomorrow" when the time names a day.
    pub day: Option<&'static str>,
    /// CLK: the English time of day, "7:30 am".
    pub time: Option<String>,
}

impl Tok {
    fn new(sym: &'static str, text: String, kind: RawKind) -> Self {
        Tok {
            sym,
            text,
            kind,
            payload: None,
            value: None,
            num: None,
            day: None,
            time: None,
        }
    }

    fn concept(concept: Concept, text: String, kind: RawKind) -> Self {
        Tok {
            payload: concept.payload.map(str::to_string),
            ..Tok::new(concept.sym, text, kind)
        }
    }
}

fn operator(symbol: &str) -> &'static str {
    match symbol {
        "+" => "PLUS",
        "-" => "MINUS",
        "*" | "×" => "TIMES",
        "/" | "÷" => "DIV",
        "^" => "POWER",
        "=" => "EQUALS",
        "%" => "PERCENT",
        _ => "W",
    }
}

fn lex_one(raw: &RawToken) -> Tok {
    let token = |sym| Tok::new(sym, raw.orig.clone(), raw.kind);
    match raw.kind {
        RawKind::Url => {
            return Tok {
                payload: Some(raw.orig.clone()),
                ..token("DOMAIN")
            };
        }
        RawKind::Sym => return token(operator(&raw.text)),
        RawKind::Num if raw.text.contains(':') => {
            return Tok {
                payload: Some(raw.text.clone()),
                ..token("HHMM")
            };
        }
        RawKind::Num => {
            return match digits_info(&raw.text) {
                Some(info) => Tok {
                    value: Some(info.value),
                    num: Some(info),
                    payload: Some(raw.text.clone()),
                    ..token("NUM")
                },
                None => token("W"),
            };
        }
        RawKind::Dev | RawKind::Lat => {}
    }

    let devanagari = raw.kind == RawKind::Dev;
    let number = lookup_number_word(&raw.text, devanagari);
    let concept = lookup_word(&raw.text, devanagari);
    if let Some(number) = number {
        let sym = match concept {
            _ if !number.ambiguous => "NUMW",
            Some(concept) => concept.sym,
            None if number.value == 1.0 => "ONE",
            None => "W",
        };
        return Tok {
            value: Some(number.value),
            num: Some(number),
            ..token(sym)
        };
    }
    let concept = concept.or_else(|| devanagari.then(|| lookup_loanword(&[&raw.text])).flatten());
    match concept {
        Some(concept) => Tok::concept(concept, raw.orig.clone(), raw.kind),
        None => token("W"),
    }
}

/// Words -> tokens. A phrase of up to four words that the vocabulary knows ("कौन सा", "चैट जीपीटी") is one token.
fn lex(raw: &[RawToken]) -> Vec<Tok> {
    const MAX_PHRASE_WORDS: usize = 4;
    let is_word = |token: &RawToken| matches!(token.kind, RawKind::Dev | RawKind::Lat);
    let mut out = Vec::new();
    let mut index = 0;
    while index < raw.len() {
        let phrase = (2..=MAX_PHRASE_WORDS.min(raw.len() - index))
            .rev()
            .find_map(|size| {
                let slice = &raw[index..index + size];
                if !slice.iter().all(is_word) {
                    return None;
                }
                let words: Vec<&str> = slice.iter().map(|token| token.text.as_str()).collect();
                let concept = lookup_phrase(&words).or_else(|| {
                    slice
                        .iter()
                        .all(|token| token.kind == RawKind::Dev)
                        .then(|| lookup_loanword(&words))
                        .flatten()
                })?;
                Some((slice, concept))
            });
        match phrase {
            Some((slice, concept)) => {
                let text: Vec<&str> = slice.iter().map(|token| token.orig.as_str()).collect();
                out.push(Tok::concept(concept, text.join(" "), slice[0].kind));
                index += slice.len();
            }
            None => {
                out.push(lex_one(&raw[index]));
                index += 1;
            }
        }
    }
    out
}

// Numbers

const NUMBER_FOLLOWERS: &[&str] = &[
    "MIN", "HOUR", "SEC", "DAY", "DAYU", "WEEK", "BAJE", "PERCENT", "PLUS", "MINUS", "TIMES",
    "DIV", "POWER", "EQUALS", "UNIT",
];
const NUMBER_PRECEDERS: &[&str] = &["PLUS", "MINUS", "TIMES", "DIV", "POWER", "EQUALS", "NUM"];

/// "एक" and "दो" are numbers only next to a unit, a clock word or an operator ("दो मिनट", "दो बजे").
fn is_number_context(before: Option<&Tok>, previous: Option<&Tok>, next: Option<&Tok>) -> bool {
    if next.is_some_and(|next| NUMBER_FOLLOWERS.contains(&next.sym)) {
        return true;
    }
    let Some(previous) = previous.filter(|previous| NUMBER_PRECEDERS.contains(&previous.sym))
    else {
        return false;
    };
    // "20 को 4 से भाग दो": an operator word after a postposition is a verb, so "दो" is "give".
    let verbal = previous.sym != "NUM"
        && before.is_some_and(|before| ["FROM", "IN", "KO", "KA"].contains(&before.sym));
    !verbal
}

fn join_text(tokens: &[Tok]) -> String {
    let texts: Vec<&str> = tokens.iter().map(|token| token.text.as_str()).collect();
    texts.join(" ")
}

fn merge_numbers(tokens: Vec<Tok>) -> Vec<Tok> {
    let numbers: Vec<Option<NumberInfo>> = tokens.iter().map(|token| token.num).collect();
    let mut out: Vec<Tok> = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        let Some((value, end)) = read_number(&numbers, index) else {
            out.push(token.clone());
            index += 1;
            continue;
        };
        let lone = end - index == 1 && token.num.is_some_and(|number| number.ambiguous);
        let before = out.len().checked_sub(2).map(|at| &out[at]);
        if lone && !is_number_context(before, out.last(), tokens.get(end)) {
            out.push(token.clone());
            index += 1;
            continue;
        }
        out.push(Tok {
            value: Some(value),
            payload: Some(js_string(value)),
            num: Some(NumberInfo {
                kind: Kind::Digits,
                value,
                ambiguous: false,
                english: false,
            }),
            ..Tok::new("NUM", join_text(&tokens[index..end]), token.kind)
        });
        index = end;
    }
    out
}

// Clock times: "सुबह सात बजे", "कल शाम साढ़े पाँच बजे", "7:30", "रात 12 बजे"

const PARTS_OF_DAY: &[&str] = &["MORNING", "NOON", "EVENING", "NIGHT"];

/// The reading of an hour without am or pm that the part of the day implies ("शाम 6" is 6 pm).
fn meridiem_for(part: Option<&str>, hour: f64) -> Option<&'static str> {
    let part = part?;
    if hour < 1.0 || hour > 12.0 {
        return None;
    }
    match part {
        "MORNING" => Some("am"),
        "NOON" => Some(if hour == 12.0 || hour <= 9.0 {
            "pm"
        } else {
            "am"
        }),
        "EVENING" => Some("pm"),
        "NIGHT" => Some(if hour == 12.0 || hour <= 5.0 {
            "am"
        } else {
            "pm"
        }),
        _ => None,
    }
}

/// English clock text that the time reader understands: "7:30 am", "6 pm", "19:45", "noon".
pub fn english_time(hour: f64, minute: f64, part: Option<&str>, meridiem: Option<&str>) -> String {
    if hour == 12.0 && minute == 0.0 && part == Some("NOON") {
        return "noon".to_string();
    }
    if hour == 12.0 && minute == 0.0 && part == Some("NIGHT") {
        return "midnight".to_string();
    }
    let resolved = meridiem.or_else(|| meridiem_for(part, hour));
    let padded = match js_string(minute) {
        digits if digits.len() < 2 => format!("0{digits}"),
        digits => digits,
    };
    let minutes = if minute == 0.0 {
        String::new()
    } else {
        format!(":{padded}")
    };
    let hours = js_string(hour);
    match resolved {
        Some(meridiem) if (1.0..=12.0).contains(&hour) => format!("{hours}{minutes} {meridiem}"),
        _ if hour == 0.0 || hour >= 13.0 => format!("{hours}:{padded}"),
        _ => format!("{hours}{minutes}"),
    }
}

/// The hour and minute of an "HHMM" token's text.
pub fn hour_and_minute(text: &str) -> (f64, f64) {
    let mut parts = text.split(':').map(|part| part.parse().unwrap_or(f64::NAN));
    let hour = parts.next().unwrap_or(0.0);
    (hour, parts.next().unwrap_or(0.0))
}

/// A number of hours ("7.5") as hour and minute.
fn hours_as_time(value: f64) -> Option<(f64, f64)> {
    let hour = value.floor();
    let minute = ((value - hour) * 60.0).round();
    ((0.0..=24.0).contains(&hour) && (0.0..=59.0).contains(&minute)).then_some((hour, minute))
}

fn meridiem_of(token: &Tok) -> Option<&'static str> {
    match token.payload.as_deref() {
        Some("am") => Some("am"),
        Some("pm") => Some("pm"),
        _ => None,
    }
}

/// The clock time that starts at `start`, as one token, and the index after it.
fn read_clock(tokens: &[Tok], start: usize) -> Option<(Tok, usize)> {
    let sym = |index: usize| tokens.get(index).map_or("", |token| token.sym);
    let mut cursor = start;
    let mut part = None;
    let mut meridiem = None;

    let day = match sym(cursor) {
        "TODAY" => Some("today"),
        "TOMORROW" => Some("tomorrow"),
        _ => None,
    };
    if day.is_some() {
        cursor += 1;
    }
    if PARTS_OF_DAY.contains(&sym(cursor)) {
        part = Some(sym(cursor));
        cursor += 1;
        if sym(cursor) == "KO" {
            cursor += 1;
        }
    }

    let mut midnight = false;
    let value = |index: usize| tokens.get(index).and_then(|token| token.value);
    let time = match (sym(cursor), sym(cursor + 1)) {
        ("HHMM", next) => {
            let payload = tokens[cursor].payload.as_deref().unwrap_or("");
            let (hour, minute) = hour_and_minute(payload);
            cursor += 1;
            if next == "AMPM" {
                meridiem = meridiem_of(&tokens[cursor]);
                cursor += 1;
            } else if next == "BAJE" {
                cursor += 1;
            }
            (minute <= 59.0 && hour <= 24.0).then_some((hour, minute))
        }
        ("NUM", "BAJE") => {
            let mut time = hours_as_time(value(cursor).unwrap_or(-1.0));
            cursor += 2;
            if let Some((hour, _)) = time
                && sym(cursor) == "NUM"
                && sym(cursor + 1) == "MIN"
            {
                let minute = value(cursor).unwrap_or(-1.0);
                if minute.fract() == 0.0 && (0.0..=59.0).contains(&minute) {
                    time = Some((hour, minute));
                    cursor += 2;
                }
            }
            time
        }
        ("NUM", "AMPM") => {
            let time = hours_as_time(value(cursor).unwrap_or(-1.0));
            meridiem = meridiem_of(&tokens[cursor + 1]);
            cursor += 2;
            time
        }
        ("NUM", next) if part.is_some() && !NUMBER_FOLLOWERS.contains(&next) => {
            let time = hours_as_time(value(cursor).unwrap_or(-1.0));
            cursor += 1;
            time
        }
        ("MIDNIGHT", _) => {
            midnight = true;
            cursor += 1;
            Some((0.0, 0.0))
        }
        _ => None,
    };
    let (hour, minute) = time?;

    if part.is_none() && PARTS_OF_DAY.contains(&sym(cursor)) {
        part = Some(sym(cursor));
        cursor += 1;
        if sym(cursor) == "KO" {
            cursor += 1;
        }
    }
    let time = if midnight {
        "midnight".to_string()
    } else {
        english_time(hour, minute, part, meridiem)
    };
    let token = Tok {
        time: Some(time),
        day,
        ..Tok::new("CLK", join_text(&tokens[start..cursor]), RawKind::Dev)
    };
    Some((token, cursor))
}

fn merge_clocks(tokens: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        match read_clock(&tokens, index) {
            Some((token, end)) => {
                out.push(token);
                index = end;
            }
            None => {
                out.push(tokens[index].clone());
                index += 1;
            }
        }
    }
    out
}

// Durations: "5 मिनट", "डेढ़ घंटा", "एक घंटा बीस मिनट"

/// "<number> <unit>" at `index`, in English, and the index after it.
fn duration_part(tokens: &[Tok], index: usize) -> Option<(String, usize)> {
    let amount = tokens.get(index).filter(|token| token.sym == "NUM")?;
    let unit = match tokens.get(index + 1)?.sym {
        "SEC" => "second",
        "MIN" => "minute",
        "HOUR" => "hour",
        "DAY" | "DAYU" => "day",
        "WEEK" => "week",
        _ => return None,
    };
    let value = amount.value?;
    let plural = if value == 1.0 { "" } else { "s" };
    Some((format!("{} {unit}{plural}", js_string(value)), index + 2))
}

fn merge_durations(tokens: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let Some((first, mut end)) = duration_part(&tokens, index) else {
            out.push(tokens[index].clone());
            index += 1;
            continue;
        };
        let mut parts = vec![first];
        loop {
            let and = tokens.get(end).is_some_and(|token| token.sym == "AND");
            let Some((part, after)) = duration_part(&tokens, end + usize::from(and)) else {
                break;
            };
            parts.push(part);
            end = after;
        }
        out.push(Tok {
            payload: Some(parts.join(" ")),
            ..Tok::new("DUR", join_text(&tokens[index..end]), tokens[index].kind)
        });
        index = end;
    }
    out
}

/// "याद दिला..." is one verb, and "के लिए" is "लिए".
fn tidy(tokens: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let next = tokens.peek().map(|next| next.sym);
        match (token.sym, next) {
            ("YAAD", Some("DILA")) => {
                if let Some(dila) = tokens.next() {
                    let text = format!("{} {}", token.text, dila.text);
                    out.push(Tok::new("REMIND", text, token.kind));
                }
            }
            ("KA", Some("FOR")) => {}
            _ => out.push(token),
        }
    }
    out
}

/// Words -> concept tokens with numbers, clock times and durations merged.
pub fn tokens_of(text: &str) -> Vec<Tok> {
    let lexed = lex(&tokenize(&clean_script(text)));
    tidy(merge_durations(merge_clocks(merge_numbers(lexed))))
}
