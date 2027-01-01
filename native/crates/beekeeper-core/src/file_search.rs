//! The files and folders of the user that a search looks at, shows and opens (`main/hive/files/port.ts`): the folders
//! where documents are kept and nowhere else, never a protected place, never one that is kept out of sight, never
//! through a link.

use std::collections::VecDeque;
use std::fs::{self, Metadata};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::document::document_kind;
use crate::file_query::{Query, extension_of};

/// What a found file may be to be opened: documents, pictures, sound and video, never a program.
const OPENABLE: &[&str] = &[
    ".doc", ".docx", ".odt", ".rtf", ".txt", ".md", ".pdf", ".xls", ".xlsx", ".ods", ".csv",
    ".ppt", ".pptx", ".odp", ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".mp3", ".wav",
    ".mp4", ".mov",
];

/// Folders that hold programs and their data, not documents.
const SKIPPED: &[&str] = &[
    "node_modules",
    "$recycle.bin",
    "appdata",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
];

/// How far a search goes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub depth: usize,
    pub visited: usize,
    pub matches: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            depth: 5,
            visited: 20_000,
            matches: 300,
        }
    }
}

/// A folder of the user, by the name it is known by (`Documents`), wherever it was moved.
#[derive(Debug, Clone)]
pub struct Folder {
    pub name: String,
    pub path: PathBuf,
}

/// Where a search may look.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub folders: Vec<Folder>,
    /// Never looked into: Beekeeper's own data, Windows, installed programs and where keys are kept.
    pub protected: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundFile {
    pub path: PathBuf,
    pub name: String,
    /// Where it is, from the folder that holds the one searched (`Documents\Taxes`).
    pub folder: String,
    /// Epoch milliseconds.
    pub modified: i64,
    /// None for a folder.
    pub size: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Walked {
    /// The best match first.
    pub found: Vec<FoundFile>,
    /// It stopped before it had looked at everything.
    pub truncated: bool,
    /// A folder could not be listed, so what it holds was not looked at.
    pub unread: bool,
    /// The folders looked in, by name.
    pub searched: Vec<String>,
}

/// Windows keeps it out of sight (its hidden attribute, which the files of the system have too); a name that begins
/// with a dot, which does that elsewhere, is left out by name.
fn hidden(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn modified(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or_default()
}

/// Whether `path` is `root` or is inside it; case does not matter on Windows.
fn inside(root: &Path, path: &Path) -> bool {
    let same = |a: Component, b: Component| {
        if cfg!(windows) {
            a.as_os_str().to_string_lossy().to_lowercase()
                == b.as_os_str().to_string_lossy().to_lowercase()
        } else {
            a == b
        }
    };
    let mut parts = path.components();
    root.components()
        .all(|part| parts.next().is_some_and(|own| same(part, own)))
}

/// Whether no part of `path` below `root` is a link, so that nothing is followed out of the folder (or to a share).
fn no_links_below(root: &Path, path: &Path) -> bool {
    let depth = path
        .components()
        .count()
        .saturating_sub(root.components().count());
    path.ancestors()
        .take(depth)
        .all(|part| fs::symlink_metadata(part).is_ok_and(|meta| !meta.file_type().is_symlink()))
}

impl Files {
    /// The protected places as they are named and as they really are: a link can make them two.
    fn protected_places(&self) -> Vec<PathBuf> {
        let real = self
            .protected
            .iter()
            .filter_map(|place| fs::canonicalize(place).ok());
        self.protected.iter().cloned().chain(real).collect()
    }

    /// What the query finds, the best first, at most `limit` of it; `stopped` ends the search.
    pub fn search(
        &self,
        query: &Query,
        limit: usize,
        limits: Limits,
        stopped: &dyn Fn() -> bool,
    ) -> Walked {
        if query.is_empty() {
            return Walked::default();
        }
        let protected = self.protected_places();
        let is_protected = |path: &Path| protected.iter().any(|place| inside(place, path));
        let mut walked = Walked::default();
        // As named, as it really is, the folder that holds the root, how deep, and the name of a root.
        let mut queue = VecDeque::new();
        for folder in &self.folders {
            if stopped() {
                break;
            }
            if query
                .root
                .as_ref()
                .is_some_and(|root| folder.name.to_lowercase() != *root)
            {
                continue;
            }
            let Ok(real) = fs::canonicalize(&folder.path) else {
                continue;
            };
            if is_protected(&real) || !fs::metadata(&real).is_ok_and(|meta| !hidden(&meta)) {
                continue;
            }
            let above = folder.path.parent().unwrap_or(&folder.path).to_path_buf();
            queue.push_back((folder.path.clone(), real, above, 0, Some(&folder.name)));
        }
        let wants_folders = query.include != crate::file_query::Include::Files;
        let wants_files = query.include != crate::file_query::Include::Folders;
        // Only a protected place inside one of the folders can turn up in them: those are checked for each entry.
        let inner: Vec<&PathBuf> = protected
            .iter()
            .filter(|place| queue.iter().any(|(_, real, ..)| inside(real, place)))
            .collect();
        let mut visited = 0;
        let mut found = Vec::new();
        while visited < limits.visited && found.len() < limits.matches && !stopped() {
            let Some((shown, real, above, depth, root)) = queue.pop_front() else {
                break;
            };
            let Ok(entries) = fs::read_dir(&shown) else {
                walked.unread = true;
                continue;
            };
            // A root counts as looked in only once it could be listed.
            walked.searched.extend(root.cloned());
            let place = shown
                .strip_prefix(&above)
                .unwrap_or(&shown)
                .to_string_lossy()
                .into_owned();
            for entry in entries {
                if stopped() || found.len() >= limits.matches {
                    break;
                }
                visited += 1;
                if visited > limits.visited {
                    break;
                }
                let Ok(entry) = entry else {
                    walked.unread = true;
                    continue;
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || name.starts_with("~$") {
                    continue;
                }
                // A link, a junction included, is never followed nor listed.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                let (enter, candidate) = if kind.is_dir() {
                    let skipped = SKIPPED.contains(&name.to_lowercase().as_str());
                    (
                        depth < limits.depth && !skipped,
                        wants_folders && !skipped && query.matches_name(&name),
                    )
                } else {
                    (
                        false,
                        kind.is_file() && wants_files && query.matches_name(&name),
                    )
                };
                if !enter && !candidate {
                    continue;
                }
                let real = real.join(entry.file_name());
                if inner.iter().any(|place| inside(place, &real)) {
                    continue;
                }
                // Only what would be entered or listed is asked about, which keeps a big folder quick.
                let Ok(meta) = entry.metadata() else {
                    walked.unread = true;
                    continue;
                };
                if hidden(&meta) {
                    continue;
                }
                let path = shown.join(entry.file_name());
                if enter {
                    queue.push_back((path.clone(), real, above.clone(), depth + 1, None));
                }
                let size = (!kind.is_dir()).then_some(meta.len());
                if candidate && query.matches(&name, size, modified(&meta)) {
                    found.push(FoundFile {
                        path,
                        folder: place.clone(),
                        modified: modified(&meta),
                        size,
                        name,
                    });
                }
            }
        }
        walked.truncated = !stopped()
            && (!queue.is_empty() || visited >= limits.visited || found.len() >= limits.matches);
        let mut ranked: Vec<(u32, String, FoundFile)> = found
            .into_iter()
            .map(|file| (query.rank(&file.name), file.name.to_lowercase(), file))
            .collect();
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.2.modified.cmp(&a.2.modified))
                .then(a.1.cmp(&b.1))
        });
        walked.found = ranked
            .into_iter()
            .take(limit)
            .map(|(_, _, file)| file)
            .collect();
        walked
    }

    /// `path`, when it is inside one of the folders, reached through no link, in sight and in no protected place.
    fn within(&self, path: &str) -> Option<(PathBuf, Metadata)> {
        let path = Path::new(path);
        if !path.is_absolute()
            || path.as_os_str().len() > 500
            || path
                .components()
                .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
        {
            return None;
        }
        let root = &self
            .folders
            .iter()
            .find(|folder| inside(&folder.path, path))?
            .path;
        if !no_links_below(root, path) {
            return None;
        }
        let real = fs::canonicalize(path).ok()?;
        let protected = self.protected_places();
        if protected.iter().any(|place| inside(place, &real))
            || !self
                .folders
                .iter()
                .filter_map(|folder| fs::canonicalize(&folder.path).ok())
                .any(|folder| inside(&folder, &real))
        {
            return None;
        }
        let meta = fs::metadata(path).ok()?;
        (!hidden(&meta)).then(|| (path.to_path_buf(), meta))
    }

    /// A found file or folder that may be shown in its folder.
    pub fn may_show(&self, path: &str) -> Option<PathBuf> {
        self.within(path).map(|(path, _)| path)
    }

    /// A found file that may be read for a summary: as `may_open`, but of a kind that is summarized.
    pub fn may_read(&self, path: &str) -> Option<PathBuf> {
        let (path, meta) = self.within(path)?;
        let readable = meta.is_file()
            && path
                .file_name()
                .is_some_and(|name| document_kind(&name.to_string_lossy()).is_some());
        readable.then_some(path)
    }

    /// A found file of a kind that is safe to open with the program that opens it.
    pub fn may_open(&self, path: &str) -> Option<PathBuf> {
        let (path, meta) = self.within(path)?;
        let name = path.file_name()?.to_string_lossy();
        let kind = extension_of(&name)?;
        (meta.is_file() && OPENABLE.contains(&kind.as_str())).then_some(path)
    }
}
