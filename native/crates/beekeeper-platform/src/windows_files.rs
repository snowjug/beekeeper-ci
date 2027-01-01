//! Files as Windows knows them: who a file is, the kind of its drive, the move that replaces nothing, and whether the
//! Recycle Bin keeps what goes into it.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use beekeeper_core::actions::{Drive, FileId, MoveError};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, GetLastError};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, GetDriveTypeW, GetFileInformationByHandle,
    GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, MoveFileExW, QueryDosDeviceW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

pub(crate) fn file_id(path: &Path) -> Option<FileId> {
    // Only what it is is read: a link is opened itself, and a placeholder of the cloud is not fetched.
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open through the call, which fills the structure.
    let told = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (told != 0).then(|| FileId {
        volume: u64::from(info.dwVolumeSerialNumber),
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        links: u64::from(info.nNumberOfLinks),
    })
}

/// A full path in its long form (`\\?\`), which Windows takes as it is written.
fn verbatim(path: &Path) -> Option<Vec<u16>> {
    let text = path.to_str().filter(|text| !text.contains('\0'))?;
    let text = text.replace('/', "\\");
    let long = if text.starts_with(r"\\?\") {
        text
    } else if let Some(share) = text.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}")
    } else if text.as_bytes().get(1) == Some(&b':') && text.as_bytes().get(2) == Some(&b'\\') {
        format!(r"\\?\{text}")
    } else {
        return None;
    };
    Some(wide(&long))
}

/// The move with no flag at all: nothing at the new place is replaced, and a file is never copied to another drive.
pub(crate) fn move_new(from: &Path, to: &Path) -> Result<(), MoveError> {
    let (Some(from), Some(to)) = (verbatim(from), verbatim(to)) else {
        return Err(MoveError::Failed);
    };
    // SAFETY: two strings that end with a zero and live through the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        return Ok(());
    }
    // SAFETY: the error of the call just made, read before anything else is called.
    Err(match unsafe { GetLastError() } {
        2 | 3 => MoveError::NotFound,
        5 => MoveError::Denied,
        32 | 33 => MoveError::Busy,
        80 | 183 => MoveError::Exists,
        _ => MoveError::Failed,
    })
}

fn kind_of(root: &[u16]) -> Drive {
    // SAFETY: a root that ends with a zero; nothing on the drive is read.
    match unsafe { GetDriveTypeW(root.as_ptr()) } {
        // DRIVE_FIXED; DRIVE_REMOVABLE, DRIVE_CDROM and DRIVE_RAMDISK; DRIVE_REMOTE.
        3 => Drive::Fixed,
        2 | 5 | 6 => Drive::Local,
        4 => Drive::Remote,
        _ => Drive::Unknown,
    }
}

/// The kind of the drive of a letter, with SUBST seen through: a letter that stands for a share looks like a disk.
fn letter_kind(letter: char, depth: u8) -> Drive {
    let kind = kind_of(&wide(&format!("{letter}:\\")));
    if !matches!(kind, Drive::Fixed | Drive::Local) {
        return kind;
    }
    let name = wide(&format!("{letter}:"));
    let mut target = vec![0_u16; 4096];
    // SAFETY: the name ends with a zero, and the buffer holds as many characters as are said.
    let written =
        unsafe { QueryDosDeviceW(name.as_ptr(), target.as_mut_ptr(), target.len() as u32) };
    if written == 0 {
        return Drive::Unknown;
    }
    let device = from_wide(&target).to_lowercase();
    if device.starts_with(r"\device\mup") || device.starts_with(r"\device\lanmanredirector") {
        return Drive::Remote;
    }
    let Some(stands) = device.strip_prefix(r"\??\") else {
        return kind;
    };
    if stands.starts_with(r"unc\") {
        return Drive::Remote;
    }
    if stands.starts_with("volume{") {
        return kind;
    }
    let mut chars = stands.chars();
    match (chars.next(), chars.next()) {
        (Some(other), Some(':')) if depth < 4 => letter_kind(other, depth + 1),
        // Anything else that a letter was made to stand for is not known to be of this PC.
        _ => Drive::Unknown,
    }
}

/// The root of the volume that holds the path ("C:\", or the folder that another drive is mounted in).
fn volume_root(path: &Path) -> Option<Vec<u16>> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut root = vec![0_u16; 1024];
    // SAFETY: the path ends with a zero, and the buffer holds as many characters as are said.
    let told = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    (told != 0).then_some(root)
}

pub(crate) fn drive_of(path: &Path) -> Drive {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if text.starts_with(r"\\") || text.to_ascii_lowercase().starts_with(r"unc\") {
        return Drive::Remote;
    }
    let mut chars = text.chars();
    let (Some(letter), Some(':')) = (chars.next(), chars.next()) else {
        return Drive::Unknown;
    };
    if !letter.is_ascii_alphabetic() {
        return Drive::Unknown;
    }
    // The drive of the letter first: a share is not so much as asked where its folders are mounted.
    let kind = letter_kind(letter, 0);
    if !matches!(kind, Drive::Fixed | Drive::Local) {
        return kind;
    }
    volume_root(path).map_or(kind, |root| kind_of(&root))
}

fn dword(hive: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let mut value = 0_u32;
    let mut size = 4_u32;
    // SAFETY: two strings that end with a zero, and a value of the size that is said.
    let status = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

/// Whether the Recycle Bin keeps what goes into it from the drive of the path: not turned off by the user for that
/// drive ("remove files immediately"), nor by a policy.
pub(crate) fn bin_kept(path: &Path) -> bool {
    const POLICIES: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .any(|&hive| dword(hive, POLICIES, "NoRecycleFiles") == Some(1))
    {
        return false;
    }
    let Some(root) = volume_root(path) else {
        return false;
    };
    let mut volume = vec![0_u16; 64];
    // SAFETY: the root ends with a zero, and the buffer holds as many characters as are said.
    let named = unsafe {
        GetVolumeNameForVolumeMountPointW(root.as_ptr(), volume.as_mut_ptr(), volume.len() as u32)
    };
    // "\\?\Volume{…}\"
    let volume = from_wide(&volume);
    let (Some(start), Some(end), true) = (volume.find('{'), volume.find('}'), named != 0) else {
        return false;
    };
    let key = format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{}",
        &volume[start..=end]
    );
    dword(HKEY_CURRENT_USER, &key, "NukeOnDelete") != Some(1)
}
