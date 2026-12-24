//! The changes of the sound that a request makes, one setter at a time: a stop or read-only mode between two of them
//! keeps the second from being made.

use beekeeper_core::actions::{SystemError, Volume};

use crate::process::check_change;
use crate::step;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Change {
    None,
    Set(u8),
    /// Raising the level also unmutes, as the volume keys do.
    Adjust(i16),
    Mute(bool),
}

/// An output device's volume.
pub(crate) trait Device {
    fn volume(&self) -> Result<Volume, SystemError>;
    fn set_level(&self, percent: u8) -> Result<(), SystemError>;
    fn set_muted(&self, muted: bool) -> Result<(), SystemError>;
}

/// Makes the change, if any, and says how the device is then.
pub(crate) fn change(device: &impl Device, change: Change) -> Result<Volume, SystemError> {
    let now = device.volume()?;
    let (level, muted) = match change {
        Change::None => return Ok(now),
        Change::Set(percent) => {
            let unmute = now.muted && percent > 0;
            (Some(percent.min(100)), unmute.then_some(false))
        }
        Change::Adjust(delta) => {
            let (level, unmute) = step(now, delta);
            (Some(level), unmute.then_some(false))
        }
        Change::Mute(muted) => (None, Some(muted)),
    };
    if let Some(level) = level {
        check_change()?;
        device.set_level(level)?;
    }
    if let Some(muted) = muted {
        check_change()?;
        device.set_muted(muted)?;
    }
    device.volume()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::process::{holding, stopping};

    /// A muted device whose level setter switches `pressed` on.
    struct Muted {
        pressed: Arc<AtomicBool>,
        set: RefCell<Vec<String>>,
    }

    impl Device for Muted {
        fn volume(&self) -> Result<Volume, SystemError> {
            Ok(Volume {
                percent: 20,
                muted: true,
            })
        }
        fn set_level(&self, percent: u8) -> Result<(), SystemError> {
            self.pressed.store(true, Ordering::SeqCst);
            self.set.borrow_mut().push(format!("level {percent}"));
            Ok(())
        }
        fn set_muted(&self, muted: bool) -> Result<(), SystemError> {
            self.set.borrow_mut().push(format!("muted {muted}"));
            Ok(())
        }
    }

    #[test]
    fn a_stop_or_read_only_mode_between_two_setters_keeps_the_second() {
        for read_only in [false, true] {
            let pressed = Arc::new(AtomicBool::new(false));
            let device = Muted {
                pressed: Arc::clone(&pressed),
                set: RefCell::default(),
            };
            let seen = move || pressed.load(Ordering::SeqCst);
            let act = || change(&device, Change::Set(50));
            let result = if read_only {
                holding(seen, act)
            } else {
                stopping(seen, act)
            };
            assert!(result.is_err(), "read-only {read_only}");
            assert_eq!(*device.set.borrow(), ["level 50"]);
        }
    }
}
