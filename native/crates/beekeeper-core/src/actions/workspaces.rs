//! Workspaces (`commands/tools/workspace.ts`, `hive/tools/workspaces`): a name for a few apps, files and web pages that
//! are opened together, while "Start workspaces" is on in Settings > Tools. Starting, replacing and deleting one are
//! asked about first and nothing is ever closed. Their names and what they hold keep to this PC.

use std::collections::HashSet;
use std::slice;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::files::{code_span, shown};
use super::store::{self, Revisions};
use super::{Done, Outcome, Pending, Run, answer, count, lock, sentence};
use crate::apps::{
    InstalledApp, Named, app_named, name_of_program, program_identity, program_name_of_file,
    same_program,
};
use crate::arrange::{self, Monitor, State, Window};
use crate::commands;
use crate::scroll::engine::Area;
use crate::security::safe_url;
use crate::workspaces::{self, Item, MAX_NAME, MAX_WORKSPACES, Workspace};

/// How often, and how many times, a window that a program is opening is looked for before it is given up on.
const WINDOW_POLL: Duration = Duration::from_millis(500);
const WINDOW_POLLS: u32 = 20;
/// The longest name of an app, and path or address, that a line shows.
const SHOWN_APP: usize = 60;
const SHOWN_ADDRESS: usize = 120;

/// Why a workspace was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotKept {
    Unreadable,
    /// Another has its name.
    Exists,
    TooMany,
}

/// The workspaces that are kept (`workspaces.json`), and what starting one needs.
#[derive(Debug, Default)]
pub struct WorkspaceBook {
    list: Vec<Workspace>,
    revisions: Revisions,
    unreadable: bool,
    /// Moves on when what a question was asked under changes: its yes opens nothing then.
    session: u64,
    /// The number of the last start, whose windows are put back together.
    starts: u64,
    /// One workspace is started at a time.
    turn: Arc<Mutex<()>>,
}

impl WorkspaceBook {
    /// The book of the app's `workspaces.json`. An error: the text is not such a file (the app puts it aside and starts
    /// with none).
    pub fn load(text: &str) -> Result<Self, String> {
        const NOT_ONE: &str = "Unsupported file";
        let document: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let entries = document["workspaces"].as_array().ok_or(NOT_ONE)?;
        let plain = document.as_object().is_some_and(|object| object.len() == 2);
        if !plain || document["version"].as_f64() != Some(1.0) || entries.len() > MAX_WORKSPACES {
            return Err(NOT_ONE.into());
        }
        let list = entries
            .iter()
            .map(Workspace::read)
            .collect::<Option<Vec<_>>>()
            .ok_or(NOT_ONE)?;
        let ids: HashSet<String> = list.iter().map(|one| one.id.to_lowercase()).collect();
        let names: HashSet<String> = list
            .iter()
            .map(|one| workspaces::name_key(&one.name))
            .collect();
        if ids.len() != list.len() || names.len() != list.len() {
            return Err(NOT_ONE.into());
        }
        Ok(Self {
            list,
            ..Self::default()
        })
    }

    /// For a file that is there and cannot be read: nothing is changed or written, and the command says why.
    pub fn unreadable() -> Self {
        Self {
            unreadable: true,
            ..Self::default()
        }
    }

    pub fn readable(&self) -> bool {
        !self.unreadable
    }

    /// The text of the file.
    pub fn dump(&self) -> String {
        store::write(
            "workspaces",
            self.list.iter().map(Workspace::to_json).collect(),
        )
    }

    /// Goes up at every change.
    pub fn revision(&self) -> u64 {
        self.revisions.current()
    }

    /// The file to write and its revision, when something changed since `saved`.
    pub fn unsaved(&self) -> Option<(u64, String)> {
        self.revisions
            .pending()
            .map(|revision| (revision, self.dump()))
    }

    /// That revision is on the disk now.
    pub fn saved(&mut self, revision: u64) {
        self.revisions.saved(revision);
    }

    pub fn list(&self) -> &[Workspace] {
        &self.list
    }

    /// What questions and starts belong to.
    pub fn session(&self) -> u64 {
        self.session
    }

    /// Workspaces were switched off, read-only mode was switched on, or a private session began or ended: a question
    /// asked before opens and keeps nothing.
    pub fn halt(&mut self) {
        self.session += 1;
    }

    /// Keeps a workspace, in the place of the one with its id: whether it took one's place.
    pub fn keep(&mut self, workspace: Workspace) -> Result<bool, NotKept> {
        if self.unreadable {
            return Err(NotKept::Unreadable);
        }
        let key = workspaces::name_key(&workspace.name);
        if self
            .list
            .iter()
            .any(|one| one.id != workspace.id && workspaces::name_key(&one.name) == key)
        {
            return Err(NotKept::Exists);
        }
        let replaced = match self.list.iter().position(|one| one.id == workspace.id) {
            Some(at) => {
                self.list[at] = workspace;
                true
            }
            None if self.list.len() >= MAX_WORKSPACES => return Err(NotKept::TooMany),
            None => {
                self.list.push(workspace);
                false
            }
        };
        self.revisions.changed();
        Ok(replaced)
    }

    fn remove(&mut self, id: &str) -> Option<Workspace> {
        let at = self.list.iter().position(|one| one.id == id)?;
        self.revisions.changed();
        Some(self.list.remove(at))
    }
}

pub(super) fn workspace(slots: &Value, run: &Run) -> Outcome {
    let name = slots["name"].as_str().unwrap_or_default();
    match slots["action"].as_str() {
        Some("list") => list(run),
        Some("show") => show(name, run),
        Some("start") => start(name, slots["said"].as_str().unwrap_or_default(), run),
        Some("capture") => capture(name, run),
        Some("delete") => delete(name, run),
        _ => run.crashed(),
    }
}

/// What is kept and the session, while the file can be read.
fn kept(run: &Run) -> Option<(Vec<Workspace>, u64)> {
    let book = lock(run.workspaces);
    book.readable()
        .then(|| (book.list().to_vec(), book.session()))
}

fn list(run: &Run) -> Outcome {
    if run.tools["workspaces"] != true {
        return off(run);
    }
    let Some((all, _)) = kept(run) else {
        return locked(run);
    };
    if all.is_empty() {
        let detail = "Say “save my windows as writing”.";
        let card = run.status("neutral", "app", "No workspaces yet", Some(detail));
        return private(vec![card], "You have no workspaces yet.");
    }
    let rows: Vec<String> = all
        .iter()
        .enumerate()
        .map(|(at, one)| {
            let name = code_span(&shown(&one.name, MAX_NAME));
            let things = count(one.items.len() as u64, "thing");
            format!("{}. {name} · {things}", at + 1)
        })
        .collect();
    let example = all
        .iter()
        .find(|one| workspaces::is_sayable(&one.name))
        .map(|one| format!("Say “start my {} workspace”.", shown(&one.name, MAX_NAME)));
    let cards = vec![
        run.status("success", "app", "Your workspaces", example.as_deref()),
        run.card(
            "text",
            json!({
                "markdown": rows.join("\n"),
                "announce": format!("Your workspaces, {}.", all.len()),
            }),
        ),
    ];
    let said = if all.len() == 1 {
        "Your workspace is on the screen."
    } else {
        "Your workspaces are on the screen."
    };
    private(cards, said)
}

fn show(name: &str, run: &Run) -> Outcome {
    if run.tools["workspaces"] != true {
        return off(run);
    }
    let Some((all, _)) = kept(run) else {
        return locked(run);
    };
    let Some(found) = workspaces::lookup(&all, name) else {
        return unknown(name, &all, run);
    };
    let title = format!("The {} workspace", shown(&found.name, MAX_NAME));
    let things = count(found.items.len() as u64, "thing");
    let actions = workspaces::is_sayable(&found.name).then(|| {
        let text = format!("start my {} workspace", found.name);
        json!([{ "type": "command", "label": "Start it", "text": text }])
    });
    let items = run.card(
        "text",
        json!({
            "markdown": item_rows(&found.items),
            "announce": format!("{title}, {things}."),
            "actions": actions,
        }),
    );
    let detail = format!("{things}; nothing is closed.");
    let header = run.status("neutral", "app", &title, Some(&detail));
    private(vec![header, items], "It is on the screen.")
}

fn start(name: &str, said: &str, run: &Run) -> Outcome {
    // With workspaces off, or none called so, the words may be about an app ("open citrix workspace").
    if run.tools["workspaces"] != true {
        return hand_on(said, off(run), run);
    }
    let Some((all, session)) = kept(run) else {
        return locked(run);
    };
    let Some(found) = workspaces::lookup(&all, name) else {
        return hand_on(said, unknown(name, &all, run), run);
    };
    let name = shown(&found.name, MAX_NAME);
    let things = count(found.items.len() as u64, "thing");
    let preview = run.card(
        "text",
        json!({
            "markdown": item_rows(&found.items),
            "announce": format!("The {name} workspace opens {things}."),
        }),
    );
    let pending = Pending::StartWorkspace {
        workspace: found.clone(),
        session,
    };
    let title = format!("Start the {name} workspace?");
    let detail = format!("{things}; nothing is closed.");
    let mut asked = ask(run, pending, "workspace", &title, &detail, "Start it");
    if !asked.cards.is_empty() {
        asked.cards.insert(0, preview);
    }
    asked
}

fn capture(name: &str, run: &Run) -> Outcome {
    if run.tools["workspaces"] != true {
        return off(run);
    }
    // Which programs are open is a record of what was done: a private session keeps none.
    if (run.private_now)() {
        return private_session(run);
    }
    if !run.arrange_on {
        return windows_off(run);
    }
    // A name that the kept file could not hold as it is would set the whole list aside at the next start.
    if !workspaces::is_sayable(name) || workspaces::kept_name(name).is_none() {
        let detail = "Use letters and numbers.";
        return told(run, "warning", "info", "I can't use that name", detail);
    }
    let Some((all, session)) = kept(run) else {
        return locked(run);
    };
    if let Some(found) = workspaces::find(&all, name) {
        let title = format!("Replace the {} workspace?", shown(&found.name, MAX_NAME));
        let pending = Pending::ReplaceWorkspace {
            workspace: found.clone(),
            session,
        };
        let detail = "The windows open now take its place.";
        return ask(run, pending, "workspace", &title, detail, "Replace it");
    }
    match capture_now(name, None, session, run) {
        Ok(card) => Outcome {
            cards: vec![card],
            speech: Some("Saved.".to_string()),
            auto_close_ms: Some(4000),
            keeps_here: true,
            ..Outcome::default()
        },
        Err(why) => why,
    }
}

/// The person's own list: they may delete from it whatever the switch and read-only mode say.
fn delete(name: &str, run: &Run) -> Outcome {
    let Some((all, _)) = kept(run) else {
        return locked(run);
    };
    let Some(found) = workspaces::lookup(&all, name) else {
        return unknown(name, &all, run);
    };
    let title = format!("Delete the {} workspace?", shown(&found.name, MAX_NAME));
    let pending = Pending::DeleteWorkspace {
        id: found.id.clone(),
    };
    let detail = "Your apps and files stay.";
    ask(
        run,
        pending,
        "workspace-delete",
        &title,
        detail,
        "Delete it",
    )
}

/// A question about a workspace, whose yes is no danger.
fn ask(
    run: &Run,
    pending: Pending,
    action: &str,
    title: &str,
    detail: &str,
    label: &str,
) -> Outcome {
    let mut asked = run.ask_first(
        pending,
        action,
        title,
        Some(detail),
        label,
        title.to_string(),
    );
    if let Some(question) = asked.cards.first_mut() {
        question["danger"] = json!(false);
        asked.keeps_here = true;
    }
    asked
}

/// Words that may be about an app go where they would without this command, and what the workspaces have to say follows
/// when nothing came of that (`handOn.ts`).
fn hand_on(said: &str, ours: Outcome, run: &Run) -> Outcome {
    let Some(other) = commands::parse_without(said, run.context, "workspace") else {
        return ours;
    };
    let mut theirs = answer(said, Some(&other), run);
    // A question that it asked (which app was meant) is still its own when a button of it is pressed.
    if let Some(context) = theirs.context.as_mut().and_then(Value::as_object_mut) {
        context.insert("handedOnBy".to_string(), json!("workspace"));
    }
    let failed = theirs
        .cards
        .iter()
        .any(|card| card["tone"] == "warning" || card["tone"] == "error");
    if failed {
        theirs.cards.extend(ours.cards);
        theirs.keeps_here |= ours.keeps_here;
    }
    theirs
}

/// What keeping the windows does not go past: Esc, read-only mode, a switch turned off or a private session.
fn capture_gate(run: &Run) -> Option<Outcome> {
    run.refused_now().or_else(|| {
        if !(run.switch_on)("workspaces") {
            Some(off(run))
        } else if !(run.switch_on)("windows") {
            Some(windows_off(run))
        } else {
            (run.private_now)().then(|| private_session(run))
        }
    })
}

/// Keeps the windows that are open as the workspace `name`, or in the place of the one that was agreed to (`capture` of
/// service.ts): the card that says what was kept, or why nothing was.
fn capture_now(
    name: &str,
    replacing: Option<&Workspace>,
    session: u64,
    run: &Run,
) -> Result<Value, Outcome> {
    if let Some(stop) = capture_gate(run) {
        return Err(stop);
    }
    let desktop = run
        .platform
        .desktop()
        .map_err(|error| run.failure("look at your windows", &error))?;
    let windows: Vec<(&str, Area)> = desktop
        .windows
        .iter()
        .filter(|window| window.state != State::Minimized)
        .map(|window| (window.app.as_str(), window.frame))
        .collect();
    let mut items = workspaces::captured(&windows, &desktop.monitors);
    if items.is_empty() {
        let (title, detail) = ("There is no window to keep", "Open your programs first.");
        return Err(told(run, "warning", "info", title, detail));
    }
    let left = workspaces::left_out(&windows, &items);
    // Each program is kept by the name that the person knows its app by, when that name opens it again.
    let apps = run.platform.installed_apps().unwrap_or_default();
    let started = |app: &InstalledApp| run.platform.app_started(app);
    for item in &mut items {
        if run.ticket.ended() {
            return Err(Outcome::default());
        }
        if let Item::App { app, .. } = item
            && let Some(known) = name_of_program(app, &apps, &started)
            && let Some(fitting) = workspaces::app_name(&known)
        {
            *app = fitting.to_string();
        }
    }
    let mut book = lock(run.workspaces);
    // Looking took a moment, and so may the book.
    if let Some(stop) = capture_gate(run) {
        return Err(stop);
    }
    if !book.readable() {
        return Err(locked(run));
    }
    if book.session() != session || replacing.is_some_and(|old| !book.list().contains(old)) {
        return Err(changed(run));
    }
    let (id, kept_name) = match replacing {
        Some(old) => (old.id.clone(), old.name.clone()),
        None => (new_id(run), name.trim().to_string()),
    };
    let workspace = Workspace {
        id,
        name: kept_name,
        items,
    };
    let replaced = book
        .keep(workspace.clone())
        .map_err(|why| not_kept(run, why))?;
    drop(book);
    Ok(saved_card(run, &workspace, replaced, left))
}

/// An id as the app's file holds them, a UUID, made from an id of this app and the time.
fn new_id(run: &Run) -> String {
    let digest = Sha256::digest(format!("{} {}", (run.new_id)(), run.context.now));
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn saved_card(run: &Run, workspace: &Workspace, replaced: bool, left: usize) -> Value {
    let done = if replaced { "Replaced" } else { "Saved" };
    let title = format!("{done} the {} workspace", shown(&workspace.name, MAX_NAME));
    let mut held: Vec<String> = workspace
        .items
        .iter()
        .map(|item| workspaces::describe(item, |name| shown(name, SHOWN_APP)))
        .collect();
    if left > 0 {
        held.push(format!("{left} more did not fit"));
    }
    let detail = format!("{}.", held.join("; "));
    run.status("success", "check", &title, Some(&detail))
}

/// What each thing of a workspace is, numbered in the order in which they open.
fn item_rows(items: &[Item]) -> String {
    let rows: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let line = match item {
                Item::App { .. } => {
                    workspaces::describe(item, |name| code_span(&shown(name, SHOWN_APP)))
                }
                Item::File { path } => {
                    format!("the file {}", code_span(&shown(path, SHOWN_ADDRESS)))
                }
                Item::Url { url } => {
                    let address = workspaces::address_of(url);
                    format!("the page {}", code_span(&shown(&address, SHOWN_ADDRESS)))
                }
            };
            format!("{}. {line}", at + 1)
        })
        .collect();
    rows.join("\n")
}

/// An answer that names workspaces or what they hold: it keeps to this PC.
fn private(cards: Vec<Value>, speech: &str) -> Outcome {
    Outcome {
        cards,
        speech: Some(speech.to_string()),
        keeps_here: true,
        ..Outcome::default()
    }
}

/// A card that says why nothing was done, and its title said.
fn told(run: &Run, tone: &str, icon: &str, title: &str, detail: &str) -> Outcome {
    Outcome {
        cards: vec![run.status(tone, icon, title, Some(detail))],
        speech: Some(format!("{title}.")),
        ..Outcome::default()
    }
}

fn off(run: &Run) -> Outcome {
    let detail = "Turn them on in Settings > Tools.";
    told(run, "neutral", "settings", "Workspaces are off", detail)
}

fn windows_off(run: &Run) -> Outcome {
    let detail = "Turn it on in Settings > Tools.";
    let title = "Arranging windows is off";
    told(run, "neutral", "settings", title, detail)
}

fn private_session(run: &Run) -> Outcome {
    let detail = "I keep no note of open programs in it.";
    told(run, "neutral", "lock", "A private session is on", detail)
}

fn locked(run: &Run) -> Outcome {
    let detail = "Another program holds the file.";
    let title = "Your workspaces can't be read";
    told(run, "warning", "warning", title, detail)
}

fn changed(run: &Run) -> Outcome {
    let title = "That changed after you asked";
    told(run, "warning", "info", title, "Ask again.")
}

fn gone(run: &Run) -> Outcome {
    let title = "That workspace is gone";
    told(run, "warning", "info", title, "It was deleted.")
}

fn not_kept(run: &Run, why: NotKept) -> Outcome {
    match why {
        NotKept::Unreadable => locked(run),
        NotKept::Exists => {
            let title = "That name is taken";
            told(run, "warning", "info", title, "Ask again to replace it.")
        }
        NotKept::TooMany => {
            let title = format!("You have {MAX_WORKSPACES} workspaces");
            told(run, "warning", "info", &title, "Delete one first.")
        }
    }
}

fn unknown(name: &str, all: &[Workspace], run: &Run) -> Outcome {
    let mut names: Vec<String> = all
        .iter()
        .take(5)
        .map(|one| shown(&one.name, MAX_NAME))
        .collect();
    let more = all.len() - names.len();
    if more > 0 {
        names.push(format!("{more} more"));
    }
    let detail = if names.is_empty() {
        "Say “save my windows as” and a name.".to_string()
    } else {
        format!("Yours: {}.", names.join(", "))
    };
    let title = format!("No workspace called {}", shown(name, MAX_NAME));
    let card = run.status("warning", "search", &title, Some(&detail));
    private(vec![card], "I do not have a workspace by that name.")
}

/// What a yes comes to when nothing is done: the card that says why, in the question's place.
fn said_instead(why: Outcome) -> Done {
    why.cards
        .into_iter()
        .next()
        .map_or(Done::Stopped, |card| Done::Executed(Some(card)))
}

/// The yes to starting it: what was shown, and only while nothing has changed since.
pub(super) fn start_asked(asked: &Workspace, session: u64, run: &Run) -> Done {
    let turn = Arc::clone(&lock(run.workspaces).turn);
    let _one = lock(&turn);
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    if !(run.switch_on)("workspaces") {
        return said_instead(off(run));
    }
    let group = {
        let mut book = lock(run.workspaces);
        if !book.readable() {
            return said_instead(locked(run));
        }
        match book.list().iter().find(|one| one.id == asked.id) {
            None => return said_instead(gone(run)),
            Some(kept) if kept != asked || book.session() != session => {
                return said_instead(changed(run));
            }
            Some(_) => {}
        }
        book.starts += 1;
        book.starts
    };
    let (opened, wanted) = open_all(&asked.items, session, run);
    let placed = place_all(&wanted, session, group, run);
    let halt = halted(session, run);
    Done::Executed(Some(started_card(
        asked, &opened, &wanted, &placed, halt, run,
    )))
}

/// The yes to replacing it: only the workspace that was shown, and nothing that turned since.
pub(super) fn replace_asked(old: &Workspace, session: u64, run: &Run) -> Done {
    if let Some(refused) = run.refused_yes() {
        return refused;
    }
    match capture_now(&old.name, Some(old), session, run) {
        Ok(card) => Done::Executed(Some(card)),
        Err(why) => said_instead(why),
    }
}

/// The yes to deleting it: only a stop ends it, as read-only mode does not keep the person's own list.
pub(super) fn delete_asked(id: &str, run: &Run) -> Done {
    let mut book = lock(run.workspaces);
    if run.ticket.ended() {
        return Done::Stopped;
    }
    if !book.readable() {
        return said_instead(locked(run));
    }
    match book.remove(id) {
        Some(removed) => {
            let title = format!("Deleted the {} workspace", shown(&removed.name, MAX_NAME));
            Done::Executed(Some(run.status("success", "trash", &title, None)))
        }
        None => said_instead(gone(run)),
    }
}

/// Why a start that is under way goes no further.
#[derive(Clone, Copy)]
enum Halt {
    ReadOnly,
    Off,
    Changed,
}

fn halted(session: u64, run: &Run) -> Option<Halt> {
    if (run.read_only)() {
        Some(Halt::ReadOnly)
    } else if !(run.switch_on)("workspaces") {
        Some(Halt::Off)
    } else {
        (lock(run.workspaces).session() != session).then_some(Halt::Changed)
    }
}

/// Whether nothing more is to be done for a start.
fn over(session: u64, run: &Run) -> bool {
    run.ticket.ended() || halted(session, run).is_some()
}

/// What came of one thing of a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    Opened,
    NotFound,
    Unclear,
    Refused(&'static str),
    Failed,
    Stopped,
}

/// A window that is to be given its place: none is looked for without its program, or without knowing the windows that
/// are to be left when they were there before.
struct Wanted {
    app: String,
    slot: &'static str,
    program: Option<String>,
    before: Option<HashSet<u64>>,
}

/// Opens each thing in turn, looking at Esc, read-only mode and the switch before each (`run` of service.ts).
fn open_all(items: &[Item], session: u64, run: &Run) -> (Vec<Opening>, Vec<Wanted>) {
    let apps = run.platform.installed_apps().ok();
    let (mut opened, mut wanted) = (Vec::new(), Vec::new());
    let mut stopped = false;
    for item in items {
        stopped = stopped || over(session, run);
        if stopped {
            opened.push(Opening::Stopped);
            continue;
        }
        let (mut opening, window) = open_item(item, apps.as_deref(), session, run);
        // What did not open once it was stopped was not reached: that is no failure of its own.
        if opening != Opening::Opened && over(session, run) {
            (opening, stopped) = (Opening::Stopped, true);
        }
        wanted.extend(window);
        opened.push(opening);
    }
    (opened, wanted)
}

fn open_item(
    item: &Item,
    apps: Option<&[InstalledApp]>,
    session: u64,
    run: &Run,
) -> (Opening, Option<Wanted>) {
    match item {
        Item::App { app, slot } => open_app(app, *slot, apps, session, run),
        Item::File { path } => (open_file(path, session, run), None),
        Item::Url { url } => (open_page(url, session, run), None),
    }
}

fn open_app(
    app: &str,
    slot: Option<&'static str>,
    apps: Option<&[InstalledApp]>,
    session: u64,
    run: &Run,
) -> (Opening, Option<Wanted>) {
    let Some(apps) = apps else {
        return (Opening::Failed, None);
    };
    let started = |one: &InstalledApp| run.platform.app_started(one);
    let name = program_name_of_file(app);
    let found = match app_named(name, apps, &started) {
        Named::One(found) => found,
        Named::Unclear => return (Opening::Unclear, None),
        Named::Missing => return (Opening::NotFound, None),
    };
    let program = workspaces::window_program(&found, started(&found), app);
    // File Explorer draws the Control Panel too: only a window that was not there before it was opened is taken for its.
    let explorer = program
        .as_deref()
        .is_some_and(|program| program_identity(program) == "explorer");
    let before: Option<HashSet<u64>> = if slot.is_some() && explorer {
        let desktop = run.platform.desktop().ok();
        desktop.map(|desktop| desktop.windows.iter().map(|window| window.id).collect())
    } else {
        Some(HashSet::new())
    };
    // Finding the app took a moment.
    if over(session, run) {
        return (Opening::Stopped, None);
    }
    if run.platform.launch_app(&found).is_err() {
        return (Opening::Failed, None);
    }
    let wanted = slot.map(|slot| Wanted {
        app: name.to_string(),
        slot,
        program,
        before,
    });
    (Opening::Opened, wanted)
}

/// A file opens as a search result does: finding files on, the permission to read them, and a document or picture in the
/// user's folders.
fn open_file(path: &str, session: u64, run: &Run) -> Opening {
    const DENIED: Opening = Opening::Refused("reading files is off");
    if !(run.switch_on)("files") {
        return Opening::Refused("file search is off");
    }
    if !run.platform.may_use_files() {
        return DENIED;
    }
    let Some(target) = run.platform.user_files().may_open(path) else {
        return Opening::Refused("not a file I open");
    };
    if over(session, run) {
        return Opening::Stopped;
    }
    if !run.platform.may_use_files() {
        return DENIED;
    }
    if run.platform.open_found(&target) {
        Opening::Opened
    } else {
        Opening::Failed
    }
}

fn open_page(url: &str, session: u64, run: &Run) -> Opening {
    let Some(address) = safe_url(url).filter(|address| address.starts_with("https://")) else {
        return Opening::Refused("not a web address");
    };
    if over(session, run) {
        return Opening::Stopped;
    }
    if run.platform.open_url(&address) {
        Opening::Opened
    } else {
        Opening::Failed
    }
}

/// What came of a window's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    Placed,
    NoWindow,
    NotArranged,
    WindowsOff,
    Stopped,
}

/// Gives each window its place as the programs open them: looked for together, every half second and ten seconds in all,
/// by the program that each was started as and never by a title (`placeAll`).
fn place_all(wanted: &[Wanted], session: u64, group: u64, run: &Run) -> Vec<Placement> {
    let mut placed: Vec<Option<Placement>> = vec![None; wanted.len()];
    let mut taken: Vec<u64> = Vec::new();
    for poll in 0..=WINDOW_POLLS {
        if placed.iter().all(Option::is_some) {
            break;
        }
        let desktop = if over(session, run) {
            Err(Placement::Stopped)
        } else if !(run.switch_on)("windows") {
            Err(Placement::WindowsOff)
        } else {
            run.platform.desktop().map_err(|_| Placement::NotArranged)
        };
        let desktop = match desktop {
            Ok(desktop) => desktop,
            Err(why) => {
                for spot in &mut placed {
                    spot.get_or_insert(why);
                }
                break;
            }
        };
        for (one, spot) in wanted.iter().zip(&mut placed) {
            if spot.is_some() {
                continue;
            }
            let (Some(program), Some(before)) = (&one.program, &one.before) else {
                *spot = Some(Placement::NotArranged);
                continue;
            };
            let window = desktop.windows.iter().find(|window| {
                window.state != State::Minimized
                    && !before.contains(&window.id)
                    && !taken.contains(&window.id)
                    && same_program(program, &window.app)
            });
            if let Some(window) = window {
                taken.push(window.id);
                let monitors = &desktop.monitors;
                *spot = Some(place(window, one.slot, monitors, session, group, run));
            }
        }
        if poll < WINDOW_POLLS && placed.iter().any(Option::is_none) {
            run.platform.pause(WINDOW_POLL);
        }
    }
    placed
        .into_iter()
        .map(|spot| spot.unwrap_or(Placement::NoWindow))
        .collect()
}

fn place(
    window: &Window,
    slot: &str,
    monitors: &[Monitor],
    session: u64,
    group: u64,
    run: &Run,
) -> Placement {
    let request = json!({ "kind": "snap", "where": slot });
    let Ok(moves) = arrange::plan(&request, slice::from_ref(window), monitors) else {
        return Placement::NotArranged;
    };
    if over(session, run) {
        return Placement::Stopped;
    }
    match run.platform.arrange_together(&moves, group) {
        Ok(arranged) if arranged.fit >= moves.len() => Placement::Placed,
        Err(_) if over(session, run) => Placement::Stopped,
        _ => Placement::NotArranged,
    }
}

/// What came of starting it: what did not open or take its place, and why (`startedCard`).
fn started_card(
    workspace: &Workspace,
    opened: &[Opening],
    wanted: &[Wanted],
    placed: &[Placement],
    halt: Option<Halt>,
    run: &Run,
) -> Value {
    let missed: Vec<String> = workspace
        .items
        .iter()
        .zip(opened.iter().copied())
        .filter_map(|(item, opening)| {
            let why = match opening {
                Opening::Opened | Opening::Stopped => return None,
                Opening::NotFound => "not found",
                Opening::Unclear => "more than one app",
                Opening::Refused(why) => why,
                Opening::Failed => "would not open",
            };
            let who = match item {
                Item::App { app, .. } => shown(program_name_of_file(app), SHOWN_APP),
                _ => workspaces::describe(item, |name| shown(name, SHOWN_APP)),
            };
            Some(format!("{who} ({why})"))
        })
        .collect();
    let unplaced: Vec<&str> = wanted
        .iter()
        .zip(placed)
        .filter(|(_, spot)| matches!(spot, Placement::NoWindow | Placement::NotArranged))
        .map(|(one, _)| one.app.as_str())
        .collect();
    let mut notes = Vec::new();
    if opened.contains(&Opening::Stopped) || placed.contains(&Placement::Stopped) {
        let why = match halt {
            Some(Halt::ReadOnly) => "read-only mode stopped it",
            Some(Halt::Off) => "workspaces were turned off",
            Some(Halt::Changed) | None => "stopped before the end",
        };
        notes.push(why.to_string());
    }
    if !missed.is_empty() {
        notes.push(format!("not opened: {}", missed.join(", ")));
    }
    if !unplaced.is_empty() {
        notes.push(format!("not placed: {}", unplaced.join(", ")));
    }
    if placed.contains(&Placement::WindowsOff) {
        notes.push("windows stayed, as arranging is off".to_string());
    }
    let detail = sentence(&notes);
    let name = shown(&workspace.name, MAX_NAME);
    let done = opened.iter().filter(|&&one| one == Opening::Opened).count();
    let reached = opened.iter().any(|&one| one != Opening::Stopped);
    let all = opened.len();
    let (tone, icon, title) = match done {
        0 if !reached && halt.is_none() => ("neutral", "stop", "Nothing was opened".to_string()),
        0 if !reached => ("warning", "warning", "Nothing was opened".to_string()),
        0 => (
            "warning",
            "warning",
            format!("Could not open the {name} workspace"),
        ),
        done if done == all && detail.is_none() => {
            ("success", "check", format!("Opened the {name} workspace"))
        }
        done if done == all => ("warning", "warning", format!("Opened the {name} workspace")),
        done => (
            "warning",
            "warning",
            format!("Opened {done} of {all} in {name}"),
        ),
    };
    run.status(tone, icon, &title, detail.as_deref())
}
