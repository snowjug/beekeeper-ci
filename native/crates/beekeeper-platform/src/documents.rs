//! The app's saved documents on disk (`JsonStore`): read with a few tries while another program has them, written beside
//! and renamed over, so that a write cut short leaves the old one.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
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

/// The settings that the Electron app's settings file holds; None while the file is there and cannot be read.
pub fn settings(path: &Path) -> Option<Value> {
    let user = match read(path) {
        Document::Unreadable => return None,
        Document::Missing => None,
        Document::Text(text) => serde_json::from_str::<Value>(&text).ok(),
    };
    Some(beekeeper_core::settings::read_stored(user.as_ref()))
}

/// One change of the settings at a time.
static CHANGING: Mutex<()> = Mutex::new(());

/// Writes a page's change into the settings file, as `SettingsStore.update` does: refused while another program holds
/// the file, and one that is no JSON is put aside first. `keep` is given the settings and whether they reached the disk.
/// Changes go one after another, from the read until `keep` has them, so that none is lost under another and they are
/// taken up in the order they were written.
pub fn change_settings(
    path: &Path,
    patch: &Value,
    now: i64,
    keep: impl FnOnce(&Value, bool),
) -> Result<Value, String> {
    rewrite(
        path,
        now,
        |current| beekeeper_core::settings::patched(&current, patch),
        keep,
    )
}

/// Writes the shortcut `id` as `accelerator` (`SettingsStore.setHotkey`): the hotkeys are no part of a page's change.
pub fn set_shortcut(
    path: &Path,
    id: &str,
    accelerator: &str,
    now: i64,
    keep: impl FnOnce(&Value, bool),
) -> Result<Value, String> {
    let set = |mut current: Value| {
        current["hotkeys"][id] = accelerator.into();
        Ok(current)
    };
    rewrite(path, now, set, keep)
}

fn rewrite(
    path: &Path,
    now: i64,
    change: impl FnOnce(Value) -> Result<Value, String>,
    keep: impl FnOnce(&Value, bool),
) -> Result<Value, String> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let stored = match read(path) {
        Document::Unreadable => {
            return Err("Another program holds the settings file. Try again.".to_string());
        }
        Document::Missing => None,
        Document::Text(text) => match serde_json::from_str::<Value>(&text) {
            Ok(value) => Some(value),
            Err(why) => {
                eprintln!("The settings file could not be read and is put aside: {why}");
                put_aside(path, now).map_err(|error| error.to_string())?;
                None
            }
        },
    };
    let current = beekeeper_core::settings::read_stored(stored.as_ref());
    let next = change(current)?;
    let written = serde_json::to_string_pretty(&written_over(stored, &next))
        .map_err(std::io::Error::from)
        .and_then(|text| write(path, &text));
    keep(&next, written.is_ok());
    written.map_err(|error| format!("Your change couldn't be saved: {}", error.kind()))?;
    Ok(next)
}

/// `next` written over what the file held, so that what a newer version wrote and this one does not know stays.
fn written_over(stored: Option<Value>, next: &Value) -> Value {
    let Some(Value::Object(mut file)) = stored else {
        return next.clone();
    };
    for (section, values) in next.as_object().into_iter().flatten() {
        match (file.get_mut(section), values) {
            (Some(Value::Object(kept)), Value::Object(values)) => {
                for (field, value) in values {
                    kept.insert(field.clone(), value.clone());
                }
            }
            _ => {
                file.insert(section.clone(), values.clone());
            }
        }
    }
    Value::Object(file)
}

/// Keeps a file that is not what it should be as `<name>.corrupt-<now>`.
fn put_aside(path: &Path, now: i64) -> std::io::Result<()> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".corrupt-{now}"));
    fs::rename(path, aside)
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
