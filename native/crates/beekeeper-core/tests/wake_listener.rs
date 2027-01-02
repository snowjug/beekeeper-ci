//! The wake decision, with recognisers that say what a test tells them to (tools2's measured cases).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use beekeeper_core::listener::{
    Audio, Engine, Heard, Listening, Recognizer, WakeListener, WakeProblem, WakeReport, WakeWords,
    Word, keep_listening,
};
use beekeeper_core::settings;
use beekeeper_core::wake::{
    BARE_BEE, DEFAULT_WAKE_ALIASES, DEFAULT_WAKE_PHRASE, EXTRA_WAKE_PHRASES, also,
    check_grammar_for, confirms_phrase, find_phrase, grammar_for, wanted,
};
use serde_json::json;

const RATE: u32 = 16_000;
const ALIASES: &[&str] = &["hey bee keeper"];

/// Words as the recogniser gives them: half a second each, sure unless said otherwise.
fn words(text: &str, confidences: &[f32]) -> Vec<Word> {
    text.split(' ')
        .enumerate()
        .map(|(at, word)| Word {
            word: word.to_string(),
            conf: confidences.get(at).copied().unwrap_or(1.0),
            start: at as f32 / 2.0,
            end: at as f32 / 2.0 + 0.4,
        })
        .collect()
}

#[test]
fn finds_the_phrase_only_when_its_first_word_was_heard_clearly() {
    let found = |text: &str, confidences: &[f32]| {
        find_phrase(&words(text, confidences), DEFAULT_WAKE_PHRASE, ALIASES)
            .map(|(from, to, _)| (from, to))
    };
    assert_eq!(found("hey beekeeper", &[]), Some((0.0, 0.9)));
    assert_eq!(found("um hey bee keeper [unk]", &[]), Some((0.5, 1.9)));
    assert_eq!(found("hey beekeeper", &[0.64, 1.0]), None);
    assert!(found("hey beekeeper", &[1.0, 0.56]).is_some());
    assert_eq!(
        found("hey beekeeper hey beekeeper", &[0.5, 1.0, 1.0, 1.0]),
        Some((1.0, 1.9))
    );
    for text in ["they beekeeper", "hey keeper", "hey [unk] beekeeper", ""] {
        assert_eq!(found(text, &[]), None, "{text:?}");
    }
}

#[test]
fn the_second_look_holds_the_phrase_and_what_sounds_like_it() {
    let grammar = check_grammar_for(DEFAULT_WAKE_PHRASE, DEFAULT_WAKE_ALIASES);
    let entries: Vec<String> = serde_json::from_str(&grammar).unwrap();
    assert_eq!(&entries[..2], ["hey beekeeper", "hey bee keeper"]);
    for wanted in ["beekeeper", "bee keeper", "book keeper"] {
        assert!(entries.iter().any(|e| e == wanted), "{wanted}");
    }
    assert_eq!(entries.last().unwrap(), "[unk]");
    assert!(check_grammar_for("hey jarvis", &[]).contains("\"jarvis\""));
    assert_eq!(
        grammar_for(DEFAULT_WAKE_PHRASE, DEFAULT_WAKE_ALIASES),
        r#"["hey beekeeper","hey bee keeper","[unk]"]"#
    );
}

#[test]
fn the_second_look_confirms_the_words_that_are_not_said_all_day() {
    let confirms = |text: &str| confirms_phrase(text, DEFAULT_WAKE_PHRASE, ALIASES);
    for text in [
        "hey beekeeper",
        "a beekeeper",
        "hey bee keeper",
        "hey bee keeper [unk]",
    ] {
        assert!(confirms(text), "{text:?}");
    }
    for text in [
        "hey bookkeeper",
        "a bookkeeper",
        "hey keeper",
        "keeper bee",
        "hey bee",
        "[unk]",
        "",
    ] {
        assert!(!confirms(text), "{text:?}");
    }
    assert!(confirms_phrase("jarvis", "hey jarvis", &[]));
    assert!(!confirms_phrase("hey", "hey jarvis", &[]));
    assert!(confirms_phrase("nova listen", "wake up nova", &[]));
}

/// What the fake recognisers hear: finals of the listening one in turn, and the answer of the second look.
#[derive(Default)]
struct Script {
    finals: Vec<(String, f32)>,
    second: String,
    opened: Vec<String>,
    heard_again: Vec<usize>,
    /// The words so far of an utterance, and what a flush of it makes of it.
    partial: String,
    flushed: String,
    check_takes: Duration,
    /// The audio a recogniser must hold for a flush to hear `flushed`.
    needs: usize,
    /// Where the words of a final begin, in seconds.
    from: f32,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<Script>>);

struct Session {
    script: Rc<RefCell<Script>>,
    check: bool,
    /// The audio it holds since it was opened or flushed.
    held: usize,
}

impl Recognizer for Session {
    fn accept(&mut self, samples: &[f32]) -> Option<Heard> {
        if self.check {
            self.script.borrow_mut().heard_again.push(samples.len());
            return None;
        }
        self.held += samples.len();
        let mut script = self.script.borrow_mut();
        if script.finals.is_empty() {
            return None;
        }
        let (text, conf) = script.finals.remove(0);
        let mut words = words(&text, &[conf]);
        for word in &mut words {
            word.start += script.from;
            word.end += script.from;
        }
        Some(Heard { text, words })
    }

    fn flush(&mut self) -> Heard {
        let script = self.script.borrow();
        let text = if self.check {
            std::thread::sleep(script.check_takes);
            script.second.clone()
        } else if self.held < script.needs {
            String::new()
        } else {
            script.flushed.clone()
        };
        self.held = 0;
        let words = if self.check || text.is_empty() {
            Vec::new()
        } else {
            words(&text, &[])
        };
        Heard { text, words }
    }

    fn partial(&mut self) -> String {
        self.script.borrow().partial.clone()
    }
}

impl Engine for Fake {
    type Session = Session;
    type Error = ();
    fn recognizer(&self, _rate: u32, grammar: &str) -> Result<Session, ()> {
        let check = grammar.contains("bookkeeper");
        self.0.borrow_mut().opened.push(grammar.to_string());
        Ok(Session {
            script: Rc::clone(&self.0),
            check,
            held: 0,
        })
    }
}

fn loud() -> Vec<f32> {
    (0..RATE / 10)
        .map(|i| if i % 2 == 0 { 0.3 } else { -0.3 })
        .collect()
}

/// Feeds loud audio, one chunk per 100 ms, and says when it woke.
fn listen(listener: &mut WakeListener<Fake>, chunks: u64, from: u64) -> Vec<u64> {
    (0..chunks)
        .map(|at| from + at * 100)
        .filter(|&now| listener.push(&loud(), RATE, now).unwrap())
        .collect()
}

#[test]
fn wakes_only_when_both_looks_agree_and_not_again_at_once() {
    let fake = Fake::default();
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    let say = |finals: &[(&str, f32)], second: &str| {
        let mut script = fake.0.borrow_mut();
        script.finals = finals.iter().map(|(t, c)| (t.to_string(), *c)).collect();
        script.second = second.to_string();
    };
    say(
        &[("hey beekeeper", 0.64), ("hey keeper", 1.0)],
        "hey beekeeper",
    );
    assert!(listen(&mut listener, 3, 0).is_empty());
    say(&[("hey beekeeper", 1.0)], "hey bookkeeper");
    assert!(listen(&mut listener, 2, 1000).is_empty());
    say(&[("hey beekeeper", 1.0)], "a beekeeper");
    assert_eq!(listen(&mut listener, 2, 2000), [2000]);
    // Only the words with their margin and the silence around them are heard again.
    assert!(*fake.0.borrow().heard_again.last().unwrap() <= 2 * RATE as usize);
    // Cooling down for three seconds, then listening again.
    say(&[("hey beekeeper", 1.0)], "a beekeeper");
    assert!(listen(&mut listener, 2, 3000).is_empty());
    say(&[("hey beekeeper", 1.0)], "a beekeeper");
    assert_eq!(listen(&mut listener, 2, 5000), [5000]);
}

#[test]
fn the_other_words_wake_only_when_asked_for() {
    let fake = Fake::default();
    let wakes = |also: &[&'static str], first: &str, second: &str| {
        let mut listener = WakeListener::new(fake.clone(), "").unwrap().also(also);
        {
            let mut script = fake.0.borrow_mut();
            // A second of other sound first, so that the audio of a phrase said after other words is there.
            script.finals = vec![("[unk]".to_string(), 1.0); 10];
            script.finals.push((first.to_string(), 1.0));
            script.second = second.to_string();
        }
        !listen(&mut listener, 12, 0).is_empty()
    };
    for (first, second) in [
        ("hey jarvis", "jarvis"),
        ("hey bee", "hey bee"),
        ("wake up", "wake up"),
    ] {
        assert!(wakes(EXTRA_WAKE_PHRASES, first, second), "{first}");
        assert!(!wakes(&[], first, second), "{first}");
    }
    // The second look: what only sounds like them is not them.
    assert!(!wakes(EXTRA_WAKE_PHRASES, "wake up", "make up"));
    // "Wake up" and "bee" must be what the second look hears first, sounds it cannot make out aside
    assert!(!wakes(EXTRA_WAKE_PHRASES, "wake up", "the wake up"));
    assert!(wakes(EXTRA_WAKE_PHRASES, "wake up", "[unk] wake up"));
    assert!(!wakes(EXTRA_WAKE_PHRASES, "hey bee", "a bee"));
    assert!(!wakes(EXTRA_WAKE_PHRASES, "hey jarvis", "hey travis"));
    // Bare "Bee" is a choice of its own.
    assert!(!wakes(EXTRA_WAKE_PHRASES, "bee", "bee"));
    assert!(wakes(&[BARE_BEE], "bee", "bee"));
    assert!(!wakes(&[BARE_BEE], "bee", "be"));
    // "Wake up" and "bee" inside a sentence are not for Beekeeper; a "hey" anywhere is.
    assert!(!wakes(EXTRA_WAKE_PHRASES, "[unk] wake up", "wake up"));
    assert!(!wakes(&[BARE_BEE], "[unk] bee", "bee"));
    assert!(wakes(EXTRA_WAKE_PHRASES, "[unk] hey jarvis", "jarvis"));
    assert_eq!(also(&settings::defaults()), EXTRA_WAKE_PHRASES);
}

#[test]
fn wake_up_and_bee_wake_only_after_a_pause() {
    let fake = Fake::default();
    let quiet = vec![0.0; RATE as usize / 10];
    // The phrase said after these chunks of talk (true) and of quiet
    let wakes = |phrase: &str, before: &[bool]| {
        let mut listener =
            WakeListener::new(fake.clone(), "")
                .unwrap()
                .also(&["hey jarvis", "wake up", BARE_BEE]);
        {
            let mut script = fake.0.borrow_mut();
            script.from = before.len() as f32 / 10.0;
            script.finals = vec![("[unk]".to_string(), 1.0); before.len() + 10];
            script.finals.push((phrase.to_string(), 1.0));
            script.second = phrase.to_string();
        }
        let loud = loud();
        before
            .iter()
            .chain([true; 11].iter())
            .enumerate()
            .any(|(at, &talk)| {
                let chunk = if talk { &loud } else { &quiet };
                listener.push(chunk, RATE, at as u64 * 100).unwrap()
            })
    };
    assert!(wakes("wake up", &[false; 5]));
    assert!(wakes("wake up", &[[true; 5], [false; 5]].concat()));
    // Right after other words, as in "I wake up early": not for Beekeeper
    assert!(!wakes("wake up", &[true; 5]));
    assert!(!wakes("bee", &[true; 5]));
    assert!(wakes("hey jarvis", &[true; 5]));
}

#[test]
fn reads_the_phrase_as_soon_as_the_speaker_pauses() {
    let fake = Fake::default();
    {
        let mut script = fake.0.borrow_mut();
        script.partial = "hey beekeeper".into();
        script.flushed = "hey beekeeper".into();
        script.second = "a beekeeper".into();
    }
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    // Still speaking, and nothing after the phrase: the end of the utterance is waited for.
    assert!(listen(&mut listener, 3, 0).is_empty());
    let quiet = vec![0.0; RATE as usize / 20];
    assert!(!listener.push(&quiet, RATE, 300).unwrap());
    assert!(listener.push(&quiet, RATE, 350).unwrap());
}

#[test]
fn reads_the_phrase_while_the_speaker_goes_on() {
    let fake = Fake::default();
    {
        let mut script = fake.0.borrow_mut();
        script.partial = "hey beekeeper [unk]".into();
        script.flushed = "hey beekeeper [unk]".into();
        script.second = "a beekeeper".into();
    }
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    assert_eq!(listen(&mut listener, 4, 0), [100]);
}

#[test]
fn an_early_reading_that_fails_leaves_the_words_to_be_read_again() {
    let fake = Fake::default();
    {
        let mut script = fake.0.borrow_mut();
        script.partial = "hey beekeeper".into();
        script.flushed = "hey keeper".into();
        script.second = "a beekeeper".into();
        script.needs = RATE as usize * 12 / 10;
    }
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    assert!(listen(&mut listener, 8, 0).is_empty());
    let quiet = vec![0.0; RATE as usize / 20];
    // Read at the first pause, and not heard as the phrase.
    assert!(!listener.push(&quiet, RATE, 800).unwrap());
    assert!(!listener.push(&quiet, RATE, 850).unwrap());
    fake.0.borrow_mut().flushed = "hey beekeeper".into();
    // The end of the utterance is read as before, with all of it.
    assert!((0..30).any(|at| listener.push(&quiet, RATE, 900 + at * 50).unwrap()));
}

#[test]
fn a_long_phrase_is_heard_again_whole_after_a_failed_early_read() {
    let fake = Fake::default();
    {
        let mut script = fake.0.borrow_mut();
        script.flushed = "hey keeper".into();
        script.second = "a beekeeper".into();
        script.needs = RATE as usize * 6;
    }
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    assert!(listen(&mut listener, 60, 0).is_empty());
    fake.0.borrow_mut().partial = "hey beekeeper".into();
    let quiet = vec![0.0; RATE as usize / 20];
    assert!(!listener.push(&quiet, RATE, 6000).unwrap());
    assert!(!listener.push(&quiet, RATE, 6050).unwrap());
    fake.0.borrow_mut().flushed = "hey beekeeper".into();
    assert!((0..30).any(|at| listener.push(&quiet, RATE, 6100 + at * 50).unwrap()));
}

#[test]
fn an_early_reading_is_held_to_the_same_looks() {
    let fake = Fake::default();
    {
        let mut script = fake.0.borrow_mut();
        script.partial = "hey beekeeper [unk]".into();
        script.flushed = "hey keeper [unk]".into();
        script.second = "a beekeeper".into();
    }
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    assert!(listen(&mut listener, 12, 0).is_empty());
}

#[test]
fn what_was_heard_before_the_microphone_stopped_is_forgotten() {
    let fake = Fake::default();
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    assert!(listen(&mut listener, 2, 0).is_empty());
    let opened = fake.0.borrow().opened.len();
    listener.reset();
    assert!(listen(&mut listener, 1, 1000).is_empty());
    // A new recogniser: a "hey" from before cannot be joined to a "beekeeper" after.
    assert_eq!(fake.0.borrow().opened.len(), opened + 1);
}

#[test]
fn listening_takes_the_wake_word_on_and_the_microphone_allowed() {
    let on = json!({ "voice": { "wakeWord": true, "microphoneAllowed": true, "wakePhrase": "okay hive" } });
    assert_eq!(wanted(&on), Some("okay hive"));
    for flag in ["wakeWord", "microphoneAllowed"] {
        let mut off = on.clone();
        off["voice"][flag] = json!(false);
        assert_eq!(wanted(&off), None, "{flag}");
    }
    assert_eq!(wanted(&settings::locked()), None);
}

/// Counts how often the microphone is let go.
struct Mic(Rc<Cell<u32>>);

impl Drop for Mic {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn listening_ends_as_soon_as_the_settings_no_longer_allow_it() {
    let fake = Fake::default();
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    {
        let mut script = fake.0.borrow_mut();
        script.finals = vec![("hey beekeeper".to_string(), 1.0); 2];
        script.second = "a beekeeper".to_string();
    }
    let stop = AtomicBool::new(false);
    let released = Rc::new(Cell::new(0));
    let (mut opened, mut told) = (0, Vec::new());
    listener
        .listen_until(
            || {
                opened += 1;
                let (send, receive) = sync_channel(8);
                send.send(Audio::Chunk(loud())).unwrap();
                send.send(Audio::Chunk(loud())).unwrap();
                send.send(Audio::Lost("unplugged".to_string())).unwrap();
                Ok((receive, RATE, Mic(Rc::clone(&released))))
            },
            &stop,
            &|| false,
            Duration::ZERO,
            |what| {
                told.push(what);
                // The settings are turned off as the phrase wakes.
                stop.store(true, Ordering::Release);
            },
        )
        .unwrap();
    // The rest of the audio is not heard, the microphone is let go and not opened again.
    assert!(
        matches!(told[..], [Listening::Woke(ago)] if ago < 1000),
        "{told:?}"
    );
    assert_eq!((opened, released.get()), (1, 1));

    // Turned off while the microphone is being waited for: none is opened.
    let stop = AtomicBool::new(false);
    let mut asked = 0;
    listener
        .listen_until(
            || -> Result<(Receiver<Audio>, u32, ()), String> {
                asked += 1;
                Err("no microphone".to_string())
            },
            &stop,
            &|| false,
            Duration::from_secs(60),
            |_| stop.store(true, Ordering::Release),
        )
        .unwrap();
    assert_eq!(asked, 1);
}

#[test]
fn the_time_the_second_look_takes_is_counted_since_the_phrase_ended() {
    let fake = Fake::default();
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    {
        let mut script = fake.0.borrow_mut();
        script.finals = vec![("hey beekeeper".to_string(), 1.0)];
        script.second = "a beekeeper".to_string();
        script.check_takes = Duration::from_millis(200);
    }
    let stop = AtomicBool::new(false);
    let mut told = Vec::new();
    listener
        .listen_until(
            || {
                let (send, receive) = sync_channel(8);
                send.send(Audio::Chunk(loud())).unwrap();
                Ok((receive, RATE, send))
            },
            &stop,
            &|| false,
            Duration::ZERO,
            |what| {
                told.push(what);
                stop.store(true, Ordering::Release);
            },
        )
        .unwrap();
    assert!(
        matches!(told[..], [Listening::Woke(ago)] if ago >= 200),
        "{told:?}"
    );
}

#[test]
fn the_microphone_is_let_go_while_paused_and_asked_for_again_after() {
    let fake = Fake::default();
    let mut listener = WakeListener::new(fake.clone(), "").unwrap();
    let stop = AtomicBool::new(false);
    let released = Rc::new(Cell::new(0));
    // Kept, so that the audio's channel stays open.
    let senders = RefCell::new(Vec::new());
    let looked = Cell::new(0);
    let (mut opened, mut told) = (0, 0);
    listener
        .listen_until(
            || {
                opened += 1;
                let (send, receive) = sync_channel(8);
                send.send(Audio::Chunk(loud())).unwrap();
                senders.borrow_mut().push(send);
                if opened == 2 {
                    stop.store(true, Ordering::Release);
                }
                Ok((receive, RATE, Mic(Rc::clone(&released))))
            },
            &stop,
            // Paused at first, then not, then paused while it listens, then not.
            &|| {
                looked.set(looked.get() + 1);
                if looked.get() == 100 {
                    stop.store(true, Ordering::Release);
                }
                matches!(looked.get(), 1 | 2 | 6..=8)
            },
            Duration::from_secs(60),
            |what| {
                assert_eq!(what, Listening::Paused);
                told += 1;
            },
        )
        .unwrap();
    // Opened, let go for the pause, and opened again at once (not after the retry time), each pause told once.
    assert_eq!((opened, released.get(), told), (2, 2, 2));
}

#[test]
fn a_phrase_that_may_not_wake_is_not_listened_for() {
    assert!(WakeListener::new(Fake::default(), "stop it").is_none());
    assert_eq!(
        WakeListener::new(Fake::default(), "  Okay HIVE ")
            .unwrap()
            .phrase(),
        "okay hive"
    );
}

/// What `keep_listening` reports with a microphone that gives what `open` says, stopped after three openings.
fn reports(
    load: Result<Fake, (WakeProblem, String)>,
    phrase: &str,
    stop: &AtomicBool,
    open: impl Fn(u32) -> Result<Vec<Audio>, String>,
) -> (Vec<WakeReport>, u32) {
    let (mut reports, mut opened) = (Vec::new(), 0);
    let senders = RefCell::new(Vec::new());
    keep_listening(
        || load,
        WakeWords { phrase, also: &[] },
        || {
            opened += 1;
            if opened == 3 {
                stop.store(true, Ordering::Release);
            }
            let (send, receive) = sync_channel(8);
            for audio in open(opened)? {
                send.send(audio).unwrap();
            }
            senders.borrow_mut().push(send);
            Ok((receive, RATE, ()))
        },
        stop,
        &|| false,
        Duration::ZERO,
        |report| reports.push(report),
    );
    (reports, opened)
}

fn told(reports: &[WakeReport]) -> Vec<WakeProblem> {
    reports
        .iter()
        .filter_map(|report| match report {
            WakeReport::Off(problem) => Some(*problem),
            _ => None,
        })
        .collect()
}

#[test]
fn a_wake_word_that_cannot_start_is_told_to_the_user_once() {
    let on = || AtomicBool::new(false);
    let silent = |_| Ok(Vec::new());
    let missing = |problem| Err((problem, "not there".to_string()));
    let (reported, opened) = reports(missing(WakeProblem::Model), "", &on(), silent);
    assert_eq!(
        reported,
        [
            WakeReport::Trouble("not there".to_string()),
            WakeReport::Off(WakeProblem::Model)
        ]
    );
    assert_eq!(opened, 0);
    assert!(WakeProblem::Model.message().contains("voice model"));
    assert!(WakeProblem::Library.message().contains("libvosk"));

    let (reported, _) = reports(Ok(Fake::default()), "stop it", &on(), silent);
    assert_eq!(told(&reported), [WakeProblem::Phrase]);

    // No microphone to open, asked for again and again: told once.
    let none = |_| Err("no device".to_string());
    let (reported, opened) = reports(Ok(Fake::default()), "", &on(), none);
    assert_eq!(told(&reported), [WakeProblem::Microphone]);
    assert_eq!(opened, 3);
    assert_eq!(
        reported
            .iter()
            .filter(|r| matches!(r, WakeReport::Trouble(_)))
            .count(),
        3
    );

    // One that stops while it listens comes back: nothing for the user.
    let unplugged = |_| Ok(vec![Audio::Lost("unplugged".to_string())]);
    let (reported, _) = reports(Ok(Fake::default()), "", &on(), unplugged);
    assert_eq!(told(&reported), []);

    // Turned off while the model was loading: nothing is told.
    let off = AtomicBool::new(true);
    let (reported, _) = reports(missing(WakeProblem::Library), "", &off, silent);
    assert_eq!(told(&reported), []);
}
