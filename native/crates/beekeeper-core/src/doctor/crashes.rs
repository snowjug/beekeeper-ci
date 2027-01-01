//! The programs that crashed or stopped responding (`main/hive/doctor/crashes.ts`): of a record of the Application log,
//! which any program can write to, only the name of the program's file and the code of a crash are read.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use super::events::{self, Area, Event, WINDOW_DAYS};
use super::{Check, Gap, Reading, Rule, Severity, ago, counted, program_name};

/// How many programs a finding tells one by one: the others are counted.
const SHOWN: usize = 3;
/// A program is told when it did so this many times; on this many days it is a problem.
const TIMES: usize = 3;
const PROBLEM_DAYS: usize = 3;
/// All of them together are told when there are this many, of three programs or more.
const MANY: usize = 20;

#[derive(Default)]
struct Tally {
    name: String,
    count: usize,
    days: BTreeSet<NaiveDate>,
    last: i64,
    codes: BTreeMap<String, usize>,
}

impl Tally {
    /// The code that it crashed with most often.
    fn code(&self) -> Option<&str> {
        self.codes
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(code, _)| code.as_str())
    }
}

/// The code of a crash, as the record's seventh value writes it.
fn code_of(event: &Event) -> Option<String> {
    let value = event.values.get(6)?;
    let digits = value.strip_prefix("0x").unwrap_or(value);
    (digits.len() == 8 && digits.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("0x{}", digits.to_ascii_lowercase()))
}

/// The programs of one kind, the ones that did it most first. A name in another case is the same program.
fn tallies(events: &[Event], area: Area) -> Vec<Tally> {
    let mut by_name: BTreeMap<String, Tally> = BTreeMap::new();
    for event in events.iter().filter(|event| event.source.area == area) {
        let Some(name) = event.values.first().and_then(|raw| program_name(raw)) else {
            continue;
        };
        let tally = by_name.entry(name.to_lowercase()).or_default();
        tally.count += 1;
        tally.days.insert(events::day(event.at));
        tally.last = tally.last.max(event.at);
        if area == Area::Crash
            && let Some(code) = code_of(event)
        {
            *tally.codes.entry(code).or_insert(0) += 1;
        }
        if tally.name.is_empty() {
            tally.name = name;
        }
    }
    let mut named: Vec<Tally> = by_name.into_values().collect();
    named.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.days.len().cmp(&a.days.len()))
            .then_with(|| a.name.cmp(&b.name))
    });
    named
}

fn told(count: usize, area: Area) -> String {
    match area {
        Area::Hang => counted(count, "freeze", "freezes"),
        _ => counted(count, "crash", "crashes"),
    }
}

pub(super) fn rules(check: &mut Check, reading: &Reading) {
    let Some(read) = &reading.app_log else {
        return;
    };
    let log = match read {
        Ok(log) => log,
        Err(gap) => return check.missed("the application log", *gap),
    };
    let partial = log.partial(Area::Crash) || log.partial(Area::Hang);
    if events::APPLICATION
        .iter()
        .all(|source| log.unread.contains(&source))
    {
        return check.missed("the application log", Gap::Failed);
    }
    if !log.unread.is_empty() {
        check.missed("the application log", Gap::Partial);
    }
    let of = |area: Area| {
        log.events
            .iter()
            .filter(|event| event.source.area == area)
            .count()
    };
    let (crashes, hangs) = (of(Area::Crash), of(Area::Hang));
    let least = if partial { "at least " } else { "" };
    let mut figure = if crashes + hangs == 0 {
        "no crashes or freezes".to_string()
    } else {
        format!(
            "{least}{} and {}",
            told(crashes, Area::Crash),
            told(hangs, Area::Hang)
        )
    };
    if partial {
        figure.push_str(" (not read in full)");
    }
    check.figure("Programs, last 7 days", figure);

    let mut programs = BTreeSet::new();
    for (area, rule, verb) in [
        (Area::Crash, Rule::ApCrashes, "crashing"),
        (Area::Hang, Rule::ApHangs, "freezing"),
    ] {
        let named = tallies(&log.events, area);
        programs.extend(named.iter().map(|tally| tally.name.to_lowercase()));
        let again: Vec<&Tally> = named.iter().filter(|tally| tally.count >= TIMES).collect();
        if again.is_empty() {
            continue;
        }
        let severity = if again.iter().any(|tally| tally.days.len() >= PROBLEM_DAYS) {
            Severity::Problem
        } else {
            Severity::Warning
        };
        let mut said: Vec<String> = again
            .iter()
            .take(SHOWN)
            .map(|tally| {
                let code = tally
                    .code()
                    .map(|code| format!(" Most often with the code {code}."))
                    .unwrap_or_default();
                format!(
                    "{}: {least}{} on {}, the last {}.{code}",
                    tally.name,
                    told(tally.count, area),
                    counted(tally.days.len(), "day", "days"),
                    ago(reading.now, tally.last)
                )
            })
            .collect();
        if again.len() > SHOWN {
            said.push(format!("{} more are not listed.", again.len() - SHOWN));
        }
        let them = if again.len() == 1 { "it" } else { "them" };
        said.push(format!(
            "Update {them} and the driver of your graphics card, and restart the PC; if it goes on, repair or reinstall {them}."
        ));
        said.push(
            "This is what Windows recorded in the past, and any program can write to that log."
                .to_string(),
        );
        let title = match again.as_slice() {
            [one] => format!("{} keeps {verb}", one.name),
            _ => format!("{} programs keep {verb}", again.len()),
        };
        check.find(rule, severity, title, said.join(" "));
    }

    let all = crashes + hangs;
    if programs.len() >= SHOWN && all >= MANY {
        check.find(
            Rule::ApMany,
            Severity::Warning,
            "Many programs have crashed or frozen",
            format!(
                "Windows recorded {least}{all} crashes and freezes of {} or more programs in the last {WINDOW_DAYS} days. When many different programs fail, look at what they share: the memory (Windows Memory Diagnostic), a full or failing drive, the drivers and the security software.",
                programs.len()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::events::{APPLICATION, Log};
    use crate::doctor::tests::healthy;

    const DAY: i64 = 86_400_000;
    const NOW: i64 = 1_800_000_000_000;

    fn record(area: Area, name: &str, ago: i64) -> Event {
        let source = APPLICATION
            .iter()
            .find(|source| source.area == area)
            .unwrap_or(&APPLICATION[0]);
        let mut values = vec![name.to_string(); 6];
        values.push("c0000005".to_string());
        Event {
            source,
            level: 2,
            at: NOW - ago,
            values,
        }
    }

    #[test]
    fn a_program_that_keeps_crashing_is_told_with_its_code() {
        let mut reading = healthy();
        reading.now = NOW;
        reading.app_log = Some(Ok(Log {
            events: vec![
                record(Area::Crash, "game.exe", DAY),
                record(Area::Crash, "Game.exe", 2 * DAY),
                record(Area::Crash, "game.exe", 3 * DAY),
                record(Area::Crash, "editor.exe", DAY),
                record(Area::Hang, "..\\evil", DAY),
            ],
            ..Log::default()
        }));
        let found = crate::doctor::check(&reading);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].title, "game keeps crashing");
        assert_eq!(found.findings[0].severity, Severity::Problem);
        assert!(found.findings[0].summary.contains("0xc0000005"));
        assert!(
            found
                .figures
                .iter()
                .any(|figure| figure.value == "4 crashes and 1 freeze")
        );
    }
}
