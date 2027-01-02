//! What a request comes to: the cards the bar shows and the words it says, as the app's commands answer
//! (`src/main/commands`, `assistantService.submit`). The operating system is behind `Platform`.

mod answers;
mod arrange;
mod briefing;
mod calc;
mod clipboard;
mod close;
mod confirm;
mod control;
mod define;
mod duplicates;
mod files;
mod focus;
mod history;
mod info;
mod live_call;
mod model;
mod notch;
mod notch_clipboard;
mod notes;
mod open;
mod organize;
mod panel;
mod paste;
mod platform;
mod prepare;
mod recording;
mod routines;
mod scheduled;
mod screenshot;
mod search;
mod steps;
mod stops;
mod store;
mod summaries;
mod system;
mod timers;
mod weather;
mod web;
mod workflow;
mod workspaces;
mod writing;

use confirm::Done;
pub use confirm::{Confirmations, Pending, confirm, counted_down};
pub use files::{files_allowed, tool_allowed};
pub use history::{HistoryBook, Row, summarize};
pub use live_call::live_call;
pub use notes::{Note, NoteBook};
pub use paste::Pasting;
pub use platform::{
    Battery, Browser, Drive, ErrorKind, FetchError, FileId, MediaAction, MediaOutcome, MoveError,
    NotchItem, Picture, Platform, PowerAction, SettingsPage, SystemError, SystemInfo, Volume,
};
pub use prepare::{prepare, to_prepare};
pub use recording::{Saved, save_recording};
pub use steps::commands_in_turn;
pub use stops::{Stops, Ticket, Words};
pub use timers::{Fired, TimerBook, TimerKind, TimerRecord};
pub use weather::WeatherCache;
pub(crate) use weather::{place_fits, split_place};
pub(crate) use web::encode_component;
pub use workflow::Verdict;
pub use workspaces::{NotKept, WorkspaceBook};
pub use writing::Writing;

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value, json};

use crate::clipboard::Clipboard;
use crate::commands::{self, Context, Intent, Turn, Zone};
use crate::context::{self, Recent};
use crate::cover;
use crate::file_changes::journal::ChangeJournal;
use crate::focus::Focus;
use crate::llm;
use crate::memory::{self, Memory};
use crate::routines::Routines;
use crate::text::js_trim;

/// The app's `CommandResult`, as far as the bar reads it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Outcome {
    pub cards: Vec<Value>,
    pub speech: Option<String>,
    pub auto_close_ms: Option<u32>,
    pub pin: bool,
    pub close_now: bool,
    /// With `close_now`: the bar only gets out of the way of what was opened, and a conversation that stays goes on.
    pub aside: bool,
    /// Remembered with the turn for a follow-up ("what about tomorrow?").
    pub context: Option<Value>,
    /// Worked out from text that keeps to this PC (off the screen, or an earlier answer that does): it goes to no model
    /// off it.
    pub keeps_here: bool,
}

/// Whether a step may open, bring forward or close this. A model's step may act only on what Guardian judged it by,
/// which its "vetted" slot names; the user's own words on anything.
pub(super) fn vetted(slots: &Value, target: &str) -> bool {
    slots
        .get("vetted")
        .and_then(Value::as_array)
        .is_none_or(|allowed| allowed.iter().any(|one| one == target))
}

impl Outcome {
    /// `SubmitResult`, for `assistant:submit`.
    pub fn into_submit_result(self, turn_id: &str) -> Value {
        let mut result = Map::new();
        result.insert("turnId".into(), json!(turn_id));
        result.insert("cards".into(), Value::Array(self.cards));
        if let Some(speech) = self.speech {
            result.insert("speech".into(), json!(speech));
        }
        result.insert("locale".into(), json!("en"));
        if let Some(ms) = self.auto_close_ms {
            result.insert("autoCloseMs".into(), json!(ms));
        }
        if self.pin {
            result.insert("pin".into(), json!(true));
        }
        if self.close_now {
            result.insert("closeNow".into(), json!(true));
            if self.aside {
                result.insert("aside".into(), json!(true));
            }
        }
        Value::Object(result)
    }
}

/// What answering needs besides the request.
pub struct Run<'a> {
    pub context: &'a Context<'a>,
    /// The PC's time zone, e.g. "Asia/Kolkata".
    pub zone_name: &'a str,
    /// Whether Guardian's read-only mode is on: asked again right before a change, since it may be switched on while the
    /// request waits.
    pub read_only: &'a dyn Fn() -> bool,
    /// The questions stay on this PC (`llm::stays_here`): no words go to a search engine unless a search is asked for.
    pub local_only: bool,
    /// They stay because the app's own model is chosen, with "Keep questions on this PC" off.
    pub model_here: bool,
    /// Guardian's settings while "Black out sensitive programs" is on: what it covers is painted black in the pictures of
    /// the screen.
    pub cover_captures: Option<&'a Value>,
    pub platform: &'a dyn Platform,
    /// Ids of cards, timers and notes. Timers and notes are saved, so theirs must not repeat after a restart.
    pub new_id: &'a dyn Fn() -> String,
    /// The general settings: units and the place of the weather.
    pub general: &'a Value,
    /// Settings > Notch: the pill's picks and the AI agent pinned there.
    pub notch: &'a Value,
    pub weather: &'a Mutex<WeatherCache>,
    pub timers: &'a Mutex<TimerBook>,
    pub notes: &'a Mutex<NoteBook>,
    /// Questions that wait for a yes.
    pub confirms: &'a Mutex<Confirmations>,
    /// Ended by Esc, "stop" or a newer request.
    pub ticket: &'a Ticket,
    /// The text of the last answer that had one, which "repeat that" and "copy that" mean.
    pub last_answer: Option<String>,
    pub recent: &'a Mutex<Recent>,
    /// How often the conversation had been forgotten when this request began: nothing of it is kept once it is again.
    pub conversation: u64,
    pub memory: &'a Mutex<Memory>,
    /// Settings > Memory.
    pub memory_on: bool,
    /// Settings > Tools: arranging windows.
    pub arrange_on: bool,
    /// Settings > Tools, as it is.
    pub tools: &'a Value,
    /// Focus mode, while it is on.
    pub focus: &'a Mutex<Focus>,
    /// The meeting under way.
    pub routines: &'a Mutex<Routines>,
    /// Settings > Tools: looking for files and folders.
    pub files_on: bool,
    /// Guardian's permission to read files is taken away.
    pub files_denied: bool,
    /// The workspaces that are kept.
    pub workspaces: &'a Mutex<WorkspaceBook>,
    /// The saved requests.
    pub history: &'a Mutex<HistoryBook>,
    /// A private session is on now.
    pub private_now: &'a dyn Fn() -> bool,
    /// Whether a switch of Settings > Tools is on now: one may be turned off while a question or a start waits.
    pub switch_on: &'a dyn Fn(&str) -> bool,
    /// The clipboard history, and the switches and private session as it last saw them.
    pub clipboard: &'a Mutex<Clipboard>,
    /// The settings as they are now: asked again before a document is read or sent, and at a yes, which is run with the
    /// settings of no request.
    pub settings_now: &'a dyn Fn() -> Value,
    /// The changes of the user's files that can be taken back.
    pub journal: &'a Mutex<ChangeJournal>,
}

impl Run<'_> {
    /// A card of `kind` with its id and time, plus the given fields (a null field is left out).
    fn card(&self, kind: &str, fields: Value) -> Value {
        let mut card = Map::new();
        card.insert("kind".into(), json!(kind));
        card.insert("id".into(), json!((self.new_id)()));
        card.insert("createdAt".into(), json!(self.context.now));
        if let Value::Object(fields) = fields {
            card.extend(fields.into_iter().filter(|(_, value)| !value.is_null()));
        }
        Value::Object(card)
    }

    fn status(&self, tone: &str, icon: &str, title: &str, detail: Option<&str>) -> Value {
        self.card(
            "status",
            json!({ "tone": tone, "icon": icon, "title": title, "detail": detail }),
        )
    }

    fn not_in_this_version(&self) -> Outcome {
        Outcome {
            cards: vec![self.status("neutral", "info", "Not in this version yet", None)],
            ..Outcome::default()
        }
    }

    /// A card and its words, which go after `auto_close_ms`.
    fn reply(&self, card: Value, speech: impl Into<String>, auto_close_ms: u32) -> Outcome {
        Outcome {
            cards: vec![card],
            speech: Some(speech.into()),
            auto_close_ms: Some(auto_close_ms),
            ..Outcome::default()
        }
    }

    /// A question that the next request may answer (`context` says which).
    fn question(&self, icon: &str, title: &str, detail: &str, context: Value) -> Outcome {
        Outcome {
            cards: vec![self.status("neutral", icon, title, Some(detail))],
            speech: Some(title.into()),
            pin: true,
            context: Some(context),
            ..Outcome::default()
        }
    }

    /// What a command that failed unexpectedly comes to (`runner.ts`).
    fn crashed(&self) -> Outcome {
        Outcome {
            cards: vec![self.status(
                "error",
                "error",
                "Something went wrong",
                Some("I ran into a problem while handling that. Please try again."),
            )],
            speech: Some("Sorry, something went wrong. Please try again.".into()),
            ..Outcome::default()
        }
    }

    /// `failureResult`: a friendly card for an action that did not work; `action` completes "I couldn't ...".
    fn failure(&self, action: &str, error: &SystemError) -> Outcome {
        // Esc or "stop" ended what was under way: that is no failure to tell.
        if self.ticket.ended() {
            return Outcome::default();
        }
        // Read-only mode was switched on while the change was looked for: it was not made.
        if error.kind == ErrorKind::ReadOnly {
            return self.read_only_answer();
        }
        let expected = matches!(
            error.kind,
            ErrorKind::Unsupported | ErrorKind::NotFound | ErrorKind::InvalidArgument
        );
        let tone = if expected { "warning" } else { "error" };
        Outcome {
            cards: vec![self.status(
                tone,
                tone,
                &format!("I couldn't {action}"),
                Some(&error.message),
            )],
            speech: Some(format!("Sorry, I couldn't {action}.")),
            ..Outcome::default()
        }
    }

    fn browser_failure(&self) -> Outcome {
        if self.ticket.ended() {
            return Outcome::default();
        }
        // Switched on while it was opened: it was not.
        if (self.read_only)() {
            return self.read_only_answer();
        }
        Outcome {
            cards: vec![self.status(
                "error",
                "web",
                "I couldn't open your browser",
                Some("Check your default browser and try again."),
            )],
            speech: Some("Sorry, I couldn't open your browser.".into()),
            ..Outcome::default()
        }
    }

    /// A change that could not be written is kept and written again, but not called done.
    fn not_saved(&self, outcome: Outcome) -> Outcome {
        let mut cards: Vec<Value> = outcome
            .cards
            .into_iter()
            .filter(|card| card["tone"] != "success")
            .collect();
        cards.push(self.not_saved_card());
        Outcome {
            cards,
            speech: Some("I couldn't save that yet.".into()),
            pin: true,
            context: outcome.context,
            keeps_here: outcome.keeps_here,
            ..Outcome::default()
        }
    }

    fn not_saved_card(&self) -> Value {
        self.status("error", "error", "Not saved yet", Some("I'll keep trying."))
    }

    /// A question with a button that does it once (`Confirmations`).
    fn ask_first(
        &self,
        pending: Pending,
        action: &str,
        title: &str,
        detail: Option<&str>,
        confirm_label: &str,
        speech: String,
    ) -> Outcome {
        let confirm_id = (self.new_id)();
        let mut card = json!({
            "confirmId": confirm_id,
            "action": action,
            "title": title,
            "detail": detail,
            "confirmLabel": confirm_label,
            "danger": true,
        });
        if let Some(seconds) = pending.countdown_seconds() {
            card["countdownSeconds"] = json!(seconds);
        }
        let card = self.card("confirm", card);
        {
            let mut confirms = lock(self.confirms);
            // Esc, "stop" or a newer request may have ended this one while it ran, or the conversation may have been
            // forgotten: no question is left waiting then. Asked under the lock, so that either of them after it finds
            // the question and drops it.
            if self.ticket.ended() || lock(self.recent).cleared() != self.conversation {
                return Outcome::default();
            }
            confirms.ask(confirm_id, self.context.now, pending);
        }
        Outcome {
            cards: vec![card],
            speech: Some(speech),
            pin: true,
            ..Outcome::default()
        }
    }

    /// Read-only mode may be switched on while a request waits: asked again right before a change.
    fn refused_now(&self) -> Option<Outcome> {
        // Esc, "stop" or a newer request ended this one: nothing more is done for it.
        if self.ticket.ended() {
            return Some(Outcome::default());
        }
        (self.read_only)().then(|| self.read_only_answer())
    }

    fn read_only_answer(&self) -> Outcome {
        Outcome {
            cards: vec![self.status(
                "warning",
                "lock",
                "Read-only mode is on",
                Some(
                    "I can look things up, but I won't change anything on this PC. You can turn read-only mode off in Settings > Guardian.",
                ),
            )],
            speech: Some("Read-only mode is on, so I can't do that.".into()),
            ..Outcome::default()
        }
    }
}

/// The machine that answers: the clock, the PC's zone, the platform and what is kept between requests.
pub struct Machine<'a> {
    pub now: i64,
    pub zone: &'a dyn Zone,
    /// e.g. "Asia/Kolkata".
    pub zone_name: &'a str,
    pub platform: &'a dyn Platform,
    pub new_id: &'a dyn Fn() -> String,
    pub weather: &'a Mutex<WeatherCache>,
    pub timers: &'a Mutex<TimerBook>,
    pub notes: &'a Mutex<NoteBook>,
    /// The saved requests.
    pub history: &'a Mutex<HistoryBook>,
    /// Whether a request may be saved now: "Save conversation history" is on and no private session is.
    pub keeps_history: &'a dyn Fn() -> bool,
    /// The latest requests, the newest last, which a follow-up answers.
    pub turns: &'a Mutex<Vec<Turn>>,
    /// The text of the last answer that had one, with the number of its request.
    pub last_answer: &'a Mutex<Option<(u64, String)>>,
    /// What was asked and answered lately, for a model (`context`); also the count of the times it was forgotten.
    pub recent: &'a Mutex<Recent>,
    /// What the user asked to be remembered.
    pub memory: &'a Mutex<Memory>,
    /// A private session is on now: one may begin while a request waits.
    pub private_now: &'a dyn Fn() -> bool,
    /// Writes what changed of the timers and notes; false when some of it is not on the disk.
    pub save: &'a dyn Fn() -> bool,
    /// Read-only mode as the settings are now: it may be switched on while a request waits.
    pub read_only_now: &'a dyn Fn() -> bool,
    pub confirms: &'a Mutex<Confirmations>,
    /// Focus mode, while it is on.
    pub focus: &'a Mutex<Focus>,
    /// The meeting under way.
    pub routines: &'a Mutex<Routines>,
    /// The request's ticket (`Stops::request`).
    pub ticket: &'a Ticket,
    /// The workspaces that are kept.
    pub workspaces: &'a Mutex<WorkspaceBook>,
    /// Whether a switch of Settings > Tools is on now: one may be turned off while a question or a start waits.
    pub switch_on: &'a dyn Fn(&str) -> bool,
    /// The clipboard history (`crate::clipboard`).
    pub clipboard: &'a Mutex<Clipboard>,
    /// The settings as they are now: they may change while a request waits, and a yes is given none.
    pub settings_now: &'a dyn Fn() -> Value,
    /// The changes of the user's files that can be taken back.
    pub journal: &'a Mutex<ChangeJournal>,
}

/// As many requests as the app keeps for follow-ups.
const MAX_TURNS: usize = 5;

impl Machine<'_> {
    /// What answers with, for this request or button.
    fn run<'r>(
        &'r self,
        context: &'r Context<'r>,
        read_only: &'r dyn Fn() -> bool,
        settings: &'r Value,
    ) -> Run<'r> {
        // Each lock on its own: `submit` takes `recent` and then `last_answer` as it ends.
        let last_answer = lock(self.last_answer)
            .as_ref()
            .map(|(_, text)| text.clone());
        let conversation = lock(self.recent).cleared();
        Run {
            context,
            zone_name: self.zone_name,
            read_only,
            local_only: llm::stays_here(settings),
            model_here: llm::stays_here(settings) && settings["ai"]["localOnly"] != true,
            cover_captures: cover::on(settings).then_some(settings),
            platform: self.platform,
            new_id: self.new_id,
            general: &settings["general"],
            notch: &settings["notch"],
            weather: self.weather,
            timers: self.timers,
            notes: self.notes,
            confirms: self.confirms,
            ticket: self.ticket,
            last_answer,
            recent: self.recent,
            conversation,
            memory: self.memory,
            memory_on: settings["memory"]["enabled"] == true,
            arrange_on: settings["tools"]["windows"] == true,
            tools: &settings["tools"],
            focus: self.focus,
            routines: self.routines,
            files_on: settings["tools"]["files"] == true,
            files_denied: settings["guardian"]["fileAccess"] == "deny",
            workspaces: self.workspaces,
            history: self.history,
            private_now: self.private_now,
            switch_on: self.switch_on,
            clipboard: self.clipboard,
            settings_now: self.settings_now,
            journal: self.journal,
        }
    }

    /// One book at a time: meetings hold the notes while they take the timers, and two held at once here would close
    /// the circle.
    fn revisions(&self) -> (u64, u64, u64) {
        let timers = lock(self.timers).revision();
        let notes = lock(self.notes).revision();
        let workspaces = lock(self.workspaces).revision();
        (timers, notes, workspaces)
    }

    /// A change made since `before` is on the disk before it is said to be done; a lock that just cleared is tried once
    /// more. False when it is not there.
    fn keep(&self, before: (u64, u64, u64)) -> bool {
        self.revisions() == before || (self.save)() || (self.save)()
    }
}

/// `assistant:submit`: the bar's request, answered as the settings of the moment say.
pub fn submit(input: &Value, settings: &Value, machine: &Machine) -> Result<Value, String> {
    let asked = input["text"].as_str().map(js_trim).unwrap_or_default();
    let source = input["source"].as_str().unwrap_or_default();
    if asked.is_empty()
        || asked.encode_utf16().count() > 2000
        || !["text", "voice", "chip", "circle"].contains(&source)
    {
        return Err("Invalid input for assistant:submit".to_string());
    }
    // Taken first: forgetting or clearing while this runs, even while its words are read, leaves nothing of it. The
    // history's generation before the conversation's, and both before whether it is kept is asked.
    let cleared = lock(machine.history).cleared();
    let conversation = lock(machine.recent).cleared();
    // Kept only when saving was on as the request began and is on as it ends, and nothing was cleared meanwhile.
    let kept_at_start = (machine.keeps_history)();
    let turns = lock(machine.turns).clone();
    // "open that in brave" is the earlier command again: what it was about stays data, never words to be read.
    let pointed = context::refer_back(asked, &turns, machine.now);
    let text = asked;
    let context = Context {
        now: machine.now,
        zone: machine.zone,
        heard: source == "voice",
        turns: &turns,
    };
    let read_only_at_start = settings["guardian"]["readOnly"] == true;
    let read_only = || read_only_at_start || (machine.read_only_now)();
    // The clipboard history is as these settings and the private session of now say.
    let private_session = (machine.private_now)();
    lock(machine.clipboard).follow(settings, private_session, machine.platform, machine.now);
    recording::drop_if_barred(settings, machine.private_now, machine.platform);
    let voiced = machine.run(&context, &read_only, settings);
    if let Some(outcome) = recording::asked(asked, source, settings, machine.private_now, &voiced) {
        return Ok(outcome.into_submit_result(&(machine.new_id)()));
    }
    if let Some(answer) = remembered(asked, settings, &context, &read_only, machine) {
        return Ok(answer);
    }
    // "Run again" sends words of the history with a button's source: they are read as they were then.
    let replay = source == "chip" && lock(machine.history).asked_before(asked);
    // Hindi and Hinglish are read in their English rewriting (`english`), and words that nothing reads are put another
    // way; the model and the search get the words as said.
    let followed = pointed.is_some();
    let (mut intent, english) = match pointed {
        Some(intent) => (Some(intent), None),
        None => commands::natural::understand_naturally(text, &context),
    };
    // A follow-up points at one command, and a button that searches does one thing: what they name is never split into
    // more, as a search may hold "then delete last note".
    let searches = |intent: &Intent| matches!(intent.id, "web-search" | "youtube");
    let single = followed
        || source == "circle"
        || (source == "chip" && !replay && intent.as_ref().is_some_and(searches));
    let read = english.as_deref().unwrap_or(text);
    let run = Run {
        conversation,
        ..machine.run(&context, &read_only, settings)
    };
    let rewritten_private = english.is_some() && commands::this_pc::keeps_said(text);
    // Taken before anything runs: what a workflow's steps change is saved before it is said to be done.
    let before = machine.revisions();
    let recorded = recording::status(&run).filter(|held| held.on);
    // A saved workflow's phrase (LE-06) gives way to every command, as to the memory above, but not to a looser reading
    // of words that none reads.
    let mut saved = ((matches!(source, "voice" | "text") || replay) && !followed)
        .then(|| workflow::asked(text, settings, machine.private_now, &run))
        .flatten();
    if saved.is_some() {
        intent = None;
    }
    // "find files named budget and open it" searches, and then opens what it found. Both stay on this PC, so words
    // that keep here are composed too.
    let opens = (!single && saved.is_none())
        .then(|| steps::search_and_open(read, &context))
        .flatten();
    // "youtube aur github.com kholo": the rewriting's openings are done in turn, as the words as said give no verb to
    // each. Words that keep to this PC are left whole.
    let openings = english
        .as_deref()
        .filter(|english| {
            !single && saved.is_none() && !rewritten_private && steps::opens_each(english)
        })
        .and_then(|english| steps::in_turn(english, None, &context, &run));
    // "search for cats and close Discord" does both. A rewriting may drop words that keep it all to this PC.
    let two =
        (!single && saved.is_none() && opens.is_none() && openings.is_none() && !rewritten_private)
            .then(|| steps::search_and_step(read, intent.as_ref(), &context))
            .flatten()
            .filter(|compound| compound.is_meant(&run));
    // "mute and lock my pc" does both too: the parts are split from the words as said, each read as it is.
    let several = match two {
        Some(_) => None,
        None => openings.or_else(|| {
            (!single && saved.is_none() && opens.is_none())
                .then(|| steps::in_turn(text, intent.as_ref(), &context, &run))
                .flatten()
        }),
    };
    // A button of a question that is gone ("open" and an app's key) is never searched for.
    let expired = source == "chip" && intent.is_none() && text.starts_with("open ");
    // A wake word's conversation: what a model would be asked, the live conversation takes.
    let live_takes = input["live"] == true && source == "voice" && crate::live::may_tell(text);
    let mut taken_live = false;
    // Several commands in turn: whose turn it is, and what "copy that" means after them.
    let (mut turn_step, mut steps_said) = (None, None);
    let mut chosen = None;
    let mut outcome = if let Some(asked) = opens {
        let (outcome, turn) = steps::search_then_open(asked, &run);
        chosen = Some(turn);
        outcome
    } else {
        match (&two, &several) {
            (Some(compound), _) => steps::search_then_step(read, compound, &run),
            (None, Some(steps)) => {
                let done = steps::one_by_one(steps, &run, answer);
                (turn_step, steps_said) = (done.turn, done.answer);
                done.outcome
            }
            (None, None) if expired => open::expired_choice(&run),
            (None, None) if saved.is_some() => {
                let ran = saved.take().unwrap_or_default();
                (chosen, steps_said) = (ran.step, ran.answer);
                ran.outcome
            }
            // No command: a ringing alarm's "stop", else the user's model, else a search.
            (None, None) if intent.is_none() => {
                scheduled::rung_alarm(read, &run).unwrap_or_else(|| {
                    if live_takes {
                        taken_live = true;
                        return Outcome::default();
                    }
                    let (outcome, done) = model::or_fallback(text, settings, &run);
                    chosen = done;
                    outcome
                })
            }
            (None, None) => answer(read, intent.as_ref(), &run),
        }
    };
    // The live conversation takes the words: nothing of this request is kept.
    if taken_live {
        let mut result = outcome.into_submit_result(&(machine.new_id)());
        result["live"] = true.into();
        return Ok(result);
    }
    if chosen.is_some() {
        intent = chosen;
    }
    // The turn is the step's: it may have asked a question, and what it did (a note) may be for this PC alone.
    if let Some(compound) = two {
        intent = Some(compound.step);
    } else if let Some(steps) = several {
        intent = turn_step
            .and_then(|at| steps.into_iter().nth(at))
            .map(|(_, step)| step);
    }
    if !machine.keep(before) {
        outcome = run.not_saved(outcome);
    }
    // A private session may have begun while this ran.
    recording::drop_if_barred(settings, machine.private_now, machine.platform);
    recording::say_noted(&mut outcome, recorded, &run);
    // What "repeat that" and "copy that" mean from now on: an answer that holds something private leaves nothing.
    let private = outcome.cards.iter().any(|card| card["sensitive"] == true);
    let said = steps_said.or_else(|| answer_text(&outcome.cards));
    let command_id = intent.as_ref().map(|intent| intent.id.to_string());
    let request = machine.ticket.number();
    let mut recent = lock(machine.recent);
    // A private session that ended, or a history that was cleared, while this ran: nothing of it comes back.
    if recent.cleared() == run.conversation {
        if private || said.is_some() {
            let mut last = lock(machine.last_answer);
            // A slow answer that ends after a later request's does not become the last.
            if last.as_ref().is_none_or(|(earlier, _)| *earlier <= request) {
                *last = Some((request, said.filter(|_| !private).unwrap_or_default()));
            }
        }
        recent.push(request, asked, &outcome.cards);
        if outcome.keeps_here {
            recent.keep_here(request);
        }
        let turn = Turn {
            command_id: command_id.clone(),
            slots: intent.map_or(Value::Null, |intent| intent.slots),
            context: outcome.context.clone().unwrap_or_default(),
            at: machine.now,
            request,
        };
        let mut kept = lock(machine.turns);
        // In the order they were asked: a slow answer that ends after a later one does not become the latest.
        let place = kept.partition_point(|earlier| earlier.request <= turn.request);
        kept.insert(place, turn);
        let extra = kept.len().saturating_sub(MAX_TURNS);
        kept.drain(..extra);
    }
    drop(recent);
    if kept_at_start && (machine.keeps_history)() {
        let mut history = lock(machine.history);
        if history.cleared() == cleared {
            let row = history::Row {
                id: (machine.new_id)(),
                at: machine.now,
                text: asked,
                source,
                as_one: single,
                command_id,
                cards: &outcome.cards,
            };
            history.add(request, row);
        }
    }
    Ok(outcome.into_submit_result(&(machine.new_id)()))
}

/// A saved workflow run from its Settings page with the values given: as its phrase runs it (Guardian for each step,
/// the window of the system, never in a private session), and no part of the conversation or the bar's history.
pub fn run_workflow(
    id: &str,
    saved: &Value,
    values: &Map<String, Value>,
    settings: &Value,
    machine: &Machine,
) -> (Verdict, Outcome) {
    if settings["workflows"]["enabled"] != true {
        return (Verdict::Off, Outcome::default());
    }
    let context = Context {
        now: machine.now,
        zone: machine.zone,
        heard: false,
        turns: &[],
    };
    let read_only_at_start = settings["guardian"]["readOnly"] == true;
    let read_only = || read_only_at_start || (machine.read_only_now)();
    let run = machine.run(&context, &read_only, settings);
    let before = machine.revisions();
    let workflow = crate::workflows::chosen(id, saved, values, &context);
    let words = workflow.name.clone();
    let ran = workflow::confirmed(workflow, &words, settings, machine.private_now, &run);
    let mut outcome = ran.outcome;
    if !machine.keep(before) {
        outcome = run.not_saved(outcome);
    }
    (ran.verdict, outcome)
}

/// The memory's answer to what is said to it. It goes nowhere else: not to the commands, the history, a follow-up or a
/// model's context. "forget that" is also "stop", and then a question or a countdown that waits is stopped first.
fn remembered(
    asked: &str,
    settings: &Value,
    context: &Context,
    read_only: &dyn Fn() -> bool,
    machine: &Machine,
) -> Option<Value> {
    let request = match memory::parse(asked) {
        Some(request) => request,
        // Words that ask to remember something and are not understood stay here all the same; a note or a reminder
        // keeps them here too.
        None => {
            let why = memory::missed(asked)?;
            let kept_by_a_command = commands::parse(asked, context).is_some_and(|intent| {
                matches!(intent.id, "notes" | "reminder") && intent.score >= 0.7
            });
            if kept_by_a_command {
                return None;
            }
            memory::Request::NotUnderstood(why)
        }
    };
    if lock(machine.confirms).waiting(machine.now)
        && commands::parse(asked, context).is_some_and(|intent| intent.id == "stop")
    {
        return None;
    }
    let mut memory = lock(machine.memory);
    // Looked at now that its turn has come: it may have waited behind another change.
    let answer = memory.answer(
        &request,
        &memory::Asked {
            now: machine.now,
            enabled: settings["memory"]["enabled"] == true,
            private: (machine.private_now)(),
            read_only: read_only(),
            new_id: machine.new_id,
            ended: &|| machine.ticket.ended(),
        },
    )?;
    drop(memory);
    let mut outcome = Outcome {
        cards: answer.cards,
        ..Outcome::default()
    };
    outcome.speech = (!answer.speech.is_empty()).then_some(answer.speech);
    Some(outcome.into_submit_result(&(machine.new_id)()))
}

/// What was said of these requests is forgotten: their rows were deleted from the history.
pub fn forget(
    turns: &Mutex<Vec<Turn>>,
    last_answer: &Mutex<Option<(u64, String)>>,
    recent: &Mutex<Recent>,
    requests: &HashSet<u64>,
) {
    lock(recent).forget(requests);
    lock(turns).retain(|turn| !requests.contains(&turn.request));
    let mut last = lock(last_answer);
    if last
        .as_ref()
        .is_some_and(|(request, _)| requests.contains(request))
    {
        *last = None;
    }
}

/// A lock that a panic elsewhere cannot make unusable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What "copy that" means after these cards (`answerTextOf`): a card's text to copy, or an answer's words.
fn answer_text(cards: &[Value]) -> Option<String> {
    cards.iter().find_map(|card| {
        let text = |name: &str| card[name].as_str().filter(|text| !text.is_empty());
        text("copyText")
            .or_else(|| {
                text("markdown").filter(|markdown| {
                    !js_trim(markdown).is_empty()
                        && matches!(card["kind"].as_str(), Some("text" | "answer"))
                })
            })
            .map(str::to_string)
    })
}

/// "1 note", "2 notes".
fn count(value: u64, noun: &str) -> String {
    format!("{value} {noun}{}", if value == 1 { "" } else { "s" })
}

/// "A; b; c." of what there is to say; none when there is nothing.
fn sentence(parts: &[String]) -> Option<String> {
    let joined = parts.join("; ");
    let mut letters = joined.chars();
    let first = letters.next()?;
    Some(format!("{}{}.", first.to_uppercase(), letters.as_str()))
}

/// Whether read-only mode refuses a command (`readOnlyRefusal` with the app's `kindOfCommand` table and the risks of the
/// action catalog): everything but looking something up, stopping and the ways out of a mode.
pub fn changes(id: &str, slots: &Value) -> bool {
    let action = slots.get("action").and_then(Value::as_str);
    match id {
        "weather"
        | "define"
        | "calculate"
        | "convert"
        | "datetime"
        | "briefing"
        | "battery"
        | "system-info"
        | "search-files"
        | "suggest-organization"
        | "find-duplicates"
        | "summarize-document"
        | "clipboard-writing"
        | "search-everything"
        | "circle-to-search"
        | "stop"
        | "settings-and-help"
        | "repeat"
        | "task-status"
        | "notch-notifications"
        | "notch-shelf"
        | "notch-agents"
        // The notch's own settings, which read-only mode leaves the person to change, as a click on the notch does.
        | "pill-pick"
        | "agent-pin"
        | "weather-city"
        | "pc-stats"
        | "show-panel" => false,
        "timer" | "alarm" | "reminder" | "notes" => action != Some("list"),
        "volume" | "brightness" | "app-volume" | "mic-volume" | "quiet-toggle" => {
            action != Some("get")
        }
        "audio-output" => action != Some("list"),
        "song" => !matches!(action, Some("name" | "lyrics" | "hide-lyrics")),
        "download-status" => action == Some("show"),
        "workspace" => !matches!(action, Some("list" | "show" | "delete")),
        "focus" => match action {
            Some("start") => slots["doNotDisturb"] != true,
            other => !matches!(other, Some("end" | "status")),
        },
        // After a search for copies, "undo" only says where they are.
        "undo-file-changes" => slots["copies"] != true,
        "clipboard-history" => !matches!(action, Some("list" | "delete" | "clear")),
        "routines" => match action {
            Some("start") => slots["durationMs"].is_number(),
            other => !matches!(other, Some("show" | "wrap" | "end")),
        },
        _ => true,
    }
}

/// Answers a request: the command it names, or what becomes of a request that no command read. While a workflow is
/// recorded, a command that did what it was asked is noted.
pub fn answer(text: &str, intent: Option<&Intent>, run: &Run) -> Outcome {
    let outcome = perform(text, intent, run);
    if let Some(intent) = intent {
        recording::note(intent, text, &outcome, false, run);
    }
    outcome
}

/// `answer` without the recording: for the steps of a saved workflow, which are not recorded again, and of a model,
/// which are noted as its choice.
fn perform(text: &str, intent: Option<&Intent>, run: &Run) -> Outcome {
    let Some(intent) = intent else {
        return web::fallback(text, run);
    };
    let slots = &intent.slots;
    if (run.read_only)() && changes(intent.id, slots) {
        return run.read_only_answer();
    }
    // A request that Esc, "stop" or a newer one ended changes nothing more.
    if run.ticket.ended() && changes(intent.id, slots) {
        return Outcome::default();
    }
    let mut outcome = match intent.id {
        "datetime" => info::datetime(slots, run),
        "briefing" => briefing::briefing(run),
        "battery" => info::battery(slots, run),
        "system-info" => info::system_info(slots, run),
        "define" => define::define(slots, run),
        "settings-and-help" => answers::help(slots, run),
        "task-status" => answers::task_status(run),
        "calculate" => calc::calculate(slots, run),
        "convert" => calc::convert(slots, run),
        "weather" => weather::weather(slots, run),
        "volume" => system::volume(slots, run),
        "brightness" => system::brightness(slots, run),
        "lock" => system::lock(run),
        "dark-mode" => system::dark_mode(slots, run),
        "power" => system::power(slots, run),
        "recycle-bin" => system::recycle_bin(run),
        "settings-pages" => system::settings_page(slots, run),
        "dictate" => system::dictate(run),
        "repeat" => answers::repeat(run),
        "copy-that" => answers::copy_that(run),
        "stop" => {
            run.ticket.stop_all();
            lock(run.confirms).cancel(None);
            // "never mind" only closes the bar: focus keeps its windows.
            if slots["dismissal"] != true {
                lock(run.focus).stop_keeping();
                // A stop ends a recording too; what it noted waits.
                if let Some(recording) = run.platform.recorder() {
                    lock(recording).end();
                }
            }
            system::stop()
        }
        "web-search" => web::search(slots, text, run),
        "open-app" => open::open_app(slots, run),
        "close-app" => close::close_app(slots, run),
        "media" => control::media(slots, run),
        "screenshot" => screenshot::screenshot(slots, run),
        "circle-to-search" => screenshot::circle(slots, run),
        "notch-notifications" => notch::notifications(slots, run),
        "notch-open-notification" => notch::open_notification(slots, run),
        "notch-dismiss-notification" => notch::dismiss_notification(slots, run),
        "notch-clear-notifications" => notch::clear_notifications(run),
        "notch-restore-notifications" => notch::restore_notifications(run),
        "notch-shelf" => notch::shelf(run),
        "notch-open-file" => notch::open_file(slots, run),
        "notch-remove-file" => notch::remove_file(slots, run),
        "notch-clear-shelf" => notch::clear_shelf(run),
        "notch-restore-shelf" => notch::restore_shelf(run),
        "notch-agents" => notch::agents(run),
        "notch-show-agent" => notch::show_agent(slots, run),
        "notch-answer-agent" => notch::answer_agent(slots, run),
        "window-control" => control::window_control(slots, run),
        "arrange-windows" => arrange::arrange(slots, run),
        "search-files" => files::search(slots, run),
        "found-file" => files::found_file(slots, run),
        "summarize-document" => summaries::summarize(slots, run),
        "organize-files" => organize::organize(slots, run),
        "rename-files" => organize::rename(slots, run),
        "undo-file-changes" => organize::undo(slots, run),
        "suggest-organization" => organize::suggest(slots, run),
        "find-duplicates" => duplicates::find(slots, run),
        "youtube" => web::youtube(slots, run),
        "open-website" => web::open_website(slots, run),
        "timer" => scheduled::timer(slots, run),
        "alarm" => scheduled::alarm(slots, run),
        "reminder" => scheduled::reminder(slots, run),
        "notes" => notes::notes(slots, run),
        "focus" => focus::focus(slots, run),
        "routines" => routines::routines(slots, run),
        "workspace" => workspaces::workspace(slots, run),
        "search-everything" => search::search_everything(slots, run),
        "clipboard-history" => clipboard::history(slots, run),
        "clipboard-writing" => writing::writing(slots, run),
        "paste-into" => paste::paste_into(slots, run),
        "pc-stats" => panel::pc_stats(slots, run),
        "show-panel" => panel::show_panel(slots, run),
        "app-volume" => panel::app_volume(slots, run),
        "mic-volume" => panel::mic_volume(slots, run),
        "audio-output" => panel::audio_output(slots, run),
        "quiet-toggle" => panel::quiet_toggle(slots, run),
        "song" => panel::song(slots, run),
        "timer-control" => panel::timer_control(slots, run),
        "download-status" => panel::download_status(slots, run),
        "snip" => panel::snip(run),
        "pill-pick" => panel::pill_pick(slots, run),
        "agent-pin" => panel::agent_pin(slots, run),
        "weather-city" => panel::weather_city(slots, run),
        // Read by the engine but not run here yet: never taken for something else.
        _ => run.not_in_this_version(),
    };
    outcome.keeps_here |= shows_saved(intent.id);
    outcome
}

/// Commands whose answers show what was saved on this PC (notes, reminders, meetings, the day, the programs of focus,
/// what was copied, the notch's notifications, shelf and agents), tell of this PC (its figures, programs, sound devices,
/// song, downloads and switches) or say an earlier answer again: no model off this PC is given their exchange.
fn shows_saved(id: &str) -> bool {
    id.starts_with("notch-")
        || matches!(
            id,
            "notes"
                | "pc-stats"
                | "app-volume"
                | "mic-volume"
                | "audio-output"
                | "quiet-toggle"
                | "song"
                | "timer-control"
                | "download-status"
                | "pill-pick"
                | "agent-pin"
                | "timer"
                | "alarm"
                | "reminder"
                | "briefing"
                | "routines"
                | "focus"
                | "workspace"
                | "search-everything"
                | "summarize-document"
                | "clipboard-history"
                | "clipboard-writing"
                | "paste-into"
                | "organize-files"
                | "rename-files"
                | "undo-file-changes"
                | "suggest-organization"
                | "find-duplicates"
                | "repeat"
                | "copy-that"
        )
}
