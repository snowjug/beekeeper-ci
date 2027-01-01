//! What the Workflows page of Settings shows and changes, from and to the Electron app's files, in their formats and
//! within their limits (`workflow.ts`, `workflowStore.ts`, `workflowHistory.ts`, `workflowPhrase.ts` and
//! `src/main/workflows`). No file or window is touched here.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use chrono::Datelike;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::commands::normalize::normalize;
use crate::commands::{self, Context, Intent};
use crate::memory;
use crate::recorder;
use crate::smart::guard;
use crate::text::{is_hidden, js_trim};
use crate::workflows;

/// The most that the files may weigh; the Electron app does not bound its phrases, times and triggers.
pub const STORE_BYTES: usize = 8 * 1024 * 1024;
pub const HISTORY_BYTES: usize = 2 * 1024 * 1024;
pub const IMPORT_BYTES: usize = 256 * 1024;
pub const SIDE_BYTES: usize = 4 * 1024 * 1024;

const MOST_WORKFLOWS: usize = 100;
const FILE_STEPS: usize = 50;
const MOST_RUNS: usize = 200;
const PAGE_RUNS: usize = 50;
/// The latest time that a `Date` shows, and the longest run: 366 days.
const MOST_TIME: u64 = 8_640_000_000_000_000;
const MOST_DURATION: u64 = 366 * 24 * 60 * 60 * 1000;
/// `Number.MAX_SAFE_INTEGER`.
const SAFE: f64 = 9_007_199_254_740_991.0;

const SOURCES: [&str; 5] = ["saved-task", "written", "drafted", "recorded", "imported"];
const RISKS: [&str; 5] = ["observe", "low", "medium", "high", "critical"];
const ENDINGS: [&str; 9] = [
    "done",
    "stopped",
    "declined",
    "refused",
    "failed",
    "not-allowed",
    "not-approved",
    "missing-value",
    "too-long",
];
const RESULTS: [&str; 7] = [
    "done",
    "declined",
    "stopped",
    "denied",
    "refused",
    "failed",
    "not-reached",
];

/// What reading a file of the Electron app found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum File {
    Absent,
    Bytes(Vec<u8>),
    /// Another program has it, or the user may not read it: it is left as it is.
    Locked,
    Unavailable,
}

/// What a file holds; one that is not there holds nothing yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded<T> {
    Ready(T),
    Locked,
    /// Not what it should be: kept until the user starts fresh, and known by the hash of its bytes.
    Damaged(String),
    Unavailable,
}

impl<T> Loaded<T> {
    pub fn state(&self) -> &'static str {
        match self {
            Loaded::Ready(_) => "ready",
            Loaded::Locked => "locked",
            Loaded::Damaged(_) => "damaged",
            Loaded::Unavailable => "unavailable",
        }
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Loaded::Ready(held) => Some(held),
            _ => None,
        }
    }
}

fn load<T: Default>(file: File, most: usize, read: fn(&[u8]) -> Option<T>) -> Loaded<T> {
    match file {
        File::Absent => Loaded::Ready(T::default()),
        File::Bytes(bytes) => match (bytes.len() <= most).then(|| read(&bytes)).flatten() {
            Some(held) => Loaded::Ready(held),
            None => Loaded::Damaged(sha256_hex(&bytes)),
        },
        File::Locked => Loaded::Locked,
        File::Unavailable => Loaded::Unavailable,
    }
}

/// A workflow as the Electron app keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub id: String,
    pub created_at: u64,
    pub updated_at: u64,
    /// Of what it is, not of where it came from: computed, never read.
    pub digest: String,
    /// As `parseWorkflow` gives it, with what may be left out filled in.
    pub workflow: Value,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Store {
    pub records: Vec<Record>,
    /// Records of the file that were left out: not valid, a repeated id, or past the most that are kept.
    pub dropped: usize,
}

impl Store {
    pub fn get(&self, id: &str) -> Option<&Record> {
        self.records.iter().find(|record| record.id == id)
    }
}

/// `workflows.json`.
pub fn load_store(file: File) -> Loaded<Store> {
    load(file, STORE_BYTES, read_store)
}

impl Loaded<Store> {
    /// Two looks that say the same are of the same list (`loadSignature`).
    pub fn signature(&self) -> String {
        match self {
            Loaded::Ready(store) => {
                let records: Vec<String> = store
                    .records
                    .iter()
                    .map(|record| format!("{}:{}", record.id, record.digest))
                    .collect();
                format!("ready|{}|{}", store.dropped, records.join(","))
            }
            Loaded::Damaged(hash) => format!("damaged|{hash}"),
            other => other.state().to_string(),
        }
    }
}

/// `{ "version": 1, <key>: [...] }` and nothing else.
fn list<'a>(data: &'a Value, key: &str) -> Option<&'a Vec<Value>> {
    let map = data.as_object().filter(|map| map.len() == 2)?;
    if map.get("version").and_then(whole) != Some(1) {
        return None;
    }
    map.get(key)?.as_array()
}

fn read_store(bytes: &[u8]) -> Option<Store> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let items = list(&data, "records")?;
    let mut records: Vec<Record> = Vec::new();
    for item in items {
        if records.len() == MOST_WORKFLOWS {
            break;
        }
        if let Some(read) = record(item)
            && !records.iter().any(|one| one.id == read.id)
        {
            records.push(read);
        }
    }
    let dropped = items.len() - records.len();
    Some(Store { records, dropped })
}

fn record(item: &Value) -> Option<Record> {
    let map = item.as_object().filter(|map| map.len() == 4)?;
    let id = map.get("id")?.as_str().filter(|id| is_id(id))?;
    let created_at = whole(map.get("createdAt")?)?;
    let updated_at = whole(map.get("updatedAt")?)?;
    let workflow = parse_workflow(map.get("workflow")?).ok()?;
    Some(Record {
        id: id.to_string(),
        created_at,
        updated_at,
        digest: digest(&workflow),
        workflow,
    })
}

/// The text of `workflows.json`.
pub fn store_text(records: &[Record]) -> String {
    let records: Vec<Value> = records
        .iter()
        .map(|record| {
            json!({
                "id": record.id,
                "createdAt": record.created_at,
                "updatedAt": record.updated_at,
                "workflow": record.workflow,
            })
        })
        .collect();
    canonical_json(&json!({ "version": 1, "records": records }))
}

/// An id that a workflow or a run may have (`isWorkflowId`, `isRunId`).
pub fn is_id(id: &str) -> bool {
    (8..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn whole(value: &Value) -> Option<u64> {
    value
        .as_f64()
        .filter(|n| n.fract() == 0.0 && (0.0..=SAFE).contains(n))
        .map(|n| n as u64)
}

/// A number as the commands read it: a whole one as an integer.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() <= SAFE {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn object<'a>(value: &'a Value, known: &[&str]) -> Option<&'a Map<String, Value>> {
    value
        .as_object()
        .filter(|map| map.keys().all(|key| known.contains(&key.as_str())))
}

fn exactly<'a>(value: &'a Value, fields: &[&str]) -> Option<&'a Map<String, Value>> {
    object(value, fields).filter(|map| map.len() == fields.len())
}

/// `textFault`: at most `most` characters, none hidden and no carriage return, and on one line with nothing at either
/// end where `one_line`.
fn fits(text: &str, most: usize, one_line: bool) -> bool {
    text.chars().count() <= most
        && !text.chars().any(|c| c == '\r' || is_hidden(c))
        && (!one_line
            || (!text.is_empty() && js_trim(text) == text && !text.contains(['\n', '\t'])))
}

fn text(value: &Value, most: usize, one_line: bool) -> Option<&str> {
    value.as_str().filter(|text| fits(text, most, one_line))
}

/// A name of `a-z`, digits, `_` (and `-` where `dash`) that starts with a letter, at most `most` long.
fn is_name(name: &str, most: usize, dash: bool) -> bool {
    name.len() <= most
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || (dash && b == b'-')
        })
}

/// `constructor` is a name that every JavaScript object has.
fn is_param_name(name: &str) -> bool {
    is_name(name, 30, false) && name != "constructor"
}

pub(crate) fn is_arg_key(key: &str) -> bool {
    const TAKEN: [&str; 7] = [
        "constructor",
        "hasOwnProperty",
        "isPrototypeOf",
        "propertyIsEnumerable",
        "toLocaleString",
        "toString",
        "valueOf",
    ];
    key.len() <= 40
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !TAKEN.contains(&key)
}

/// Why data is not a workflow that is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Invalid,
    TooBig,
}

/// `parseWorkflow`: checked field by field, with what may be left out given its value, so that a workflow has one form.
pub fn parse_workflow(input: &Value) -> Result<Value, Problem> {
    let workflow = read_workflow(input).ok_or(Problem::Invalid)?;
    // `workflowFileBytes`: what is kept must be what can be exported and read again, with its digest.
    let bytes = canonical_json(&Value::Object(identity(&workflow))).len();
    if bytes + r#","digest":"""#.len() + 64 > IMPORT_BYTES {
        return Err(Problem::TooBig);
    }
    Ok(workflow)
}

fn read_workflow(input: &Value) -> Option<Value> {
    let fields = [
        "format",
        "version",
        "name",
        "description",
        "params",
        "steps",
        "source",
    ];
    let map = object(input, &fields)?;
    if map.get("format")? != "beekeeper-workflow" || map.get("version")?.as_f64() != Some(1.0) {
        return None;
    }
    let name = text(map.get("name")?, 80, true)?;
    let description = match map.get("description") {
        Some(value) => text(value, 500, false)?,
        None => "",
    };
    let source = map
        .get("source")?
        .as_str()
        .filter(|source| SOURCES.contains(source))?;
    let params = match map.get("params") {
        Some(value) => read_params(value)?,
        None => Vec::new(),
    };
    let steps = read_steps(map.get("steps")?, &params)?;
    Some(json!({
        "format": "beekeeper-workflow",
        "version": 1,
        "name": name,
        "description": description,
        "params": params,
        "steps": steps,
        "source": source,
    }))
}

fn read_params(value: &Value) -> Option<Vec<Value>> {
    let items = value.as_array().filter(|items| items.len() <= 12)?;
    let params: Vec<Value> = items.iter().map(read_param).collect::<Option<_>>()?;
    let unique = params.iter().enumerate().all(|(at, one)| {
        params[..at]
            .iter()
            .all(|other| other["name"] != one["name"])
    });
    unique.then_some(params)
}

fn read_param(value: &Value) -> Option<Value> {
    let kind = value.get("type")?.as_str()?;
    let known: &[&str] = match kind {
        "text" => &["name", "label", "type", "default", "maxChars"],
        "number" => &["name", "label", "type", "default", "min", "max"],
        "boolean" => &["name", "label", "type", "default"],
        "choice" => &["name", "label", "type", "options", "default"],
        _ => return None,
    };
    let map = object(value, known)?;
    let name = map
        .get("name")?
        .as_str()
        .filter(|name| is_param_name(name))?;
    let label = text(map.get("label")?, 80, true)?;
    let default = map.get("default");
    let mut param = json!({ "name": name, "label": label, "type": kind });
    match kind {
        "text" => {
            let most = match map.get("maxChars") {
                Some(value) => Some(whole(value).filter(|most| (1..=2000).contains(most))?),
                None => None,
            };
            if let Some(default) = default {
                let most = most.map_or(2000, |most| most as usize);
                param["default"] = text(default, most, false)?.into();
            }
            if let Some(most) = most {
                param["maxChars"] = most.into();
            }
        }
        "number" => {
            let bound = |key: &str| match map.get(key) {
                Some(value) => value.as_f64().map(Some),
                None => Some(None),
            };
            let (min, max) = (bound("min")?, bound("max")?);
            if min.zip(max).is_some_and(|(min, max)| min > max) {
                return None;
            }
            if let Some(default) = default {
                default.as_f64().filter(|n| {
                    min.is_none_or(|min| *n >= min) && max.is_none_or(|max| *n <= max)
                })?;
                param["default"] = default.clone();
            }
            for key in ["min", "max"] {
                if let Some(bound) = map.get(key) {
                    param[key] = bound.clone();
                }
            }
        }
        "boolean" => {
            if let Some(default) = default {
                param["default"] = default.as_bool()?.into();
            }
        }
        _ => {
            let options = map
                .get("options")?
                .as_array()
                .filter(|options| (2..=12).contains(&options.len()))?;
            let valid = options.iter().enumerate().all(|(at, option)| {
                text(option, 80, true).is_some() && !options[..at].contains(option)
            });
            if !valid || default.is_some_and(|default| !options.contains(default)) {
                return None;
            }
            param["options"] = json!(options);
            if let Some(default) = default {
                param["default"] = default.clone();
            }
        }
    }
    Some(param)
}

/// The arguments of a step as they are read: how many nodes they have, and the parameters that they name.
#[derive(Default)]
struct Args {
    nodes: usize,
    refs: Vec<String>,
}

impl Args {
    fn node(&mut self, value: &Value, depth: usize) -> Option<Value> {
        self.nodes += 1;
        if self.nodes > 100 {
            return None;
        }
        match value {
            Value::Null | Value::Bool(_) | Value::Number(_) => Some(value.clone()),
            Value::String(text) => fits(text, 2000, false).then(|| value.clone()),
            Value::Array(items) => {
                if depth > 4 || items.len() > 50 {
                    return None;
                }
                let items = items.iter().map(|item| self.node(item, depth + 1));
                items.collect::<Option<Vec<_>>>().map(Value::Array)
            }
            Value::Object(map) if map.contains_key("param") => {
                let name = value["param"]
                    .as_str()
                    .filter(|name| map.len() == 1 && is_param_name(name))?;
                self.refs.push(name.to_string());
                Some(json!({ "param": name }))
            }
            Value::Object(map) => self.object(map, depth),
        }
    }

    fn object(&mut self, map: &Map<String, Value>, depth: usize) -> Option<Value> {
        if depth > 4 || map.len() > 20 {
            return None;
        }
        let mut read = Map::new();
        for (key, value) in map {
            if !is_arg_key(key) {
                return None;
            }
            read.insert(key.clone(), self.node(value, depth + 1)?);
        }
        Some(Value::Object(read))
    }
}

fn read_steps(value: &Value, params: &[Value]) -> Option<Vec<Value>> {
    let items = value
        .as_array()
        .filter(|items| (1..=FILE_STEPS).contains(&items.len()))?;
    let declared: Vec<&str> = params
        .iter()
        .filter_map(|param| param["name"].as_str())
        .collect();
    let mut used = HashSet::new();
    let mut steps: Vec<Value> = Vec::new();
    for item in items {
        let mut args = Args::default();
        let step = read_step(item, &mut args)?;
        let unknown = args
            .refs
            .iter()
            .any(|name| !declared.contains(&name.as_str()));
        if unknown || steps.iter().any(|one| one["id"] == step["id"]) {
            return None;
        }
        used.extend(args.refs);
        steps.push(step);
    }
    declared
        .iter()
        .all(|name| used.contains(*name))
        .then_some(steps)
}

fn read_step(value: &Value, args: &mut Args) -> Option<Value> {
    let map = object(
        value,
        &["id", "tool", "args", "intent", "maxRisk", "derived"],
    )?;
    let id = map.get("id")?.as_str().filter(|id| is_name(id, 40, true))?;
    let tool = map
        .get("tool")?
        .as_str()
        .filter(|tool| is_name(tool, 40, false))?;
    let risk = map
        .get("maxRisk")?
        .as_str()
        .filter(|risk| RISKS.contains(risk))?;
    let intent = match map.get("intent") {
        Some(value) => text(value, 200, false)?,
        None => "",
    };
    let arguments = args.object(map.get("args")?.as_object()?, 0)?;
    let derived = match map.get("derived") {
        Some(value) => read_derived(value, &arguments)?,
        None => Vec::new(),
    };
    Some(json!({
        "id": id,
        "tool": tool,
        "args": arguments,
        "intent": intent,
        "maxRisk": risk,
        "derived": derived,
    }))
}

/// The places of the literals that a model copied (`/items/0`), sorted, each naming a literal.
fn read_derived(value: &Value, args: &Value) -> Option<Vec<String>> {
    let items = value.as_array().filter(|items| items.len() <= 100)?;
    let mut places: Vec<String> = items
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|place| literal_at(args, place))
                .map(str::to_string)
        })
        .collect::<Option<_>>()?;
    places.sort();
    let unique = places.windows(2).all(|pair| pair[0] != pair[1]);
    unique.then_some(places)
}

/// Whether `place` names a text, a number, a flag or a null in the arguments (`literalAt`).
fn literal_at(args: &Value, place: &str) -> bool {
    let Some(path) = place.strip_prefix('/') else {
        return false;
    };
    let mut node = args;
    for part in path.split('/') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return false;
        }
        let next = match node {
            Value::Array(items) => Some(part)
                .filter(|part| *part == "0" || !part.starts_with('0'))
                .and_then(|part| part.parse::<usize>().ok())
                .and_then(|at| items.get(at)),
            Value::Object(map) if !map.contains_key("param") => map.get(part),
            _ => None,
        };
        let Some(next) = next else { return false };
        node = next;
    }
    !matches!(node, Value::Array(_) | Value::Object(_))
}

/// `canonicalJson`: the keys in order, no spaces, numbers and texts as JavaScript writes them.
pub fn canonical_json(value: &Value) -> String {
    match value {
        Value::Number(number) => js_number(number.as_f64().unwrap_or_default()),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(map) => {
            let mut fields: Vec<(&String, &Value)> = map.iter().collect();
            fields.sort_by_key(|(key, _)| *key);
            let fields: Vec<String> = fields
                .into_iter()
                .map(|(key, value)| {
                    format!("{}:{}", Value::from(key.as_str()), canonical_json(value))
                })
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        other => other.to_string(),
    }
}

/// A number as JavaScript writes it (`Number::toString`).
fn js_number(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    // The fewest digits that read back as the same number, and the power of ten.
    let short = format!("{:e}", x.abs());
    let (mantissa, power) = short.split_once('e').unwrap_or((short.as_str(), "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let k = digits.len() as i32;
    let n = power.parse::<i32>().unwrap_or_default() + 1;
    let body = if (k..=21).contains(&n) {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if (1..=21).contains(&n) {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if (-5..=0).contains(&n) {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        format!("{first}{point}{rest}e{:+}", n - 1)
    };
    if x < 0.0 { format!("-{body}") } else { body }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a workflow is, without where it came from.
fn identity(workflow: &Value) -> Map<String, Value> {
    workflow
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| key.as_str() != "source")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// `workflowDigest` of a parsed workflow.
pub fn digest(workflow: &Value) -> String {
    sha256_hex(canonical_json(&Value::Object(identity(workflow))).as_bytes())
}

/// The file of an export (`workflowFileText`): the workflow without its source, and its digest.
pub fn export_text(workflow: &Value) -> String {
    let mut file = identity(workflow);
    file.insert("digest".into(), digest(workflow).into());
    canonical_json(&Value::Object(file))
}

/// A name for the file of an export that every system takes (`fileNameOf`).
pub fn file_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "_ .-".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = plain.trim_matches([' ', '.']).chars().take(60).collect();
    let stem = Some(cut.trim())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("workflow");
    // A name that Windows reads as a device, whatever follows it.
    let head = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let device = matches!(head.as_str(), "con" | "prn" | "aux" | "nul")
        || (head.len() == 4
            && (head.starts_with("com") || head.starts_with("lpt"))
            && head.ends_with(|c: char| c.is_ascii_digit()));
    let guard = if device { "_" } else { "" };
    format!("{guard}{stem}.workflow.json")
}

/// `parseWorkflowFile`: a file is not trusted. It names no source, and its digest, when it has one, is of what it holds.
pub fn parse_file(text: &str) -> Result<Value, Problem> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > IMPORT_BYTES {
        return Err(Problem::TooBig);
    }
    let mut data: Map<String, Value> = serde_json::from_str(text).map_err(|_| Problem::Invalid)?;
    if data.contains_key("source") {
        return Err(Problem::Invalid);
    }
    let claimed = data.remove("digest");
    data.insert("source".into(), "imported".into());
    let workflow = parse_workflow(&Value::Object(data))?;
    if claimed.is_some_and(|claimed| claimed.as_str() != Some(digest(&workflow).as_str())) {
        return Err(Problem::Invalid);
    }
    Ok(workflow)
}

/// How one step of a run went.
#[derive(Debug, Clone, PartialEq)]
pub struct StepRun {
    pub step_id: String,
    pub result: &'static str,
    pub duration_ms: u64,
}

/// A run of the history: ids, words of closed lists and numbers, and no text of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {
    pub id: String,
    pub workflow_id: String,
    pub digest: String,
    pub started_at: u64,
    pub duration_ms: u64,
    pub ending: &'static str,
    pub steps: Vec<StepRun>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct History {
    /// The newest first.
    pub runs: Vec<RunRecord>,
    pub dropped: usize,
}

/// `workflow-history.json`.
pub fn load_history(file: File) -> Loaded<History> {
    load(file, HISTORY_BYTES, read_history)
}

fn read_history(bytes: &[u8]) -> Option<History> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let items = list(&data, "runs")?;
    let mut runs: Vec<RunRecord> = Vec::new();
    for item in items {
        if runs.len() == MOST_RUNS {
            break;
        }
        if let Some(run) = read_run(item)
            && !runs.iter().any(|one| one.id == run.id)
        {
            runs.push(run);
        }
    }
    let dropped = items.len() - runs.len();
    Some(History { runs, dropped })
}

fn word(value: &Value, words: &[&'static str]) -> Option<&'static str> {
    words
        .iter()
        .find(|word| value.as_str() == Some(**word))
        .copied()
}

fn within(value: &Value, most: u64) -> Option<u64> {
    whole(value).filter(|n| *n <= most)
}

fn read_run(value: &Value) -> Option<RunRecord> {
    let fields = [
        "id",
        "workflowId",
        "digest",
        "startedAt",
        "durationMs",
        "ending",
        "steps",
    ];
    exactly(value, &fields)?;
    let id = value["id"].as_str().filter(|id| is_id(id))?;
    let workflow_id = value["workflowId"].as_str().filter(|id| is_id(id))?;
    let digest = value["digest"].as_str().filter(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })?;
    let items = value["steps"]
        .as_array()
        .filter(|items| (1..=FILE_STEPS).contains(&items.len()))?;
    let mut steps: Vec<StepRun> = Vec::new();
    for item in items {
        exactly(item, &["stepId", "result", "durationMs"])?;
        let step_id = item["stepId"].as_str().filter(|id| is_name(id, 40, true))?;
        if steps.iter().any(|one| one.step_id == step_id) {
            return None;
        }
        steps.push(StepRun {
            step_id: step_id.to_string(),
            result: word(&item["result"], &RESULTS)?,
            duration_ms: within(&item["durationMs"], MOST_DURATION)?,
        });
    }
    Some(RunRecord {
        id: id.to_string(),
        workflow_id: workflow_id.to_string(),
        digest: digest.to_string(),
        started_at: within(&value["startedAt"], MOST_TIME)?,
        duration_ms: within(&value["durationMs"], MOST_DURATION)?,
        ending: word(&value["ending"], &ENDINGS)?,
        steps,
    })
}

/// The text of `workflow-history.json`.
pub fn history_text(runs: &[RunRecord]) -> String {
    let runs: Vec<Value> = runs
        .iter()
        .map(|run| {
            let steps: Vec<Value> = run
                .steps
                .iter()
                .map(|step| {
                    json!({
                        "stepId": step.step_id,
                        "result": step.result,
                        "durationMs": step.duration_ms,
                    })
                })
                .collect();
            json!({
                "id": run.id,
                "workflowId": run.workflow_id,
                "digest": run.digest,
                "startedAt": run.started_at,
                "durationMs": run.duration_ms,
                "ending": run.ending,
                "steps": steps,
            })
        })
        .collect();
    canonical_json(&json!({ "version": 1, "runs": runs }))
}

/// The history's record of a run of a saved workflow, without the id that the app gives it. `went` says how each step
/// that began ended, and how long it took. None for a workflow that the Electron app would not read, and for a run that
/// began no step.
pub fn run_record(
    workflow_id: &str,
    saved: &Value,
    went: &[(&str, u64)],
    started_at: i64,
    duration_ms: u64,
) -> Option<Value> {
    let workflow = parse_workflow(saved).ok()?;
    let steps = workflow["steps"].as_array()?;
    if went.is_empty() || went.len() > steps.len() {
        return None;
    }
    let ending = match went.iter().find(|(result, _)| *result != "done") {
        None if went.len() < steps.len() => "stopped",
        None => "done",
        Some(("denied", _)) => "refused",
        Some(("stopped", _)) => "stopped",
        Some(_) => "failed",
    };
    let steps: Vec<Value> = steps
        .iter()
        .enumerate()
        .map(|(at, step)| {
            let (result, ms) = went.get(at).copied().unwrap_or(("not-reached", 0));
            json!({ "stepId": step["id"], "result": result, "durationMs": ms })
        })
        .collect();
    Some(json!({
        "workflowId": workflow_id,
        "digest": digest(&workflow),
        "startedAt": started_at.max(0),
        "durationMs": duration_ms,
        "ending": ending,
        "steps": steps,
    }))
}

/// The runs with `run` (of `run_record`) at their head under `id`, the oldest gone past 200; None when it is no run
/// that the file may hold.
pub fn add_run(history: &History, run: &Value, id: &str) -> Option<Vec<RunRecord>> {
    let mut run = run.clone();
    run.as_object_mut()?.insert("id".into(), id.into());
    let run = read_run(&run)?;
    if history.runs.iter().any(|one| one.id == run.id) {
        return None;
    }
    let older = history.runs.iter().cloned();
    Some(std::iter::once(run).chain(older).take(MOST_RUNS).collect())
}

/// What the page sends back to clear the history that it saw.
pub fn stamp(history: &Loaded<History>) -> String {
    let (runs, dropped) = history
        .ready()
        .map_or((&[][..], 0), |held| (held.runs.as_slice(), held.dropped));
    let newest = runs.first().map_or("", |run| run.id.as_str());
    format!("{}|{dropped}|{}|{newest}", history.state(), runs.len())
}

/// How often each step of these runs of one workflow did not work, in the order of `reportOf`: by the place where it
/// first stands, then by its id.
fn not_working(runs: &[&RunRecord]) -> Vec<usize> {
    let mut steps: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for run in runs {
        for (at, step) in run.steps.iter().enumerate() {
            let (place, count) = steps.entry(step.step_id.as_str()).or_insert((at, 0));
            *place = (*place).min(at);
            if matches!(step.result, "refused" | "denied" | "failed") {
                *count += 1;
            }
        }
    }
    let mut steps: Vec<(usize, usize)> = steps.into_values().collect();
    steps.sort_by_key(|(place, _)| *place);
    steps.into_iter().map(|(_, count)| count).collect()
}

/// The first step with the most failures, at least `least` of them: its place from 1, and how many.
fn worst(counts: &[usize], least: usize) -> Option<(usize, usize)> {
    counts
        .iter()
        .enumerate()
        .filter(|&(_, &count)| count >= least)
        .rev()
        .max_by_key(|&(_, &count)| count)
        .map(|(at, &count)| (at + 1, count))
}

/// A run of the workflow as it is now: before a change, its steps were other steps.
fn ran_as_is(run: &RunRecord, record: &Record) -> bool {
    run.workflow_id == record.id && run.digest == record.digest
}

/// A step that did not work in two or more of the newest five runs (LE-16).
fn failing(runs: &[RunRecord], record: &Record) -> Option<Value> {
    let recent: Vec<&RunRecord> = runs
        .iter()
        .filter(|run| ran_as_is(run, record))
        .take(5)
        .collect();
    let (step, count) = worst(&not_working(&recent), 2)?;
    Some(json!({ "step": step, "notWorking": count, "runs": recent.len() }))
}

/// For each workflow that has one, the step that did not work most often.
fn trouble(runs: &[RunRecord], records: &[Record]) -> Vec<Value> {
    let mut records: Vec<&Record> = records.iter().collect();
    records.sort_by(|a, b| a.id.cmp(&b.id));
    let mut found: Vec<(usize, Value)> = records
        .into_iter()
        .filter_map(|record| {
            let mine: Vec<&RunRecord> = runs.iter().filter(|run| ran_as_is(run, record)).collect();
            let (step, count) = worst(&not_working(&mine), 1)?;
            let trouble = json!({
                "id": record.id,
                "name": record.workflow["name"],
                "step": step,
                "notWorking": count,
                "runs": mine.len(),
            });
            Some((count, trouble))
        })
        .collect();
    found.sort_by_key(|(count, _)| Reverse(*count));
    found.into_iter().map(|(_, trouble)| trouble).collect()
}

fn history_page(history: &Loaded<History>, records: &[Record], enabled: bool) -> Value {
    let (runs, dropped) = history
        .ready()
        .map_or((&[][..], 0), |held| (held.runs.as_slice(), held.dropped));
    let listed: Vec<Value> = runs
        .iter()
        .take(PAGE_RUNS)
        .map(|run| {
            let named = records.iter().find(|record| record.id == run.workflow_id);
            json!({
                "id": run.id,
                "name": named.map(|record| &record.workflow["name"]),
                "startedAt": run.started_at,
                "durationMs": run.duration_ms,
                "ending": run.ending,
                "stepsDone": run.steps.iter().filter(|step| step.result == "done").count(),
                "stepCount": run.steps.len(),
            })
        })
        .collect();
    json!({
        "state": history.state(),
        "enabled": enabled,
        "dropped": dropped,
        "total": runs.len(),
        "runs": listed,
        "trouble": trouble(runs, records),
        "stamp": stamp(history),
    })
}

/// What the page shows besides the files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Switches {
    pub enabled: bool,
    pub history: bool,
    pub private: bool,
    /// A window of the system of the page is open.
    pub confirming: bool,
    pub revision: u64,
    /// A recording that is on or waits.
    pub recording: Option<recorder::Status>,
}

/// `WorkflowsView`: this app offers nothing on its own, drafts and puts back nothing.
pub fn view(
    store: &Loaded<Store>,
    history: &Loaded<History>,
    phrases: &BTreeMap<String, String>,
    switches: &Switches,
) -> Value {
    let (records, dropped) = store
        .ready()
        .map_or((&[][..], 0), |held| (held.records.as_slice(), held.dropped));
    let runs = history.ready().map_or(&[][..], |held| held.runs.as_slice());
    let workflows: Vec<Value> = records
        .iter()
        .map(|record| {
            let workflow = &record.workflow;
            let length = |key: &str| workflow[key].as_array().map_or(0, Vec::len);
            let mut item = json!({
                "id": record.id,
                "name": workflow["name"],
                "description": workflow["description"],
                "digest": record.digest,
                "source": workflow["source"],
                "stepCount": length("steps"),
                "paramCount": length("params"),
                "createdAt": record.created_at,
                "updatedAt": record.updated_at,
                "params": workflow["params"],
                "undoable": 0,
                "schedulable": false,
            });
            if let Some(phrase) = phrases.get(&record.id) {
                item["phrase"] = phrase.as_str().into();
            }
            if let Some(failing) = failing(runs, record) {
                item["failing"] = failing;
            }
            item
        })
        .collect();
    json!({
        "state": store.state(),
        "enabled": switches.enabled,
        "private": switches.private,
        "dropped": dropped,
        "revision": switches.revision,
        "workflows": workflows,
        "history": history_page(history, records, switches.history),
        "confirming": switches.confirming,
        "drafting": false,
        "puttingBack": false,
        "offersPaused": false,
        // The page counts programs, as the Electron app notes them: here, the steps noted.
        "recording": switches.recording.map(|held| json!({
            "state": if held.on { "recording" } else { "ended" },
            "since": held.since,
            "apps": held.steps,
        })),
    })
}

/// The phrases of `workflow-phrases.json`, as its schema has them; None for a file that does not hold that.
pub fn read_phrases(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let map = exactly(&data, &["version", "phrases"])?;
    if map.get("version").and_then(whole) != Some(1) {
        return None;
    }
    map.get("phrases")?
        .as_object()?
        .iter()
        .map(|(id, phrase)| {
            let phrase = phrase
                .as_str()
                .filter(|phrase| is_id(id) && phrase.encode_utf16().count() <= 80)?;
            Some((id.clone(), phrase.to_string()))
        })
        .collect()
}

/// As the Electron app's `JsonStore` writes a document.
fn document_text(document: &Value) -> String {
    format!("{document:#}\n")
}

pub fn phrases_text(phrases: &BTreeMap<String, String>) -> String {
    document_text(&json!({ "version": 1, "phrases": phrases }))
}

/// Whether Beekeeper reads these words as something of its own: a command, words of a recording, or words for the memory
/// (`readsAsRequest`).
fn reads(words: &str, context: &Context) -> bool {
    commands::understand(words, context).0.is_some()
        || recorder::said(words).is_some()
        || memory::parse(words).is_some()
        || memory::missed(words).is_some()
}

/// The phrases with the voice command of `id` given or taken away (`setPhrase`), or why the page is refused. Phrases of
/// workflows that are not kept go when one is given.
pub fn with_phrase(
    phrases: &BTreeMap<String, String>,
    id: &str,
    phrase: Option<&str>,
    records: &[Record],
    context: &Context,
) -> Result<BTreeMap<String, String>, &'static str> {
    let mut next = phrases.clone();
    let Some(phrase) = phrase else {
        next.remove(id);
        return Ok(next);
    };
    let words = js_trim(phrase);
    if words.encode_utf16().count() > 80 {
        return Err("long");
    }
    let key = workflows::phrase_key(words);
    if key.split(' ').filter(|word| !word.is_empty()).count() < 2 {
        return Err("short");
    }
    if reads(words, context) || reads(&key, context) {
        return Err("reserved");
    }
    next.retain(|other, _| records.iter().any(|record| record.id == *other));
    if next
        .iter()
        .any(|(other, phrase)| other != id && workflows::phrase_key(phrase) == key)
    {
        return Err("taken");
    }
    next.insert(id.to_string(), words.to_string());
    Ok(next)
}

/// The Electron app's file of phrases, times or triggers (`section`) without the entry of `id`, or without any for
/// None. None when nothing changes, and for a file that is not what it should be, which is the Electron app's to set
/// aside.
pub fn without(bytes: &[u8], section: &str, id: Option<&str>) -> Option<String> {
    let mut data: Value = serde_json::from_slice(bytes).ok()?;
    if data.get("version").and_then(whole) != Some(1) {
        return None;
    }
    let entries = data.get_mut(section)?.as_object_mut()?;
    match id {
        Some(id) => {
            entries.remove(id)?;
        }
        None if entries.is_empty() => return None,
        None => entries.clear(),
    }
    Some(document_text(&data))
}

/// The values of a run, each the one that the page sent or the parameter's default (`resolveParams`); None when one is
/// missing, does not fit, or is of no parameter.
pub fn values_of(params: &Value, given: &Map<String, Value>) -> Option<Map<String, Value>> {
    let params = params.as_array()?;
    let named = |name: &String| params.iter().any(|param| param["name"] == name.as_str());
    if !given.keys().all(named) {
        return None;
    }
    params
        .iter()
        .map(|param| {
            let name = param["name"].as_str()?;
            let value = given.get(name).or_else(|| param.get("default"))?;
            if !fits_param(param, value) {
                return None;
            }
            let value = match value.as_f64() {
                Some(n) => number(n),
                None => value.clone(),
            };
            Some((name.to_string(), value))
        })
        .collect()
}

fn fits_param(param: &Value, value: &Value) -> bool {
    match param["type"].as_str() {
        Some("text") => {
            let most = whole(&param["maxChars"]).map_or(2000, |most| most as usize);
            value.as_str().is_some_and(|text| fits(text, most, false))
        }
        Some("number") => value.as_f64().is_some_and(|n| {
            param["min"].as_f64().is_none_or(|min| n >= min)
                && param["max"].as_f64().is_none_or(|max| n <= max)
        }),
        Some("boolean") => value.is_boolean(),
        Some("choice") => param["options"]
            .as_array()
            .is_some_and(|options| options.contains(value)),
        _ => false,
    }
}

/// A change of the list that can't be taken back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Delete(String),
    Clear,
    Repair,
    StartFresh,
}

/// A question for a window of the system, and the button that does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub detail: String,
    pub ok: &'static str,
}

impl Question {
    fn new(title: &str, detail: impl Into<String>, ok: &'static str) -> Self {
        Self {
            title: title.to_string(),
            detail: detail.into(),
            ok,
        }
    }
}

fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// What to ask before `edit` of the list as it is (`destructiveConfirmation`), or why there is nothing to ask.
pub fn question(edit: &Edit, store: &Loaded<Store>) -> Result<Question, &'static str> {
    let records = store
        .ready()
        .map_or(&[][..], |held| held.records.as_slice());
    let dropped = store.ready().map_or(0, |held| held.dropped);
    match edit {
        Edit::Delete(id) => {
            let record = records.iter().find(|record| record.id == *id);
            let record = record.ok_or("missing")?;
            let mut detail = vec!["This cannot be undone.".to_string()];
            detail.extend(data(record.workflow["name"].as_str().unwrap_or_default()));
            let detail = detail.join("\n");
            Ok(Question::new("Delete this workflow?", detail, "Delete"))
        }
        Edit::Clear => {
            if records.is_empty() {
                return Err("not-needed");
            }
            let count = counted(records.len(), "workflow");
            let mut detail = format!("{count} will be deleted. This cannot be undone.");
            if dropped > 0 {
                let unread = counted(dropped, "unreadable record");
                detail = format!("{detail}\n{unread} go too. A copy of the file is kept.");
            }
            Ok(Question::new(
                "Delete all your workflows?",
                detail,
                "Delete all",
            ))
        }
        Edit::Repair => match store {
            Loaded::Ready(held) if held.dropped > 0 => {
                let unread = counted(held.dropped, "record");
                let detail = format!("{unread} can't be read. A copy of the file is kept.");
                Ok(Question::new("Repair your workflows?", detail, "Repair"))
            }
            Loaded::Ready(_) => Err("not-needed"),
            _ => Err("unreadable"),
        },
        Edit::StartFresh => match store {
            Loaded::Damaged(_) => Ok(Question::new(
                "Start your workflows again?",
                "The file can't be read. It is kept aside, and the list starts empty.",
                "Start again",
            )),
            _ => Err("not-needed"),
        },
    }
}

/// What the yes to an `Edit` writes.
#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    Nothing,
    /// These records, after a copy of the file is kept when `backup`.
    List {
        records: Vec<Record>,
        backup: bool,
    },
    /// The damaged file with this hash is put aside.
    PutAside(String),
}

/// `WorkflowStore`: what the yes to `edit` writes, from the list as it is then.
pub fn apply(edit: &Edit, store: &Loaded<Store>) -> Result<Write, &'static str> {
    let held = match (edit, store) {
        (Edit::StartFresh, Loaded::Damaged(hash)) => return Ok(Write::PutAside(hash.clone())),
        (Edit::StartFresh, _) => return Err("not-needed"),
        (_, Loaded::Ready(held)) => held,
        _ => return Err("unreadable"),
    };
    let list = |records, backup| Ok(Write::List { records, backup });
    match edit {
        Edit::Delete(_) if held.dropped > 0 => Err("needs-repair"),
        Edit::Delete(id) if held.get(id).is_none() => Err("missing"),
        Edit::Delete(id) => {
            let others = held.records.iter().filter(|record| record.id != *id);
            list(others.cloned().collect(), false)
        }
        Edit::Clear if held.records.is_empty() && held.dropped == 0 => Ok(Write::Nothing),
        Edit::Clear => list(Vec::new(), held.dropped > 0),
        Edit::Repair if held.dropped == 0 => Err("not-needed"),
        Edit::Repair => list(held.records.clone(), true),
        Edit::StartFresh => Err("not-needed"),
    }
}

/// What to ask before the history is deleted, or a damaged one started again.
pub fn history_question(
    start_fresh: bool,
    history: &Loaded<History>,
) -> Result<Question, &'static str> {
    match history {
        Loaded::Damaged(_) if start_fresh => Ok(Question::new(
            "Start the history again?",
            "The file can't be read. It is kept aside, and the history starts empty.",
            "Start again",
        )),
        _ if start_fresh => Err("not-needed"),
        Loaded::Ready(held) if held.runs.is_empty() && held.dropped == 0 => Err("not-needed"),
        Loaded::Ready(held) => {
            let runs = counted(held.runs.len(), "run");
            let detail = format!("{runs} will be deleted. Your workflows stay.");
            Ok(Question::new(
                "Delete the history?",
                detail,
                "Delete history",
            ))
        }
        _ => Err("unreadable"),
    }
}

/// What the yes to a change of the history writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryWrite {
    Nothing,
    Empty,
    PutAside(String),
}

pub fn apply_history(
    start_fresh: bool,
    history: &Loaded<History>,
) -> Result<HistoryWrite, &'static str> {
    match history {
        Loaded::Damaged(hash) if start_fresh => Ok(HistoryWrite::PutAside(hash.clone())),
        _ if start_fresh => Err("not-needed"),
        Loaded::Ready(held) if held.runs.is_empty() && held.dropped == 0 => {
            Ok(HistoryWrite::Nothing)
        }
        Loaded::Ready(_) => Ok(HistoryWrite::Empty),
        _ => Err("unreadable"),
    }
}

/// What keeping an imported or recorded workflow comes to.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    /// It is there already, under this id.
    Unchanged(String),
    Added(Vec<Record>),
}

/// `WorkflowStore.save` of a new workflow under `id`.
pub fn keep(
    store: &Loaded<Store>,
    workflow: Value,
    id: &str,
    now: u64,
) -> Result<Kept, &'static str> {
    let Loaded::Ready(held) = store else {
        return Err("failed");
    };
    if held.dropped > 0 {
        return Err("needs-repair");
    }
    let digest = digest(&workflow);
    if let Some(same) = held.records.iter().find(|record| record.digest == digest) {
        return Ok(Kept::Unchanged(same.id.clone()));
    }
    if held.records.len() >= MOST_WORKFLOWS {
        return Err("full");
    }
    if !is_id(id) || held.get(id).is_some() {
        return Err("failed");
    }
    let mut records = held.records.clone();
    records.push(Record {
        id: id.to_string(),
        created_at: now,
        updated_at: now,
        digest,
        workflow,
    });
    if store_text(&records).len() > STORE_BYTES {
        return Err("full");
    }
    Ok(Kept::Added(records))
}

/// `WorkflowStore.replace`: `workflow` in the place of the one of `id` that had the digest `seen`; None when it is the
/// same workflow.
pub fn replace(
    store: &Loaded<Store>,
    id: &str,
    workflow: Value,
    seen: &str,
    now: u64,
) -> Result<Option<Vec<Record>>, &'static str> {
    let Loaded::Ready(held) = store else {
        return Err("unreadable");
    };
    if held.dropped > 0 {
        return Err("needs-repair");
    }
    let old = held.get(id).ok_or("missing")?;
    if old.digest != seen {
        return Err("changed");
    }
    let digest = digest(&workflow);
    if old.digest == digest {
        return Ok(None);
    }
    let new = Record {
        id: old.id.clone(),
        created_at: old.created_at,
        updated_at: now,
        digest,
        workflow,
    };
    let records: Vec<Record> = held
        .records
        .iter()
        .map(|one| (if one.id == id { &new } else { one }).clone())
        .collect();
    if store_text(&records).len() > STORE_BYTES {
        return Err("full");
    }
    Ok(Some(records))
}

/// Why a file's workflow can't be kept here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unimportable {
    NotRunnable,
    TooLong,
}

/// The arguments that the Electron app's tool takes (`commandTools.ts`); None for a tool that no workflow holds.
fn takes(tool: &str) -> Option<&'static [&'static str]> {
    Some(match tool {
        "open_app" => &["name"],
        "open_website" => &["address"],
        "search_web" => &["query", "engine"],
        "play_youtube" => &["query"],
        "open_windows_settings" => &["page"],
        "set_volume" | "set_brightness" => &["action", "percent", "amount"],
        "set_dark_mode" => &["mode"],
        "start_timer" => &["seconds", "label"],
        "set_alarm" => &["at", "repeating"],
        "set_reminder" => &["at", "text", "repeating"],
        "add_note" => &["text"],
        "calculate" => &["expression"],
        "convert_units" => &["value", "from", "to"],
        "get_time" => &["focus", "place"],
        _ => return None,
    })
}

/// What each parameter is given for a review (`valuesForReview`): its default, or what stands for it.
pub(crate) fn stand_ins(params: &Value) -> Map<String, Value> {
    params
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|param| {
            let name = param["name"].as_str()?;
            let stand_in = || match param["type"].as_str() {
                Some("boolean") => json!(false),
                Some("number") => {
                    let low = param["min"].as_f64().unwrap_or_default();
                    number(param["max"].as_f64().map_or(low, |max| low.min(max)))
                }
                Some("choice") => param["options"][0].clone(),
                _ => {
                    let most = whole(&param["maxChars"]).map_or(2000, |most| most as usize);
                    let label = param["label"].as_str().unwrap_or_default();
                    let asked: String = format!("<{label}>").chars().take(most).collect();
                    asked.into()
                }
            };
            let value = param.get("default").cloned().unwrap_or_else(stand_in);
            Some((name.to_string(), value))
        })
        .collect()
}

/// A window holds this many lines of this many characters, and there are no more windows than `PAGES`.
const COLUMNS: usize = 64;
const PAGE_LINES: usize = 16;
const PAGES: usize = 12;

/// Lines in windows of the system, read one after the other, the last one's button `ok`; None when they are too many.
pub(crate) fn paged(lines: &[String], title: &str, ok: &'static str) -> Option<Vec<Question>> {
    let pages: Vec<&[String]> = lines.chunks(PAGE_LINES).collect();
    if pages.len() > PAGES {
        return None;
    }
    let count = pages.len();
    let questions = pages.into_iter().enumerate().map(|(at, page)| {
        let part = if count == 1 {
            String::new()
        } else {
            format!(" ({} of {count})", at + 1)
        };
        Question {
            title: format!("{title}{part}"),
            detail: page.join("\n"),
            ok: if at + 1 == count { ok } else { "Next" },
        }
    });
    Some(questions.collect())
}

/// A command in words (`guard::describe`), as the window that asks before a run says it.
pub(crate) fn in_words(id: &'static str, slots: Value, context: &Context) -> String {
    let year = context.zone.local(context.now).year();
    let intent = Intent {
        id,
        score: 1.0,
        slots,
        input: normalize(id),
    };
    guard::describe(&intent, |at| {
        let at = context.zone.local(at);
        let format = if at.year() == year {
            "%a %-d %b %H:%M"
        } else {
            "%a %-d %b %Y %H:%M"
        };
        at.format(format).to_string()
    })
}

/// The values of a step that a model chose (`derived`), or every text and number of one from a file, to be checked.
pub(crate) fn not_yours(step: &Value, imported: bool) -> Vec<String> {
    let args = &step["args"];
    let places: Vec<String> = if imported {
        args.as_object()
            .into_iter()
            .flatten()
            .filter(|(_, value)| value.is_string() || value.is_number())
            .map(|(key, _)| format!("/{key}"))
            .collect()
    } else {
        step["derived"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|place| place.as_str().map(str::to_string))
            .collect()
    };
    let lines: Vec<String> = places
        .iter()
        .filter_map(|place| {
            let value = args
                .pointer(place)
                .filter(|value| !value.is_object() && !value.is_array())?;
            let shown = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string);
            Some(data(&format!("{place}: {shown}")))
        })
        .flatten()
        .collect();
    if lines.is_empty() {
        return lines;
    }
    let mut all = vec!["Not from your words:".to_string()];
    all.extend(lines);
    all
}

/// Every step and every value of a file's workflow, to be read before it is kept (`importConfirmation`). Only a
/// workflow that this app runs, by its voice command or its page, is kept.
pub fn import_questions(
    workflow: &Value,
    context: &Context,
) -> Result<Vec<Question>, Unimportable> {
    let steps = workflow["steps"]
        .as_array()
        .ok_or(Unimportable::NotRunnable)?;
    if steps.len() > workflows::MOST_STEPS {
        return Err(Unimportable::TooLong);
    }
    let allowed = steps.iter().all(|step| {
        let tool = step["tool"].as_str().unwrap_or_default();
        // The tool's ceiling: a sum or the time may only be looked at.
        let looks = matches!(tool, "calculate" | "convert_units" | "get_time");
        (step["maxRisk"] == "observe" || (step["maxRisk"] == "low" && !looks))
            && takes(tool).is_some_and(|known| {
                step["args"]
                    .as_object()
                    .is_some_and(|args| args.keys().all(|key| known.contains(&key.as_str())))
            })
    });
    if !allowed {
        return Err(Unimportable::NotRunnable);
    }
    let values = stand_ins(&workflow["params"]);
    let planned = workflows::chosen("", workflow, &values, context)
        .steps
        .map_err(|_| Unimportable::NotRunnable)?;
    let said: Vec<String> = planned
        .into_iter()
        .map(|(id, slots)| in_words(id, slots, context))
        .collect();
    // As the window that asks before a run: each step whole on one line.
    if said
        .iter()
        .any(|line| line.contains(['\n', '\r', '\t', '\u{2028}', '\u{2029}']))
    {
        return Err(Unimportable::NotRunnable);
    }
    if said.iter().any(|line| line.chars().count() > 300)
        || said.iter().map(|line| line.chars().count()).sum::<usize>() > 2000
    {
        return Err(Unimportable::TooLong);
    }
    let mut lines = wrapped("This workflow comes from a file. It runs only when you ask.");
    let asks = workflow["params"]
        .as_array()
        .is_some_and(|params| params.iter().any(|param| param.get("default").is_none()));
    if asks {
        lines.extend(wrapped("A value in <…> is asked at each run."));
    }
    lines.push("Name:".to_string());
    lines.extend(data(workflow["name"].as_str().unwrap_or_default()));
    if let Some(about) = workflow["description"]
        .as_str()
        .filter(|about| !about.is_empty())
    {
        lines.push("About:".to_string());
        lines.extend(data(about));
    }
    for (at, (said, step)) in said.iter().zip(steps).enumerate() {
        lines.push(format!("Step {} of {}:", at + 1, steps.len()));
        lines.extend(data(said));
        let values: Vec<String> = step["args"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| match value {
                Value::String(text) => Some(format!("{key}: {text}")),
                Value::Number(number) => Some(format!("{key}: {number}")),
                _ => None,
            })
            .collect();
        if !values.is_empty() {
            lines.push("From the file:".to_string());
            lines.extend(values.iter().flat_map(|value| data(value)));
        }
    }
    paged(&lines, "Keep this workflow from a file?", "Keep workflow").ok_or(Unimportable::TooLong)
}

/// `text` in lines of at most `width` characters, broken before blanks where there are some, with nothing lost.
fn lines_of(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut start = 0;
    while chars.len() - start > width {
        let cut = (start + 1..=start + width)
            .rev()
            .find(|&at| chars[at] == ' ' && chars[at - 1] != ' ')
            .unwrap_or(start + width);
        lines.push(chars[start..cut].iter().collect());
        start = cut;
    }
    lines.push(chars[start..].iter().collect());
    lines
}

pub(crate) fn wrapped(words: &str) -> Vec<String> {
    lines_of(words, COLUMNS)
}

/// A text of a workflow on lines that say that it is data (`| `, and `|+` where one goes on), so that it can't pass for
/// Beekeeper's own words.
pub(crate) fn data(text: &str) -> Vec<String> {
    text.replace('\t', " ")
        .split(['\n', '\u{2028}', '\u{2029}'])
        .flat_map(|written| {
            let lines = lines_of(written.trim(), COLUMNS - 2);
            lines.into_iter().enumerate().map(|(at, line)| {
                let mark = if at == 0 { "| " } else { "|+" };
                format!("{mark}{line}").trim_end().to_string()
            })
        })
        .collect()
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

    fn sample() -> Value {
        json!({
            "format": "beekeeper-workflow",
            "version": 1,
            "name": "Morning",
            "params": [
                { "name": "level", "label": "Volume?", "type": "number", "default": 30, "min": 0, "max": 100 }
            ],
            "steps": [
                { "id": "open", "tool": "open_app", "args": { "name": "notepad" }, "maxRisk": "low" },
                { "id": "quiet", "tool": "set_volume",
                  "args": { "action": "set", "percent": { "param": "level" } }, "maxRisk": "low" }
            ],
            "source": "written"
        })
    }

    /// `workflows.json` as the Electron app writes the sample (`storedFileText`).
    const ELECTRON: &str = concat!(
        r#"{"records":[{"createdAt":1,"id":"morning-1","updatedAt":2,"workflow":{"description":"","#,
        r#""format":"beekeeper-workflow","name":"Morning","params":[{"default":30,"label":"Volume?","#,
        r#""max":100,"min":0,"name":"level","type":"number"}],"source":"written","steps":[{"args":"#,
        r#"{"name":"notepad"},"derived":[],"id":"open","intent":"","maxRisk":"low","tool":"open_app"},"#,
        r#"{"args":{"action":"set","percent":{"param":"level"}},"derived":[],"id":"quiet","#,
        r#""intent":"","maxRisk":"low","tool":"set_volume"}],"version":1}}],"version":1}"#
    );

    fn store(text: &str) -> Loaded<Store> {
        load_store(File::Bytes(text.as_bytes().to_vec()))
    }

    /// The sample brought in from the file of an export, under `name`.
    fn brought_in(name: &str) -> Value {
        let mut workflow = sample();
        workflow["name"] = name.into();
        parse_file(&export_text(&parse_workflow(&workflow).unwrap())).unwrap()
    }

    #[test]
    fn the_electron_file_is_read_and_written_as_it_is() {
        let loaded = store(ELECTRON);
        let held = loaded.ready().unwrap();
        assert_eq!((held.records.len(), held.dropped), (1, 0));
        assert_eq!(store_text(&held.records), ELECTRON);

        let Ok(Kept::Added(records)) = keep(&loaded, brought_in("Evening"), "imported-2", 5) else {
            panic!("not added");
        };
        let next = store(&store_text(&records));
        assert_eq!(
            next.ready().map(|s| (s.records.len(), s.dropped)),
            Some((2, 0))
        );
        // The digest is of what it is, so the file of the first is the first again.
        assert_eq!(
            keep(&loaded, brought_in("Morning"), "imported-3", 5),
            Ok(Kept::Unchanged("morning-1".to_string()))
        );

        let Ok(Write::List { records, backup }) =
            apply(&Edit::Delete("morning-1".to_string()), &loaded)
        else {
            panic!("not deleted");
        };
        assert!(!backup);
        assert_eq!(store_text(&records), r#"{"records":[],"version":1}"#);
    }

    #[test]
    fn a_changed_workflow_takes_the_place_of_the_one_it_was_made_from() {
        let loaded = store(ELECTRON);
        let old = loaded.ready().unwrap().records[0].clone();
        let mut changed = old.workflow.clone();
        changed["name"] = "Evening".into();
        let records = replace(&loaded, "morning-1", changed.clone(), &old.digest, 9);
        let records = records.unwrap().unwrap();
        assert_eq!(
            (records[0].created_at, records[0].updated_at, records.len()),
            (1, 9, 1)
        );
        let next = store(&store_text(&records));
        assert_eq!(next.ready().unwrap().records[0].workflow["name"], "Evening");
        assert_eq!(
            replace(&loaded, "morning-1", old.workflow.clone(), &old.digest, 9),
            Ok(None)
        );
        assert_eq!(
            replace(&next, "morning-1", changed, &old.digest, 9),
            Err("changed")
        );
    }

    #[test]
    fn a_damaged_or_partly_read_file_is_kept() {
        assert_eq!(store("{").state(), "damaged");
        assert_eq!(
            store("\u{feff}{\"records\":[],\"version\":1}").state(),
            "damaged"
        );
        assert_eq!(store(r#"{"records":[],"version":2}"#).state(), "damaged");
        let partly = ELECTRON.replace(r#"[{"createdAt":1,"#, r#"[{"id":"x"},{"createdAt":1,"#);
        let partly = store(&partly);
        assert_eq!(partly.ready().map(|s| s.dropped), Some(1));
        assert_eq!(
            apply(&Edit::Delete("morning-1".to_string()), &partly),
            Err("needs-repair")
        );
        assert!(matches!(
            apply(&Edit::Repair, &partly),
            Ok(Write::List { backup: true, .. })
        ));
        assert_eq!(question(&Edit::StartFresh, &partly), Err("not-needed"));
        assert!(matches!(
            apply(&Edit::StartFresh, &store("{")),
            Ok(Write::PutAside(_))
        ));
        assert_eq!(apply(&Edit::Clear, &Loaded::Locked), Err("unreadable"));
    }

    #[test]
    fn numbers_and_texts_are_written_as_javascript_does() {
        for (number, written) in [
            (30.0, "30"),
            (-0.0, "0"),
            (0.1, "0.1"),
            (-123.456, "-123.456"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (1.5e-7, "1.5e-7"),
            (0.000001, "0.000001"),
        ] {
            assert_eq!(js_number(number), written);
        }
        assert_eq!(
            canonical_json(&json!({ "b": [1.0, "é\u{1}\n"], "a": null })),
            r#"{"a":null,"b":[1,"é\u0001\n"]}"#
        );
    }

    #[test]
    fn a_workflow_is_read_as_strictly_as_the_electron_app_reads_it() {
        assert!(parse_workflow(&sample()).is_ok());
        let broken = |pointer: &str, value: Value| {
            let mut workflow = sample();
            *workflow.pointer_mut(pointer).unwrap() = value;
            parse_workflow(&workflow)
        };
        for (pointer, value) in [
            ("/name", json!("Mor\u{202e}ning")),
            ("/name", json!(" Morning")),
            ("/version", json!(2)),
            ("/params/0/default", json!(101)),
            ("/steps/1/id", json!("open")),
            ("/steps/0/args", json!({ "name": { "param": "other" } })),
            // The parameter is not used any more.
            ("/steps/1/args", json!({ "action": "mute" })),
        ] {
            assert_eq!(
                broken(pointer, value.clone()),
                Err(Problem::Invalid),
                "{pointer} {value}"
            );
        }
        let mut extra = sample();
        extra["steps"][0]["derived"] = json!(["/nope"]);
        assert_eq!(parse_workflow(&extra), Err(Problem::Invalid));
        extra["steps"][0]["derived"] = json!(["/name"]);
        assert!(parse_workflow(&extra).is_ok());
        extra["extra"] = json!(1);
        assert_eq!(parse_workflow(&extra), Err(Problem::Invalid));
    }

    #[test]
    fn an_import_gains_nothing_that_would_not_run() {
        let file = export_text(&parse_workflow(&sample()).unwrap());
        let read = parse_file(&file).unwrap();
        assert_eq!(read["source"], "imported");
        let pages = import_questions(&read, &CONTEXT).unwrap();
        let shown: Vec<&str> = pages.iter().flat_map(|page| page.detail.lines()).collect();
        for line in [
            "| open notepad",
            "| set the volume to 30%",
            "| name: notepad",
        ] {
            assert!(shown.contains(&line), "{line}: {shown:?}");
        }
        assert_eq!(pages.last().map(|page| page.ok), Some("Keep workflow"));

        // Changed by hand, or naming its source.
        assert_eq!(
            parse_file(&file.replace("notepad", "cmd")),
            Err(Problem::Invalid)
        );
        let sourced = file.replacen('{', r#"{"source":"written","#, 1);
        assert_eq!(parse_file(&sourced), Err(Problem::Invalid));
        assert_eq!(
            parse_file(&" ".repeat(IMPORT_BYTES + 1)),
            Err(Problem::TooBig)
        );

        for (tool, args, risk) in [
            ("run_command", json!({}), "low"),
            ("open_app", json!({ "name": "notepad" }), "high"),
            (
                "open_app",
                json!({ "name": "notepad", "admin": true }),
                "low",
            ),
            ("calculate", json!({ "expression": "1 + 1" }), "low"),
            ("set_brightness", json!({ "action": "mute" }), "low"),
        ] {
            let mut workflow = sample();
            workflow["params"] = json!([]);
            workflow["steps"] = json!([{ "id": "a", "tool": tool, "args": args, "maxRisk": risk }]);
            let workflow = parse_workflow(&workflow).unwrap();
            assert_eq!(
                import_questions(&workflow, &CONTEXT),
                Err(Unimportable::NotRunnable),
                "{tool}"
            );
        }
    }

    #[test]
    fn a_run_takes_values_that_fit_its_parameters() {
        let params = parse_workflow(&sample()).unwrap()["params"].clone();
        let given = |value: Value| values_of(&params, value.as_object().unwrap());
        assert_eq!(
            given(json!({})),
            json!({ "level": 30 }).as_object().cloned()
        );
        assert_eq!(
            given(json!({ "level": 5.0 })),
            json!({ "level": 5 }).as_object().cloned()
        );
        assert_eq!(given(json!({ "level": 101 })), None);
        assert_eq!(given(json!({ "level": "5" })), None);
        assert_eq!(given(json!({ "other": 1 })), None);
    }

    #[test]
    fn the_history_keeps_how_each_step_went() {
        let record = |went: &[(&str, u64)]| run_record("morning-1", &sample(), went, 10, 25);
        assert_eq!(record(&[]), None);
        assert_eq!(record(&[("done", 1)]).unwrap()["ending"], "stopped");
        assert_eq!(
            record(&[("done", 1), ("done", 2)]).unwrap()["ending"],
            "done"
        );
        let failed = record(&[("done", 1), ("failed", 2)]).unwrap();
        assert_eq!(failed["ending"], "failed");

        let mut history = History::default();
        history.runs = add_run(&history, &failed, "run-0001").unwrap();
        history.runs = add_run(&history, &failed, "run-0002").unwrap();
        assert_eq!(add_run(&history, &failed, "run-0002"), None);
        let loaded = load_history(File::Bytes(history_text(&history.runs).into_bytes()));
        assert_eq!(loaded, Loaded::Ready(history));
        assert_eq!(stamp(&loaded), "ready|0|2|run-0002");
        assert_eq!(apply_history(false, &loaded), Ok(HistoryWrite::Empty));

        let held = store(ELECTRON);
        let shown = view(&held, &loaded, &BTreeMap::new(), &Switches::default());
        assert_eq!(
            shown["workflows"][0]["failing"],
            json!({ "step": 2, "notWorking": 2, "runs": 2 })
        );
        assert_eq!(shown["history"]["trouble"][0]["name"], "Morning");
        assert_eq!(shown["history"]["runs"][0]["stepsDone"], 1);
    }

    #[test]
    fn a_voice_command_must_be_two_words_of_its_own() {
        let held = store(ELECTRON);
        let records = &held.ready().unwrap().records;
        let none = BTreeMap::new();
        let given = |phrases: &BTreeMap<String, String>, phrase: &str| {
            with_phrase(phrases, "morning-1", Some(phrase), records, &CONTEXT)
        };
        assert_eq!(given(&none, "sunrise"), Err("short"));
        assert_eq!(given(&none, "open notepad"), Err("reserved"));
        assert_eq!(given(&none, &"a ".repeat(41)), Err("long"));
        let phrases = given(&none, " morning routine ").unwrap();
        assert_eq!(phrases["morning-1"], "morning routine");

        let mut other = records[0].clone();
        other.id = "evening-1".to_string();
        let both = [records[0].clone(), other];
        assert_eq!(
            with_phrase(
                &phrases,
                "evening-1",
                Some("Morning routine!"),
                &both,
                &CONTEXT
            ),
            Err("taken")
        );
        let removed = with_phrase(&phrases, "morning-1", None, records, &CONTEXT);
        assert_eq!(removed, Ok(BTreeMap::new()));
        assert_eq!(
            read_phrases(phrases_text(&phrases).as_bytes()),
            Some(phrases)
        );
    }

    #[test]
    fn a_deleted_workflow_leaves_the_other_entries() {
        let times = r#"{"version":1,"schedules":{"morning-1":{},"evening-1":{}},"held":true}"#;
        let left = without(times.as_bytes(), "schedules", Some("morning-1")).unwrap();
        let left: Value = serde_json::from_str(&left).unwrap();
        assert_eq!(
            left,
            json!({ "version": 1, "schedules": { "evening-1": {} }, "held": true })
        );
        assert_eq!(
            without(times.as_bytes(), "schedules", Some("absent-1")),
            None
        );
        let cleared = without(times.as_bytes(), "schedules", None).unwrap();
        assert!(cleared.contains("\"held\": true") && cleared.ends_with("}\n"));
        assert_eq!(file_name("Con"), "_Con.workflow.json");
        assert_eq!(file_name(" ../a:b?. "), "a b.workflow.json");
    }
}
