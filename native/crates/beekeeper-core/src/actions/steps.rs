//! "search for cats and close Discord": the search, and the step that it goes on to (`searchAndStep`, `searchOnly` of
//! `assistantService.ts`).

use std::time::Instant;

use serde_json::{Value, json};

use super::{Outcome, Run, answer, answer_text, changes};
use crate::apps::{normalize_app_name, rank_apps};
use crate::commands::normalize::normalize;
use crate::commands::this_pc::{keeps_said, mask_quotes};
use crate::commands::web::js::{self, patterns};
use crate::commands::web::{asks_how, split_step};
use crate::commands::{self, Context, Intent, Turn};
use crate::processes::match_processes;

/// The commands that only search the web, which a step said after them does not belong to.
const SEARCHES_THE_WEB: [&str; 2] = ["web-search", "youtube"];
/// Commands whose words stay on this PC (`KEPT_FROM_MODELS`): a step of theirs is never searched for.
const KEPT_FROM_MODELS: [&str; 26] = [
    "alarm",
    "clipboard-history",
    "find-duplicates",
    "found-file",
    "notch-agents",
    "notch-answer-agent",
    "notch-clear-notifications",
    "notch-clear-shelf",
    "notch-dismiss-notification",
    "notch-notifications",
    "notch-open-file",
    "notch-open-notification",
    "notch-remove-file",
    "notch-restore-notifications",
    "notch-restore-shelf",
    "notch-shelf",
    "notch-show-agent",
    "notes",
    "organize-files",
    "reminder",
    "rename-files",
    "search-everything",
    "search-files",
    "suggest-organization",
    "summarize-document",
    "undo-file-changes",
];
/// From this score a command is meant after a search, one that asks for what it is missing ("set a timer") too; a guess
/// at an app's name scores less.
const MEANT_STEP: f64 = 0.7;
/// From this score an installed app is the one that was named.
const APP_MATCH: f64 = 0.75;
/// The most commands of one request that are done in turn here; longer ones are a model's.
const MOST_STEPS: usize = 3;

patterns! {
    // A step whose object is what the search found ("email them to sam"): the search and that step are one request.
    OF_WHAT_WAS_FOUND = r"(?i)^[\w-]+(?:\s+(?:me|us))?(?:\s+(?:all|both|some|a\s+copy)(?:\s+of)?)?(?:\s+(?:about|to|with|on))?\s+(?:it|them|those|these|(?:that|this)(?!\s+(?:window|app|tab|pc|computer|screen|timer|alarm|reminder|note|stopwatch|volume|brightness|sound|music|song|video|track)\b)|the\s+(?:(?:first|second|third|top|best|last)\s+)?(?:results?|ones?|links?|pages?))\b";
    // Where one command may end and the next begin. The regex's `\b` is ASCII only, so Devanagari joins go by spaces.
    JOINS = r"(?i)\s*(?:,\s*)?\b(?:and then|and also|after that|then|and|aur phir|aur|phir uske baad|uske baad|phir)\b\s*|\s+(?:और फिर|उसके बाद|और|फिर)\s+|\s*;\s*";
    // "pehle mute karo phir lock karo": "first" only says the order.
    FIRST = r"(?i)^(?:first|pehle|pahle|पहले)\s+";
    // A search and then what to do with what it found ("… and open it").
    THEN_OPEN = r"(?i)^(.+?)\s*(?:,\s*)?\b(?:and then|and also|after that|then|and)\s+((?:open|show|reveal|launch|start)\s+.+)$";
}

/// Whether a rewriting of Hindi says things to open, one by one ("open youtube and open github.com").
pub(super) fn opens_each(english: &str) -> bool {
    let parts: Vec<&str> = english.split(" and ").collect();
    parts.len() > 1 && parts.iter().all(|part| part.starts_with("open "))
}

/// "mute and lock my pc", "close Discord and open Spotify": the commands of a request that no one command reads whole,
/// each with its words. None unless every part is a command of its own (a model takes what is left).
pub(super) fn in_turn(
    text: &str,
    intent: Option<&Intent>,
    context: &Context,
    run: &Run,
) -> Option<Vec<(String, Intent)>> {
    let steps = commands_in_turn(text, intent, context, |step| names_an_app(step, run))?;
    // An app's name may hold "and": the button of "Chrome & lock" says "open chrome and lock", which is that app.
    if intent.is_some_and(|whole| is_an_app(whole, run)) {
        return None;
    }
    Some(steps)
}

/// The whole request names an installed app, as it stands.
fn is_an_app(whole: &Intent, run: &Run) -> bool {
    let Some(query) = whole.slots.get("query").and_then(Value::as_str) else {
        return false;
    };
    let key = normalize_app_name(query);
    matches!(whole.id, "open-app" | "close-app")
        && run
            .platform
            .installed_apps()
            .is_ok_and(|apps| apps.iter().any(|app| app.key == key))
}

/// The parts of `text` that joins separate, with none read inside a quoted span: the mask keeps every byte's place.
fn joined(text: &str) -> Vec<&str> {
    let mut from = 0;
    let mut parts = Vec::new();
    for (start, end) in js::match_all(&JOINS, &mask_quotes(text)) {
        parts.push(&text[from..start]);
        from = end;
    }
    parts.push(&text[from..]);
    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// `in_turn` without running anything; `has_app` says whether an app of this PC has the name that a step only guesses
/// at.
pub fn commands_in_turn(
    text: &str,
    intent: Option<&Intent>,
    context: &Context,
    has_app: impl Fn(&Intent) -> bool,
) -> Option<Vec<(String, Intent)>> {
    let parts = joined(text);
    if !(2..=MOST_STEPS).contains(&parts.len()) {
        return None;
    }
    let keeps = keeps_said(text);
    let steps: Vec<(String, Intent)> = parts
        .into_iter()
        .enumerate()
        .map(|(at, part)| {
            let part = match at {
                0 => js::replace_first(&FIRST, part, ""),
                _ => part.to_string(),
            };
            // Hindi and Hinglish are read in their English rewriting, as a whole request is.
            let (step, english) = commands::natural::understand_naturally(&part, context);
            let step = step?;
            // A guess at an app's name only when an app has it; no search engine is told words that stay here.
            let guess = matches!(step.id, "open-app" | "close-app") && step.score < 0.9;
            let meant = if guess {
                has_app(&step)
            } else {
                step.score >= MEANT_STEP
            };
            (meant && !(keeps && SEARCHES_THE_WEB.contains(&step.id)))
                .then(|| (english.unwrap_or(part), step))
        })
        .collect::<Option<_>>()?;
    // A command that read the whole request is left whole (a note's words). One that read only one of its parts, as a
    // timer does ("set a timer for 5 minutes and mute"), leaves the rest out: each part is done. A search that read the
    // whole ("search for cats and mute and lock my pc") took the commands after it into its words: each is done too,
    // unless a how-to makes it one question.
    let search_first = |whole: &Intent| {
        SEARCHES_THE_WEB.contains(&whole.id)
            && steps.first().is_some_and(|(_, first)| first.id == whole.id)
            && steps[1..]
                .iter()
                .all(|(_, step)| !SEARCHES_THE_WEB.contains(&step.id))
            && !asks_how(&normalize(&mask_quotes(&steps[0].0)).text)
    };
    let whole_read = intent.is_some_and(|whole| {
        whole.score >= MEANT_STEP
            && !search_first(whole)
            && !steps
                .iter()
                .any(|(_, step)| step.id == whole.id && step.slots == whole.slots)
    });
    (!whole_read).then_some(steps)
}

/// What several commands in turn came to.
pub(super) struct InTurn {
    pub outcome: Outcome,
    /// The step whose turn it is: the first that asks something, else the last that ran. None when none did.
    pub turn: Option<usize>,
    /// What "copy that" means after them: the latest answer of a step.
    pub answer: Option<String>,
    /// How each step that began went, with its milliseconds, for a saved workflow's history.
    pub went: Vec<(&'static str, u64)>,
}

/// Each command in turn, until one is ended ("stop", Esc), each done by `perform`: `answer`, which a recording notes,
/// or without it.
pub(super) fn one_by_one(
    steps: &[(String, Intent)],
    run: &Run,
    perform: fn(&str, Option<&Intent>, &Run) -> Outcome,
) -> InTurn {
    let mut all = Outcome::default();
    let mut speech = Vec::new();
    let mut ran = None;
    let mut question = None;
    let mut said = None;
    let mut last_answer = run.last_answer.clone();
    let mut went = Vec::new();
    let started = Instant::now();
    for (at, (words, intent)) in steps.iter().enumerate() {
        if run.ticket.ended() {
            break;
        }
        // What a step starts, a timer say, starts as the step is reached, after those before it.
        let since = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
        let later = Context {
            now: run.context.now.saturating_add(since),
            ..*run.context
        };
        // "copy that" in a later step means what an earlier one answered.
        let now = Run {
            context: &later,
            last_answer: last_answer.clone(),
            ..*run
        };
        let refused = (run.read_only)() && changes(intent.id, &intent.slots);
        let began = Instant::now();
        let done = perform(words, Some(intent), &now);
        went.push((
            went_as(refused, run.ticket.ended(), &done.cards),
            u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
        ));
        // What a stop cut short, or read-only mode refused, is nothing that a follow-up points at.
        if !refused && !run.ticket.ended() {
            ran = Some(at);
        }
        if done.cards.iter().any(|card| card["sensitive"] == true) {
            (last_answer, said) = (None, None);
        } else if let Some(text) = answer_text(&done.cards) {
            (last_answer, said) = (Some(text.clone()), Some(text));
        }
        all.cards.extend(done.cards);
        speech.extend(done.speech);
        all.pin |= done.pin;
        all.keeps_here |= done.keeps_here;
        all.auto_close_ms = done.auto_close_ms;
        all.close_now = done.close_now;
        all.aside = done.aside;
        if question.is_none() && asks(done.context.as_ref()) {
            question = Some((at, done.context.clone()));
        }
        all.context = done.context;
        if intent.id == "stop" {
            // "stop" ends what the steps before it asked, and the bar with them.
            (question, all.pin) = (None, false);
        }
    }
    // A stop that left some undone says so.
    let undone = run.ticket.ended()
        && steps
            .iter()
            .skip(ran.map_or(0, |at| at + 1))
            .any(|(_, step)| step.id != "stop");
    if undone {
        let card = run.status("neutral", "stop", "Stopped", Some("The rest was not done."));
        all.cards.push(card);
    }
    // A question of an earlier step is what the next words answer, and keeps the bar.
    let mut turn = ran;
    if let Some((at, context)) = question {
        (turn, all.context) = (Some(at), context);
    }
    all.close_now &= !all.pin;
    all.speech = (!speech.is_empty()).then(|| speech.join(" "));
    InTurn {
        outcome: all,
        turn,
        answer: said,
        went,
    }
}

/// How a step went, in the history's words (`STEP_RESULTS`).
fn went_as(refused: bool, ended: bool, cards: &[Value]) -> &'static str {
    let failed = || {
        cards
            .iter()
            .any(|card| matches!(card["tone"].as_str(), Some("warning" | "error")))
    };
    if refused {
        "denied"
    } else if ended {
        "stopped"
    } else if failed() {
        "failed"
    } else {
        "done"
    }
}

/// Whether a step waits for more words or a button.
pub(super) fn asks(context: Option<&Value>) -> bool {
    context.is_some_and(|context| {
        context.get("awaiting").is_some() || context.get("chooseFrom").is_some()
    })
}

/// A search and the step that it goes on to.
pub(super) struct Compound {
    search: Intent,
    pub step: Intent,
    /// The words of a step that is not done, nor searched for.
    unrun: Option<String>,
}

impl Compound {
    /// Whether the step is meant: a guess at an app's name only when an app that runs or is installed has it.
    pub fn is_meant(&self, run: &Run) -> bool {
        self.unrun.is_some() || self.step.score >= MEANT_STEP || names_an_app(&self.step, run)
    }
}

/// A step that only adds something here (a note, a reminder, a timer, an alarm), and deletes, clears or stops nothing:
/// it is done wherever it stands.
fn adds_here(step: &Intent) -> bool {
    let action = step.slots.get("action");
    match step.id {
        "notes" => action.and_then(Value::as_str) == Some("add"),
        "timer" => action.and_then(Value::as_str) == Some("start"),
        // The other actions of reminders and alarms say which one ("list", "cancel").
        "reminder" | "alarm" => action.is_none(),
        _ => false,
    }
}

/// The search and its step, when the words are both and the step is a command. A step that only adds something here
/// (a note, a reminder) is always done. Any other step is left in the search after a how-to and only "and" ("how to set
/// a timer and lock my computer"), or when it speaks of what was found; one whose words stay on this PC is then not
/// done, and not searched for either.
pub(super) fn search_and_step(
    text: &str,
    intent: Option<&Intent>,
    context: &Context,
) -> Option<Compound> {
    // A search, and then a step; "search … take a note …" is read as a look in the notes too, and is such a sentence.
    let looks_in_notes = |intent: &Intent| intent.id == "notes" && intent.slots["action"] == "list";
    if intent
        .is_some_and(|intent| !SEARCHES_THE_WEB.contains(&intent.id) && !looks_in_notes(intent))
    {
        return None;
    }
    let split = split_step(text)?;
    if keeps_said(text) {
        return None;
    }
    // More than one command after the search ("… and set a timer and mute"): each is done in turn instead.
    let tail = joined(split.step);
    let a_command =
        |part: &&str| commands::parse(part, context).is_some_and(|one| one.score >= MEANT_STEP);
    if tail.len() > 1 && tail.iter().all(a_command) {
        return None;
    }
    let search = commands::parse(split.head, context)?;
    let step = commands::parse(split.step, context)?;
    if !SEARCHES_THE_WEB.contains(&search.id) || SEARCHES_THE_WEB.contains(&step.id) {
        return None;
    }
    let refers = js::test(&OF_WHAT_WAS_FOUND, &normalize(split.step).text);
    // A quoted title ("How to Train Your Dragon") asks no how.
    let how_to = split.bare && asks_how(&mask_quotes(&normalize(split.head).text));
    let one_request = !adds_here(&step) && (how_to || refers);
    // A timer's words stay here too: it may be given a name.
    if one_request && !KEPT_FROM_MODELS.contains(&step.id) && step.id != "timer" {
        return None;
    }
    Some(Compound {
        search,
        step,
        unrun: one_request.then(|| split.step.to_string()),
    })
}

/// A program's name without spaces, marks and case: "Acme Tool" runs as "acmetool".
fn bare(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(|&c| !(c.is_whitespace() || matches!(c, '.' | '_' | '-')))
        .collect()
}

/// Whether a guess at an app's name means an app that runs or is installed.
fn names_an_app(step: &Intent, run: &Run) -> bool {
    if !matches!(step.id, "close-app" | "open-app") {
        return false;
    }
    let Some(query) = step.slots.get("query").and_then(Value::as_str) else {
        return false;
    };
    // A program that runs can be closed, listed in the Start menu or not, but only by its own name.
    if step.id == "close-app"
        && run.platform.open_windows().is_ok_and(|windows| {
            match_processes(query, &windows, std::process::id())
                .matches
                .iter()
                .any(|one| bare(&one.name) == bare(query))
        })
    {
        return true;
    }
    run.platform.installed_apps().is_ok_and(|apps| {
        rank_apps(query, &apps, 1)
            .first()
            .is_some_and(|best| best.score >= APP_MATCH)
    })
}

pub(super) fn search_then_step(text: &str, compound: &Compound, run: &Run) -> Outcome {
    let found = answer(text, Some(&compound.search), run);
    if run.ticket.ended() {
        return found;
    }
    if let Some(rest) = &compound.unrun {
        return only_searched(found, rest, run);
    }
    let done = answer(text, Some(&compound.step), run);
    let speech: Vec<String> = [found.speech, done.speech].into_iter().flatten().collect();
    let mut cards = found.cards;
    cards.extend(done.cards);
    Outcome {
        cards,
        speech: (!speech.is_empty()).then(|| speech.join(" ")),
        pin: found.pin || done.pin,
        auto_close_ms: done.auto_close_ms,
        close_now: done.close_now,
        aside: done.aside,
        context: done.context,
        keeps_here: found.keeps_here || done.keeps_here,
    }
}

/// A file search that goes on to open or show what it finds ("find files named budget and open it"): the search's
/// words and command, and what follows.
pub(super) struct SearchOpen<'t> {
    head: &'t str,
    search: Intent,
    follow: &'t str,
}

pub(super) fn search_and_open<'t>(text: &'t str, context: &Context) -> Option<SearchOpen<'t>> {
    // An "and open" inside a quoted title is part of the title; the mask keeps every byte's place.
    let masked = mask_quotes(text);
    let groups = js::captures(&THEN_OPEN, &masked)?;
    let (head, follow) = (
        &text[..groups[1]?.len()],
        &text[text.len() - groups[2]?.len()..],
    );
    let search = commands::parse(head, context).filter(|intent| intent.id == "search-files")?;
    let listed = json!({ "found": [{ "path": "a", "kind": "file" }] });
    read_of_list(follow, listed, context)?;
    Some(SearchOpen {
        head,
        search,
        follow,
    })
}

/// `words` read as the next request after a search that showed `listed`; only what opens or shows an entry of it.
fn read_of_list(words: &str, listed: Value, context: &Context) -> Option<Intent> {
    let turns = [Turn {
        command_id: Some("search-files".to_string()),
        context: listed,
        at: context.now,
        ..Turn::default()
    }];
    let after = Context {
        now: context.now,
        zone: context.zone,
        heard: context.heard,
        turns: &turns,
    };
    commands::parse(words, &after).filter(|intent| intent.id == "found-file")
}

/// The search, then what the rest names of what it found; "it" only when it found one. The command whose turn it is.
pub(super) fn search_then_open(asked: SearchOpen, run: &Run) -> (Outcome, Intent) {
    let mut found = answer(asked.head, Some(&asked.search), run);
    if run.ticket.ended() {
        return (found, asked.search);
    }
    let listed = found.context.clone().unwrap_or_default();
    let count = listed["found"].as_array().map_or(0, Vec::len);
    let Some(open) = read_of_list(asked.follow, listed, run.context) else {
        if count > 1 {
            found.speech = Some(format!(
                "I found {count} matches. Say \"open 1\", or the number of the one you want."
            ));
        }
        return (found, asked.search);
    };
    let then = answer(asked.follow, Some(&open), run);
    if then.cards.iter().any(|card| card["tone"] == "success") {
        found.speech = Some("I found it and opened it.".to_string());
        if open.slots["action"] == "reveal" || open.slots["entry"]["kind"] == "folder" {
            found.speech = Some("I found it and showed it in its folder.".to_string());
        }
    }
    found.cards.extend(then.cards);
    found.context = then.context.or(found.context);
    (found, open)
}

/// The search, with a card that says the rest of the sentence was not done.
fn only_searched(mut found: Outcome, rest: &str, run: &Run) -> Outcome {
    found.cards.push(run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "warning",
            "title": "I only searched",
            "detail": format!("I did not do \"{rest}\". Ask for it on its own."),
        }),
    ));
    found.pin = true;
    found
}

/// "open google and search for cats and email them to sam", with nothing here to take the whole: the search is made
/// with its own words, and the rest is said not to be done. None when the words are no search that goes on to more.
pub(super) fn search_only(text: &str, run: &Run) -> Option<Outcome> {
    let split = split_step(text)?;
    let search = commands::parse(split.head, run.context)?;
    if !SEARCHES_THE_WEB.contains(&search.id) {
        return None;
    }
    let found = answer(split.head, Some(&search), run);
    Some(only_searched(found, split.step, run))
}
