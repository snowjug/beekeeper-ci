//! Emptying the user's temporary files: which folder may be emptied, which files are old enough, what is asked first and
//! what is said after.

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{counted, format_bytes};

/// Only what was neither written nor made for this long is deleted: a program that works now may still need its files.
pub const AGE: Duration = Duration::from_secs(24 * 3600);

pub const QUESTION: &str = "Empty your temporary files?\n\nFiles in your temporary folder that are more than a day old are deleted for good. Files that a program uses are left.";

/// Only the account's own temporary folder (%LOCALAPPDATA%\Temp) or a folder in it, both as the system resolves them.
pub fn may_empty(folder: &Path, usual: &Path) -> bool {
    usual.is_absolute() && usual.parent().is_some() && folder.starts_with(usual)
}

/// Whether a file or folder of these times is old enough at `now`; one whose time is not known is not.
pub fn old(modified: Option<SystemTime>, created: Option<SystemTime>, now: SystemTime) -> bool {
    let Some(modified) = modified else {
        return false;
    };
    // Unpacked files keep the times that they were packed with, but not the time that they were made here.
    let newest = created.map_or(modified, |created| created.max(modified));
    now.duration_since(newest).is_ok_and(|age| age >= AGE)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub files: u64,
    pub bytes: u64,
    /// Old files and folders that could not be deleted, as a file that a program uses.
    pub left: u64,
    /// It ended before all was looked at.
    pub ended: bool,
}

pub fn said(cleaned: Cleaned) -> String {
    let mut said = if cleaned.files == 0 {
        "No temporary files older than a day could be deleted.".to_string()
    } else {
        format!(
            "Deleted {} ({}).",
            counted(
                usize::try_from(cleaned.files).unwrap_or(usize::MAX),
                "old temporary file",
                "old temporary files"
            ),
            format_bytes(cleaned.bytes)
        )
    };
    if cleaned.left > 0 {
        said.push_str(" Some are in use and were left.");
    }
    if cleaned.ended {
        said.push_str(" It stopped before all were looked at.");
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_accounts_temporary_folder_may_be_emptied() {
        let usual = std::env::temp_dir()
            .join("AppData")
            .join("Local")
            .join("Temp");
        assert!(may_empty(&usual, &usual));
        assert!(may_empty(&usual.join("2"), &usual));
        assert!(!may_empty(usual.parent().unwrap_or(&usual), &usual));
        assert!(!may_empty(&std::env::temp_dir(), &usual));
        assert!(!may_empty(Path::new("Temp"), Path::new("Temp")));
    }

    #[test]
    fn a_file_is_old_only_when_both_its_times_are_a_day_ago() {
        let now = SystemTime::UNIX_EPOCH + AGE * 10;
        let ago = |age: Duration| Some(now - age);
        assert!(old(ago(AGE * 2), ago(AGE), now));
        assert!(old(ago(AGE), None, now));
        assert!(!old(ago(AGE * 2), ago(AGE / 2), now));
        assert!(!old(None, ago(AGE * 2), now));
        assert!(!old(Some(now + AGE), None, now));
        assert_eq!(
            said(Cleaned {
                files: 2,
                bytes: 3 << 20,
                left: 1,
                ended: false
            }),
            "Deleted 2 old temporary files (3 MB). Some are in use and were left."
        );
    }
}
