//! The user's keys in Windows' Credential Manager, and the Electron app's keys brought into it with real DPAPI. Only on a
//! CI machine (`GITHUB_ACTIONS`): elsewhere the store is the user's own.
#![cfg(windows)]

use std::fs;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use beekeeper_platform::keys::KeyStore;
use beekeeper_platform::seal::{seal, unseal};
use serde_json::json;

/// The store, which on Windows keeps nothing in the folder; none off CI.
fn store() -> Option<KeyStore> {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("Only on a CI machine: it writes to the Credential Manager.");
        return None;
    }
    Some(KeyStore::new(std::env::temp_dir()))
}

#[test]
fn windows_keeps_a_key_for_the_origin_it_was_saved_for() {
    let Some(keys) = store() else { return };
    let name = format!("llm:ci-kept-{}", std::process::id());
    let address = "https://api.openai.com/v1";
    keys.set(&name, address, "sk-first").unwrap();
    keys.set(&name, address, "sk-second").unwrap();
    let kept = keys.get(&name, "https://API.openai.com:443/v2");
    let elsewhere = keys.get(&name, "https://other.example/v1");
    keys.remove(&name).unwrap();
    assert_eq!(kept.as_deref(), Some("sk-second"));
    assert_eq!(elsewhere, None);
    assert_eq!(keys.get(&name, address), None);
    keys.remove(&name).unwrap();
}

/// The Electron app's key as `safeStorage` leaves it: AES-GCM under a key that DPAPI seals for the user.
#[test]
fn the_old_apps_key_is_opened_by_windows_and_kept() {
    let Some(keys) = store() else { return };
    let old = std::env::temp_dir().join(format!("bk-old-keys-{}", std::process::id()));
    fs::create_dir_all(&old).unwrap();
    let id = format!("ci-old-{}", std::process::id());
    let name = format!("llm:{id}");
    // "sk-from-electron", sealed with the key 00..1f (core's electron_keys test).
    let sealed = "djEwAAECAwQFBgcICQoLNGn7fbeKrzboLfLoxZsXA1V71TlmswMlDwhhLCSiQ3Q=";
    let secrets = json!({ "version": 1, "entries": { &name: sealed } });
    fs::write(old.join("secrets.json"), secrets.to_string()).unwrap();
    let mut master = b"DPAPI".to_vec();
    master.extend(seal(&(0..32).collect::<Vec<u8>>()).unwrap());
    let state = json!({ "os_crypt": { "encrypted_key": STANDARD.encode(master) } });
    fs::write(old.join("Local State"), state.to_string()).unwrap();
    let address = "https://ci.example.com/v1";
    let settings = json!({ "ai": { "llmProviders": [{ "id": id, "baseUrl": address }] } });
    let imported = keys.import_electron(&old, &settings, |sealed| unseal(sealed).ok());
    let kept = keys.get(&name, address);
    keys.remove(&name).unwrap();
    fs::remove_dir_all(old).unwrap();
    assert_eq!(imported.unwrap(), 1);
    assert_eq!(kept.as_deref(), Some("sk-from-electron"));
}
