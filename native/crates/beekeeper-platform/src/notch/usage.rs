//! What Beekeeper uses now, for the notch's settings, as LiquidNotch shows its own: this program and its helpers (its
//! web views, the model on this PC), their processor time since the look before and their private memory.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    /// Percent of all the processors since the look before; none at the first.
    pub cpu: Option<f64>,
    /// Private memory, in MB of 2^20 bytes.
    pub mb: f64,
}

#[derive(Default)]
pub struct Meter {
    system: System,
    /// When it last looked, and each program's processor time then, in ms.
    last: Option<(Instant, HashMap<Pid, u64>)>,
}

impl Meter {
    pub fn read(&mut self) -> Usage {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        let now = Instant::now();
        let ours = family(&self.system, Pid::from_u32(std::process::id()));
        let times: HashMap<Pid, u64> = ours
            .iter()
            .map(|(pid, process)| (*pid, process.accumulated_cpu_time()))
            .collect();
        let cpu = self.last.as_ref().map(|(then, before)| {
            let busy: u64 = times
                .iter()
                .map(|(pid, time)| time.saturating_sub(before.get(pid).copied().unwrap_or(0)))
                .sum();
            let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
            let all = now.duration_since(*then).as_secs_f64() * 1000.0 * cores as f64;
            (busy as f64 / all.max(1.0) * 100.0).min(100.0)
        });
        let bytes: u64 = ours.iter().map(|(_, process)| private(process)).sum();
        self.last = Some((now, times));
        Usage {
            cpu,
            mb: bytes as f64 / f64::from(1 << 20),
        }
    }
}

/// The program `root` and the helpers it started, and theirs: not the apps it opened, which are the person's. One older
/// than the program that its parent's id names was started by another that had that id before.
fn family(system: &System, root: Pid) -> Vec<(Pid, &Process)> {
    let Some(own) = system.process(root) else {
        return Vec::new();
    };
    let mut children: HashMap<Pid, Vec<(Pid, &Process)>> = HashMap::new();
    for (pid, process) in system.processes() {
        if let Some(parent) = process.parent()
            && process.thread_kind().is_none()
            && helper(process, own)
        {
            children.entry(parent).or_default().push((*pid, process));
        }
    }
    let mut seen = HashSet::from([root]);
    let mut all = vec![(root, own)];
    let mut at = 0;
    while let Some(&(pid, parent)) = all.get(at) {
        for &(child, process) in children.get(&pid).into_iter().flatten() {
            if process.start_time() >= parent.start_time() && seen.insert(child) {
                all.push((child, process));
            }
        }
        at += 1;
    }
    all
}

/// The web views' processes, the model server on this PC, or a copy of Beekeeper.
fn helper(process: &Process, own: &Process) -> bool {
    let name = process.name().to_string_lossy().to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    matches!(name, "msedgewebview2" | "llama-server")
        || own.exe().is_some_and(|exe| process.exe() == Some(exe))
}

/// The memory that is the program's alone: Windows' private bytes, as LiquidNotch shows.
fn private(process: &Process) -> u64 {
    match process.virtual_memory() {
        private if cfg!(windows) && private > 0 => private,
        _ => process.memory(),
    }
}
