use beekeeper_core::arrange::{State, Window};
use beekeeper_core::focus::{Focus, Keeping, Notice, Reason, Refusal, keep};

const NOW: i64 = 1_781_519_400_000;
const MINUTE: i64 = 60_000;

fn window(id: u64, app: &str, state: State) -> Window {
    Window {
        id,
        pid: 100,
        app: app.into(),
        state,
        ..Window::default()
    }
}

#[test]
fn only_the_named_programs_are_minimized_and_a_window_brought_back_is_left() {
    let mut focus = Focus::default();
    focus
        .start(NOW, None, vec!["Slack.exe".into()], true)
        .unwrap();
    let mut desktop = vec![
        window(1, "slack", State::Normal),
        window(2, "notepad", State::Normal),
        // Put away before focus began: the person's.
        window(3, "slack", State::Minimized),
    ];
    assert_eq!(focus.to_minimize(&desktop), [(1, 100)]);
    desktop[0].state = State::Minimized;
    assert!(focus.to_minimize(&desktop).is_empty());
    // Brought back by the person, and the one that was away too: both are left alone.
    desktop[0].state = State::Normal;
    desktop[2].state = State::Normal;
    assert!(focus.to_minimize(&desktop).is_empty());
    // A new window of the program is put away.
    desktop.push(window(4, "SLACK", State::Maximized));
    assert_eq!(focus.to_minimize(&desktop), [(4, 100)]);
    // Out of sight (another desktop, hidden) and back: the one brought back stays.
    assert!(focus.to_minimize(&desktop[3..]).is_empty());
    assert!(focus.to_minimize(&desktop).is_empty());
    // Arranging windows is turned off, or a stop: nothing more.
    focus.keeping(false, true);
    assert_eq!(focus.view().unwrap().keeping, Keeping::WindowsOff);
    desktop.push(window(5, "slack", State::Normal));
    assert!(focus.to_minimize(&desktop).is_empty());
    focus.keeping(true, true);
    assert!(focus.stop_keeping());
    assert!(focus.to_minimize(&desktop).is_empty());
    assert!(!focus.stop_keeping());
}

#[test]
fn a_focus_tells_of_its_last_minute_once_and_ends_by_itself() {
    let mut focus = Focus::default();
    assert_eq!(
        focus.start(NOW, Some(MINUTE - 1), Vec::new(), true),
        Err(Refusal::Short)
    );
    assert_eq!(
        focus.start(NOW, Some(9 * 60 * MINUTE), Vec::new(), true),
        Err(Refusal::Long)
    );
    let (view, restarted) = focus
        .start(NOW, Some(5 * MINUTE), Vec::new(), true)
        .unwrap();
    assert!(!restarted);
    assert_eq!(view.keeping, Keeping::None);
    assert_eq!(focus.tick(NOW + 3 * MINUTE, None, false), None);
    assert!(focus.hold());
    assert_eq!(
        focus.tick(NOW + 4 * MINUTE, None, false),
        Some(Notice::OneMinuteLeft)
    );
    assert_eq!(focus.tick(NOW + 4 * MINUTE + 1, None, false), None);
    assert_eq!(focus.extend(NOW, 9 * 60 * MINUTE), Err(Refusal::Long));
    let Some(Notice::Ended(ended)) = focus.tick(NOW + 5 * MINUTE, None, false) else {
        panic!("it ends at its time");
    };
    assert_eq!(
        (ended.reason, ended.ran_ms, ended.held, ended.private),
        (Reason::Timer, 5 * MINUTE, 1, false)
    );
    assert!(focus.view().is_none() && !focus.hold());
    assert_eq!(focus.extend(NOW, MINUTE), Err(Refusal::NotOn));

    // A switch or read-only mode ends it, and a private session makes it private: no warning after it either.
    focus
        .start(NOW, Some(3 * MINUTE), Vec::new(), true)
        .unwrap();
    assert_eq!(focus.tick(NOW + MINUTE, None, true), None);
    assert_eq!(focus.tick(NOW + 2 * MINUTE, None, false), None);
    let Some(Notice::Ended(ended)) = focus.tick(NOW + 2 * MINUTE, Some(Reason::ReadOnly), false)
    else {
        panic!("read-only mode ends it");
    };
    assert_eq!((ended.reason, ended.private), (Reason::ReadOnly, true));
}

#[test]
fn a_window_that_did_not_go_is_asked_again_and_not_taken_for_one_brought_back() {
    let mut focus = Focus::default();
    focus
        .start(NOW, None, vec!["slack.exe".into()], true)
        .unwrap();
    // "slack .exe" and "slack.exe.exe" are other programs, whose names the system gives without the last ".exe".
    let desktop = [
        window(1, "Slack", State::Normal),
        window(2, "slack ", State::Normal),
        window(3, "slack.exe.exe", State::Normal),
    ];
    for _ in 0..3 {
        assert_eq!(focus.to_minimize(&desktop), [(1, 100)]);
        focus.not_minimized((1, 100));
    }
    // Left to the person after three tries.
    assert!(focus.to_minimize(&desktop).is_empty());
}

#[test]
fn windows_are_minimized_only_while_focus_may() {
    let mut focus = Focus::default();
    assert_eq!(focus.keeping_of(), None);
    focus.start(NOW, None, vec!["slack".into()], true).unwrap();
    let kept = focus.keeping_of();
    let done = std::cell::Cell::new(0);
    let windows = [(1, 100), (2, 100), (3, 100)];
    // A stop comes while the first is minimized.
    let minimized = keep(
        &windows,
        || focus.keeping_of() == kept && done.get() == 0,
        |_| {
            done.set(done.get() + 1);
            true
        },
    );
    assert_eq!((minimized, done.get()), (1, 1));
    assert!(focus.stop_keeping());
    assert_eq!(focus.keeping_of(), None);
    // Another focus is not the one the list was made for.
    focus.start(NOW, None, vec!["slack".into()], true).unwrap();
    assert_ne!(focus.keeping_of(), kept);
}
