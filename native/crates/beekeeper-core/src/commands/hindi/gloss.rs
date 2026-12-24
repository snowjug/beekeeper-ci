//! Word-by-word translation of sentences that mix English and Hindi in English word order ("set a timer for पाँच
//! मिनट"): Latin words stay, Hindi words and numbers become English, Hindi function words drop out. The last resort,
//! when no rule recognised the sentence (`gloss.ts`).

use std::collections::HashMap;

use serde::Deserialize;

use super::lexicon::tables;
use super::pipeline::{Tok, english_time, hour_and_minute};
use super::script::RawKind;
use super::utterance::Utterance;
use crate::commands::web::js;

/// The app's tables: the English of a symbol, the English function words kept as typed, and the symbols of values.
#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct GlossTables {
    gloss: HashMap<String, String>,
    english_pass: Vec<String>,
    value_syms: Vec<String>,
}

fn gloss_of(token: &Tok, previous: Option<&str>, tables: &GlossTables) -> String {
    if token.kind == RawKind::Lat {
        let lower = token.text.to_lowercase();
        if tables.english_pass.contains(&lower) {
            return lower;
        }
    }
    match token.sym {
        "NUM" | "UNIT" | "APP" | "CITY" | "DAYW" | "DUR" | "DOT" | "DOMAIN" => {
            token.payload.as_ref().unwrap_or(&token.text).clone()
        }
        "HHMM" => {
            let (hour, minute) = hour_and_minute(token.payload.as_deref().unwrap_or(""));
            english_time(hour, minute, None, None)
        }
        "CLK" => {
            let time = token.time.as_deref().unwrap_or("");
            let bare = matches!(previous, Some("for" | "at" | "by"));
            let at = if token.day.is_none() && bare {
                ""
            } else {
                "at "
            };
            let day = token.day.map(|day| format!("{day} ")).unwrap_or_default();
            format!("{day}{at}{time}")
        }
        "W" => token.text.clone(),
        sym => tables.gloss.get(sym).cloned().unwrap_or_default(),
    }
}

/// The English-order reading of a mixed sentence, when it would change anything.
pub fn gloss_utterance(u: &Utterance) -> Option<String> {
    if u.has(&["NO"]) {
        return None;
    }
    let tables = &tables().gloss;
    let has_latin = u.toks.iter().any(|token| token.kind == RawKind::Lat);
    let hindi_value = u.toks.iter().any(|token| {
        !matches!(token.kind, RawKind::Lat | RawKind::Num)
            && (tables.value_syms.iter().any(|sym| sym == token.sym)
                || (token.sym != "W" && tables.gloss.contains_key(token.sym)))
    });
    if !has_latin || !hindi_value {
        return None;
    }

    let mut words: Vec<String> = Vec::new();
    for token in &u.toks {
        let word = gloss_of(token, words.last().map(String::as_str), tables);
        if !word.is_empty() {
            words.push(word);
        }
    }
    let text = js::single_spaces(&words.join(" "))
        .trim_matches(js::is_space)
        .to_string();
    (!text.is_empty()).then_some(text)
}
