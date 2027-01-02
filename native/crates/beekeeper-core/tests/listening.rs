//! When a listening ends, with a recogniser that says what a test tells it to.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::listener::Audio;
use beekeeper_core::listening::{
    Event, Listening, Mode, Recorded, Streaming, ahead, feed as page_feed, to_16k,
};
use beekeeper_core::pace::Pace;
use beekeeper_core::reflex::Habits;
use serde_json::{Value, json};

const RATE: u32 = 16_000;
/// 20 ms.
const CHUNK: usize = 320;

/// Says the words whose time has come in the speech heard, `lag_ms` of audio late, as a recogniser that decodes in chunks
/// does. Speech after silence given ahead of time (a flush) garbles it, unless it was read again.
#[derive(Default)]
struct Script {
    words: Vec<(u32, &'static str)>,
    lag_ms: u32,
    fed_ms: u32,
    speech_ms: u32,
    /// For each word whose speech has come, how much audio had been fed then.
    reached: Vec<u32>,
    silenced: bool,
    garbled: bool,
    /// How often it was told to start anew.
    resets: Rc<Cell<u32>>,
}

impl Streaming for Script {
    fn accept(&mut self, samples: &[f32], rate: u32) -> String {
        for chunk in samples.chunks(CHUNK) {
            self.fed_ms += chunk.len() as u32 * 1000 / rate;
            if chunk.iter().all(|&s| s == 0.0) {
                self.silenced = true;
            } else if chunk[0].abs() > 0.005 {
                self.garbled |= self.silenced;
                self.speech_ms += chunk.len() as u32 * 1000 / rate;
            }
            while let Some(&(at, _)) = self.words.get(self.reached.len()) {
                if at > self.speech_ms {
                    break;
                }
                self.reached.push(self.fed_ms);
            }
        }
        if self.garbled {
            return "garbled".to_string();
        }
        (0..self.reached.len())
            .rev()
            .find(|&i| self.reached[i] + self.lag_ms <= self.fed_ms)
            .map_or_else(String::new, |i| self.words[i].1.to_string())
    }

    fn reset(&mut self) {
        self.resets.set(self.resets.get() + 1);
        *self = Script {
            words: std::mem::take(&mut self.words),
            lag_ms: self.lag_ms,
            resets: Rc::clone(&self.resets),
            ..Script::default()
        };
    }
}

fn judge(words: &str) -> (Pace, bool) {
    match words {
        "volume up" => (Pace::Now, true),
        "open youtube" => (Pace::Soon, true),
        "search for cats" => (Pace::Later, true),
        "search for banana" | "search for banana bread" => (Pace::Search, true),
        _ => (Pace::Unfinished, false),
    }
}

/// Feeds `ms` of speech or of a quiet room; the events but the levels, with the time each came at.
fn feed(
    listening: &mut Listening<Script>,
    speech: bool,
    ms: u32,
    clock: &mut u32,
) -> Vec<(u32, Event)> {
    let amplitude = if speech { 0.1 } else { 0.001 };
    let chunk: Vec<f32> = (0..CHUNK)
        .map(|i| if i % 2 == 0 { amplitude } else { -amplitude })
        .collect();
    let mut events = Vec::new();
    for _ in 0..ms / 20 {
        *clock += 20;
        for event in listening.push(&chunk, RATE, &judge) {
            if !matches!(event, Event::Level(_)) {
                events.push((*clock, event));
            }
        }
    }
    events
}

fn listening(mode: Mode, words: &[(u32, &'static str)]) -> Listening<Script> {
    lagging(mode, words, 0)
}

fn lagging(mode: Mode, words: &[(u32, &'static str)], lag_ms: u32) -> Listening<Script> {
    Listening::new(
        mode,
        Script {
            words: words.to_vec(),
            lag_ms,
            ..Script::default()
        },
    )
}

/// How long after `said` ms of speech the request ended, and with what.
fn ended_after(words: &[(u32, &'static str)], said: u32) -> (u32, Event) {
    end_of(listening(Mode::Command, words), said)
}

fn end_of(mut listening: Listening<Script>, said: u32) -> (u32, Event) {
    let mut clock = 0;
    feed(&mut listening, true, said, &mut clock);
    let events = feed(&mut listening, false, 3000, &mut clock);
    let (at, event) = events
        .into_iter()
        .find(|(_, event)| matches!(event, Event::Final(_) | Event::Nothing))
        .expect("an end");
    (at - said, event)
}

#[test]
fn words_the_recogniser_holds_back_are_flushed_out_before_the_end() {
    assert_eq!(
        end_of(lagging(Mode::Command, &[(200, "volume up")], 1200), 600),
        (100, Event::Final("volume up".into()))
    );
}

#[test]
fn words_not_yet_read_are_shown_as_the_quick_reading_has_them() {
    for (read, quick, shown) in [
        ("", "open you", "Open you"),
        // A cough or a chair is not shown.
        ("", "the", ""),
        ("", "", ""),
        ("Open", "open you tube in brave", "Open you tube in brave"),
        ("Open YouTube.", "open you tube", "Open YouTube."),
        (
            "Open YouTube.",
            "open you tube in brave",
            "Open YouTube in brave",
        ),
        // A word cut by the end of a chunk is whole in the quick reading.
        ("Open you", "open youtube in brave", "Open youtube in brave"),
        ("Set a timer", "set a time for", "Set a timer for"),
        ("Mute the volume", "you the volume", "Mute the volume"),
        ("What time", "what time is it", "What time is it"),
        (
            "What time is it in",
            "what time is it",
            "What time is it in",
        ),
        ("Play", "[unk]", "Play"),
        // Alone, what the small model makes of a noise is not shown.
        ("", "oh you", ""),
    ] {
        assert_eq!(ahead(read, quick), shown, "{read:?} + {quick:?}");
    }
}

#[test]
fn a_preview_shows_the_words_before_the_recogniser_reads_them_and_decides_nothing() {
    // The preview hears each word as it is said; the recogniser a second later, in one go.
    let preview = Script {
        words: vec![(100, "volume"), (300, "volume up"), (500, "volume up now")],
        ..Script::default()
    };
    let mut listening = lagging(Mode::Command, &[(300, "volume up")], 1200).previewed(preview);
    let mut clock = 0;
    let speaking = feed(&mut listening, true, 600, &mut clock);
    assert_eq!(
        speaking,
        [
            (100, Event::Preview("Volume".into())),
            (300, Event::Preview("Volume up".into())),
            (500, Event::Preview("Volume up now".into())),
        ]
    );
    // The recogniser's words come with the flush: they are the request, and nothing of the preview's "now" is.
    let quiet = feed(&mut listening, false, 400, &mut clock);
    assert_eq!(
        quiet.last(),
        Some(&(700, Event::Final("volume up".into()))),
        "{quiet:?}"
    );
}

#[test]
fn a_dictation_starts_the_preview_anew_with_each_phrase() {
    let preview = Script {
        words: vec![(100, "hello"), (1100, "hello again")],
        ..Script::default()
    };
    let resets = Rc::clone(&preview.resets);
    let mut listening = lagging(Mode::Dictation, &[(200, "Hello there.")], 300).previewed(preview);
    let mut clock = 0;
    feed(&mut listening, true, 400, &mut clock);
    let events = feed(&mut listening, false, 800, &mut clock);
    assert!(
        events
            .iter()
            .any(|(_, event)| *event == Event::Final("Hello there.".into())),
        "{events:?}"
    );
    assert_eq!(resets.get(), 1);
}

#[test]
fn words_that_stand_only_until_the_next_chunk_do_not_end_it() {
    let words = [(100, "volume up"), (1500, "volume up please")];
    let mut listening = lagging(Mode::Command, &words, 1000);
    let mut clock = 0;
    let speaking = feed(&mut listening, true, 2600, &mut clock);
    assert!(
        speaking
            .iter()
            .all(|(_, event)| !matches!(event, Event::Final(_))),
        "{speaking:?}"
    );
    let quiet = feed(&mut listening, false, 3000, &mut clock);
    assert_eq!(
        quiet.last().map(|(_, event)| event.clone()),
        Some(Event::Final("volume up please".into()))
    );
}

#[test]
fn the_end_is_waited_for_as_long_as_the_words_call_for() {
    let cases = [
        ("volume up", 100),
        ("open youtube", 300),
        ("search for cats", 700),
        ("open", 1200),
    ];
    for (words, quiet) in cases {
        let words: &'static str = words;
        assert_eq!(
            ended_after(&[(200, words)], 600),
            (quiet, Event::Final(words.into())),
            "{words}"
        );
    }
}

#[test]
fn a_search_is_not_read_again_for_a_stop_between_its_words() {
    let resets = Rc::new(Cell::new(0));
    let script = Script {
        words: vec![(200, "search for banana"), (500, "search for banana bread")],
        resets: Rc::clone(&resets),
        ..Script::default()
    };
    let mut listening = Listening::new(Mode::Command, script);
    let mut clock = 0;
    feed(&mut listening, true, 300, &mut clock);
    feed(&mut listening, false, 100, &mut clock);
    feed(&mut listening, true, 300, &mut clock);
    let events = feed(&mut listening, false, 1000, &mut clock);
    assert_eq!(
        events.last().map(|(_, event)| event.clone()),
        Some(Event::Final("search for banana bread".into()))
    );
    assert_eq!(resets.get(), 0);
}

#[test]
fn a_search_that_the_preview_hears_first_is_not_flushed_before_its_words_are_read() {
    let resets = Rc::new(Cell::new(0));
    let script = Script {
        words: vec![(200, "search for banana"), (500, "search for banana bread")],
        lag_ms: 1200,
        resets: Rc::clone(&resets),
        ..Script::default()
    };
    let preview = Script {
        words: vec![(100, "search for")],
        ..Script::default()
    };
    let mut listening = Listening::new(Mode::Command, script).previewed(preview);
    let mut clock = 0;
    feed(&mut listening, true, 300, &mut clock);
    feed(&mut listening, false, 100, &mut clock);
    feed(&mut listening, true, 300, &mut clock);
    let events = feed(&mut listening, false, 1000, &mut clock);
    assert_eq!(
        events.last().map(|(_, event)| event.clone()),
        Some(Event::Final("search for banana bread".into()))
    );
    assert_eq!(resets.get(), 0);
}

#[test]
fn a_recording_taken_at_a_pause_holds_all_that_was_said_until_more_sound() {
    let mut listening = listening(Mode::Command, &[(200, "search for banana")]);
    let mut clock = 0;
    feed(&mut listening, true, 300, &mut clock);
    assert_eq!(listening.paused(), None);
    feed(&mut listening, false, 80, &mut clock);
    let spoken = listening.paused();
    assert!(spoken.is_some());
    let heard = listening.sound_ms();
    // A soft sound after the pause counts: what was recorded at the pause lacks it. It asks for no new hearing, as noise
    // would ask for one after another.
    for _ in 0..4 {
        listening.push(&[0.01; CHUNK], RATE, &judge);
    }
    assert!(listening.sound_ms() > heard);
    assert_eq!(listening.paused(), spoken);
}

#[test]
fn a_command_is_got_ready_before_it_ends() {
    let mut listening = listening(Mode::Command, &[(200, "open youtube")]);
    let mut clock = 0;
    let speaking = feed(&mut listening, true, 600, &mut clock);
    assert!(
        speaking.contains(&(400, Event::Likely("open youtube".into()))),
        "{speaking:?}"
    );
}

#[test]
fn speech_that_goes_on_after_a_pause_is_part_of_the_request() {
    let mut listening = listening(
        Mode::Command,
        &[(200, "open youtube"), (900, "open youtube in brave")],
    );
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    assert!(
        feed(&mut listening, false, 200, &mut clock)
            .iter()
            .all(|(_, event)| !matches!(event, Event::Final(_)))
    );
    feed(&mut listening, true, 600, &mut clock);
    let end = feed(&mut listening, false, 1400, &mut clock);
    assert_eq!(
        end.last().map(|(_, event)| event.clone()),
        Some(Event::Final("open youtube in brave".into()))
    );
}

#[test]
fn nobody_speaking_is_told_after_eight_seconds() {
    let mut listening = listening(Mode::Command, &[]);
    let mut clock = 0;
    assert_eq!(
        feed(&mut listening, false, 9000, &mut clock),
        [(8000, Event::Nothing)]
    );
    assert!(listening.is_over());
}

#[test]
fn a_soft_continuation_is_waited_for_not_cut_at_the_end() {
    let words = [
        (120, "open youtube"),
        (700, "open youtube in"),
        (900, "open youtube in brave"),
    ];
    let mut listening = listening(Mode::Command, &words);
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    feed(&mut listening, false, 100, &mut clock);
    let mut events = Vec::new();
    for _ in 0..10 {
        events.extend(listening.push(&[0.01; CHUNK], RATE, &judge));
    }
    assert!(
        events.iter().all(|event| !matches!(event, Event::Final(_))),
        "{events:?}"
    );
    feed(&mut listening, true, 200, &mut clock);
    let end = feed(&mut listening, false, 1400, &mut clock);
    assert_eq!(
        end.last().map(|(_, event)| event.clone()),
        Some(Event::Final("open youtube in brave".into()))
    );
}

#[test]
fn a_command_that_nothing_can_follow_is_not_held_for_a_soft_sound() {
    let mut listening = listening(Mode::Command, &[(120, "volume up")]);
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    feed(&mut listening, false, 40, &mut clock);
    // A breath after the words, still going on when the end is due: 100 ms of quiet is all that is waited for.
    let mut events = Vec::new();
    for _ in 0..3 {
        events.extend(listening.push(&[0.01; CHUNK], RATE, &judge));
    }
    assert!(
        events.contains(&Event::Final("volume up".into())),
        "{events:?}"
    );
}

#[test]
fn a_quiet_word_begun_just_before_the_end_is_heard_out() {
    let mut listening = listening(
        Mode::Command,
        &[(120, "open youtube"), (900, "open youtube in brave")],
    );
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    // One frame short of the 300 ms after which "open youtube" would end.
    let mut events: Vec<Event> = feed(&mut listening, false, 280, &mut clock)
        .into_iter()
        .map(|(_, event)| event)
        .collect();
    // 300 ms of a soft word, with a dip in it.
    for level in [0.01, 0.001]
        .into_iter()
        .chain(std::iter::repeat_n(0.01, 15))
    {
        events.extend(listening.push(&[level; CHUNK], RATE, &judge));
    }
    assert!(
        events.iter().all(|event| !matches!(event, Event::Final(_))),
        "{events:?}"
    );
    let end = feed(&mut listening, false, 1400, &mut clock);
    assert_eq!(
        end.last().map(|(_, event)| event.clone()),
        Some(Event::Final("open youtube in brave".into()))
    );
}

#[test]
fn a_word_taken_back_when_more_is_heard_keeps_what_follows() {
    for (before, after) in [
        (
            "set a timer for five minutes",
            "set the timer for five minutes and ten seconds",
        ),
        ("open the visual studio", "open visual studio code"),
        (
            "set the volume to fifty",
            "set the volume to fifteen percent",
        ),
        ("set volume to fifty", "set volume to fifteen percent"),
        ("open a windows terminal", "open windows terminal preview"),
        ("forget that", "do not forget that"),
        ("close No Man's Sky", "do not close No Man's Sky"),
        ("close notepad", "you shouldn't close notepad"),
        // Also after the words that a polite request opens with.
        ("please close notepad", "please do not close notepad"),
        ("could you close notepad", "could you not close notepad"),
        ("please lock my pc", "please do not lock my pc"),
        // Whatever the command engine reads past before the verb.
        (
            "I want you to close notepad",
            "I want you to not close notepad",
        ),
        (
            "hello beekeeper close notepad",
            "hello beekeeper do not close notepad",
        ),
        ("let's close notepad", "let's not close notepad"),
        ("well close notepad", "well do not close notepad"),
        (
            "set a timer for a minute",
            "set a timer for one minute and ten seconds",
        ),
        (
            "set a timer for an hour",
            "set a timer for one hour and ten minutes",
        ),
    ] {
        let mut listening = listening(Mode::Command, &[(120, before), (700, after)]);
        let mut clock = 0;
        feed(&mut listening, true, 600, &mut clock);
        feed(&mut listening, false, 100, &mut clock);
        for _ in 0..8 {
            listening.push(&[0.01; CHUNK], RATE, &judge);
        }
        let end = feed(&mut listening, false, 3000, &mut clock);
        assert_eq!(
            end.last().map(|(_, event)| event.clone()),
            Some(Event::Final(after.into()))
        );
    }
}

#[test]
fn a_reading_that_is_no_longer_reading_leaves_the_words() {
    // "a" is one minute and "a m" the morning; an article alone says nothing to go on from.
    for (before, after) in [
        ("set a timer for a minute", "set a timer for five minute"),
        ("set an alarm at 7 a m", "set an alarm at 7 p m"),
        ("the", "open chrome"),
        // A longer re-reading does not change a quantity, a time of day or what is closed.
        (
            "set a timer for a minute",
            "set a timer for five minute please",
        ),
        ("set an alarm at 7 a m", "set an alarm at 7 p m please"),
        ("close notepad now", "close chrome now please"),
        ("close notepad now", "close notes now please"),
        // Noise that holds a "no" is still noise.
        ("turn it up", "no pan you too"),
        (
            "set a timer for fifty minutes",
            "set a timer for five minutes and fifteen seconds please",
        ),
        ("please close notepad now", "please close notes now please"),
        ("shut down notepad now", "shut down notes now please"),
        ("please terminate notepad", "please terminate notion please"),
        (
            "please terminate chrome",
            "please terminate chromium thanks",
        ),
        (
            "stop timer for fifteen minutes",
            "stop timer for fifty minutes please",
        ),
        (
            "set a timer for fifteen minutes",
            "set a timer for minutes and fifty seconds",
        ),
        ("set a timer for an h", "set a timer for five h please"),
        ("set a timer for an hr", "set a timer for five hr please"),
        ("set a timer for an hrs", "set a timer for five hrs please"),
        ("set a timer for a s", "set a timer for five s please"),
        // Open text and what cannot be taken back only go on.
        ("search for cats", "search for catalogs please"),
        // A "no" inside a name negates nothing.
        ("close notepad", "close No Man's Sky"),
        ("close chrome please", "close don't starve please"),
        // A second reading may not turn other words into closing, locking or stopping.
        ("clock notepad please", "close notepad please thanks"),
        // A "not" in a reason said beside the command negates nothing.
        ("clock notepad please", "I'm not busy, close notepad please"),
        ("close chrome", "I'm not busy, close notepad"),
        ("local my pc please", "lock my pc please thanks"),
        ("store the timer please", "stop the timer please thanks"),
        // Whatever verb cancels, and however it is split.
        (
            "abort timer for fifteen minutes",
            "abort timer for fifty minutes please",
        ),
        (
            "turn the fifteen minute timer off",
            "turn the fifty minute timer off please",
        ),
        (
            "discuss my running timer",
            "discard my running timer please",
        ),
    ] {
        let mut listening = listening(Mode::Command, &[(120, before), (700, after)]);
        let mut clock = 0;
        feed(&mut listening, true, 600, &mut clock);
        feed(&mut listening, false, 100, &mut clock);
        for _ in 0..8 {
            listening.push(&[0.01; CHUNK], RATE, &judge);
        }
        let end = feed(&mut listening, false, 3000, &mut clock);
        assert_eq!(
            end.last().map(|(_, event)| event.clone()),
            Some(Event::Final(before.into()))
        );
    }
}

#[test]
fn a_dictation_keeps_what_is_heard_better_though_it_holds_a_command_word() {
    // A dictation only types the words: "sleep" holds nothing back.
    let after = "I like to sleep earlier every day";
    let mut listening = listening(
        Mode::Dictation,
        &[(120, "I like to sleep early"), (700, after)],
    );
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    feed(&mut listening, false, 400, &mut clock);
    let mut events = Vec::new();
    for _ in 0..8 {
        events.extend(listening.push(&[0.01; CHUNK], RATE, &judge));
    }
    events.extend(
        feed(&mut listening, false, 1000, &mut clock)
            .into_iter()
            .map(|(_, event)| event),
    );
    assert!(events.contains(&Event::Final(after.into())), "{events:?}");
}

#[test]
fn a_click_or_breath_after_a_flush_leaves_the_words_as_they_were() {
    for (chunks, rereads) in [(1, 0), (3, 1)] {
        let resets = Rc::new(Cell::new(0));
        let script = Script {
            words: vec![(120, "volume up"), (220, "volume app")],
            resets: Rc::clone(&resets),
            ..Script::default()
        };
        let mut listening = Listening::new(Mode::Command, script);
        let mut clock = 0;
        feed(&mut listening, true, 200, &mut clock);
        feed(&mut listening, false, 60, &mut clock);
        let mut events = Vec::new();
        for _ in 0..chunks {
            events.extend(listening.push(&[0.01; CHUNK], RATE, &judge));
        }
        events.extend(
            feed(&mut listening, false, 200, &mut clock)
                .into_iter()
                .map(|(_, event)| event),
        );
        assert!(
            events.contains(&Event::Final("volume up".into())),
            "{events:?}"
        );
        assert_eq!(resets.get(), rereads, "{chunks} chunks");
    }
}

#[test]
fn a_word_too_short_or_soft_to_count_as_going_on_is_still_read() {
    let words = [(120, "turn the light"), (300, "turn the light off")];
    for amplitude in [0.1, 0.01] {
        let mut listening = listening(Mode::Command, &words);
        let mut clock = 0;
        feed(&mut listening, true, 200, &mut clock);
        feed(&mut listening, false, 100, &mut clock);
        for _ in 0..5 {
            listening.push(&[amplitude; CHUNK], RATE, &judge);
            listening.push(&[0.001; CHUNK], RATE, &judge);
        }
        assert_eq!(
            listening.finish(RATE).last(),
            Some(&Event::Final("turn the light off".into())),
            "{amplitude}"
        );
    }
}

#[test]
fn words_without_speech_are_nothing_after_eight_seconds() {
    // What a recogniser makes of a quiet room is not acted on.
    let mut listening = listening(Mode::Command, &[(0, "the")]);
    let mut clock = 0;
    let events = feed(&mut listening, false, 9000, &mut clock);
    assert_eq!(events.last(), Some(&(8000, Event::Nothing)), "{events:?}");
}

#[test]
fn words_that_begin_as_the_wait_runs_out_are_not_cut_off() {
    let mut listening = listening(Mode::Command, &[]);
    let mut clock = 0;
    assert!(feed(&mut listening, false, 7800, &mut clock).is_empty());
    assert!(feed(&mut listening, true, 300, &mut clock).is_empty());
    // A breath between two words is no end.
    let breath = feed(&mut listening, false, 500, &mut clock);
    assert!(
        breath.iter().all(|(_, event)| *event != Event::Nothing),
        "{breath:?}"
    );
    let end = feed(&mut listening, false, 300, &mut clock);
    assert_eq!(end.last().map(|(_, event)| event), Some(&Event::Nothing));
}

#[test]
fn a_room_that_never_goes_quiet_still_ends_the_listening() {
    let mut listening = listening(Mode::Command, &[]);
    let mut events = Vec::new();
    for at in 0..800 {
        // Ever louder, so that the noise floor never catches up with it.
        let amplitude = 0.015 * (at as f32 * 0.005).exp();
        events.extend(listening.push(&[amplitude; CHUNK], RATE, &judge));
    }
    assert!(listening.is_over());
    assert_eq!(events.last(), Some(&Event::Nothing));
}

#[test]
fn push_to_talk_ends_only_when_the_key_is_let_go() {
    let mut listening = listening(Mode::Held, &[(200, "volume up")]);
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    assert!(
        feed(&mut listening, false, 3000, &mut clock)
            .iter()
            .all(|(_, event)| !matches!(event, Event::Final(_)))
    );
    assert_eq!(
        listening.finish(RATE).last(),
        Some(&Event::Final("volume up".into()))
    );
}

#[test]
fn words_that_stand_end_the_request_in_a_room_that_is_never_quiet() {
    let mut listening = listening(Mode::Command, &[(200, "volume up")]);
    let mut clock = 0;
    let events = feed(&mut listening, true, 2000, &mut clock);
    assert!(
        events.contains(&(900, Event::Final("volume up".into()))),
        "{events:?}"
    );
}

#[test]
fn audio_longer_than_whisper_takes_is_not_read_again_in_part() {
    let second = vec![0.1; RATE as usize];
    let mut recorded = Recorded::default();
    // A long quiet before the first words is not counted against them.
    for _ in 0..40 {
        recorded.push(&second, RATE);
    }
    recorded.worded();
    for _ in 0..20 {
        recorded.push(&second, RATE);
    }
    assert_eq!(
        recorded.take(RATE).map(|a| a.len()),
        Some(23 * RATE as usize)
    );
    recorded.worded();
    for _ in 0..45 {
        recorded.push(&second, RATE);
    }
    assert_eq!(recorded.take(RATE), None);
}

#[test]
fn words_that_the_request_would_be_read_as_are_judged_as_that_command() {
    let habits = Habits::default();
    let judged = |words: &str| {
        beekeeper_core::listening::judge(Mode::Command, words, 0, &chrono::Utc, &habits, &[])
    };
    for (words, like) in [
        ("lower the sound", "volume down"),
        ("music chalu karo", "play music"),
        ("awaaz badhao", "volume up"),
    ] {
        assert_eq!(judged(words), judged(like), "{words}");
    }
    assert_eq!(judged("lower the sound"), (Pace::Now, true));
}

#[test]
fn a_habit_does_not_hurry_what_more_may_follow() {
    let rows: Vec<Value> = [
        "what time is it",
        "take a screenshot",
        "lock my pc",
        "open notepad",
    ]
    .iter()
    .flat_map(|text| std::iter::repeat_n(json!({ "commandId": "x", "text": text }), 3))
    .collect();
    let habits = Habits::learn(&rows);
    let paced = |words: &str| {
        beekeeper_core::listening::judge(Mode::Command, words, 0, &chrono::Utc, &habits, &[]).0
    };
    for words in ["what time is it", "take a screenshot", "lock my pc"] {
        assert_eq!(paced(words), Pace::Soon, "{words}");
    }
    assert_eq!(paced("open notepad"), Pace::Now);
}

#[test]
fn opening_an_app_ends_at_once_only_when_no_longer_name_goes_on_from_it() {
    let apps: Vec<InstalledApp> = [
        "Notepad",
        "Visual Studio",
        "Visual Studio Code",
        "Paint",
        "Paint 3D",
        "YouTube",
    ]
    .iter()
    .map(|name| InstalledApp::new(*name, AppKind::Shortcut, *name))
    .collect();
    let habits = Habits::default();
    let paced = |words: &str, apps: &[InstalledApp]| {
        beekeeper_core::listening::judge(Mode::Command, words, 0, &chrono::Utc, &habits, apps).0
    };
    for words in [
        "open notepad",
        "open visual studio code",
        "Open the Notepad app.",
    ] {
        assert_eq!(paced(words, &apps), Pace::Now, "{words}");
    }
    // "… code", "… 3D", "… in Brave" may follow, and an app that is not there may be a longer name's start.
    for words in [
        "open visual studio",
        "open paint",
        "open youtube",
        "open calculator",
    ] {
        assert_eq!(paced(words, &apps), Pace::Soon, "{words}");
    }
    let plus = InstalledApp::new("Notepad++", AppKind::Shortcut, "npp");
    assert_eq!(paced("open notepad", &[apps[0].clone(), plus]), Pace::Soon);
    // A site said as an app is still the site: "… in Brave" may follow.
    for words in ["Open the YouTube app.", "open youtube app"] {
        assert_eq!(paced(words, &apps), Pace::Soon, "{words}");
    }
}

#[test]
fn audio_is_brought_to_16_khz_for_whisper() {
    let samples: Vec<f32> = (0..48).map(|i| (i % 3) as f32).collect();
    let out = to_16k(&samples, 48_000);
    assert_eq!(out.len(), 16);
    assert!(out.iter().all(|&s| (s - 1.0).abs() < 1e-6), "{out:?}");
    assert_eq!(to_16k(&[0.5; 441], 44_100).len(), 160);
}

#[test]
fn a_feed_keeps_at_most_half_a_minute_waiting() {
    let (mut page, audio) = page_feed();
    page.push(&vec![0.5; 16_000 * 40]);
    let chunks = lengths(&audio);
    assert_eq!(chunks.len(), 1500);
    assert!(chunks.iter().all(|&length| length == 320));
}

#[test]
fn a_feed_gives_whole_pieces_however_its_audio_is_cut() {
    let (mut page, audio) = page_feed();
    for piece in [1, 319, 321, 100] {
        page.push(&vec![0.5; piece]);
    }
    // 741 samples: two pieces of 20 ms, and the rest waits for what comes next.
    assert_eq!(lengths(&audio), [320, 320]);
}

fn lengths(audio: &Receiver<Audio>) -> Vec<usize> {
    audio
        .try_iter()
        .map(|heard| match heard {
            Audio::Chunk(chunk) => chunk.len(),
            Audio::Lost(why) => panic!("{why}"),
        })
        .collect()
}

#[test]
fn a_dictation_goes_on_phrase_after_phrase() {
    let mut listening = listening(Mode::Dictation, &[(200, "dear all")]);
    let mut clock = 0;
    feed(&mut listening, true, 600, &mut clock);
    let events = feed(&mut listening, false, 1000, &mut clock);
    assert!(
        events.contains(&(1100, Event::Final("dear all".into()))),
        "{events:?}"
    );
    assert!(!listening.is_over());
}
