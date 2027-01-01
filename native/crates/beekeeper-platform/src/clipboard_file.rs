//! The clipboard history kept over a restart (Settings > Tools, "Keep it when Beekeeper closes"), sealed for this user
//! of Windows (DPAPI); other systems cannot seal, so nothing is written there.

use std::io::{ErrorKind, Write as _};
use std::path::Path;

use beekeeper_core::clipboard::KeptCopies;

use crate::{documents, seal};

const FILE: &str = "history.bin";
/// The file begins with this and its version; the rest is sealed.
const HEADER: &[u8] = b"BKCLIP\x01";
/// Nothing longer is a file of ours.
const LARGEST: u64 = 8 * 1024 * 1024;

pub(crate) fn load(folder: &Path) -> KeptCopies {
    let path = folder.join(FILE);
    match std::fs::metadata(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return KeptCopies::Nothing,
        Err(_) => return KeptCopies::Unreadable,
        Ok(file) if file.len() > LARGEST => return KeptCopies::Damaged,
        Ok(_) => {}
    }
    match std::fs::read(&path) {
        Ok(bytes) => match bytes.strip_prefix(HEADER).map(seal::unseal) {
            Some(Ok(kept)) => KeptCopies::Opened(kept),
            _ => KeptCopies::Damaged,
        },
        Err(_) => KeptCopies::Unreadable,
    }
}

pub(crate) fn save(folder: &Path, kept: &[u8]) -> bool {
    let Ok(sealed) = seal::seal(kept) else {
        return false;
    };
    std::fs::create_dir_all(folder).is_ok()
        && documents::replace(&folder.join(FILE), |file| {
            file.write_all(HEADER)?;
            file.write_all(&sealed)
        })
        .is_ok()
}

/// Removes the folder of a history, with what a write that was cut off may have left in it; true when nothing is left.
pub(crate) fn erase(folder: &Path) -> bool {
    match std::fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}
