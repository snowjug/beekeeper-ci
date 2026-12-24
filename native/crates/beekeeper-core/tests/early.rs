//! What words that are still being said may do (`commands::early`).

use beekeeper_core::commands::Context;
use beekeeper_core::commands::early::{Early, Preparation, early};
use chrono::Utc;

fn heard(partial: &str) -> Early {
    early(
        partial,
        &Context {
            now: 0,
            zone: &Utc,
            heard: true,
            turns: &[],
        },
    )
}

#[test]
fn a_whole_command_that_can_be_taken_back_acts_without_waiting() {
    for (words, command) in [
        ("volume up", "volume"),
        ("turn the volume down", "volume"),
        ("mute", "volume"),
        ("brightness up", "brightness"),
        ("next song", "media"),
        ("pause the music", "media"),
        ("what time is it", "datetime"),
        ("take a screenshot", "screenshot"),
        ("show my notes", "notes"),
        ("stop", "stop"),
    ] {
        match heard(words) {
            Early::Act(intent) => assert_eq!(intent.id, command, "{words}"),
            other => panic!("{words}: {other:?}"),
        }
    }
}

#[test]
fn words_that_may_go_on_only_prepare() {
    let site = |host: &str| Preparation::Site {
        host: host.to_string(),
        browser: None,
    };
    for (words, preparation) in [
        ("open youtube", site("www.youtube.com")),
        ("open notepad", Preparation::App("notepad".to_string())),
        ("search for bees", Preparation::Browser(None)),
        ("play lofi on youtube", Preparation::Browser(None)),
    ] {
        match heard(words) {
            Early::Prepare(found) => assert_eq!(found, preparation, "{words}"),
            other => panic!("{words}: {other:?}"),
        }
    }
}

#[test]
fn what_is_destructive_open_or_unfinished_waits_for_the_end() {
    for words in [
        "volume up by",
        "set volume to 2",
        "what time is it in tokyo",
        "pause",
        "play",
        "close notepad",
        "shut down",
        "restart my pc",
        "empty the recycle bin",
        "clear all my notes",
        "cancel all timers",
        "take a note buy milk",
        "set a timer for 5 minutes",
        "lock my pc",
        "tell me something",
        "",
    ] {
        assert!(
            matches!(heard(words), Early::Wait),
            "{words}: {:?}",
            heard(words)
        );
    }
}
