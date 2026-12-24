//! "Set as wallpaper" (`src/main/system/wallpaper.ts`): the picture is kept in a file, which the system keeps reading,
//! and made the desktop's background; the newest three are kept.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind as Io, Write};
use std::path::{Path, PathBuf};

use beekeeper_core::actions::{ErrorKind, SystemError};

const KEPT: usize = 3;
const NAME_TRIES: usize = 20;

/// Writes `png` into a new file of `folder` named after `stamp` ("20261224-153000"), makes it the wallpaper with `apply`
/// if `allowed` still says so, and then removes all but the newest three. A copy that did not become the wallpaper is not
/// kept.
pub(crate) fn set(
    folder: &Path,
    stamp: &str,
    png: &[u8],
    allowed: &dyn Fn() -> bool,
    apply: impl FnOnce(&Path) -> Result<(), SystemError>,
) -> Result<(), SystemError> {
    let path = write_new(folder, stamp, png).map_err(|_| {
        SystemError::new(
            ErrorKind::Failed,
            "The wallpaper picture could not be saved.",
        )
    })?;
    let applied = if allowed() {
        apply(&path)
    } else {
        Err(SystemError::new(ErrorKind::Failed, "Read-only mode is on"))
    };
    if applied.is_err() {
        let _ = fs::remove_file(&path);
        return applied;
    }
    prune(folder, &path);
    Ok(())
}

fn write_new(folder: &Path, stamp: &str, png: &[u8]) -> std::io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for attempt in 1..=NAME_TRIES {
        let name = match attempt {
            1 => format!("wallpaper-{stamp}.png"),
            _ => format!("wallpaper-{stamp}-{attempt}.png"),
        };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                return file
                    .write_all(png)
                    .inspect_err(|_| {
                        let _ = fs::remove_file(&path);
                    })
                    .map(|()| path);
            }
            Err(error) if error.kind() == Io::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(Io::AlreadyExists.into())
}

/// Older wallpaper pictures go, never the one just set.
fn prune(folder: &Path, set: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut others: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path != set
                && path.file_name().is_some_and(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("wallpaper-") && name.ends_with(".png")
                })
        })
        .collect();
    others.sort();
    for old in others.iter().take(others.len().saturating_sub(KEPT - 1)) {
        if let Err(error) = fs::remove_file(old) {
            eprintln!("An old wallpaper picture could not be removed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_set_and_the_two_before_it_are_kept() {
        let folder = std::env::temp_dir().join(format!("bk-wallpaper-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("notes.txt"), b"mine").unwrap();
        let mut applied = Vec::new();
        for stamp in [
            "20260101-000001",
            "20260101-000001",
            "20260101-000002",
            "20260101-000003",
        ] {
            set(&folder, stamp, b"png", &|| true, |path| {
                applied.push(path.to_path_buf());
                Ok(())
            })
            .unwrap();
        }
        // The second of one second got a name of its own.
        assert_ne!(applied[0], applied[1]);
        let mut left: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "notes.txt",
                "wallpaper-20260101-000001.png",
                "wallpaper-20260101-000002.png",
                "wallpaper-20260101-000003.png",
            ]
        );
        // What the system refuses, or read-only mode, is not counted: the older ones stay and no copy of it is kept.
        let refused = set(&folder, "20260101-000004", b"png", &|| true, |_| {
            Err(SystemError::new(ErrorKind::Failed, "no"))
        });
        assert!(refused.is_err());
        let mut tried = false;
        let read_only = set(&folder, "20260101-000005", b"png", &|| false, |_| {
            tried = true;
            Ok(())
        });
        assert!(read_only.is_err() && !tried);
        assert!(folder.join("wallpaper-20260101-000001.png").exists());
        assert!(!folder.join("wallpaper-20260101-000004.png").exists());
        assert!(!folder.join("wallpaper-20260101-000005.png").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
