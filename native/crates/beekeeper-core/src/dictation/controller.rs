//! The life of one dictation, as DictationController of the Electron app: the shortcut opens the pill and its
//! microphone, the words are typed into the app that had the keyboard. Whatever goes wrong, the pill goes, the
//! microphone is let go, the wake word goes on and Esc is given back.
//!
//! The state is never locked while something that may wait for the user interface is called, and alarms are asked of
//! the ports and handed back with `expired`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use super::text::{
    is_sentence_punctuation, join_phrases, post_process, post_process_phrases, post_process_said,
    post_process_unfinished, unfinished_command, unhesitating,
};
use super::{AudioFacts, abort_message, analyze_audio, messages, transcribe_error_message};
use crate::listening::Voice;
use crate::speech::WHISPER_SAMPLE_RATE;

/// Longest recording of one dictation.
const MAX_SECONDS: u32 = 60;
/// The pill must be ready within this, and each phase done within its own time.
const START_MS: u64 = 20_000;
const LISTEN_MS: u64 = 75_000;
const TRANSCRIBE_MS: u64 = 90_000;
const TYPE_MS: u64 = 30_000;
/// The pill hands its recording over within this after a stop.
const STOP_MS: u64 = 6000;
/// How long another app may take to get the focus back.
const SETTLE_MS: u64 = 1000;
const SETTLE_POLL_MS: u64 = 40;
const DONE_MS: u64 = 1200;
const MESSAGE_MS: u64 = 2600;
const CANCEL_MS: u64 = 250;
/// A dictation into the same window within this time goes on with the sentence.
const CONTINUE_MS: u64 = 30_000;
/// A dictation that the app hears ends after this long with nothing said, as the pill's recording does.
const NO_SPEECH_MS: u64 = 10_000;
/// A phrase being read is waited for this much past the silence at most: Whisper takes a while to read it again.
const READ_MS: u64 = 5000;
/// What was said while a phrase was read is heard within this.
const CATCH_UP_MS: u64 = 800;
/// The app reads the last of it within this after a stop.
const HEARD_STOP_MS: u64 = 15_000;
/// How often the app tells the level of what it hears.
const LEVEL_MS: u32 = 40;

/// The window that the words go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub id: u64,
    pub pid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Hotkey,
    Tray,
    Voice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancel {
    /// The pill's button or a second press of the shortcut.
    User,
    /// Esc, the user's stop: what runs for them ends too.
    Escape,
    /// The microphone was switched off (GU-01): nothing more is heard or typed.
    MicOff,
}

/// How much of a text the typing wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    All,
    /// Stopped after this many characters.
    Stopped(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Watchdog,
    Stop,
    Hide,
    /// The silence after which a dictation that the app hears ends.
    Quiet,
}

/// Given to `Ports::alarm`, and back to `Dictation::expired` when its time has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alarm {
    pub timer: Timer,
    serial: u64,
}

/// What the controller needs of the app. `pill_*`, `pause_wake`, `mic_active` and `alarm` must not wait for the user
/// interface.
pub trait Ports {
    fn settings(&self) -> Value;
    /// The window that has the keyboard; none also where typing is not possible (`can_type`).
    fn foreground(&self) -> Option<Target>;
    fn can_type(&self) -> bool;
    /// Whether it is a window of Beekeeper (the bar, the pill): words never go there.
    fn is_own(&self, target: &Target, source: Source) -> bool;
    /// An elevated window that takes no input from here.
    fn blocks_input(&self, target: &Target) -> bool;
    /// Puts away Beekeeper's own focused window (the bar).
    fn release_own_focus(&self);
    fn sleep(&self, ms: u64);
    fn stop_assistant_listening(&self);
    fn pause_wake(&self, paused: bool);
    /// Whether the pill's page records now, which is what gives it the microphone: not while the app hears itself.
    fn mic_active(&self, active: bool);
    /// Shows the pill near `target` without the keyboard; false when its page does not come up.
    fn show_pill(&self, target: Option<&Target>) -> bool;
    /// The `theme`, `accent`, `appearanceSeq` and `hotkey` that the pill is started with.
    fn look(&self) -> Value;
    fn pill_start(&self, payload: Value);
    fn pill_stop(&self, submit: bool);
    fn pill_status(&self, status: Value);
    fn hide_pill(&self);
    /// Closes the pill's window, and with it the microphone.
    fn destroy_pill(&self);
    /// Loads the hidden pill's page anew: whatever it records ends with it, whatever the page itself does.
    fn renew_pill(&self);
    /// Whether the app hears a dictation itself, with its own microphone and recogniser; the pill then only shows it.
    fn hears_itself(&self) -> bool;
    /// Starts hearing for the dictation `session`; its words come back through `heard_*`, never before this returns.
    /// It is called with the dictation locked, so neither it nor `finish_listening` and `cancel_listening` waits for
    /// what calls them.
    fn listen(&self, session: u64, language: &str) -> Result<(), String>;
    /// Ends the hearing: what was said last still comes, then `heard_end`.
    fn finish_listening(&self);
    /// Gives the hearing up: nothing more of it is wanted.
    fn cancel_listening(&self);
    /// Takes Esc for the dictation (or gives it back).
    fn escape(&self, armed: bool);
    /// Stops what runs for the user and drops what waits for a yes.
    fn stop_running(&self);
    fn transcribe(&self, samples: &[f32], language: &str) -> Result<String, String>;
    /// Types (or pastes) `text` into `target`, going on only while `go_on` says so.
    fn type_text(
        &self,
        target: &Target,
        text: &str,
        paste: bool,
        go_on: &dyn Fn() -> bool,
    ) -> Typed;
    /// Puts `text` on the clipboard; false when that fails.
    fn copy(&self, text: &str) -> bool;
    fn alarm(&self, ms: u64, alarm: Alarm);
    /// Milliseconds that only go forward.
    fn now(&self) -> u64;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Starting,
    Listening,
    Transcribing,
    Typing,
    /// The result is on the pill, which is about to hide.
    Finishing,
}

struct Session {
    id: u64,
    source: Source,
    target: Option<Target>,
    ended: bool,
    stop_requested: bool,
    pill_shown: bool,
    mic_on: bool,
    wake_paused: bool,
    /// Given up on: nothing more of it is typed or pasted, however late the typing comes back.
    abandoned: Arc<AtomicBool>,
    watchdog: Option<u64>,
    stop_timer: Option<u64>,
    hide_timer: Option<u64>,
    quiet_timer: Option<u64>,
    /// The app hears it, and is not done with it.
    hearing: bool,
    /// When the listening began, and when something was last heard.
    started_at: u64,
    heard_at: Option<u64>,
    /// The silence of the settings that ends it.
    silence_ms: u64,
    /// Words were heard that no phrase has given yet: they are still being read.
    unread: bool,
    /// The silence does not end it before this.
    not_before: u64,
    /// Whether someone speaks, by the level of what the app hears.
    voice: Voice,
    /// What the app heard, as it was heard, and as it is written: the next phrase is formatted on from these.
    raw: String,
    written: String,
    /// Words at the end of a phrase that could begin a spoken command, which wait for the next one.
    held: String,
    /// The phrases typed, and those that could not be, which go to the clipboard.
    typed: String,
    rest: String,
    /// A phrase is being typed.
    typing: bool,
    /// The hearing is over, and its end is writing what was left.
    ending: bool,
}

impl Session {
    /// Formats `heard` on from what is written, all the phrases as one text however they were paused: what to type,
    /// whether it goes on from what is written, and whether it is only punctuation that nobody said. Unless it is the
    /// `last`, words at the end that could begin a spoken command are held back until what comes next says.
    fn phrase(&mut self, heard: &str, punctuation: bool, last: bool) -> (String, bool, bool) {
        let pending = join_phrases(&self.held, &unhesitating(heard));
        let words: Vec<&str> = pending.split(' ').filter(|w| !w.is_empty()).collect();
        let waits = if punctuation && !last {
            unfinished_command(&pending)
        } else {
            0
        };
        let now = words[..words.len() - waits].join(" ");
        self.held = words[words.len() - waits..].join(" ");
        if now.is_empty() && !last {
            return (String::new(), false, false);
        }
        let so_far = |text: &str| match last {
            true => post_process_phrases(text, punctuation),
            false => post_process_unfinished(text, punctuation),
        };
        let raw = format!("{} {now}", self.raw).trim().to_string();
        let all = so_far(&raw);
        if self.written.is_empty() {
            self.raw = raw;
            self.written.clone_from(&all);
            return (all, false, false);
        }
        match all.strip_prefix(self.written.as_str()) {
            Some(new) => {
                let new = new.to_string();
                // At the end, marks beyond all that was said are the recogniser's.
                let unsaid = last
                    && new.chars().all(is_sentence_punctuation)
                    && post_process_said(&raw, punctuation).len() <= self.written.len();
                self.raw = raw;
                self.written = all;
                (new, true, unsaid)
            }
            // What would change what is typed already (a spoken mark in place of one that was heard): the new words are
            // written on their own, and what comes after is written on from them.
            None => {
                let alone = so_far(&now);
                self.raw = now;
                self.written.clone_from(&alone);
                (alone, false, false)
            }
        }
    }
}

/// The last text typed, which the next may go on.
struct Last {
    window: Target,
    at: u64,
    ends_with_break: bool,
}

struct State {
    phase: Phase,
    session: Option<Session>,
    last: Option<Last>,
    /// Numbers the sessions and the alarms.
    serial: u64,
    /// The pill's page was given the microphone since it was loaded.
    recorded: bool,
}

impl State {
    fn next(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }

    /// The session `id` while it is not over.
    fn live(&mut self, id: u64) -> Option<&mut Session> {
        self.session.as_mut().filter(|s| s.id == id && !s.ended)
    }
}

pub struct Dictation<P: Ports> {
    ports: P,
    state: Mutex<State>,
}

/// The `DictationSubmitResult` of the pill's page.
fn answer(ok: bool, text: Option<&str>, message: Option<&str>) -> Value {
    let mut answer = json!({ "ok": ok });
    if let Some(text) = text {
        answer["text"] = text.into();
    }
    if let Some(message) = message {
        answer["message"] = message.into();
    }
    answer
}

fn cancelled() -> Value {
    answer(false, None, Some("Cancelled."))
}

impl<P: Ports> Dictation<P> {
    pub fn new(ports: P) -> Self {
        Self {
            ports,
            state: Mutex::new(State {
                phase: Phase::Idle,
                session: None,
                last: None,
                serial: 0,
                recorded: false,
            }),
        }
    }

    pub fn ports(&self) -> &P {
        &self.ports
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn phase(&self) -> Phase {
        self.lock().phase
    }

    /// The shortcut, the tray item or "start dictation": starts, or finishes what is being listened to.
    pub fn toggle(&self, source: Source) {
        let phase = self.phase();
        match phase {
            Phase::Idle | Phase::Finishing => self.begin(source),
            Phase::Listening => self.request_stop(None),
            Phase::Starting | Phase::Transcribing => self.cancel(Cancel::User),
            Phase::Typing => {}
        }
    }

    fn arm(&self, state: &mut State, id: u64, timer: Timer, ms: u64) {
        let serial = state.next();
        let Some(session) = state.session.as_mut().filter(|s| s.id == id) else {
            return;
        };
        let slot = match timer {
            Timer::Watchdog => &mut session.watchdog,
            Timer::Stop => &mut session.stop_timer,
            Timer::Hide => &mut session.hide_timer,
            Timer::Quiet => &mut session.quiet_timer,
        };
        *slot = Some(serial);
        self.ports.alarm(ms, Alarm { timer, serial });
    }

    /// Marks the session over and gives back what it held, but not Esc, which `give_back_escape` does once unlocked.
    fn end(&self, state: &mut State, id: u64) {
        let Some(session) = state.session.as_mut().filter(|s| s.id == id) else {
            return;
        };
        session.ended = true;
        session.watchdog = None;
        session.stop_timer = None;
        session.quiet_timer = None;
        if std::mem::take(&mut session.hearing) {
            self.ports.cancel_listening();
        }
        if std::mem::take(&mut session.mic_on) {
            self.ports.mic_active(false);
        }
        if std::mem::take(&mut session.wake_paused) {
            self.ports.pause_wake(false);
        }
        state.phase = Phase::Finishing;
    }

    fn give_back_escape(&self) {
        self.ports.escape(false);
    }

    /// Whether the session still goes on.
    fn goes_on(&self, id: u64) -> bool {
        self.lock().live(id).is_some()
    }

    fn begin(&self, source: Source) {
        let id = {
            let mut state = self.lock();
            if !matches!(state.phase, Phase::Idle | Phase::Finishing) {
                return;
            }
            if let Some(previous) = state.session.as_ref().map(|s| s.id) {
                self.end(&mut state, previous);
            }
            let id = state.next();
            state.session = Some(Session {
                id,
                source,
                target: None,
                ended: false,
                stop_requested: false,
                pill_shown: false,
                mic_on: false,
                wake_paused: false,
                abandoned: Arc::new(AtomicBool::new(false)),
                watchdog: None,
                stop_timer: None,
                hide_timer: None,
                quiet_timer: None,
                hearing: false,
                started_at: 0,
                heard_at: None,
                silence_ms: 0,
                unread: false,
                not_before: 0,
                voice: Voice::default(),
                raw: String::new(),
                written: String::new(),
                held: String::new(),
                typed: String::new(),
                rest: String::new(),
                typing: false,
                ending: false,
            });
            state.phase = Phase::Starting;
            self.arm(&mut state, id, Timer::Watchdog, START_MS);
            id
        };
        self.give_back_escape();

        let settings = self.ports.settings();
        if settings["dictation"]["enabled"] == false {
            return self.fail(id, messages::DISABLED);
        }
        if settings["voice"]["microphoneAllowed"] == false {
            return self.fail(id, messages::MIC_OFF);
        }
        let target = if self.ports.can_type() {
            let Some(target) = self.find_target(id, source) else {
                return self.fail(id, messages::NO_TARGET);
            };
            Some(target)
        } else {
            None
        };
        {
            let mut state = self.lock();
            let Some(session) = state.live(id) else {
                return;
            };
            session.target = target;
            session.wake_paused = true;
            self.ports.pause_wake(true);
        }
        self.ports.stop_assistant_listening();
        let shown = self.ports.show_pill(target.as_ref());
        {
            let mut state = self.lock();
            let Some(session) = state.live(id) else {
                return self.put_away_late_pill(&mut state);
            };
            session.pill_shown = shown;
        }
        if !shown {
            return self.fail(id, messages::UNRESPONSIVE);
        }
        let look = self.ports.look();
        let hears = self.ports.hears_itself();
        let silence_ms = (settings["dictation"]["silenceSeconds"]
            .as_f64()
            .unwrap_or(2.0)
            * 1000.0)
            .round() as u64;
        self.ports.escape(true);
        let failed = {
            let mut state = self.lock();
            let Some(session) = state.live(id) else {
                drop(state);
                return self.give_back_escape();
            };
            session.mic_on = !hears;
            session.hearing = hears;
            session.started_at = self.ports.now();
            session.silence_ms = silence_ms;
            if !hears {
                self.ports.mic_active(true);
            }
            state.phase = Phase::Listening;
            // A pill that only shows what the app hears takes no microphone.
            state.recorded |= !hears;
            self.arm(&mut state, id, Timer::Watchdog, LISTEN_MS);
            if hears {
                self.arm(&mut state, id, Timer::Quiet, NO_SPEECH_MS);
            }
            self.ports.pill_start(json!({
                "language": language(&settings),
                "micDeviceId": settings["voice"]["micDeviceId"],
                "silenceMs": silence_ms,
                "maxSeconds": MAX_SECONDS,
                "earcons": settings["voice"]["earcons"],
                "theme": look["theme"],
                "accent": look["accent"],
                "appearanceSeq": look["appearanceSeq"],
                "hotkey": look["hotkey"],
                "listens": hears,
            }));
            // Asked for while it is locked, so that no cancel can come between (`listen` does not call back).
            hears
                .then(|| self.ports.listen(id, language(&settings)).err())
                .flatten()
        };
        if let Some(error) = failed {
            self.fail(id, transcribe_error_message(&error));
        }
    }

    /// A first showing waits for the pill's page, so it can come up after its dictation was cancelled and hidden
    /// again. It is put away then, unless another dictation has it.
    fn put_away_late_pill(&self, state: &mut State) {
        if state.session.is_none() {
            self.put_away(state);
        }
    }

    /// Hides the pill. A page that had the microphone is loaded anew, so that nothing it records outlives its
    /// dictation (GU-01).
    fn put_away(&self, state: &mut State) {
        self.ports.hide_pill();
        if std::mem::take(&mut state.recorded) {
            self.ports.renew_pill();
        }
    }

    /// The window with the keyboard, once Beekeeper's own have stepped aside.
    fn find_target(&self, id: u64, source: Source) -> Option<Target> {
        let usable = |target: Option<Target>| target.filter(|t| !self.ports.is_own(t, source));
        if let Some(target) = usable(self.ports.foreground()) {
            return Some(target);
        }
        self.ports.release_own_focus();
        for _ in 0..SETTLE_MS / SETTLE_POLL_MS {
            self.ports.sleep(SETTLE_POLL_MS);
            if !self.goes_on(id) {
                return None;
            }
            if let Some(target) = usable(self.ports.foreground()) {
                return Some(target);
            }
        }
        None
    }

    /// Ends the listening: of the session `only`, or of the one that listens.
    fn request_stop(&self, only: Option<u64>) {
        let mut state = self.lock();
        if state.phase != Phase::Listening {
            return;
        }
        let Some(session) = state
            .session
            .as_mut()
            .filter(|s| !s.ended && !s.stop_requested && only.is_none_or(|id| s.id == id))
        else {
            return;
        };
        session.stop_requested = true;
        let id = session.id;
        let wait = if session.hearing {
            session.quiet_timer = None;
            self.ports.finish_listening();
            self.ports.pill_status(json!({ "phase": "transcribing" }));
            HEARD_STOP_MS
        } else {
            self.ports.pill_stop(true);
            STOP_MS
        };
        // The pill normally answers within a few hundred milliseconds; the app's recogniser may read the last of it
        // again first.
        self.arm(&mut state, id, Timer::Stop, wait);
    }

    /// The pill's microphone button, where the app hears the dictation itself.
    pub fn finish(&self) {
        self.request_stop(None);
    }

    /// How loud the app hears it, for the pill's waveform and for the silence that ends it.
    pub fn heard_level(&self, id: u64, level: f32) {
        let mut state = self.lock();
        let now = self.ports.now();
        let Some(session) = state.live(id).filter(|s| s.hearing && !s.stop_requested) else {
            return;
        };
        session.voice.push(level, LEVEL_MS);
        // Words come a chunk of the recogniser late: speech that goes on after them is heard by its level.
        if session.voice.speaking() && session.heard_at.is_some() {
            session.heard_at = Some(now);
        }
        self.ports
            .pill_status(json!({ "phase": "listening", "level": level }));
    }

    /// The words of the phrase being said, so far.
    pub fn heard_partial(&self, id: u64, text: &str) {
        let mut state = self.lock();
        if !text.trim().is_empty() {
            self.note_speech(&mut state, id);
            if let Some(session) = state.live(id) {
                session.unread = true;
            }
        }
        if state
            .live(id)
            .is_some_and(|s| s.hearing && !s.stop_requested)
        {
            self.ports
                .pill_status(json!({ "phase": "listening", "text": text }));
        }
    }

    /// The words of the phrase as the preview heard them, ahead of the recogniser: the pill shows them, and nothing else
    /// comes of them.
    pub fn heard_ahead(&self, id: u64, text: &str) {
        let mut state = self.lock();
        if state
            .live(id)
            .is_some_and(|s| s.hearing && !s.stop_requested)
        {
            self.ports
                .pill_status(json!({ "phase": "listening", "text": text }));
        }
    }

    /// Something was said: the first time, the silence that ends the listening is counted from here on.
    fn note_speech(&self, state: &mut State, id: u64) {
        let now = self.ports.now();
        let Some(session) = state.live(id).filter(|s| s.hearing) else {
            return;
        };
        let first = session.heard_at.replace(now).is_none();
        let silence_ms = session.silence_ms;
        if first && !session.stop_requested {
            self.arm(state, id, Timer::Quiet, silence_ms);
        }
    }

    /// A phrase has landed. Its words were said before it was read, which takes a while, and what was said meanwhile is
    /// heard in a moment: the silence is not counted from now, but does not end it at once either.
    fn note_phrase(&self, state: &mut State, id: u64) {
        let now = self.ports.now();
        let Some(session) = state.live(id).filter(|s| s.hearing) else {
            return;
        };
        if !std::mem::take(&mut session.unread) {
            return self.note_speech(state, id);
        }
        session.not_before = now + CATCH_UP_MS;
        if !session.stop_requested {
            let due = quiet_due(session);
            self.arm(state, id, Timer::Quiet, due.saturating_sub(now));
        }
    }

    /// A phrase that the app heard: typed at once, while it goes on hearing.
    pub fn heard_phrase(&self, id: u64, heard: &str) {
        {
            let mut state = self.lock();
            self.note_phrase(&mut state, id);
            if !state.live(id).is_some_and(|s| s.hearing) {
                return;
            }
        }
        let settings = self.ports.settings();
        // Switched off while it was heard: nothing of it is written (GU-01).
        if settings["voice"]["microphoneAllowed"] == false {
            return self.cancel(Cancel::MicOff);
        }
        let punctuation = settings["dictation"]["spokenPunctuation"] != false;
        // A filler or a noise on its own.
        if post_process(heard, punctuation, None).is_empty() {
            return;
        }
        if self.write_phrase(id, heard, &settings, false) {
            self.request_stop(Some(id));
        }
    }

    /// Types what `heard` adds to the text; `last` writes what was held back too. Whether not all of it could be typed.
    fn write_phrase(&self, id: u64, heard: &str, settings: &Value, last: bool) -> bool {
        let punctuation = settings["dictation"]["spokenPunctuation"] != false;
        let (text, continued, unsaid) = {
            let mut state = self.lock();
            let Some(session) = state.live(id) else {
                return false;
            };
            let (text, continued, unsaid) = session.phrase(heard, punctuation, last);
            if text.is_empty() {
                return false;
            }
            // Once something could not be typed, or where nothing can be, the words are kept for the clipboard.
            if session.target.is_none() || !session.rest.is_empty() {
                append(&mut session.rest, &text, continued);
                return false;
            }
            session.typing = true;
            (text, continued, unsaid)
        };
        let rest = self.inject(id, &text, settings, continued);
        let mut state = self.lock();
        let Some(session) = state.live(id) else {
            return false;
        };
        session.typing = false;
        match rest {
            None => {
                append(&mut session.typed, &text, continued);
                false
            }
            Some(rest) => {
                // A closing mark that nobody said is not worth the clipboard once the words were typed.
                if !unsaid || session.typed.is_empty() {
                    session.rest.push_str(rest.trim_start_matches(' '));
                }
                true
            }
        }
    }

    /// The app heard the last of it, or could not go on.
    pub fn heard_end(&self, id: u64, result: Result<(), String>) {
        {
            // One ending writes what is left, however many tell of it (the wait after a stop, the listening itself).
            let mut state = self.lock();
            let Some(session) = state.live(id).filter(|s| s.hearing && !s.ending) else {
                return;
            };
            session.ending = true;
        }
        // Words that waited for a command that did not come, and the punctuation that waited for what came next.
        let settings = self.ports.settings();
        if settings["voice"]["microphoneAllowed"] != false {
            self.write_phrase(id, "", &settings, true);
        }
        let (typed, rest) = {
            let mut state = self.lock();
            let Some(session) = state.live(id).filter(|s| s.hearing) else {
                return;
            };
            session.hearing = false;
            (
                std::mem::take(&mut session.typed),
                std::mem::take(&mut session.rest),
            )
        };
        if let Err(error) = result {
            // Told even after words were typed: what was said after them is lost. What could not be typed is kept.
            let message = if rest.is_empty()
                || self.ports.settings()["voice"]["microphoneAllowed"] == false
            {
                transcribe_error_message(&error)
            } else if self.ports.copy(&rest) {
                messages::CUT_COPIED
            } else {
                messages::LOST
            };
            return self.fail(id, message);
        }
        if !rest.is_empty() {
            self.copy_rest(id, &rest, &rest);
        } else if typed.is_empty() {
            self.fail(id, messages::NOTHING_HEARD);
        } else {
            self.finish_with(id, json!({ "phase": "done", "text": typed }), DONE_MS);
        }
    }

    /// What the pill recorded (`dictation:submit`): heard, cleaned up and typed.
    pub fn submit(&self, samples: &[f32]) -> Value {
        let inactive = answer(false, None, Some("Dictation is not active."));
        let id = {
            let mut state = self.lock();
            if state.phase != Phase::Listening {
                return inactive;
            }
            let Some(session) = state.session.as_mut().filter(|s| !s.ended && !s.hearing) else {
                return inactive;
            };
            session.stop_timer = None;
            let id = session.id;
            if std::mem::take(&mut session.mic_on) {
                self.ports.mic_active(false);
            }
            state.phase = Phase::Transcribing;
            self.arm(&mut state, id, Timer::Watchdog, TRANSCRIBE_MS);
            self.ports.pill_status(json!({ "phase": "transcribing" }));
            id
        };
        let settings = self.ports.settings();
        let facts: AudioFacts = analyze_audio(samples, WHISPER_SAMPLE_RATE);
        let heard = self.ports.transcribe(samples, language(&settings));
        if !self.goes_on(id) {
            return cancelled();
        }
        let heard = match heard {
            Ok(heard) => heard,
            Err(error) => {
                let message = transcribe_error_message(&error);
                self.fail(id, message);
                return answer(false, None, Some(message));
            }
        };
        // Switched off while it was transcribed: nothing of it is written (GU-01).
        if self.ports.settings()["voice"]["microphoneAllowed"] == false {
            self.cancel(Cancel::MicOff);
            return cancelled();
        }
        let punctuation = settings["dictation"]["spokenPunctuation"] != false;
        let text = post_process(&heard, punctuation, Some(facts));
        if text.is_empty() {
            self.fail(id, messages::NOTHING_HEARD);
            return answer(false, None, Some(messages::NOTHING_HEARD));
        }
        self.deliver(id, &text, &settings)
    }

    fn deliver(&self, id: u64, text: &str, settings: &Value) -> Value {
        {
            let mut state = self.lock();
            if state.live(id).is_none() {
                return cancelled();
            }
            state.phase = Phase::Typing;
            self.arm(&mut state, id, Timer::Watchdog, TYPE_MS);
            self.ports
                .pill_status(json!({ "phase": "typing", "text": text }));
        }
        let rest = self.inject(id, text, settings, false);
        if !self.goes_on(id) {
            return cancelled();
        }
        let Some(rest) = rest else {
            self.finish_with(id, json!({ "phase": "done", "text": text }), DONE_MS);
            return answer(true, Some(text), None);
        };
        self.copy_rest(id, &rest, text)
    }

    /// Puts what could not be typed on the clipboard and ends the session, saying so; `text` is what the pill shows.
    fn copy_rest(&self, id: u64, rest: &str, text: &str) -> Value {
        // Switched off while it was typed: what was not typed goes to no clipboard either (GU-01).
        if self.ports.settings()["voice"]["microphoneAllowed"] == false {
            self.cancel(Cancel::MicOff);
            return cancelled();
        }
        let copied = self.ports.copy(rest);
        if !copied {
            // Neither typed nor copied: the text is lost, and the pill must not claim otherwise.
            self.finish_with(
                id,
                json!({ "phase": "error", "message": messages::LOST }),
                MESSAGE_MS,
            );
            return answer(false, None, Some(messages::LOST));
        }
        self.finish_with(
            id,
            json!({ "phase": "done", "text": text, "message": messages::COPIED }),
            MESSAGE_MS,
        );
        answer(true, Some(text), Some(messages::COPIED))
    }

    /// Types into the window that had the keyboard, never anywhere else; what did not get there. `continued` text goes
    /// on where this dictation left off, spacing and all.
    fn inject(&self, id: u64, text: &str, settings: &Value, continued: bool) -> Option<String> {
        let (target, abandoned, payload, source) = {
            let mut state = self.lock();
            let last = state
                .last
                .as_ref()
                .map(|l| (l.window, l.at, l.ends_with_break));
            let session = state.live(id)?;
            let Some(target) = session.target else {
                return Some(text.to_string());
            };
            let goes_on = last.is_some_and(|(window, at, ends_with_break)| {
                window == target
                    && !ends_with_break
                    && self.ports.now().saturating_sub(at) <= CONTINUE_MS
            }) && text
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || "\"'([".contains(c));
            let payload = if goes_on && !continued {
                format!(" {text}")
            } else {
                text.to_string()
            };
            (
                target,
                Arc::clone(&session.abandoned),
                payload,
                session.source,
            )
        };
        // A window's handle can be given to another program's window: the program must be the same too.
        let front = || self.ports.foreground() == Some(target);
        if !front() || self.ports.is_own(&target, source) || self.ports.blocks_input(&target) {
            return Some(text.to_string());
        }
        // Not into another window, nothing once the microphone is off, nothing of one that was given up on.
        let go_on = || {
            !abandoned.load(Ordering::SeqCst)
                && self.ports.settings()["voice"]["microphoneAllowed"] != false
                && front()
        };
        let paste = settings["dictation"]["method"] == "paste";
        match self.ports.type_text(&target, &payload, paste, &go_on) {
            Typed::All => {
                self.lock().last = Some(Last {
                    window: target,
                    at: self.ports.now(),
                    ends_with_break: payload.ends_with(char::is_whitespace),
                });
                None
            }
            Typed::Stopped(0) => Some(text.to_string()),
            Typed::Stopped(typed) => Some(payload.chars().skip(typed).collect()),
        }
    }

    /// Ends the session with `status` on the pill for `ms`.
    fn finish_with(&self, id: u64, status: Value, ms: u64) {
        {
            let mut state = self.lock();
            if state.live(id).is_none() {
                return;
            }
            self.end(&mut state, id);
            self.ports.pill_status(status);
            self.arm(&mut state, id, Timer::Hide, ms);
        }
        self.give_back_escape();
    }

    /// Shows `message` on the pill and ends the session.
    fn fail(&self, id: u64, message: &str) {
        let (shown, target) = {
            let mut state = self.lock();
            let Some(session) = state.live(id) else {
                return;
            };
            let shown = (session.pill_shown, session.target);
            self.end(&mut state, id);
            shown
        };
        self.give_back_escape();
        if !shown && !self.ports.show_pill(target.as_ref()) {
            self.ports.destroy_pill();
            let mut state = self.lock();
            if state.session.as_ref().is_some_and(|s| s.id == id) {
                state.session = None;
                state.phase = Phase::Idle;
            }
            return;
        }
        let mut state = self.lock();
        let Some(session) = state.session.as_mut().filter(|s| s.id == id) else {
            return self.put_away_late_pill(&mut state);
        };
        session.pill_shown = true;
        self.ports.pill_stop(false);
        self.ports
            .pill_status(json!({ "phase": "error", "message": message }));
        self.arm(&mut state, id, Timer::Hide, MESSAGE_MS);
    }

    /// The pill gave up before it had audio (`dictation:abort`).
    pub fn abort(&self, reason: &str) {
        let Some(message) = abort_message(reason) else {
            return;
        };
        let id = {
            let state = self.lock();
            if !matches!(state.phase, Phase::Starting | Phase::Listening) {
                return;
            }
            state.session.as_ref().map(|s| s.id)
        };
        if let Some(id) = id {
            self.fail(id, message);
        }
    }

    pub fn cancel(&self, why: Cancel) {
        if why == Cancel::Escape {
            self.ports.stop_running();
        }
        {
            let mut state = self.lock();
            if matches!(state.phase, Phase::Idle | Phase::Finishing)
                // While it types only a stop ends it (Esc, or the microphone switched off), before its next keys: the
                // pill has no button then, and the shortcut changes nothing.
                || (state.phase == Phase::Typing && why == Cancel::User)
            {
                return;
            }
            let Some(session) = state.session.as_mut().filter(|s| !s.ended) else {
                return;
            };
            session.abandoned.store(true, Ordering::SeqCst);
            let id = session.id;
            self.end(&mut state, id);
            self.ports.pill_stop(false);
            self.ports.pill_status(json!({ "phase": "cancelled" }));
            self.arm(&mut state, id, Timer::Hide, CANCEL_MS);
        }
        self.give_back_escape();
    }

    /// An alarm that was asked for has come; one that was replaced or cancelled since does nothing.
    pub fn expired(&self, alarm: Alarm) {
        let mut state = self.lock();
        let listening = state.phase == Phase::Listening;
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let slot = match alarm.timer {
            Timer::Watchdog => &mut session.watchdog,
            Timer::Stop => &mut session.stop_timer,
            Timer::Hide => &mut session.hide_timer,
            Timer::Quiet => &mut session.quiet_timer,
        };
        if *slot != Some(alarm.serial) {
            return;
        }
        *slot = None;
        let id = session.id;
        match alarm.timer {
            Timer::Hide => {
                state.session = None;
                state.phase = Phase::Idle;
                self.put_away(&mut state);
            }
            Timer::Stop => {
                if !listening {
                    return;
                }
                if session.hearing {
                    // The last phrase is still being typed, which the app is not stuck for: Esc can still stop it.
                    if session.typing {
                        return self.arm(&mut state, id, Timer::Stop, HEARD_STOP_MS);
                    }
                    // The app never said that it was done: what it typed stands.
                    self.ports.cancel_listening();
                    drop(state);
                    self.heard_end(id, Ok(()));
                } else {
                    drop(state);
                    self.fail(id, messages::UNRESPONSIVE);
                }
            }
            Timer::Quiet => {
                if !listening || session.stop_requested {
                    return;
                }
                let due = quiet_due(session);
                let now = self.ports.now();
                if now < due {
                    return self.arm(&mut state, id, Timer::Quiet, due - now);
                }
                drop(state);
                self.request_stop(Some(id));
            }
            Timer::Watchdog => {
                // Stuck: nothing more of it is typed, and closing the window is the sure way to release the microphone.
                session.abandoned.store(true, Ordering::SeqCst);
                self.end(&mut state, id);
                state.session = None;
                state.phase = Phase::Idle;
                state.recorded = false;
                drop(state);
                self.give_back_escape();
                self.ports.destroy_pill();
            }
        }
    }
}

/// When the silence ends what the app hears.
fn quiet_due(session: &Session) -> u64 {
    let due = match session.heard_at {
        // A phrase still being read ends nothing until it lands, or plainly never will.
        Some(at) if session.unread => at + session.silence_ms + READ_MS,
        Some(at) => (at + session.silence_ms).max(session.not_before),
        None => session.started_at + NO_SPEECH_MS,
    };
    due.min(session.started_at + u64::from(MAX_SECONDS) * 1000)
}

/// Adds what comes next of a dictation to what is there: as it is when it goes on from it, else as a phrase of its own.
fn append(all: &mut String, text: &str, continued: bool) {
    if !continued
        && !all.is_empty()
        && !all.ends_with(char::is_whitespace)
        && !text.starts_with([',', '.', ';', ':', '!', '?', '।'])
    {
        all.push(' ');
    }
    all.push_str(text);
}

/// The language that Whisper is asked for: "inherit" follows the voice's.
fn language(settings: &Value) -> &str {
    match settings["dictation"]["language"].as_str() {
        Some("inherit") | None => settings["voice"]["language"].as_str().unwrap_or("auto"),
        Some(language) => language,
    }
}
