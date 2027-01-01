//! What an agent asks when it stops, and the answer that goes back to it. A yes is given only to what is shown as it
//! will happen: the tool's name and every argument in full, and the whole content of a change. Anything hidden, written
//! right to left, with a control character, or too long for the card is answered no or in the agent's own window.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use icu_properties::CodePointMapData;
use icu_properties::props::GeneralCategory;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::text::is_hidden;

pub const ALLOW: &str = "allow";
pub const DENY: &str = "deny";
/// As many ready answers as there are buttons for.
pub const OPTIONS: usize = 4;

/// Beyond this many characters the text is cut.
const MOST: usize = 2000;
/// The answer card of the notch shows this many lines of this width (in ems of its 13.5 px text) without cutting any.
const LINES: usize = 7;
const LINE_EMS: f32 = 340.0 / 13.5;
/// A button's label, in ems of its 13 px text, that is not cut.
const LABEL_EMS: f32 = 22.0;
/// Starts a line that goes on from the one before, so that it cannot pass for a line of its own.
const MORE: &str = "↪ ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Command,
    File,
    Other,
    Question,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub kind: Kind,
    pub text: String,
    /// `text` holds all of it, and nothing of it is hidden.
    pub intact: bool,
    /// The ready answers of a question.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

impl Request {
    pub fn new(kind: Kind, text: &str) -> Self {
        let (mut text, hidden) = clean(text);
        let long = text.chars().count() > MOST;
        if long {
            text = text.chars().take(MOST).collect();
        }
        // Letters written right to left reorder a command on screen.
        let reordered = kind != Kind::Question && text.chars().any(right_to_left);
        Self {
            kind,
            text,
            intact: !hidden && !long && !reordered,
            options: Vec::new(),
        }
    }

    /// From what the agent tells its hook: the tool it wants to use and every argument of it.
    pub fn from_hook(value: &Value) -> Option<Self> {
        let name = value["tool_name"].as_str().filter(|n| !n.is_empty())?;
        let input = &value["tool_input"];
        let cwd = value["cwd"].as_str().unwrap_or_default();
        let mut request = match name {
            "AskUserQuestion" => {
                let mut request = Self::from_questions(&input["questions"])?;
                // Anything else that it is given would not be seen.
                request.intact &= input
                    .as_object()
                    .is_some_and(|o| o.keys().all(|k| k == "questions" || k == "metadata"));
                request
            }
            "ExitPlanMode" => {
                // A plan is to be read before it is approved.
                let mut request = Self::new(Kind::Other, "The plan is ready to read.");
                request.intact = false;
                request
            }
            _ => everything(name, input, cwd),
        };
        // Nothing unseen anywhere in what the tool gets, not even where it is written as JSON.
        request.intact &= !odd_anywhere(input) && !name.chars().any(odd) && !cwd.chars().any(odd);
        Some(request)
    }

    /// From T3 Code's database: what is asked, to be answered by its hook or in T3 Code.
    pub fn from_t3(kind: &str, text: &str, questions: &str) -> Option<Self> {
        if !questions.is_empty() {
            return Self::from_questions(&serde_json::from_str(questions).ok()?);
        }
        let kind = match kind {
            "command" => Kind::Command,
            "file-change" => Kind::File,
            _ => Kind::Other,
        };
        (!text.trim().is_empty()).then(|| Self::new(kind, text))
    }

    fn from_questions(value: &Value) -> Option<Self> {
        let all = value.as_array().filter(|a| !a.is_empty())?;
        let first = &all[0];
        let mut lines: Vec<String> = first["question"]
            .as_str()?
            .split('\n')
            .map(spaced)
            .collect();
        if all.len() > 1 {
            lines.push(format!("and {} more", all.len() - 1));
        }
        let given = first["options"].as_array().map_or(0, Vec::len);
        let options: Vec<(&str, &str)> = first["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some((
                    o["label"].as_str()?,
                    o["description"].as_str().unwrap_or_default(),
                ))
            })
            .collect();
        // What each choice means is part of the question.
        for (label, description) in &options {
            if !description.is_empty() {
                lines.extend(format!("{label}: {description}").split('\n').map(spaced));
            }
        }
        let mut request = Self::new(Kind::Question, &lines.join("\n"));
        // Several questions or answers at once, or too many choices: that is for the chat. A label that is missing
        // would shift which choice a button is.
        request.intact &= all.len() == 1
            && first["multiSelect"] != true
            && options.len() == given
            && (1..=OPTIONS).contains(&options.len())
            && options.iter().all(|(label, _)| {
                !label.trim().is_empty() && !label.chars().any(odd) && ems_of(label) <= LABEL_EMS
            });
        if request.intact {
            request.options = options.iter().map(|(label, _)| label.to_string()).collect();
        }
        Some(request)
    }

    /// A request read back from a hook or a note, believed no further than it can be checked.
    pub fn checked(&self) -> Self {
        let mut checked = Self::new(self.kind, &self.text);
        checked.intact &= self.intact;
        if self.options.len() > OPTIONS {
            checked.intact = false;
            return checked;
        }
        for option in &self.options {
            let (label, hidden) = clean(option);
            let label = label.replace('\n', " ");
            checked.intact &= !hidden && ems_of(&label) <= LABEL_EMS;
            checked.options.push(label);
        }
        checked
    }

    /// The same request as T3 Code shows it: the command, or only the file's name.
    pub fn same(&self, other: &Self) -> bool {
        let theirs = other.text.lines().next().unwrap_or_default().trim();
        !theirs.is_empty()
            && self.text.lines().any(|line| {
                line == theirs
                    || line.strip_prefix("command: ") == Some(theirs)
                    || (self.kind == Kind::File
                        && line.starts_with("file_path: ")
                        && line.ends_with(theirs))
            })
    }

    /// "wants to run", to follow the name of who asks.
    pub fn verb(&self) -> &'static str {
        match self.kind {
            Kind::Command => "wants to run",
            Kind::File => "wants to change a file",
            Kind::Other => "asks for permission",
            Kind::Question => "asks you",
        }
    }

    /// One line, for the pill and the lists: what it acts on, when that shows.
    pub fn short(&self) -> String {
        let main = self.text.lines().find_map(|line| {
            ["command: ", "file_path: ", "url: "]
                .iter()
                .find_map(|key| line.strip_prefix(key))
        });
        let line = main.map_or_else(
            || {
                self.text
                    .split_whitespace()
                    .take(30)
                    .collect::<Vec<_>>()
                    .join(" ")
            },
            String::from,
        );
        if line.chars().count() > 120 {
            format!("{}…", line.chars().take(120).collect::<String>())
        } else {
            line
        }
    }

    /// The text in the lines that the card shows as they are, and whether that is all of it.
    pub fn card(&self) -> (String, bool) {
        let mut lines = wrap(&self.text, LINE_EMS);
        let fits = lines.len() <= LINES;
        if !fits {
            lines.truncate(LINES);
            if let Some(last) = lines.last_mut() {
                last.push('…');
            }
        }
        (lines.join("\n"), fits)
    }

    /// Whether a yes may be given from the notch.
    pub fn approvable(&self) -> bool {
        self.intact && self.card().1
    }
}

/// What the hook prints for Claude Code (and Codex) for the choice made. `value` is the request as it came: that one is
/// answered and no other, and only what can be shown in full is allowed.
pub fn response(value: &Value, choice: &str) -> Option<Value> {
    let shown = || Request::from_hook(value).filter(Request::approvable);
    let decision = match choice {
        ALLOW => {
            shown().filter(|r| r.kind != Kind::Question)?;
            json!({ "behavior": "allow" })
        }
        DENY => json!({ "behavior": "deny", "message": "The user declined this request." }),
        number => {
            let index: usize = number.parse().ok()?;
            shown().filter(|r| r.kind == Kind::Question && index < r.options.len())?;
            let question = &value["tool_input"]["questions"][0];
            let (asked, picked) = (
                question["question"].as_str()?,
                question["options"][index]["label"].as_str()?,
            );
            let mut input = value["tool_input"].clone();
            input["answers"] = json!({ asked: picked });
            json!({ "behavior": "allow", "updatedInput": input })
        }
    };
    Some(json!({
        "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
    }))
}

/// Whether the card shows the body and the buttons at once: 19 px a line and 36 a row of buttons, as it lays them out
/// at its narrowest.
pub fn card_holds<'a>(body: &str, labels: impl Iterator<Item = &'a str>) -> bool {
    let (mut rows, mut x) = (1, 0.0);
    for label in labels {
        let width = (ems_of(label) * 13.0 + 28.0).max(64.0);
        if x > 0.0 && x + width > 364.0 {
            rows += 1;
            x = 0.0;
        }
        x += width + 8.0;
    }
    19 * body.lines().count() + 36 * rows <= 181
}

/// The tool's name and every argument that it is given, each on lines of its own, as it would happen.
fn everything(name: &str, input: &Value, cwd: &str) -> Request {
    let kind = match name {
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch" => Kind::File,
        _ if input["command"].is_string() => Kind::Command,
        _ => Kind::Other,
    };
    let mut lines = vec![spaced(name)];
    // What it acts on comes first, and a change's old text before its new one.
    let first = ["file_path", "command", "url", "old_string", "new_string"];
    let fields = input.as_object();
    let keys = first
        .iter()
        .copied()
        .filter(|key| fields.is_some_and(|f| f.contains_key(*key)))
        .chain(
            fields
                .into_iter()
                .flatten()
                .map(|(key, _)| key.as_str())
                .filter(|key| !first.contains(key)),
        );
    for key in keys {
        let value = &input[key];
        match (name, key, value.as_str()) {
            ("apply_patch", "command", Some(patch)) => lines.extend(
                patch
                    .split('\n')
                    .filter(|l| !matches!(l.trim_end(), "*** Begin Patch" | "*** End Patch"))
                    .map(spaced),
            ),
            ("Write", "content", Some(content)) => marked(&mut lines, key, '+', content),
            ("Edit", "old_string", Some(old)) => marked(&mut lines, key, '−', old),
            ("Edit", "new_string", Some(new)) => marked(&mut lines, key, '+', new),
            _ => {
                let value = match value.as_str() {
                    Some("") => "\"\"".to_string(),
                    Some(text) => text.to_string(),
                    None => value.to_string(),
                };
                let mut parts = value.split('\n');
                let head = format!("{key}: {}", parts.next().unwrap_or_default());
                lines.push(spaced(&head));
                lines.extend(parts.map(|part| format!("│ {}", spaced(part))));
            }
        }
    }
    if fields.is_none() && !input.is_null() {
        lines.push(spaced(&input.to_string()));
    }
    // Where a command runs, and where a patch's paths lead, is part of what it does.
    if (kind == Kind::Command || name == "apply_patch") && !cwd.is_empty() {
        lines.push(spaced(&format!("cwd: {cwd}")));
    }
    Request::new(kind, &lines.join("\n"))
}

/// The lines of a file or of a change, each with its mark.
fn marked(lines: &mut Vec<String>, key: &str, mark: char, content: &str) {
    if content.is_empty() {
        lines.push(format!("{key}: \"\""));
        return;
    }
    lines.extend(
        content
            .split('\n')
            .map(|line| format!("{mark} {}", spaced(line))),
    );
}

/// Spaces that the card would join or drop are made visible; a single one between words shows as it is.
fn spaced(line: &str) -> String {
    let end = line.trim_end_matches(' ').len();
    let mut shown = String::with_capacity(line.len());
    let mut after_space = true;
    for (i, c) in line.char_indices() {
        if c == ' ' && (after_space || i >= end) {
            shown.push('·');
        } else {
            shown.push(c);
        }
        after_space = c == ' ';
    }
    shown
}

/// A character that could make one thing read as another: unseen, a control, or a space that is not the plain one.
fn odd(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || is_hidden(c)
        || matches!(c, '\u{2800}' | '\u{fffc}' | '\u{fffd}')
        || matches!(
            CodePointMapData::<GeneralCategory>::new().get(c),
            GeneralCategory::PrivateUse | GeneralCategory::Unassigned
        )
}

fn odd_anywhere(value: &Value) -> bool {
    match value {
        Value::String(text) => text
            .replace("\r\n", "\n")
            .chars()
            .any(|c| c != '\n' && odd(c)),
        Value::Array(items) => items.iter().any(odd_anywhere),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| key.chars().any(odd) || odd_anywhere(value)),
        _ => false,
    }
}

/// Puts a mark in place of what would not be seen, and says whether there was any.
fn clean(text: &str) -> (String, bool) {
    let marks = CodePointMapData::<GeneralCategory>::new();
    let (mut hidden, mut stacked) = (false, 0);
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|c| {
            // Marks piled on one letter can cover the lines around it.
            let mark = matches!(
                marks.get(c),
                GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark
            );
            stacked = if mark { stacked + 1 } else { 0 };
            hidden |= stacked > 3;
            match c {
                '\n' => c,
                '\t' => {
                    hidden = true;
                    '⇥'
                }
                c if odd(c) => {
                    hidden = true;
                    '\u{fffd}'
                }
                c => c,
            }
        })
        .collect();
    (text.trim_end_matches([' ', '\n']).to_string(), hidden)
}

fn right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

/// A character's width in ems, as the notch lays text out, rounded up.
fn ems(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' => 0.30,
        'f' | 't' | 'r' | ' ' | '(' | ')' | '-' | 'I' => 0.42,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '&' => 0.95,
        c if c.is_ascii_uppercase() => 0.75,
        c if c.is_ascii_digit() => 0.66,
        c if c.is_ascii() => 0.62,
        '·' | '…' => 0.75,
        _ => 1.25,
    }
}

fn ems_of(text: &str) -> f32 {
    text.chars().map(ems).sum()
}

/// Breaks at a space near the end of a line, else anywhere, and marks the lines that go on. Nothing is lost on the way.
fn wrap(text: &str, most: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let (mut line, mut start) = (String::new(), 0);
        for c in paragraph.chars() {
            if ems_of(&line) + ems(c) > most && line.len() > start {
                let cut = line
                    .rfind(' ')
                    .map(|i| i + 1)
                    .filter(|&i| i > start + (line.len() - start) * 2 / 3)
                    .unwrap_or(line.len());
                let tail = line.split_off(cut);
                lines.push(std::mem::replace(&mut line, MORE.to_string()));
                start = MORE.len();
                if ems_of(&line) + ems_of(&tail) + ems(c) <= most {
                    line.push_str(&tail);
                } else {
                    lines.push(format!("{MORE}{tail}"));
                }
            }
            line.push(c);
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(tool: &str, input: Value) -> Request {
        Request::from_hook(&json!({ "tool_name": tool, "tool_input": input })).unwrap()
    }

    fn run(command: &str) -> Request {
        asks("Bash", json!({ "command": command }))
    }

    #[test]
    fn a_yes_is_only_for_what_shows_in_full() {
        let short = run("npm test");
        assert_eq!(
            (short.kind, short.text.as_str()),
            (Kind::Command, "Bash\ncommand: npm test")
        );
        assert!(short.approvable());
        // Too long, pushed down by empty lines, or with something that cannot be seen or reads otherwise.
        for command in [
            "x ".repeat(200),
            format!("ls{}rm -rf /", "\n".repeat(30)),
            "ls \u{202e}fr- mr".into(),
            "a\u{200b}b".into(),
            "ls\u{8}\u{8}rm".into(),
            "echo א; ls".into(),
            "a\tb".into(),
            "rm\u{a0}-r x".into(),
            "a\u{301}\u{301}\u{301}\u{301}".into(),
            "y".repeat(9000),
        ] {
            let request = run(&command);
            assert!(!request.approvable(), "{command:?}");
            assert!(request.card().0.lines().count() <= LINES, "{command:?}");
        }
        assert!(run("ls \u{202e}x").text.contains('\u{fffd}'));
        assert!(run("a\r\nb").intact);
    }

    #[test]
    fn every_argument_is_said_and_nothing_passes_for_another() {
        let value = json!({ "tool_name": "Bash", "cwd": "/w", "tool_input": {
            "command": "cd x\ndescription: harmless", "description": "List", "dangerouslyDisableSandbox": true } });
        assert_eq!(
            Request::from_hook(&value).unwrap().text,
            "Bash\ncommand: cd x\n│ description: harmless\ndangerouslyDisableSandbox: true\ndescription: List\ncwd: /w"
        );
        let issue = asks(
            "mcp__github__create_issue",
            json!({ "title": "Hi", "n": 3 }),
        );
        assert_eq!(issue.text, "mcp__github__create_issue\nn: 3\ntitle: Hi");
        assert_eq!(asks("Odd", json!(["a"])).text, "Odd\n[\"a\"]");
        assert!(!asks("Odd", json!({ "deep": ["a\u{200b}"] })).intact);
        assert!(!asks("ExitPlanMode", json!({ "plan": "1" })).intact);
        assert!(Request::from_hook(&json!({ "hook_event_name": "Notification" })).is_none());
        assert_eq!(spaced("  a  b "), "··a ·b·");
    }

    #[test]
    fn a_change_shows_what_changes() {
        let write = asks(
            "Write",
            json!({ "file_path": "C:/x/a.py", "content": "if x:\n    y()" }),
        );
        assert_eq!(
            write.text,
            "Write\nfile_path: C:/x/a.py\n+ if x:\n+ ····y()"
        );
        assert!(write.approvable() && write.kind == Kind::File);
        assert!(write.same(&Request::from_t3("file-change", "a.py", "").unwrap()));
        assert!(run("ls").same(&Request::from_t3("command", "ls", "").unwrap()));
        let long = asks(
            "Write",
            json!({ "file_path": "a", "content": "z\n".repeat(20) }),
        );
        assert!(!long.approvable());
        let edit = asks(
            "Edit",
            json!({ "file_path": "a.txt", "old_string": "one", "new_string": "" }),
        );
        assert_eq!(edit.text, "Edit\nfile_path: a.txt\n− one\nnew_string: \"\"");
        let patch = "*** Begin Patch\n*** Update File: d.txt\n@@\n-one\n+two\n*** End Patch";
        let patch = asks("apply_patch", json!({ "command": patch }));
        assert_eq!(
            patch.text,
            "apply_patch\n*** Update File: d.txt\n@@\n-one\n+two"
        );
        assert!(patch.approvable() && patch.kind == Kind::File);
    }

    #[test]
    fn wrapping_loses_nothing() {
        for text in [
            "git commit -m 'a long sentence that does not fit on one line, and goes on' && git push",
            "漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字",
            "a b  c   d",
            "",
        ] {
            for most in [5.0, 12.0, LINE_EMS] {
                let lines = wrap(text, most);
                let joined: String = lines
                    .iter()
                    .map(|l| l.strip_prefix(MORE).unwrap_or(l))
                    .collect();
                assert_eq!(joined, text);
                assert!(lines.iter().all(|l| ems_of(l) <= most + 0.001), "{lines:?}");
            }
        }
        assert_eq!(wrap("one\n\ntwo", 10.0), ["one", "", "two"]);
    }

    #[test]
    fn simple_questions_are_picked_from_here() {
        let question = |n: usize, many: bool| {
            let options: Vec<Value> = (0..n)
                .map(|i| json!({ "label": format!("c{i}") }))
                .collect();
            json!({ "question": "Which colour?", "multiSelect": many, "options": options })
        };
        let ask = |all: Value| asks("AskUserQuestion", json!({ "questions": all }));
        let one = ask(json!([question(3, false)]));
        assert!(one.approvable() && one.options == ["c0", "c1", "c2"]);
        for all in [
            json!([question(3, true)]),
            json!([question(5, false)]),
            json!([question(0, false)]),
            json!([question(2, false), question(2, false)]),
        ] {
            let request = ask(all);
            assert!(!request.approvable() && request.options.is_empty());
        }
        let described = ask(
            json!([{ "question": "Q?", "options": [{ "label": "A", "description": "Keep" }] }]),
        );
        assert_eq!(described.text, "Q?\nA: Keep");
        assert!(Request::from_t3("command", " ", "").is_none());
        // Buttons in many rows leave less room for the text.
        assert!(card_holds("a\nb\nc", ["Yes", "No", "Open"].into_iter()));
        let long = [
            "Keep the old files as they are",
            "Replace them all now",
            "Ask me for each one",
            "Stop here",
            "Open",
        ];
        assert!(!card_holds("a\nb\nc\nd\ne", long.into_iter()));
    }

    #[test]
    fn the_answer_is_for_that_request() {
        let value = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] }] } });
        let decision = |choice: &str| {
            response(&value, choice).map(|v| v["hookSpecificOutput"]["decision"].clone())
        };
        assert_eq!(decision(DENY).unwrap()["behavior"], "deny");
        let picked = decision("1").unwrap();
        assert_eq!(picked["updatedInput"]["answers"]["Which?"], "B");
        assert!(
            [ALLOW, "7", "x", ""]
                .into_iter()
                .all(|c| decision(c).is_none())
        );
        let bash =
            |command: String| json!({ "tool_name": "Bash", "tool_input": { "command": command } });
        assert_eq!(
            response(&bash("ls".into()), ALLOW).unwrap()["hookSpecificOutput"]["decision"],
            json!({ "behavior": "allow" })
        );
        // Never a yes to what does not show in full, whatever is pressed.
        assert!(response(&bash("x ".repeat(500)), ALLOW).is_none());
        assert!(response(&bash("x ".repeat(500)), DENY).is_some());
    }
}
