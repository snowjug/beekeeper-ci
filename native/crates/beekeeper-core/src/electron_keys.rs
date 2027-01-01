//! The Electron app's saved keys, which the Rust app takes over: `secrets.json` holds each sealed by `safeStorage`, on
//! Windows AES-256-GCM ("v10", a 12-byte nonce, the sealed text and its tag) under a key that Windows seals for the user
//! (`os_crypt.encrypted_key` of "Local State"). Older values are sealed by Windows alone.

use aes_gcm::aead::Aead as _;
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use crate::cloud_speech::key_address;
use crate::llm::origin;

/// A key of the Electron app that this app uses, still sealed, and where it may be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    /// `openai` (Azure), `llm:<provider>`, `speech` (Azure Speech) or `elevenlabs`, as the key store names it.
    pub name: String,
    pub address: String,
    pub value: Vec<u8>,
}

/// The keys of `secrets` that this app uses: a model's for the origin that the Electron app bound it to, else for the
/// address that the settings name, and a speech key for ElevenLabs or Azure Speech's region; none without an address.
pub fn wanted(secrets: &Value, settings: &Value) -> Vec<Sealed> {
    secrets["entries"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| {
            let address = if name == "openai" || name.starts_with("llm:") {
                let bound = secrets["origins"][name].as_str();
                bound.or_else(|| address_of(name, settings))?.to_string()
            } else {
                // The Electron app binds speech keys to no address.
                key_address(name, settings)?
            };
            origin(&address)?;
            Some(Sealed {
                name: name.clone(),
                address,
                value: STANDARD.decode(value.as_str()?).ok()?,
            })
        })
        .collect()
}

fn address_of<'a>(name: &str, settings: &'a Value) -> Option<&'a str> {
    let ai = &settings["ai"];
    let address = if name == "openai" {
        ai["openAiEndpoint"].as_str()
    } else {
        let id = name.strip_prefix("llm:")?;
        ai["llmProviders"]
            .as_array()?
            .iter()
            .find(|entry| entry["id"] == id)?["baseUrl"]
            .as_str()
    };
    address.filter(|address| !address.trim().is_empty())
}

/// The AES key that "Local State" holds, still sealed by Windows (without its "DPAPI" mark).
pub fn sealed_master_key(local_state: &Value) -> Option<Vec<u8>> {
    let key = local_state["os_crypt"]["encrypted_key"].as_str()?;
    let blob = STANDARD.decode(key).ok()?;
    blob.strip_prefix(b"DPAPI").map(<[u8]>::to_vec)
}

/// What a "v10" value holds, opened with the AES `key`; none for another form or another key.
pub fn open(key: &[u8], value: &[u8]) -> Option<String> {
    let sealed = value.strip_prefix(b"v10")?;
    String::from_utf8(open_bytes(key, sealed)?).ok()
}

/// `plain` sealed with the AES `key` (AES-256-GCM) under `nonce`, which is never to be used twice with it: the nonce,
/// then the sealed bytes.
pub fn seal_bytes(key: &[u8], nonce: [u8; 12], plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let mut sealed = nonce.to_vec();
    sealed.extend(cipher.encrypt(Nonce::from_slice(&nonce), plain).ok()?);
    Some(sealed)
}

/// What `seal_bytes` sealed with `key`; none for another key or a changed byte.
pub fn open_bytes(key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, text) = sealed.split_at_checked(12)?;
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    cipher.decrypt(Nonce::from_slice(nonce), text).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_value_that_electron_sealed_is_opened_with_its_key() {
        // Sealed with Node's AES-256-GCM: key 00..1f, nonce 00..0b.
        let value = STANDARD
            .decode("djEwAAECAwQFBgcICQoLNGn7fbeKrzboLfLoxZsXA1V71TlmswMlDwhhLCSiQ3Q=")
            .unwrap();
        let key: Vec<u8> = (0..32).collect();
        assert_eq!(open(&key, &value).as_deref(), Some("sk-from-electron"));
        assert_eq!(open(&[9; 32], &value), None);
        assert_eq!(open(&key, b"v10short"), None);
        assert_eq!(open(&key, b"v11anything at all"), None);
        let state = json!({ "os_crypt": { "encrypted_key": STANDARD.encode(b"DPAPIsealed") } });
        assert_eq!(sealed_master_key(&state), Some(b"sealed".to_vec()));
        assert_eq!(sealed_master_key(&json!({})), None);
    }

    #[test]
    fn each_key_is_taken_for_its_address() {
        let secrets = json!({ "version": 1,
            "entries": { "openai": "YQ==", "llm:mine": "Yg==", "llm:gone": "Yw==", "speech": "ZA==" },
            "origins": { "openai": "https://old.openai.azure.com" } });
        let settings = json!({ "ai": { "openAiEndpoint": "https://new.openai.azure.com/",
            "llmProviders": [{ "id": "mine", "baseUrl": "https://models.example/v1" }] } });
        let found: Vec<(String, String)> = wanted(&secrets, &settings)
            .into_iter()
            .map(|key| (key.name, key.address))
            .collect();
        assert_eq!(
            found,
            [
                (
                    "llm:mine".to_string(),
                    "https://models.example/v1".to_string()
                ),
                (
                    "openai".to_string(),
                    "https://old.openai.azure.com".to_string()
                ),
            ]
        );
    }
}
