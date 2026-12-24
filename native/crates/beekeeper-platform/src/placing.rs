//! The steps that arrange one window, the gate asked right before each change: a restore waits for the window's program,
//! and a stop or read-only mode may come meanwhile.

use std::time::{Duration, Instant};

use beekeeper_core::actions::SystemError;
use beekeeper_core::arrange::Target;
use beekeeper_core::scroll::engine::Area;

use crate::process::check_change;

/// How far a window may be from where it was put and still be there, in pixels.
const TOLERANCE: i32 = 4;
/// How long an arrangement can be put back, and how many are kept.
const KEPT: Duration = Duration::from_secs(30 * 60);
const MOST_KEPT: usize = 10;

/// Where windows were before they were arranged: in memory only, for half an hour, until forgotten.
pub(crate) struct Arrangements<T> {
    kept: Vec<(Instant, Vec<T>)>,
    /// How often they were forgotten: a run that began before then keeps nothing.
    forgotten: u64,
}

impl<T> Arrangements<T> {
    pub(crate) const fn new() -> Self {
        Self {
            kept: Vec::new(),
            forgotten: 0,
        }
    }

    /// Taken as a run begins, and given to `keep` when it ends.
    pub(crate) fn begin(&self) -> u64 {
        self.forgotten
    }

    pub(crate) fn keep(&mut self, began: u64, was: Vec<T>) {
        if began != self.forgotten || was.is_empty() {
            return;
        }
        self.kept.retain(|(at, _)| at.elapsed() < KEPT);
        self.kept.push((Instant::now(), was));
        let extra = self.kept.len().saturating_sub(MOST_KEPT);
        self.kept.drain(..extra);
    }

    /// The last arrangement, while it can still be put back.
    pub(crate) fn take(&mut self) -> Option<Vec<T>> {
        let (at, was) = self.kept.pop()?;
        (at.elapsed() < KEPT).then_some(was)
    }

    pub(crate) fn forget(&mut self) {
        self.kept.clear();
        self.forgotten += 1;
    }
}

/// Where a window is: how it is shown, and its rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spot {
    pub minimized: bool,
    pub maximized: bool,
    pub rect: Area,
}

pub(crate) fn near(a: Area, b: Area) -> bool {
    [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
        .iter()
        .all(|off| off.abs() <= TOLERANCE)
}

/// Whether a window is still as it was left: one that was moved since stays where it is.
pub(crate) fn untouched(left: Spot, now: Option<Spot>) -> bool {
    now.is_some_and(|now| {
        now.minimized == left.minimized
            && now.maximized == left.maximized
            && (left.minimized || near(left.rect, now.rect))
    })
}

/// One window, as Windows changes it: each says whether it took.
pub(crate) trait Placing {
    /// Minimized or maximized.
    fn covered(&self) -> bool;
    fn restore(&self) -> bool;
    fn maximize(&self) -> bool;
    fn minimize(&self) -> bool;
    /// Where the window's own rectangle goes for what is seen to be at `to`: looked up, nothing changed.
    fn aim(&self, to: Area) -> Option<Area>;
    /// Moves it there: whether it ended there.
    fn place(&self, at: Area) -> bool;
    /// Puts the window back as it was before the first change.
    fn revert(&self);
}

pub(crate) fn apply(window: &impl Placing, target: Target) -> Result<bool, SystemError> {
    check_change()?;
    Ok(match target {
        Target::Maximize => window.maximize(),
        Target::Minimize => window.minimize(),
        Target::Restore => window.restore(),
        Target::Place(to) => {
            let restored = window.covered();
            if restored {
                window.restore();
            }
            let at = window.aim(to);
            // The restore and the lookups waited on Windows: a stop or read-only mode that came meanwhile moves nothing,
            // and leaves nothing half done: what was restored goes back.
            if let Err(shut) = check_change() {
                if restored {
                    window.revert();
                }
                return Err(shut);
            }
            at.is_some_and(|at| window.place(at))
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

    /// A window whose restore, or whose geometry lookup, is when the stop comes.
    struct Slow {
        done: RefCell<Vec<&'static str>>,
        stopped: Arc<AtomicBool>,
        maximized: bool,
    }

    impl Slow {
        fn note(&self, what: &'static str) -> bool {
            self.done.borrow_mut().push(what);
            true
        }
        fn stop(&self) {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    impl Placing for Slow {
        fn covered(&self) -> bool {
            self.maximized
        }
        fn restore(&self) -> bool {
            // The stop comes while the window's program takes its time.
            self.stop();
            self.note("restore")
        }
        fn maximize(&self) -> bool {
            self.note("maximize")
        }
        fn minimize(&self) -> bool {
            self.note("minimize")
        }
        fn aim(&self, to: Area) -> Option<Area> {
            self.stop();
            Some(to)
        }
        fn place(&self, _: Area) -> bool {
            self.note("place")
        }
        fn revert(&self) {
            self.note("revert");
        }
    }

    #[test]
    fn a_stop_while_windows_is_waited_on_keeps_a_window_from_being_placed() {
        for (maximized, done) in [(true, &["restore", "revert"][..]), (false, &[])] {
            let stopped = Arc::new(AtomicBool::new(false));
            let window = Slow {
                done: RefCell::default(),
                stopped: Arc::clone(&stopped),
                maximized,
            };
            let seen = Arc::clone(&stopped);
            let placed = stopping(
                move || seen.load(Ordering::SeqCst),
                || apply(&window, Target::Place(Area::default())),
            );
            assert!(placed.is_err());
            assert_eq!(*window.done.borrow(), done);
        }
    }

    #[test]
    fn a_window_moved_since_it_was_arranged_is_left_where_it_is() {
        let left = Spot {
            minimized: false,
            maximized: false,
            rect: Area {
                x: 0,
                y: 0,
                width: 960,
                height: 1040,
            },
        };
        let shifted = |x, maximized| Spot {
            maximized,
            rect: Area { x, ..left.rect },
            ..left
        };
        assert!(untouched(left, Some(shifted(3, false))));
        assert!(!untouched(left, Some(shifted(40, false))));
        assert!(!untouched(left, Some(shifted(0, true))));
        assert!(!untouched(left, None));
    }

    #[test]
    fn forgotten_arrangements_are_not_put_back_and_a_run_that_began_before_keeps_none() {
        let mut arranged = Arrangements::new();
        let began = arranged.begin();
        arranged.keep(began, vec![1]);
        arranged.forget();
        assert_eq!(arranged.take(), None);
        // A run that was under way when they were forgotten ends afterwards.
        arranged.keep(began, vec![2]);
        assert_eq!(arranged.take(), None);
        arranged.keep(arranged.begin(), vec![3]);
        assert_eq!(arranged.take(), Some(vec![3]));
    }
}
