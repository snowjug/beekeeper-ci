//! Running a program with a time limit, without a console window on Windows.

use std::cell::RefCell;
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, SystemError};

thread_local! {
    /// Whether the request that this thread answers was stopped: a program that it waits for is ended then.
    static STOPPED: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
    /// Whether read-only mode is on now: it may be switched on while a request waits, and no change is made then.
    static READ_ONLY: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
}

/// Runs `act`, ending a program that it waits for as soon as `stopped` says so.
pub fn stopping<T>(stopped: impl Fn() -> bool + 'static, act: impl FnOnce() -> T) -> T {
    let before = STOPPED.replace(Some(Box::new(stopped)));
    let result = act();
    STOPPED.set(before);
    result
}

/// Runs `act`, making no change of the PC once `read_only` says that read-only mode is on.
pub fn holding<T>(read_only: impl Fn() -> bool + 'static, act: impl FnOnce() -> T) -> T {
    let before = READ_ONLY.replace(Some(Box::new(read_only)));
    let result = act();
    READ_ONLY.set(before);
    result
}

/// Asked right before each change of the PC, after whatever had to be looked for first, which may take a while: an
/// error for a stopped request, and once read-only mode was switched on.
pub(crate) fn check_change() -> Result<(), SystemError> {
    if stopped() {
        return Err(SystemError::new(ErrorKind::Failed, "Stopped."));
    }
    if READ_ONLY.with_borrow(|read_only| read_only.as_ref().is_some_and(|read_only| read_only())) {
        return Err(SystemError::new(
            ErrorKind::ReadOnly,
            "Read-only mode is on.",
        ));
    }
    Ok(())
}

/// `check_change`, for what says only whether it was done.
pub(crate) fn may_change() -> bool {
    check_change().is_ok()
}

/// Waits on this thread until `done` says that Windows answered: an error once the request was stopped, or at
/// `deadline`. Nothing is left running that could change the PC later.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn wait_for(deadline: Instant, done: impl Fn() -> bool) -> Result<(), SystemError> {
    while !done() {
        if stopped() {
            return Err(SystemError::new(ErrorKind::Failed, "Stopped."));
        }
        if Instant::now() >= deadline {
            return Err(SystemError::new(
                ErrorKind::Timeout,
                "Windows did not answer in time.",
            ));
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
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
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn nothing_is_changed_after_a_stop_or_read_only_or_a_timeout_while_it_was_looked_for() {
        let soon = || Instant::now() + Duration::from_secs(5);
        // Esc while Windows looks, and while its answer comes.
        for answered in [false, true] {
            let esc = Rc::new(Cell::new(false));
            let seen = Rc::clone(&esc);
            let changed = stopping(
                move || seen.get(),
                || {
                    wait_for(soon(), || {
                        esc.set(true);
                        answered
                    })
                    .and_then(|()| check_change())
                },
            );
            assert!(changed.is_err_and(|error| error.message == "Stopped."));
        }
        // No answer in time: nothing waits for it any more.
        let unanswered = wait_for(Instant::now(), || false);
        assert!(unanswered.is_err_and(|error| error.kind == ErrorKind::Timeout));
        // Read-only mode switched on while the program was looked for: it is not started.
        let read_only = Rc::new(Cell::new(false));
        let seen = Rc::clone(&read_only);
        let started = holding(
            move || seen.get(),
            || {
                let find = || {
                    read_only.set(true);
                    "true"
                };
                let program = find();
                let refused = check_change().map_err(|error| error.kind);
                let any = spawn(program, &[]) || spawn_reaped(program, &[]) || start(program, &[]);
                (refused, any)
            },
        );
        assert_eq!(started, (Err(ErrorKind::ReadOnly), false));
        assert!(check_change().is_ok());
    }
}

#[cfg(test)]
mod bin_tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn a_stop_while_the_bin_is_counted_empties_nothing() {
        let stop = Rc::new(Cell::new(false));
        let pressed = Rc::clone(&stop);
        let emptied = Cell::new(false);
        let empty = || {
            emptied.set(true);
            true
        };
        let result = stopping(
            move || pressed.get(),
            || {
                empty_counted(
                    || {
                        stop.set(true);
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
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_stopped_request_ends_the_program_it_waits_for() {
        let started = Instant::now();
        // Stopped after the program started.
        let asked = Cell::new(0);
        let stopped = move || asked.replace(asked.get() + 1) > 0;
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
