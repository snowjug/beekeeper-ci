//! The steps that arrange one window, the gate asked right before each change: a restore waits for the window's program,
//! and a stop or read-only mode may come meanwhile.

use beekeeper_core::actions::SystemError;
use beekeeper_core::arrange::Target;
use beekeeper_core::scroll::engine::Area;

use crate::process::check_change;

/// One window, as Windows changes it: each says whether it took.
pub(crate) trait Placing {
    /// Minimized or maximized.
    fn covered(&self) -> bool;
    fn restore(&self) -> bool;
    fn maximize(&self) -> bool;
    fn minimize(&self) -> bool;
    fn place(&self, to: Area) -> bool;
}

pub(crate) fn apply(window: &impl Placing, target: Target) -> Result<bool, SystemError> {
    check_change()?;
    Ok(match target {
        Target::Maximize => window.maximize(),
        Target::Minimize => window.minimize(),
        Target::Restore => window.restore(),
        Target::Place(to) => {
            if window.covered() {
                window.restore();
                check_change()?;
            }
            window.place(to)
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::process::stopping;

    struct Maximized {
        done: RefCell<Vec<&'static str>>,
        stopped: Arc<AtomicBool>,
    }

    impl Maximized {
        fn note(&self, what: &'static str) -> bool {
            self.done.borrow_mut().push(what);
            true
        }
    }

    impl Placing for Maximized {
        fn covered(&self) -> bool {
            true
        }
        fn restore(&self) -> bool {
            // The stop comes while the window's program takes its time.
            self.stopped.store(true, Ordering::SeqCst);
            self.note("restore")
        }
        fn maximize(&self) -> bool {
            self.note("maximize")
        }
        fn minimize(&self) -> bool {
            self.note("minimize")
        }
        fn place(&self, _: Area) -> bool {
            self.note("place")
        }
    }

    #[test]
    fn a_stop_while_a_window_is_restored_keeps_it_from_being_placed() {
        let stopped = Arc::new(AtomicBool::new(false));
        let window = Maximized {
            done: RefCell::default(),
            stopped: Arc::clone(&stopped),
        };
        let seen = Arc::clone(&stopped);
        let done = stopping(
            move || seen.load(Ordering::SeqCst),
            || apply(&window, Target::Place(Area::default())),
        );
        assert!(done.is_err());
        assert_eq!(*window.done.borrow(), ["restore"]);
    }
}
