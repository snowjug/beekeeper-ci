//! A saved workflow's phrase (`crate::workflows`): its steps are listed and asked about once in a window of the system,
//! which no page can press (as in the Electron app), and the yes runs them in turn.

use std::time::Instant;

use serde_json::{Value, json};

use super::{Outcome, Run, changes, model, steps};
use crate::commands::normalize::normalize;
use crate::commands::{self, Context, Intent};
use crate::smart::guard::{self, Say};
use crate::text::is_hidden;
use crate::workflows;

const PRIVATE: &str = "A private session runs no workflow.";
/// The most a line, and all the lines, of the window that asks may hold.
const LINE_CHARS: usize = 300;
const WINDOW_CHARS: usize = 2000;

/// Whether a line of the window shows all that it says: nothing that cuts, breaks or turns it around, no character that
/// a reader does not see (but the joiners and the forms of emoji), and short enough to be read.
fn shown_as_it_is(line: &str) -> bool {
    line.chars().count() <= LINE_CHARS
        && !line.chars().any(|c| {
            matches!(c, '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}')
                || (is_hidden(c) && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}'))
        })
}

/// What came of a workflow's phrase.
#[derive(Default)]
pub(super) struct Ran {
    pub outcome: Outcome,
    /// The step whose turn it is, and what "copy that" means after them.
    pub step: Option<Intent>,
    pub answer: Option<String>,
}

impl From<Outcome> for Ran {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            ..Self::default()
        }
    }
}

pub(super) fn asked(
    words: &str,
    settings: &Value,
    private: &dyn Fn() -> bool,
    run: &Run,
) -> Option<Ran> {
    if settings["workflows"]["enabled"] != true {
        return None;
    }
    // A phrase gives way to every command, as the words are read strictly.
    if commands::understand(words, run.context).0.is_some()
        || commands::panel::read(words).is_some()
    {
        return None;
    }
    let (saved, phrases) = run.platform.saved_workflows()?;
    let workflow = workflows::asked(&saved, &phrases, words, run.context)?;
    let name = workflow.name;
    if !shown_as_it_is(&name) {
        let why = "Its name can't be shown as it is.";
        return Some(told("I did not run a workflow", why, run));
    }
    let refused = format!("I did not run \"{name}\"");
    if private() {
        return Some(told(&refused, PRIVATE, run));
    }
    let steps = match workflow.steps {
        Ok(steps) => steps,
        Err(why) => return Some(told(&refused, &why, run)),
    };
    if (run.read_only)() && steps.iter().any(|(id, slots)| changes(id, slots)) {
        return Some(run.read_only_answer().into());
    }
    let mut vetted = Vec::new();
    let mut list = Vec::new();
    let mut suggest = false;
    for (id, slots) in steps {
        let mut intent = Intent {
            id,
            score: 1.0,
            slots,
            input: normalize(id),
        };
        let target = model::app_of(&intent, run);
        // The step is held to what it was judged by, as a model's is.
        if let Some(names) = &target.vetted {
            intent.slots["vetted"] = json!(names);
        }
        match guard::say(settings, &intent, &target.names) {
            Say::Refuse => {
                let step = model::words_of(&intent, run);
                let why = format!("Guardian keeps a step off limits: {step}.");
                return Some(told(&refused, &why, run));
            }
            Say::Suggest => suggest = true,
            Say::Run | Say::Ask => {}
        }
        list.push(model::words_of(&intent, run));
        vetted.push((id, intent.slots));
    }
    if suggest {
        let list = list.join(", then ");
        let why = format!("I would {list}. Guardian is set to Suggest only, so it is yours to do.");
        return Some(told("Suggest only", &why, run));
    }
    // What the window shows is what runs: each step on a line of its own, all of it on the screen.
    let whole = list.iter().all(|line| shown_as_it_is(line))
        && list.iter().map(|line| line.chars().count()).sum::<usize>() <= WINDOW_CHARS;
    if !whole {
        let why = "A step can't be shown whole in the window that asks.";
        return Some(told(&refused, why, run));
    }
    let lines: Vec<String> = (1..)
        .zip(&list)
        .map(|(at, line)| format!("{at}. {line}"))
        .collect();
    // A stop may have come while the steps were read and judged: then no window interrupts.
    if run.ticket.ended() {
        return Some(Ran::default());
    }
    let asked_at = Instant::now();
    if !run
        .platform
        .ask_to_run(&format!("Run \"{name}\"?"), &lines.join("\n"))
    {
        let card = run.status("neutral", "stop", "Cancelled", None);
        return Some(Ran::from(Outcome {
            cards: vec![card],
            ..Outcome::default()
        }));
    }
    // The window may have been open a while.
    if private() {
        return Some(told(&refused, PRIVATE, run));
    }
    // What the steps start starts now, and a time that they name must still be ahead.
    let waited = i64::try_from(asked_at.elapsed().as_millis()).unwrap_or(i64::MAX);
    let later = Context {
        now: run.context.now.saturating_add(waited),
        ..*run.context
    };
    if vetted
        .iter()
        .any(|(_, slots)| slots["at"].as_i64().is_some_and(|at| at <= later.now))
    {
        return Some(told(&refused, "A time that it names has passed.", run));
    }
    let run = Run {
        context: &later,
        last_answer: run.last_answer.clone(),
        ..*run
    };
    Some(ran(words, vetted, &run))
}

/// The steps that the window's yes was for, done in turn as commands said together are, each with its cards.
fn ran(words: &str, steps: Vec<(&'static str, Value)>, run: &Run) -> Ran {
    let steps: Vec<(String, Intent)> = steps
        .into_iter()
        .map(|(id, slots)| {
            let intent = Intent {
                id,
                score: 1.0,
                slots,
                input: normalize(id),
            };
            (words.to_string(), intent)
        })
        .collect();
    let done = steps::one_by_one(&steps, run);
    let mut outcome = done.outcome;
    // Each step's card stays to be read.
    outcome.pin |= outcome.cards.len() > 1;
    outcome.close_now &= !outcome.pin;
    Ran {
        outcome,
        step: done
            .turn
            .and_then(|at| steps.into_iter().nth(at))
            .map(|(_, step)| step),
        answer: done.answer,
    }
}

fn told(title: &str, why: &str, run: &Run) -> Ran {
    let card = run.status("warning", "warning", title, Some(why));
    Ran::from(Outcome {
        cards: vec![card],
        speech: Some(format!("{title}. {why}")),
        pin: true,
        ..Outcome::default()
    })
}
