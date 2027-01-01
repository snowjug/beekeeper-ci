// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The panel's timer is Beekeeper's own (`TimerBook`), so that voice and the panel agree: what the panel shows of the
//! running timers, what the ring, a preset or a typed line ("20 pizza", "18:30 call") starts, and what its buttons do.
//! Beekeeper's timers cannot be paused, so the panel's pause does nothing to a running one.

use crate::actions::{TimerBook, TimerKind, TimerRecord};
use crate::commands::hindi::{Said, has_devanagari, normalize_utterance, said_time};
use crate::commands::normalize::normalize;
use crate::commands::time::{Unmarked, find_clock_time, find_duration, parse_duration, unit_ms};
use crate::commands::{Context, Zone, matchers};
use crate::panel::{Action, Timer};

/// Beekeeper's longest timer, a day.
pub const MAX_SECS: u32 = 86_400;
/// How long a timer that ended stays on the panel, for its drop-down, before the next one is shown.
const ENDED_MS: i64 = 7_000;
/// The longest label, as the timer command keeps it.
const MAX_LABEL: usize = 60;
/// Words that join a length or a time to what it is for, dropped where they stand next to it.
const BEFORE: [&str; 10] = [
    "in", "for", "after", "at", "@", "about", "ka", "ki", "ke", "liye",
];
const AFTER: [&str; 13] = [
    "for", "called", "named", "now", "later", "baad", "mein", "ka", "ki", "ke", "liye", "wala",
    "wali",
];

/// What the panel shows, and the running timer that it shows: the one that "reset" cancels and "+1 min" lengthens.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub timer: Timer,
    pub id: Option<String>,
}

/// The timers that ended while the app ran, for the panel's drop-down.
#[derive(Debug, Default)]
pub struct Finished {
    count: u64,
    last: Option<TimerRecord>,
}

impl Finished {
    /// Told of every record that fires; alarms and reminders are not the panel's.
    pub fn note(&mut self, record: &TimerRecord) {
        if record.kind == TimerKind::Timer {
            self.count += 1;
            self.last = Some(record.clone());
        }
    }
}

/// A typed timer: its length and what it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub secs: u32,
    pub label: String,
}

fn timers(running: &[TimerRecord]) -> impl Iterator<Item = &TimerRecord> {
    running
        .iter()
        .filter(|record| record.kind == TimerKind::Timer && !record.done)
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

/// The running timer that ends first (`running` is the book's `list`). For a moment after one ends, that one, so that
/// the drop-down can name it, unless another was started since.
pub fn shown(running: &[TimerRecord], finished: &Finished, now: i64) -> Shown {
    let ended = finished.last.as_ref().filter(|ended| {
        let at = ended.fired_at.unwrap_or(ended.ends_at);
        (now as f64 - at).abs() < ENDED_MS as f64
            && timers(running).all(|record| record.started_at <= at)
    });
    let next = timers(running).min_by(|a, b| {
        a.ends_at
            .total_cmp(&b.ends_at)
            .then(a.started_at.total_cmp(&b.started_at))
    });
    let idle = Timer {
        done: finished.count,
        ..Timer::default()
    };
    let (timer, id) = match (ended, next) {
        (Some(ended), _) => {
            let timer = Timer {
                remaining_secs: 0,
                total_secs: whole_secs(ended.duration_ms),
                label: label_of(ended),
                ..idle
            };
            (timer, None)
        }
        (None, Some(next)) => {
            let remaining = whole_secs(next.ends_at - now as f64);
            let timer = Timer {
                running: true,
                remaining_secs: remaining,
                total_secs: whole_secs(next.duration_ms).max(remaining),
                label: label_of(next),
                ..idle
            };
            (timer, Some(next.id.clone()))
        }
        (None, None) => (idle, None),
    };
    Shown { timer, id }
}

/// Does in Beekeeper's book what a panel action asks, `shown` being what the panel shows. True when the book changed:
/// the app then saves it and wakes the clock (`Desk::changed`). False for an action that is not the timer's, and where
/// it does nothing: words with no time, nothing to cancel, or the pause of a running timer.
pub fn apply(
    book: &mut TimerBook,
    action: &Action,
    shown: &Shown,
    zone: &dyn Zone,
    now: i64,
    new_id: impl FnOnce() -> String,
) -> bool {
    let (secs, label) = match action {
        Action::TimerStart { secs, label } => ((*secs).min(MAX_SECS), label.clone()),
        Action::TimerTyped(text) => match typed(text, zone, now) {
            Some(typed) => (typed.secs, typed.label),
            None => return false,
        },
        // LiquidNotch's play button: while nothing runs, it starts what is shown.
        Action::TimerPause if shown.id.is_none() => {
            (shown.timer.total_secs, shown.timer.label.clone())
        }
        Action::TimerReset => return shown.id.as_deref().is_some_and(|id| book.cancel(id)),
        Action::TimerAddMinute => {
            return shown
                .id
                .as_deref()
                .is_some_and(|id| book.extend(id, 60_000.0, now).is_some());
        }
        _ => return false,
    };
    let ms = f64::from(secs) * 1000.0;
    book.start_timer(new_id(), ms, Some(&label), now).is_some()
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
    let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    if let Some(read) = command(text, &words, &context) {
        return read;
    }
    let read = if has_devanagari(text) {
        hindi(text, &context).or_else(|| english(&words, &context))
    } else {
        english(&words, &context).or_else(|| hindi(text, &context))
    };
    read.unwrap_or_else(|| minutes(&words))
}

/// A timer of `ms`, rounded up to whole seconds; None outside a second to a day.
fn lasting(ms: f64, label: String) -> Option<Typed> {
    let secs = (ms / 1000.0).ceil();
    (1.0..=f64::from(MAX_SECS)).contains(&secs).then(|| Typed {
        secs: secs as u32,
        label,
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

/// The words without a "set a timer" around them, no longer than the timer command keeps.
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
    words.join(" ").chars().take(MAX_LABEL).collect()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    /// 18:00 UTC of a day.
    const NOW: i64 = 20_833 * 86_400_000 + 18 * 3_600_000;

    fn read(text: &str) -> Option<(u32, String)> {
        typed(text, &Utc, NOW).map(|typed| (typed.secs, typed.label))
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
        ] {
            assert_eq!(read(text), Some((secs, label.to_string())), "{text}");
        }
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
    }

    #[test]
    fn shows_the_one_that_ends_first_and_the_one_that_just_ended() {
        let mut book = TimerBook::default();
        book.start_timer("a".into(), 600_000.0, Some("tea"), NOW);
        book.start_timer("b".into(), 90_500.0, None, NOW);
        book.schedule("c".into(), TimerKind::Alarm, NOW as f64 + 1000.0, "up", NOW);
        let mut finished = Finished::default();
        let first = shown(&book.list(NOW), &finished, NOW + 500);
        assert_eq!(first.id.as_deref(), Some("b"));
        let expected = Timer {
            running: true,
            remaining_secs: 90,
            total_secs: 91,
            label: String::new(),
            done: 0,
        };
        assert_eq!(first.timer, expected);

        let at = NOW + 100_000;
        for fired in book.fire_due(at) {
            finished.note(&fired.record);
        }
        let ended = shown(&book.list(at), &finished, at + 6_999);
        assert_eq!((ended.id, ended.timer.running), (None, false));
        assert_eq!((ended.timer.remaining_secs, ended.timer.done), (0, 1));
        let next = shown(&book.list(at), &finished, at + 7_000);
        assert_eq!(next.id.as_deref(), Some("a"));
        assert_eq!(
            (next.timer.remaining_secs, next.timer.label),
            (493, "tea".into())
        );

        book.start_timer("d".into(), 30_000.0, None, at + 2_000);
        let started = shown(&book.list(at), &finished, at + 3_000);
        assert_eq!(started.id.as_deref(), Some("d"));
    }

    #[test]
    fn the_buttons_work_on_the_books_timers() {
        let mut book = TimerBook::default();
        let finished = Finished::default();
        let run = |book: &mut TimerBook, action: Action| {
            let on_panel = shown(&book.list(NOW), &finished, NOW);
            apply(book, &action, &on_panel, &Utc, NOW, || "t".into())
        };
        let left = |book: &mut TimerBook| {
            let timer = shown(&book.list(NOW), &Finished::default(), NOW).timer;
            (
                timer.running,
                timer.remaining_secs,
                timer.total_secs,
                timer.label,
            )
        };
        assert!(!run(&mut book, Action::TimerTyped("pizza".into())));
        assert!(run(&mut book, Action::TimerTyped("20 pizza".into())));
        assert_eq!(left(&mut book), (true, 1200, 1200, "pizza".into()));
        assert!(run(&mut book, Action::TimerAddMinute));
        assert_eq!(left(&mut book), (true, 1260, 1260, "pizza".into()));
        assert!(!run(&mut book, Action::TimerPause));
        assert!(run(&mut book, Action::TimerReset));
        assert!(!run(&mut book, Action::TimerReset));
        assert!(!run(&mut book, Action::TimerAddMinute));
        // The play button of an idle panel.
        assert!(run(&mut book, Action::TimerPause));
        assert_eq!(left(&mut book), (true, 1500, 1500, String::new()));
        assert!(run(&mut book, Action::TimerReset));

        let almost_a_day = Action::TimerStart {
            secs: MAX_SECS - 30,
            label: String::new(),
        };
        assert!(run(&mut book, almost_a_day));
        assert!(run(&mut book, Action::TimerAddMinute));
        assert_eq!(left(&mut book).1, MAX_SECS);
        assert!(!run(&mut book, Action::TimerAddMinute));
    }
}
