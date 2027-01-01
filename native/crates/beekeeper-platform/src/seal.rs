//! Bytes sealed for this user of this PC, so that only they open them again (Windows DPAPI), and the memory's file,
//! which is kept so; on macOS and Linux under a key that the system keeps.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use beekeeper_core::actions::{ErrorKind, SystemError};
#[cfg(not(windows))]
use beekeeper_core::electron_keys;
use beekeeper_core::memory::{Keep, Stored, book::FILE_BYTES};

use crate::documents;
#[cfg(not(windows))]
use crate::keys::KeyStore;

/// The memory's file begins with this and its version; the rest is sealed.
const HEADER: &[u8] = b"BKMEM\x01";
/// The name of the key that seals it where Windows does not.
#[cfg(not(windows))]
const KEY: &str = "memory-key";

/// Where the memory is kept.
pub struct SealedFile {
    path: PathBuf,
}

impl SealedFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn folder(&self) -> PathBuf {
        self.path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }
}

#[cfg(windows)]
fn protect(_: &Path, plain: &[u8]) -> Option<Vec<u8>> {
    seal(plain).ok()
}

#[cfg(windows)]
fn reveal(_: &Path, sealed: &[u8]) -> Option<Vec<u8>> {
    unseal(sealed).ok()
}

/// Elsewhere: AES-256-GCM under a random key that the system keeps (the Keychain on macOS, else a file in `folder` that
/// only the user reads).
#[cfg(not(windows))]
fn protect(folder: &Path, plain: &[u8]) -> Option<Vec<u8>> {
    let key = KeyStore::new(folder.to_path_buf()).secret(KEY, true)?;
    let mut nonce = [0; 12];
    getrandom::fill(&mut nonce).ok()?;
    electron_keys::seal_bytes(&key, nonce, plain)
}

#[cfg(not(windows))]
fn reveal(folder: &Path, sealed: &[u8]) -> Option<Vec<u8>> {
    let key = KeyStore::new(folder.to_path_buf()).secret(KEY, false)?;
    electron_keys::open_bytes(&key, sealed)
}

impl Keep for SealedFile {
    fn load(&mut self) -> Stored {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Stored::Absent,
            Err(_) => return Stored::Unavailable,
        };
        match bytes.strip_prefix(HEADER) {
            Some(sealed) if sealed.len() <= 2 * FILE_BYTES => {
                match reveal(&self.folder(), sealed) {
                    Some(file) => Stored::File(file),
                    None => Stored::Locked,
                }
            }
            _ => Stored::Damaged,
        }
    }

    fn save(&mut self, file: &[u8]) -> bool {
        let Some(sealed) = protect(&self.folder(), file) else {
            return false;
        };
        if let Some(folder) = self.path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        documents::replace(&self.path, |out| {
            out.write_all(HEADER)?;
            out.write_all(&sealed)
        })
        .is_ok()
    }

    fn set_aside(&mut self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let aside = self.path.with_extension(format!("bin.old-{now}"));
        std::fs::rename(&self.path, aside).is_ok() || !self.path.exists()
    }
}

#[cfg(windows)]
pub fn seal(plain: &[u8]) -> Result<Vec<u8>, SystemError> {
    use windows_sys::Win32::Security::Cryptography::{CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData};
    let input = blob(plain)?;
    let mut output = empty();
    // SAFETY: `input` points at `plain` for the call; `output` is what the call allocates, freed by `taken`.
    let done = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    taken(done, output)
}

#[cfg(windows)]
pub fn unseal(sealed: &[u8]) -> Result<Vec<u8>, SystemError> {
    use windows_sys::Win32::Security::Cryptography::{
        CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let input = blob(sealed)?;
    let mut output = empty();
    // SAFETY: as in `seal`; no description string is asked for.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    taken(done, output)
}

#[cfg(windows)]
use windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB;

#[cfg(windows)]
fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, SystemError> {
    let length = u32::try_from(bytes.len())
        .map_err(|_| SystemError::new(ErrorKind::Failed, "Too much to seal."))?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: length,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

#[cfg(windows)]
fn empty() -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    }
}

/// What the call allocated, copied and freed.
#[cfg(windows)]
fn taken(done: i32, output: CRYPT_INTEGER_BLOB) -> Result<Vec<u8>, SystemError> {
    if done == 0 || output.pbData.is_null() {
        return Err(SystemError::new(
            ErrorKind::Failed,
            "Windows did not open it.",
        ));
    }
    // SAFETY: the call filled `output` with `cbData` bytes that it allocated with LocalAlloc.
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: freed once, after the copy.
    unsafe { windows_sys::Win32::Foundation::LocalFree(output.pbData.cast()) };
    Ok(bytes)
}

#[cfg(not(windows))]
pub fn seal(_plain: &[u8]) -> Result<Vec<u8>, SystemError> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn unseal(_sealed: &[u8]) -> Result<Vec<u8>, SystemError> {
    Err(unsupported())
}

#[cfg(not(windows))]
fn unsupported() -> SystemError {
    SystemError::new(ErrorKind::Unsupported, "Sealing isn't here yet.")
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use beekeeper_core::memory::{Keep, Stored};

    use super::SealedFile;

    #[test]
    fn what_is_kept_is_sealed_and_opens_only_with_its_key() {
        let folder = std::env::temp_dir().join(format!("bk-seal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut kept = SealedFile::new(folder.join("memory.bin"));
        assert!(matches!(kept.load(), Stored::Absent));
        let words = b"my browser is Brave";
        assert!(kept.save(words));
        let on_disk = std::fs::read(folder.join("memory.bin")).unwrap();
        assert!(!on_disk.windows(5).any(|part| part == b"Brave"));
        assert!(matches!(kept.load(), Stored::File(file) if file == words));
        std::fs::remove_file(folder.join("keys.json")).unwrap();
        assert!(matches!(kept.load(), Stored::Locked));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
