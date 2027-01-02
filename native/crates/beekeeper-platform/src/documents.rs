//! The app's saved documents on disk (`JsonStore`): read with a few tries while another program has them, written beside
//! and renamed over, so that a write cut short leaves the old one.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub enum Document {
    Missing,
    Text(String),
    /// It is there and cannot be read now (antivirus or a sync program has it).
    Unreadable,
}

pub fn read(path: &Path) -> Document {
    let mut attempt = 0;
    loop {
        match fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                return Document::Text(text.trim_start_matches('\u{feff}').to_string());
            }
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return Document::Missing;
            }
            Err(_) if attempt < 4 => {
                attempt += 1;
                sleep(Duration::from_millis(50 * attempt));
            }
            Err(_) => return Document::Unreadable,
        }
    }
}

/// The settings that the Electron app's settings file holds; None while the file is there and cannot be read. One that is
/// damaged gives its backup's.
pub fn settings(path: &Path) -> Option<Value> {
    let user = match read(path) {
        Document::Unreadable => return None,
        Document::Missing => None,
        Document::Text(text) => serde_json::from_str::<Value>(&text)
            .ok()
            .or_else(|| backup(path)),
    };
    Some(beekeeper_core::settings::read_stored(user.as_ref()))
}

/// The copy of the last settings that this app wrote, for when the file is damaged (LiquidNotch's `.prima`).
fn backup_of(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".bak");
    backup.into()
}

/// What the backup of `path` holds, where it reads.
fn backup(path: &Path) -> Option<Value> {
    match read(&backup_of(path)) {
        Document::Text(text) => serde_json::from_str(&text).ok(),
        _ => None,
    }
}

/// Said for a change that restricts Beekeeper and could not be written (`NOT_SAVED`, src/main/ipc/handlers.ts).
const NOT_SAVED: &str = "Beekeeper could not save that setting to your disk. It is changed for now, and it may go back when Beekeeper is started again. Try again in a moment.";

/// The settings file as this app reads and writes it. A change that restricts Beekeeper (the microphone turned off,
/// above all) and could not be written holds over whatever the file says, until a change is written.
pub struct SettingsFile {
    path: PathBuf,
    /// Taken for a whole read or change, so that they go one after another and are taken up in that order.
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    /// The restrictions that are not on the disk, in the order they were made.
    unwritten: Vec<Value>,
    /// The settings as last read or written, for while another program holds the file.
    last: Option<Value>,
}

impl Held {
    /// `settings` with what is not on the disk over them.
    fn over(&self, settings: Value) -> Value {
        self.unwritten.iter().fold(settings, |settings, patch| {
            beekeeper_core::settings::patched(&settings, patch).unwrap_or(settings)
        })
    }
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            held: Mutex::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives `keep` the settings to hold to; false, without it, while another program holds the file.
    pub fn read(&self, keep: impl FnOnce(Value)) -> bool {
        let mut held = self.held();
        let Some(stored) = settings(&self.path) else {
            return false;
        };
        held.last = Some(stored.clone());
        keep(held.over(stored));
        true
    }

    /// Writes a page's change into the file, as `SettingsStore.update` does: refused while another program holds the
    /// file, and one that is no JSON is put aside first and its backup taken. `keep` is given the settings to hold to:
    /// after a write, and after a restriction that could not be written.
    pub fn change(
        &self,
        patch: &Value,
        now: i64,
        keep: impl FnOnce(&Value),
    ) -> Result<Value, String> {
        let restriction = beekeeper_core::settings::restricts(patch).then(|| patch.clone());
        self.rewrite(
            now,
            |current| beekeeper_core::settings::patched(&current, patch),
            restriction,
            keep,
        )
    }

    /// Writes the shortcut `id` as `accelerator` (`SettingsStore.setHotkey`): the hotkeys are no part of a page's change.
    pub fn set_shortcut(
        &self,
        id: &str,
        accelerator: &str,
        now: i64,
        keep: impl FnOnce(&Value),
    ) -> Result<Value, String> {
        let set = |mut current: Value| {
            current["hotkeys"][id] = accelerator.into();
            Ok(current)
        };
        self.rewrite(now, set, None, keep)
    }

    fn rewrite(
        &self,
        now: i64,
        change: impl FnOnce(Value) -> Result<Value, String>,
        restriction: Option<Value>,
        keep: impl FnOnce(&Value),
    ) -> Result<Value, String> {
        let mut held = self.held();
        let stored = match read(&self.path) {
            Document::Unreadable => {
                Err("Another program holds the settings file. Try again.".to_string())
            }
            Document::Missing => Ok(None),
            Document::Text(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => Ok(Some(value)),
                Err(why) => {
                    eprintln!("The settings file could not be read; a copy is kept aside: {why}");
                    // A copy, not a move: until a good file takes its place, reads go on with the backup.
                    copy_aside(&self.path, now)
                        .map(|()| backup(&self.path))
                        .map_err(|error| error.to_string())
                }
            },
        };
        let current = match &stored {
            Ok(stored) => beekeeper_core::settings::read_stored(stored.as_ref()),
            Err(_) => held
                .last
                .clone()
                .unwrap_or_else(beekeeper_core::settings::locked),
        };
        let next = change(held.over(current))?;
        let written = stored.and_then(|stored| {
            serde_json::to_string_pretty(&written_over(stored, &next))
                .map_err(std::io::Error::from)
                .and_then(|text| {
                    write(&self.path, &text)?;
                    // Not by `write`: its `.tmp` of a `.bak` file is the Electron app's temporary file.
                    let backup = backup_of(&self.path);
                    if let Err(why) = replace(&backup, |file| file.write_all(text.as_bytes())) {
                        eprintln!("The settings have no backup: {why}");
                    }
                    Ok(())
                })
                .map_err(|error| format!("Your change couldn't be saved: {}", error.kind()))
        });
        match (written, restriction) {
            (Ok(()), _) => {
                held.unwritten.clear();
                held.last = Some(next.clone());
                keep(&next);
                Ok(next)
            }
            (Err(why), Some(patch)) => {
                eprintln!("A restriction holds for this session only: {why}");
                held.unwritten.push(patch);
                keep(&next);
                Err(NOT_SAVED.to_string())
            }
            (Err(why), None) => Err(why),
        }
    }
}

/// Removes the copy of `name` that the Electron app keeps in its `folder`, and what a write or the end of that app may
/// have left of it beside (`<name>.tmp`, `<name>.exit.tmp`, `JsonStore`), when what it holds was cleared. One that is
/// not there is done; all are tried before a failure is said.
pub fn remove_copy(folder: &Path, name: &str) -> std::io::Result<()> {
    let mut failed = None;
    for file in [
        name.to_string(),
        format!("{name}.tmp"),
        format!("{name}.exit.tmp"),
    ] {
        match fs::remove_file(folder.join(file)) {
            Err(error) if error.kind() != ErrorKind::NotFound => failed = Some(error),
            _ => {}
        }
    }
    failed.map_or(Ok(()), Err)
}

/// `next` written over what the file held, so that what a newer version wrote and this one does not know stays.
fn written_over(stored: Option<Value>, next: &Value) -> Value {
    let Some(mut file) = stored.filter(Value::is_object) else {
        return next.clone();
    };
    merge(&mut file, next);
    file
}

/// `next` over `kept`, object by object: what a newer version added inside an object stays too.
fn merge(kept: &mut Value, next: &Value) {
    match (kept, next) {
        (Value::Object(kept), Value::Object(next)) => {
            for (key, value) in next {
                merge(kept.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (kept, next) => *kept = next.clone(),
    }
}

/// Keeps a file that is not what it should be as `<name>.corrupt-<now>`.
fn put_aside(path: &Path, now: i64) -> std::io::Result<()> {
    fs::rename(path, aside(path, now))
}

/// A copy of one that stays until a good file takes its place.
fn copy_aside(path: &Path, now: i64) -> std::io::Result<()> {
    fs::copy(path, aside(path, now)).map(drop)
}

fn aside(path: &Path, now: i64) -> PathBuf {
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".corrupt-{now}"));
    aside.into()
}

pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    let mut attempt = 0;
    loop {
        match fs::rename(&temporary, path) {
            Err(_) if attempt < 5 => {
                attempt += 1;
                sleep(Duration::from_millis(20 * attempt));
            }
            result => return result,
        }
    }
}

/// Writes a file that the user chose, over the one there: `fill` writes a new file beside it, which takes its name only
/// when all of it is on the disk, so that a write that fails leaves the old one as it was.
pub fn replace(
    path: &Path,
    fill: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let temporary = path.with_file_name(format!(".beekeeper-{}-{nanos}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = fill(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let moved = written.and_then(|()| fs::rename(&temporary, path));
    if moved.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    moved
}

/// Opens a document. One that is missing is first copied from `earlier` (the Electron app's), when that one reads; one
/// that is not what it should be is put aside as `<name>.corrupt-<now>`, and the app starts fresh. While it cannot be
/// put aside, or the earlier one is there and cannot be read or copied, it counts as unreadable, so that nothing is
/// written over or in place of it.
pub fn open<T: Default>(
    path: &Path,
    earlier: Option<&Path>,
    now: i64,
    load: impl Fn(&str) -> Result<T, String>,
    unreadable: impl FnOnce() -> T,
) -> T {
    if read(path) == Document::Missing
        && let Some(earlier) = earlier
    {
        match read(earlier) {
            Document::Unreadable => return unreadable(),
            Document::Text(text) if load(&text).is_ok() => {
                if let Err(error) = write(path, &text) {
                    eprintln!("The Electron app's file could not be copied: {error}");
                    return unreadable();
                }
            }
            _ => {}
        }
    }
    match read(path) {
        Document::Missing => T::default(),
        Document::Unreadable => unreadable(),
        Document::Text(text) => load(&text).unwrap_or_else(|why| {
            eprintln!("A file of Beekeeper could not be read and is put aside: {why}");
            match put_aside(path, now) {
                Ok(()) => T::default(),
                Err(error) => {
                    eprintln!("It could not be put aside: {error}");
                    unreadable()
                }
            }
        }),
    }
}
