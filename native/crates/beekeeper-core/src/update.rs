//! The Rust app's updates. Its installer is one more file of the release that the Electron app publishes too, named
//! `Beekeeper-Rust-Setup-<version>.exe` and listed by GitHub with its size and SHA-256. It is never a release of its own:
//! the Electron app's updater reads the newest one.

use serde_json::Value;

/// The newest release that is neither a draft nor a pre-release.
pub const LATEST: &str = "https://api.github.com/repos/snowjug/Beekeeper/releases/latest";
/// Where an installer may be downloaded from.
const DOWNLOADS: &str = "https://github.com/snowjug/Beekeeper/releases/download/";
/// No installer of this app is larger.
const MAX_BYTES: u64 = 500 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    pub version: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

impl Installer {
    pub fn file_name(&self) -> String {
        format!("Beekeeper-Rust-Setup-{}.exe", self.version)
    }
}

/// The release's installer of a version newer than `current`; none when it has none that can be checked.
pub fn newer(release: &Value, current: &str) -> Option<Installer> {
    let current = numbers(current)?;
    release["assets"].as_array()?.iter().find_map(|asset| {
        let version = version_of(asset["name"].as_str()?)?;
        if numbers(version)? <= current {
            return None;
        }
        let url = asset["browser_download_url"]
            .as_str()
            .filter(|url| url.starts_with(DOWNLOADS))?;
        let sha256 = asset["digest"]
            .as_str()?
            .strip_prefix("sha256:")
            .filter(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
        let bytes = asset["size"]
            .as_u64()
            .filter(|bytes| (1..=MAX_BYTES).contains(bytes))?;
        Some(Installer {
            version: version.to_string(),
            url: url.to_string(),
            bytes,
            sha256: sha256.to_ascii_lowercase(),
        })
    })
}

/// What a check means for the installer that is ready.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Another one than what is ready: it is downloaded, and the one that was ready is not offered meanwhile.
    Download(Installer),
    /// The one that is ready stays: it is still listed, or the check could not tell.
    Keep,
    /// Nothing newer is listed, or no longer: nothing is ready.
    Nothing,
    /// The check failed, and nothing is ready.
    Failed,
}

pub fn next<E>(found: Result<Option<Installer>, E>, ready: Option<&Installer>) -> Next {
    match found {
        Ok(Some(installer)) if ready != Some(&installer) => Next::Download(installer),
        Ok(Some(_)) => Next::Keep,
        Ok(None) => Next::Nothing,
        Err(_) if ready.is_some() => Next::Keep,
        Err(_) => Next::Failed,
    }
}

/// Whether `file` is an installer, or the part of one, of a version no newer than `current`: it is of no more use.
pub fn spent(file: &str, current: &str) -> bool {
    let version = version_of(file.strip_suffix(".part").unwrap_or(file));
    matches!((version.and_then(numbers), numbers(current)), (Some(of), Some(now)) if of <= now)
}

fn version_of(file: &str) -> Option<&str> {
    file.strip_prefix("Beekeeper-Rust-Setup-")?
        .strip_suffix(".exe")
}

/// Why "Restart to update" did not restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotInstalled {
    /// The installer is no longer the one that was downloaded.
    Changed,
    /// Notes, timers or history are not on the disk yet.
    Unsaved,
    /// The installer could not be started.
    NotStarted,
}

/// Starts the installer once it is `intact` and all is `saved`: only then may the app end for it.
pub fn install(
    intact: impl FnOnce() -> bool,
    saved: impl FnOnce() -> bool,
    start: impl FnOnce() -> bool,
) -> Result<(), NotInstalled> {
    if !intact() {
        Err(NotInstalled::Changed)
    } else if !saved() {
        Err(NotInstalled::Unsaved)
    } else if !start() {
        Err(NotInstalled::NotStarted)
    } else {
        Ok(())
    }
}

/// The newer version that comes or waits, for the tray and the notch to name.
pub fn offered(state: &Value) -> Option<&str> {
    match state["status"].as_str() {
        Some("available" | "downloading" | "ready") => state["version"].as_str(),
        _ => None,
    }
}

/// What the tray's update item says: the version that waits, as LiquidNotch's "Update to X…", or the way to look.
pub fn menu_label(state: &Value) -> String {
    match offered(state) {
        Some(version) => format!("Update to {version}…"),
        None => "Check for updates".to_string(),
    }
}

/// "1.2.3" as numbers; none for anything else.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn asset(name: &str) -> Value {
        json!({ "name": name, "size": 7, "digest": format!("sha256:{}", "Ab".repeat(32)),
            "browser_download_url": format!("{DOWNLOADS}v1.2.0/{name}") })
    }

    #[test]
    fn the_tray_names_the_version_that_waits() {
        for status in ["available", "downloading", "ready"] {
            let state = json!({ "status": status, "version": "1.2.0" });
            assert_eq!(menu_label(&state), "Update to 1.2.0…");
        }
        for state in [json!({ "status": "none" }), json!({ "status": "ready" })] {
            assert_eq!(menu_label(&state), "Check for updates");
        }
    }

    #[test]
    fn a_newer_installer_of_this_app_is_taken_and_nothing_else() {
        let release = json!({ "assets": [asset("Beekeeper-Setup-1.2.0.exe"), asset("latest.yml"),
            asset("Beekeeper-Rust-Setup-1.10.0.exe")] });
        let found = newer(&release, "1.9.3").unwrap();
        assert_eq!((found.version.as_str(), found.bytes), ("1.10.0", 7));
        assert_eq!(found.sha256, "ab".repeat(32));
        assert_eq!(found.file_name(), "Beekeeper-Rust-Setup-1.10.0.exe");
        for current in ["1.10.0", "2.0.0", "nonsense"] {
            assert_eq!(newer(&release, current), None, "{current}");
        }
        assert!(spent("Beekeeper-Rust-Setup-1.10.0.exe", "1.10.0"));
        assert!(spent("Beekeeper-Rust-Setup-1.9.0.exe.part", "1.10.0"));
        assert!(!spent("Beekeeper-Rust-Setup-1.10.0.exe", "1.9.3"));
        assert!(!spent("notes.txt", "1.9.3"));
    }

    #[test]
    fn a_ready_installer_is_taken_back_once_the_release_no_longer_lists_it() {
        let listed = |name: &str| newer(&json!({ "assets": [asset(name)] }), "1.0.0").unwrap();
        let ready = listed("Beekeeper-Rust-Setup-1.2.0.exe");
        let newest = listed("Beekeeper-Rust-Setup-1.3.0.exe");
        let found = |installer: &Installer| Ok::<_, ()>(Some(installer.clone()));
        assert_eq!(next(found(&ready), Some(&ready)), Next::Keep);
        assert_eq!(
            next(found(&newest), Some(&ready)),
            Next::Download(newest.clone())
        );
        assert_eq!(next(Ok::<_, ()>(None), Some(&ready)), Next::Nothing);
        assert_eq!(next(Err(()), Some(&ready)), Next::Keep);
        assert_eq!(next(Err(()), None), Next::Failed);
    }

    #[test]
    fn nothing_starts_while_something_is_not_saved_or_the_installer_changed() {
        let started = std::cell::Cell::new(0);
        let start = || {
            started.set(started.get() + 1);
            true
        };
        assert_eq!(
            install(|| true, || false, start),
            Err(NotInstalled::Unsaved)
        );
        assert_eq!(
            install(|| false, || true, start),
            Err(NotInstalled::Changed)
        );
        assert_eq!(started.get(), 0);
        assert_eq!(install(|| true, || true, start), Ok(()));
        assert_eq!(started.get(), 1);
    }

    #[test]
    fn an_installer_that_cannot_be_checked_or_comes_from_elsewhere_is_not_taken() {
        let good = asset("Beekeeper-Rust-Setup-1.2.0.exe");
        for (key, bad) in [
            ("digest", Value::Null),
            ("digest", json!("md5:00")),
            ("digest", json!("sha256:abc")),
            ("size", json!(0)),
            ("size", json!(u64::MAX)),
            (
                "browser_download_url",
                json!("https://example.com/Beekeeper-Rust-Setup-1.2.0.exe"),
            ),
            ("name", json!("Beekeeper-Rust-Setup-1.2.exe")),
            ("name", json!("Beekeeper-Rust-Setup-1.2.0-rc1.exe")),
        ] {
            let mut changed = good.clone();
            changed[key] = bad.clone();
            assert_eq!(
                newer(&json!({ "assets": [changed] }), "1.0.0"),
                None,
                "{key} {bad}"
            );
        }
        assert!(newer(&json!({ "assets": [good] }), "1.0.0").is_some());
    }
}
