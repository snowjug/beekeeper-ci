//! Downloading a pinned file: `src/main/speech/download.ts`, with what `modelManager.ts` adds for the wake word's model
//! (mirrors, and a dropped connection that got further does not count as a try). The bytes go to `<target>.part`, kept
//! for the next try or start of the app, which takes the target's name only when its size and SHA-256 are the pinned
//! ones.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// A try ends when nothing comes for this long.
pub const STALL: Duration = Duration::from_secs(20);
/// Fewer bytes than this in a stall's time is a stall too: a connection that only trickles is left for a new one.
const TRICKLE: u64 = 16 * 1024;
/// A body is read in pieces of this size.
const CHUNK: usize = 64 * 1024;
/// A cancel leaves a read that has not returned for this long.
const LEAVE: Duration = Duration::from_secs(2);
/// The wait before the second try, doubled before each one after it.
pub const BACKOFF: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(15);
/// The tries of each URL.
pub(crate) const ATTEMPTS: u32 = 5;
/// A dropped connection that got this much further starts the count of the tries again, for a patient download.
const FURTHER: u64 = 64 * 1024;
/// How often a wait looks whether it is cancelled.
const GLANCE: Duration = Duration::from_millis(100);
/// Progress is told at most this often.
const TELL_EVERY: Duration = Duration::from_millis(150);

/// The https side of a download: `beekeeper-platform` is the real one; the tests give their own.
pub trait Transport: Send + Sync {
    /// GETs `url` from byte `from` on (a Range request unless it is 0), following redirects: the status and the body. An
    /// error of kind `TimedOut`, here or from the body, is a stall; another error here is a server that was not reached.
    fn get(&self, url: &str, from: u64) -> io::Result<(u16, Box<dyn Read + Send>)>;
}

/// Why a download failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The server was not reached.
    Offline,
    Stalled,
    /// The connection broke off.
    Interrupted,
    EndedEarly,
    Http(u16),
    /// Not the pinned file: it was removed.
    Integrity,
    DiskFull,
    Permission,
    Cancelled,
    /// An archive without the pack's files, or with an entry that points outside it.
    Archive,
    /// Anything else of this PC.
    Other,
}

impl Failure {
    /// Whether trying again later may help.
    pub fn may_pass(self) -> bool {
        match self {
            Failure::Offline
            | Failure::Stalled
            | Failure::Interrupted
            | Failure::EndedEarly
            | Failure::Integrity => true,
            Failure::Http(status) => matches!(status, 408 | 425 | 429 | 500 | 502 | 503 | 504),
            _ => false,
        }
    }

    /// Another mirror would not help either.
    fn of_this_pc(self) -> bool {
        matches!(
            self,
            Failure::DiskFull | Failure::Permission | Failure::Cancelled | Failure::Other
        )
    }

    /// What the user is told of a speech pack (`download.ts`, `packManager.ts`).
    pub fn pack_message(self) -> String {
        let said = match self {
            Failure::Offline => {
                "Beekeeper could not reach the download server. Check your internet connection."
            }
            Failure::Stalled => "The download stalled. Retrying…",
            Failure::Interrupted => "The download was interrupted. Retrying…",
            Failure::EndedEarly => "The download ended early. Retrying…",
            Failure::Http(status) => {
                return format!("The download server answered with HTTP {status}.");
            }
            Failure::Integrity => {
                "The downloaded file did not match its checksum and was discarded."
            }
            Failure::DiskFull => "There is not enough free disk space for this download.",
            Failure::Permission => "Beekeeper cannot write to its models folder.",
            Failure::Cancelled => "The download was cancelled.",
            Failure::Archive => "Pack archive did not contain the expected files",
            Failure::Other => "The download could not be completed. Please try again.",
        };
        said.to_string()
    }

    /// What the user is told of the wake word's model (`describeModelError`); `again` while it is tried again by itself.
    pub fn model_message(self, again: bool) -> String {
        let said = match self {
            Failure::Offline => "No internet connection",
            Failure::Stalled | Failure::Interrupted | Failure::EndedEarly => {
                "The download was interrupted — it will resume"
            }
            Failure::Http(status) => {
                return format!("The download server returned an error (HTTP {status})");
            }
            Failure::Integrity if again => {
                "The downloaded file is corrupt (checksum mismatch); retrying…"
            }
            Failure::Integrity => "The downloaded file is corrupt (checksum mismatch)",
            Failure::DiskFull => "Not enough disk space",
            Failure::Permission => "Permission denied writing to the models folder",
            Failure::Cancelled => "The download was cancelled — it will resume next time",
            Failure::Archive | Failure::Other => "The speech model could not be downloaded",
        };
        said.to_string()
    }
}

/// A failure of the disk.
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        use io::ErrorKind as Kind;
        match error.kind() {
            Kind::StorageFull | Kind::QuotaExceeded | Kind::FileTooLarge => Failure::DiskFull,
            Kind::PermissionDenied | Kind::ReadOnlyFilesystem => Failure::Permission,
            _ => Failure::Other,
        }
    }
}

/// A file to download, from the first of `urls` that serves it.
pub struct Wanted<'a> {
    pub urls: &'a [String],
    pub target: &'a Path,
    pub bytes: u64,
    pub sha256: &'a str,
    /// A dropped connection that got further does not count as a try.
    pub patient: bool,
    pub backoff: Duration,
    /// A try ends when hardly anything comes for this long.
    pub stall: Duration,
}

/// How far a download is.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub received: u64,
    /// The try under way, from 1.
    pub attempt: u32,
    /// What the try before failed with, until bytes come again.
    pub retrying: Option<Failure>,
}

/// Downloads the file to its target: resumed from its part, tried again after a failure that may pass, and checked.
pub fn fetch(
    transport: &dyn Transport,
    wanted: &Wanted,
    cancel: &AtomicBool,
    told: &mut dyn FnMut(Progress),
) -> Result<(), Failure> {
    if let Some(folder) = wanted.target.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = part_of(wanted.target);
    let mut last = Failure::Offline;
    let mut retrying = None;
    for url in wanted.urls {
        let mut failed = 0;
        loop {
            let before = length(&part);
            let tried = attempt(transport, url, wanted, cancel, &mut |received| {
                told(Progress {
                    received,
                    attempt: failed + 1,
                    retrying: retrying.filter(|_| received <= before),
                });
            });
            last = match tried {
                Ok(()) => return Ok(()),
                Err(_) if cancel.load(Ordering::Acquire) => return Err(Failure::Cancelled),
                Err(failure) if failure.of_this_pc() => return Err(failure),
                Err(failure) => failure,
            };
            let further = wanted.patient && length(&part) >= before + FURTHER;
            failed = if further { 0 } else { failed + 1 };
            if !last.may_pass() || failed >= ATTEMPTS {
                break;
            }
            retrying = Some(last);
            told(Progress {
                received: length(&part),
                attempt: failed + 1,
                retrying,
            });
            let wait = wanted.backoff.saturating_mul(1 << failed.saturating_sub(1));
            pause(wait.min(LONGEST_WAIT), cancel)?;
        }
    }
    Err(last)
}

/// One try: what the part lacks, then the checks.
fn attempt(
    transport: &dyn Transport,
    url: &str,
    wanted: &Wanted,
    cancel: &AtomicBool,
    told: &mut dyn FnMut(u64),
) -> Result<(), Failure> {
    let cancelled = || cancel.load(Ordering::Acquire);
    let part = part_of(wanted.target);
    let mut have = length(&part);
    if have > wanted.bytes {
        fs::remove_file(&part)?;
        have = 0;
    }
    let mut hash = Sha256::new();
    if have > 0 {
        io::copy(&mut File::open(&part)?, &mut hash)?;
    }
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    if have < wanted.bytes {
        let (status, body) = transport
            .get(url, have)
            .map_err(|error| broken(&error, Failure::Offline))?;
        match status {
            // The server has no such range: from the start at the next try.
            416 if have > 0 => {
                fs::remove_file(&part)?;
                return Err(Failure::Interrupted);
            }
            200..=299 => {}
            _ => return Err(Failure::Http(status)),
        }
        // A server that ignores the Range sends the whole file.
        if status != 206 {
            have = 0;
            hash = Sha256::new();
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(have == 0)
            .open(&part)?;
        file.seek(SeekFrom::Start(have))?;
        told(have);
        let pieces = read_apart(body)?;
        let (mut since, mut mark) = (Instant::now(), have);
        let (mut asked, mut first) = (Instant::now(), true);
        loop {
            // Timed here and not left to the transport: a read that never returns, or only trickles, ends the try.
            if since.elapsed() >= wanted.stall {
                if have >= wanted.bytes {
                    break;
                }
                if have < mark + TRICKLE {
                    return Err(Failure::Stalled);
                }
                (since, mark) = (Instant::now(), have);
            }
            let piece = match pieces.recv_timeout(GLANCE.min(wanted.stall)) {
                Ok(Ok(piece)) if piece.is_empty() => break,
                Ok(Ok(piece)) => piece,
                Ok(Err(error)) => return Err(broken(&error, Failure::Interrupted)),
                Err(RecvTimeoutError::Timeout) if asked.elapsed() >= LEAVE && cancelled() => {
                    return Err(Failure::Cancelled);
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Interrupted),
            };
            if !std::mem::take(&mut first) && cancelled() {
                return Err(Failure::Cancelled);
            }
            asked = Instant::now();
            have += piece.len() as u64;
            if have > wanted.bytes {
                drop(file);
                fs::remove_file(&part)?;
                return Err(Failure::Integrity);
            }
            file.write_all(&piece)?;
            hash.update(&piece);
            told(have);
        }
        // On the disk before it takes the name of a whole file.
        file.sync_data()?;
    }
    // A cancel that came during the last read publishes nothing: the part stays for the next time.
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    if have < wanted.bytes {
        return Err(Failure::EndedEarly);
    }
    if hex(hash) != wanted.sha256 {
        fs::remove_file(&part)?;
        return Err(Failure::Integrity);
    }
    rename(&part, wanted.target)?;
    Ok(())
}

/// Reads the body on a thread of its own and sends its pieces as they come, an empty one at the end: a read that never
/// returns is left behind there, and ends when its connection or the app does.
fn read_apart(mut body: Box<dyn Read + Send>) -> io::Result<Receiver<io::Result<Vec<u8>>>> {
    let (pieces, received) = mpsc::sync_channel(4);
    thread::Builder::new()
        .name("download-read".into())
        .spawn(move || {
            loop {
                let mut piece = vec![0; CHUNK];
                let read = match body.read(&mut piece) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    read => read.map(|length| {
                        piece.truncate(length);
                        piece
                    }),
                };
                let last = !matches!(&read, Ok(piece) if !piece.is_empty());
                if pieces.send(read).is_err() || last {
                    return;
                }
            }
        })?;
    Ok(received)
}

/// What a request or a body that failed comes to: a stall, or else `otherwise`.
fn broken(error: &io::Error, otherwise: Failure) -> Failure {
    if error.kind() == io::ErrorKind::TimedOut {
        Failure::Stalled
    } else {
        otherwise
    }
}

fn pause(length: Duration, cancel: &AtomicBool) -> Result<(), Failure> {
    let until = Instant::now() + length;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        thread::sleep(left.min(GLANCE));
    }
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `path` is the pinned file; one of its size with other bytes is removed.
pub fn verified(path: &Path, bytes: u64, sha256: &str) -> bool {
    if !path.is_file() || length(path) != bytes {
        return false;
    }
    let mut hash = Sha256::new();
    if File::open(path)
        .and_then(|mut file| io::copy(&mut file, &mut hash))
        .is_err()
    {
        return false;
    }
    let pinned = hex(hash) == sha256;
    if !pinned {
        let _ = fs::remove_file(path);
    }
    pinned
}

/// The size of the file, 0 where there is none.
pub(crate) fn length(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |meta| meta.len())
}

/// The file that the bytes of `target` are downloaded into.
pub(crate) fn part_of(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// Renames over `to`; an antivirus or indexer of Windows can hold a new file for a moment.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for tried in 1..5 {
        match fs::rename(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(40 * tried));
            }
            done => return done,
        }
    }
    fs::rename(from, to)
}

/// Removes a file; one that is not there is done.
pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Removes a folder and all in it; one that is not there is done.
pub(crate) fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A lock that a panic elsewhere cannot make unusable.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A download in the background: what cancels it, and when it is over. A second ask for the same file joins it.
#[derive(Debug, Default)]
pub struct Run {
    pub(crate) cancel: AtomicBool,
    over: Mutex<bool>,
    ended: Condvar,
}

impl Run {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Waits until it is over.
    pub fn wait(&self) {
        let over = lock(&self.over);
        drop(self.ended.wait_while(over, |over| !*over));
    }

    fn end(&self) {
        *lock(&self.over) = true;
        self.ended.notify_all();
    }
}

/// Runs `work` on a thread of its own and ends the run after it; false where the thread could not start.
pub(crate) fn in_background(run: &Arc<Run>, work: impl FnOnce(&Run) + Send + 'static) -> bool {
    let ours = Arc::clone(run);
    let started = thread::Builder::new()
        .name("download".into())
        .spawn(move || {
            work(&ours);
            ours.end();
        });
    if let Err(error) = &started {
        eprintln!("A download could not start: {error}");
        run.end();
    }
    started.is_ok()
}

/// The rate of a download and the time it has left, smoothed as the app smooths them.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Meter {
    last: Option<(Instant, u64)>,
    pub bytes_per_second: f64,
    pub eta_seconds: Option<u64>,
}

impl Meter {
    pub fn sample(&mut self, received: u64, total: u64) {
        let now = Instant::now();
        let Some((at, bytes)) = self.last else {
            self.last = Some((now, received));
            return;
        };
        let seconds = now.duration_since(at).as_secs_f64();
        if seconds < 0.4 {
            return;
        }
        let instant = received.saturating_sub(bytes) as f64 / seconds;
        let rate = if self.bytes_per_second == 0.0 {
            instant
        } else {
            self.bytes_per_second * 0.7 + instant * 0.3
        };
        self.bytes_per_second = rate;
        self.eta_seconds =
            (rate > 1.0).then(|| (total.saturating_sub(received) as f64 / rate).ceil() as u64);
        self.last = Some((now, received));
    }
}

/// Whether progress is to be told now, `last` being when it was.
pub(crate) fn due(last: &mut Option<Instant>) -> bool {
    let due = last.is_none_or(|at| at.elapsed() >= TELL_EVERY);
    if due {
        *last = Some(Instant::now());
    }
    due
}
