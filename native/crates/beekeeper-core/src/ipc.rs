//! Who may call and receive what, generated from `src/shared/ipc/channels.ts` (see `gen/`). The page is not trusted:
//! the bridge of the app asks here for every call and every event.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Channels {
    invoke: BTreeMap<String, Vec<String>>,
    events: BTreeMap<String, Event>,
}

#[derive(Deserialize)]
struct Event {
    roles: Vec<String>,
    backlog: bool,
}

static CHANNELS: LazyLock<Channels> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../generated/channels.json"))
        .expect("generated/channels.json is written by gen/generate.mjs")
});

/// The role of the window `label`: every pinned screenshot ("pin-3") is a "pin", any other window is named by its role.
pub fn role_of(label: &str) -> &str {
    match label.strip_prefix("pin-") {
        Some(number) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
            "pin"
        }
        _ => label,
    }
}

pub fn can_invoke(role: &str, channel: &str) -> bool {
    CHANNELS
        .invoke
        .get(channel)
        .is_some_and(|roles| roles.iter().any(|each| each == role))
}

pub fn can_receive(role: &str, channel: &str) -> bool {
    CHANNELS
        .events
        .get(channel)
        .is_some_and(|event| event.roles.iter().any(|each| each == role))
}

/// The windows besides the bar's that are kept, which hear of the settings and the look while they are there.
pub const KEPT_PAGES: [&str; 5] = ["studio", "circle", "onboarding", "settings", "dictation"];

/// The events that a window of this role receives, each with whether it is kept while no one listens yet.
pub fn events_of(role: &str) -> Vec<(&'static str, bool)> {
    CHANNELS
        .events
        .iter()
        .filter(|(_, event)| event.roles.iter().any(|each| each == role))
        .map(|(channel, event)| (channel.as_str(), event.backlog))
        .collect()
}
