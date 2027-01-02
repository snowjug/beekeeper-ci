//! Questions before what cannot be undone (`services/confirmation.ts`): the button runs the action once, within two
//! minutes, and never while read-only mode is on, except a model's look-ups, which are asked about for what they send
//! and change nothing. A summary in the cloud says itself why it is not sent while read-only mode is on.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::steps::asks;
use super::summaries::{self, Prepared};
use super::{
    MAX_TURNS, Machine, Outcome, Pasting, PowerAction, Run, SystemError, Ticket, TimerKind,
    Writing, changes, clipboard, duplicates, lock, model, notch_clipboard, notes, open, organize,
    paste, perform, recording, scheduled, workspaces, writing,
};
use crate::audit::{Confirmation, note_confirmation};
use crate::commands::normalize::normalize;
use crate::commands::{Context, Intent, Turn};
use crate::file_changes::duplicates::DuplicatePlan;
use crate::file_changes::{FilePlan, PlanKind};
use crate::processes::{RunningProcess, may_end};
use crate::workspaces::Workspace;

const TTL_MS: i64 = 120_000;
/// An answer is remembered this long, so that a second click gets the same one.
const KEPT_MS: i64 = 30_000;
const READ_ONLY: &str =
    "Read-only mode is on, so nothing was changed. You can turn it off in Settings > Guardian.";

/// What waits for a yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// End programs that did not close when asked.
    ForceClose {
        name: String,
        targets: Vec<RunningProcess>,
    },
    /// The note that was the newest when it was asked.
    DeleteNote { id: String },
    /// The timers, alarms or reminders that ran when it was asked: one set later stays.
    CancelTimers { kind: TimerKind, ids: Vec<String> },
    /// Delete what is in the Recycle Bin.
    EmptyBin,
    /// Forget the clipboard history.
    ClearClipboard,
    /// Forget the notch's clipboard history.
    ClearNotchClipboard,
    /// Give what was copied to a model in the cloud, after the question that showed it.
    Write(Box<Writing>),
    /// Paste into the window that the question named.
    Paste(Box<Pasting>),
    /// Shut down, restart or sleep, after a countdown.
    Power(PowerAction),
    /// Start the workspace that was shown, in the session that it was shown in.
    StartWorkspace { workspace: Workspace, session: u64 },
    /// Keep the windows that are open in the place of the workspace that was shown.
    ReplaceWorkspace { workspace: Workspace, session: u64 },
    /// Delete a workspace: the person's own list, which read-only mode does not keep.
    DeleteWorkspace { id: String },
    /// Sort or rename the files as the plan that was shown says.
    ChangeFiles(Arc<FilePlan>),
    /// Put back what the change with this id did, if it is still the last one.
    UndoChange { batch: String },
    /// Move the copies that were listed to the Recycle Bin.
    RemoveCopies(Arc<DuplicatePlan>),
    /// What a model chose to do, asked about first (Guardian): the request's words, each command with its slots, and the
    /// settings it was asked under, which the steps run with.
    Steps {
        words: String,
        steps: Vec<(&'static str, Value)>,
        settings: Value,
        /// The number of the request that planned them, whose turns they are.
        request: u64,
    },
    /// Send a document's words to a model in the cloud, and show its summary.
    Summarize(Box<Prepared>),
}

/// Seconds between the yes and a shutdown, restart or sleep, in which Cancel, Esc or "stop" still end it.
const COUNTDOWN_SECONDS: i64 = 10;

/// What a power action is called, asked and said.
pub(super) struct PowerWords {
    pub action: &'static str,
    pub question: &'static str,
    pub label: &'static str,
    pub speech: &'static str,
    verb: &'static str,
    counting: &'static str,
    phrase: &'static str,
}

impl PowerWords {
    pub fn detail(&self) -> String {
        format!(
            "Your PC {} {COUNTDOWN_SECONDS} seconds after you confirm. You can cancel during the countdown.",
            self.verb
        )
    }
}

impl PowerAction {
    pub(super) fn words(self) -> PowerWords {
        let [action, question, label, speech, verb, counting, phrase] = match self {
            Self::Shutdown => [
                "shutdown",
                "Shut down this PC?",
                "Shut down",
                "Shut down your PC?",
                "shuts down",
                "Shutting down",
                "shut down the PC",
            ],
            Self::Restart => [
                "restart",
                "Restart this PC?",
                "Restart",
                "Restart your PC?",
                "restarts",
                "Restarting",
                "restart the PC",
            ],
            Self::Sleep => [
                "sleep",
                "Put this PC to sleep?",
                "Sleep",
                "Put your PC to sleep?",
                "goes to sleep",
                "Going to sleep",
                "put the PC to sleep",
            ],
        };
        PowerWords {
            action,
            question,
            label,
            speech,
            verb,
            counting,
            phrase,
        }
    }
}

impl Pending {
    pub(super) fn countdown_seconds(&self) -> Option<i64> {
        matches!(self, Pending::Power(_)).then_some(COUNTDOWN_SECONDS)
    }

    /// "close that app", as the failure says it.
    fn phrase(&self) -> &'static str {
        match self {
            Pending::ForceClose { .. } => "close that app",
            Pending::DeleteNote { .. } => "delete the note",
            Pending::CancelTimers { .. } => "cancel them",
            Pending::EmptyBin => "empty the Recycle Bin",
            Pending::ClearClipboard | Pending::ClearNotchClipboard => "clear the clipboard history",
            Pending::Write(_) => "send it to the cloud model",
            Pending::Paste(_) => "paste it",
            Pending::Power(action) => action.words().phrase,
            Pending::StartWorkspace { .. } => "start that workspace",
            Pending::ReplaceWorkspace { .. } => "replace that workspace",
            Pending::DeleteWorkspace { .. } => "delete that workspace",
            Pending::Steps { .. } => "do that",
            Pending::Summarize(_) => "summarize it",
            Pending::ChangeFiles(plan) if plan.kind == PlanKind::Rename => "rename the files",
            Pending::ChangeFiles(_) => "move the files",
            Pending::UndoChange { .. } => "put them back",
            Pending::RemoveCopies(_) => "remove the copies",
        }
    }

    fn stopped(&self) -> &'static str {
        match self {
            Pending::ForceClose { .. } => "Nothing more was closed.",
            Pending::StartWorkspace { .. } => "Nothing more was opened.",
            Pending::Steps { .. } => "Nothing more was done.",
            Pending::Write(_) => "Nothing was sent.",
            Pending::Paste(_) => "Nothing was pasted.",
            Pending::Summarize(_) => "Nothing was summarized.",
            _ => "Nothing was changed.",
        }
    }

    /// False only for a model's steps that all just look something up, for the person's own list, for forgetting what
    /// was kept (which read-only mode does not hold back) and for a summary, which changes nothing.
    fn changes(&self) -> bool {
        match self {
            Pending::DeleteWorkspace { .. } => false,
            Pending::Steps { steps, .. } => steps.iter().any(|(id, slots)| changes(id, slots)),
            Pending::ClearClipboard | Pending::ClearNotchClipboard => false,
            Pending::Summarize(_) => false,
            _ => true,
        }
    }

    /// What it comes to, unless the ticket ends it first: it looks before each change. What a model's steps ask, or a
    /// follow-up may mean, is kept in `turns`.
    fn run(&self, run: &Run, turns: &Mutex<Vec<Turn>>) -> Done {
        match self {
            Pending::ForceClose { name, targets } => force_close(name, targets, run),
            Pending::DeleteNote { id } => notes::delete_asked(id, run),
            Pending::CancelTimers { kind, ids } => scheduled::cancel_asked(*kind, ids, run),
            Pending::ClearClipboard => clipboard::clear_asked(run),
            Pending::ClearNotchClipboard => notch_clipboard::clear_asked(run),
            Pending::Write(job) => writing::write_asked(job, run),
            Pending::Paste(job) => paste::paste_asked(job, run),
            // Windows counts the bin first, which takes a while: the yes is looked at again right before it is emptied.
            Pending::EmptyBin => match run.platform.empty_bin(&|| run.refused_yes().is_none()) {
                Ok(()) => Done::Executed(None),
                Err(error) => run.refused_yes().unwrap_or(Done::Failed(error.message)),
            },
            // A cancel may have come since it was last asked: the last look before the PC is turned off.
            Pending::Power(action) => run
                .refused_yes()
                .unwrap_or_else(|| changed(run.platform.power(*action))),
            Pending::StartWorkspace { workspace, session } => {
                workspaces::start_asked(workspace, *session, run)
            }
            Pending::ReplaceWorkspace { workspace, session } => {
                workspaces::replace_asked(workspace, *session, run)
            }
            Pending::DeleteWorkspace { id } => workspaces::delete_asked(id, run),
            Pending::Steps {
                words,
                steps,
                request,
                ..
            } => run_steps(words, steps, *request, run, turns),
            Pending::Summarize(prepared) => summaries::confirmed(prepared, run),
            Pending::ChangeFiles(plan) => organize::apply_asked(plan, run),
            Pending::UndoChange { batch } => organize::undo_asked(batch, run),
            Pending::RemoveCopies(plan) => duplicates::remove_asked(plan, run),
        }
    }
}

/// The steps that were agreed to, in turn, the yes looked at again before each, and each written down first.
fn run_steps(
    words: &str,
    steps: &[(&'static str, Value)],
    request: u64,
    run: &Run,
    turns: &Mutex<Vec<Turn>>,
) -> Done {
    let mut done = Vec::new();
    for (id, slots) in steps {
        if let Some(refused) = run.refused_step(id, slots) {
            return refused;
        }
        let intent = Intent {
            id,
            score: 1.0,
            slots: slots.clone(),
            input: normalize(id),
        };
        if !model::record(&intent, "approved", run) {
            let why = "It couldn't be written down first, so nothing more was done.";
            return Done::Failed(why.to_string());
        }
        // Writing it down took a moment, in which Esc, "stop" or read-only mode may have come.
        if let Some(refused) = run.refused_step(id, slots) {
            return refused;
        }
        let outcome = perform(words, Some(&intent), run);
        recording::note(&intent, words, &outcome, true, run);
        done.push((intent, outcome));
    }
    // As after calls that ran at once, the turn is that of the first step that asks something, else of the last.
    let asking = done
        .iter()
        .position(|(_, outcome)| asks(outcome.context.as_ref()));
    // A bar holds one question of which app was meant: the further ones are asked once it is answered.
    let chooses = |outcome: &Outcome| {
        outcome
            .context
            .as_ref()
            .is_some_and(|context| context.get("chooseFrom").is_some())
    };
    let later: Vec<Value> = match asking {
        Some(first) if chooses(&done[first].1) => done[first + 1..]
            .iter()
            .filter_map(|(_, outcome)| open::later_question(outcome))
            .collect(),
        _ => Vec::new(),
    };
    if !run.ticket.ended()
        && let Some((intent, outcome)) = asking.map_or(done.last(), |at| done.get(at))
    {
        let mut context = outcome.context.clone();
        if let Some(offered) = context.as_mut().and_then(|held| held.get_mut("chooseFrom"))
            && !later.is_empty()
        {
            offered["then"] = json!(later);
        }
        keep_turn(turns, run, request, intent.clone(), context);
    }
    let asked = asking.and_then(|at| done[at].1.cards.first().cloned());
    let mut cards: Vec<Value> = done
        .into_iter()
        .flat_map(|(_, outcome)| outcome.cards)
        .collect();
    cards.retain(|card| later.iter().all(|next| next["card"]["id"] != card["id"]));
    let mut card = one_card(cards, asked, run);
    if let Some(card) = card.as_mut().filter(|card| card["kind"] != "confirm")
        && !later.is_empty()
    {
        let names: Vec<String> = later
            .iter()
            .filter_map(|next| next["chooseFrom"]["query"].as_str())
            .map(|query| format!("\"{query}\""))
            .collect();
        let detail = card["detail"].as_str().unwrap_or_default();
        card["detail"] = json!(format!(
            "{detail} Then I'll ask about {}.",
            names.join(" and ")
        ));
    }
    Done::Executed(card)
}

/// The turn of a step that was agreed to, kept as `submit` keeps one, unless the conversation was forgotten meanwhile.
fn keep_turn(
    turns: &Mutex<Vec<Turn>>,
    run: &Run,
    request: u64,
    intent: Intent,
    context: Option<Value>,
) {
    let recent = lock(run.recent);
    if recent.cleared() != run.conversation {
        return;
    }
    let turn = Turn {
        command_id: Some(intent.id.to_string()),
        slots: model::unheld(intent).slots,
        context: context.unwrap_or_default(),
        at: run.context.now,
        request,
    };
    let mut kept = lock(turns);
    let place = kept.partition_point(|earlier| earlier.request <= request);
    kept.insert(place, turn);
    let extra = kept.len().saturating_sub(MAX_TURNS);
    kept.drain(..extra);
}

/// The one card that takes the question's place. A further question (to shut down, to force an app to close) keeps its
/// buttons; so does the question which app was meant (`asked`), or any card with buttons, which then says what else was
/// done.
fn one_card(mut cards: Vec<Value>, asked: Option<Value>, run: &Run) -> Option<Value> {
    if let Some(question) = cards.iter().find(|card| card["kind"] == "confirm") {
        return Some(question.clone());
    }
    if cards.len() <= 1 {
        return cards.pop();
    }
    let buttons = asked.or_else(|| {
        cards
            .iter()
            .find(|card| card["actions"].is_array())
            .cloned()
    });
    if let Some(mut card) = buttons {
        let others = titles(cards.iter().filter(|other| other["id"] != card["id"]));
        if !others.is_empty() {
            let detail = card["detail"].as_str().unwrap_or_default();
            card["detail"] = json!(format!("{others}. {detail}"));
        }
        return Some(card);
    }
    let tone = ["error", "warning"]
        .into_iter()
        .find(|tone| cards.iter().any(|card| card["tone"] == *tone))
        .unwrap_or("success");
    let icon = if tone == "success" { "check" } else { tone };
    let card = run.status(tone, icon, "Done", Some(&titles(cards.iter())));
    Some(card)
}

fn titles<'c>(cards: impl Iterator<Item = &'c Value>) -> String {
    let titles: Vec<&str> = cards.filter_map(|card| card["title"].as_str()).collect();
    titles.join(". ")
}

fn changed(result: Result<(), SystemError>) -> Done {
    match result {
        Ok(()) => Done::Executed(None),
        Err(error) => Done::Failed(error.message),
    }
}

fn force_close(name: &str, targets: &[RunningProcess], run: &Run) -> Done {
    let ended: Vec<&RunningProcess> = targets
        .iter()
        .filter(|target| may_end(&target.name))
        .collect();
    if ended.is_empty() {
        return Done::Failed(format!(
            "{name} is part of the system, so it can't be force closed."
        ));
    }
    let mut failed: Vec<&str> = Vec::new();
    for target in ended {
        if run.ticket.ended() {
            return Done::Stopped;
        }
        // Read-only mode may be switched on while programs are ended: no more are then.
        if (run.read_only)() {
            return Done::Failed("Read-only mode is on, so nothing more was closed.".to_string());
        }
        if run.platform.end_process(target).is_err() {
            failed.push(&target.name);
        }
    }
    if failed.is_empty() {
        Done::Executed(None)
    } else {
        Done::Failed(format!("The system would not end {}.", failed.join(", ")))
    }
}

pub(super) enum Done {
    /// The card that takes the question's place, instead of "Done".
    Executed(Option<Value>),
    Failed(String),
    Stopped,
}

impl Run<'_> {
    /// Asked again for a yes once what it changes is held, right before the change: it may have waited for it while the
    /// user pressed Esc or switched read-only mode on.
    pub(super) fn refused_yes(&self) -> Option<Done> {
        if self.ticket.ended() {
            return Some(Done::Stopped);
        }
        (self.read_only)().then(|| Done::Failed(READ_ONLY.to_string()))
    }

    /// `refused_yes` for one step of a model's: one that only looks something up is done in read-only mode too.
    fn refused_step(&self, id: &str, slots: &Value) -> Option<Done> {
        if changes(id, slots) {
            self.refused_yes()
        } else {
            self.ticket.ended().then_some(Done::Stopped)
        }
    }
}

struct Entry {
    id: String,
    expires: i64,
    pending: Pending,
    /// The ticket it is being run with: no stop or new question drops it until it is answered.
    running: Option<Ticket>,
    /// The countdown card, while the countdown runs.
    counting: Option<Value>,
    /// Something waits out the countdown.
    waited: bool,
    /// The answer that the button got, and when.
    done: Option<(i64, Value)>,
}

/// What a yes finds.
enum Found {
    Unknown,
    Answered(Value),
    Running,
    Run(Pending),
}

#[derive(Default)]
pub struct Confirmations {
    entries: Vec<Entry>,
    /// The folder of Guardian's audit log, where what happens to a question is written.
    audit: Option<PathBuf>,
}

impl Confirmations {
    pub fn audited(folder: PathBuf) -> Self {
        Self {
            audit: Some(folder),
            ..Self::default()
        }
    }

    pub fn ask(&mut self, id: String, now: i64, pending: Pending) {
        self.drop_stale(now);
        note_confirmation(self.audit.as_deref(), &pending, Confirmation::Asked);
        self.entries.push(Entry {
            id,
            expires: now + TTL_MS,
            pending,
            running: None,
            counting: None,
            waited: false,
            done: None,
        });
    }

    fn drop_stale(&mut self, now: i64) {
        let log = self.audit.as_deref();
        self.entries.retain(|entry| match &entry.done {
            Some((at, _)) => now - at < KEPT_MS,
            None => {
                let open = entry.running.is_some() || now < entry.expires;
                if !open {
                    note_confirmation(log, &entry.pending, Confirmation::Expired);
                }
                open
            }
        });
    }

    fn take(&mut self, id: &str, now: i64, ticket: &Ticket) -> Found {
        self.drop_stale(now);
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return Found::Unknown;
        };
        if let Some((_, answer)) = &entry.done {
            return Found::Answered(answer.clone());
        }
        if let Some(card) = &entry.counting {
            return Found::Answered(json!({ "status": "countdown", "card": card }));
        }
        if entry.running.is_some() {
            return Found::Running;
        }
        if !note_confirmation(
            self.audit.as_deref(),
            &entry.pending,
            Confirmation::Approved,
        ) {
            let answer = json!({ "status": "failed",
                "message": "It couldn't be written down first, so nothing was done." });
            entry.done = Some((now, answer.clone()));
            return Found::Answered(answer);
        }
        entry.running = Some(ticket.clone());
        Found::Run(entry.pending.clone())
    }

    /// The ticket to wait out the countdown of `id` on, given once however often the yes is given: the one that Cancel
    /// ends, whichever press claims it.
    pub fn claim_countdown(&mut self, id: &str) -> Option<Ticket> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == id && entry.counting.is_some())?;
        if std::mem::replace(&mut entry.waited, true) {
            return None;
        }
        entry.running.clone()
    }

    /// The countdown of `id` begins; its card is what a second yes gets.
    fn count(&mut self, id: &str, card: &Value) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.counting = Some(card.clone());
        }
    }

    /// What the countdown of `id` was for, once it is over; none when it was cancelled.
    fn counted(&mut self, id: &str) -> Option<Pending> {
        let entry = self.entries.iter_mut().find(|entry| entry.id == id)?;
        entry.counting.take().map(|_| entry.pending.clone())
    }

    fn answered(&mut self, id: &str, now: i64, answer: &Value) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            note_confirmation(
                self.audit.as_deref(),
                &entry.pending,
                Confirmation::answered(answer),
            );
            entry.running = None;
            entry.done = Some((now, answer.clone()));
        }
    }

    /// Whether a question waits for a yes, or a countdown or an action that was agreed to runs.
    pub fn waiting(&self, now: i64) -> bool {
        self.entries.iter().any(|entry| {
            entry.done.is_none()
                && (entry.running.is_some() || entry.counting.is_some() || now < entry.expires)
        })
    }

    /// Drops the question `id`, or all of them, and ends the run of one that is being run; how many that was.
    pub fn cancel(&mut self, id: Option<&str>) -> usize {
        let why = if id.is_some() {
            Confirmation::Declined
        } else {
            Confirmation::Withdrawn
        };
        self.cancel_if(why, |entry| id.is_none_or(|id| entry.id == id))
    }

    /// The bar was put away, and its Cancel with it: a shutdown, restart or sleep that waits, counts down or runs is off.
    pub fn disarm_power(&mut self) -> usize {
        self.cancel_if(Confirmation::Withdrawn, |entry| {
            matches!(entry.pending, Pending::Power(_))
        })
    }

    fn cancel_if(&mut self, why: Confirmation, chosen: impl Fn(&Entry) -> bool) -> usize {
        let mut cancelled = 0;
        let log = self.audit.as_deref();
        self.entries.retain(|entry| {
            if entry.done.is_some() || !chosen(entry) {
                return true;
            }
            cancelled += 1;
            // What a running one has not done yet, it does not do. A countdown ends with it.
            let runs_on = entry.running.as_ref().is_some_and(|ticket| {
                ticket.cancel();
                entry.counting.is_none()
            });
            if !runs_on {
                note_confirmation(log, &entry.pending, why);
            }
            runs_on
        });
        cancelled
    }
}

/// The yes: the action runs once, outside the lock so that a stop is heard while it runs, unless the question expired,
/// read-only mode is on by now or the user stopped it. A second yes gets the same answer. `assistant:confirm`'s answer.
/// The machine's ticket is `Stops::confirmed`'s. A power action is answered with its countdown: `counted_down` does it.
pub fn confirm(id: &str, machine: &Machine) -> Value {
    let lock = || {
        machine
            .confirms
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    let now = machine.now;
    let started = Instant::now();
    let pending = loop {
        let found = lock().take(id, now, machine.ticket);
        match found {
            Found::Unknown => return json!({ "status": "unknown" }),
            Found::Answered(answer) => return answer,
            Found::Run(pending) => break pending,
            Found::Running if started.elapsed() < Duration::from_secs(30) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Found::Running => return json!({ "status": "unknown" }),
        }
    };
    if let Pending::Power(action) = pending
        && !machine.ticket.ended()
        && !(machine.read_only_now)()
    {
        let words = action.words();
        let context = right_now(machine);
        let card = machine
            .run(&context, machine.read_only_now, &Value::Null)
            .card(
                "countdown",
                json!({ "confirmId": id, "action": words.action, "title": words.counting,
                    "detail": words.detail(), "startedAt": now,
                    "endsAt": now + COUNTDOWN_SECONDS * 1000 }),
            );
        lock().count(id, &card);
        return json!({ "status": "countdown", "card": card });
    }
    carry_out(id, &pending, machine)
}

/// The countdown of `id` is over: what was agreed to is done, unless it was cancelled meanwhile. The card that takes the
/// countdown's place.
pub fn counted_down(id: &str, machine: &Machine) -> Value {
    let context = right_now(machine);
    let run = machine.run(&context, machine.read_only_now, &Value::Null);
    let pending = machine
        .confirms
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .counted(id);
    let Some(pending) = pending else {
        return run.status("neutral", "stop", "Cancelled", None);
    };
    let answer = carry_out(id, &pending, machine);
    let message = answer["message"].as_str();
    match answer["status"].as_str() {
        Some("executed") if answer["card"].is_object() => answer["card"].clone(),
        Some("executed") => run.status("success", "check", "Done", None),
        Some("failed") => run.status("error", "error", "That did not work", message),
        _ => run.status("neutral", "stop", "Stopped", message),
    }
}

/// What a button's action is run with: no words of a request.
fn right_now<'a>(machine: &Machine<'a>) -> Context<'a> {
    Context {
        now: machine.now,
        zone: machine.zone,
        heard: false,
        turns: &[],
    }
}

/// Does what was agreed to and keeps the answer.
fn carry_out(id: &str, pending: &Pending, machine: &Machine) -> Value {
    let context = right_now(machine);
    let settings = match pending {
        Pending::Steps { settings, .. } => settings,
        _ => &Value::Null,
    };
    let run = machine.run(&context, machine.read_only_now, settings);
    let private_session = (machine.private_now)();
    lock(machine.clipboard).set_private(private_session);
    let before = machine.revisions();
    let done = if machine.ticket.ended() {
        Done::Stopped
    } else if (machine.read_only_now)() && pending.changes() {
        Done::Failed(READ_ONLY.to_string())
    } else {
        pending.run(&run, machine.turns)
    };
    // "copy that" after a model in the cloud answered means that answer.
    if let (Pending::Write(job), Done::Executed(Some(card))) = (pending, &done) {
        writing::answered(job, card, machine);
    }
    let answer = match done {
        Done::Executed(card) => {
            let card = if machine.keep(before) {
                card
            } else {
                Some(run.not_saved_card())
            };
            match card {
                Some(card) => json!({ "status": "executed", "card": card }),
                None => json!({ "status": "executed" }),
            }
        }
        Done::Failed(reason) => json!({
            "status": "failed",
            "message": format!("I couldn't {}. {reason}", pending.phrase()),
        }),
        Done::Stopped => json!({ "status": "stopped", "message": pending.stopped() }),
    };
    machine
        .confirms
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .answered(id, machine.now, &answer);
    answer
}
