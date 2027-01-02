//! Why a part of the notch failed on this PC, in `notch.log` in the app's data folder, which the person can send.
//! Only what failed and what Windows answered: never anything typed, heard, copied or played, and no names of windows,
//! files or songs.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use chrono::Local;

/// The log starts over past this size; the one before it is kept beside it.
const LARGEST: u64 = 256 * 1024;
/// The most causes that are written in one run of the app.
const CAUSES: usize = 500;

#[derive(Default)]
struct Log {
    file: Option<PathBuf>,
    said: HashSet<(String, String)>,
}

fn log() -> MutexGuard<'static, Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Set by the app: the folder that the log is kept in.
pub fn keep_in(folder: &Path) {
    log().file = Some(folder.join("notch.log"));
}

/// The folder that `notch.log` is kept in.
pub fn folder() -> Option<PathBuf> {
    log()
        .file
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

/// Writes "area: cause" once while the app runs, so that a probe that fails at every look says so once.
pub fn why(area: &str, cause: &str) {
    let mut log = log();
    let Some(file) = log.file.clone() else {
        return;
    };
    if log.said.len() >= CAUSES || !log.said.insert((area.to_string(), cause.to_string())) {
        return;
    }
    if std::fs::metadata(&file).is_ok_and(|read| read.len() > LARGEST) {
        let _ = std::fs::rename(&file, file.with_extension("log.old"));
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("{now} {area}: {}\n", cause.replace(['\r', '\n'], " "));
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut file| file.write_all(line.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cause_is_written_once_on_its_own_line() {
        let folder =
            std::env::temp_dir().join(format!("beekeeper-notch-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        keep_in(&folder);
        why("sound", "no audio\r\ndevice");
        why("sound", "no audio\r\ndevice");
        why("player", "no audio\r\ndevice");
        let written = std::fs::read_to_string(folder.join("notch.log")).unwrap();
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(lines.len(), 2, "{written}");
        assert!(lines[0].ends_with("sound: no audio  device"), "{written}");
        assert!(lines[1].ends_with("player: no audio  device"), "{written}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
