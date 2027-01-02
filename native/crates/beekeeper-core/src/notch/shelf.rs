//! The files that wait on the notch's shelf: only where they are, nothing is moved. What has no place on the disk, or is
//! about to lose it (pictures of a browser, attachments, files of an open archive), is copied into a folder of
//! Beekeeper's data and marked as from the internet.
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::Value;

/// More would be a store room.
pub const MAX_ITEMS: usize = 30;
/// The most of one file that is copied.
pub const MAX_COPY_BYTES: u64 = 256 * 1024 * 1024;
/// Copies above this are made on a thread of their own, so that the drop does not wait; the file is opened before the
/// drop returns, so it is read even once its program deletes it (LiquidNotch copies all inside the drop and freezes).
const IN_THE_DROP: u64 = 8 * 1024 * 1024;
/// A copy that is off the shelf stays this long: what received it may still be reading it.
const COPIES_KEPT: Duration = Duration::from_secs(24 * 3600);
/// The mark that makes Windows ask before it opens a file.
const FROM_INTERNET: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";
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

/// Whether a click may open this file.
pub fn opens(path: &Path) -> bool {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| OPENS.contains(&extension.as_str()))
}

/// What a click may open: a folder, unless its name ends as a program's ("Tools.{20D04FE0-…}" opens that program's
/// window), else a file of `OPENS`.
pub fn may_open(path: &Path, folder: bool) -> bool {
    if folder {
        !path
            .extension()
            .is_some_and(|extension| extension.to_string_lossy().starts_with('{'))
    } else {
        opens(path)
    }
}

/// Whether `path` is inside `folder`, however each is spelt: Windows may give the temporary folder in 8.3 names
/// (`RUNNER~1`) while what is dragged comes with long ones, which LiquidNotch takes for another folder and so loses.
fn within(path: &Path, folder: &Path) -> bool {
    let full = |path: &Path| {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let real = real.to_string_lossy().to_lowercase();
        PathBuf::from(real.strip_prefix(r"\\?\").unwrap_or(&real))
    };
    full(path).starts_with(full(folder))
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
    mark_from_internet(&path, None);
    Some(path)
}

fn zone_of(path: &Path) -> PathBuf {
    let mut zone = path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    PathBuf::from(zone)
}

/// Marks a copy as from the internet; one that already has a mark (`had`, or copied with the file) keeps it.
fn mark_from_internet(path: &Path, had: Option<Vec<u8>>) {
    let zone = zone_of(path);
    if cfg!(windows) && (had.is_some() || std::fs::metadata(&zone).is_err()) {
        let _ = std::fs::write(zone, had.as_deref().unwrap_or(FROM_INTERNET));
    }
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
    /// What the last `clear` took off.
    cleared: Vec<Item>,
}

/// The shelf as the app shares it: the newest first, its paths kept in a file between runs.
pub struct Shelf {
    shared: Arc<Shared>,
    copies: PathBuf,
    temporary: PathBuf,
}

/// What a thread that copies a big file adds it to.
struct Shared {
    state: Mutex<State>,
    file: PathBuf,
    changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Shelf {
    /// The shelf whose paths are kept in `file`, with its copies in `copies`; the files of `temporary`, the PC's
    /// temporary folder, are copied there. Copies that are off the shelf go after a day. It reads the disk: not on a
    /// window's thread.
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
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                file,
                changed: OnceLock::new(),
            }),
            copies,
            temporary,
        };
        shelf.clean(COPIES_KEPT);
        shelf
    }

    /// Set once: called after each change, so that the panel shows it.
    pub fn on_change(&self, changed: impl Fn() + Send + Sync + 'static) {
        let _ = self.shared.changed.set(Box::new(changed));
    }

    pub fn items(&self) -> Vec<Item> {
        self.shared.lock().items.clone()
    }

    pub fn get(&self, id: u64) -> Option<Item> {
        self.shared
            .lock()
            .items
            .iter()
            .find(|item| item.id == id)
            .cloned()
    }

    /// Takes the files dropped on the notch. Those of the temporary folder are copied first, as archives and mail delete
    /// them once the drag ends: call it before the drop returns.
    pub fn drop_files(&self, paths: &[PathBuf]) {
        // Its own files, dragged off and let go on the notch again.
        if let Some(back) = &mut self.shared.lock().dragging {
            *back = true;
            return;
        }
        let kept: Vec<PathBuf> = paths
            .iter()
            .take(MAX_ITEMS)
            .filter_map(|path| self.secured(path))
            .collect();
        self.shared.add(kept);
    }

    /// Takes what was dropped from inside another program (a browser's picture, a mail attachment): each name and its
    /// bytes, written into the copies. Big ones are written on a thread of their own, so that the drop does not wait.
    pub fn drop_bytes(&self, files: Vec<(String, Vec<u8>)>) {
        let size: u64 = files.iter().map(|(_, data)| data.len() as u64).sum();
        let copies = self.copies.clone();
        let shared = Arc::clone(&self.shared);
        let save = move || {
            let saved = files
                .iter()
                .take(MAX_ITEMS)
                .filter_map(|(name, data)| save_virtual(&copies, name, data))
                .collect();
            shared.add(saved);
        };
        if size <= IN_THE_DROP {
            save();
        } else if let Err(error) = std::thread::Builder::new()
            .name("notch-shelf-save".into())
            .spawn(save)
        {
            eprintln!("What was dropped could not be kept: {error}");
        }
    }

    pub fn remove(&self, id: u64) {
        self.shared
            .change(|state| state.items.retain(|item| item.id != id));
    }

    pub fn clear(&self) {
        self.shared.change(|state| {
            let cleared = std::mem::take(&mut state.items);
            if !cleared.is_empty() {
                state.cleared = cleared;
            }
        });
    }

    /// Puts back what the last `clear` took off and is still there (LiquidNotch has no way back): how many.
    pub fn restore(&self) -> usize {
        let mut back = 0;
        self.shared.change(|state| {
            for item in std::mem::take(&mut state.cleared) {
                let there = state
                    .items
                    .iter()
                    .any(|other| same_path(&other.path, &item.path));
                if !there && !gone(&item.path) && state.items.len() < MAX_ITEMS {
                    state.items.push(item);
                    back += 1;
                }
            }
        });
        back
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
            self.shared
                .change(|state| state.items.retain(|item| !lost.contains(&item.id)));
        }
    }

    /// A drag off the notch begins: the paths of these items. Until `dragged`, what is dropped on the notch is its own.
    pub fn dragging(&self, ids: &[u64]) -> Vec<PathBuf> {
        let mut state = self.shared.lock();
        state.dragging = Some(false);
        let chosen = state.items.iter().filter(|item| ids.contains(&item.id));
        chosen.map(|item| item.path.clone()).collect()
    }

    /// The drag ended: what another program took leaves the shelf, unless it was let go on the notch again.
    pub fn dragged(&self, ids: &[u64], taken: bool) {
        let back = self.shared.lock().dragging.take() == Some(true);
        if taken && !back {
            self.shared
                .change(|state| state.items.retain(|item| !ids.contains(&item.id)));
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

    /// Where a dropped file is to be: one of the temporary folder, which may soon be deleted, is copied and marked as
    /// from the internet, as LiquidNotch marks its copies; any other path as it is. None while a big one is copied on a
    /// thread of its own, which then adds it.
    fn secured(&self, path: &Path) -> Option<PathBuf> {
        let size = std::fs::metadata(path)
            .ok()
            .filter(|file| file.is_file())
            .map(|file| file.len())
            .filter(|&size| size <= MAX_COPY_BYTES)
            .filter(|_| within(path, &self.temporary) && !within(path, &self.copies));
        let Some(size) = size else {
            return Some(path.to_path_buf());
        };
        let Some(copy) = new_place(&self.copies)
            .zip(path.file_name())
            .map(|(folder, name)| folder.join(name))
        else {
            return Some(path.to_path_buf());
        };
        if size <= IN_THE_DROP {
            if std::fs::copy(path, &copy).is_err() {
                return Some(path.to_path_buf());
            }
            mark_from_internet(&copy, None);
            return Some(copy);
        }
        // Both read now, while the file is there; the copy is made after the drop returns.
        let zone = cfg!(windows)
            .then(|| std::fs::read(zone_of(path)).ok())
            .flatten();
        let Ok(source) = std::fs::File::open(path) else {
            return Some(path.to_path_buf());
        };
        let shared = Arc::clone(&self.shared);
        let original = path.to_path_buf();
        let fallback = original.clone();
        let copying = std::thread::Builder::new()
            .name("notch-shelf-copy".into())
            .spawn(move || {
                let mut source = source.take(MAX_COPY_BYTES);
                let done = std::fs::File::create(&copy)
                    .and_then(|mut to| std::io::copy(&mut source, &mut to));
                if done.is_ok() {
                    mark_from_internet(&copy, zone);
                    shared.add(vec![copy]);
                } else {
                    let _ = std::fs::remove_file(&copy);
                    if !gone(&original) {
                        shared.add(vec![original]);
                    }
                }
            });
        copying.is_err().then_some(fallback)
    }
}

impl Shared {
    /// Puts `paths` at the top; one that is there already comes up rather than showing twice.
    fn add(&self, paths: Vec<PathBuf>) {
        self.change(|state| {
            for path in paths {
                state.items.retain(|item| !same_path(&item.path, &path));
                state.last_id += 1;
                state.items.insert(0, Item::new(state.last_id, path));
            }
            state.items.truncate(MAX_ITEMS);
        });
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
