//! The record that lets a change of files be taken back (`changes/journal.ts`, the same document): it is written whole,
//! with every move that is about to be made, before the first one is made, and what was done is found out from the disk
//! when it is read back, so that a change that was cut off can still be undone. A change of a private session is kept in
//! memory only, and goes with the session.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value, json};

use super::PlanKind;
use super::disk::{Identity, same_path};

/// The most changes that are kept with something to take back, and apart from them with nothing left.
pub const MAX_BATCHES: usize = 20;
/// How long a change is kept.
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// The most files of renamings that were pushed out whose new names are kept.
const MAX_CARRIED_FILES: usize = 50_000;

/// What was found where the record is kept.
pub enum Kept {
    Absent,
    Text(String),
    /// It is there and cannot be read now.
    Unavailable,
}

/// Where the record is kept.
pub trait ChangeStore: Send {
    fn load(&mut self) -> Kept;
    /// Puts `text` in the place of the record, whole and on the disk; false when that was not done.
    fn save(&mut self, text: &str) -> bool;
    /// Puts a record that cannot be read aside, so that a new one can be begun.
    fn set_aside(&mut self) -> bool;
}

/// What a renaming was asked to do: a digest of which files and of the steps (none of their words), and the number that
/// a numbering goes on from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub request: String,
    pub next: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveState {
    /// Written down before it was tried: it may or may not have been made.
    Planned,
    Moved,
    Skipped,
    Failed,
    Undone,
}

impl MoveState {
    const ALL: [Self; 5] = [
        Self::Planned,
        Self::Moved,
        Self::Skipped,
        Self::Failed,
        Self::Undone,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Moved => "moved",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
            Self::Undone => "undone",
        }
    }

    /// Whether the file may be where the change put it.
    pub fn standing(self) -> bool {
        matches!(self, Self::Planned | Self::Moved)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchState {
    Applying,
    Done,
    Undone,
    PartlyUndone,
}

impl BatchState {
    const ALL: [Self; 4] = [Self::Applying, Self::Done, Self::Undone, Self::PartlyUndone];

    fn name(self) -> &'static str {
        match self {
            Self::Applying => "applying",
            Self::Done => "done",
            Self::Undone => "undone",
            Self::PartlyUndone => "partly-undone",
        }
    }
}

/// A move in the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub was: Identity,
    pub state: MoveState,
    /// For a numbering, where it goes on after this file.
    pub after: Option<u64>,
}

/// What was done to a folder in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub id: String,
    pub at: i64,
    pub kind: PlanKind,
    pub root: PathBuf,
    pub root_real: PathBuf,
    /// The folders that it made, each with the folder itself that was made ("volume:index"), so that only that one is
    /// taken away.
    pub made_folders: Vec<(PathBuf, Option<String>)>,
    /// For a renaming, what was asked, and whether some of it was left undone.
    pub asked: Option<(Asked, bool)>,
    pub moves: Vec<RecordedMove>,
    pub state: BatchState,
}

/// A whole number of the record, as JavaScript writes one.
fn whole(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
}

fn count(value: &Value) -> Option<u64> {
    whole(value).and_then(|number| u64::try_from(number).ok())
}

impl Batch {
    /// Whether anything is left to take back: a file that was (or may have been) moved, or folders that an undo that
    /// was cut off has not taken away yet.
    pub fn undoable(&self) -> bool {
        self.state != BatchState::Undone
            && (self.moves.iter().any(|one| one.state.standing())
                || (self.state == BatchState::PartlyUndone && !self.made_folders.is_empty()))
    }

    /// The files that it moved, or may have, that have not been put back.
    pub fn standing(&self) -> usize {
        self.moves.iter().filter(|one| one.state.standing()).count()
    }

    fn is_renaming(&self) -> bool {
        self.asked.is_some() && self.standing() > 0
    }

    /// Whether a renaming did all that was left and none of it was taken back.
    fn finished(&self) -> bool {
        self.asked.as_ref().is_some_and(|(_, more)| !more)
            && !self.moves.iter().any(|one| one.state == MoveState::Undone)
    }

    /// The new names that a renaming gave, and the number that its numbering got to with the moves that were made.
    fn renamed(&self) -> (u64, Vec<Given>) {
        let asked_next = self.asked.as_ref().map_or(0, |(asked, _)| asked.next);
        let mut next = 0;
        let mut files = Vec::new();
        for one in self.moves.iter().filter(|one| one.state.standing()) {
            let after = one.after.unwrap_or(asked_next);
            let made = one.state == MoveState::Moved;
            if made {
                next = next.max(after);
            }
            let name = one
                .to
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            files.push((name, one.was.id.clone(), (!made).then_some(after)));
        }
        (next, files)
    }

    fn to_json(&self) -> Value {
        let moves: Vec<Value> = self
            .moves
            .iter()
            .map(|one| {
                let mut value = json!({
                    "from": one.from.to_string_lossy(),
                    "to": one.to.to_string_lossy(),
                    "was": { "id": one.was.id, "sizeBytes": one.was.size, "modifiedAt": one.was.modified },
                    "state": one.state.name(),
                });
                if let Some(after) = one.after {
                    value["after"] = json!(after);
                }
                value
            })
            .collect();
        let folders: Vec<_> = self
            .made_folders
            .iter()
            .map(|(folder, _)| folder.to_string_lossy())
            .collect();
        let mut value = json!({
            "id": self.id,
            "at": self.at,
            "kind": self.kind.name(),
            "root": self.root.to_string_lossy(),
            "rootReal": self.root_real.to_string_lossy(),
            "madeFolders": folders,
            "moves": moves,
            "state": self.state.name(),
        });
        let ids: Map<String, Value> = self
            .made_folders
            .iter()
            .filter_map(|(folder, id)| {
                Some((folder.to_string_lossy().into_owned(), json!(id.as_ref()?)))
            })
            .collect();
        if !ids.is_empty() {
            value["folderIds"] = Value::Object(ids);
        }
        if let Some((asked, more)) = &self.asked {
            value["asked"] = json!({ "request": asked.request, "next": asked.next, "more": more });
        }
        value
    }

    fn read(value: &Value) -> Option<Self> {
        let text = |value: &Value| value.as_str().map(str::to_string);
        let path = |value: &Value| value.as_str().map(PathBuf::from);
        let kind = match value["kind"].as_str()? {
            "organize" => PlanKind::Organize,
            "rename" => PlanKind::Rename,
            _ => return None,
        };
        let ids = &value["folderIds"];
        let made_folders = value["madeFolders"]
            .as_array()?
            .iter()
            .map(|folder| {
                let name = folder.as_str()?;
                Some((PathBuf::from(name), text(&ids[name])))
            })
            .collect::<Option<Vec<_>>>()?;
        let asked = match &value["asked"] {
            Value::Null => None,
            asked => Some((
                Asked {
                    request: text(&asked["request"])?,
                    next: count(&asked["next"])?,
                },
                asked["more"].as_bool()?,
            )),
        };
        let moves = value["moves"]
            .as_array()?
            .iter()
            .map(|one| {
                let was = &one["was"];
                Some(RecordedMove {
                    from: path(&one["from"])?,
                    to: path(&one["to"])?,
                    was: Identity {
                        id: text(&was["id"])?,
                        size: count(&was["sizeBytes"])?,
                        modified: whole(&was["modifiedAt"])?,
                    },
                    state: MoveState::ALL
                        .into_iter()
                        .find(|state| one["state"] == state.name())?,
                    after: match &one["after"] {
                        Value::Null => None,
                        after => Some(count(after)?),
                    },
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            id: text(&value["id"])?,
            at: whole(&value["at"])?,
            kind,
            root: path(&value["root"])?,
            root_real: path(&value["rootReal"])?,
            made_folders,
            asked,
            moves,
            state: BatchState::ALL
                .into_iter()
                .find(|state| value["state"] == state.name())?,
        })
    }
}

/// A new name that a renaming gave, its file and, where its move was only planned, where the numbering goes on after it.
type Given = (String, String, Option<u64>);

/// What is left of a renaming whose record was pushed out: what asking for the same again needs to go on after it.
#[derive(Debug, Clone)]
struct Carried {
    at: i64,
    root_real: PathBuf,
    request: String,
    next: u64,
    files: Vec<Given>,
}

impl Carried {
    fn to_json(&self) -> Value {
        json!({
            "at": self.at,
            "rootReal": self.root_real.to_string_lossy(),
            "request": self.request,
            "next": self.next,
            "files": self.files,
        })
    }

    fn read(value: &Value) -> Option<Self> {
        let files = value["files"]
            .as_array()?
            .iter()
            .map(|file| {
                let pending = match &file[2] {
                    Value::Null => None,
                    number => Some(count(number)?),
                };
                Some((
                    file[0].as_str()?.to_string(),
                    file[1].as_str()?.to_string(),
                    pending,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            at: whole(&value["at"])?,
            root_real: PathBuf::from(value["rootReal"].as_str()?),
            request: value["request"].as_str()?.to_string(),
            next: count(&value["next"])?,
            files,
        })
    }
}

/// What the earlier parts of a renaming did, which a later one goes on after.
#[derive(Debug, Default)]
pub struct DoneBefore {
    /// The files that they renamed, by identity.
    pub ids: HashSet<String>,
    /// The names that they gave, each with its file and, where its move was only planned, the number after it.
    pub names: HashMap<String, (String, Option<u64>)>,
    /// The number that their numbering got to.
    pub next: u64,
}

fn parse(text: &str) -> Option<(Vec<Batch>, Vec<Carried>)> {
    let file: Value = serde_json::from_str(text).ok()?;
    if file["version"].as_i64() != Some(1) {
        return None;
    }
    let batches = file["batches"]
        .as_array()?
        .iter()
        .map(Batch::read)
        .collect::<Option<Vec<_>>>()?;
    let carried = match &file["carried"] {
        Value::Null => Vec::new(),
        carried => carried
            .as_array()?
            .iter()
            .map(Carried::read)
            .collect::<Option<Vec<_>>>()?,
    };
    Some((batches, carried))
}

/// Says that a private session ended, without waiting for a change that is being made.
#[derive(Debug, Clone, Default)]
pub struct SessionEnd(Arc<AtomicBool>);

impl SessionEnd {
    pub fn end(&self) {
        self.0.store(true, Ordering::Release);
    }
}

/// The changes that can be taken back, as they are kept; and when copies were last moved to the bin. Without a place to
/// keep it in (`default`), nothing is changed, as nothing could be taken back.
#[derive(Default)]
pub struct ChangeJournal {
    store: Option<Box<dyn ChangeStore>>,
    loaded: bool,
    batches: Vec<Batch>,
    carried: Vec<Carried>,
    /// The changes of private sessions, which are never written.
    private: Vec<Batch>,
    /// The changes being made now, which are kept whatever the bounds say.
    under_way: HashSet<String>,
    /// When copies were last removed, and whether in a private session.
    removed: Option<(i64, bool)>,
    /// What was changed here is not on the disk yet.
    unsaved: bool,
    ended: SessionEnd,
}

impl ChangeJournal {
    pub fn new(store: Box<dyn ChangeStore>) -> Self {
        Self {
            store: Some(store),
            ..Self::default()
        }
    }

    /// The handle by which the end of a private session is told.
    pub fn session_end(&self) -> SessionEnd {
        self.ended.clone()
    }

    /// What a private session that ended since the last look changed is forgotten, before anything else is looked at
    /// or begun.
    fn forget_ended(&mut self) {
        if self.ended.0.swap(false, Ordering::AcqRel) {
            self.private.clear();
            if self.removed.is_some_and(|(_, private)| private) {
                self.removed = None;
            }
        }
    }

    /// Reads the record, once: false while it is there and cannot be read, and then nothing new is written.
    pub fn load(&mut self) -> bool {
        if self.loaded {
            return true;
        }
        let Some(store) = self.store.as_mut() else {
            return false;
        };
        let mut put_aside = false;
        match store.load() {
            Kept::Absent => {}
            Kept::Unavailable => return false,
            Kept::Text(text) => match parse(&text) {
                Some((batches, carried)) => {
                    self.batches = batches;
                    self.carried = carried;
                }
                None => {
                    if !store.set_aside() {
                        return false;
                    }
                    put_aside = true;
                }
            },
        }
        self.loaded = true;
        if put_aside {
            // A fresh one in its place: the one that was put aside is not copied here again at the next start.
            self.write();
        }
        true
    }

    fn write(&mut self) -> bool {
        let mut file = json!({
            "version": 1,
            "batches": self.batches.iter().map(Batch::to_json).collect::<Vec<_>>(),
        });
        if !self.carried.is_empty() {
            file["carried"] = self.carried.iter().map(Carried::to_json).collect();
        }
        let text = format!("{file}\n");
        let done = self.loaded && self.store.as_mut().is_some_and(|store| store.save(&text));
        self.unsaved = !done;
        done
    }

    /// Forgets what is older than a record is kept and more than are kept; what renamings pushed out did is carried on.
    fn prune(&mut self, now: i64) {
        let limit = now - KEEP_MS;
        self.batches.retain(|batch| batch.at >= limit);
        // Those with something to take back and those with nothing are counted apart, newest first.
        let (mut open, mut spent) = (0, 0);
        let mut keep = vec![false; self.batches.len()];
        for (at, batch) in self.batches.iter().enumerate().rev() {
            keep[at] = self.under_way.contains(&batch.id) || {
                let counted = if batch.undoable() {
                    &mut open
                } else {
                    &mut spent
                };
                *counted += 1;
                *counted <= MAX_BATCHES
            };
        }
        let mut stays = keep.into_iter();
        let mut pushed = Vec::new();
        self.batches.retain(|batch| {
            let stay = stays.next().unwrap_or(true);
            if !stay {
                pushed.push(batch.clone());
            }
            stay
        });
        self.carried.retain(|part| part.at >= limit);
        for batch in pushed.iter().filter(|batch| batch.is_renaming()) {
            let Some((asked, _)) = &batch.asked else {
                continue;
            };
            if batch.finished() {
                self.carried.retain(|old| {
                    !(old.request == asked.request
                        && same_path(&old.root_real, &batch.root_real)
                        && old.at <= batch.at)
                });
            } else {
                let (next, files) = batch.renamed();
                self.carried.push(Carried {
                    at: batch.at,
                    root_real: batch.root_real.clone(),
                    request: asked.request.clone(),
                    next,
                    files,
                });
            }
        }
        // The oldest go first when there are too many.
        let mut files: usize = self.carried.iter().map(|part| part.files.len()).sum();
        while files > MAX_CARRIED_FILES && !self.carried.is_empty() {
            files -= self.carried.remove(0).files.len();
        }
    }

    /// Writes the batch whole before anything is moved; false when it could not be, and then nothing may be.
    pub fn begin(&mut self, batch: Batch, private: bool, now: i64) -> bool {
        self.forget_ended();
        if private {
            self.private.push(batch);
            if self.private.len() > MAX_BATCHES {
                self.private.remove(0);
            }
            return true;
        }
        if !self.load() {
            return false;
        }
        let id = batch.id.clone();
        self.under_way.insert(id.clone());
        self.batches.push(batch);
        self.prune(now);
        if self.write() {
            return true;
        }
        // Nothing is moved for it: no later write may put it on the disk as a change to take back.
        self.batches.retain(|batch| batch.id != id);
        self.under_way.remove(&id);
        false
    }

    /// Writes what a batch that was begun has come to.
    pub fn save(&mut self, batch: &Batch, now: i64) -> bool {
        if let Some(kept) = self.private.iter_mut().find(|kept| kept.id == batch.id) {
            kept.clone_from(batch);
            return true;
        }
        if batch.state != BatchState::Applying {
            self.under_way.remove(&batch.id);
        }
        let Some(kept) = self.batches.iter_mut().find(|kept| kept.id == batch.id) else {
            return false;
        };
        kept.clone_from(batch);
        self.prune(now);
        self.write()
    }

    /// The newest change that has something to take back and is not older than a record is kept.
    pub fn latest(&mut self, now: i64) -> Option<Batch> {
        self.forget_ended();
        self.load();
        let limit = now - KEEP_MS;
        let mut found: Option<&Batch> = None;
        for batch in self.batches.iter().chain(&self.private) {
            if batch.at >= limit
                && batch.undoable()
                && found.is_none_or(|other| batch.at >= other.at)
            {
                found = Some(batch);
            }
        }
        found.cloned()
    }

    /// What the renamings of this folder that asked for the same did, while each of them left some of it to do.
    pub fn done_before(&mut self, root_real: &Path, request: &str, now: i64) -> DoneBefore {
        self.forget_ended();
        self.load();
        let limit = now - KEEP_MS;
        let same = |asked: &str, real: &Path| asked == request && same_path(real, root_real);
        // When it was made, whether it did all that was left, and what it gave.
        let mut parts: Vec<(i64, bool, u64, Vec<Given>)> = self
            .carried
            .iter()
            .filter(|part| part.at >= limit && same(&part.request, &part.root_real))
            .map(|part| (part.at, false, part.next, part.files.clone()))
            .collect();
        parts.extend(
            self.batches
                .iter()
                .chain(&self.private)
                .filter(|batch| {
                    batch.at >= limit
                        && batch.is_renaming()
                        && batch
                            .asked
                            .as_ref()
                            .is_some_and(|(asked, _)| same(&asked.request, &batch.root_real))
                })
                .map(|batch| {
                    let (next, files) = batch.renamed();
                    (batch.at, batch.finished(), next, files)
                }),
        );
        // Reversed first, so that of two of the same time the later one comes first.
        parts.reverse();
        parts.sort_by_key(|part| Reverse(part.0));
        let mut done = DoneBefore::default();
        for (_, all, next, files) in parts {
            if all {
                break;
            }
            done.next = done.next.max(next);
            for (name, id, pending) in files {
                if pending.is_none() {
                    done.ids.insert(id.clone());
                }
                done.names.entry(name).or_insert((id, pending));
            }
        }
        done
    }

    /// Forgets what is older than a record is kept, and writes that when there was something to forget.
    pub fn expire(&mut self, now: i64) {
        self.forget_ended();
        if !self.load() {
            return;
        }
        let before = (self.batches.len(), self.carried.len());
        self.prune(now);
        if self.unsaved || before != (self.batches.len(), self.carried.len()) {
            self.write();
        }
    }

    pub fn note_removal(&mut self, at: i64, private: bool) {
        self.forget_ended();
        self.removed = Some((at, private));
    }

    /// When copies were last moved to the bin: an "undo" after that is about the bin.
    pub fn last_removal(&mut self) -> Option<i64> {
        self.forget_ended();
        self.removed.map(|(at, _)| at)
    }
}
