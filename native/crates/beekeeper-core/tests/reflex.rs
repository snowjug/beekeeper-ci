//! Reflex: what he often asked for as it stands ends as soon as he stops.

use beekeeper_core::pace::Pace;
use beekeeper_core::reflex::Habits;
use serde_json::{Value, json};

fn habits(said: &[&str]) -> Habits {
    let rows: Vec<Value> = said
        .iter()
        .map(|text| json!({ "text": text, "commandId": "open-website" }))
        .collect();
    Habits::learn(&rows)
}

#[test]
fn a_command_said_often_as_it_stands_ends_sooner() {
    let habits = habits(&["Open YouTube.", "open youtube", "Open you tube"]);
    assert_eq!(habits.pace("open youtube", Pace::Soon), Pace::Now);
    // Open text and what can't be taken back keep their wait.
    assert_eq!(habits.pace("open youtube", Pace::Later), Pace::Later);
    assert_eq!(
        habits.pace("open youtube", Pace::Unfinished),
        Pace::Unfinished
    );
}

#[test]
fn words_said_twice_or_once_gone_on_from_are_waited_for() {
    let twice = habits(&["open youtube", "open youtube"]);
    assert_eq!(twice.pace("open youtube", Pace::Soon), Pace::Soon);
    let went_on = habits(&[
        "open youtube",
        "open youtube",
        "open youtube",
        "open youtube in brave",
    ]);
    assert_eq!(went_on.pace("open youtube", Pace::Soon), Pace::Soon);
    let unread = json!({ "text": "open youtube", "commandId": null });
    let rows = [unread.clone(), unread.clone(), unread];
    assert_eq!(
        Habits::learn(&rows).pace("open youtube", Pace::Soon),
        Pace::Soon
    );
}
