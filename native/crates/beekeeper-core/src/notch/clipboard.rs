//! The last things that were copied, kept in memory only: never written to the disk or to a log.
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use serde_json::Value;

/// As many copies are kept.
pub const MAX_ENTRIES: usize = 24;
/// The most of one copied text as Windows holds it, in UTF-16: a longer one is not kept.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// Pictures weigh much: beyond this total, as they are kept, the oldest leave. Also the most of one that is read.
pub const MAX_PICTURE_BYTES: usize = 96 * 1024 * 1024;
/// A thumbnail fits in a square with this side.
const THUMBNAIL_SIDE: f32 = 260.0;
/// This long after a list, its numbers still name what it showed.
const LISTED_MS: i64 = 10 * 60 * 1000;
/// A panel's "clear all" can be undone this long (LiquidNotch has no way back); the next copy after it forgets what it
/// took off.
const UNDO_MS: i64 = 2 * 60 * 1000;

/// A copy that holds one of these formats is left alone: password managers set them.
pub const SECRET_FORMATS: [&str; 2] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
];
/// And one whose format of these says 0 (`says_no`).
pub const SECRET_WHEN_ZERO: [&str; 2] =
    ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

/// Whether a format of `SECRET_WHEN_ZERO` says no: its first four bytes are zero, or it cannot be read.
pub fn says_no(value: Option<&[u8]>) -> bool {
    value.is_none_or(|value| value.iter().take(4).all(|byte| *byte == 0))
}

/// Whether copies are kept now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeping {
    On,
    /// The notch or its clipboard history is switched off: what was kept is forgotten.
    Off,
    /// A private session: nothing is captured and nothing is shown.
    Private,
}

impl Keeping {
    /// As the settings (`notch.enabled`, `notch.clipboard`) and a private session say.
    pub fn of(settings: &Value, private: bool) -> Self {
        if settings["notch"]["enabled"] == false || settings["notch"]["clipboard"] == false {
            Self::Off
        } else if private {
            Self::Private
        } else {
            Self::On
        }
    }
}

/// The small copy of a picture for the panel: premultiplied BGRA (opaque), `width * height * 4` bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
}

/// What was copied. Its `Debug` says nothing of what it holds, so that it reaches no log.
#[derive(Clone)]
pub enum Content {
    Text(Arc<str>),
    Picture {
        /// The device-independent bitmap as the platform packs it: equal pictures pack alike.
        packed: Arc<[u8]>,
        thumbnail: Thumbnail,
        width: u32,
        height: u32,
    },
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => write!(f, "Text({} bytes)", text.len()),
            Self::Picture { width, height, .. } => write!(f, "Picture({width} × {height})"),
        }
    }
}

impl Content {
    /// The text of the bytes of `CF_UNICODETEXT`, up to its first NUL; none for a blank one.
    pub fn text_of(utf16: &[u8]) -> Option<Self> {
        let units: Vec<u16> = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .take_while(|unit| *unit != 0)
            .collect();
        let text = String::from_utf16_lossy(&units);
        (!text.trim().is_empty()).then(|| Self::Text(text.into()))
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(one), Self::Text(two)) => one == two,
            (Self::Picture { packed: one, .. }, Self::Picture { packed: two, .. }) => one == two,
            _ => false,
        }
    }

    fn weight(&self) -> usize {
        match self {
            Self::Text(_) => 0,
            Self::Picture { packed, .. } => packed.len(),
        }
    }
}

/// The first lines of a text, without indents and empty lines.
pub fn preview(text: &str) -> String {
    let mut shown = String::new();
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    for line in lines.take(7) {
        if !shown.is_empty() {
            shown.push('\n');
        }
        shown.extend(line.chars().take(150));
        if shown.chars().count() > 260 {
            break;
        }
    }
    shown
}

/// One copy of the history.
#[derive(Clone)]
pub struct Entry {
    pub id: u64,
    pub content: Content,
    /// The first lines of a text, or a picture's size ("1920 × 1080").
    pub preview: Arc<str>,
    /// When it was last copied, in milliseconds since the epoch.
    pub at: i64,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("content", &self.content)
            .finish_non_exhaustive()
    }
}

/// The copies, the newest first.
#[derive(Default)]
pub struct History {
    entries: Vec<Entry>,
    last_id: u64,
    /// The ids of the list that a request showed last, in its order, and when.
    listed: (Vec<u64>, i64),
    /// What the last `set_aside` took off, and when.
    aside: Option<(Vec<Entry>, i64)>,
}

impl History {
    /// Keeps a copy; one that is there already comes back to the top.
    pub fn keep(&mut self, content: Content, now: i64) {
        if self
            .aside
            .as_ref()
            .is_some_and(|(_, at)| now - at > UNDO_MS)
        {
            self.aside = None;
        }
        let there = |entry: &Entry| entry.content.same(&content);
        if let Some(at) = self.entries.iter().position(there) {
            let mut entry = self.entries.remove(at);
            entry.at = now;
            self.entries.insert(0, entry);
            return;
        }
        self.last_id += 1;
        let label = match &content {
            Content::Text(text) => preview(text),
            Content::Picture { width, height, .. } => format!("{width} × {height}"),
        };
        let entry = Entry {
            id: self.last_id,
            content,
            preview: label.into(),
            at: now,
        };
        self.entries.insert(0, entry);
        self.trim();
    }

    /// The oldest leave beyond `MAX_ENTRIES`, and the oldest pictures beyond `MAX_PICTURE_BYTES`.
    fn trim(&mut self) {
        self.entries.truncate(MAX_ENTRIES);
        let mut weight = 0;
        self.entries.retain(|entry| {
            let own = entry.content.weight();
            weight += own;
            own == 0 || weight <= MAX_PICTURE_BYTES
        });
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() < before
    }

    /// Forgets everything, for good: how many there were.
    pub fn clear(&mut self) -> usize {
        self.listed = Default::default();
        self.aside = None;
        std::mem::take(&mut self.entries).len()
    }

    /// Takes everything off, to be brought back for a while with `restore`: how many there were.
    pub fn set_aside(&mut self, now: i64) -> usize {
        let entries = std::mem::take(&mut self.entries);
        let count = entries.len();
        if count > 0 {
            self.listed = Default::default();
            self.aside = Some((entries, now));
        }
        count
    }

    /// Brings back what `set_aside` took off, below what was copied since: how many.
    pub fn restore(&mut self, now: i64) -> usize {
        let Some((entries, at)) = self.aside.take() else {
            return 0;
        };
        if now - at > UNDO_MS {
            return 0;
        }
        let before = self.entries.len();
        for entry in entries {
            let there = |other: &Entry| other.content.same(&entry.content);
            if !self.entries.iter().any(there) {
                self.entries.push(entry);
            }
        }
        self.trim();
        self.entries.len() - before
    }

    /// The copies whose text holds every word of `query`, the newest first; all of them for no words.
    pub fn find(&self, query: &str) -> Vec<&Entry> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .filter(|entry| match &entry.content {
                _ if words.is_empty() => true,
                Content::Text(text) => {
                    let text = text.to_lowercase();
                    words.iter().all(|word| text.contains(word.as_str()))
                }
                Content::Picture { .. } => false,
            })
            .collect()
    }

    /// Notes the list that is shown: its numbers then name its copies.
    pub fn list(&mut self, ids: Vec<u64>, now: i64) {
        self.listed = (ids, now);
    }

    /// The copy numbered `number`, from 1: of the list shown last while it is fresh, else of all, the newest first.
    pub fn numbered(&self, number: usize, now: i64) -> Option<&Entry> {
        let at = number.checked_sub(1)?;
        let (ids, when) = &self.listed;
        if !ids.is_empty() && now - when <= LISTED_MS {
            self.get(*ids.get(at)?)
        } else {
            self.entries.get(at)
        }
    }
}

/// The history as the app shares it: the platform's watcher adds to it; the panel and the requests read it.
pub struct Clips {
    history: Mutex<History>,
    keeping: Box<dyn Fn() -> Keeping + Send + Sync>,
    changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Clips {
    /// `keeping` is asked before a copy is read, kept or shown.
    pub fn new(keeping: impl Fn() -> Keeping + Send + Sync + 'static) -> Self {
        Self {
            history: Mutex::default(),
            keeping: Box::new(keeping),
            changed: OnceLock::new(),
        }
    }

    /// Set once: called after each change, so that the panel shows it.
    pub fn on_change(&self, changed: impl Fn() + Send + Sync + 'static) {
        let _ = self.changed.set(Box::new(changed));
    }

    /// Whether copies are kept now; switched off, what was kept is forgotten.
    pub fn keeping(&self) -> Keeping {
        let keeping = (self.keeping)();
        if keeping == Keeping::Off && self.history().clear() > 0 {
            self.tell();
        }
        keeping
    }

    /// Keeps a copy, while copies are kept.
    pub fn keep(&self, content: Content, now: i64) {
        if self.keeping() == Keeping::On {
            self.history().keep(content, now);
            self.tell();
        }
    }

    /// What the panel shows: nothing unless copies are kept now.
    pub fn entries(&self) -> Vec<Entry> {
        match self.keeping() {
            Keeping::On => self.history().entries().to_vec(),
            _ => Vec::new(),
        }
    }

    /// The copy `id`, to put back on the clipboard.
    pub fn content(&self, id: u64) -> Option<Content> {
        if self.keeping() != Keeping::On {
            return None;
        }
        self.history().get(id).map(|entry| entry.content.clone())
    }

    pub fn remove(&self, id: u64) -> bool {
        let removed = self.history().remove(id);
        if removed {
            self.tell();
        }
        removed
    }

    /// Forgets everything, for good: how many there were.
    pub fn clear(&self) -> usize {
        let count = self.history().clear();
        if count > 0 {
            self.tell();
        }
        count
    }

    /// The panel's "clear all", which `restore` undoes for a while: how many there were.
    pub fn set_aside(&self, now: i64) -> usize {
        let count = self.history().set_aside(now);
        if count > 0 {
            self.tell();
        }
        count
    }

    /// Undoes `set_aside`, while copies are kept: how many came back.
    pub fn restore(&self, now: i64) -> usize {
        if self.keeping() != Keeping::On {
            return 0;
        }
        let count = self.history().restore(now);
        if count > 0 {
            self.tell();
        }
        count
    }

    /// Shows it again: a private session began or ended, which hides what is kept or shows it.
    pub fn refresh(&self) {
        self.tell();
    }

    /// The history itself, for a request; the panel is not told of what is done with it.
    pub fn history(&self) -> MutexGuard<'_, History> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self) {
        if let Some(changed) = self.changed.get() {
            changed();
        }
    }
}

/// A picture's device-independent bitmap (`CF_DIB`, 24 or 32 bits) made small by averaging its pixels, with its own
/// width and height; none for one that cannot be read.
pub fn thumbnail(dib: &[u8]) -> Option<(Thumbnail, u32, u32)> {
    let long = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let header = long(0)? as usize;
    let (width, height) = (long(4)? as i32, long(8)? as i32);
    let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?) as usize;
    let compression = long(16)?;
    let colours = long(32)? as usize;
    if header < 40
        || width <= 0
        || width > 32768
        || height == 0
        || height.unsigned_abs() > 32768
        || !(bits == 24 || bits == 32)
        || !(compression == 0 || compression == 3)
    {
        return None;
    }
    // BI_BITFIELDS puts three masks after the short header.
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let pixels = dib.get(header + masks + colours.min(256) * 4..)?;
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let row = (w * bits).div_ceil(32) * 4;
    if pixels.len() < row * h {
        return None;
    }
    let scale = (THUMBNAIL_SIDE / w as f32)
        .min(THUMBNAIL_SIDE / h as f32)
        .min(1.0);
    let small_w = ((w as f32 * scale) as usize).max(1);
    let small_h = ((h as f32 * scale) as usize).max(1);
    let mut bgra = Vec::with_capacity(small_w * small_h * 4);
    for y in 0..small_h {
        let top = y * h / small_h;
        let bottom = ((y + 1) * h / small_h).max(top + 1);
        for x in 0..small_w {
            let left = x * w / small_w;
            let right = ((x + 1) * w / small_w).max(left + 1);
            let (mut sum, mut count) = ([0u32; 3], 0u32);
            // A few samples of each block are enough.
            for from_y in (top..bottom).step_by(((bottom - top) / 4).max(1)) {
                // A positive height means the rows go from the bottom up.
                let line = if height > 0 { h - 1 - from_y } else { from_y } * row;
                for from_x in (left..right).step_by(((right - left) / 4).max(1)) {
                    let at = line + from_x * bits / 8;
                    for (total, value) in sum.iter_mut().zip(&pixels[at..at + 3]) {
                        *total += u32::from(*value);
                    }
                    count += 1;
                }
            }
            bgra.extend(sum.map(|total| (total / count) as u8));
            bgra.push(255);
        }
    }
    let small = Thumbnail {
        width: small_w as u32,
        height: small_h as u32,
        bgra: bgra.into(),
    };
    Some((small, w as u32, h as u32))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU8, Ordering};

    use super::*;

    fn text(text: &str) -> Content {
        Content::Text(text.into())
    }

    fn picture(size: usize) -> Content {
        let thumbnail = Thumbnail {
            width: 1,
            height: 1,
            bgra: vec![0, 0, 0, 255].into(),
        };
        Content::Picture {
            packed: vec![0; size].into(),
            thumbnail,
            width: 1,
            height: 1,
        }
    }

    fn previews(history: &History) -> Vec<&str> {
        history.entries().iter().map(|e| &*e.preview).collect()
    }

    #[test]
    fn a_copy_made_again_comes_to_the_top_and_the_oldest_leave() {
        let mut history = History::default();
        history.keep(text("one"), 0);
        let first = history.entries()[0].id;
        history.keep(text("two"), 0);
        history.keep(text("one"), 0);
        assert_eq!(previews(&history), ["one", "two"]);
        assert_eq!(history.entries()[0].id, first);
        for n in 0..60 {
            history.keep(text(&n.to_string()), 0);
        }
        assert_eq!(history.entries().len(), MAX_ENTRIES);
        // Three pictures of a third each are more than the whole: the oldest of them leaves, no text does.
        let mut history = History::default();
        history.keep(text("words"), 0);
        for more in 0..3 {
            history.keep(picture(MAX_PICTURE_BYTES / 3 + more), 0);
        }
        assert_eq!(history.entries().len(), 3);
        assert_eq!(previews(&history)[2], "words");
    }

    #[test]
    fn a_number_names_an_item_of_the_list_that_was_shown() {
        let mut history = History::default();
        history.keep(text("old"), 0);
        history.keep(text("new"), 0);
        let ids = history.find("").iter().map(|entry| entry.id).collect();
        history.list(ids, 0);
        history.keep(text("newer"), 0);
        let named = |number, now| history.numbered(number, now).map(|e| e.preview.clone());
        assert_eq!(named(1, 1000).as_deref(), Some("new"));
        assert_eq!(named(1, LISTED_MS + 1).as_deref(), Some("newer"));
        assert_eq!((named(0, 0), named(3, 1000)), (None, None));
    }

    #[test]
    fn nothing_is_kept_while_the_notch_or_its_history_is_off() {
        let of = |notch| Keeping::of(&serde_json::json!({ "notch": notch }), false);
        assert_eq!(of(serde_json::json!({})), Keeping::On);
        assert_eq!(of(serde_json::json!({ "enabled": false })), Keeping::Off);
        assert_eq!(of(serde_json::json!({ "clipboard": false })), Keeping::Off);
    }

    #[test]
    fn a_private_session_captures_nothing_and_switching_off_forgets() {
        let state = Arc::new(AtomicU8::new(0));
        let shared = state.clone();
        let clips = Clips::new(move || match shared.load(Ordering::SeqCst) {
            0 => Keeping::On,
            1 => Keeping::Private,
            _ => Keeping::Off,
        });
        clips.keep(text("before"), 0);
        state.store(1, Ordering::SeqCst);
        clips.keep(text("during"), 0);
        assert!(clips.entries().is_empty(), "nothing is shown");
        state.store(0, Ordering::SeqCst);
        assert_eq!(clips.entries().len(), 1);
        state.store(2, Ordering::SeqCst);
        assert!(clips.entries().is_empty());
        state.store(0, Ordering::SeqCst);
        assert!(clips.entries().is_empty(), "forgotten");
    }

    #[test]
    fn a_clear_all_of_the_panel_can_be_undone_for_a_while() {
        let clips = Clips::new(|| Keeping::On);
        clips.keep(text("one"), 0);
        clips.keep(picture(1), 0);
        clips.keep(text("two"), 0);
        assert_eq!(clips.set_aside(0), 3);
        assert!(clips.entries().is_empty());
        // What was copied since stays on top, and once.
        clips.keep(text("one"), 1);
        assert_eq!(clips.restore(2), 2);
        let shown: Vec<_> = clips.entries().iter().map(|e| e.preview.clone()).collect();
        assert_eq!(
            shown.iter().map(|p| &**p).collect::<Vec<_>>(),
            ["one", "two", "1 × 1"]
        );
        assert_eq!(clips.restore(2), 0, "once");
        clips.set_aside(0);
        assert_eq!(clips.restore(UNDO_MS + 1), 0, "too late");
        clips.keep(text("three"), 0);
        clips.set_aside(0);
        clips.clear();
        assert_eq!(clips.restore(1), 0, "a clear by voice is for good");
    }

    #[test]
    fn marks_of_password_managers_and_the_text_of_the_clipboard_are_read() {
        assert!(says_no(Some(&[0; 4])) && says_no(None));
        assert!(!says_no(Some(&[1, 0, 0, 0])));
        let bytes: Vec<u8> = "hi\0junk"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(matches!(Content::text_of(&bytes), Some(Content::Text(t)) if &*t == "hi"));
        assert!(Content::text_of(&[b' ', 0, 0, 0]).is_none());
        assert_eq!(preview("\n\n   ciao  \r\n\t\r\n  mondo"), "ciao\nmondo");
    }

    /// A bitmap whose first row in memory is blue and the others red.
    fn dib(width: i32, height: i32, bits: u16) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend(40u32.to_le_bytes());
        dib.extend(width.to_le_bytes());
        dib.extend(height.to_le_bytes());
        dib.extend(1u16.to_le_bytes());
        dib.extend(bits.to_le_bytes());
        dib.extend([0; 24]);
        let row = (width as usize * bits as usize).div_ceil(32) * 4;
        for y in 0..height.unsigned_abs() {
            let mut line = vec![0u8; row];
            for x in 0..width as usize {
                line[x * bits as usize / 8 + if y == 0 { 0 } else { 2 }] = 255;
            }
            dib.extend(line);
        }
        dib
    }

    #[test]
    fn thumbnails_are_upright_and_safe() {
        for bits in [24, 32] {
            let (small, width, height) = thumbnail(&dib(3, 2, bits)).unwrap();
            assert_eq!((small.width, small.height, width, height), (3, 2, 3, 2));
            // Bottom-up: the blue row is the last one.
            assert_eq!(small.bgra[..4], [0, 0, 255, 255]);
            let (top_down, ..) = thumbnail(&dib(3, -2, bits)).unwrap();
            assert_eq!(top_down.bgra[..4], [255, 0, 0, 255]);
        }
        let (small, ..) = thumbnail(&dib(1000, 500, 32)).unwrap();
        assert_eq!((small.width, small.height), (260, 130));
        let mut broken = dib(100, 100, 32);
        broken.truncate(900);
        assert!(thumbnail(&broken).is_none() && thumbnail(&[1, 2, 3]).is_none());
    }
}
