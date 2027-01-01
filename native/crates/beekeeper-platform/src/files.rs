//! The files of the user as a change of them needs the system: who a file is, the kind of its drive, a move that never
//! replaces, the bin, and the record of the changes on the disk.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use beekeeper_core::actions::{Drive, FileId, MoveError};
use beekeeper_core::actions::{ErrorKind, SystemError};
use beekeeper_core::file_changes::journal::{ChangeStore, Kept};

use crate::documents::{self, Document};
use crate::process;

#[cfg(windows)]
pub(crate) use crate::windows_files::{drive_of, file_id, move_new};

/// The record of the changes of the user's files, in the app's data folder; the Electron app's is copied there once.
pub struct ChangeFile {
    path: PathBuf,
    earlier: Option<PathBuf>,
}

impl ChangeFile {
    pub fn new(path: PathBuf, earlier: Option<PathBuf>) -> Self {
        Self { path, earlier }
    }
}

impl ChangeStore for ChangeFile {
    fn load(&mut self) -> Kept {
        match documents::read(&self.path) {
            Document::Text(text) => Kept::Text(text),
            Document::Unreadable => Kept::Unavailable,
            Document::Missing => match self.earlier.as_deref().map(documents::read) {
                Some(Document::Text(text)) => {
                    if self.save(&text) {
                        Kept::Text(text)
                    } else {
                        Kept::Unavailable
                    }
                }
                Some(Document::Unreadable) => Kept::Unavailable,
                Some(Document::Missing) | None => Kept::Absent,
            },
        }
    }

    /// Whole and on the disk before it takes the old one's place, with a few tries while another program holds that.
    fn save(&mut self, text: &str) -> bool {
        documents::write(&self.path, text).is_ok()
    }

    fn set_aside(&mut self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_millis());
        let aside = self.path.with_extension(format!("json.corrupt-{now}"));
        std::fs::rename(&self.path, aside).is_ok()
    }
}

/// Makes one folder whose parent is there; an error when something is there already.
pub(crate) fn make_folder(path: &Path) -> std::io::Result<()> {
    process::check_change().map_err(|error| std::io::Error::other(error.message))?;
    std::fs::create_dir(path)
}

/// Takes away a folder with nothing in it: the system refuses one that holds anything.
pub(crate) fn remove_empty_folder(path: &Path) -> std::io::Result<()> {
    process::check_change().map_err(|error| std::io::Error::other(error.message))?;
    std::fs::remove_dir(path)
}

/// Moves the file to the Recycle Bin (the Trash): never deleted in any other way.
pub(crate) fn recycle(path: &Path) -> Result<(), SystemError> {
    let failed = |message: &str| SystemError::new(ErrorKind::Failed, message);
    // Asked right before it: read-only mode may be switched on between two files.
    process::check_change()?;
    #[cfg(windows)]
    if !crate::windows_files::bin_kept(path) {
        return Err(failed("The Recycle Bin is off for this drive."));
    }
    // On a thread of its own, where the bin begins COM as it needs it.
    let path = path.to_path_buf();
    let moved = std::thread::spawn(move || to_bin(&path))
        .join()
        .unwrap_or(false);
    moved
        .then_some(())
        .ok_or_else(|| failed("It could not be moved to the bin."))
}

/// Windows recycles only (`ITransferSource::RecycleItem`), Linux moves into the Trash of the desktop.
#[cfg(not(target_os = "macos"))]
fn to_bin(path: &Path) -> bool {
    trash::delete(path).is_ok()
}

#[cfg(target_os = "macos")]
fn to_bin(path: &Path) -> bool {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    // NSFileManager asks no leave, as scripting the Finder would.
    let mut context = trash::TrashContext::default();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context.delete(path).is_ok()
}

#[cfg(unix)]
pub(crate) fn file_id(path: &Path) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some(FileId {
        volume: meta.dev(),
        index: meta.ino(),
        links: meta.nlink(),
    })
}

/// One call that refuses a name that is taken, so that nothing can come in between (`renameat2` with
/// `RENAME_NOREPLACE`, macOS `renamex_np` with `RENAME_EXCL`). A file system that cannot do that moves nothing.
#[cfg(unix)]
pub(crate) fn move_new(from: &Path, to: &Path) -> Result<(), MoveError> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes());
    let (Ok(from), Ok(to)) = (text(from), text(to)) else {
        return Err(MoveError::Failed);
    };
    // SAFETY: two strings that end with a zero and live through the call.
    #[cfg(target_os = "macos")]
    let done = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    // SAFETY: two strings that end with a zero and live through the call.
    #[cfg(not(target_os = "macos"))]
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(move_error(&std::io::Error::last_os_error()))
    }
}

#[cfg(unix)]
fn move_error(error: &std::io::Error) -> MoveError {
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => MoveError::Exists,
        std::io::ErrorKind::NotFound => MoveError::NotFound,
        std::io::ErrorKind::PermissionDenied => MoveError::Denied,
        std::io::ErrorKind::ResourceBusy => MoveError::Busy,
        _ => MoveError::Failed,
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn drive_of(path: &Path) -> Drive {
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    listed_drive(
        mounts.lines().filter_map(|line| {
            // "36 35 98:0 / /mnt/point rw - ext4 /dev/sda1 rw"
            let (head, tail) = line.split_once(" - ")?;
            let point = unescaped(head.split(' ').nth(4)?);
            Some((point, tail.split(' ').next()?.to_string()))
        }),
        path,
    )
}

/// The spaces and backslashes that the list of mounts writes as numbers.
#[cfg(all(unix, not(target_os = "macos")))]
fn unescaped(point: &str) -> String {
    point
        .replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

#[cfg(target_os = "macos")]
pub(crate) fn drive_of(path: &Path) -> Drive {
    let wait = std::time::Duration::from_secs(5);
    let Ok(listed) = process::run("/sbin/mount", &[], wait) else {
        return Drive::Unknown;
    };
    listed_drive(
        listed.stdout.lines().filter_map(|line| {
            // "//user@server/share on /Volumes/share (smbfs, nodev, nosuid)"
            let (_, rest) = line.split_once(" on ")?;
            let (point, kind) = rest.rsplit_once(" (")?;
            let kind = kind.split([',', ')']).next()?;
            Some((point.to_string(), kind.to_string()))
        }),
        path,
    )
}

/// The kind of drive of the mount that holds `path`, by the mounts as (point, kind of file system).
#[cfg(unix)]
fn listed_drive(mounts: impl Iterator<Item = (String, String)>, path: &Path) -> Drive {
    const SHARED: [&str; 18] = [
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "afs",
        "afpfs",
        "ncpfs",
        "ceph",
        "9p",
        "webdav",
        "ftp",
        "fuse.sshfs",
        "fuse.rclone",
        "fuse.davfs2",
        "fuse.glusterfs",
        "glusterfs",
        "fuse.gvfsd-fuse",
    ];
    // The longest mount point that holds the path is its mount; of two at one place, the later one is on top.
    let held = mounts
        .filter(|(point, _)| path.starts_with(point))
        .max_by_key(|(point, _)| point.len());
    match held {
        None => Drive::Unknown,
        Some((_, kind)) if SHARED.contains(&kind.as_str()) => Drive::Remote,
        // Where drives that are put in are mounted.
        Some((point, _))
            if ["/media/", "/run/media/", "/mnt/", "/Volumes/"]
                .iter()
                .any(|put| point.starts_with(put)) =>
        {
            Drive::Local
        }
        Some(_) => Drive::Fixed,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_move_never_replaces_and_a_share_is_no_drive_of_this_pc() {
        let folder = std::env::temp_dir().join(format!("bk-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (a, b) = (folder.join("a"), folder.join("b"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        assert_eq!(move_new(&a, &b), Err(MoveError::Exists));
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        let c = folder.join("c");
        assert_eq!(move_new(&a, &c), Ok(()));
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(&c).unwrap(), "a");
        assert_eq!(move_new(&a, &b), Err(MoveError::NotFound));
        std::fs::remove_dir_all(&folder).unwrap();

        let mounts = [
            ("/", "ext4"),
            ("/home/a/share", "cifs"),
            ("/media/usb", "vfat"),
        ];
        let drive = |path: &str| {
            let mounts = mounts
                .iter()
                .map(|(point, kind)| (point.to_string(), kind.to_string()));
            listed_drive(mounts, Path::new(path))
        };
        assert_eq!(drive("/home/a/Downloads"), Drive::Fixed);
        assert_eq!(drive("/home/a/share/x"), Drive::Remote);
        assert_eq!(drive("/media/usb/x"), Drive::Local);
    }
}
