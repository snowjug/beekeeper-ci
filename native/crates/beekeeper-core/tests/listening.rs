//! When a listening ends, with a recogniser that says what a test tells it to.

use beekeeper_core::listening::{Event, Listening, Mode, Streaming, to_16k};
use beekeeper_core::pace::Pace;

const RATE: u32 = 16_000;
/// 20 ms.
const CHUNK: usize = 320;

/// Says the words whose time has come, counted in audio heard (the padding of exact zeros left out).
struct Script {
    words: Vec<(u32, &'static str)>,
    heard_ms: u32,
}

impl Streaming for Script {
    fn accept(&mut self, samples: &[f32], rate: u32) -> String {
        if samples.iter().any(|&s| s != 0.0) {
            self.heard_ms += samples.len() as u32 * 1000 / rate;
        }
        self.words
            .iter()
            .rev()
            .find(|(at, _)| *at <= self.heard_ms)
            .map_or_else(String::new, |(_, words)| (*words).to_string())
    }

    fn reset(&mut self) {
        self.words.clear();
    }
}

fn judge(words: &str) -> (Pace, bool) {
    match words {
        "volume up" => (Pace::Now, true),
        "open youtube" => (Pace::Soon, true),
        "search for cats" => (Pace::Later, true),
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
    Listening::new(
        mode,
        Script {
            words: words.to_vec(),
            heard_ms: 0,
        },
    )
}

/// How long after `said` ms of speech the request ended, and with what.
fn ended_after(words: &[(u32, &'static str)], said: u32) -> (u32, Event) {
    let mut listening = listening(Mode::Command, words);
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
fn audio_is_brought_to_16_khz_for_whisper() {
    let samples: Vec<f32> = (0..48).map(|i| (i % 3) as f32).collect();
    let out = to_16k(&samples, 48_000);
    assert_eq!(out.len(), 16);
    assert!(out.iter().all(|&s| (s - 1.0).abs() < 1e-6), "{out:?}");
    assert_eq!(to_16k(&[0.5; 441], 44_100).len(), 160);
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
