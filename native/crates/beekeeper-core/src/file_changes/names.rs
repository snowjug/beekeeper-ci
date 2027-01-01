//! What a name of a file or a folder may be, as Windows has it (`shared/hive/tools/fileNames.ts`, `changes/names.ts`,
//! `waitingName.ts`), on every system: a name that a disk would refuse, or take for something else, is never made.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Windows refuses a path of 260 characters or more in many places.
pub const MAX_PATH_CHARS: usize = 259;
const MAX_NAME_CHARS: usize = 255;
/// What a file waits under while it is given the letters of another case.
pub const WAITING_PREFIX: &str = ".beekeeper-case-";

/// Whether a whole path is short enough to be used everywhere.
pub fn path_fits(path: &Path) -> bool {
    path.to_string_lossy().encode_utf16().count() <= MAX_PATH_CHARS
}

/// Whether `name` can be the name of one file or one folder.
pub fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.encode_utf16().count() <= MAX_NAME_CHARS
        && !name
            .chars()
            .any(|c| u32::from(c) < 0x20 || "<>:\"/\\|?*".contains(c))
        && !name.ends_with(['.', ' '])
        && !is_device(name)
}

/// The names of devices: a file called so is the device, whatever its extension, and `COM¹` is one too.
fn is_device(name: &str) -> bool {
    // The device is named by what is before the first dot, with the spaces that end it taken off.
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_lowercase();
    if matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) {
        return true;
    }
    let mut chars = stem.chars();
    let port: String = chars.by_ref().take(3).collect();
    matches!(port.as_str(), "com" | "lpt")
        && matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³'))
        && chars.next().is_none()
}

/// The name without its extension, and the extension with its dot ("" for none: `.gitignore` is all name).
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => name.split_at(dot),
        _ => (name, ""),
    }
}

/// `name`, or the same with " (2)" and so on before its extension, whichever is not in `taken` (names in lower case:
/// Windows does not tell `A.txt` from `a.txt`).
pub fn unique_name(name: &str, taken: &HashSet<String>) -> Option<String> {
    if !taken.contains(&name.to_lowercase()) {
        return Some(name.to_string());
    }
    let (stem, extension) = split_name(name);
    for n in 2..=999 {
        let candidate = format!("{stem} ({n}){extension}");
        if !taken.contains(&candidate.to_lowercase()) {
            return is_name(&candidate).then_some(candidate);
        }
    }
    None
}

/// A file that a program is still writing, a lock file of Office, or one that a dot hides.
pub fn is_temporary(name: &str) -> bool {
    const PARTIAL: [&str; 9] = [
        ".crdownload",
        ".part",
        ".partial",
        ".tmp",
        ".temp",
        ".download",
        ".opdownload",
        ".!ut",
        ".aria2",
    ];
    let lower = name.to_lowercase();
    PARTIAL.iter().any(|end| lower.ends_with(end))
        || name.starts_with("~$")
        || name.starts_with('.')
}

/// `parent` and `child`, for a child that is one name and nothing else, in a path short enough to be used everywhere.
pub fn child_path(parent: &Path, child: &str) -> Option<PathBuf> {
    is_name(child)
        .then(|| parent.join(child))
        .filter(|path| path_fits(path))
}

/// Where a file waits while the letters of its name are changed: in its own folder, from where it is, so that it can be
/// found again without a record (`waitingPathOf`).
pub fn waiting_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (_, extension) = split_name(&name);
    let whole = path.to_string_lossy().replace('/', "\\").to_lowercase();
    // FNV-1a: it tells names apart and keeps nothing secret.
    let mut hash: u32 = 0x811c_9dc5;
    for unit in whole.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    path.with_file_name(format!(
        "{WAITING_PREFIX}{hash:08x}{}",
        extension.to_lowercase()
    ))
}
