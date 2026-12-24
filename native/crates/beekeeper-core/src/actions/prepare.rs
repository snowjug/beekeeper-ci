//! What words that are still being said will need, got ready before they end (the owner, 2026-12-24 09:46): nothing is
//! done, shown or kept, and nothing is fetched that the words do not name.

use serde_json::Value;

use super::{Machine, weather};
use crate::commands::{Context, natural::understand_naturally};

/// Below this a reading of half-said words is a guess.
const SURE: f64 = 0.9;

/// Gets ready what these words so far will need. Safe to call again and again as more is heard.
pub fn prepare(words: &str, settings: &Value, machine: &Machine) {
    let context = Context {
        now: machine.now,
        zone: machine.zone,
        heard: true,
        turns: &[],
    };
    let Some(intent) = understand_naturally(words, &context).0 else {
        return;
    };
    // The forecast is what takes a moment; a briefing reads it too.
    if matches!(intent.id, "weather" | "briefing") && intent.score >= SURE {
        let run = machine.run(&context, machine.read_only_now, settings);
        weather::prefetch(&run, &intent.slots);
    }
}
