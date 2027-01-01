//! What the new name of a file is made of, which files are renamed, and the plan that renames them
//! (`changes/rename.ts`, `renamePlan.ts`, `shared/hive/tools/fileRename.ts`). The ending of a name (its extension) is
//! never changed but in case, and a name that Windows would refuse, take for another or show as another is never made.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use fancy_regex::{NoExpand, Regex};
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::disk::{Disk, Facts};
use super::journal::{Asked, DoneBefore};
use super::names::{child_path, is_name, is_temporary, split_name};
use super::organize::why_left;
use super::{FilePlan, Look, MAX_LOOKED, MAX_MOVES, PlanKind, PlanMove, Skip, Unread};
use crate::commands::Zone;
use crate::file_query::{self, fold};
use crate::file_search::Folder;
use crate::text::{is_hidden, is_js_space};

const MAX_STEPS: usize = 8;
/// The most of a word that a step puts into a name or looks for in one, as JavaScript counts its letters.
const MAX_STEP_TEXT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Lower,
    Upper,
    Title,
}

/// What a run of spaces becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spaces {
    Underscore,
    Hyphen,
    Removed,
}

/// One change to the names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Replace {
        find: String,
        with: String,
    },
    Prefix(String),
    Suffix(String),
    Number {
        start: u64,
        digits: usize,
        name: Option<String>,
        by_date: bool,
    },
    Case(Case),
    Spaces(Spaces),
    Date {
        at_end: bool,
    },
}

/// Which files are renamed: of one of the kinds or extensions (none: any) and with one of the words (none: any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub kinds: Vec<file_query::Kind>,
    pub extensions: Vec<String>,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub selection: Selection,
    pub steps: Vec<Step>,
    /// The same words asked again are known by it, and none of them are kept.
    pub digest: String,
}

/// Nothing that cannot be seen.
fn seen(text: &str) -> bool {
    !text.chars().any(|c| c.is_control() || is_hidden(c))
}

/// A text that can be a part of a name.
fn piece(value: &Value, min: usize) -> Option<String> {
    let text = value.as_str()?;
    let fits = (min..=MAX_STEP_TEXT).contains(&text.encode_utf16().count())
        && seen(text)
        && is_name(&format!("a{text}a"));
    fits.then(|| text.to_string())
}

fn step(value: &Value) -> Option<Step> {
    Some(match value["op"].as_str()? {
        "replace" => {
            let find = value["find"].as_str().filter(|text| {
                (1..=MAX_STEP_TEXT).contains(&text.encode_utf16().count()) && seen(text)
            })?;
            Step::Replace {
                find: find.to_string(),
                with: piece(&value["with"], 0)?,
            }
        }
        "prefix" => Step::Prefix(piece(&value["text"], 1)?),
        "suffix" => Step::Suffix(piece(&value["text"], 1)?),
        "number" => {
            let digits = value["digits"].as_u64().filter(|n| (1..=6).contains(n))?;
            Step::Number {
                start: value["start"].as_u64().filter(|&n| n <= 999_999)?,
                digits: usize::try_from(digits).ok()?,
                name: match &value["name"] {
                    Value::Null => None,
                    name => Some(piece(name, 1)?),
                },
                by_date: match value["order"].as_str()? {
                    "name" => false,
                    "date" => true,
                    _ => return None,
                },
            }
        }
        "case" => Step::Case(match value["to"].as_str()? {
            "lower" => Case::Lower,
            "upper" => Case::Upper,
            "title" => Case::Title,
            _ => return None,
        }),
        "spaces" => Step::Spaces(match value["to"].as_str()? {
            "underscore" => Spaces::Underscore,
            "hyphen" => Spaces::Hyphen,
            "none" => Spaces::Removed,
            _ => return None,
        }),
        "date" => Step::Date {
            at_end: match value["at"].as_str()? {
                "start" => false,
                "end" => true,
                _ => return None,
            },
        },
        _ => return None,
    })
}

fn strings(value: &Value, most: usize) -> Option<Vec<String>> {
    let items = value.as_array().filter(|items| items.len() <= most)?;
    items
        .iter()
        .map(|item| item.as_str().map(str::to_string))
        .collect()
}

/// A digest of which files and of the steps.
fn digest(selection: &Selection, slots: &Value) -> String {
    let mut kinds = strings(&slots["selection"]["kinds"], 8).unwrap_or_default();
    kinds.sort();
    let mut extensions = selection.extensions.clone();
    extensions.sort();
    let mut words: Vec<String> = selection.words.iter().map(|word| fold(word)).collect();
    words.sort();
    let text = json!([kinds, extensions, words, slots["steps"]]).to_string();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Request {
    /// The request of a command's slots, held to the app's bounds whoever made it (`RenameRequestSchema`).
    pub fn read(slots: &Value) -> Option<Self> {
        let chosen = &slots["selection"];
        let kinds = strings(&chosen["kinds"], 8)?
            .iter()
            .map(|name| file_query::Kind::named(name))
            .collect::<Option<Vec<_>>>()?;
        let extensions = strings(&chosen["extensions"], 8)?;
        let words = strings(&chosen["words"], 3)?;
        let extensions_fit = extensions.iter().all(|extension| {
            (1..=10).contains(&extension.len())
                && extension
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
        let words_fit = words
            .iter()
            .all(|word| (1..=40).contains(&word.encode_utf16().count()) && seen(word));
        if !extensions_fit || !words_fit {
            return None;
        }
        let steps = slots["steps"]
            .as_array()?
            .iter()
            .map(step)
            .collect::<Option<Vec<_>>>()?;
        let numberings = steps
            .iter()
            .filter(|step| matches!(step, Step::Number { .. }))
            .count();
        if !(1..=MAX_STEPS).contains(&steps.len()) || numberings > 1 {
            return None;
        }
        let selection = Selection {
            kinds,
            extensions,
            words,
        };
        let digest = digest(&selection, slots);
        Some(Self {
            selection,
            steps,
            digest,
        })
    }
}

/// Every place where `find` is, whatever its case, is `with` as it is written: `find` is no pattern.
fn replaced(stem: &str, find: &str, with: &str) -> String {
    let Ok(pattern) = Regex::new(&format!("(?i){}", fancy_regex::escape(find))) else {
        return stem.to_string();
    };
    pattern
        .try_replacen(stem, 0, NoExpand(with))
        .map_or_else(|_| stem.to_string(), |done| done.into_owned())
}

/// Letters, their marks and numbers make a word.
fn in_words(c: char) -> bool {
    let category = CodePointMapData::<GeneralCategory>::new().get(c);
    GeneralCategoryGroup::Letter.contains(category)
        || GeneralCategoryGroup::Mark.contains(category)
        || GeneralCategoryGroup::Number.contains(category)
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase()),
        None => String::new(),
    }
}

/// Each word with a capital letter at its start and small letters after it.
fn titled(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if !in_words(c) {
            out.push_str(&capitalized(&text[start..at]));
            out.push(c);
            start = at + c.len_utf8();
        }
    }
    out.push_str(&capitalized(&text[start..]));
    out
}

fn cased(text: &str, to: Case) -> String {
    match to {
        Case::Lower => text.to_lowercase(),
        Case::Upper => text.to_uppercase(),
        Case::Title => titled(text),
    }
}

/// Each run of spaces as one character, or none.
fn respaced(text: &str, to: Spaces) -> String {
    let by = match to {
        Spaces::Underscore => "_",
        Spaces::Hyphen => "-",
        Spaces::Removed => "",
    };
    let mut out = String::with_capacity(text.len());
    let mut blank = false;
    for c in text.chars() {
        if is_js_space(c) {
            if !blank {
                out.push_str(by);
            }
            blank = true;
        } else {
            out.push(c);
            blank = false;
        }
    }
    out
}

/// The name that the steps make of `name`: they are put on what is before the extension; only a change of case reaches
/// the extension, and then only in case. `index` is the file's place in the order of a numbering.
pub fn new_name(name: &str, steps: &[Step], index: u64, modified: i64, zone: &dyn Zone) -> String {
    let (stem, extension) = split_name(name);
    let (mut stem, mut extension) = (stem.to_string(), extension.to_string());
    for step in steps {
        match step {
            Step::Replace { find, with } => stem = replaced(&stem, find, with),
            Step::Prefix(text) => stem = format!("{text}{stem}"),
            Step::Suffix(text) => stem.push_str(text),
            Step::Number {
                start,
                digits,
                name,
                ..
            } => {
                let number = format!("{:0width$}", start + index, width = *digits);
                stem = format!("{} {number}", name.as_deref().unwrap_or(&stem));
            }
            Step::Case(to) => {
                stem = cased(&stem, *to);
                if *to != Case::Title {
                    extension = cased(&extension, *to);
                }
            }
            Step::Spaces(to) => stem = respaced(&stem, *to),
            Step::Date { at_end } => {
                let day = zone.local(modified).format("%Y-%m-%d").to_string();
                stem = if *at_end {
                    format!("{stem} {day}")
                } else {
                    format!("{day} {stem}")
                };
            }
        }
    }
    format!("{stem}{extension}")
}

/// Whether the selection takes the file.
pub fn in_selection(name: &str, selection: &Selection) -> bool {
    if !selection.kinds.is_empty() || !selection.extensions.is_empty() {
        let by_kind =
            file_query::Kind::of_file(name).is_some_and(|kind| selection.kinds.contains(&kind));
        let by_extension = file_query::extension_of(name).is_some_and(|extension| {
            selection
                .extensions
                .iter()
                .any(|known| extension[1..] == *known)
        });
        if !by_kind && !by_extension {
            return false;
        }
    }
    let folded = fold(name);
    selection.words.is_empty()
        || selection
            .words
            .iter()
            .any(|word| folded.contains(&fold(word)))
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Token {
    Blank(char),
    Sign(u32),
    /// By its value: the length without leading zeros, then the digits.
    Number(usize, String),
    Letter(char),
}

/// Names in the order that a person puts them ("IMG_2" before "IMG_10"), whatever their case.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameKey(Vec<Token>, String);

/// The rank of punctuation, as the collation of English orders it, before digits and letters.
fn sign_rank(c: char) -> u32 {
    const ORDER: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    ORDER
        .find(c)
        .map_or_else(|| 1000 + u32::from(c), |at| at as u32)
}

pub fn name_key(name: &str) -> NameKey {
    let mut tokens = Vec::new();
    let mut digits = String::new();
    let number = |tokens: &mut Vec<Token>, digits: &mut String| {
        if !digits.is_empty() {
            let value = digits.trim_start_matches('0');
            tokens.push(Token::Number(value.len(), value.to_string()));
            digits.clear();
        }
    };
    for c in fold(name).chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        number(&mut tokens, &mut digits);
        tokens.push(if is_js_space(c) {
            Token::Blank(c)
        } else if c.is_alphabetic() {
            Token::Letter(c)
        } else {
            Token::Sign(sign_rank(c))
        });
    }
    number(&mut tokens, &mut digits);
    NameKey(tokens, name.to_string())
}

/// Why the name that the steps made cannot be used, if it cannot. `taken` counts the names of the folder in lower case;
/// `claimed` has the new names given already.
fn why_not(
    name: &str,
    renamed: &str,
    taken: &HashMap<String, usize>,
    claimed: &HashSet<String>,
) -> Option<Skip> {
    // No name that begins with a space, holds what cannot be seen, or is taken for a half-written or hidden file.
    if renamed.starts_with(' ') || renamed.chars().any(is_hidden) || is_temporary(renamed) {
        return Some(Skip::Name);
    }
    // The ending is what a file is opened with: never changed but in case.
    if split_name(renamed).1.to_lowercase() != split_name(name).1.to_lowercase() {
        return Some(Skip::Extension);
    }
    let lower = renamed.to_lowercase();
    // Another thing of the folder has that name (one to be renamed too: which came first would matter), or another file
    // takes it. The file's own name in other letters is the file itself.
    let own = usize::from(lower == name.to_lowercase());
    (taken.get(&lower).copied().unwrap_or(0) > own || claimed.contains(&lower))
        .then_some(Skip::Taken)
}

/// The plan that renames the files of `folder`, which really is at `root_real`, after what earlier parts of it did.
/// Changes nothing.
pub fn make_rename_plan(
    disk: &Disk,
    folder: &Folder,
    root_real: &Path,
    request: &Request,
    done: &DoneBefore,
    look: &Look,
) -> Result<FilePlan, Unread> {
    let root = &folder.path;
    let names = disk.names(root).ok_or(Unread::Unreadable)?;
    let mut taken: HashMap<String, usize> = HashMap::new();
    for name in &names {
        *taken.entry(name.to_lowercase()).or_default() += 1;
    }
    // A numbering goes on after the earlier parts. A move that was only planned was made when the file under the name
    // that it was to give is its file (the name as the folder spells it).
    let mut start = done.next;
    let spelled: HashSet<&str> = names.iter().map(String::as_str).collect();
    for (name, (id, pending)) in &done.names {
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        let Some(pending) = *pending else { continue };
        if pending > start
            && spelled.contains(name.as_str())
            && disk
                .facts(&root.join(name))
                .is_some_and(|facts| facts.id == *id)
        {
            start = pending;
        }
    }
    let mut left = BTreeMap::new();
    let mut chosen: Vec<(String, Facts)> = Vec::new();
    // What is looked at on the disk is counted in the names that the selection takes: the others cost nothing.
    let mut checked = 0;
    let mut capped = false;
    let mut sorted = names.clone();
    sorted.sort_by_cached_key(|name| name_key(name));
    for name in sorted {
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        if !in_selection(&name, &request.selection) {
            continue;
        }
        let given = done.names.get(&name);
        if given.is_none() && checked >= MAX_LOOKED {
            capped = true;
            break;
        }
        let facts = disk.facts(&root.join(&name));
        // A file that was renamed is known by its identity.
        if facts.as_ref().is_some_and(|facts| {
            done.ids.contains(&facts.id) || given.is_some_and(|(id, _)| *id == facts.id)
        }) {
            *left.entry(Skip::Done).or_default() += 1;
            continue;
        }
        if checked >= MAX_LOOKED {
            capped = true;
            break;
        }
        checked += 1;
        let path = root.join(&name);
        let why = why_left(&name, facts.as_ref(), look.now).or_else(|| {
            disk.protected_folder(root, root_real, &path)
                .then_some(Skip::Protected)
        });
        match (why, facts) {
            (None, Some(facts)) => chosen.push((name, facts)),
            (why, _) => *left.entry(why.unwrap_or(Skip::Unreadable)).or_default() += 1,
        }
    }
    let numbering = request.steps.iter().find_map(|step| match step {
        Step::Number { by_date, .. } => Some(*by_date),
        _ => None,
    });
    let by_date = numbering == Some(true);
    chosen.sort_by_cached_key(|(name, facts)| (by_date.then_some(facts.modified), name_key(name)));
    let mut claimed = HashSet::new();
    let mut moves = Vec::new();
    let mut next = start;
    for (index, (name, facts)) in (start..).zip(chosen) {
        if (look.stopped)() {
            return Err(Unread::Stopped);
        }
        if moves.len() >= MAX_MOVES {
            capped = true;
            break;
        }
        let renamed = new_name(&name, &request.steps, index, facts.modified, look.zone);
        if renamed == name {
            *left.entry(Skip::Unchanged).or_default() += 1;
            continue;
        }
        let why = why_not(&name, &renamed, &taken, &claimed);
        let to = if why.is_none() {
            child_path(root, &renamed)
        } else {
            None
        };
        let Some(to) = to else {
            *left.entry(why.unwrap_or(Skip::Name)).or_default() += 1;
            continue;
        };
        claimed.insert(renamed.to_lowercase());
        next = index + 1;
        moves.push(PlanMove {
            from: root.join(&name),
            to,
            folder: Vec::new(),
            was: facts.identity(),
            after: numbering.map(|_| next),
        });
    }
    Ok(FilePlan {
        kind: PlanKind::Rename,
        strategy: None,
        steps: request.steps.clone(),
        asked: Some(Asked {
            request: request.digest.clone(),
            next,
        }),
        root: root.clone(),
        root_real: root_real.to_path_buf(),
        name: folder.name.clone(),
        moves,
        folders: Vec::new(),
        skipped: left,
        capped,
    })
}
