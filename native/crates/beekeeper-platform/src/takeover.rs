//! Takes the Electron app's place (Windows). The two share the settings, the shortcuts and the start at sign-in, so the
//! Electron app is not left running or starting beside this one.

use std::path::Path;

/// Runs `close` before the Electron app's books are first copied into `data`, so that it saves what it holds back
/// first; once, as a marker kept there says. `false`: it did not close, so nothing of it is to be copied now.
pub fn before_the_first_copy(data: &Path, close: impl FnOnce() -> bool) -> std::io::Result<bool> {
    let done = data.join("taken-over");
    if done.exists() {
        return Ok(true);
    }
    if !close() {
        return Ok(false);
    }
    std::fs::create_dir_all(data)?;
    std::fs::write(done, "")?;
    Ok(true)
}

/// Whether the program at `path` is the Electron app, not this one: `Beekeeper.exe` with the app's code beside it.
pub fn is_electron_app(path: &Path, own: &Path) -> bool {
    path != own
        && path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("beekeeper.exe"))
        && path.with_file_name("resources").join("app.asar").is_file()
}

#[cfg(windows)]
mod windows {
    use std::path::Path;

    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, ERROR_SUCCESS, GetLastError,
        HWND, LPARAM, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindow, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
        WM_ENDSESSION,
    };

    /// Tells the matching programs that the session ends, so that they write what they hold back
    /// (`flushWhenTheSessionEnds`), and ends them once every window of theirs has answered: how many there were, or
    /// `None` when one did not, or could not be ended, and so was left running.
    pub fn close(matches: impl Fn(&Path) -> bool) -> Option<usize> {
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        let found: Vec<u32> = system
            .processes()
            .iter()
            .filter(|(_, process)| process.exe().is_some_and(&matches))
            .map(|(pid, _)| pid.as_u32())
            .collect();
        if !found.is_empty() && !asked_to_save(&found) {
            return None;
        }
        let mut gone = true;
        for &pid in &found {
            gone &= end(pid);
        }
        gone.then_some(found.len())
    }

    struct Asked<'a> {
        pids: &'a [u32],
        answered: bool,
    }

    /// Tells each window of these programs that the session ends; whether every one answered in time.
    pub fn asked_to_save(pids: &[u32]) -> bool {
        let mut asked = Asked {
            pids,
            answered: true,
        };
        // SAFETY: the callback uses `asked`, which outlives the enumeration.
        unsafe { EnumWindows(Some(end_session), &mut asked as *mut Asked as LPARAM) };
        asked.answered
    }

    unsafe extern "system" fn end_session(window: HWND, asked: LPARAM) -> i32 {
        // SAFETY: the `Asked` that `asked_to_save` passes.
        let asked = unsafe { &mut *(asked as *mut Asked) };
        let mut owner = 0;
        // SAFETY: a window handle (a gone one gives 0) and a place for the id.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if asked.pids.contains(&owner) {
            // SAFETY: a message with no pointers, given up after 5 s (at once for a program that hangs).
            let answered = unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_ENDSESSION,
                    1,
                    0,
                    SMTO_ABORTIFHUNG,
                    5000,
                    std::ptr::null_mut(),
                )
            } != 0;
            // SAFETY: only looks at the handle. A window that is gone has nothing left to save.
            if !answered && unsafe { IsWindow(window) } != 0 {
                asked.answered = false;
                return 0;
            }
        }
        1
    }

    /// Ends the process and waits for it, so that what it held (its shortcuts) is free; whether it is gone.
    fn end(pid: u32) -> bool {
        // SAFETY: a handle opened only to end this process and to wait for it, closed here.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                // Already gone; one that this user may not end is not.
                return GetLastError() == ERROR_INVALID_PARAMETER;
            }
            TerminateProcess(process, 1);
            let gone = WaitForSingleObject(process, 5000) == WAIT_OBJECT_0;
            CloseHandle(process);
            gone
        }
    }

    /// The Electron app's start at sign-in, under its app id (`app.setAppUserModelId`, which Electron names it by).
    pub fn remove_electron_login() {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value = wide("com.atharv.beekeeper");
        // SAFETY: two strings that end with a 0; a value that is not there is no harm.
        let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) };
        if done != ERROR_SUCCESS && done != ERROR_FILE_NOT_FOUND {
            eprintln!("The old app still starts at sign-in: error {done}");
        }
    }
}

#[cfg(windows)]
pub use windows::{asked_to_save, close, remove_electron_login};
