//! What the memory holds, with the limits and refusals of the Electron app's store (`src/main/memory/store.ts`,
//! `memoryFile.ts`), in a file of this app's own, sealed for this user.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::secret::holds_secret;
use crate::text::{as_shown, js_trim};

pub const MOST_ITEMS: usize = 500;
/// The longest text of one memory, in characters.
pub const TEXT_CHARS: usize = 300;
const KEY_CHARS: usize = 64;
const VALUE_CHARS: usize = 120;
const MOST_VERSION: u32 = 1_000_000;
/// The most that the file holds once it is opened.
pub const FILE_BYTES: usize = 256 * 1024;
const FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Preference,
    Fact,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: String,
    /// Begins at 1 and goes up by one at every edit: a forget names the version that was seen.
    pub version: u32,
    pub kind: Kind,
    pub text: String,
    /// A typed memory has a name that code reads and its value ("default_browser"); words have neither.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    items: &'a [Item],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    version: u32,
    items: Vec<Item>,
}

/// What was found where the memory is kept.
pub enum Stored {
    Absent,
    /// The opened bytes of the file.
    File(Vec<u8>),
    /// Sealed for another user or another PC.
    Locked,
    Damaged,
    /// It cannot be had now.
    Unavailable,
    /// This system cannot seal it.
    Unsupported,
}

/// Where the memory is kept.
pub trait Keep: Send {
    fn load(&mut self) -> Stored;
    /// Seals `file` and puts it in the place of the old one; false when that was not done.
    fn save(&mut self, file: &[u8]) -> bool;
    /// Puts a file that cannot be opened aside, so that a new one can be begun.
    fn set_aside(&mut self) -> bool;
}

/// Why a request to the memory was not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Off,
    Private,
    ReadOnly,
    Locked,
    Damaged,
    Unavailable,
    Unsupported,
    Full,
    Invalid,
    Secret,
    NotFound,
    Stale,
    /// A typed memory has a value already.
    Held,
    WriteFailed,
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Private => "private",
            Self::ReadOnly => "read-only",
            Self::Locked => "locked",
            Self::Damaged => "damaged",
            Self::Unavailable | Self::Unsupported => "unavailable",
            Self::Full => "full",
            Self::Invalid => "invalid",
            Self::Secret => "secret",
            Self::NotFound => "not-found",
            Self::Stale => "stale",
            Self::Held => "held",
            Self::WriteFailed => "write-failed",
        }
    }
}

enum State {
    Absent,
    Ready(Vec<Item>),
    Locked,
    Damaged,
    Unavailable,
    Unsupported,
}

/// The memories, read when first asked for. A change is made only once it is saved.
pub struct Book {
    keep: Box<dyn Keep>,
    state: Option<State>,
    changes: u64,
    saves: u64,
    /// Whether it was on, and private, when last looked at.
    mode: Option<(bool, bool)>,
}

impl Book {
    pub fn new(keep: Box<dyn Keep>) -> Self {
        Self {
            keep,
            state: None,
            changes: 0,
            saves: 0,
            mode: None,
        }
    }

    /// Grows at each forget or edit and each change of mode: what was shown before is stale then.
    pub fn changes(&mut self, enabled: bool, private: bool) -> u64 {
        let mode = Some((enabled, private));
        if self.mode.is_some() && self.mode != mode {
            self.changes += 1;
        }
        self.mode = mode;
        self.changes
    }

    fn state(&mut self) -> &State {
        if matches!(self.state, None | Some(State::Unavailable)) {
            self.state = Some(match self.keep.load() {
                Stored::Absent => State::Absent,
                Stored::File(file) => read(&file),
                Stored::Locked => State::Locked,
                Stored::Damaged => State::Damaged,
                Stored::Unavailable => State::Unavailable,
                Stored::Unsupported => State::Unsupported,
            });
        }
        self.state.as_ref().unwrap_or(&State::Unavailable)
    }

    /// The memories, or why they cannot be had.
    pub fn items(&mut self) -> Result<&[Item], Refusal> {
        match self.state() {
            State::Ready(items) => Ok(items),
            State::Absent => Ok(&[]),
            State::Locked => Err(Refusal::Locked),
            State::Damaged => Err(Refusal::Damaged),
            State::Unavailable => Err(Refusal::Unavailable),
            State::Unsupported => Err(Refusal::Unsupported),
        }
    }

    /// `memory:view`, for the settings page.
    pub fn view(&mut self, enabled: bool, private: bool) -> Value {
        let state = match self.state() {
            State::Absent => "absent",
            State::Ready(_) => "ready",
            State::Locked => "locked",
            State::Damaged => "damaged",
            State::Unavailable | State::Unsupported => "unavailable",
        };
        let items = self.items().map(<[Item]>::to_vec).unwrap_or_default();
        json!({
            "state": state,
            "enabled": enabled,
            "private": private,
            "snapshot": snapshot(&items),
            "items": items,
        })
    }

    /// Keeps a new memory; `typed` is a key and value that code reads, which one memory at most has.
    pub fn remember(
        &mut self,
        text: &str,
        kind: Kind,
        typed: Option<(&str, &str)>,
        id: String,
        now: i64,
        (enabled, private): (bool, bool),
    ) -> Result<Item, Refusal> {
        if !enabled {
            return Err(Refusal::Off);
        }
        if private {
            return Err(Refusal::Private);
        }
        if !is_text(text, TEXT_CHARS) {
            return Err(Refusal::Invalid);
        }
        let mut items = self.items()?.to_vec();
        if typed.is_some_and(|(key, _)| items.iter().any(|item| item.key.as_deref() == Some(key))) {
            return Err(Refusal::Held);
        }
        if items.len() >= MOST_ITEMS {
            return Err(Refusal::Full);
        }
        if items.iter().any(|item| item.id == id) {
            return Err(Refusal::WriteFailed);
        }
        let item = Item {
            id,
            version: 1,
            kind,
            text: text.to_string(),
            key: typed.map(|(key, _)| key.to_string()),
            value: typed.map(|(_, value)| value.to_string()),
            created_at: now,
            updated_at: now,
        };
        if !is_item(&item) {
            return Err(Refusal::Invalid);
        }
        items.push(item.clone());
        self.put(items)?;
        Ok(item)
    }

    pub fn forget(&mut self, id: &str, version: u32, private: bool) -> Result<(), Refusal> {
        if private {
            return Err(Refusal::Private);
        }
        let mut items = self.items()?.to_vec();
        let at = items
            .iter()
            .position(|item| item.id == id)
            .ok_or(Refusal::NotFound)?;
        if items[at].version != version {
            return Err(Refusal::Stale);
        }
        items.remove(at);
        self.changes += 1;
        self.put(items)
    }

    /// The settings page's change of one memory's words.
    pub fn edit(
        &mut self,
        id: &str,
        version: u32,
        text: &str,
        now: i64,
        private: bool,
        typed_of: impl Fn(&str) -> Option<(&'static str, String)>,
    ) -> Result<Item, Refusal> {
        if private {
            return Err(Refusal::Private);
        }
        let mut items = self.items()?.to_vec();
        let at = items
            .iter()
            .position(|item| item.id == id)
            .ok_or(Refusal::NotFound)?;
        if items[at].version != version {
            return Err(Refusal::Stale);
        }
        let shown = cleaned(text);
        if holds_secret(&shown) {
            return Err(Refusal::Secret);
        }
        if shown == items[at].text {
            return Ok(items[at].clone());
        }
        let found = &items[at];
        // A typed memory is only as good as its words: what the new words state is read again.
        let typed = found
            .key
            .as_deref()
            .and_then(|key| typed_of(&shown).filter(|(new, _)| *new == key));
        let item = Item {
            id: found.id.clone(),
            version: found.version + 1,
            kind: found.kind,
            text: shown,
            key: typed.as_ref().map(|(key, _)| (*key).to_string()),
            value: typed.map(|(_, value)| value),
            created_at: found.created_at,
            updated_at: now,
        };
        if !is_item(&item) {
            return Err(Refusal::Invalid);
        }
        items[at] = item.clone();
        self.changes += 1;
        self.put(items)?;
        Ok(item)
    }

    /// Forgets all of the list that was confirmed (its `snapshot`).
    pub fn forget_all(&mut self, confirmed: &str, private: bool) -> Result<(), Refusal> {
        if private {
            return Err(Refusal::Private);
        }
        let items = self.items()?;
        if snapshot(items) != confirmed {
            return Err(Refusal::Stale);
        }
        if items.is_empty() {
            return Ok(());
        }
        self.changes += 1;
        self.put(Vec::new())
    }

    /// Puts a memory that cannot be opened aside and begins anew.
    pub fn start_fresh(&mut self, private: bool) -> Result<(), Refusal> {
        if private {
            return Err(Refusal::Private);
        }
        if !matches!(self.state(), State::Locked | State::Damaged) {
            return Err(Refusal::Invalid);
        }
        if !self.keep.set_aside() {
            return Err(Refusal::WriteFailed);
        }
        self.changes += 1;
        self.saves += 1;
        self.state = Some(State::Absent);
        Ok(())
    }

    /// Grows each time the file is changed: a page that lists the memory is told then.
    pub fn saves(&self) -> u64 {
        self.saves
    }

    fn put(&mut self, items: Vec<Item>) -> Result<(), Refusal> {
        let file = serde_json::to_vec(&Written {
            version: FILE_VERSION,
            items: &items,
        })
        .map_err(|_| Refusal::WriteFailed)?;
        if file.len() > FILE_BYTES {
            return Err(Refusal::Full);
        }
        if !self.keep.save(&file) {
            return Err(Refusal::WriteFailed);
        }
        self.state = Some(State::Ready(items));
        self.saves += 1;
        Ok(())
    }
}

fn read(file: &[u8]) -> State {
    if file.len() > FILE_BYTES {
        return State::Damaged;
    }
    let Ok(read) = serde_json::from_slice::<Read>(file) else {
        return State::Damaged;
    };
    let mut ids: Vec<&str> = read.items.iter().map(|item| item.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    let fits = read.version == FILE_VERSION
        && read.items.len() <= MOST_ITEMS
        && ids.len() == read.items.len()
        && read.items.iter().all(is_item);
    if fits {
        State::Ready(read.items)
    } else {
        State::Damaged
    }
}

/// One line of at least one and at most `most` characters, with nothing at either end.
fn is_text(text: &str, most: usize) -> bool {
    !text.is_empty()
        && text.chars().count() <= most
        && js_trim(text) == text
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

fn is_item(item: &Item) -> bool {
    let id = (8..=64).contains(&item.id.len())
        && item
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    let key = |key: &str| {
        key.len() <= KEY_CHARS
            && key.starts_with(|c: char| c.is_ascii_lowercase())
            && key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    let typed = match (&item.key, &item.value) {
        (None, None) => true,
        (Some(name), Some(value)) => key(name) && is_text(value, VALUE_CHARS),
        _ => false,
    };
    id && typed
        && (1..=MOST_VERSION).contains(&item.version)
        && is_text(&item.text, TEXT_CHARS)
        && item.created_at >= 0
        && item.updated_at >= 0
}

/// The words as they are kept: what is not seen is gone, runs of blanks are one.
fn cleaned(text: &str) -> String {
    let shown = as_shown(text);
    let mut out = String::with_capacity(shown.len());
    let mut blank = false;
    for c in shown.chars() {
        if c.is_whitespace() && !matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
            blank = true;
            continue;
        }
        if std::mem::take(&mut blank) {
            out.push(' ');
        }
        out.push(c);
    }
    js_trim(&out).to_string()
}

/// A digest of the ids and versions, which a confirmation of "forget all" names.
pub fn snapshot(items: &[Item]) -> String {
    let list: Vec<(&str, u32)> = items
        .iter()
        .map(|item| (item.id.as_str(), item.version))
        .collect();
    let digest = Sha256::digest(serde_json::to_vec(&list).unwrap_or_default());
    digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
