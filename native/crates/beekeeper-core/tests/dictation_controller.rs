//! The life of one dictation, with the app played by a script.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use beekeeper_core::actions::Stops;
use beekeeper_core::dictation::controller::{
    Alarm, Cancel, Dictation, Phase, Ports, Source, Target, Timer, Typed,
};
use beekeeper_core::dictation::text::{
    join_phrases, post_process, post_process_phrases, unhesitating,
};
use beekeeper_core::dictation::{listening_reads, messages, privileged, reads_again};
use serde_json::{Value, json};

const EDITOR: Target = Target { id: 7, pid: 70 };
const CHAT: Target = Target { id: 8, pid: 80 };
const BAR: Target = Target { id: 1, pid: 10 };

#[derive(Default)]
struct App {
    log: RefCell<Vec<String>>,
    alarms: RefCell<Vec<(u64, Alarm)>>,
    settings: RefCell<Value>,
    front: Cell<Option<Target>>,
    heard: RefCell<String>,
    typed: Cell<Option<Typed>>,
    elevated: Cell<bool>,
    /// The `/proc/<pid>/status` of the window's program, as X11 reads it.
    program_status: RefCell<Option<&'static str>>,
    no_clipboard: Cell<bool>,
    no_pill: Cell<bool>,
    /// While the pill first comes up: cancelled, and its hide already due.
    cancel_while_showing: Cell<bool>,
    /// While the pill first comes up: cancelled, then asked for again.
    again_while_showing: Cell<bool>,
    now: Cell<u64>,
    /// Pressed while the words are transcribed.
    esc_during_transcribe: Cell<bool>,
    /// What runs for the user, which Esc stops.
    stops: Stops,
    /// After this many characters the window closes and another program is given its handle.
    recycled_after: Cell<Option<usize>>,
    /// After this many characters the microphone is switched off in the settings.
    mic_off_after: Cell<Option<usize>>,
    /// After this many characters Esc is pressed.
    esc_after: Cell<Option<usize>>,
    /// The app hears the dictation itself.
    hears: Cell<bool>,
    /// Why it cannot hear.
    deaf: RefCell<Option<&'static str>>,
    /// The session that the app was asked to hear.
    listening: Cell<u64>,
    /// While a phrase is typed: cancelled, then asked for again.
    restart_while_typing: Cell<bool>,
    /// While a phrase is typed: stopped, the wait for the end of it runs out, and Esc is pressed.
    stop_then_esc_while_typing: Cell<bool>,
    /// While a phrase is typed: the hearing ends once more, and Esc is pressed.
    end_again_while_typing: Cell<bool>,
    me: RefCell<Weak<Dictation<App>>>,
}

impl App {
    fn note(&self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }
    fn took(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut())
    }
    fn has(&self, what: &str) -> bool {
        self.log.borrow().iter().any(|line| line.starts_with(what))
    }
}

impl Ports for App {
    fn settings(&self) -> Value {
        self.settings.borrow().clone()
    }
    fn foreground(&self) -> Option<Target> {
        self.front.get()
    }
    fn can_type(&self) -> bool {
        true
    }
    fn is_own(&self, target: &Target, _: Source) -> bool {
        *target == BAR
    }
    fn blocks_input(&self, _: &Target) -> bool {
        let ours = "Uid:\t1000\t1000\t1000\t1000\n";
        self.elevated.get()
            || self
                .program_status
                .borrow()
                .is_some_and(|status| privileged(ours, status, b"/usr/bin/xterm\0"))
    }
    fn release_own_focus(&self) {
        self.note("release focus");
    }
    fn sleep(&self, ms: u64) {
        self.now.set(self.now.get() + ms);
    }
    fn stop_assistant_listening(&self) {
        self.note("stop the bar listening");
    }
    fn pause_wake(&self, paused: bool) {
        self.note(format!("wake paused {paused}"));
    }
    fn mic_active(&self, active: bool) {
        self.note(format!("mic {active}"));
    }
    fn show_pill(&self, _: Option<&Target>) -> bool {
        // The window shows at the end, after its page came up: what happens meanwhile comes first.
        let me = self.me.borrow().upgrade();
        if let Some(me) = me {
            if self.cancel_while_showing.replace(false) {
                me.cancel(Cancel::User);
                me.expired(last(&me, Timer::Hide).1);
            }
            if self.again_while_showing.replace(false) {
                me.cancel(Cancel::User);
                me.toggle(Source::Hotkey);
            }
        }
        self.note("show pill");
        !self.no_pill.get()
    }
    fn look(&self) -> Value {
        json!({ "theme": "dark", "accent": "#f00", "appearanceSeq": 2, "hotkey": "Ctrl+Alt+D" })
    }
    fn pill_start(&self, payload: Value) {
        self.note(format!("start {payload}"));
    }
    fn pill_stop(&self, submit: bool) {
        self.note(format!("stop {submit}"));
    }
    fn pill_status(&self, status: Value) {
        let phase = status["phase"].as_str().unwrap_or_default().to_string();
        let said = status["message"].as_str().or(status["text"].as_str());
        self.note(format!("status {phase} {}", said.unwrap_or_default()));
    }
    fn hide_pill(&self) {
        self.note("hide pill");
    }
    fn destroy_pill(&self) {
        self.note("destroy pill");
    }
    fn renew_pill(&self) {
        self.note("renew pill");
    }
    fn hears_itself(&self) -> bool {
        self.hears.get()
    }
    fn listen(&self, session: u64, language: &str) -> Result<(), String> {
        self.listening.set(session);
        self.note(format!("listen {language}"));
        match *self.deaf.borrow() {
            Some(why) => Err(why.to_string()),
            None => Ok(()),
        }
    }
    fn finish_listening(&self) {
        self.note("finish listening");
    }
    fn cancel_listening(&self) {
        self.note("cancel listening");
    }
    fn escape(&self, armed: bool) {
        self.note(format!("esc {armed}"));
    }
    fn stop_running(&self) {
        self.stops.stop();
    }
    fn transcribe(&self, _: &[f32], language: &str) -> Result<String, String> {
        self.note(format!("transcribe {language}"));
        if self.esc_during_transcribe.get()
            && let Some(me) = self.me.borrow().upgrade()
        {
            me.cancel(Cancel::User);
        }
        Ok(self.heard.borrow().clone())
    }
    fn type_text(
        &self,
        target: &Target,
        text: &str,
        paste: bool,
        go_on: &dyn Fn() -> bool,
    ) -> Typed {
        if !go_on() {
            return Typed::Stopped(0);
        }
        let how = if paste { "paste" } else { "type" };
        self.note(format!("{how} {} {text:?}", target.id));
        if self.restart_while_typing.replace(false)
            && let Some(me) = self.me.borrow().upgrade()
        {
            me.cancel(Cancel::User);
            me.toggle(Source::Hotkey);
            return Typed::Stopped(0);
        }
        if self.stop_then_esc_while_typing.replace(false)
            && let Some(me) = self.me.borrow().upgrade()
        {
            me.finish();
            let (_, stop) = last(&me, Timer::Stop);
            me.expired(stop);
            me.cancel(Cancel::Escape);
            if !go_on() {
                return Typed::Stopped(0);
            }
        }
        if self.end_again_while_typing.replace(false)
            && let Some(me) = self.me.borrow().upgrade()
        {
            me.heard_end(self.listening.get(), Ok(()));
            me.cancel(Cancel::Escape);
            if !go_on() {
                return Typed::Stopped(0);
            }
        }
        if let Some(after) = self.recycled_after.get() {
            self.front.set(Some(Target {
                pid: target.pid + 1,
                ..*target
            }));
            if !go_on() {
                return Typed::Stopped(after);
            }
        }
        if let Some(after) = self.mic_off_after.get() {
            self.settings.borrow_mut()["voice"]["microphoneAllowed"] = json!(false);
            if !go_on() {
                return Typed::Stopped(after);
            }
        }
        if let Some(after) = self.esc_after.get()
            && let Some(me) = self.me.borrow().upgrade()
        {
            me.cancel(Cancel::Escape);
            if !go_on() {
                return Typed::Stopped(after);
            }
        }
        self.typed.get().unwrap_or(Typed::All)
    }
    fn copy(&self, text: &str) -> bool {
        self.note(format!("copy {text:?}"));
        !self.no_clipboard.get()
    }
    fn alarm(&self, ms: u64, alarm: Alarm) {
        self.alarms.borrow_mut().push((ms, alarm));
    }
    fn now(&self) -> u64 {
        self.now.get()
    }
}

fn app() -> Rc<Dictation<App>> {
    let app = App {
        settings: RefCell::new(json!({
            "dictation": { "enabled": true, "language": "inherit", "method": "type",
                "silenceSeconds": 2, "spokenPunctuation": true },
            "voice": { "microphoneAllowed": true, "language": "auto", "micDeviceId": "default",
                "earcons": true },
        })),
        ..App::default()
    };
    app.front.set(Some(EDITOR));
    *app.heard.borrow_mut() = "hello full stop".to_string();
    let dictation = Rc::new(Dictation::new(app));
    *dictation.ports().me.borrow_mut() = Rc::downgrade(&dictation);
    dictation
}

/// A second of speech.
fn speech() -> Vec<f32> {
    (0..16_000)
        .map(|n| if n % 2 == 0 { 0.1 } else { -0.1 })
        .collect()
}

/// The last alarm asked for of this timer.
fn last(dictation: &Dictation<App>, timer: Timer) -> (u64, Alarm) {
    *dictation
        .ports()
        .alarms
        .borrow()
        .iter()
        .rfind(|(_, alarm)| alarm.timer == timer)
        .expect("an alarm")
}

/// The shortcut, then the shortcut again, then what the pill recorded.
fn dictate(dictation: &Dictation<App>) -> Value {
    dictation.toggle(Source::Hotkey);
    assert_eq!(dictation.phase(), Phase::Listening);
    dictation.toggle(Source::Hotkey);
    dictation.submit(&speech())
}

#[test]
fn types_what_was_said_into_the_window_that_had_the_keyboard() {
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    let log = dictation.ports().took();
    assert_eq!(
        &log[..5],
        [
            "esc false",
            "wake paused true",
            "stop the bar listening",
            "show pill",
            "esc true"
        ]
    );
    assert_eq!(log[5], "mic true");
    assert!(log[6].starts_with("start "), "{log:?}");
    let start: Value = serde_json::from_str(&log[6][6..]).expect("JSON");
    assert_eq!(start["silenceMs"], 2000);
    assert_eq!(start["language"], "auto");
    assert_eq!(start["maxSeconds"], 60);

    dictation.toggle(Source::Hotkey);
    assert_eq!(dictation.ports().took(), ["stop true"]);
    assert_eq!(
        dictation.submit(&speech()),
        json!({ "ok": true, "text": "Hello." })
    );
    let log = dictation.ports().took();
    for line in [
        "transcribe auto",
        "type 7 \"Hello.\"",
        "status done Hello.",
        "mic false",
        "wake paused false",
        "esc false",
    ] {
        assert!(log.iter().any(|l| l == line), "{line} in {log:?}");
    }
    let (ms, hide) = last(&dictation, Timer::Hide);
    assert_eq!(ms, 1200);
    dictation.expired(hide);
    assert_eq!(dictation.phase(), Phase::Idle);
    // Loaded anew: whatever the page still records ends with it.
    assert_eq!(dictation.ports().took(), ["hide pill", "renew pill"]);
}

#[test]
fn a_page_that_had_the_microphone_is_loaded_anew_once_hidden() {
    // Cancelled while it listened: the page is not trusted to have stopped.
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    dictation.cancel(Cancel::User);
    dictation.ports().took();
    dictation.expired(last(&dictation, Timer::Hide).1);
    assert_eq!(dictation.ports().took(), ["hide pill", "renew pill"]);

    // One that never listened keeps its page.
    let dictation = app();
    dictation.ports().settings.borrow_mut()["dictation"]["enabled"] = json!(false);
    dictation.toggle(Source::Hotkey);
    dictation.ports().took();
    dictation.expired(last(&dictation, Timer::Hide).1);
    assert_eq!(dictation.ports().took(), ["hide pill"]);
}

#[test]
fn goes_on_with_the_sentence_in_the_same_window() {
    let dictation = app();
    assert_eq!(dictate(&dictation)["ok"], true);
    dictation.ports().took();
    assert_eq!(dictate(&dictation)["ok"], true);
    assert!(dictation.ports().has("type 7 \" Hello.\""));

    dictation.ports().took();
    dictation.ports().front.set(Some(CHAT));
    assert_eq!(dictate(&dictation)["ok"], true);
    assert!(dictation.ports().has("type 8 \"Hello.\""));

    // Much later, a new sentence begins.
    dictation.ports().took();
    dictation
        .ports()
        .now
        .set(dictation.ports().now.get() + 30_001);
    assert_eq!(dictate(&dictation)["ok"], true);
    assert!(dictation.ports().has("type 8 \"Hello.\""));
}

#[test]
fn copies_what_it_may_not_type() {
    // The keyboard moved to another window while it listened.
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    dictation.ports().front.set(Some(CHAT));
    let result = dictation.submit(&speech());
    assert_eq!(result["message"], messages::COPIED);
    assert!(dictation.ports().has("copy \"Hello.\""));
    assert!(!dictation.ports().has("type "));

    // An elevated window takes no input.
    let dictation = app();
    dictation.ports().elevated.set(true);
    assert_eq!(dictate(&dictation)["message"], messages::COPIED);

    // Nor does a window of another user's program on X11: nothing is typed into it.
    let dictation = app();
    *dictation.ports().program_status.borrow_mut() = Some("Uid:\t0\t0\t0\t0\n");
    assert_eq!(dictate(&dictation)["message"], messages::COPIED);
    assert!(dictation.ports().has("copy \"Hello.\""));
    assert!(!dictation.ports().has("type "));

    // Typing stopped part of the way: the rest is copied.
    let dictation = app();
    dictation.ports().typed.set(Some(Typed::Stopped(3)));
    assert_eq!(dictate(&dictation)["message"], messages::COPIED);
    assert!(dictation.ports().has("copy \"lo.\""));

    // Nor can it be copied: the pill does not claim it.
    let dictation = app();
    dictation.ports().elevated.set(true);
    dictation.ports().no_clipboard.set(true);
    assert_eq!(
        dictate(&dictation),
        json!({ "ok": false, "message": messages::LOST })
    );
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::LOST))
    );
}

#[test]
fn a_microphone_switched_off_while_typing_copies_nothing() {
    let dictation = app();
    dictation.ports().mic_off_after.set(Some(3));
    assert_eq!(
        dictate(&dictation),
        json!({ "ok": false, "message": "Cancelled." })
    );
    assert!(!dictation.ports().has("copy "));
    assert!(dictation.ports().has("status cancelled"));
}

#[test]
fn esc_stops_the_typing_before_its_next_keys_and_copies_nothing() {
    let dictation = app();
    dictation.ports().esc_after.set(Some(3));
    assert_eq!(
        dictate(&dictation),
        json!({ "ok": false, "message": "Cancelled." })
    );
    assert!(!dictation.ports().has("copy "));
    assert!(dictation.ports().has("status cancelled"));
}

#[test]
fn never_types_into_another_program_that_got_the_windows_handle() {
    // Before the words are typed.
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    dictation
        .ports()
        .front
        .set(Some(Target { pid: 71, ..EDITOR }));
    let result = dictation.submit(&speech());
    assert_eq!(result["message"], messages::COPIED);
    assert!(dictation.ports().has("copy \"Hello.\""));
    assert!(!dictation.ports().has("type "));

    // Between two batches: the rest is copied.
    let dictation = app();
    dictation.ports().recycled_after.set(Some(3));
    assert_eq!(dictate(&dictation)["message"], messages::COPIED);
    assert!(dictation.ports().has("copy \"lo.\""));
}

#[test]
fn says_why_it_does_not_listen() {
    for (path, message) in [
        ("/dictation/enabled", messages::DISABLED),
        ("/voice/microphoneAllowed", messages::MIC_OFF),
    ] {
        let dictation = app();
        *dictation
            .ports()
            .settings
            .borrow_mut()
            .pointer_mut(path)
            .expect("a setting") = json!(false);
        dictation.toggle(Source::Hotkey);
        assert!(
            dictation.ports().has(&format!("status error {message}")),
            "{path}"
        );
        assert!(!dictation.ports().has("mic true"), "{path}");
    }

    // Only Beekeeper's bar has the keyboard, and nothing else takes it.
    let dictation = app();
    dictation.ports().front.set(Some(BAR));
    dictation.toggle(Source::Hotkey);
    assert!(dictation.ports().has("release focus"));
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::NO_TARGET))
    );

    let dictation = app();
    dictation.ports().no_pill.set(true);
    dictation.toggle(Source::Hotkey);
    assert!(dictation.ports().has("destroy pill"));
    assert_eq!(dictation.phase(), Phase::Idle);
}

#[test]
fn esc_also_stops_what_runs_for_the_user_and_the_pills_button_does_not() {
    let dictation = app();
    let ticket = dictation.ports().stops.confirmed();
    dictation.toggle(Source::Hotkey);
    dictation.cancel(Cancel::User);
    assert!(!ticket.ended());
    dictation.toggle(Source::Hotkey);
    dictation.cancel(Cancel::Escape);
    assert!(ticket.ended());
}

#[test]
fn esc_ends_it_before_anything_is_typed() {
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    dictation.cancel(Cancel::User);
    assert!(dictation.ports().has("status cancelled"));
    assert!(dictation.ports().has("esc false"));
    assert_eq!(
        dictation.submit(&speech())["message"],
        "Dictation is not active."
    );

    // While the words are transcribed.
    let dictation = app();
    dictation.ports().esc_during_transcribe.set(true);
    assert_eq!(dictate(&dictation)["message"], "Cancelled.");
    assert!(!dictation.ports().has("type ") && !dictation.ports().has("copy "));

    // The pill's own giving up is told on it.
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    dictation.abort("mic-busy");
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::MIC_BUSY))
    );
}

#[test]
fn a_pill_that_comes_up_late_stays_only_for_the_dictation_that_has_it() {
    // Cancelled while its page loaded, and already hidden again: it is put away.
    let dictation = app();
    dictation.ports().cancel_while_showing.set(true);
    dictation.toggle(Source::Hotkey);
    assert_eq!(dictation.phase(), Phase::Idle);
    let log = dictation.ports().took();
    let at = |what: &str| log.iter().rposition(|line| line == what);
    assert!(at("hide pill") > at("show pill"), "{log:?}");
    assert!(
        !log.iter().any(|line| line.starts_with("start ")),
        "{log:?}"
    );

    // Asked for again meanwhile: the new one keeps it.
    let dictation = app();
    dictation.ports().again_while_showing.set(true);
    dictation.toggle(Source::Hotkey);
    assert_eq!(dictation.phase(), Phase::Listening);
    assert!(!dictation.ports().has("hide pill"));
}

#[test]
fn a_stuck_phase_is_reset_and_a_late_alarm_does_nothing() {
    let dictation = app();
    dictation.toggle(Source::Hotkey);
    let (ms, start) = dictation.ports().alarms.borrow()[0];
    assert_eq!(ms, 20_000);
    dictation.expired(start);
    assert_eq!(
        dictation.phase(),
        Phase::Listening,
        "the listening has its own time"
    );

    let (ms, listening) = last(&dictation, Timer::Watchdog);
    assert_eq!(ms, 75_000);
    dictation.ports().took();
    dictation.expired(listening);
    assert_eq!(dictation.phase(), Phase::Idle);
    let log = dictation.ports().took();
    assert_eq!(
        log,
        [
            "mic false",
            "wake paused false",
            "esc false",
            "destroy pill"
        ]
    );

    // A stop that the pill does not answer.
    dictation.toggle(Source::Hotkey);
    dictation.toggle(Source::Hotkey);
    let (_, stop) = last(&dictation, Timer::Stop);
    dictation.expired(stop);
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::UNRESPONSIVE))
    );
}

/// A dictation that the app hears itself, listening, and the session it was asked to hear.
fn heard_by_the_app() -> (Rc<Dictation<App>>, u64) {
    let dictation = app();
    dictation.ports().hears.set(true);
    dictation.toggle(Source::Hotkey);
    assert_eq!(dictation.phase(), Phase::Listening);
    let session = dictation.ports().listening.get();
    (dictation, session)
}

/// What was typed or copied.
fn written(dictation: &Dictation<App>) -> Vec<String> {
    dictation
        .ports()
        .log
        .borrow()
        .iter()
        .filter(|line| line.starts_with("type ") || line.starts_with("copy "))
        .cloned()
        .collect()
}

#[test]
fn types_each_phrase_as_the_app_hears_it() {
    let (dictation, heard) = heard_by_the_app();
    let log = dictation.ports().took();
    assert!(log.contains(&"listen auto".to_string()), "{log:?}");
    assert!(!log.iter().any(|l| l.starts_with("mic ")), "{log:?}");
    let start = log
        .iter()
        .find(|line| line.starts_with("start "))
        .expect("a start");
    assert!(start.contains("\"listens\":true"), "{start}");
    // Its pill records nothing: a recording of a page is not this dictation's.
    assert_eq!(
        dictation.submit(&speech())["message"],
        "Dictation is not active."
    );

    dictation.heard_partial(heard, "hello th");
    assert!(dictation.ports().has("status listening hello th"));
    dictation.heard_phrase(heard, "hello there");
    dictation.heard_phrase(heard, "how are you question mark");
    assert_eq!(
        written(&dictation),
        ["type 7 \"Hello there\"", "type 7 \" how are you?\""]
    );
    assert_eq!(dictation.phase(), Phase::Listening);

    // Stopped by the user: what was said last still comes.
    dictation.ports().took();
    dictation.toggle(Source::Hotkey);
    assert_eq!(
        dictation.ports().took(),
        ["finish listening", "status transcribing "]
    );
    dictation.heard_phrase(heard, "bye");
    dictation.heard_end(heard, Ok(()));
    let log = dictation.ports().took();
    for line in [
        "type 7 \" Bye\"",
        "wake paused false",
        "status done Hello there how are you? Bye",
        "esc false",
    ] {
        assert!(log.iter().any(|l| l == line), "{line} in {log:?}");
    }
    assert!(!log.iter().any(|l| l == "cancel listening"), "{log:?}");
    // Its pill never had the microphone, so its page stays and none was given to it (c-sec 042621 F2).
    assert!(!log.iter().any(|l| l.starts_with("mic ")), "{log:?}");
    dictation.expired(last(&dictation, Timer::Hide).1);
    assert_eq!(dictation.ports().took(), ["hide pill"]);
}

#[test]
fn a_dictation_that_the_app_hears_ends_after_the_silence_of_the_settings() {
    let (dictation, heard) = heard_by_the_app();
    assert_eq!(last(&dictation, Timer::Quiet).0, 10_000);
    dictation.heard_partial(heard, "one");
    let (ms, quiet) = last(&dictation, Timer::Quiet);
    assert_eq!(ms, 2000);
    dictation.ports().now.set(1500);
    dictation.heard_partial(heard, "one two");
    dictation.ports().now.set(2000);
    dictation.heard_phrase(heard, "one two");
    dictation.expired(quiet);
    let (ms, quiet) = last(&dictation, Timer::Quiet);
    assert_eq!(ms, 1500);
    dictation.ports().took();
    dictation.ports().now.set(3500);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));

    // Nothing said at all: after ten seconds, it says so.
    let (dictation, heard) = heard_by_the_app();
    let (_, quiet) = last(&dictation, Timer::Quiet);
    dictation.ports().now.set(10_000);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));
    dictation.heard_end(heard, Ok(()));
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::NOTHING_HEARD))
    );
}

#[test]
fn a_phrase_that_takes_a_while_to_read_does_not_end_the_dictation() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_partial(heard, "one");
    let (_, quiet) = last(&dictation, Timer::Quiet);
    // The silence of the settings passes while the phrase is still being read.
    dictation.ports().now.set(2000);
    dictation.expired(quiet);
    assert!(!dictation.ports().has("finish listening"));
    // It lands: what was said meanwhile is heard in a moment, before the silence ends it.
    dictation.ports().now.set(2600);
    dictation.heard_phrase(heard, "one");
    assert_eq!(last(&dictation, Timer::Quiet).0, 800);
    dictation.ports().now.set(3000);
    dictation.heard_partial(heard, "two");
    let (_, quiet) = last(&dictation, Timer::Quiet);
    dictation.ports().now.set(3400);
    dictation.expired(quiet);
    assert!(!dictation.ports().has("finish listening"));
    // Read soon: the silence is counted from the words, not from when they landed.
    dictation.heard_phrase(heard, "two");
    let (ms, quiet) = last(&dictation, Timer::Quiet);
    assert_eq!(ms, 1600);
    dictation.ports().now.set(5000);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));

    // A phrase that never lands does not keep it listening.
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_partial(heard, "one");
    let (_, quiet) = last(&dictation, Timer::Quiet);
    dictation.ports().now.set(7000);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));
}

#[test]
fn what_the_preview_shows_neither_starts_nor_delays_the_end() {
    let (dictation, heard) = heard_by_the_app();
    let (_, quiet) = last(&dictation, Timer::Quiet);
    // Noise that only the preview makes words of: shown, and the silence from the start still ends it.
    dictation.heard_ahead(heard, "oh it");
    assert!(dictation.ports().has("status listening oh it"));
    assert_eq!(last(&dictation, Timer::Quiet).0, 10_000);
    dictation.ports().now.set(10_000);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));
}

#[test]
fn speech_heard_by_its_level_keeps_a_dictation_while_its_words_are_late() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_partial(heard, "one");
    dictation.heard_phrase(heard, "one");
    // Speaking again: loud at once, its words a chunk of the recogniser later.
    for at in 0..5 {
        dictation.ports().now.set(1900 + at * 40);
        dictation.heard_level(heard, 0.2);
    }
    let (_, quiet) = last(&dictation, Timer::Quiet);
    dictation.ports().now.set(2100);
    dictation.expired(quiet);
    assert!(!dictation.ports().has("finish listening"));
    // Silent from then on: it ends after the silence of the settings.
    let (_, quiet) = last(&dictation, Timer::Quiet);
    dictation.ports().now.set(4100);
    dictation.expired(quiet);
    assert!(dictation.ports().has("finish listening"));
}

#[test]
fn an_app_that_never_ends_the_hearing_is_given_up_on_with_what_it_typed() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "kept");
    dictation.finish();
    let (_, stop) = last(&dictation, Timer::Stop);
    dictation.ports().took();
    dictation.expired(stop);
    let log = dictation.ports().took();
    assert!(log.iter().any(|l| l == "cancel listening"), "{log:?}");
    assert!(log.iter().any(|l| l == "status done Kept"), "{log:?}");
}

#[test]
fn keeps_for_the_clipboard_what_it_may_no_longer_type() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "one");
    dictation.ports().front.set(Some(CHAT));
    dictation.heard_phrase(heard, "two");
    assert!(dictation.ports().has("finish listening"));
    dictation.heard_phrase(heard, "three");
    dictation.heard_end(heard, Ok(()));
    assert_eq!(
        written(&dictation),
        ["type 7 \"One\"", "copy \"two three\""]
    );
    assert!(
        dictation
            .ports()
            .has(&format!("status done {}", messages::COPIED))
    );
}

#[test]
fn phrases_read_as_one_text_however_they_are_paused() {
    for phrases in [
        &["well hyphen", "known"][..],
        &["hello", "comma how are you"],
        &["hello comma", "how are you"],
        &["open quote fine", "close quote then full stop", "the next"],
        &["open bracket", "hello", "close bracket"],
        &["first line new line", "second"],
        // A command that the pause splits.
        &["full", "stop"],
        &["new", "line hello"],
        // A hesitation between the halves changes nothing.
        &["hello full um", "stop"],
        // The mark said takes the place of what the recogniser put at the pause.
        &["Hello.", "comma how are you?"],
        // Also after a hesitation or a closing quote.
        &["Hello. um...", "comma world."],
        &["I said \"Hello.\"", "comma then left."],
        // A command that does not span the pause leaves what was held as it was.
        &["next um...", "open quote"],
    ] {
        let (dictation, heard) = heard_by_the_app();
        for phrase in phrases {
            dictation.heard_phrase(heard, phrase);
        }
        dictation.heard_end(heard, Ok(()));
        let typed: String = written(&dictation)
            .iter()
            .map(|line| {
                serde_json::from_str::<String>(&line["type 7 ".len()..]).expect("what was typed")
            })
            .collect();
        assert_eq!(
            typed,
            post_process(&phrases.join(" "), true, None),
            "{phrases:?}"
        );
    }
}

/// Words and spoken commands, some of which begin others, and words that change how a command is read.
const WORDS: &[&str] = &[
    "hello",
    "world",
    "the",
    "a",
    "full",
    "stop",
    "new",
    "line",
    "open",
    "close",
    "quote",
    "bracket",
    "comma",
    "question",
    "mark",
    "colon",
    "literal",
    "next",
    "paragraph",
    "hyphen",
    "um",
    // As the recogniser punctuates them (none that begins a command, where a pause's punctuation is let go of).
    "um...",
    "...",
    "Hello.",
    "world,",
    "why?",
    "\"Hello.\"",
    "(well,",
    "done)",
];

#[test]
fn any_pauses_give_the_text_of_the_whole_utterance() {
    let seed = 0x5eed_u64;
    let mut random = seed;
    let mut below = move |n: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(random >> 33).expect("small") % n
    };
    for round in 0..2000 {
        let phrases: Vec<String> = (0..2 + below(3))
            .map(|_| {
                (0..1 + below(3))
                    .map(|_| WORDS[below(WORDS.len())])
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let (dictation, heard) = heard_by_the_app();
        for phrase in &phrases {
            dictation.heard_phrase(heard, phrase);
        }
        dictation.heard_end(heard, Ok(()));
        let typed: String = written(&dictation)
            .iter()
            .map(|line| {
                serde_json::from_str::<String>(&line["type 7 ".len()..]).expect("what was typed")
            })
            .collect();
        // Joined as a pause joins them; a phrase that is only a hesitation or a noise is not part of them.
        let whole = phrases
            .iter()
            .filter(|phrase| !post_process(phrase, true, None).is_empty())
            .fold(String::new(), |all, phrase| {
                join_phrases(&all, &unhesitating(phrase))
            });
        assert_eq!(
            typed,
            post_process_phrases(&whole, true),
            "seed {seed:#x}, round {round}: {phrases:?} {:?}",
            written(&dictation)
        );
    }
}

#[test]
fn a_second_end_of_a_hearing_does_not_take_esc_from_the_first() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "What is next");
    dictation.ports().end_again_while_typing.set(true);
    // The words that were held are typed at the end; the hearing ends again meanwhile, and Esc is pressed.
    dictation.heard_end(heard, Ok(()));
    assert!(dictation.ports().has("status cancelled"));
    assert!(!dictation.ports().has("status done"));
}

#[test]
fn a_command_split_by_a_pause_waits_for_its_other_half() {
    // The recogniser ends each phrase with its own punctuation.
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "I am done full.");
    dictation.heard_phrase(heard, "Stop.");
    dictation.heard_end(heard, Ok(()));
    assert_eq!(
        written(&dictation),
        ["type 7 \"I am done\"", "type 7 \".\""]
    );

    // Punctuated, with a punctuated hesitation between the halves, on either side of the pause.
    for phrases in [["hello full. um...", "stop"], ["hello full.", "um... stop"]] {
        let (dictation, heard) = heard_by_the_app();
        for phrase in phrases {
            dictation.heard_phrase(heard, phrase);
        }
        dictation.heard_end(heard, Ok(()));
        assert_eq!(
            written(&dictation),
            ["type 7 \"Hello\"", "type 7 \".\""],
            "{phrases:?}"
        );
    }

    // Words that only looked like the start of one are typed with what comes next.
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "Please open");
    assert_eq!(written(&dictation), ["type 7 \"Please\""]);
    dictation.heard_phrase(heard, "the window, and a new");
    dictation.heard_end(heard, Ok(()));
    assert_eq!(
        written(&dictation),
        [
            "type 7 \"Please\"",
            "type 7 \" open the window, and a new\""
        ]
    );

    // And at the end, where nothing comes.
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "What is next");
    dictation.heard_end(heard, Ok(()));
    assert_eq!(
        written(&dictation),
        ["type 7 \"What is\"", "type 7 \" next\""]
    );
}

#[test]
fn what_goes_to_the_clipboard_is_punctuated_as_typed() {
    let (dictation, heard) = heard_by_the_app();
    dictation.ports().front.set(Some(CHAT));
    for phrase in ["hello", "comma", "world"] {
        dictation.heard_phrase(heard, phrase);
    }
    dictation.heard_end(heard, Ok(()));
    assert_eq!(written(&dictation), ["copy \"Hello, world\""]);
}

#[test]
fn a_mark_that_was_said_is_kept_and_one_that_nobody_said_is_not() {
    for (second, copied) in [
        ("question mark", Some("copy \"?\"")),
        ("comma", Some("copy \",\"")),
        // Only the recogniser's full stop is left when the hearing ends.
        ("um.", None),
    ] {
        let (dictation, heard) = heard_by_the_app();
        dictation.heard_phrase(heard, "hello.");
        dictation.ports().front.set(Some(CHAT));
        dictation.heard_phrase(heard, second);
        dictation.heard_end(heard, Ok(()));
        let expected: Vec<&str> = ["type 7 \"Hello\""].into_iter().chain(copied).collect();
        assert_eq!(written(&dictation), expected, "{second}");
    }
}

#[test]
fn a_failure_does_not_lose_what_could_not_be_typed_unsaid() {
    for (no_clipboard, message) in [(false, messages::CUT_COPIED), (true, messages::LOST)] {
        let (dictation, heard) = heard_by_the_app();
        dictation.ports().no_clipboard.set(no_clipboard);
        dictation.heard_phrase(heard, "one");
        dictation.ports().front.set(Some(CHAT));
        dictation.heard_phrase(heard, "two");
        dictation.heard_end(heard, Err("The microphone stopped: unplugged".to_string()));
        assert!(
            dictation.ports().has(&format!("status error {message}")),
            "{message}"
        );
    }
}

#[test]
fn esc_still_stops_a_phrase_that_is_typed_past_the_wait_after_a_stop() {
    let (dictation, heard) = heard_by_the_app();
    dictation.ports().stop_then_esc_while_typing.set(true);
    dictation.heard_phrase(heard, "one");
    assert!(dictation.ports().has("status cancelled"));
    assert!(!dictation.ports().has("status done"));
}

#[test]
fn the_app_hears_a_dictation_only_in_a_language_that_it_reads() {
    let reads = |dictation: &str, voice: &str, whisper| {
        let settings =
            json!({ "dictation": { "language": dictation }, "voice": { "language": voice } });
        listening_reads(&settings, whisper)
    };
    assert!(reads("inherit", "en", true));
    assert!(reads("en", "auto", true));
    assert!(!reads("hi", "auto", true));
    // Auto is English and Hindi: where the voice is set to English, only the pill's recording reads Hindi.
    assert!(!reads("auto", "en", true));
    assert!(reads("auto", "auto", true));
    assert!(
        reads("auto", "en", false),
        "without Whisper, English is better than nothing"
    );
    // What is heard is read again with Whisper in the voice's language, but not a dictation set to English.
    let again = |dictation: &str, voice: &str, dictating| {
        let settings =
            json!({ "dictation": { "language": dictation }, "voice": { "language": voice } });
        reads_again(&settings, dictating)
    };
    assert!(again("inherit", "auto", true));
    assert!(!again("en", "auto", true));
    assert!(again("en", "auto", false), "a request to the bar");
    assert!(!again("auto", "en", true));
}

#[test]
fn a_failure_after_the_first_words_is_still_told() {
    let (dictation, heard) = heard_by_the_app();
    dictation.heard_phrase(heard, "one");
    dictation.heard_end(heard, Err("The microphone stopped: unplugged".to_string()));
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::FAILED))
    );
    assert!(!dictation.ports().has("status done"));
}

#[test]
fn a_phrase_typed_late_does_not_stop_the_next_dictation() {
    let (dictation, heard) = heard_by_the_app();
    dictation.ports().restart_while_typing.set(true);
    dictation.heard_phrase(heard, "one");
    assert_eq!(dictation.phase(), Phase::Listening);
    assert!(!dictation.ports().has("finish listening"));
}

#[test]
fn a_stop_or_a_switched_off_microphone_ends_what_the_app_hears() {
    let (dictation, heard) = heard_by_the_app();
    dictation.cancel(Cancel::Escape);
    assert!(dictation.ports().has("cancel listening"));
    dictation.heard_phrase(heard, "delete everything");
    dictation.heard_end(heard, Ok(()));
    assert_eq!(written(&dictation), Vec::<String>::new());

    let (dictation, heard) = heard_by_the_app();
    dictation.ports().settings.borrow_mut()["voice"]["microphoneAllowed"] = json!(false);
    dictation.heard_phrase(heard, "too late");
    assert!(dictation.ports().has("cancel listening"));
    assert_eq!(written(&dictation), Vec::<String>::new());

    let dictation = app();
    dictation.ports().hears.set(true);
    *dictation.ports().deaf.borrow_mut() = Some("The speech model is not installed.");
    dictation.toggle(Source::Hotkey);
    assert!(
        dictation
            .ports()
            .has(&format!("status error {}", messages::NO_MODEL))
    );
}
