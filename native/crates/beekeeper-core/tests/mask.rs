//! What is hidden of a text is what the Electron app hides (generated cases of `src/main/guardian/mask.ts`).

use std::collections::BTreeMap;
use std::time::Instant;

use beekeeper_core::mask::{
    describe_hidden, hide_joined, hide_lines, hide_picture, hide_sensitive,
    hide_sensitive_keeping_lines, lines_of_split_values, lines_of_wrapped_values,
};
use serde::Deserialize;

/// A string of the cases: one that has the shape of a token is kept in pieces.
#[derive(Deserialize)]
#[serde(untagged)]
enum Text {
    Whole(String),
    Pieces(Vec<String>),
}

impl Text {
    fn join(&self) -> String {
        match self {
            Self::Whole(text) => text.clone(),
            Self::Pieces(pieces) => pieces.concat(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    input: Text,
    text: Text,
    count: usize,
    hidden: BTreeMap<String, usize>,
    keeping_lines: Option<Text>,
}

#[derive(Deserialize)]
struct Lines {
    lines: Vec<Text>,
    from: usize,
    shown: Vec<Text>,
    split: Vec<usize>,
    wrapped: Vec<usize>,
}

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
    said: Vec<(BTreeMap<String, usize>, String)>,
    pictures: Vec<(Text, Text, Text)>,
    lines: Vec<Lines>,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("../generated/mask-cases.json")).unwrap()
}

/// Fails with the first few of what differs.
fn none_of<T: std::fmt::Debug>(wrong: &[T], of: usize) {
    assert!(
        wrong.is_empty(),
        "{} of {of} differ, such as {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

#[test]
fn texts_are_masked_as_the_app_masks_them() {
    let cases = cases().cases;
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|case| {
            let (input, text) = (case.input.join(), case.text.join());
            let keeping = case
                .keeping_lines
                .as_ref()
                .map_or_else(|| text.clone(), Text::join);
            let got = hide_sensitive(&input);
            let got_keeping = hide_sensitive_keeping_lines(&input).text;
            let counts: BTreeMap<String, usize> = got
                .hidden
                .iter()
                .map(|(kind, count)| ((*kind).to_string(), *count))
                .collect();
            let same = got.text == text
                && got.count == case.count
                && counts == case.hidden
                && got_keeping == keeping;
            (!same).then_some((input, text, case.hidden.clone(), got, got_keeping))
        })
        .collect();
    none_of(&wrong, cases.len());
}

#[test]
fn pictures_lines_and_counts_are_told_as_the_app_tells_them() {
    let cases = cases();
    let wrong: Vec<_> = cases
        .pictures
        .iter()
        .map(|(input, joined, picture)| (input.join(), joined.join(), picture.join()))
        .filter(|(input, joined, picture)| {
            hide_joined(input) != *joined || hide_picture(input) != *picture
        })
        .collect();
    none_of(&wrong, cases.pictures.len());

    let wrong: Vec<_> = cases
        .lines
        .iter()
        .filter_map(|case| {
            let lines: Vec<String> = case.lines.iter().map(Text::join).collect();
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let shown: Vec<String> = case.shown.iter().map(Text::join).collect();
            let got = (
                hide_lines(&lines, case.from),
                Vec::from_iter(lines_of_split_values(&lines)),
                Vec::from_iter(lines_of_wrapped_values(&lines, |_| true)),
            );
            let app = (shown, case.split.clone(), case.wrapped.clone());
            (got != app).then_some((lines.join("\n"), case.from, app, got))
        })
        .collect();
    none_of(&wrong, cases.lines.len());

    for (hidden, said) in &cases.said {
        let hidden = hidden
            .iter()
            .map(|(kind, count)| (&*kind.clone().leak(), *count))
            .collect();
        assert_eq!(&describe_hidden(&hidden), said);
    }
}

/// Every text is read to its end, however long, in time that grows with it: nothing gives up and leaves a value.
#[test]
fn long_texts_are_read_to_their_end_in_time() {
    let dashes = "-".repeat(5);
    let begin = format!("{dashes}BEGIN PRIVATE KEY{dashes}");
    let long = "a1".repeat(600_000);
    let wide = " ".repeat(1_200_000);
    let headers = "a: b\n".repeat(200_000);
    for (text, masked) in [
        (format!("password: {long}"), "password: [password hidden]"),
        (
            format!("password: \"{long}"),
            "password: \"[password hidden]",
        ),
        (format!("seed phrase: {long}"), "seed phrase: [key hidden]"),
        (
            format!("the password is {long}"),
            "the password is [password hidden]",
        ),
        (format!("é Bearer {long}"), "é Bearer [key hidden]"),
        (
            format!("é Authorization:{wide}{long}"),
            "é Authorization:{wide}[key hidden]",
        ),
        (format!("é ab://u:{long}@h"), "é ab://u:[password hidden]@h"),
        (format!("é xoxb-{long}"), "é [key hidden]"),
        (format!("{begin}\n{headers}"), "[key hidden]\n"),
    ] {
        let started = Instant::now();
        let got = hide_sensitive(&text).text;
        assert!(
            got == masked.replace("{wide}", &wide),
            "{masked}: {} bytes came out",
            got.len()
        );
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
    for text in [
        "-eyJ".repeat(30_000),
        format!("x{}.eyJ", "-eyJ".repeat(30_000)),
        "password: ".repeat(20_000),
        "password:\"".repeat(19_000),
        "password:[a\"".repeat(20_000),
        "the password is \u{201c}".repeat(20_000),
        "xpassword is 12345 ".repeat(10_000),
        "seed phrase: ".repeat(14_000),
        "é xoxb-".repeat(20_000),
        "1 ".repeat(100_000),
        "1-".repeat(100_000),
        format!("{}é", "AB12".repeat(50_000)),
        begin.repeat(5_000),
        format!("{dashes}END PRIVATE KEY{dashes}\n").repeat(5_000),
        format!("x: {begin}\n").repeat(5_000),
    ] {
        let started = Instant::now();
        hide_sensitive(&text);
        assert!(
            started.elapsed().as_secs() < 20,
            "{:?} for {}…",
            started.elapsed(),
            text.chars().take(40).collect::<String>()
        );
    }
}
