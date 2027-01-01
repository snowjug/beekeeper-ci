//! Sorting, renaming and putting back the files of the user's folders, and finding copies of files
//! (`main/hive/tools/files`): a plan is made and shown first, nothing changes until a yes, each file is looked at again
//! right before it is touched, nothing is ever replaced or deleted, and a record is kept so that a change can be taken
//! back.

pub mod apply;
pub mod disk;
pub mod duplicates;
pub mod journal;
pub mod names;
pub mod organize;
pub mod rename;

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::commands::Zone;
use disk::Identity;
use organize::Strategy;
use rename::Step;

/// The most that one plan moves.
pub const MAX_MOVES: usize = 500;
/// The most entries of a folder that one plan looks at.
pub const MAX_LOOKED: usize = 5000;

/// Why a change under way goes no further.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// Esc, "stop" or Cancel.
    Stop,
    /// Read-only mode, or the switch or the permission turned off.
    Hold,
}

/// Why a folder could not be looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    Stopped,
    Unreadable,
}

/// When a folder is looked at, by whose clock, and what ends the look.
pub struct Look<'a> {
    pub zone: &'a dyn Zone,
    pub now: i64,
    pub stopped: &'a dyn Fn() -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    Organize,
    Rename,
}

impl PlanKind {
    /// As commands and the record name it.
    pub fn name(self) -> &'static str {
        match self {
            PlanKind::Organize => "organize",
            PlanKind::Rename => "rename",
        }
    }
}

/// Why a thing in the folder is left where it is; in the order that they are said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Skip {
    Folder,
    Link,
    Hidden,
    Placeholder,
    Downloading,
    Recent,
    Linked,
    /// Beekeeper's own program, or another that is never changed.
    Protected,
    Name,
    Place,
    /// The folder that it would go to is hidden, or only in the cloud.
    HiddenPlace,
    Unreadable,
    /// Renaming: the new name is the name that it has.
    Unchanged,
    /// Renamed by an earlier part of the same renaming.
    Done,
    /// The new name is another thing's.
    Taken,
    /// The steps would change the extension.
    Extension,
}

/// One file to be put in a folder of the folder that is sorted, or to be given another name in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanMove {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The folder that it goes to, by its names from the sorted folder; empty for a renaming.
    pub folder: Vec<String>,
    pub was: Identity,
    /// For a numbering, where it goes on after this file.
    pub after: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFolder {
    pub parts: Vec<String>,
    pub exists: bool,
    pub count: usize,
}

/// What the user is shown, and what is done after the yes: nothing else ever is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePlan {
    pub kind: PlanKind,
    /// How the files are sorted (a renaming has `steps` instead).
    pub strategy: Option<Strategy>,
    pub steps: Vec<Step>,
    /// What a renaming asked for, so that asking for the same again goes on after it.
    pub asked: Option<journal::Asked>,
    /// The folder of the user as it is named, where it really is, and what it is called.
    pub root: PathBuf,
    pub root_real: PathBuf,
    pub name: String,
    pub moves: Vec<PlanMove>,
    /// The folders that the files go into (none for a renaming).
    pub folders: Vec<PlanFolder>,
    pub skipped: BTreeMap<Skip, usize>,
    /// There was more than one plan takes: the rest is for the next one.
    pub capped: bool,
}
