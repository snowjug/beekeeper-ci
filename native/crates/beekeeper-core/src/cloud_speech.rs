//! Cloud speech as the Electron app has it (src/main/speech/elevenlabs.ts, src/renderer/assistant/voice/azure.ts,
//! src/shared/voiceEngines.ts): which engine the settings and the saved keys pick, what is sent where, and what the
//! answers mean. The platform does the sending; each key goes only to its own service.

use std::time::Duration;

use serde_json::{Value, json};

use crate::actions::FetchError;
use crate::apps::{InstalledApp, site_names};
use crate::commands::{self, Context};
use crate::llm::Provider;
use crate::speech::WHISPER_SAMPLE_RATE;
use crate::text::js_trim;

/// The names of the speech keys, as the key store, `ai:setKey` and the Electron app know them.
pub const SPEECH_KEY: &str = "speech";
pub const ELEVENLABS_KEY: &str = "elevenlabs";

/// The sample rate of Azure's voice, as it is asked for.
pub const AZURE_VOICE_RATE: u32 = 24_000;

/// Said with words that Whisper read because Azure could not be reached.
pub const ON_THIS_PC: &str = "Azure Speech is not reachable, so I used on-device recognition.";
/// Why an Azure Speech key is not saved before a region: it is kept for the region's address.
pub const REGION_FIRST: &str = "Enter the Speech region first.";

const ELEVENLABS: &str = "https://api.elevenlabs.io";
/// Of `mp3_44100_64`, from which the length of the audio is estimated.
const ELEVENLABS_BITRATE: u64 = 64_000;
const ELEVENLABS_UNREACHED: &str =
    "Beekeeper could not reach ElevenLabs. Check your internet connection.";
const NO_VOICE_ID: &str = "Paste a voice ID from your ElevenLabs Voice Library first.";
const NOT_SET_UP: &str = "Enter the Speech region and key first.";
const AZURE_UNREACHED: &str =
    "I could not reach Azure Speech. Check your internet connection and the region.";

/// How long a voice or a recognition may take, and a token for a test.
const SPEECH_TIMEOUT: Duration = Duration::from_secs(20);
const TOKEN_TIMEOUT: Duration = Duration::from_secs(10);
/// The most that is read of an answer with audio, far more than the longest reply's, and of one with words.
const MOST_AUDIO: u64 = 32 * 1024 * 1024;
const MOST_WORDS: u64 = 64 * 1024;

/// Groq's address: its key also hears (Whisper large v3 turbo), far better than the streaming model on this PC.
const GROQ: &str = "https://api.groq.com/";
const GROQ_EARS: &str = "whisper-large-v3-turbo";
/// A later answer than this is no better than this PC's words.
const GROQ_TIMEOUT: Duration = Duration::from_secs(3);
/// What Whisper is told it hears, so that it keeps to these languages and their scripts.
const GROQ_PROMPT: &str =
    "A request to Beekeeper, a voice assistant, in English, Hindi or Hinglish.";
const BOUNDARY: &str = "beekeeper-voice-7d1f4c90a2b85e36";
/// The slots that carry words of his own: a search, a name, a note.
const OWN_WORDS: [&str; 8] = [
    "query", "text", "word", "place", "name", "body", "label", "request",
];

/// Whether words that were streamed are worth a larger recogniser's ears: no command, or one that carries words of his
/// own, which the streaming model mishears ("search for Taj Mahal" was heard as "dashboard"). An app or site whose name
/// the hot words know is taken as heard.
pub fn worth_hearing_again(words: &str, context: &Context, apps: &[InstalledApp]) -> bool {
    let Some(intent) = commands::parse(words, context) else {
        return true;
    };
    let known = |name: &str| {
        apps.iter().any(|app| app.name.eq_ignore_ascii_case(name))
            || site_names().any(|site| site.eq_ignore_ascii_case(name))
    };
    OWN_WORDS
        .iter()
        .filter_map(|slot| intent.slots[*slot].as_str())
        .any(|value| {
            !(value.is_empty() || matches!(intent.id, "open-app" | "close-app") && known(value))
        })
}

/// The provider that hears: Groq's among these (the models for words, which "Keep questions on this PC" and the
/// preference "off" leave out).
pub fn groq_ears(providers: &[Provider]) -> Option<&Provider> {
    providers
        .iter()
        .find(|provider| provider.base_url.starts_with(GROQ) && provider.key.is_some())
}

/// What Groq's Whisper makes of a recording at 16 kHz, in the language of the settings ("en", "hi" or any other, for it
/// to tell).
pub fn groq_hear(
    send: Sends,
    provider: &Provider,
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    let mut body = Vec::new();
    let mut fields = vec![
        ("model", GROQ_EARS),
        ("response_format", "json"),
        ("temperature", "0"),
        ("prompt", GROQ_PROMPT),
    ];
    if matches!(language, "en" | "hi") {
        fields.push(("language", language));
    }
    for (name, value) in fields {
        body.extend(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .into_bytes(),
        );
    }
    body.extend(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"said.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\n"
        )
        .into_bytes(),
    );
    body.extend(wav(samples));
    body.extend(format!("\r\n--{BOUNDARY}--\r\n").into_bytes());
    let key = provider.key.as_deref().unwrap_or_default();
    let request = CloudRequest {
        url: format!("{}/audio/transcriptions", provider.base_url),
        headers: vec![
            ("authorization", format!("Bearer {key}")),
            (
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ),
        ],
        body,
        timeout: GROQ_TIMEOUT,
        most: MOST_WORDS,
    };
    match send(&request) {
        Ok((200..=299, answer)) => serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|answer| Some(answer["text"].as_str()?.trim().to_string()))
            .ok_or_else(|| "Groq's answer could not be read.".to_string()),
        Ok((status, _)) => Err(format!("Groq answered with HTTP {status}.")),
        Err(error) => Err(format!("Groq could not be reached: {error:?}.")),
    }
}

/// A request to a cloud service. Not `Debug`: its headers hold the user's key.
pub struct CloudRequest {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    pub timeout: Duration,
    /// The most of a successful answer that is read.
    pub most: u64,
}

/// Sends a request, following no redirect: the status, and the body of a success.
pub type Sends<'a> = &'a dyn Fn(&CloudRequest) -> Result<(u16, Vec<u8>), FetchError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudVoice {
    ElevenLabs,
    Azure,
}

/// The Azure Speech region of the settings, where it can be one (letters, digits and dashes, as the Electron app takes
/// it): the hosts that the key goes to are made of it.
pub fn speech_region(settings: &Value) -> Option<&str> {
    let region = js_trim(settings["ai"]["speechRegion"].as_str()?);
    ((1..=40).contains(&region.len())
        && region
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    .then_some(region)
}

/// The chosen ElevenLabs voice, letters and digits as the settings take it.
fn voice_id(settings: &Value) -> Option<&str> {
    let id = js_trim(settings["voice"]["elevenLabsVoiceId"].as_str()?);
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(id)
}

/// Azure Speech is set up (`speechConfigured`): switched on, with a region and its key.
fn azure_configured(settings: &Value, saved: impl Fn(&str) -> bool) -> bool {
    settings["ai"]["useAzureSpeech"] == true
        && speech_region(settings).is_some()
        && saved(SPEECH_KEY)
}

/// The cloud voice that says replies, as `resolveEngines` picks it: none for the voices of this PC, nor while the chosen
/// cloud voice lacks its key, voice ID, region or switch. `saved` tells whether the key of a name is saved; only the
/// chosen engine's is asked for.
pub fn cloud_voice(settings: &Value, saved: impl Fn(&str) -> bool) -> Option<CloudVoice> {
    match settings["voice"]["ttsEngine"].as_str()? {
        "azure" => azure_configured(settings, saved).then_some(CloudVoice::Azure),
        "elevenlabs" => (voice_id(settings).is_some() && saved(ELEVENLABS_KEY))
            .then_some(CloudVoice::ElevenLabs),
        _ => None,
    }
}

/// Whether Azure hears what is said to the bar (`resolveEngines`); this PC does otherwise.
pub fn azure_hears(settings: &Value, saved: impl Fn(&str) -> bool) -> bool {
    settings["voice"]["sttEngine"] == "azure" && azure_configured(settings, saved)
}

/// The address that the key `name` is kept for and goes to: ElevenLabs', or Azure Speech's of the settings' region.
pub fn key_address(name: &str, settings: &Value) -> Option<String> {
    match name {
        ELEVENLABS_KEY => Some(ELEVENLABS.to_string()),
        SPEECH_KEY => speech_region(settings)
            .map(|region| format!("https://{region}.api.cognitive.microsoft.com")),
        _ => None,
    }
}

/// The name of the key that a field of the settings view hints at (`SecretsView`).
pub fn key_name(field: &str) -> Option<&'static str> {
    match field {
        "speechKey" => Some(SPEECH_KEY),
        "elevenLabsKey" => Some(ELEVENLABS_KEY),
        _ => None,
    }
}

/// The speech key that a page names (`ai:clearKey`).
pub fn asked_key(input: &Value) -> Option<&'static str> {
    [SPEECH_KEY, ELEVENLABS_KEY]
        .into_iter()
        .find(|name| input["name"] == *name)
}

/// A speech key of `ai:setKey`, as the Electron app takes it: its name and the key, trimmed.
pub fn new_key(input: &Value) -> Option<(&'static str, &str)> {
    let name = asked_key(input)?;
    let key = js_trim(input["value"].as_str()?);
    ((8..=400).contains(&key.encode_utf16().count()) && !key.chars().any(char::is_control))
        .then_some((name, key))
}

/// The hint of a saved key for the settings window (`maskSecret`): its last four characters alone.
pub fn mask(key: &str) -> String {
    let count = key.chars().count();
    if count <= 4 {
        return "••••".to_string();
    }
    let tail: String = key.chars().skip(count - 4).collect();
    format!("••••••••{tail}")
}

/// What an ElevenLabs status that is no success means (`describeElevenLabsStatus`).
fn elevenlabs_refusal(status: u16) -> String {
    let message = match status {
        400 | 422 => "ElevenLabs did not accept the request. Check the voice ID and model.",
        401 | 403 => {
            "ElevenLabs rejected the API key. Check that it is correct and has text-to-speech access."
        }
        404 => "ElevenLabs could not find that voice ID. Copy it again from your Voice Library.",
        402 | 429 => "Your ElevenLabs quota or rate limit has been reached.",
        // A redirect is not followed: the key goes to that one address.
        300..=399 => ELEVENLABS_UNREACHED,
        500.. => "ElevenLabs is having problems right now. Try again later.",
        _ => return format!("ElevenLabs answered with HTTP {status}."),
    };
    message.to_string()
}

/// `text` in the chosen ElevenLabs voice, as MP3.
pub fn elevenlabs_speak(
    send: Sends,
    settings: &Value,
    key: &str,
    text: &str,
    lang: &str,
) -> Result<Vec<u8>, String> {
    let voice_id = voice_id(settings).ok_or(NO_VOICE_ID)?;
    let model = settings["voice"]["elevenLabsModel"]
        .as_str()
        .unwrap_or("eleven_flash_v2_5");
    let mut body = json!({ "text": text, "model_id": model });
    // Only the Flash model takes a language.
    if model == "eleven_flash_v2_5" {
        body["language_code"] = lang.into();
    }
    let request = CloudRequest {
        url: format!("{ELEVENLABS}/v1/text-to-speech/{voice_id}?output_format=mp3_44100_64"),
        headers: vec![
            ("xi-api-key", key.to_string()),
            ("content-type", "application/json".to_string()),
            ("accept", "audio/mpeg".to_string()),
        ],
        body: body.to_string().into_bytes(),
        timeout: SPEECH_TIMEOUT,
        most: MOST_AUDIO,
    };
    let (status, audio) = send(&request).map_err(|_| ELEVENLABS_UNREACHED)?;
    if !(200..300).contains(&status) {
        return Err(elevenlabs_refusal(status));
    }
    if audio.is_empty() {
        return Err("ElevenLabs returned no audio.".to_string());
    }
    Ok(audio)
}

/// The length of that MP3 by its bit rate; the player knows it once it is decoded.
pub fn mp3_duration_ms(bytes: usize) -> u64 {
    (bytes as u64 * 8 * 1000 + ELEVENLABS_BITRATE / 2) / ELEVENLABS_BITRATE
}

/// Text inside SSML (`escapeXml`); control characters that XML can't hold are left out.
pub fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => out.push(c),
        }
    }
    out
}

/// One utterance in a neural voice at a speaking rate (1 = normal), as `buildSsml` makes it.
pub fn ssml(text: &str, voice: &str, rate: f64) -> String {
    // Rounded as JavaScript rounds.
    let percent = ((rate.clamp(0.5, 2.0) - 1.0) * 100.0 + 0.5).floor() as i32;
    let sign = if percent >= 0 { "+" } else { "" };
    let (voice, text) = (escape_xml(voice), escape_xml(text));
    format!(
        "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"en-US\">\
         <voice name=\"{voice}\"><prosody rate=\"{sign}{percent}%\">{text}</prosody></voice></speak>"
    )
}

/// The body of Azure's success, or why there is none.
fn azure_answer(send: Sends, request: &CloudRequest) -> Result<Vec<u8>, String> {
    let (status, body) = send(request).map_err(|_| AZURE_UNREACHED)?;
    match status {
        200..=299 => Ok(body),
        401 | 403 => Err("Azure rejected the Speech key. Check the key and region.".to_string()),
        // A redirect is not followed: the key goes to that one address.
        300..=399 => Err(AZURE_UNREACHED.to_string()),
        _ => Err(format!("Azure Speech answered with HTTP {status}.")),
    }
}

/// `text` in the chosen Azure voice: mono samples at `AZURE_VOICE_RATE`.
pub fn azure_speak(
    send: Sends,
    settings: &Value,
    key: &str,
    text: &str,
) -> Result<Vec<f32>, String> {
    let region = speech_region(settings).ok_or(NOT_SET_UP)?;
    let voice = settings["voice"]["azureVoice"]
        .as_str()
        .unwrap_or("en-US-AriaNeural");
    let rate = settings["voice"]["ttsRate"].as_f64().unwrap_or(1.0);
    let request = CloudRequest {
        url: format!("https://{region}.tts.speech.microsoft.com/cognitiveservices/v1"),
        headers: vec![
            ("ocp-apim-subscription-key", key.to_string()),
            ("content-type", "application/ssml+xml".to_string()),
            (
                "x-microsoft-outputformat",
                "raw-24khz-16bit-mono-pcm".to_string(),
            ),
            ("user-agent", "Beekeeper".to_string()),
        ],
        body: ssml(text, voice, rate).into_bytes(),
        timeout: SPEECH_TIMEOUT,
        most: MOST_AUDIO,
    };
    let audio = azure_answer(send, &request)?;
    let (samples, _) = audio.as_chunks::<2>();
    if samples.is_empty() {
        return Err("Azure Speech returned no audio.".to_string());
    }
    Ok(samples
        .iter()
        .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32_768.0)
        .collect())
}

/// A recording at 16 kHz as a WAV file of 16-bit samples (`toPcm16`).
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let rate = WHISPER_SAMPLE_RATE;
    let length = (samples.len() * 2) as u32;
    let mut out: Vec<u8> = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + length).to_le_bytes());
    out.extend(b"WAVEfmt ");
    // PCM, one channel, 2 bytes a sample.
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(length.to_le_bytes());
    out.extend(samples.iter().flat_map(|&sample| {
        let sample = sample.clamp(-1.0, 1.0);
        let scale = if sample < 0.0 { 32_768.0 } else { 32_767.0 };
        ((sample * scale) as i16).to_le_bytes()
    }));
    out
}

/// What Azure makes of a recording at 16 kHz, in US English as the Electron app hears it: nothing where it heard no
/// words.
pub fn azure_hear(
    send: Sends,
    settings: &Value,
    key: &str,
    samples: &[f32],
) -> Result<String, String> {
    let region = speech_region(settings).ok_or(NOT_SET_UP)?;
    let request = CloudRequest {
        url: format!(
            "https://{region}.stt.speech.microsoft.com/speech/recognition/conversation/cognitiveservices/v1\
             ?language=en-US&format=simple"
        ),
        headers: vec![
            ("ocp-apim-subscription-key", key.to_string()),
            (
                "content-type",
                "audio/wav; codecs=audio/pcm; samplerate=16000".to_string(),
            ),
            ("accept", "application/json".to_string()),
        ],
        body: wav(samples),
        timeout: SPEECH_TIMEOUT,
        most: MOST_WORDS,
    };
    let answer: Value = serde_json::from_slice(&azure_answer(send, &request)?).unwrap_or_default();
    match answer["RecognitionStatus"].as_str() {
        Some("Success") => {
            Ok(js_trim(answer["DisplayText"].as_str().unwrap_or_default()).to_string())
        }
        Some("NoMatch" | "InitialSilenceTimeout" | "BabbleTimeout") => Ok(String::new()),
        _ => Err("Azure Speech stopped unexpectedly.".to_string()),
    }
}

/// `ai:test` of Azure Speech: whether the region and key get a token, as the Electron app asks. The words of a success,
/// or of what is wrong.
pub fn test_azure(send: Sends, settings: &Value, key: Option<&str>) -> Result<String, String> {
    if js_trim(settings["ai"]["speechRegion"].as_str().unwrap_or_default()).is_empty() {
        return Err(NOT_SET_UP.to_string());
    }
    let region = speech_region(settings)
        .ok_or("The Speech region looks invalid (for example \"westeurope\").")?;
    let key = key.ok_or(NOT_SET_UP)?;
    let request = CloudRequest {
        url: format!("https://{region}.api.cognitive.microsoft.com/sdk/token/issueToken"),
        headers: vec![("ocp-apim-subscription-key", key.to_string())],
        body: Vec::new(),
        timeout: TOKEN_TIMEOUT,
        most: MOST_WORDS,
    };
    let token = azure_answer(send, &request)?;
    if js_trim(&String::from_utf8_lossy(&token)).is_empty() {
        return Err("Azure Speech returned an empty token.".to_string());
    }
    Ok(format!("Connected to Azure Speech in \"{region}\"."))
}

/// `ai:test` of ElevenLabs: a word in the chosen voice.
pub fn test_elevenlabs(send: Sends, settings: &Value, key: Option<&str>) -> Result<String, String> {
    let key = key.ok_or("Enter your ElevenLabs API key first.")?;
    elevenlabs_speak(send, settings, key, "Hello.", "en")?;
    Ok("Connected to ElevenLabs. The voice works.".to_string())
}
