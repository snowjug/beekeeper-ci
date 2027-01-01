// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! Reads what T3 Code, Claude Code and Codex keep on this PC of the agents' usage limits, and whom T3 Code has at work
//! (`agenti.rs`, `t3.rs`): those files alone, again only when they change, and never more of one than a bound. No
//! account, token or network; `beekeeper_core::panel::limits` reads what the files hold.

use std::fs::{self, File};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::panel::limits::{self, Agent, Use};

/// A provider cache of T3 Code's is smaller than this.
const CACHE_MOST: u64 = 4 << 20;
const CACHES_MOST: usize = 64;
/// `.claude.json` also holds what Claude Code keeps of each project, so it grows.
const CLAUDE_MOST: u64 = 32 << 20;
/// A session log of Codex's may weigh tens of MB: only its end is read.
const LOG_TAIL: u64 = 512 << 10;
/// The logs whose ends are read, the newest first, until one has limits.
const LOGS: usize = 3;
/// How often Codex's folders are looked through.
const LOGS_EVERY: Duration = Duration::from_secs(30);
#[cfg(windows)]
const RUNTIME_MOST: u64 = 64 << 10;

/// Where the agents keep their files.
#[derive(Debug, Clone)]
pub struct Places {
    /// T3 Code's folder.
    pub t3: PathBuf,
    /// Claude Code's `.claude.json`.
    pub claude: PathBuf,
    /// Codex's session logs.
    pub codex: PathBuf,
}

impl Places {
    /// Under the person's profile; `CLAUDE_CONFIG_DIR` and `CODEX_HOME` move Claude Code's and Codex's.
    pub fn of_this_user() -> Option<Places> {
        let set = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let home = set("USERPROFILE").or_else(|| set("HOME"))?;
        Some(Places {
            claude: set("CLAUDE_CONFIG_DIR")
                .unwrap_or_else(|| home.clone())
                .join(".claude.json"),
            codex: set("CODEX_HOME")
                .unwrap_or_else(|| home.join(".codex"))
                .join("sessions"),
            t3: home.join(".t3"),
        })
    }
}

/// Reads the agents' files, keeping what it read of those that did not change.
#[derive(Debug, Default)]
pub struct Reader {
    places: Option<Places>,
    caches_seen: Vec<(PathBuf, Option<SystemTime>)>,
    t3: Vec<Agent>,
    claude_seen: Option<SystemTime>,
    claude: Option<Agent>,
    logs_seen: Vec<(SystemTime, PathBuf)>,
    logs_looked: Option<Instant>,
    codex: Option<Agent>,
    #[cfg(windows)]
    work: Work,
}

/// What T3 Code's database said last, and the mark of its write-ahead log then.
#[cfg(windows)]
#[derive(Debug, Default)]
struct Work {
    mark: Option<[u8; 48]>,
    uses: Vec<Use>,
}

impl Reader {
    /// With no places, there is nothing to read.
    pub fn new(places: Option<Places>) -> Reader {
        Reader {
            places,
            ..Reader::default()
        }
    }

    /// The agents' quotas now: T3 Code's, and where it has none newer than ten minutes, Claude Code's and Codex's own.
    pub fn agents(&mut self, now: i64) -> Vec<Agent> {
        let Some(places) = self.places.clone() else {
            return Vec::new();
        };
        self.read_caches(&places.t3.join("caches"));
        if limits::needs_own(&self.t3, "claudeAgent", now) {
            self.read_claude(&places.claude);
        }
        if limits::needs_own(&self.t3, "codex", now)
            && self.logs_looked.is_none_or(|at| at.elapsed() >= LOGS_EVERY)
        {
            self.logs_looked = Some(Instant::now());
            self.read_codex(&places.codex);
        }
        let own: Vec<Agent> = self.claude.iter().chain(&self.codex).cloned().collect();
        limits::merge(&self.t3, &own, now)
    }

    /// Whom T3 Code has at work, or had in the last ten minutes, with which model; none while it is closed.
    #[cfg(windows)]
    pub fn uses(&mut self) -> Vec<Use> {
        let Some(places) = &self.places else {
            return Vec::new();
        };
        let userdata = places.t3.join("userdata");
        let database = userdata.join("statev2.sqlite");
        if !database.is_file() || !engine_runs(&userdata) {
            self.work = Work::default();
            return Vec::new();
        }
        let mark = mark(&userdata.join("statev2.sqlite-shm"));
        // Asked again only once the database changes: how long ago one finished is worked out as it is shown.
        if (mark.is_none() || mark != self.work.mark)
            && let Some(rows) = crate::notch::sqlite::query(&database, limits::USES)
        {
            self.work = Work {
                mark,
                uses: limits::uses(rows),
            };
        }
        self.work.uses.clone()
    }

    /// T3 Code's database is read with Windows' SQLite alone.
    #[cfg(not(windows))]
    pub fn uses(&mut self) -> Vec<Use> {
        Vec::new()
    }

    fn read_caches(&mut self, folder: &Path) {
        let seen = caches(folder);
        if seen == self.caches_seen {
            return;
        }
        self.t3 = seen
            .iter()
            .filter_map(|(path, _)| bounded(path, CACHE_MOST))
            .flat_map(|json| limits::from_t3(&json))
            .collect();
        self.caches_seen = seen;
    }

    fn read_claude(&mut self, file: &Path) {
        let seen = fs::metadata(file).and_then(|data| data.modified()).ok();
        if seen == self.claude_seen {
            return;
        }
        self.claude_seen = seen;
        // Half written it does not parse: what was read before stays.
        if let Some(agent) = bounded(file, CLAUDE_MOST).and_then(|json| limits::from_claude(&json))
        {
            self.claude = Some(agent);
        }
    }

    fn read_codex(&mut self, sessions: &Path) {
        let seen = latest_logs(sessions);
        if seen == self.logs_seen {
            return;
        }
        if let Some(agent) = seen
            .iter()
            .find_map(|(_, log)| limits::from_codex(&tail(log)?))
        {
            self.codex = Some(agent);
        }
        self.logs_seen = seen;
    }
}

fn entries(folder: &Path) -> impl Iterator<Item = fs::DirEntry> + use<> {
    fs::read_dir(folder).into_iter().flatten().flatten()
}

/// T3 Code's caches: the `.json` files under the bound, with when each was written.
fn caches(folder: &Path) -> Vec<(PathBuf, Option<SystemTime>)> {
    let mut found: Vec<_> = entries(folder)
        .filter_map(|entry| {
            let path = entry.path();
            let data = entry.metadata().ok()?;
            let kept = path.extension().is_some_and(|e| e == "json")
                && data.is_file()
                && data.len() < CACHE_MOST;
            kept.then(|| (path, data.modified().ok()))
        })
        .collect();
    found.sort();
    found.truncate(CACHES_MOST);
    found
}

/// The logs written last, newest first. Their folders are year, month and day: the last days of use are enough.
fn latest_logs(sessions: &Path) -> Vec<(SystemTime, PathBuf)> {
    let newest = |folder: &Path| {
        let mut folders: Vec<PathBuf> = entries(folder)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        folders.reverse();
        folders
    };
    let days = newest(sessions)
        .into_iter()
        .take(2)
        .flat_map(|year| newest(&year).into_iter().take(2))
        .flat_map(|month| newest(&month))
        .take(4);
    let mut logs: Vec<_> = days
        .flat_map(|day| entries(&day))
        .filter_map(|entry| {
            let path = entry.path();
            let written = entry.metadata().ok()?.modified().ok()?;
            path.extension()
                .is_some_and(|e| e == "jsonl")
                .then_some((written, path))
        })
        .collect();
    logs.sort();
    logs.reverse();
    logs.truncate(LOGS);
    logs
}

/// The whole file, unless it is larger than `most`.
fn bounded(path: &Path, most: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(most + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

/// The end of a log; its first line may be cut.
fn tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(LOG_TAIL)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(LOG_TAIL).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether T3 Code's engine runs: when it ends abruptly, its conversations stay marked at work.
#[cfg(windows)]
fn engine_runs(userdata: &Path) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let Some(pid) = bounded(&userdata.join("server-runtime.json"), RUNTIME_MOST)
        .and_then(|json| limits::engine(&json))
    else {
        return false;
    };
    // SAFETY: only asks whether the process is there; the handle is closed at once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        !process.is_null() && CloseHandle(process) != 0
    }
}

/// The start of the index of the database's write-ahead log, which changes with every write.
#[cfg(windows)]
fn mark(shm: &Path) -> Option<[u8; 48]> {
    let mut header = [0; 48];
    File::open(shm).ok()?.read_exact(&mut header).ok()?;
    Some(header)
}
