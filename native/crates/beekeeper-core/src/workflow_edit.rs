//! Editing a saved workflow as the Electron app does (`workflowEdit.ts`, `src/main/workflows/edit.ts`): the steps that
//! are kept and their order, the values that were changed, the name and the purpose. A value is taken only as the
//! Electron app's tool of the step takes it (`commandTools.ts`), and each step must run as its review says
//! (`reviewWorkflow`). No file or window is touched here.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::commands::Context;
use crate::commands::info::units;
use crate::commands::web::parse_website;
use crate::text::{is_hidden, js_trim};
use crate::workflow_page::{self as page, Question, Record};
use crate::workflows;

/// A moment of a step must be this far ahead, and no further (`momentAhead`).
const LEAST_AHEAD_MS: i64 = 5_000;
const MOST_AHEAD_MS: i64 = 366 * 24 * 60 * 60 * 1000;
const RISKS: [&str; 5] = ["observe", "low", "medium", "high", "critical"];

/// What an argument of a tool takes.
#[derive(Clone, Copy)]
enum Kind {
    /// One line of plain text of at most so many characters.
    Line(usize),
    /// A few lines.
    Lines(usize),
    Address,
    OneOf(&'static [&'static str]),
    Unit,
    Whole(i64, i64),
    Number(f64, f64),
    Flag,
    /// A date and a time ahead.
    Moment,
}

/// An argument's name, what it takes, and whether the tool needs it.
type Arg = (&'static str, Kind, bool);

/// The arguments of the tools that a workflow may hold (`WORKFLOW_TOOLS`); None for any other tool.
fn args_of(tool: &str) -> Option<&'static [Arg]> {
    const VOLUME: Kind = Kind::OneOf(&["set", "up", "down", "mute", "unmute", "get"]);
    const BRIGHTNESS: Kind = Kind::OneOf(&["set", "up", "down", "get"]);
    const PERCENT: Kind = Kind::Whole(0, 100);
    const AMOUNT: Kind = Kind::Whole(1, 100);
    Some(match tool {
        "open_app" => &[("name", Kind::Line(80), true)],
        "open_website" => &[("address", Kind::Address, true)],
        "search_web" => &[
            ("query", Kind::Line(200), true),
            ("engine", Kind::OneOf(&["google", "bing"]), false),
        ],
        "play_youtube" => &[("query", Kind::Line(200), true)],
        "open_windows_settings" => &[(
            "page",
            Kind::OneOf(&["wifi", "bluetooth", "display", "sound"]),
            true,
        )],
        "set_volume" => &[
            ("action", VOLUME, true),
            ("percent", PERCENT, false),
            ("amount", AMOUNT, false),
        ],
        "set_brightness" => &[
            ("action", BRIGHTNESS, true),
            ("percent", PERCENT, false),
            ("amount", AMOUNT, false),
        ],
        "set_dark_mode" => &[("mode", Kind::OneOf(&["dark", "light", "toggle"]), true)],
        "start_timer" => &[
            ("seconds", Kind::Whole(1, 86_400), true),
            ("label", Kind::Line(60), false),
        ],
        "set_alarm" => &[("at", Kind::Moment, true), ("repeating", Kind::Flag, false)],
        "set_reminder" => &[
            ("text", Kind::Line(200), true),
            ("at", Kind::Moment, true),
            ("repeating", Kind::Flag, false),
        ],
        "add_note" => &[("text", Kind::Lines(1000), true)],
        "calculate" => &[("expression", Kind::Line(200), true)],
        "convert_units" => &[
            ("value", Kind::Number(-1e15, 1e15), true),
            ("from", Kind::Unit, true),
            ("to", Kind::Unit, true),
        ],
        "get_time" => &[
            ("focus", Kind::OneOf(&["time", "date", "day"]), false),
            ("place", Kind::Line(80), false),
        ],
        _ => return None,
    })
}

/// Whether the Electron app's tool takes these arguments.
pub(crate) fn accepts(tool: &str, args: &Map<String, Value>, context: &Context) -> bool {
    let Some(known) = args_of(tool) else {
        return false;
    };
    args.keys()
        .all(|key| known.iter().any(|(name, ..)| *name == key.as_str()))
        && known.iter().all(|&(name, kind, required)| {
            args.get(name)
                .map_or(!required, |value| takes(kind, value, context))
        })
        // To set a level, the percentage to set it to is said.
        && !(matches!(tool, "set_volume" | "set_brightness")
            && args.get("action") == Some(&json!("set"))
            && !args.contains_key("percent"))
}

fn takes(kind: Kind, value: &Value, context: &Context) -> bool {
    let text = value.as_str().map(js_trim);
    match kind {
        Kind::Line(most) => text.is_some_and(|text| plain(text, most, false)),
        Kind::Lines(most) => text.is_some_and(|text| plain(text, most, true)),
        Kind::Address => {
            text.is_some_and(|text| plain(text, 300, false) && parse_website(text).is_some())
        }
        Kind::OneOf(choices) => value.as_str().is_some_and(|value| choices.contains(&value)),
        Kind::Unit => value.as_str().is_some_and(|id| units::unit(id).is_some()),
        Kind::Whole(least, most) => value
            .as_f64()
            .is_some_and(|n| n.fract() == 0.0 && (least as f64..=most as f64).contains(&n)),
        Kind::Number(least, most) => value.as_f64().is_some_and(|n| (least..=most).contains(&n)),
        Kind::Flag => value.is_boolean(),
        Kind::Moment => value
            .as_str()
            .and_then(|at| moment(at, context))
            .is_some_and(|at| {
                let ahead = at.saturating_sub(context.now);
                (LEAST_AHEAD_MS..=MOST_AHEAD_MS).contains(&ahead)
            }),
    }
}

/// `line`, `plainLine` and `paragraph` of the tools: not empty, no control character (but line breaks and tabs in a few
/// lines) and none that is not seen.
fn plain(text: &str, most: usize, lines: bool) -> bool {
    !text.is_empty()
        && text.encode_utf16().count() <= most
        && !text
            .chars()
            .any(|c| !(lines && matches!(c, '\n' | '\t')) && (c.is_control() || is_hidden(c)))
}

/// `z.iso.datetime`: with or without its seconds and its offset.
fn moment(at: &str, context: &Context) -> Option<i64> {
    if at.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    workflows::moment(at, context).or_else(|| {
        let (head, offset) = (at.get(..16)?, at.get(16..)?);
        offset
            .starts_with(['Z', '+', '-'])
            .then(|| workflows::moment(&format!("{head}:00{offset}"), context))?
    })
}

/// The risk of what the tool plans for these arguments: looking changes nothing.
fn risk(tool: &str, args: &Map<String, Value>) -> &'static str {
    let reads = match tool {
        "calculate" | "convert_units" | "get_time" => true,
        "set_volume" | "set_brightness" => args.get("action") == Some(&json!("get")),
        _ => false,
    };
    if reads { "observe" } else { "low" }
}

/// The riskiest request that a tool may make in a workflow.
fn ceiling(tool: &str) -> Option<&'static str> {
    args_of(tool)?;
    let looks = matches!(tool, "calculate" | "convert_units" | "get_time");
    Some(if looks { "observe" } else { "low" })
}

fn rank(risk: &str) -> usize {
    RISKS
        .iter()
        .position(|one| *one == risk)
        .unwrap_or(RISKS.len())
}

/// Whether a value is one that a model may have copied: a text or a number that is no choice.
pub(crate) fn is_free(tool: &str, key: &str, value: &Value) -> bool {
    let choice = args_of(tool)
        .into_iter()
        .flatten()
        .any(|(name, kind, _)| *name == key && matches!(kind, Kind::OneOf(_) | Kind::Unit));
    !choice && (value.is_string() || value.is_number())
}

/// The arguments with each parameter's value in its place (`resolveArgs`).
fn resolved(args: &Value, values: &Map<String, Value>) -> Option<Map<String, Value>> {
    args.as_object()?
        .iter()
        .map(|(key, value)| {
            let value = match value.get("param").and_then(Value::as_str) {
                Some(name) => values.get(name)?.clone(),
                None => value.clone(),
            };
            Some((key.clone(), value))
        })
        .collect()
}

/// A step's values, when the review would let it run as it stands (`reviewStep`).
fn reviewed(
    step: &Value,
    values: &Map<String, Value>,
    context: &Context,
) -> Option<Map<String, Value>> {
    let tool = step["tool"].as_str()?;
    let most = step["maxRisk"].as_str()?;
    if rank(most) > rank(ceiling(tool)?) {
        return None;
    }
    let args = resolved(&step["args"], values)?;
    (accepts(tool, &args, context) && rank(risk(tool, &args)) <= rank(most)).then_some(args)
}

/// What a step does, in words: as the window that asks before a run says it, or by its tool and values.
fn words_of(tool: &str, args: &Map<String, Value>, context: &Context) -> String {
    if let Some((id, slots)) = workflows::command(tool, &Value::Object(args.clone()), context) {
        return page::in_words(id, slots, context);
    }
    let values: Vec<String> = args
        .iter()
        .map(|(key, value)| {
            let value = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string);
            format!("{key} {value}")
        })
        .collect();
    format!("{}: {}", tool.replace('_', " "), values.join(", "))
}

/// A saved workflow as the page edits it (`editStepsOf`): what each step does, its values and what it asks.
pub fn editable(record: &Record, context: &Context) -> Value {
    let workflow = &record.workflow;
    let values = page::stand_ins(&workflow["params"]);
    let steps: Vec<Value> = workflow["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| {
            let tool = step["tool"].as_str().unwrap_or_default();
            let mut fields = Vec::new();
            let mut asks = Vec::new();
            for (key, value) in step["args"].as_object().into_iter().flatten() {
                match value.get("param").and_then(Value::as_str) {
                    Some(name) => asks.push(label_of(&workflow["params"], name)),
                    None => fields.extend(field(tool, key, value)),
                }
            }
            let words = reviewed(step, &values, context)
                .map(|args| words_of(tool, &args, context))
                .unwrap_or_default();
            json!({ "words": words, "fields": fields, "asks": asks })
        })
        .collect();
    json!({
        "digest": record.digest,
        "name": workflow["name"],
        "description": workflow["description"],
        "steps": steps,
        "canAdd": false,
    })
}

fn label_of(params: &Value, name: &str) -> String {
    params
        .as_array()
        .into_iter()
        .flatten()
        .find(|param| param["name"] == name)
        .and_then(|param| param["label"].as_str())
        .unwrap_or(name)
        .to_string()
}

/// The field of a value, as its tool describes it (`fieldOf`); None for what is not a text, a number or a switch.
fn field(tool: &str, key: &str, value: &Value) -> Option<Value> {
    let kind = args_of(tool)
        .into_iter()
        .flatten()
        .find(|(name, ..)| *name == key)
        .map(|&(_, kind, _)| kind);
    Some(match value {
        Value::String(text) => {
            let options: Vec<&str> = match kind {
                Some(Kind::OneOf(choices)) => choices.to_vec(),
                Some(Kind::Unit) => units::ids().collect(),
                _ => Vec::new(),
            };
            if options.contains(&text.as_str()) {
                json!({ "key": key, "type": "choice", "value": text, "options": options })
            } else if matches!(kind, Some(Kind::Lines(_))) || text.contains('\n') {
                json!({ "key": key, "type": "text", "value": text, "multiline": true })
            } else {
                json!({ "key": key, "type": "text", "value": text })
            }
        }
        Value::Number(_) => {
            let mut field = json!({ "key": key, "type": "number", "value": value });
            let bounds = match kind {
                Some(Kind::Whole(least, most)) => Some((json!(least), json!(most))),
                Some(Kind::Number(least, most)) => Some((json!(least), json!(most))),
                _ => None,
            };
            if let Some((least, most)) = bounds {
                field["min"] = least;
                field["max"] = most;
            }
            field
        }
        Value::Bool(_) => json!({ "key": key, "type": "boolean", "value": value }),
        _ => return None,
    })
}

/// What the page sends to change a workflow (`workflowEditSchema`).
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub id: String,
    /// Of the workflow that the steps were read from: an older one is not changed.
    pub digest: String,
    pub name: String,
    pub description: String,
    /// The steps to keep, in their new order, each by where it stands now, with the values that were changed.
    pub steps: Vec<(usize, Map<String, Value>)>,
    /// Words for new steps, which only the Electron app drafts.
    pub add: String,
}

/// The page's input, checked as `workflowEditSchema` checks it.
pub fn parse(input: &Value) -> Option<Change> {
    let map = input.as_object()?;
    let known = ["id", "digest", "name", "description", "steps", "add"];
    if !map.keys().all(|key| known.contains(&key.as_str())) {
        return None;
    }
    let text = |value: &Value, most: usize| {
        value
            .as_str()
            .filter(|text| text.encode_utf16().count() <= most)
            .map(str::to_string)
    };
    let id = map.get("id")?.as_str().filter(|id| page::is_id(id))?;
    let digest = map.get("digest")?.as_str().filter(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })?;
    let name = text(map.get("name")?, 80).filter(|name| !name.is_empty())?;
    let description = text(map.get("description")?, 500)?;
    let add = match map.get("add") {
        Some(add) => text(add, 500)?,
        None => String::new(),
    };
    let steps = map
        .get("steps")?
        .as_array()
        .filter(|steps| steps.len() <= 50)?
        .iter()
        .map(|step| {
            let step = step.as_object().filter(|step| step.len() == 2)?;
            let from = step.get("from")?.as_u64().filter(|from| *from < 50)?;
            let values = step.get("values")?.as_object()?;
            let taken = values.iter().all(|(key, value)| {
                page::is_arg_key(key)
                    && (value.is_number()
                        || value.is_boolean()
                        || value
                            .as_str()
                            .is_some_and(|text| text.encode_utf16().count() <= 2000))
            });
            taken.then(|| (from as usize, values.clone()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Change {
        id: id.to_string(),
        digest: digest.to_string(),
        name,
        description,
        steps,
        add,
    })
}

/// The workflow that an edit makes of a record, with the windows that show each step of it before it is kept; None when
/// it changes nothing. The refusals are the page's words (`WorkflowEditRefusal`).
pub fn edited(
    record: &Record,
    change: &Change,
    context: &Context,
) -> Result<Option<(Value, Vec<Question>)>, &'static str> {
    // Only the Electron app drafts new steps.
    if !js_trim(&change.add).is_empty() {
        return Err("no-model");
    }
    if change.digest != record.digest {
        return Err("changed");
    }
    let workflow = &record.workflow;
    let values = page::stand_ins(&workflow["params"]);
    let now = workflow["steps"].as_array().ok_or("invalid")?;
    let mut taken = HashSet::new();
    let mut steps = Vec::new();
    for (from, given) in &change.steps {
        let step = now
            .get(*from)
            .filter(|_| taken.insert(*from))
            .ok_or("invalid")?;
        steps.push(changed(step, given, &values, context).ok_or("invalid")?);
    }
    let mut used = HashSet::new();
    for step in &steps {
        for value in step["args"].as_object().into_iter().flat_map(Map::values) {
            referred(value, &mut used);
        }
    }
    let params: Vec<Value> = workflow["params"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|param| {
            param["name"]
                .as_str()
                .is_some_and(|name| used.contains(name))
        })
        .cloned()
        .collect();
    let mut made = workflow.clone();
    made["name"] = js_trim(&change.name).into();
    made["description"] = js_trim(&change.description).into();
    made["params"] = params.into();
    made["steps"] = steps.into();
    let read = page::parse_workflow(&made).map_err(|_| "invalid")?;
    if page::canonical_json(&read) == page::canonical_json(workflow) {
        return Ok(None);
    }
    page::values_of(&read["params"], &page::stand_ins(&read["params"])).ok_or("invalid")?;
    let questions = questions(&read, context)?;
    Ok(Some((read, questions)))
}

/// The names of the parameters that a value refers to.
fn referred(node: &Value, names: &mut HashSet<String>) {
    match node {
        Value::Object(map) => match map.get("param").and_then(Value::as_str) {
            Some(name) => {
                names.insert(name.to_string());
            }
            None => map.values().for_each(|inner| referred(inner, names)),
        },
        Value::Array(items) => items.iter().for_each(|item| referred(item, names)),
        _ => {}
    }
}

/// The step with the values that were changed (`changedStep`); None when one is not a value that it may be given. An
/// empty text for an argument that the tool may do without takes it away.
fn changed(
    step: &Value,
    given: &Map<String, Value>,
    values: &Map<String, Value>,
    context: &Context,
) -> Option<Value> {
    let tool = step["tool"].as_str()?;
    let now = step["args"].as_object()?;
    let mut args = now.clone();
    let mut edited: Vec<&str> = Vec::new();
    for (key, value) in given {
        let same = match (now.get(key)?, value) {
            (Value::String(old), Value::String(new)) => old == new,
            (Value::Number(old), Value::Number(new)) => old.as_f64() == new.as_f64(),
            (Value::Bool(old), Value::Bool(new)) => old == new,
            _ => return None,
        };
        if same {
            continue;
        }
        edited.push(key);
        let required = args_of(tool)
            .into_iter()
            .flatten()
            .any(|&(name, _, required)| required && name == key.as_str());
        if value == "" && !required {
            args.remove(key);
        } else {
            args.insert(key.clone(), value.clone());
        }
    }
    if edited.is_empty() {
        return Some(step.clone());
    }
    // What the user changed is theirs: it is not said to be copied from anywhere.
    let derived: Vec<Value> = step["derived"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|place| {
            place
                .as_str()
                .and_then(|place| place.split('/').nth(1))
                .is_none_or(|key| !edited.contains(&key))
        })
        .cloned()
        .collect();
    // A step may allow itself what its tool says of the new values, up to what the tool may do in a workflow.
    let most = step["maxRisk"].as_str()?;
    let raised = resolved(&Value::Object(args.clone()), values)
        .filter(|resolved| accepts(tool, resolved, context))
        .and_then(|resolved| {
            let (new, ceiling) = (risk(tool, &resolved), ceiling(tool)?);
            (rank(new) > rank(most) && rank(new) <= rank(ceiling)).then_some(ceiling)
        });
    let mut next = step.clone();
    next["args"] = Value::Object(args);
    next["intent"] = "".into();
    next["derived"] = derived.into();
    next["maxRisk"] = raised.unwrap_or(most).into();
    Some(next)
}

/// The windows that show every step of an edited workflow (`editConfirmation`), when each would run.
fn questions(workflow: &Value, context: &Context) -> Result<Vec<Question>, &'static str> {
    let values = page::stand_ins(&workflow["params"]);
    let steps = workflow["steps"].as_array().ok_or("invalid")?;
    let mut lines = page::wrapped("These are the steps as you changed them. Nothing runs now.");
    let asks = workflow["params"]
        .as_array()
        .is_some_and(|params| params.iter().any(|param| param.get("default").is_none()));
    if asks {
        lines.extend(page::wrapped("A value in <…> is asked at each run."));
    }
    lines.push("Name:".to_string());
    lines.extend(page::data(workflow["name"].as_str().unwrap_or_default()));
    if let Some(about) = workflow["description"]
        .as_str()
        .filter(|about| !about.is_empty())
    {
        lines.push("About:".to_string());
        lines.extend(page::data(about));
    }
    let imported = workflow["source"] == "imported";
    for (at, step) in (1..).zip(steps) {
        let args = reviewed(step, &values, context).ok_or("not-runnable")?;
        lines.push(format!("Step {at} of {}:", steps.len()));
        let tool = step["tool"].as_str().unwrap_or_default();
        lines.extend(page::data(&words_of(tool, &args, context)));
        lines.extend(page::not_yours(step, imported));
    }
    page::paged(&lines, "Save the changes to this workflow?", "Save changes").ok_or("too-long")
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    const CONTEXT: Context<'static> = Context {
        now: 0,
        zone: &Utc,
        heard: false,
        turns: &[],
    };

    fn record() -> Record {
        let workflow = page::parse_workflow(&json!({
            "format": "beekeeper-workflow",
            "version": 1,
            "name": "Morning",
            "params": [{ "name": "app", "label": "Which app?", "type": "text" }],
            "steps": [
                { "id": "s1", "tool": "open_app", "args": { "name": { "param": "app" } }, "maxRisk": "low" },
                { "id": "s2", "tool": "set_volume", "args": { "action": "get" }, "maxRisk": "observe" },
                { "id": "s3", "tool": "start_timer", "args": { "seconds": 60, "label": "Tea" },
                  "maxRisk": "low", "derived": ["/label", "/seconds"] },
            ],
            "source": "recorded",
        }))
        .unwrap();
        Record {
            id: "morning-1".to_string(),
            created_at: 1,
            updated_at: 1,
            digest: page::digest(&workflow),
            workflow,
        }
    }

    fn change(steps: Value) -> Change {
        let record = record();
        parse(
            &json!({ "id": record.id, "digest": record.digest, "name": " Evening ",
            "description": "", "steps": steps }),
        )
        .unwrap()
    }

    #[test]
    fn steps_are_moved_removed_and_given_values() {
        let steps = json!([
            { "from": 2, "values": { "seconds": 90, "label": "" } },
            { "from": 1, "values": { "action": "mute" } },
        ]);
        let (workflow, questions) = edited(&record(), &change(steps), &CONTEXT)
            .unwrap()
            .unwrap();
        assert_eq!(workflow["name"], "Evening");
        // The step that asked for the app is gone, and so is its parameter.
        assert_eq!(workflow["params"], json!([]));
        assert_eq!(workflow["steps"][0]["args"], json!({ "seconds": 90 }));
        assert_eq!(workflow["steps"][0]["derived"], json!([]));
        // Muting changes something: the step may now.
        assert_eq!(workflow["steps"][1]["maxRisk"], "low");
        let shown: Vec<&str> = questions.iter().flat_map(|q| q.detail.lines()).collect();
        assert!(shown.contains(&"| start a 90-second timer"), "{shown:?}");
        assert_eq!(questions.last().map(|q| q.ok), Some("Save changes"));
    }

    #[test]
    fn a_value_that_the_tool_does_not_take_is_refused() {
        for (values, refusal) in [
            (json!({ "seconds": 0 }), "not-runnable"),
            (json!({ "seconds": "5" }), "invalid"),
            (json!({ "other": 1 }), "invalid"),
            (json!({ "label": "a\nb" }), "not-runnable"),
        ] {
            let steps = json!([{ "from": 2, "values": values }]);
            assert_eq!(
                edited(&record(), &change(steps), &CONTEXT),
                Err(refusal),
                "{values}"
            );
        }
        assert_eq!(
            edited(&record(), &change(json!([])), &CONTEXT),
            Err("invalid")
        );
        let twice = json!([{ "from": 0, "values": {} }, { "from": 0, "values": {} }]);
        assert_eq!(edited(&record(), &change(twice), &CONTEXT), Err("invalid"));
        let mut stale = change(json!([{ "from": 0, "values": {} }]));
        stale.digest = "0".repeat(64);
        assert_eq!(edited(&record(), &stale, &CONTEXT), Err("changed"));
        let mut drafted = change(json!([{ "from": 0, "values": {} }]));
        drafted.add = "then mute".to_string();
        assert_eq!(edited(&record(), &drafted, &CONTEXT), Err("no-model"));
    }

    #[test]
    fn nothing_changed_asks_nothing_and_fields_follow_the_tool() {
        let mut same = change(json!([
            { "from": 0, "values": {} },
            { "from": 1, "values": { "action": "get" } },
            { "from": 2, "values": { "seconds": 60.0 } },
        ]));
        same.name = "Morning".to_string();
        assert_eq!(edited(&record(), &same, &CONTEXT), Ok(None));
        let shown = editable(&record(), &CONTEXT);
        assert_eq!(shown["steps"][0]["asks"], json!(["Which app?"]));
        assert_eq!(shown["steps"][1]["fields"][0]["type"], "choice");
        assert_eq!(shown["steps"][2]["fields"][1]["max"], 86_400);
        assert_eq!(parse(&json!({ "id": "morning-1" })), None);
    }
}
