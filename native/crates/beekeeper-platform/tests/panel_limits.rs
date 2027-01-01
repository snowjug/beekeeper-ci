//! The agents' limit files, read from a made-up profile as they are kept on a PC.

use std::fs;
use std::path::PathBuf;

use beekeeper_platform::panel::limits::{Places, Reader};

/// 2027-01-01T12:00:00Z.
const NOW: i64 = 1_798_804_800;

#[test]
fn each_agent_is_read_from_its_place_and_only_the_end_of_a_log() {
    let profile = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("panel-limits-{}", std::process::id()));
    let places = Places {
        t3: profile.join(".t3"),
        claude: profile.join(".claude.json"),
        codex: profile.join(".codex").join("sessions"),
    };
    let caches = places.t3.join("caches");
    let (yesterday, today) = (
        places.codex.join("2026/12/31"),
        places.codex.join("2027/01/01"),
    );
    for folder in [&caches, &yesterday, &today] {
        fs::create_dir_all(folder).unwrap();
    }
    let t3 = r#"{"displayName":"Antigravity","instanceId":"antigravity","usageLimits":{
        "checkedAt":"2027-01-01T11:59:00Z","windows":[{"usedPercent":7,"windowDurationMins":300}]}}"#;
    fs::write(caches.join("antigravity.json"), t3).unwrap();
    // Not a cache.
    fs::write(caches.join("other.txt"), t3.replace("Antigravity", "Other")).unwrap();
    let claude = r#"{"cachedUsageUtilization":{"fetchedAtMs":1798804500000,
        "utilization":{"five_hour":{"utilization":33}}}}"#;
    fs::write(&places.claude, claude).unwrap();
    let line = |used: u32| {
        format!(
            r#"{{"timestamp":"2027-01-01T11:00:00Z","payload":{{"rate_limits":{{"primary":{{"used_percent":{used}}}}}}}}}"#
        ) + "\n"
    };
    fs::write(yesterday.join("older.jsonl"), line(55)).unwrap();
    // The newest log's limits are more than 512 KB from its end: they are not read, and the older log's count.
    fs::write(
        today.join("newer.jsonl"),
        line(99) + &"{}\n".repeat(200_000),
    )
    .unwrap();

    let agents = Reader::new(Some(places)).agents(NOW);
    let read: Vec<_> = agents
        .iter()
        .map(|agent| (agent.name.as_str(), agent.windows[0].used))
        .collect();
    assert_eq!(
        read,
        [("Antigravity", 7.0), ("Claude", 33.0), ("Codex", 55.0)]
    );
    fs::remove_dir_all(profile).unwrap();
}
