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
    /// When each was made, and the group whose later moves join it.
    kept: Vec<(Instant, Option<u64>, Vec<T>)>,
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

    /// Taken as a run begins, and given to `keep_in` when it ends.
    pub(crate) fn begin(&self) -> u64 {
        self.forgotten
    }

    #[cfg(test)]
    pub(crate) fn keep(&mut self, began: u64, was: Vec<T>) {
        self.keep_in(began, was, None);
    }

    /// Keeps a run: with the last one when both are of the same group, else as one of its own.
    pub(crate) fn keep_in(&mut self, began: u64, mut was: Vec<T>, group: Option<u64>) {
        if began != self.forgotten || was.is_empty() {
            return;
        }
        self.kept.retain(|(at, ..)| at.elapsed() < KEPT);
        if group.is_some()
            && let Some((at, last, kept)) = self.kept.last_mut()
            && *last == group
        {
            *at = Instant::now();
            kept.append(&mut was);
            return;
        }
        self.kept.push((Instant::now(), group, was));
        let extra = self.kept.len().saturating_sub(MOST_KEPT);
        self.kept.drain(..extra);
    }

    /// The last arrangement, while it can still be put back, with when it was made and what `begin` said then.
    pub(crate) fn take(&mut self) -> Option<Taken<T>> {
        let (at, group, was) = self.kept.pop()?;
        (at.elapsed() < KEPT).then_some(Taken {
            at,
            group,
            began: self.forgotten,
            was,
        })
    }

    /// Keeps again what of an arrangement was not tried, as old as it was, unless all was forgotten since.
    pub(crate) fn put_back(&mut self, taken: Taken<T>) {
        if taken.began == self.forgotten && !taken.was.is_empty() {
            self.kept.push((taken.at, taken.group, taken.was));
        }
    }

    pub(crate) fn forget(&mut self) {
        self.kept.clear();
        self.forgotten += 1;
    }
}

/// An arrangement taken to be put back.
pub(crate) struct Taken<T> {
    pub at: Instant,
    pub group: Option<u64>,
    pub began: u64,
    pub was: Vec<T>,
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
    /// Where the window's own rectangle goes for what is seen to be at `to`, as its borders are now: looked up,
    /// nothing changed.
    fn aim(&self, to: Area) -> Option<Area>;
    /// What is seen of it, where it is now.
    fn seen(&self) -> Option<Area>;
    /// Moves it there: whether it ended there.
    fn place(&self, at: Area) -> bool;
    /// Puts the window back as it was before the first change.
    fn revert(&self);
}

/// The gate, with what was restored put back when it is shut.
fn check_restored(window: &impl Placing, restored: bool) -> Result<(), SystemError> {
    check_change().inspect_err(|_| {
        if restored {
            window.revert();
        }
    })
}

/// Out of maximized and minimized both: a window maximized before it was minimized comes back maximized first.
fn uncover(window: &impl Placing) -> Result<(), SystemError> {
    window.restore();
    if window.covered() {
        check_restored(window, true)?;
        window.restore();
    }
    Ok(())
}

pub(crate) fn apply(window: &impl Placing, target: Target) -> Result<bool, SystemError> {
    check_change()?;
    Ok(match target {
        Target::Maximize => window.maximize(),
        Target::Minimize => window.minimize(),
        Target::Restore => {
            uncover(window)?;
            !window.covered()
        }
        Target::Place(to) => {
            let restored = window.covered();
            if restored {
                uncover(window)?;
            }
            let at = window.aim(to);
            // The restore and the lookups waited on Windows: a stop or read-only mode that came meanwhile moves nothing,
            // and leaves nothing half done: what was restored goes back.
            check_restored(window, restored)?;
            let there = || window.seen().is_some_and(|seen| near(seen, to));
            let mut landed = at.is_some_and(|at| {
                window.place(at);
                there()
            });
            if !landed && at.is_some() {
                // A screen of another scale changes the borders as the window reaches it: measured there, placed again.
                let again = window.aim(to);
                check_restored(window, restored)?;
                landed = again.is_some_and(|again| {
                    window.place(again);
                    there()
                });
            }
            // What was maximized or minimized and did not go where it was sent is as it was again.
            if restored && !landed {
                window.revert();
            }
            landed
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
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
        fn seen(&self) -> Option<Area> {
            Some(Area::default())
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

    /// A window that takes `covers` restores to be normal, and is seen where it was sent from the attempt `lands` on.
    #[derive(Default)]
    struct Shape {
        done: RefCell<Vec<&'static str>>,
        covers: Cell<u32>,
        lands: usize,
        placed: Cell<usize>,
    }

    const SENT: Area = Area {
        x: 960,
        y: 0,
        width: 960,
        height: 1040,
    };

    impl Shape {
        fn note(&self, what: &'static str) -> bool {
            self.done.borrow_mut().push(what);
            true
        }
    }

    impl Placing for Shape {
        fn covered(&self) -> bool {
            self.covers.get() > 0
        }
        fn restore(&self) -> bool {
            self.covers.set(self.covers.get().saturating_sub(1));
            self.note("restore")
        }
        fn maximize(&self) -> bool {
            self.note("maximize")
        }
        fn minimize(&self) -> bool {
            self.note("minimize")
        }
        fn aim(&self, to: Area) -> Option<Area> {
            Some(to)
        }
        fn seen(&self) -> Option<Area> {
            let landed = self.placed.get() >= self.lands;
            Some(if landed { SENT } else { Area::default() })
        }
        fn place(&self, _: Area) -> bool {
            self.placed.set(self.placed.get() + 1);
            self.note("place")
        }
        fn revert(&self) {
            self.note("revert");
        }
    }

    fn shape(covers: u32, lands: usize) -> Shape {
        Shape {
            covers: Cell::new(covers),
            lands,
            ..Shape::default()
        }
    }

    #[test]
    fn a_restore_ends_normal_and_a_window_that_misses_is_measured_and_placed_again() {
        // Maximized, then minimized.
        let window = shape(2, 1);
        assert_eq!(apply(&window, Target::Restore), Ok(true));
        assert_eq!(*window.done.borrow(), ["restore", "restore"]);
        // A screen of another scale: the second placing lands.
        let window = shape(0, 2);
        assert_eq!(apply(&window, Target::Place(SENT)), Ok(true));
        assert_eq!(*window.done.borrow(), ["place", "place"]);
        // It keeps a size of its own: what was restored for it goes back.
        let window = shape(1, 9);
        assert_eq!(apply(&window, Target::Place(SENT)), Ok(false));
        assert_eq!(
            *window.done.borrow(),
            ["restore", "place", "place", "revert"]
        );
    }

    #[test]
    fn what_of_an_arrangement_was_not_put_back_stays_to_be_put_back() {
        let mut arranged = Arrangements::new();
        arranged.keep(arranged.begin(), vec![1, 2]);
        let mut taken = arranged.take().unwrap();
        taken.was.remove(0);
        arranged.put_back(taken);
        assert_eq!(arranged.take().map(|taken| taken.was), Some(vec![2]));
        // Not once all was forgotten meanwhile.
        arranged.keep(arranged.begin(), vec![3]);
        let taken = arranged.take().unwrap();
        arranged.forget();
        arranged.put_back(taken);
        assert!(arranged.take().is_none());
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
        assert!(arranged.take().is_none());
        // A run that was under way when they were forgotten ends afterwards.
        arranged.keep(began, vec![2]);
        assert!(arranged.take().is_none());
        arranged.keep(arranged.begin(), vec![3]);
        assert_eq!(arranged.take().map(|taken| taken.was), Some(vec![3]));
    }
}
