// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The programs that use the PC most (`processi.rs`), for the System page: its rows, asking one to close, ending one
//! that stays open, and bringing one's window forward. Nothing is read unless asked.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::{Platform, SystemError};
use beekeeper_core::panel::sound::own_process;
use beekeeper_core::panel::{Closing, Program};
use beekeeper_core::processes::{RunningProcess, is_protected};
#[cfg(not(windows))]
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, ThreadKind, UpdateKind};
#[cfg(windows)]
use windows_sys::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation},
    Win32::{
        Foundation::STATUS_INFO_LENGTH_MISMATCH,
        System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION,
        UI::Input::KeyboardAndMouse::IsWindowEnabled,
    },
};

/// A reading older than this says nothing about what is busy now.
const STALE: Duration = Duration::from_secs(5);
/// Between the two readings of a first call.
const PRIME: Duration = Duration::from_millis(350);
/// How far each shown load moves towards the new one, so that the list does not jump.
const SMOOTHING: f32 = 0.55;
/// How long a program that was asked to close may take before it shows as stuck, and when the asking is forgotten.
const ASKING: Duration = Duration::from_secs(3);
const ASKED_KEPT: Duration = Duration::from_secs(25);
/// The kernel's processes, or `init`.
const LAST_KERNEL_PID: u32 = if cfg!(windows) { 4 } else { 1 };
/// Windows' own programs that Beekeeper's list of protected ones leaves out.
const ALSO_SYSTEM: [&str; 6] = [
    "explorer",
    "memory compression",
    "secure system",
    "system interrupts",
    "vmmem",
    "vmmemwsl",
];
/// Interpreters run unrelated programs under one name, so each tree of theirs is a row of its own, and closing one
/// does not close every other (`processi.rs` groups by name alone).
const INTERPRETERS: [&str; 16] = [
    "bun",
    "cmd",
    "cscript",
    "deno",
    "dotnet",
    "java",
    "javaw",
    "node",
    "perl",
    "php",
    "powershell",
    "pwsh",
    "python",
    "pythonw",
    "ruby",
    "wscript",
];

/// What the last reading saw and what was asked to close, for `close`, `force` and `show`, which run on other threads
/// (`processi.rs`'s statics).
static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);

fn seen() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct Seen {
    groups: HashMap<String, Group>,
    asks: Vec<Ask>,
}

impl Seen {
    /// Forgets the asks of programs that are gone, and those older than `ASKED_KEPT`.
    fn forget_old(&mut self, groups: &HashMap<String, Group>, now: Instant) {
        self.asks
            .retain(|ask| groups.contains_key(&ask.program) && now - ask.at < ASKED_KEPT);
    }

    /// Notes that the row `program` was asked to close, through the processes `asked`.
    fn ask(&mut self, program: &str, asked: Vec<u32>) {
        self.forget(program);
        self.asks.push(Ask {
            program: program.to_string(),
            at: Instant::now(),
            asked,
        });
    }

    fn forget(&mut self, program: &str) {
        self.asks.retain(|ask| ask.program != program);
    }
}

/// One process as it was read.
struct Process {
    pid: u32,
    parent: u32,
    /// When it started, which tells whether its parent's pid is still its parent's.
    started: u64,
    /// The program's file name.
    name: String,
    /// The processor time that it has had since it started, in units of 100 ns.
    time: u64,
    memory: u64,
}

/// A row's processes at one reading.
#[derive(Default)]
struct Group {
    /// The share of all processors since the reading before.
    cpu: f32,
    memory: u64,
    /// The memory and the pid of the process that holds the most of it.
    biggest: (u64, u32),
    protected: bool,
    own: bool,
    /// Each process and its file's name without ".exe".
    processes: Vec<(u32, String)>,
}

/// A row that was asked to close.
struct Ask {
    program: String,
    at: Instant,
    /// The processes that had a window to ask.
    asked: Vec<u32>,
}

impl Ask {
    /// Whether it had its time and is still there, or there was nothing to ask.
    fn late(&self, now: Instant) -> bool {
        self.asked.is_empty() || now.duration_since(self.at) > ASKING
    }
}

/// What came of asking a program to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Every window that was asked closed.
    Closed,
    /// A window is still open, as when it asks to save.
    StillOpen,
    /// It has no window to ask: it works in the background, or it is gone.
    NoWindow,
    /// One that is never asked: Windows' own, Explorer or Beekeeper.
    Refused,
}

/// Keeps the last reading: a program's share of the processors is told from the time it had since.
#[derive(Default)]
pub struct Programs {
    #[cfg(not(windows))]
    system: System,
    last: Option<(Instant, HashMap<u32, u64>)>,
    smoothed: HashMap<String, f32>,
}

impl Programs {
    pub fn new() -> Self {
        Self::default()
    }

    /// The `count` busiest programs now, by processor and then memory: all processes of each together (an
    /// interpreter's trees apart), Windows' own and Beekeeper marked as such, and how closing each goes. The first
    /// call, or one after a pause, takes a third of a second.
    pub fn busiest(&mut self, count: usize) -> Vec<Program> {
        self.ranked(count, false)
    }

    /// The same, the heaviest in memory first, for the page's RAM list.
    pub fn heaviest(&mut self, count: usize) -> Vec<Program> {
        self.ranked(count, true)
    }

    /// The `count` busiest, then the `count` heaviest of the others, from one reading: for a list that sorts itself either
    /// way, as the glass's does.
    pub fn busiest_and_heaviest(&mut self, count: usize) -> Vec<Program> {
        let mut rows = self.ranked(usize::MAX, false);
        let mut rest = rows.split_off(count.min(rows.len()));
        order(&mut rest, true);
        rest.truncate(count);
        rows.extend(rest);
        rows
    }

    fn ranked(&mut self, count: usize, by_memory: bool) -> Vec<Program> {
        if self
            .last
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() > STALE)
        {
            self.smoothed.clear();
            let times = times(&self.read());
            self.last = Some((Instant::now(), times));
            std::thread::sleep(PRIME);
        }
        let processes = self.read();
        let Some((at, before)) = self.last.replace((Instant::now(), times(&processes))) else {
            return Vec::new();
        };
        let processors = std::thread::available_parallelism().map_or(8, |n| n.get());
        let capacity = at.elapsed().as_secs_f64() * 1e7 * processors as f64;
        let groups = group(&processes, &before, capacity, std::process::id());
        let now = Instant::now();
        let windows = with_window();
        let mut rows = {
            let mut seen = seen();
            seen.forget_old(&groups, now);
            rows(&mut self.smoothed, &groups, &seen.asks, &windows, now)
        };
        for row in rows.iter_mut().filter(|row| row.closing == Closing::Stuck) {
            // A program that asks something, as whether to save, is not stuck.
            if groups
                .get(&row.name)
                .is_some_and(|group| dialog_open(&group.processes))
            {
                row.closing = Closing::Asked;
            }
        }
        order(&mut rows, by_memory);
        rows.truncate(count);
        seen().groups = groups;
        rows
    }

    #[cfg(windows)]
    fn read(&mut self) -> Vec<Process> {
        snapshot()
    }

    #[cfg(not(windows))]
    fn read(&mut self) -> Vec<Process> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        self.system
            .processes()
            .values()
            .filter(|process| process.thread_kind() != Some(ThreadKind::Kernel))
            .map(|process| {
                let file = process.exe().and_then(std::path::Path::file_name);
                let name = file.unwrap_or(process.name()).to_string_lossy();
                Process {
                    pid: process.pid().as_u32(),
                    parent: process.parent().map_or(0, Pid::as_u32),
                    started: process.start_time(),
                    // An updated program's old file is "(deleted)".
                    name: name.trim_end_matches(" (deleted)").to_string(),
                    time: process.accumulated_cpu_time().saturating_mul(10_000),
                    memory: process.memory(),
                }
            })
            .collect()
    }
}

/// Brings forward a window of the program listed as `name`, as a click on it does (`finestre.rs`), never one of
/// Beekeeper's own; false where it has none.
pub fn show(platform: &dyn Platform, name: &str) -> bool {
    let members = members(name);
    platform
        .app_windows()
        .unwrap_or_default()
        .iter()
        .find(|window| {
            !window.own
                // The desktop is Explorer's window, but not one of its folders.
                && window.class != "Progman"
                && meant(name, &members, window.pid, &window.app)
        })
        .is_some_and(|window| platform.activate_window(window).is_ok())
}

/// Asks the windows of the program listed as `name` to close, as their close button asks, and waits a few seconds;
/// nothing is ever ended. It is the "close app" command's way, so read-only mode (`holding`) stops it too. What stays
/// open shows as stuck in the rows, and `force` may end it.
pub fn close(platform: &dyn Platform, name: &str) -> Result<Asked, SystemError> {
    let (members, protected) = match seen().groups.get(name) {
        Some(group) => (group.processes.clone(), group.protected),
        None => (Vec::new(), false),
    };
    if protected || is_system(name) {
        return Ok(Asked::Refused);
    }
    let targets = to_ask(
        name,
        &members,
        &platform.open_windows()?,
        std::process::id(),
    );
    seen().ask(name, targets.iter().map(|target| target.pid).collect());
    if targets.is_empty() {
        return Ok(Asked::NoWindow);
    }
    match platform.close_windows(&targets) {
        Ok(open) if open.is_empty() => Ok(Asked::Closed),
        Ok(_) => Ok(Asked::StillOpen),
        Err(error) => {
            seen().forget(name);
            Err(error)
        }
    }
}

/// Ends the program listed as `name` if it stayed open after `close`: the processes that were asked, or all of the row
/// once those are gone. Unsaved work is lost, so the app confirms it first. False where there is nothing to end: it was
/// not asked, it still has time or asks something, or it is Windows' own or Beekeeper.
pub fn force(platform: &dyn Platform, name: &str) -> Result<bool, SystemError> {
    let (members, asked) = {
        let seen = seen();
        let Some(group) = seen.groups.get(name).filter(|group| !group.protected) else {
            return Ok(false);
        };
        let now = Instant::now();
        let Some(ask) = seen
            .asks
            .iter()
            .find(|ask| ask.program == name && ask.late(now))
        else {
            return Ok(false);
        };
        (group.processes.clone(), ask.asked.clone())
    };
    if is_system(name) || dialog_open(&members) {
        return Ok(false);
    }
    let own = std::process::id();
    let any_asked = members.iter().any(|(pid, _)| asked.contains(pid));
    let mut failed = None;
    for (pid, stem) in members {
        if pid == own || (any_asked && !asked.contains(&pid)) {
            continue;
        }
        let process = RunningProcess {
            pid,
            name: stem,
            title: String::new(),
        };
        if let Err(error) = platform.end_process(&process) {
            failed.get_or_insert(error);
        }
    }
    seen().forget(name);
    failed.map_or(Ok(true), Err)
}

/// The processes of the row `name` at the last reading; none where it was not listed.
fn members(name: &str) -> Vec<(u32, String)> {
    seen()
        .groups
        .get(name)
        .map_or_else(Vec::new, |group| group.processes.clone())
}

/// Whether a window of the process `pid` of the program `process` is the row `name`'s, whose processes at the last
/// reading are `members`.
fn meant(name: &str, members: &[(u32, String)], pid: u32, process: &str) -> bool {
    shown_name(process).eq_ignore_ascii_case(name)
        || members
            .iter()
            .any(|(member, stem)| *member == pid && stem.eq_ignore_ascii_case(process))
}

/// One window of each process of the row `name`, never Beekeeper's own (`own`) or the system's.
fn to_ask(
    name: &str,
    members: &[(u32, String)],
    windows: &[RunningProcess],
    own: u32,
) -> Vec<RunningProcess> {
    let mut targets: Vec<RunningProcess> = Vec::new();
    for window in windows {
        let process = without_exe(&window.name);
        if window.pid != own
            && !is_system(process)
            && meant(name, members, window.pid, process)
            && !targets.iter().any(|target| target.pid == window.pid)
        {
            targets.push(window.clone());
        }
    }
    targets
}

/// The processes that have a window to bring forward.
#[cfg(windows)]
fn with_window() -> HashSet<u32> {
    let own = std::process::id();
    crate::windows::app_windows()
        .into_iter()
        .filter(|&window| crate::windows::class_name(window) != "Progman")
        .map(crate::windows::app_pid)
        .filter(|&pid| pid != own)
        .collect()
}

#[cfg(not(windows))]
fn with_window() -> HashSet<u32> {
    HashSet::new()
}

/// Whether a window of these processes is disabled, as the one behind its open dialog is.
#[cfg(windows)]
fn dialog_open(processes: &[(u32, String)]) -> bool {
    crate::windows::app_windows().into_iter().any(|window| {
        // SAFETY: a window handle, which this answers even when it is gone.
        if unsafe { IsWindowEnabled(window) } != 0 {
            return false;
        }
        let pid = crate::windows::app_pid(window);
        processes.iter().any(|(own, _)| *own == pid)
    })
}

#[cfg(not(windows))]
fn dialog_open(_: &[(u32, String)]) -> bool {
    false
}

/// Every process with its name, times and private memory, read in one call that opens none of them.
#[cfg(windows)]
fn snapshot() -> Vec<Process> {
    let mut buffer: Vec<u64> = vec![0; 128 * 1024];
    loop {
        let Ok(size) = u32::try_from(size_of_val(buffer.as_slice())) else {
            return Vec::new();
        };
        let mut needed = 0;
        // SAFETY: the buffer and its size in bytes; the size that is needed is written into `needed`.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                size,
                &mut needed,
            )
        };
        if status >= 0 {
            break;
        }
        if status != STATUS_INFO_LENGTH_MISMATCH || buffer.len() > 4 * 1024 * 1024 {
            return Vec::new();
        }
        buffer.resize((needed as usize / 8 + 8192).max(buffer.len() * 2), 0);
    }
    entries(&buffer)
}

/// The entries that `SystemProcessInformation` wrote into `buffer`.
#[cfg(windows)]
fn entries(buffer: &[u64]) -> Vec<Process> {
    // SAFETY: the same memory, as bytes.
    let bytes =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size_of_val(buffer)) };
    let mut found = Vec::with_capacity(300);
    let mut at = 0;
    while let Some(entry) = bytes.get(at..at + size_of::<SYSTEM_PROCESS_INFORMATION>()) {
        // SAFETY: as many bytes as the structure, which holds only numbers and pointers.
        let entry = unsafe {
            entry
                .as_ptr()
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        // `Reserved1` holds the private working set first, when it started fourth, and last the user and kernel times.
        let words = entry.Reserved1.as_chunks::<8>().0;
        let word = |i: usize| u64::from_le_bytes(words[i]);
        found.push(Process {
            pid: entry.UniqueProcessId as usize as u32,
            // What Windows calls `InheritedFromUniqueProcessId`.
            parent: entry.Reserved2 as usize as u32,
            started: word(3),
            name: image_name(bytes, &entry),
            time: word(4).saturating_add(word(5)),
            memory: word(0),
        });
        if entry.NextEntryOffset == 0 {
            break;
        }
        at += entry.NextEntryOffset as usize;
    }
    found
}

/// A process's name, which Windows writes into the same buffer; none for the idle process.
#[cfg(windows)]
fn image_name(bytes: &[u8], entry: &SYSTEM_PROCESS_INFORMATION) -> String {
    let length = usize::from(entry.ImageName.Length);
    let name = (entry.ImageName.Buffer as usize)
        .checked_sub(bytes.as_ptr() as usize)
        .and_then(|start| bytes.get(start..start.checked_add(length)?))
        .unwrap_or_default();
    let units: Vec<u16> = name
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&unit| u16::from_le_bytes(unit))
        .collect();
    String::from_utf16_lossy(&units)
}

fn times(processes: &[Process]) -> HashMap<u32, u64> {
    processes
        .iter()
        .map(|process| (process.pid, process.time))
        .collect()
}

/// Each row's processes, with the share of the processors that they had since `before`, of `capacity` (all processors'
/// time in units of 100 ns). A program's row holds all its processes, an interpreter's one tree of them. The program of
/// the process `own` is Beekeeper's.
fn group(
    processes: &[Process],
    before: &HashMap<u32, u64>,
    capacity: f64,
    own: u32,
) -> HashMap<String, Group> {
    let by_pid: HashMap<u32, &Process> = processes
        .iter()
        .map(|process| (process.pid, process))
        .collect();
    let own_name = by_pid.get(&own).map(|process| without_exe(&process.name));
    let look = |pid: u32| {
        by_pid
            .get(&pid)
            .map(|process| (Some(process.parent), process.started, process.name.clone()))
    };
    let mut groups: HashMap<String, Group> = HashMap::new();
    for process in processes {
        let stem = without_exe(&process.name);
        if process.pid <= LAST_KERNEL_PID || stem.is_empty() {
            continue;
        }
        let used = before
            .get(&process.pid)
            .map_or(0, |&time| process.time.saturating_sub(time));
        // Beekeeper's web views and model server are part of Beekeeper, not one of "Edge WebView"'s.
        let helper = own_name.filter(|_| own_process(process.pid, own, look));
        let name = if let Some(own_name) = helper {
            shown_name(own_name)
        } else if INTERPRETERS.contains(&stem.to_ascii_lowercase().as_str()) {
            format!("{} · {}", shown_name(stem), first_of(process, &by_pid).pid)
        } else {
            shown_name(stem)
        };
        let group = groups.entry(name).or_default();
        group.cpu += (used as f64 / capacity.max(1.0)) as f32;
        group.memory = group.memory.saturating_add(process.memory);
        if process.memory >= group.biggest.0 {
            group.biggest = (process.memory, process.pid);
        }
        group.own |= helper.is_some() || own_name.is_some_and(|own| own.eq_ignore_ascii_case(stem));
        group.protected |= group.own || is_system(stem);
        group.processes.push((process.pid, stem.to_string()));
    }
    groups
}

/// The first of the processes of the same program that started `process`, one after another.
fn first_of<'a>(process: &'a Process, by_pid: &HashMap<u32, &'a Process>) -> &'a Process {
    let mut first = process;
    // Bounded, should reused pids make a ring.
    for _ in 0..64 {
        let parent = by_pid.get(&first.parent).copied().filter(|parent| {
            // A younger process only has the pid of a parent that is gone.
            parent.started <= first.started
                && without_exe(&parent.name).eq_ignore_ascii_case(without_exe(&first.name))
        });
        let Some(parent) = parent else {
            break;
        };
        first = parent;
    }
    first
}

/// A row for each program, its load smoothed, with what became of asking it to close.
fn rows(
    smoothed: &mut HashMap<String, f32>,
    groups: &HashMap<String, Group>,
    asks: &[Ask],
    windows: &HashSet<u32>,
    now: Instant,
) -> Vec<Program> {
    smoothed.retain(|name, _| groups.contains_key(name));
    groups
        .iter()
        .map(|(name, group)| {
            let cpu = smoothed.entry(name.clone()).or_insert(group.cpu);
            *cpu += (group.cpu - *cpu) * SMOOTHING;
            let closing = asks
                .iter()
                .find(|ask| ask.program == *name)
                .map_or(Closing::No, |ask| {
                    if ask.late(now) {
                        Closing::Stuck
                    } else {
                        Closing::Asked
                    }
                });
            Program {
                name: name.clone(),
                cpu: cpu.clamp(0.0, 1.0),
                memory: group.memory,
                pid: group.biggest.1,
                protected: group.protected,
                own: group.own,
                window: group.processes.iter().any(|(pid, _)| windows.contains(pid)),
                closing,
            }
        })
        .collect()
}

/// By memory, or by the processors and then memory, as `processi.rs` weighs them.
fn order(rows: &mut [Program], by_memory: bool) {
    let weight = |program: &Program| {
        let megabytes = program.memory as f64 / 1_048_576.0;
        if by_memory {
            megabytes
        } else {
            // A thousandth of the processors outweighs 100 GB of memory.
            f64::from(program.cpu) * 100_000.0 + megabytes * 0.001
        }
    };
    rows.sort_by(|a, b| {
        weight(b)
            .total_cmp(&weight(a))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// A file's name without ".exe".
fn without_exe(name: &str) -> &str {
    let name = name.trim();
    match name
        .len()
        .checked_sub(4)
        .and_then(|at| name.split_at_checked(at))
    {
        Some((stem, end)) if end.eq_ignore_ascii_case(".exe") && !stem.is_empty() => stem,
        _ => name,
    }
}

/// A program's name as it is listed (`pannelli.rs` and `audio.rs`).
fn shown_name(process: &str) -> String {
    let name = match process.to_lowercase().as_str() {
        "msedgewebview2" => "Edge WebView",
        "msmpeng" => "Antivirus",
        "dwm" => "Windows graphics",
        "explorer" => "File Explorer",
        "spotify" => "Spotify",
        "discord" | "discordptb" | "discordcanary" => "Discord",
        "brave" => "Brave",
        "chrome" => "Chrome",
        "firefox" => "Firefox",
        "msedge" => "Edge",
        "opera" | "opera_gx" => "Opera",
        "vlc" => "VLC",
        "steam" | "steamwebhelper" => "Steam",
        "obs64" | "obs32" => "OBS Studio",
        "telegram" => "Telegram",
        "whatsapp" => "WhatsApp",
        "tidal" => "TIDAL",
        "applemusic" => "Apple Music",
        "foobar2000" => "foobar2000",
        "mpv" => "mpv",
        "code" => "VS Code",
        _ => {
            let mut rest = process.chars();
            return rest.next().map_or_else(String::new, |first| {
                format!("{}{}", first.to_uppercase(), rest.as_str())
            });
        }
    };
    name.to_string()
}

/// Whether a program is never asked to close or ended: Windows' own, Explorer or Beekeeper.
fn is_system(name: &str) -> bool {
    is_protected(name) || ALSO_SYSTEM.contains(&name.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use beekeeper_core::actions::{Battery, Volume};
    use beekeeper_core::clipboard::AppWindow;

    use super::*;

    /// A process that started after those with lower pids.
    fn process(pid: u32, parent: u32, name: &str, time: u64, memory: u64) -> Process {
        Process {
            pid,
            parent,
            started: u64::from(pid),
            name: name.to_string(),
            time,
            memory,
        }
    }

    fn names(rows: &[Program]) -> Vec<&str> {
        rows.iter().map(|row| row.name.as_str()).collect()
    }

    fn window(pid: u32, app: &str) -> AppWindow {
        AppWindow {
            id: u64::from(pid),
            pid,
            app: app.to_string(),
            title: app.to_string(),
            title_cut: false,
            class: String::new(),
            minimized: false,
            own: false,
        }
    }

    /// A PC with these windows, which keeps what was done to them; each stays open when asked to close.
    #[derive(Default)]
    struct Fake {
        windows: Vec<AppWindow>,
        closed: RefCell<Vec<u32>>,
        ended: RefCell<Vec<u32>>,
        shown: RefCell<Vec<u32>>,
    }

    impl Platform for Fake {
        fn app_windows(&self) -> Option<Vec<AppWindow>> {
            Some(self.windows.clone())
        }
        fn activate_window(&self, window: &AppWindow) -> Result<(), SystemError> {
            self.shown.borrow_mut().push(window.pid);
            Ok(())
        }
        fn open_windows(&self) -> Result<Vec<RunningProcess>, SystemError> {
            let running = self.windows.iter().map(|window| RunningProcess {
                pid: window.pid,
                name: window.app.clone(),
                title: window.title.clone(),
            });
            Ok(running.collect())
        }
        fn close_windows(&self, programs: &[RunningProcess]) -> Result<Vec<u32>, SystemError> {
            let pids: Vec<u32> = programs.iter().map(|program| program.pid).collect();
            self.closed.borrow_mut().extend(&pids);
            Ok(pids)
        }
        fn end_process(&self, program: &RunningProcess) -> Result<(), SystemError> {
            self.ended.borrow_mut().push(program.pid);
            Ok(())
        }
        fn open_url(&self, _: &str) -> bool {
            unreachable!()
        }
        fn volume(&self) -> Result<Volume, SystemError> {
            unreachable!()
        }
        fn set_volume(&self, _: u8) -> Result<Volume, SystemError> {
            unreachable!()
        }
        fn adjust_volume(&self, _: i16) -> Result<Volume, SystemError> {
            unreachable!()
        }
        fn set_muted(&self, _: bool) -> Result<Volume, SystemError> {
            unreachable!()
        }
        fn brightness(&self) -> Result<Option<u8>, SystemError> {
            unreachable!()
        }
        fn set_brightness(&self, _: u8) -> Result<u8, SystemError> {
            unreachable!()
        }
        fn battery(&self) -> Result<Battery, SystemError> {
            unreachable!()
        }
        fn lock(&self) -> Result<(), SystemError> {
            unreachable!()
        }
    }

    #[test]
    fn a_programs_processes_count_together_and_the_systems_and_our_own_are_marked() {
        let before = HashMap::from([(10, 0), (11, 100), (12, 0), (13, 0)]);
        let processes = [
            process(10, 4, "chrome.exe", 1_000_000, 10),
            process(11, 10, "Chrome.EXE", 1_000_100, 20),
            process(12, 4, "explorer.exe", 5, 1),
            process(13, 12, "beekeeper-dev.exe", 5, 1),
            // Started since the last reading.
            process(15, 12, "code.exe", 900, 5),
            // Beekeeper's own web view, and another program's.
            process(16, 13, "msedgewebview2.exe", 0, 7),
            process(17, 12, "msedgewebview2.exe", 0, 3),
        ];
        let groups = group(&processes, &before, 10_000_000.0, 13);
        let chrome = &groups["Chrome"];
        assert_eq!(
            (
                chrome.cpu,
                chrome.memory,
                chrome.biggest.1,
                chrome.protected
            ),
            (0.2, 30, 11, false)
        );
        let explorer = &groups["File Explorer"];
        assert!(explorer.protected && !explorer.own);
        let own = &groups["Beekeeper-dev"];
        assert!(own.protected && own.own);
        let web = &groups["Edge WebView"];
        assert_eq!((own.memory, web.memory, web.protected), (8, 3, false));
        assert_eq!(groups["VS Code"].cpu, 0.0);
    }

    #[test]
    fn each_tree_of_an_interpreter_is_a_row_of_its_own() {
        let processes = [
            process(20, 4, "explorer.exe", 0, 1),
            // A virtual environment's python and the one that it starts.
            process(21, 20, "python.exe", 0, 1),
            process(22, 21, "python.exe", 0, 1),
            process(23, 20, "python.exe", 0, 1),
            // Its parent's pid is now a younger process's.
            process(24, 30, "python.exe", 0, 1),
            process(30, 20, "python.exe", 0, 1),
        ];
        let groups = group(&processes, &HashMap::new(), 1.0, 0);
        let mut pythons: Vec<(&str, usize)> = groups
            .iter()
            .filter(|(name, _)| name.starts_with("Python"))
            .map(|(name, group)| (name.as_str(), group.processes.len()))
            .collect();
        pythons.sort_unstable();
        assert_eq!(
            pythons,
            [
                ("Python · 21", 2),
                ("Python · 23", 1),
                ("Python · 24", 1),
                ("Python · 30", 1)
            ]
        );
    }

    #[test]
    fn rows_are_smoothed_ordered_and_say_how_closing_goes() {
        let mut smoothed = HashMap::new();
        let groups = |busy: f32| {
            let group = |cpu, memory, pid| Group {
                cpu,
                memory,
                processes: vec![(pid, String::new())],
                ..Group::default()
            };
            HashMap::from([
                ("A".to_string(), group(busy, 1, 10)),
                ("B".to_string(), group(0.0, 900 << 20, 20)),
                ("C".to_string(), group(0.0, 5 << 20, 30)),
            ])
        };
        let now = Instant::now();
        let ask = |program: &str, asked| Ask {
            program: program.to_string(),
            at: now,
            asked,
        };
        // B had a window to ask, C none.
        let asks = [ask("B", vec![20]), ask("C", Vec::new())];
        let windows = HashSet::from([20]);
        let mut first = rows(&mut smoothed, &groups(0.5), &asks, &windows, now);
        order(&mut first, false);
        assert_eq!(names(&first), ["A", "B", "C"]);
        assert_eq!(first[0].cpu, 0.5);
        assert_eq!((first[1].closing, first[1].window), (Closing::Asked, true));
        assert_eq!(first[2].closing, Closing::Stuck);
        // The next reading moves the load 55% of the way down; after three seconds what stays open is stuck.
        let later = now + Duration::from_secs(4);
        let mut next = rows(&mut smoothed, &groups(0.1), &asks, &windows, later);
        order(&mut next, true);
        assert_eq!(names(&next), ["B", "C", "A"]);
        assert_eq!(next[0].closing, Closing::Stuck);
        assert!((next[2].cpu - 0.28).abs() < 1e-6, "{}", next[2].cpu);
    }

    #[test]
    fn a_click_brings_the_programs_window_forward_never_our_own() {
        let mut own = window(10_000_019, "testedit");
        own.own = true;
        let fake = Fake {
            windows: vec![
                own,
                window(10_000_020, "testedit"),
                window(10_000_021, "msedge"),
            ],
            ..Fake::default()
        };
        assert!(show(&fake, "Testedit"));
        assert!(show(&fake, "Edge"));
        assert!(!show(&fake, "Spotify"), "no window");
        assert_eq!(*fake.shown.borrow(), [10_000_020, 10_000_021]);
    }

    /// The one test that writes `SEEN`.
    #[test]
    fn a_program_is_ended_only_after_it_stayed_open_when_asked() {
        // Names and pids that no process of this machine and no other test has.
        let processes = [
            process(10_000_010, 4, "testpad", 0, 1),
            process(10_000_011, 4, "testpad", 0, 1),
            process(10_000_012, 4, "explorer", 0, 1),
        ];
        seen().groups = group(&processes, &HashMap::new(), 1.0, 0);
        let fake = Fake {
            windows: vec![
                window(10_000_010, "testpad"),
                window(10_000_012, "explorer"),
            ],
            ..Fake::default()
        };
        assert_eq!(force(&fake, "Testpad"), Ok(false), "not asked");
        assert_eq!(close(&fake, "File Explorer"), Ok(Asked::Refused));
        assert_eq!(close(&fake, "Testpad"), Ok(Asked::StillOpen));
        assert_eq!(*fake.closed.borrow(), [10_000_010]);
        assert_eq!(force(&fake, "Testpad"), Ok(false), "given its time");
        seen().asks.iter_mut().for_each(|ask| ask.at -= ASKING * 2);
        assert_eq!(force(&fake, "Testpad"), Ok(true));
        assert_eq!(*fake.ended.borrow(), [10_000_010], "the one that was asked");
    }

    #[cfg(windows)]
    #[test]
    fn this_process_is_in_the_snapshot() {
        let all = snapshot();
        let own = all
            .iter()
            .find(|process| process.pid == std::process::id())
            .expect("this process");
        assert!(own.name.to_lowercase().ends_with(".exe"), "{}", own.name);
        assert!(own.memory > 0 && own.parent > 0 && own.started > 0 && all.len() > 10);
    }

    #[test]
    fn an_ask_to_close_is_forgotten_after_25_seconds() {
        let now = Instant::now();
        let groups = HashMap::from([("A".to_string(), Group::default())]);
        let mut seen = Seen::default();
        seen.asks.push(Ask {
            program: "A".into(),
            at: now,
            asked: vec![1],
        });
        seen.forget_old(&groups, now + Duration::from_secs(24));
        assert_eq!(seen.asks.len(), 1);
        seen.forget_old(&groups, now + Duration::from_secs(25));
        assert!(seen.asks.is_empty());
        proven("T97", "what was asked to close is forgotten after 25 s");
    }

    #[test]
    fn programs_are_named_as_people_know_them() {
        for (process, name) in [
            ("msedgewebview2", "Edge WebView"),
            ("MsMpEng", "Antivirus"),
            ("dwm", "Windows graphics"),
            ("explorer", "File Explorer"),
            ("spotify", "Spotify"),
            ("notepad", "Notepad"),
        ] {
            assert_eq!(shown_name(process), name, "{process}");
        }
        proven(
            "T95",
            "programs named as people know them, else capitalised",
        );
    }

    #[test]
    fn the_first_reading_waits_a_moment_to_tell_the_load() {
        let mut programs = Programs::new();
        let start = Instant::now();
        programs.busiest(4);
        assert!(start.elapsed() >= PRIME);
        proven(
            "T99",
            "the first reading takes 350 ms, to tell the processors' load",
        );
    }

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }
}
