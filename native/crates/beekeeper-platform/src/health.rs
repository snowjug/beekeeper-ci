//! The PC doctor's probes, none of which needs rights: the processors, the memory, the drives, the programs, what starts
//! at sign-in and the temporary files (`main/doctor/live.ts`, `resources/scripts/doctor-*.ps1`), and, on Windows, the
//! network, the services, the logs and the graphics drivers (`windows_health.rs`). Only `empty_temp` changes anything.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use beekeeper_core::doctor::cleanup::{self, Cleaned};
use beekeeper_core::doctor::startup::Startup;
use beekeeper_core::doctor::{Gap, Memory, Mount, Process, Temp};
use sysinfo::{
    DiskRefreshKind, Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, ThreadKind,
    UpdateKind,
};

#[cfg(not(windows))]
pub use elsewhere::{app_log, graphics, network, open_page, services, system_log};

#[cfg(windows)]
pub use crate::windows_health::{app_log, graphics, network, open_page, services, system_log};

/// How long the processors and the programs are watched in a check.
const WINDOW: Duration = Duration::from_secs(1);
/// A look older than this says nothing about now, and the first look is taken twice (`live.ts`).
const STALE: Duration = Duration::from_secs(5);
const FIRST_GAP: Duration = Duration::from_millis(250);
/// The most of the temporary folder that is counted, and the longest that may take.
const TEMP_ENTRIES: usize = 50_000;
const TEMP_TIME: Duration = Duration::from_millis(1500);
/// The longest that emptying the temporary folder may go on, and the deepest folder that it goes into.
const EMPTY_TIME: Duration = Duration::from_secs(120);
const EMPTY_DEPTH: usize = 64;

/// How busy the processors were since the look before, for the figures while the page is open.
#[derive(Default)]
pub struct Cpu {
    system: System,
    looked: Option<Instant>,
}

impl Cpu {
    pub fn busy(&mut self) -> Option<f64> {
        if self.looked.is_none_or(|at| at.elapsed() > STALE) {
            self.system.refresh_cpu_usage();
            std::thread::sleep(FIRST_GAP);
        }
        self.system.refresh_cpu_usage();
        self.looked = Some(Instant::now());
        (!self.system.cpus().is_empty()).then(|| f64::from(self.system.global_cpu_usage()))
    }
}

pub fn memory() -> Option<Memory> {
    let mut system = System::new();
    system.refresh_memory();
    let total = system.total_memory();
    (total > 0).then(|| Memory {
        total,
        available: system.available_memory(),
    })
}

/// Seconds since the PC started.
pub fn uptime() -> u64 {
    System::uptime()
}

/// Where the system is mounted.
pub fn system_mount() -> String {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        format!("{drive}\\")
    } else {
        "/".into()
    }
}

/// The mounted volumes; Windows lists its fixed and removable drives, and no shares.
pub fn mounts() -> Vec<Mount> {
    Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage())
        .list()
        .iter()
        .map(|disk| Mount {
            mount: disk.mount_point().to_string_lossy().into_owned(),
            device: disk.name().to_string_lossy().into_owned(),
            removable: disk.is_removable(),
            read_only: disk.is_read_only(),
            total: disk.total_space(),
            free: disk.available_space(),
        })
        .collect()
}

/// How busy the processors were over a moment, and what each process used of them and of the memory.
pub struct Activity {
    pub cpu_percent: Option<f64>,
    pub cores: usize,
    pub processes: Vec<Process>,
}

pub fn activity() -> Activity {
    // Without tasks: on Linux a program's threads would be listed as processes, each with all of its memory.
    let kind = ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .without_tasks();
    let mut system = System::new();
    let started = Instant::now();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        kind.with_exe(UpdateKind::OnlyIfNotSet),
    );
    // Their times are compared, not sysinfo's percentages, which on Windows are since the start at the second look.
    let before: HashMap<Pid, u64> = system
        .processes()
        .iter()
        .map(|(pid, process)| (*pid, process.accumulated_cpu_time()))
        .collect();
    // Around the wait alone, so that listing the processes is not counted as the processors being busy.
    system.refresh_cpu_usage();
    std::thread::sleep(WINDOW);
    system.refresh_cpu_usage();
    let window = started.elapsed();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let cores = system.cpus().len();
    let all = window.as_secs_f64() * 1000.0 * cores.max(1) as f64;
    let own = std::process::id();
    let processes = system
        .processes()
        .iter()
        .filter(|(pid, process)| counted(pid.as_u32(), own, process.thread_kind()))
        .map(|(pid, process)| Process {
            name: file_of(process),
            cpu_percent: before.get(pid).map(|&then| {
                let busy = process.accumulated_cpu_time().saturating_sub(then);
                (busy as f64 / all * 100.0).min(100.0)
            }),
            memory: own_memory(process),
        })
        .collect();
    Activity {
        cpu_percent: (cores > 0).then(|| f64::from(system.global_cpu_usage())),
        cores,
        processes,
    }
}

/// Whether a process is one of a program to tell of: not this app's own process, not the kernel.
fn counted(pid: u32, own: u32, kind: Option<ThreadKind>) -> bool {
    // 4 is Windows's "System".
    pid != 0
        && pid != own
        && !(cfg!(windows) && pid == 4)
        && !matches!(kind, Some(ThreadKind::Kernel))
}

/// The name of the program's file: on Windows as the list of processes gives it, elsewhere from its path where that can
/// be read (the process's own name is cut short on Linux).
fn file_of(process: &sysinfo::Process) -> String {
    let file = if cfg!(windows) {
        None
    } else {
        process.exe().and_then(Path::file_name)
    };
    file.unwrap_or(process.name())
        .to_string_lossy()
        .trim_end_matches(" (deleted)")
        .to_string()
}

/// The working set, or the private bytes when those are fewer: shared pages would be counted once for each process of a
/// program.
#[cfg(windows)]
fn own_memory(process: &sysinfo::Process) -> u64 {
    match process.virtual_memory() {
        0 => process.memory(),
        private => process.memory().min(private),
    }
}

/// The resident memory less the files that it maps, which other processes may share.
#[cfg(target_os = "linux")]
fn own_memory(process: &sysinfo::Process) -> u64 {
    let status =
        std::fs::read_to_string(format!("/proc/{}/status", process.pid())).unwrap_or_default();
    status
        .lines()
        .find_map(|line| {
            let kib = line.strip_prefix("RssAnon:")?.trim().strip_suffix("kB")?;
            kib.trim().parse::<u64>().ok()
        })
        .map_or_else(|| process.memory(), |kib| kib * 1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn own_memory(process: &sysinfo::Process) -> u64 {
    process.memory()
}

/// What starts when the user signs in.
pub fn startup() -> Startup {
    sign_in::read()
}

/// How much the files of the temporary folder take, as far as they can be counted; links are not followed.
pub fn temp() -> Option<Temp> {
    count_bytes(&std::env::temp_dir(), Instant::now() + TEMP_TIME)
}

fn count_bytes(root: &Path, until: Instant) -> Option<Temp> {
    let mut folders = vec![root.to_path_buf()];
    let mut temp = Temp {
        bytes: 0,
        complete: true,
    };
    let mut looked = 0;
    while let Some(folder) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(_) if folder == root => return None,
            // Another account's, or held by a program: what it takes is not known.
            Err(_) => {
                temp.complete = false;
                continue;
            }
        };
        for entry in entries.flatten() {
            looked += 1;
            if looked > TEMP_ENTRIES || Instant::now() >= until {
                temp.complete = false;
                return Some(temp);
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file()
                && let Ok(file) = entry.metadata()
            {
                temp.bytes = temp.bytes.saturating_add(file.len());
            }
        }
    }
    Some(temp)
}

/// The temporary folder that may be emptied: this account's own (%LOCALAPPDATA%\Temp); none when TEMP points elsewhere.
pub fn temp_to_empty() -> Option<PathBuf> {
    let usual = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Temp");
    if !usual.is_absolute() {
        return None;
    }
    let usual = std::fs::canonicalize(usual).ok()?;
    let folder = std::fs::canonicalize(std::env::temp_dir()).ok()?;
    cleanup::may_empty(&folder, &usual).then_some(folder)
}

/// Deletes what is old in `folder`, which stays, never through a link or a junction; `go_on` is asked as it goes.
pub fn empty_temp(folder: &Path, now: SystemTime, go_on: &dyn Fn() -> bool) -> Cleaned {
    let mut cleaned = Cleaned::default();
    let until = Instant::now() + EMPTY_TIME;
    empty(
        folder,
        0,
        now,
        &|| go_on() && Instant::now() < until,
        &mut cleaned,
    );
    cleaned
}

fn empty(
    folder: &Path,
    depth: usize,
    now: SystemTime,
    go_on: &dyn Fn() -> bool,
    cleaned: &mut Cleaned,
) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        cleaned.left += 1;
        return;
    };
    for entry in entries.flatten() {
        if cleaned.ended || !go_on() {
            cleaned.ended = true;
            return;
        }
        // Neither of these follows a link.
        let (Ok(kind), Ok(file)) = (entry.file_type(), entry.metadata()) else {
            cleaned.left += 1;
            continue;
        };
        // A link or a junction is left, and what it leads to with it.
        if kind.is_symlink() {
            continue;
        }
        // Taken before a folder is emptied, which writes to it.
        let old = cleanup::old(file.modified().ok(), file.created().ok(), now);
        let path = entry.path();
        if kind.is_dir() {
            if depth < EMPTY_DEPTH {
                empty(&path, depth + 1, now, go_on, cleaned);
            }
            // Only an empty folder goes.
            if old && !cleaned.ended {
                let _ = std::fs::remove_dir(&path);
            }
        } else if old {
            match std::fs::remove_file(&path) {
                Ok(()) => {
                    cleaned.files += 1;
                    cleaned.bytes = cleaned.bytes.saturating_add(file.len());
                }
                Err(_) => cleaned.left += 1,
            }
        }
    }
}

/// Only Windows offers these checks: elsewhere they are skipped.
#[cfg(not(windows))]
mod elsewhere {
    use beekeeper_core::doctor::Probed;
    use beekeeper_core::doctor::events::Log;
    use beekeeper_core::doctor::graphics::Adapter;
    use beekeeper_core::doctor::network::Network;
    use beekeeper_core::doctor::services::Services;

    pub fn network(_internet: bool, _go_on: &dyn Fn() -> bool) -> Probed<Network> {
        None
    }

    pub fn services() -> Probed<Services> {
        None
    }

    pub fn system_log() -> Probed<Log> {
        None
    }

    pub fn app_log() -> Probed<Log> {
        None
    }

    pub fn graphics() -> Probed<Vec<Adapter>> {
        None
    }

    pub fn open_page(_page: &str) -> bool {
        false
    }
}

/// The files and links of a folder, by name; none when the folder is not there.
fn files(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

fn gap_of(error: &std::io::Error) -> Gap {
    if error.kind() == ErrorKind::PermissionDenied {
        Gap::Denied
    } else {
        Gap::Failed
    }
}

/// As much of a startup file as an entry can need; nothing of what is not a plain file.
#[cfg(unix)]
fn small_file(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;

    let mut bytes = Vec::new();
    // A pipe would keep the read waiting.
    if std::fs::metadata(path)?.is_file() {
        std::fs::File::open(path)?
            .take(64 * 1024)
            .read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

#[cfg(windows)]
mod sign_in {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use beekeeper_core::doctor::Gap;
    use beekeeper_core::doctor::startup::{self, Entry, Startup};
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS,
        ERROR_SUCCESS,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_BINARY,
        REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };

    use super::{files, gap_of};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    const FOLDER: &str = r"Microsoft\Windows\Start Menu\Programs\Startup";
    /// The most values that are read of one key.
    const VALUES: usize = 1000;

    struct Stored {
        name: String,
        kind: u32,
        data: Vec<u8>,
    }

    type Approvals = Option<HashMap<String, Option<bool>>>;

    /// The Run keys and the startup folders, of this account and of all accounts, with what Task Manager keeps of which
    /// are off (`$script:StartupSources`). The switches of the Store's apps are not read.
    pub fn read() -> Startup {
        let mut found = Startup::default();
        run_key(&mut found, HKEY_CURRENT_USER, RUN, 0, "Run");
        run_key(&mut found, HKEY_LOCAL_MACHINE, RUN, KEY_WOW64_64KEY, "Run");
        run_key(
            &mut found,
            HKEY_LOCAL_MACHINE,
            RUN_32,
            KEY_WOW64_64KEY,
            "Run32",
        );
        folder(&mut found, "APPDATA", HKEY_CURRENT_USER, 0);
        folder(
            &mut found,
            "ProgramData",
            HKEY_LOCAL_MACHINE,
            KEY_WOW64_64KEY,
        );
        found
    }

    fn run_key(found: &mut Startup, hive: HKEY, path: &str, view: u32, approved: &str) {
        let stored = match values(hive, path, view) {
            Ok(stored) => stored,
            Err(gap) => return found.missed(gap),
        };
        let approvals = approvals(hive, approved, view);
        found.place(
            stored
                .into_iter()
                .filter(|value| {
                    !value.name.is_empty() && matches!(value.kind, REG_SZ | REG_EXPAND_SZ)
                })
                .map(|value| Entry {
                    program: startup::run_program(&text(&value.data)),
                    on: on(&approvals, &value.name),
                    name: value.name,
                }),
        );
    }

    fn folder(found: &mut Startup, variable: &str, hive: HKEY, view: u32) {
        let Some(base) = std::env::var_os(variable) else {
            return found.missed(Gap::Failed);
        };
        let folder = PathBuf::from(base).join(FOLDER);
        if !plainly_local(&folder) {
            return found.missed(Gap::Declined);
        }
        let listed = match files(&folder) {
            Ok(listed) => listed,
            Err(error) => return found.missed(gap_of(&error)),
        };
        let approvals = approvals(hive, "StartupFolder", view);
        found.place(
            listed
                .iter()
                .filter_map(|file| file.file_name()?.to_str())
                .filter(|name| !name.eq_ignore_ascii_case("desktop.ini"))
                .map(|name| Entry {
                    name: name.to_string(),
                    program: None,
                    on: on(&approvals, name),
                }),
        );
    }

    /// Only a folder on the drive of Windows that no link leads to is listed: another may be a share, which listing it
    /// would reach over the network (`Test-LocalFolder`). The parts are looked at from the drive down.
    fn plainly_local(folder: &Path) -> bool {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let on_drive = folder
            .to_str()
            .and_then(|path| path.get(..2))
            .is_some_and(|start| start.eq_ignore_ascii_case(&drive));
        let parts: Vec<&Path> = folder.ancestors().collect();
        on_drive
            && !parts.iter().rev().any(|part| {
                part.symlink_metadata()
                    .is_ok_and(|found| found.file_type().is_symlink())
            })
    }

    /// What Task Manager keeps of which entries of a list are on, by their names in lower case; none when that cannot be
    /// read.
    fn approvals(hive: HKEY, list: &str, view: u32) -> Approvals {
        let stored = values(hive, &format!(r"{APPROVED}\{list}"), view).ok()?;
        Some(
            stored
                .into_iter()
                .map(|value| {
                    let on = (value.kind == REG_BINARY)
                        .then(|| startup::approved(&value.data))
                        .flatten();
                    (value.name.to_lowercase(), on)
                })
                .collect(),
        )
    }

    /// An entry with no approval is on: nobody turned it off.
    fn on(approvals: &Approvals, name: &str) -> Option<bool> {
        let approvals = approvals.as_ref()?;
        approvals
            .get(&name.to_lowercase())
            .copied()
            .unwrap_or(Some(true))
    }

    /// The text of a `REG_SZ`.
    fn text(data: &[u8]) -> String {
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string()
    }

    /// The values of a key; none when the key is not there.
    fn values(hive: HKEY, path: &str, view: u32) -> Result<Vec<Stored>, Gap> {
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: the path ends with a zero, and `key` is the call's to write.
        match unsafe { RegOpenKeyExW(hive, wide.as_ptr(), 0, KEY_READ | view, &mut key) } {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND => return Ok(Vec::new()),
            ERROR_ACCESS_DENIED => return Err(Gap::Denied),
            _ => return Err(Gap::Failed),
        }
        let mut name = vec![0u16; 16_384];
        let mut data = vec![0u8; 8_192];
        let mut stored = Vec::new();
        let mut failed = false;
        for index in 0.. {
            if stored.len() == VALUES {
                break;
            }
            let mut name_length = name.len() as u32;
            let mut data_length = data.len() as u32;
            let mut kind = 0;
            // SAFETY: each buffer is given with its size (characters and bytes), which the call writes back.
            let read = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut name_length,
                    std::ptr::null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut data_length,
                )
            };
            match read {
                ERROR_SUCCESS => stored.push(Stored {
                    name: String::from_utf16_lossy(&name[..name_length as usize]),
                    kind,
                    data: data[..data_length as usize].to_vec(),
                }),
                // Longer than the command of any entry.
                ERROR_MORE_DATA => {}
                ERROR_NO_MORE_ITEMS => break,
                _ => {
                    failed = true;
                    break;
                }
            }
        }
        // SAFETY: opened above, and closed once.
        unsafe { RegCloseKey(key) };
        if failed { Err(Gap::Failed) } else { Ok(stored) }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sign_in {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    use beekeeper_core::doctor::Gap;
    use beekeeper_core::doctor::startup::{self, Entry, Startup};

    use super::{files, gap_of, small_file};

    /// The autostart entries of this session (the XDG folders). The user's stand for the system's of the same name, and
    /// the helpers of the desktop (NoDisplay) among the system's are not counted.
    pub fn read() -> Startup {
        let mut found = Startup::default();
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let desktops: Vec<&str> = desktops
            .split(':')
            .filter(|name| !name.is_empty())
            .collect();
        let mut seen = HashSet::new();
        for (folder, system) in folders() {
            let listed = match files(&folder) {
                Ok(listed) => listed,
                Err(error) => {
                    found.missed(gap_of(&error));
                    continue;
                }
            };
            let mut entries = Vec::new();
            for file in listed {
                let Some(name) = file
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_suffix(".desktop"))
                else {
                    continue;
                };
                if !seen.insert(name.to_string()) {
                    continue;
                }
                let Ok(bytes) = small_file(&file) else {
                    found.missed(Gap::Failed);
                    continue;
                };
                let text = String::from_utf8_lossy(&bytes);
                let Some(entry) = startup::desktop_entry(&text, &desktops) else {
                    continue;
                };
                let missing = entry
                    .try_exec
                    .as_deref()
                    .is_some_and(|program| !installed(program));
                if missing || (system && entry.hidden) {
                    continue;
                }
                entries.push(Entry {
                    name: entry.name.unwrap_or_else(|| name.to_string()),
                    program: entry.program,
                    on: Some(entry.on),
                });
            }
            found.place(entries);
        }
        found
    }

    /// The autostart folders, the user's first; the flag says which are the system's.
    fn folders() -> Vec<(PathBuf, bool)> {
        let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let own = set("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".config")));
        let system = set("XDG_CONFIG_DIRS").unwrap_or_else(|| "/etc/xdg".into());
        own.into_iter()
            .map(|folder| (folder.join("autostart"), false))
            .chain(
                std::env::split_paths(&system)
                    .filter(|folder| folder.is_absolute())
                    .map(|folder| (folder.join("autostart"), true)),
            )
            .collect()
    }

    /// Whether the program that TryExec names is there.
    fn installed(program: &str) -> bool {
        let program = Path::new(program);
        if program.is_absolute() {
            return program.is_file();
        }
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|folder| folder.join(program).is_file())
        })
    }
}

#[cfg(target_os = "macos")]
mod sign_in {
    use std::path::PathBuf;

    use beekeeper_core::doctor::Gap;
    use beekeeper_core::doctor::startup::{self, Entry, Startup};

    use super::{files, gap_of, small_file};

    /// The launch agents of the user and of all users that start at sign-in. The login items of System Settings are not
    /// read, and an agent in a binary property list is counted as not known.
    pub fn read() -> Startup {
        let mut found = Startup::default();
        let own =
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/LaunchAgents"));
        for folder in own
            .into_iter()
            .chain([PathBuf::from("/Library/LaunchAgents")])
        {
            let listed = match files(&folder) {
                Ok(listed) => listed,
                Err(error) => {
                    found.missed(gap_of(&error));
                    continue;
                }
            };
            let mut entries = Vec::new();
            for file in listed {
                if file
                    .extension()
                    .is_none_or(|extension| extension != "plist")
                {
                    continue;
                }
                let Some(name) = file
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                else {
                    continue;
                };
                let Ok(bytes) = small_file(&file) else {
                    found.missed(Gap::Failed);
                    continue;
                };
                if bytes.starts_with(b"bplist") {
                    entries.push(Entry {
                        name,
                        program: None,
                        on: None,
                    });
                } else if let Some(agent) = startup::launch_agent(&String::from_utf8_lossy(&bytes))
                {
                    entries.push(Entry {
                        name,
                        program: agent.program,
                        on: Some(agent.on),
                    });
                }
            }
            found.place(entries);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use beekeeper_core::doctor::cleanup;

    use super::empty_temp;

    #[test]
    fn only_old_files_are_deleted_and_a_link_is_not_followed() {
        let root = std::env::temp_dir().join(format!("bk-doctor-{}", std::process::id()));
        let outside = root.with_extension("outside");
        let old_folder = root.join("old-folder");
        for folder in [&old_folder, &outside] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(root.join("old.tmp"), "old").unwrap();
        std::fs::write(old_folder.join("deep.tmp"), "deep").unwrap();
        std::fs::write(outside.join("kept.txt"), "kept").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        // A day later all of these are old, but for one that is written then.
        let later = SystemTime::now() + cleanup::AGE + Duration::from_secs(3600);
        let new = std::fs::File::create(root.join("new.tmp")).unwrap();
        new.set_modified(later).unwrap();
        drop(new);
        let cleaned = empty_temp(&root, later, &|| true);
        assert_eq!((cleaned.files, cleaned.bytes, cleaned.ended), (2, 7, false));
        assert!(root.join("new.tmp").exists() && outside.join("kept.txt").exists());
        assert!(!old_folder.exists() && !root.join("old.tmp").exists());
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
