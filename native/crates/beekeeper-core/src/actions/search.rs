//! "Search everything" (`commands/tools/searchEverything.ts`, `hive/tools/search`): one look through the places that are
//! switched on in Settings > Tools, on this PC only. Nothing is indexed, kept or sent, and what is found keeps to this PC.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use serde_json::{Value, json};

use super::files::{code_span, rows, shown};
use super::{Outcome, Run, lock, sentence};
use crate::apps::rank_apps;
use crate::commands::{self, Context, Intent};
use crate::file_query::{MAX_WORDS, Query};
use crate::file_search::{FoundFile, Limits};
use crate::workspaces;

/// The most that is shown of each place.
const SHOWN: usize = 5;
/// The longest that the files are looked through.
const FILES_TIME: Duration = Duration::from_secs(5);
/// An app is a hit only when its name is this close to the words.
const APP_SCORE: f64 = 0.75;
const HISTORY_LOOKED: usize = 200;
/// What the history says of an answer, which holds the user's own things.
const SUMMARY: &str = "Searched your things";
/// Asked of these, a request is never a hit: they are the searches themselves.
const NEVER_FROM_HISTORY: [&str; 2] = ["search-everything", "clipboard-history"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Files,
    Notes,
    Reminders,
    History,
    Apps,
    Workspaces,
    Clipboard,
}

impl Source {
    const ALL: [Source; 7] = [
        Source::Files,
        Source::Notes,
        Source::Reminders,
        Source::History,
        Source::Apps,
        Source::Workspaces,
        Source::Clipboard,
    ];

    /// The switch of Settings > Tools that lets it be looked in.
    fn switch(self) -> &'static str {
        match self {
            Source::Files => "searchFiles",
            Source::Notes => "searchNotes",
            Source::Reminders => "searchReminders",
            Source::History => "searchHistory",
            Source::Apps => "searchApps",
            Source::Workspaces => "searchWorkspaces",
            Source::Clipboard => "searchClipboard",
        }
    }

    fn place(self) -> &'static str {
        match self {
            Source::Files => "files",
            Source::Notes => "notes",
            Source::Reminders => "reminders",
            Source::History => "past requests",
            Source::Apps => "apps",
            Source::Workspaces => "workspaces",
            Source::Clipboard => "clipboard history",
        }
    }
}

/// Why a place was not looked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    NotChosen,
    Off,
    Private,
    Denied,
    Locked,
    Failed,
}

impl Why {
    fn words(self) -> &'static str {
        match self {
            Why::NotChosen => "not chosen",
            Why::Off => "switched off",
            Why::Private => "private session",
            Why::Denied => "file access is off",
            Why::Locked => "cannot be read now",
            Why::Failed => "could not be searched",
        }
    }
}

#[derive(Default)]
struct Found {
    files: Vec<FoundFile>,
    notes: Vec<String>,
    /// With when each comes due.
    reminders: Vec<(String, i64)>,
    history: Vec<String>,
    apps: Vec<String>,
    workspaces: Vec<String>,
    /// The clipboard history can be searched, by its own command.
    clipboard: bool,
    /// Not all of the files were looked through.
    partial: bool,
    skipped: Vec<(Source, Why)>,
}

impl Found {
    fn skip(&mut self, source: Source, why: Why) {
        self.skipped.retain(|(one, _)| *one != source);
        self.skipped.push((source, why));
    }

    fn count(&self) -> usize {
        self.files.len()
            + self.notes.len()
            + self.reminders.len()
            + self.history.len()
            + self.apps.len()
            + self.workspaces.len()
    }

    /// What was not looked at and why, and what was not done, in one sentence.
    fn left_out(&self, unfinished: bool) -> Option<String> {
        let mut parts = Vec::new();
        if unfinished {
            parts.push("I only searched".to_string());
        }
        let mut by_why: Vec<(Why, Vec<&str>)> = Vec::new();
        for &(source, why) in &self.skipped {
            match by_why.iter_mut().find(|(one, _)| *one == why) {
                Some((_, places)) => places.push(source.place()),
                None => by_why.push((why, vec![source.place()])),
            }
        }
        if !by_why.is_empty() {
            let listed: Vec<String> = by_why
                .iter()
                .map(|(why, places)| format!("{} ({})", places.join(", "), why.words()))
                .collect();
            parts.push(format!("not searched: {}", listed.join("; ")));
        }
        if self.partial {
            parts.push("only some files looked at".to_string());
        }
        sentence(&parts)
    }
}

pub(super) fn search_everything(slots: &Value, run: &Run) -> Outcome {
    if slots["unclear"] == true {
        let detail = "Say “search everything for …”.";
        return told(run, "neutral", "That is about your own PC", detail);
    }
    let chosen: Vec<Source> = Source::ALL
        .into_iter()
        .filter(|source| switched_on(run, *source))
        .collect();
    if chosen.is_empty() {
        let detail = "Turn places on in Settings > Tools.";
        return told(run, "warning", "Choose where to search", detail);
    }
    let query = slots["query"].as_str().unwrap_or_default();
    let words = search_words(query);
    if words.is_empty() {
        let detail = "Say “search everything for budget”.";
        return told(run, "neutral", "What should I look for?", detail);
    }
    let Some(found) = look(&words, &chosen, run) else {
        return Outcome::default();
    };
    answered(query, found, slots["rest"] == true, run)
}

fn switched_on(run: &Run, source: Source) -> bool {
    let switch = source.switch();
    run.tools[switch] == true && (run.switch_on)(switch)
}

fn told(run: &Run, tone: &str, title: &str, detail: &str) -> Outcome {
    Outcome {
        cards: vec![run.status(tone, "search", title, Some(detail))],
        speech: Some(title.to_string()),
        ..Outcome::default()
    }
}

/// A text as words are looked for in it (`folded`): one way of writing each letter, lower case, straight apostrophes.
fn folded(text: &str) -> String {
    ComposingNormalizerBorrowed::new_nfkc()
        .normalize(text)
        .to_lowercase()
        .replace(['\u{2018}', '\u{2019}', '\u{2bc}'], "'")
}

/// The words of a request (`searchWords`).
fn search_words(query: &str) -> Vec<String> {
    let categories = CodePointMapData::<GeneralCategory>::new();
    let in_word = |c: char| {
        let category = categories.get(c);
        GeneralCategoryGroup::Letter.contains(category)
            || GeneralCategoryGroup::Mark.contains(category)
            || GeneralCategoryGroup::Number.contains(category)
    };
    folded(query)
        .split(|c: char| !in_word(c))
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        .map(str::to_string)
        .collect()
}

fn holds(text: &str, words: &[String]) -> bool {
    let text = folded(text);
    words.iter().all(|word| text.contains(word.as_str()))
}

/// What each chosen place holds of the words; none once the request was stopped.
fn look(words: &[String], chosen: &[Source], run: &Run) -> Option<Found> {
    let mut found = Found::default();
    for source in Source::ALL {
        if !chosen.contains(&source) {
            found.skip(source, Why::NotChosen);
        }
    }
    // The places that take their time first: what they gave is shown only while they may still be looked at.
    if chosen.contains(&Source::Files) {
        files(words, run, &mut found);
    }
    if chosen.contains(&Source::Apps) {
        apps(words, run, &mut found);
    }
    if run.ticket.ended() {
        return None;
    }
    let still: Vec<Source> = chosen
        .iter()
        .copied()
        .filter(|source| switched_on(run, *source))
        .collect();
    for &source in chosen {
        if !still.contains(&source) {
            found.skip(source, Why::Off);
        }
    }
    if !still.contains(&Source::Apps) {
        found.apps.clear();
    }
    if !found.files.is_empty() && !run.platform.may_use_files() {
        found.skip(Source::Files, Why::Off);
        found.files.clear();
    }
    if !still.contains(&Source::Files) {
        found.files.clear();
        found.partial = false;
    }
    for &source in &still {
        match source {
            Source::Notes => notes(words, run, &mut found),
            Source::Reminders => reminders(words, run, &mut found),
            Source::History => history(words, &still, run, &mut found),
            Source::Workspaces => kept_workspaces(words, run, &mut found),
            Source::Clipboard => clipboard(run, &mut found),
            Source::Files | Source::Apps => {}
        }
    }
    found.skipped.sort_by_key(|(source, _)| *source as u8);
    Some(found)
}

/// The names of the user's files, as the file search finds them, while it is on and the permission to read is given.
fn files(words: &[String], run: &Run, found: &mut Found) {
    if !run.files_on {
        return found.skip(Source::Files, Why::Off);
    }
    if run.files_denied {
        return found.skip(Source::Files, Why::Denied);
    }
    let deadline = Instant::now() + FILES_TIME;
    let query = Query {
        words: words.to_vec(),
        ..Query::default()
    };
    let walked = run
        .platform
        .user_files()
        .search(&query, SHOWN, Limits::default(), &|| {
            run.ticket.ended() || Instant::now() >= deadline
        });
    // No folder was looked in (none is there, or they are out of sight): that is not "nothing found".
    if walked.searched.is_empty() && walked.found.is_empty() {
        return found.skip(Source::Files, Why::Failed);
    }
    found.partial = walked.truncated || walked.unread || Instant::now() >= deadline;
    found.files = walked.found;
}

fn apps(words: &[String], run: &Run, found: &mut Found) {
    let Ok(apps) = run.platform.installed_apps() else {
        return found.skip(Source::Apps, Why::Failed);
    };
    found.apps = rank_apps(&words.join(" "), &apps, SHOWN)
        .into_iter()
        .filter(|one| one.score >= APP_SCORE)
        .map(|one| one.app.name)
        .collect();
}

fn notes(words: &[String], run: &Run, found: &mut Found) {
    let book = lock(run.notes);
    if !book.readable() {
        return found.skip(Source::Notes, Why::Locked);
    }
    found.notes = book
        .list(None, usize::MAX)
        .0
        .into_iter()
        .filter(|note| holds(&note.text, words))
        .take(SHOWN)
        .map(|note| note.text)
        .collect();
}

fn reminders(words: &[String], run: &Run, found: &mut Found) {
    let mut book = lock(run.timers);
    if !book.readable() {
        return found.skip(Source::Reminders, Why::Locked);
    }
    found.reminders = book
        .list(run.context.now)
        .into_iter()
        .filter(|one| holds(&one.label, words))
        .take(SHOWN)
        .map(|one| (one.label, one.ends_at as i64))
        .collect();
}

/// The place whose words a request of this command holds: a hit only while that place is searched.
fn kept_in(command: &str) -> Option<Source> {
    match command {
        "notes" => Some(Source::Notes),
        "reminder" | "alarm" | "timer" => Some(Source::Reminders),
        _ => None,
    }
}

fn history(words: &[String], still: &[Source], run: &Run, found: &mut Found) {
    let book = lock(run.history);
    if !book.readable() {
        return found.skip(Source::History, Why::Locked);
    }
    let (entries, _) = book.list(None, Some(HISTORY_LOOKED));
    let mut seen = HashSet::new();
    found.history = entries
        .iter()
        .filter(|entry| {
            let command = entry["commandId"].as_str().unwrap_or_default();
            !NEVER_FROM_HISTORY.contains(&command)
                && kept_in(command).is_none_or(|place| still.contains(&place))
        })
        .filter_map(|entry| entry["text"].as_str())
        .filter(|text| holds(text, words) && seen.insert(folded(text).trim().to_string()))
        .take(SHOWN)
        .map(str::to_string)
        .collect();
}

fn kept_workspaces(words: &[String], run: &Run, found: &mut Found) {
    if run.tools["workspaces"] != true || !(run.switch_on)("workspaces") {
        return found.skip(Source::Workspaces, Why::Off);
    }
    let book = lock(run.workspaces);
    if !book.readable() {
        return found.skip(Source::Workspaces, Why::Locked);
    }
    found.workspaces = book
        .list()
        .iter()
        .filter(|one| holds(&one.name, words))
        .take(SHOWN)
        .map(|one| one.name.clone())
        .collect();
}

/// The clipboard history is only offered, never read: a list of it numbers its items anew.
fn clipboard(run: &Run, found: &mut Found) {
    if run.tools["clipboardHistory"] != true || !(run.switch_on)("clipboardHistory") {
        found.skip(Source::Clipboard, Why::Off);
    } else if (run.private_now)() {
        found.skip(Source::Clipboard, Why::Private);
    } else {
        found.clipboard = true;
    }
}

/// The cards, words and list of what was found.
fn answered(query: &str, found: Found, unfinished: bool, run: &Run) -> Outcome {
    let count = found.count();
    let what = shown(query, 60);
    let title = match count {
        0 => format!("Nothing found for “{what}”"),
        1 => format!("One result for “{what}”"),
        _ => format!("{count} results for “{what}”"),
    };
    let detail = found.left_out(unfinished);
    let mut header = run.status("neutral", "search", &title, detail.as_deref());
    header["sensitive"] = json!(true);
    header["summary"] = json!(SUMMARY);
    let mut cards = vec![header];
    let clipboard = if found.clipboard {
        clipboard_button(query, run)
    } else {
        None
    };
    let markdown = markdown(&found, clipboard.is_some(), run);
    if !markdown.is_empty() {
        let actions: Vec<Value> = found
            .apps
            .iter()
            .filter_map(|name| app_button(name, run))
            .chain(
                found
                    .workspaces
                    .iter()
                    .filter_map(|name| workspace_button(name, run)),
            )
            .chain(clipboard)
            .collect();
        let list = json!({
            "title": "Search everything",
            "markdown": markdown,
            "inertLinks": true,
            "sensitive": true,
            "summary": SUMMARY,
            "announce": "The results are on the screen.",
            "actions": (!actions.is_empty()).then_some(actions),
        });
        cards.push(run.card("text", list));
    }
    let speech = match count {
        0 => "I found nothing.".to_string(),
        1 => "I found one result.".to_string(),
        _ => format!("I found {count} results."),
    };
    // The files are the first of the numbered rows: "open 2" opens the second of them.
    let listed: Vec<Value> = found
        .files
        .iter()
        .map(|file| {
            let kind = if file.size.is_some() {
                "file"
            } else {
                "folder"
            };
            json!({ "path": file.path.to_string_lossy(), "kind": kind })
        })
        .collect();
    Outcome {
        cards,
        speech: Some(speech),
        pin: true,
        keeps_here: true,
        context: Some(json!({ "found": listed })),
        ..Outcome::default()
    }
}

fn markdown(found: &Found, offered: bool, run: &Run) -> String {
    let bullets = |lines: Vec<String>| {
        let lines: Vec<String> = lines.into_iter().map(|line| format!("- {line}")).collect();
        lines.join("\n")
    };
    let quoted = |text: &str, most: usize| code_span(&shown(text, most));
    let reminders: Vec<String> = found
        .reminders
        .iter()
        .map(|(label, at)| {
            let when = run.context.zone.local(*at).format("%b %-d, %-I:%M %p");
            format!("{} · {when}", quoted(label, 80))
        })
        .collect();
    let clipboard = match (found.clipboard, offered) {
        (false, _) => "",
        (true, true) => "Not read here: press “Search clipboard history”.",
        (true, false) => "Not read here: say “show my clipboard history”.",
    };
    let sections = [
        ("Files", rows(&found.files, run.context.zone)),
        (
            "Notes",
            bullets(found.notes.iter().map(|note| quoted(note, 100)).collect()),
        ),
        ("Reminders and timers", bullets(reminders)),
        (
            "Apps",
            bullets(found.apps.iter().map(|name| quoted(name, 60)).collect()),
        ),
        (
            "Workspaces",
            bullets(
                found
                    .workspaces
                    .iter()
                    .map(|name| quoted(name, 60))
                    .collect(),
            ),
        ),
        (
            "You asked before",
            bullets(found.history.iter().map(|text| quoted(text, 100)).collect()),
        ),
        ("Clipboard history", clipboard.to_string()),
    ];
    let sections: Vec<String> = sections
        .into_iter()
        .filter(|(_, body)| !body.is_empty())
        .map(|(title, body)| format!("**{title}**\n\n{body}"))
        .collect();
    sections.join("\n\n")
}

/// What the words of a button would be read as.
fn read(text: &str, run: &Run) -> Option<Intent> {
    let context = Context {
        now: run.context.now,
        zone: run.context.zone,
        heard: false,
        turns: &[],
    };
    commands::parse(text, &context)
}

/// A button that says words, made only when the words are read as what it stands for: a name can be another command's
/// ("open dashboard").
fn button(label: &str, text: &str) -> Value {
    json!({ "type": "command", "label": label, "text": text })
}

fn app_button(name: &str, run: &Run) -> Option<Value> {
    let query = name.to_lowercase();
    let text = format!("open {query}");
    let intent = read(&text, run)?;
    (intent.id == "open-app" && intent.slots["query"] == query.as_str())
        .then(|| button(&format!("Open {name}"), &text))
}

fn workspace_button(name: &str, run: &Run) -> Option<Value> {
    let text = format!("start my {} workspace", name.to_lowercase());
    let intent = read(&text, run)?;
    let said = intent.slots["name"].as_str()?;
    (intent.id == "workspace" && intent.slots["action"] == "start" && workspaces::says(said, name))
        .then(|| button(&format!("Start {name}"), &text))
}

/// A search of the clipboard history for the very words, in quotes so that none is taken for politeness.
fn clipboard_button(query: &str, run: &Run) -> Option<Value> {
    let asked = if query.contains('"') {
        query.to_string()
    } else {
        format!("\"{query}\"")
    };
    let text = format!("search my clipboard history for {asked}");
    let intent = read(&text, run)?;
    (intent.id == "clipboard-history" && intent.slots["query"] == query)
        .then(|| button("Search clipboard history", &text))
}
