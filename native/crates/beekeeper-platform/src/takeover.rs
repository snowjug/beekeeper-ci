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
        remove_login("com.atharv.beekeeper");
    }

    /// The start at sign-in that goes by `name`, if there is one.
    fn remove_login(name: &str) {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value = wide(name);
        // SAFETY: two strings that end with a 0; a value that is not there is no harm.
        let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) };
        if done != ERROR_SUCCESS && done != ERROR_FILE_NOT_FOUND {
            eprintln!("The old app still starts at sign-in: error {done}");
        }
    }

    #[cfg(test)]
    mod tests {
        use std::process::Command;

        /// Only on a CI machine (`GITHUB_ACTIONS`): it writes to the user's list of programs that start at sign-in.
        #[test]
        fn a_start_at_sign_in_is_removed_by_its_name_and_none_is_no_harm() {
            if std::env::var_os("GITHUB_ACTIONS").is_none() {
                eprintln!("Only on a CI machine: it writes to the start at sign-in list.");
                return;
            }
            const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            let name = format!("beekeeper-test-{}", std::process::id());
            let reg = |args: &[&str]| {
                let done = Command::new("reg").args(args).output().unwrap();
                done.status.success()
            };
            assert!(reg(&["add", RUN, "/v", &name, "/d", "x.exe", "/f"]));
            super::remove_login(&name);
            assert!(!reg(&["query", RUN, "/v", &name]));
            super::remove_login(&name);
        }
    }
}

#[cfg(windows)]
pub use windows::{remove_electron_login, running};
