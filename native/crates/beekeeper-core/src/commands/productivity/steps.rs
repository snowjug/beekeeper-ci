//! Whether something to be done follows a "then", and whether a request is in several steps: `stepFollows`,
//! `inSeveralSteps` and `wantsAction` of `src/shared/hive/intent.ts`.

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::commands::time::{regex, word_at};

const FILLER: &[&[&str]] = &[
    &["hey", "beekeeper"],
    &["ok", "beekeeper"],
    &["okay", "beekeeper"],
    &["beekeeper"],
    &["please"],
    &["kindly"],
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["i", "want", "you", "to"],
    &["i", "need", "you", "to"],
    &["i", "'d", "like", "you", "to"],
    &["i", "would", "like", "you", "to"],
    &["go", "ahead", "and"],
    &["just"],
    &["also"],
    &["now"],
];

/// Verbs that, first in a request, ask for something to be done on the PC.
const ACTIONS: &[&str] = &[
    "open", "launch", "start", "run", "close", "quit", "find", "locate", "look", "send", "email",
    "e-mail", "mail", "forward", "reply", "attach", "share", "set", "change", "turn", "switch",
    "toggle", "enable", "disable", "play", "pause", "mute", "unmute", "raise", "lower", "increase",
    "decrease", "copy", "paste", "save", "delete", "remove", "clear", "empty", "rename", "move",
    "remind", "schedule", "add", "note", "show", "list", "read", "check", "take", "lock",
    "restart", "shutdown", "sleep", "minimize", "maximize", "organize", "sort", "download",
    "upload", "print", "book", "call", "text", "message", "tell",
];

/// Verbs that count only next to something on the PC.
const MAKING: &[&str] = &["write", "compose", "draft", "create", "make"];

const THINGS: &[&str] = &[
    "email", "e-mail", "mail", "message", "file", "folder", "note", "notes", "reminder", "timer",
    "alarm", "document", "doc", "report",
];

/// Verbs that work an app on the screen.
const DESKTOP: &[&str] = &[
    "click",
    "double-click",
    "right-click",
    "doubleclick",
    "rightclick",
    "tap",
    "press",
    "type",
    "scroll",
    "drag",
    "hover",
];
const CLICK_KINDS: &[&str] = &["double", "triple", "single", "left", "right", "middle"];
const CLICKS: &[&str] = &["click", "tap"];

const QUESTIONS: &[&str] = &[
    "what",
    "what's",
    "whats",
    "who",
    "whom",
    "whose",
    "why",
    "how",
    "when",
    "where",
    "which",
    "is",
    "are",
    "was",
    "were",
    "do",
    "does",
    "did",
    "explain",
    "define",
    "describe",
    "translate",
];

/// Where a screen step is done, said first: "in Edge click the address bar".
const PLACES: &[&str] = &["in", "inside", "on", "within"];
/// How far into a request the verb may come after such a word.
const MAX_WORDS_TO_VERB: usize = 6;

const SCREEN_THINGS: &[&str] = &["screen", "window", "desktop", "monitor", "display"];
/// The things on a screen that "this window" or "my screen" means.
const ON_SCREEN: &[&str] = &[
    "screen",
    "window",
    "page",
    "webpage",
    "tab",
    "desktop",
    "display",
    "monitor",
    "dialog",
    "app",
    "application",
    "site",
    "website",
];
const THIS_ONE: &[&str] = &["this", "that", "my", "current", "active"];
const SUMMING: &[&str] = &["summarise", "summarize", "recap"];
/// The parts of an app that a person points at.
const PARTS: &[&str] = &[
    "button",
    "buttons",
    "menu",
    "menus",
    "field",
    "fields",
    "icon",
    "icons",
    "tab",
    "tabs",
    "link",
    "links",
    "checkbox",
    "checkboxes",
    "option",
    "options",
    "control",
    "controls",
    "toolbar",
    "dropdown",
    "textbox",
    "slider",
];

static SEQUENCE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?<![A-Za-z0-9_])(?:and then|then|after that|afterwards|after which|next)(?![A-Za-z0-9_])",
    )
});
static STEPS_APART: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?<![A-Za-z0-9_])(?:and then|then|after that|afterwards|after which)(?![A-Za-z0-9_])")
});
static APOSTROPHE: LazyLock<Regex> = LazyLock::new(|| regex(r"([A-Za-z0-9_])'([A-Za-z0-9_])"));
static WORD: LazyLock<Regex> = LazyLock::new(|| regex(r"[a-z0-9]+(?:-[a-z0-9]+)*|'[a-z]+"));

/// A verb that is also a noun: "press releases", "type of pasta" are not steps on a screen.
fn not_a_step(verb: &str, next: &str) -> bool {
    match verb {
        "press" => matches!(
            next,
            "release" | "releases" | "conference" | "conferences" | "freedom" | "secretary"
        ),
        "type" => next == "of",
        _ => false,
    }
}

fn is_screen_step(words: &[String], at: usize) -> bool {
    let Some(verb) = words.get(at).map(String::as_str) else {
        return false;
    };
    let next = words.get(at + 1).map(String::as_str);
    if CLICK_KINDS.contains(&verb) && next.is_some_and(|next| CLICKS.contains(&next)) {
        return true;
    }
    DESKTOP.contains(&verb) && next.is_none_or(|next| !not_a_step(verb, next))
}

fn is_step(words: &[String], at: usize) -> bool {
    let word = word_at(words, at);
    ACTIONS.contains(&word)
        || (MAKING.contains(&word) && words.iter().any(|w| THINGS.contains(&w.as_str())))
        || is_screen_step(words, at)
}

fn words_of(text: &str) -> Vec<String> {
    let quoted = text.to_lowercase().replace(['“', '”', '"'], " ");
    let split = APOSTROPHE.replace_all(&quoted, "$1 '$2");
    WORD.find_iter(split.as_ref())
        .filter_map(Result::ok)
        .map(|m| m.as_str().to_string())
        .collect()
}

fn without_filler(words: &[String]) -> &[String] {
    let mut rest = words;
    while let Some(filler) = FILLER
        .iter()
        .find(|filler| rest.len() >= filler.len() && filler.iter().zip(rest).all(|(f, w)| f == w))
    {
        rest = &rest[filler.len()..];
    }
    rest
}

/// "show the recipe then find milk", and not "find back then in my notes".
pub(super) fn step_follows(text: &str) -> bool {
    let lower = text.to_lowercase();
    STEPS_APART
        .find_iter(&lower)
        .filter_map(Result::ok)
        .any(|apart| is_step(without_filler(&words_of(&lower[apart.end()..])), 0))
}

/// "this window", "my screen", "the current page"; with `plain_the`, "the page" too.
fn about_this_screen(words: &[String], plain_the: bool) -> bool {
    words.iter().enumerate().any(|(at, word)| {
        let word = word.as_str();
        let next = word_at(words, at + 1);
        let after = word_at(words, at + 2);
        let this = (THIS_ONE.contains(&word) || (plain_the && word == "the"))
            && (ON_SCREEN.contains(&next)
                || (matches!(next, "current" | "active") && ON_SCREEN.contains(&after)));
        // "what is on the screen": the screen itself is one.
        let the_screen = matches!(word, "on" | "in")
            && next == "the"
            && matches!(after, "screen" | "desktop" | "monitor" | "display");
        this || the_screen
    })
}

/// A request about what is on the screen, to be shown on it or to be guided through an app.
fn asks_about_screen(words: &[String]) -> bool {
    let first = word_at(words, 0);
    let second = word_at(words, 1);
    if first.is_empty() {
        return false;
    }
    if SUMMING.contains(&first) || (first == "sum" && second == "up") {
        return about_this_screen(words, true);
    }
    let guided = (first == "walk" && second == "me" && word_at(words, 2) == "through")
        || (first == "guide" && second == "me");
    let points_at_part = words.iter().any(|word| PARTS.contains(&word.as_str()));
    if guided || (matches!(first, "highlight" | "point") && points_at_part) {
        return true;
    }
    QUESTIONS.contains(&first)
        && (about_this_screen(words, false) || (first == "where" && points_at_part))
}

/// Whether a request asks for something to be done, and is no question or chat.
fn wants_action(text: &str) -> bool {
    let all = words_of(text);
    let words = without_filler(&all);
    let first = word_at(words, 0);
    if first.is_empty() {
        return false;
    }
    if first == "describe" && words.iter().any(|w| SCREEN_THINGS.contains(&w.as_str())) {
        return true;
    }
    if asks_about_screen(words) {
        return true;
    }
    if QUESTIONS.contains(&first) || (first == "tell" && word_at(words, 1) == "me") {
        return false;
    }
    if is_step(words, 0) {
        return true;
    }
    if PLACES.contains(&first)
        && (1..words.len().min(MAX_WORDS_TO_VERB + 1)).any(|at| is_screen_step(words, at))
    {
        return true;
    }
    SEQUENCE.is_match(&text.to_lowercase()).unwrap_or(false)
        && (0..words.len()).any(|at| is_step(words, at))
}

/// `inSeveralSteps`: words on both sides of a "then", or a request with a second verb after an "and".
fn said_in_steps(text: &str) -> bool {
    let lower = text.to_lowercase();
    let both_sides = STEPS_APART
        .find_iter(&lower)
        .filter_map(Result::ok)
        .any(|apart| {
            !words_of(&lower[..apart.start()]).is_empty()
                && !words_of(&lower[apart.end()..]).is_empty()
        });
    if both_sides {
        return true;
    }
    if !wants_action(text) {
        return false;
    }
    let all = words_of(text);
    let words = without_filler(&all);
    words
        .iter()
        .enumerate()
        .any(|(at, word)| word == "and" && is_step(without_filler(&words[at + 1..]), 0))
}

/// Whether a step depends on what is found out first ("if it will rain remind me …", "check the battery and if it is
/// low …", "turn it down if it is loud"): it may not be done before that is seen.
pub fn on_a_condition(text: &str) -> bool {
    let all = words_of(text);
    let words = without_filler(&all);
    words.iter().enumerate().any(|(at, word)| {
        if word != "if" && word != "unless" {
            return false;
        }
        let step_from = |from: usize| (from..words.len()).any(|step| is_step(words, step));
        match at {
            // "if it rains remind me": the step follows the condition.
            0 => step_from(3),
            _ => {
                (words[at - 1] == "and" && step_from(at + 2))
                    || (words.len() > at + 2 && wants_action(text))
            }
        }
    })
}

/// Whether a request is to be done step by step: `inSeveralSteps`, or a step on a condition.
pub fn in_several_steps(text: &str) -> bool {
    said_in_steps(text) || on_a_condition(text)
}
