//! The file store (Linux and the other unixes): the system stores of Windows and macOS are the user's own and are not
//! written by tests.
#![cfg(all(unix, not(target_os = "macos")))]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use beekeeper_platform::keys::KeyStore;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-keys-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_key_is_sent_only_to_the_origin_it_was_saved_for() {
    let dir = folder("origin");
    let keys = KeyStore::new(dir.clone());
    keys.set("llm:openai", "https://api.openai.com/v1", "sk-test")
        .unwrap();
    keys.set("openai", "https://mine.openai.azure.com/openai/v1", "azure")
        .unwrap();
    assert_eq!(
        keys.get("llm:openai", "https://API.openai.com:443/v2")
            .as_deref(),
        Some("sk-test")
    );
    for address in [
        "https://api.openai.com.example.net/v1",
        "http://api.openai.com/v1",
        "https://api.openai.com:8443/v1",
    ] {
        assert_eq!(keys.get("llm:openai", address), None, "{address}");
    }
    let mode = fs::metadata(dir.join("keys.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    keys.remove("llm:openai").unwrap();
    keys.remove("llm:openai").unwrap();
    assert_eq!(keys.get("llm:openai", "https://api.openai.com/v1"), None);
    assert_eq!(
        keys.get("openai", "https://mine.openai.azure.com")
            .as_deref(),
        Some("azure")
    );
    fs::remove_dir_all(dir).unwrap();
}
