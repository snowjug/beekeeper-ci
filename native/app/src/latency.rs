//! Stage times of a request, for the speed budgets: started with `BEEKEEPER_LATENCY=1`, the app prints one line per
//! stage with the milliseconds since the bar was asked for. Stage names and times only, never a word of the request.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("BEEKEEPER_LATENCY").is_some_and(|value| value == "1"))
}

/// The bar is asked for (the shortcut, the wake word, the tray): later stages count from here.
pub fn start(source: &str) {
    if on() {
        *STARTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        eprintln!("latency: start {source}");
    }
}

pub fn reached(stage: &str) {
    if on()
        && let Some(started) = *STARTED.lock().unwrap_or_else(PoisonError::into_inner)
    {
        eprintln!("latency: {stage} {}", started.elapsed().as_millis());
    }
}
