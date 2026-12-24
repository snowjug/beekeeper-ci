//! Reflex: what he habitually asks for, read from the saved requests, so that it learns only while the history is kept
//! and forgets with it. A command that he has often said as it stands, and never went on from, ends as soon as he stops
//! instead of waiting for more words. Nothing is done that he did not say, and nothing that can't be taken back is hurried.

use serde_json::Value;

use crate::commands::normalize::normalize;
use crate::pace::Pace;

/// Said this often, a command is a habit.
const HABIT: usize = 3;

#[derive(Debug, Default)]
pub struct Habits {
    /// The words of the saved commands, as they are matched.
    said: Vec<String>,
}

impl Habits {
    /// From the saved requests (`history.json` rows); those that no command took are no habit.
    pub fn learn(rows: &[Value]) -> Self {
        let said = rows
            .iter()
            .filter(|row| row["commandId"].is_string())
            .filter_map(|row| row["text"].as_str())
            .map(|text| normalize(text).text)
            .filter(|words| !words.is_empty())
            .collect();
        Self { said }
    }

    /// The pace of words that make a command: a habit that he never went on from does not wait for more.
    pub fn pace(&self, words: &str, pace: Pace) -> Pace {
        if pace != Pace::Soon {
            return pace;
        }
        let words = normalize(words).text;
        let longer = format!("{words} ");
        let habit = self.said.iter().filter(|said| **said == words).count() >= HABIT
            && !self.said.iter().any(|said| said.starts_with(&longer));
        if habit { Pace::Now } else { pace }
    }
}
