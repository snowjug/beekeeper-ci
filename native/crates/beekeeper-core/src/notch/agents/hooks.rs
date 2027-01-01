//! Connecting an agent: a hook in its own settings that runs Beekeeper (`beekeeper.exe --agent-hook <agent> <what>`),
//! and taking it out again. Nothing is written without a yes in a window of the system, and every change is put on
//! record. A copy of the file is kept next to it; a file that cannot be read as what it should be is left alone.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::edit::{self, Node};
use super::{ASK, DONE, OPTION, Tool, WAIT};
use crate::audit::{self, Record};

/// Seconds that Claude Code's hook may wait for a button: half a day.
const PATIENCE: u64 = 43_200;
/// Codex asks nowhere else meanwhile; after this it must ask itself again.
pub const CODEX_PATIENCE: Duration = Duration::from_secs(25);
/// Agents' settings beyond this are not read.
const MOST: u64 = 4 << 20;
/// The end of the name of the copy of a file as it was, next to it.
const COPY: &str = "before-beekeeper";
/// A plugin of ours says so, so that no one else's is ever written over or removed.
const PLUGIN_MARK: &str = "Created by Beekeeper";
const PLUGIN: &str = include_str!("plugin.js");

#[derive(Clone, Copy)]
enum Form {
    /// The program and its arguments, with no shell.
    Direct,
    /// `cmd /d /c`, which reads the same in cmd and in PowerShell.
    Cmd,
    PowerShell,
}

/// The event, what it must match, and what the hook says then.
type Event = (&'static str, Option<&'static str>, &'static str);

#[derive(Clone, Copy)]
enum Mode {
    /// Hooks added to the agent's settings file.
    Entries(Form, &'static [Event]),
    /// A hooks file of our own.
    Own(&'static [Event]),
    /// A plugin of our own.
    Plugin,
}

fn mode(tool: Tool) -> Mode {
    match tool {
        Tool::Claude => Mode::Entries(
            Form::Direct,
            &[
                ("PermissionRequest", None, ASK),
                ("UserPromptSubmit", None, DONE),
                ("Stop", None, DONE),
            ],
        ),
        Tool::Codex => Mode::Entries(
            Form::Cmd,
            &[
                ("PermissionRequest", None, ASK),
                ("UserPromptSubmit", None, DONE),
                ("Stop", None, DONE),
            ],
        ),
        Tool::Gemini => Mode::Entries(
            Form::PowerShell,
            &[
                ("Notification", None, ASK),
                ("BeforeAgent", None, DONE),
                ("AfterAgent", None, DONE),
            ],
        ),
        Tool::Copilot => Mode::Own(&[
            (
                "notification",
                Some("permission_prompt|elicitation_dialog"),
                ASK,
            ),
            ("userPromptSubmitted", None, DONE),
            ("agentStop", None, DONE),
        ]),
        Tool::OpenCode | Tool::Kilo => Mode::Plugin,
        Tool::Qwen => Mode::Entries(
            Form::Direct,
            &[
                ("Notification", Some("permission_prompt"), ASK),
                ("UserPromptSubmit", None, DONE),
                ("Stop", None, DONE),
            ],
        ),
    }
}

/// Where the agents keep their settings on this PC.
#[derive(Debug, Clone)]
pub struct Places {
    home: PathBuf,
    moved: Vec<(Tool, PathBuf)>,
}

impl Places {
    /// `home` is the user's folder; `variable` reads the variables that move an agent's folder.
    pub fn new(home: PathBuf, variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let moved = Tool::ALL
            .into_iter()
            .filter_map(|tool| {
                let (name, shared) = match tool {
                    Tool::Claude => ("CLAUDE_CONFIG_DIR", false),
                    Tool::Codex => ("CODEX_HOME", false),
                    Tool::Copilot => ("COPILOT_HOME", false),
                    // XDG's folder holds everyone's.
                    Tool::OpenCode | Tool::Kilo => ("XDG_CONFIG_HOME", true),
                    Tool::Gemini | Tool::Qwen => return None,
                };
                let set = PathBuf::from(variable(name).filter(|v| !v.is_empty())?);
                Some((tool, if shared { set.join(tool.key()) } else { set }))
            })
            .collect();
        Self { home, moved }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The agent's own folder.
    pub fn folder(&self, tool: Tool) -> PathBuf {
        if let Some((_, folder)) = self.moved.iter().find(|(t, _)| *t == tool) {
            return folder.clone();
        }
        match tool {
            Tool::Claude => self.home.join(".claude"),
            Tool::Codex => self.home.join(".codex"),
            Tool::Gemini => self.home.join(".gemini"),
            Tool::Copilot => self.home.join(".copilot"),
            Tool::OpenCode | Tool::Kilo => self.home.join(".config").join(tool.key()),
            Tool::Qwen => self.home.join(".qwen"),
        }
    }

    /// The file that connecting it writes.
    pub fn file(&self, tool: Tool) -> PathBuf {
        let folder = self.folder(tool);
        match tool {
            Tool::Claude | Tool::Gemini | Tool::Qwen => folder.join("settings.json"),
            Tool::Codex => folder.join("hooks.json"),
            Tool::Copilot => folder.join("hooks").join("beekeeper.json"),
            Tool::OpenCode | Tool::Kilo => folder.join("plugin").join("beekeeper.js"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The agent is not on this PC.
    Missing,
    Off,
    /// `answers`: its hook waits for an answer from the notch.
    On {
        answers: bool,
    },
    /// Its file is there but cannot be read: it is left alone.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchError {
    Missing,
    Unreadable(PathBuf),
    Declined,
    NotRecorded,
    Changed(PathBuf),
    Failed(String),
}

impl std::fmt::Display for SwitchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "That agent is not on this PC."),
            Self::Unreadable(path) => {
                write!(f, "{} cannot be read, so it is left alone.", path.display())
            }
            Self::Declined => write!(f, "Not connected."),
            Self::NotRecorded => {
                write!(f, "The audit log could not be written, so nothing changed.")
            }
            Self::Changed(path) => write!(f, "{} changed meanwhile. Try again.", path.display()),
            Self::Failed(why) => write!(f, "It could not be changed: {why}"),
        }
    }
}

impl std::error::Error for SwitchError {}

/// The question for a window of the system before a hook is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Consent {
    pub text: String,
    /// What the yes button does.
    pub button: &'static str,
}

pub fn status(tool: Tool, places: &Places) -> Status {
    if !places.folder(tool).is_dir() {
        return Status::Missing;
    }
    let bytes = match read(&places.file(tool)) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Status::Off,
        Err(()) => return Status::Unreadable,
    };
    let Some((_, text)) = decode(Some(&bytes)) else {
        return Status::Unreadable;
    };
    let value = || serde_json::from_str::<Value>(&text).ok();
    match mode(tool) {
        Mode::Plugin if text.contains(PLUGIN_MARK) => Status::On { answers: false },
        Mode::Plugin => Status::Unreadable,
        Mode::Own(_) if value().is_some_and(|v| all_ours(&v, tool)) => {
            Status::On { answers: false }
        }
        Mode::Own(_) => Status::Unreadable,
        Mode::Entries(_, events) => match value().filter(|v| sound(v, events)) {
            Some(value) if has_ours(&value, tool) => Status::On {
                answers: waits(&value, tool),
            },
            Some(_) => Status::Off,
            None => Status::Unreadable,
        },
    }
}

/// Switches the agent's hook on or off. `exe` is Beekeeper's program; `answers` lets the notch answer (Claude Code and
/// Codex only). `confirm` asks in a window of the system; `record` writes Guardian's audit log and says whether it
/// could.
pub fn switch(
    tool: Tool,
    on: bool,
    answers: bool,
    places: &Places,
    exe: &str,
    confirm: &mut dyn FnMut(&Consent) -> bool,
    record: &mut dyn FnMut(Record) -> bool,
) -> Result<Status, SwitchError> {
    let answers = answers && tool.can_answer();
    let Some(change) = plan(tool, on, answers, places, exe)? else {
        return Ok(status(tool, places));
    };
    if on {
        if !record(audit::agent_consent(tool.name(), None)) {
            return Err(SwitchError::NotRecorded);
        }
        let yes = confirm(&consent(tool, answers, &change.path));
        let recorded = record(audit::agent_consent(tool.name(), Some(yes)));
        if !yes {
            return Err(SwitchError::Declined);
        }
        if !recorded {
            return Err(SwitchError::NotRecorded);
        }
    }
    let done = apply(&change);
    let file = change
        .path
        .strip_prefix(places.home())
        .unwrap_or(&change.path);
    record(audit::agent_hook(
        tool.name(),
        on,
        &file.display().to_string(),
        done.is_ok(),
    ));
    done?;
    Ok(status(tool, places))
}

/// Takes out every hook of ours, as when agents are switched off as a whole; what could not be.
pub fn disconnect_all(
    places: &Places,
    exe: &str,
    record: &mut dyn FnMut(Record) -> bool,
) -> Vec<(Tool, SwitchError)> {
    let mut failed = Vec::new();
    for tool in Tool::ALL {
        if matches!(status(tool, places), Status::On { .. })
            && let Err(error) = switch(tool, false, false, places, exe, &mut |_| false, record)
        {
            failed.push((tool, error));
        }
    }
    failed
}

/// Writes the hooks again where they name another program than `exe`, as after an update or a move; what could not
/// be. Who connected them agreed to Beekeeper's hooks, so nothing is asked.
pub fn refresh(
    places: &Places,
    exe: &str,
    record: &mut dyn FnMut(Record) -> bool,
) -> Vec<(Tool, SwitchError)> {
    let mut failed = Vec::new();
    for tool in Tool::ALL {
        let Status::On { answers } = status(tool, places) else {
            continue;
        };
        if points_at(tool, places, exe) {
            continue;
        }
        let change = match plan(tool, true, answers, places, exe) {
            Ok(Some(change)) => change,
            Ok(None) => continue,
            Err(error) => {
                failed.push((tool, error));
                continue;
            }
        };
        let done = apply(&change);
        let file = change
            .path
            .strip_prefix(places.home())
            .unwrap_or(&change.path);
        record(audit::agent_hook(
            tool.name(),
            true,
            &file.display().to_string(),
            done.is_ok(),
        ));
        if let Err(error) = done {
            failed.push((tool, error));
        }
    }
    failed
}

/// Whether every hook of ours runs `exe`.
fn points_at(tool: Tool, places: &Places, exe: &str) -> bool {
    let Ok(Some(bytes)) = read(&places.file(tool)) else {
        return false;
    };
    let Some((_, text)) = decode(Some(&bytes)) else {
        return false;
    };
    if matches!(mode(tool), Mode::Plugin) {
        return text.contains(&json!(exe).to_string());
    }
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let quoted = power_shell(tool, exe, "");
    let quoted = quoted.split(OPTION).next().unwrap_or_default();
    let forms = [exe.to_string(), exe.replace('\\', "/"), quoted.to_string()];
    let runs = |hook: &Value| {
        ["command", "powershell"]
            .iter()
            .filter_map(|field| hook[*field].as_str())
            .any(|line| forms.iter().any(|form| line.contains(form.as_str())))
    };
    match mode(tool) {
        Mode::Own(_) => value["hooks"].as_object().is_some_and(|hooks| {
            hooks
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .all(runs)
        }),
        _ => grouped(&value).filter(|hook| is_ours(hook, tool)).all(runs),
    }
}

fn consent(tool: Tool, answers: bool, file: &Path) -> Consent {
    let name = tool.name();
    let entries = matches!(mode(tool), Mode::Entries(..));
    let mut text = format!(
        "Connect {name} to the notch?\n\nBeekeeper {}\n{}\nso that the notch shows when {name} waits for you.",
        if entries { "adds a hook to" } else { "creates" },
        file.display()
    );
    if entries {
        text.push_str(" A copy of the file is kept.");
    }
    if answers && tool == Tool::Claude {
        text.push_str(
            "\n\nYou can then answer it from the notch; a yes is asked again in a window.",
        );
    }
    if tool == Tool::Codex {
        if answers {
            text.push_str(
                "\n\nWhile the notch waits for you (25 seconds at most), Codex does not ask itself.",
            );
        }
        text.push_str("\n\nThen approve the hook in Codex with /hooks.");
    }
    Consent {
        text,
        button: "Connect",
    }
}

struct Change {
    path: PathBuf,
    before: Option<Vec<u8>>,
    /// None removes the file.
    after: Option<Vec<u8>>,
    copy: bool,
}

/// What switching would write; None when there is nothing to change.
fn plan(
    tool: Tool,
    on: bool,
    answers: bool,
    places: &Places,
    exe: &str,
) -> Result<Option<Change>, SwitchError> {
    if on && !places.folder(tool).is_dir() {
        return Err(SwitchError::Missing);
    }
    let path = places.file(tool);
    let unreadable = || SwitchError::Unreadable(path.clone());
    let before = read(&path).map_err(|()| unreadable())?;
    if before.is_none() && !on {
        return Ok(None);
    }
    let mut copy = false;
    let after = match mode(tool) {
        Mode::Entries(form, events) => {
            let special = ['&', '<', '>', '(', ')', '@', '^', '|', '%', '!'];
            if on && matches!(form, Form::Cmd) && exe.contains(special) {
                return Err(SwitchError::Failed(
                    "Codex cannot run a program from a folder with such characters in its name."
                        .into(),
                ));
            }
            let (bom, text) = match &before {
                Some(bytes) => decode(Some(bytes)).ok_or_else(unreadable)?,
                None => (false, "{\n}\n".to_string()),
            };
            let value = serde_json::from_str::<Value>(&text)
                .ok()
                .filter(|v| sound(v, events))
                .ok_or_else(unreadable)?;
            let had = has_ours(&value, tool);
            if on {
                let mut without = without_ours(&text, tool).ok_or_else(unreadable)?;
                if without.trim() == "{}" {
                    // Nothing else in it: laid out on lines, not on one.
                    without = "{\n}\n".to_string();
                }
                let next =
                    with_ours(&without, tool, form, events, exe, answers).ok_or_else(unreadable)?;
                copy = before.is_some() && !had;
                Some(encode(bom, &next))
            } else if had {
                switched_off(&path, bom, &text, tool).ok_or_else(unreadable)?
            } else {
                return Ok(None);
            }
        }
        Mode::Own(events) => {
            let ours = |bytes: &[u8]| {
                decode(Some(bytes))
                    .and_then(|(_, t)| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| all_ours(&v, tool))
            };
            if !before.as_deref().is_none_or(ours) {
                return Err(unreadable());
            }
            on.then(|| own_file(tool, events, exe).into_bytes())
        }
        Mode::Plugin => {
            let ours = |bytes: &[u8]| String::from_utf8_lossy(bytes).contains(PLUGIN_MARK);
            if !before.as_deref().is_none_or(ours) {
                return Err(unreadable());
            }
            on.then(|| plugin(tool, exe).into_bytes())
        }
    };
    if after == before {
        return Ok(None);
    }
    Ok(Some(Change {
        path,
        before,
        after,
        copy,
    }))
}

/// The settings without our hooks: byte for byte as they were before when nothing else changed since; `Some(None)` to
/// remove a file that connecting made.
fn switched_off(path: &Path, bom: bool, text: &str, tool: Tool) -> Option<Option<Vec<u8>>> {
    let without = without_ours(text, tool)?;
    let now = serde_json::from_str::<Value>(&without).ok()?;
    match read(&beside(path, COPY)) {
        Ok(Some(original)) => {
            let old =
                decode(Some(&original)).and_then(|(_, t)| serde_json::from_str::<Value>(&t).ok());
            if old.is_some_and(|old| tidy(&old) == tidy(&now)) {
                return Some(Some(original));
            }
        }
        // No copy: there was no file before.
        Ok(None) if now.as_object().is_some_and(Map::is_empty) => return Some(None),
        _ => {}
    }
    Some(Some(encode(bom, &without)))
}

fn apply(change: &Change) -> Result<(), SwitchError> {
    let failed = |error: std::io::Error| SwitchError::Failed(error.to_string());
    let path = &change.path;
    let now = read(path).map_err(|()| SwitchError::Unreadable(path.clone()))?;
    if now != change.before {
        return Err(SwitchError::Changed(path.clone()));
    }
    if change.copy {
        std::fs::copy(path, beside(path, COPY)).map_err(failed)?;
    } else if change.before.is_none() {
        // A copy left from earlier would say that there was a file.
        let _ = std::fs::remove_file(beside(path, COPY));
    }
    match &change.after {
        Some(bytes) => replace(path, bytes).map_err(failed),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        },
    }
}

/// The file changes all at once or not at all; a link to it elsewhere stays a link.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(folder) = real.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = beside(&real, "beekeeper-tmp");
    let done = std::fs::write(&new, bytes).and_then(|()| {
        // Who may read the old file may read the new one.
        #[cfg(unix)]
        if let Ok(old) = std::fs::metadata(&real) {
            std::fs::set_permissions(&new, old.permissions())?;
        }
        std::fs::rename(&new, &real)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

/// The file's bytes; None when there is none; an error for what is not a small file that can be read.
fn read(path: &Path) -> Result<Option<Vec<u8>>, ()> {
    match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(meta) if meta.is_file() && meta.len() <= MOST => {
            std::fs::read(path).map(Some).map_err(|_| ())
        }
        _ => Err(()),
    }
}

fn beside(path: &Path, tail: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(tail);
    path.with_file_name(name)
}

/// The text without its byte order mark, and whether it had one; an empty file reads as `{}`.
fn decode(bytes: Option<&[u8]>) -> Option<(bool, String)> {
    let text = std::str::from_utf8(bytes.unwrap_or_default()).ok()?;
    let (bom, text) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let text = if text.trim().is_empty() {
        "{\n}\n"
    } else {
        text
    };
    Some((bom, text.to_string()))
}

fn encode(bom: bool, text: &str) -> Vec<u8> {
    let mark = if bom { "\u{feff}" } else { "" };
    format!("{mark}{text}").into_bytes()
}

/// Settings whose hooks have the expected shape.
fn sound(value: &Value, events: &[Event]) -> bool {
    value.is_object()
        && match value.get("hooks") {
            None => true,
            Some(Value::Object(hooks)) => events
                .iter()
                .all(|(event, ..)| hooks.get(*event).is_none_or(Value::is_array)),
            Some(_) => false,
        }
}

fn is_ours(hook: &Value, tool: Tool) -> bool {
    let key = tool.key();
    let args = hook["args"]
        .as_array()
        .is_some_and(|a| a.len() == 3 && a[0] == OPTION && a[1] == key);
    args || ["command", "powershell"].iter().any(|field| {
        hook[*field]
            .as_str()
            .is_some_and(|line| line.contains(&format!(" {OPTION} {key} ")))
    })
}

/// Every hook of the settings, in whichever group.
fn grouped(value: &Value) -> impl Iterator<Item = &Value> {
    value["hooks"]
        .as_object()
        .into_iter()
        .flat_map(|hooks| hooks.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|group| group["hooks"].as_array())
        .flatten()
}

fn has_ours(value: &Value, tool: Tool) -> bool {
    grouped(value).any(|hook| is_ours(hook, tool))
}

fn waits(value: &Value, tool: Tool) -> bool {
    let end = format!(" {WAIT}");
    grouped(value)
        .filter(|hook| is_ours(hook, tool))
        .any(|hook| {
            hook["args"][2] == WAIT || hook["command"].as_str().is_some_and(|c| c.ends_with(&end))
        })
}

/// A hooks file of our own: every hook in it is ours.
fn all_ours(value: &Value, tool: Tool) -> bool {
    value["hooks"].as_object().is_some_and(|hooks| {
        !hooks.is_empty()
            && hooks.values().all(|list| {
                list.as_array()
                    .is_some_and(|l| !l.is_empty() && l.iter().all(|hook| is_ours(hook, tool)))
            })
    })
}

/// The settings as they read, without the containers for hooks that hold none.
fn tidy(value: &Value) -> Value {
    let mut value = value.clone();
    let empty = value
        .get_mut("hooks")
        .and_then(Value::as_object_mut)
        .is_some_and(|hooks| {
            hooks.retain(|_, list| list.as_array().is_none_or(|l| !l.is_empty()));
            hooks.is_empty()
        });
    if empty && let Some(root) = value.as_object_mut() {
        root.remove("hooks");
    }
    value
}

/// Takes our hooks out, and the containers that taking them out leaves empty.
fn without_ours(text: &str, tool: Tool) -> Option<String> {
    let mut text = text.to_string();
    loop {
        let (value, root) = edit::parse(&text)?;
        match remove_one(&text, &value, &root, tool) {
            Some(next) => text = next,
            None => return Some(text),
        }
    }
}

fn remove_one(text: &str, value: &Value, root: &Node, tool: Tool) -> Option<String> {
    let hooks = root.get("hooks")?;
    for (at_event, event) in hooks.members().iter().enumerate() {
        let Some(groups) = value["hooks"][&event.key].as_array() else {
            continue;
        };
        for (at_group, group) in groups.iter().enumerate() {
            let Some(list) = group["hooks"].as_array() else {
                continue;
            };
            let Some(at) = list.iter().position(|hook| is_ours(hook, tool)) else {
                continue;
            };
            return Some(if !list.iter().all(|hook| is_ours(hook, tool)) {
                let list = event.value.items().get(at_group)?.get("hooks")?;
                edit::remove(text, list, at)
            } else if groups.len() > 1 {
                edit::remove(text, &event.value, at_group)
            } else if hooks.members().len() > 1 {
                edit::remove(text, hooks, at_event)
            } else {
                let at = root.members().iter().position(|m| m.key == "hooks")?;
                edit::remove(text, root, at)
            });
        }
    }
    None
}

fn with_ours(
    text: &str,
    tool: Tool,
    form: Form,
    events: &[Event],
    exe: &str,
    answers: bool,
) -> Option<String> {
    let mut text = text.to_string();
    for &(event, matcher, what) in events {
        let what = if what == ASK && answers { WAIT } else { what };
        let mut group = json!({ "hooks": [hook(form, tool, exe, what)] });
        if let Some(matcher) = matcher {
            group["matcher"] = json!(matcher);
        }
        let (_, root) = edit::parse(&text)?;
        text = match root.get("hooks") {
            None => edit::add_member(&text, &root, "hooks", &json!({ event: [group] })),
            Some(hooks @ Node::Object(..)) => match hooks.get(event) {
                None => edit::add_member(&text, hooks, event, &json!([group])),
                Some(list @ Node::Array(..)) => edit::add_item(&text, list, &group),
                Some(_) => return None,
            },
            Some(_) => return None,
        };
    }
    Some(text)
}

fn hook(form: Form, tool: Tool, exe: &str, what: &str) -> Value {
    let key = tool.key();
    match form {
        Form::Direct => {
            let program = exe.replace('\\', "/");
            let mut hook =
                json!({ "type": "command", "command": program, "args": [OPTION, key, what] });
            if tool == Tool::Claude {
                // Claude Code shows its own question at the same time, so the hook may wait for a button.
                if what == WAIT {
                    hook["timeout"] = json!(PATIENCE);
                } else {
                    hook["async"] = json!(true);
                }
            }
            hook
        }
        Form::Cmd => json!({
            "type": "command",
            "command": format!("cmd /d /c \"{exe}\" {OPTION} {key} {what}"),
            "timeout": if what == WAIT { CODEX_PATIENCE.as_secs() + 20 } else { 10 },
        }),
        Form::PowerShell => {
            json!({ "type": "command", "command": power_shell(tool, exe, what) })
        }
    }
}

/// PowerShell waits for a windowed program only when its output is piped on; each kind of quote it knows is doubled.
fn power_shell(tool: Tool, exe: &str, what: &str) -> String {
    let mut quoted = String::new();
    for c in exe.chars() {
        quoted.push(c);
        if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
            quoted.push(c);
        }
    }
    format!("& '{quoted}' {OPTION} {} {what} | Out-Null", tool.key())
}

fn own_file(tool: Tool, events: &[Event], exe: &str) -> String {
    let mut hooks = Map::new();
    for &(event, matcher, what) in events {
        let line = power_shell(tool, exe, what);
        let mut hook = json!({ "type": "command", "powershell": line, "timeoutSec": 10 });
        if let Some(matcher) = matcher {
            hook["matcher"] = json!(matcher);
        }
        hooks.insert(event.to_string(), json!([hook]));
    }
    let file = json!({ "version": 1, "hooks": hooks });
    serde_json::to_string_pretty(&file).unwrap_or_default() + "\n"
}

fn plugin(tool: Tool, exe: &str) -> String {
    PLUGIN
        .replace("@AGENT@", tool.key())
        .replace("'@EXE@'", &json!(exe).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::EventType;

    const EXE: &str = r"C:\Program Files\L'app\beekeeper.exe";

    /// A PC with every agent's folder, in a temporary folder.
    struct Pc(PathBuf);

    impl Pc {
        fn new(name: &str) -> (Self, Places) {
            let home =
                std::env::temp_dir().join(format!("beekeeper-hooks-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            let places = Places::new(home.clone(), |_| None);
            for tool in Tool::ALL {
                std::fs::create_dir_all(places.folder(tool)).unwrap();
            }
            (Self(home), places)
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn set(tool: Tool, on: bool, answers: bool, places: &Places) -> Result<Status, SwitchError> {
        switch(tool, on, answers, places, EXE, &mut |_| true, &mut |_| true)
    }

    fn text(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn hooks_are_pointed_at_the_program_that_runs_now() {
        let (_pc, places) = Pc::new("moved");
        let connected = [
            Tool::Claude,
            Tool::Codex,
            Tool::Gemini,
            Tool::Copilot,
            Tool::OpenCode,
        ];
        for tool in connected {
            set(tool, true, true, &places).unwrap();
        }
        let mut records = 0;
        let mut record = |_: Record| {
            records += 1;
            true
        };
        assert!(refresh(&places, EXE, &mut record).is_empty());
        let moved = r"D:\new\beekeeper.exe";
        assert!(refresh(&places, moved, &mut record).is_empty());
        assert_eq!(records, connected.len());
        for tool in connected {
            assert!(points_at(tool, &places, moved), "{tool:?}");
        }
        assert_eq!(status(Tool::Claude, &places), Status::On { answers: true });
        assert_eq!(status(Tool::Qwen, &places), Status::Off);
    }

    #[test]
    fn connecting_and_disconnecting_leaves_the_file_as_it_was() {
        let (_pc, places) = Pc::new("entries");
        let theirs = "{\n  \"zeta\": 1,\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"bell.exe\"\n          }\n        ]\n      }\n    ]\n  },\n  \"alpha\": \"è\"\n}\n";
        for tool in [Tool::Claude, Tool::Codex, Tool::Gemini, Tool::Qwen] {
            let file = places.file(tool);
            std::fs::write(&file, theirs).unwrap();
            assert_eq!(
                set(tool, true, false, &places).unwrap(),
                Status::On { answers: false }
            );
            let once = text(&file);
            assert!(
                once.contains("bell.exe") && once.contains(tool.key()),
                "{once}"
            );
            assert!(once.find("\"zeta\"") < once.find("\"alpha\""), "{once}");
            assert_eq!(text(&beside(&file, COPY)), theirs);
            // Twice does not double, and what else changed since stays.
            set(tool, true, false, &places).unwrap();
            assert_eq!(text(&file), once);
            set(tool, false, false, &places).unwrap();
            assert_eq!(text(&file), theirs, "{tool:?}");
            set(tool, true, false, &places).unwrap();
            std::fs::write(&file, text(&file).replace("\"zeta\": 1", "\"zeta\": 2")).unwrap();
            assert_eq!(set(tool, false, false, &places).unwrap(), Status::Off);
            assert_eq!(
                text(&file),
                theirs.replace("\"zeta\": 1", "\"zeta\": 2"),
                "{tool:?}"
            );
        }
    }

    #[test]
    fn claude_and_codex_wait_for_the_answer_only_when_asked_to() {
        let (_pc, places) = Pc::new("wait");
        for tool in [Tool::Claude, Tool::Codex] {
            set(tool, true, true, &places).unwrap();
            assert_eq!(status(tool, &places), Status::On { answers: true });
            set(tool, true, false, &places).unwrap();
            assert_eq!(status(tool, &places), Status::On { answers: false });
            let value: Value = serde_json::from_str(&text(&places.file(tool))).unwrap();
            assert_eq!(
                value["hooks"]["PermissionRequest"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            // The file was made by connecting: disconnecting takes it away.
            set(tool, false, false, &places).unwrap();
            assert!(!places.file(tool).exists(), "{tool:?}");
        }
        set(Tool::Gemini, true, true, &places).unwrap();
        assert_eq!(status(Tool::Gemini, &places), Status::On { answers: false });
    }

    #[test]
    fn what_cannot_be_read_is_not_touched() {
        let (_pc, places) = Pc::new("broken");
        for broken in [
            "{ // comment\n \"a\": 1 }",
            "{\"a\":",
            "[1]",
            "{\"hooks\": 3}",
            "{\"hooks\": {\"Stop\": {}, \"Notification\": {}, \"PermissionRequest\": {}}}",
            "{\"a\": 1, \"a\": 2}",
        ] {
            for tool in [Tool::Claude, Tool::Codex, Tool::Gemini, Tool::Qwen] {
                let file = places.file(tool);
                std::fs::write(&file, broken).unwrap();
                assert!(
                    matches!(
                        set(tool, true, false, &places),
                        Err(SwitchError::Unreadable(_))
                    ),
                    "{broken}"
                );
                assert_eq!(text(&file), broken);
            }
        }
        // Someone else's file of the same name stays.
        for tool in [Tool::Copilot, Tool::OpenCode] {
            let file = places.file(tool);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "{}").unwrap();
            assert!(
                set(tool, true, false, &places).is_err()
                    && set(tool, false, false, &places).is_err()
            );
            assert_eq!(text(&file), "{}");
        }
    }

    #[test]
    fn nothing_is_written_without_a_yes_on_record() {
        let (_pc, places) = Pc::new("consent");
        let mut asked = None;
        let mut records = Vec::new();
        let declined = switch(
            Tool::Claude,
            true,
            true,
            &places,
            EXE,
            &mut |consent| {
                asked = Some(consent.clone());
                false
            },
            &mut |record| {
                records.push(record.event);
                true
            },
        );
        assert_eq!(declined, Err(SwitchError::Declined));
        assert!(asked.unwrap().text.contains("settings.json"));
        assert_eq!(records, [EventType::Decision, EventType::Approval]);
        assert!(!places.file(Tool::Claude).exists());
        let unrecorded = switch(
            Tool::Claude,
            true,
            true,
            &places,
            EXE,
            &mut |_| true,
            &mut |_| false,
        );
        assert_eq!(unrecorded, Err(SwitchError::NotRecorded));
        assert!(!places.file(Tool::Claude).exists());
        let missing = Places::new(places.home().join("nobody"), |_| None);
        assert_eq!(
            set(Tool::Claude, true, true, &missing),
            Err(SwitchError::Missing)
        );
        assert_eq!(status(Tool::Claude, &missing), Status::Missing);
    }

    #[test]
    fn files_of_our_own_come_and_go() {
        let (_pc, places) = Pc::new("own");
        for tool in [Tool::Copilot, Tool::OpenCode, Tool::Kilo] {
            set(tool, true, false, &places).unwrap();
            let written = text(&places.file(tool));
            assert!(
                written.contains(tool.key())
                    && !written.contains("@EXE@")
                    && !written.contains("@AGENT@"),
                "{written}"
            );
            set(tool, false, false, &places).unwrap();
            assert!(!places.file(tool).exists());
            assert_eq!(status(tool, &places), Status::Off);
        }
        set(Tool::Claude, true, true, &places).unwrap();
        set(Tool::Copilot, true, false, &places).unwrap();
        assert!(disconnect_all(&places, EXE, &mut |_| true).is_empty());
        assert!(
            Tool::ALL
                .into_iter()
                .all(|t| status(t, &places) == Status::Off)
        );
    }

    #[test]
    fn each_shell_gets_a_line_that_it_reads() {
        let line = |form| {
            hook(form, Tool::Codex, EXE, "ask")["command"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(line(Form::Direct), "C:/Program Files/L'app/beekeeper.exe");
        assert_eq!(
            line(Form::Cmd),
            r#"cmd /d /c "C:\Program Files\L'app\beekeeper.exe" --agent-hook codex ask"#
        );
        assert_eq!(
            line(Form::PowerShell),
            r"& 'C:\Program Files\L''app\beekeeper.exe' --agent-hook codex ask | Out-Null"
        );
        for form in [Form::Direct, Form::Cmd, Form::PowerShell] {
            let hook = hook(form, Tool::Codex, EXE, "ask");
            assert!(is_ours(&hook, Tool::Codex) && !is_ours(&hook, Tool::Claude));
        }
    }
}
