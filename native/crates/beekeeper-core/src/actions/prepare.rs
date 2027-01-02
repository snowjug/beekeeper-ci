//! What words that are still being said will need, got ready before they end (the owner, 2026-12-24 09:46): nothing is
//! done, shown or kept, and nothing is fetched that the words do not name.

use serde_json::Value;

use super::{Browser, Machine, weather};
use crate::commands::{Context, Intent, Zone, natural::understand_naturally};

/// Below this a reading of half-said words is a guess.
const SURE: f64 = 0.9;

/// What words that are still being said will need (`actions::prepare`), if anything does, so that nothing else is set up
/// for them.
pub fn to_prepare(words: &str, now: i64, zone: &dyn Zone) -> Option<Intent> {
    let context = Context {
        now,
        zone,
        heard: true,
        turns: &[],
    };
    let (intent, _) = understand_naturally(words, &context);
    intent.filter(|intent| match intent.id {
        // The forecast is what takes a moment; a briefing reads it too.
        "weather" | "briefing" => intent.score >= SURE,
        // A search opens in Chrome, which takes a moment to start (the owner, 2 January); a guess costs nothing.
        "web-search" => intent.slots.get("browser").is_none(),
        _ => false,
    })
}

/// Gets ready what these words so far will need. Safe to call again and again as more is heard.
pub fn prepare(words: &str, settings: &Value, machine: &Machine) {
    let Some(intent) = to_prepare(words, machine.now, machine.zone) else {
        return;
    };
    if intent.id == "web-search" {
        machine.platform.warm_browser(Browser::Chrome);
        return;
    }
    let context = Context {
        now: machine.now,
        zone: machine.zone,
        heard: true,
        turns: &[],
    };
    let run = machine.run(&context, machine.read_only_now, settings);
    weather::prefetch(&run, &intent.slots);
}
