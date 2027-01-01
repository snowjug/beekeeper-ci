//! The note that a hook leaves while its agent waits, and the answer that the notch leaves back. Every note is read as
//! untrusted: small, its strings only shown, its paths never followed off this PC's disks.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Tool;
use super::request::Request;

/// The most bytes of a note that are read, and the most notes.
const SIZE: u64 = 64 << 10;
const NOTES: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub agent: String,
    pub folder: String,
    /// Where the agent writes what happens in the session: its size tells when the question was answered.
    pub log: Option<String>,
    /// The agent's process and when it started (numbers are used again); 0 when not found.
    pub pid: u32,
    pub born: u64,
    /// Milliseconds since 1970.
    pub since: u64,
    /// The Codex app's chat, when the agent runs in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// T3 Code's conversation, when it runs the agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// The hook that waits for the answer, and when it started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listener: Option<(u32, u64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ask: Option<Request>,
}

impl Note {
    /// What may be believed of a note; None for one that is not sound.
    pub fn parse(bytes: &[u8]) -> Option<Note> {
        let mut note: Note = serde_json::from_slice(bytes).ok()?;
        Tool::named(&note.agent)?;
        note.folder = crate::text::strip_hidden(&note.folder)
            .chars()
            .take(1000)
            .collect();
        note.log = note.log.filter(|path| local(path));
        note.chat = note
            .chat
            .filter(|c| c.strip_prefix("codex://threads/").is_some_and(plain));
        note.thread = note.thread.filter(|t| !t.is_empty() && t.len() <= 200);
        note.ask = note.ask.map(|ask| ask.checked());
        Some(note)
    }
}

/// A path on this PC's own disks: nothing on the network is ever opened because of a note.
pub fn local(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    path.len() < 4096
        && (drive || (cfg!(unix) && path.starts_with('/') && !path.starts_with("//")))
}

/// A name that is safe in a path or a link.
pub fn plain(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// "claude-0123456789abcdef", and one more part for a hook that waits.
pub fn is_stem(stem: &str) -> bool {
    stem.split_once('-').is_some_and(|(agent, rest)| {
        Tool::named(agent).is_some()
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
    })
}

pub fn path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.json"))
}

pub fn answer_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.answer"))
}

fn small(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(SIZE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= SIZE).then_some(bytes)
}

pub fn read(path: &Path) -> Option<Note> {
    Note::parse(&small(path)?)
}

/// The sound notes in `dir` with their names, oldest first.
pub fn read_all(dir: &Path) -> Vec<(String, Note)> {
    let mut notes: Vec<(String, Note)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let stem = name.to_str()?.strip_suffix(".json")?.to_string();
            if !is_stem(&stem) {
                return None;
            }
            Some((stem, read(&entry.path())?))
        })
        .take(NOTES)
        .collect();
    notes.sort_by(|a, b| a.1.since.cmp(&b.1.since).then_with(|| a.0.cmp(&b.0)));
    notes
}

/// Writes the note all at once; what was written tells later whether it is still there.
pub fn write(dir: &Path, stem: &str, note: &Note) -> std::io::Result<Vec<u8>> {
    fs::create_dir_all(dir)?;
    let bytes = serde_json::to_vec(note)?;
    // The writer's number in the name: two may write at once.
    let new = dir.join(format!("{stem}.{}.tmp", std::process::id()));
    fs::write(&new, &bytes)?;
    fs::rename(&new, path(dir, stem))?;
    Ok(bytes)
}

/// The session's questions are over: its notes go.
pub fn forget(dir: &Path, stem: &str) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|n| n.starts_with(stem) && n.ends_with(".json"))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The conversation of the hook's agent, as it tells it.
pub fn session(tool: Tool, value: &Value, env: &dyn Fn(&str) -> Option<String>) -> String {
    ["session_id", "sessionId"]
        .iter()
        .find_map(|key| value[*key].as_str().filter(|s| !s.is_empty()).map(String::from))
        .or_else(|| {
            (tool == Tool::Gemini)
                .then(|| env("GEMINI_SESSION_ID"))
                .flatten()
        })
        .unwrap_or_default()
}

/// The name of the notes of a conversation, or of one of its helpers.
pub fn stem(tool: Tool, session: &str, helper: &str) -> String {
    format!("{}-{:016x}", tool.key(), fnv(&format!("{session}|{helper}")))
}

pub fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

/// T3 Code's own terminal: what runs there T3 Code does not follow, so it is ours.
pub fn from_t3_terminal(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("TERM_PROGRAM").as_deref() == Some("t3code") && env("T3CODE_THREAD_ID").is_none()
}

/// Where the agent writes what happens in the session. `copilot` is Copilot CLI's folder.
pub fn log_of(
    tool: Tool,
    session: &str,
    helper: &str,
    told: Option<&str>,
    copilot: &Path,
) -> Option<String> {
    let text = |path: PathBuf| path.to_string_lossy().into_owned();
    match tool {
        // A helper of Claude Code has one of its own.
        Tool::Claude if plain(helper) => Some(text(
            Path::new(told?)
                .with_extension("")
                .join("subagents")
                .join(format!("agent-{helper}.jsonl")),
        )),
        Tool::Copilot if plain(session) => Some(text(
            copilot
                .join("session-state")
                .join(session)
                .join("events.jsonl"),
        )),
        _ => told.map(String::from),
    }
}

/// The link that opens the chat of an agent that runs in the Codex app.
pub fn codex_chat(tool: Tool, session: &str) -> Option<String> {
    (tool == Tool::Codex && plain(session)).then(|| format!("codex://threads/{session}"))
}

/// Leaves the button pressed for the hook that listens to the note of `since`.
pub fn answer(dir: &Path, stem: &str, since: u64, choice: &str) -> std::io::Result<()> {
    let new = dir.join(format!("{stem}.answer-tmp"));
    fs::write(&new, format!("{since} {choice}"))?;
    fs::rename(&new, answer_path(dir, stem))
}

/// Waits for the button pressed in the notch for the note written as `written`. None once the question is over (the note
/// went or changed, or the agent ended), or once `leave` says to stop: then the note stays, without its listener.
pub fn wait_for_answer(
    dir: &Path,
    stem: &str,
    written: &[u8],
    since: u64,
    agent_alive: impl Fn() -> bool,
    leave: impl Fn() -> bool,
) -> Option<String> {
    let (note, answered) = (path(dir, stem), answer_path(dir, stem));
    loop {
        std::thread::sleep(Duration::from_millis(120));
        if !small(&note).is_some_and(|now| now == written) {
            return None;
        }
        if let Some(said) = small(&answered) {
            let _ = fs::remove_file(&note);
            let _ = fs::remove_file(&answered);
            // Only the answer to this request, not to one before it.
            let said = String::from_utf8(said).ok()?;
            return said
                .split_once(' ')
                .filter(|(at, _)| *at == since.to_string())
                .map(|(_, choice)| choice.to_string());
        }
        if !agent_alive() {
            let _ = fs::remove_file(&note);
            return None;
        }
        if leave() {
            let mut unheard = Note::parse(written)?;
            unheard.listener = None;
            let _ = write(dir, stem, &unheard);
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beekeeper-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_note_is_believed_only_so_far() {
        let dir = folder("read");
        let sound = json!({ "agent": "claude", "since": 2, "log": r"\\server\share\x.jsonl",
            "chat": "codex://threads/a/../b", "ask": { "kind": "command", "text": "x".repeat(3000), "intact": true } });
        fs::write(dir.join("claude-00.json"), sound.to_string()).unwrap();
        fs::write(dir.join("claude-01.json"), "{").unwrap();
        fs::write(dir.join("claude-02.json"), json!({ "agent": "nobody" }).to_string()).unwrap();
        fs::write(dir.join("claude-03.json"), vec![b' '; SIZE as usize + 1]).unwrap();
        fs::write(dir.join("other.json"), sound.to_string()).unwrap();
        let notes = read_all(&dir);
        assert_eq!(notes.len(), 1);
        let note = &notes[0].1;
        assert_eq!((&note.log, &note.chat), (&None, &None));
        assert!(!note.ask.as_ref().unwrap().intact);
        assert!(local(r"C:\a.jsonl") && !local(r"\\?\C:\a") && !local("a.jsonl"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_button_reaches_only_its_own_question() {
        let dir = folder("answer");
        let note = Note {
            agent: "claude".into(),
            since: 7,
            listener: Some((1, 1)),
            ..Default::default()
        };
        let stem = "claude-1";
        let written = write(&dir, stem, &note).unwrap();
        answer(&dir, stem, 7, "allow").unwrap();
        let wait = |written: &[u8]| wait_for_answer(&dir, stem, written, 7, || true, || false);
        assert_eq!(wait(&written).as_deref(), Some("allow"));
        assert!(!path(&dir, stem).exists() && !answer_path(&dir, stem).exists());
        // An answer to the question before is not for this one.
        let written = write(&dir, stem, &note).unwrap();
        answer(&dir, stem, 6, "allow").unwrap();
        assert_eq!(wait(&written), None);
        // Answered elsewhere: the note is gone.
        let written = write(&dir, stem, &note).unwrap();
        forget(&dir, stem);
        assert_eq!(wait(&written), None);
        // The notch stops listening but the note stays.
        let written = write(&dir, stem, &note).unwrap();
        assert_eq!(wait_for_answer(&dir, stem, &written, 7, || true, || true), None);
        assert_eq!(read(&path(&dir, stem)).unwrap().listener, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_conversation_has_its_own_name_and_log() {
        let env = |name: &str| (name == "GEMINI_SESSION_ID").then(|| "g-1".to_string());
        assert_eq!(session(Tool::Gemini, &json!({}), &env), "g-1");
        assert_eq!(session(Tool::Claude, &json!({ "session_id": "s" }), &env), "s");
        let name = stem(Tool::Claude, "s", "");
        assert!(is_stem(&name) && is_stem(&format!("{name}-0000abcd")) && !is_stem("../x"));
        let told = Some("/u/.claude/projects/p/abc.jsonl");
        assert_eq!(log_of(Tool::Claude, "abc", "", told, Path::new("/c")).as_deref(), told);
        assert_eq!(
            log_of(Tool::Claude, "abc", "a1", told, Path::new("/c")),
            Some(text_of(Path::new("/u/.claude/projects/p/abc").join("subagents").join("agent-a1.jsonl")))
        );
        assert_eq!(log_of(Tool::Copilot, "../../x", "", None, Path::new("/c")), None);
        assert_eq!(codex_chat(Tool::Codex, "019b-a1").as_deref(), Some("codex://threads/019b-a1"));
        assert_eq!(codex_chat(Tool::Codex, "a/../b"), None);
        let t3 = |vars: &'static [(&str, &str)]| {
            from_t3_terminal(&move |n| vars.iter().find(|v| v.0 == n).map(|v| v.1.to_string()))
        };
        assert!(t3(&[("TERM_PROGRAM", "t3code")]));
        assert!(!t3(&[("TERM_PROGRAM", "t3code"), ("T3CODE_THREAD_ID", "a")]));
    }

    fn text_of(path: PathBuf) -> String {
        path.to_string_lossy().into_owned()
    }
}
