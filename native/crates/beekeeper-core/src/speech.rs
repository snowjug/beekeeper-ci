//! What surrounds the speech models: which packs are there, how a long recording is cut and in which language it is
//! heard, how the silence around a reply is trimmed, and which voice speaks. Ported from src/main/speech of the Electron
//! app; the packs and voices come from src/shared/speech.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

use crate::actions::Platform;
use crate::apps::{AppKind, InstalledApp};

/// The sample rate that Whisper hears.
pub const WHISPER_SAMPLE_RATE: u32 = 16_000;
/// The pack of the natural voice.
pub const VOICE_PACK: &str = "supertonic-3";
/// Written into a pack's folder once every file of it is there.
pub(crate) const MARKER: &str = "pack.json";
/// Whisper decodes at most 30 s; longer recordings are cut at quiet points.
const MAX_CHUNK_SECONDS: f64 = 28.0;
const SEARCH_WINDOW_SECONDS: f64 = 6.0;
const FRAME_SECONDS: f64 = 0.1;
const SILENCE_THRESHOLD: f64 = 0.004;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    packs: BTreeMap<String, Pack>,
    voices: Vec<Voice>,
    max_transcribe_seconds: u32,
}

/// A speech pack of src/shared/speech/packs.ts: files to download, or an archive to download and unpack.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    /// The size of its download.
    pub size_bytes: u64,
    #[serde(default)]
    pub files: Vec<PackFile>,
    pub archive: Option<Archive>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PackFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Archive {
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
    /// What the pack keeps of it: names and sizes.
    pub files: BTreeMap<String, u64>,
}

impl Pack {
    /// What its folder holds once installed (`expectedFiles`).
    pub fn expected(&self) -> Vec<(&str, u64)> {
        match &self.archive {
            Some(archive) => archive
                .files
                .iter()
                .map(|(name, bytes)| (name.as_str(), *bytes))
                .collect(),
            None => self
                .files
                .iter()
                .map(|file| (file.name.as_str(), file.bytes))
                .collect(),
        }
    }

    /// Whether it is installed in `folder`: its marker and every file at its size.
    pub fn installed_in(&self, folder: &Path) -> bool {
        folder.join(MARKER).is_file()
            && self.expected().iter().all(|(name, bytes)| {
                std::fs::metadata(folder.join(name)).is_ok_and(|m| m.len() == *bytes)
            })
    }
}

#[derive(Deserialize)]
struct Voice {
    id: String,
    sid: i32,
}

static DATA: LazyLock<Data> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../generated/speech.json"))
        .expect("generated/speech.json is written by gen/generate.mjs")
});

/// What each pack is made of.
pub fn catalog() -> &'static BTreeMap<String, Pack> {
    &DATA.packs
}

/// The pack of the streaming recogniser that the Rust app listens with: Kroko's English zipformer (CC-BY-SA, Banafo),
/// as k2-fsa publishes it for sherpa-onnx.
pub const LISTENING_PACK: &str = "kroko-en";

/// The packs of the Rust app's listening, kept apart from those that the pages know.
pub fn listening_catalog() -> BTreeMap<String, Pack> {
    let files = [
        ("encoder.onnx", 70_092_599),
        ("decoder.onnx", 617_488),
        ("joiner.onnx", 336_817),
        ("tokens.txt", 6310),
    ];
    let pack = Pack {
        size_bytes: 57_267_600,
        files: Vec::new(),
        archive: Some(Archive {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2".to_string(),
            bytes: 57_267_600,
            sha256: "c8676e5ff9ac2a85296e53ee0fd4d5fb1db6770e7a7647166eeafe349ade6834".to_string(),
            files: files.map(|(name, bytes)| (name.to_string(), bytes)).into(),
        }),
    };
    BTreeMap::from([(LISTENING_PACK.to_string(), pack)])
}

/// The Whisper packs whose download brought the live listening model with it: it is fetched while one of them still
/// wants it.
#[derive(Debug, Default)]
pub struct Companions(BTreeSet<String>);

impl Companions {
    pub fn asked(&mut self, pack: &str) {
        self.0.insert(pack.to_string());
    }

    /// The pack's download was paused, or the pack removed.
    pub fn withdrawn(&mut self, pack: &str) {
        self.0.remove(pack);
    }

    pub fn wanted(&self) -> bool {
        !self.0.is_empty()
    }
}

/// The pack that a page names, as the contract takes it.
pub fn pack_asked(input: &Value) -> Option<&str> {
    input["pack"]
        .as_str()
        .filter(|id| DATA.packs.contains_key(*id))
}

/// Opens the system's privacy switch of the microphone (`os:openMicSettings`); `os` is as `std::env::consts::OS`. The
/// error is what to tell the user.
pub fn open_mic_settings(platform: &dyn Platform, os: &str) -> Result<(), String> {
    let page = match os {
        "windows" => "ms-settings:privacy-microphone",
        "macos" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        _ => return Err("Allow the microphone in your system's sound settings.".to_string()),
    };
    let app = InstalledApp::new("Settings", AppKind::Builtin, page);
    platform.launch_app(&app).map_err(|error| error.message)
}

/// The speech state that each page heard last, from `speech:status` or `speech:state`.
#[derive(Debug, Default)]
pub struct Told(BTreeMap<String, Value>);

impl Told {
    pub fn heard(&mut self, page: &str, state: &Value) {
        self.0.insert(page.to_string(), state.clone());
    }

    /// `state` when `page` heard another one, as when a pack was installed while Beekeeper runs.
    pub fn news(&mut self, page: &str, state: Value) -> Option<Value> {
        if self.0.get(page) == Some(&state) {
            return None;
        }
        self.heard(page, &state);
        Some(state)
    }
}

/// The Whisper model to hear with: the one that the settings prefer if it is there, else the other, else none.
pub fn whisper_size(preferred: &str, ready: impl Fn(&str) -> bool) -> Option<&'static str> {
    let order = if preferred == "base" {
        ["base", "small"]
    } else {
        ["small", "base"]
    };
    order
        .into_iter()
        .find(|size| ready(&format!("whisper-{size}")))
}

/// The speaker of a stored voice id; the first voice for one that is not known.
pub fn voice_sid(id: &str) -> i32 {
    DATA.voices
        .iter()
        .find(|voice| voice.id == id)
        .or_else(|| DATA.voices.first())
        .map_or(0, |voice| voice.sid)
}

/// Whether a recording of this many samples is one that Beekeeper hears: a tenth of a second to a minute.
pub fn hearable(samples: usize) -> bool {
    let rate = WHISPER_SAMPLE_RATE as usize;
    (rate / 10..=rate * DATA.max_transcribe_seconds as usize).contains(&samples)
}

fn mean_abs(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.iter().map(|s| f64::from(s.abs())).sum::<f64>() / samples.len() as f64
}

fn count(seconds: f64, rate: u32) -> usize {
    (seconds * f64::from(rate)).round() as usize
}

/// A recording in pieces of at most 28 s, cut where it is quietest (between words).
pub fn split_for_whisper(samples: &[f32]) -> Vec<&[f32]> {
    let rate = WHISPER_SAMPLE_RATE;
    let max = count(MAX_CHUNK_SECONDS, rate);
    let frame = count(FRAME_SECONDS, rate).max(1);
    let window = count(SEARCH_WINDOW_SECONDS, rate);
    let mut chunks = Vec::new();
    let mut rest = samples;
    while rest.len() > max {
        let mut cut = max;
        let mut level = f64::INFINITY;
        let mut from = max - window;
        while from + frame <= max {
            let here = mean_abs(&rest[from..from + frame]);
            if here < level {
                level = here;
                cut = from + (frame as f64 / 2.0).round() as usize;
            }
            from += frame;
        }
        let (chunk, left) = rest.split_at(cut);
        chunks.push(chunk);
        rest = left;
    }
    chunks.push(rest);
    chunks
}

/// The audio without the silence that the voice model leaves before and after a sentence, with a short margin so that no
/// consonant is clipped.
pub fn trim_silence(samples: &[f32], rate: u32) -> &[f32] {
    let keep_start = count(0.040, rate);
    let keep_end = count(0.160, rate);
    let window = (f64::from(rate) / 100.0).round().max(1.0) as usize;
    let mut loud = samples
        .chunks(window)
        .enumerate()
        .filter(|(_, chunk)| mean_abs(chunk) > SILENCE_THRESHOLD)
        .map(|(n, chunk)| (n * window, n * window + chunk.len()));
    let Some((first, mut last)) = loud.next() else {
        return &samples[..samples.len().min(keep_start + keep_end)];
    };
    if let Some((_, end)) = loud.next_back() {
        last = end;
    }
    &samples[first.saturating_sub(keep_start)..samples.len().min(last + keep_end)]
}

/// The length of so many samples in milliseconds.
pub fn duration_ms(samples: usize, rate: u32) -> u64 {
    (samples as f64 / f64::from(rate) * 1000.0).round() as u64
}

/// The longest text that one `speech:synthesize` takes, as its contract.
const MAX_TEXT: usize = 4000;

/// A page's `speech:synthesize`.
#[derive(Debug, PartialEq)]
pub struct SpeakRequest {
    pub text: String,
    /// `auto`, `en` or `hi`.
    pub lang: &'static str,
    /// Another voice or speed than the settings'.
    pub voice: Option<String>,
    pub speed: Option<f32>,
}

/// `auto` (also when none is given), `en` or `hi`; `None` for anything else.
pub fn language(value: Option<&Value>) -> Option<&'static str> {
    match value {
        None => Some("auto"),
        Some(value) => ["auto", "en", "hi"]
            .into_iter()
            .find(|language| value.as_str() == Some(*language)),
    }
}

/// The request of a page, held to the contract of src/shared/ipc/areas/speech.contract.ts.
pub fn speak_request(input: &Value) -> Option<SpeakRequest> {
    let text = input["text"].as_str().filter(|text| {
        !text.trim().is_empty() && (1..=MAX_TEXT).contains(&text.encode_utf16().count())
    })?;
    let voice = match input.get("voice") {
        None => None,
        Some(id) => Some(
            id.as_str()
                .filter(|id| DATA.voices.iter().any(|voice| voice.id == *id))?
                .to_string(),
        ),
    };
    let speed = match input.get("speed") {
        None => None,
        Some(speed) => Some(speed.as_f64().filter(|speed| (0.5..=2.0).contains(speed))? as f32),
    };
    Some(SpeakRequest {
        text: text.to_string(),
        lang: language(input.get("lang"))?,
        voice,
        speed,
    })
}

/// A page's recording: little-endian 32-bit floats at 16 kHz, of a length that is heard.
pub fn recording(bytes: &[u8]) -> Option<Vec<f32>> {
    let (samples, rest) = bytes.as_chunks::<4>();
    (rest.is_empty() && hearable(samples.len()))
        .then(|| samples.iter().map(|s| f32::from_le_bytes(*s)).collect())
}

/// `hi` when there are Devanagari words and at least as many as Latin ones, else `en`.
pub fn detect_language(text: &str) -> &'static str {
    let devanagari = |c: char| matches!(c, '\u{900}'..='\u{963}' | '\u{966}'..='\u{97f}');
    let latin = |c: char| c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}');
    let mut hindi = 0;
    let mut other = 0;
    for word in text.split_whitespace() {
        if word.chars().any(devanagari) {
            hindi += 1;
        } else if word.chars().any(latin) {
            other += 1;
        }
    }
    if hindi > 0 && hindi >= other {
        "hi"
    } else {
        "en"
    }
}

/// The words of a whole recording and their language. `hear` is given one window at a time and a language (`""` asks it to
/// detect one) and answers with the words and the language it heard them in. A detected language that Beekeeper does not
/// serve is taken for an accent, and the window heard again as English; later windows are heard in the first one's.
pub fn transcribe<E>(
    samples: &[f32],
    requested: &str,
    mut hear: impl FnMut(&[f32], &str) -> Result<(String, String), E>,
) -> Result<(String, String), E> {
    let mut language = match requested {
        "en" => "en",
        "hi" => "hi",
        _ => "",
    };
    let mut detected = language.to_string();
    let mut parts = Vec::new();
    for chunk in split_for_whisper(samples) {
        let (mut text, mut lang) = hear(chunk, language)?;
        if language.is_empty() && lang != "en" && lang != "hi" {
            (text, lang) = hear(chunk, "en")?;
        }
        if detected.is_empty() {
            detected.clone_from(&lang);
        }
        if language.is_empty() {
            language = if lang == "hi" { "hi" } else { "en" };
        }
        if !text.is_empty() {
            parts.push(text);
        }
    }
    let text = parts
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if detected.is_empty() {
        detected = "en".to_string();
    }
    Ok((text, detected))
}
