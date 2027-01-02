//! Cloud speech with the user's own keys (`beekeeper_core::cloud_speech`): ElevenLabs' and Azure's voices, Azure's
//! recognition, and the keys, which the settings window saves, removes and tests (`ai:setKey`, `ai:clearKey`,
//! `ai:test`) and the system's store keeps.

use std::path::Path;
use std::time::Instant;

use beekeeper_core::actions::FetchError;
use beekeeper_core::cloud_speech::{
    self, AZURE_VOICE_RATE, CloudRequest, CloudVoice, ELEVENLABS_KEY, SPEECH_KEY,
};
use beekeeper_core::speech::{
    SpeakRequest, WHISPER_SAMPLE_RATE, detect_language, duration_ms, trim_silence,
};
use beekeeper_platform::keys::KeyStore;
use beekeeper_platform::post_cloud;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::shell::Shell;

pub struct CloudKeys(KeyStore);

impl CloudKeys {
    /// The keys are kept by the system, or in `data` where it has no store.
    pub fn open(data: &Path) -> Self {
        Self(KeyStore::new(data.to_path_buf()))
    }

    /// The speech key `name`, saved for the address that it goes to as the settings are now.
    fn get(&self, name: &str, settings: &Value) -> Option<String> {
        self.0
            .get(name, &cloud_speech::key_address(name, settings)?)
    }

    /// The masked key that the field `field` of the settings view is about (`view_for`).
    pub fn hint(&self, field: &str, settings: &Value) -> Option<String> {
        self.get(cloud_speech::key_name(field)?, settings)
            .map(|key| cloud_speech::mask(&key))
    }
}

fn key(app: &AppHandle, name: &str, settings: &Value) -> Option<String> {
    app.try_state::<CloudKeys>()?.get(name, settings)
}

pub(crate) fn send(request: &CloudRequest) -> Result<(u16, Vec<u8>), FetchError> {
    post_cloud(
        &request.url,
        &request.headers,
        &request.body,
        request.timeout,
        request.most,
    )
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Whether a reply is said in a cloud voice.
pub fn speaks(app: &AppHandle, settings: &Value) -> bool {
    cloud_speech::cloud_voice(settings, |name| key(app, name, settings).is_some()).is_some()
}

/// Whether Azure hears what is said to the bar.
pub fn azure_hears(app: &AppHandle, settings: &Value) -> bool {
    cloud_speech::azure_hears(settings, |name| key(app, name, settings).is_some())
}

/// A reply in the cloud voice that the settings choose, as `speech:synthesize` answers it: its description and audio;
/// none where it is said on this PC. Azure's voice says only the bar's replies, as in the Electron app.
pub fn synthesize(
    app: &AppHandle,
    request: &SpeakRequest,
    bar: bool,
) -> Option<Result<(Value, Vec<u8>), String>> {
    let settings = app.state::<Shell>().settings();
    let voice = cloud_speech::cloud_voice(&settings, |name| key(app, name, &settings).is_some())?;
    if voice == CloudVoice::Azure && !bar {
        return None;
    }
    Some(said(app, &settings, voice, request))
}

fn said(
    app: &AppHandle,
    settings: &Value,
    voice: CloudVoice,
    request: &SpeakRequest,
) -> Result<(Value, Vec<u8>), String> {
    let started = Instant::now();
    let lang = match request.lang {
        "en" => "en",
        "hi" => "hi",
        _ => detect_language(&request.text),
    };
    let text = request.text.trim();
    let name = match voice {
        CloudVoice::ElevenLabs => ELEVENLABS_KEY,
        CloudVoice::Azure => SPEECH_KEY,
    };
    let key = key(app, name, settings).ok_or("The key is not saved.")?;
    let (mut about, audio) = match voice {
        CloudVoice::ElevenLabs => {
            let audio = cloud_speech::elevenlabs_speak(&send, settings, &key, text, lang)?;
            let about = json!({ "format": "mp3", "sampleRate": 44_100,
                "durationMs": cloud_speech::mp3_duration_ms(audio.len()), "engine": "elevenlabs" });
            (about, audio)
        }
        CloudVoice::Azure => {
            let samples = cloud_speech::azure_speak(&send, settings, &key, text)?;
            let samples = trim_silence(&samples, AZURE_VOICE_RATE);
            let about = json!({ "format": "f32", "sampleRate": AZURE_VOICE_RATE,
                "durationMs": duration_ms(samples.len(), AZURE_VOICE_RATE), "engine": "azure" });
            (
                about,
                samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
            )
        }
    };
    about["lang"] = lang.into();
    about["elapsedMs"] = elapsed_ms(started).into();
    Ok((about, audio))
}

/// A recording of the bar read by Azure Speech, where the settings choose it: the `TranscribeResult`, or why not; none
/// where this PC reads it.
pub fn transcribe(app: &AppHandle, samples: &[f32]) -> Option<Result<Value, String>> {
    let settings = app.state::<Shell>().settings();
    if !azure_hears(app, &settings) {
        return None;
    }
    let started = Instant::now();
    let heard = key(app, SPEECH_KEY, &settings)
        .ok_or_else(|| "The key is not saved.".to_string())
        .and_then(|key| cloud_speech::azure_hear(&send, &settings, &key, samples));
    Some(heard.map(|text| {
        json!({ "text": text, "lang": "en", "model": "azure", "durationMs": elapsed_ms(started),
            "audioMs": duration_ms(samples.len(), WHISPER_SAMPLE_RATE) })
    }))
}

/// `ai:setKey`: a speech key, kept for the address it goes to.
pub fn set_key(app: &AppHandle, input: &Value) -> Result<(), String> {
    let (name, key) = cloud_speech::new_key(input).ok_or("Invalid input for ai:setKey")?;
    let settings = app.state::<Shell>().settings();
    let address = cloud_speech::key_address(name, &settings).ok_or(cloud_speech::REGION_FIRST)?;
    app.state::<CloudKeys>().0.set(name, &address, key)
}

/// `ai:clearKey`.
pub fn clear_key(app: &AppHandle, input: &Value) -> Result<(), String> {
    let name = cloud_speech::asked_key(input).ok_or("Invalid input for ai:clearKey")?;
    app.state::<CloudKeys>().0.remove(name)
}

/// `ai:test` of a speech service, in the Electron app's words.
pub fn test(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let settings = app.state::<Shell>().settings();
    let started = Instant::now();
    let result = match input["service"].as_str() {
        Some(SPEECH_KEY) => {
            let key = key(app, SPEECH_KEY, &settings);
            cloud_speech::test_azure(&send, &settings, key.as_deref())
        }
        Some(ELEVENLABS_KEY) => {
            let key = key(app, ELEVENLABS_KEY, &settings);
            cloud_speech::test_elevenlabs(&send, &settings, key.as_deref())
        }
        _ => return Err("Invalid input for ai:test".to_string()),
    };
    Ok(match result {
        Ok(message) => {
            json!({ "ok": true, "message": message, "latencyMs": elapsed_ms(started) })
        }
        Err(message) => json!({ "ok": false, "message": message }),
    })
}
