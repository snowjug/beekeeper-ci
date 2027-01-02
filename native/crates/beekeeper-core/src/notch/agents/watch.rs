//! What the hooks (their notes, and their connections on the pipe) and T3 Code's database say, as bubbles, and what a
//! press on one does. A card that can be answered is made only of what came over the hook's connection. The system is
//! asked through `Machine`.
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
use crate::audit::{self, Outcome, Record};

/// The choice that goes to the agent's window.
const OPEN: &str = "open";
/// A command that runs at least this long means that the agent goes on; sounds and toasts are shorter.
const RESUMED: Duration = Duration::from_secs(4);
/// The log may still move on its own this long (ms), while the question is written to it.
const SETTLE: u64 = 1500;
/// T3 Code may say that it waits a few rounds later.
const GRACE: Duration = Duration::from_secs(5);
/// A hook writes its note and then connects: this long (ms) it may take.
const CONNECT: u64 = 3000;
/// Answered from here: until T3 Code notes it, it would still show as waiting.
const ANSWERED: Duration = Duration::from_millis(2500);
/// A conversation that just finished (seconds) may be the one looked at: T3 Code notes that a moment later.
const JUST: i64 = 3;
/// A reply this quick (seconds) while T3 Code is in front needs no drop-down.
const QUICK: i64 = 20;
/// How long the drop-downs of a question and of an end stay.
const NEWS_WAITING: f32 = 12.0;
const NEWS_ENDED: f32 = 7.0;

/// What of the agents shows (`settings["notch"]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// "Show what they ask": off, there is no card, and a hook that waits lets its agent ask in its own window.
    pub show_asks: bool,
    pub t3: bool,
    pub antigravity: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            show_asks: true,
            t3: true,
            antigravity: true,
        }
    }
}

impl Options {
    pub fn of(notch: &Value) -> Options {
        let on = |key: &str| notch[key].as_bool() != Some(false);
        Options {
            show_asks: on("agentsShowAsks"),
            t3: on("agentsT3"),
            antigravity: on("agentsAntigravity"),
        }
    }
}

/// An Antigravity CLI open in a terminal, and its console's title: it has no hooks, and says there that it waits.
#[derive(Debug, Clone)]
pub struct Agy {
    pub pid: u32,
    pub born: u64,
    pub title: String,
}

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

/// A hook that waits on the pipe, and what it asks there.
#[derive(Debug, Clone)]
pub struct Hook {
    /// Of this connection.
    pub id: u64,
    /// Of its note, which shows that the question is still open.
    pub stem: String,
    pub note: Note,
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
    /// The hooks that wait now, oldest first.
    fn hooks(&mut self) -> Vec<Hook>;
    /// Sends the choice to the hook of that connection; false when it is gone.
    fn answer(&mut self, hook: u64, choice: &str) -> bool;
    /// Lets a hook go without an answer, as its question is over.
    fn release(&mut self, hook: u64);
    /// Whether the person looks at T3 Code now.
    fn t3_in_front(&mut self) -> bool {
        false
    }
    /// T3 Code is no longer looked at: what was read of it is not kept.
    fn forget_t3(&mut self) {}
    /// The Antigravity CLIs open in terminals.
    fn antigravity(&mut self) -> Vec<Agy> {
        Vec::new()
    }
}

/// What a press on a button comes to.
pub enum Pressed {
    /// Done, or nothing to do: what to put on record.
    Done(Option<Record>),
    /// A yes is asked once more in a window of the system; then `Watcher::confirm`.
    Confirm(Confirm),
}

/// A yes that waits for the window of the system.
pub struct Confirm {
    /// The question for the window: all of what is allowed.
    pub text: String,
    /// What its yes button does.
    pub button: &'static str,
    /// The question it answers, by id.
    question: String,
    hook: u64,
    choice: String,
    what: String,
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
    hook: Option<u64>,
    new: bool,
    /// Not to be dropped down: its terminal is in front, or it had waited a minute when first seen.
    quiet: bool,
}

/// A question that a hook waits on, for a conversation of T3 Code.
struct Heard {
    thread: String,
    ask: Request,
    key: String,
    hook: u64,
}

struct Shown {
    bubble: Bubble,
    target: Target,
    /// What the card shows, and the connection that it answers.
    ask: Option<Request>,
    hook: Option<u64>,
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
    /// Questions answered from here whose note is still there.
    done: HashSet<String>,
    /// Finished conversations opened from here.
    opened: Vec<(String, i64)>,
    shown: Vec<Shown>,
    options: Options,
    /// The one that the shortcut went to last.
    gone: Option<String>,
    /// The Antigravity that waits, by process and when it started: since when (ms).
    waiting_agy: HashMap<(u32, u64), u64>,
}

impl Watcher {
    /// Drops every note: those left from before a watcher began, or once it ends, may be long answered.
    pub fn forget_all(notes: &Path) {
        for (stem, _) in note::read_all(notes) {
            let _ = std::fs::remove_file(note::path(notes, &stem));
        }
    }

    /// One round: what the hooks and T3 Code say now. About once a second while agents are on.
    pub fn look(
        &mut self,
        notes: &Path,
        machine: &mut dyn Machine,
        now_ms: u64,
        now: Instant,
    ) -> Look {
        let mut news = Vec::new();
        let ended = self.read_t3(machine, &mut news);
        self.answered
            .retain(|a| now.saturating_duration_since(a.2) < ANSWERED);
        let (waits, heard) = self.read_notes(notes, machine, now_ms, now);
        // Who has T3 Code in front sees its questions already.
        let t3_front = self
            .t3
            .as_ref()
            .is_some_and(|s| s.runs.iter().any(|run| run.thread.waiting))
            && machine.t3_in_front();
        let mut shown = Vec::new();
        self.t3_bubbles(&heard, &ended, t3_front, (now_ms / 1000) as i64, &mut shown);
        shown.extend(
            waits
                .into_iter()
                .filter_map(|wait| waiting(notes, wait, now_ms, self.options.show_asks, &mut news)),
        );
        self.antigravity(machine, now_ms, &mut news, &mut shown);
        shown.sort_by_key(|s| order(&s.bubble));
        let bubbles = shown.iter().map(|s| s.bubble.clone()).collect();
        self.shown = shown;
        Look { bubbles, news }
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The shortcut's, as LiquidNotch's: to an agent that waits, else to one that finished and was not opened, the next
    /// one at each press. False when there is none.
    pub fn go(&mut self, machine: &mut dyn Machine) -> bool {
        let of = |states: &[State]| -> Vec<String> {
            let shown = self.shown.iter();
            shown
                .filter(|s| states.contains(&s.bubble.state))
                .map(|s| s.bubble.id.clone())
                .collect()
        };
        let mut list = of(&[State::Waiting]);
        if list.is_empty() {
            list = of(&[State::Done, State::Failed]);
        }
        let last = self
            .gone
            .as_ref()
            .and_then(|last| list.iter().position(|id| id == last));
        let at = last.map_or(0, |at| (at + 1) % list.len());
        let Some(next) = list.get(at).cloned() else {
            return false;
        };
        self.open(&next, machine);
        self.gone = Some(next);
        true
    }

    /// The Antigravity CLIs whose title says that they wait.
    fn antigravity(
        &mut self,
        machine: &mut dyn Machine,
        now_ms: u64,
        news: &mut Vec<News>,
        shown: &mut Vec<Shown>,
    ) {
        let open = if self.options.antigravity {
            machine.antigravity()
        } else {
            Vec::new()
        };
        let mut waiting = HashMap::new();
        for agy in open {
            let Some(chat) = agy_waits(&agy.title) else {
                continue;
            };
            let known = self.waiting_agy.get(&(agy.pid, agy.born)).copied();
            let since = known.unwrap_or(now_ms);
            waiting.insert((agy.pid, agy.born), since);
            let id = format!("cli:agy-{}-{}:{since}", agy.pid, agy.born);
            let detail = if chat.is_empty() {
                "waiting for you".to_string()
            } else {
                format!("{chat} · waiting for you")
            };
            let title = if chat.is_empty() {
                "Antigravity".to_string()
            } else {
                format!("Antigravity · {chat}")
            };
            let front = machine.in_front(agy.pid);
            if known.is_none() && !front {
                news.push(News {
                    bubble: id.clone(),
                    title: title.clone(),
                    detail: "Waiting for your reply".to_string(),
                    logo: "antigravity",
                    state: State::Waiting,
                    seconds: NEWS_WAITING,
                });
            }
            let bubble = Bubble {
                id,
                name: "Antigravity".to_string(),
                logo: "antigravity",
                state: State::Waiting,
                title,
                detail,
                seconds: seconds((now_ms / 1000) as i64, (since / 1000) as i64),
                took: None,
                quiet: front,
                question: None,
            };
            // Its title says when it is answered.
            shown.push(Shown {
                bubble,
                target: Target::Terminal(agy.pid),
                ask: None,
                hook: None,
                forget: None,
                finished: None,
                asked: None,
            });
        }
        self.waiting_agy = waiting;
    }

    /// A click on a bubble or its drop-down: goes to the agent's window.
    pub fn open(&mut self, bubble: &str, machine: &mut dyn Machine) {
        let Some(shown) = self.shown.iter_mut().find(|s| s.bubble.id == bubble) else {
            // A finished chat's news can be clicked before its bubble shows.
            if let (Some(id), Some(snapshot)) = (bubble.strip_prefix("t3:"), &self.t3) {
                if let Some(done) = snapshot.finished.iter().find(|f| f.thread.id == id) {
                    self.opened.push((id.to_string(), done.at));
                }
                machine.open(&Target::T3(t3::link(&snapshot.environment, id)));
            }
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

    /// A button of a card was pressed. A no goes to the hook at once; a yes is confirmed first.
    pub fn press(&mut self, button: &str, machine: &mut dyn Machine, now: Instant) -> Pressed {
        let nothing = Pressed::Done(None);
        let Some((id, choice)) = button.strip_prefix(CHOICE).and_then(|b| b.rsplit_once('#'))
        else {
            return nothing;
        };
        // Only a choice that is on a card now.
        let Some(shown) = self.shown.iter().find(|s| {
            let question = s.bubble.question.as_ref();
            question.is_some_and(|q| q.choices.iter().any(|c| c.id == button))
        }) else {
            return nothing;
        };
        if choice == OPEN {
            let bubble = shown.bubble.id.clone();
            self.open(&bubble, machine);
            return nothing;
        }
        let (Some(question), Some(hook), Some(ask)) =
            (&shown.bubble.question, shown.hook, &shown.ask)
        else {
            return nothing;
        };
        let what = format!("{}: {}", question.title, ask.short());
        if choice == request::DENY {
            if !machine.answer(hook, request::DENY) {
                return nothing;
            }
            self.finish(id, now);
            return Pressed::Done(Some(audit::agent_answer(&what, Outcome::Declined)));
        }
        let label = question
            .choices
            .iter()
            .find(|c| c.id == button)
            .map_or("", |c| c.label.as_str());
        let (last, button) = if ask.kind == Kind::Question {
            (format!("Answer \"{label}\"?"), "Answer")
        } else {
            ("Allow this?".to_string(), "Allow")
        };
        let place = if question.detail.is_empty() {
            String::new()
        } else {
            format!(" in {}", question.detail)
        };
        let text = format!("{}{place}:\n\n{}\n\n{last}", question.title, ask.text);
        Pressed::Confirm(Confirm {
            text,
            button,
            question: id.to_string(),
            hook,
            choice: choice.to_string(),
            what,
        })
    }

    /// The window of the system answered. A yes goes to the hook only once it is on record; says whether it went.
    pub fn confirm(
        &mut self,
        confirm: Confirm,
        yes: bool,
        machine: &mut dyn Machine,
        now: Instant,
        record: &mut dyn FnMut(Record) -> bool,
    ) -> bool {
        if !yes {
            record(audit::agent_answer(&confirm.what, Outcome::Cancelled));
            return false;
        }
        if !record(audit::agent_answer(&confirm.what, Outcome::Approved)) {
            return false;
        }
        if !machine.answer(confirm.hook, &confirm.choice) {
            record(audit::agent_answer(&confirm.what, Outcome::Expired));
            return false;
        }
        self.finish(&confirm.question, now);
        true
    }

    /// The question is answered: its card goes at once.
    fn finish(&mut self, question: &str, now: Instant) {
        self.done.insert(question.to_string());
        let shown = self
            .shown
            .iter_mut()
            .find(|s| s.bubble.question.as_ref().is_some_and(|q| q.id == question));
        if let Some(shown) = shown {
            shown.bubble.question = None;
            shown.hook = None;
            if let Some((thread, asked)) = shown.asked.take() {
                self.answered.push((thread, asked, now));
            }
        }
    }

    /// What T3 Code says now, and what is news; the chats that ended this round.
    fn read_t3(&mut self, machine: &mut dyn Machine, news: &mut Vec<News>) -> Vec<String> {
        let mut ended = Vec::new();
        let read = if self.options.t3 {
            machine.t3()
        } else {
            machine.forget_t3();
            t3::Read::Closed
        };
        match read {
            t3::Read::Closed => {
                self.t3 = None;
                self.before = None;
            }
            t3::Read::Same => {}
            t3::Read::New(snapshot) => {
                if let Some(before) = &self.before {
                    let mut changes = t3::changes(before, &snapshot.runs);
                    ended = changes
                        .iter()
                        .filter_map(|change| match change {
                            Change::Done(thread, _) | Change::Failed(thread) => {
                                Some(thread.id.clone())
                            }
                            Change::Waiting(_) => None,
                        })
                        .collect();
                    let quick =
                        |change: &Change| matches!(change, Change::Done(_, took) if *took < QUICK);
                    if changes.iter().any(quick) && machine.t3_in_front() {
                        changes.retain(|change| !quick(change));
                    }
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
        ended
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
        // A hook writes its note before it connects, so the notes read after this hold those of every hook.
        let mut hooks: HashMap<String, (u64, Note)> = HashMap::new();
        for hook in machine.hooks() {
            // With the asks hidden, each agent asks in its own window.
            if !self.options.show_asks {
                machine.release(hook.id);
                continue;
            }
            // The same hook set twice asks twice: the newest is answered.
            if let Some((older, _)) = hooks.insert(hook.stem, (hook.id, hook.note)) {
                machine.release(older);
            }
        }
        let (mut waits, mut heard) = (Vec::new(), Vec::new());
        let (mut kept, mut answered) = (HashSet::new(), HashSet::new());
        for (stem, note) in note::read_all(dir) {
            // What came over the connection is believed over the note, which anyone can write.
            let (note, hook) = match hooks.remove(&stem) {
                Some((id, asked)) => (asked, Some(id)),
                None => (note, None),
            };
            let key = format!("{stem}:{}", note.since);
            if self.done.contains(&key) {
                // Answered from here: its hook takes the note away.
                if let Some(hook) = hook {
                    machine.release(hook);
                }
                answered.insert(key);
                continue;
            }
            let age = now_ms.saturating_sub(note.since);
            if let Some(thread) = &note.thread {
                // T3 Code says that it waits; only its hook can answer it from here.
                let memory = self.memory.entry(key.clone()).or_default();
                let seen = memory.t3_seen.get_or_insert(now);
                if t3_waiting.contains(thread) {
                    *seen = now;
                }
                let gone = now.saturating_duration_since(*seen) >= GRACE;
                if gone || (hook.is_none() && age > CONNECT) {
                    if let Some(hook) = hook {
                        machine.release(hook);
                    }
                    let _ = std::fs::remove_file(note::path(dir, &stem));
                    continue;
                }
                if let (Some(hook), Some(ask)) = (hook, &note.ask) {
                    heard.push(Heard {
                        thread: thread.clone(),
                        ask: ask.clone(),
                        key: key.clone(),
                        hook,
                    });
                }
                kept.insert(key);
                continue;
            }
            let first = !self.memory.contains_key(&key);
            let memory = self.memory.entry(key.clone()).or_default();
            if over(machine, &note, hook.is_some(), memory, now_ms, now) {
                if let Some(hook) = hook {
                    machine.release(hook);
                }
                // It may have left a new one meanwhile.
                let now_there = note::read(&note::path(dir, &stem));
                if now_there.is_some_and(|n| n.since == note.since) {
                    let _ = std::fs::remove_file(note::path(dir, &stem));
                }
                continue;
            }
            // Who has that terminal in front sees it already.
            let front = machine.in_front(note.pid);
            let new = first && age < 60_000 && !front;
            kept.insert(key.clone());
            waits.push(Wait {
                key,
                stem,
                note,
                hook,
                new,
                quiet: front || (first && age >= 60_000),
            });
        }
        // A hook whose note is gone: its question is over.
        for (id, _) in hooks.into_values() {
            machine.release(id);
        }
        self.memory.retain(|key, _| kept.contains(key));
        self.done.retain(|key| answered.contains(key));
        (waits, heard)
    }

    /// T3 Code's conversations: working or waiting, then those finished and not opened since. One that `ended` just now
    /// waits a round: the glass would drop its own news for it, next to the app's.
    fn t3_bubbles(
        &self,
        heard: &[Heard],
        ended: &[String],
        front: bool,
        now: i64,
        shown: &mut Vec<Shown>,
    ) {
        let Some(snapshot) = &self.t3 else {
            return;
        };
        let mut seen = HashSet::new();
        for run in snapshot.runs.iter().filter(|r| r.finished.is_none()) {
            let thread = &run.thread;
            if !seen.insert(thread.id.as_str()) {
                continue;
            }
            // Answered here, and T3 Code may not have noted it yet; another request of the chat still shows.
            let answered = self
                .answered
                .iter()
                .any(|a| a.0 == thread.id && a.1 == run.asked)
                && !heard.iter().any(|h| h.thread == thread.id);
            let waiting = thread.waiting && !answered;
            let (called, logo) = t3::provider(&thread.provider);
            let id = format!("t3:{}", thread.id);
            let found = waiting
                .then(|| choose(&thread.id, &snapshot.asked, heard))
                .flatten()
                .filter(|_| self.options.show_asks);
            let detail = match &found {
                Some((ask, _)) => format!("{} · {}: {}", thread.title, ask.verb(), ask.short()),
                None if waiting => format!("{} · waiting for you", thread.title),
                None => thread.title.clone(),
            };
            let question = found.map(|(ask, hooked)| {
                let (key, listening) =
                    hooked.map_or((id.as_str(), false), |h| (h.key.as_str(), true));
                card(key, &called, &thread.title, ask, listening)
            });
            let bubble = Bubble {
                id,
                name: called,
                logo,
                state: if waiting {
                    State::Waiting
                } else {
                    State::Working
                },
                title: thread.title.clone(),
                detail,
                seconds: seconds(now, thread.since),
                took: None,
                quiet: waiting && front,
                question,
            };
            shown.push(Shown {
                bubble,
                target: Target::T3(t3::link(&snapshot.environment, &thread.id)),
                ask: found.map(|(ask, _)| ask.clone()),
                hook: found.and_then(|(_, h)| h.map(|h| h.hook)),
                forget: None,
                finished: None,
                asked: waiting.then(|| (thread.id.clone(), run.asked.clone())),
            });
        }
        for done in &snapshot.finished {
            let id = done.thread.id.as_str();
            let opened = self.opened.iter().any(|o| o.0 == id && o.1 >= done.at);
            if now - done.at < JUST || seen.contains(id) || opened || ended.iter().any(|e| e == id)
            {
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
                title: done.thread.title.clone(),
                detail: format!("{} · {how}", done.thread.title),
                seconds: seconds(now, done.at),
                took: u32::try_from(done.at - done.thread.since).ok(),
                quiet: false,
                question: None,
            };
            shown.push(Shown {
                bubble,
                target: Target::T3(t3::link(&snapshot.environment, id)),
                ask: None,
                hook: None,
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

/// The conversation of an Antigravity whose console says that it waits: "⚑ 2 need you · Antigravity CLI · chat".
fn agy_waits(title: &str) -> Option<String> {
    let mut parts = title.strip_prefix('⚑')?.splitn(3, " · ");
    let count = parts.next()?.trim();
    if !count.ends_with("need you") && !count.ends_with("needs you") {
        return None;
    }
    Some(parts.nth(1).map_or("", str::trim).to_string())
}

/// The bubble of an agent that waits in a terminal (or in the Codex app).
fn waiting(
    dir: &Path,
    wait: Wait,
    now_ms: u64,
    show_asks: bool,
    news: &mut Vec<News>,
) -> Option<Shown> {
    let Wait {
        key,
        stem,
        note,
        hook,
        new,
        quiet,
    } = wait;
    let tool = Tool::named(&note.agent)?;
    let name = tool.name().to_string();
    let place = folder_name(&note.folder).to_string();
    // Hidden, what it asks is not shown, not even the command.
    let ask = note.ask.filter(|_| show_asks);
    let said = ask.as_ref().map_or_else(
        || "waiting for you".to_string(),
        |a| format!("{}: {}", a.verb(), a.short()),
    );
    let (detail, title) = if place.is_empty() {
        (said, name.clone())
    } else {
        (format!("{place} · {said}"), format!("{name} · {place}"))
    };
    let question = ask
        .as_ref()
        .map(|ask| card(&key, &name, &place, ask, hook.is_some()));
    let id = format!("cli:{key}");
    if new {
        news.push(News {
            bubble: id.clone(),
            title: title.clone(),
            detail: "Waiting for your reply".to_string(),
            logo: tool.key(),
            state: State::Waiting,
            seconds: NEWS_WAITING,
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
        title,
        detail,
        seconds: seconds((now_ms / 1000) as i64, (note.since / 1000) as i64),
        took: None,
        quiet,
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
        ask,
        hook,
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

/// What a waiting conversation asks: the one that T3 Code shows, answered by the hook that waits for it, if any.
fn choose<'a>(
    thread: &str,
    theirs: &'a [(String, Request)],
    heard: &'a [Heard],
) -> Option<(&'a Request, Option<&'a Heard>)> {
    let shown = theirs.iter().find(|a| a.0 == thread).map(|a| &a.1);
    let mine = || heard.iter().filter(move |h| h.thread == thread);
    mine()
        .find(|h| shown.is_some_and(|s| h.ask.same(s)))
        .or_else(|| mine().next())
        .map(|h| (&h.ask, Some(h)))
        .or_else(|| shown.map(|s| (s, None)))
}

/// The card of a request: only a hook that waits can be answered, and a yes is only for what the card shows in full.
fn card(id: &str, agent: &str, place: &str, ask: &Request, listening: bool) -> Question {
    let (body, fits) = ask.card();
    let whole = ask.intact && fits;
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
        kind: ask.kind,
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
        Change::Waiting(t) => (t, State::Waiting, "Waiting for your reply".to_string()),
    };
    News {
        bubble: format!("t3:{}", thread.id),
        logo: t3::provider(&thread.provider).1,
        title: thread.title,
        detail,
        seconds: if state == State::Waiting {
            NEWS_WAITING
        } else {
            NEWS_ENDED
        },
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
    listening: bool,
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
        // While its hook waits, Codex stands still.
        if listening {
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

    #[derive(Default)]
    struct Fake {
        t3: Option<t3::Read>,
        opened: Vec<Target>,
        hooks: Vec<Hook>,
        sent: Vec<(u64, String)>,
        released: Vec<u64>,
        t3_front: bool,
        /// The agents' terminals are in front.
        front: bool,
        agy: Vec<Agy>,
    }

    impl Machine for Fake {
        fn alive(&self, _: u32, born: u64) -> bool {
            born != 0
        }

        fn t3_in_front(&mut self) -> bool {
            self.t3_front
        }

        fn antigravity(&mut self) -> Vec<Agy> {
            self.agy.clone()
        }

        fn started_by(&mut self, _: u32, _: u64) -> Vec<u32> {
            Vec::new()
        }

        fn in_front(&mut self, _: u32) -> bool {
            self.front
        }

        fn t3(&mut self) -> t3::Read {
            self.t3.take().unwrap_or(t3::Read::Same)
        }

        fn open(&mut self, target: &Target) {
            self.opened.push(target.clone());
        }

        fn hooks(&mut self) -> Vec<Hook> {
            self.hooks.clone()
        }

        fn answer(&mut self, hook: u64, choice: &str) -> bool {
            let there = self.hooks.iter().any(|h| h.id == hook);
            if there {
                self.hooks.retain(|h| h.id != hook);
                self.sent.push((hook, choice.to_string()));
            }
            there
        }

        fn release(&mut self, hook: u64) {
            self.hooks.retain(|h| h.id != hook);
            self.released.push(hook);
        }
    }

    /// A folder of notes with a log of the agent.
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

    fn command(line: &str) -> Request {
        Request::new(Kind::Command, &format!("Bash\ncommand: {line}"))
    }

    fn waits(log: &str, since: u64, line: &str) -> Note {
        Note {
            agent: "claude".into(),
            folder: r"C:\work\site".into(),
            log: Some(log.to_string()),
            pid: 5,
            born: 1,
            since,
            ask: Some(command(line)),
            ..Default::default()
        }
    }

    fn pressed(watcher: &mut Watcher, pc: &mut Fake, button: &str) -> Confirm {
        match watcher.press(button, pc, Instant::now()) {
            Pressed::Confirm(confirm) => confirm,
            Pressed::Done(_) => panic!("{button} is not confirmed"),
        }
    }

    #[test]
    fn a_yes_is_for_what_the_hook_said_and_only_once_confirmed_and_on_record() {
        let (dir, log) = folder("answer");
        let since = 10_000;
        // Anyone can write the note: what the card shows comes from the connection.
        note::write(&dir, "claude-1", &waits(&log, since, "ls")).unwrap();
        let mut pc = Fake {
            hooks: vec![Hook {
                id: 7,
                stem: "claude-1".into(),
                note: waits(&log, since, "rm -rf build"),
            }],
            ..Default::default()
        };
        let (mut watcher, now) = (Watcher::default(), Instant::now());
        let look = watcher.look(&dir, &mut pc, since + 2000, now);
        let bubble = &look.bubbles[0];
        assert_eq!(bubble.detail, "site · wants to run: rm -rf build");
        assert_eq!(look.news.len(), 1);
        let choices = bubble.question.clone().unwrap().choices;
        let labels: Vec<_> = choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Allow", "Deny", "Open"]);
        assert!(matches!(
            watcher.press("agent:claude-1:1#allow", &mut pc, now),
            Pressed::Done(None)
        ));
        let confirm = pressed(&mut watcher, &mut pc, &choices[0].id);
        assert!(confirm.text.contains("command: rm -rf build") && confirm.button == "Allow");
        let mut outcomes = Vec::new();
        let mut record = |r: Record| {
            outcomes.push(r.outcome);
            true
        };
        assert!(!watcher.confirm(confirm, false, &mut pc, now, &mut record));
        // Not on record, not allowed.
        let confirm = pressed(&mut watcher, &mut pc, &choices[0].id);
        assert!(!watcher.confirm(confirm, true, &mut pc, now, &mut |_| false));
        assert!(pc.sent.is_empty());
        let confirm = pressed(&mut watcher, &mut pc, &choices[0].id);
        assert!(watcher.confirm(confirm, true, &mut pc, now, &mut record));
        assert_eq!(pc.sent, [(7, "allow".to_string())]);
        assert_eq!(
            outcomes,
            [Some(Outcome::Cancelled), Some(Outcome::Approved)]
        );
        // Until its hook takes the note away, it does not show again.
        assert!(
            watcher
                .look(&dir, &mut pc, since + 3000, now)
                .bubbles
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_its_hook_a_wait_is_only_shown_and_ends_with_the_log() {
        let (dir, log) = folder("view");
        note::write(&dir, "claude-1", &waits(&log, 10_000, "ls")).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        let look = watcher.look(&dir, &mut pc, 12_000, now);
        let question = look.bubbles[0].question.as_ref().unwrap();
        let kinds: Vec<_> = question.choices.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [ChoiceKind::Open]);
        std::fs::write(&log, "question\nanswer\n").unwrap();
        assert!(watcher.look(&dir, &mut pc, 13_000, now).bubbles.is_empty());
        assert!(note::read_all(&dir).is_empty());
        // A hook whose note is gone is let go.
        pc.hooks.push(Hook {
            id: 9,
            stem: "claude-2".into(),
            note: waits(&log, 13_000, "ls"),
        });
        watcher.look(&dir, &mut pc, 14_000, now);
        assert_eq!(pc.released, [9]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_wait_under_a_minute_old_and_not_in_front_is_announced() {
        let (dir, log) = folder("announce");
        note::write(&dir, "claude-1", &waits(&log, 10_000, "ls")).unwrap();
        for (front, now_ms, announced) in [
            (false, 69_000, true),
            (true, 11_000, false),
            (false, 70_000, false),
        ] {
            let mut pc = Fake {
                front,
                ..Default::default()
            };
            let look = Watcher::default().look(&dir, &mut pc, now_ms, Instant::now());
            assert_eq!(
                (look.news.len(), look.bubbles[0].quiet),
                (usize::from(announced), !announced),
                "front {front}, at {now_ms}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t3_code_shows_until_opened_and_is_answered_by_its_hook() {
        let (dir, log) = folder("t3");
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
            thread: Some("a".into()),
            ..waits(&log, 199_000, "ls")
        };
        note::write(&dir, "claude-2", &note).unwrap();
        let mut pc = Fake {
            t3: Some(t3::Read::New(snapshot)),
            hooks: vec![Hook {
                id: 3,
                stem: "claude-2".into(),
                note,
            }],
            ..Default::default()
        };
        let (mut watcher, now) = (Watcher::default(), Instant::now());
        let look = watcher.look(&dir, &mut pc, 200_000, now);
        assert_eq!(
            states(&look),
            [("t3:a", State::Waiting), ("t3:b", State::Done)]
        );
        let choices = look.bubbles[0].question.clone().unwrap().choices;
        assert_eq!(choices[1].id, "agent:claude-2:199000#deny");
        let denied = watcher.press(&choices[1].id, &mut pc, now);
        assert!(matches!(denied, Pressed::Done(Some(r)) if r.outcome == Some(Outcome::Declined)));
        assert_eq!(pc.sent, [(3, "deny".to_string())]);
        watcher.open("t3:b", &mut pc);
        assert_eq!(
            pc.opened,
            [Target::T3(Some("t3code://threads/env/b".into()))]
        );
        let look = watcher.look(&dir, &mut pc, 201_000, now);
        assert_eq!(states(&look), [("t3:a", State::Working)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_quick_reply_in_front_needs_no_drop_down() {
        let (dir, _) = folder("quick");
        let thread = |id: &str| Thread {
            id: id.into(),
            title: id.into(),
            provider: "codex".into(),
            since: 100,
            waiting: false,
        };
        let run = |id: &str, finished| t3::Run {
            run: id.into(),
            thread: thread(id),
            status: "completed".into(),
            finished,
            asked: String::new(),
        };
        let snapshot = |runs| {
            Some(t3::Read::New(t3::Snapshot {
                runs,
                finished: Vec::new(),
                asked: Vec::new(),
                environment: "env".into(),
            }))
        };
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        pc.t3_front = true;
        pc.t3 = snapshot(vec![run("a", None), run("b", None)]);
        watcher.look(&dir, &mut pc, 105_000, now);
        pc.t3 = snapshot(vec![run("a", Some(110)), run("b", Some(150))]);
        let look = watcher.look(&dir, &mut pc, 151_000, now);
        assert_eq!(look.news.len(), 1);
        assert_eq!(
            (look.news[0].title.as_str(), look.news[0].seconds),
            ("b", 7.0)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_asks_leave_the_question_to_the_agent() {
        let (dir, log) = folder("hidden");
        let note = waits(&log, 1000, "rm -rf build");
        note::write(&dir, "claude-1", &note).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        pc.hooks = vec![Hook {
            id: 4,
            stem: "claude-1".into(),
            note,
        }];
        watcher.set_options(Options {
            show_asks: false,
            ..Options::default()
        });
        let look = watcher.look(&dir, &mut pc, 2000, now);
        assert_eq!(pc.released, [4]);
        assert!(look.bubbles[0].question.is_none());
        assert_eq!(look.bubbles[0].detail, "site · waiting for you");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shortcut_goes_to_one_that_waits_and_then_the_next() {
        let (dir, log) = folder("go");
        note::write(&dir, "claude-1", &waits(&log, 1000, "ls")).unwrap();
        let second = Note {
            pid: 6,
            ..waits(&log, 2000, "ls")
        };
        note::write(&dir, "claude-2", &second).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        assert!(!watcher.go(&mut pc));
        watcher.look(&dir, &mut pc, 3000, now);
        assert!(watcher.go(&mut pc) && watcher.go(&mut pc) && watcher.go(&mut pc));
        assert_eq!(
            pc.opened,
            [
                Target::Terminal(5),
                Target::Terminal(6),
                Target::Terminal(5)
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn antigravity_says_in_its_title_that_it_waits() {
        let (dir, _) = folder("agy");
        let agy = |title: &str| Agy {
            pid: 7,
            born: 1,
            title: title.into(),
        };
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        pc.agy = vec![agy("⚑ 1 needs you · Antigravity CLI · the menu · fix")];
        let look = watcher.look(&dir, &mut pc, 5000, now);
        assert_eq!(states(&look), [("cli:agy-7-1:5000", State::Waiting)]);
        assert_eq!(look.news[0].title, "Antigravity · the menu · fix");
        assert!(watcher.look(&dir, &mut pc, 6000, now).news.is_empty());
        pc.agy = vec![agy("⚑ other · Antigravity CLI · x")];
        assert!(watcher.look(&dir, &mut pc, 7000, now).bubbles.is_empty());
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
        write(
            "{\"payload\":{\"type\":\"custom_tool_call_output\",\"output\":\"Script running with cell ID 1\"}}\n{\"payload\":{\"type\":\"function_call_out",
        );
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

    fn t3_thread(id: &str, waiting: bool) -> Thread {
        Thread {
            id: id.into(),
            title: format!("Fix {id}"),
            provider: "codex".into(),
            since: 100,
            waiting,
        }
    }

    fn t3_snapshot(
        runs: Vec<(&str, bool, Option<i64>)>,
        finished: Vec<(&str, i64)>,
    ) -> Option<t3::Read> {
        Some(t3::Read::New(t3::Snapshot {
            runs: runs
                .into_iter()
                .map(|(id, waiting, at)| t3::Run {
                    run: id.into(),
                    thread: t3_thread(id, waiting),
                    status: if at.is_some() { "completed" } else { "running" }.into(),
                    finished: at,
                    asked: if waiting {
                        "10:00".into()
                    } else {
                        String::new()
                    },
                })
                .collect(),
            finished: finished
                .into_iter()
                .map(|(id, at)| t3::Finished {
                    thread: t3_thread(id, false),
                    at,
                    failed: false,
                })
                .collect(),
            asked: vec![("w".into(), Request::new(Kind::Command, "ls"))],
            environment: "env".into(),
        }))
    }

    #[test]
    fn a_finished_chat_is_news_at_once_and_a_bubble_three_seconds_later() {
        let (dir, _) = folder("ended");
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        pc.t3 = t3_snapshot(vec![("a", false, None)], vec![]);
        watcher.look(&dir, &mut pc, 150_000, now);
        pc.t3 = t3_snapshot(vec![("a", false, Some(151))], vec![("a", 151)]);
        let look = watcher.look(&dir, &mut pc, 152_000, now);
        assert_eq!(look.news[0].detail, "Finished · 51 s");
        assert!(look.bubbles.is_empty());
        let look = watcher.look(&dir, &mut pc, 155_000, now);
        assert_eq!(states(&look), [("t3:a", State::Done)]);
        assert_eq!(look.bubbles[0].title, "Fix a");
        // With none waiting, the shortcut goes to it, and opened it is gone.
        assert!(watcher.go(&mut pc));
        assert!(watcher.look(&dir, &mut pc, 156_000, now).bubbles.is_empty());
        // A click on the drop-down opens it before its bubble shows.
        pc.t3 = t3_snapshot(vec![("b", false, None)], vec![]);
        watcher.look(&dir, &mut pc, 200_000, now);
        pc.t3 = t3_snapshot(vec![("b", false, Some(240))], vec![("b", 240)]);
        // Seen late, as after a window that was up: the bubble still waits a round.
        assert!(watcher.look(&dir, &mut pc, 260_000, now).bubbles.is_empty());
        watcher.open("t3:b", &mut pc);
        assert_eq!(
            pc.opened.last(),
            Some(&Target::T3(Some("t3code://threads/env/b".into())))
        );
        assert!(watcher.look(&dir, &mut pc, 261_000, now).bubbles.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn waiting_first_then_working_then_the_newest_finished() {
        let (dir, log) = folder("order");
        note::write(&dir, "claude-1", &waits(&log, 90_000, "ls")).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        pc.t3 = t3_snapshot(
            vec![("x", false, None), ("w", true, None)],
            vec![("old", 150), ("new", 170)],
        );
        let look = watcher.look(&dir, &mut pc, 200_000, now);
        let ids: Vec<_> = look.bubbles.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            ["cli:claude-1:90000", "t3:w", "t3:x", "t3:new", "t3:old"]
        );
        let titles: Vec<_> = look.bubbles.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Claude Code · site", "Fix w", "Fix x", "Fix new", "Fix old"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_request_of_the_chat_stays_after_an_answer() {
        let (dir, log) = folder("two");
        let mut pc = Fake::default();
        for (stem, since, line) in [("claude-1", 1000, "ls"), ("claude-2", 1001, "pwd")] {
            let note = Note {
                thread: Some("w".into()),
                ..waits(&log, since, line)
            };
            note::write(&dir, stem, &note).unwrap();
            pc.hooks.push(Hook {
                id: since,
                stem: stem.into(),
                note,
            });
        }
        pc.t3 = t3_snapshot(vec![("w", true, None)], vec![]);
        let (mut watcher, now) = (Watcher::default(), Instant::now());
        for (line, later) in [("command: ls", 2000), ("command: pwd", 2100)] {
            let look = watcher.look(&dir, &mut pc, later, now);
            let question = look.bubbles[0].question.clone().unwrap();
            assert!(question.body.contains(line), "{}", question.body);
            let deny = &question.choices[1];
            assert_eq!(deny.kind, ChoiceKind::Deny);
            watcher.press(&deny.id, &mut pc, now);
        }
        let answers: Vec<_> = pc.sent.iter().map(|s| s.0).collect();
        assert_eq!(answers, [1000, 1001]);
        // Answered: it shows at work until T3 Code notes it, or else it waits again after 2.5 s.
        let look = watcher.look(&dir, &mut pc, 2200, now);
        assert_eq!(states(&look), [("t3:w", State::Working)]);
        let look = watcher.look(&dir, &mut pc, 2300, now + Duration::from_secs(3));
        assert_eq!(states(&look), [("t3:w", State::Waiting)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_click_ends_a_wait_only_when_its_log_cannot_tell() {
        let (dir, log) = folder("click");
        note::write(&dir, "claude-1", &waits(&log, 1000, "ls")).unwrap();
        let without = Note {
            log: None,
            pid: 6,
            ..waits(&log, 2000, "ls")
        };
        note::write(&dir, "claude-2", &without).unwrap();
        let (mut watcher, mut pc, now) = (Watcher::default(), Fake::default(), Instant::now());
        watcher.look(&dir, &mut pc, 3000, now);
        watcher.open("cli:claude-1:1000", &mut pc);
        watcher.open("cli:claude-2:2000", &mut pc);
        assert_eq!(pc.opened, [Target::Terminal(5), Target::Terminal(6)]);
        let left: Vec<_> = note::read_all(&dir).into_iter().map(|n| n.0).collect();
        assert_eq!(left, ["claude-1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
