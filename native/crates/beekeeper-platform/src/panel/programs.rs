// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The programs that use the PC most (`processi.rs`), for the System page, and asking one's windows to close.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{Platform, SystemError};
use beekeeper_core::panel::Program;
use beekeeper_core::processes::{RunningProcess, is_protected};
#[cfg(not(windows))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, ThreadKind, UpdateKind};
#[cfg(windows)]
use windows_sys::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation},
    Win32::{
        Foundation::STATUS_INFO_LENGTH_MISMATCH,
        System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION,
    },
};

/// A reading older than this says nothing about what is busy now.
const STALE: Duration = Duration::from_secs(10);
/// Between the two readings of a first call.
const PRIME: Duration = Duration::from_millis(350);
/// How far each shown load moves towards the new one, so that the list does not jump.
const SMOOTHING: f32 = 0.55;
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

/// One process as it was read.
struct Process {
    pid: u32,
    /// The program's file name.
    name: String,
    /// The processor time that it has had since it started, in units of 100 ns.
    time: u64,
    memory: u64,
}

/// Keeps the last reading: a program's share of the processors is told from the time it had since. Nothing is read
/// unless asked.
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

    /// The `count` programs that are busiest now, all processes of each together: by processor, then by memory, without
    /// Windows' own, Explorer or Beekeeper. The first call, or one after a pause, takes a third of a second.
    pub fn busiest(&mut self, count: usize) -> Vec<Program> {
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
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
        let capacity = at.elapsed().as_secs_f64() * 1e7 * processors as f64;
        let usage = usage(&processes, &before, capacity, std::process::id());
        rank(&mut self.smoothed, usage, count)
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
                    // An updated program's old file is "(deleted)".
                    name: name.trim_end_matches(" (deleted)").to_string(),
                    time: process.accumulated_cpu_time().saturating_mul(10_000),
                    memory: process.memory(),
                }
            })
            .collect()
    }
}

/// Every process with its name, time and private memory, read in one call that opens none of them.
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
        // `Reserved1` holds the private working set first, and at its end the user and kernel times.
        let words = entry.Reserved1.as_chunks::<8>().0;
        let word = |i: usize| u64::from_le_bytes(words[i]);
        found.push(Process {
            pid: entry.UniqueProcessId as usize as u32,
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

/// Each program's share of the processors since `before`, of `capacity` (all processors' time in units of 100 ns), and
/// its memory. The system's programs and the program of the process `own` are left out.
fn usage(
    processes: &[Process],
    before: &HashMap<u32, u64>,
    capacity: f64,
    own: u32,
) -> HashMap<String, (f32, u64)> {
    let own = processes
        .iter()
        .find(|process| process.pid == own)
        .map(|process| without_exe(&process.name));
    let mut programs: HashMap<String, (f32, u64)> = HashMap::new();
    for process in processes {
        let name = without_exe(&process.name);
        if process.pid <= LAST_KERNEL_PID
            || name.is_empty()
            || is_system(name)
            || own.is_some_and(|own| own.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let used = before
            .get(&process.pid)
            .map_or(0, |&time| process.time.saturating_sub(time));
        let (cpu, memory) = programs.entry(shown_name(name)).or_default();
        *cpu += (used as f64 / capacity.max(1.0)) as f32;
        *memory = memory.saturating_add(process.memory);
    }
    programs
}

/// The `count` busiest: by processor, which is smoothed, then by memory, as `processi.rs` weighs them.
fn rank(
    smoothed: &mut HashMap<String, f32>,
    usage: HashMap<String, (f32, u64)>,
    count: usize,
) -> Vec<Program> {
    smoothed.retain(|name, _| usage.contains_key(name));
    let mut programs: Vec<Program> = usage
        .into_iter()
        .map(|(name, (now, memory))| {
            let cpu = smoothed.entry(name.clone()).or_insert(now);
            *cpu += (now - *cpu) * SMOOTHING;
            Program {
                cpu: cpu.clamp(0.0, 1.0),
                memory,
                name,
            }
        })
        .collect();
    // A thousandth of the processors outweighs 100 GB of memory.
    let weight = |program: &Program| {
        f64::from(program.cpu) * 100_000.0 + program.memory as f64 / 1_048_576.0 * 0.001
    };
    programs.sort_by(|a, b| {
        weight(b)
            .total_cmp(&weight(a))
            .then_with(|| a.name.cmp(&b.name))
    });
    programs.truncate(count);
    programs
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

/// Whether a program is never listed or asked to close: Windows' own, Explorer or Beekeeper.
fn is_system(name: &str) -> bool {
    is_protected(name) || ALSO_SYSTEM.contains(&name.to_lowercase().as_str())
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

/// Asks the windows of the program listed as `name` to close, as their close button asks, and waits a few seconds;
/// nothing is ever ended. It is the "close app" command's way, so read-only mode (`holding`) stops it too.
pub fn close(platform: &dyn Platform, name: &str) -> Result<Asked, SystemError> {
    if is_system(name) {
        return Ok(Asked::Refused);
    }
    let targets = to_ask(name, &platform.open_windows()?, std::process::id());
    if targets.is_empty() {
        return Ok(Asked::NoWindow);
    }
    let open = platform.close_windows(&targets)?;
    Ok(if open.is_empty() {
        Asked::Closed
    } else {
        Asked::StillOpen
    })
}

/// One window of each process of the program listed as `name`, never Beekeeper's own (`own`) or the system's.
fn to_ask(name: &str, windows: &[RunningProcess], own: u32) -> Vec<RunningProcess> {
    let mut targets: Vec<RunningProcess> = Vec::new();
    for window in windows {
        let process = without_exe(&window.name);
        let meant = shown_name(process).eq_ignore_ascii_case(name);
        if meant
            && window.pid != own
            && !is_system(process)
            && !targets.iter().any(|target| target.pid == window.pid)
        {
            targets.push(window.clone());
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, time: u64, memory: u64) -> Process {
        Process {
            pid,
            name: name.to_string(),
            time,
            memory,
        }
    }

    #[test]
    fn a_programs_processes_count_together_without_the_systems_or_our_own() {
        let before = HashMap::from([(10, 0), (11, 100), (12, 0), (13, 0), (14, 0)]);
        let processes = [
            process(10, "chrome.exe", 1_000_000, 10),
            process(11, "Chrome.EXE", 1_000_100, 20),
            process(12, "explorer.exe", 5, 1),
            process(13, "beekeeper-dev.exe", 5, 1),
            process(14, "svchost.exe", 5, 1),
            // Started since the last reading.
            process(15, "code.exe", 900, 5),
        ];
        let programs = usage(&processes, &before, 10_000_000.0, 13);
        assert_eq!(
            programs,
            HashMap::from([
                ("Chrome".to_string(), (0.2, 30)),
                ("VS Code".to_string(), (0.0, 5)),
            ])
        );
    }

    #[test]
    fn the_busiest_come_first_then_the_heaviest_and_the_load_is_smoothed() {
        let mut smoothed = HashMap::new();
        let usage = |busy: f32| {
            HashMap::from([
                ("A".to_string(), (busy, 1)),
                ("B".to_string(), (0.0, 900 << 20)),
                ("C".to_string(), (0.0, 5 << 20)),
            ])
        };
        let names = |programs: &[Program]| {
            programs
                .iter()
                .map(|program| program.name.clone())
                .collect::<Vec<_>>()
        };
        let first = rank(&mut smoothed, usage(0.5), 2);
        assert_eq!(names(&first), ["A", "B"]);
        assert_eq!(first[0].cpu, 0.5);
        // The next reading moves it 55% of the way down.
        let next = rank(&mut smoothed, usage(0.1), 3);
        assert_eq!(names(&next), ["A", "B", "C"]);
        assert!((next[0].cpu - 0.28).abs() < 1e-6, "{}", next[0].cpu);
    }

    #[test]
    fn only_the_meant_programs_windows_are_asked_never_our_own_or_the_systems() {
        let window = |pid, name: &str| RunningProcess {
            pid,
            name: name.to_string(),
            title: String::new(),
        };
        let windows = [
            window(1, "msedge"),
            window(1, "msedge"),
            window(2, "msedge"),
            window(3, "explorer"),
            window(4, "beekeeper"),
            window(5, "notepad"),
        ];
        let pids = |name: &str| {
            to_ask(name, &windows, 2)
                .iter()
                .map(|window| window.pid)
                .collect::<Vec<_>>()
        };
        assert_eq!(pids("Edge"), [1]);
        assert_eq!(pids("Notepad"), [5]);
        assert!(pids("Explorer").is_empty() && pids("Beekeeper").is_empty());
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
        assert!(own.memory > 0 && all.len() > 10);
    }
}
