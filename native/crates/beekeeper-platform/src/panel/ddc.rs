// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The brightness of the monitor that a window is on, over DDC/CI (`brightness.rs`), which external monitors take; a
//! laptop's own panel mostly does not, and `windows_brightness` sets that one. The monitor is opened for each request
//! and closed after it, so that sleep, an unplugged cable or another screen leave nothing stale behind.

#[cfg(windows)]
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use beekeeper_core::actions::{ErrorKind, SystemError};
#[cfg(windows)]
use windows_sys::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
    },
    Foundation::{HANDLE, HWND},
    Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
};

#[cfg(windows)]
use crate::process::bounded;

/// The longest that a monitor may take for one request.
#[cfg(windows)]
const TIMEOUT: Duration = Duration::from_secs(5);
/// Monitors take writes no faster than this (`brightness.rs` paces them so).
#[cfg(windows)]
const PACE: Duration = Duration::from_millis(45);
/// Set while a thread of `bounded` talks to a monitor.
#[cfg(windows)]
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The monitor that `window` is on, which tells when it moved to another; 0 without a window.
#[cfg(windows)]
pub fn screen(window: isize) -> isize {
    if window == 0 {
        return 0;
    }
    // SAFETY: any value may be asked about; one that is no window gives a monitor or none.
    unsafe { MonitorFromWindow(window as HWND, MONITOR_DEFAULTTONEAREST) as isize }
}

/// The brightness of the monitor that `window` is on, in percent of its own range; None where it takes no DDC/CI.
#[cfg(windows)]
pub fn get(window: isize) -> Result<Option<u8>, SystemError> {
    bounded(&RUNNING, Instant::now() + TIMEOUT, move |_| {
        Ok(Monitors::of(window).and_then(|monitors| Some(monitors.read()?.percent)))
    })
}

/// Sets it, and says what it is then (a monitor's range may have fewer steps than 100). The level is read first, which
/// tells the range: nothing is written to a monitor that does not tell it.
#[cfg(windows)]
pub fn set(window: isize, percent: u8) -> Result<u8, SystemError> {
    bounded(&RUNNING, Instant::now() + TIMEOUT, move |gate| {
        let unsupported =
            || crate::unsupported("This monitor does not take its brightness over DDC/CI.");
        let monitors = Monitors::of(window).ok_or_else(unsupported)?;
        let level = monitors.read().ok_or_else(unsupported)?;
        let raw = raw_of(percent, level.min, level.max);
        // Reading it took a while: nothing is set for a request that was stopped meanwhile.
        gate.check()?;
        // SAFETY: a monitor that `monitors` keeps open.
        if unsafe { SetMonitorBrightness(level.monitor, raw) } == 0 {
            return Err(SystemError::new(
                ErrorKind::Failed,
                "The monitor did not take the brightness.",
            ));
        }
        std::thread::sleep(PACE);
        Ok(percent_of(raw, level.min, level.max).unwrap_or(percent))
    })
}

/// A monitor that tells its brightness: its own range, and the level in percent of it.
#[cfg(windows)]
struct Level {
    monitor: HANDLE,
    min: u32,
    max: u32,
    percent: u8,
}

/// The physical monitors of a screen (two or more where it is duplicated), destroyed when dropped.
#[cfg(windows)]
struct Monitors(Vec<PHYSICAL_MONITOR>);

#[cfg(windows)]
impl Monitors {
    /// Those of the screen that `window` is on.
    fn of(window: isize) -> Option<Monitors> {
        let screen = screen(window) as HMONITOR;
        if screen.is_null() {
            return None;
        }
        let mut count = 0;
        // SAFETY: a place for the count.
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) } == 0 || count == 0
        {
            return None;
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        // SAFETY: room for `count` monitors.
        if unsafe { GetPhysicalMonitorsFromHMONITOR(screen, count, monitors.as_mut_ptr()) } == 0 {
            return None;
        }
        Some(Monitors(monitors))
    }

    /// The first of them that tells its brightness.
    fn read(&self) -> Option<Level> {
        self.0.iter().find_map(|physical| {
            // Copied out of the packed structure.
            let monitor = physical.hPhysicalMonitor;
            let (mut min, mut now, mut max) = (0, 0, 0);
            // SAFETY: a monitor that is open, and places for its three levels.
            if unsafe { GetMonitorBrightness(monitor, &mut min, &mut now, &mut max) } == 0 {
                return None;
            }
            percent_of(now, min, max).map(|percent| Level {
                monitor,
                min,
                max,
                percent,
            })
        })
    }
}

#[cfg(windows)]
impl Drop for Monitors {
    fn drop(&mut self) {
        // SAFETY: the monitors that Windows opened, as many as it counted, destroyed once.
        unsafe { DestroyPhysicalMonitors(self.0.len() as u32, self.0.as_ptr()) };
    }
}

/// A level of a monitor's own range `min..=max` in percent; None for a range with no levels.
#[cfg(any(windows, test))]
fn percent_of(raw: u32, min: u32, max: u32) -> Option<u8> {
    let range = u64::from(max.checked_sub(min).filter(|&range| range > 0)?);
    let above = u64::from(raw.clamp(min, max) - min);
    Some(((above * 100 + range / 2) / range) as u8)
}

/// The level of the range `min..=max` nearest to `percent`.
#[cfg(any(windows, test))]
fn raw_of(percent: u8, min: u32, max: u32) -> u32 {
    let range = u64::from(max.saturating_sub(min));
    min + ((range * u64::from(percent.min(100)) + 50) / 100) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_and_a_monitors_own_levels_scale_into_each_other() {
        // A monitor of 0..50, as the original's, and one whose range does not start at 0.
        assert_eq!((raw_of(90, 0, 50), percent_of(45, 0, 50)), (45, Some(90)));
        let ends = [0, 50, 100].map(|percent| raw_of(percent, 20, 220));
        assert_eq!((ends, percent_of(120, 20, 220)), ([20, 120, 220], Some(50)));
        // Rounded to the nearest level, and never past the range.
        assert_eq!((raw_of(33, 0, 3), percent_of(1, 0, 3)), (1, Some(33)));
        assert_eq!(
            (raw_of(200, 0, 50), percent_of(900, 20, 220)),
            (50, Some(100))
        );
        assert_eq!(percent_of(5, 20, 220), Some(0));
        // A range with no levels is no brightness control.
        assert_eq!((percent_of(5, 7, 7), percent_of(5, 9, 7)), (None, None));
        assert!((0..=100).all(|percent| {
            let raw = raw_of(percent, 0, 100);
            raw == u32::from(percent) && percent_of(raw, 0, 100) == Some(percent)
        }));
    }
}
