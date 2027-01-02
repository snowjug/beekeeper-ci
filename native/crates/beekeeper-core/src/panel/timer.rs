// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The panel's timer is Beekeeper's own (`TimerBook`), so that voice and the panel agree. `Dial` keeps what LiquidNotch
//! kept beside its one timer: the length that play starts at rest, the one that just ended and the one that the panel
//! acted on. `shown` is what the panel draws of them, and `apply` does what its buttons, presets, ring and typed line
//! ("20 pizza", "18:30 call") ask. Nothing replaces a running or paused timer: a new one starts beside it.

use crate::actions::{TimerBook, TimerKind, TimerRecord};
use crate::commands::hindi::{Said, has_devanagari, normalize_utterance, said_time};
use crate::commands::normalize::normalize;
use crate::commands::time::{Unmarked, find_clock_time, find_duration, parse_duration, unit_ms};
use crate::commands::{Context, Zone, matchers};
use crate::panel::{Action, Timer};

/// Beekeeper's longest timer, a day.
pub const MAX_SECS: u32 = 86_400;
/// How much of a typed line is read, in characters, as LiquidNotch takes it.
pub const MAX_TYPED: usize = 60;
/// How long a typed label may be.
const MAX_LABEL: usize = 40;
/// How long a timer that ended stays at 0:00, for its drop-down, before one that still runs is shown.
const ENDED_MS: i64 = 7_000;
/// The Hinglish halves that the Hindi words lack, and the units that they are said before.
const HALVES: [(&str, &str); 5] = [
    ("aadha", "0.5"),
    ("adha", "0.5"),
    ("dedh", "1.5"),
    ("dhai", "2.5"),
    ("dhaai", "2.5"),
];
const UNITS: [&str; 8] = [
    "ghanta", "ghante", "hour", "hours", "minat", "minute", "minutes", "min",
];
/// Words that join a length or a time to what it is for, dropped where they stand next to it.
const BEFORE: [&str; 10] = [
    "in", "for", "after", "at", "@", "about", "ka", "ki", "ke", "liye",
];
const AFTER: [&str; 13] = [
    "for", "called", "named", "now", "later", "baad", "mein", "ka", "ki", "ke", "liye", "wala",
    "wali",
];

/// What the panel keeps beside the book, as long as the app runs.
#[derive(Debug)]
pub struct Dial {
    /// What play starts while no timer runs: 25 minutes at first, then as the last one that ended or was reset.
    secs: u32,
    label: String,
    /// After one ended: what is left to play (0, or more after "+1 min") and since when.
    rest: Option<(u32, i64)>,
    /// The timer that the panel started or paused, and when: it is shown before the others until a newer one.
    held: Option<(String, i64)>,
    /// Goes up each time one ends.
    done: u64,
}

impl Default for Dial {
    fn default() -> Self {
        Self {
            secs: Timer::default().total_secs,
            label: String::new(),
            rest: None,
            held: None,
            done: 0,
        }
    }
}

impl Dial {
    /// Told of every record that fires; alarms and reminders are not the panel's.
    pub fn note(&mut self, record: &TimerRecord) {
        if record.kind != TimerKind::Timer {
            return;
        }
        self.done += 1;
        self.secs = whole_secs(record.duration_ms).clamp(1, MAX_SECS);
        self.label = label_of(record);
        self.rest = Some((0, record.fired_at.unwrap_or(record.ends_at) as i64));
    }

    fn hold(&mut self, id: String, now: i64) {
        self.rest = None;
        self.held = Some((id, now));
    }

    /// "+1 min" with no timer there, as LiquidNotch: after the end a minute waits for play, and at rest the length
    /// grows.
    fn add_minute(&mut self, on_panel: &Timer, now: i64) {
        let longer = on_panel.remaining_secs.saturating_add(60).min(MAX_SECS);
        if on_panel.remaining_secs < on_panel.total_secs {
            self.rest = Some((longer, now));
        } else {
            (self.secs, self.rest) = (longer, None);
        }
    }
}

/// What the panel shows, and the running or paused timer that it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub timer: Timer,
    pub id: Option<String>,
}

/// A typed timer: its length and what it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub secs: u32,
    pub label: String,
}

fn whole_secs(ms: f64) -> u32 {
    (ms / 1000.0).ceil().max(0.0) as u32
}

fn label_of(record: &TimerRecord) -> String {
    // The book's name for a timer that was given none.
    if record.label == "Timer" {
        String::new()
    } else {
        record.label.clone()
    }
}

/// The timers of the book: the running ones, the soonest first, then the paused ones.
fn timers(book: &mut TimerBook, now: i64) -> Vec<TimerRecord> {
    let mut timers = book.list(now);
    timers.extend(book.paused());
    timers.retain(|record| record.kind == TimerKind::Timer);
    timers
}

/// The timer that voice acts on: the running one that ends first, else the paused one with the least left.
pub fn current(book: &mut TimerBook, now: i64) -> Option<TimerRecord> {
    timers(book, now).into_iter().next()
}

/// A running or paused timer as the panel shows it.
fn view(record: &TimerRecord, done: u64, now: i64) -> Shown {
    let running = record.paused_ms.is_none();
    let mut remaining_secs = whole_secs(record.left_ms(now));
    let total_secs = whole_secs(record.duration_ms).max(remaining_secs);
    // The glass takes a stopped timer with all its time left for one not started, which the wheel may set.
    if !running && remaining_secs >= total_secs {
        remaining_secs = total_secs.saturating_sub(1).max(1);
    }
    let timer = Timer {
        running,
        remaining_secs,
        total_secs,
        label: label_of(record),
        done,
    };
    Shown {
        timer,
        id: Some(record.id.clone()),
    }
}

/// What the panel shows at `now`: the timer that it started or paused last, else the running one that ends first, else
/// a paused one, else the length that play would start. One that just ended shows at 0:00 for its drop-down, and stays
/// while there is no other.
pub fn shown(book: &mut TimerBook, dial: &Dial, now: i64) -> Shown {
    let timers = timers(book, now);
    let newer = |at: i64| timers.iter().any(|record| record.started_at > at as f64);
    let at_rest = |remaining_secs: u32, total_secs: u32| Shown {
        timer: Timer {
            running: false,
            remaining_secs,
            total_secs,
            label: dial.label.clone(),
            done: dial.done,
        },
        id: None,
    };
    if let Some((left, at)) = dial.rest
        && !newer(at)
        && (now - at < ENDED_MS || timers.is_empty())
    {
        return at_rest(left, dial.secs.max(left));
    }
    let held = dial
        .held
        .as_ref()
        .filter(|(_, at)| !newer(*at))
        .and_then(|(id, _)| timers.iter().find(|record| record.id == *id));
    match held.or(timers.first()) {
        Some(record) => view(record, dial.done, now),
        None => at_rest(dial.secs, dial.secs),
    }
}

/// Does what a panel action asks. True when the book changed: the app then saves it and wakes the clock
/// (`Desk::changed`). After any action it pushes `shown` again. False too for an action that is not the timer's.
pub fn apply(
    book: &mut TimerBook,
    dial: &mut Dial,
    action: &Action,
    zone: &dyn Zone,
    now: i64,
    new_id: impl FnOnce() -> String,
) -> bool {
    let on_panel = shown(book, dial, now);
    let timer = &on_panel.timer;
    match action {
        Action::TimerStart { secs, label } => {
            // The play button sends the time and name of the paused one that it shows: that one goes on.
            if !timer.running
                && *secs == timer.remaining_secs
                && *label == timer.label
                && let Some(id) = on_panel.id
                && book.resume(&id, now).is_some()
            {
                dial.hold(id, now);
                return true;
            }
            start(book, dial, *secs, label, now, new_id)
        }
        Action::TimerTyped(text) => typed(text, zone, now)
            .is_some_and(|typed| start(book, dial, typed.secs, &typed.label, now, new_id)),
        Action::TimerPause => {
            let Some(id) = on_panel.id.filter(|_| timer.running) else {
                return false;
            };
            let paused = book.pause(&id, now).is_some();
            if paused {
                dial.hold(id, now);
            }
            paused
        }
        Action::TimerReset => {
            (dial.rest, dial.held) = (None, None);
            let Some(id) = on_panel.id else {
                return false;
            };
            if !book.cancel(&id) {
                return false;
            }
            // As LiquidNotch: its length and name stay, for play to start it again.
            dial.secs = timer.total_secs;
            dial.label = timer.label.clone();
            true
        }
        Action::TimerAddMinute => match on_panel.id {
            Some(id) => book.extend(&id, 60_000.0, now).is_some(),
            None => {
                dial.add_minute(timer, now);
                false
            }
        },
        _ => false,
    }
}

fn start(
    book: &mut TimerBook,
    dial: &mut Dial,
    secs: u32,
    label: &str,
    now: i64,
    new_id: impl FnOnce() -> String,
) -> bool {
    let ms = f64::from(secs.min(MAX_SECS)) * 1000.0;
    let Some(record) = book.start_timer(new_id(), ms, Some(label), now) else {
        return false;
    };
    dial.hold(record.id, now);
    true
}

/// [`typed`] by this PC's clock, for the glass's field: the same reading as the app's when Enter is pressed.
pub fn typed_here(text: &str) -> Option<Typed> {
    typed(text, &chrono::Local, chrono::Utc::now().timestamp_millis())
}

/// Reads "20 pizza", "pizza 20", "1h30 tea", "90s", "18:30 call", "10 minute chai" or "10 मिनट चाय": as the timer
/// command reads it; else the first length or time that Beekeeper's time reader finds, Hindi ones too; else a number
/// alone, in minutes, as LiquidNotch does. None where no time from a second to a day is said.
pub fn typed(text: &str, zone: &dyn Zone, now: i64) -> Option<Typed> {
    let context = Context {
        now,
        zone,
        heard: false,
        turns: &[],
    };
    let text = spelled(text);
    let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    if let Some(read) = command(&text, &words, &context) {
        return read;
    }
    let read = if has_devanagari(&text) {
        hindi(&text, &context).or_else(|| english(&words, &context))
    } else {
        english(&words, &context).or_else(|| hindi(&text, &context))
    };
    read.unwrap_or_else(|| minutes(&words))
}

/// The typed line as the readers take it: its first 60 characters, decimal commas as points ("1,5 hours") and the
/// Hinglish halves as numbers ("dedh ghanta").
fn spelled(text: &str) -> String {
    let typed: Vec<char> = text.chars().take(MAX_TYPED).collect();
    let digit = |at: usize| typed.get(at).is_some_and(char::is_ascii_digit);
    let text: String = typed
        .iter()
        .enumerate()
        .map(|(at, &c)| {
            // "1,000" is a thousand, not a decimal.
            let decimal = c == ','
                && at > 0
                && digit(at - 1)
                && digit(at + 1)
                && !(digit(at + 2) && digit(at + 3));
            if decimal { '.' } else { c }
        })
        .collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    let spelled: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(at, &word)| {
            let unit_follows = words
                .get(at + 1)
                .is_some_and(|next| UNITS.iter().any(|unit| next.eq_ignore_ascii_case(unit)));
            HALVES
                .iter()
                .find(|(half, _)| unit_follows && word.eq_ignore_ascii_case(half))
                .map_or(word, |&(_, number)| number)
        })
        .collect();
    spelled.join(" ")
}

/// A timer of `ms`, rounded up to whole seconds; None outside a second to a day.
fn lasting(ms: f64, label: String) -> Option<Typed> {
    let secs = (ms / 1000.0).ceil();
    (1.0..=f64::from(MAX_SECS)).contains(&secs).then(|| Typed {
        secs: secs as u32,
        label: label
            .chars()
            .take(MAX_LABEL)
            .collect::<String>()
            .trim_end()
            .to_string(),
    })
}

/// What the timer command reads of the words: `Some(Some)` a timer with its length; `Some(None)` something else, such
/// as a cancel or a question; None nothing, or a timer with no length.
fn command(text: &str, words: &[String], context: &Context) -> Option<Option<Typed>> {
    let spoken = normalize_utterance(text);
    let input = normalize(&spoken.text);
    let (_, timer) = matchers().find(|(id, _)| *id == "timer")?;
    let Some(found) = timer(&input, context) else {
        // "add 5 minutes to the timer" starts no second one: the command refuses it too.
        let tokens = &input.tokens;
        let adds = tokens.first().is_some_and(|word| word == "add")
            && tokens.iter().any(|word| word == "timer");
        return adds.then_some(None);
    };
    if found.slots["action"] != "start" {
        return Some(None);
    }
    let ms = found.slots["durationMs"].as_f64()?;
    let label = match found.slots["label"].as_str() {
        Some(label) => label.to_string(),
        // The command drops words after "timer" that no "for" or "called" joins; a typed line keeps them.
        None if !spoken.changed => english(words, context)
            .flatten()
            .map(|typed| typed.label)
            .unwrap_or_default(),
        None => String::new(),
    };
    Some(lasting(ms, label))
}

/// The first length or clock time in the words; the words left are the label.
fn english(words: &[String], context: &Context) -> Option<Option<Typed>> {
    let length = find_duration(words, 0);
    let time = find_clock_time(&clock_words(words), context, Unmarked::Next, false);
    // A time that starts before the length, or with it ("5 past 7"), is what was meant.
    if let Some(time) =
        time.filter(|time| length.is_none_or(|length| time.consumed.first() <= Some(&length.start)))
    {
        let ms = (time.at - context.now) as f64;
        return Some(lasting(ms, around(words, &time.consumed)));
    }
    let length = length?;
    let used: Vec<usize> = (length.start..length.end).collect();
    Some(lasting(length.ms, around(words, &used)))
}

/// The words as the clock reads them: after "for", a number alone is a length ("for 20"), and "18.30" is a time.
fn clock_words(words: &[String]) -> Vec<String> {
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let dotted = |word: &str| {
        word.split_once('.').is_some_and(|(hour, minute)| {
            (1..=2).contains(&hour.len()) && minute.len() == 2 && digits(hour) && digits(minute)
        })
    };
    words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            let unit_follows = || {
                words
                    .get(at + 1)
                    .is_some_and(|next| unit_ms(&next.to_lowercase()).is_some())
            };
            if word.eq_ignore_ascii_case("for") {
                "~".to_string()
            } else if word == "@" {
                "at".to_string()
            } else if dotted(word) && !unit_follows() {
                word.replace('.', ":")
            } else {
                word.clone()
            }
        })
        .collect()
}

/// A Hindi or Hinglish length or time ("10 मिनट चाय", "paanch minute chai", "10 baje").
fn hindi(text: &str, context: &Context) -> Option<Option<Typed>> {
    let (said, rest) = said_time(text)?;
    let ms = match said {
        Said::Length(english) => parse_duration(&english),
        Said::Time(english) => {
            let words: Vec<String> = english.split(' ').map(str::to_string).collect();
            find_clock_time(&words, context, Unmarked::Next, false)
                .map(|time| (time.at - context.now) as f64)
        }
    };
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    Some(ms.and_then(|ms| lasting(ms, label(&rest))))
}

/// A number alone is minutes ("20 pizza", "in 10 call Anna").
fn minutes(words: &[String]) -> Option<Typed> {
    let (at, count) = words
        .iter()
        .enumerate()
        .find_map(|(at, word)| Some((at, number(word)?)))?;
    lasting(count * 60_000.0, around(words, &[at]))
}

/// A number written in digits, Devanagari ones too.
fn number(word: &str) -> Option<f64> {
    let word: String = word
        .trim_end_matches([',', ';', ':', '!', '?', '.'])
        .chars()
        .map(|c| match c {
            '\u{966}'..='\u{96f}' => char::from(b'0' + (u32::from(c) - 0x966) as u8),
            other => other,
        })
        .collect();
    let (whole, fraction) = word.split_once('.').unwrap_or((&word, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if digits(whole) && digits(fraction) {
        word.parse().ok()
    } else {
        None
    }
}

/// The label in the words besides those at `used`, without those that only join them.
fn around(words: &[String], used: &[usize]) -> String {
    let is = |at: usize, list: &[&str]| list.iter().any(|w| words[at].eq_ignore_ascii_case(w));
    let mut taken: Vec<bool> = (0..words.len()).map(|at| used.contains(&at)).collect();
    let mut precedes = false;
    for (at, taken) in taken.iter_mut().enumerate().rev() {
        *taken |= precedes && is(at, &BEFORE);
        precedes = *taken;
    }
    let mut follows = false;
    for (at, taken) in taken.iter_mut().enumerate() {
        let from_now = is(at, &["from"])
            && words
                .get(at + 1)
                .is_some_and(|w| w.eq_ignore_ascii_case("now"));
        *taken |= follows && (from_now || is(at, &AFTER));
        follows = *taken;
    }
    let left: Vec<&str> = words
        .iter()
        .zip(taken)
        .filter(|(_, taken)| !taken)
        .map(|(word, _)| word.as_str())
        .collect();
    label(&left)
}

/// The words without a "set a timer" around them.
fn label(words: &[&str]) -> String {
    const ASKING: &[&str] = &[
        "set", "start", "create", "make", "begin", "run", "add", "put", "launch", "me", "a", "an",
        "the", "my", "our", "new", "another", "quick", "up", "for", "of", "please",
    ];
    const TIMER: &[&str] = &["timer", "countdown"];
    let is = |word: &str, list: &[&str]| list.iter().any(|w| word.eq_ignore_ascii_case(w));
    let lead = words
        .iter()
        .take_while(|word| is(word, ASKING) || is(word, TIMER))
        .count();
    // "set a timer eggs" asks for a timer; "make tea" is what one is for.
    let asks = words[..lead].iter().any(|word| is(word, TIMER));
    let mut words = &words[if asks { lead } else { 0 }..];
    while let Some((last, rest)) = words.split_last()
        && (is(last, TIMER) || is(last, &["please"]))
    {
        words = rest;
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    /// 18:00 UTC of a day.
    const NOW: i64 = 20_833 * 86_400_000 + 18 * 3_600_000;
    const HOUR: i64 = 3_600_000;

    fn read(text: &str) -> Option<(u32, String)> {
        typed(text, &Utc, NOW).map(|typed| (typed.secs, typed.label))
    }

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    #[test]
    fn reads_what_is_typed() {
        for (text, secs, label) in [
            ("20 pizza", 1200, "pizza"),
            ("pizza 20", 1200, "pizza"),
            ("15", 900, ""),
            ("5 boiled eggs", 300, "boiled eggs"),
            ("20m", 1200, ""),
            ("20 min pizza", 1200, "pizza"),
            ("90s", 90, ""),
            ("90 sec plank", 90, "plank"),
            ("1h30 tea", 5400, "tea"),
            ("1h30m oven", 5400, "oven"),
            ("pizza in 20 minutes", 1200, "pizza"),
            ("in 10 call Anna", 600, "call Anna"),
            ("for 20", 1200, ""),
            ("egg timer 10", 600, "egg"),
            ("18:30 call", 1800, "call"),
            ("18.30 call", 1800, "call"),
            ("call at 6:45pm", 2700, "call"),
            ("7 pm dinner", 3600, "dinner"),
            ("dinner at 19", 3600, "dinner"),
            ("8am gym", 14 * 3600, "gym"),
            ("18:00", 86_400, ""),
            ("17:00", 23 * 3600, ""),
            ("set a timer for 5 minutes called pasta", 300, "Pasta"),
            ("set a timer for 10 minutes pasta", 600, "pasta"),
            ("10 min timer chai", 600, "chai"),
            ("10 minute chai", 600, "chai"),
            ("chai ke liye 10 minute", 600, "chai"),
            ("paanch minute chai", 300, "chai"),
            ("subah 7 baje", 13 * 3600, ""),
            ("10 baje chai", 4 * 3600, "chai"),
            ("10 मिनट चाय", 600, "चाय"),
            ("१० मिनट चाय", 600, "चाय"),
            ("आधा घंटा", 1800, ""),
            ("चाय का 5 मिनट का टाइमर लगाओ", 300, "चाय"),
            ("1 ghanta", 3600, ""),
            ("paanch minute", 300, ""),
            ("पांच minute", 300, ""),
            // The next 5 o'clock by day, as Beekeeper's voice reads it.
            ("5 baje", 23 * 3600, ""),
            ("shaam ko 7 baje walk", 3600, "walk"),
            ("raat 11 baje", 5 * 3600, ""),
            ("raat 1 baje", 7 * 3600, ""),
            ("call at 5 o'clock", 23 * 3600, "call"),
            ("dedh ghanta", 5400, ""),
            ("aadha ghanta chai", 1800, "chai"),
            ("1,5 hours", 5400, ""),
            ("1.5h oven", 5400, "oven"),
            ("at 6", 12 * 3600, ""),
            ("6pm", 86_400, ""),
        ] {
            assert_eq!(read(text), Some((secs, label.to_string())), "{text}");
        }
        proven(
            "T113",
            "minutes, lengths and times typed in English, Hindi and Hinglish; \"5 baje\" is a time",
        );
    }

    #[test]
    fn refuses_what_says_no_time_for_a_timer() {
        for text in [
            "",
            "pizza",
            "0",
            "0 pizza",
            "25:00",
            "30h",
            "3d",
            "18:7",
            "13pm",
            "-",
            "1.2.3",
            "2 days",
            "tomorrow at 7pm",
            "cancel my timer",
            "cancel the 5 minute timer",
            "add 5 minutes to the timer",
            "how much time is left on my timer",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        let long = format!("5 {}", "a".repeat(90));
        assert_eq!(read(&long).map(|(_, label)| label.len()), Some(MAX_LABEL));
        proven(
            "T114",
            "a line with no time starts nothing; the name is at most 40 characters",
        );
    }

    /// The panel as the app runs it: a book, a dial and ids.
    #[derive(Default)]
    struct App {
        book: TimerBook,
        dial: Dial,
        ids: u32,
    }

    impl App {
        fn act(&mut self, action: Action, at: i64) -> bool {
            let ids = &mut self.ids;
            apply(&mut self.book, &mut self.dial, &action, &Utc, at, || {
                *ids += 1;
                ids.to_string()
            })
        }

        /// Running, what is left, the whole and the name.
        fn sees(&mut self, at: i64) -> (bool, u32, u32, String) {
            let timer = shown(&mut self.book, &self.dial, at).timer;
            (
                timer.running,
                timer.remaining_secs,
                timer.total_secs,
                timer.label,
            )
        }

        fn fire(&mut self, at: i64) {
            for fired in self.book.fire_due(at) {
                self.dial.note(&fired.record);
            }
        }
    }

    fn start(secs: u32, label: &str) -> Action {
        Action::TimerStart {
            secs,
            label: label.to_string(),
        }
    }

    #[test]
    fn shows_the_one_that_ends_first_and_the_one_that_just_ended() {
        let mut app = App::default();
        app.book
            .start_timer("a".into(), 600_000.0, Some("tea"), NOW);
        app.book.start_timer("b".into(), 90_500.0, None, NOW);
        let alarm_at = NOW as f64 + 1000.0;
        app.book
            .schedule("c".into(), TimerKind::Alarm, alarm_at, "up", NOW);
        assert_eq!(
            shown(&mut app.book, &app.dial, NOW + 500).id.as_deref(),
            Some("b")
        );
        assert_eq!(app.sees(NOW + 500), (true, 90, 91, String::new()));

        let at = NOW + 100_000;
        app.fire(at);
        let ended = shown(&mut app.book, &app.dial, at + 6_999);
        assert_eq!((ended.id, ended.timer.done), (None, 1));
        assert_eq!(app.sees(at + 6_999), (false, 0, 91, String::new()));
        assert_eq!(app.sees(at + 7_000), (true, 493, 600, "tea".into()));

        app.book.start_timer("d".into(), 30_000.0, None, at + 2_000);
        assert_eq!(app.sees(at + 3_000), (true, 29, 30, String::new()));
        proven(
            "T115",
            "several timers run at once, the first to end shows, one that ends shows once",
        );
    }

    #[test]
    fn the_buttons_pause_resume_and_replace_nothing() {
        let mut app = App::default();
        assert!(!app.act(Action::TimerTyped("pizza".into()), NOW));
        assert!(app.act(Action::TimerTyped("20 pizza".into()), NOW));
        assert!(app.act(Action::TimerAddMinute, NOW));
        assert_eq!(app.sees(NOW), (true, 1260, 1260, "pizza".into()));

        // Paused, it waits; a preset starts beside it, and reset brings it back.
        let later = NOW + 10_000;
        assert!(app.act(Action::TimerPause, later));
        assert!(!app.act(Action::TimerPause, later));
        assert_eq!(
            app.sees(later + 60_000),
            (false, 1250, 1260, "pizza".into())
        );
        assert!(app.act(start(300, ""), later));
        assert_eq!(app.sees(later), (true, 300, 300, String::new()));
        assert_eq!(app.book.paused().len(), 1);
        assert!(app.act(Action::TimerReset, later));
        assert_eq!(app.sees(later), (false, 1250, 1260, "pizza".into()));

        // Play sends what the panel shows.
        assert!(app.act(start(1250, "pizza"), later));
        assert_eq!(app.sees(later), (true, 1250, 1260, "pizza".into()));
        assert!(app.book.paused().is_empty());
        assert_eq!(app.book.list(later).len(), 1);

        // After reset the length and name stay, for play.
        assert!(app.act(Action::TimerReset, later));
        assert_eq!(app.sees(later), (false, 1260, 1260, "pizza".into()));
        assert!(!app.act(Action::TimerReset, later));
        assert!(!app.act(Action::TimerPause, later));
        proven(
            "T109",
            "play, pause and reset; a preset starts beside a paused timer, which is never replaced",
        );
    }

    #[test]
    fn a_minute_can_be_added_after_the_end_and_to_the_length_at_rest() {
        let mut app = App::default();
        assert!(!app.act(Action::TimerAddMinute, NOW));
        assert_eq!(app.sees(NOW), (false, 1560, 1560, String::new()));

        assert!(app.act(start(120, "tea"), NOW));
        let done = NOW + 120_000;
        app.fire(done);
        assert_eq!(app.sees(done + HOUR), (false, 0, 120, "tea".into()));
        assert!(!app.act(Action::TimerAddMinute, done + 1_000));
        assert_eq!(app.sees(done + 1_000), (false, 60, 120, "tea".into()));
        assert!(app.act(start(60, "tea"), done + 2_000));
        assert_eq!(app.sees(done + 2_000), (true, 60, 60, "tea".into()));

        assert!(app.act(Action::TimerReset, done + 2_000));
        assert!(app.act(start(MAX_SECS - 30, ""), done + 2_000));
        assert!(app.act(Action::TimerAddMinute, done + 2_000));
        assert_eq!(app.sees(done + 2_000).1, MAX_SECS);
        assert!(!app.act(Action::TimerAddMinute, done + 2_000));
    }

    #[test]
    fn voice_acts_on_the_running_one_before_a_paused_one() {
        let mut book = TimerBook::default();
        book.start_timer("a".into(), 600_000.0, None, NOW);
        book.start_timer("b".into(), 900_000.0, None, NOW);
        assert_eq!(current(&mut book, NOW).map(|r| r.id), Some("a".into()));
        book.pause("a", NOW);
        assert_eq!(current(&mut book, NOW).map(|r| r.id), Some("b".into()));
        book.pause("b", NOW);
        assert_eq!(current(&mut book, NOW).map(|r| r.id), Some("a".into()));
    }
}
