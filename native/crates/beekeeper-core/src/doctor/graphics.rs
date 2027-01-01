//! The graphics driver: how old the driver of each graphics adapter is. Microsoft's own drivers carry old dates on
//! purpose and are not judged.

use chrono::{DateTime, NaiveDate};

use super::{Check, Reading, Rule, Severity};
use crate::text::as_shown;

/// Older than this (in days) is worth a note.
const OLD_DAYS: i64 = 730;
const NAME_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    /// Who made its driver.
    pub provider: String,
    pub date: Option<NaiveDate>,
}

/// A driver's `DriverDate`, such as "6-21-2006".
pub fn driver_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%m-%d-%Y").ok()
}

pub(super) fn rules(check: &mut Check, reading: &Reading) {
    let Some(read) = &reading.graphics else {
        return;
    };
    let adapters = match read {
        Ok(adapters) => adapters,
        Err(gap) => return check.missed("the graphics driver", *gap),
    };
    let today = DateTime::from_timestamp_millis(reading.now)
        .unwrap_or_default()
        .date_naive();
    for adapter in adapters {
        let Some(date) = adapter.date else {
            continue;
        };
        if adapter.provider.to_lowercase().contains("microsoft") {
            continue;
        }
        let name: String = as_shown(&adapter.name)
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_CHARS)
            .collect();
        check.figure(
            &format!("Driver of {name}"),
            date.format("%-d %b %Y").to_string(),
        );
        if (today - date).num_days() >= OLD_DAYS {
            check.find(
                Rule::GraphicsOld,
                Severity::Info,
                format!("The graphics driver of {name} is old"),
                format!(
                    "It is from {}. A newer one from the maker of the graphics card or of the PC can fix crashes and screen problems.",
                    date.format("%B %Y")
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::tests::healthy;

    #[test]
    fn an_old_driver_is_noted_and_one_of_microsoft_is_not() {
        let mut reading = healthy();
        reading.now = 1_800_000_000_000;
        let adapter = |name: &str, provider: &str, date: &str| Adapter {
            name: name.into(),
            provider: provider.into(),
            date: driver_date(date),
        };
        reading.graphics = Some(Ok(vec![
            adapter("NVIDIA GeForce RTX 3060", "NVIDIA", "3-14-2022"),
            adapter(
                "Intel(R) UHD Graphics 630",
                "Intel Corporation",
                "10-1-2026",
            ),
            adapter("Microsoft Basic Display Adapter", "Microsoft", "6-21-2006"),
        ]));
        let found = crate::doctor::check(&reading);
        let titles: Vec<&str> = found
            .findings
            .iter()
            .map(|finding| finding.title.as_str())
            .collect();
        assert_eq!(
            titles,
            ["The graphics driver of NVIDIA GeForce RTX 3060 is old"]
        );
        assert!(found.findings[0].summary.contains("March 2022"));
    }
}
