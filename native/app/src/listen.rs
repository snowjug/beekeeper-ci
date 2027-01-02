//! What is said to the bar, heard by the app itself: the microphone that the wake word shares, a streaming recogniser
//! with hot words, and an end of speech that depends on what was said (`beekeeper_core::listening`). The glue of the bar
//! (voice.rs) and of dictation ask for a listening and are told its words as they come.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform;
use beekeeper_core::apps::{InstalledApp, site_names};
use beekeeper_core::cloud_speech;
use beekeeper_core::commands::Context;
use beekeeper_core::dictation::reads_again;
use beekeeper_core::hotwords::{PastNames, hotwords};
use beekeeper_core::listener::Audio;
use beekeeper_core::listening::{
    Event, FEED_RATE, Feed, Listening, Recorded, feed, judge, same_words,
};
use beekeeper_core::pace::Pace;
use beekeeper_core::packs::Packs;
use beekeeper_core::reflex::Habits;
use beekeeper_core::speech::{Companions, LISTENING_PACK, listening_catalog};
use beekeeper_platform::{Https, SystemPlatform};
use beekeeper_speech::engine::threads;
use beekeeper_speech::hub::{Device, Hub, Recording, Tap};
use beekeeper_speech::online::Online;
use chrono::{Local, Utc};
use serde_json::Value;
use tauri::{AppHandle, Manager};

pub use beekeeper_core::listening::Mode;

use crate::desk::Desk;
use crate::latency;
use crate::models::Models;
use crate::shell::{self, Shell};
use crate::speech::{Speech, sherpa_library};
use crate::wake::{self, Wake};

/// The audio of one listening, in chunks of this many milliseconds.
const CHUNK_MS: u32 = 20;
/// The audio from before a shortcut's listening that is heard too: a word may start as the key is pressed.
const BEFORE_MS: u32 = 200;
/// A wake this recent is the start of the listening that follows it.
const WAKE_WAITS: Duration = Duration::from_secs(3);
/// The longest that Groq's hearing is waited for at the end: an answer that is slower than that is not worth the wait.
const CLOUD_WAIT: Duration = Duration::from_millis(1200);

/// What a listening says of itself. It ends with one `Final`, `Nothing` or `Failed`; a dictation gives a `Final` for each
/// phrase until it is finished or cancelled.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// The loudness, 0..1.
    Level(f32),
    /// All the words of the utterance so far.
    Partial(String),
    /// Words to show that go beyond them, from the preview; nothing else is to come of them.
    Preview(String),
    /// Words that already make a command: what can do no harm may be got ready.
    Likely(String),
    Final {
        text: String,
        lang: String,
    },
    Nothing,
    Failed(String),
}

const RUN: u8 = 0;
const FINISH: u8 = 1;
const CANCEL: u8 = 2;

/// A listening under way; dropping it cancels it.
pub struct Session(Arc<AtomicU8>);

impl Session {
    /// Ends it now (push-to-talk let go, the microphone button): what was said is still read.
    pub fn finish(&self) {
        let _ = self
            .0
            .compare_exchange(RUN, FINISH, Ordering::AcqRel, Ordering::Acquire);
    }

    /// Ends it: nothing more is told.
    pub fn cancel(&self) {
        self.0.store(CANCEL, Ordering::Release);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The microphone and the recogniser, kept for every listening.
pub struct Ears {
    hub: Option<Hub>,
    library: PathBuf,
    packs: Arc<Packs>,
    recogniser: Arc<Mutex<Option<Online>>>,
    loading: Arc<AtomicBool>,
    /// The last wake: when, and how long before it the phrase had ended.
    woke: Mutex<Option<(Instant, u32)>>,
    /// The names in past requests, as read from the saved history.
    past: Mutex<PastNames>,
    /// The Whisper downloads that asked for the listening model with them.
    companions: Mutex<Companions>,
}

impl Ears {
    /// `models` is the app's models folder, where the recogniser's pack is downloaded.
    pub fn new(app: &AppHandle, models: &Path) -> Self {
        // A recording takes the microphone's place where there is none (the latency check of CI).
        let hub = match std::env::var_os("BEEKEEPER_MIC_WAV") {
            Some(path) => Hub::new(Recording(path.into())),
            None => Hub::new(Device),
        };
        let pages = app.clone();
        let packs = Arc::new(Packs::new(
            listening_catalog(),
            vec![models.join("speech")],
            Arc::new(Https::new()),
            move || shell::on_main(&pages, |app| app.state::<Ears>().load()),
        ));
        Ears {
            hub: hub
                .inspect_err(|error| eprintln!("The app cannot listen: {error}"))
                .ok(),
            library: sherpa_library(),
            packs,
            recogniser: Arc::default(),
            loading: Arc::default(),
            woke: Mutex::default(),
            past: Mutex::default(),
            companions: Mutex::default(),
        }
    }

    /// The microphone for a listener, from `back_ms` ago.
    pub fn tap(&self, chunk_ms: u32, back_ms: u32) -> Result<Tap, String> {
        self.hub
            .as_ref()
            .ok_or("The microphone is not there.")?
            .listen(chunk_ms, back_ms)
    }

    /// The wake word woke, its phrase having ended `ago_ms` before.
    pub fn woke(&self, ago_ms: u32) {
        *lock(&self.woke) = Some((Instant::now(), ago_ms));
    }

    /// The names in past requests; only rows new since the last time are read.
    fn past_names(&self, app: &AppHandle) -> Vec<String> {
        let Some(desk) = app.try_state::<Desk>() else {
            return Vec::new();
        };
        if !app.state::<Shell>().keeps_history() {
            return Vec::new();
        }
        let (rows, _) = lock(&desk.history).list(None, None);
        lock(&self.past).names(&rows, &Local, Utc::now().timestamp_millis())
    }

    /// How far back the listening that starts now begins: from the end of a wake phrase just said.
    fn back(&self) -> u32 {
        match lock(&self.woke).take() {
            Some((at, ago)) if at.elapsed() < WAKE_WAITS => {
                ago.saturating_add(u32::try_from(at.elapsed().as_millis()).unwrap_or(0))
            }
            _ => BEFORE_MS,
        }
    }

    fn recogniser(&self) -> Option<Online> {
        lock(&self.recogniser).clone()
    }

    /// Whether the recogniser is there, or on its way: a listening waits for it.
    fn ready(&self) -> bool {
        self.loading.load(Ordering::Acquire) || self.recogniser().is_some()
    }

    /// The recogniser, waited for while it loads; None when it can't be had or the listening is cancelled.
    fn loaded(&self, control: &AtomicU8) -> Option<Online> {
        self.load();
        while self.loading.load(Ordering::Acquire) && control.load(Ordering::Acquire) != CANCEL {
            thread::sleep(Duration::from_millis(20));
        }
        self.recogniser()
    }

    /// Loads the recogniser once its pack is there, off the main thread, and decodes a moment of silence so that the
    /// first words are not slower than the next.
    fn load(&self) {
        let Some(folder) = self.packs.folder(LISTENING_PACK) else {
            return;
        };
        if self.recogniser().is_some() || self.loading.swap(true, Ordering::AcqRel) {
            return;
        }
        let (library, slot, loading) = (
            self.library.clone(),
            Arc::clone(&self.recogniser),
            Arc::clone(&self.loading),
        );
        let spawned = thread::Builder::new()
            .name("listening-load".into())
            .spawn(move || {
                match Online::load(&library, &folder, threads()) {
                    Ok(online) => {
                        if let Ok(mut stream) = online.stream("") {
                            beekeeper_core::listening::Streaming::accept(
                                &mut stream,
                                &[0.0; 16_000],
                                16_000,
                            );
                        }
                        *lock(&slot) = Some(online);
                    }
                    Err(error) => eprintln!("The app cannot listen itself yet: {error}"),
                }
                loading.store(false, Ordering::Release);
            });
        if let Err(error) = spawned {
            eprintln!("The app cannot listen itself: {error}");
            self.loading.store(false, Ordering::Release);
        }
    }
}

/// The recogniser pack that the pages asked about (the live listening comes with one).
fn recogniser_pack(input: &Value) -> Option<&str> {
    input["pack"]
        .as_str()
        .filter(|pack| pack.starts_with("whisper-"))
}

/// A recogniser that the person asked to download brings the live listening with it. Only after the request was found
/// valid.
pub fn asked(app: &AppHandle, input: &Value) {
    if let Some(pack) = recogniser_pack(input) {
        let ears = app.state::<Ears>();
        lock(&ears.companions).asked(pack);
        ears.packs.ensure(LISTENING_PACK);
    }
}

/// A paused (or removed) recogniser download pauses the live listening's too, once no other download and not the wake
/// word wants it.
pub fn paused(app: &AppHandle, input: &Value) {
    if let Some(pack) = recogniser_pack(input) {
        let ears = app.state::<Ears>();
        let wanted = {
            let mut companions = lock(&ears.companions);
            companions.withdrawn(pack);
            companions.wanted()
        };
        if !wanted && app.state::<Shell>().settings()["voice"]["wakeWord"] != true {
            ears.packs.cancel(LISTENING_PACK);
        }
    }
}

/// At the start, and when the voice settings change: the recogniser is loaded, or downloaded once the wake word is on,
/// and kept; a fetch that nothing wants any more is stopped.
pub fn warm(app: &AppHandle) {
    let settings = app.state::<Shell>().settings();
    let voice = &settings["voice"];
    let ears = app.state::<Ears>();
    if voice["microphoneAllowed"] == false {
        ears.packs.cancel(LISTENING_PACK);
        return;
    }
    if !sherpa_library().is_file() {
        return;
    }
    // A recording in place of the microphone is a latency check: it measures listening, so the recogniser is got.
    let checked = std::env::var_os("BEEKEEPER_MIC_WAV").is_some();
    if ears.packs.folder(LISTENING_PACK).is_some() {
        ears.load();
        // The first reading of a long history takes a moment: done now, not at the first listening. So is the loading of
        // the model that shows the words as they come.
        let ready = app.clone();
        let spawned = thread::Builder::new()
            .name("listening-ready".into())
            .spawn(move || {
                ready.state::<Ears>().past_names(&ready);
                if ready.try_state::<Wake>().is_some() {
                    wake::load_for_preview(&ready);
                }
            });
        if let Err(error) = spawned {
            eprintln!("The first request may be slow: {error}");
        }
    } else if checked || voice["wakeWord"] == true || lock(&ears.companions).wanted() {
        ears.packs.ensure(LISTENING_PACK);
    } else {
        ears.packs.cancel(LISTENING_PACK);
    }
}

/// Whether the app can listen itself under these settings; where it can't, the page records and Whisper reads.
pub fn available(app: &AppHandle) -> bool {
    let settings = app.state::<Shell>().settings();
    let voice = &settings["voice"];
    voice["microphoneAllowed"] != false && voice["language"] != "hi" && app.state::<Ears>().ready()
}

/// Listens, and tells `heard` of it on its own thread, which must not be kept waiting.
pub fn start(app: &AppHandle, mode: Mode, heard: impl Fn(Heard) + Send + 'static) -> Session {
    spawn(app, mode, None, heard)
}

/// As `start`, hearing what the bar's page feeds it instead of the microphone: what it heard of a voice that cut an
/// answer, and what follows, so that nothing falls between the page's microphone and the app's.
pub fn start_fed(
    app: &AppHandle,
    mode: Mode,
    heard: impl Fn(Heard) + Send + 'static,
) -> (Session, Feed) {
    let (to, audio) = feed();
    (spawn(app, mode, Some(audio), heard), to)
}

fn spawn(
    app: &AppHandle,
    mode: Mode,
    fed: Option<Receiver<Audio>>,
    heard: impl Fn(Heard) + Send + 'static,
) -> Session {
    let control = Arc::new(AtomicU8::new(RUN));
    let session = Session(Arc::clone(&control));
    let app = app.clone();
    let heard: Arc<dyn Fn(Heard) + Send + Sync> = {
        let heard = Mutex::new(heard);
        Arc::new(move |told| (lock(&heard))(told))
    };
    let tell = Arc::clone(&heard);
    let spawned = thread::Builder::new()
        .name("listening".into())
        .spawn(move || {
            if let Err(why) = run(&app, mode, fed, &control, &*tell) {
                tell(Heard::Failed(why));
            }
        });
    if let Err(error) = spawned {
        eprintln!("There is no listening: {error}");
        heard(Heard::Failed("Listening could not start.".to_string()));
    }
    session
}

fn microphone_off(app: &AppHandle) -> bool {
    app.state::<Shell>().settings()["voice"]["microphoneAllowed"] == false
}

const MICROPHONE_OFF: &str = "The microphone is off in Settings > Guardian.";

fn run(
    app: &AppHandle,
    mode: Mode,
    fed: Option<Receiver<Audio>>,
    control: &AtomicU8,
    heard: &(dyn Fn(Heard) + Send + Sync),
) -> Result<(), String> {
    if microphone_off(app) {
        return Err(MICROPHONE_OFF.to_string());
    }
    let ears = app.state::<Ears>();
    // The microphone first: what is said while the recogniser still loads is kept.
    let (audio, rate, _guard) = match fed {
        Some(audio) => (audio, FEED_RATE, None),
        None => {
            let back = if mode == Mode::Command {
                ears.back()
            } else {
                BEFORE_MS
            };
            let (audio, rate, guard) = ears.tap(CHUNK_MS, back)?.split();
            (audio, rate, Some(guard))
        }
    };
    let Some(recogniser) = ears.loaded(control) else {
        if control.load(Ordering::Acquire) == CANCEL {
            return Ok(());
        }
        return Err("The speech model is not ready.".to_string());
    };
    let apps = app
        .state::<SystemPlatform>()
        .installed_apps()
        .unwrap_or_default();
    let stream = recogniser
        .stream(&hotwords_of(app, &apps))
        .map_err(|error| error.to_string())?;
    let mut listening = Listening::new(mode, stream);
    // The words as they are said, ahead of the recogniser's, which reads them in chunks of 1.3 s.
    if let Some(model) = app.try_state::<Wake>().and_then(|wake| wake.loaded())
        && let Ok(preview) = model.preview(rate)
    {
        listening = listening.previewed(preview);
    }
    let mut said = Recorded::default();
    // Groq hearing a search before its end is certain.
    let mut early: Option<Early> = None;
    // The sound before the last pause of a search that was sent to it, if it would hear it.
    let mut paused_at = None;
    let habits = habits_of(app);
    let judge = |words: &str| judge_now(mode, words, &habits, &apps);
    let mut heard_first = false;
    // For the latency log: the longest the next chunk of audio was waited for, and the longest one took to read.
    let mut came: Option<Instant> = None;
    let (mut longest_gap, mut longest_read) = (Duration::ZERO, Duration::ZERO);
    let mut looked = Instant::now();
    let mut levels = 0u32;
    loop {
        let events = match control.load(Ordering::Acquire) {
            CANCEL => return Ok(()),
            // What was said before the key was let go is still on its way.
            FINISH => {
                // All of it has been said: nothing is let go of as a lead any more.
                said.worded();
                let mut events = Vec::new();
                while !listening.is_over()
                    && let Ok(Audio::Chunk(chunk)) = audio.try_recv()
                {
                    said.push(&chunk, rate);
                    events.extend(listening.push(&chunk, rate, &judge));
                }
                events.extend(listening.finish(rate));
                events
            }
            _ => match audio.recv_timeout(Duration::from_millis(100)) {
                Ok(Audio::Chunk(chunk)) => {
                    if !std::mem::replace(&mut heard_first, true) {
                        latency::reached("listening");
                    }
                    let now = Instant::now();
                    if let Some(before) = came.replace(now) {
                        longest_gap = longest_gap.max(now - before);
                    }
                    said.push(&chunk, rate);
                    let events = listening.push(&chunk, rate, &judge);
                    longest_read = longest_read.max(now.elapsed());
                    events
                }
                Ok(Audio::Lost(why)) => return Err(format!("The microphone stopped: {why}")),
                Err(RecvTimeoutError::Timeout) => Vec::new(),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("The microphone stopped.".to_string());
                }
            },
        };
        if looked.elapsed() >= Duration::from_millis(500) {
            looked = Instant::now();
            if microphone_off(app) {
                return Err(MICROPHONE_OFF.to_string());
            }
        }
        // For the latency log: the audio that still waits to be read when the end comes, before any second reading;
        // nothing when this thread keeps up. A phrase of dictation goes on, so its audio cannot be counted.
        let behind = if listening.is_over() {
            format!(
                "-behind{}",
                audio.try_iter().count() as u64 * u64::from(CHUNK_MS)
            )
        } else {
            String::new()
        };
        // A search is heard by Groq as soon as he pauses, so that its answer is there by the end (the owner's 0.5 s).
        if mode == Mode::Command
            && listening.paused()
            && listening.pace() == Pace::Search
            && paused_at.replace(listening.sound_ms()) != Some(listening.sound_ms())
            && heard_again(listening.words(), &apps)
            && app
                .state::<Models>()
                .hears_in_cloud(&app.state::<Shell>().settings())
            && let Some(audio) = said.so_far(rate)
        {
            early = Some(Early::start(
                app,
                listening.words().to_string(),
                listening.sound_ms(),
                audio,
            ));
        }
        for event in events {
            if control.load(Ordering::Acquire) == CANCEL {
                return Ok(());
            }
            match event {
                Event::Level(level) => {
                    levels += 1;
                    if levels.is_multiple_of(2) {
                        heard(Heard::Level(level));
                    }
                }
                Event::Quiet => latency::reached("heard"),
                Event::Partial(words) => {
                    said.worded();
                    heard(Heard::Partial(words));
                }
                Event::Preview(words) => heard(Heard::Preview(words)),
                Event::Likely(words) => {
                    if mode == Mode::Command
                        && early
                            .as_ref()
                            .is_none_or(|early| early.sound != listening.sound_ms())
                        && heard_again(&words, &apps)
                        && app
                            .state::<Models>()
                            .hears_in_cloud(&app.state::<Shell>().settings())
                        && let Some(audio) = said.so_far(rate)
                    {
                        early = Some(Early::start(
                            app,
                            words.clone(),
                            listening.sound_ms(),
                            audio,
                        ));
                    }
                    heard(Heard::Likely(words));
                }
                Event::Final(words) => {
                    latency::reached("decoded");
                    let dictating = mode == Mode::Dictation;
                    let audio = said.take(rate);
                    let sound = listening.sound_ms();
                    let (text, lang) =
                        settle(app, dictating, &words, sound, audio, &apps, early.take());
                    // Reading it again takes a while: it may be unwanted by now.
                    if control.load(Ordering::Acquire) == CANCEL {
                        return Ok(());
                    }
                    if microphone_off(app) {
                        return Err(MICROPHONE_OFF.to_string());
                    }
                    // For the latency log: what was waited for, the lag, and what else held the end back.
                    let (rereads, held) = listening.delays();
                    let held = if held { "-soft" } else { "" };
                    latency::reached(&format!(
                        "ended-{:?}{behind}-reread{rereads}{held}-gap{}-read{}",
                        listening.pace(),
                        longest_gap.as_millis(),
                        longest_read.as_millis()
                    ));
                    latency::reached("recognized");
                    heard(Heard::Final { text, lang });
                }
                Event::Nothing => heard(Heard::Nothing),
            }
        }
        if listening.is_over() {
            return Ok(());
        }
    }
}

/// What the words so far are, for how long their end is waited for.
fn judge_now(mode: Mode, words: &str, habits: &Habits, apps: &[InstalledApp]) -> (Pace, bool) {
    judge(
        mode,
        words,
        Utc::now().timestamp_millis(),
        &Local,
        habits,
        apps,
    )
}

/// Groq hearing the words while their end is still waited for; its answer stands if nothing more was said.
struct Early {
    words: String,
    /// `Listening::sound_ms` when the recording was taken.
    sound: u32,
    answer: Receiver<Option<(String, String)>>,
}

impl Early {
    fn start(app: &AppHandle, words: String, sound: u32, audio: Vec<f32>) -> Self {
        let (sender, answer) = mpsc::channel();
        let app = app.clone();
        thread::spawn(move || {
            let settings = app.state::<Shell>().settings();
            let _ = sender.send(app.state::<Models>().hear(&settings, &audio));
        });
        Self {
            words,
            sound,
            answer,
        }
    }
}

/// Whether these words are worth a larger recogniser's ears (`cloud_speech::worth_hearing_again`).
fn heard_again(words: &str, apps: &[InstalledApp]) -> bool {
    let context = Context {
        now: Utc::now().timestamp_millis(),
        zone: &Local,
        heard: true,
        turns: &[],
    };
    cloud_speech::worth_hearing_again(words, &context, apps)
}

/// The words of a request: what was streamed, unless it is worth a better ear. Groq's Whisper hears it again where he has
/// a key for it (a search, a name, a question: not a fixed command, not dictation), as begun `early` where nothing was
/// said since, or the words are still the same, and not waited for long; else the Whisper on this PC reads again what
/// may not be English and is no command (a question, Hindi), when it has all of its audio.
fn settle(
    app: &AppHandle,
    dictating: bool,
    words: &str,
    sound: u32,
    audio: Option<Vec<f32>>,
    apps: &[InstalledApp],
    early: Option<Early>,
) -> (String, String) {
    let settings = app.state::<Shell>().settings();
    if !dictating
        && let Some(audio) = audio.as_deref()
        && heard_again(words, apps)
        && app.state::<Models>().hears_in_cloud(&settings)
    {
        let early = early
            .filter(|early| early.sound == sound || same_words(&early.words, words))
            .unwrap_or_else(|| Early::start(app, words.to_string(), sound, audio.to_vec()));
        match early.answer.recv_timeout(CLOUD_WAIT) {
            Ok(Some(again)) => {
                latency::reached("reread");
                return again;
            }
            // Reading it again on this PC would be slower still.
            Err(RecvTimeoutError::Timeout) => return (words.to_string(), "en".to_string()),
            // Groq failed: the Whisper on this PC reads it, as without Groq.
            Ok(None) | Err(RecvTimeoutError::Disconnected) => {}
        }
    }
    if reads_again(&settings, dictating)
        && !judge_now(Mode::Command, words, &Habits::default(), &[]).1
        && let Some(audio) = audio
        && let Some(again) = app.state::<Speech>().reread(&audio, &settings)
    {
        latency::reached("reread");
        return again;
    }
    (words.to_string(), "en".to_string())
}

/// What he habitually asks for, so that it ends without a wait for more; nothing in a private session or without a
/// saved history.
fn habits_of(app: &AppHandle) -> Habits {
    let Some(desk) = app.try_state::<Desk>() else {
        return Habits::default();
    };
    if !app.state::<Shell>().keeps_history() {
        return Habits::default();
    }
    let (rows, _) = lock(&desk.history).list(None, None);
    Habits::learn(&rows)
}

/// The names that the recogniser is biased to: those of past requests (none in a private session, or with no saved
/// history), then browsers, the apps of this PC and known sites.
fn hotwords_of(app: &AppHandle, apps: &[InstalledApp]) -> String {
    let past = app.state::<Ears>().past_names(app);
    let mut names: Vec<&str> = past.iter().map(String::as_str).collect();
    names.extend(["Brave", "Chrome", "Edge", "Firefox", "YouTube", "WhatsApp"]);
    names.extend(apps.iter().map(|app| app.name.as_str()));
    names.extend(site_names().map(|name| name as &str));
    hotwords(names)
}
