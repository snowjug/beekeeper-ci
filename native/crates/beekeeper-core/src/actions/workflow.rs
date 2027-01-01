//! A saved workflow's phrase (`crate::workflows`): its steps are listed and asked about once in a window of the system,
//! which no page can press (as in the Electron app), and the yes runs them in turn. A run from the Settings page
//! (`run_workflow`) goes the same way.

use std::time::Instant;

use serde_json::{Value, json};

use super::{Outcome, Run, changes, model, steps};
use crate::audit;
use crate::commands::normalize::normalize;
use crate::commands::{self, Context, Intent};
use crate::smart::guard::{self, Say};
use crate::text::is_hidden;
use crate::{workflow_page, workflows};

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

/// What came of a workflow, for the page that runs one (the bar is told by its `Outcome`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Verdict {
    /// At least one step began.
    #[default]
    Done,
    Off,
    Private,
    /// A step that Beekeeper or the settings do not let it run.
    NotRunnable,
    TooLong,
    /// The window was answered no, or a stop came first.
    Declined,
    /// What the yes was for changed while the window was open.
    Changed,
}

/// What came of a workflow's phrase.
#[derive(Default)]
pub(super) struct Ran {
    pub outcome: Outcome,
    /// The step whose turn it is, and what "copy that" means after them.
    pub step: Option<Intent>,
    pub answer: Option<String>,
    pub verdict: Verdict,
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
    Some(confirmed(workflow, words, settings, private, run))
}

/// A workflow's steps, judged one by one, asked about once in the window of the system, and then run.
pub(super) fn confirmed(
    workflow: workflows::Workflow,
    words: &str,
    settings: &Value,
    private: &dyn Fn() -> bool,
    run: &Run,
) -> Ran {
    let name = &workflow.name;
    if !shown_as_it_is(name) {
        let why = "Its name can't be shown as it is.";
        return told(Verdict::NotRunnable, "I did not run a workflow", why, run);
    }
    let refused = format!("I did not run \"{name}\"");
    if private() {
        return told(Verdict::Private, &refused, PRIVATE, run);
    }
    let steps = match workflow.steps {
        Ok(steps) => steps,
        Err(why) => return told(Verdict::NotRunnable, &refused, &why, run),
    };
    if (run.read_only)() && steps.iter().any(|(id, slots)| changes(id, slots)) {
        run.platform
            .record_model_step(&audit::workflow_refused("read-only", 0, &steps));
        return Ran {
            verdict: Verdict::NotRunnable,
            ..Ran::from(run.read_only_answer())
        };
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
                run.platform.record_model_step(&audit::workflow_refused(
                    "app-blocked",
                    vetted.len(),
                    &[(id, intent.slots.clone())],
                ));
                let step = model::words_of(&intent, run);
                let why = format!("Guardian keeps a step off limits: {step}.");
                return told(Verdict::NotRunnable, &refused, &why, run);
            }
            Say::Suggest => suggest = true,
            Say::Run | Say::Ask => {}
        }
        list.push(model::words_of(&intent, run));
        vetted.push((id, intent.slots));
    }
    if suggest {
        run.platform
            .record_model_step(&audit::workflow_refused("suggest-only", 0, &vetted));
        let list = list.join(", then ");
        let why = format!("I would {list}. Guardian is set to Suggest only, so it is yours to do.");
        return told(Verdict::NotRunnable, "Suggest only", &why, run);
    }
    // What the window shows is what runs: each step on a line of its own, all of it on the screen.
    let whole = list.iter().all(|line| shown_as_it_is(line))
        && list.iter().map(|line| line.chars().count()).sum::<usize>() <= WINDOW_CHARS;
    if !whole {
        let why = "A step can't be shown whole in the window that asks.";
        return told(Verdict::TooLong, &refused, why, run);
    }
    let lines: Vec<String> = (1..)
        .zip(&list)
        .map(|(at, line)| format!("{at}. {line}"))
        .collect();
    // A stop may have come while the steps were read and judged: then no window interrupts.
    if run.ticket.ended() {
        return Ran {
            verdict: Verdict::Declined,
            ..Ran::default()
        };
    }
    let asked_at = Instant::now();
    let yes = run
        .platform
        .ask_to_run(&format!("Run \"{name}\"?"), &lines.join("\n"));
    let written = run
        .platform
        .record_model_step(&audit::workflow_answered(yes, &vetted));
    if !yes {
        let card = run.status("neutral", "stop", "Cancelled", None);
        return Ran {
            verdict: Verdict::Declined,
            ..Ran::from(Outcome {
                cards: vec![card],
                ..Outcome::default()
            })
        };
    }
    if !written {
        let why = "It couldn't be written down first, so I did nothing.";
        return told(Verdict::NotRunnable, &refused, why, run);
    }
    // The window may have been open a while.
    if private() {
        return told(Verdict::Changed, &refused, PRIVATE, run);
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
        return told(
            Verdict::Changed,
            &refused,
            "A time that it names has passed.",
            run,
        );
    }
    let run = Run {
        context: &later,
        last_answer: run.last_answer.clone(),
        ..*run
    };
    let began = Instant::now();
    let (ran, went) = ran(words, vetted, &run);
    if settings["workflows"]["history"] == true
        && !private()
        && let Some(record) = workflow_page::run_record(
            &workflow.id,
            &workflow.saved,
            &went,
            later.now,
            u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
        )
    {
        run.platform.record_workflow_run(&record);
    }
    ran
}

/// The steps that the window's yes was for, done in turn as commands said together are, each with its cards; and how
/// each step that began went.
fn ran(
    words: &str,
    steps: Vec<(&'static str, Value)>,
    run: &Run,
) -> (Ran, Vec<(&'static str, u64)>) {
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
    run.platform.record_model_step(&audit::workflow_started());
    let done = steps::one_by_one(&steps, run, super::perform);
    run.platform.record_model_step(&audit::workflow_ended(
        run.ticket.ended(),
        &done.outcome.cards,
    ));
    let mut outcome = done.outcome;
    // Each step's card stays to be read.
    outcome.pin |= outcome.cards.len() > 1;
    outcome.close_now &= !outcome.pin;
    let ran = Ran {
        outcome,
        step: done
            .turn
            .and_then(|at| steps.into_iter().nth(at))
            .map(|(_, step)| step),
        answer: done.answer,
        // A stop before the first step.
        verdict: if done.went.is_empty() {
            Verdict::Declined
        } else {
            Verdict::Done
        },
    };
    (ran, done.went)
}

fn told(verdict: Verdict, title: &str, why: &str, run: &Run) -> Ran {
    let card = run.status("warning", "warning", title, Some(why));
    Ran {
        verdict,
        ..Ran::from(Outcome {
            cards: vec![card],
            speech: Some(format!("{title}. {why}")),
            pin: true,
            ..Outcome::default()
        })
    }
}
