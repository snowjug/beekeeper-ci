//! The speech channels of the pages, answered by `beekeeper_speech::engine` with the packs that the app downloads into its
//! own folder (or the Electron app's) and sherpa-onnx beside the program (or BEEKEEPER_SHERPA_LIB).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::Platform;
use beekeeper_core::cloud_speech::ON_THIS_PC;
use beekeeper_core::packs::Packs;
use beekeeper_core::speech::{
    LISTENING_PACK, Pack, SpeakRequest, Told, VOICE_PACK, catalog, listening_catalog, pack_asked,
    voice_sid,
};
use beekeeper_platform::{Https, SystemPlatform};
use beekeeper_speech::engine::{Engine, idle_after, threads};
use beekeeper_speech::sherpa::LIBRARY_NAME;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::cloud;
use crate::models::Models;
use crate::shell::{self, Shell};

/// How often idle models are looked for, at most.
const LOOK: Duration = Duration::from_secs(30);

pub struct Speech {
    engine: Arc<Engine>,
    packs: Arc<Packs>,
    told: Mutex<Told>,
    /// The listening model (`listen`) and where it is, which reads English dictation without Whisper.
    listening: Option<(Pack, PathBuf)>,
    /// Kept while the natural voice is not to be fetched by itself.
    declined: PathBuf,
}

/// The pages hear how the downloads of the packs go.
fn tell_pages(app: &AppHandle) {
    let speech = app.state::<Speech>();
    for page in app.webview_windows().keys() {
        if let Some(state) = speech.news_for(page) {
            shell::send(app, page, "speech:state", state);
        }
    }
}

/// Where sherpa-onnx is: beside the program, or BEEKEEPER_SHERPA_LIB.
pub fn sherpa_library() -> PathBuf {
    std::env::var_os("BEEKEEPER_SHERPA_LIB")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|exe| exe.with_file_name(LIBRARY_NAME))
        })
        .unwrap_or_default()
}

/// Loaded models are kept while the wake word can ask at any moment, and on mains power; BEEKEEPER_SPEECH_IDLE_MS
/// (tests) lets them go all the same.
fn kept_warm(app: &AppHandle) -> bool {
    std::env::var_os("BEEKEEPER_SPEECH_IDLE_MS").is_none()
        && (app.state::<Shell>().settings()["voice"]["wakeWord"] == true
            || app
                .state::<SystemPlatform>()
                .battery()
                .ok()
                .is_none_or(|battery| battery.on_ac))
}

impl Speech {
    /// `models` is the app's models folder: packs are downloaded there, and looked for there before the Electron app's
    /// (BEEKEEPER_SPEECH_MODELS in their place).
    pub fn open(app: &AppHandle, models: &Path, electron_data: Option<&Path>) -> Self {
        let library = sherpa_library();
        let earlier = std::env::var_os("BEEKEEPER_SPEECH_MODELS")
            .map(PathBuf::from)
            .or_else(|| electron_data.map(|data| data.join("models").join("speech")));
        let roots = std::iter::once(models.join("speech"))
            .chain(earlier)
            .collect();
        let pages = app.clone();
        let packs = Arc::new(Packs::new(
            catalog().clone(),
            roots,
            Arc::new(Https::new()),
            move || shell::on_main(&pages, tell_pages),
        ));
        let idle = std::env::var("BEEKEEPER_SPEECH_IDLE_MS").ok();
        let listening = library.is_file().then(|| {
            listening_catalog()
                .remove(LISTENING_PACK)
                .map(|pack| (pack, models.join("speech").join(LISTENING_PACK)))
        });
        let engine = Arc::new(Engine::new(
            library,
            Arc::clone(&packs),
            threads(),
            idle_after(idle.as_deref()),
        ));
        let weak = Arc::downgrade(&engine);
        let warm = app.clone();
        let reaper = std::thread::Builder::new()
            .name("speech-idle".into())
            .spawn(move || {
                while let Some(engine) = weak.upgrade() {
                    if !kept_warm(&warm) {
                        engine.release_idle();
                    }
                    let pause = engine.idle().min(LOOK);
                    drop(engine);
                    std::thread::sleep(pause);
                }
            });
        if let Err(error) = reaper {
            eprintln!("Speech models stay loaded: {error}");
        }
        Speech {
            engine,
            packs,
            told: Mutex::default(),
            listening: listening.flatten(),
            declined: models.join("voice-declined"),
        }
    }

    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) -> Value {
        let mut state = self.engine.status();
        state["listening"] = self
            .listening
            .as_ref()
            .is_some_and(|(pack, folder)| pack.installed_in(folder))
            .into();
        state
    }

    /// `speech:status`, which `page` asked for.
    pub fn status_for(&self, page: &str) -> Value {
        let state = self.state();
        self.told().heard(page, &state);
        state
    }

    /// The natural voice, which answers to the wake word are said with (and can be talked over), is fetched where it is
    /// chosen and the wake word is on, unless it was cancelled or removed here.
    fn fetch_voice(&self, voice: &Value) {
        if voice["wakeWord"] == true
            && voice["ttsEnabled"] != false
            && voice["ttsEngine"] == "natural"
            && !self.declined.exists()
        {
            self.packs.ensure(VOICE_PACK);
        }
    }

    /// Whether the natural voice is not to be fetched by itself, as said by cancelling or removing it, or asking for it.
    fn decline(&self, pack: &str, declined: bool) {
        if pack != VOICE_PACK {
            return;
        }
        let done = if declined {
            std::fs::write(&self.declined, "")
        } else {
            std::fs::remove_file(&self.declined)
        };
        if let Err(error) = done
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("The voice's download is not remembered: {error}");
        }
    }

    /// `speech:ensurePack`: the download starts, or is joined; its progress comes as `speech:state`.
    pub fn ensure_pack(&self, page: &str, input: &Value) -> Result<Value, String> {
        let pack = pack_asked(input).ok_or("Invalid input for speech:ensurePack")?;
        self.decline(pack, false);
        self.packs.ensure(pack);
        Ok(self.status_for(page))
    }

    /// `speech:cancelPack`.
    pub fn cancel_pack(&self, page: &str, input: &Value) -> Result<Value, String> {
        let pack = pack_asked(input).ok_or("Invalid input for speech:cancelPack")?;
        self.decline(pack, true);
        self.packs.cancel(pack);
        Ok(self.status_for(page))
    }

    /// `speech:removePack`: waits for a download of it to end, so it is called off the main thread.
    pub fn remove_pack(&self, page: &str, input: &Value) -> Result<Value, String> {
        let pack = pack_asked(input).ok_or("Invalid input for speech:removePack")?;
        self.decline(pack, true);
        self.engine.release(pack);
        self.packs
            .remove(pack)
            .map_err(|error| format!("The pack could not be removed: {}", error.kind()))?;
        Ok(self.status_for(page))
    }

    /// The state to send `page`, when it changed since the page heard of it: packs that are downloaded or removed, by
    /// this app or the Electron app, while Beekeeper runs.
    pub fn news_for(&self, page: &str) -> Option<Value> {
        self.told().news(page, self.state())
    }

    /// Whether what is said to the bar can be turned into text.
    pub fn hears(&self) -> bool {
        self.engine.can_hear()
    }

    /// Whether the natural voice can say a reply.
    pub fn speaks(&self) -> bool {
        self.engine.can_speak()
    }

    /// What Whisper makes of a recording at 16 kHz, in the language of the settings: the text and its language.
    pub fn reread(&self, samples: &[f32], settings: &Value) -> Option<(String, String)> {
        if !self.engine.can_hear() {
            return None;
        }
        let language = settings["voice"]["language"].as_str().unwrap_or("auto");
        let heard = self
            .engine
            .transcribe(samples, language, &preferred(settings))
            .inspect_err(|error| eprintln!("The words could not be read again: {error}"))
            .ok()?;
        (!heard.text.is_empty()).then_some((heard.text, heard.lang))
    }

    /// Loads at the start what reading again will need, while the models are kept warm. The natural voice is not: its
    /// model holds a few hundred MB, and the bar's page asks for it as it opens, while he is still speaking.
    pub fn warm(&self, app: &AppHandle) {
        let settings = app.state::<Shell>().settings();
        let voice = &settings["voice"];
        self.fetch_voice(voice);
        if voice["microphoneAllowed"] == false || !kept_warm(app) {
            return;
        }
        // Whisper reads again only what may not be English.
        let stt =
            voice["language"] != "en" && voice["sttEngine"].as_str().is_none_or(|e| e == "whisper");
        self.preload(app, &json!({ "stt": stt }), &settings);
    }

    /// Loads in the background what the page says it will need.
    pub fn preload(&self, app: &AppHandle, input: &Value, settings: &Value) {
        let (tts, stt) = (input["tts"] == true, input["stt"] == true);
        // Where the app listens itself and Groq hears him first, local Whisper reads again only if that fails: it is
        // loaded then, not ahead. Where the bar's page records (Hindi, no live listening), Whisper reads all of it.
        let stt = stt
            && !(app.state::<Models>().hears_in_cloud(settings) && crate::listen::available(app));
        let preferred = preferred(settings);
        let engine = Arc::clone(&self.engine);
        let spawned = std::thread::Builder::new()
            .name("speech-preload".into())
            .spawn(move || engine.preload(tts, stt, &preferred));
        if let Err(error) = spawned {
            eprintln!("Speech is loaded when it is used: {error}");
        }
    }
}

fn preferred(settings: &Value) -> String {
    settings["voice"]["whisperModel"]
        .as_str()
        .unwrap_or("small")
        .to_string()
}

/// `speech:synthesize`: the audio after its description, as ui/bridge.js takes them apart, and whether there is any.
/// `bar`: asked by the bar, whose replies alone Azure's voice says.
pub fn synthesize(
    app: &AppHandle,
    request: &SpeakRequest,
    bar: bool,
) -> Result<(Vec<u8>, bool), String> {
    if let Some(said) = cloud::synthesize(app, request, bar) {
        let (about, audio) = said?;
        return answered(&about, &audio);
    }
    let settings = app.state::<Shell>().settings();
    let voice = request
        .voice
        .as_deref()
        .or_else(|| settings["voice"]["naturalVoice"].as_str())
        .unwrap_or_default();
    let speed = request.speed.unwrap_or_else(|| {
        settings["voice"]["naturalSpeed"]
            .as_f64()
            .map_or(1.0, |s| s as f32)
    });
    let spoken = app.state::<Speech>().engine.synthesize(
        &request.text,
        request.lang,
        voice_sid(voice),
        speed,
    )?;
    let about = json!({ "format": "f32", "sampleRate": spoken.sample_rate,
        "durationMs": spoken.duration_ms, "engine": "natural", "lang": spoken.lang,
        "elapsedMs": spoken.elapsed_ms });
    let audio: Vec<u8> = spoken
        .samples
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    answered(&about, &audio)
}

/// The length of the description, the description and the audio.
fn answered(about: &Value, audio: &[u8]) -> Result<(Vec<u8>, bool), String> {
    let about = about.to_string();
    let length = u32::try_from(about.len()).map_err(|_| "Too much to say")?;
    let mut answer = Vec::with_capacity(4 + about.len() + audio.len());
    answer.extend(length.to_le_bytes());
    answer.extend(about.as_bytes());
    answer.extend(audio);
    Ok((answer, !audio.is_empty()))
}

const MICROPHONE_OFF: &str = "The microphone is off in Settings > Guardian.";

/// `speech:transcribe` of the bar: read by Azure Speech where the settings choose it, as the Electron app's bar does;
/// on this PC where Azure can't be reached, which is said with the words.
pub fn transcribe_bar(
    app: &AppHandle,
    samples: &[f32],
    language: Option<&str>,
) -> Result<Value, String> {
    if app.state::<Shell>().settings()["voice"]["microphoneAllowed"] == false {
        return Err(MICROPHONE_OFF.to_string());
    }
    match cloud::transcribe(app, samples) {
        Some(Ok(heard)) => Ok(heard),
        Some(Err(why)) if app.state::<Speech>().hears() => {
            eprintln!("{why}");
            let mut heard = transcribe(app, samples, language)?;
            heard["notice"] = ON_THIS_PC.into();
            Ok(heard)
        }
        Some(Err(why)) => Err(why),
        None => transcribe(app, samples, language),
    }
}

/// `speech:transcribe` on this PC (dictation's too), unless the microphone is switched off (GU-01), whatever the page
/// does.
pub fn transcribe(
    app: &AppHandle,
    samples: &[f32],
    language: Option<&str>,
) -> Result<Value, String> {
    let settings = app.state::<Shell>().settings();
    if settings["voice"]["microphoneAllowed"] == false {
        return Err(MICROPHONE_OFF.to_string());
    }
    let language = language
        .or_else(|| settings["voice"]["language"].as_str())
        .unwrap_or("auto");
    let heard =
        app.state::<Speech>()
            .engine
            .transcribe(samples, language, &preferred(&settings))?;
    Ok(
        json!({ "text": heard.text, "lang": heard.lang, "model": heard.model,
        "durationMs": heard.duration_ms, "audioMs": heard.audio_ms }),
    )
}
