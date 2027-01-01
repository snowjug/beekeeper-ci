//! What an agent asks when it stops, and the answer that goes back to it. A yes is given only to what the card shows in
//! full: a request too long for it, or with something that cannot be seen, is answered no or in the agent's own window.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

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

    /// From what the agent tells its hook: the tool it wants to use, and with what. `home` is the user's folder.
    pub fn from_hook(value: &Value, home: &str) -> Option<Self> {
        let name = value["tool_name"].as_str().filter(|n| !n.is_empty())?;
        let input = &value["tool_input"];
        let field = |key: &str| input[key].as_str().unwrap_or_default();
        let file = || under_home(field("file_path"), home);
        Some(match name {
            "AskUserQuestion" => return Self::from_questions(&input["questions"]),
            "ExitPlanMode" => {
                // A plan is to be read before it is approved.
                let mut request = Self::new(Kind::Other, "The plan is ready to read.");
                request.intact = false;
                request
            }
            "apply_patch" => patch(field("command"), home),
            "Write" => {
                let content = marked('+', field("content"));
                let rest = rest(input, &["file_path", "content"]);
                Self::new(Kind::File, &format!("{}{content}{rest}", file()))
            }
            "Edit" => {
                let (old, new) = (marked('−', field("old_string")), marked('+', field("new_string")));
                let every = if input["replace_all"] == true {
                    "\n(every occurrence)"
                } else {
                    ""
                };
                let shown = ["file_path", "old_string", "new_string", "replace_all"];
                let rest = rest(input, &shown);
                Self::new(Kind::File, &format!("{}{old}{new}{every}{rest}", file()))
            }
            _ if !field("command").is_empty() => command(field("command"), input),
            _ if input.as_object().is_some_and(|o| o.len() == 1) && !field("url").is_empty() => {
                Self::new(Kind::Other, field("url"))
            }
            _ => {
                // Of a tool that is not known, everything that it is given is said.
                let name = name.strip_prefix("mcp__").unwrap_or(name).replace("__", " · ");
                Self::new(Kind::Other, &format!("{name}{}", rest(input, &[])))
            }
        })
    }

    /// From T3 Code's database: what is asked, but not answered from there.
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
        let text = first["question"].as_str()?;
        let text = if all.len() > 1 {
            format!("{text}\nand {} more", all.len() - 1)
        } else {
            text.to_string()
        };
        let mut request = Self::new(Kind::Question, &text);
        let given = first["options"].as_array().map_or(0, Vec::len);
        let options: Vec<(String, bool)> = first["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| Some(clean(o["label"].as_str()?)))
            .collect();
        // Several questions or answers at once, or too many choices: that is for the chat. A label that is missing
        // would shift which choice a button is.
        request.intact &= all.len() == 1
            && first["multiSelect"] != true
            && options.len() == given
            && (1..=OPTIONS).contains(&options.len())
            && options
                .iter()
                .all(|(label, hidden)| !hidden && !label.trim().is_empty() && ems_of(label) <= LABEL_EMS);
        if request.intact {
            request.options = options
                .into_iter()
                .map(|(label, _)| label.replace('\n', " "))
                .collect();
        }
        Some(request)
    }

    /// A request read back from a note, believed no further than it can be checked.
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

    /// The same request seen from elsewhere: of a file, T3 Code writes only the name.
    pub fn same(&self, other: &Self) -> bool {
        let first = |r: &Self| r.text.lines().next().unwrap_or_default().trim().to_string();
        let (a, b) = (first(self), first(other));
        !b.is_empty() && (a == b || (self.kind == Kind::File && a.ends_with(&b)))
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

    /// One line, for the pill and the lists.
    pub fn short(&self) -> String {
        let line = self.text.split_whitespace().take(30).collect::<Vec<_>>().join(" ");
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

/// What the hook prints for Claude Code (and Codex) for the button pressed. `value` is the request as it came: that one
/// is answered and no other, and only what can be shown in full is allowed.
pub fn response(value: &Value, home: &str, choice: &str) -> Option<Value> {
    let shown = || Request::from_hook(value, home).filter(Request::approvable);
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

fn command(line: &str, input: &Value) -> Request {
    let mut text = line.to_string();
    for (key, said) in [
        ("dangerouslyDisableSandbox", "(outside the sandbox)"),
        ("run_in_background", "(in the background)"),
    ] {
        if input[key] == true {
            text.push('\n');
            text.push_str(said);
        }
    }
    let shown = [
        "command",
        "description",
        "timeout",
        "run_in_background",
        "dangerouslyDisableSandbox",
    ];
    text.push_str(&rest(input, &shown));
    Request::new(Kind::Command, &text)
}

/// The other things that a tool is given, so that none goes unseen.
fn rest(input: &Value, shown: &[&str]) -> String {
    input
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| !shown.contains(&key.as_str()))
        .map(|(key, value)| {
            let value = value.as_str().map_or_else(|| value.to_string(), String::from);
            format!("\n{key}: {value}")
        })
        .collect()
}

/// Codex's changes: each file's name and its lines as the patch has them.
fn patch(patch: &str, home: &str) -> Request {
    let mut shown = Vec::new();
    for line in patch.lines() {
        if matches!(line.trim_end(), "*** Begin Patch" | "*** End Patch") {
            continue;
        }
        let header = line.strip_prefix("*** ").and_then(|l| l.split_once(": "));
        shown.push(match header {
            Some((what, file)) => {
                let file = under_home(file.trim(), home);
                match what {
                    "Add File" => format!("creates {file}"),
                    "Delete File" => format!("deletes {file}"),
                    "Update File" => file,
                    "Move to" => format!("→ {file}"),
                    _ => line.to_string(),
                }
            }
            None => match line.split_at_checked(1) {
                Some((mark @ ("+" | "-" | " "), text)) => format!("{mark} {}", indented(text)),
                _ => indented(line),
            },
        });
    }
    Request::new(Kind::File, &shown.join("\n"))
}

/// The lines of a file, each with its mark, and their indentation made visible (the card joins spaces).
fn marked(mark: char, content: &str) -> String {
    content
        .lines()
        .map(|line| format!("\n{mark} {}", indented(line)))
        .collect()
}

fn indented(line: &str) -> String {
    let rest = line.trim_start_matches([' ', '\t']);
    let lead: String = line[..line.len() - rest.len()]
        .chars()
        .map(|c| if c == '\t' { "··" } else { "·" })
        .collect();
    lead + rest
}

/// The user's folder written "~": the paths in it all start the same.
fn under_home(path: &str, home: &str) -> String {
    let straight = |s: &str| s.replace('/', "\\").to_lowercase();
    match path.get(home.len()..) {
        Some(rest)
            if !home.is_empty()
                && rest.starts_with(['\\', '/'])
                && straight(path).starts_with(&straight(home)) =>
        {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// Takes out what would make one thing read as another, and says whether there was any.
fn clean(text: &str) -> (String, bool) {
    let mut hidden = false;
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\n' => c,
            '\t' => ' ',
            c if c == '\r'
                || c.is_control()
                || is_hidden(c)
                || matches!(c, '\u{2028}' | '\u{2029}' | '\u{e000}'..='\u{f8ff}' | '\u{fffd}')
                || c >= '\u{f0000}' =>
            {
                hidden = true;
                '\u{fffd}'
            }
            c => c,
        })
        .collect();
    (text.trim_end().to_string(), hidden)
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

/// Breaks at a space near the end of a line, else anywhere. Nothing is lost on the way.
fn wrap(text: &str, most: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let (mut line, mut wide) = (String::new(), 0.0);
        for c in paragraph.chars() {
            if wide + ems(c) > most && !line.is_empty() {
                let cut = line
                    .rfind(' ')
                    .map(|i| i + 1)
                    .filter(|&i| i > line.len() * 2 / 3)
                    .unwrap_or(line.len());
                let tail = line.split_off(cut);
                lines.push(std::mem::replace(&mut line, tail));
                wide = ems_of(&line);
                if wide + ems(c) > most && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    wide = 0.0;
                }
            }
            line.push(c);
            wide += ems(c);
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(tool: &str, input: Value) -> Request {
        Request::from_hook(&json!({ "tool_name": tool, "tool_input": input }), "C:\\Users\\Al").unwrap()
    }

    #[test]
    fn a_yes_is_only_for_what_shows_in_full() {
        let run = |c: &str| asks("Bash", json!({ "command": c }));
        let short = run("npm test");
        assert_eq!((short.kind, short.card()), (Kind::Command, ("npm test".into(), true)));
        assert!(short.approvable());
        // Too long, pushed down by empty lines, or with something that cannot be seen.
        for c in [
            "x ".repeat(200),
            format!("ls{}rm -rf /", "\n".repeat(30)),
            "ls \u{202e}fr- mr".into(),
            "a\u{200b}b".into(),
            "ls\u{8}\u{8}rm".into(),
            "echo א; ls".into(),
            "y".repeat(9000),
        ] {
            let request = run(&c);
            assert!(!request.approvable(), "{c:?}");
            assert!(request.card().0.lines().count() <= LINES, "{c:?}");
        }
        assert!(run("ls \u{202e}x").text.contains('\u{fffd}'));
        assert!(run("a\r\nb\tc").intact);
        let sandbox = asks("Bash", json!({ "command": "ls", "dangerouslyDisableSandbox": true }));
        assert_eq!(sandbox.text, "ls\n(outside the sandbox)");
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
                assert_eq!(lines.concat(), text);
                assert!(lines.iter().all(|l| ems_of(l) <= most + 0.001), "{lines:?}");
            }
        }
        assert_eq!(wrap("one\n\ntwo", 10.0), ["one", "", "two"]);
    }

    #[test]
    fn file_changes_show_what_changes() {
        let write = asks("Write", json!({ "file_path": "C:/users/al/a.py", "content": "if x:\n    y()" }));
        assert_eq!(write.text, "~/a.py\n+ if x:\n+ ····y()");
        assert!(write.approvable());
        assert!(write.same(&Request::from_t3("file-change", "a.py", "").unwrap()));
        let long = asks("Write", json!({ "file_path": "a", "content": "z\n".repeat(20) }));
        assert!(!long.approvable());
        let edit = asks("Edit", json!({ "file_path": "a.txt", "old_string": "one", "new_string": "two" }));
        assert_eq!(edit.text, "a.txt\n− one\n+ two");
        let patched = "*** Begin Patch\n*** Update File: d.txt\n*** Move to: e.txt\n@@\n-one\n+two\n*** End Patch";
        let patched = asks("apply_patch", json!({ "command": patched }));
        assert_eq!(patched.text, "d.txt\n→ e.txt\n@@\n- one\n+ two");
        assert!(patched.approvable() && patched.kind == Kind::File);
    }

    #[test]
    fn other_tools_say_all_they_are_given() {
        let issue = asks("mcp__github__create_issue", json!({ "title": "Hi", "n": 3 }));
        assert_eq!(issue.text, "github · create_issue\nn: 3\ntitle: Hi");
        assert_eq!(asks("WebFetch", json!({ "url": "https://a.it" })).text, "https://a.it");
        let fetch = asks("WebFetch", json!({ "url": "https://a.it", "prompt": "read" }));
        assert!(fetch.text.contains("prompt: read"));
        assert!(!asks("ExitPlanMode", json!({ "plan": "1" })).intact);
        assert!(Request::from_hook(&json!({ "hook_event_name": "Notification" }), "").is_none());
    }

    #[test]
    fn simple_questions_are_picked_from_here() {
        let question = |n: usize, many: bool| {
            let options: Vec<Value> = (0..n).map(|i| json!({ "label": format!("c{i}") })).collect();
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
        assert!(Request::from_t3("command", " ", "").is_none());
        // Buttons in many rows leave less room for the text.
        assert!(card_holds("a\nb\nc", ["Yes", "No", "Open"].into_iter()));
        let long = ["Keep the old files as they are", "Replace them all now", "Ask me for each one", "Stop here", "Open"];
        assert!(!card_holds("a\nb\nc\nd\ne", long.into_iter()));
    }

    #[test]
    fn the_answer_is_for_that_request() {
        let value = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] }], "other": 1 } });
        let decision = |choice: &str| {
            response(&value, "", choice).map(|v| v["hookSpecificOutput"]["decision"].clone())
        };
        assert_eq!(decision(DENY).unwrap()["behavior"], "deny");
        let picked = decision("1").unwrap();
        assert_eq!(picked["updatedInput"]["answers"]["Which?"], "B");
        assert_eq!(picked["updatedInput"]["other"], 1);
        assert!([ALLOW, "7", "x", ""].into_iter().all(|c| decision(c).is_none()));
        let run = |command: String| json!({ "tool_name": "Bash", "tool_input": { "command": command } });
        assert_eq!(
            response(&run("ls".into()), "", ALLOW).unwrap()["hookSpecificOutput"]["decision"],
            json!({ "behavior": "allow" })
        );
        // Never a yes to what does not show in full, whatever is pressed.
        assert!(response(&run("x ".repeat(500)), "", ALLOW).is_none());
        assert!(response(&run("x ".repeat(500)), "", DENY).is_some());
    }
}
