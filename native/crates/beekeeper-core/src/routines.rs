//! The meeting under way (`hive/tools/routines/service.ts`): kept in memory only. Every note and action item is saved as
//! an ordinary note when it is said; what is here makes the summary at the end.

use std::collections::HashSet;

pub const MAX_LINES: usize = 200;
/// A meeting that began longer ago than this was never ended, and is over.
pub const MAX_MEETING_MS: i64 = 12 * 60 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Note,
    Action,
}

#[derive(Debug, Clone)]
pub struct Meeting {
    pub started_at: i64,
    pub planned_ms: Option<i64>,
    /// The timer that says when the planned length is over, when one was started.
    pub timer_id: Option<String>,
    pub lines: Vec<(Line, String)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    Added,
    Full,
    NoMeeting,
}

/// The action items of the meeting that ended last, for the buttons of its summary.
struct Ended {
    reference: String,
    actions: Vec<String>,
    reminded: HashSet<usize>,
}

#[derive(Default)]
pub struct Routines {
    held: Option<Meeting>,
    ended: Option<Ended>,
    endings: u32,
    /// Tells this run's meetings from those of an earlier one, whose buttons the history keeps.
    token: u32,
}

/// Case and runs of spaces aside, as the words come back from a button.
fn plain(words: &str) -> String {
    words
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Routines {
    pub fn new(token: u32) -> Self {
        Self {
            token: token & 0x00ff_ffff,
            ..Self::default()
        }
    }

    pub fn meeting(&mut self, now: i64) -> Option<&Meeting> {
        self.held
            .take_if(|meeting| now - meeting.started_at > MAX_MEETING_MS);
        self.held.as_ref()
    }

    pub fn start(&mut self, started_at: i64, planned_ms: Option<i64>, timer_id: Option<String>) {
        self.held = Some(Meeting {
            started_at,
            planned_ms,
            timer_id,
            lines: Vec::new(),
        });
    }

    pub fn add(&mut self, now: i64, line: Line, text: &str) -> Added {
        self.meeting(now);
        match self.held.as_mut() {
            None => Added::NoMeeting,
            Some(meeting) if meeting.lines.len() >= MAX_LINES => Added::Full,
            Some(meeting) => {
                meeting.lines.push((line, text.to_string()));
                Added::Added
            }
        }
    }

    /// Ends the meeting; `began` ("Dec 22 3:00 PM") is when it began, as the buttons of its summary name it.
    pub fn end(&mut self, now: i64, began: &str) -> Option<(Meeting, String)> {
        self.meeting(now);
        let meeting = self.held.take()?;
        self.endings += 1;
        let reference = format!("{began} #{}-{:06x}", self.endings, self.token);
        self.ended = Some(Ended {
            reference: reference.clone(),
            actions: meeting
                .lines
                .iter()
                .filter(|(line, _)| *line == Line::Action)
                .map(|(_, text)| text.clone())
                .collect(),
            reminded: HashSet::new(),
        });
        Some((meeting, reference))
    }

    fn ended(&mut self, reference: &str) -> Option<&mut Ended> {
        let wanted = plain(reference);
        self.ended
            .as_mut()
            .filter(|ended| plain(&ended.reference) == wanted)
    }

    /// An action item (counted from 1) of the meeting that `reference` names, and whether its reminder is set; None when
    /// that meeting is gone.
    pub fn action_item(&mut self, reference: &str, number: usize) -> Option<(String, bool)> {
        let ended = self.ended(reference)?;
        let text = ended.actions.get(number.checked_sub(1)?)?.clone();
        Some((text, ended.reminded.contains(&number)))
    }

    pub fn reminded(&mut self, reference: &str, number: usize) {
        if let Some(ended) = self.ended(reference) {
            ended.reminded.insert(number);
        }
    }
}
