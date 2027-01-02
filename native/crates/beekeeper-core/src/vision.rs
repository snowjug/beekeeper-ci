//! "Ask about this" of Circle to Search (`askAboutImage` in the Electron app): the circled part of the screen goes to a
//! model that can look at pictures, with the question, and its answer is told as it comes.

use serde_json::{Value, json};

use crate::actions::FetchError;
use crate::llm::{Provider, stays_here};
use crate::smart::Post;

const PROMPT: &str = "You are the visual search of Beekeeper. The user circled part of their screen. Say what it shows, \
    answer their question if they asked one, and quote exact text when that is useful. Answer in one or two short \
    sentences.";
const QUESTION: &str = "What is this? Explain what is shown and read out any important text.";
const CUT_OFF: &str = "The answer was cut off: the model ran out of room.";
const TOO_LONG: &str = "The answer was cut off: it is too long.";
/// The most characters of the user's standing instructions that are sent.
const MAX_INSTRUCTIONS: usize = 1500;
/// The longest answer that is read; more is a model that runs away.
const MAX_ANSWER: usize = 64 * 1024;
/// The most bytes of one event, or of a whole answer that was not streamed: an answer's words with their wrapping.
const MAX_EVENT: usize = 4 * MAX_ANSWER;
/// The most models that one question is put to.
const MAX_ATTEMPTS: usize = 3;
const THINK: &str = "<think>";

fn personality(name: &str) -> &'static str {
    match name {
        "brief" => {
            "Style: keep every answer to one or two short sentences, unless the user asks for more."
        }
        "friendly" => {
            "Style: be warm and conversational, like a helpful friend, and still keep it short."
        }
        "formal" => {
            "Style: use a polite, professional tone and complete sentences, with no slang and no emoji."
        }
        "teacher" => {
            "Style: explain step by step in plain language, as to a curious beginner, with one example when it helps. \
             You may use a little more space than usual."
        }
        _ => "",
    }
}

/// The user's standing instructions as they are sent: no control characters, one kind of line break, no runs of blank
/// lines.
fn instructions(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|&c| (c >= ' ' && c != '\u{7f}') || matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let mut lines = kept.replace("\r\n", "\n").replace('\r', "\n");
    while lines.contains("\n\n\n") {
        lines = lines.replace("\n\n\n", "\n\n");
    }
    lines.trim().chars().take(MAX_INSTRUCTIONS).collect()
}

fn system(settings: &Value) -> String {
    let ai = &settings["ai"];
    let style = personality(ai["personality"].as_str().unwrap_or_default());
    let own = instructions(ai["instructions"].as_str().unwrap_or_default());
    let mut parts = vec![PROMPT.to_string()];
    if !style.is_empty() {
        parts.push(style.to_string());
    }
    if !own.is_empty() {
        parts.push(format!(
            "Standing instructions from the user, to follow in every answer:\n{own}"
        ));
    }
    parts.join("\n\n")
}

/// What is asked: the picture, as a data URL, the user's words if there are any, and the settings.
pub struct Question<'a> {
    pub image: &'a str,
    pub words: Option<&'a str>,
    pub settings: &'a Value,
}

/// The request to `provider` (`buildVisionMessages`).
pub fn request(provider: &Provider, question: &Question) -> Post {
    let words = question
        .words
        .map(str::trim)
        .filter(|words| !words.is_empty())
        .unwrap_or(QUESTION);
    let mut body = json!({
        "model": provider.model,
        "messages": [
            { "role": "system", "content": system(question.settings) },
            { "role": "user", "content": [
                { "type": "text", "text": words },
                { "type": "image_url", "image_url": { "url": question.image } },
            ] },
        ],
        "stream": true,
    });
    if provider.local {
        // llama.cpp and Ollama: no thinking aloud.
        body["chat_template_kwargs"] = json!({ "enable_thinking": false });
    }
    let mut headers = vec![
        ("content-type", "application/json".to_string()),
        ("accept", "text/event-stream".to_string()),
    ];
    if let Some(key) = &provider.key {
        headers.push(("authorization", format!("Bearer {key}")));
    }
    Post {
        url: format!("{}/chat/completions", provider.base_url),
        headers,
        body: body.to_string(),
        patience: None,
    }
}

/// Whether the picture may still be sent to `provider` as the settings are now: not off this PC while questions stay on
/// it or a monthly spending limit is set.
pub fn may_send(provider: &Provider, settings: &Value) -> bool {
    provider.local || !(stays_here(settings) || settings["ai"]["monthlyLimitUsd"].is_number())
}

/// The models that may be asked now: with a monthly spending limit, which this version cannot count, only one on this PC.
fn affordable(providers: Vec<Provider>, settings: &Value) -> Result<Vec<Provider>, &'static str> {
    if providers.is_empty() {
        return Err("No model that can look at pictures is set up. Add one in Settings > AI.");
    }
    if !settings["ai"]["monthlyLimitUsd"].is_number() {
        return Ok(providers);
    }
    let local: Vec<Provider> = providers.into_iter().filter(|p| p.local).collect();
    if local.is_empty() {
        return Err(
            "With a monthly spending limit, only a model on this PC can look at pictures here.",
        );
    }
    Ok(local)
}

/// What the overlay is told of an answer (`circle:aiChunk`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    Delta(String),
    Notice(String),
    Done,
    Error(String),
}

/// Asks `providers` in turn until one answers, unless `ended` says no: what comes of it is told. `allowed` is asked before
/// each one, as the settings may change meanwhile. `send` posts a request to it and gives each line of a successful
/// answer until told not to (`Platform::post_lines`).
pub fn ask(
    providers: Vec<Provider>,
    question: &Question,
    allowed: &dyn Fn(&Provider) -> bool,
    mut send: impl FnMut(&Provider, &Post, &mut dyn FnMut(&str) -> bool) -> Result<u16, FetchError>,
    ended: &dyn Fn() -> bool,
    tell: &mut dyn FnMut(Told),
) {
    let providers = match affordable(providers, question.settings) {
        Ok(providers) => providers,
        Err(why) => return tell(Told::Error(why.to_string())),
    };
    let mut failed: Option<(&Provider, &str)> = None;
    for provider in providers.iter().take(MAX_ATTEMPTS) {
        if ended() {
            return;
        }
        if !allowed(provider) {
            continue;
        }
        if let Some((from, why)) = failed {
            tell(Told::Notice(format!(
                "Switched from {} to {}: {why}.",
                from.model, provider.model
            )));
        }
        let mut answer = Answer::default();
        let sent = send(provider, &request(provider, question), &mut |line| {
            if let Some(delta) = answer.line(line).filter(|_| !ended()) {
                tell(Told::Delta(delta));
            }
            !ended()
        });
        if ended() {
            return;
        }
        let answered = matches!(sent, Ok(status) if (200..300).contains(&status));
        if answered && let Some(rest) = answer.finish() {
            tell(Told::Delta(rest));
        }
        // A refusal is the model's answer: another one is not asked.
        if answer.refused {
            return tell(Told::Error(format!(
                "{} would not answer that.",
                provider.model
            )));
        }
        let whole = answered && answer.finished && !answer.failed;
        if answer.told == 0 {
            let why = if answered && answer.failed {
                "it had a problem"
            } else {
                reason(sent)
            };
            failed = Some((provider, why));
            continue;
        }
        if !whole {
            return tell(Told::Error("The answer broke off.".to_string()));
        }
        if answer.cut {
            tell(Told::Notice(CUT_OFF.to_string()));
        } else if answer.full {
            tell(Told::Notice(TOO_LONG.to_string()));
        }
        return tell(Told::Done);
    }
    let why = match failed {
        Some((provider, why)) => format!(
            "{} could not answer: {why}. Check it in Settings > AI.",
            provider.model
        ),
        None => "No model may be asked about pictures now. Check Settings > AI.".to_string(),
    };
    tell(Told::Error(why));
}

/// Why a model did not answer, as the Electron app words a switch.
pub(crate) fn reason(sent: Result<u16, FetchError>) -> &'static str {
    match sent {
        Ok(200..300) => "it gave no answer",
        Ok(401 | 403) => "it rejected the key",
        Ok(404) => "it could not find the model",
        Ok(429) => "it is rate limiting requests",
        Ok(500..) => "it had a problem",
        Ok(_) => "it did not accept the request",
        Err(FetchError::Timeout) => "it took too long",
        Err(_) => "it could not be reached",
    }
}

/// A chat completion, streamed as server-sent events or whole.
#[derive(Default)]
pub(crate) struct Answer {
    pub(crate) content: String,
    /// The lines of an answer that was not streamed.
    whole: String,
    /// The data of the server-sent event that its blank line has not ended yet.
    event: String,
    /// How much of the words that are seen was told.
    told: usize,
    /// The model's end of the answer came: a reason it finished, or the stream's end mark.
    pub(crate) finished: bool,
    /// Nothing after the stream's end mark is read.
    closed: bool,
    /// Cut off for want of room.
    pub(crate) cut: bool,
    /// Longer than is read: what came after is left out, all of it.
    pub(crate) full: bool,
    /// The most bytes of words that are read; 0 for `MAX_ANSWER`.
    room: usize,
    /// The model would not answer.
    pub(crate) refused: bool,
    /// The server said that it failed, or sent what cannot be read.
    pub(crate) failed: bool,
}

impl Answer {
    /// Reads at most `room` bytes of words instead of `MAX_ANSWER`.
    pub(crate) fn with_room(room: usize) -> Self {
        Answer {
            room,
            ..Answer::default()
        }
    }

    /// Reads a line; what it adds to the words that are seen.
    pub(crate) fn line(&mut self, line: &str) -> Option<String> {
        if self.closed {
            return None;
        }
        if line.is_empty() {
            return self.event();
        }
        if let Some(data) = line.strip_prefix("data:") {
            if !self.event.is_empty() {
                self.event.push('\n');
            }
            if self.event.len() + data.len() <= MAX_EVENT {
                self.event.push_str(data.strip_prefix(' ').unwrap_or(data));
            } else {
                self.failed = true;
            }
        } else if ![":", "event:", "id:", "retry:"]
            .iter()
            .any(|field| line.starts_with(field))
            && self.whole.len() + line.len() <= MAX_EVENT
        {
            self.whole.push_str(line);
        }
        None
    }

    /// Reads the event that is whole now.
    fn event(&mut self) -> Option<String> {
        let data = std::mem::take(&mut self.event);
        match data.trim() {
            "" => return None,
            "[DONE]" => {
                self.finished = true;
                self.closed = true;
                return None;
            }
            _ => {}
        }
        match serde_json::from_str::<Value>(&data) {
            Ok(chunk) => self.read(&chunk, "delta"),
            Err(_) => self.failed = true,
        }
        self.more(true)
    }

    /// Reads a chunk, whose words are in `choices[0].<part>`.
    fn read(&mut self, chunk: &Value, part: &str) {
        self.failed |= !chunk["error"].is_null();
        let choice = &chunk["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finished = true;
            self.cut |= reason == "length";
            self.refused |= reason == "content_filter";
        }
        self.refused |= choice[part]["refusal"]
            .as_str()
            .is_some_and(|words| !words.is_empty());
        self.add(choice[part]["content"].as_str().unwrap_or_default());
    }

    /// The rest at the end: an event without its blank line, or the whole answer of a server that does not stream.
    pub(crate) fn finish(&mut self) -> Option<String> {
        let mut rest = self.event().unwrap_or_default();
        let whole = std::mem::take(&mut self.whole);
        if !whole.is_empty() {
            match serde_json::from_str::<Value>(&whole) {
                Ok(answer) => {
                    self.read(&answer, "message");
                    self.finished = true;
                }
                Err(_) => self.failed = true,
            }
        }
        rest.push_str(&self.more(false).unwrap_or_default());
        (!rest.is_empty()).then_some(rest)
    }

    fn add(&mut self, content: &str) {
        let room = match self.room {
            0 => MAX_ANSWER,
            room => room,
        };
        self.full |= self.content.len() + content.len() > room;
        if !self.full {
            self.content.push_str(content);
        }
    }

    fn more(&mut self, coming: bool) -> Option<String> {
        let seen = seen(&self.content, coming);
        let more = seen.get(self.told..).filter(|more| !more.is_empty())?;
        let more = more.to_string();
        self.told = seen.len();
        Some(more)
    }
}

/// The words without the thinking; while more is `coming`, nor what may still turn into a tag of it.
fn seen(content: &str, coming: bool) -> String {
    let mut text = content.to_string();
    while let Some(start) = text.find(THINK) {
        let end = text[start..]
            .find("</think>")
            .map_or(text.len(), |end| start + end + "</think>".len());
        text.replace_range(start..end, "");
    }
    if coming
        && let Some(part) = (1..THINK.len())
            .rev()
            .find(|&length| text.ends_with(&THINK[..length]))
    {
        text.truncate(text.len() - part);
    }
    text.trim_start().to_string()
}
