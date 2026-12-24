//! The user's own keys for models, in the system's store (the Credential Manager on Windows, the Keychain on macOS, else
//! a file that only its user reads), each with the origin of the address it was saved for: one that was changed, in the
//! settings or in their file, is not sent the key (as the Electron app's `secureKeys` does).

use std::path::PathBuf;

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

    fn all(dir: &Path) -> Map<String, Value> {
        fs::read_to_string(dir.join("keys.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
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
        let mut keys = all(dir);
        keys.insert(name.to_string(), value.into());
        save(dir, &keys)
    }

    pub fn read(dir: &Path, name: &str) -> Option<String> {
        all(dir).get(name)?.as_str().map(str::to_string)
    }

    pub fn delete(dir: &Path, name: &str) -> io::Result<()> {
        let mut keys = all(dir);
        if keys.remove(name).is_none() {
            return Ok(());
        }
        save(dir, &keys)
    }
}
