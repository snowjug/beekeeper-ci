//! Saved workflows run by their voice command (LE-06) or from their Settings page (`crate::workflow_page`), from the
//! Electron app's `workflows.json` and `workflow-phrases.json`, read as they are (`workflowReview.ts`,
//! `workflowPhrase.ts`). Each step is one of the app's commands, as the Electron tool of its name plans it; all of them
//! are listed and asked about before any is done.

use chrono::{DateTime, Datelike, NaiveDateTime};
use serde_json::{Map, Value, json};

use crate::actions::changes;
use crate::commands::web::parse_website;
use crate::commands::{self, Context, hindi, normalize::normalize};

/// The most steps of a workflow that run here, and the most that the files may weigh.
pub(crate) const MOST_STEPS: usize = 20;
const MOST_BYTES: usize = 4 * 1024 * 1024;

/// The workflow whose phrase was said, or that was chosen on its Settings page.
#[derive(Debug, Clone, PartialEq)]
pub struct Workflow {
    pub name: String,
    /// The commands and their slots, or why it does not run here.
    pub steps: Result<Vec<(&'static str, Value)>, String>,
    /// Its id in the Electron app's file, and what that file holds of it, for the history of the runs.
    pub id: String,
    pub saved: Value,
}

/// What a phrase and what was said are compared as: the words as the commands read them, without the marks between them
/// and without Hindi fillers at the ends.
pub fn phrase_key(text: &str) -> String {
    let words = normalize(text).text;
    let words: Vec<&str> = words
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || is_mark(c)))
        .filter(|word| !word.is_empty())
        .collect();
    let start = words
        .iter()
        .position(|word| !hindi::is_filler(word))
        .unwrap_or(words.len());
    let end = words
        .iter()
        .rposition(|word| !hindi::is_filler(word))
        .map_or(start, |at| at + 1);
    words[start..end.max(start)].join(" ")
}

/// A Devanagari vowel sign or virama, which belongs to its letter.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{0903}' | '\u{093a}'..='\u{094f}' | '\u{0962}'..='\u{0963}')
}

/// The workflow whose phrase `said` is, if any.
pub fn asked(workflows: &str, phrases: &str, said: &str, context: &Context) -> Option<Workflow> {
    let key = phrase_key(said);
    if key.is_empty() || workflows.len() > MOST_BYTES || phrases.len() > MOST_BYTES {
        return None;
    }
    let phrases: Value = serde_json::from_str(phrases).ok()?;
    let workflows: Value = serde_json::from_str(workflows).ok()?;
    let id = phrases["phrases"]
        .as_object()?
        .iter()
        .find(|(_, phrase)| phrase.as_str().is_some_and(|p| phrase_key(p) == key))?
        .0;
    let saved = &workflows["records"]
        .as_array()?
        .iter()
        .find(|record| record["id"].as_str() == Some(id))?["workflow"];
    let name = saved["name"].as_str()?.to_string();
    // No value is given by voice: a workflow that asks for one runs from its Settings page.
    let steps = steps(saved, &Map::new(), context);
    Some(Workflow {
        name,
        steps,
        id: id.clone(),
        saved: saved.clone(),
    })
}

/// A saved workflow run from its Settings page, with the values given for its parameters.
pub fn chosen(id: &str, saved: &Value, values: &Map<String, Value>, context: &Context) -> Workflow {
    Workflow {
        name: saved["name"].as_str().unwrap_or_default().to_string(),
        steps: steps(saved, values, context),
        id: id.to_string(),
        saved: saved.clone(),
    }
}

fn steps(
    saved: &Value,
    values: &Map<String, Value>,
    context: &Context,
) -> Result<Vec<(&'static str, Value)>, String> {
    let other = || "It has a step that only the Electron app can run.".to_string();
    let steps = saved["steps"].as_array().ok_or_else(other)?;
    if steps.is_empty() || steps.len() > MOST_STEPS {
        return Err(format!("It has more than {MOST_STEPS} steps, or none."));
    }
    steps
        .iter()
        .map(|step| {
            let args = filled(&step["args"], &saved["params"], values)?;
            let tool = step["tool"].as_str().ok_or_else(other)?;
            let (id, slots) = command(tool, &args, context).ok_or_else(other)?;
            // A step that may only look ("observe") changes nothing.
            if step["maxRisk"] != "low" && changes(id, &slots) {
                return Err(other());
            }
            Ok((id, slots))
        })
        .collect()
}

/// The arguments with each parameter's value in its place: the one given, else its default.
fn filled(args: &Value, params: &Value, values: &Map<String, Value>) -> Result<Value, String> {
    let mut filled = serde_json::Map::new();
    for (name, arg) in args.as_object().into_iter().flatten() {
        let value = match arg.get("param").and_then(Value::as_str) {
            None => arg.clone(),
            Some(wanted) => values
                .get(wanted)
                .or_else(|| {
                    let all = params.as_array()?;
                    all.iter()
                        .find(|param| param["name"] == wanted)?
                        .get("default")
                })
                .cloned()
                .ok_or("It asks for a value: run it from Settings > Workflows.")?,
        };
        filled.insert(name.clone(), value);
    }
    Ok(Value::Object(filled))
}

/// The command of a step, with its slots as the Electron tool plans them; None for a tool or a value not run here.
pub(crate) fn command(
    tool: &str,
    args: &Value,
    context: &Context,
) -> Option<(&'static str, Value)> {
    let text = |name: &str| {
        args[name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let one_of = |name: &str, allowed: &[&str]| text(name).filter(|value| allowed.contains(value));
    Some(match tool {
        "open_app" => ("open-app", json!({ "query": text("name")? })),
        "open_website" => {
            let site = parse_website(text("address")?)?;
            (
                "open-website",
                json!({ "url": site.url, "host": site.host }),
            )
        }
        "search_web" => {
            let engine = one_of("engine", &["google"]).unwrap_or("bing");
            (
                "web-search",
                json!({ "engine": engine, "query": text("query")? }),
            )
        }
        "play_youtube" => ("youtube", json!({ "query": text("query")? })),
        "open_windows_settings" => {
            let page = one_of("page", &["wifi", "bluetooth", "display", "sound"])?;
            ("settings-pages", json!({ "page": page }))
        }
        "set_volume" => ("volume", level(args)?),
        "set_brightness" => {
            let slots = level(args)?;
            matches!(slots["action"].as_str(), Some("set" | "step" | "get")).then_some(())?;
            ("brightness", slots)
        }
        "set_dark_mode" => {
            let mode = one_of("mode", &["dark", "light", "toggle"])?;
            ("dark-mode", json!({ "mode": mode }))
        }
        "start_timer" => {
            let seconds = args["seconds"]
                .as_u64()
                .filter(|s| (1..=86_400).contains(s))?;
            let mut slots = json!({ "action": "start", "durationMs": seconds * 1000 });
            if let Some(label) = text("label") {
                slots["label"] = label.into();
            }
            ("timer", slots)
        }
        "set_alarm" | "set_reminder" => {
            let at = moment(text("at")?, context).filter(|at| *at > context.now)?;
            let mut slots = json!({ "at": at });
            if args["repeating"] == true {
                slots["repeating"] = true.into();
            }
            if tool == "set_reminder" {
                slots["text"] = text("text")?.into();
                ("reminder", slots)
            } else {
                ("alarm", slots)
            }
        }
        "add_note" => ("notes", json!({ "action": "add", "text": text("text")? })),
        "calculate" => ("calculate", json!({ "source": text("expression")? })),
        "convert_units" => {
            let value = args["value"].as_f64()?;
            let (from, to) = (text("from")?, text("to")?);
            let read = commands::parse(&format!("convert {value} {from} to {to}"), context)?;
            (read.id == "convert").then_some(("convert", read.slots))?
        }
        "get_time" if args.get("place").is_none() => {
            let focus = one_of("focus", &["time", "date", "day"]).unwrap_or("time");
            ("datetime", json!({ "focus": focus }))
        }
        _ => return None,
    })
}

/// The slots of a volume or brightness step: set to a percentage, a step up or down (10), mute, unmute or read.
fn level(args: &Value) -> Option<Value> {
    Some(match args["action"].as_str()? {
        "set" => {
            let percent = args["percent"].as_u64().filter(|p| *p <= 100)?;
            json!({ "action": "set", "percent": percent })
        }
        direction @ ("up" | "down") => {
            let amount = args["amount"].as_u64().unwrap_or(10).clamp(1, 100);
            json!({ "action": "step", "direction": direction, "amount": amount })
        }
        action @ ("get" | "mute" | "unmute") => json!({ "action": action }),
        _ => return None,
    })
}

/// An ISO 8601 moment: with its offset, or as the clock here reads it.
pub(crate) fn moment(at: &str, context: &Context) -> Option<i64> {
    if let Ok(read) = DateTime::parse_from_rfc3339(at) {
        return Some(read.timestamp_millis());
    }
    ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(at, format).ok())
        // A year past four digits is no time that anyone means, and overflows the zone's arithmetic.
        .filter(|local| (0..=9999).contains(&local.year()))
        .map(|local| context.zone.epoch_ms(local))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    #[test]
    fn a_run_from_the_page_takes_the_values_given_and_else_the_defaults() {
        let saved = json!({ "name": "Level", "params": [{ "name": "level", "default": 30 }], "steps": [
            { "tool": "set_volume", "maxRisk": "low",
              "args": { "action": "set", "percent": { "param": "level" } } }] });
        let context = Context {
            now: 0,
            zone: &Utc,
            heard: false,
            turns: &[],
        };
        let percent = |values: Value| {
            let values = values.as_object().cloned().unwrap_or_default();
            chosen("abcdefgh", &saved, &values, &context)
                .steps
                .map(|steps| steps[0].1["percent"].clone())
        };
        assert_eq!(percent(json!({ "level": 55 })), Ok(json!(55)));
        assert_eq!(percent(json!({})), Ok(json!(30)));
    }

    #[test]
    fn a_time_of_an_absurd_year_is_refused_and_overflows_nothing() {
        let saved = json!({ "name": "Wake", "params": [], "steps": [
            { "tool": "set_alarm", "maxRisk": "low", "args": { "at": "+262142-12-31T23:59" } }] });
        let context = Context {
            now: 0,
            zone: &Utc,
            heard: false,
            turns: &[],
        };
        let none = Map::new();
        assert!(chosen("abcdefgh", &saved, &none, &context).steps.is_err());
    }
}
