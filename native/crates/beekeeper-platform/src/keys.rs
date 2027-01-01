//! The user's own keys for models and cloud speech, in the system's store (the Credential Manager on Windows, the
//! Keychain on macOS, else a file that only its user reads), each with the origin of the address it was saved for: one
//! that was changed, in the settings or in their file, is not sent the key (as the Electron app's `secureKeys` does).

use std::path::{Path, PathBuf};
use std::{fs, io};

use beekeeper_core::electron_keys;
use beekeeper_core::llm::origin;
use serde_json::{Value, json};

pub struct KeyStore {
    /// Where the file is, on systems that keep the keys in one.
    dir: PathBuf,
}

impl KeyStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Saves `key` as `name`, to be sent only to the origin of `address`.
    pub fn set(&self, name: &str, address: &str, key: &str) -> Result<(), String> {
        let origin = origin(address).ok_or("That address cannot be used.")?;
        let saved = json!({ "origin": origin, "key": key }).to_string();
        store::write(&self.dir, name, &saved)
            .map_err(|why| format!("The key could not be saved: {why}"))
    }

    /// The key saved as `name` for the origin of `address`.
    pub fn get(&self, name: &str, address: &str) -> Option<String> {
        let saved: Value = serde_json::from_str(&store::read(&self.dir, name)?).ok()?;
        (saved["origin"].as_str() == origin(address).as_deref())
            .then(|| saved["key"].as_str().map(str::to_string))
            .flatten()
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        store::delete(&self.dir, name).map_err(|why| format!("The key could not be removed: {why}"))
    }

    /// A random 32-byte key that this PC alone keeps as `name`, for sealing a file of its own (Windows seals with DPAPI).
    /// With `make`, one is made when the store says that there is none, never when the store cannot be read.
    #[cfg(not(windows))]
    pub(crate) fn secret(&self, name: &str, make: bool) -> Option<[u8; 32]> {
        match store::find(&self.dir, name) {
            Ok(Some(saved)) => return from_hex(&saved),
            Ok(None) if make => {}
            _ => return None,
        }
        let mut key = [0; 32];
        getrandom::fill(&mut key).ok()?;
        let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
        store::write(&self.dir, name, &hex).ok()?;
        Some(key)
    }

    /// Saves each key of the Electron app in `folder` that this store has none of (core's `electron_keys`), and says how
    /// many; `unseal` is Windows' (DPAPI). An error when a file cannot be read, so that it is tried again.
    pub fn import_electron(
        &self,
        folder: &Path,
        settings: &Value,
        unseal: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> io::Result<usize> {
        let read = |name: &str| match fs::read(folder.join(name)) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
                .map(Some)
                .map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        };
        let Some(secrets) = read("secrets.json")? else {
            return Ok(0);
        };
        let wanted: Vec<_> = electron_keys::wanted(&secrets, settings)
            .into_iter()
            .filter(|key| store::read(&self.dir, &key.name).is_none())
            .collect();
        if wanted.is_empty() {
            return Ok(0);
        }
        let master = read("Local State")?
            .and_then(|state| electron_keys::sealed_master_key(&state))
            .and_then(|sealed| unseal(&sealed));
        let mut saved = 0;
        let mut unopened = Vec::new();
        for key in wanted {
            let plain = if key.value.starts_with(b"v10") {
                master
                    .as_deref()
                    .and_then(|master| electron_keys::open(master, &key.value))
            } else {
                unseal(&key.value).and_then(|plain| String::from_utf8(plain).ok())
            };
            match plain {
                Some(plain) => {
                    self.set(&key.name, &key.address, &plain)
                        .map_err(io::Error::other)?;
                    saved += 1;
                }
                None => unopened.push(key.name),
            }
        }
        if unopened.is_empty() {
            Ok(saved)
        } else {
            let names = unopened.join(", ");
            Err(io::Error::other(format!(
                "these could not be opened: {names}"
            )))
        }
    }
}

#[cfg(not(windows))]
fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; 32];
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(bytes)
}

/// The file that keeps the keys where the system has no store.
#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::KeyStore;

    #[test]
    fn the_old_apps_keys_come_over_once_for_their_addresses() {
        let old = std::env::temp_dir().join(format!("beekeeper-old-{}", std::process::id()));
        let new = old.join("new");
        fs::create_dir_all(&old).unwrap();
        // "v10" sealed with key 00..1f (core's electron_keys test); Windows' part of the key is stood in for.
        let secrets = json!({ "version": 1, "entries": {
            "openai": "djEwAAECAwQFBgcICQoLNGn7fbeKrzboLfLoxZsXA1V71TlmswMlDwhhLCSiQ3Q=" } });
        fs::write(old.join("secrets.json"), secrets.to_string()).unwrap();
        let state = json!({ "os_crypt": { "encrypted_key": "RFBBUElzZWFsZWQ=" } });
        fs::write(old.join("Local State"), state.to_string()).unwrap();
        let settings = json!({ "ai": { "openAiEndpoint": "https://mine.openai.azure.com" } });
        let store = KeyStore::new(new);
        let unseal = |sealed: &[u8]| (sealed == b"sealed").then(|| (0..32).collect());
        let base = "https://mine.openai.azure.com/openai/v1";
        // One that cannot be opened now fails the import, which the next start tries again.
        assert!(store.import_electron(&old, &settings, |_| None).is_err());
        assert_eq!(store.get("openai", base), None);
        assert_eq!(store.import_electron(&old, &settings, unseal).unwrap(), 1);
        assert_eq!(
            store.get("openai", base).as_deref(),
            Some("sk-from-electron")
        );
        assert_eq!(store.get("openai", "https://other.example"), None);
        assert_eq!(store.import_electron(&old, &settings, unseal).unwrap(), 0);
        fs::remove_dir_all(old).unwrap();
    }

    #[test]
    fn a_key_file_that_cannot_be_read_is_left_as_it_is() {
        let dir = std::env::temp_dir().join(format!("beekeeper-keys-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("keys.json"), "{not json").unwrap();
        let store = KeyStore::new(dir.clone());
        assert!(
            store
                .set("openai", "https://api.openai.com/v1", "sk")
                .is_err()
        );
        assert!(store.remove("openai").is_err());
        assert_eq!(store.get("openai", "https://api.openai.com/v1"), None);
        assert_eq!(
            fs::read_to_string(dir.join("keys.json")).unwrap(),
            "{not json"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(windows)]
mod store {
    use std::io;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    fn target(name: &str) -> Vec<u16> {
        format!("Beekeeper/{name}")
            .encode_utf16()
            .chain([0])
            .collect()
    }

    pub fn write(_: &Path, name: &str, value: &str) -> io::Result<()> {
        let mut target = target(name);
        let mut blob = value.as_bytes().to_vec();
        // SAFETY: a plain struct, for which zeros are empty.
        let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = target.as_mut_ptr();
        credential.CredentialBlobSize = u32::try_from(blob.len()).map_err(io::Error::other)?;
        credential.CredentialBlob = blob.as_mut_ptr();
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
        // SAFETY: the struct and what it points to live until the call returns.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn read(_: &Path, name: &str) -> Option<String> {
        let target = target(name);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: a string that ends with a 0 and a place for the result, freed below.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
            return None;
        }
        // SAFETY: CredReadW gave a credential whose blob has that many bytes.
        let value = unsafe {
            let credential = &*found;
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
            .to_vec()
        };
        // SAFETY: given by CredReadW, freed once.
        unsafe { CredFree(found.cast()) };
        String::from_utf8(value).ok()
    }

    pub fn delete(_: &Path, name: &str) -> io::Result<()> {
        let target = target(name);
        // SAFETY: a string that ends with a 0.
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            // SAFETY: no arguments.
            if unsafe { GetLastError() } != ERROR_NOT_FOUND {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod store {
    use std::io;
    use std::path::Path;

    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    const SERVICE: &str = "com.atharv.beekeeper";
    /// errSecItemNotFound
    const NOT_FOUND: i32 = -25300;

    pub fn write(_: &Path, name: &str, value: &str) -> io::Result<()> {
        set_generic_password(SERVICE, name, value.as_bytes()).map_err(io::Error::other)
    }

    pub fn read(_: &Path, name: &str) -> Option<String> {
        String::from_utf8(get_generic_password(SERVICE, name).ok()?).ok()
    }

    /// The value under `name`: none when there is none, an error when the Keychain cannot say.
    pub fn find(_: &Path, name: &str) -> io::Result<Option<String>> {
        match get_generic_password(SERVICE, name) {
            Ok(value) => String::from_utf8(value).map(Some).map_err(io::Error::other),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    pub fn delete(_: &Path, name: &str) -> io::Result<()> {
        match delete_generic_password(SERVICE, name) {
            Err(error) if error.code() != NOT_FOUND => Err(io::Error::other(error)),
            _ => Ok(()),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod store {
    use std::fs::{self, OpenOptions};
    use std::io::{self, Write as _};
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::path::Path;

    use serde_json::{Map, Value};

    /// The saved keys; none where there is no file yet. One that cannot be read is not taken for empty: a save would then
    /// throw the other keys away (c-cor 062859 F3).
    fn all(dir: &Path) -> io::Result<Map<String, Value>> {
        let text = match fs::read_to_string(dir.join("keys.json")) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
            Err(error) => return Err(error),
        };
        serde_json::from_str(&text).map_err(io::Error::other)
    }

    /// Written whole beside and renamed over, readable by this user alone.
    fn save(dir: &Path, keys: &Map<String, Value>) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let partial = dir.join("keys.json.tmp");
        let _ = fs::remove_file(&partial);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)?;
        file.write_all(Value::Object(keys.clone()).to_string().as_bytes())?;
        file.sync_all()?;
        fs::rename(partial, dir.join("keys.json"))
    }

    pub fn write(dir: &Path, name: &str, value: &str) -> io::Result<()> {
        let mut keys = all(dir)?;
        keys.insert(name.to_string(), value.into());
        save(dir, &keys)
    }

    pub fn read(dir: &Path, name: &str) -> Option<String> {
        all(dir).ok()?.get(name)?.as_str().map(str::to_string)
    }

    /// The value under `name`: none when there is none, an error when the file cannot be read.
    pub fn find(dir: &Path, name: &str) -> io::Result<Option<String>> {
        Ok(all(dir)?
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    pub fn delete(dir: &Path, name: &str) -> io::Result<()> {
        let mut keys = all(dir)?;
        if keys.remove(name).is_none() {
            return Ok(());
        }
        save(dir, &keys)
    }
}
