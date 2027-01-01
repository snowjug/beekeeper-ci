//! Copies of files (`duplicates/*.ts`, `shared/hive/tools/duplicates.ts`): the files of one of the user's folders that
//! hold the same bytes, the one of each set that stays, and moving the others to the Recycle Bin, each looked at again
//! right before it goes. Never every file of a set.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::disk::{Disk, EntryKind, Identity, real_path, same_file, same_path};
use super::names::{is_name, path_fits};
use super::organize::why_left;
use super::{Halt, Look, Skip, Unread};
use crate::commands::web::js::{self, patterns};
use crate::file_query;
use crate::file_search::Folder;

/// The most entries that a search looks at, and how deep.
pub const MAX_LOOKED: usize = 20_000;
pub const MAX_DEPTH: usize = 8;
/// The most files that one plan removes: a person can read them all.
pub const MAX_REMOVALS: usize = 100;
/// How long one search may take.
const SEARCH_TIME: Duration = Duration::from_secs(90);
/// The first part of a file that is read before all of it is.
const PARTIAL_BYTES: u64 = 64 * 1024;
/// The most bytes that one search reads in all.
const MAX_HASHED_BYTES: u64 = 4 << 30;

pub type Hash = [u8; 32];

/// Which file of a set stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The one that does not say that it is a copy, the oldest of those.
    Original,
    Oldest,
    Newest,
}

impl Keep {
    pub fn name(self) -> &'static str {
        match self {
            Keep::Original => "original",
            Keep::Oldest => "oldest",
            Keep::Newest => "newest",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// None: every kind.
    pub kinds: Vec<file_query::Kind>,
    pub keep: Keep,
    /// Every other file of a set, and not only the copies by their name or in the folder of the one that stays.
    pub all: bool,
}

impl Request {
    /// The request of a command's slots (`DuplicateRequestSchema`).
    pub fn read(slots: &Value) -> Option<Self> {
        let kinds = slots["kinds"]
            .as_array()?
            .iter()
            .map(|kind| file_query::Kind::named(kind.as_str()?))
            .collect::<Option<Vec<_>>>()?;
        let keep = [Keep::Original, Keep::Oldest, Keep::Newest]
            .into_iter()
            .find(|keep| slots["keep"] == keep.name())?;
        let all = match slots["scope"].as_str()? {
            "copies" => false,
            "all" => true,
            _ => return None,
        };
        Some(Self { kinds, keep, all })
    }
}

/// Why something is not looked at for copies; in the order that they are said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Left {
    Hidden,
    Link,
    Downloading,
    Placeholder,
    Linked,
    Recent,
    Name,
    Unreadable,
    Empty,
    Shortcut,
    /// A folder of a program, a project, a game or a saved page, whose files are used where they are.
    Program,
    Protected,
    Deep,
}

fn left_of(skip: Skip) -> Left {
    match skip {
        Skip::Link => Left::Link,
        Skip::Hidden => Left::Hidden,
        Skip::Downloading => Left::Downloading,
        Skip::Placeholder => Left::Placeholder,
        Skip::Linked => Left::Linked,
        Skip::Recent => Left::Recent,
        Skip::Protected => Left::Protected,
        Skip::Name => Left::Name,
        _ => Left::Unreadable,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub was: Identity,
}

pub struct Scan {
    pub files: Vec<Candidate>,
    pub left: BTreeMap<Left, usize>,
    /// Every folder was looked through.
    pub complete: bool,
}

/// A folder that has one of these is a program's or a project's.
const PROJECT_MARKS: [&str; 12] = [
    ".git",
    ".svn",
    ".hg",
    "package.json",
    "cargo.toml",
    "pyproject.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "cmakelists.txt",
    "makefile",
];
/// Folders that are left for their name: what programs and games keep, and what PowerShell loads.
const USED_IN_PLACE: [&str; 8] = [
    "node_modules",
    "venv",
    "site-packages",
    "__pycache__",
    "my games",
    "saved games",
    "powershell",
    "windowspowershell",
];

/// Whether a folder is a program's or a project's, by the names in it (in lower case): a mark of a project or a library,
/// or a program next to other things. A folder that sorting makes holds whatever was downloaded.
fn used_in_place(names: &HashSet<String>, folder: &Path) -> bool {
    let ends = |name: &str, ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    if names.iter().any(|name| {
        PROJECT_MARKS.contains(&name.as_str())
            || ends(name, &[".sln", ".csproj", ".vbproj", ".vcxproj"])
    }) {
        return true;
    }
    let program = names.iter().any(|name| name.ends_with(".exe"));
    let library = names
        .iter()
        .any(|name| ends(name, &[".dll", ".psd1", ".psm1"]));
    // "Installers" and months are what sorting makes.
    let sorted_into = folder.file_name().is_some_and(|name| {
        let name = name.to_string_lossy().to_lowercase();
        let month = name.len() == 7
            && name.as_bytes()[4] == b'-'
            && name
                .bytes()
                .enumerate()
                .all(|(at, b)| at == 4 || b.is_ascii_digit());
        name == "installers" || month
    });
    if sorted_into {
        return program && library;
    }
    library
        || (program
            && names
                .iter()
                .any(|name| !ends(name, &[".exe", ".msi", ".msix", ".appx"])))
}

/// The pictures and scripts of a web page saved next to it ("page_files" by "page.htm").
fn saved_page(name: &str, siblings: &HashSet<String>) -> bool {
    let lower = name.to_lowercase();
    ["_files", ".files", "-files"]
        .iter()
        .find_map(|end| lower.strip_suffix(end))
        .filter(|stem| !stem.is_empty())
        .is_some_and(|stem| {
            siblings.contains(&format!("{stem}.htm")) || siblings.contains(&format!("{stem}.html"))
        })
}

/// A shortcut, or what Windows puts into folders for itself.
fn is_shortcut(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".lnk")
        || lower.ends_with(".url")
        || lower == "desktop.ini"
        || lower == "thumbs.db"
}

fn count(left: &mut BTreeMap<Left, usize>, why: Left) {
    *left.entry(why).or_default() += 1;
}

/// Whether the way from the searched folder to this one is still plain folders.
fn still_plain(disk: &Disk, root: &Path, root_real: &Path, folder: &Path) -> bool {
    if !real_path(root).is_some_and(|real| same_path(&real, root_real)) {
        return false;
    }
    let mut path = root.to_path_buf();
    folder
        .components()
        .skip(root.components().count())
        .all(|part| {
            path.push(part);
            disk.facts(&path)
                .is_some_and(|facts| facts.kind == EntryKind::Folder)
        })
}

/// Why a folder between the searched one and this one keeps it from being listed, looked at right before it is.
fn unseen_above(disk: &Disk, root: &Path, root_real: &Path, folder: &Path) -> Option<Left> {
    // The folder that was asked for, where it really is, hidden or not: but never fetched.
    if disk.facts(root_real).is_some_and(|facts| facts.placeholder) {
        return Some(Left::Placeholder);
    }
    let mut path = root.to_path_buf();
    for part in folder
        .parent()?
        .components()
        .skip(root.components().count())
    {
        path.push(part);
        let Some(facts) = disk.facts(&path) else {
            return Some(Left::Unreadable);
        };
        if facts.kind != EntryKind::Folder {
            return Some(Left::Link);
        }
        if facts.placeholder {
            return Some(Left::Placeholder);
        }
        if facts.hidden {
            return Some(Left::Hidden);
        }
    }
    None
}

/// The plain files of the folder and of its folders, each once, level by level. What is out of sight, linked, not on
/// this PC, half written, empty, a shortcut, used where it lies or protected is left alone.
pub fn scan_for_copies(
    disk: &Disk,
    root: &Path,
    root_real: &Path,
    kinds: &[file_query::Kind],
    look: &Look,
    expired: &dyn Fn() -> bool,
) -> Result<Scan, Unread> {
    let mut scan = Scan {
        files: Vec::new(),
        left: BTreeMap::new(),
        complete: true,
    };
    let mut seen = HashSet::new();
    let mut looked = 0;
    let mut folders = vec![(root.to_path_buf(), 0)];
    let mut at = 0;
    while let Some((path, depth)) = folders.get(at).cloned() {
        at += 1;
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        if looked >= MAX_LOOKED || expired() {
            scan.complete = false;
            break;
        }
        // Looked at as it is now: one replaced by a link since it was found would be listed where the link leads.
        if !disk.folder_stays(root, root_real, &path) {
            if depth == 0 {
                return Err(Unread::Unreadable);
            }
            count(&mut scan.left, Left::Link);
            scan.complete = false;
            continue;
        }
        let here = disk.facts(&path);
        // A folder only in the cloud is not listed, as that would fetch it.
        if here.as_ref().is_some_and(|facts| facts.placeholder) {
            count(&mut scan.left, Left::Placeholder);
            continue;
        }
        let plain = here
            .as_ref()
            .is_some_and(|facts| facts.kind == EntryKind::Folder);
        let mut listed = path.clone();
        if depth > 0 {
            if !plain {
                let why = if here.is_none() {
                    Left::Unreadable
                } else {
                    Left::Link
                };
                count(&mut scan.left, why);
                scan.complete = false;
                continue;
            }
            let unseen = if here.is_some_and(|facts| facts.hidden) {
                Some(Left::Hidden)
            } else {
                unseen_above(disk, root, root_real, &path)
            };
            if let Some(why) = unseen {
                count(&mut scan.left, why);
                if matches!(why, Left::Link | Left::Unreadable) {
                    scan.complete = false;
                }
                continue;
            }
        } else if !plain {
            // The folder asked for may be a link (a folder of the user that was moved): what it was checked to lead to
            // is listed, only while it still leads there.
            if here.is_none() || !real_path(&path).is_some_and(|real| same_path(&real, root_real)) {
                return Err(Unread::Unreadable);
            }
            listed = root_real.to_path_buf();
            let there = disk.facts(&listed);
            if there
                .as_ref()
                .is_some_and(|facts| facts.kind == EntryKind::Other)
            {
                return Err(Unread::Unreadable);
            }
            if there.is_some_and(|facts| facts.placeholder) {
                count(&mut scan.left, Left::Placeholder);
                continue;
            }
        }
        let Some(mut names) = disk.names(&listed) else {
            if depth == 0 {
                return Err(Unread::Unreadable);
            }
            count(&mut scan.left, Left::Unreadable);
            continue;
        };
        let siblings: HashSet<String> = names.iter().map(|name| name.to_lowercase()).collect();
        // The folder that the user chose is looked at whatever is in it.
        if depth > 0 && used_in_place(&siblings, &path) {
            count(&mut scan.left, Left::Program);
            continue;
        }
        names.sort();
        for name in names {
            if (look.stopped)() {
                return Err(Unread::Stopped);
            }
            if looked >= MAX_LOOKED || expired() {
                scan.complete = false;
                break;
            }
            looked += 1;
            if !still_plain(disk, root, root_real, &path) {
                count(&mut scan.left, Left::Link);
                scan.complete = false;
                break;
            }
            let child = path.join(&name);
            let facts = disk.facts(&child);
            if let Some(folder) = facts
                .as_ref()
                .filter(|facts| facts.kind == EntryKind::Folder)
            {
                let why = if folder.hidden || name.starts_with('.') {
                    Some(Left::Hidden)
                } else if folder.placeholder {
                    Some(Left::Placeholder)
                } else if !is_name(&name) || !path_fits(&child) {
                    Some(Left::Name)
                } else if USED_IN_PLACE.contains(&name.to_lowercase().as_str())
                    || saved_page(&name, &siblings)
                {
                    Some(Left::Program)
                } else if depth >= MAX_DEPTH {
                    Some(Left::Deep)
                } else if disk.protected_folder(root, root_real, &child) {
                    Some(Left::Protected)
                } else {
                    None
                };
                match why {
                    None => folders.push((child, depth + 1)),
                    Some(why) => {
                        count(&mut scan.left, why);
                        if why == Left::Deep {
                            scan.complete = false;
                        }
                    }
                }
                continue;
            }
            let why = why_left(&name, facts.as_ref(), look.now).or_else(|| {
                disk.protected_folder(root, root_real, &child)
                    .then_some(Skip::Protected)
            });
            let facts = match (why, facts) {
                (None, Some(facts)) => facts,
                (why, _) => {
                    count(&mut scan.left, why.map_or(Left::Unreadable, left_of));
                    continue;
                }
            };
            if !path_fits(&child) {
                count(&mut scan.left, Left::Name);
            } else if is_shortcut(&name) {
                count(&mut scan.left, Left::Shortcut);
            } else if facts.size == 0 {
                count(&mut scan.left, Left::Empty);
            } else {
                let asked = kinds.is_empty()
                    || file_query::Kind::of_file(&name).is_some_and(|kind| kinds.contains(&kind));
                // A file found a second time is the same file, counted once.
                if asked && seen.insert(facts.id.clone()) {
                    scan.files.push(Candidate {
                        path: child,
                        was: facts.identity(),
                    });
                }
            }
        }
    }
    Ok(scan)
}

/// The SHA-256 of the file, or of its first `limit` bytes; None when it cannot be read or `stop` says so.
fn hash(path: &Path, limit: Option<u64>, stop: &dyn Fn() -> bool) -> Option<Hash> {
    let mut file = File::open(path).ok()?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut left = limit.unwrap_or(u64::MAX);
    while left > 0 {
        if stop() {
            return None;
        }
        let most = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        match file.read(&mut buffer[..most]) {
            Ok(0) => break,
            Ok(read) => {
                digest.update(&buffer[..read]);
                left -= read as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(digest.finalize().into())
}

/// Files of one size that hold the same bytes.
struct Set {
    size: u64,
    hash: Hash,
    files: Vec<Candidate>,
}

/// What a set could free: all of it but one file.
fn saving(size: u64, files: usize) -> u64 {
    size.saturating_mul(files.saturating_sub(1) as u64)
}

/// The bytes read so far, and what the bounds left out.
struct Reads<'a> {
    read: &'a dyn Fn(&Candidate, Option<u64>) -> Option<Hash>,
    stopped: &'a dyn Fn() -> bool,
    expired: &'a dyn Fn() -> bool,
    spent: u64,
    complete: bool,
    unreadable: usize,
}

impl Reads<'_> {
    /// The files of the group with the same hash (of the first `limit` bytes, or of all), as sets of two or more.
    fn split<'c>(
        &mut self,
        group: &[&'c Candidate],
        limit: Option<u64>,
    ) -> Vec<(Hash, Vec<&'c Candidate>)> {
        let cost = |file: &Candidate| limit.map_or(file.was.size, |most| file.was.size.min(most));
        let all: u64 = group.iter().map(|file| cost(file)).sum();
        // A group larger than what may still be read is left out whole; a smaller one after it may be looked at.
        if self.spent.saturating_add(all) > MAX_HASHED_BYTES {
            self.complete = false;
            return Vec::new();
        }
        let mut sets: Vec<(Hash, Vec<&'c Candidate>)> = Vec::new();
        for &file in group {
            if (self.stopped)() {
                return Vec::new();
            }
            if (self.expired)() {
                self.complete = false;
                return Vec::new();
            }
            self.spent += cost(file);
            let Some(hash) = (self.read)(file, limit) else {
                if (self.expired)() {
                    self.complete = false;
                    return Vec::new();
                }
                self.unreadable += 1;
                continue;
            };
            match sets.iter_mut().find(|(known, _)| *known == hash) {
                Some((_, files)) => files.push(file),
                None => sets.push((hash, vec![file])),
            }
        }
        sets.retain(|(_, files)| files.len() > 1);
        for (_, files) in &mut sets {
            files.sort_by(|a, b| a.path.cmp(&b.path));
        }
        sets
    }
}

/// The sets of files that hold the same bytes, the ones that would free the most first.
fn find_sets(candidates: &[Candidate], reads: &mut Reads) -> Result<Vec<Set>, Unread> {
    let mut by_size: HashMap<u64, Vec<&Candidate>> = HashMap::new();
    for file in candidates.iter().filter(|file| file.was.size > 0) {
        by_size.entry(file.was.size).or_default().push(file);
    }
    let mut groups: Vec<(u64, Vec<&Candidate>)> = by_size
        .into_iter()
        .filter(|(_, files)| files.len() > 1)
        .collect();
    groups.sort_by_key(|(size, files)| (Reverse(saving(*size, files.len())), Reverse(*size)));
    let mut sets = Vec::new();
    for (size, group) in groups {
        if (reads.stopped)() {
            return Err(Unread::Stopped);
        }
        // A file no longer than the first part is read whole at once.
        let parts = if size <= PARTIAL_BYTES {
            vec![group]
        } else {
            reads
                .split(&group, Some(PARTIAL_BYTES))
                .into_iter()
                .map(|(_, files)| files)
                .collect()
        };
        for part in parts {
            for (hash, files) in reads.split(&part, None) {
                sets.push(Set {
                    size,
                    hash,
                    files: files.into_iter().cloned().collect(),
                });
            }
        }
    }
    if (reads.stopped)() {
        return Err(Unread::Stopped);
    }
    sets.sort_by(|a, b| {
        saving(b.size, b.files.len())
            .cmp(&saving(a.size, a.files.len()))
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    Ok(sets)
}

patterns! {
    // What Windows and browsers add to the name of a copy: "report (2)", "report - Copy", "Copy of report".
    COPY_NAME = r"(?i)(?: - copy(?: \(\d+\))?| \(\d+\))$|^copy (?:\(\d+\) )?of ";
}

pub fn looks_like_copy(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => &name,
    };
    js::test(&COPY_NAME, stem)
}

/// Which file of the set stays: by default one not named as a copy, the oldest of those, then the one filed deepest,
/// then the shorter path; or the oldest, or the newest.
pub fn keeper_of(files: &[Candidate], keep: Keep) -> Option<usize> {
    let copy = |file: &Candidate| looks_like_copy(&file.path);
    let place = |a: &Candidate, b: &Candidate| {
        b.path
            .components()
            .count()
            .cmp(&a.path.components().count())
            .then_with(|| a.path.as_os_str().len().cmp(&b.path.as_os_str().len()))
            .then_with(|| a.path.cmp(&b.path))
    };
    let age = |a: &Candidate, b: &Candidate| a.was.modified.cmp(&b.was.modified);
    (0..files.len()).min_by(|&a, &b| {
        let (a, b) = (&files[a], &files[b]);
        match keep {
            Keep::Original => copy(a)
                .cmp(&copy(b))
                .then_with(|| age(a, b))
                .then_with(|| place(a, b)),
            Keep::Oldest => age(a, b)
                .then_with(|| copy(a).cmp(&copy(b)))
                .then_with(|| place(a, b)),
            Keep::Newest => age(b, a)
                .then_with(|| copy(a).cmp(&copy(b)))
                .then_with(|| place(a, b)),
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopySet {
    pub keeper: Candidate,
    pub remove: Vec<Candidate>,
    pub hash: Hash,
    pub size: u64,
}

/// Every file that would go and the one of each set that stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicatePlan {
    pub root: PathBuf,
    pub root_real: PathBuf,
    /// What the folder is called.
    pub name: String,
    pub request: Request,
    pub sets: Vec<CopySet>,
    pub removals: usize,
    pub bytes: u64,
    /// Files that are the same as one that stays and are left, being in other folders and not named as copies.
    pub elsewhere: usize,
    /// There are more copies than one plan takes.
    pub capped: bool,
    /// Not everything was looked at.
    pub partial: bool,
    pub left: BTreeMap<Left, usize>,
    pub unreadable: usize,
}

/// Looks for the copies of a folder and plans what would be removed. Changes nothing.
pub fn make_duplicate_plan(
    disk: &Disk,
    folder: &Folder,
    root_real: &Path,
    request: Request,
    look: &Look,
) -> Result<DuplicatePlan, Unread> {
    let root = &folder.path;
    // One time for the whole search: the walk and the reading of the files end together.
    let began = Instant::now();
    let expired = move || began.elapsed() > SEARCH_TIME;
    let scan = scan_for_copies(disk, root, root_real, &request.kinds, look, &expired)?;
    // A file is read only while its folder is still a folder of the searched one and it is still the file found.
    let read = |file: &Candidate, limit: Option<u64>| {
        let still = file
            .path
            .parent()
            .is_some_and(|parent| disk.folder_stays(root, root_real, parent))
            && same_file(disk.facts(&file.path).as_ref(), &file.was);
        if still {
            hash(&file.path, limit, &|| (look.stopped)() || expired())
        } else {
            None
        }
    };
    let mut reads = Reads {
        read: &read,
        stopped: look.stopped,
        expired: &expired,
        spent: 0,
        complete: true,
        unreadable: 0,
    };
    let sets = find_sets(&scan.files, &mut reads)?;
    let mut plan = DuplicatePlan {
        root: root.clone(),
        root_real: root_real.to_path_buf(),
        name: folder.name.clone(),
        sets: Vec::new(),
        removals: 0,
        bytes: 0,
        elsewhere: 0,
        capped: false,
        partial: !scan.complete || !reads.complete,
        left: scan.left,
        unreadable: reads.unreadable,
        request,
    };
    for set in sets {
        let Some(kept) = keeper_of(&set.files, plan.request.keep) else {
            continue;
        };
        let mut others = set.files;
        let keeper = others.remove(kept);
        let all = others.len();
        // Only copies by their name, or in the folder of the one that stays, unless all are asked for.
        let copies: Vec<Candidate> = others
            .into_iter()
            .filter(|file| {
                plan.request.all
                    || looks_like_copy(&file.path)
                    || file
                        .path
                        .parent()
                        .zip(keeper.path.parent())
                        .is_some_and(|(a, b)| same_path(a, b))
            })
            .collect();
        plan.elsewhere += all - copies.len();
        let room = MAX_REMOVALS.saturating_sub(plan.removals);
        plan.capped |= room < copies.len();
        let remove: Vec<Candidate> = copies.into_iter().take(room).collect();
        if remove.is_empty() {
            continue;
        }
        plan.removals += remove.len();
        plan.bytes += set.size * remove.len() as u64;
        plan.sets.push(CopySet {
            keeper,
            remove,
            hash: set.hash,
            size: set.size,
        });
    }
    Ok(plan)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removed {
    pub removed: usize,
    /// Not as they were found, or whose kept file was not: left where they are.
    pub changed: usize,
    /// Not taken by the Recycle Bin.
    pub failed: usize,
    pub bytes: u64,
    pub stopped_by: Option<Halt>,
}

/// Moves the copies of the plan to the Recycle Bin, one at a time: the file to go and the one that stays are read again
/// and looked at once more, and only after the last word is the file handed on.
pub fn remove_copies(
    disk: &Disk,
    plan: &DuplicatePlan,
    halted: &dyn Fn() -> Option<Halt>,
) -> Removed {
    let (root, root_real) = (&plan.root, &plan.root_real);
    let still = |file: &Candidate| same_file(disk.facts(&file.path).as_ref(), &file.was);
    let in_folder = |file: &Candidate| {
        file.path
            .parent()
            .is_some_and(|parent| disk.folder_stays(root, root_real, parent))
    };
    let stop = || halted().is_some();
    let read = |file: &Candidate| {
        if in_folder(file) && still(file) {
            hash(&file.path, None, &stop)
        } else {
            None
        }
    };
    let interrupted = |done: &mut Removed| {
        done.stopped_by = halted();
        done.stopped_by.is_some()
    };
    let mut done = Removed::default();
    for set in &plan.sets {
        for extra in &set.remove {
            if interrupted(&mut done) {
                return done;
            }
            // Never the file that stays, whatever the plan says.
            if extra.was.id == set.keeper.was.id || same_path(&extra.path, &set.keeper.path) {
                done.changed += 1;
                continue;
            }
            let gone = read(extra);
            if interrupted(&mut done) {
                return done;
            }
            let kept = if gone == Some(set.hash) {
                read(&set.keeper)
            } else {
                None
            };
            if interrupted(&mut done) {
                return done;
            }
            // The folders and the files as they are now, after the long reads.
            if gone != Some(set.hash)
                || kept != Some(set.hash)
                || !in_folder(extra)
                || !in_folder(&set.keeper)
                || !still(&set.keeper)
                || !still(extra)
            {
                done.changed += 1;
                continue;
            }
            // The last word, and the call right after it.
            if interrupted(&mut done) {
                return done;
            }
            if disk.platform.recycle_file(&extra.path).is_err() || disk.facts(&extra.path).is_some()
            {
                done.failed += 1;
                continue;
            }
            done.removed += 1;
            done.bytes += set.size;
        }
    }
    done
}
