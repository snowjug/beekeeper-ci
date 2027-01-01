//! Sorting the files of a folder into folders of it (`changes/organize.ts`, `plan.ts`, `survey.ts`, `suggest.ts`, and
//! the user's rules of `downloadRules.ts`). Only the files directly in the folder are sorted, and nothing leaves it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::disk::{Disk, EntryKind, Facts, real_path};
use super::names::{child_path, is_name, is_temporary, unique_name};
use super::{FilePlan, Look, MAX_LOOKED, MAX_MOVES, PlanFolder, PlanKind, PlanMove, Skip, Unread};
use crate::commands::Zone;
use crate::file_query::{self, fold};
use crate::file_search::Folder;
use crate::text::{is_hidden, is_js_space, js_trim};

/// A file that changed this recently may still be being written.
pub const RECENT_MS: i64 = 60_000;
/// The folder of the files of no known kind.
const OTHER: &str = "Other";
const MAX_RULES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Kind,
    Month,
    KindAndMonth,
    Rules,
}

impl Strategy {
    /// As a command's slot names it.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "kind" => Self::Kind,
            "month" => Self::Month,
            "kind-and-month" => Self::KindAndMonth,
            "rules" => Self::Rules,
            _ => return None,
        })
    }

    /// How it is said to the user.
    pub fn words(self) -> &'static str {
        match self {
            Self::Kind => "by kind of file",
            Self::Month => "by month",
            Self::KindAndMonth => "by kind of file and month",
            Self::Rules => "by your rules, then by kind of file",
        }
    }
}

/// A rule of the user for sorting Downloads: which files go to which folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub folder: String,
    /// Without the dot, in lower case; none: any.
    pub extensions: Vec<String>,
    /// Words of which one is in the name; none: any.
    pub contains: Vec<String>,
}

/// Whether a text can be the name of the folder of a rule, and is shown as it is (`folderProblem`).
fn rule_folder_name(name: &str) -> bool {
    is_name(name)
        && name.encode_utf16().count() <= 60
        && !name.starts_with('.')
        && js_trim(name) == name
        && !name.contains("  ")
        && !name
            .chars()
            .any(|c| c.is_control() || is_hidden(c) || (c != ' ' && is_js_space(c)))
}

fn rule_of(value: &Value) -> Option<Rule> {
    let folder = js_trim(value["folder"].as_str()?);
    let list = |name: &str| -> Option<Vec<String>> {
        match &value[name] {
            Value::Null => Some(Vec::new()),
            Value::Array(items) => items
                .iter()
                .map(|item| item.as_str().map(|text| js_trim(text).to_string()))
                .collect(),
            _ => None,
        }
    };
    let extensions: Vec<String> = list("extensions")?
        .iter()
        .map(|extension| extension.to_lowercase())
        .collect();
    let contains = list("nameContains")?;
    let extensions_fit = extensions.len() <= 10
        && extensions.iter().all(|extension| {
            (1..=10).contains(&extension.len())
                && extension
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    let words_fit = contains.len() <= 5
        && contains.iter().all(|word| {
            (1..=40).contains(&word.encode_utf16().count())
                && !word.chars().any(|c| c.is_ascii_control())
        });
    // A rule that says nothing of the files would send every file.
    let says = !extensions.is_empty() || !contains.is_empty();
    (rule_folder_name(folder) && extensions_fit && words_fit && says).then(|| Rule {
        folder: folder.to_string(),
        extensions,
        contains,
    })
}

/// The rules of Settings > Tools, each checked again: one that cannot name a folder, or says nothing of the files, is
/// left out.
pub fn rules_of(tools: &Value) -> Vec<Rule> {
    tools["downloadRules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(rule_of)
        .take(MAX_RULES)
        .collect()
}

/// The folder that the first rule that the file fits sends it to.
pub fn rule_folder<'r>(name: &str, rules: &'r [Rule]) -> Option<&'r str> {
    let extension = file_query::extension_of(name);
    let extension = extension.as_deref().map(|extension| &extension[1..]);
    let folded = fold(name);
    rules
        .iter()
        .find(|rule| {
            let kind = rule.extensions.is_empty()
                || extension.is_some_and(|extension| {
                    rule.extensions.iter().any(|known| known == extension)
                });
            let words = rule.contains.is_empty()
                || rule
                    .contains
                    .iter()
                    .any(|word| folded.contains(&fold(word)));
            (!rule.extensions.is_empty() || !rule.contains.is_empty()) && kind && words
        })
        .map(|rule| rule.folder.as_str())
}

fn kind_name(kind: file_query::Kind) -> &'static str {
    match kind {
        file_query::Kind::Document => "Documents",
        file_query::Kind::Spreadsheet => "Spreadsheets",
        file_query::Kind::Presentation => "Presentations",
        file_query::Kind::Image => "Images",
        file_query::Kind::Video => "Videos",
        file_query::Kind::Audio => "Audio",
        file_query::Kind::Archive => "Archives",
        file_query::Kind::Installer => "Installers",
    }
}

/// A folder is never given the name of the folder that is sorted (that would put `Documents` in `Documents`).
fn apart(folder: &str, root_name: &str) -> String {
    if folder.to_lowercase() == root_name.to_lowercase() {
        format!("{folder} (sorted)")
    } else {
        folder.to_string()
    }
}

/// `2026-11`, in the time zone of the PC.
fn month_folder(zone: &dyn Zone, modified: i64) -> String {
    zone.local(modified).format("%Y-%m").to_string()
}

/// What files are sorted by.
#[derive(Clone, Copy)]
pub struct Sorting<'a> {
    pub strategy: Strategy,
    /// The name of the directory that is sorted.
    pub root_name: &'a str,
    pub rules: &'a [Rule],
}

impl Sorting<'_> {
    /// The folders, from the sorted folder inwards, that a file goes into.
    pub fn bucket_of(&self, name: &str, modified: i64, zone: &dyn Zone) -> Vec<String> {
        let kind = || {
            apart(
                file_query::Kind::of_file(name).map_or(OTHER, kind_name),
                self.root_name,
            )
        };
        match self.strategy {
            Strategy::Kind => vec![kind()],
            Strategy::Month => vec![month_folder(zone, modified)],
            Strategy::KindAndMonth => vec![kind(), month_folder(zone, modified)],
            Strategy::Rules => vec![
                rule_folder(name, self.rules)
                    .map_or_else(kind, |ruled| apart(ruled, self.root_name)),
            ],
        }
    }
}

/// Why a thing in the folder is left where it is, or None when it may be changed.
pub fn why_left(name: &str, facts: Option<&Facts>, now: i64) -> Option<Skip> {
    let Some(facts) = facts.filter(|facts| !facts.id.is_empty()) else {
        return Some(Skip::Unreadable);
    };
    Some(match facts.kind {
        EntryKind::Folder => Skip::Folder,
        EntryKind::Other => Skip::Link,
        EntryKind::File if name.starts_with('.') || name.starts_with("~$") || facts.hidden => {
            Skip::Hidden
        }
        EntryKind::File if is_temporary(name) => Skip::Downloading,
        EntryKind::File if facts.placeholder => Skip::Placeholder,
        EntryKind::File if facts.links > 1 => Skip::Linked,
        EntryKind::File if now - facts.modified < RECENT_MS => Skip::Recent,
        EntryKind::File if !is_name(name) => Skip::Name,
        EntryKind::File => return None,
    })
}

/// What the folder holds that may be changed, and why the rest is left.
pub struct Scan {
    pub files: Vec<(String, Facts)>,
    pub left: BTreeMap<Skip, usize>,
    /// The folder has more than one look takes.
    pub more: bool,
}

/// The one look at a folder that a plan and a suggestion are made of.
pub fn scan_folder(disk: &Disk, root: &Path, look: &Look) -> Result<Scan, Unread> {
    let mut names = disk.names(root).ok_or(Unread::Unreadable)?;
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    let more = names.len() > MAX_LOOKED;
    names.truncate(MAX_LOOKED);
    let mut scan = Scan {
        files: Vec::new(),
        left: BTreeMap::new(),
        more,
    };
    let root_real = real_path(root).unwrap_or_else(|| root.to_path_buf());
    for name in names {
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        let path = root.join(&name);
        let facts = disk.facts(&path);
        let why = why_left(&name, facts.as_ref(), look.now).or_else(|| {
            disk.protected_folder(root, &root_real, &path)
                .then_some(Skip::Protected)
        });
        match (why, facts) {
            (None, Some(facts)) => scan.files.push((name, facts)),
            (why, _) => {
                *scan
                    .left
                    .entry(why.unwrap_or(Skip::Unreadable))
                    .or_default() += 1
            }
        }
    }
    Ok(scan)
}

/// A folder that files would go to.
struct Place {
    exists: bool,
    /// It can hold files: a folder that is there, or one that is not and will be made.
    usable: bool,
    /// It cannot because it is hidden or only in the cloud.
    unseen: bool,
    /// What is in it, in lower case.
    taken: HashSet<String>,
}

fn folder_path(root: &Path, parts: &[String]) -> Option<PathBuf> {
    parts
        .iter()
        .try_fold(root.to_path_buf(), |path, part| child_path(&path, part))
}

fn key(parts: &[String]) -> String {
    parts.join("/").to_lowercase()
}

fn look_at(disk: &Disk, root: &Path, root_real: &Path, parts: &[String]) -> Place {
    let mut place = Place {
        exists: false,
        usable: false,
        unseen: false,
        taken: HashSet::new(),
    };
    let Some(path) = folder_path(root, parts) else {
        return place;
    };
    match disk.facts(&path) {
        Some(facts) => {
            // Files go only into a plain folder of the sorted one, in sight and on this PC, and it is read only then.
            place.exists = true;
            place.unseen = facts.kind == EntryKind::Folder && (facts.hidden || facts.placeholder);
            if facts.kind == EntryKind::Folder
                && !place.unseen
                && disk.folder_stays_inside(root, root_real, &path, true)
                && let Some(names) = disk.names(&path)
            {
                place.usable = true;
                place.taken = names.iter().map(|name| name.to_lowercase()).collect();
            }
        }
        // One that is not there is not made in a protected place either.
        None => place.usable = !disk.protected_folder(root, root_real, &path),
    }
    place
}

/// The plan that sorts the files of `folder`, which really is at `root_real`. Changes nothing.
pub fn make_organize_plan(
    disk: &Disk,
    folder: &Folder,
    root_real: &Path,
    sorting: &Sorting,
    look: &Look,
) -> Result<FilePlan, Unread> {
    let root = &folder.path;
    let scan = scan_folder(disk, root, look)?;
    let mut left = scan.left;
    // A folder that two rules spell in two ways is one folder, under the spelling met first.
    let mut spelled: HashMap<String, String> = HashMap::new();
    let mut places: HashMap<String, Place> = HashMap::new();
    let mut moves = Vec::new();
    let mut counts: Vec<(Vec<String>, usize)> = Vec::new();
    let mut capped = scan.more;
    for (name, facts) in scan.files {
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        if moves.len() >= MAX_MOVES {
            capped = true;
            break;
        }
        let bucket: Vec<String> = sorting
            .bucket_of(&name, facts.modified, look.zone)
            .into_iter()
            .map(|part| spelled.entry(part.to_lowercase()).or_insert(part).clone())
            .collect();
        // The folder of the first name, then the one in it: a folder that is a file or a link holds nothing.
        let (mut usable, mut unseen) = (true, false);
        for depth in 1..=bucket.len() {
            let parts = &bucket[..depth];
            let place = places
                .entry(key(parts))
                .or_insert_with(|| look_at(disk, root, root_real, parts));
            (usable, unseen) = (place.usable, place.unseen);
            if !usable {
                break;
            }
        }
        let destination = if usable {
            folder_path(root, &bucket)
        } else {
            None
        };
        let (Some(destination), Some(place)) = (destination, places.get_mut(&key(&bucket))) else {
            let why = if usable {
                Skip::Name
            } else if unseen {
                Skip::HiddenPlace
            } else {
                Skip::Place
            };
            *left.entry(why).or_default() += 1;
            continue;
        };
        let free = unique_name(&name, &place.taken)
            .and_then(|free| child_path(&destination, &free).map(|to| (free, to)));
        let Some((free, to)) = free else {
            *left.entry(Skip::Name).or_default() += 1;
            continue;
        };
        place.taken.insert(free.to_lowercase());
        match counts.iter_mut().find(|(parts, _)| *parts == bucket) {
            Some((_, count)) => *count += 1,
            None => counts.push((bucket.clone(), 1)),
        }
        moves.push(PlanMove {
            from: root.join(&name),
            to,
            folder: bucket,
            was: facts.identity(),
            after: None,
        });
    }
    let folders = counts
        .into_iter()
        .map(|(parts, count)| PlanFolder {
            exists: places.get(&key(&parts)).is_some_and(|place| place.exists),
            parts,
            count,
        })
        .collect();
    Ok(FilePlan {
        kind: PlanKind::Organize,
        strategy: Some(sorting.strategy),
        steps: Vec::new(),
        asked: None,
        root: root.clone(),
        root_real: root_real.to_path_buf(),
        name: folder.name.clone(),
        moves,
        folders,
        skipped: left,
        capped,
    })
}

/// The folders that files would go into, each with how many, the fullest first.
pub type Counts = Vec<(Vec<String>, usize)>;

/// What a folder holds, as each way of sorting would see it.
pub struct Survey {
    pub files: usize,
    pub left: BTreeMap<Skip, usize>,
    pub ways: Vec<(Strategy, Counts)>,
    /// How many files a rule of the user places.
    pub ruled: usize,
    /// One sorting does not move all of them, or not all of the folder was looked at.
    pub capped: bool,
}

fn folder_counts(buckets: impl Iterator<Item = Vec<String>>) -> Counts {
    let mut counts: Vec<(String, Vec<String>, usize)> = Vec::new();
    for parts in buckets {
        let folder = key(&parts);
        match counts.iter_mut().find(|(known, ..)| *known == folder) {
            Some((.., count)) => *count += 1,
            None => counts.push((folder, parts, 1)),
        }
    }
    counts.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    counts
        .into_iter()
        .map(|(_, parts, count)| (parts, count))
        .collect()
}

/// Looks at the folder once for a suggestion: the rules of `sorting` are a way only where there are some (`sorting`'s
/// strategy is not used). Changes nothing.
pub fn survey(disk: &Disk, root: &Path, sorting: Sorting, look: &Look) -> Result<Survey, Unread> {
    let scan = scan_folder(disk, root, look)?;
    let with_rules: &[Strategy] = &[
        Strategy::Rules,
        Strategy::Kind,
        Strategy::Month,
        Strategy::KindAndMonth,
    ];
    let uses_rules = !sorting.rules.is_empty();
    let strategies = &with_rules[usize::from(!uses_rules)..];
    let ways = strategies
        .iter()
        .map(|&strategy| {
            let by = Sorting {
                strategy,
                ..sorting
            };
            let buckets = scan
                .files
                .iter()
                .map(|(name, facts)| by.bucket_of(name, facts.modified, look.zone));
            (strategy, folder_counts(buckets))
        })
        .collect();
    let ruled = scan
        .files
        .iter()
        .filter(|(name, _)| rule_folder(name, sorting.rules).is_some())
        .count();
    Ok(Survey {
        files: scan.files.len(),
        ruled,
        capped: scan.more || scan.files.len() > MAX_MOVES,
        ways,
        left: scan.left,
    })
}

/// The way of sorting to suggest, by a table of rules and no model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Suggestion {
    /// The user's rules place some of the files.
    Rules { placed: usize },
    /// Every way would put all the files into one folder.
    OnePlace,
    /// All of one kind: only the month tells them apart.
    OneKind { folder: String, months: usize },
    /// Most of one kind, over several months.
    MostlyOneKind {
        folder: String,
        count: usize,
        months: usize,
    },
    /// Many files, of several kinds, over many months.
    Many { kinds: usize, months: usize },
    /// Of several kinds.
    Kinds { kinds: usize },
}

impl Suggestion {
    pub fn strategy(&self) -> Option<Strategy> {
        match self {
            Self::Rules { .. } => Some(Strategy::Rules),
            Self::OnePlace => None,
            Self::OneKind { .. } | Self::MostlyOneKind { .. } => Some(Strategy::Month),
            Self::Many { .. } => Some(Strategy::KindAndMonth),
            Self::Kinds { .. } => Some(Strategy::Kind),
        }
    }
}

pub fn suggest_way(survey: &Survey) -> Suggestion {
    if survey.ruled > 0 {
        return Suggestion::Rules {
            placed: survey.ruled,
        };
    }
    let way = |strategy: Strategy| {
        survey
            .ways
            .iter()
            .find(|(candidate, _)| *candidate == strategy)
            .map(|(_, folders)| folders.as_slice())
            .unwrap_or_default()
    };
    let kinds = way(Strategy::Kind);
    let months = way(Strategy::Month).len();
    if kinds.len() <= 1 && months <= 1 {
        return Suggestion::OnePlace;
    }
    let Some((parts, top)) = kinds.first() else {
        return Suggestion::Kinds { kinds: 0 };
    };
    let folder = parts.join("/");
    if kinds.len() == 1 {
        return Suggestion::OneKind { folder, months };
    }
    // One kind holds four of five files or more, and they span three months or more.
    if top * 5 >= survey.files * 4 && months >= 3 {
        return Suggestion::MostlyOneKind {
            folder,
            count: *top,
            months,
        };
    }
    if survey.files >= 100 && months >= 6 && kinds.len() >= 3 {
        return Suggestion::Many {
            kinds: kinds.len(),
            months,
        };
    }
    Suggestion::Kinds { kinds: kinds.len() }
}
