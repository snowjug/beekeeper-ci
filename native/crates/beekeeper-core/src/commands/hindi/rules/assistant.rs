//! Rules for talking to the assistant itself: stop, help, circle to search, briefing, repeat and dictation
//! (`rules/assistant.ts`).

use super::super::utterance::{NOISE, Utterance};
use super::common::accounted;

fn said(command: &str) -> Option<String> {
    Some(command.to_string())
}

pub fn stop(u: &Utterance) -> Option<String> {
    if u.toks.iter().all(|token| NOISE.contains(&token.sym)) {
        return None;
    }
    if u.has(&["NEVERMIND"]) {
        let allowed = ["NEVERMIND", "NO", "KA", "ME", "THAT", "ON"];
        return accounted(u, &allowed, &[]).then(|| "never mind".to_string());
    }
    let allowed = [
        "STOPW", "OFF", "QUIET", "CANCEL", "THAT", "ME", "NOW", "KO", "GO",
    ];
    if u.has(&["NO"]) || !accounted(u, &allowed, &[]) {
        return None;
    }
    if u.has(&["QUIET"]) {
        return said("be quiet");
    }
    if u.has(&["CANCEL"]) {
        return said("cancel");
    }
    said("stop")
}

pub fn help(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let asked = ["WHAT", "CAN", "YOU", "ALL", "ME", "I", "SAY", "TELL"];
    if u.has(&["CAN"]) && u.has(&["WHAT"]) && accounted(u, &asked, &[]) {
        if u.has(&["SAY"]) || (u.has(&["I"]) && !u.has(&["YOU"])) {
            return said("what can i say");
        }
        return (u.has(&["YOU"]) || u.has(&["DO"])).then(|| "what can you do".to_string());
    }
    if u.has(&["HELP"]) && accounted(u, &["HELP", "ME", "MY", "KA", "KO", "TELL", "I"], &[]) {
        return said("help");
    }
    if u.has(&["COMMANDS"]) && accounted(u, &["COMMANDS", "TELL", "ME", "ALL", "KA", "MY"], &[]) {
        return said("show commands");
    }
    None
}

/// The words that may stand around "circle" or "circle to search".
const CIRCLE_VERBS: [&str; 9] = [
    "START", "OPEN", "PLAY", "SET", "ME", "KO", "KA", "SEARCH", "TELL",
];

pub fn circle(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let with = |first: &'static str| [&[first], &CIRCLE_VERBS[..]].concat();
    if u.has(&["CIRCLETOSEARCH"]) && accounted(u, &with("CIRCLETOSEARCH"), &[]) {
        return said("circle to search");
    }
    if u.has(&["CIRCLE"]) && u.has(&["SEARCH"]) && accounted(u, &with("CIRCLE"), &[]) {
        return said("circle to search");
    }
    if u.has(&["CIRCLE"]) && u.has(&["THAT"]) && accounted(u, &["CIRCLE", "THAT", "ME", "KO"], &[])
    {
        return said("circle this");
    }
    let search = [
        "SCREEN", "SEARCH", "ON", "KO", "KA", "ME", "MY", "THAT", "IN",
    ];
    if u.has(&["SCREEN"]) && u.has(&["SEARCH"]) && accounted(u, &search, &[]) {
        return said("search my screen");
    }
    let what = ["SCREEN", "WHAT", "ON", "IN", "KA", "MY", "TELL", "ME"];
    if u.has(&["SCREEN"]) && u.has(&["WHAT"]) && accounted(u, &what, &[]) {
        return said("what's on my screen");
    }
    None
}

pub fn briefing(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    if u.has(&["GREET"]) && accounted(u, &["GREET", "ME"], &[]) {
        return said("good morning");
    }
    let framing = [
        "BRIEFING", "TELL", "PLAY", "ME", "MY", "KA", "KO", "NOW", "TODAY", "MORNING", "NEW",
    ];
    if u.has(&["BRIEFING"]) && accounted(u, &framing, &[]) {
        return said("give me my briefing");
    }
    let day = [
        "DAY", "HOW", "MY", "TODAY", "KA", "FUT", "NOW", "ME", "WHAT",
    ];
    let asks = u.has(&["DAY"]) && u.has(&["HOW"]) && accounted(u, &day, &[]);
    asks.then(|| "what does my day look like".to_string())
}

pub fn repeat(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let framing = [
        "THAT", "AGAIN", "ME", "KO", "KA", "TELL", "SAY", "PLAY", "ON", "ANSWER",
    ];
    if u.has(&["REPEAT"]) && accounted(u, &[&["REPEAT"], &framing[..]].concat(), &[]) {
        return said("repeat that");
    }
    if u.has(&["AGAIN"]) && u.has(&["TELL", "SAY", "PLAY"]) && accounted(u, &framing, &[]) {
        return said("repeat that");
    }
    let asks =
        u.has(&["WHAT"]) && u.has(&["SAY"]) && accounted(u, &["WHAT", "SAY", "YOU", "THAT"], &[]);
    asks.then(|| "what did you say".to_string())
}

/// The words that may stand around dictation.
const DICTATION_FRAME: [&str; 12] = [
    "START", "OPEN", "PLAY", "SET", "MODE", "ME", "MY", "KA", "KO", "ON", "NOW", "PUT",
];

pub fn dictate(u: &Utterance) -> Option<String> {
    if u.has(&["NO", "PAST"]) {
        return None;
    }
    let with = |words: &[&'static str]| [words, &DICTATION_FRAME[..]].concat();
    if u.has(&["DICTATE"]) && accounted(u, &with(&["DICTATE"]), &[]) {
        return said("start dictation");
    }
    if u.has(&["VOICE"]) && u.has(&["TYPE"]) && accounted(u, &with(&["VOICE", "TYPE"]), &[]) {
        return said("voice typing");
    }
    let spoken = ["TYPE", "WRITE", "SAY", "I", "THAT", "ME"];
    if !u.has(&["TYPE", "WRITE"]) || !u.has(&["SAY"]) || !accounted(u, &spoken, &[]) {
        return None;
    }
    said(if u.has(&["I"]) {
        "type what i say"
    } else {
        "start dictation"
    })
}
