//! A call of the bar's live conversation. What his own words ask is done as a spoken request; anything else the
//! conversation's model asks for is a model's step, held to Guardian's rules for one. Of what came of it, nothing of his
//! own things goes back to the conversation's service.

use serde_json::{Value, json};

use super::{Machine, Run, lock, model, recording, submit};
use crate::commands::{Context, Intent, natural};
use crate::live::may_tell;
use crate::secret::holds_value;
use crate::smart::{guard, tools};

/// Said back in place of an answer that stays on this PC.
const ON_SCREEN: &str = "What came of it is on his screen.";
const CONFIRM: &str = "Not done yet: he is asked on the screen and must press the button there. Do not call it again.";

/// The commands whose answers hold nothing of his own things, so that what they say may go back.
const TELLABLE: [&str; 33] = [
    "alarm",
    "app-volume",
    "audio-output",
    "battery",
    "brightness",
    "calculate",
    "close-app",
    "convert",
    "dark-mode",
    "datetime",
    "define",
    "focus",
    "lock",
    "media",
    "mic-volume",
    "open-app",
    "open-website",
    "pc-stats",
    "power",
    "quiet-toggle",
    "recycle-bin",
    "reminder",
    "screenshot",
    "settings-pages",
    "show-panel",
    "snip",
    "song",
    "timer",
    "volume",
    "weather",
    "web-search",
    "window-control",
    "youtube",
];

/// `{ name, args, heard, spent, tainted }`: the call, his words that it answers, whether an earlier call had those
/// words, and whether the conversation has read what the web says. Answers `{ result, told }`: the bar's result, and what
/// goes back to the conversation.
pub fn live_call(input: &Value, settings: &Value, machine: &Machine) -> Result<Value, String> {
    let name = input["name"]
        .as_str()
        .ok_or("Invalid input for live:call")?;
    let args = &input["args"];
    let heard = input["heard"].as_str().map(str::trim).unwrap_or_default();
    let heard: String = heard.chars().take(1000).collect();
    let tainted = input["tainted"] == true;
    let turns = lock(machine.turns).clone();
    let context = Context {
        now: machine.now,
        zone: machine.zone,
        heard: true,
        turns: &turns,
    };
    let Some(called) = tools::intent(name, args, &context) else {
        return Ok(nothing("I can't do that one."));
    };
    let own = (input["spent"] != true && !heard.is_empty())
        .then(|| natural::understand_naturally(&heard, &context).0)
        .flatten();
    if own.is_some_and(|own| asks_for(&own, &called)) {
        let result = submit(
            &json!({ "text": heard, "source": "voice" }),
            settings,
            machine,
        )?;
        let cards = result["cards"].as_array().into_iter().flatten();
        let asks = cards.clone().any(|card| card["kind"] == "confirm");
        let private = !may_tell(&heard) || cards.clone().any(|card| card["sensitive"] == true);
        let told = told(called.id, &result["speech"], private, asks);
        return Ok(json!({ "result": result, "told": told }));
    }
    if !guard::may_act(settings) {
        return Ok(nothing(
            "Not done: letting the assistant act on his PC is switched off in Settings, under AI.",
        ));
    }
    let read_only_at_start = settings["guardian"]["readOnly"] == true;
    let read_only = || read_only_at_start || (machine.read_only_now)();
    let private_session = (machine.private_now)();
    lock(machine.clipboard).follow(settings, private_session, machine.platform, machine.now);
    recording::drop_if_barred(settings, machine.private_now, machine.platform);
    let run = Run {
        conversation: lock(machine.recent).cleared(),
        ..machine.run(&context, &read_only, settings)
    };
    let before = machine.revisions();
    let Some((mut outcome, asks)) = model::one_step(name, args, &heard, settings, tainted, &run)
    else {
        return Ok(nothing("Not done."));
    };
    if !machine.keep(before) {
        outcome = run.not_saved(outcome);
    }
    recording::drop_if_barred(settings, machine.private_now, machine.platform);
    let private = !may_tell(&heard)
        || outcome.keeps_here
        || outcome.cards.iter().any(|card| card["sensitive"] == true);
    let result = outcome.into_submit_result(&(machine.new_id)());
    let told = told(called.id, &result["speech"], private, asks);
    Ok(json!({ "result": result, "told": told }))
}

/// A call that shows nothing on the bar.
fn nothing(told: &str) -> Value {
    json!({ "result": null, "told": told })
}

/// What goes back to the conversation of a step `id` that said `speech`.
fn told(id: &str, speech: &Value, private: bool, asks: bool) -> String {
    if asks {
        return CONFIRM.to_string();
    }
    match speech.as_str().filter(|said| !said.is_empty()) {
        Some(said) if !private && TELLABLE.contains(&id) && !holds_value(said) => said.to_string(),
        Some(_) => ON_SCREEN.to_string(),
        None => "Done.".to_string(),
    }
}

/// Whether the call is what his own words ask. His words are what is then run, so only the step matters, not the model's
/// wording of it: a search's engine and browser are as he has them, how far the volume goes as he said it, and the words
/// that it searches for or writes down may be fewer than his.
fn asks_for(own: &Intent, called: &Intent) -> bool {
    let opens = |id: &str| matches!(id, "open-app" | "open-website");
    if own.id != called.id {
        // "open youtube" may be called as the app of that name, or as its site.
        let name = |intent: &Intent| {
            let slots = &intent.slots;
            let named = slots["host"].as_str().or_else(|| slots["query"].as_str());
            named.map(plain)
        };
        return opens(own.id)
            && opens(called.id)
            && name(own).zip(name(called)).is_some_and(|(own, called)| {
                own.split(' ')
                    .filter(|word| !matches!(*word, "www" | "com"))
                    .any(|word| called.split(' ').any(|other| other == word))
            });
    }
    called.slots.as_object().is_some_and(|slots| {
        slots
            .iter()
            .filter(|(key, _)| {
                !matches!(
                    key.as_str(),
                    "engine" | "browser" | "host" | "amount" | "label"
                )
            })
            .all(|(key, value)| match (&own.slots[key.as_str()], value) {
                (Value::String(own), Value::String(value))
                    if matches!(key.as_str(), "query" | "text" | "name" | "place") =>
                {
                    let own = plain(own);
                    plain(value)
                        .split(' ')
                        .all(|word| own.split(' ').any(|said| said == word))
                }
                (Value::String(own), Value::String(value)) => plain(own) == plain(value),
                (Value::Number(own), Value::Number(value)) => own.as_f64() == value.as_f64(),
                (own, value) => own == value,
            })
    })
}

/// Lower case, with a single space between the words and no punctuation.
fn plain(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::normalize::normalize;

    fn intent(id: &'static str, slots: Value) -> Intent {
        Intent {
            id,
            score: 1.0,
            slots,
            input: normalize(""),
        }
    }

    #[test]
    fn only_the_step_his_own_words_ask_runs_as_a_spoken_request() {
        let search = intent(
            "web-search",
            json!({ "engine": "google", "query": "the Taj Mahal" }),
        );
        assert!(asks_for(
            &search,
            &intent(
                "web-search",
                json!({ "engine": "bing", "query": "Taj Mahal" })
            )
        ));
        assert!(!asks_for(
            &search,
            &intent("web-search", json!({ "query": "Taj Mahal hotel prices" }))
        ));
        assert!(!asks_for(
            &search,
            &intent("youtube", json!({ "query": "Taj Mahal" }))
        ));
        let volume = intent("volume", json!({ "action": "set", "percent": 30 }));
        assert!(asks_for(
            &volume,
            &intent("volume", json!({ "action": "set", "percent": 30.0 }))
        ));
        assert!(!asks_for(
            &volume,
            &intent("volume", json!({ "action": "set", "percent": 100.0 }))
        ));
        assert!(!asks_for(
            &volume,
            &intent("open-app", json!({ "query": "x" }))
        ));
        let youtube = intent("open-app", json!({ "query": "youtube" }));
        let site = |host: &str| {
            intent(
                "open-website",
                json!({ "url": format!("https://{host}/"), "host": host }),
            )
        };
        assert!(asks_for(&youtube, &site("www.youtube.com")));
        assert!(!asks_for(&youtube, &site("www.example.com")));
    }

    #[test]
    fn nothing_of_his_own_things_goes_back_to_the_conversation() {
        let speech = json!("Volume at 30%.");
        assert_eq!(told("volume", &speech, false, false), "Volume at 30%.");
        assert_eq!(told("volume", &speech, true, false), ON_SCREEN);
        let notes = json!("Your notes: the locker code.");
        assert_eq!(told("notes", &notes, false, false), ON_SCREEN);
        let key = json!("Your password is hunter2.");
        assert_eq!(told("weather", &key, false, false), ON_SCREEN);
        assert_eq!(told("volume", &speech, false, true), CONFIRM);
    }
}
