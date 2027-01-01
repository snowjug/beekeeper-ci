//! The files that wait on the notch's shelf: only where they are, nothing is moved. What has no place on the disk, or is
//! about to lose it (pictures of a browser, attachments, files of an open archive), is copied into a temporary folder of
//! Beekeeper's.
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::Value;

/// More would be a store room.
pub const MAX_ITEMS: usize = 30;
/// The most of one file that is copied.
pub const MAX_COPY_BYTES: u64 = 256 * 1024 * 1024;
/// A copy that is off the shelf stays this long: what received it may still be reading it.
const COPIES_KEPT: Duration = Duration::from_secs(24 * 3600);
/// What a click opens: pictures, sound, video and documents that run nothing. All else, a shortcut too, is shown in its
/// folder, so that a click never starts anything.
const OPENS: &[&str] = &[
    "aac", "avi", "avif", "bmp", "csv", "docx", "epub", "flac", "gif", "heic", "ico", "jpeg",
    "jpg", "json", "log", "m4a", "m4v", "md", "mkv", "mov", "mp3", "mp4", "odp", "ods", "odt",
    "ogg", "opus", "pdf", "png", "pptx", "rtf", "tif", "tiff", "txt", "wav", "webm", "webp", "wma",
    "wmv", "xlsx", "zip",
];

/// Whether the shelf takes files (`notch.shelf`).
pub fn enabled(settings: &Value) -> bool {
    settings["notch"]["shelf"] != false
}

/// Whether a click may open this file; folders open too.
pub fn opens(path: &Path) -> bool {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| OPENS.contains(&extension.as_str()))
}

/// Where the copies go: `Beekeeper\shelf` in the temporary folder.
pub fn copies_folder() -> PathBuf {
    std::env::temp_dir().join("Beekeeper").join("shelf")
}

/// A new folder of its own under `copies`, so that nothing is written over.
pub fn new_place(copies: &Path) -> Option<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_millis();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = copies.join(format!("{stamp}-{next}"));
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// A file that is only inside the program that it is dragged from (a picture of a browser, an attachment of mail), for the
/// window that takes the drop: written into `copies` under a safe name and marked as from the internet, so that Windows
/// asks before it is opened.
pub fn save_virtual(copies: &Path, name: &str, data: &[u8]) -> Option<PathBuf> {
    if data.is_empty() || data.len() as u64 > MAX_COPY_BYTES {
        return None;
    }
    let path = new_place(copies)?.join(safe_name(name));
    std::fs::write(&path, data).ok()?;
    if cfg!(windows) {
        let mut zone = path.clone().into_os_string();
        zone.push(":Zone.Identifier");
        let _ = std::fs::write(zone, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    Some(path)
}

/// The name comes from another program: only its last part, without what a file name cannot hold.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['\\', '/']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| {
            let barred = c.is_control() || "<>:\"|?*".contains(c);
            if barred { '_' } else { c }
        })
        .take(120)
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    match (clean.is_empty(), device) {
        (true, _) => "file".to_string(),
        (_, true) => format!("_{clean}"),
        _ => clean.to_string(),
    }
}

/// A file or folder on the shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
}

impl Item {
    fn new(id: u64, path: PathBuf) -> Self {
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let folder = path.is_dir();
        Self {
            id,
            path,
            name,
            folder,
        }
    }
}

#[derive(Default)]
struct State {
    items: Vec<Item>,
    last_id: u64,
    /// While items are dragged off the notch: whether they were let go on it again.
    dragging: Option<bool>,
}

/// The shelf as the app shares it: the newest first, its paths kept in a file between runs.
pub struct Shelf {
    state: Mutex<State>,
    file: PathBuf,
    copies: PathBuf,
    temporary: PathBuf,
    changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Shelf {
    /// The shelf whose paths are kept in `file`, with its copies in `copies` (`copies_folder`); the files of `temporary`,
    /// the PC's temporary folder, are copied there. Copies that are off the shelf go after a day. It reads the disk: not
    /// on a window's thread.
    pub fn open(file: PathBuf, copies: PathBuf, temporary: PathBuf) -> Self {
        let paths: Vec<PathBuf> = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let mut state = State::default();
        for path in paths.into_iter().filter(|path| !gone(path)).take(MAX_ITEMS) {
            state.last_id += 1;
            state.items.push(Item::new(state.last_id, path));
        }
        let shelf = Self {
            state: Mutex::new(state),
            file,
            copies,
            temporary,
            changed: OnceLock::new(),
        };
        shelf.clean(COPIES_KEPT);
        shelf
    }

    /// Set once: called after each change, so that the panel shows it.
    pub fn on_change(&self, changed: impl Fn() + Send + Sync + 'static) {
        let _ = self.changed.set(Box::new(changed));
    }

    pub fn items(&self) -> Vec<Item> {
        self.lock().items.clone()
    }

    pub fn get(&self, id: u64) -> Option<Item> {
        self.lock().items.iter().find(|item| item.id == id).cloned()
    }

    /// Takes the files dropped on the notch. Those of the temporary folder are copied first, as archives and mail delete
    /// them once the drag ends: call it before the drop returns.
    pub fn drop_files(&self, paths: &[PathBuf]) {
        // Its own files, dragged off and let go on the notch again.
        if let Some(back) = &mut self.lock().dragging {
            *back = true;
            return;
        }
        let kept: Vec<PathBuf> = paths
            .iter()
            .take(MAX_ITEMS)
            .map(|path| self.secured(path))
            .collect();
        self.change(|state| {
            for path in kept {
                // One that is there already comes to the top rather than showing twice.
                state.items.retain(|item| !same_path(&item.path, &path));
                state.last_id += 1;
                state.items.insert(0, Item::new(state.last_id, path));
            }
            state.items.truncate(MAX_ITEMS);
        });
    }

    pub fn remove(&self, id: u64) {
        self.change(|state| state.items.retain(|item| item.id != id));
    }

    pub fn clear(&self) {
        self.change(|state| state.items.clear());
    }

    /// Takes off what was deleted or moved, not what is on a drive that is away. A network drive may keep it waiting.
    pub fn prune(&self) {
        let items = self.items();
        let lost: Vec<u64> = items
            .iter()
            .filter(|item| gone(&item.path))
            .map(|item| item.id)
            .collect();
        if !lost.is_empty() {
            self.change(|state| state.items.retain(|item| !lost.contains(&item.id)));
        }
    }

    /// A drag off the notch begins: the paths of these items. Until `dragged`, what is dropped on the notch is its own.
    pub fn dragging(&self, ids: &[u64]) -> Vec<PathBuf> {
        let mut state = self.lock();
        state.dragging = Some(false);
        let chosen = state.items.iter().filter(|item| ids.contains(&item.id));
        chosen.map(|item| item.path.clone()).collect()
    }

    /// The drag ended: what another program took leaves the shelf, unless it was let go on the notch again.
    pub fn dragged(&self, ids: &[u64], taken: bool) {
        let back = self.lock().dragging.take() == Some(true);
        if taken && !back {
            self.change(|state| state.items.retain(|item| !ids.contains(&item.id)));
        }
    }

    /// Removes the copies older than `age` that are off the shelf.
    pub fn clean(&self, age: Duration) {
        let items = self.items();
        for entry in std::fs::read_dir(&self.copies)
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            let old = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                .is_some_and(|since| since >= age);
            if old && path.is_dir() && !items.iter().any(|item| item.path.starts_with(&path)) {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
    }

    /// A copy of a file of the temporary folder, which may soon be deleted; any other path as it is.
    fn secured(&self, path: &Path) -> PathBuf {
        let under = |folder: &Path| {
            let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
            lower(path).starts_with(lower(folder))
        };
        let small = std::fs::metadata(path)
            .is_ok_and(|file| file.is_file() && file.len() <= MAX_COPY_BYTES);
        if !under(&self.temporary) || under(&self.copies) || !small {
            return path.to_path_buf();
        }
        let copy = new_place(&self.copies)
            .zip(path.file_name())
            .map(|(folder, name)| folder.join(name));
        match copy {
            Some(copy) if std::fs::copy(path, &copy).is_ok() => copy,
            _ => path.to_path_buf(),
        }
    }

    /// Makes a change and, when it changed something, saves the list and tells of it.
    fn change(&self, act: impl FnOnce(&mut State)) {
        {
            let mut state = self.lock();
            let before = state.items.clone();
            act(&mut state);
            if state.items == before {
                return;
            }
            self.save(&state.items);
        }
        if let Some(changed) = self.changed.get() {
            changed();
        }
    }

    fn save(&self, items: &[Item]) {
        let paths: Vec<_> = items
            .iter()
            .map(|item| item.path.to_string_lossy())
            .collect();
        let written = self.file.with_extension("json.tmp");
        if let Ok(json) = serde_json::to_string_pretty(&paths)
            && std::fs::write(&written, json).is_ok()
        {
            let _ = std::fs::rename(&written, &self.file);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Deleted or moved, and not only on a drive that is away.
fn gone(path: &Path) -> bool {
    !path.exists() && path.ancestors().last().is_some_and(Path::exists)
}

/// As Windows compares names.
fn same_path(one: &Path, other: &Path) -> bool {
    one.as_os_str().eq_ignore_ascii_case(other.as_os_str())
}
