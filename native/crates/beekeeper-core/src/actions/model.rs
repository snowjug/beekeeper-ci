//! What no command takes is put to the user's model (`crate::smart`), and what it calls is done as the commands do it:
//! by the same actions, with their confirmations and read-only mode, each as soon as the model has said it.

use serde_json::{Value, json};

use super::{Outcome, Run, answer, lock, web};
use crate::commands::Intent;
use crate::commands::this_pc::keeps_said;
use crate::context::Snapshot;
use crate::llm::{self, Provider};
use crate::smart::{self, Reply, tools};

/// A model that runs away is stopped after this many calls.
const MAX_CALLS: usize = 5;
/// The longest answer that is spoken, in characters.
const MAX_SPOKEN: usize = 600;
/// Calls that send words off this PC.
const SENDS_WORDS: [&str; 3] = ["open-website", "web-search", "youtube"];

enum Answered {
    Done(Box<(Outcome, Option<Intent>)>),
    /// The model had nothing to say or do: the words were no request to it.
    Nothing,
    Failed,
}

fn done_with(outcome: Outcome, intent: Option<Intent>) -> Answered {
    Answered::Done(Box::new((outcome, intent)))
}

/// The model's answer, with the intent of its last call; or what becomes of a request that no command read, when there
/// is no model or it had nothing for it.
pub(super) fn or_fallback(text: &str, settings: &Value, run: &Run) -> (Outcome, Option<Intent>) {
    let platform = run.platform;
    let providers = llm::providers(
        settings,
        |name, address| platform.model_key(name, address),
        platform.own_model(),
    );
    // Words about the user's own things go to no model off this PC.
    let private = keeps_said(text);
    let mut failed = false;
    for provider in providers
        .iter()
        .filter(|provider| provider.local || !private)
        .take(2)
    {
        match ask(provider, text, run) {
            Answered::Done(done) => return *done,
            Answered::Nothing => return (web::fallback(text, run), None),
            Answered::Failed => failed = true,
        }
    }
    let mut outcome = web::fallback(text, run);
    if failed && !run.ticket.ended() {
        let card = run.status(
            "warning",
            "warning",
            "Your model did not answer",
            Some("Check it in Settings > AI."),
        );
        outcome.cards.insert(0, card);
    }
    (outcome, None)
}

fn ask(provider: &Provider, text: &str, run: &Run) -> Answered {
    let now = run.context.zone.local(run.context.now);
    let now = now.format("%A %Y-%m-%d %H:%M").to_string();
    let front = run.platform.front_app();
    let snapshot = Snapshot::take(front.as_deref(), &lock(run.recent));
    let post = smart::request(provider, text, &now, &snapshot);
    let mut reply = Reply::default();
    let mut done = Vec::new();
    let sent = run.platform.post_lines(&post, &mut |line| {
        for call in reply.line(line) {
            act(call, text, run, &mut done);
        }
        !run.ticket.ended()
    });
    if run.ticket.ended() {
        return done_with(Outcome::default(), None);
    }
    let answered = sent.is_ok_and(|status| (200..300).contains(&status));
    if answered {
        for call in reply.finish() {
            act(call, text, run, &mut done);
        }
    }
    if !done.is_empty() {
        return merged(done);
    }
    match reply.answer() {
        _ if !answered => Answered::Failed,
        Some(words) => done_with(said(provider, &words, run), None),
        None => Answered::Nothing,
    }
}

/// Does a call, once: the same one again is not done twice.
fn act((name, args): (String, Value), text: &str, run: &Run, done: &mut Vec<(Intent, Outcome)>) {
    if done.len() >= MAX_CALLS || run.ticket.ended() {
        return;
    }
    let Some(intent) = tools::intent(&name, &args, run.context) else {
        return;
    };
    let again = done
        .iter()
        .any(|(earlier, _)| earlier.id == intent.id && earlier.slots == intent.slots);
    let private = SENDS_WORDS.contains(&intent.id)
        && (keeps_said(text) || intent.slots["query"].as_str().is_some_and(keeps_said));
    // Questions that stay on this PC leave it only when the request asks for the web, not when the model would rather
    // look one up (c-sec 072652 F1).
    let sends = match intent.id {
        "web-search" | "youtube" => true,
        "open-website" => intent.slots["url"].as_str().is_some_and(has_path),
        _ => false,
    };
    if again || private || (run.local_only && sends && !asks_the_web(text)) {
        return;
    }
    let outcome = answer(text, Some(&intent), run);
    done.push((intent, outcome));
}

fn has_path(url: &str) -> bool {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .is_some_and(|(_, path)| !path.is_empty())
}

/// Whether the request itself asks for something from the web: it names it, or says to play or watch something.
fn asks_the_web(text: &str) -> bool {
    const NAMED: [&str; 20] = [
        "search",
        "google",
        "bing",
        "youtube",
        "website",
        "khoj",
        "dhund",
        "dhoond",
        "chalao",
        "bajao",
        "sunao",
        "खोज",
        "ढूंढ",
        "ढूँढ",
        "सर्च",
        "गूगल",
        "यूट्यूब",
        "चलाओ",
        "बजाओ",
        "सुनाओ",
    ];
    let text = text.to_lowercase();
    if ["you tube", "look up"]
        .iter()
        .any(|said| text.contains(said))
    {
        return true;
    }
    text.split([',', ';', ':', '.', '!', '?', '।'])
        .any(|clause| {
            let words: Vec<&str> = clause.split_whitespace().collect();
            words.iter().enumerate().any(|(at, word)| {
                NAMED.iter().any(|name| word.starts_with(name))
                    // Said as a command, not as in "the part he played".
                    || (matches!(*word, "play" | "watch")
                        && (at == 0 || matches!(words[at - 1], "and" | "then" | "please" | "you")))
            })
        })
}

/// The cards and words of all calls, in turn.
fn merged(done: Vec<(Intent, Outcome)>) -> Answered {
    let mut all = Outcome::default();
    let mut speech = Vec::new();
    let mut last = None;
    for (intent, outcome) in done {
        all.cards.extend(outcome.cards);
        speech.extend(outcome.speech);
        all.pin |= outcome.pin;
        all.auto_close_ms = outcome.auto_close_ms;
        all.close_now = outcome.close_now;
        all.context = outcome.context;
        last = Some(intent);
    }
    all.speech = (!speech.is_empty()).then(|| speech.join(" "));
    done_with(all, last)
}

/// An answer in words.
fn said(provider: &Provider, words: &str, run: &Run) -> Outcome {
    let plain: String = words
        .chars()
        .filter(|c| !matches!(c, '*' | '`' | '#'))
        .take(MAX_SPOKEN)
        .collect();
    let card = run.card(
        "answer",
        json!({ "markdown": words, "streaming": false, "model": provider.model }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(plain),
        pin: true,
        ..Outcome::default()
    }
}
