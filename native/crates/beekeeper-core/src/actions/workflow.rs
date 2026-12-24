//! A saved workflow's phrase (`crate::workflows`): its steps are listed and asked about once in a window of the system,
//! which no page can press (as in the Electron app), and the yes runs them in turn.

use serde_json::{Value, json};

use super::confirm::{self, Done};
use super::{Outcome, Run, changes, model};
use crate::commands::Intent;
use crate::commands::normalize::normalize;
use crate::smart::guard::{self, Say};
use crate::workflows;

const PRIVATE: &str = "A private session runs no workflow.";

pub(super) fn asked(
    words: &str,
    settings: &Value,
    private: &dyn Fn() -> bool,
    run: &Run,
) -> Option<Outcome> {
    if settings["workflows"]["enabled"] != true {
        return None;
    }
    let (saved, phrases) = run.platform.saved_workflows()?;
    let workflow = workflows::asked(&saved, &phrases, words, run.context)?;
    let name = workflow.name;
    let refused = format!("I did not run \"{name}\"");
    if private() {
        return Some(told(&refused, PRIVATE, run));
    }
    let steps = match workflow.steps {
        Ok(steps) => steps,
        Err(why) => return Some(told(&refused, &why, run)),
    };
    if (run.read_only)() && steps.iter().any(|(id, slots)| changes(id, slots)) {
        return Some(run.read_only_answer());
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
    let list = list.join(", then ");
    if suggest {
        let why = format!("I would {list}. Guardian is set to Suggest only, so it is yours to do.");
        return Some(told("Suggest only", &why, run));
    }
    if !run.platform.ask_to_run(&format!("Run \"{name}\"?"), &list) {
        let card = run.status("neutral", "stop", "Cancelled", None);
        return Some(Outcome {
            cards: vec![card],
            ..Outcome::default()
        });
    }
    // The window may have been open a while.
    if private() {
        return Some(told(&refused, PRIVATE, run));
    }
    Some(ran(words, &vetted, run))
}

/// The steps that the window's yes was for, done in turn.
fn ran(words: &str, steps: &[(&'static str, Value)], run: &Run) -> Outcome {
    let (tone, icon, title, detail) = match confirm::run_steps(words, steps, false, run) {
        Done::Executed(Some(card)) => {
            return Outcome {
                cards: vec![card],
                pin: true,
                ..Outcome::default()
            };
        }
        Done::Executed(None) => ("success", "check", "Done", None),
        Done::Failed(why) => ("error", "error", "That did not work", Some(why)),
        Done::Stopped => (
            "neutral",
            "stop",
            "Stopped",
            Some("Nothing more was done.".to_string()),
        ),
    };
    Outcome {
        cards: vec![run.status(tone, icon, title, detail.as_deref())],
        pin: true,
        ..Outcome::default()
    }
}

fn told(title: &str, why: &str, run: &Run) -> Outcome {
    let card = run.status("warning", "warning", title, Some(why));
    Outcome {
        cards: vec![card],
        speech: Some(format!("{title}. {why}")),
        pin: true,
        ..Outcome::default()
    }
}
