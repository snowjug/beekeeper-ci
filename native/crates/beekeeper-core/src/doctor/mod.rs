//! The PC doctor's page without an operating system: what was read of this PC is judged into findings and figures in
//! words, in the shapes that the page reads. The parts of `src/main/hive/doctor` and `src/shared/hive/doctor` that need
//! no rights and no model.

pub mod cleanup;
pub mod crashes;
pub mod events;
pub mod graphics;
pub mod history;
pub mod network;
pub mod services;
pub mod startup;
mod stopcodes;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::Battery;
use crate::processes::is_protected;
use crate::text::as_shown;
use startup::Startup;

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

// Those of `shared/hive/doctor/thresholds.ts`, for what this check judges.
const MEMORY_WARN: f64 = 85.0;
const MEMORY_PROBLEM: f64 = 93.0;
const CPU_WARN: f64 = 80.0;
const CPU_PROBLEM: f64 = 92.0;
const UPTIME_NOTE: u64 = 14 * 86_400;
const UPTIME_WARN: u64 = 45 * 86_400;

/// The share of all the processors (in percent), and of all the memory, that makes one program worth a note of its own.
const HEAVY_CPU: f64 = 30.0;
const HEAVY_MEMORY: f64 = 0.3;
const TEMP_NOTE: u64 = 2 * GIB;
/// A smaller drive holds the system's or the firmware's files more than the user's: its room is not judged.
const SMALL_DRIVE: u64 = 4 * GIB;
/// How long what a check found is kept for the page (`offerMs`).
pub const KEPT_MS: i64 = 30 * 60_000;
const VALUE_CHARS: usize = 160;
const NAME_CHARS: usize = 60;
const TOP_PROGRAMS: usize = 3;

/// A part of this PC that is read only where Windows offers it: none elsewhere, and a gap where it could not be read.
pub type Probed<T> = Option<Result<T, Gap>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Problem,
}

/// The kinds of problem that a check finds, by the names of the TypeScript's rules where it has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    MemoryFull,
    CpuBusy,
    DiskLow,
    RestartDue,
    StartupMany,
    StartupOptional,
    HeavyProgram,
    TempLarge,
    NetOffline,
    NetNoAddress,
    NetNoInternet,
    NetNoDns,
    NetProxy,
    NetVerdictDiffers,
    NetLinkSlow,
    NetPortal,
    NetRouterSilent,
    NetDnsFailing,
    NetWebFailed,
    NetSlow,
    SvCore,
    SvDependency,
    SvFailures,
    SvDisabled,
    SvStopped,
    EvUnexpectedShutdown,
    EvBugcheck,
    EvDiskFailing,
    EvDiskRetries,
    EvHardwareErrors,
    EvHardwareCorrected,
    EvDisplayReset,
    EvLowMemory,
    EvCpuLimited,
    EvUpdateFailing,
    ApCrashes,
    ApHangs,
    ApMany,
    GraphicsOld,
}

/// What the page offers to do about a finding, only on Windows: one change that is asked first, and pages of Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fix {
    EmptyTemp,
    Startup,
    Storage,
    Network,
    Proxy,
    Update,
}

impl Fix {
    /// The page of Windows Settings that it opens; none for what changes something.
    pub fn page(self) -> Option<&'static str> {
        match self {
            Fix::EmptyTemp => None,
            Fix::Startup => Some("ms-settings:startupapps"),
            Fix::Storage => Some("ms-settings:storagesense"),
            Fix::Network => Some("ms-settings:network-status"),
            Fix::Proxy => Some("ms-settings:network-proxy"),
            Fix::Update => Some("ms-settings:windowsupdate"),
        }
    }

    fn of(rule: Rule) -> Option<Self> {
        match rule {
            Rule::TempLarge => Some(Fix::EmptyTemp),
            Rule::StartupMany | Rule::StartupOptional => Some(Fix::Startup),
            Rule::DiskLow => Some(Fix::Storage),
            Rule::NetOffline
            | Rule::NetNoAddress
            | Rule::NetNoInternet
            | Rule::NetNoDns
            | Rule::NetLinkSlow
            | Rule::NetRouterSilent
            | Rule::NetDnsFailing
            | Rule::NetWebFailed
            | Rule::NetSlow => Some(Fix::Network),
            Rule::NetProxy => Some(Fix::Proxy),
            Rule::EvUpdateFailing => Some(Fix::Update),
            _ => None,
        }
    }
}

/// The fix that the page asks for (`{ fix }`).
pub fn fix_request(input: &Value) -> Option<Fix> {
    let fields = input.as_object().filter(|fields| fields.len() == 1)?;
    Fix::deserialize(fields.get("fix")?).ok()
}

/// The answer of a fix that was done, with what is said of it.
pub fn fixed_json(said: Option<String>) -> Value {
    json!({ "ok": true, "message": said })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    #[serde(skip)]
    pub rule: Rule,
    pub severity: Severity,
    pub title: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Figure {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    pub findings: Vec<Finding>,
    pub figures: Vec<Figure>,
    /// What could not be read, in words.
    pub unread: Vec<String>,
}

/// Why a part could not be read, or only some of it (`GapCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    Denied,
    /// Kept on another drive or computer, or behind a link, so it was not looked at.
    Declined,
    Failed,
    Partial,
}

impl Gap {
    fn words(self) -> &'static str {
        match self {
            Gap::Denied => "the system did not allow it",
            Gap::Declined => "it is kept on another drive or computer",
            Gap::Failed => "it did not work",
            Gap::Partial => "only part of it could be read",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}

impl Memory {
    pub fn used(self) -> u64 {
        self.total.saturating_sub(self.available)
    }
}

/// A mounted volume as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub mount: String,
    /// The device on Linux, the volume's label elsewhere.
    pub device: String,
    pub removable: bool,
    pub read_only: bool,
    pub total: u64,
    pub free: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub name: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

/// One process as it was measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    /// The name of its program's file.
    pub name: String,
    /// Of all the processors together, 0 to 100; none when it began while they were watched.
    pub cpu_percent: Option<f64>,
    pub memory: u64,
}

/// The processes of one program together.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub name: String,
    pub count: usize,
    pub cpu_percent: Option<f64>,
    pub memory: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Temp {
    pub bytes: u64,
    /// All of the folder was counted.
    pub complete: bool,
}

/// What the probes read of this PC.
#[derive(Debug, Clone)]
pub struct Reading {
    pub os: Os,
    pub cpu_percent: Option<f64>,
    pub cores: usize,
    pub memory: Option<Memory>,
    /// Empty when none was read.
    pub drives: Vec<Drive>,
    /// 0 when it is not known.
    pub uptime_seconds: u64,
    /// The biggest users of memory first (`programs`); empty when none was read.
    pub programs: Vec<Program>,
    pub startup: Startup,
    pub battery: Option<Battery>,
    pub temp: Option<Temp>,
    /// Milliseconds since 1970: what the logs hold is told by its age.
    pub now: i64,
    pub network: Probed<network::Network>,
    pub services: Probed<services::Services>,
    pub system_log: Probed<events::Log>,
    pub app_log: Probed<events::Log>,
    pub graphics: Probed<Vec<graphics::Adapter>>,
}

/// Why the page gets no figures or no check, or a fix was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Off,
    NotAllowed,
    Busy,
    Stopped,
    Failed,
    ReadOnly,
    Declined,
}

impl Refusal {
    pub fn json(self) -> Value {
        let reason = match self {
            Refusal::Off => "off",
            Refusal::NotAllowed => "not-allowed",
            Refusal::Busy => "busy",
            Refusal::Stopped => "stopped",
            Refusal::Failed => "failed",
            Refusal::ReadOnly => "read-only",
            Refusal::Declined => "declined",
        };
        json!({ "ok": false, "reason": reason })
    }
}

/// The doctor is on, and Guardian is not set to Never for what runs on this PC.
pub fn allowed(settings: &Value) -> Result<(), Refusal> {
    if settings["doctor"]["enabled"] != true {
        return Err(Refusal::Off);
    }
    if settings["guardian"]["diagnosticsAccess"] == "deny" {
        return Err(Refusal::NotAllowed);
    }
    Ok(())
}

/// "Remember what the doctor finds" is on, and the doctor is.
pub fn remembers(settings: &Value) -> bool {
    settings["doctor"]["enabled"] == true && settings["doctor"]["remember"] == true
}

/// The `LiveAnswer` of the page.
pub fn live_json(
    cpu_percent: Option<f64>,
    memory: Memory,
    drive: Option<Drive>,
    uptime_seconds: u64,
) -> Value {
    let cpu = cpu_percent
        .filter(|percent| percent.is_finite())
        .map(|percent| percent.clamp(0.0, 100.0).round() as u8);
    json!({ "ok": true, "health": {
        "cpuPercent": cpu,
        "memory": { "usedBytes": memory.used(), "totalBytes": memory.total },
        "systemDrive": drive,
        "uptimeSeconds": uptime_seconds,
    } })
}

fn drive(os: Os, mount: &Mount) -> Drive {
    let name = match os {
        Os::Windows => mount.mount.trim_end_matches('\\').to_ascii_uppercase(),
        Os::MacOs | Os::Linux => mount.mount.clone(),
    };
    Drive {
        name,
        free_bytes: mount.free,
        total_bytes: mount.total,
    }
}

fn is_system_mount(os: Os, mount: &Mount, system: &str) -> bool {
    match os {
        Os::Windows => mount.mount.eq_ignore_ascii_case(system),
        Os::MacOs | Os::Linux => mount.mount == system,
    }
}

/// A drive of this PC that stays in it and can be written to.
fn fixed(os: Os, mount: &Mount) -> bool {
    !mount.removable
        && !mount.read_only
        && match os {
            // A drive with a letter.
            Os::Windows => {
                matches!(mount.mount.as_bytes(), [letter, b':', b'\\'] if letter.is_ascii_alphabetic())
            }
            Os::MacOs => mount.mount.starts_with("/Volumes/"),
            Os::Linux => {
                mount.device.starts_with("/dev/")
                    && !mount.device.starts_with("/dev/loop")
                    && !mount.mount.starts_with("/boot")
                    && !mount.mount.starts_with("/efi")
            }
        }
}

/// The drives whose room matters, each once, the system's first; `system` is where the system is mounted.
pub fn drives(os: Os, mounts: &[Mount], system: &str) -> Vec<Drive> {
    let (first, rest): (Vec<&Mount>, Vec<&Mount>) = mounts
        .iter()
        .partition(|mount| is_system_mount(os, mount, system));
    let mut seen = BTreeSet::new();
    first
        .into_iter()
        .chain(rest.into_iter().filter(|mount| fixed(os, mount)))
        .filter(|mount| mount.total > 0)
        // Linux mounts one device in several places; elsewhere two drives may have one label.
        .filter(|mount| {
            seen.insert(if os == Os::Linux {
                &mount.device
            } else {
                &mount.mount
            })
        })
        .map(|mount| drive(os, mount))
        .collect()
}

/// The drive that the system is on, for the figures while the page is open.
pub fn system_drive(os: Os, mounts: &[Mount], system: &str) -> Option<Drive> {
    mounts
        .iter()
        .find(|mount| is_system_mount(os, mount, system) && mount.total > 0)
        .map(|mount| drive(os, mount))
}

fn without_ending<'a>(text: &'a str, ending: &str) -> &'a str {
    let at = text.len().saturating_sub(ending.len());
    match text.get(at..) {
        Some(tail) if tail.eq_ignore_ascii_case(ending) => &text[..at],
        _ => text,
    }
}

/// Letters, digits, their marks and a few signs that names have. A name that reads otherwise than it is written (a hidden
/// or look-alike character) is another name than it looks like.
fn plain_name(name: &str) -> bool {
    if as_shown(name) != name {
        return false;
    }
    let categories = CodePointMapData::<GeneralCategory>::new();
    let mut length = 0;
    let mut marks = 0;
    for c in name.chars() {
        let category = categories.get(c);
        let mark = GeneralCategoryGroup::Mark.contains(category);
        let word = GeneralCategoryGroup::Letter.contains(category)
            || GeneralCategoryGroup::Number.contains(category);
        marks = if mark { marks + 1 } else { 0 };
        // Marks stacked beyond what any script needs make a smear, not a name.
        if marks == 4 || !(word || (length > 0 && (mark || " ._()+&-".contains(c)))) {
            return false;
        }
        length += 1;
    }
    (1..=NAME_CHARS).contains(&length)
}

/// `programName`: the plain name of a program's file without ".exe", or none when it is not one.
pub fn program_name(raw: &str) -> Option<String> {
    let name = without_ending(raw.trim(), ".exe");
    plain_name(name).then(|| name.to_string())
}

/// The processes as programs, by the names of their files, the biggest users of memory first; a process whose name is
/// not a plain one is no program that is told.
pub fn programs(processes: &[Process]) -> Vec<Program> {
    let mut grouped = BTreeMap::new();
    for process in processes {
        let Some(name) = program_name(&process.name) else {
            continue;
        };
        let program = grouped
            .entry(name.to_lowercase())
            .or_insert_with(|| Program {
                name,
                count: 0,
                cpu_percent: None,
                memory: 0,
            });
        program.count += 1;
        program.memory = program.memory.saturating_add(process.memory);
        if let Some(cpu) = process.cpu_percent.filter(|cpu| cpu.is_finite()) {
            program.cpu_percent = Some((program.cpu_percent.unwrap_or(0.0) + cpu).min(100.0));
        }
    }
    let mut programs: Vec<Program> = grouped.into_values().collect();
    programs.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.name.cmp(&b.name)));
    programs
}

impl Check {
    fn figure(&mut self, label: &str, value: String) {
        // The page tells the figures apart by their labels.
        if self.figures.iter().all(|figure| figure.label != label) {
            self.figures.push(Figure {
                label: label.to_string(),
                value,
            });
        }
    }

    fn find(&mut self, rule: Rule, severity: Severity, title: impl Into<String>, summary: String) {
        self.findings.push(Finding {
            rule,
            severity,
            title: title.into(),
            summary,
            fix: None,
        });
    }

    fn missed(&mut self, part: &str, gap: Gap) {
        self.unread.push(format!("{part} ({})", gap.words()));
    }

    fn has(&self, rule: Rule) -> bool {
        self.findings.iter().any(|finding| finding.rule == rule)
    }

    /// `headlineOf`.
    pub fn headline(&self) -> String {
        if self.findings.is_empty() {
            let said = if self.unread.is_empty() {
                "nothing looks wrong"
            } else {
                "I could not read everything"
            };
            return said.to_string();
        }
        let problems = self
            .findings
            .iter()
            .filter(|finding| finding.severity == Severity::Problem)
            .count();
        let others = self.findings.len() - problems;
        let count = |count: usize, one: &str, many: &str| {
            format!("{count} {}", if count == 1 { one } else { many })
        };
        let mut parts = Vec::new();
        if problems > 0 {
            parts.push(count(problems, "problem", "problems"));
        }
        if others > 0 {
            parts.push(count(others, "warning or note", "warnings or notes"));
        }
        parts.join(" and ")
    }

    /// The `HealthCheck` of the page.
    pub fn json(&self, taken_at: i64) -> Value {
        json!({
            "ok": true,
            "takenAt": taken_at,
            "headline": self.headline(),
            "findings": self.findings,
            "figures": self.figures,
            "unread": self.unread,
        })
    }
}

/// `part` of `whole`, in percent.
fn percent_of(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64 * 100.0
    }
}

/// "4.2 GB", "512 MB", "40 KB": as Windows says sizes, in powers of 1024 (`formatBytes`).
fn format_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{} GB", (bytes as f64 / GIB as f64 * 10.0).round() / 10.0)
    } else if bytes >= MIB {
        format!("{} MB", (bytes as f64 / MIB as f64).round())
    } else {
        format!("{} KB", (bytes as f64 / 1024.0).round().max(1.0))
    }
}

fn format_percent(value: f64) -> String {
    format!("{}%", value.round())
}

/// "3 days", "5 hours", in the largest unit that says it (`formatDuration`).
fn format_duration(seconds: u64) -> String {
    let (count, unit) = match (seconds / 86_400, seconds / 3600) {
        (0, 0) => ((seconds / 60).max(1), "minute"),
        (0, hours) => (hours, "hour"),
        (days, _) => (days, "day"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

fn processes(count: usize) -> String {
    counted(count, "process", "processes")
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// "1 time", "5 times"; "at least" while there may be more.
fn times(count: usize, partial: bool) -> String {
    let least = if partial { "at least " } else { "" };
    format!("{least}{}", counted(count, "time", "times"))
}

/// "a, b and c".
fn listed(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// "5 hours ago" (`formatAgo`).
fn ago(now: i64, at: i64) -> String {
    match u64::try_from(now.saturating_sub(at) / 1000) {
        Ok(seconds) if seconds >= 60 => format!("{} ago", format_duration(seconds)),
        _ => "less than a minute ago".to_string(),
    }
}

/// A program of the system, which is not one to close.
fn is_system(name: &str) -> bool {
    is_protected(name) && !name.eq_ignore_ascii_case("beekeeper")
}

/// The programs whose use of the processors was measured, the biggest first.
fn by_cpu(programs: &[Program]) -> Vec<(&Program, f64)> {
    let mut ranked: Vec<(&Program, f64)> = programs
        .iter()
        .filter_map(|program| Some((program, program.cpu_percent?)))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
    ranked
}

fn severity_for(value: f64, warn: f64, problem: f64) -> Option<Severity> {
    if value >= problem {
        Some(Severity::Problem)
    } else if value >= warn {
        Some(Severity::Warning)
    } else {
        None
    }
}

/// `diskSeverity`: a drive is low when it has little left, and little of what it holds.
fn drive_severity(free: u64, total: u64) -> Option<Severity> {
    let percent = percent_of(free, total);
    if free < 2 * GIB || (percent < 5.0 && free < 10 * GIB) {
        Some(Severity::Problem)
    } else if percent < 10.0 && free < 25 * GIB {
        Some(Severity::Warning)
    } else {
        None
    }
}

fn memory_rule(check: &mut Check, reading: &Reading) {
    let Some(memory) = reading.memory.filter(|memory| memory.total > 0) else {
        check.missed("the memory", Gap::Failed);
        return;
    };
    let percent = percent_of(memory.used(), memory.total);
    let of = format!(
        "{} of {}",
        format_bytes(memory.used()),
        format_bytes(memory.total)
    );
    check.figure(
        "Memory in use",
        format!("{} ({of})", format_percent(percent)),
    );
    let Some(severity) = severity_for(percent, MEMORY_WARN, MEMORY_PROBLEM) else {
        return;
    };
    let mut said = vec![format!(
        "{} of the memory is in use ({of}).",
        format_percent(percent)
    )];
    let mut top = reading.programs.iter().filter(|program| program.memory > 0);
    if let Some(lead) = top.next() {
        let more = if lead.count > 1 {
            format!(" in {}", processes(lead.count))
        } else {
            String::new()
        };
        let size = format_bytes(lead.memory);
        said.push(format!("{} uses the most: {size}{more}.", lead.name));
        if is_system(&lead.name) {
            said.push("It is part of the system.".to_string());
        }
    }
    if let Some(second) = top.next() {
        let size = format_bytes(second.memory);
        said.push(format!("{} uses {size}.", second.name));
    }
    said.push("Close what you do not need.".to_string());
    let title = if severity == Severity::Problem {
        "Memory is almost full"
    } else {
        "Memory is getting full"
    };
    check.find(Rule::MemoryFull, severity, title, said.join(" "));
}

fn cpu_rule(check: &mut Check, reading: &Reading) {
    let Some(percent) = reading.cpu_percent.filter(|percent| percent.is_finite()) else {
        check.missed("the processor", Gap::Failed);
        return;
    };
    let percent = percent.clamp(0.0, 100.0);
    let cores = reading.cores;
    check.figure(
        "Processor busy",
        format!("{} on {cores} processors", format_percent(percent)),
    );
    let Some(severity) = severity_for(percent, CPU_WARN, CPU_PROBLEM) else {
        return;
    };
    let mut said = vec![format!(
        "{} of the processor is busy right now ({cores} processors).",
        format_percent(percent)
    )];
    match by_cpu(&reading.programs).first() {
        Some(&(lead, uses)) if uses >= 5.0 => {
            let uses = format_percent(uses);
            said.push(format!("{} uses the most: {uses} of it.", lead.name));
            if is_system(&lead.name) {
                said.push("It is part of the system.".to_string());
            }
        }
        Some(_) => said.push("No single program stands out.".to_string()),
        None => said.push("Which programs use it could not be read.".to_string()),
    }
    said.push("Close what you do not need.".to_string());
    let title = if severity == Severity::Problem {
        "The processor is very busy"
    } else {
        "The processor is busy"
    };
    check.find(Rule::CpuBusy, severity, title, said.join(" "));
}

fn drive_rules(check: &mut Check, reading: &Reading) {
    if reading.drives.is_empty() {
        check.missed("the disks", Gap::Failed);
    }
    for drive in reading.drives.iter().filter(|drive| drive.total_bytes > 0) {
        let name = &drive.name;
        let percent = format_percent(percent_of(drive.free_bytes, drive.total_bytes));
        let of = format!(
            "{} of {}",
            format_bytes(drive.free_bytes),
            format_bytes(drive.total_bytes)
        );
        check.figure(
            &format!("Drive {name} free space"),
            format!("{of} ({percent})"),
        );
        if drive.total_bytes < SMALL_DRIVE {
            continue;
        }
        let Some(severity) = drive_severity(drive.free_bytes, drive.total_bytes) else {
            continue;
        };
        let full = if severity == Severity::Problem {
            "almost"
        } else {
            "getting"
        };
        let (system, look) = match reading.os {
            Os::Windows => (
                "Windows",
                "Settings > System > Storage shows what takes the room.",
            ),
            Os::MacOs => (
                "macOS",
                "System Settings > General > Storage shows what takes the room.",
            ),
            Os::Linux => ("The system", "A disk usage tool shows what takes the room."),
        };
        check.find(
            Rule::DiskLow,
            severity,
            format!("Drive {name} is {full} full"),
            format!(
                "Only {of} is free ({percent}). {system} needs room to work in, and a drive this full slows the PC down. {look}"
            ),
        );
    }
}

fn uptime_rule(check: &mut Check, reading: &Reading) {
    let uptime = reading.uptime_seconds;
    if uptime == 0 {
        return;
    }
    let on = format_duration(uptime);
    check.figure("On for", format!("{on} since the last restart"));
    if uptime < UPTIME_NOTE {
        return;
    }
    let severity = if uptime >= UPTIME_WARN {
        Severity::Warning
    } else {
        Severity::Info
    };
    let fast = if reading.os == Os::Windows {
        " A shutdown that is fast does not count as one."
    } else {
        ""
    };
    check.find(
        Rule::RestartDue,
        severity,
        "The PC has not been restarted for a while",
        format!(
            "It has been on for {on} without a restart. A restart clears what builds up in the memory and lets updates finish.{fast}"
        ),
    );
}

fn battery_figure(check: &mut Check, reading: &Reading) {
    let Some(battery) = reading.battery.filter(|battery| battery.has_battery) else {
        return;
    };
    let Some(percent) = battery.percent else {
        return;
    };
    let power = if battery.charging {
        "charging"
    } else if battery.on_ac {
        "plugged in"
    } else {
        "on battery"
    };
    let left = match battery.minutes_remaining {
        Some(minutes) if !battery.on_ac && minutes > 0 => {
            format!(", about {} left", format_duration(u64::from(minutes) * 60))
        }
        _ => String::new(),
    };
    check.figure("Battery", format!("{percent}%, {power}{left}"));
}

fn temp_rule(check: &mut Check, reading: &Reading) {
    let Some(temp) = reading.temp else {
        return;
    };
    let least = if temp.complete { "" } else { "at least " };
    let amount = format!("{least}{}", format_bytes(temp.bytes));
    check.figure("Temporary files", amount.clone());
    if temp.bytes < TEMP_NOTE {
        return;
    }
    let clear = match reading.os {
        Os::Windows => "Settings > System > Storage > Temporary files clears them.",
        Os::MacOs | Os::Linux => "Most are cleared when the PC restarts.",
    };
    check.find(
        Rule::TempLarge,
        Severity::Info,
        "Temporary files take up room",
        format!("The temporary folder holds {amount}. {clear}"),
    );
}

/// One program that holds much of the PC, when neither the memory nor the processor is told as a problem with it.
fn heavy_rule(check: &mut Check, reading: &Reading) {
    let total = reading.memory.map_or(0, |memory| memory.total);
    let cpu = by_cpu(&reading.programs)
        .first()
        .filter(|(_, uses)| !check.has(Rule::CpuBusy) && *uses >= HEAVY_CPU)
        .map(|&(program, uses)| {
            (
                program,
                format!("{} of the processor", format_percent(uses)),
            )
        });
    let memory = reading
        .programs
        .first()
        .filter(|program| {
            !check.has(Rule::MemoryFull)
                && total > 0
                && program.memory as f64 >= HEAVY_MEMORY * total as f64
        })
        .map(|program| {
            (
                program,
                format!("{} of memory", format_bytes(program.memory)),
            )
        });
    let Some((program, uses)) = cpu.or(memory) else {
        return;
    };
    let next = if is_system(&program.name) {
        "It is part of the system, so leave it running."
    } else {
        "If you do not need it, close it."
    };
    check.find(
        Rule::HeavyProgram,
        Severity::Info,
        format!("{} is using a lot", program.name),
        format!("{} uses {uses} right now. {next}", program.name),
    );
}

/// The programs that use the most of the memory and of the processors, whether or not anything is wrong.
fn program_figures(check: &mut Check, reading: &Reading) {
    let by_memory = reading
        .programs
        .iter()
        .filter(|program| program.memory > 0)
        .take(TOP_PROGRAMS);
    let by_processor = by_cpu(&reading.programs)
        .into_iter()
        .filter(|(_, uses)| *uses >= 1.0)
        .take(TOP_PROGRAMS)
        .map(|(program, _)| program);
    for program in by_memory.chain(by_processor) {
        let cpu = program
            .cpu_percent
            .map(|uses| format!(", {} of the processors", format_percent(uses)))
            .unwrap_or_default();
        let value = format!(
            "{} in {}{cpu}",
            format_bytes(program.memory),
            processes(program.count)
        );
        check.figure(&program.name, value);
    }
}

/// The findings and figures of what was read, the most serious first (`analyze.ts`, `startup.ts`).
pub fn check(reading: &Reading) -> Check {
    let mut check = Check::default();
    memory_rule(&mut check, reading);
    cpu_rule(&mut check, reading);
    drive_rules(&mut check, reading);
    if reading.programs.is_empty() {
        check.missed("the programs that use the PC", Gap::Failed);
    }
    uptime_rule(&mut check, reading);
    battery_figure(&mut check, reading);
    temp_rule(&mut check, reading);
    startup::rules(&mut check, reading.os, &reading.startup);
    network::rules(&mut check, reading);
    services::rules(&mut check, reading);
    events::rules(&mut check, reading);
    crashes::rules(&mut check, reading);
    graphics::rules(&mut check, reading);
    heavy_rule(&mut check, reading);
    program_figures(&mut check, reading);
    check
        .findings
        .sort_by_key(|finding| Reverse(finding.severity));
    if reading.os == Os::Windows {
        for finding in &mut check.findings {
            finding.fix = Fix::of(finding.rule);
        }
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive_of(name: &str, free: u64, total: u64) -> Drive {
        Drive {
            name: name.into(),
            free_bytes: free * GIB,
            total_bytes: total * GIB,
        }
    }

    fn process(name: &str, gib: u64, cpu: f64) -> Process {
        Process {
            name: name.into(),
            cpu_percent: Some(cpu),
            memory: gib * GIB,
        }
    }

    pub(super) fn healthy() -> Reading {
        Reading {
            os: Os::Windows,
            cpu_percent: Some(10.0),
            cores: 8,
            memory: Some(Memory {
                total: 16 * GIB,
                available: 8 * GIB,
            }),
            drives: vec![drive_of("C:", 100, 200)],
            uptime_seconds: 3 * 86_400,
            programs: programs(&[process("chrome.exe", 2, 5.0)]),
            startup: Startup::default(),
            battery: None,
            temp: Some(Temp {
                bytes: 100 * MIB,
                complete: true,
            }),
            now: 0,
            network: None,
            services: None,
            system_log: None,
            app_log: None,
            graphics: None,
        }
    }

    #[test]
    fn a_finding_offers_what_can_be_done_about_it_on_windows_only() {
        let mut reading = healthy();
        reading.temp = Some(Temp {
            bytes: 3 * GIB,
            complete: true,
        });
        let found = check(&reading);
        assert_eq!(found.json(0)["findings"][0]["fix"], "empty-temp");
        reading.os = Os::Linux;
        assert!(check(&reading).json(0)["findings"][0].get("fix").is_none());
        assert_eq!(
            fix_request(&json!({ "fix": "startup" })),
            Some(Fix::Startup)
        );
        assert_eq!(fix_request(&json!({ "fix": "format" })), None);
        assert_eq!(
            fix_request(&json!({ "fix": "startup", "force": true })),
            None
        );
    }

    #[test]
    fn a_healthy_pc_has_nothing_wrong_and_shows_its_figures() {
        let found = check(&healthy());
        assert_eq!(found.headline(), "nothing looks wrong");
        assert!(found.findings.is_empty() && found.unread.is_empty());
        let memory = &found.figures[0];
        assert_eq!(
            (memory.label.as_str(), memory.value.as_str()),
            ("Memory in use", "50% (8 GB of 16 GB)")
        );
        let json = found.json(7);
        assert_eq!(json["ok"], true);
        assert_eq!(json["takenAt"], 7);
        assert_eq!(json["findings"], json!([]));
    }

    #[test]
    fn the_worst_is_told_first_with_the_program_that_holds_the_most() {
        let mut reading = healthy();
        reading.memory = Some(Memory {
            total: 16 * GIB,
            available: GIB / 2,
        });
        reading.cpu_percent = Some(85.0);
        reading.uptime_seconds = 20 * 86_400;
        reading.programs = programs(&[
            process("code", 1, 1.0),
            process("chrome.exe", 3, 40.0),
            process("Chrome.exe", 3, 20.0),
        ]);
        let found = check(&reading);
        let rules: Vec<Rule> = found.findings.iter().map(|finding| finding.rule).collect();
        assert_eq!(rules, [Rule::MemoryFull, Rule::CpuBusy, Rule::RestartDue]);
        assert_eq!(found.headline(), "1 problem and 2 warnings or notes");
        assert!(
            found.findings[0]
                .summary
                .contains("chrome uses the most: 6 GB in 2 processes.")
        );
        assert!(
            found.findings[1]
                .summary
                .contains("chrome uses the most: 60% of it.")
        );
        assert_eq!(found.json(0)["findings"][0]["severity"], "problem");
    }

    #[test]
    fn a_drive_is_low_only_when_little_is_left_of_it() {
        let low = |free: u64, total: u64| drive_severity(free * GIB, total * GIB);
        assert_eq!(low(80, 1000), None);
        assert_eq!(low(20, 256), Some(Severity::Warning));
        assert_eq!(low(5, 200), Some(Severity::Problem));
        let mut reading = healthy();
        // The second is too small to hold the user's files.
        reading.drives = vec![drive_of("C:", 5, 200), drive_of("E:", 0, 1)];
        let found = check(&reading);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].title, "Drive C: is almost full");
    }

    #[test]
    fn a_program_that_holds_much_is_told_of_its_own() {
        let mut reading = healthy();
        reading.programs = programs(&[process("blender", 6, 35.0)]);
        let found = check(&reading);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].title, "blender is using a lot");
    }

    #[test]
    fn what_could_not_be_read_is_said_and_never_taken_as_fine() {
        let mut reading = healthy();
        reading.memory = None;
        reading.programs.clear();
        let found = check(&reading);
        assert_eq!(
            found.unread,
            [
                "the memory (it did not work)",
                "the programs that use the PC (it did not work)"
            ]
        );
        assert_eq!(found.headline(), "I could not read everything");
    }

    #[test]
    fn processes_are_grouped_by_the_plain_names_of_their_programs() {
        let grouped = programs(&[
            process("a\u{200B}b.exe", 1, 0.0),
            process("[System Process]", 1, 0.0),
            process("notepad++.exe", 1, 0.0),
            process("Code.exe", 1, 50.0),
            process("code.exe", 1, 70.0),
        ]);
        let names: Vec<&str> = grouped
            .iter()
            .map(|program| program.name.as_str())
            .collect();
        assert_eq!(names, ["Code", "notepad++"]);
        assert_eq!(grouped[0].cpu_percent, Some(100.0));
    }

    #[test]
    fn nothing_is_read_while_the_doctor_is_off_or_guardian_says_never() {
        let settings = |enabled: bool, access: &str| {
            json!({
                "doctor": { "enabled": enabled, "remember": true },
                "guardian": { "diagnosticsAccess": access },
            })
        };
        assert_eq!(allowed(&settings(false, "ask")), Err(Refusal::Off));
        assert_eq!(allowed(&settings(true, "deny")), Err(Refusal::NotAllowed));
        assert_eq!(allowed(&settings(true, "ask")), Ok(()));
        assert!(!remembers(&settings(false, "ask")));
    }

    #[test]
    fn the_drives_are_the_fixed_ones_each_once_the_systems_first() {
        let mount = |mount: &str, device: &str, removable, read_only| Mount {
            mount: mount.into(),
            device: device.into(),
            removable,
            read_only,
            total: 100 * GIB,
            free: GIB,
        };
        let names = |drives: Vec<Drive>| {
            drives
                .into_iter()
                .map(|drive| drive.name)
                .collect::<Vec<_>>()
        };
        let windows = [
            mount(r"D:\", "", false, false),
            mount(r"c:\", "", false, false),
            mount(r"E:\", "", true, false),
            mount(r"C:\mnt\data\", "", false, false),
        ];
        assert_eq!(names(drives(Os::Windows, &windows, r"C:\")), ["C:", "D:"]);
        let linux = [
            mount("/home", "/dev/sda2", false, false),
            mount("/", "/dev/sda2", false, false),
            mount("/boot/efi", "/dev/sda1", false, false),
            mount("/snap/x", "/dev/loop3", false, true),
            mount("/mnt/c", r"C:\", false, false),
            mount("/data", "/dev/sdb1", false, false),
        ];
        assert_eq!(names(drives(Os::Linux, &linux, "/")), ["/", "/data"]);
        let mac = [
            mount("/System/Volumes/Data", "Data", false, false),
            mount("/", "Macintosh HD", false, true),
            mount("/Volumes/Installer", "Installer", true, true),
            mount("/Volumes/Work", "Work", false, false),
        ];
        assert_eq!(names(drives(Os::MacOs, &mac, "/")), ["/", "/Volumes/Work"]);
    }
}
