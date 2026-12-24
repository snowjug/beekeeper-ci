//! The saved requests (`services/history.ts`): `history.json`, the newest first, at most 200.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::MAX_TURNS;
use super::store::{self, Revisions};
use super::web::head;
use crate::text::{is_js_space, js_trim};

pub const MAX_ENTRIES: usize = 200;
const MAX_TEXT: usize = 1000;
const MAX_SUMMARY: usize = 300;
/// The most of an answer's first card that a new row keeps.
const SUMMARY_LENGTH: usize = 120;
const SOURCES: [&str; 3] = ["text", "voice", "circle"];

#[derive(Debug, Clone)]
struct Entry {
    id: String,
    at: f64,
    text: String,
    source: &'static str,
    /// A button's search or a circle's words, read as one command: run again, it is read as one too.
    as_one: bool,
    command_id: Option<String>,
    summary: String,
    /// How a task that the Electron app started for it went, kept as it is.
    task: Option<(&'static str, u64)>,
}

impl Entry {
    fn read(value: &Value) -> Option<Self> {
        let id = value["id"].as_str().filter(|id| !id.is_empty())?;
        let source = value["source"].as_str()?;
        let command_id = match &value["commandId"] {
            Value::Null => None,
            other => Some(other.as_str()?.to_string()),
        };
        let steps = value["task"]["steps"].as_u64().map(|steps| steps.min(1000));
        let task = match (value["task"]["state"].as_str(), steps) {
            // A task that was still running when the file was written did not get to its end.
            (Some("running" | "stopped"), Some(steps)) => Some(("stopped", steps)),
            (Some("done"), Some(steps)) => Some(("done", steps)),
            (Some("failed"), Some(steps)) => Some(("failed", steps)),
            _ => None,
        };
        Some(Self {
            id: id.to_string(),
            at: value["at"].as_f64()?,
            text: head(value["text"].as_str()?, MAX_TEXT).to_string(),
            source: SOURCES.into_iter().find(|known| *known == source)?,
            as_one: value["asOne"] == true,
            command_id,
            summary: head(value["summary"].as_str()?, MAX_SUMMARY).to_string(),
            task,
        })
    }

    fn to_json(&self) -> Value {
        let mut value = json!({
            "id": self.id,
            "at": store::number(self.at),
            "text": self.text,
            "source": self.source,
            "commandId": self.command_id,
            "summary": self.summary,
        });
        if self.as_one {
            value["asOne"] = true.into();
        }
        if let Some((state, steps)) = self.task {
            value["task"] = json!({ "state": state, "steps": steps });
        }
        value
    }
}

/// A request that is over, to be kept.
pub struct Row<'a> {
    pub id: String,
    pub at: i64,
    pub text: &'a str,
    /// The request's source: a button's ("chip") is kept as typed.
    pub source: &'a str,
    pub as_one: bool,
    pub command_id: Option<String>,
    pub cards: &'a [Value],
}

#[derive(Debug, Default)]
pub struct HistoryBook {
    entries: Vec<Entry>,
    revisions: Revisions,
    unreadable: bool,
    /// Goes up at each clear: a request that began before one is not kept after it.
    cleared: u64,
    /// The request numbers of the newest rows added since the start, so that a delete also forgets their turns.
    asked: Vec<(u64, String)>,
}

impl HistoryBook {
    /// The book of the app's `history.json`. An error: the text is not such a file.
    pub fn load(text: &str) -> Result<Self, String> {
        let entries = store::read(text, "entries")?;
        Ok(Self {
            entries: entries
                .iter()
                .filter_map(Entry::read)
                .take(MAX_ENTRIES)
                .collect(),
            ..Self::default()
        })
    }

    /// For a file that is there and cannot be read: nothing is added, cleared or deleted.
    pub fn unreadable() -> Self {
        Self {
            unreadable: true,
            ..Self::default()
        }
    }

    pub fn readable(&self) -> bool {
        !self.unreadable
    }

    pub fn dump(&self) -> String {
        store::write("entries", self.entries.iter().map(Entry::to_json).collect())
    }

    /// The file to write and its revision, when something changed since `saved`.
    pub fn unsaved(&self) -> Option<(u64, String)> {
        self.revisions
            .pending()
            .map(|revision| (revision, self.dump()))
    }

    pub fn saved(&mut self, revision: u64) {
        self.revisions.saved(revision);
    }

    pub fn cleared(&self) -> u64 {
        self.cleared
    }

    /// Keeps the request numbered `request`.
    pub fn add(&mut self, request: u64, row: Row) {
        if self.unreadable {
            return;
        }
        let entry = Entry {
            id: row.id.clone(),
            at: row.at as f64,
            text: head(js_trim(row.text), MAX_TEXT).to_string(),
            source: SOURCES
                .into_iter()
                .find(|known| *known == row.source)
                .unwrap_or("text"),
            as_one: row.as_one,
            command_id: row.command_id,
            summary: head(js_trim(&summarize(row.cards)), MAX_SUMMARY).to_string(),
            task: None,
        };
        // In the order asked: a slow answer that ends after a later one does not become the latest. Rows without a
        // number, loaded from the file or long ago, are older than any.
        let older = |kept: &Entry| {
            self.asked
                .iter()
                .find(|(_, id)| *id == kept.id)
                .is_none_or(|(number, _)| *number < request)
        };
        let place = self
            .entries
            .iter()
            .position(older)
            .unwrap_or(self.entries.len());
        self.entries.insert(place, entry);
        self.entries.truncate(MAX_ENTRIES);
        self.asked.push((request, row.id));
        let extra = self.asked.len().saturating_sub(4 * MAX_TURNS);
        self.asked.drain(..extra);
        self.revisions.changed();
    }

    /// Whether these words were asked before and read as any request is.
    pub fn asked_before(&self, text: &str) -> bool {
        let text = head(js_trim(text), MAX_TEXT);
        self.entries
            .iter()
            .any(|entry| !entry.as_one && entry.text == text)
    }

    /// The rows where every word of `query` is in the text or the summary, the newest first, and how many rows there are.
    pub fn list(&self, query: Option<&str>, limit: Option<usize>) -> (Vec<Value>, usize) {
        let words: Vec<String> = query
            .unwrap_or_default()
            .to_lowercase()
            .split(is_js_space)
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        let rows = self
            .entries
            .iter()
            .filter(|entry| {
                let haystack = format!("{}\n{}", entry.text, entry.summary).to_lowercase();
                words.iter().all(|word| haystack.contains(word.as_str()))
            })
            .take(limit.unwrap_or(MAX_ENTRIES))
            .map(Entry::to_json)
            .collect();
        (rows, self.entries.len())
    }

    /// The text `offset` requests back, a text repeated in a row counted once: what the Up arrow brings back.
    pub fn recall(&self, offset: usize) -> Option<String> {
        let mut previous = "";
        self.entries
            .iter()
            .map(|entry| js_trim(&entry.text))
            .filter(|text| {
                let new = !text.is_empty() && *text != previous;
                if new {
                    previous = text;
                }
                new
            })
            .nth(offset)
            .map(str::to_string)
    }

    /// Takes all rows away: how many there were. None for a file that cannot be read.
    pub fn clear(&mut self) -> Option<usize> {
        if self.unreadable {
            return None;
        }
        let count = self.entries.len();
        self.cleared += 1;
        self.asked.clear();
        if count > 0 {
            self.entries.clear();
            self.revisions.changed();
        }
        Some(count)
    }

    /// Takes these rows away: how many there were, and the numbers of their requests. None for a file that cannot be
    /// read.
    pub fn remove(&mut self, ids: &[&str]) -> Option<(usize, HashSet<u64>)> {
        if self.unreadable {
            return None;
        }
        let going: HashSet<&str> = ids.iter().copied().collect();
        let before = self.entries.len();
        self.entries
            .retain(|entry| !going.contains(entry.id.as_str()));
        let count = before - self.entries.len();
        if count > 0 {
            self.revisions.changed();
        }
        let requests = self
            .asked
            .iter()
            .filter(|(_, id)| going.contains(id.as_str()))
            .map(|(request, _)| *request)
            .collect();
        self.asked.retain(|(_, id)| !going.contains(id.as_str()));
        Some((count, requests))
    }
}

/// One line of an answer for the history (`summarizeCards`): the first card's `summary`, or what it says.
pub fn summarize(cards: &[Value]) -> String {
    let Some(card) = cards.first() else {
        return String::new();
    };
    let text = |name: &str| card[name].as_str().unwrap_or_default();
    let words = match card["summary"].as_str() {
        Some(summary) => summary.to_string(),
        None => match text("kind") {
            "status" if !text("detail").is_empty() => {
                format!("{}. {}", text("title"), text("detail"))
            }
            "status" => text("title").to_string(),
            "text" | "answer" => text("markdown").to_string(),
            "weather" => {
                // `Math.round`: halves go up.
                let degrees = (card["current"]["temp"].as_f64().unwrap_or_default() + 0.5).floor();
                let summary = card["current"]["summary"].as_str().unwrap_or_default();
                format!("{}: {}\u{b0}, {summary}", text("place"), degrees as i64)
            }
            "task" => "Started a task".to_string(),
            kind => card["copyText"].as_str().unwrap_or(kind).to_string(),
        },
    };
    let flat = words
        .split(is_js_space)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if flat.encode_utf16().count() > SUMMARY_LENGTH {
        format!("{}\u{2026}", head(&flat, SUMMARY_LENGTH - 1))
    } else {
        flat
    }
}
