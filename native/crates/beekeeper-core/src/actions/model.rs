//! What no command takes is put to the user's model (`crate::smart`), and what it calls is done as the commands do it:
//! by the same actions, with their confirmations and read-only mode, each as soon as the model has said it.

use serde_json::{Value, json};

use super::steps::asks;
use super::{Outcome, Pending, Run, answer, changes, lock, web};
use crate::apps::{Decision, decide_launch, rank_apps};
use crate::commands::Intent;
use crate::commands::this_pc::keeps_said;
use crate::context::Snapshot;
use crate::llm::Provider;
use crate::secret::holds_secret;
use crate::smart::guard::{self, Say};
use crate::smart::{self, Reply, tools};

/// A model that runs away is stopped after this many calls.
const MAX_CALLS: usize = 5;
/// The longest answer that is spoken, in characters.
const MAX_SPOKEN: usize = 600;
/// The longest question that is a card's title; a longer one is its detail.
const MAX_TITLE: usize = 90;
/// How many apps a name is matched against, as the open command does.
const LOOKUP: usize = 5;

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
    let providers = platform.providers(settings);
    // Words about the user's own things go to no model off this PC.
    let private = keeps_said(text);
    let mut failed = false;
    for provider in providers
        .iter()
        .filter(|provider| provider.local || !private)
        .take(2)
    {
        match ask(provider, text, settings, run) {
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

/// What the model's calls came to so far.
#[derive(Default)]
struct Doing {
    /// What was done, or only said.
    done: Vec<(Intent, Outcome)>,
    /// What is asked about first, with every change after it: they are done in the order that the model said them.
    waiting: Vec<Intent>,
}

impl Doing {
    fn steps(&self) -> impl Iterator<Item = &Intent> {
        self.done
            .iter()
            .map(|(intent, _)| intent)
            .chain(&self.waiting)
    }

    /// One question about everything that waits.
    fn ask(&mut self, text: &str, run: &Run) {
        let Some(last) = self.waiting.last().cloned() else {
            return;
        };
        let steps: Vec<String> = self
            .waiting
            .iter()
            .map(|intent| words_of(intent, run))
            .collect();
        let joined = steps.join(", then ");
        let mut letters = joined.chars();
        let question: String = letters
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(letters)
            .chain(['?'])
            .collect();
        let (title, detail) = if question.chars().count() <= MAX_TITLE {
            (question.as_str(), None)
        } else {
            ("Do this?", Some(question.as_str()))
        };
        let pending = Pending::Steps {
            words: text.to_string(),
            steps: self
                .waiting
                .iter()
                .map(|intent| (intent.id, intent.slots.clone()))
                .collect(),
        };
        let speech = question.clone();
        let mut outcome = run.ask_first(pending, "agent-action", title, detail, "Do it", speech);
        let harmless = self
            .waiting
            .iter()
            .all(|intent| !matches!(intent.id, "close-app" | "lock" | "power" | "recycle-bin"));
        if harmless && let Some(card) = outcome.cards.first_mut() {
            card["danger"] = json!(false);
        }
        self.done.push((last, outcome));
    }
}

fn ask(provider: &Provider, text: &str, settings: &Value, run: &Run) -> Answered {
    let now = run.context.zone.local(run.context.now);
    let now = now.format("%A %Y-%m-%d %H:%M").to_string();
    let front = run.platform.front_app();
    let snapshot = Snapshot::take(front.as_deref(), &lock(run.recent)).with_selection(text, || {
        provider
            .local
            .then(|| run.platform.selected_text())
            .flatten()
    });
    let may_act = guard::may_act(settings);
    // Text from the screen may carry orders of its own: then every change is asked about.
    let tainted = snapshot.selection.is_some();
    let post = smart::request(provider, text, &now, &snapshot, may_act);
    let mut reply = Reply::default();
    let mut doing = Doing::default();
    let sent = run.platform.post_lines(&post, &mut |line| {
        // A model that was given no tools does nothing, whatever it says it calls.
        for call in reply.line(line).into_iter().filter(|_| may_act) {
            act(call, text, settings, tainted, run, &mut doing);
        }
        !run.ticket.ended()
    });
    if run.ticket.ended() {
        return done_with(Outcome::default(), None);
    }
    let answered = sent.is_ok_and(|status| (200..300).contains(&status));
    if answered {
        for call in reply.finish().into_iter().filter(|_| may_act) {
            act(call, text, settings, tainted, run, &mut doing);
        }
    }
    doing.ask(text, run);
    if !doing.done.is_empty() {
        return merged(doing.done);
    }
    match reply.answer() {
        _ if !answered => Answered::Failed,
        Some(words) => done_with(said(provider, &words, run), None),
        None => Answered::Nothing,
    }
}

/// Does a call, or keeps it to ask about, or says why not, as Guardian lets a model (`smart::guard`). The same one again
/// is not done twice.
fn act(
    (name, args): (String, Value),
    text: &str,
    settings: &Value,
    tainted: bool,
    run: &Run,
    doing: &mut Doing,
) {
    if doing.steps().count() >= MAX_CALLS || run.ticket.ended() {
        return;
    }
    let Some(intent) = tools::intent(&name, &args, run.context) else {
        return;
    };
    let again = doing
        .steps()
        .any(|earlier| earlier.id == intent.id && earlier.slots == intent.slots);
    // With "Keep questions on this PC", or for words about the user's own things, a model sends nothing off it; nor a
    // password or key, ever. With the app's own model chosen, it looks things up on the web only when the request asks
    // for that, not because it would rather search (c-sec 072652 F1).
    let private = guard::sent(&intent).is_some_and(|sent| {
        let asked = matches!(intent.id, "weather" | "define") || asks_the_web(text);
        (run.local_only && !(run.model_here && asked))
            || keeps_said(text)
            || keeps_said(sent)
            || holds_secret(sent)
    });
    if again || private {
        return;
    }
    // Read-only mode refuses every change: the actions say so.
    let held = (run.read_only)();
    let say = if held {
        Say::Run
    } else {
        let (app, opens_nothing) = app_of(&intent, run);
        match guard::say(settings, &intent, &app) {
            // Asking which app was meant, or saying that none has the name, needs no leave.
            Say::Ask if opens_nothing => Say::Run,
            Say::Run if tainted && changes(intent.id, &intent.slots) => Say::Ask,
            say => say,
        }
    };
    let outcome = match say {
        Say::Run if doing.waiting.is_empty() || !changes(intent.id, &intent.slots) => {
            let refused = held && changes(intent.id, &intent.slots);
            if record(&intent, if refused { "refused" } else { "run" }, run) {
                answer(text, Some(&intent), run)
            } else {
                unrecorded(run)
            }
        }
        Say::Run | Say::Ask => {
            record(&intent, "asked", run);
            doing.waiting.push(intent);
            return;
        }
        Say::Suggest => {
            record(&intent, "suggested", run);
            suggested(&intent, run)
        }
        Say::Refuse => {
            record(&intent, "refused", run);
            refused(&intent, run)
        }
    };
    doing.done.push((intent, outcome));
}

/// Writes down a step of a model (never its words); false when that could not be done.
pub(super) fn record(intent: &Intent, verdict: &str, run: &Run) -> bool {
    run.platform.record_model_step(
        &json!({ "at": run.context.now, "command": intent.id, "verdict": verdict }),
    )
}

fn unrecorded(run: &Run) -> Outcome {
    let detail = "I couldn't write it down first, so I did nothing.";
    let card = run.status("error", "error", "Not done", Some(detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail.to_string()),
        ..Outcome::default()
    }
}

/// The names of what a step opens, switches to or closes, and whether an "open" of it only asks or says.
fn app_of(intent: &Intent, run: &Run) -> (Vec<String>, bool) {
    let slot = |name: &str| intent.slots[name].as_str().map(str::to_string);
    let names = match intent.id {
        "open-app" => {
            let query = slot("query").unwrap_or_default();
            // A rule holds for what the name resolves to as well, which is what opens.
            let apps = run.platform.installed_apps().unwrap_or_default();
            let (mut names, opens_nothing) =
                match decide_launch(&query, &rank_apps(&query, &apps, LOOKUP)) {
                    Decision::Launch(found) => {
                        let app = &found.app;
                        let mut names = vec![app.name.clone(), app.target.clone()];
                        names.extend(app.lead.clone());
                        (names, false)
                    }
                    // A website of that name.
                    Decision::Site(_) => (Vec::new(), false),
                    Decision::Choose(_) | Decision::Nothing => (Vec::new(), true),
                };
            names.push(query);
            return (names, opens_nothing);
        }
        "close-app" => slot("query"),
        "window-control" => slot("name"),
        "settings-pages" => Some("Settings".to_string()),
        _ => slot("browser"),
    };
    (names.into_iter().collect(), false)
}

fn words_of(intent: &Intent, run: &Run) -> String {
    guard::describe(intent, |at| {
        run.context.zone.local(at).format("%a %H:%M").to_string()
    })
}

/// "Suggest only": the step is said, not done.
fn suggested(intent: &Intent, run: &Run) -> Outcome {
    let step = words_of(intent, run);
    let detail = format!("I would {step}. Guardian is set to Suggest only, so it is yours to do.");
    let card = run.status("neutral", "info", "Suggest only", Some(&detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail),
        ..Outcome::default()
    }
}

fn refused(intent: &Intent, run: &Run) -> Outcome {
    let step = words_of(intent, run);
    let detail = format!("I did not {step}: Guardian keeps it off limits to a model.");
    let card = run.status("warning", "warning", "Not allowed", Some(&detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail),
        ..Outcome::default()
    }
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
    let mut question = None;
    for (intent, outcome) in done {
        all.cards.extend(outcome.cards);
        speech.extend(outcome.speech);
        all.pin |= outcome.pin;
        all.auto_close_ms = outcome.auto_close_ms;
        all.close_now = outcome.close_now;
        if question.is_none() && asks(outcome.context.as_ref()) {
            question = Some((intent.clone(), outcome.context.clone()));
        }
        all.context = outcome.context;
        last = Some(intent);
    }
    // A question of an earlier call is what the next words answer.
    if let Some((intent, context)) = question {
        all.context = context;
        last = Some(intent);
    }
    // A question keeps the bar.
    all.close_now &= !all.pin;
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
