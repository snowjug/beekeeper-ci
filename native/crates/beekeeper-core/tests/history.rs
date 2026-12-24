//! The saved requests (`history.json`), as the Electron app keeps them.

use beekeeper_core::actions::{HistoryBook, Row, summarize};
use serde_json::json;

fn saved() -> HistoryBook {
    HistoryBook::load(
        &json!({ "version": 1, "entries": [
            { "id": "c", "at": 3, "text": "open Chrome ", "source": "voice", "commandId": "open-app",
              "summary": "Opening Chrome" },
            { "id": "b", "at": 2, "text": "open Chrome", "source": "text", "commandId": "open-app",
              "summary": "Opening Chrome", "task": { "state": "running", "steps": 2 } },
            { "id": "", "at": 1, "text": "no id", "source": "text", "commandId": null, "summary": "" },
            { "id": "x", "at": 1, "text": "odd", "source": "chip", "commandId": null, "summary": "" },
            { "id": "a", "at": 1, "text": "weather in Paris", "source": "text", "commandId": "weather",
              "summary": "Paris: 20°, Sunny" },
        ] })
        .to_string(),
    )
    .unwrap()
}

#[test]
fn a_slow_answer_does_not_become_the_latest_request() {
    let mut book = saved();
    let row = |id: &str, at: i64, text: &'static str| Row {
        id: id.to_string(),
        at,
        text,
        source: "text",
        as_one: false,
        command_id: None,
        cards: &[],
    };
    // The second request was answered before the first; the clock was set back meanwhile.
    book.add(2, row("n", 1, "mute"));
    book.add(1, row("s", 5, "define serendipity"));
    assert_eq!(book.recall(0).as_deref(), Some("mute"));
    assert_eq!(book.recall(1).as_deref(), Some("define serendipity"));
    assert_eq!(book.recall(2).as_deref(), Some("open Chrome"));
}

#[test]
fn a_history_of_the_electron_app_is_read_listed_and_recalled() {
    let book = saved();
    let (rows, total) = book.list(None, None);
    assert_eq!(total, 3, "{rows:?}");
    assert_eq!(rows[1]["task"], json!({ "state": "stopped", "steps": 2 }));
    // Every word of a search must be in the request or in what the answer said.
    let (found, _) = book.list(Some(" PARIS sunny"), None);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["id"], "a");
    assert_eq!(book.list(None, Some(1)).0.len(), 1);
    // The Up arrow counts a request repeated in a row once.
    assert_eq!(book.recall(0).as_deref(), Some("open Chrome"));
    assert_eq!(book.recall(1).as_deref(), Some("weather in Paris"));
    assert_eq!(book.recall(2), None);
    assert!(HistoryBook::load(r#"{"version":2,"entries":[]}"#).is_err());
}

#[test]
fn clearing_and_deleting_change_the_file_only_when_it_is_read() {
    let mut book = saved();
    assert!(book.unsaved().is_none());
    assert_eq!(book.remove(&["a", "gone"]).unwrap().0, 1);
    assert_eq!(book.clear(), Some(2));
    let (_, text) = book.unsaved().unwrap();
    assert_eq!(HistoryBook::load(&text).unwrap().list(None, None).1, 0);
    let mut held = HistoryBook::unreadable();
    assert_eq!(held.clear(), None);
    assert!(held.remove(&["a"]).is_none());
}

#[test]
fn a_row_says_in_one_line_what_the_first_card_says() {
    let cases = [
        (
            json!({ "kind": "status", "title": "Volume", "detail": "50%" }),
            "Volume. 50%",
        ),
        (json!({ "kind": "status", "title": "Locked" }), "Locked"),
        (
            json!({ "kind": "answer", "markdown": "Forty\n\ntwo " }),
            "Forty two",
        ),
        (
            json!({ "kind": "weather", "place": "Oslo", "current": { "temp": -2.5, "summary": "Snow" } }),
            "Oslo: -2°, Snow",
        ),
        (json!({ "kind": "timer" }), "timer"),
        (
            json!({ "kind": "text", "markdown": "no", "summary": "Said instead" }),
            "Said instead",
        ),
    ];
    for (card, line) in cases {
        assert_eq!(summarize(std::slice::from_ref(&card)), line, "{card}");
    }
    let long = json!({ "kind": "text", "markdown": "bee ".repeat(60) });
    let line = summarize(&[long]);
    assert_eq!(line.chars().count(), 120);
    assert!(line.ends_with('\u{2026}'));
    assert_eq!(summarize(&[]), "");
}
