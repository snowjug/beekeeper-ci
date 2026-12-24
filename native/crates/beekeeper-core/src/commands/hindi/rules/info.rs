//! Rules for the information commands: time, weather, battery, system info, maths, units and the dictionary
//! (`rules/info.ts`).

use super::super::pipeline::Tok;
use super::super::script::RawKind;
use super::super::utterance::{NOISE, Utterance};
use super::common::{PLACE_LINKS, accounted, find_place};
use crate::commands::web::js::{self, patterns};
use crate::commands::words::js_string;

fn said(command: &str) -> Option<String> {
    Some(command.to_string())
}

// Time and date: "समय क्या हुआ है", "आज की तारीख", "टोक्यो में कितने बजे हैं"

const TIME_ALLOWED: &[&str] = &[
    "TIME", "BAJE", "DATE", "DAY", "NOW", "WHAT", "HOWMUCH", "WHICH", "TELL", "TODAY", "KA", "IN",
    "I", "FOR", "HERE", "WENT",
];

pub fn time(u: &Utterance) -> Option<String> {
    if !u.has(&["TIME", "BAJE", "DATE", "DAY"]) || u.has(&["NO", "PAST"]) {
        return None;
    }
    let place = find_place(u, PLACE_LINKS);
    let used = place.as_ref().map_or(&[][..], |place| &place.indices);
    if !accounted(u, TIME_ALLOWED, used) {
        return None;
    }
    let at = place.map_or_else(String::new, |place| format!(" in {}", place.name));
    if u.has(&["DATE"]) {
        return Some(format!("what's the date{at}"));
    }
    if u.has(&["DAY"]) && !u.has(&["TIME", "BAJE"]) {
        return Some(format!("what day is it{at}"));
    }
    Some(format!("what time is it{at}"))
}

// Weather: "मुंबई में मौसम कैसा है", "कल बारिश होगी क्या", "कितनी गर्मी है"

const WEATHER_KINDS: &[&str] = &[
    "WEATHER", "RAIN", "SNOW", "HOT", "COLD", "TEMP", "UMBRELLA", "STORM", "SUNNY", "CLOUDY",
    "WINDY", "FORECAST",
];
/// Allowed besides the kinds of weather.
const WEATHER_ALLOWED: &[&str] = &[
    "WHAT", "HOW", "HOWMUCH", "TELL", "NOW", "FUT", "KA", "KO", "INFO", "ME", "MY", "ABOUT", "FOR",
    "CHANCE", "WATER", "TAKE", "IN", "I", "ON", "HERE", "THAT", "TODAY", "TOMORROW", "DAYAFTER",
    "DAYW", "WEEKEND", "NIGHT", "MORNING", "EVENING", "NOON", "OUTSIDE",
];

fn part_of_day(sym: &str) -> &'static str {
    match sym {
        "EVENING" => "evening",
        "NIGHT" => "night",
        "NOON" => "afternoon",
        _ => "morning",
    }
}

/// The day a weather question is about, in English ("tomorrow", "on friday", "tonight"); "" is today.
fn weather_day(u: &Utterance) -> Option<String> {
    let days: Vec<&Tok> = u
        .toks
        .iter()
        .filter(|token| {
            matches!(
                token.sym,
                "TODAY" | "TOMORROW" | "DAYAFTER" | "DAYW" | "WEEKEND"
            )
        })
        .collect();
    let parts: Vec<&Tok> = u
        .toks
        .iter()
        .filter(|token| matches!(token.sym, "MORNING" | "EVENING" | "NIGHT" | "NOON"))
        .collect();
    if days.len() > 1 || parts.len() > 1 {
        return None;
    }
    let part = parts.first().map(|token| token.sym);
    let Some(day) = days.first().filter(|day| day.sym != "TODAY") else {
        return Some(match part {
            None => String::new(),
            Some("NIGHT") => "tonight".to_string(),
            Some(part) => format!("this {}", part_of_day(part)),
        });
    };
    Some(match day.sym {
        "TOMORROW" => match part {
            None => "tomorrow".to_string(),
            Some(part) => format!("tomorrow {}", part_of_day(part)),
        },
        "DAYAFTER" => "day after tomorrow".to_string(),
        "DAYW" => format!("on {}", day.payload.as_deref().unwrap_or("")),
        _ => "this weekend".to_string(),
    })
}

/// " <word>", or nothing for an empty word.
fn spaced(word: &str) -> String {
    if word.is_empty() {
        String::new()
    } else {
        format!(" {word}")
    }
}

pub fn weather(u: &Utterance) -> Option<String> {
    if !u.has(WEATHER_KINDS) || u.has(&["NO", "PAST"]) {
        return None;
    }
    let place = find_place(u, &["IN", "KA", "I", "WEATHER", "FORECAST", "TEMP"]);
    let used = place.as_ref().map_or(&[][..], |place| &place.indices);
    if !accounted(u, &[WEATHER_KINDS, WEATHER_ALLOWED].concat(), used) {
        return None;
    }
    let day = weather_day(u)?;
    let at = place.map_or_else(String::new, |place| format!(" in {}", place.name));
    let question = [
        ("UMBRELLA", "do i need an umbrella"),
        ("SNOW", "will it snow"),
        ("RAIN", "will it rain"),
        ("STORM", "will there be a storm"),
        ("TEMP", "what is the temperature"),
        ("HOT", "how hot is it"),
        ("COLD", "how cold is it"),
        ("SUNNY", "will it be sunny"),
        ("CLOUDY", "will it be cloudy"),
        ("WINDY", "will it be windy"),
    ]
    .into_iter()
    .find(|&(sym, _)| u.has(&[sym]))
    .map_or("what's the weather like", |(_, question)| question);
    Some(format!("{question}{at}{}", spaced(&day)))
}

const FOLLOW_UP_ALLOWED: &[&str] = &[
    "AND", "WHAT", "HOW", "FUT", "KA", "KO", "IN", "I", "ON", "NOW", "TODAY", "TOMORROW",
    "DAYAFTER", "DAYW", "WEEKEND", "NIGHT", "MORNING", "EVENING", "NOON",
];

/// "और कल?", "कल का क्या?", "और मुंबई में?": a short follow-up to a weather answer.
pub fn weather_follow_up(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || u.has(WEATHER_KINDS) {
        return None;
    }
    let asks = u.has(&["AND", "HOW"]) || (u.has(&["KA"]) && u.has(&["WHAT"]));
    if !asks {
        return None;
    }
    let place = find_place(u, PLACE_LINKS);
    let used = place.as_ref().map_or(&[][..], |place| &place.indices);
    if !accounted(u, FOLLOW_UP_ALLOWED, used) {
        return None;
    }
    let day = weather_day(u)?;
    let day = day.strip_prefix("on ").unwrap_or(&day);
    if place.is_none() && day.is_empty() {
        return None;
    }
    let name = place.map_or_else(String::new, |place| format!(" {}", place.name));
    Some(format!("what about{name}{}", spaced(day)))
}

// Battery and system information

const BATTERY_ALLOWED: &[&str] = &[
    "BATTERY", "CHARGE", "HOWMUCH", "LEFT", "TELL", "WHAT", "NOW", "MY", "KA", "PERCENT", "PC",
    "INFO", "ME", "IN", "HOW", "TODAY", "FUT", "DER",
];

pub fn battery(u: &Utterance) -> Option<String> {
    if !u.has(&["BATTERY", "CHARGE"]) || u.has(&["NO", "PAST"]) {
        return None;
    }
    // "चार्ज में लगा है क्या": plugged in and charging?
    let plugged = u.has(&["SET"]) && u.has(&["WHAT"]) && u.has(&["CHARGE"]);
    let mut allowed = BATTERY_ALLOWED.to_vec();
    if plugged {
        allowed.push("SET");
    }
    if !accounted(u, &allowed, &[]) {
        return None;
    }
    said(if u.has(&["CHARGE"]) {
        "is my laptop charging"
    } else {
        "how much battery do i have left"
    })
}

const SYSTEM_ALLOWED: &[&str] = &[
    "PC", "INFO", "CPU", "RAM", "DISK", "SPACE", "FREE", "EMPTY", "LEFT", "USAGE", "HOWMUCH",
    "TELL", "WHAT", "KA", "MY", "ME", "NOW", "ABOUT", "IN", "HOW",
];
const UPTIME_ALLOWED: &[&str] = &[
    "PC", "START", "WHEN", "FROM", "DER", "HOWMUCH", "TIME", "WHAT", "MY", "KA", "TELL", "NOW",
    "ME",
];

pub fn system_info(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let uptime = u.has(&["WHEN", "DER"]) || (u.has(&["HOWMUCH"]) && u.has(&["TIME"]));
    if u.has(&["START"]) && u.has(&["FROM"]) && uptime && accounted(u, UPTIME_ALLOWED, &[]) {
        return said("how long has my pc been on");
    }
    if !u.has(&["PC", "CPU", "RAM", "DISK", "SPACE"]) || !accounted(u, SYSTEM_ALLOWED, &[]) {
        return None;
    }

    let cpu = u.has(&["CPU"]);
    let ram = u.has(&["RAM"]);
    let disk = u.has(&["DISK"]) || (u.has(&["SPACE"]) && u.has(&["FREE", "LEFT", "HOWMUCH"]));
    match (cpu, ram, disk) {
        (true, false, false) => said("cpu usage"),
        (false, true, false) => said("how much ram do i have"),
        (false, false, true) => said("how much disk space is free"),
        (false, false, false) if u.has(&["INFO"]) => said("system info"),
        (false, false, false) => u.has(&["ABOUT"]).then(|| "about my pc".to_string()),
        _ => said("system info"),
    }
}

// Calculator: "5 गुणा 6 कितना होता है", "2400 का 15 प्रतिशत", "144 का वर्गमूल"

fn operator(sym: &str) -> &'static str {
    match sym {
        "PLUS" => "plus",
        "MINUS" => "minus",
        "TIMES" => "times",
        "DIV" => "divided by",
        "POWER" => "to the power of",
        _ => "",
    }
}

/// Words that only frame a sum, besides the noise words.
const CALC_FRAME: &[&str] = &[
    "WHAT", "HOWMUCH", "CALC", "TELL", "EQUALS", "FUT", "NOW", "ME",
];

patterns! {
    CHAIN = r"^NUM(?: (?:KA )?(?:PLUS|MINUS|TIMES|DIV|POWER) NUM)+$";
    BOTH = r"^NUM AND NUM(?: KA)? (?:PLUS|TIMES)$";
    INTO = r"^NUM (?:IN|FROM)(?: FROM)? NUM (?:PLUS|DEC|MINUS)$";
    BY = r"^NUM (?:KO|KA) NUM (?:FROM )?(?:TIMES|DIV)$";
    PERCENT_OF = r"^NUM KA NUM PERCENT$";
    PERCENT_FIRST = r"^NUM PERCENT (?:KA )?NUM$";
    PERCENT_KA = r"^NUM PERCENT NUM KA$";
    ROOT = r"^(?:NUM KA (SQRT|CBRT)|(SQRT|CBRT) (?:KA )?NUM)$";
    SQUARED = r"^NUM KA SQUARE$";
    CUBED = r"^NUM KA CUBE$";
}

/// The English sum for the numbers and operators of an utterance, each as (symbol, value).
fn expression(tokens: &[(&str, f64)]) -> Option<String> {
    let symbols: Vec<&str> = tokens.iter().map(|&(sym, _)| sym).collect();
    let pattern = symbols.join(" ");
    let number = |index: usize| js_string(tokens.get(index).map_or(0.0, |&(_, value)| value));
    let number_after = |after: usize| {
        let found = tokens
            .iter()
            .enumerate()
            .find(|&(index, &(sym, _))| index > after && sym == "NUM");
        js_string(found.map_or(0.0, |(_, &(_, value))| value))
    };
    let last = symbols.last().copied().unwrap_or("");

    if js::test(&CHAIN, &pattern) {
        let words: Vec<String> = tokens
            .iter()
            .filter(|&&(sym, _)| sym != "KA")
            .map(|&(sym, value)| match sym {
                "NUM" => js_string(value),
                _ => operator(sym).to_string(),
            })
            .collect();
        return Some(words.join(" "));
    }
    if js::test(&BOTH, &pattern) {
        return Some(format!("{} {} {}", number(0), operator(last), number(2)));
    }
    if js::test(&INTO, &pattern) {
        let sign = if last == "PLUS" { "plus" } else { "minus" };
        return Some(format!("{} {sign} {}", number(0), number_after(0)));
    }
    if js::test(&BY, &pattern) {
        return Some(format!("{} {} {}", number(0), operator(last), number(2)));
    }
    if js::test(&PERCENT_OF, &pattern) {
        return Some(format!("{}% of {}", number(2), number(0)));
    }
    if js::test(&PERCENT_FIRST, &pattern) {
        return Some(format!("{}% of {}", number(0), number_after(1)));
    }
    if js::test(&PERCENT_KA, &pattern) {
        return Some(format!("{}% of {}", number(0), number(2)));
    }
    if let Some(root) = js::captures(&ROOT, &pattern) {
        let kind = root[1].or(root[2]);
        let name = if kind == Some("SQRT") {
            "square"
        } else {
            "cube"
        };
        let value = tokens.iter().find(|&&(sym, _)| sym == "NUM");
        let value = js_string(value.map_or(0.0, |&(_, value)| value));
        return Some(format!("{name} root of {value}"));
    }
    if js::test(&SQUARED, &pattern) {
        return Some(format!("{} squared", number(0)));
    }
    if js::test(&CUBED, &pattern) {
        return Some(format!("{} cubed", number(0)));
    }
    None
}

pub fn calculate(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) || !u.has(&["NUM"]) {
        return None;
    }
    let kept: Vec<&Tok> = u
        .toks
        .iter()
        .filter(|token| !NOISE.contains(&token.sym) && !CALC_FRAME.contains(&token.sym))
        .collect();
    let number_at = |index: usize| kept.get(index).is_some_and(|token| token.sym == "NUM");
    let tokens: Vec<(&str, f64)> = kept
        .iter()
        .enumerate()
        .map(|(index, token)| {
            // "10 घटा 3" is a minus between two numbers.
            let minus = token.sym == "DEC"
                && index.checked_sub(1).is_some_and(number_at)
                && number_at(index + 1);
            let sym = if minus { "MINUS" } else { token.sym };
            (sym, token.value.unwrap_or(0.0))
        })
        .collect();
    Some(format!("what is {}", expression(&tokens)?))
}

// Unit conversion: "10 किलोमीटर कितने मील हैं", "100 फ़ारेनहाइट को सेल्सियस में बदलो"

const CONVERT_ALLOWED: &[&str] = &[
    "NUM", "UNIT", "IN", "KO", "HOWMUCH", "CONVERT", "CHANGE", "WHAT", "TELL", "FROM", "KA",
    "CALC", "EQUALS", "ME", "FOR", "AND",
];

pub fn convert(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"])
        || u.count("NUM") != 1
        || u.count("UNIT") != 2
        || !accounted(u, CONVERT_ALLOWED, &[])
    {
        return None;
    }
    let number_at = u.position("NUM")?;
    let source = u
        .toks
        .get(number_at + 1)
        .filter(|token| token.sym == "UNIT")?;
    let (_, target) = u
        .toks
        .iter()
        .enumerate()
        .find(|&(index, token)| token.sym == "UNIT" && index != number_at + 1)?;
    Some(format!(
        "convert {} {} to {}",
        js_string(u.toks[number_at].value.unwrap_or(0.0)),
        source.payload.as_deref().unwrap_or(""),
        target.payload.as_deref().unwrap_or("")
    ))
}

// Dictionary: "serendipity का मतलब क्या है"

const DEFINE_ALLOWED: &[&str] = &[
    "MEANING", "W", "KA", "WHAT", "HOWMUCH", "TELL", "WORD", "ME", "NOW",
];

pub fn define(u: &Utterance) -> Option<String> {
    if !u.has(&["MEANING"]) || u.has(&["NO", "PAST"]) || !accounted(u, DEFINE_ALLOWED, &[]) {
        return None;
    }
    let words: Vec<&Tok> = u.toks.iter().filter(|token| token.sym == "W").collect();
    match words.as_slice() {
        [word] if word.kind == RawKind::Lat => Some(format!("define {}", word.text.to_lowercase())),
        _ => None,
    }
}
