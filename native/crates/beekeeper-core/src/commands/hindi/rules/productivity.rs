//! Rules for timers, alarms, reminders, notes and "copy that" (`rules/productivity.ts`).

use super::super::pipeline::Tok;
use super::super::utterance::{NOISE, Utterance};
use super::common::{accounted, words_of};
use crate::commands::web::js;

fn said(command: &str) -> Option<String> {
    Some(command.to_string())
}

/// "tomorrow at 7 am".
fn clock_phrase(token: &Tok) -> String {
    let day = token.day.map(|day| format!("{day} ")).unwrap_or_default();
    format!("{day}at {}", token.time.as_deref().unwrap_or(""))
}

fn payload(token: &Tok) -> &str {
    token.payload.as_deref().unwrap_or("")
}

const MANAGE_CANCEL: &[&str] = &["CANCEL", "DEL", "OFF", "STOPW"];

// Timers: "5 मिनट का टाइमर लगाओ", "टाइमर रद्द करो", "कितना समय बचा है"

const TIMER_CANCEL_ALLOWED: &[&str] = &[
    "TIMER", "CANCEL", "DEL", "OFF", "STOPW", "ALL", "MY", "KA", "KO", "THAT", "LAST", "NEW",
    "DUR", "FOR", "NOW", "ME",
];
const TIMER_LEFT_ALLOWED: &[&str] = &[
    "TIMER", "LEFT", "HOWMUCH", "TIME", "WHAT", "MY", "KA", "IN", "NOW", "TELL", "ME",
];
const TIMER_LIST_ALLOWED: &[&str] = &[
    "TIMER", "TELL", "MY", "ALL", "KA", "NOW", "ME", "WHAT", "IN",
];
const TIMER_START_ALLOWED: &[&str] = &[
    "TIMER", "DUR", "SET", "START", "PLAY", "FOR", "KA", "KO", "IN", "ON", "ME", "MY", "NEW",
    "THAT", "AFTER",
];

fn time_left(u: &Utterance) -> Option<String> {
    accounted(u, TIMER_LEFT_ALLOWED, &[]).then(|| "how much time is left on my timer".to_string())
}

pub fn timer(u: &Utterance) -> Option<String> {
    if !u.has(&["TIMER"]) && u.has(&["LEFT"]) && u.has(&["TIME"]) && u.has(&["HOWMUCH", "WHAT"]) {
        return time_left(u).filter(|_| !u.has(&["NO"]));
    }
    if !u.has(&["TIMER"]) || u.has(&["NO"]) {
        return None;
    }
    let duration = u.find("DUR");

    if u.has(MANAGE_CANCEL) {
        if !accounted(u, TIMER_CANCEL_ALLOWED, &[]) {
            return None;
        }
        if let Some(duration) = duration {
            return Some(format!("cancel the {} timer", payload(duration)));
        }
        return said(if u.has(&["ALL"]) {
            "cancel all timers"
        } else {
            "cancel my timer"
        });
    }
    if u.has(&["LEFT"]) || (u.has(&["HOWMUCH"]) && u.has(&["TIME"])) {
        return time_left(u);
    }
    if u.has(&["TELL"]) && duration.is_none() {
        return accounted(u, TIMER_LIST_ALLOWED, &[]).then(|| "show my timers".to_string());
    }

    let words: Vec<usize> = (0..u.toks.len()).filter(|&at| u.sym(at) == "W").collect();
    if words.len() > 2 || !accounted(u, TIMER_START_ALLOWED, &words) {
        return None;
    }
    let Some(duration) = duration else {
        let start = words.is_empty() && u.has(&["SET", "START", "PLAY"]);
        return start.then(|| "set a timer".to_string());
    };
    let label = words_of(words.iter().map(|&at| &u.toks[at]));
    let called = if label.is_empty() {
        String::new()
    } else {
        format!(" called {label}")
    };
    Some(format!("set a timer for {}{called}", payload(duration)))
}

// Alarms: "कल सुबह सात बजे का अलार्म लगाओ", "मुझे सुबह 6 बजे उठा देना"

const ALARM_ALLOWED: &[&str] = &[
    "ALARM", "CLK", "SET", "START", "PLAY", "FOR", "KA", "KO", "ON", "IN", "ME", "MY", "NEW",
    "THAT", "TODAY", "TOMORROW", "DUR", "AFTER",
];
const ALARM_CANCEL_ALLOWED: &[&str] = &[
    "ALARM", "CLK", "CANCEL", "DEL", "OFF", "STOPW", "ALL", "MY", "KA", "KO", "THAT", "LAST",
    "NEW", "NOW", "ME",
];
const ALARM_LIST_ALLOWED: &[&str] = &[
    "ALARM", "TELL", "MY", "ALL", "KA", "NOW", "ME", "WHAT", "WHEN", "IN", "FUT",
];
const WAKE_ALLOWED: &[&str] = &[
    "WAKE", "CLK", "DUR", "ME", "KO", "KA", "FOR", "IN", "AFTER", "TODAY", "TOMORROW",
];

pub fn alarm(u: &Utterance) -> Option<String> {
    if u.has(&["NO"]) {
        return None;
    }
    let clock = u.find("CLK");
    let duration = u.find("DUR");

    if u.has(&["WAKE"]) {
        if !accounted(u, WAKE_ALLOWED, &[]) {
            return None;
        }
        if let Some(clock) = clock {
            return Some(format!("wake me up {}", clock_phrase(clock)));
        }
        return duration.map(|duration| format!("wake me up in {}", payload(duration)));
    }
    if !u.has(&["ALARM"]) {
        return None;
    }

    if u.has(MANAGE_CANCEL) {
        if !accounted(u, ALARM_CANCEL_ALLOWED, &[]) {
            return None;
        }
        if let Some(time) = clock.and_then(|clock| clock.time.as_ref()) {
            return Some(format!("cancel the {time} alarm"));
        }
        return said(if u.has(&["ALL"]) {
            "cancel all alarms"
        } else {
            "cancel my alarm"
        });
    }
    if u.has(&["TELL", "WHEN"]) && clock.is_none() {
        return accounted(u, ALARM_LIST_ALLOWED, &[]).then(|| "show my alarms".to_string());
    }
    if !accounted(u, ALARM_ALLOWED, &[]) {
        return None;
    }
    if let Some(clock) = clock {
        let at = clock_phrase(clock);
        let at = at.strip_prefix("at ").unwrap_or(&at);
        return Some(format!("set an alarm for {at}"));
    }
    if let Some(duration) = duration {
        return Some(format!("set an alarm in {}", payload(duration)));
    }
    if let Some(day) = u.find("TOMORROW").or_else(|| u.find("TODAY")) {
        let day = if day.sym == "TOMORROW" {
            "tomorrow"
        } else {
            "today"
        };
        return Some(format!("set an alarm for {day}"));
    }
    u.has(&["SET", "START", "PLAY"])
        .then(|| "set an alarm".to_string())
}

// Reminders: "मुझे शाम 6 बजे दूध लाने की याद दिलाना", "रिमाइंडर दिखाओ"

/// Symbols that frame a sentence but are not part of what a note or reminder says, besides the noise words except the
/// light verb "करना" (in "फोन करना" it is the task).
const FRAME: &[&str] = &[
    "ME", "MY", "SET", "START", "KA", "FOR", "AND", "IN", "AFTER", "NEW", "PLAY",
];

fn is_edge(sym: &str) -> bool {
    (sym != "DO" && NOISE.contains(&sym)) || FRAME.contains(&sym)
}

/// "दूध लाने" (as in "दूध लाने की याद") is the task "दूध लाना".
fn nominal_task(text: &str) -> String {
    match text.strip_suffix("ने") {
        Some(stem) => format!("{stem}ना"),
        None => text.to_string(),
    }
}

/// The tokens left once the structural ones (`used`) and the frame words at both ends are removed; `keep_at_end` stays
/// at the end.
fn content<'a>(u: &'a Utterance, used: &[usize], keep_at_end: &[&str]) -> Vec<&'a Tok> {
    let mut kept: Vec<&Tok> = u
        .toks
        .iter()
        .enumerate()
        .filter(|(index, _)| !used.contains(index))
        .map(|(_, token)| token)
        .skip_while(|token| is_edge(token.sym))
        .collect();
    while kept
        .last()
        .is_some_and(|token| is_edge(token.sym) && !keep_at_end.contains(&token.sym))
    {
        kept.pop();
    }
    kept
}

fn content_text(u: &Utterance, used: &[usize]) -> String {
    words_of(content(u, used, &[]))
        .trim_matches(js::is_space)
        .to_string()
}

/// Words that only carry grammar: a note of nothing else ("कहाँ हैं") is a question, not a note.
const GRAMMAR_ONLY: &[&str] = &[
    "WHAT", "HOW", "HOWMUCH", "WHEN", "WHICH", "WHO", "WHERE", "BE", "FUT", "PAST", "HOTA", "KA",
    "KO", "IN", "I", "ON", "FROM", "TILL", "FOR", "AFTER", "BEFORE", "AND", "OR", "WITH", "THAT",
    "NO", "YOU", "ME", "MY", "YOUR", "NOW", "HERE", "WENT",
];

/// Marks the nearest token (within `reach` places of `anchor`) that has one of `syms` as used.
fn mark_nearby(
    u: &Utterance,
    used: &mut Vec<usize>,
    anchor: usize,
    syms: &[&str],
    reach: usize,
) -> bool {
    let nearby = (1..=reach)
        .flat_map(|distance| [Some(anchor + distance), anchor.checked_sub(distance)])
        .flatten()
        .find(|&index| syms.contains(&u.sym(index)));
    used.extend(nearby);
    nearby.is_some()
}

const REMINDER_MANAGE_ALLOWED: &[&str] = &[
    "REMINDER", "CANCEL", "DEL", "OFF", "STOPW", "ALL", "MY", "KA", "KO", "THAT", "LAST", "NEW",
    "NOW", "ME",
];
const REMINDER_LIST_ALLOWED: &[&str] = &[
    "REMINDER", "TELL", "MY", "ALL", "KA", "NOW", "ME", "WHAT", "WHEN", "IN", "FUT",
];

pub fn reminder(u: &Utterance) -> Option<String> {
    if u.has(&["NO"]) {
        return None;
    }
    let anchor = u
        .toks
        .iter()
        .position(|token| matches!(token.sym, "REMIND" | "REMINDV" | "REMINDER"))?;
    let sym = u.sym(anchor);

    if sym == "REMINDER" {
        if u.has(MANAGE_CANCEL) && accounted(u, REMINDER_MANAGE_ALLOWED, &[]) {
            return said(if u.has(&["ALL"]) {
                "cancel all reminders"
            } else {
                "cancel my reminder"
            });
        }
        if u.has(&["TELL", "WHEN"])
            && !u.has(&["CLK", "DUR"])
            && accounted(u, REMINDER_LIST_ALLOWED, &[])
        {
            return said("show my reminders");
        }
        if !u.has(&["SET", "START", "PLAY", "DO"]) {
            return None;
        }
    }

    let mut used = vec![anchor];
    let day = u
        .toks
        .iter()
        .position(|token| matches!(token.sym, "TODAY" | "TOMORROW"));
    let mut when = String::new();
    if let Some(clock) = u.position("CLK") {
        used.push(clock);
        when = clock_phrase(&u.toks[clock]);
    } else if let Some(duration) = u.position("DUR") {
        used.push(duration);
        when = format!("in {}", payload(&u.toks[duration]));
        for next in [Some(duration + 1), duration.checked_sub(1)]
            .into_iter()
            .flatten()
        {
            if matches!(u.sym(next), "IN" | "AFTER") {
                used.push(next);
            }
        }
    } else if let Some(day) = day {
        used.push(day);
        let word = if u.sym(day) == "TOMORROW" {
            "tomorrow"
        } else {
            "today"
        };
        when = word.to_string();
    }
    used.extend((0..u.toks.len()).filter(|&index| u.sym(index) == "ME"));
    if sym != "REMIND" {
        mark_nearby(u, &mut used, anchor, &["DO", "SET", "START", "PLAY"], 2);
    }
    let genitive = anchor.checked_sub(1).filter(|&at| u.sym(at) == "KA");
    used.extend(genitive);
    if u.sym(anchor + 1) == "KA" {
        used.push(anchor + 1);
    }

    let raw = content_text(u, &used);
    let text = if sym == "REMIND" && genitive.is_some() {
        nominal_task(&raw)
    } else {
        raw
    };
    let when = if when.is_empty() {
        when
    } else {
        format!(" {when}")
    };
    let task = if text.is_empty() {
        text
    } else {
        format!(" to {text}")
    };
    Some(format!("remind me{when}{task}"))
}

// Notes: "नोट करो कि दूध लाना है", "मेरे नोट्स दिखाओ", "आख़िरी नोट हटाओ"

const NOTE_VERBS: &[&str] = &[
    "DO", "WRITE", "SAVE", "SET", "PLUS", "KEEP", "START", "MAKE",
];
const NOTE_DELETE_ALLOWED: &[&str] = &[
    "NOTE", "NOTES", "DEL", "CANCEL", "EMPTY", "LAST", "ALL", "MY", "KA", "KO", "THAT", "ME", "NEW",
];
const NOTE_LIST_ALLOWED: &[&str] = &[
    "NOTE", "NOTES", "TELL", "MY", "ALL", "KA", "NOW", "ME", "WHAT", "LAST", "IN",
];

/// The words a notes search is about: "दूध के बारे में नोट्स दिखाओ", "नोट्स में दूध खोजो".
fn notes_query(u: &Utterance, note_at: usize) -> String {
    if let Some(about) = u.position("ABOUT")
        && about > 0
        && about < note_at
    {
        let used: Vec<usize> = (about..u.toks.len()).collect();
        return content_text(u, &used);
    }
    if let Some(search) = u.position("SEARCH")
        && u.sym(note_at + 1) == "IN"
        && search > note_at + 1
    {
        let used: Vec<usize> = (0..u.toks.len())
            .filter(|&index| index <= note_at + 1 || index >= search)
            .collect();
        return content_text(u, &used);
    }
    String::new()
}

pub fn notes(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let note_at = u
        .toks
        .iter()
        .position(|token| matches!(token.sym, "NOTE" | "NOTES"));

    if let Some(note_at) = note_at {
        if u.has(&["DEL", "CANCEL", "EMPTY"]) && accounted(u, NOTE_DELETE_ALLOWED, &[]) {
            return said(if u.has(&["ALL"]) || u.has(&["NOTES"]) {
                "delete all my notes"
            } else {
                "delete my last note"
            });
        }
        if u.has(&["TELL", "SEARCH"]) {
            if accounted(u, NOTE_LIST_ALLOWED, &[]) {
                return said("show my notes");
            }
            let query = notes_query(u, note_at);
            return (!query.is_empty()).then(|| format!("search notes for {query}"));
        }
    }

    let remember = u.has(&["YAAD"]) && u.has(&["KEEP"]);
    let anchor = if remember {
        u.position("YAAD")
    } else {
        note_at
    }?;
    let mut used = vec![anchor];
    if remember {
        used.extend(u.position("KEEP"));
    } else if !mark_nearby(u, &mut used, anchor, NOTE_VERBS, 4) {
        return None;
    }
    let linked: Vec<usize> = used
        .iter()
        .map(|&index| index + 1)
        .filter(|&next| matches!(u.sym(next), "KA" | "IN" | "KO"))
        .collect();
    used.extend(linked);
    let body = content(u, &used, &["BE"]);
    if !body.is_empty() && body.iter().all(|token| GRAMMAR_ONLY.contains(&token.sym)) {
        return None;
    }
    let text = words_of(body);
    let text = text.trim_matches(js::is_space);
    if text.is_empty() {
        said("take a note")
    } else {
        Some(format!("take a note {text}"))
    }
}

// Copy: "इसे कॉपी करो", "जवाब कॉपी कर लो"

pub fn copy(u: &Utterance) -> Option<String> {
    let allowed = [
        "COPY", "THAT", "ANSWER", "KA", "KO", "LAST", "MY", "ME", "ALL", "ON", "TAKE",
    ];
    if !u.has(&["COPY"]) || u.has(&["NO"]) || !accounted(u, &allowed, &[]) {
        return None;
    }
    said(if u.has(&["ANSWER"]) {
        "copy the answer"
    } else {
        "copy that"
    })
}
