// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The files still coming into Downloads, from samples of the folder: a browser's partial files and files that keep
//! growing, with their size, speed and the name that they will have. A finished one drops out; hidden and system files
//! are never listed. Nothing watches the folder: it is looked at when `sample` is called, about once a second.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::Download;

/// What browsers and download managers add to the name of a file that is still coming.
const PARTIAL: [&str; 7] = [
    ".crdownload",
    ".part",
    ".partial",
    ".download",
    ".opdownload",
    ".aria2",
    ".!ut",
];
/// A partial file is listed once it has grown for this long: what ends at once needs no bubble.
const PARTIAL_AFTER: Duration = Duration::from_millis(1900);
/// A file without such an ending must be seen to grow for this long, as a copy or a save may grow it once.
const PLAIN_AFTER: Duration = Duration::from_secs(3);
/// One that has not grown for this long is paused, abandoned or done.
const STALLED: Duration = Duration::from_secs(8);

/// Each file as the folder's listing tells it: its size and when it changed.
type Listing = HashMap<OsString, (u64, Option<SystemTime>)>;

/// Follows the files coming into one folder.
#[derive(Debug)]
pub struct Downloads {
    folder: PathBuf,
    /// The last listing; None before the first.
    listed: Option<Listing>,
    /// The files that may be coming: partial ones, and new or changed ones.
    watched: HashMap<OsString, Growth>,
}

impl Downloads {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            listed: None,
            watched: HashMap::new(),
        }
    }

    /// The files coming at `now`, the largest first.
    pub fn sample(&mut self, now: Instant) -> Vec<Download> {
        let Some(listing) = list(&self.folder) else {
            self.listed = None;
            self.watched.clear();
            return Vec::new();
        };
        let mut coming = Vec::new();
        for (name, stamp) in &listing {
            let text = name.to_string_lossy();
            let partial = stem_of_partial(&text).is_some();
            let changed = self
                .listed
                .as_ref()
                .is_some_and(|before| before.get(name) != Some(stamp));
            if !partial && !changed && !self.watched.contains_key(name) {
                continue;
            }
            let path = self.folder.join(name);
            // The listing may give an old size of a file that is being written: the file is asked.
            let Ok(bytes) = std::fs::metadata(&path).map(|file| file.len()) else {
                continue;
            };
            let growth = self
                .watched
                .entry(name.clone())
                .and_modify(|growth| growth.step(bytes, now, partial))
                .or_insert_with(|| Growth::new(bytes, now));
            if growth.coming(now, partial) {
                coming.push(Download {
                    name: final_name(&text, |other| listing.contains_key(OsStr::new(other))),
                    bytes,
                    speed: growth.speed.round() as u64,
                    path,
                });
            }
        }
        // A plain file that stalled is watched again when its listing changes.
        self.watched.retain(|name, growth| {
            listing.contains_key(name)
                && (stem_of_partial(&name.to_string_lossy()).is_some() || !growth.stalled(now))
        });
        self.listed = Some(listing);
        coming.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        coming
    }
}

/// How a watched file has grown.
#[derive(Debug)]
struct Growth {
    bytes: u64,
    looked: Instant,
    /// When it last grew, or was first looked at.
    active: Instant,
    /// Since when it grows.
    since: Option<Instant>,
    /// Bytes a second, smoothed.
    speed: f64,
}

impl Growth {
    fn new(bytes: u64, now: Instant) -> Self {
        Self {
            bytes,
            looked: now,
            active: now,
            since: None,
            speed: 0.0,
        }
    }

    fn step(&mut self, bytes: u64, now: Instant, partial: bool) {
        let seconds = now.saturating_duration_since(self.looked).as_secs_f64();
        let rate = bytes.saturating_sub(self.bytes) as f64 / seconds.max(0.05);
        self.speed = if self.since.is_none() {
            rate
        } else {
            self.speed + (rate - self.speed) * 0.3
        };
        if bytes > self.bytes {
            // A partial file has grown since the last look; a plain one must be seen to grow again.
            let from = if partial { self.looked } else { now };
            self.since = self.since.or(Some(from));
            self.active = now;
        }
        self.bytes = bytes;
        self.looked = now;
    }

    /// Whether it has grown for long enough and has not stalled.
    fn coming(&self, now: Instant, partial: bool) -> bool {
        let enough = if partial { PARTIAL_AFTER } else { PLAIN_AFTER };
        self.since
            .is_some_and(|since| self.active.saturating_duration_since(since) >= enough)
            && !self.stalled(now)
    }

    fn stalled(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.active) >= STALLED
    }
}

/// The folder's files, without those that are never downloads; None when it cannot be read.
fn list(folder: &Path) -> Option<Listing> {
    let files = std::fs::read_dir(folder).ok()?.filter_map(|entry| {
        let entry = entry.ok()?;
        // Not through a link: a link in the folder is no file of it.
        let metadata = entry.metadata().ok()?;
        let name = entry.file_name();
        (metadata.is_file() && !ignored(&name.to_string_lossy(), &metadata))
            .then(|| (name, (metadata.len(), metadata.modified().ok())))
    });
    Some(files.collect())
}

/// Hidden and system files, temporary ones and editors' locks: never downloads.
fn ignored(name: &str, metadata: &Metadata) -> bool {
    name.starts_with(['.', '~'])
        || name.eq_ignore_ascii_case("desktop.ini")
        || without(name, ".tmp").is_some()
        || hidden(metadata)
}

#[cfg(windows)]
fn hidden(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_HIDDEN and FILE_ATTRIBUTE_SYSTEM.
    metadata.file_attributes() & (0x2 | 0x4) != 0
}

#[cfg(not(windows))]
fn hidden(_: &Metadata) -> bool {
    false
}

fn without<'a>(name: &'a str, ending: &str) -> Option<&'a str> {
    let at = name.len().checked_sub(ending.len())?;
    let tail = name.get(at..)?;
    tail.eq_ignore_ascii_case(ending).then(|| &name[..at])
}

/// The name without the ending that says it is still coming; None for a name without one.
fn stem_of_partial(name: &str) -> Option<&str> {
    PARTIAL.iter().find_map(|ending| without(name, ending))
}

/// The name that a partial file will have; empty while the browser has not chosen one ("Unconfirmed 81223.crdownload").
fn final_name(name: &str, exists: impl Fn(&str) -> bool) -> String {
    let Some(stem) = stem_of_partial(name) else {
        return name.to_string();
    };
    // Firefox writes "photo.k3Jx9QaZ.zip.part" beside an empty "photo.zip".
    let parts: Vec<&str> = stem.split('.').collect();
    if let [start @ .., random, ending] = parts.as_slice()
        && !start.is_empty()
        && random.len() == 8
        && random
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        let plain = format!("{}.{ending}", start.join("."));
        if exists(&plain) {
            return plain;
        }
    }
    // Chrome and Edge before the name is chosen: "Unconfirmed 81223", in the browser's language.
    let unnamed = !stem.contains('.')
        && stem.rsplit_once(' ').is_some_and(|(_, number)| {
            number.len() >= 4 && number.bytes().all(|b| b.is_ascii_digit())
        });
    if unnamed {
        String::new()
    } else {
        stem.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bk-coming-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: usize) {
        std::fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn a_partial_file_is_followed_until_it_is_done() {
        let dir = folder("partial");
        let part = dir.join("game.zip.crdownload");
        write(&part, 0);
        let mut downloads = Downloads::new(&dir);
        let t0 = Instant::now();
        let mut at = |second| downloads.sample(t0 + Duration::from_secs(second));
        assert!(at(0).is_empty());
        write(&part, 2_000);
        assert!(at(1).is_empty(), "just started");
        write(&part, 4_000);
        let expected = Download {
            name: "game.zip".into(),
            bytes: 4_000,
            speed: 2_000,
            path: part.clone(),
        };
        assert_eq!(at(2), [expected]);
        // Paused: it stays a while, then goes.
        assert_eq!(at(9).len(), 1);
        assert!(at(10).is_empty());
        write(&part, 5_000);
        assert_eq!(at(11).len(), 1, "resumed");
        std::fs::rename(&part, dir.join("game.zip")).unwrap();
        assert!(at(12).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_file_is_listed_once_it_keeps_growing() {
        let dir = folder("plain");
        write(&dir.join("old.iso"), 10);
        write(&dir.join("abandoned.iso.part"), 50);
        let mut downloads = Downloads::new(&dir);
        let t0 = Instant::now();
        let mut at = |second| downloads.sample(t0 + Duration::from_secs(second));
        assert!(at(0).is_empty());
        // Whole at once, as a copy may be.
        write(&dir.join("copied.pdf"), 5_000);
        assert!(at(1).is_empty());
        let stream = dir.join("stream.mp4");
        for second in 2..6 {
            write(&stream, second as usize * 1_000);
            assert!(at(second).is_empty(), "{second}");
        }
        write(&stream, 6_000);
        let expected = Download {
            name: "stream.mp4".into(),
            bytes: 6_000,
            speed: 1_000,
            path: stream.clone(),
        };
        assert_eq!(at(6), [expected]);
        assert!(at(14).is_empty(), "done");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hidden_temporary_and_lock_files_are_never_listed() {
        let dir = folder("ignored");
        let names = [
            ".com.google.Chrome.a1b2",
            ".movie.mkv.part",
            "~$letter.docx",
            "desktop.ini",
            "a1b2.tmp",
        ];
        let mut downloads = Downloads::new(&dir);
        let t0 = Instant::now();
        for second in 0..8 {
            for name in names {
                write(&dir.join(name), (second as usize + 1) * 1_000);
            }
            let coming = downloads.sample(t0 + Duration::from_secs(second));
            assert!(coming.is_empty(), "{coming:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn says_the_name_that_a_partial_file_will_have() {
        let exists = |name: &str| name == "photo.zip";
        for (partial, name) in [
            ("game.zip.crdownload", "game.zip"),
            ("Unconfirmed 81223.crdownload", ""),
            ("Non confermato 812233.crdownload", ""),
            ("photo.k3Jx9QaZ.zip.part", "photo.zip"),
            ("ubuntu.24.04.iso.part", "ubuntu.24.04.iso"),
            ("Holiday 2026.zip.CRDOWNLOAD", "Holiday 2026.zip"),
            ("setup.exe.opdownload", "setup.exe"),
            ("movie.mp4", "movie.mp4"),
        ] {
            assert_eq!(final_name(partial, exists), name, "{partial}");
        }
    }
}
