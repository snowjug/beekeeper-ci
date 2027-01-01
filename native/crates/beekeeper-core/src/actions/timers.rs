//! The timers, alarms and reminders (`services/timers.ts`) without its clock and its file: the app wakes at
//! `next_due`, takes what `fire_due` gives and writes what `unsaved` gives.

use std::cmp::Ordering;

use serde_json::{Value, json};

use super::scheduled::MAX_TIMER_MS;
use super::store::{self, Revisions, number};
use super::web::head;
use crate::text::js_trim;

/// How long fired records stay, so that a finished timer card can still be shown.
const DONE_RETENTION_MS: i64 = 60 * 60 * 1000;
const MAX_LABEL_LENGTH: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    Timer,
    Alarm,
    Reminder,
}

impl TimerKind {
    /// The app's `type` of a record.
    pub fn name(self) -> &'static str {
        match self {
            Self::Timer => "timer",
            Self::Alarm => "alarm",
            Self::Reminder => "reminder",
        }
    }

    fn default_label(self) -> &'static str {
        match self {
            Self::Timer => "Timer",
            Self::Alarm => "Alarm",
            Self::Reminder => "Reminder",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimerRecord {
    pub id: String,
    pub kind: TimerKind,
    pub label: String,
    pub duration_ms: f64,
    /// Milliseconds since the epoch, as `ends_at` and `fired_at`.
    pub started_at: f64,
    pub ends_at: f64,
    /// It has fired (the app's state "done"); otherwise it is running or paused.
    pub done: bool,
    pub fired_at: Option<f64>,
    /// A paused timer's time left, in milliseconds: the clock leaves it alone, and `ends_at` is out of date.
    pub paused_ms: Option<f64>,
}

impl TimerRecord {
    /// What is left of it at `now`, in milliseconds.
    pub fn left_ms(&self, now: i64) -> f64 {
        self.paused_ms.unwrap_or(self.ends_at - now as f64).max(0.0)
    }

    /// The app's `TimerRecord`, as the pages read it (`assistant:timers`, `assistant:timerFired`).
    pub fn to_json(&self) -> Value {
        let state = match self.paused_ms {
            _ if self.done => "done",
            Some(_) => "paused",
            None => "running",
        };
        let mut record = json!({
            "id": self.id,
            "type": self.kind.name(),
            "label": self.label,
            "durationMs": number(self.duration_ms),
            "startedAt": number(self.started_at),
            "endsAt": number(self.ends_at),
            "state": state,
        });
        if let Some(left) = self.paused_ms {
            record["remainingMs"] = number(left);
        }
        record
    }

    /// `toStoredTimer`: None for a damaged entry.
    fn read(entry: &Value) -> Option<Self> {
        let text = |name: &str| entry[name].as_str();
        let time = |name: &str| entry[name].as_f64();
        let state = text("state")?;
        let paused_ms = match state {
            "paused" => Some(time("remainingMs")?),
            "running" | "done" => None,
            _ => return None,
        };
        Some(Self {
            id: text("id").filter(|id| !id.is_empty())?.to_string(),
            kind: [TimerKind::Timer, TimerKind::Alarm, TimerKind::Reminder]
                .into_iter()
                .find(|kind| text("type") == Some(kind.name()))?,
            label: text("label")?.to_string(),
            duration_ms: time("durationMs")?,
            started_at: time("startedAt")?,
            ends_at: time("endsAt")?,
            done: state == "done",
            fired_at: time("firedAt"),
            paused_ms,
        })
    }
}

/// A record that has just fired.
#[derive(Debug, Clone, PartialEq)]
pub struct Fired {
    pub record: TimerRecord,
    /// It came due while nothing watched it: the app was not running, or the PC slept.
    pub missed: bool,
}

/// The soonest first.
fn by_due(a: &TimerRecord, b: &TimerRecord) -> Ordering {
    a.ends_at
        .total_cmp(&b.ends_at)
        .then(a.started_at.total_cmp(&b.started_at))
}

#[derive(Debug, Default)]
pub struct TimerBook {
    records: Vec<TimerRecord>,
    /// What was due by then was missed.
    watching_since: i64,
    revisions: Revisions,
    unreadable: bool,
}

impl TimerBook {
    /// The book of the app's `timers.json`, watched from `now`. An error: the text is not such a file (the app puts it
    /// aside and starts with an empty book).
    pub fn load(text: &str, now: i64) -> Result<Self, String> {
        let records = store::read(text, "records")?;
        Ok(Self {
            records: records.iter().filter_map(TimerRecord::read).collect(),
            watching_since: now,
            ..Self::default()
        })
    }

    /// For a file that is there and cannot be read (another program has it): nothing is changed or written, and the
    /// commands say why.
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
        let records = self.records.iter().map(|record| {
            let mut entry = record.to_json();
            if let Some(fired_at) = record.fired_at {
                entry["firedAt"] = number(fired_at);
            }
            entry
        });
        store::write("records", records.collect())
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

    /// The app's `start()`, for the launch and for when the PC wakes or is unlocked: what came due meanwhile fires as
    /// missed.
    pub fn start(&mut self, now: i64) -> Vec<Fired> {
        self.watching_since = now;
        self.fire_due(now)
    }

    /// When to call `fire_due` next: the earliest end of a running record.
    pub fn next_due(&self) -> Option<i64> {
        self.records
            .iter()
            .filter(|record| !record.done && record.paused_ms.is_none())
            .map(|record| record.ends_at.ceil() as i64)
            .min()
    }

    /// Fires the running records that are due at `now`, the soonest first.
    pub fn fire_due(&mut self, now: i64) -> Vec<Fired> {
        self.prune(now);
        let mut fired = Vec::new();
        for record in &mut self.records {
            if !record.done && record.paused_ms.is_none() && record.ends_at <= now as f64 {
                record.done = true;
                record.fired_at = Some(now as f64);
                fired.push(Fired {
                    missed: record.ends_at <= self.watching_since as f64,
                    record: record.clone(),
                });
            }
        }
        if !fired.is_empty() {
            self.revisions.changed();
        }
        fired.sort_by(|a, b| by_due(&a.record, &b.record));
        fired
    }

    /// The running records, the soonest first.
    pub fn list(&mut self, now: i64) -> Vec<TimerRecord> {
        self.prune(now);
        let mut running: Vec<TimerRecord> = self
            .records
            .iter()
            .filter(|record| !record.done && record.paused_ms.is_none())
            .cloned()
            .collect();
        running.sort_by(by_due);
        running
    }

    /// The paused timers, the one with the least left first.
    pub fn paused(&self) -> Vec<TimerRecord> {
        let mut paused: Vec<TimerRecord> = self
            .records
            .iter()
            .filter(|record| !record.done && record.paused_ms.is_some())
            .cloned()
            .collect();
        paused.sort_by(|a, b| {
            a.left_ms(0)
                .total_cmp(&b.left_ms(0))
                .then(a.started_at.total_cmp(&b.started_at))
        });
        paused
    }

    /// A countdown of `duration_ms`. None for a length that is not positive, or an unreadable book.
    pub fn start_timer(
        &mut self,
        id: String,
        duration_ms: f64,
        label: Option<&str>,
        now: i64,
    ) -> Option<TimerRecord> {
        if !(duration_ms.is_finite() && duration_ms > 0.0) {
            return None;
        }
        let ends_at = now as f64 + duration_ms;
        self.add(
            id,
            TimerKind::Timer,
            label.unwrap_or_default(),
            now,
            ends_at,
        )
    }

    /// An alarm or a reminder at `at`. None for an unreadable book.
    pub fn schedule(
        &mut self,
        id: String,
        kind: TimerKind,
        at: f64,
        label: &str,
        now: i64,
    ) -> Option<TimerRecord> {
        if !at.is_finite() {
            return None;
        }
        self.add(id, kind, label, now, at)
    }

    /// Holds a running timer with what is left of it. None for one that is paused already or due, and for an alarm or a
    /// reminder.
    pub fn pause(&mut self, id: &str, now: i64) -> Option<TimerRecord> {
        let record = self.timer_mut(id)?;
        let left = record.ends_at - now as f64;
        if record.paused_ms.is_some() || left <= 0.0 {
            return None;
        }
        record.paused_ms = Some(left);
        let record = record.clone();
        self.revisions.changed();
        Some(record)
    }

    /// Lets a paused timer go on from `now`; None for one that is not paused.
    pub fn resume(&mut self, id: &str, now: i64) -> Option<TimerRecord> {
        let record = self.timer_mut(id)?;
        record.ends_at = now as f64 + record.paused_ms.take()?;
        let record = record.clone();
        self.revisions.changed();
        Some(record)
    }

    /// Gives a running or paused timer `ms` more, to at most a day left. As LiquidNotch does, its length grows only
    /// when what is left outgrows it. None when nothing was added: for an ended one, an alarm or a reminder.
    pub fn extend(&mut self, id: &str, ms: f64, now: i64) -> Option<TimerRecord> {
        let record = self.timer_mut(id)?;
        let left = record.left_ms(now);
        let longer = (left + ms).min(MAX_TIMER_MS);
        let added = longer - left;
        if !(added.is_finite() && added > 0.0) {
            return None;
        }
        match &mut record.paused_ms {
            Some(paused) => *paused = longer,
            None => record.ends_at += added,
        }
        record.duration_ms = record.duration_ms.max(longer);
        let record = record.clone();
        self.revisions.changed();
        Some(record)
    }

    /// A timer that has not ended.
    fn timer_mut(&mut self, id: &str) -> Option<&mut TimerRecord> {
        self.records
            .iter_mut()
            .find(|record| record.id == id && !record.done && record.kind == TimerKind::Timer)
    }

    /// Removes a running or paused record; false when there is none.
    pub fn cancel(&mut self, id: &str) -> bool {
        if !self
            .records
            .iter()
            .any(|record| record.id == id && !record.done)
        {
            return false;
        }
        self.records.retain(|record| record.id != id);
        self.revisions.changed();
        true
    }

    fn add(
        &mut self,
        id: String,
        kind: TimerKind,
        label: &str,
        now: i64,
        ends_at: f64,
    ) -> Option<TimerRecord> {
        if self.unreadable {
            return None;
        }
        let label = head(js_trim(label), MAX_LABEL_LENGTH);
        let record = TimerRecord {
            id,
            kind,
            label: if label.is_empty() {
                kind.default_label()
            } else {
                label
            }
            .to_string(),
            duration_ms: (ends_at - now as f64).max(0.0),
            started_at: now as f64,
            ends_at,
            done: false,
            fired_at: None,
            paused_ms: None,
        };
        self.records.push(record.clone());
        self.revisions.changed();
        Some(record)
    }

    /// Drops the records that fired more than an hour ago.
    fn prune(&mut self, now: i64) {
        let cutoff = (now - DONE_RETENTION_MS) as f64;
        let before = self.records.len();
        self.records
            .retain(|record| !(record.done && record.fired_at.unwrap_or(record.ends_at) < cutoff));
        if self.records.len() != before {
            self.revisions.changed();
        }
    }
}
