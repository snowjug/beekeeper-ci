//! How long the end of a request is waited for, as the real command parser reads it.

use beekeeper_core::commands::{Context, parse};
use beekeeper_core::pace::{Pace, pace};
use serde_json::Value;

fn paced(text: &str) -> Pace {
    let context = Context {
        now: 1_766_566_800_000,
        zone: &chrono::Utc,
        heard: true,
        turns: &[],
    };
    match parse(text, &context) {
        Some(intent) => pace(text, Some(intent.id), &intent.slots),
        None => pace(text, None, &Value::Null),
    }
}

#[test]
fn a_complete_step_acts_as_soon_as_the_speaker_stops() {
    for text in [
        "volume up",
        "volume down",
        "mute",
        "pause",
        "next song",
        "brightness up",
        "open youtube in brave browser",
        "open youtube in chrome",
    ] {
        assert_eq!(paced(text), Pace::Now, "{text}");
    }
}

#[test]
fn what_may_go_on_waits_a_moment() {
    for text in [
        "open notepad",
        "open youtube",
        // "… in London", "… of this window", a "lock" that goes on: a breath must not cut them.
        "What time is it?",
        "take a screenshot",
        "lock",
        "lock my pc",
        "set volume to fifty",
        "set a timer for five minutes",
        "what time is it in london",
        "play despacito on youtube",
    ] {
        assert_eq!(paced(text), Pace::Soon, "{text}");
    }
}

#[test]
fn a_spoken_search_acts_almost_as_soon_as_the_speaker_stops() {
    for text in [
        "search for cats",
        "google banana bread recipe",
        "look up the weather in pune",
    ] {
        assert_eq!(paced(text), Pace::Search, "{text}");
    }
    // "… laptop", "… pharmacy": these words ask for more.
    for text in ["search for the best", "google the nearest"] {
        assert_eq!(paced(text), Pace::Later, "{text}");
    }
}

#[test]
fn open_text_and_destructive_commands_are_never_early() {
    for text in [
        "take a note buy milk",
        "remind me to call mom at five",
        "close this window",
        "close notepad",
        "shut down",
        "why is the sky blue",
    ] {
        assert_eq!(paced(text), Pace::Later, "{text}");
    }
}

#[test]
fn small_words_that_end_a_request_do_not_dangle() {
    for text in [
        "copy that",
        "repeat that",
        "turn wifi on",
        "open notepad please",
    ] {
        assert_ne!(paced(text), Pace::Unfinished, "{text}");
    }
}

#[test]
fn words_that_need_more_are_waited_for_longest() {
    for text in ["open", "open youtube in", "set a timer for", "search", ""] {
        assert_eq!(paced(text), Pace::Unfinished, "{text:?}");
    }
}
