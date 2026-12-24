//! What the memory refuses to keep is what the Electron app refuses (generated cases of `holdsSecret`).

use beekeeper_core::secret::holds_secret;

#[test]
fn secrets_are_the_ones_the_app_sees() {
    let cases: Vec<(Vec<String>, bool)> =
        serde_json::from_str(include_str!("../generated/secret-cases.json")).unwrap();
    let wrong: Vec<(String, bool)> = cases
        .iter()
        .map(|(pieces, app)| (pieces.concat(), *app))
        .filter(|(words, app)| holds_secret(words) != *app)
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}: {wrong:#?}",
        wrong.len(),
        cases.len()
    );
}

/// The reading is bounded on long words.
#[test]
fn long_words_are_read_in_time() {
    for long in [
        "password".repeat(4000),
        "pin ".repeat(8000),
        "eyJ-".repeat(8000),
        "a\\".repeat(16000),
    ] {
        let started = std::time::Instant::now();
        holds_secret(&long);
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
