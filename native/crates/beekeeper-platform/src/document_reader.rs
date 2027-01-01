//! Reading a document for a summary (`files/summaries/read.ts`): only a plain file that a search may show, in one of the
//! user's folders with no link below it, no file of secrets, on this PC, with one name and in sight. It is opened, held
//! against what was found, read through what was opened, and looked at again.

use std::fs::{self, File, Metadata};
use std::io::ErrorKind;
use std::path::{Component, Path, Prefix};

use beekeeper_core::document::{self, DocumentBytes, ReadLimits, ReadRefusal};
use beekeeper_core::file_search::Files;

pub(crate) fn read(
    files: &Files,
    path: &str,
    limits: ReadLimits,
    go_on: &dyn Fn() -> bool,
) -> Result<DocumentBytes, ReadRefusal> {
    let named = Path::new(path);
    let secret = named
        .file_name()
        .is_some_and(|name| document::secret_name(&name.to_string_lossy()));
    if secret {
        return Err(ReadRefusal::Secret);
    }
    // A share is another PC: nothing on it is looked at.
    if remote(named) {
        return Err(ReadRefusal::Outside);
    }
    let found = fs::symlink_metadata(named).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => ReadRefusal::Gone,
        _ => ReadRefusal::Unreadable,
    })?;
    if found.file_type().is_symlink() {
        return Err(ReadRefusal::Linked);
    }
    if !found.is_file() {
        return Err(ReadRefusal::NotAFile);
    }
    marks(&found)?;
    // As for a file that is opened: in a folder of the user, through no link, in no protected place.
    let allowed = files.may_read(path).ok_or(ReadRefusal::Outside)?;
    if fs::canonicalize(&allowed).is_ok_and(|real| remote(&real)) {
        return Err(ReadRefusal::Outside);
    }
    let before = identity_at(&allowed).ok_or(ReadRefusal::Unreadable)?;
    if before.links != 1 {
        return Err(ReadRefusal::Linked);
    }
    if !go_on() {
        return Err(ReadRefusal::Stopped);
    }
    let mut file = File::open(&allowed).map_err(|_| ReadRefusal::Unreadable)?;
    let opened = file.metadata().map_err(|_| ReadRefusal::Unreadable)?;
    if !opened.is_file() || identity(&file, &opened) != Some(before) {
        return Err(ReadRefusal::Changed);
    }
    marks(&opened)?;
    let read = document::read_bounded(&mut file, opened.len(), limits, go_on)?;
    // The name still leads to what was read.
    if files.may_read(path).and_then(|now| identity_at(&now)) != Some(before) {
        return Err(ReadRefusal::Changed);
    }
    Ok(read)
}

/// On a network share; a mapped drive's real path says so too.
fn remote(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

/// What Windows marks as hidden, a system file, or only in the cloud (reading it would download it).
#[cfg(windows)]
fn marks(meta: &Metadata) -> Result<(), ReadRefusal> {
    use std::os::windows::fs::MetadataExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_SYSTEM,
    };
    let attributes = meta.file_attributes();
    if attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
        return Err(ReadRefusal::Hidden);
    }
    let away = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if attributes & away != 0 {
        return Err(ReadRefusal::Cloud);
    }
    Ok(())
}

#[cfg(not(windows))]
fn marks(_: &Metadata) -> Result<(), ReadRefusal> {
    Ok(())
}

/// Which file it is, and how many names it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    volume: u64,
    file: u64,
    links: u64,
}

/// The identity of what `path` names, no link there followed.
#[cfg(unix)]
fn identity_at(path: &Path) -> Option<Identity> {
    fs::symlink_metadata(path)
        .ok()
        .map(|meta| unix_identity(&meta))
}

#[cfg(unix)]
fn identity(_: &File, opened: &Metadata) -> Option<Identity> {
    Some(unix_identity(opened))
}

#[cfg(unix)]
fn unix_identity(meta: &Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt as _;
    Identity {
        volume: meta.dev(),
        file: meta.ino(),
        links: meta.nlink(),
    }
}

/// The identity of what `path` names, no link there followed; nothing of it is read.
#[cfg(windows)]
fn identity_at(path: &Path) -> Option<Identity> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    handle_identity(&file)
}

#[cfg(windows)]
fn identity(file: &File, _: &Metadata) -> Option<Identity> {
    handle_identity(file)
}

#[cfg(windows)]
fn handle_identity(file: &File) -> Option<Identity> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open while it is asked about, and `info` is a place to write to.
    let told = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (told != 0).then(|| Identity {
        volume: info.dwVolumeSerialNumber.into(),
        file: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        links: info.nNumberOfLinks.into(),
    })
}
