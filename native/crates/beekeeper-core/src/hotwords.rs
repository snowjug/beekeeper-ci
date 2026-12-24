//! Hot words for the streaming recognizer: the names of his apps and sites, which the recogniser then hears rather than
//! words that sound like them. sherpa-onnx spells them with the model's tokens, given a vocabulary of them with scores.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::commands::{self, Context, Zone};

/// Longer names would bias more than they help.
const MOST_WORDS: usize = 4;
/// Too many hot words make the recogniser hear them where they were not said.
const MOST_PHRASES: usize = 300;

/// The vocabulary ("token score" lines) of a model from its tokens.txt ("token id" lines). The ids are in the order of
/// how common the tokens are, which the scores keep.
pub fn vocabulary(tokens: &str) -> String {
    tokens
        .lines()
        .filter_map(|line| line.rsplit_once(' '))
        .filter_map(|(token, id)| Some((token, id.trim().parse::<u32>().ok()?)))
        .map(|(token, id)| format!("{token}\t{:.4}\n", -f64::from(id + 2).ln()))
        .collect()
}

/// The hot words of a stream for `phrases`, apart by "/": each in lower case and with capitals, as the model writes names.
pub fn hotwords<'a>(phrases: impl IntoIterator<Item = &'a str>) -> String {
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for phrase in phrases {
        let words: Vec<&str> = phrase.split_whitespace().collect();
        if words.is_empty()
            || words.len() > MOST_WORDS
            || !words.iter().all(|w| w.chars().all(char::is_alphanumeric))
        {
            continue;
        }
        let lower = words.join(" ").to_lowercase();
        let titled = lower.split(' ').map(capital).collect::<Vec<_>>().join(" ");
        for form in [lower, titled] {
            if lines.len() < MOST_PHRASES && seen.insert(form.clone()) {
                lines.push(form);
            }
        }
    }
    lines.join("/")
}

/// The commands whose "query" is a name or words he may well say again.
const NAMING: &[&str] = &["open-app", "web-search", "youtube"];
/// A longer one would bias whole sentences.
const MOST_NAME_WORDS: usize = 3;
const MOST_NAMES: usize = 50;
/// What was heard this often was heard right: a mishearing would not be repeated.
const HEARD_ENOUGH: u32 = 3;

/// The names in past requests (`history.json` rows, newest first): those he typed, spelled as he means them, then those
/// he has said often enough.
pub fn past_names(rows: &[Value], zone: &dyn Zone, now: i64) -> Vec<String> {
    // Each name with whether it was typed, how often it came and where the newest of them is.
    let mut names: Vec<(String, bool, u32, usize)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for (at, row) in rows.iter().enumerate() {
        let (Some(text), typed) = (row["text"].as_str(), row["source"] == "text") else {
            continue;
        };
        let context = Context {
            now,
            zone,
            heard: !typed,
            turns: &[],
        };
        let Some(intent) = commands::parse(text, &context) else {
            continue;
        };
        let Some(name) = intent.slots["query"].as_str() else {
            continue;
        };
        let name = name.trim().to_lowercase();
        if !NAMING.contains(&intent.id) || name.split_whitespace().count() > MOST_NAME_WORDS {
            continue;
        }
        let place = *places.entry(name.clone()).or_insert_with(|| {
            names.push((name, false, 0, at));
            names.len() - 1
        });
        names[place].1 |= typed;
        names[place].2 += 1;
    }
    names.retain(|(_, typed, times, _)| *typed || *times >= HEARD_ENOUGH);
    names.sort_by_key(|&(_, typed, times, newest)| (!typed, std::cmp::Reverse(times), newest));
    names.into_iter().take(MOST_NAMES).map(|n| n.0).collect()
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn past_names_are_those_typed_and_those_said_often() {
        let row = |text: &str, source: &str| json!({ "text": text, "source": source });
        let rows = [
            row("open obsidian", "voice"),
            row("open zerodha", "voice"),
            row("open obsidian", "voice"),
            row("play arijit singh on youtube", "text"),
            row("open obsidian", "voice"),
            row("search for cheap flights to delhi tomorrow", "text"),
            row("what time is it", "text"),
        ];
        assert_eq!(
            past_names(&rows, &chrono::Utc, 0),
            ["arijit singh", "obsidian"]
        );
    }

    #[test]
    fn keeps_names_that_the_recogniser_can_be_biased_to() {
        assert_eq!(
            hotwords([
                "Brave",
                "visual studio code",
                "brave",
                "c++ notes",
                "a phrase of five words here"
            ]),
            "brave/Brave/visual studio code/Visual Studio Code"
        );
        assert_eq!(
            vocabulary("<blk> 0\n▁you 21\nbad line\n"),
            "<blk>\t-0.6931\n▁you\t-3.1355\n"
        );
    }
}
