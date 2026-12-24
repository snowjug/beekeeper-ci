//! Running a program with a time limit, without a console window on Windows; and the gate that every change of the PC
//! passes right before it is made.

use std::cell::RefCell;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, SystemError};

type Predicate = Arc<dyn Fn() -> bool + Send + Sync>;

thread_local! {
    /// Whether the request that this thread answers was stopped: a program that it waits for is ended then.
    static STOPPED: RefCell<Option<Predicate>> = const { RefCell::new(None) };
    /// Whether read-only mode is on now: it may be switched on while a request waits, and no change is made then.
    static READ_ONLY: RefCell<Option<Predicate>> = const { RefCell::new(None) };
}

/// Runs `act`, ending a program that it waits for as soon as `stopped` says so.
pub fn stopping<T>(
    stopped: impl Fn() -> bool + Send + Sync + 'static,
    act: impl FnOnce() -> T,
) -> T {
    let before = STOPPED.replace(Some(Arc::new(stopped)));
    let result = act();
    STOPPED.set(before);
    result
}

/// Runs `act`, making no change of the PC once `read_only` says that read-only mode is on.
pub fn holding<T>(
    read_only: impl Fn() -> bool + Send + Sync + 'static,
    act: impl FnOnce() -> T,
) -> T {
    let before = READ_ONLY.replace(Some(Arc::new(read_only)));
    let result = act();
    READ_ONLY.set(before);
    result
}

/// Runs `act`, which writes for a request: nothing once `stopped` says so, nor once `read_only` says that read-only mode
/// is on. The clipboard's own thread asks both again right before it writes.
pub fn guarded<T>(
    stopped: impl Fn() -> bool + Send + Sync + 'static,
    read_only: impl Fn() -> bool + Send + Sync + 'static,
    act: impl FnOnce() -> T,
) -> T {
    stopping(stopped, || holding(read_only, act))
}

/// What a change asks right before it is made: nothing once the request was stopped, read-only mode was switched on or
/// its waiter gave up. It can go with work to another thread.
#[derive(Clone)]
pub(crate) struct Gate {
    stopped: Option<Predicate>,
    read_only: Option<Predicate>,
    given_up: Arc<AtomicBool>,
}

impl Gate {
    pub(crate) fn current() -> Self {
        Self {
            stopped: STOPPED.with_borrow(Clone::clone),
            read_only: READ_ONLY.with_borrow(Clone::clone),
            given_up: Arc::default(),
        }
    }

    /// Whether the request was stopped, on whatever thread this is asked.
    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped.as_ref().is_some_and(|is| is())
    }

    pub(crate) fn check(&self) -> Result<(), SystemError> {
        let yes = |predicate: &Option<Predicate>| predicate.as_ref().is_some_and(|is| is());
        if yes(&self.stopped) {
            return Err(stopped_error());
        }
        if self.given_up.load(Ordering::SeqCst) {
            return Err(timed_out());
        }
        if yes(&self.read_only) {
            return Err(SystemError::new(
                ErrorKind::ReadOnly,
                "Read-only mode is on.",
            ));
        }
        Ok(())
    }
}

fn stopped_error() -> SystemError {
    SystemError::new(ErrorKind::Failed, "Stopped.")
}

fn timed_out() -> SystemError {
    SystemError::new(ErrorKind::Timeout, "Windows did not answer in time.")
}

/// Asked right before each change of the PC, after whatever had to be looked for first, which may take a while.
pub(crate) fn check_change() -> Result<(), SystemError> {
    Gate::current().check()
}

/// `check_change`, for what says only whether it was done.
pub(crate) fn may_change() -> bool {
    check_change().is_ok()
}

/// Makes a change that had to be looked for first (finding what to change, or telling which program it is, takes a
/// while), only if it may still be made once it was found.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn after_looking<T, R>(
    look: impl FnOnce() -> Result<T, SystemError>,
    change: impl FnOnce(T) -> Result<R, SystemError>,
) -> Result<R, SystemError> {
    let found = look()?;
    check_change()?;
    change(found)
}

/// `check_change` for a change that had to be ready by `deadline`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn check_change_by(deadline: Instant) -> Result<(), SystemError> {
    check_change()?;
    if Instant::now() >= deadline {
        return Err(timed_out());
    }
    Ok(())
}

/// Waits on this thread until `done` says that Windows answered: an error once the request was stopped, or at
/// `deadline`, also for an answer that comes after it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn wait_for(
    deadline: Instant,
    mut done: impl FnMut() -> bool,
) -> Result<(), SystemError> {
    loop {
        if stopped() {
            return Err(stopped_error());
        }
        if Instant::now() >= deadline {
            return Err(timed_out());
        }
        if done() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(2));
    }
}

/// Runs `work`, whose calls may never return, on a thread of its own and waits for it until `deadline` or a stop. Work
/// left behind asks its gate before each change and makes none then. One at a time (`running`): a provider that never
/// answers holds one thread, not one for each request.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn bounded<T: Send + 'static>(
    running: &'static AtomicBool,
    deadline: Instant,
    work: impl FnOnce(&Gate) -> Result<T, SystemError> + Send + 'static,
) -> Result<T, SystemError> {
    wait_for(deadline, || !running.swap(true, Ordering::SeqCst))?;
    let gate = Gate::current();
    let inside = gate.clone();
    let (reply, answer) = mpsc::channel();
    thread::spawn(move || {
        let done = work(&inside);
        running.store(false, Ordering::SeqCst);
        let _ = reply.send(done);
    });
    let mut answered = None;
    let waited = wait_for(deadline, || match answer.try_recv() {
        Ok(done) => {
            answered = Some(done);
            true
        }
        Err(TryRecvError::Disconnected) => true,
        Err(TryRecvError::Empty) => false,
    });
    if let Err(error) = waited {
        gate.given_up.store(true, Ordering::SeqCst);
        return Err(error);
    }
    answered.unwrap_or_else(|| Err(SystemError::new(ErrorKind::Failed, "Windows stopped.")))
}

/// Runs `act` to its end: what it reads is kept for later requests too.
pub(crate) fn unstoppable<T>(act: impl FnOnce() -> T) -> T {
    let before = STOPPED.take();
    let result = act();
    STOPPED.set(before);
    result
}

/// Whether the request that this thread answers was stopped: nothing is started for it then.
pub(crate) fn stopped() -> bool {
    STOPPED.with_borrow(|stopped| stopped.as_ref().is_some_and(|stopped| stopped()))
}

/// Empties a bin with `empty` (whether it could), unless `count` says that it holds nothing. Counting a full one takes a
/// while: nothing is emptied once the request was stopped or `go_on` says no (read-only mode switched on meanwhile).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn empty_counted(
    count: impl FnOnce() -> Option<i64>,
    go_on: &dyn Fn() -> bool,
    empty: impl FnOnce() -> bool,
) -> Result<(), SystemError> {
    let failed = |message: &str| SystemError::new(ErrorKind::Failed, message);
    if stopped() {
        return Err(failed("Stopped."));
    }
    // Emptying an empty bin fails.
    if count() == Some(0) {
        return Ok(());
    }
    if stopped() || !go_on() {
        return Err(failed("Stopped."));
    }
    if empty() {
        Ok(())
    } else {
        Err(failed("Windows could not empty it."))
    }
}

pub(crate) struct Ran {
    pub success: bool,
    /// Windows reads no program's output: it calls the system itself.
    #[cfg_attr(windows, allow(dead_code))]
    pub stdout: String,
}

fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.stdin(Stdio::null());
    command
}

/// What the program printed; it is ended when it takes longer than `timeout`. None is started for a stopped request.
pub(crate) fn run(program: &str, args: &[&str], timeout: Duration) -> Result<Ran, SystemError> {
    let failed = |message: String| SystemError::new(ErrorKind::Failed, message);
    if stopped() {
        return Err(failed("Stopped.".to_string()));
    }
    let mut child = command(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => SystemError::new(
                ErrorKind::Unsupported,
                format!("{program} is not installed."),
            ),
            _ => failed(format!("{program} could not be started.")),
        })?;
    let mut pipe = child.stdout.take().expect("stdout is piped");
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(Ran {
                    success: status.success(),
                    stdout: reader.join().unwrap_or_default(),
                });
            }
            Ok(None) if stopped() => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("Stopped.".to_string()));
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SystemError::new(
                    ErrorKind::Timeout,
                    format!("{program} did not answer in time."),
                ));
            }
            Err(_) => return Err(failed(format!("{program} could not be waited for."))),
        }
    }
}

/// Starts a program and does not wait for it: false when it could not start, the request was stopped or read-only mode
/// was switched on.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn spawn(program: &str, args: &[&str]) -> bool {
    may_change()
        && command(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
}

/// Starts a program and does not wait for it, and takes its exit status when it ends: false when it could not start,
/// the request was stopped or read-only mode was switched on.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
pub(crate) fn spawn_reaped(program: &str, args: &[&str]) -> bool {
    if !may_change() {
        return false;
    }
    let Ok(mut child) = command(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    thread::spawn(move || child.wait());
    true
}

/// Starts a program that may stay (a browser): false when it could not start or ended with a failure at once, and
/// none for a stopped request or in read-only mode.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn start(program: &str, args: &[&str]) -> bool {
    if !may_change() {
        return false;
    }
    let Ok(mut child) = command(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => return false,
        }
    }
    true
}

#[cfg(test)]
mod gate_tests {
    use super::*;

    /// A switch that a predicate reads.
    fn switch() -> (Arc<AtomicBool>, impl Fn() -> bool + Send + Sync + 'static) {
        let on = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&on);
        (on, move || seen.load(Ordering::SeqCst))
    }

    #[test]
    fn nothing_is_changed_after_a_stop_or_read_only_or_a_timeout_while_it_was_looked_for() {
        let soon = || Instant::now() + Duration::from_secs(5);
        // Esc while Windows looks, and while its answer comes.
        for answered in [false, true] {
            let (esc, pressed) = switch();
            let changed = stopping(pressed, || {
                wait_for(soon(), || {
                    esc.store(true, Ordering::SeqCst);
                    answered
                })
                .and_then(|()| check_change())
            });
            assert!(changed.is_err_and(|error| error.message == "Stopped."));
        }
        // No answer in time, or one that comes after it: nothing is done with it.
        for answered in [false, true] {
            let late = wait_for(Instant::now(), || answered);
            assert!(late.is_err_and(|error| error.kind == ErrorKind::Timeout));
        }
        assert!(check_change_by(Instant::now()).is_err_and(|e| e.kind == ErrorKind::Timeout));
        assert!(check_change_by(soon()).is_ok());
        // Read-only mode switched on while the program was looked for: it is not started.
        let (read_only, on) = switch();
        let started = holding(on, || {
            let find = || {
                read_only.store(true, Ordering::SeqCst);
                "true"
            };
            let program = find();
            let refused = check_change().map_err(|error| error.kind);
            let any = spawn(program, &[]) || spawn_reaped(program, &[]) || start(program, &[]);
            (refused, any)
        });
        assert_eq!(started, (Err(ErrorKind::ReadOnly), false));
        assert!(check_change().is_ok());
    }

    #[test]
    fn a_stop_or_read_only_mode_found_while_what_changes_is_looked_for_keeps_it_from_changing() {
        for read_only in [false, true] {
            let (pressed, seen) = switch();
            let changed = AtomicBool::new(false);
            let act = || {
                after_looking(
                    || {
                        pressed.store(true, Ordering::SeqCst);
                        Ok(())
                    },
                    |()| {
                        changed.store(true, Ordering::SeqCst);
                        Ok(())
                    },
                )
            };
            let result = if read_only {
                holding(seen, act)
            } else {
                stopping(seen, act)
            };
            assert!(result.is_err(), "read-only {read_only}");
            assert!(!changed.load(Ordering::SeqCst), "read-only {read_only}");
        }
    }

    #[test]
    fn work_that_windows_never_answers_is_given_up_and_changes_nothing_later() {
        static RUNNING: AtomicBool = AtomicBool::new(false);
        let soon = |millis| Instant::now() + Duration::from_millis(millis);
        let (release, released) = mpsc::channel::<()>();
        let (refused, looked) = mpsc::channel();
        let gave_up = bounded(&RUNNING, soon(50), move |gate| {
            // Windows answers only once the request gave up on it.
            released.recv().ok();
            let _ = refused.send(gate.check().map_err(|error| error.kind));
            Ok(())
        });
        assert!(gave_up.is_err_and(|error| error.kind == ErrorKind::Timeout));
        // The next request waits for that thread, and starts none beside it.
        let second = bounded(&RUNNING, soon(20), |_| Ok(()));
        assert!(second.is_err_and(|error| error.kind == ErrorKind::Timeout));
        release.send(()).unwrap();
        let later = looked.recv_timeout(Duration::from_secs(5));
        assert_eq!(later, Ok(Err(ErrorKind::Timeout)));
        // Once it ends, work runs again; a stop ends the wait for it at once.
        assert_eq!(bounded(&RUNNING, soon(5000), |_| Ok(7)), Ok(7));
        let started = Instant::now();
        let (esc, pressed) = switch();
        let stopped = stopping(pressed, || {
            bounded(&RUNNING, soon(60_000), move |_| {
                esc.store(true, Ordering::SeqCst);
                thread::sleep(Duration::from_secs(2));
                Ok(())
            })
        });
        assert!(stopped.is_err_and(|error| error.message == "Stopped."));
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}

#[cfg(test)]
mod bin_tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_stop_while_the_bin_is_counted_empties_nothing() {
        let stop = Arc::new(AtomicBool::new(false));
        let pressed = Arc::clone(&stop);
        let emptied = Cell::new(false);
        let empty = || {
            emptied.set(true);
            true
        };
        let result = stopping(
            move || pressed.load(Ordering::SeqCst),
            || {
                empty_counted(
                    || {
                        stop.store(true, Ordering::SeqCst);
                        Some(3)
                    },
                    &|| true,
                    empty,
                )
            },
        );
        assert!(result.is_err_and(|error| error.message == "Stopped."));
        // Nor once the yes is not to be done any more: read-only mode was switched on.
        let read_only = Cell::new(false);
        let result = empty_counted(
            || {
                read_only.set(true);
                Some(3)
            },
            &|| !read_only.get(),
            empty,
        );
        assert!(result.is_err());
        assert!(!emptied.get());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn a_stopped_request_ends_the_program_it_waits_for() {
        let started = Instant::now();
        // Stopped after the program started.
        let asked = AtomicUsize::new(0);
        let stopped = move || asked.fetch_add(1, Ordering::SeqCst) > 0;
        let ran = stopping(stopped, || run("sleep", &["10"], Duration::from_secs(30)));
        assert!(ran.is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_stopped_request_starts_no_program() {
        let ran = stopping(
            || true,
            || run("beekeeper-no-such-program", &[], Duration::from_secs(5)),
        );
        // Had it tried to start it, the answer would be that it is not installed.
        assert!(ran.is_err_and(|error| error.message == "Stopped."));
    }

    #[test]
    fn a_stopped_request_starts_nothing_that_it_does_not_wait_for() {
        let started = stopping(|| true, || [start("true", &[]), spawn("true", &[])]);
        assert_eq!(started, [false, false]);
        assert_eq!([start("true", &[]), spawn("true", &[])], [true, true]);
    }
}
