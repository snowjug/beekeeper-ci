//! A live conversation with Gemini's Live API: what is sent over its socket and what its messages say. It hears and
//! speaks itself (16-bit PCM, 24 kHz here), finds the end of his words, lets him talk over it, and calls two tools: do
//! something on this PC, and end the conversation.

use serde_json::{Value, json};

use crate::commands::this_pc;
use crate::llm::Provider;
use crate::secret::holds_value;

pub const HOST: &str = "generativelanguage.googleapis.com";
pub const URL: &str = "wss://generativelanguage.googleapis.com/ws/\
     google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
/// Google's low-latency audio model, which its free tier serves too.
pub const MODEL: &str = "gemini-3.8-live";
pub const RATE: u32 = 24_000;

/// The tool that carries out a request on this PC.
pub const DO: &str = "do_on_pc";
/// The tool that ends the conversation.
pub const END: &str = "end_conversation";

const INSTRUCTION: &str = "You are Beekeeper, the voice assistant on the user's Windows PC, in a spoken conversation \
    with him. Answer briefly and naturally, as a person on a call would, in the language he speaks: English, Hindi or a \
    mix of both. To do anything on the PC (open or close apps and sites, search the web, change the volume or \
    brightness, set timers, reminders or notes, tell the time or the weather, look at the screen), call do_on_pc with \
    the request in plain words, then say in a few words what came of it; when he asks you to search or google \
    something, call it with \"search for\" and what he wants. Answer questions yourself, and use Google Search for \
    anything recent. When he says goodbye, bye, ok done, that's all, or bas, call end_conversation and say a very short \
    goodbye.";

/// The provider whose key speaks to Gemini, among the models for words.
pub fn gemini(providers: &[Provider]) -> Option<&Provider> {
    providers.iter().find(|provider| {
        provider.key.is_some()
            && provider
                .base_url
                .starts_with("https://generativelanguage.googleapis.com/")
    })
}

/// Whether these words may be told to a model off this PC: not those about his own things, nor with a secret in them.
pub fn may_tell(words: &str) -> bool {
    !this_pc::keeps_said(words) && !holds_value(words)
}

/// The first message: the model, its voice and ears, and what it may call. `now` says the day and time, `resume` is the
/// handle of a session that is taken up again.
pub fn setup(language: &str, now: &str, resume: Option<&str>) -> String {
    let accent = if language == "hi" { "hi-IN" } else { "en-IN" };
    let session = resume.map_or_else(|| json!({}), |handle| json!({ "handle": handle }));
    json!({ "setup": {
        "model": format!("models/{MODEL}"),
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": { "languageCode": accent },
        },
        "systemInstruction": { "parts": [{ "text": format!("{INSTRUCTION}\nIt is now {now}.") }] },
        "tools": [
            { "functionDeclarations": [
                {
                    "name": DO,
                    "description": "Carries out a request on the user's PC, given in plain words, for example \
                        \"open notepad\", \"search for Taj Mahal\", \"set volume to 30\", \"set a timer for 5 \
                        minutes\" or \"what is on my screen\". Returns what came of it.",
                    "behavior": "BLOCKING",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": { "request": { "type": "STRING" } },
                        "required": ["request"],
                    },
                },
                { "name": END, "description": "Ends the conversation when he says goodbye.", "behavior": "BLOCKING" },
            ] },
            { "googleSearch": {} },
        ],
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        "sessionResumption": session,
        "contextWindowCompression": { "slidingWindow": {} },
    } })
    .to_string()
}

/// A piece of the microphone's sound, as base64.
pub fn audio(data: &str) -> String {
    let mime = format!("audio/pcm;rate={RATE}");
    json!({ "realtimeInput": { "audio": { "data": data, "mimeType": mime } } }).to_string()
}

/// Words said to it as his turn: the question heard before the conversation began.
pub fn text_turn(text: &str) -> String {
    json!({ "clientContent": {
        "turns": [{ "role": "user", "parts": [{ "text": text }] }],
        "turnComplete": true,
    } })
    .to_string()
}

pub fn tool_response(id: &str, name: &str, result: &str) -> String {
    json!({ "toolResponse": { "functionResponses": [
        { "id": id, "name": name, "response": { "result": result } },
    ] } })
    .to_string()
}

/// What a message of the server says.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Ready,
    /// Its voice, as base64 PCM.
    Audio(String),
    /// A piece of what he was heard to say.
    Heard(String),
    /// A piece of what it says, in words.
    Words(String),
    /// He talked over it: what it was saying is dropped.
    Interrupted,
    TurnDone,
    Call {
        id: String,
        name: String,
        args: Value,
    },
    /// Calls that are no longer wanted.
    Cancelled(Vec<String>),
    /// The connection is about to end.
    GoAway,
    /// With this the session can be taken up again on a new connection.
    Handle(String),
}

pub fn read(message: &str) -> Vec<Said> {
    let Ok(message) = serde_json::from_str::<Value>(message) else {
        return Vec::new();
    };
    let mut said = Vec::new();
    if message.get("setupComplete").is_some() {
        said.push(Said::Ready);
    }
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let content = &message["serverContent"];
    said.extend(text(&content["inputTranscription"]["text"]).map(Said::Heard));
    for part in content["modelTurn"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
    {
        said.extend(text(&part["inlineData"]["data"]).map(Said::Audio));
    }
    said.extend(text(&content["outputTranscription"]["text"]).map(Said::Words));
    if content["interrupted"] == true {
        said.push(Said::Interrupted);
    }
    if content["turnComplete"] == true {
        said.push(Said::TurnDone);
    }
    for call in message["toolCall"]["functionCalls"]
        .as_array()
        .into_iter()
        .flatten()
    {
        said.push(Said::Call {
            id: call["id"].as_str().unwrap_or_default().to_string(),
            name: call["name"].as_str().unwrap_or_default().to_string(),
            args: call["args"].clone(),
        });
    }
    if let Some(ids) = message["toolCallCancellation"]["ids"].as_array() {
        said.push(Said::Cancelled(ids.iter().filter_map(text).collect()));
    }
    if message.get("goAway").is_some() {
        said.push(Said::GoAway);
    }
    let update = &message["sessionResumptionUpdate"];
    if update["resumable"] == true {
        said.extend(text(&update["newHandle"]).map(Said::Handle));
    }
    said
}
