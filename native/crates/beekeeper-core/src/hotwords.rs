//! Hot words for the streaming recognizer: the names of his apps and sites, which the recogniser then hears rather than
//! words that sound like them. sherpa-onnx spells them with the model's tokens, given a vocabulary of them with scores.

use std::collections::HashSet;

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

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
