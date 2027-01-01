//! The disk as a change of files looks at it (`changes/disk.ts`, `guard.ts`): what a path is (a link is never
//! followed), which folders may be changed, and the one move, which replaces nothing.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::names::{path_fits, waiting_path};
use crate::actions::{Drive, MoveError, Platform};
use crate::file_search::Files;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    /// A link, a junction included, or anything else: never followed, never moved.
    Other,
}

/// What the disk says of a path itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub kind: EntryKind,
    /// The file itself whatever its name ("volume:index"); empty where the disk cannot say.
    pub id: String,
    pub size: u64,
    /// Epoch milliseconds.
    pub modified: i64,
    /// The names that the same bytes have: more than one is a hard link.
    pub links: u64,
    /// The system keeps it out of sight.
    pub hidden: bool,
    /// Not all of it is on this PC (OneDrive): reading it would fetch it.
    pub placeholder: bool,
}

impl Facts {
    /// What is there and cannot be told: left alone.
    fn unknown() -> Self {
        Facts {
            kind: EntryKind::Other,
            id: String::new(),
            size: 0,
            modified: 0,
            links: 1,
            hidden: true,
            placeholder: true,
        }
    }

    pub fn identity(&self) -> Identity {
        Identity {
            id: self.id.clone(),
            size: self.size,
            modified: self.modified,
        }
    }
}

/// What a file was when the plan was made: looked at again right before anything is done with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub size: u64,
    pub modified: i64,
}

/// The same file, of the same size and date.
pub fn same_identity(facts: Option<&Facts>, was: &Identity) -> bool {
    facts.is_some_and(|facts| {
        facts.kind == EntryKind::File
            && facts.id == was.id
            && facts.size == was.size
            && facts.modified == was.modified
    })
}

/// The file that the plan was made for, under one name, in sight and whole on this PC.
pub fn same_file(facts: Option<&Facts>, was: &Identity) -> bool {
    same_identity(facts, was)
        && facts.is_some_and(|facts| facts.links == 1 && !facts.hidden && !facts.placeholder)
}

/// The volume of a file's number, None when it cannot be told.
fn volume_of(facts: &Facts) -> Option<String> {
    facts
        .id
        .split_once(':')
        .map(|(volume, _)| volume.to_string())
}

/// Something is there that the disk could not tell: neither the file nor no file.
pub fn is_unknown(facts: Option<&Facts>) -> bool {
    facts.is_some_and(|facts| facts.id.is_empty())
}

/// What `canonicalize` gives on Windows (`\\?\C:\…`) as the record holds it and the user reads it (`C:\…`).
fn plain(path: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return path;
    }
    let Some(text) = path.to_str().map(str::to_owned) else {
        return path;
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Where the path really is, with every link followed; None when that cannot be told.
pub fn real_path(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok().map(plain)
}

fn fold(part: Component) -> String {
    let text = part.as_os_str().to_string_lossy();
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

/// Whether `path` is `folder` or something in it.
pub fn inside(folder: &Path, path: &Path) -> bool {
    let mut parts = path.components();
    folder
        .components()
        .all(|part| parts.next().is_some_and(|own| fold(own) == fold(part)))
}

/// Whether two paths name the same place.
pub fn same_path(a: &Path, b: &Path) -> bool {
    a.components().count() == b.components().count() && inside(a, b)
}

/// Whether two paths differ in the case of some letters only: Windows takes them for one file.
pub fn only_case(a: &Path, b: &Path) -> bool {
    a != b && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

#[cfg(windows)]
fn attributes(meta: &Metadata) -> (bool, bool) {
    use std::os::windows::fs::MetadataExt;
    // Hidden or system.
    const OUT_OF_SIGHT: u32 = 0x2 | 0x4;
    // Offline, recall on open or on data access: reading it would bring it here.
    const NOT_HERE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    let all = meta.file_attributes();
    (all & OUT_OF_SIGHT != 0, all & NOT_HERE != 0)
}

#[cfg(target_os = "macos")]
fn attributes(meta: &Metadata) -> (bool, bool) {
    use std::os::macos::fs::MetadataExt;
    // UF_HIDDEN, and SF_DATALESS: kept in iCloud only.
    let flags = meta.st_flags();
    (flags & 0x8000 != 0, flags & 0x4000_0000 != 0)
}

/// Whether the system keeps it out of sight, and whether some of it is not on this PC.
#[cfg(not(any(windows, target_os = "macos")))]
fn attributes(_: &Metadata) -> (bool, bool) {
    (false, false)
}

fn millis(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or_default()
}

/// Why a folder may not be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Protected,
    NotLocal,
    Unreadable,
    /// It is not where it was when the plan was made.
    Moved,
}

/// What a move came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    Moved,
    /// Something is at the new place.
    Exists,
    /// Nothing is at the old place.
    Missing,
    Busy,
    /// The last word said no, and nothing was done.
    Held,
    Failed,
    /// Left under the name that it waits under: at neither of its own.
    Stranded,
}

/// The disk through the platform, with the places that are never touched.
pub struct Disk<'p> {
    pub platform: &'p dyn Platform,
    /// Never read into nor changed, as named and as they really are.
    protected: Vec<PathBuf>,
}

impl<'p> Disk<'p> {
    pub fn new(platform: &'p dyn Platform, files: &Files) -> Self {
        let real = files.protected.iter().filter_map(|place| real_path(place));
        let protected = files
            .protected
            .iter()
            .cloned()
            .chain(real)
            .filter(|place| place.is_absolute())
            .collect();
        Disk {
            platform,
            protected,
        }
    }

    /// What the disk says of the path itself, or None when nothing is there.
    pub fn facts(&self, path: &Path) -> Option<Facts> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return None;
            }
            Err(_) => return Some(Facts::unknown()),
        };
        // A file system that numbers no file cannot tell one from another, nor tell it again.
        let Some(id) = self.platform.file_id(path).filter(|id| id.index != 0) else {
            return Some(Facts::unknown());
        };
        let found = meta.file_type();
        let kind = if found.is_symlink() {
            EntryKind::Other
        } else if found.is_dir() {
            EntryKind::Folder
        } else if found.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let (hidden, placeholder) = attributes(&meta);
        Some(Facts {
            kind,
            id: format!("{}:{}", id.volume, id.index),
            size: meta.len(),
            modified: millis(&meta),
            links: id.links,
            hidden,
            placeholder,
        })
    }

    /// The names in a folder, or None when it cannot be read.
    pub fn names(&self, path: &Path) -> Option<Vec<String>> {
        fs::read_dir(path)
            .ok()?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<Result<Vec<_>, _>>()
            .ok()
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        self.protected.iter().any(|place| inside(place, path))
    }

    fn is_local(&self, path: &Path) -> bool {
        matches!(self.platform.drive_of(path), Drive::Fixed | Drive::Local)
    }

    /// Whether the folder may be changed: a plain folder of this PC, not protected, and still where it was
    /// (`expected`). Where it really is.
    pub fn check_root(&self, root: &Path, expected: Option<&Path>) -> Result<PathBuf, Refusal> {
        if self.is_protected(root) {
            return Err(Refusal::Protected);
        }
        // A share is not so much as looked at: asking where it really is would reach it.
        if !self.is_local(root) {
            return Err(Refusal::NotLocal);
        }
        let real = real_path(root).ok_or(Refusal::Unreadable)?;
        if !fs::metadata(&real).is_ok_and(|meta| meta.is_dir()) {
            return Err(Refusal::Unreadable);
        }
        if expected.is_some_and(|expected| !same_path(&real, expected)) {
            return Err(Refusal::Moved);
        }
        if self.is_protected(&real) {
            return Err(Refusal::Protected);
        }
        if !self.is_local(&real) {
            return Err(Refusal::NotLocal);
        }
        Ok(real)
    }

    /// Whether `folder`, one inside `root`, is still a plain folder of it: each folder on the way is a folder and no
    /// link, on the root's own volume (a disk or share mounted in it is not it), really inside the root and not
    /// protected; with `in_sight`, none of them is hidden or only in the cloud.
    pub fn folder_stays_inside(
        &self,
        root: &Path,
        root_real: &Path,
        folder: &Path,
        in_sight: bool,
    ) -> bool {
        let odd = folder
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir));
        if odd || !inside(root, folder) || same_path(root, folder) {
            return false;
        }
        let Some(own) = self.facts(root_real).and_then(|facts| volume_of(&facts)) else {
            return false;
        };
        let mut path = root.to_path_buf();
        for part in folder.components().skip(root.components().count()) {
            path.push(part);
            let plain_folder = self.facts(&path).is_some_and(|found| {
                found.kind == EntryKind::Folder
                    && volume_of(&found).as_ref() == Some(&own)
                    && !(in_sight && (found.hidden || found.placeholder))
            });
            if !plain_folder {
                return false;
            }
        }
        real_path(folder).is_some_and(|real| {
            inside(root_real, &real) && !same_path(&real, root_real) && !self.is_protected(&real)
        })
    }

    /// `folder_stays_inside`, or for the root itself that it is still what it was.
    pub fn folder_stays(&self, root: &Path, root_real: &Path, folder: &Path) -> bool {
        if same_path(folder, root) {
            self.check_root(root, Some(root_real)).is_ok()
        } else {
            self.folder_stays_inside(root, root_real, folder, false)
        }
    }

    /// Whether a folder or a file of the root, one that need not be there yet, is protected by its name or by where it
    /// would be.
    pub fn protected_folder(&self, root: &Path, root_real: &Path, folder: &Path) -> bool {
        if self.is_protected(folder) {
            return true;
        }
        let rest: PathBuf = folder
            .components()
            .skip(root.components().count())
            .collect();
        self.is_protected(&root_real.join(rest))
    }

    /// Whether the place that a file goes to is free: nothing is there, or the very file under its name in another case.
    pub fn place_is_free(&self, source: &Path, target: &Path, id: &str) -> bool {
        self.facts(target)
            .is_none_or(|there| only_case(source, target) && there.id == id)
    }

    fn outcome_of(&self, error: MoveError, from: &Path) -> Moved {
        match error {
            MoveError::Exists => Moved::Exists,
            MoveError::Busy => Moved::Busy,
            // The old place is gone, or a folder on the way is: it is told by looking.
            MoveError::NotFound if self.facts(from).is_none() => Moved::Missing,
            MoveError::NotFound | MoveError::Denied | MoveError::Failed => Moved::Failed,
        }
    }

    /// Puts the file at the new place: nothing there is replaced and nothing is copied. `proceed` is the last word,
    /// asked right before each call. A rename of the letters alone that is refused goes by way of a name of its own.
    pub fn move_file(&self, from: &Path, to: &Path, proceed: &dyn Fn() -> bool) -> Moved {
        if !proceed() {
            return Moved::Held;
        }
        match self.platform.move_new(from, to) {
            Ok(()) => Moved::Moved,
            Err(MoveError::Exists | MoveError::Denied) if only_case(from, to) => {
                self.via_waiting_name(from, to, proceed)
            }
            Err(error) => self.outcome_of(error, from),
        }
    }

    fn via_waiting_name(&self, from: &Path, to: &Path, proceed: &dyn Fn() -> bool) -> Moved {
        let waiting = waiting_path(from);
        if !path_fits(&waiting) {
            return Moved::Failed;
        }
        if !proceed() {
            return Moved::Held;
        }
        if let Err(error) = self.platform.move_new(from, &waiting) {
            // The name to wait under is taken: nothing else is tried, as it could not be found again.
            return match self.outcome_of(error, from) {
                Moved::Exists => Moved::Failed,
                other => other,
            };
        }
        let refused = if proceed() {
            match self.platform.move_new(&waiting, to) {
                Ok(()) => return Moved::Moved,
                Err(error) => Some(error),
            }
        } else {
            None
        };
        // The way back is never held: a file is not left under a name that is not its own.
        match self.platform.move_new(&waiting, from) {
            Ok(()) => refused.map_or(Moved::Held, |error| self.outcome_of(error, from)),
            Err(MoveError::NotFound) => Moved::Missing,
            Err(_) => Moved::Stranded,
        }
    }
}
