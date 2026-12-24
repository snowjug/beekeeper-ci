//! How often Reflex is right and what it saves (the owner, 2026-12-24 09:49), over a simulated month of requests: an
//! everyday mix, the common ones far more often, a few of them sometimes going on ("… in brave"). The app learns from
//! its last 200 saved requests, as `history.json` keeps them. `--nocapture` shows the numbers.

use std::collections::VecDeque;
use std::sync::LazyLock;

use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::listening::{Mode, judge};
use beekeeper_core::pace::Pace;
use beekeeper_core::reflex::Habits;
use chrono::Utc;
use serde_json::{Value, json};

/// Each request and the longer ones that begin with it.
const REQUESTS: [(&str, &[&str]); 20] = [
    (
        "open youtube",
        &["open youtube in brave", "open youtube and play lofi"],
    ),
    ("open whatsapp", &[]),
    ("open chrome", &["open chrome and search cats"]),
    ("what's the weather", &["what's the weather in london"]),
    ("open gmail", &["open gmail in brave"]),
    ("open spotify", &["open spotify and set volume to 30"]),
    ("what time is it", &["what time is it in tokyo"]),
    ("open notepad", &["open notepad and take a screenshot"]),
    ("open instagram", &[]),
    ("open calculator", &[]),
    ("play lofi on youtube", &["play lofi on youtube in brave"]),
    ("open github", &[]),
    ("lock the pc", &[]),
    ("open word", &[]),
    (
        "set a timer for 5 minutes",
        &["set a timer for 5 minutes and mute"],
    ),
    ("take a screenshot", &["take a screenshot and open paint"]),
    ("open google", &["open google and go to youtube"]),
    ("brightness 50", &[]),
    ("open vs code", &[]),
    ("open downloads", &[]),
];
/// How often a request that can go on does.
const GOES_ON: f64 = 0.15;
const SAID: usize = 600;
const KEPT: usize = 200;

struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Zipf: the second is asked half as often as the first, the third a third as often.
    fn request(&mut self) -> String {
        let total: f64 = (1..=REQUESTS.len()).map(|rank| 1.0 / rank as f64).sum();
        let mut left = self.next() * total;
        let mut at = 0;
        while left > 1.0 / (at + 1) as f64 && at + 1 < REQUESTS.len() {
            left -= 1.0 / (at + 1) as f64;
            at += 1;
        }
        let (short, longer) = REQUESTS[at];
        if !longer.is_empty() && self.next() < GOES_ON {
            let pick = (self.next() * longer.len() as f64) as usize;
            longer[pick.min(longer.len() - 1)].to_string()
        } else {
            short.to_string()
        }
    }
}

/// Whether a habit makes these words end at once that would have waited, with the usual apps installed (an app that no
/// other name goes on from ends at once without one).
fn hurried(words: &str, habits: &Habits) -> bool {
    static APPS: LazyLock<Vec<InstalledApp>> = LazyLock::new(|| {
        [
            "Google Chrome",
            "Notepad",
            "Calculator",
            "Word",
            "Spotify",
            "Visual Studio Code",
            "Visual Studio 2022",
            "WhatsApp",
            "Instagram",
        ]
        .map(|name| InstalledApp::new(name, AppKind::Shortcut, "app.lnk"))
        .to_vec()
    });
    let now = 1_781_519_400_000;
    let pace = |habits: &Habits| judge(Mode::Command, words, now, &Utc, habits, &APPS).0;
    pace(&Habits::default()) == Pace::Soon && pace(habits) == Pace::Now
}

#[test]
fn reflex_ends_habitual_requests_sooner_and_rarely_cuts_one_short() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut history: VecDeque<Value> = VecDeque::new();
    let (mut sooner, mut cut) = (0, 0);
    for _ in 0..SAID {
        let said = random.request();
        let rows: Vec<Value> = history.iter().cloned().collect();
        let habits = Habits::learn(&rows);
        let words: Vec<&str> = said.split(' ').collect();
        // A pause after any of its words would end it there.
        if (1..words.len()).any(|end| hurried(&words[..end].join(" "), &habits)) {
            cut += 1;
        } else if hurried(&said, &habits) {
            sooner += 1;
        }
        history.push_front(json!({ "text": said, "commandId": "any" }));
        history.truncate(KEPT);
    }
    let share = |count: usize| count as f64 * 100.0 / SAID as f64;
    println!(
        "of {SAID} requests: {sooner} ended sooner ({:.1}%), {cut} could be cut short ({:.1}%)",
        share(sooner),
        share(cut)
    );
    // Right at least nine times in ten of those it hurries (apps that end at once anyway aside), and worth having.
    assert!(sooner >= 9 * cut, "{sooner} sooner, {cut} cut short");
    assert!(share(sooner) >= 10.0, "{sooner}");
}
