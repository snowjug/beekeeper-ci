//! The clipboard: the history of what was copied (TO-04, `main/hive/tools/clipboard/history.ts` and
//! `shared/hive/tools/clipboard/history.ts`), the watcher's look at it, and what `Platform` says of the clipboard and of
//! windows. What may be kept, read or pasted is in `rules`. What was copied is never logged.

pub mod rules;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::Platform;
use crate::text::as_matched;

/// The longest text that is kept, in UTF-16 units: a longer one is not kept at all.
pub const ITEM_CHARS: usize = 20_000;
const ITEMS: usize = 50;
const PINNED: usize = 5;
const TTL_MS: i64 = 24 * 60 * 60 * 1000;
const PINNED_TTL_MS: i64 = 7 * TTL_MS;
const PREVIEW_CHARS: usize = 80;
pub const MAX_LISTED: usize = 10;
/// How long a list that was shown is still the list that "number 2" means.
const LIST_LIFETIME_MS: i64 = 10 * 60 * 1000;
/// How many looks try to read a copy that another program holds.
const READ_TRIES: u32 = 3;
const LOAD_RETRY_MS: i64 = 30_000;
/// How long a program that owes a copy of a private session may still hand it over.
const OWED_MS: i64 = 10 * 60 * 1000;
const KINDS: [&str; 6] = ["url", "email", "path", "number", "code", "text"];

/// A program as a copy is judged by it: the one that put it on the clipboard, or the window in front.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyApp {
    pub pid: u32,
    /// Its program's file name; none when it cannot be told.
    pub name: Option<String>,
    /// The caption of its window; empty when it has none or it cannot be read.
    pub title: String,
    /// The caption may be longer than `title`.
    pub title_cut: bool,
}

/// What the system says of the copy on the clipboard without reading it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopySource {
    /// Who put it there; none when that cannot be told.
    pub owner: Option<CopyApp>,
    /// The window in front.
    pub front: Option<CopyApp>,
    /// A format says that it is not to be recorded (password managers set one); none when that cannot be told.
    pub excluded: Option<bool>,
}

/// A window that something may be pasted into or copied from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppWindow {
    pub id: u64,
    pub pid: u32,
    /// Its program's file name, without ".exe"; empty when it cannot be told.
    pub app: String,
    pub title: String,
    pub title_cut: bool,
    /// The class of the window; empty when it cannot be told.
    pub class: String,
    pub minimized: bool,
    /// One of Beekeeper's own.
    pub own: bool,
}

/// The keys that are pressed in a window: Ctrl+C or Ctrl+V.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Copy,
    Paste,
}

/// What came of pressing them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Done,
    /// Shift, Ctrl, Alt or the Windows key stayed down.
    KeysHeld,
    Refused,
    /// `go_on` said no right before the keys.
    Interrupted,
}

/// What the system keeps of the history on the disk.
pub enum KeptCopies {
    Nothing,
    Opened(Vec<u8>),
    /// A file that cannot be opened (sealed for another user, or damaged): of no use to anyone, so it goes.
    Damaged,
    /// It cannot be read now: nothing is written over it, and it is tried again.
    Unreadable,
}

#[derive(Clone, PartialEq)]
struct Item {
    id: String,
    text: String,
    at: i64,
    app: Option<String>,
    pinned: bool,
    kind: &'static str,
}

impl Item {
    fn alive(&self, now: i64) -> bool {
        let ttl = if self.pinned { PINNED_TTL_MS } else { TTL_MS };
        now - self.at <= ttl
    }

    fn to_json(&self) -> Value {
        json!({ "id": self.id, "text": self.text, "at": self.at, "app": self.app, "pinned": self.pinned,
            "kind": self.kind })
    }

    fn read(value: &Value) -> Option<Self> {
        let word = |name: &str| value[name].as_str();
        let fits = |text: &str, most| !text.is_empty() && rules::units(text) <= most;
        let app = match &value["app"] {
            Value::Null => None,
            app => Some(app.as_str().filter(|app| fits(app, 80))?.to_string()),
        };
        Some(Self {
            id: word("id").filter(|id| fits(id, 64))?.to_string(),
            text: word("text")
                .filter(|text| fits(text, ITEM_CHARS))?
                .to_string(),
            at: value["at"].as_i64().filter(|&at| at >= 0)?,
            app,
            pinned: value["pinned"].as_bool()?,
            kind: KINDS.into_iter().find(|&kind| word("kind") == Some(kind))?,
        })
    }
}

/// One item as a command shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its place in the list that was shown last, from 1.
    pub number: u64,
    pub preview: String,
    pub kind: &'static str,
    pub app: Option<String>,
    pub at: i64,
    pub pinned: bool,
    pub chars: usize,
}

fn entry(item: &Item, number: u64) -> Entry {
    Entry {
        number,
        preview: rules::single_line(&item.text, PREVIEW_CHARS),
        kind: item.kind,
        app: item.app.clone(),
        at: item.at,
        pinned: item.pinned,
        chars: rules::units(&item.text),
    }
}

/// The items that hold the words, and how many are kept.
pub struct Listing {
    pub entries: Vec<Entry>,
    pub matches: usize,
    pub total: usize,
}

/// An item that a number of the list names, for what is done with it.
pub struct Found {
    pub entry: Entry,
    pub text: String,
    id: String,
    generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No list was shown lately to take the number from.
    Stale,
    NotFound,
    TooManyPinned,
}

/// Where the history stands (`ClipboardStatus`): never a word of what was copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub enabled: bool,
    pub recording: bool,
    pub paused: bool,
    pub count: usize,
    pub keep_on_disk: bool,
    pub disk_problem: bool,
    pub save_problem: bool,
}

impl Status {
    pub fn to_json(self) -> Value {
        json!({ "enabled": self.enabled, "recording": self.recording, "paused": self.paused, "count": self.count,
            "keepOnDisk": self.keep_on_disk, "diskProblem": self.disk_problem, "saveProblem": self.save_problem })
    }
}

/// A copy that Ctrl+C asked of a program in a private session, which is never recorded however late it comes.
struct Owed {
    pid: u32,
    app: String,
    before: Option<u32>,
    until: i64,
}

/// The history of copies, and the switches and private session as they were last seen. Nothing is read or kept while the
/// history is off or a private session is on, and what is kept goes when it is switched off.
#[derive(Default)]
pub struct Clipboard {
    /// The settings as last followed, for what runs after its request (a yes).
    settings: Value,
    private: bool,
    /// Private sessions that have ended, counted.
    sessions: u64,
    on: bool,
    keep: bool,
    /// The newest first, in the order the copies were seen.
    items: Vec<Item>,
    /// Goes up when the history is switched, cleared or a private session begins or ends: a look that began before is
    /// dropped.
    generation: u64,
    /// The clipboard's number at the last look; none before the first, which only notes it.
    last_sequence: Option<u32>,
    failed_read: Option<(u32, u32)>,
    /// The ids of the list that was shown last, and when.
    shown: Option<(Vec<String>, i64)>,
    /// What is on the disk is part of `items`: until then nothing is written over it.
    loaded: bool,
    tried_load: Option<i64>,
    load_failed: bool,
    save_failed: bool,
    disk_problem: bool,
    /// Something may be on the disk.
    on_disk: bool,
    /// Files that an earlier run left were removed, once.
    checked_leftovers: bool,
    /// What was deleted or (un)pinned before the file could be read, by the digest of its text.
    deleted: HashSet<[u8; 32]>,
    pins: HashMap<[u8; 32], bool>,
    owed: Vec<Owed>,
}

fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

/// The settings could not be read at all (another program held the file): nothing is removed on their account.
fn locked_out(settings: &Value) -> bool {
    *settings == crate::settings::for_native(crate::settings::locked())
}

fn read_file(bytes: &[u8]) -> Option<Vec<Item>> {
    let file: Value = serde_json::from_slice(bytes).ok()?;
    let items = file["items"].as_array()?;
    if file["version"] != 1 || items.len() > ITEMS {
        return None;
    }
    items.iter().map(Item::read).collect()
}

/// No more than `ITEMS`: the oldest that is not pinned goes first.
fn trim(items: &mut Vec<Item>) {
    while items.len() > ITEMS {
        let Some(oldest) = items.iter().rposition(|item| !item.pinned) else {
            break;
        };
        items.remove(oldest);
    }
}

/// What was kept on the disk put under what is in memory (`mergeKept`): a text in both is kept once, the pins of the
/// file stay before newer ones, and what has expired goes.
fn merge(memory: Vec<Item>, disk: Vec<Item>, now: i64) -> Vec<Item> {
    let pinned_on_disk: HashSet<String> = disk
        .iter()
        .filter(|item| item.pinned && item.alive(now))
        .map(|item| item.text.clone())
        .collect();
    let in_memory: HashSet<String> = memory.iter().map(|item| item.text.clone()).collect();
    let mut both: Vec<Item> = memory
        .into_iter()
        .map(|mut item| {
            item.pinned |= pinned_on_disk.contains(&item.text);
            item
        })
        .chain(
            disk.into_iter()
                .filter(|item| !in_memory.contains(&item.text)),
        )
        .collect();
    both.retain(|item| item.alive(now));
    let mut pins: Vec<usize> = (0..both.len()).filter(|&at| both[at].pinned).collect();
    pins.sort_by_key(|&at| !pinned_on_disk.contains(&both[at].text));
    for &at in pins.iter().skip(PINNED) {
        both[at].pinned = false;
    }
    both.retain(|item| item.alive(now));
    trim(&mut both);
    both
}

/// The items that hold every word, the pinned first and each group the newest first; case and accents do not count.
fn search<'a>(items: &'a [Item], query: &str) -> Vec<&'a Item> {
    let query = as_matched(query).to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut shown: Vec<&Item> = items.iter().collect();
    shown.sort_by_key(|item| (!item.pinned, std::cmp::Reverse(item.at)));
    shown.retain(|item| {
        words.is_empty() || {
            let text = as_matched(&item.text).to_lowercase();
            words.iter().all(|word| text.contains(word))
        }
    });
    shown
}

impl Clipboard {
    /// Takes up the switches and the private session as they are now.
    pub fn follow(&mut self, settings: &Value, private: bool, platform: &dyn Platform, now: i64) {
        let on = settings["tools"]["clipboardHistory"] == true;
        let keep = on && settings["tools"]["clipboardKeepOnDisk"] == true;
        let (was_on, was_keep) = (self.on, self.keep);
        self.set_private(private);
        if self.settings != *settings {
            self.settings = settings.clone();
        }
        (self.on, self.keep) = (on, keep);
        if !on {
            // Nothing is kept of what is switched off, in memory or on the disk.
            if was_on {
                self.forget();
                self.erase(platform);
            } else {
                self.remove_leftovers(settings, platform);
            }
            return;
        }
        if !was_on {
            self.generation += 1;
            (self.last_sequence, self.loaded, self.tried_load) = (None, false, None);
        }
        if !keep {
            if was_keep {
                self.generation += 1;
                self.load_failed = false;
                self.erase(platform);
            } else {
                self.remove_leftovers(settings, platform);
            }
            return;
        }
        if was_on && !was_keep {
            // Asked to be kept from now on: the list takes the place of whatever was left.
            self.loaded = true;
            self.save(platform);
        }
        self.load(platform, now);
    }

    /// A private session began or ended: what is copied in one is never recorded, so where the clipboard stands is the
    /// new beginning.
    pub fn set_private(&mut self, private: bool) {
        if private == self.private {
            return;
        }
        if self.private {
            self.sessions += 1;
        }
        self.private = private;
        self.generation += 1;
        (self.shown, self.last_sequence, self.failed_read) = (None, None, None);
    }

    pub fn settings(&self) -> &Value {
        &self.settings
    }

    pub fn is_private(&self) -> bool {
        self.private
    }

    pub fn private_sessions(&self) -> u64 {
        self.sessions
    }

    fn records(&self) -> bool {
        self.on && !self.private
    }

    pub fn status(&self) -> Status {
        Status {
            enabled: self.on,
            recording: self.records(),
            paused: self.on && self.private,
            count: if self.on { self.items.len() } else { 0 },
            keep_on_disk: self.keep,
            disk_problem: self.disk_problem,
            save_problem: self.keep && (self.load_failed || self.save_failed),
        }
    }

    fn forget(&mut self) {
        self.generation += 1;
        self.items.clear();
        self.deleted.clear();
        self.pins.clear();
        (self.shown, self.last_sequence, self.failed_read) = (None, None, None);
        (self.loaded, self.tried_load, self.load_failed) = (false, None, false);
    }

    fn erase(&mut self, platform: &dyn Platform) -> bool {
        let gone = platform.erase_clipboard();
        self.disk_problem = !gone;
        if gone {
            (self.on_disk, self.save_failed) = (false, false);
        }
        gone
    }

    fn remove_leftovers(&mut self, settings: &Value, platform: &dyn Platform) {
        if !self.checked_leftovers && !locked_out(settings) {
            self.checked_leftovers = true;
            self.erase(platform);
        }
    }

    fn dump(&self) -> Vec<u8> {
        let items: Vec<Value> = self.items.iter().map(Item::to_json).collect();
        json!({ "version": 1, "items": items })
            .to_string()
            .into_bytes()
    }

    fn load(&mut self, platform: &dyn Platform, now: i64) {
        let waits = self.tried_load.is_some_and(|at| now - at < LOAD_RETRY_MS);
        if !self.keep || self.loaded || waits {
            return;
        }
        self.tried_load = Some(now);
        let filed = match platform.load_clipboard() {
            KeptCopies::Nothing => Vec::new(),
            KeptCopies::Opened(bytes) => {
                if let Some(items) = read_file(&bytes) {
                    self.on_disk = true;
                    items
                } else {
                    self.erase(platform);
                    Vec::new()
                }
            }
            KeptCopies::Damaged => {
                self.erase(platform);
                Vec::new()
            }
            KeptCopies::Unreadable => {
                (self.load_failed, self.on_disk) = (true, true);
                return;
            }
        };
        (self.load_failed, self.loaded) = (false, true);
        let kept: Vec<Item> = filed
            .iter()
            .filter(|item| !self.deleted.contains(&digest(&item.text)))
            .cloned()
            .map(|mut item| {
                if self.pins.get(&digest(&item.text)) == Some(&false) {
                    item.pinned = false;
                }
                item
            })
            .collect();
        self.items = merge(std::mem::take(&mut self.items), kept, now);
        if self.items != filed {
            self.save(platform);
        }
    }

    fn save(&mut self, platform: &dyn Platform) -> bool {
        if !self.keep || !self.loaded {
            return false;
        }
        let saved = platform.save_clipboard(&self.dump());
        self.save_failed = !saved;
        self.on_disk |= saved;
        saved
    }

    /// Writes what is kept: whether the disk holds that and no more.
    fn persisted(&mut self, platform: &dyn Platform) -> bool {
        if !self.keep {
            return (!self.on_disk && !self.disk_problem) || self.erase(platform);
        }
        self.save(platform) || !self.on_disk
    }

    fn prune(&mut self, platform: &dyn Platform, now: i64) {
        let before = self.items.len();
        self.items.retain(|item| item.alive(now));
        if self.items.len() != before {
            self.save(platform);
        }
    }

    fn add(&mut self, id: String, text: String, app: Option<String>, now: i64) {
        let item = match self.items.iter().position(|item| item.text == text) {
            Some(at) => {
                let mut item = self.items.remove(at);
                (item.at, item.app) = (now, app);
                item
            }
            None => Item {
                id,
                kind: rules::detect_kind(&text),
                text,
                at: now,
                app,
                pinned: false,
            },
        };
        self.items.insert(0, item);
        trim(&mut self.items);
    }

    /// The items that hold the words (all for none), at most `MAX_LISTED`: the list that numbers mean from now on.
    pub fn list(&mut self, query: &str, platform: &dyn Platform, now: i64) -> Listing {
        self.prune(platform, now);
        let found = search(&self.items, query);
        let listed = &found[..found.len().min(MAX_LISTED)];
        let entries = (1..)
            .zip(listed)
            .map(|(number, item)| entry(item, number))
            .collect();
        let ids = listed.iter().map(|item| item.id.clone()).collect();
        let (matches, total) = (found.len(), self.items.len());
        self.shown = Some((ids, now));
        Listing {
            entries,
            matches,
            total,
        }
    }

    /// Where the item is that a number of the list names.
    fn at(&self, number: u64, now: i64) -> Result<usize, Failure> {
        let (ids, _) = self
            .shown
            .as_ref()
            .filter(|(_, shown)| now - shown <= LIST_LIFETIME_MS)
            .ok_or(Failure::Stale)?;
        let id = usize::try_from(number)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|at| ids.get(at))
            .ok_or(Failure::NotFound)?;
        self.items
            .iter()
            .position(|item| item.id == *id)
            .ok_or(Failure::NotFound)
    }

    pub fn find(
        &mut self,
        number: u64,
        platform: &dyn Platform,
        now: i64,
    ) -> Result<Found, Failure> {
        self.prune(platform, now);
        let item = &self.items[self.at(number, now)?];
        Ok(Found {
            entry: entry(item, number),
            text: item.text.clone(),
            id: item.id.clone(),
            generation: self.generation,
        })
    }

    /// An item that was put on the clipboard again comes to the front, unless the history was cleared or the item
    /// deleted meanwhile.
    pub fn bring_forward(&mut self, found: &Found, platform: &dyn Platform, now: i64) {
        if self.generation != found.generation {
            return;
        }
        let Some(at) = self.items.iter().position(|item| item.id == found.id) else {
            return;
        };
        let mut item = self.items.remove(at);
        item.at = now;
        self.items.insert(0, item);
        self.save(platform);
    }

    pub fn pin(
        &mut self,
        number: u64,
        pinned: bool,
        platform: &dyn Platform,
        now: i64,
    ) -> Result<Entry, Failure> {
        self.prune(platform, now);
        let at = self.at(number, now)?;
        let others = self.items.iter().filter(|item| item.pinned).count();
        if pinned && !self.items[at].pinned && others >= PINNED {
            return Err(Failure::TooManyPinned);
        }
        self.items[at].pinned = pinned;
        self.pins.insert(digest(&self.items[at].text), pinned);
        self.save(platform);
        Ok(entry(&self.items[at], number))
    }

    /// Deletes an item: it, and whether the disk no longer holds it either.
    pub fn remove(
        &mut self,
        number: u64,
        platform: &dyn Platform,
        now: i64,
    ) -> Result<(Entry, bool), Failure> {
        self.prune(platform, now);
        let at = self.at(number, now)?;
        let item = self.items.remove(at);
        self.deleted.insert(digest(&item.text));
        let gone = self.persisted(platform);
        Ok((entry(&item, number), gone))
    }

    /// Forgets all of it: how many items there were, and whether nothing is left on the disk.
    pub fn clear(&mut self, platform: &dyn Platform) -> (usize, bool) {
        let cleared = self.items.len();
        self.forget();
        // Nothing on the disk has to be read first: it is removed.
        self.loaded = true;
        (cleared, self.erase(platform))
    }

    /// A copy that Ctrl+C asked of a program in a private session: nothing that program copies is recorded for a while.
    pub fn owes(&mut self, pid: u32, app: &str, before: Option<u32>, now: i64) {
        self.owed.push(Owed {
            pid,
            app: app.to_string(),
            before,
            until: now + OWED_MS,
        });
    }

    fn is_owed(&mut self, sequence: u32, owner: Option<&CopyApp>, now: i64) -> bool {
        self.owed.retain(|owed| now < owed.until);
        self.owed.iter().any(|owed| {
            let its_own = owner.is_none_or(|owner| {
                let name = owner.name.as_deref();
                owner.pid == owed.pid
                    || name.is_some_and(|name| name.eq_ignore_ascii_case(&owed.app))
            });
            owed.before != Some(sequence) && its_own
        })
    }

    /// Whether the clipboard holds a copy not seen yet; the first look only notes where it stands.
    fn is_new(&mut self, sequence: u32, ticket: u64) -> bool {
        if self.generation != ticket {
            return false;
        }
        match self.last_sequence {
            Some(last) => last != sequence,
            None => {
                self.last_sequence = Some(sequence);
                false
            }
        }
    }

    fn seen(&mut self, sequence: u32, ticket: u64) {
        if self.generation == ticket {
            (self.last_sequence, self.failed_read) = (Some(sequence), None);
        }
    }

    /// Another program held the clipboard: it is tried again at the next looks, a few times.
    fn busy(&mut self, sequence: u32, ticket: u64) {
        let tries = match self.failed_read {
            Some((at, tries)) if at == sequence => tries + 1,
            _ => 1,
        };
        if tries >= READ_TRIES {
            self.seen(sequence, ticket);
        } else if self.generation == ticket {
            self.failed_read = Some((sequence, tries));
        }
    }
}

/// One look of the watcher, about every half second: takes up the switches as they are, and keeps a new copy that may be
/// kept. Nothing of the clipboard is read while the history is off or a private session is on.
pub fn watch(
    book: &Mutex<Clipboard>,
    platform: &dyn Platform,
    settings: &Value,
    private: bool,
    now: i64,
    new_id: &dyn Fn() -> String,
) {
    let lock = || book.lock().unwrap_or_else(PoisonError::into_inner);
    let ticket = {
        let mut clipboard = lock();
        clipboard.follow(settings, private, platform, now);
        if !clipboard.records() {
            return;
        }
        clipboard.prune(platform, now);
        clipboard.generation
    };
    let Some(sequence) = platform.clipboard_sequence() else {
        return;
    };
    if !lock().is_new(sequence, ticket) {
        return;
    }
    // Where the copy came from is asked before its text: a copy that is not to be kept is never read.
    let source = platform.clipboard_source();
    if lock().is_owed(sequence, source.owner.as_ref(), now) {
        return lock().seen(sequence, ticket);
    }
    let self_pid = std::process::id();
    let text = match rules::check_source(&source, self_pid, settings) {
        Ok(_) => match platform.clipboard_text() {
            Ok(text) => text,
            Err(_) => return lock().busy(sequence, ticket),
        },
        Err(_) => None,
    };
    // Who put it there and the words are of one copy only when the number did not change meanwhile.
    if platform.clipboard_sequence() != Some(sequence) {
        return;
    }
    let mut clipboard = lock();
    if clipboard.generation != ticket {
        return;
    }
    clipboard.seen(sequence, ticket);
    // Held to the rules of the moment that the text has been read.
    let Ok(app) = rules::check_source(&source, self_pid, &clipboard.settings) else {
        return;
    };
    if let Some(text) = text.filter(|text| rules::check_text(text).is_ok()) {
        clipboard.add(new_id(), text, Some(app), now);
        clipboard.save(platform);
    }
}
