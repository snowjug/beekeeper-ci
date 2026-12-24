//! A tokenised utterance with the helpers the command rules use (`utterance.ts`).

use super::pipeline::{Tok, tokens_of};
use super::romanize::romanize;
use crate::commands::web::js;

/// Words every rule ignores: fillers, light verbs, the verb "to be", polite pronouns and articles.
pub const NOISE: &[&str] = &[
    "FILLER", "DO", "GIVE", "BE", "HOTA", "YOU", "CAN", "WANT", "ONE", "TURN", "LIKE",
];

pub struct Utterance {
    pub toks: Vec<Tok>,
}

impl Utterance {
    pub fn read(text: &str) -> Self {
        Utterance {
            toks: tokens_of(text),
        }
    }

    /// Whether a token has one of `syms`.
    pub fn has(&self, syms: &[&str]) -> bool {
        self.toks.iter().any(|token| syms.contains(&token.sym))
    }

    pub fn count(&self, sym: &str) -> usize {
        self.toks.iter().filter(|token| token.sym == sym).count()
    }

    pub fn position(&self, sym: &str) -> Option<usize> {
        self.toks.iter().position(|token| token.sym == sym)
    }

    pub fn find(&self, sym: &str) -> Option<&Tok> {
        self.toks.iter().find(|token| token.sym == sym)
    }

    /// The symbol at `index`, or "" when there is none.
    pub fn sym(&self, index: usize) -> &'static str {
        self.toks.get(index).map_or("", |token| token.sym)
    }
}

/// A readable Latin spelling of a Devanagari name ("रोहतक" -> "rohtak"); Latin words stay as they are.
pub fn latin_name(text: &str) -> String {
    js::single_spaces(&romanize(text, false))
        .trim_matches(js::is_space)
        .to_lowercase()
}
