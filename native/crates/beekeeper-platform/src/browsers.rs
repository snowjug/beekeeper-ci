//! An address in a browser that was named (`system/browsers.ts`): the browser's own program is started with it.

use beekeeper_core::actions::Browser;

/// Opens `url` (checked to be http or https) in that browser; false when it is not on this PC or did not start.
pub(crate) fn open(browser: Browser, url: &str) -> bool {
    os::open(browser, url)
}

/// The browser's program on Windows, and the folder that its installer puts it in under Program Files or the user's own
/// apps.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_program(browser: Browser) -> (&'static str, &'static str) {
    match browser {
        Browser::Brave => ("brave.exe", r"BraveSoftware\Brave-Browser\Application"),
        Browser::Chrome => ("chrome.exe", r"Google\Chrome\Application"),
        Browser::Edge => ("msedge.exe", r"Microsoft\Edge\Application"),
        Browser::Firefox => ("firefox.exe", "Mozilla Firefox"),
    }
}

#[cfg(windows)]
mod os {
    use std::path::PathBuf;

    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ, REG_SZ, RRF_RT_ANY,
        RegGetValueW,
    };

    use super::{Browser, windows_program};
    use crate::windows::run_program;

    /// Where Windows lists programs by their names, those installed in folders of their own included.
    const APP_PATHS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";

    pub fn open(browser: Browser, url: &str) -> bool {
        find(browser).is_some_and(|program| run_program(&program, url))
    }

    pub(super) fn find(browser: Browser) -> Option<PathBuf> {
        let (exe, folder) = windows_program(browser);
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(|name| std::env::var_os(name).filter(|root| !root.is_empty()))
            .map(|root| PathBuf::from(root).join(folder).join(exe))
            .find(|program| program.is_file())
            .or_else(|| {
                [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
                    .into_iter()
                    .filter_map(|hive| registered(hive, exe))
                    // Only the program that was asked for is started, whatever the key says.
                    .find(|program| {
                        program.is_absolute()
                            && program
                                .file_name()
                                .is_some_and(|name| name.eq_ignore_ascii_case(exe))
                            && program.is_file()
                    })
            })
    }

    /// The default value of the program's key under App Paths.
    fn registered(hive: HKEY, exe: &str) -> Option<PathBuf> {
        let key: Vec<u16> = format!("{APP_PATHS}\\{exe}")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut value = [0u16; 1024];
        let mut size = std::mem::size_of_val(&value) as u32;
        let mut kind = 0;
        // SAFETY: the key ends with a zero; the type, the buffer and its size in bytes are the call's to write.
        // `RRF_RT_ANY` has a `REG_EXPAND_SZ` expanded (`RRF_RT_REG_EXPAND_SZ` alone is refused without
        // `RRF_NOEXPAND`); the type is looked at below.
        let read = unsafe {
            RegGetValueW(
                hive,
                key.as_ptr(),
                std::ptr::null(),
                RRF_RT_ANY,
                &mut kind,
                value.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if read != 0 || !matches!(kind, REG_SZ | REG_EXPAND_SZ) {
            return None;
        }
        let units = (size as usize / 2).min(value.len());
        let text = String::from_utf16_lossy(&value[..units]);
        let text = text.trim_end_matches('\0').trim_matches('"');
        (!text.is_empty()).then(|| PathBuf::from(text))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod os {
    use super::Browser;
    use crate::process::spawn_reaped;

    pub fn open(browser: Browser, url: &str) -> bool {
        let names: &[&str] = match browser {
            Browser::Brave => &["brave-browser", "brave"],
            Browser::Chrome => &["google-chrome", "google-chrome-stable"],
            Browser::Edge => &["microsoft-edge", "microsoft-edge-stable"],
            Browser::Firefox => &["firefox"],
        };
        names.iter().any(|name| spawn_reaped(name, &[url]))
    }
}

#[cfg(target_os = "macos")]
mod os {
    use std::time::Duration;

    use super::Browser;
    use crate::process::run;

    pub fn open(browser: Browser, url: &str) -> bool {
        let app = match browser {
            Browser::Brave => "Brave Browser",
            Browser::Chrome => "Google Chrome",
            Browser::Edge => "Microsoft Edge",
            Browser::Firefox => "Firefox",
        };
        run("open", &["-a", app, url], Duration::from_secs(10)).is_ok_and(|ran| ran.success)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn edge_is_found_where_windows_has_it() {
        // Windows 10 and 11 come with Edge.
        let edge = os::find(Browser::Edge).expect("Edge is installed");
        assert!(edge.ends_with("msedge.exe"), "{}", edge.display());
    }
}
