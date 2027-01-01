//! What the doctor remembers of its checks (`shared/hive/doctor/history.ts`): on which days each kind of problem was
//! found, never a figure, a name or a path.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Finding, Rule, Severity};

/// The file is never larger.
pub const FILE_BYTES: usize = 64 * 1024;
const VERSION: u64 = 1;
const SEEN: usize = 400;
const KEEP_DAYS: u64 = 90;
/// How far back "found before" counts.
const RECENT_DAYS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    rule: Rule,
    day: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    seen: Vec<Seen>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub label: &'static str,
    /// On how many days of the time that is kept a check found it.
    pub days: usize,
    pub last_day: String,
}

/// The `DoctorMemoryView` of the page; this app measures no fix afterwards, so none is told as one that helped.
pub fn view(state: &str, problems: &[Problem]) -> Value {
    json!({ "state": state, "problems": problems, "helped": [] })
}

fn label(rule: Rule) -> &'static str {
    match rule {
        Rule::MemoryFull => "Memory almost full",
        Rule::CpuBusy => "Processor very busy",
        Rule::DiskLow => "A drive running out of room",
        Rule::RestartDue => "A restart long overdue",
        Rule::StartupMany => "Many startup programs",
        Rule::StartupOptional => "An optional startup program",
        Rule::HeavyProgram => "A program using a lot",
        Rule::TempLarge => "Large temporary files",
        Rule::NetOffline => "Not connected to a network",
        Rule::NetNoAddress => "No address from the network",
        Rule::NetNoInternet => "No internet",
        Rule::NetNoDns => "No DNS server",
        Rule::NetProxy => "A proxy while offline",
        Rule::NetVerdictDiffers => "Windows wrong about the internet",
        Rule::NetLinkSlow => "A slow network link",
        Rule::NetPortal => "A sign-in page in the way",
        Rule::NetRouterSilent => "The router not answering",
        Rule::NetDnsFailing => "Names not found",
        Rule::NetWebFailed => "The internet not reached",
        Rule::NetSlow => "A slow connection",
        Rule::SvCore => "Parts of Windows not running",
        Rule::SvDependency => "A service that cannot start",
        Rule::SvFailures => "Trouble with services",
        Rule::SvDisabled => "Services set to Disabled",
        Rule::SvStopped => "Services not running",
        Rule::EvUnexpectedShutdown => "Shutdowns without warning",
        Rule::EvBugcheck => "Blue screens",
        Rule::EvDiskFailing => "Signs of a failing drive",
        Rule::EvDiskRetries => "Drive retries",
        Rule::EvHardwareErrors => "Hardware errors",
        Rule::EvHardwareCorrected => "Corrected hardware errors",
        Rule::EvDisplayReset => "Graphics driver resets",
        Rule::EvLowMemory => "Windows short of memory",
        Rule::EvCpuLimited => "The processor held back",
        Rule::EvUpdateFailing => "Failed Windows updates",
        Rule::ApCrashes => "Programs that crash",
        Rule::ApHangs => "Programs that freeze",
        Rule::ApMany => "Many crashes",
        Rule::GraphicsOld => "An old graphics driver",
    }
}

fn text_of(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

fn is_day(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok_and(|day| text_of(day) == text)
}

/// The first day of the last `days` days, today among them.
fn first_day(today: NaiveDate, days: u64) -> String {
    text_of(today.checked_sub_days(Days::new(days - 1)).unwrap_or(today))
}

impl History {
    /// None for a file that is not what it should be, also one of a newer version: it is left as it is.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > FILE_BYTES {
            return None;
        }
        let file: Value = serde_json::from_slice(bytes).ok()?;
        if file["version"] != VERSION {
            return None;
        }
        let seen = file["seen"]
            .as_array()?
            .iter()
            .filter_map(|entry| Seen::deserialize(entry).ok())
            .filter(|seen| is_day(&seen.day))
            .collect();
        Some(Self { seen })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        json!({ "version": VERSION, "seen": self.seen })
            .to_string()
            .into_bytes()
    }

    /// Takes out what is older than it is kept, and the oldest beyond the most that is held; whether any went.
    pub fn prune(&mut self, today: NaiveDate) -> bool {
        let first = first_day(today, KEEP_DAYS);
        let before = self.seen.len();
        self.seen.retain(|seen| seen.day >= first);
        self.seen.drain(..self.seen.len().saturating_sub(SEEN));
        self.seen.len() != before
    }

    /// Notes the problems of a check, not its notes, for today (`withSeen`); whether anything changed.
    pub fn note(&mut self, findings: &[Finding], today: NaiveDate) -> bool {
        let day = text_of(today);
        let mut added = false;
        for finding in findings {
            let seen = Seen {
                rule: finding.rule,
                day: day.clone(),
            };
            if finding.severity != Severity::Info && !self.seen.contains(&seen) {
                self.seen.push(seen);
                added = true;
            }
        }
        let pruned = self.prune(today);
        added || pruned
    }

    /// Says in each problem on how many other days of the last month it was found too (`recall`).
    pub fn recall(&self, findings: &mut [Finding], today: NaiveDate) {
        let first = first_day(today, RECENT_DAYS);
        let now = text_of(today);
        for finding in findings
            .iter_mut()
            .filter(|finding| finding.severity != Severity::Info)
        {
            let days: BTreeSet<&str> = self
                .seen
                .iter()
                .filter(|seen| seen.rule == finding.rule && seen.day >= first && seen.day < now)
                .map(|seen| seen.day.as_str())
                .collect();
            match days.len() {
                0 => {}
                1 => finding
                    .summary
                    .push_str(" An earlier check on another day of the last month found this too."),
                days => finding.summary.push_str(&format!(
                    " Earlier checks on {days} other days of the last month found this too."
                )),
            }
        }
    }

    /// What was found, for the page: the last found first (`remembered`).
    pub fn problems(&self, today: NaiveDate) -> Vec<Problem> {
        let first = first_day(today, KEEP_DAYS);
        let mut found: BTreeMap<Rule, BTreeSet<&str>> = BTreeMap::new();
        for seen in self.seen.iter().filter(|seen| seen.day >= first) {
            found.entry(seen.rule).or_default().insert(&seen.day);
        }
        let mut problems: Vec<Problem> = found
            .into_iter()
            .map(|(rule, days)| Problem {
                label: label(rule),
                days: days.len(),
                last_day: days
                    .last()
                    .map(|day| (*day).to_string())
                    .unwrap_or_default(),
            })
            .collect();
        problems.sort_by(|a, b| {
            b.last_day
                .cmp(&a.last_day)
                .then_with(|| a.label.cmp(b.label))
        });
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, day).unwrap_or_default()
    }

    fn finding(rule: Rule, severity: Severity) -> Finding {
        Finding {
            rule,
            severity,
            title: String::new(),
            summary: String::new(),
            fix: None,
        }
    }

    #[test]
    fn problems_are_noted_by_day_and_told_again_on_later_days() {
        let mut history = History::default();
        let found = [
            finding(Rule::MemoryFull, Severity::Problem),
            finding(Rule::RestartDue, Severity::Info),
        ];
        assert!(history.note(&found, day(1)));
        assert!(!history.note(&found, day(1)));
        assert!(history.note(&found, day(2)));
        let mut later = found.to_vec();
        history.recall(&mut later, day(3));
        assert_eq!(
            later[0].summary,
            " Earlier checks on 2 other days of the last month found this too."
        );
        assert_eq!(later[1].summary, "");
        let problems = history.problems(day(3));
        assert_eq!(problems.len(), 1);
        assert_eq!(
            (
                problems[0].label,
                problems[0].days,
                problems[0].last_day.as_str()
            ),
            ("Memory almost full", 2, "2027-01-02")
        );
        assert!(!history.prune(day(1) + Days::new(89)));
        assert!(history.prune(day(1) + Days::new(90)));
    }

    #[test]
    fn a_damaged_or_newer_file_is_refused_and_an_unknown_entry_skipped() {
        assert_eq!(History::parse(b"{"), None);
        assert_eq!(History::parse(br#"{"version":2,"seen":[]}"#), None);
        assert_eq!(History::parse(&vec![b' '; FILE_BYTES + 1]), None);
        let file = br#"{"version":1,"seen":[{"rule":"memory-full","day":"2027-01-01"},{"rule":"new-rule","day":"2027-01-01"},{"rule":"cpu-busy","day":"today"}]}"#;
        let history = History::parse(file).unwrap_or_default();
        assert_eq!(history.problems(day(2)).len(), 1);
        assert_eq!(History::parse(&history.to_bytes()), Some(history));
    }
}
