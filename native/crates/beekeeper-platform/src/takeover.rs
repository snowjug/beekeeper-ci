//! Takes the Electron app's place (Windows). The two share the settings, the shortcuts and the start at sign-in, so the
//! Electron app is not left to start beside this one. It is never ended from outside, as what it holds back is saved for
//! sure only when it is quit: until every book of it is copied, this app waits for that.

use std::path::Path;

const DONE: &str = "taken-over";

/// Whether every book of the Electron app has been copied into `data`, as a marker kept there says.
pub fn taken_over(data: &Path) -> bool {
    data.join(DONE).exists()
}

/// Keeps the marker once each of the `books` that the Electron app has (in `electron`) has its copy in `data`: one that
/// could not be copied is copied at a later start.
pub fn mark_taken_over(
    data: &Path,
    electron: Option<&Path>,
    books: &[&str],
) -> std::io::Result<()> {
    let missing = electron.is_some_and(|from| {
        books
            .iter()
            .any(|book| from.join(book).is_file() && !data.join(book).is_file())
    });
    if missing {
        return Ok(());
    }
    std::fs::create_dir_all(data)?;
    std::fs::write(data.join(DONE), "")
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
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};

    /// Whether a matching program runs.
    pub fn running(matches: impl Fn(&Path) -> bool) -> bool {
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        system
            .processes()
            .values()
            .any(|process| process.exe().is_some_and(&matches))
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
pub use windows::{remove_electron_login, running};
