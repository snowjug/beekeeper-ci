//! The System and Application logs of Windows (`shared/hive/doctor/events.ts`, `doctor-events.ps1`): which records are
//! asked for, what of one is kept, and what the records of the System log mean (`main/hive/doctor/eventlog.ts`). Only the
//! records of a closed table are asked for, and of one only the values that a rule reads: never its text. A log is
//! evidence of what happened, not proof of what is wrong now.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Local, NaiveDate};

use super::{Check, Gap, Reading, Rule, Severity, ago, counted, listed, stopcodes, times};

pub const WINDOW_DAYS: u64 = 7;
/// The most records that are read of one id: where an id has more, its count is told as "at least".
pub const MAX_PER_ID: usize = 1000;
/// The values of a record that are kept, and the most characters of one: nothing more is read by a rule.
const VALUES: usize = 8;
const VALUE_CHARS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Shutdown,
    Bugcheck,
    Disk,
    Retries,
    Hardware,
    Display,
    Memory,
    Throttle,
    Update,
    /// Trouble with a service, as the Service Control Manager records it.
    Service,
    Crash,
    Hang,
}

/// One id of one provider that is asked for, at these levels (1 critical, 2 error, 3 warning, 4 information).
#[derive(Debug, PartialEq, Eq)]
pub struct Source {
    pub provider: &'static str,
    pub id: u32,
    pub levels: &'static [u8],
    pub area: Area,
}

const fn source(provider: &'static str, id: u32, levels: &'static [u8], area: Area) -> Source {
    Source {
        provider,
        id,
        levels,
        area,
    }
}

const ANY: &[u8] = &[1, 2, 3];
const FAILURE: &[u8] = &[2, 3];
const SCM: &str = "Service Control Manager";

/// What is asked of the System log.
pub const SYSTEM: &[Source] = &[
    source("Microsoft-Windows-Kernel-Power", 41, &[1], Area::Shutdown),
    source("EventLog", 6008, &[2], Area::Shutdown),
    source(
        "Microsoft-Windows-WER-SystemErrorReporting",
        1001,
        &[2],
        Area::Bugcheck,
    ),
    // A bad block, a controller error, a failure that the drive predicts, a read or write that failed; 153 is a retry.
    source("disk", 7, FAILURE, Area::Disk),
    source("disk", 11, FAILURE, Area::Disk),
    source("disk", 52, FAILURE, Area::Disk),
    source("disk", 51, FAILURE, Area::Disk),
    source("disk", 153, FAILURE, Area::Retries),
    source("Ntfs", 55, FAILURE, Area::Disk),
    source("storahci", 129, FAILURE, Area::Retries),
    source("stornvme", 129, FAILURE, Area::Retries),
    // A warning is an error that the hardware corrected.
    source("Microsoft-Windows-WHEA-Logger", 17, ANY, Area::Hardware),
    source("Microsoft-Windows-WHEA-Logger", 18, ANY, Area::Hardware),
    source("Microsoft-Windows-WHEA-Logger", 19, ANY, Area::Hardware),
    source("Microsoft-Windows-WHEA-Logger", 47, ANY, Area::Hardware),
    source("Display", 4101, FAILURE, Area::Display),
    source(
        "Microsoft-Windows-Resource-Exhaustion-Detector",
        2004,
        FAILURE,
        Area::Memory,
    ),
    source(
        "Microsoft-Windows-Kernel-Processor-Power",
        37,
        FAILURE,
        Area::Throttle,
    ),
    source(
        "Microsoft-Windows-WindowsUpdateClient",
        20,
        FAILURE,
        Area::Update,
    ),
    source(
        "Microsoft-Windows-WindowsUpdateClient",
        31,
        FAILURE,
        Area::Update,
    ),
    source(SCM, 7000, ANY, Area::Service),
    source(SCM, 7001, ANY, Area::Service),
    source(SCM, 7009, ANY, Area::Service),
    source(SCM, 7011, ANY, Area::Service),
    source(SCM, 7023, ANY, Area::Service),
    source(SCM, 7024, ANY, Area::Service),
    source(SCM, 7031, ANY, Area::Service),
    source(SCM, 7034, ANY, Area::Service),
];

/// What is asked of the Application log, which any program can write to.
pub const APPLICATION: &[Source] = &[
    source("Application Error", 1000, ANY, Area::Crash),
    // Windows writes a hang as information.
    source("Application Hang", 1002, &[1, 2, 3, 4], Area::Hang),
];

/// The XPath query of the records of one source in the last days.
pub fn query(source: &Source) -> String {
    let levels: Vec<String> = source
        .levels
        .iter()
        .map(|level| format!("Level={level}"))
        .collect();
    format!(
        "*[System[Provider[@Name='{}'] and EventID={} and ({}) and TimeCreated[timediff(@SystemTime) <= {}]]]",
        source.provider,
        source.id,
        levels.join(" or "),
        WINDOW_DAYS * 86_400_000
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub source: &'static Source,
    pub level: u8,
    /// Milliseconds since 1970.
    pub at: i64,
    pub values: Vec<String>,
}

/// What was read of a log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Log {
    pub events: Vec<Event>,
    /// The sources whose query failed, or did not come in time: what they hold is not known.
    pub unread: Vec<&'static Source>,
    /// The sources that gave `MAX_PER_ID` records: older ones were not read.
    pub cut: Vec<&'static Source>,
}

impl Log {
    /// Whether what was counted of an area may be less than there is.
    pub fn partial(&self, area: Area) -> bool {
        self.unread
            .iter()
            .chain(&self.cut)
            .any(|source| source.area == area)
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = &tag[tag.find(&format!("{name}="))? + name.len() + 1..];
    let quote = rest.chars().next().filter(|&c| c == '\'' || c == '"')?;
    let rest = &rest[1..];
    Some(&rest[..rest.find(quote)?])
}

/// The text of XML with its entities, cut to `VALUE_CHARS`.
fn decoded(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest
            .find(';')
            .filter(|&end| end <= 10)
            .and_then(|end| entity_of(&rest[1..end]).map(|c| (c, end)));
        match entity {
            Some((c, end)) => {
                plain.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                plain.push('&');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    plain.chars().take(VALUE_CHARS).collect()
}

fn entity_of(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = match name.strip_prefix("#x") {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => name.strip_prefix('#')?.parse().ok(),
            };
            char::from_u32(number?)
        }
    }
}

/// The `Data` of an `EventData`, in their order.
fn data(text: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut rest = text;
    while values.len() < VALUES {
        let Some(at) = rest.find("<Data") else {
            break;
        };
        rest = &rest[at + "<Data".len()..];
        if !rest.starts_with(['>', ' ', '/']) {
            continue;
        }
        let Some(close) = rest.find('>') else {
            break;
        };
        let empty = rest[..close].ends_with('/');
        rest = &rest[close + 1..];
        if empty {
            values.push(String::new());
            continue;
        }
        let end = rest.find("</Data>").unwrap_or(rest.len());
        values.push(decoded(&rest[..end]));
        rest = &rest[end..];
    }
    values
}

/// What is kept of a record from the XML that Windows renders of it; none when it says no time.
pub fn event(source: &'static Source, xml: &str) -> Option<Event> {
    let system = between(xml, "<System>", "</System>")?;
    let created = between(system, "<TimeCreated", ">")?;
    let at = DateTime::parse_from_rfc3339(attribute(created, "SystemTime")?)
        .ok()?
        .timestamp_millis();
    let level = between(system, "<Level>", "</Level>")
        .and_then(|level| level.trim().parse().ok())
        .unwrap_or(0);
    let values = between(xml, "<EventData", "</EventData>")
        .map(data)
        .unwrap_or_default();
    Some(Event {
        source,
        level,
        at,
        values,
    })
}

/// The day of this PC that a record was written on.
pub(super) fn day(at: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(at)
        .unwrap_or_default()
        .with_timezone(&Local)
        .date_naive()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bin {
    Shutdown,
    Bugcheck,
    Disk,
    Retries,
    Hardware,
    Corrected,
    Display,
    Memory,
    Throttle,
    Update,
}

/// The parts that the records are counted in, as the figure names one and several.
const BINS: [(Bin, &str, &str); 10] = [
    (Bin::Shutdown, "unexpected shutdown", "unexpected shutdowns"),
    (Bin::Bugcheck, "blue screen", "blue screens"),
    (Bin::Disk, "drive error", "drive errors"),
    (Bin::Retries, "drive retry", "drive retries"),
    (Bin::Hardware, "hardware error", "hardware errors"),
    (
        Bin::Corrected,
        "corrected hardware error",
        "corrected hardware errors",
    ),
    (
        Bin::Display,
        "graphics driver reset",
        "graphics driver resets",
    ),
    (Bin::Memory, "low memory warning", "low memory warnings"),
    (
        Bin::Throttle,
        "processor speed limit",
        "processor speed limits",
    ),
    (Bin::Update, "failed update", "failed updates"),
];

impl Bin {
    fn area(self) -> Area {
        match self {
            Bin::Shutdown => Area::Shutdown,
            Bin::Bugcheck => Area::Bugcheck,
            Bin::Disk => Area::Disk,
            Bin::Retries => Area::Retries,
            Bin::Hardware | Bin::Corrected => Area::Hardware,
            Bin::Display => Area::Display,
            Bin::Memory => Area::Memory,
            Bin::Throttle => Area::Throttle,
            Bin::Update => Area::Update,
        }
    }

    fn holds(self, event: &Event) -> bool {
        let level = match self {
            Bin::Hardware => event.level != 3,
            Bin::Corrected => event.level == 3,
            _ => true,
        };
        level && event.source.area == self.area()
    }
}

struct Tally<'a> {
    events: Vec<&'a Event>,
    /// A query of it failed.
    missing: bool,
    /// What was counted may be less than there is.
    partial: bool,
}

impl<'a> Tally<'a> {
    fn of(log: &'a Log, bin: Bin) -> Self {
        Self {
            events: log.events.iter().filter(|event| bin.holds(event)).collect(),
            missing: log.unread.iter().any(|source| source.area == bin.area()),
            partial: log.partial(bin.area()),
        }
    }

    fn count(&self) -> usize {
        self.events.len()
    }

    fn last(&self) -> i64 {
        self.events.iter().map(|event| event.at).max().unwrap_or(0)
    }

    fn days(&self) -> usize {
        self.events
            .iter()
            .map(|event| day(event.at))
            .collect::<BTreeSet<_>>()
            .len()
    }

    fn rest(&self) -> &'static str {
        if self.missing {
            " Some of these records could not be read, so there may be more."
        } else {
            ""
        }
    }

    /// The two series of records of a shutdown come in pairs: the bigger is the count, never their sum.
    fn incidents(&self) -> usize {
        let mut by_provider = BTreeMap::new();
        for event in &self.events {
            *by_provider.entry(event.source.provider).or_insert(0) += 1;
        }
        by_provider.into_values().max().unwrap_or(0)
    }
}

/// The codes of the blue screens, the one that came most often first (then the newest), at most three.
fn stop_codes(bugchecks: &Tally) -> Vec<u32> {
    let mut codes: BTreeMap<u32, (usize, i64)> = BTreeMap::new();
    for event in &bugchecks.events {
        if let Some(code) = event.values.first().and_then(|v| stopcodes::code_of(v)) {
            let (count, last) = codes.entry(code).or_insert((0, 0));
            *count += 1;
            *last = (*last).max(event.at);
        }
    }
    let mut codes: Vec<(u32, (usize, i64))> = codes.into_iter().collect();
    codes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    codes.into_iter().take(3).map(|(code, _)| code).collect()
}

fn bugcheck_words(bugchecks: &Tally) -> String {
    let codes = stop_codes(bugchecks);
    if codes.is_empty() {
        return "No stop code was written for it, so what it came from is not known.".to_string();
    }
    let mut lines: Vec<String> = codes
        .iter()
        .map(|&code| match stopcodes::known(code) {
            Some(known) => {
                format!(
                    "The stop code 0x{code:08x} ({}): {}",
                    known.name, known.words
                )
            }
            None => format!("I have no words for the stop code 0x{code:08x}."),
        })
        .collect();
    if let Some(known) = codes.first().and_then(|&code| stopcodes::known(code)) {
        lines.push(stopcodes::advice(known.cause).to_string());
    }
    lines.join(" ")
}

/// What the signs of a failing drive were, each once, in a fixed order.
fn failing_signs(disk: &Tally) -> String {
    const SIGNS: [(u32, &str); 5] = [
        (7, "a bad block"),
        (11, "a controller error"),
        (52, "a failure that the drive predicts"),
        (51, "a read or write of the drive that failed"),
        (55, "a damaged file system"),
    ];
    let signs: Vec<&str> = SIGNS
        .iter()
        .filter(|&&(id, _)| disk.events.iter().any(|event| event.source.id == id))
        .map(|&(_, sign)| sign)
        .collect();
    listed(&signs)
}

/// The findings of the System log (`analyzeEvents`), and what it holds in one figure.
pub(super) fn rules(check: &mut Check, reading: &Reading) {
    let Some(read) = &reading.system_log else {
        return;
    };
    let log = match read {
        Ok(log) => log,
        Err(gap) => return check.missed("the system log", *gap),
    };
    let mut held = Vec::new();
    let mut partial = false;
    for (bin, one, many) in BINS {
        let tally = Tally::of(log, bin);
        partial |= tally.partial;
        let count = if bin == Bin::Shutdown {
            tally.incidents()
        } else {
            tally.count()
        };
        if count > 0 {
            let least = if tally.partial { "at least " } else { "" };
            held.push(format!("{least}{}", counted(count, one, many)));
        }
    }
    let every_unread = SYSTEM.iter().all(|source| log.unread.contains(&source));
    if every_unread {
        return check.missed("the system log", Gap::Failed);
    }
    if !log.unread.is_empty() {
        check.missed("the system log", Gap::Partial);
    }
    let mut figure = if held.is_empty() {
        "none of the errors that I look for".to_string()
    } else {
        held.join(", ")
    };
    if partial {
        figure.push_str(" (not read in full)");
    }
    check.figure("System log, last 7 days", figure);

    let window = format!("in the last {WINDOW_DAYS} days");
    let last = |tally: &Tally| ago(reading.now, tally.last());

    let shutdowns = Tally::of(log, Bin::Shutdown);
    let incidents = shutdowns.incidents();
    if incidents >= 1 {
        let severity = if incidents >= 3 {
            Severity::Problem
        } else {
            Severity::Warning
        };
        let title = if incidents == 1 {
            "The PC shut down without warning"
        } else {
            "The PC shut down without warning several times"
        };
        check.find(
            Rule::EvUnexpectedShutdown,
            severity,
            title,
            format!(
                "Windows recorded {} {window} that the PC did not shut down properly (the last {}). That is what a power cut, a crash, a freeze that ended with the power button, or a blue screen leaves behind: the record does not say which. If it was not a power cut or the power button, look at the heat (clean the fans and vents), the power supply, the memory (the Windows Memory Diagnostic) and the updates of the drivers and of the BIOS.{}",
                times(incidents, shutdowns.partial),
                last(&shutdowns),
                shutdowns.rest()
            ),
        );
    }

    let bugchecks = Tally::of(log, Bin::Bugcheck);
    let n = bugchecks.count();
    if n >= 1 {
        let title = if n == 1 && !bugchecks.partial {
            "Windows stopped with a blue screen".to_string()
        } else {
            format!(
                "Windows stopped with a blue screen {}",
                times(n, bugchecks.partial)
            )
        };
        check.find(
            Rule::EvBugcheck,
            Severity::Problem,
            title,
            format!(
                "Windows restarted after a blue screen {} {window} (the last {}). {}{}",
                times(n, bugchecks.partial),
                last(&bugchecks),
                bugcheck_words(&bugchecks),
                bugchecks.rest()
            ),
        );
    }

    let disk = Tally::of(log, Bin::Disk);
    if disk.count() >= 1 {
        let least = if disk.partial { "at least " } else { "" };
        check.find(
            Rule::EvDiskFailing,
            Severity::Problem,
            "Windows logged errors that point to a failing drive",
            format!(
                "Windows wrote {least}{} {window} of {} (the last {}). Back up your files now: a drive that logs these can fail without more warning. Then check the drive with the health tool of its maker, and check that its cable or slot is firm.{}",
                counted(disk.count(), "report", "reports"),
                failing_signs(&disk),
                last(&disk),
                disk.rest()
            ),
        );
    }

    let retries = Tally::of(log, Bin::Retries);
    if retries.count() >= 3 {
        let severity = if retries.days() >= 3 || retries.count() >= 20 {
            Severity::Warning
        } else {
            Severity::Info
        };
        check.find(
            Rule::EvDiskRetries,
            severity,
            "A drive had to retry reads or writes",
            format!(
                "Windows had to retry or reset reads or writes of a drive {} {window} (the last {}). A few are normal, after the PC sleeps or with a loose cable; many mean that the drive, its cable or the driver of its controller is struggling. Update the storage driver and the firmware of the drive, check the cable or slot, and back up your files if it goes on.{}",
                times(retries.count(), retries.partial),
                last(&retries),
                retries.rest()
            ),
        );
    }

    let hardware = Tally::of(log, Bin::Hardware);
    if hardware.count() >= 1 {
        let least = if hardware.partial { "at least " } else { "" };
        check.find(
            Rule::EvHardwareErrors,
            Severity::Problem,
            "The hardware reported an error that it could not correct",
            format!(
                "Windows recorded {least}{} {window} (the last {}). The processor, the memory, a drive or the main board reported it. Overheating, an overclock and failing hardware are the usual causes: remove any overclock, clean the fans and vents, update the BIOS and test the memory.{}",
                counted(
                    hardware.count(),
                    "fatal hardware error report",
                    "fatal hardware error reports"
                ),
                last(&hardware),
                hardware.rest()
            ),
        );
    }

    let corrected = Tally::of(log, Bin::Corrected);
    if corrected.count() >= 5 {
        let least = if corrected.partial { "at least " } else { "" };
        check.find(
            Rule::EvHardwareCorrected,
            Severity::Info,
            "The hardware corrected errors by itself",
            format!(
                "Windows recorded {least}{} hardware error reports {window} that the hardware corrected on its own. A few are normal. A steady stream can point to a device on the PCI Express bus, the memory or the processor working at its limit (a tuned or overclocked setting), and is worth a look if the PC also crashes.{}",
                corrected.count(),
                corrected.rest()
            ),
        );
    }

    let display = Tally::of(log, Bin::Display);
    if display.count() >= 3 {
        check.find(
            Rule::EvDisplayReset,
            Severity::Warning,
            "The graphics driver stopped answering and recovered",
            format!(
                "The graphics driver stopped answering and was reset by Windows {} {window} (the last {}): the screen goes dark for a moment when it happens. Install the latest driver from the maker of the graphics card (with the clean install option), and check that the card is not too hot.{}",
                times(display.count(), display.partial),
                last(&display),
                display.rest()
            ),
        );
    }

    let memory = Tally::of(log, Bin::Memory);
    if memory.count() >= 1 {
        check.find(
            Rule::EvLowMemory,
            Severity::Warning,
            "Windows ran short of memory",
            format!(
                "Windows warned {} {window} that it was running out of virtual memory (the memory and the paging file together), the last {}. Close the programs that you do not use, restart the ones that grow (a browser with many tabs, for one) and make sure that the drive that holds the paging file has room.{}",
                times(memory.count(), memory.partial),
                last(&memory),
                memory.rest()
            ),
        );
    }

    let throttle = Tally::of(log, Bin::Throttle);
    if throttle.days() >= 2 {
        let least = if throttle.partial { "at least " } else { "" };
        check.find(
            Rule::EvCpuLimited,
            Severity::Info,
            "The firmware held the processor below its full speed",
            format!(
                "The firmware held the processor below its full speed on {least}{} days {window} (the last {}). Heat, the power mode, a weak charger and a limit of power or current in the BIOS can cause it. It matters only if the PC feels slow: check the power mode, clean the fans and vents, and use the charger that came with the PC.{}",
                throttle.days(),
                last(&throttle),
                throttle.rest()
            ),
        );
    }

    let update = Tally::of(log, Bin::Update);
    if update.count() >= 2 {
        let least = if update.partial { "at least " } else { "" };
        check.find(
            Rule::EvUpdateFailing,
            Severity::Info,
            "Windows updates failed",
            format!(
                "Windows recorded {least}{} reports {window} of an update that failed to download or to install (the last {}). Restart the PC, run the Windows Update troubleshooter (Settings > System > Troubleshoot) and try again.{}",
                update.count(),
                last(&update),
                update.rest()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::tests::healthy;

    const HOUR: i64 = 3_600_000;
    const NOW: i64 = 1_800_000_000_000;

    fn of(area: Area, id: u32) -> &'static Source {
        SYSTEM
            .iter()
            .find(|source| source.area == area && source.id == id)
            .unwrap_or(&SYSTEM[0])
    }

    fn written(source: &'static Source, level: u8, ago: i64, values: &[&str]) -> Event {
        Event {
            source,
            level,
            at: NOW - ago,
            values: values.iter().map(|value| value.to_string()).collect(),
        }
    }

    fn checked(log: Log) -> Check {
        let mut reading = healthy();
        reading.now = NOW;
        reading.system_log = Some(Ok(log));
        crate::doctor::check(&reading)
    }

    #[test]
    fn a_record_is_read_from_its_xml_with_its_values_in_order() {
        let classic = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='disk'/><EventID Qualifiers='32772'>153</EventID><Level>3</Level><TimeCreated SystemTime='2027-01-01T00:00:01.5000000Z'/></System><EventData><Data>\\Device\\Harddisk1</Data><Data/><Data Name='x'>a &amp; &lt;b&gt; &#65;&#x42; & c</Data><Binary>00</Binary></EventData></Event>";
        let Some(event) = event(of(Area::Retries, 153), classic) else {
            panic!("the record was not read");
        };
        assert_eq!(event.level, 3);
        assert_eq!(event.at, 1_798_761_601_500);
        assert_eq!(event.values, ["\\Device\\Harddisk1", "", "a & <b> AB & c"]);
        assert_eq!(
            query(of(Area::Shutdown, 41)),
            "*[System[Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41 and (Level=1) and TimeCreated[timediff(@SystemTime) <= 604800000]]]"
        );
    }

    #[test]
    fn a_shutdown_is_counted_once_and_a_blue_screen_told_with_its_code() {
        let bugcheck = of(Area::Bugcheck, 1001);
        let found = checked(Log {
            events: vec![
                written(of(Area::Shutdown, 41), 1, HOUR, &[]),
                written(of(Area::Shutdown, 6008), 2, HOUR, &[]),
                written(bugcheck, 2, 2 * HOUR, &["0x0000009f (0x3, 0x1)"]),
                written(of(Area::Retries, 153), 3, HOUR, &[]),
            ],
            ..Log::default()
        });
        assert_eq!(found.findings.len(), 2);
        assert_eq!(found.findings[0].rule, Rule::EvBugcheck);
        assert!(
            found.findings[0]
                .summary
                .contains("0x0000009f (DRIVER_POWER_STATE_FAILURE)")
        );
        assert_eq!(found.findings[1].title, "The PC shut down without warning");
        assert!(found.findings[1].summary.contains("the last 1 hour ago"));
        let figure = found.figures.iter().find(|f| f.label.starts_with("System"));
        assert_eq!(
            figure.map(|figure| figure.value.as_str()),
            Some("1 unexpected shutdown, 1 blue screen, 1 drive retry")
        );
    }

    #[test]
    fn what_the_hardware_corrected_is_not_taken_for_an_error_and_a_gap_is_said() {
        let whea = of(Area::Hardware, 17);
        let found = checked(Log {
            events: (0..5).map(|n| written(whea, 3, n * HOUR, &[])).collect(),
            unread: vec![of(Area::Disk, 7)],
            cut: vec![whea],
        });
        let rules: Vec<Rule> = found.findings.iter().map(|finding| finding.rule).collect();
        assert_eq!(rules, [Rule::EvHardwareCorrected]);
        assert!(found.findings[0].summary.contains("at least 5"));
        assert!(found.figures.iter().any(|figure| {
            figure.value == "at least 5 corrected hardware errors (not read in full)"
        }));
        let none = checked(Log {
            unread: SYSTEM.iter().collect(),
            ..Log::default()
        });
        assert_eq!(none.unread, ["the system log (it did not work)"]);
    }
}
