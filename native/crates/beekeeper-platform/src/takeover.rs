//! Takes the Electron app's place (Windows). The two share the settings, the shortcuts and the start at sign-in, so the
//! Electron app is not left running or starting beside this one.

use std::path::Path;

/// Runs `close` before the Electron app's books are first copied into `data`, so that it saves what it holds back
/// first; once, as a marker kept there says.
pub fn before_the_first_copy(data: &Path, close: impl FnOnce()) -> std::io::Result<()> {
    let done = data.join("taken-over");
    if done.exists() {
        return Ok(());
    }
    close();
    std::fs::create_dir_all(data)?;
    std::fs::write(done, "")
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

    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_ENDSESSION,
    };

    /// Tells the matching programs that the session ends, so that they write what they hold back
    /// (`flushWhenTheSessionEnds`), and ends them: how many there were.
    pub fn close(matches: impl Fn(&Path) -> bool) -> usize {
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        let found: Vec<Pid> = system
            .processes()
            .iter()
            .filter(|(_, process)| process.exe().is_some_and(&matches))
            .map(|(pid, _)| *pid)
            .collect();
        if found.is_empty() {
            return 0;
        }
        let pids: Vec<u32> = found.iter().map(|pid| pid.as_u32()).collect();
        // SAFETY: the callback reads `pids`, which outlives the enumeration.
        unsafe { EnumWindows(Some(end_session), &pids as *const Vec<u32> as LPARAM) };
        for pid in &found {
            if let Some(process) = system.process(*pid) {
                process.kill();
            }
        }
        found.len()
    }

    unsafe extern "system" fn end_session(window: HWND, pids: LPARAM) -> i32 {
        // SAFETY: the `Vec` that `close` passes.
        let pids = unsafe { &*(pids as *const Vec<u32>) };
        let mut owner = 0;
        // SAFETY: a window handle (a gone one gives 0) and a place for the id.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if pids.contains(&owner) {
            // SAFETY: a message with no pointers, given up after 3 s if the program hangs.
            unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_ENDSESSION,
                    1,
                    0,
                    SMTO_ABORTIFHUNG,
                    3000,
                    std::ptr::null_mut(),
                )
            };
        }
        1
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
pub use windows::{close, remove_electron_login};
