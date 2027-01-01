//! What the hooks' notes and T3 Code's database say, as bubbles, and what a press on one does. The system is asked
//! through `Machine`.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::note::{self, Note};
use super::request::{self, Kind, Request};
use super::t3::{self, Change, Thread};
use super::{Bubble, CHOICE, Choice, ChoiceKind, Look, News, Question, State, Tool};
use crate::audit::{self, Record};

/// The choice that goes to the agent's window.
const OPEN: &str = "open";
/// A command that runs at least this long means that the agent goes on; sounds and toasts are shorter.
const RESUMED: Duration = Duration::from_secs(4);
/// The log may still move on its own this long (ms), while the question is written to it.
const SETTLE: u64 = 1500;
/// T3 Code may say that it waits a few rounds later.
const GRACE: Duration = Duration::from_secs(5);
/// Answered from here: until T3 Code notes it, it would still show as waiting.
const ANSWERED: Duration = Duration::from_millis(2500);
/// A conversation that just finished (seconds) may be the one looked at: T3 Code notes that a moment later.
const JUST: i64 = 3;

/// Where a click goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// The window (and tab) of the agent in this process.
    Terminal(u32),
    /// The Codex app's chat, shown in the window of `pid`.
    Chat { pid: u32, link: String },
    /// A conversation of T3 Code, by its link when T3 Code's environment is known.
    T3(Option<String>),
}

pub trait Machine {
    /// Whether the process that started at `born` still runs.
    fn alive(&self, pid: u32, born: u64) -> bool;
    /// The processes that `pid` started after `since` (milliseconds since 1970) and that still run.
    fn started_by(&mut self, pid: u32, since: u64) -> Vec<u32>;
    /// Whether the person looks at the terminal of `pid` now.
    fn in_front(&mut self, pid: u32) -> bool;
    fn t3(&mut self) -> t3::Read;
    fn open(&mut self, target: &Target);
}

/// What is known of a wait from earlier rounds.
#[derive(Default)]
struct Memory {
    /// The log's size once the question was in it.
    base: Option<u64>,
    started: HashMap<u32, Instant>,
    /// The last time that T3 Code said that it waits.
    t3_seen: Option<Instant>,
}

/// A question in a terminal.
struct Wait {
    key: String,
    stem: String,
    note: Note,
    listening: bool,
    new: bool,
}

/// A question that a hook listens to, for a conversation of T3 Code: conversation, request, question id.
type Heard = (String, Request, String);

struct Shown {
    bubble: Bubble,
    target: Target,
    /// The note that a click ends, when nothing else can tell that it was answered.
    forget: Option<PathBuf>,
    /// When a finished conversation finished, not to show it again once opened.
    finished: Option<i64>,
    /// A waiting T3 Code conversation, and when it asked.
    asked: Option<(String, String)>,
}

#[derive(Default)]
pub struct Watcher {
    memory: HashMap<String, Memory>,
    t3: Option<t3::Snapshot>,
    /// T3 Code's runs under way as last read, to tell what is new.
    before: Option<HashMap<String, (Thread, String)>>,
    /// T3 Code questions answered from here: conversation, when it asked, when it was answered.
    answered: Vec<(String, String, Instant)>,
    /// Finished conversations opened from here.
    opened: Vec<(String, i64)>,
    shown: Vec<Shown>,
}

impl Watcher {
    /// Drops the notes that no hook listens to, which may be long answered: those left from before a watcher began,
    /// and all of them once it ends.
    pub fn forget_old(&self, notes: &Path, machine: &dyn Machine) {
        for (stem, note) in note::read_all(notes) {
            if !note.listener.is_some_and(|(pid, born)| machine.alive(pid, born)) {
                let _ = std::fs::remove_file(note::path(notes, &stem));
            }
        }
    }

    /// One round: what the notes in `notes` and T3 Code say now. About once a second while agents are on.
    pub fn look(
        &mut self,
        notes: &Path,
        machine: &mut dyn Machine,
        now_ms: u64,
        now: Instant,
    ) -> Look {
        let mut news = Vec::new();
        self.read_t3(machine, &mut news);
        self.answered
            .retain(|a| now.saturating_duration_since(a.2) < ANSWERED);
        let (waits, heard) = self.read_notes(notes, machine, now_ms, now);
        let mut shown = Vec::new();
        self.t3_bubbles(&heard, (now_ms / 1000) as i64, &mut shown);
        shown.extend(
            waits
                .into_iter()
                .filter_map(|wait| waiting(notes, wait, now_ms, &mut news)),
        );
        shown.sort_by_key(|s| order(&s.bubble));
        let bubbles = shown.iter().map(|s| s.bubble.clone()).collect();
        self.shown = shown;
        Look { bubbles, news }
    }

    /// A click on a bubble: goes to the agent's window.
    pub fn open(&mut self, bubble: &str, machine: &mut dyn Machine) {
        let Some(shown) = self.shown.iter_mut().find(|s| s.bubble.id == bubble) else {
            return;
        };
        if let Some(at) = shown.finished
            && let Some(id) = bubble.strip_prefix("t3:")
        {
            self.opened.push((id.to_string(), at));
        }
        // A wait whose answer nothing else can tell ends with the click.
        if let Some(note) = shown.forget.take() {
            let _ = std::fs::remove_file(note);
        }
        machine.open(&shown.target);
    }

    /// A button of a card was pressed. A yes or no goes to the hook that listens, and what to put on record comes back.
    pub fn press(
        &mut self,
        button: &str,
        notes: &Path,
        machine: &mut dyn Machine,
        now: Instant,
    ) -> Option<Record> {
        let (id, choice) = button.strip_prefix(CHOICE)?.rsplit_once('#')?;
        // Only a choice that is on a card now.
        let at = self.shown.iter().position(|s| {
            let question = s.bubble.question.as_ref();
            question.is_some_and(|q| q.choices.iter().any(|c| c.id == button))
        })?;
        if choice == OPEN {
            let bubble = self.shown[at].bubble.id.clone();
            self.open(&bubble, machine);
            return None;
        }
        let (stem, since) = id.rsplit_once(':')?;
        if !note::is_stem(stem) {
            return None;
        }
        note::answer(notes, stem, since.parse().ok()?, choice).ok()?;
        let shown = &mut self.shown[at];
        let question = shown.bubble.question.take()?;
        if let Some((thread, asked)) = shown.asked.take() {
            self.answered.push((thread, asked, now));
        }
        let first = question.body.lines().next().unwrap_or_default();
        let what = format!("{}: {first}", question.title);
        Some(audit::agent_answer(&what, choice != request::DENY))
    }

    fn read_t3(&mut self, machine: &mut dyn Machine, news: &mut Vec<News>) {
        match machine.t3() {
            t3::Read::Closed => {
                self.t3 = None;
                self.before = None;
            }
            t3::Read::Same => {}
            t3::Read::New(snapshot) => {
                if let Some(before) = &self.before {
                    let changes = t3::changes(before, &snapshot.runs);
                    news.extend(changes.into_iter().map(t3_news));
                }
                let under_way = snapshot.runs.iter().filter(|r| r.finished.is_none());
                self.before = Some(
                    under_way
                        .map(|r| (r.run.clone(), (r.thread.clone(), r.asked.clone())))
                        .collect(),
                );
                self.opened
                    .retain(|(id, _)| snapshot.finished.iter().any(|f| f.thread.id == *id));
                self.t3 = Some(snapshot);
            }
        }
    }

    /// The questions that hooks left: those of terminals, and those of T3 Code's conversations, which it shows itself.
    fn read_notes(
        &mut self,
        dir: &Path,
        machine: &mut dyn Machine,
        now_ms: u64,
        now: Instant,
    ) -> (Vec<Wait>, Vec<Heard>) {
        let t3_waiting: HashSet<String> = self
            .t3
            .iter()
            .flat_map(|s| &s.runs)
            .filter(|r| r.finished.is_none() && r.thread.waiting)
            .map(|r| r.thread.id.clone())
            .collect();
        let (mut waits, mut heard, mut kept) = (Vec::new(), Vec::new(), HashSet::new());
        for (stem, note) in note::read_all(dir) {
            let key = format!("{stem}:{}", note.since);
            let listening = note
                .listener
                .is_some_and(|(pid, born)| machine.alive(pid, born));
            let answer = note::answer_path(dir, &stem);
            if answer.exists() {
                if listening {
                    // The hook is about to take it.
                    kept.insert(key);
                    continue;
                }
                let _ = std::fs::remove_file(answer);
            }
            if let Some(thread) = &note.thread {
                // T3 Code says that it waits; the note is only there to answer it.
                let memory = self.memory.entry(key.clone()).or_default();
                let seen = memory.t3_seen.get_or_insert(now);
                if t3_waiting.contains(thread) {
                    *seen = now;
                }
                if listening && now.saturating_duration_since(*seen) < GRACE {
                    if let Some(ask) = &note.ask {
                        heard.push((thread.clone(), ask.clone(), key.clone()));
                    }
                    kept.insert(key);
                } else {
                    let _ = std::fs::remove_file(note::path(dir, &stem));
                }
                continue;
            }
            let first = !self.memory.contains_key(&key);
            let memory = self.memory.entry(key.clone()).or_default();
            if over(machine, &note, memory, now_ms, now) {
                // It may have left a new one meanwhile.
                if note::read(&note::path(dir, &stem)).as_ref() == Some(&note) {
                    let _ = std::fs::remove_file(note::path(dir, &stem));
                }
                continue;
            }
            // Who has that terminal in front sees it already.
            let recent = now_ms.saturating_sub(note.since) < 60_000;
            let new = first && recent && !machine.in_front(note.pid);
            kept.insert(key.clone());
            waits.push(Wait {
                key,
                stem,
                note,
                listening,
                new,
            });
        }
        self.memory.retain(|key, _| kept.contains(key));
        (waits, heard)
    }

    /// T3 Code's conversations: working or waiting, then those finished and not opened since.
    fn t3_bubbles(&self, heard: &[Heard], now: i64, shown: &mut Vec<Shown>) {
        let Some(snapshot) = &self.t3 else {
            return;
        };
        let mut seen = HashSet::new();
        for run in snapshot.runs.iter().filter(|r| r.finished.is_none()) {
            let thread = &run.thread;
            if !seen.insert(thread.id.as_str()) {
                continue;
            }
            let answered = self
                .answered
                .iter()
                .any(|a| a.0 == thread.id && a.1 == run.asked);
            let waiting = thread.waiting && !answered;
            let (called, logo) = t3::provider(&thread.provider);
            let id = format!("t3:{}", thread.id);
            let asked = waiting
                .then(|| choose(&thread.id, &snapshot.asked, heard))
                .flatten();
            let detail = match &asked {
                Some((ask, _)) => format!("{} · {}: {}", thread.title, ask.verb(), ask.short()),
                None if waiting => format!("{} · waiting for you", thread.title),
                None => thread.title.clone(),
            };
            let question = asked.map(|(ask, key)| {
                card(key.unwrap_or(&id), &called, &thread.title, ask, key.is_some())
            });
            let bubble = Bubble {
                id,
                name: called,
                logo,
                state: if waiting { State::Waiting } else { State::Working },
                detail,
                seconds: seconds(now, thread.since),
                question,
            };
            shown.push(Shown {
                bubble,
                target: Target::T3(t3::link(&snapshot.environment, &thread.id)),
                forget: None,
                finished: None,
                asked: waiting.then(|| (thread.id.clone(), run.asked.clone())),
            });
        }
        for done in &snapshot.finished {
            let id = done.thread.id.as_str();
            let opened = self.opened.iter().any(|o| o.0 == id && o.1 >= done.at);
            if now - done.at < JUST || seen.contains(id) || opened {
                continue;
            }
            let (called, logo) = t3::provider(&done.thread.provider);
            let (state, how) = if done.failed {
                (State::Failed, "stopped with an error")
            } else {
                (State::Done, "finished")
            };
            let bubble = Bubble {
                id: format!("t3:{id}"),
                name: called,
                logo,
                state,
                detail: format!("{} · {how}", done.thread.title),
                seconds: seconds(now, done.at),
                question: None,
            };
            shown.push(Shown {
                bubble,
                target: Target::T3(t3::link(&snapshot.environment, id)),
                forget: None,
                finished: Some(done.at),
                asked: None,
            });
        }
    }
}

/// Who waits first (the longest wait first), then who works, then the newest finished.
fn order(bubble: &Bubble) -> (u8, i64) {
    match bubble.state {
        State::Waiting => (0, -i64::from(bubble.seconds)),
        State::Working => (1, -i64::from(bubble.seconds)),
        State::Done | State::Failed => (2, i64::from(bubble.seconds)),
    }
}

fn seconds(now: i64, since: i64) -> u32 {
    u32::try_from(now - since).unwrap_or(0)
}

/// The bubble of an agent that waits in a terminal (or in the Codex app).
fn waiting(dir: &Path, wait: Wait, now_ms: u64, news: &mut Vec<News>) -> Option<Shown> {
    let Wait {
        key,
        stem,
        note,
        listening,
        new,
    } = wait;
    let tool = Tool::named(&note.agent)?;
    let name = tool.name().to_string();
    let place = folder_name(&note.folder).to_string();
    let said = note.ask.as_ref().map_or_else(
        || "waiting for you".to_string(),
        |a| format!("{}: {}", a.verb(), a.short()),
    );
    let (detail, title) = if place.is_empty() {
        (said, name.clone())
    } else {
        (format!("{place} · {said}"), format!("{name} · {place}"))
    };
    let question = note
        .ask
        .as_ref()
        .map(|ask| card(&key, &name, &place, ask, listening));
    let id = format!("cli:{key}");
    if new {
        news.push(News {
            bubble: id.clone(),
            title,
            detail: "Waiting for your answer".to_string(),
            logo: tool.key(),
            state: State::Waiting,
        });
    }
    // Whether an answer given in its own window can be told; if not, going there ends the wait.
    let told = matches!(tool, Tool::OpenCode | Tool::Kilo)
        || note.log.as_deref().is_some_and(|p| Path::new(p).is_file());
    let bubble = Bubble {
        id,
        name,
        logo: tool.key(),
        state: State::Waiting,
        detail,
        seconds: seconds((now_ms / 1000) as i64, (note.since / 1000) as i64),
        question,
    };
    let target = match note.chat {
        Some(link) => Target::Chat {
            pid: note.pid,
            link,
        },
        None => Target::Terminal(note.pid),
    };
    Some(Shown {
        bubble,
        target,
        forget: (!told).then(|| note::path(dir, &stem)),
        finished: None,
        asked: None,
    })
}

/// The last part of a folder's path.
fn folder_name(folder: &str) -> &str {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
}

/// What a waiting conversation asks: the one that T3 Code shows, answered by the hook that listens for it, if any.
fn choose<'a>(
    thread: &str,
    theirs: &'a [(String, Request)],
    heard: &'a [Heard],
) -> Option<(&'a Request, Option<&'a str>)> {
    let shown = theirs.iter().find(|a| a.0 == thread).map(|a| &a.1);
    let mine = || heard.iter().filter(move |h| h.0 == thread);
    mine()
        .find(|h| shown.is_some_and(|s| h.1.same(s)))
        .or_else(|| mine().next())
        .map(|h| (&h.1, Some(h.2.as_str())))
        .or_else(|| shown.map(|s| (s, None)))
}

/// The card of a request: only a hook that listens can be answered, and a yes is only for what the card shows in full.
fn card(id: &str, agent: &str, place: &str, ask: &Request, listening: bool) -> Question {
    let (body, fits) = ask.card();
    let labels = ask.options.iter().map(String::as_str).chain(["Open"]);
    let whole = ask.intact && fits && (ask.options.is_empty() || request::card_holds(&body, labels));
    let choice = |name: &str, label: &str, kind: ChoiceKind| Choice {
        id: format!("{CHOICE}{id}#{name}"),
        label: label.to_string(),
        kind,
    };
    let mut choices = Vec::new();
    if listening {
        match ask.kind {
            Kind::Question if whole && !ask.options.is_empty() => {
                for (i, option) in ask.options.iter().enumerate() {
                    choices.push(choice(&i.to_string(), option, ChoiceKind::Pick));
                }
            }
            Kind::Question => choices.push(choice(request::DENY, "Deny", ChoiceKind::Deny)),
            _ => {
                if whole {
                    choices.push(choice(request::ALLOW, "Allow", ChoiceKind::Allow));
                }
                choices.push(choice(request::DENY, "Deny", ChoiceKind::Deny));
            }
        }
    }
    choices.push(choice(OPEN, "Open", ChoiceKind::Open));
    let footnote = match (listening, whole) {
        (false, _) => "Answer in its own window.",
        (true, false) => "Not all of it shows here: answer in the chat.",
        (true, true) => "",
    };
    Question {
        id: id.to_string(),
        title: format!("{agent} {}", ask.verb()),
        // One line, so that the card keeps room for all of the body and its buttons.
        detail: clip(place, 40),
        body,
        footnote: footnote.to_string(),
        choices,
    }
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let mut short: String = text.chars().take(most - 1).collect();
    short.push('…');
    short
}

fn t3_news(change: Change) -> News {
    let (thread, state, detail) = match change {
        Change::Done(t, took) => (t, State::Done, format!("Finished · {}", duration(took))),
        Change::Failed(t) => (t, State::Failed, "Stopped with an error".to_string()),
        Change::Waiting(t) => (t, State::Waiting, "Waiting for your answer".to_string()),
    };
    News {
        bubble: format!("t3:{}", thread.id),
        logo: t3::provider(&thread.provider).1,
        title: thread.title,
        detail,
        state,
    }
}

fn duration(seconds: i64) -> String {
    match seconds.max(0) {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// Whether a note's question is over: answered, or its agent ended.
fn over(
    machine: &mut dyn Machine,
    note: &Note,
    memory: &mut Memory,
    now_ms: u64,
    now: Instant,
) -> bool {
    let age = now_ms.saturating_sub(note.since);
    if note.pid == 0 {
        if age > 3_600_000 {
            return true;
        }
    } else if !machine.alive(note.pid, note.born) {
        return true;
    }
    let log = note.log.as_deref();
    let size = log.and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len());
    if note.agent == Tool::Codex.key() {
        // While its hook listens, Codex stands still.
        if note
            .listener
            .is_some_and(|(pid, born)| machine.alive(pid, born))
        {
            return false;
        }
        if let Some(log) = log
            && memory.codex_moved(age, size, log)
        {
            return true;
        }
    } else if memory.moved(age, size) {
        return true;
    }
    // These tell by themselves; in the Codex app the command may be another chat's.
    let tells = note.agent == Tool::OpenCode.key() || note.agent == Tool::Kilo.key();
    if tells || note.chat.is_some() || note.pid == 0 {
        return false;
    }
    let started = machine.started_by(note.pid, note.since + 1000);
    memory.resumed(&started, now)
}

impl Memory {
    /// Whether the log grew since the question was written to it.
    fn moved(&mut self, age: u64, size: Option<u64>) -> bool {
        match (self.base, size) {
            (Some(base), Some(size)) => size != base,
            (None, Some(size)) if age >= SETTLE => {
                self.base = Some(size);
                false
            }
            _ => false,
        }
    }

    /// Codex writes while it waits too, every half a minute that the command still runs: only a line that tells how it
    /// went counts.
    fn codex_moved(&mut self, age: u64, size: Option<u64>, log: &str) -> bool {
        if !self.moved(age, size) {
            return false;
        }
        let (Some(from), Some(to)) = (self.base, size) else {
            return true;
        };
        if to < from || to - from > 8 << 20 {
            return true;
        }
        let Ok(mut file) = std::fs::File::open(log) else {
            return false;
        };
        let mut new = Vec::new();
        if file.seek(SeekFrom::Start(from)).is_err()
            || file.take(to - from).read_to_end(&mut new).is_err()
        {
            return false;
        }
        // The last line may be half written.
        new.truncate(new.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1));
        self.base = Some(from + new.len() as u64);
        new.split(|&b| b == b'\n')
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .any(|line| tells_how_it_went(&line))
    }

    /// `started`: the processes that the agent started after the question.
    fn resumed(&mut self, started: &[u32], now: Instant) -> bool {
        self.started.retain(|pid, _| started.contains(pid));
        started.iter().any(|&pid| {
            let since = *self.started.entry(pid).or_insert(now);
            now.saturating_duration_since(since) >= RESUMED
        })
    }
}

/// A command's result, or a turn ended, stopped or started anew.
fn tells_how_it_went(line: &Value) -> bool {
    let payload = &line["payload"];
    match payload["type"].as_str().unwrap_or_default() {
        kind if kind.ends_with("_output") => !payload["output"]
            .to_string()
            .contains("Script running with cell ID"),
        "message" => payload["role"] == "user",
        kind => [
            "task_complete",
            "turn_complete",
            "turn_aborted",
            "task_started",
            "turn_started",
            "user_message",
        ]
        .contains(&kind),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::audit::Outcome;

    #[derive(Default)]
    struct Fake {
        t3: Option<t3::Read>,
        opened: Vec<Target>,
    }

    impl Machine for Fake {
        fn alive(&self, _: u32, born: u64) -> bool {
            born != 0
        }

        fn started_by(&mut self, _: u32, _: u64) -> Vec<u32> {
            Vec::new()
        }

        fn in_front(&mut self, _: u32) -> bool {
            false
        }

        fn t3(&mut self) -> t3::Read {
            self.t3.take().unwrap_or(t3::Read::Same)
        }

        fn open(&mut self, target: &Target) {
            self.opened.push(target.clone());
        }
    }

    /// A folder of notes with an empty log of the agent.
    fn folder(name: &str) -> (PathBuf, String) {
        let dir =
            std::env::temp_dir().join(format!("beekeeper-watch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log.jsonl");
        std::fs::write(&log, "question\n").unwrap();
        (dir, log.to_string_lossy().into_owned())
    }

    fn states(look: &Look) -> Vec<(&str, State)> {
        look.bubbles
            .iter()
            .map(|b| (b.id.as_str(), b.state))
            .collect()
    }

    #[test]
    fn a_waiting_agent_is_shown_answered_and_gone() {
        let (dir, log) = folder("answer");
        let since = 10_000;
        let note = Note {
            agent: "claude".into(),
            folder: r"C:\work\site".into(),
            log: Some(log.clone()),
            pid: 5,
            born: 1,
            since,
            listener: Some((6, 1)),
            ask: Some(Request::new(Kind::Command, "npm test")),
            ..Default::default()
        };
        note::write(&dir, "claude-1", &note).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        let look = watcher.look(&dir, &mut pc, since + 2000, now);
        let bubble = &look.bubbles[0];
        assert_eq!(
            (bubble.name.as_str(), bubble.detail.as_str(), bubble.seconds),
            ("Claude Code", "site · wants to run: npm test", 2)
        );
        assert_eq!(look.news.len(), 1);
        let choices = bubble.question.clone().unwrap().choices;
        let labels: Vec<_> = choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Allow", "Deny", "Open"]);
        assert!(watcher.press("agent:claude-1:1#allow", &dir, &mut pc, now).is_none());
        let record = watcher.press(&choices[0].id, &dir, &mut pc, now).unwrap();
        assert_eq!(record.outcome, Some(Outcome::Approved));
        let answer = std::fs::read_to_string(note::answer_path(&dir, "claude-1")).unwrap();
        assert_eq!(answer, format!("{since} allow"));
        assert!(watcher.look(&dir, &mut pc, since + 3000, now).bubbles.is_empty());
        // Asked again, then answered in the terminal: the log moves on, and the note goes.
        std::fs::remove_file(note::answer_path(&dir, "claude-1")).unwrap();
        note::write(&dir, "claude-1", &Note { since: since + 4000, listener: None, ..note }).unwrap();
        let look = watcher.look(&dir, &mut pc, since + 6000, now);
        let labels: Vec<_> = look.bubbles[0].question.as_ref().unwrap().choices.iter().map(|c| c.kind).collect();
        assert_eq!(labels, [ChoiceKind::Open]);
        std::fs::write(&log, "question\nanswer\n").unwrap();
        assert!(watcher.look(&dir, &mut pc, since + 7000, now).bubbles.is_empty());
        assert!(note::read_all(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t3_code_shows_until_opened() {
        let (dir, _) = folder("t3");
        let thread = |id: &str, waiting| Thread {
            id: id.into(),
            title: id.into(),
            provider: "claudeAgent".into(),
            since: 100,
            waiting,
        };
        let snapshot = t3::Snapshot {
            runs: vec![t3::Run {
                run: "1".into(),
                thread: thread("a", true),
                status: "running".into(),
                finished: None,
                asked: "10:00".into(),
            }],
            finished: vec![t3::Finished {
                thread: thread("b", false),
                at: 150,
                failed: false,
            }],
            asked: vec![("a".into(), Request::new(Kind::Command, "ls"))],
            environment: "env".into(),
        };
        let note = Note {
            agent: "claude".into(),
            since: 5,
            thread: Some("a".into()),
            listener: Some((6, 1)),
            ask: Some(Request::new(Kind::Command, "ls")),
            ..Default::default()
        };
        note::write(&dir, "claude-2", &note).unwrap();
        let mut pc = Fake {
            t3: Some(t3::Read::New(snapshot)),
            ..Default::default()
        };
        let (mut watcher, now) = (Watcher::default(), Instant::now());
        let look = watcher.look(&dir, &mut pc, 200_000, now);
        assert_eq!(states(&look), [("t3:a", State::Waiting), ("t3:b", State::Done)]);
        let choices = look.bubbles[0].question.clone().unwrap().choices;
        assert_eq!(choices[0].id, "agent:claude-2:5#allow");
        assert!(watcher.press(&choices[1].id, &dir, &mut pc, now).is_some());
        watcher.open("t3:b", &mut pc);
        assert_eq!(pc.opened, [Target::T3(Some("t3code://threads/env/b".into()))]);
        let look = watcher.look(&dir, &mut pc, 201_000, now);
        assert_eq!(states(&look), [("t3:a", State::Working)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_writes_while_it_waits() {
        let (dir, log) = folder("codex");
        let write = |text: &str| {
            let mut file = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
            file.write_all(text.as_bytes()).unwrap();
        };
        let size = || std::fs::metadata(&log).ok().map(|m| m.len());
        let mut memory = Memory::default();
        assert!(!memory.codex_moved(2000, size(), &log));
        write("{\"payload\":{\"type\":\"custom_tool_call_output\",\"output\":\"Script running with cell ID 1\"}}\n{\"payload\":{\"type\":\"function_call_out");
        assert!(!memory.codex_moved(33_000, size(), &log));
        write("put\",\"output\":\"done\"}}\n");
        assert!(memory.codex_moved(36_000, size(), &log));
        // A command of a few seconds does not count, even when another starts.
        let started = Instant::now();
        let after = |s| started + Duration::from_secs(s);
        assert!(!memory.resumed(&[7], started) && !memory.resumed(&[8], after(5)));
        assert!(memory.resumed(&[8], after(9)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
