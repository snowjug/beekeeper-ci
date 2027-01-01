// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The files still coming into Downloads: a browser's partial files and files that keep growing, with their size, speed
//! and the name that they will have; and those that have just arrived from the internet. A finished one drops out;
//! hidden and system files are never listed. Nothing watches the folder: `sample` looks at it when called, every
//! `EVERY`, and lists it again only when the folder has changed.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::Download;

/// How often to call `sample`.
pub const EVERY: Duration = Duration::from_secs(1);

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
/// A stalled plain file that had grown is still watched this long, in case it goes on.
const FORGET: Duration = Duration::from_secs(600);
/// How long a new file may take to get its mark of the internet.
const MARKED_WITHIN: Duration = Duration::from_secs(20);
/// A change in the same tick as a listing may leave the folder's time as it was: one that fresh is listed again.
const SETTLED: Duration = Duration::from_secs(2);

/// Each file as the folder's listing tells it: its size and when it changed.
type Listing = HashMap<OsString, (u64, Option<SystemTime>)>;

/// A file that has just arrived from the internet, for the "Downloaded" drop-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    pub name: String,
    pub bytes: u64,
    /// For "show it in its folder".
    pub path: PathBuf,
}

impl Arrived {
    /// "Downloaded · 12 MB".
    pub fn detail(&self) -> String {
        let mb = self.bytes as f64 / 1_048_576.0;
        let size = if mb >= 1024.0 {
            format!("{:.1} GB", mb / 1024.0)
        } else if mb >= 1.0 {
            format!("{mb:.0} MB")
        } else {
            format!("{} KB", (self.bytes / 1024).max(1))
        };
        format!("Downloaded · {size}")
    }
}

/// Follows the files coming into one folder.
#[derive(Debug)]
pub struct Downloads {
    folder: PathBuf,
    /// The last listing; None before the first.
    listed: Option<Listing>,
    /// The folder's time of change at that listing, and whether it was too fresh to trust.
    modified: (Option<SystemTime>, bool),
    /// The files that may be coming: partial ones, and new or changed ones.
    watched: HashMap<OsString, Growth>,
    /// New files that wait for their mark of the internet, since when.
    arriving: HashMap<OsString, Instant>,
    arrived: Vec<Arrived>,
}

impl Downloads {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            listed: None,
            modified: (None, false),
            watched: HashMap::new(),
            arriving: HashMap::new(),
            arrived: Vec::new(),
        }
    }

    /// The files coming at `now`, the largest first.
    pub fn sample(&mut self, now: Instant) -> Vec<Download> {
        let Some(listing) = self.listing(now) else {
            self.watched.clear();
            self.arriving.clear();
            return Vec::new();
        };
        let mut coming = Vec::new();
        for (name, growth) in &mut self.watched {
            let path = self.folder.join(name);
            // The listing may give an old size of a file that is being written: the file is asked.
            let Ok(bytes) = std::fs::metadata(&path).map(|file| file.len()) else {
                continue;
            };
            let text = name.to_string_lossy();
            let partial = stem_of_partial(&text).is_some();
            growth.step(bytes, now, partial);
            if growth.coming(now, partial) {
                coming.push(Download {
                    name: final_name(&text, |other| listing.contains_key(OsStr::new(other))),
                    bytes,
                    speed: growth.speed.round() as u64,
                    path,
                });
            }
        }
        self.watched.retain(|name, growth| {
            stem_of_partial(&name.to_string_lossy()).is_some()
                || !growth.stalled(now)
                || (growth.since.is_some() && now.saturating_duration_since(growth.active) < FORGET)
        });
        self.announce(now);
        self.listed = Some(listing);
        coming.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        coming
    }

    /// The files that have arrived from the internet since the last call.
    pub fn arrived(&mut self) -> Vec<Arrived> {
        std::mem::take(&mut self.arrived)
    }

    /// The folder's files, listed again only when it has changed: names that come are watched, and finished ones
    /// that come wait for their mark. None when the folder cannot be read.
    fn listing(&mut self, now: Instant) -> Option<Listing> {
        let modified = std::fs::metadata(&self.folder)
            .and_then(|folder| folder.modified())
            .ok();
        let unchanged = modified.is_some() && (modified, false) == self.modified;
        let before = self.listed.take();
        if unchanged && before.is_some() {
            return before;
        }
        let listing = list(&self.folder)?;
        let fresh = modified.is_some_and(|at| !at.elapsed().is_ok_and(|age| age >= SETTLED));
        self.modified = (modified, fresh);
        for (name, stamp) in &listing {
            let text = name.to_string_lossy();
            let partial = stem_of_partial(&text).is_some();
            let old = before.as_ref().map(|before| before.get(name));
            // A file that is there at the first look is no news.
            if !partial && old == Some(None) {
                self.arriving.insert(name.clone(), now);
            }
            if partial || old.is_some_and(|old| old != Some(stamp)) {
                self.watched
                    .entry(name.clone())
                    .or_insert_with(|| Growth::new(stamp.0, now));
            }
        }
        // Firefox makes an empty file of the final name first: it is done when its partial file takes its place.
        if let Some(before) = &before {
            for gone in before.keys().filter(|gone| !listing.contains_key(*gone)) {
                let text = gone.to_string_lossy();
                if stem_of_partial(&text).is_none() {
                    continue;
                }
                let exists = |name: &str| listing.contains_key(OsStr::new(name));
                let done = OsString::from(final_name(&text, exists));
                if listing
                    .get(&done)
                    .is_some_and(|stamp| before.get(&done) != Some(stamp))
                {
                    self.arriving.insert(done, now);
                }
            }
        }
        self.watched.retain(|name, _| listing.contains_key(name));
        self.arriving.retain(|name, _| listing.contains_key(name));
        Some(listing)
    }

    /// Those that wait and have their mark and some bytes have arrived.
    fn announce(&mut self, now: Instant) {
        self.arriving.retain(|name, since| {
            let path = self.folder.join(name);
            let bytes = std::fs::metadata(&path).map_or(0, |file| file.len());
            if bytes > 0 && from_internet(&path) {
                self.arrived.push(Arrived {
                    name: name.to_string_lossy().into_owned(),
                    bytes,
                    path,
                });
                return false;
            }
            now.saturating_duration_since(*since) < MARKED_WITHIN
        });
    }
}

/// Browsers mark the files that they download (`Zone.Identifier`), so that copies and extractions are not announced.
fn from_internet(path: &Path) -> bool {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    std::fs::metadata(mark).is_ok()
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

/// Hidden and system files, temporary ones and editors' locks: never downloads. As LiquidNotch, a partial file is one
/// whatever its name begins with.
fn ignored(name: &str, metadata: &Metadata) -> bool {
    let temporary = name.starts_with(['.', '~'])
        || name.eq_ignore_ascii_case("desktop.ini")
        || without(name, ".tmp").is_some();
    hidden(metadata) || (temporary && stem_of_partial(name).is_none())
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

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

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
        proven(
            "T118",
            "a partial file shown once it grows, gone after 8 s without growing, and once done",
        );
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
    fn a_file_from_the_internet_is_announced_once() {
        let dir = folder("arrived");
        let mark = |name: &str| write(&dir.join(format!("{name}:Zone.Identifier")), 26);
        write(&dir.join("old.zip"), 10);
        mark("old.zip");
        let mut downloads = Downloads::new(&dir);
        let t0 = Instant::now();
        let mut at = |second| {
            downloads.sample(t0 + Duration::from_secs(second));
            downloads.arrived()
        };
        assert!(at(0).is_empty());
        // A copy has no mark.
        write(&dir.join("copy.zip"), 20);
        write(&dir.join("game.zip"), 2_000_000);
        mark("game.zip");
        let game = Arrived {
            name: "game.zip".into(),
            bytes: 2_000_000,
            path: dir.join("game.zip"),
        };
        assert_eq!(game.detail(), "Downloaded · 2 MB");
        assert_eq!(at(1), [game]);
        assert!(at(2).is_empty());

        // Firefox's empty placeholder, given up on long before its partial file takes its place.
        let part = dir.join("photo.k3Jx9QaZ.zip.part");
        write(&dir.join("photo.zip"), 0);
        write(&part, 5);
        assert!(at(3).is_empty());
        assert!(at(30).is_empty());
        std::fs::rename(&part, dir.join("photo.zip")).unwrap();
        mark("photo.zip");
        let names: Vec<String> = at(31).into_iter().map(|file| file.name).collect();
        assert_eq!(names, ["photo.zip"]);
        let _ = std::fs::remove_dir_all(dir);
        proven(
            "T122",
            "a finished file of the internet announced once with its size; a copy is not",
        );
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
        proven(
            "T120",
            "the finished file's name from a browser's temporary one, none for an unconfirmed one",
        );
    }
}
