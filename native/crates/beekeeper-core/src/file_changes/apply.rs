//! Doing what a plan says, and taking it back (`changes/apply.ts`). Each file is looked at against the disk as it is at
//! that moment, never as it was when planned, and the record of what was done is written even when it is stopped.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use super::disk::{
    Disk, EntryKind, Moved, is_unknown, only_case, same_file, same_identity, same_path,
};
use super::journal::{Batch, BatchState, ChangeJournal, MoveState, RecordedMove};
use super::names::{is_name, waiting_path};
use super::{FilePlan, Halt, PlanKind};

/// The record is written after this many moves, and at the end.
const SAVE_EVERY: usize = 50;
/// Waits between the tries that put a file back from the name that it waits under: a scanner holds a file that was just
/// renamed for a moment.
const PUT_BACK_PAUSES_MS: [u64; 3] = [50, 150, 450];

/// What a change is made with.
pub struct Doing<'a> {
    pub disk: &'a Disk<'a>,
    pub journal: &'a mut ChangeJournal,
    /// Why nothing more may be changed: asked right before each change.
    pub halted: &'a dyn Fn() -> Option<Halt>,
    pub now: i64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Applied {
    pub moved: usize,
    pub skipped: usize,
    pub failed: usize,
    /// Of the failed, left under the name that they wait under.
    pub stranded: usize,
    /// Of the failed, those whose folder could not be made.
    pub unmade: usize,
    /// Of the skipped, those whose folder could not take them any more.
    pub shut: usize,
    /// Of the skipped, those whose new name is taken by now.
    pub taken: usize,
    pub stopped_by: Option<Halt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyRefusal {
    /// The record could not be written, and nothing was moved.
    NoRecord,
    /// A stop came before anything was.
    Stopped,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Undone {
    pub restored: usize,
    /// Not put back.
    pub left: usize,
    /// Of the left, those that another undo tries again.
    pub kept: usize,
    /// Of the left, those under the name that they wait under.
    pub stranded: usize,
    pub stopped_by: Option<Halt>,
}

fn key(parts: &[String]) -> String {
    parts.join("/").to_lowercase()
}

/// The folder of `path` from `root`, as `key` writes a folder of a plan.
fn key_below(root: &Path, path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .skip(root.components().count())
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    key(&parts)
}

fn file_name(path: &Path) -> Option<&str> {
    path.file_name().and_then(|name| name.to_str())
}

fn named(path: &Path) -> bool {
    file_name(path).is_some_and(is_name)
}

/// Only the very folder that was made: one that took its place since, or whose identity was not recorded, is left.
fn made_here(disk: &Disk, path: &Path, made: Option<&str>) -> bool {
    made.is_some_and(|made| disk.facts(path).is_some_and(|facts| facts.id == made))
}

/// The name that the folder has for the entry, as it is spelled there (Windows finds it whatever the case).
fn spelled_as(disk: &Disk, path: &Path) -> Option<String> {
    let wanted = file_name(path)?.to_lowercase();
    disk.names(path.parent()?)?
        .into_iter()
        .find(|name| name.to_lowercase() == wanted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Back {
    Returned,
    /// Nothing waits there.
    Absent,
    /// It waits there and cannot be moved now.
    Stuck,
    /// What is there cannot be told now, or its folder is not as it was.
    Later,
    Held,
}

/// A file that was given the letters of another case by way of the name that it waits under, and was left there, put
/// back under the name that it had: only the very file, only to a free place, only in a folder that `stays`.
fn back_from_waiting(
    disk: &Disk,
    one: &RecordedMove,
    stays: &dyn Fn() -> bool,
    proceed: &dyn Fn() -> bool,
) -> Back {
    let waiting = waiting_path(&one.from);
    let found = disk.facts(&waiting);
    if is_unknown(found.as_ref()) {
        return Back::Later;
    }
    if !found.is_some_and(|facts| facts.kind == EntryKind::File && facts.id == one.was.id) {
        // A folder that is not as it was says nothing of the file.
        return if stays() { Back::Absent } else { Back::Later };
    }
    if !disk.place_is_free(&waiting, &one.from, &one.was.id) {
        return Back::Stuck;
    }
    if !stays() {
        return Back::Later;
    }
    match disk.move_file(&waiting, &one.from, proceed) {
        Moved::Moved => Back::Returned,
        Moved::Held => Back::Held,
        _ => Back::Stuck,
    }
}

/// `attempt`, again after a moment while the file cannot be moved; no wait once `may_wait` says no.
fn retried(mut attempt: impl FnMut() -> Back, may_wait: &dyn Fn() -> bool) -> Back {
    let mut back = attempt();
    for pause in PUT_BACK_PAUSES_MS {
        if back != Back::Stuck {
            break;
        }
        if may_wait() {
            sleep(Duration::from_millis(pause));
        }
        back = attempt();
    }
    back
}

/// Does what the plan says, its folder looked at already (`root_real`). Nothing is moved when the record cannot be
/// written first; `private` keeps it in memory only.
pub fn apply_plan(
    doing: &mut Doing,
    plan: &FilePlan,
    root_real: &Path,
    id: String,
    private: bool,
) -> Result<Applied, ApplyRefusal> {
    let disk = doing.disk;
    let halted = doing.halted;
    let proceed = move || halted().is_none();
    let folder_of: HashMap<&Path, String> = plan
        .moves
        .iter()
        .map(|one| (one.from.as_path(), key(&one.folder)))
        .collect();
    let mut applied = Applied::default();
    // Every move is looked at once more first: what changed since the plan was made is left out of the record.
    let mut recorded = Vec::new();
    for one in &plan.moves {
        if halted() == Some(Halt::Stop) {
            return Err(ApplyRefusal::Stopped);
        }
        if !same_file(disk.facts(&one.from).as_ref(), &one.was) {
            continue;
        }
        if !disk.place_is_free(&one.from, &one.to, &one.was.id) {
            applied.taken += 1;
            continue;
        }
        recorded.push(RecordedMove {
            from: one.from.clone(),
            to: one.to.clone(),
            was: one.was.clone(),
            state: MoveState::Planned,
            after: one.after,
        });
    }
    let mut batch = Batch {
        id,
        at: doing.now,
        kind: plan.kind,
        root: plan.root.clone(),
        root_real: plan.root_real.clone(),
        made_folders: Vec::new(),
        // Said to have left some until the end says otherwise, so that a change that is cut off has.
        asked: plan.asked.clone().map(|asked| (asked, true)),
        moves: recorded,
        state: BatchState::Applying,
    };
    if !doing.journal.begin(batch.clone(), private, doing.now) {
        return Err(ApplyRefusal::NoRecord);
    }

    // The folders: each is made if it is not there and looked at as it is, so that a link takes none of the files.
    let mut refused: HashSet<String> = HashSet::new();
    let mut unmade: HashSet<String> = HashSet::new();
    'folders: for folder in &plan.folders {
        let name = key(&folder.parts);
        let mut path = plan.root.clone();
        for (depth, part) in folder.parts.iter().enumerate() {
            let parent = path.clone();
            path.push(part);
            if disk.protected_folder(&plan.root, root_real, &path) {
                refused.insert(name);
                break;
            }
            // The folder that this one is made in is looked at right before, as it is now.
            let stays = if depth == 0 {
                disk.check_root(&plan.root, Some(root_real)).is_ok()
            } else {
                disk.folder_stays_inside(&plan.root, root_real, &parent, true)
            };
            if !stays {
                refused.insert(name);
                break;
            }
            if let Some(halt) = halted() {
                applied.stopped_by = Some(halt);
                break 'folders;
            }
            match disk.platform.make_folder(&path) {
                Ok(()) => {
                    let made = disk
                        .facts(&path)
                        .map(|facts| facts.id)
                        .filter(|id| !id.is_empty());
                    batch.made_folders.push((path.clone(), made));
                    doing.journal.save(&batch, doing.now);
                }
                Err(error)
                    if error.kind() == ErrorKind::AlreadyExists
                        && disk
                            .facts(&path)
                            .is_some_and(|facts| facts.kind == EntryKind::Folder) => {}
                Err(_) => {
                    unmade.insert(name);
                    break;
                }
            }
            if !disk.folder_stays_inside(&plan.root, root_real, &path, false) {
                refused.insert(name);
                break;
            }
        }
    }

    let mut filled: HashSet<String> = HashSet::new();
    let mut stranded = Vec::new();
    let mut since_save = 0;
    for at in 0..batch.moves.len() {
        if applied.stopped_by.is_some() {
            break;
        }
        if let Some(halt) = halted() {
            applied.stopped_by = Some(halt);
            break;
        }
        let one = batch.moves[at].clone();
        let folder = folder_of
            .get(one.from.as_path())
            .cloned()
            .unwrap_or_default();
        if unmade.contains(&folder) {
            batch.moves[at].state = MoveState::Failed;
            applied.failed += 1;
            applied.unmade += 1;
            continue;
        }
        if refused.contains(&folder) {
            batch.moves[at].state = MoveState::Skipped;
            applied.shut += 1;
            continue;
        }
        // The file may have changed while the ones before it were moved.
        if !same_file(disk.facts(&one.from).as_ref(), &one.was) {
            batch.moves[at].state = MoveState::Skipped;
            continue;
        }
        // The folder that it goes into is looked at again, as it is now.
        let stays = match plan.kind {
            PlanKind::Rename => disk.check_root(&plan.root, Some(root_real)).is_ok(),
            PlanKind::Organize => one
                .to
                .parent()
                .is_some_and(|into| disk.folder_stays_inside(&plan.root, root_real, into, true)),
        };
        if !stays {
            batch.moves[at].state = MoveState::Skipped;
            applied.shut += 1;
            continue;
        }
        match disk.move_file(&one.from, &one.to, &proceed) {
            Moved::Held => {
                applied.stopped_by = halted().or(Some(Halt::Hold));
                break;
            }
            Moved::Moved => {
                batch.moves[at].state = MoveState::Moved;
                applied.moved += 1;
                filled.insert(folder);
                // A FAT volume numbers a file by where its entry lies, so a move can give it another number, which the
                // undo goes by: it is written down at once.
                if let Some(there) = disk.facts(&one.to).filter(|there| {
                    there.kind == EntryKind::File
                        && !there.id.is_empty()
                        && there.id != one.was.id
                        && there.size == one.was.size
                        && there.modified == one.was.modified
                }) {
                    batch.moves[at].was = there.identity();
                    since_save = SAVE_EVERY;
                }
            }
            // It stays a move that may have been made: the undo looks for it where it waits.
            Moved::Stranded => {
                stranded.push(at);
                applied.failed += 1;
                if let Some(halt) = halted() {
                    applied.stopped_by = Some(halt);
                }
            }
            Moved::Failed | Moved::Busy => {
                batch.moves[at].state = MoveState::Failed;
                applied.failed += 1;
            }
            Moved::Exists => {
                batch.moves[at].state = MoveState::Skipped;
                applied.taken += 1;
            }
            Moved::Missing => batch.moves[at].state = MoveState::Skipped,
        }
        since_save += 1;
        if since_save >= SAVE_EVERY {
            since_save = 0;
            doing.journal.save(&batch, doing.now);
        }
    }
    // A file left under its name of the wait gets one more try, now that the others are done.
    let root_stays = || disk.check_root(&plan.root, Some(root_real)).is_ok();
    let mut waiting = HashSet::new();
    for at in stranded {
        let back = retried(
            || back_from_waiting(disk, &batch.moves[at], &root_stays, &|| true),
            &proceed,
        );
        if matches!(back, Back::Returned | Back::Absent) {
            batch.moves[at].state = MoveState::Failed;
        } else {
            waiting.insert(at);
        }
    }
    applied.stranded = waiting.len();
    // What was not tried is as it was, and the record says so.
    for (at, one) in batch.moves.iter_mut().enumerate() {
        if one.state == MoveState::Planned && !waiting.contains(&at) {
            one.state = MoveState::Skipped;
        }
    }
    // A folder made here that nothing was put in is taken away again, unless a stop or a hold has come.
    for at in (0..batch.made_folders.len()).rev() {
        if applied.stopped_by.is_some() || !proceed() {
            break;
        }
        let (path, made) = batch.made_folders[at].clone();
        let below = key_below(&plan.root, &path);
        let holds = filled
            .iter()
            .any(|folder| *folder == below || folder.starts_with(&format!("{below}/")));
        if holds
            || !made_here(disk, &path, made.as_deref())
            || !disk.folder_stays_inside(&plan.root, root_real, &path, false)
        {
            continue;
        }
        if !proceed() {
            break;
        }
        if disk.platform.remove_empty_folder(&path).is_ok() {
            batch.made_folders.remove(at);
        }
    }
    batch.state = BatchState::Done;
    if let Some((_, more)) = &mut batch.asked {
        *more = plan.capped || applied.moved < plan.moves.len();
    }
    doing.journal.save(&batch, doing.now);
    applied.skipped = plan.moves.len() - applied.moved - applied.failed;
    Ok(applied)
}

/// What came of putting one move back.
enum Verdict {
    Restored,
    /// It is at its old place already, or never left it.
    Done,
    /// It can never be put back: let go of, and told of.
    LetGo,
    /// Left for another undo.
    Kept,
    /// Left under its name of the wait.
    Stranded,
    Stop,
    StrandedStop,
}

/// What a putting back looks at.
struct Undoing<'a> {
    disk: &'a Disk<'a>,
    kind: PlanKind,
    root: &'a Path,
    root_real: &'a Path,
    halted: &'a dyn Fn() -> Option<Halt>,
}

impl Undoing<'_> {
    fn root_stays(&self) -> bool {
        self.disk
            .check_root(self.root, Some(self.root_real))
            .is_ok()
    }

    /// A file that waits under its name, taken back to the name that it had, tried again while it is held.
    fn take_back(&self, one: &RecordedMove) -> Back {
        let proceed = || (self.halted)().is_none();
        let stays = || self.root_stays();
        retried(
            || back_from_waiting(self.disk, one, &stays, &proceed),
            &proceed,
        )
    }

    /// Whether the file is at its old place already, whatever was done to it since; None when that cannot be told now.
    fn at_home(&self, one: &RecordedMove) -> Option<bool> {
        if !named(&one.from) {
            return Some(false);
        }
        if !self.root_stays() {
            return None;
        }
        let found = self.disk.facts(&one.from);
        if is_unknown(found.as_ref()) {
            return None;
        }
        Some(found.is_some_and(|facts| facts.kind == EntryKind::File && facts.id == one.was.id))
    }

    /// One file put back, only if it is still the file that was moved, as it was left, and its old place is free. The
    /// record is not trusted more than the disk.
    fn put_back(&self, one: &RecordedMove) -> Verdict {
        let in_root = |path: &Path| {
            path.parent()
                .is_some_and(|parent| same_path(parent, self.root))
        };
        // Only ever back into the sorted folder itself.
        if !in_root(&one.from) {
            return Verdict::Kept;
        }
        let in_place = named(&one.from)
            && named(&one.to)
            && match self.kind {
                PlanKind::Rename => in_root(&one.to) && self.root_stays(),
                PlanKind::Organize => one.to.parent().is_some_and(|parent| {
                    self.disk
                        .folder_stays_inside(self.root, self.root_real, parent, false)
                }),
            };
        // A move only planned may or may not have been made: the disk says.
        let there = if in_place {
            self.disk.facts(&one.to)
        } else {
            None
        };
        if !same_identity(there.as_ref(), &one.was) {
            // What cannot be told is not what is not there.
            if is_unknown(there.as_ref()) {
                return Verdict::Kept;
            }
            return match self.at_home(one) {
                Some(true) => {
                    // Found under both spellings: the folder says which it is. One still spelled as it was left and
                    // changed since stays.
                    if only_case(&one.from, &one.to) {
                        match spelled_as(self.disk, &one.from) {
                            None => return Verdict::Kept,
                            Some(name) if Some(name.as_str()) != file_name(&one.from) => {
                                return Verdict::LetGo;
                            }
                            Some(_) => {}
                        }
                    }
                    Verdict::Done
                }
                None => Verdict::Kept,
                Some(false) if !in_place => Verdict::Kept,
                // At neither name: a rename of the letters that was cut off leaves it under the name of the wait.
                Some(false) if only_case(&one.from, &one.to) => match self.take_back(one) {
                    Back::Returned => Verdict::Restored,
                    Back::Held => Verdict::Stop,
                    Back::Absent => Verdict::LetGo,
                    Back::Stuck => Verdict::Stranded,
                    Back::Later => Verdict::Kept,
                },
                Some(false) => Verdict::LetGo,
            };
        }
        // A file given only the letters of another case is found under both: the folder says how it is spelled.
        if only_case(&one.from, &one.to) {
            let Some(name) = spelled_as(self.disk, &one.to) else {
                return Verdict::Kept;
            };
            if Some(name.as_str()) != file_name(&one.to) {
                return if Some(name.as_str()) == file_name(&one.from) {
                    Verdict::Done
                } else {
                    Verdict::LetGo
                };
            }
        }
        if !self.disk.place_is_free(&one.to, &one.from, &one.was.id) {
            return Verdict::Kept;
        }
        let proceed = || (self.halted)().is_none();
        match self.disk.move_file(&one.to, &one.from, &proceed) {
            Moved::Held => Verdict::Stop,
            Moved::Moved => Verdict::Restored,
            Moved::Stranded => match self.take_back(one) {
                Back::Returned => Verdict::Restored,
                Back::Held => Verdict::StrandedStop,
                Back::Absent => Verdict::Kept,
                Back::Stuck | Back::Later => Verdict::Stranded,
            },
            Moved::Exists | Moved::Missing | Moved::Busy | Moved::Failed => Verdict::Kept,
        }
    }
}

/// Puts back what the batch moved, the newest first, and takes away the folders that it made that are empty then.
pub fn undo_batch(doing: &mut Doing, mut batch: Batch) -> Undone {
    let disk = doing.disk;
    let halted = doing.halted;
    let proceed = move || halted().is_none();
    let root = batch.root.clone();
    let root_real = batch.root_real.clone();
    let undoing = Undoing {
        disk,
        kind: batch.kind,
        root: &root,
        root_real: &root_real,
        halted,
    };
    let mut undone = Undone::default();
    let mut gone = 0;
    for at in (0..batch.moves.len()).rev() {
        let one = batch.moves[at].clone();
        if !one.state.standing() {
            continue;
        }
        if let Some(halt) = halted() {
            undone.stopped_by = Some(halt);
            break;
        }
        match undoing.put_back(&one) {
            Verdict::Restored => {
                batch.moves[at].state = MoveState::Undone;
                undone.restored += 1;
            }
            Verdict::Done => {
                batch.moves[at].state = if one.state == MoveState::Moved {
                    MoveState::Undone
                } else {
                    MoveState::Skipped
                };
            }
            Verdict::LetGo => {
                batch.moves[at].state = MoveState::Skipped;
                undone.left += 1;
                gone += 1;
            }
            Verdict::Kept => undone.left += 1,
            Verdict::Stranded => {
                undone.left += 1;
                undone.stranded += 1;
            }
            Verdict::Stop => {
                undone.stopped_by = halted().or(Some(Halt::Hold));
                break;
            }
            Verdict::StrandedStop => {
                undone.left += 1;
                undone.stranded += 1;
                undone.stopped_by = halted().or(Some(Halt::Hold));
                break;
            }
        }
    }
    // A change that renamed made no folder: nothing is taken away for it.
    let mut cleared = batch.kind != PlanKind::Organize;
    if undone.stopped_by.is_none() && batch.kind == PlanKind::Organize {
        let (mut cut, mut refused) = (false, false);
        for at in (0..batch.made_folders.len()).rev() {
            if !proceed() {
                cut = true;
                break;
            }
            let (path, made) = batch.made_folders[at].clone();
            if !made_here(disk, &path, made.as_deref())
                || !disk.folder_stays_inside(&root, &root_real, &path, false)
            {
                continue;
            }
            if !proceed() {
                cut = true;
                break;
            }
            match disk.platform.remove_empty_folder(&path) {
                Ok(()) => {
                    batch.made_folders.remove(at);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    batch.made_folders.remove(at);
                }
                // Something was put in it: it stays.
                Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => {}
                Err(_) => refused = true,
            }
        }
        cleared = !cut && !refused;
    }
    let open = batch.moves.iter().any(|one| one.state.standing());
    batch.state = if open || (!cleared && !batch.made_folders.is_empty()) {
        BatchState::PartlyUndone
    } else {
        BatchState::Undone
    };
    doing.journal.save(&batch, doing.now);
    undone.kept = undone.left - gone - undone.stranded;
    undone
}
