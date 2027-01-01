//! The services of Windows that the doctor looks at (`shared/hive/doctor/services.ts`, `main/hive/doctor/services.ts`):
//! a closed table by their short names, so that nothing of another maker's software is read, counted or told, and what
//! is said of one is the table's words. Nothing is started, stopped or changed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use super::events::{self, Area, Log, WINDOW_DAYS};
use super::{Check, Gap, Reading, Rule, Severity, ago, counted, listed};

const SHOWN: usize = 3;
/// Records of one service on this many different days are a problem, fewer a warning.
const PROBLEM_DAYS: usize = 3;

const CHANGE_START: &str = "To change a start that is set to Disabled you need an administrator: open Services (type services in the Start menu), double-click the service and choose another Startup type.";
const RESUME: &str = "A paused service does no work until it is resumed: in the Services app, right-click it and choose Resume (you need an administrator).";

pub struct Known {
    /// The short name that Windows gives it: what it is asked for by.
    pub name: &'static str,
    label: &'static str,
    /// It runs on every PC that is up.
    always: bool,
    /// How it is told when it is set to Disabled.
    disabled: Option<Severity>,
    /// Stopped though it is set to start by itself is no fault.
    stop_ok: bool,
    /// The end of a sentence that begins with its label.
    purpose: &'static str,
    matters: &'static str,
}

const ALWAYS: (bool, Option<Severity>, bool) = (true, None, false);
const WARN: (bool, Option<Severity>, bool) = (false, Some(Severity::Warning), false);
const NOTE: (bool, Option<Severity>, bool) = (false, Some(Severity::Info), false);
/// Often turned off to save the disk.
const OPTIONAL: (bool, Option<Severity>, bool) = (false, None, true);

const fn known(
    name: &'static str,
    label: &'static str,
    kind: (bool, Option<Severity>, bool),
    purpose: &'static str,
    matters: &'static str,
) -> Known {
    Known {
        name,
        label,
        always: kind.0,
        disabled: kind.1,
        stop_ok: kind.2,
        purpose,
        matters,
    }
}

pub const SERVICES: &[Known] = &[
    known(
        "RpcSs",
        "Remote Procedure Call (RPC)",
        ALWAYS,
        "lets the parts of Windows and the programs on this PC talk to one another.",
        "Almost nothing works without it.",
    ),
    known(
        "RpcEptMapper",
        "RPC Endpoint Mapper",
        ALWAYS,
        "helps programs find the part of Windows that they want to talk to.",
        "Programs and Windows services cannot find one another without it.",
    ),
    known(
        "DcomLaunch",
        "DCOM Server Process Launcher",
        ALWAYS,
        "starts parts of Windows and of programs when they are asked for.",
        "Many parts of Windows and many apps cannot start without it.",
    ),
    known(
        "EventLog",
        "Windows Event Log",
        ALWAYS,
        "keeps the log of what Windows and programs record (the one that Event Viewer shows).",
        "Without it Windows cannot write or show its log, and the doctor cannot read it.",
    ),
    known(
        "Winmgmt",
        "Windows Management Instrumentation",
        ALWAYS,
        "answers questions about this PC for Windows and for many tools.",
        "Task Manager details and many tools use it to read the PC.",
    ),
    known(
        "Schedule",
        "Task Scheduler",
        ALWAYS,
        "runs tasks at set times and when something happens.",
        "Scheduled tasks of Windows and of programs, such as some updates, do not run without it.",
    ),
    known(
        "ProfSvc",
        "User Profile Service",
        ALWAYS,
        "loads and unloads your profile when you sign in and out.",
        "Signing in can fail or give a temporary profile without it.",
    ),
    known(
        "Power",
        "Power",
        ALWAYS,
        "manages the power plan, sleep and the battery.",
        "Sleep, the power plan and the battery readings may not work without it.",
    ),
    known(
        "PlugPlay",
        "Plug and Play",
        ALWAYS,
        "recognises hardware when it is plugged in or changed.",
        "New devices are not recognised without it.",
    ),
    known(
        "CryptSvc",
        "Cryptographic Services",
        ALWAYS,
        "checks the signatures of files and keeps the certificates that Windows needs.",
        "Windows Update and installers can fail without it.",
    ),
    known(
        "BFE",
        "Base Filtering Engine",
        ALWAYS,
        "is the base of the Windows firewall and of VPN software.",
        "The firewall and VPN programs may not work without it.",
    ),
    known(
        "wuauserv",
        "Windows Update",
        WARN,
        "downloads and installs updates for Windows.",
        "No updates are found or installed without it.",
    ),
    known(
        "BITS",
        "Background Intelligent Transfer Service",
        WARN,
        "downloads files in the background for Windows Update and other programs.",
        "Updates may not download without it.",
    ),
    known(
        "TrustedInstaller",
        "Windows Modules Installer",
        WARN,
        "installs, changes and removes Windows updates and optional parts of Windows.",
        "Updates may not install without it.",
    ),
    known(
        "msiserver",
        "Windows Installer",
        WARN,
        "installs and removes programs that come as .msi files.",
        "Those installers fail without it.",
    ),
    known(
        "Dhcp",
        "DHCP Client",
        WARN,
        "asks the router for the address of this PC.",
        "A PC that gets its address from the router may have no network address without it.",
    ),
    known(
        "Dnscache",
        "DNS Client",
        NOTE,
        "remembers the names of websites that were looked up.",
        "Names are still looked up without it, usually a little slower.",
    ),
    known(
        "NlaSvc",
        "Network Location Awareness",
        NOTE,
        "tells Windows and programs which network this PC is on.",
        "Programs may think that there is no network, and the firewall may use the wrong profile.",
    ),
    known(
        "netprofm",
        "Network List Service",
        NOTE,
        "keeps a list of the networks that this PC knows.",
        "Windows may not tell when this PC is connected.",
    ),
    known(
        "LanmanWorkstation",
        "Workstation",
        NOTE,
        "connects this PC to shared folders and printers on other computers.",
        "Shared folders on other computers cannot be opened without it.",
    ),
    known(
        "WlanSvc",
        "WLAN AutoConfig",
        WARN,
        "connects this PC to Wi-Fi networks.",
        "Wi-Fi does not connect without it. A PC with no Wi-Fi does not need it.",
    ),
    known(
        "Audiosrv",
        "Windows Audio",
        WARN,
        "plays the sound of this PC.",
        "There is no sound without it.",
    ),
    known(
        "AudioEndpointBuilder",
        "Windows Audio Endpoint Builder",
        WARN,
        "finds the speakers, headphones and microphones for Windows Audio.",
        "Sound devices may be missing without it.",
    ),
    known(
        "Spooler",
        "Print Spooler",
        NOTE,
        "holds documents until the printer takes them.",
        "Nothing can be printed without it. Some people turn it off on purpose.",
    ),
    known(
        "mpssvc",
        "Windows Defender Firewall",
        WARN,
        "runs the Windows firewall.",
        "The firewall does not work without it.",
    ),
    // Another antivirus program may have turned Defender off.
    known(
        "WinDefend",
        "Microsoft Defender Antivirus Service",
        (false, Some(Severity::Info), true),
        "runs Microsoft Defender Antivirus.",
        "It can be off on purpose when another antivirus program is installed.",
    ),
    known(
        "wscsvc",
        "Security Center",
        NOTE,
        "tells Windows Security what the antivirus and the firewall are doing.",
        "Windows Security may not show the state of your protection without it.",
    ),
    known(
        "W32Time",
        "Windows Time",
        NOTE,
        "keeps the clock of this PC right.",
        "The clock can drift, and some websites and sign-ins fail with a wrong clock.",
    ),
    known(
        "SysMain",
        "SysMain",
        OPTIONAL,
        "learns which programs you open and loads them early (it was called Superfetch).",
        "Some people turn it off on purpose. Programs may open a little slower without it.",
    ),
    known(
        "WSearch",
        "Windows Search",
        OPTIONAL,
        "builds the index that makes searching for files fast.",
        "Searching for files is slower without it.",
    ),
    known(
        "DiagTrack",
        "Connected User Experiences and Telemetry",
        OPTIONAL,
        "collects diagnostics and usage data for Microsoft.",
        "Some people turn it off on purpose. While it runs it can use some disk and network.",
    ),
    known(
        "bthserv",
        "Bluetooth Support Service",
        NOTE,
        "connects Bluetooth devices.",
        "Bluetooth devices do not connect without it.",
    ),
];

/// The records of the Service Control Manager: the id, the value that names the service, and what happened.
const FAILURES: &[(u32, usize, &str)] = &[
    (7000, 0, "did not start"),
    (
        7001,
        0,
        "did not start because a service that it needs did not",
    ),
    (7009, 1, "did not answer in time when it was started"),
    (7011, 1, "did not answer a request in time"),
    (7023, 0, "ended with an error"),
    (7024, 0, "ended with an error of its own"),
    (7031, 0, "ended unexpectedly"),
    (7034, 0, "ended unexpectedly"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Stopped,
    Paused,
    Pending,
    Unknown,
}

impl State {
    /// `dwCurrentState` of the Service Control Manager.
    pub fn from_windows(state: u32) -> Self {
        match state {
            1 => State::Stopped,
            4 => State::Running,
            7 => State::Paused,
            2 | 3 | 5 | 6 => State::Pending,
            _ => State::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Auto,
    Delayed,
    Manual,
    Disabled,
    Unknown,
}

impl Start {
    /// `dwStartType` of a service's configuration, and whether it is delayed.
    pub fn from_windows(start: u32, delayed: bool) -> Self {
        match start {
            2 if delayed => Start::Delayed,
            2 => Start::Auto,
            3 => Start::Manual,
            4 => Start::Disabled,
            _ => Start::Unknown,
        }
    }
}

/// One service of the table, as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: &'static str,
    pub state: State,
    pub start: Start,
    /// It starts when something happens and may stop again: stopped is then no fault.
    pub triggered: bool,
    /// The services that it needs directly, by their short names.
    pub needs: Vec<String>,
    /// What Windows calls it: only matched to the records of the log, never told.
    pub display_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Services {
    pub list: Vec<Service>,
    /// Why some of them could not be read.
    pub gap: Option<Gap>,
}

type Found<'a> = (&'static Known, &'a Service);

fn those<'a>(found: &[Found<'a>], wanted: impl Fn(&Known, &Service) -> bool) -> Vec<Found<'a>> {
    found
        .iter()
        .copied()
        .filter(|&(known, service)| wanted(known, service))
        .collect()
}

fn names_of(labels: &[&str]) -> String {
    match labels.len() {
        0..=SHOWN => listed(labels),
        count => format!("{} and {} more", labels[..SHOWN].join(", "), count - SHOWN),
    }
}

fn labels(found: &[Found]) -> Vec<&'static str> {
    found.iter().map(|(known, _)| known.label).collect()
}

/// How it is, telling stopped from set to Disabled: a disabled service can still be running.
fn condition(service: &Service) -> &'static str {
    match (service.start, service.state) {
        (Start::Disabled, State::Running) => "set to Disabled, and it is still running now",
        (Start::Disabled, State::Stopped) => "stopped and set to Disabled",
        (Start::Disabled, _) => "set to Disabled",
        (_, State::Paused) => "paused",
        _ => "stopped",
    }
}

fn sentences(found: &[Found]) -> String {
    let mut lines: Vec<String> = found
        .iter()
        .take(SHOWN)
        .map(|(known, service)| {
            format!(
                "{} {} It is {}. {}",
                known.label,
                known.purpose,
                condition(service),
                known.matters
            )
        })
        .collect();
    if found.len() > SHOWN {
        let more = found.len() - SHOWN;
        let are = if more == 1 { "is" } else { "are" };
        lines.push(format!("{more} more {are} the same."));
    }
    lines.join(" ")
}

fn joined(parts: Vec<String>) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn when(shown: bool, text: impl Into<String>) -> String {
    if shown { text.into() } else { String::new() }
}

fn core_rule(check: &mut Check, found: &[Found]) {
    if found.is_empty() {
        return;
    }
    let disabled = found.iter().any(|(_, s)| s.start == Start::Disabled);
    let waits = found.iter().any(|(_, s)| s.start != Start::Disabled);
    let paused = found.iter().any(|(_, s)| s.state == State::Paused);
    let down = found
        .iter()
        .filter(|(_, s)| matches!(s.state, State::Stopped | State::Paused))
        .count();
    let (parts, are) = match found.len() {
        1 => ("A part", "is"),
        _ => ("Parts", "are"),
    };
    let off = if down == found.len() {
        format!("{are} not")
    } else if down == 0 {
        format!("{are} set to Disabled")
    } else {
        "are not running or are set to Disabled".to_string()
    };
    let title = format!("{parts} of Windows that should always be running {off}");
    let summary = joined(vec![
        format!("{title}: {}.", names_of(&labels(found))),
        sentences(found),
        when(
            waits,
            "If this PC has only just started, wait a few minutes and check again: some parts start a little after the rest. Restarting the PC starts the parts that are set to start by itself.",
        ),
        when(disabled, CHANGE_START),
        when(paused, RESUME),
    ]);
    check.find(Rule::SvCore, Severity::Warning, title, summary);
}

/// A service that needs another that is set to Disabled cannot start: told for the pairs of the table only.
fn dependency_rule(check: &mut Check, found: &[Found]) {
    let mut pairs = Vec::new();
    for (known, service) in found {
        if service.start == Start::Disabled {
            continue;
        }
        for name in &service.needs {
            let needed = found.iter().find(|(needed, needed_service)| {
                needed.name.eq_ignore_ascii_case(name) && needed_service.start == Start::Disabled
            });
            if let Some((needed, _)) = needed {
                pairs.push(format!(
                    "{} needs {}, which is set to Disabled",
                    known.label, needed.label
                ));
            }
        }
    }
    if pairs.is_empty() {
        return;
    }
    let title = if pairs.len() == 1 {
        "A service needs another that is set to Disabled"
    } else {
        "Services need others that are set to Disabled"
    };
    let more = pairs.len().saturating_sub(SHOWN);
    let mut told = pairs.into_iter().take(SHOWN).collect::<Vec<_>>().join("; ");
    if more > 0 {
        told.push_str(&format!("; and {more} more"));
    }
    check.find(
        Rule::SvDependency,
        Severity::Warning,
        title,
        format!(
            "{told}. A service cannot start while a service that it needs is set to Disabled. What a service needs that is not in my list was not looked at. {CHANGE_START}"
        ),
    );
}

fn disabled_rule(check: &mut Check, found: &[Found]) {
    if found.is_empty() {
        return;
    }
    let mut ordered = found.to_vec();
    ordered.sort_by_key(|(known, _)| known.disabled == Some(Severity::Info));
    let noted: Vec<&str> = ordered
        .iter()
        .filter(|(known, _)| known.disabled == Some(Severity::Info))
        .map(|(known, _)| known.label)
        .collect();
    let warned = noted.len() < ordered.len();
    let one = ordered.len() == 1;
    let title = if one {
        "A service of Windows is set to Disabled"
    } else {
        "Services of Windows are set to Disabled"
    };
    let summary = joined(vec![
        format!(
            "Set to Disabled, which means that Windows does not start {}: {}.",
            if one { "it" } else { "them" },
            names_of(&labels(&ordered))
        ),
        sentences(&ordered),
        when(
            !noted.is_empty(),
            format!(
                "Some people set {} to Disabled on purpose, so {} may be no fault.",
                names_of(&noted),
                if noted.len() == 1 { "that" } else { "those" }
            ),
        ),
        when(warned, CHANGE_START),
    ]);
    let severity = if warned {
        Severity::Warning
    } else {
        Severity::Info
    };
    check.find(Rule::SvDisabled, severity, title, summary);
}

/// One that starts by itself and is not running, or one that is paused: not those that start when they are needed.
fn stopped_rule(check: &mut Check, found: &[Found]) {
    if found.is_empty() {
        return;
    }
    let (paused, down): (Vec<Found>, Vec<Found>) = found
        .iter()
        .copied()
        .partition(|(_, service)| service.state == State::Paused);
    let one = found.len() == 1;
    let title = match (down.is_empty(), one) {
        (true, true) => "A service is paused",
        (true, false) => "Services are paused",
        (false, true) => "A service that starts by itself is not running",
        (false, false) => "Services that start by themselves are not running",
    };
    let (they, them) = if down.len() == 1 {
        ("It", "it")
    } else {
        ("They", "them")
    };
    let why = if down.len() == 1 { "it" } else { "they" };
    let summary = joined(vec![
        when(
            !down.is_empty(),
            format!(
                "Set to start by itself, and not running: {}.",
                names_of(&labels(&down))
            ),
        ),
        when(
            !paused.is_empty(),
            format!("Paused, so doing no work: {}.", names_of(&labels(&paused))),
        ),
        sentences(found),
        when(
            !down.is_empty(),
            format!(
                "{they} may still be starting, may have ended, or may have been stopped by someone. Restarting the PC starts {them} again; Event Viewer (Windows Logs, System) may say why {why} ended."
            ),
        ),
        when(!paused.is_empty(), RESUME),
    ]);
    check.find(Rule::SvStopped, Severity::Warning, title, summary);
}

#[derive(Default)]
struct Trouble {
    days: BTreeSet<NaiveDate>,
    last: i64,
    /// Each way that it was said, and how many records said it.
    parts: Vec<(&'static str, usize)>,
}

impl Trouble {
    fn total(&self) -> usize {
        self.parts.iter().map(|(_, count)| count).sum()
    }

    fn line(&self, known: &Known, least: &str, now: i64) -> String {
        let mut parts = self.parts.clone();
        parts.sort_by_key(|part| Reverse(part.1));
        let told: Vec<String> = parts
            .iter()
            .take(SHOWN)
            .enumerate()
            .map(|(index, (words, count))| match index {
                0 => format!(
                    "{least}{} that it {words}",
                    counted(*count, "report", "reports")
                ),
                _ => format!("{count} that it {words}"),
            })
            .collect();
        let others = parts.len() - told.len();
        let told: Vec<&str> = told.iter().map(String::as_str).collect();
        let kinds = match others {
            0 => listed(&told),
            1 => format!("{} and 1 of another kind", told.join(", ")),
            _ => format!("{} and {others} of other kinds", told.join(", ")),
        };
        format!(
            "{}: {kinds}, on {least}{}; the last was {}.",
            known.label,
            counted(self.days.len(), "day", "days"),
            ago(now, self.last)
        )
    }
}

/// What the Service Control Manager wrote of trouble with the services of the table. A record names its service by its
/// short name or by what Windows calls it; a name that two of them have is given to neither.
fn failure_rule(check: &mut Check, reading: &Reading, services: &Services, log: &Log) {
    let mut names: BTreeMap<String, Option<&'static str>> = BTreeMap::new();
    for service in &services.list {
        for token in [service.name, &service.display_name] {
            let token = token.trim().to_lowercase();
            if token.is_empty() {
                continue;
            }
            names
                .entry(token)
                .and_modify(|name| {
                    if *name != Some(service.name) {
                        *name = None;
                    }
                })
                .or_insert(Some(service.name));
        }
    }
    let mut troubles: BTreeMap<&str, Trouble> = BTreeMap::new();
    for event in log.events.iter().filter(|e| e.source.area == Area::Service) {
        let Some(&(_, at, words)) = FAILURES.iter().find(|kind| kind.0 == event.source.id) else {
            continue;
        };
        let value = event
            .values
            .get(at)
            .map(|value| value.trim().to_lowercase());
        let Some(&Some(name)) = value.and_then(|value| names.get(&value)) else {
            continue;
        };
        let trouble = troubles.entry(name).or_default();
        trouble.days.insert(events::day(event.at));
        trouble.last = trouble.last.max(event.at);
        match trouble.parts.iter_mut().find(|part| part.0 == words) {
            Some(part) => part.1 += 1,
            None => trouble.parts.push((words, 1)),
        }
    }
    let mut ordered: Vec<(&Known, Trouble)> = SERVICES
        .iter()
        .filter_map(|known| Some((known, troubles.remove(known.name)?)))
        .collect();
    ordered.sort_by(|a, b| {
        b.1.days
            .len()
            .cmp(&a.1.days.len())
            .then_with(|| b.1.total().cmp(&a.1.total()))
    });
    let Some((first, worst)) = ordered.first() else {
        return;
    };
    let severity = if worst.days.len() >= PROBLEM_DAYS {
        Severity::Problem
    } else {
        Severity::Warning
    };
    let (title, what) = match ordered.len() {
        1 => (
            format!("Windows recorded trouble with {}", first.label),
            "a service".to_string(),
        ),
        count => (
            format!("Windows recorded trouble with {count} services"),
            format!("{count} services"),
        ),
    };
    let partial = log.partial(Area::Service);
    let least = if partial { "at least " } else { "" };
    let mut said = vec![format!(
        "Windows recorded, in the last {WINDOW_DAYS} days, trouble with {what} that I look at."
    )];
    said.extend(
        ordered
            .iter()
            .take(SHOWN)
            .map(|(known, trouble)| trouble.line(known, least, reading.now)),
    );
    if ordered.len() > SHOWN {
        said.push(format!(
            "{} more have reports as well.",
            ordered.len() - SHOWN
        ));
    }
    if partial {
        said.push("The log was not read in full, so there may be more.".to_string());
    }
    said.push("These are what Windows wrote down in the past, not proof that a service is failing now. The details are in Event Viewer (Windows Logs, System: the records of the Service Control Manager).".to_string());
    check.find(Rule::SvFailures, severity, title, said.join(" "));
}

pub(super) fn rules(check: &mut Check, reading: &Reading) {
    let Some(read) = &reading.services else {
        return;
    };
    let services = match read {
        Ok(services) => services,
        Err(gap) => return check.missed("the Windows services", *gap),
    };
    if let Some(gap) = services.gap {
        check.missed("some of the Windows services", gap);
    }
    let found: Vec<Found> = SERVICES
        .iter()
        .filter_map(|known| {
            let service = services.list.iter().find(|s| s.name == known.name)?;
            Some((known, service))
        })
        .collect();
    let core = those(&found, |known, s| {
        known.always
            && (s.start == Start::Disabled || matches!(s.state, State::Stopped | State::Paused))
    });
    let disabled = those(&found, |known, s| {
        !known.always && known.disabled.is_some() && s.start == Start::Disabled
    });
    let stopped = those(&found, |known, s| {
        !known.always
            && match s.state {
                State::Paused => s.start != Start::Disabled,
                State::Stopped => {
                    matches!(s.start, Start::Auto | Start::Delayed)
                        && !known.stop_ok
                        && !s.triggered
                }
                _ => false,
            }
    });
    if !found.is_empty() {
        let wrong: BTreeSet<&str> = [&core, &disabled, &stopped]
            .into_iter()
            .flatten()
            .map(|(known, _)| known.name)
            .collect();
        let checked = found.len();
        let figure = match wrong.len() {
            0 => format!("{checked} checked, all as expected"),
            count => format!("{checked} checked, {count} to look at"),
        };
        check.figure("Windows services", figure);
    }
    core_rule(check, &core);
    dependency_rule(check, &found);
    disabled_rule(check, &disabled);
    stopped_rule(check, &stopped);
    if let Some(Ok(log)) = &reading.system_log {
        failure_rule(check, reading, services, log);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::events::{Event, SYSTEM};
    use crate::doctor::tests::healthy;

    const DAY: i64 = 86_400_000;
    const NOW: i64 = 1_800_000_000_000;

    fn service(name: &'static str, state: State, start: Start) -> Service {
        Service {
            name,
            state,
            start,
            triggered: false,
            needs: Vec::new(),
            display_name: String::new(),
        }
    }

    fn checked(list: Vec<Service>, events: Vec<Event>) -> Check {
        let mut reading = healthy();
        reading.now = NOW;
        reading.services = Some(Ok(Services { list, gap: None }));
        reading.system_log = Some(Ok(Log {
            events,
            ..Log::default()
        }));
        crate::doctor::check(&reading)
    }

    #[test]
    fn only_a_service_that_should_be_running_is_told_as_stopped() {
        let mut bits = service("BITS", State::Stopped, Start::Delayed);
        bits.triggered = true;
        let found = checked(
            vec![
                service("Spooler", State::Stopped, Start::Auto),
                service("W32Time", State::Stopped, Start::Manual),
                bits,
                service("WSearch", State::Stopped, Start::Auto),
                service("Audiosrv", State::Running, Start::Auto),
            ],
            Vec::new(),
        );
        assert_eq!(found.findings.len(), 1);
        assert_eq!(
            found.findings[0].title,
            "A service that starts by itself is not running"
        );
        assert!(found.findings[0].summary.contains("Print Spooler"));
        assert!(
            found
                .figures
                .iter()
                .any(|figure| figure.value == "5 checked, 1 to look at")
        );
    }

    #[test]
    fn what_is_disabled_and_what_windows_recorded_of_trouble_are_told() {
        let mut audio = service("Audiosrv", State::Stopped, Start::Auto);
        audio.needs = vec!["audioendpointbuilder".into()];
        let mut spooler = service("Spooler", State::Running, Start::Auto);
        spooler.display_name = "Druckwarteschlange".into();
        let source = SYSTEM
            .iter()
            .find(|source| source.area == Area::Service && source.id == 7034)
            .unwrap_or(&SYSTEM[0]);
        let events = (1..=3)
            .map(|day| Event {
                source,
                level: 2,
                at: NOW - day * DAY,
                values: vec!["Druckwarteschlange".into()],
            })
            .collect();
        let found = checked(
            vec![
                audio,
                service("AudioEndpointBuilder", State::Stopped, Start::Disabled),
                spooler,
            ],
            events,
        );
        let rules: Vec<Rule> = found.findings.iter().map(|finding| finding.rule).collect();
        assert_eq!(
            rules,
            [
                Rule::SvFailures,
                Rule::SvDependency,
                Rule::SvDisabled,
                Rule::SvStopped
            ]
        );
        assert!(
            found.findings[0]
                .summary
                .contains("Print Spooler: 3 reports that it ended unexpectedly, on 3 days")
        );
    }
}
