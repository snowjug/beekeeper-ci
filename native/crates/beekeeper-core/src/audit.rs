//! Guardian's audit log (`src/main/guardian/audit.ts` and `auditFiles.ts`): one JSON object per line, append-only, each
//! entry chained to the one before it by SHA-256, files rotated by size. The words of a person or a model are kept as
//! they are only when everything about them is plain, and as a label when they are not (`record.ts`). It is
//! tamper-evident, not tamper-proof. The Rust app keeps its own, in the Electron app's format, in its data folder: two
//! apps writing one chain would break it.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aes_gcm::aead::OsRng;
use aes_gcm::aead::rand_core::RngCore as _;
use chrono::{DateTime, Local, SecondsFormat, Utc};
use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup, Script};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::{Pending, PowerAction};
use crate::commands::Zone;
use crate::file_changes::PlanKind;
use crate::secret::{holds_secret, holds_value};
use crate::text::{is_hidden, strip_hidden};

/// The folder of the log in the app's data folder.
pub const FOLDER: &str = "audit";

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_FILES: usize = 5;
const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const CLEARED: &str = "The audit log was cleared by the user.";
const TORN: &str = "The last entry of the audit log was only half written when Beekeeper stopped, and was taken off.";
const NO_RECORD: &str = "There was no usable record of where the audit log begins and ends (it was made by an older version of Beekeeper, or it was taken away), so entries cut off its ends before now cannot be told. The record was made now.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventType {
    Task,
    Decision,
    Approval,
    Result,
    Stop,
    Settings,
    Private,
    Taint,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Approved,
    Declined,
    Expired,
    Ok,
    Failed,
    Cancelled,
}

/// One line of the log (`AuditEntry`), its fields in the order that they are hashed in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Entry {
    pub v: u8,
    pub seq: u64,
    pub ts: String,
    #[serde(rename = "type")]
    pub event: EventType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub prev: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hash: String,
}

/// What is put on record; the log adds the number, the time and the chain, and keeps words only as it may.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub event: EventType,
    pub actor: &'static str,
    pub kind: Option<&'static str>,
    pub verdict: Option<Verdict>,
    pub code: Option<&'static str>,
    pub outcome: Option<Outcome>,
    pub summary: Option<String>,
    pub note: Option<String>,
    pub duration_ms: Option<u64>,
    /// Left out right after a model's question of the same kind: it is that question.
    pub once: bool,
}

impl Record {
    pub fn new(event: EventType, actor: &'static str) -> Self {
        Self {
            event,
            actor,
            kind: None,
            verdict: None,
            code: None,
            outcome: None,
            summary: None,
            note: None,
            duration_ms: None,
            once: false,
        }
    }
}

/// The kinds of step that this app records, with their risk (`ACTION_CATALOG`, src/shared/guardian/actions.ts).
const KINDS: &[(&str, &str)] = &[
    ("app.open", "low"),
    ("app.focus", "low"),
    ("app.close", "high"),
    ("app.forceClose", "critical"),
    ("window.arrange", "low"),
    ("input.key", "medium"),
    ("input.type", "medium"),
    ("screen.capture", "observe"),
    ("info.query", "observe"),
    ("info.lookup", "observe"),
    ("system.info", "observe"),
    ("system.volume", "low"),
    ("system.brightness", "low"),
    ("system.theme", "low"),
    ("timer.set", "low"),
    ("note.write", "low"),
    ("note.delete", "medium"),
    ("note.clear", "high"),
    ("file.read", "observe"),
    ("file.list", "observe"),
    ("file.write", "medium"),
    ("file.move", "high"),
    ("clipboard.read", "observe"),
    ("clipboard.paste", "medium"),
    ("clipboard.write", "medium"),
    ("trash.empty", "critical"),
    ("file.delete", "high"),
    ("power.lock", "high"),
    ("power.sleep", "critical"),
    ("power.restart", "critical"),
    ("power.shutdown", "critical"),
];

fn risk_of(kind: &str) -> Option<&'static str> {
    KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|&(_, risk)| risk)
}

// ---- what the record keeps of a text (`record.ts`) ------------------------------------------------------------------

/// The most characters of a text that is kept as it is, and of one of its words.
const MAX_KEPT_CHARS: usize = 200;
const MAX_WORD_CHARS: usize = 24;

const JOINERS: [char; 7] = ['\'', '\u{2019}', '.', '-', '+', ',', '_'];
const OPENINGS: [char; 2] = ['(', '"'];
const ENDINGS: [char; 9] = ['.', ',', '!', '?', ':', ')', '%', '"', '\u{964}'];
const ALONE: [&str; 9] = [
    "-", "\u{2013}", "\u{2014}", "+", ".", ",", "!", "?", "\u{964}",
];
const SCRIPTS: [Script; 31] = [
    Script::Latin,
    Script::Cyrillic,
    Script::Greek,
    Script::Armenian,
    Script::Hebrew,
    Script::Arabic,
    Script::Syriac,
    Script::Thaana,
    Script::Devanagari,
    Script::Bengali,
    Script::Gurmukhi,
    Script::Gujarati,
    Script::Oriya,
    Script::Tamil,
    Script::Telugu,
    Script::Kannada,
    Script::Malayalam,
    Script::Sinhala,
    Script::Thai,
    Script::Lao,
    Script::Tibetan,
    Script::Myanmar,
    Script::Georgian,
    Script::Hangul,
    Script::Ethiopic,
    Script::Khmer,
    Script::Mongolian,
    Script::Hiragana,
    Script::Katakana,
    Script::Han,
    Script::Bopomofo,
];
/// The scripts that one word of Japanese, Chinese or Korean mixes.
const ONE_LANGUAGE: [Script; 5] = [
    Script::Han,
    Script::Hiragana,
    Script::Katakana,
    Script::Bopomofo,
    Script::Hangul,
];
/// Words of Hindi, and loan words, that name a secret, at the start of a word.
const HINDI_SECRETS: [&str; 11] = [
    "पासवर्ड",
    "पासकोड",
    "पासफ्रेज",
    "कूटशब्द",
    "पिनकोड",
    "पिन",
    "ओटीपी",
    "सीवीवी",
    "सीवीसी",
    "टोकन",
    "गुप्त",
];

/// Why a text is not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Withheld {
    Long,
    Lines,
    Hidden,
    Structure,
    Value,
    Secret,
    Kind,
}

impl Withheld {
    fn what(self) -> &'static str {
        match self {
            Self::Long => "a long text",
            Self::Lines => "text of several lines",
            Self::Hidden => "text with hidden or look-alike characters",
            Self::Structure => "text with structure",
            Self::Value => "text with a long or odd word",
            Self::Secret => "text that names a secret",
            Self::Kind => "a kind of action that Guardian does not know",
        }
    }
}

/// A text of a person or a model as the record may keep it: as it is when all of it is plain, else a label.
pub fn for_the_record(text: &str) -> String {
    let why = shape_problem(text).or_else(|| names_a_secret(text).then_some(Withheld::Secret));
    why.map_or_else(|| text.to_string(), |why| label(why, text))
}

/// A field that the program writes itself: a label only when it looks like a secret.
fn for_the_program(text: &str) -> String {
    if holds_value(text) {
        label(Withheld::Secret, text)
    } else {
        text.to_string()
    }
}

/// A name that a person typed into a box for names (a program, a window title): of a plain shape, and no word that names
/// a secret beside a digit, a colon or an equals sign ("pin: 4937"; "Password Safe" is kept).
pub fn for_the_name(text: &str) -> String {
    let why = shape_problem(text).or_else(|| {
        let value = |c: char| is_digit(c) || c == ':' || c == '=';
        (names_a_secret(text) && text.chars().any(value)).then_some(Withheld::Secret)
    });
    why.map_or_else(|| text.to_string(), |why| label(why, text))
}

fn for_the_kind(text: &str) -> String {
    if risk_of(text).is_some() {
        text.to_string()
    } else {
        label(Withheld::Kind, text)
    }
}

/// Keys the digests of what is not kept: they tell two texts of one run apart, and cannot be guessed at from outside.
static DIGEST_KEY: LazyLock<[u8; 16]> = LazyLock::new(|| {
    let mut key = [0; 16];
    OsRng.fill_bytes(&mut key);
    key
});

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The first 8 hex digits of the HMAC-SHA256 of the text.
fn digest_of(text: &str) -> String {
    let mut block = [0u8; 64];
    block[..DIGEST_KEY.len()].copy_from_slice(&DIGEST_KEY[..]);
    let inner = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x36))
        .chain_update(text)
        .finalize();
    let outer = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize();
    hex(&outer[..4])
}

fn label(why: Withheld, text: &str) -> String {
    let count = text.chars().count();
    let characters = if count == 1 {
        "character"
    } else {
        "characters"
    };
    let digest = digest_of(text);
    format!(
        "[{}, {count} {characters}, not shown, {digest}]",
        why.what()
    )
}

fn category(c: char) -> GeneralCategory {
    CodePointMapData::<GeneralCategory>::new().get(c)
}

fn script(c: char) -> Script {
    CodePointMapData::<Script>::new().get(c)
}

fn is_letter(c: char) -> bool {
    GeneralCategoryGroup::Letter.contains(category(c))
}

fn is_mark(c: char) -> bool {
    GeneralCategoryGroup::Mark.contains(category(c))
}

fn is_digit(c: char) -> bool {
    category(c) == GeneralCategory::DecimalNumber
}

fn names_a_secret(text: &str) -> bool {
    let nfkc = ComposingNormalizerBorrowed::new_nfkc();
    holds_secret(text)
        || HINDI_SECRETS.iter().any(|word| {
            let word = nfkc.normalize(word);
            text.match_indices(&*word).any(|(at, _)| {
                let before = text[..at].chars().next_back();
                !before.is_some_and(|c| is_letter(c) || is_mark(c))
            })
        })
}

/// What is wrong with the shape of a text, whatever it says.
fn shape_problem(text: &str) -> Option<Withheld> {
    if text.encode_utf16().count() > MAX_KEPT_CHARS {
        return Some(Withheld::Long);
    }
    if text.contains([
        '\r', '\n', '\u{2028}', '\u{2029}', '\u{85}', '\u{b}', '\u{c}',
    ]) {
        return Some(Withheld::Lines);
    }
    let nfkc = ComposingNormalizerBorrowed::new_nfkc().normalize(text);
    if has_unseen(text) || nfkc != text {
        return Some(Withheld::Hidden);
    }
    // Quotes come in pairs, and never doubled (as a quote is written inside a quote).
    if text.contains("\"\"") || text.matches('"').count() % 2 == 1 {
        return Some(Withheld::Structure);
    }
    let mut spelled = 0;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        if let Some(why) = word_problem(word) {
            return Some(why);
        }
        // A word spelled out ("p a s s w o r d").
        let single = word.chars().count() == 1 && !ALONE.contains(&word);
        spelled = if single { spelled + 1 } else { 0 };
        if spelled > 3 {
            return Some(Withheld::Value);
        }
    }
    None
}

fn word_problem(word: &str) -> Option<Withheld> {
    if ALONE.contains(&word) {
        return None;
    }
    let chars: Vec<char> = word.chars().collect();
    if chars.len() > MAX_WORD_CHARS {
        return Some(Withheld::Value);
    }
    let start = chars
        .iter()
        .take(2)
        .take_while(|c| OPENINGS.contains(c))
        .count();
    let ending = chars[start..]
        .iter()
        .rev()
        .take_while(|c| ENDINGS.contains(c))
        .count();
    let core = &chars[start..chars.len() - ending];
    if core.is_empty() {
        return Some(Withheld::Structure);
    }
    let alphanumeric = |c: char| is_letter(c) || is_mark(c) || is_digit(c);
    let plain = core.iter().enumerate().all(|(at, &c)| {
        if alphanumeric(c) {
            return true;
        }
        let before = at.checked_sub(1).map(|before| core[before]);
        let (Some(before), Some(&after)) = (before, core.get(at + 1)) else {
            return false;
        };
        (JOINERS.contains(&c) && alphanumeric(before) && alphanumeric(after))
            || (c == ':' && is_digit(before) && is_digit(after))
    });
    if !plain {
        return Some(Withheld::Structure);
    }
    let letters: Vec<char> = core.iter().copied().filter(|&c| is_letter(c)).collect();
    if !one_script(&letters) {
        return Some(Withheld::Hidden);
    }
    let (mut run, mut marks, mut switches, mut before) = (0, 0, 0, None);
    for &c in core {
        run = if is_digit(c) { run + 1 } else { 0 };
        marks = if is_mark(c) { marks + 1 } else { 0 };
        if run > 6 {
            return Some(Withheld::Value);
        }
        if marks > 3 {
            return Some(Withheld::Hidden);
        }
        let capital = category(c) == GeneralCategory::UppercaseLetter;
        if capital && before.map(category) == Some(GeneralCategory::LowercaseLetter) {
            switches += 1;
        }
        if is_letter(c) {
            before = Some(c);
        }
    }
    let capitals = letters.len() > 14
        && letters
            .iter()
            .all(|&c| category(c) == GeneralCategory::UppercaseLetter);
    let mixed = !letters.is_empty() && core.iter().any(|&c| is_digit(c)) && core.len() > 6;
    // A word spelled out inside a word ("p-a-s-s-w-o-r-d").
    let mut single = 0;
    let spelled = core.split(|c| JOINERS.contains(c)).any(|part| {
        single = if part.len() == 1 { single + 1 } else { 0 };
        single > 3
    });
    (switches > 2 || capitals || mixed || spelled).then_some(Withheld::Value)
}

/// Whether the letters are of one script (a Latin word with a Cyrillic letter in it looks like itself and is not), or of
/// those that one language mixes.
fn one_script(letters: &[char]) -> bool {
    let mut seen: Vec<Option<Script>> = Vec::new();
    for &letter in letters {
        let listed = Some(script(letter)).filter(|found| SCRIPTS.contains(found));
        if !seen.contains(&listed) {
            seen.push(listed);
        }
    }
    seen.len() <= 1
        || seen
            .iter()
            .all(|found| found.is_some_and(|found| ONE_LANGUAGE.contains(&found)))
}

/// Whether the text has a character that a reader does not see, besides the joiners that Indic and Arabic writing
/// needs (`hasUnseen`; an emoji makes a text that is not kept anyway).
fn has_unseen(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|at| is_hidden(chars[at]) && !changes_drawing(&chars, at))
}

fn changes_drawing(chars: &[char], at: usize) -> bool {
    match chars[at] {
        '\u{200c}' | '\u{200d}' => after_virama(chars, at) || between_arabic(chars, at),
        '\u{e0100}'..='\u{e01ef}' => at > 0 && script(chars[at - 1]) == Script::Han,
        _ => false,
    }
}

/// Right after the virama of an Indic script and before a letter of it: the conjunct, or none.
fn after_virama(chars: &[char], at: usize) -> bool {
    let (Some(before), Some(&after)) = (at.checked_sub(1), chars.get(at + 1)) else {
        return false;
    };
    let wanted = match chars[before] {
        '\u{94d}' => Script::Devanagari,
        '\u{9cd}' => Script::Bengali,
        '\u{a4d}' => Script::Gurmukhi,
        '\u{acd}' => Script::Gujarati,
        '\u{b4d}' => Script::Oriya,
        '\u{bcd}' => Script::Tamil,
        '\u{c4d}' => Script::Telugu,
        '\u{ccd}' => Script::Kannada,
        '\u{d4d}' => Script::Malayalam,
        '\u{dca}' => Script::Sinhala,
        _ => return false,
    };
    is_letter(after) && script(after) == wanted
}

/// Between two letters of the Arabic script (joined, or apart: the half-space of Persian), marks looked through.
fn between_arabic(chars: &[char], at: usize) -> bool {
    let arabic = |c: char| is_letter(c) && script(c) == Script::Arabic;
    let before = chars[..at]
        .iter()
        .rev()
        .find(|&&c| category(c) != GeneralCategory::NonspacingMark || is_hidden(c));
    before.is_some_and(|&c| arabic(c)) && chars.get(at + 1).is_some_and(|&c| arabic(c))
}

/// One line with nothing unseen, each run of blanks one space, cut to `max` characters with an ellipsis.
fn single_line(text: &str, max: usize) -> String {
    let stripped = strip_hidden(text);
    let words: Vec<&str> = stripped
        .split(is_blank)
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max.saturating_sub(1)).collect();
    format!("{}\u{2026}", cut.trim_end())
}

fn is_blank(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

// ---- where the log is (`auditFiles.ts`) -----------------------------------------------------------------------------

/// What the log keeps beside its entries: where it begins and ends, and a check that it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Anchor,
    Failure,
}

impl Kept {
    fn file(self) -> &'static str {
        match self {
            Self::Anchor => "audit-anchor.json",
            Self::Failure => "audit-failed.json",
        }
    }
}

/// Where the log is: a folder in the app, memory in a test. Entries are in files named "audit-000001.jsonl".
pub trait Storage: Send {
    /// The names of the entry files, oldest first.
    fn list(&self) -> io::Result<Vec<String>>;
    fn read(&self, name: &str) -> io::Result<String>;
    fn append(&self, name: &str, text: &str) -> io::Result<()>;
    /// Takes the end off a file, so that it is `bytes` long: never longer. A missing one is left so.
    fn truncate(&self, name: &str, bytes: u64) -> io::Result<()>;
    /// 0 for a missing file.
    fn size(&self, name: &str) -> io::Result<u64>;
    fn remove(&self, name: &str) -> io::Result<()>;
    fn read_kept(&self, kept: Kept) -> io::Result<Option<String>>;
    /// Replaces it whole: what is read afterwards is the old record or the new one.
    fn write_kept(&self, kept: Kept, text: &str) -> io::Result<()>;
    fn remove_kept(&self, kept: Kept) -> io::Result<()>;
}

fn file_index(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("audit-")?.strip_suffix(".jsonl")?;
    let six = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_digit());
    digits.parse().ok().filter(|_| six)
}

fn file_name(index: u32) -> String {
    format!("audit-{index:06}.jsonl")
}

/// `result`, with a file that is missing taken for `missing`.
fn or_missing<T>(result: io::Result<T>, missing: T) -> io::Result<T> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(missing),
        result => result,
    }
}

/// A scanner may hold a file for a moment on Windows.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Err(_) if attempt < 5 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(20 * attempt));
            }
            result => return result,
        }
    }
}

/// The log on disk, in a folder of its own, whose entries are synced as they are written.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    fn entries(&self, name: &str) -> io::Result<PathBuf> {
        file_index(name)
            .map(|_| self.0.join(name))
            .ok_or_else(|| io::Error::other("Not an audit file name"))
    }
}

impl Storage for Folder {
    fn list(&self) -> io::Result<Vec<String>> {
        let found = match fs::read_dir(&self.0) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            found => found?,
        };
        let mut names = Vec::new();
        for entry in found {
            if let Ok(name) = entry?.file_name().into_string()
                && file_index(&name).is_some()
            {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn read(&self, name: &str) -> io::Result<String> {
        let bytes = fs::read(self.entries(name)?)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn append(&self, name: &str, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.entries(name)?)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()
    }

    fn truncate(&self, name: &str, bytes: u64) -> io::Result<()> {
        if self.size(name)? <= bytes {
            return Ok(());
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .open(self.entries(name)?)?;
        file.set_len(bytes)?;
        file.sync_data()
    }

    fn size(&self, name: &str) -> io::Result<u64> {
        let size = fs::metadata(self.entries(name)?).map(|found| found.len());
        or_missing(size, 0)
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        or_missing(fs::remove_file(self.entries(name)?), ())
    }

    fn read_kept(&self, kept: Kept) -> io::Result<Option<String>> {
        let read = fs::read(self.0.join(kept.file()))
            .map(|bytes| Some(String::from_utf8_lossy(&bytes).into_owned()));
        or_missing(read, None)
    }

    fn write_kept(&self, kept: Kept, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let beside = self.0.join(format!("{}.tmp", kept.file()));
        let written = fs::File::create(&beside)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| rename_over(&beside, &self.0.join(kept.file())));
        if written.is_err() {
            // The reason that it could not be written is the one to give.
            let _ = fs::remove_file(&beside);
        }
        written
    }

    fn remove_kept(&self, kept: Kept) -> io::Result<()> {
        let beside = self.0.join(format!("{}.tmp", kept.file()));
        or_missing(fs::remove_file(beside), ())?;
        or_missing(fs::remove_file(self.0.join(kept.file())), ())
    }
}

// ---- what a check says ----------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    BadLine,
    BadEntry,
    BrokenChain,
    HashMismatch,
    SequenceGap,
    Truncated,
    HeadMissing,
    ExtraEntries,
    UnreadableRecord,
}

impl Problem {
    const ALL: [Self; 9] = [
        Self::BadLine,
        Self::BadEntry,
        Self::BrokenChain,
        Self::HashMismatch,
        Self::SequenceGap,
        Self::Truncated,
        Self::HeadMissing,
        Self::ExtraEntries,
        Self::UnreadableRecord,
    ];

    /// Its name and what it says (`AUDIT_PROBLEM_MESSAGES`).
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::BadLine => ("bad-line", "A line of the log is not readable."),
            Self::BadEntry => ("bad-entry", "An entry of the log has the wrong shape."),
            Self::BrokenChain => (
                "broken-chain",
                "An entry does not follow the one before it: something was removed or inserted.",
            ),
            Self::HashMismatch => (
                "hash-mismatch",
                "An entry was changed after it was written.",
            ),
            Self::SequenceGap => ("sequence-gap", "Entries are missing: the numbering jumps."),
            Self::Truncated => (
                "truncated",
                "The newest entries are missing from the end of the log.",
            ),
            Self::HeadMissing => (
                "head-missing",
                "The log does not begin where it did: its oldest entries were removed or replaced.",
            ),
            Self::ExtraEntries => (
                "extra-entries",
                "Entries were added to the end of the log that it did not write.",
            ),
            Self::UnreadableRecord => (
                "unreadable-record",
                "A record that the log keeps beside its entries could not be read, so the log is held as failed.",
            ),
        }
    }

    pub fn name(self) -> &'static str {
        self.words().0
    }

    pub fn message(self) -> &'static str {
        self.words().1
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub problem: Problem,
    pub file: String,
    pub line: usize,
}

impl Failure {
    fn unreadable() -> Self {
        Self {
            problem: Problem::UnreadableRecord,
            file: String::new(),
            line: 0,
        }
    }

    fn described(&self) -> String {
        if *self == Self::unreadable() {
            return self.problem.message().to_string();
        }
        let message = self.problem.message();
        format!("{message} ({}, line {})", self.file, self.line)
    }

    fn parse(text: &str) -> Option<Self> {
        let found: Value = serde_json::from_str(text).ok()?;
        let name = found["problem"].as_str()?;
        let problem = Problem::ALL
            .into_iter()
            .find(|problem| problem.name() == name)?;
        let file = found["file"].as_str()?;
        let line = usize::try_from(found["line"].as_u64()?).ok()?;
        let known = file.is_empty() || file_index(file).is_some();
        (found["v"] == 1 && known).then(|| Self {
            problem,
            file: file.to_string(),
            line,
        })
    }

    fn to_text(&self) -> String {
        let name = self.problem.name();
        json!({ "v": 1, "problem": name, "file": self.file, "line": self.line }).to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    Intact {
        entries: usize,
        files: usize,
        first_seq: Option<u64>,
        last_seq: Option<u64>,
    },
    Failed(Failure),
}

impl Verification {
    /// `AuditVerification`, as the page reads it.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Intact {
                entries,
                files,
                first_seq,
                last_seq,
            } => json!({ "ok": true, "entries": entries, "files": files,
                "firstSeq": first_seq, "lastSeq": last_seq }),
            Self::Failed(failure) => json!({ "ok": false, "problem": failure.problem.name(),
                "file": failure.file, "line": failure.line, "message": failure.problem.message() }),
        }
    }
}

/// `AuditStatus`, as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub entries: usize,
    pub files: usize,
    pub bytes: u64,
    pub last_seq: u64,
    pub last_at: Option<String>,
    pub healthy: bool,
    pub problem: Option<String>,
}

// ---- the chain ------------------------------------------------------------------------------------------------------

/// A place in the chain: the number of an entry and its hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Mark {
    seq: u64,
    hash: String,
}

impl Mark {
    fn of(entry: &Entry) -> Self {
        Self {
            seq: entry.seq,
            hash: entry.hash.clone(),
        }
    }

    fn is(&self, entry: &Entry) -> bool {
        self.seq == entry.seq && self.hash == entry.hash
    }

    fn read(value: &Value) -> Option<Self> {
        let seq = value["seq"].as_u64().filter(|&seq| seq >= 1)?;
        let hash = value["hash"].as_str().filter(|hash| is_hash(hash))?;
        Some(Self {
            seq,
            hash: hash.to_string(),
        })
    }
}

/// Where the retained log begins (`head`), where it will begin once the oldest file, which is being taken away, is gone
/// (`pruning`), and the newest entry that was written (`tail`).
#[derive(Debug, Clone)]
struct Anchor {
    head: Mark,
    pruning: Option<Mark>,
    tail: Mark,
}

impl Anchor {
    fn read(text: &str) -> Option<Self> {
        let found: Value = serde_json::from_str(text).ok()?;
        let head = Mark::read(&found["head"])?;
        let tail = Mark::read(&found["tail"])?;
        let pruning = match found.get("pruning") {
            None => None,
            Some(mark) => {
                Some(Mark::read(mark).filter(|mark| mark.seq > head.seq && mark.seq <= tail.seq)?)
            }
        };
        (found["v"] == 1 && head.seq <= tail.seq).then_some(Self {
            head,
            pruning,
            tail,
        })
    }

    fn to_text(&self) -> String {
        let mut text = json!({ "v": 1, "head": self.head, "tail": self.tail });
        if let Some(pruning) = &self.pruning {
            text["pruning"] = json!(pruning);
        }
        text.to_string()
    }
}

fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn parse_entry(line: &str) -> Result<Entry, Problem> {
    let found: Value = serde_json::from_str(line).map_err(|_| Problem::BadLine)?;
    // A null is no value of any field.
    let whole = found
        .as_object()
        .is_some_and(|fields| fields.values().all(|field| !field.is_null()));
    let entry: Entry = whole
        .then(|| serde_json::from_value(found).ok())
        .flatten()
        .ok_or(Problem::BadEntry)?;
    let valid = entry.v == 1 && entry.seq >= 1 && is_hash(&entry.prev) && is_hash(&entry.hash);
    valid.then_some(entry).ok_or(Problem::BadEntry)
}

/// SHA-256 of the fields in their fixed order, `prev` included, as Electron's `entryHash`.
fn hash_of(entry: &Entry) -> String {
    let body = Entry {
        hash: String::new(),
        ..entry.clone()
    };
    hex(&Sha256::digest(
        serde_json::to_string(&body).unwrap_or_default(),
    ))
}

/// The entry of a record, its words as the record may keep them.
fn entry_of(record: &Record, private: bool, seq: u64, ts: String, prev: String) -> Entry {
    let kept = |text: &str, max: usize, keep: fn(&str) -> String| -> Option<String> {
        (!text.is_empty()).then(|| single_line(&keep(text), max))
    };
    // In a private session, what a step was about is left out (`Task.record`).
    let hidden = private
        && matches!(
            record.event,
            EventType::Task
                | EventType::Decision
                | EventType::Approval
                | EventType::Result
                | EventType::Taint
        );
    let summary = record.summary.as_deref().filter(|_| !hidden);
    let note = record
        .note
        .as_deref()
        .filter(|_| !hidden || record.event == EventType::Task);
    let decided = matches!(record.event, EventType::Decision | EventType::Approval);
    let risk = record.kind.filter(|_| decided).and_then(risk_of);
    Entry {
        v: 1,
        seq,
        ts,
        event: record.event,
        task_id: None,
        actor: kept(record.actor, 40, for_the_program),
        kind: record.kind.and_then(|kind| kept(kind, 100, for_the_kind)),
        verdict: record.verdict,
        code: record.code.and_then(|code| kept(code, 40, for_the_program)),
        risk: risk.and_then(|risk| kept(risk, 20, for_the_program)),
        outcome: record.outcome,
        summary: summary.and_then(|text| kept(text, 200, for_the_record)),
        detail: None,
        duration_ms: record.duration_ms.map(Into::into),
        note: note.and_then(|text| kept(text, 300, for_the_program)),
        prev,
        hash: String::new(),
    }
}

/// The time as `toISOString` writes it.
fn timestamp(at: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(at)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// What puts the end of the newest file right, when the last write to it did not end.
enum Mend {
    LineBreak(String),
    Truncate(String, u64),
}

#[derive(Default)]
struct State {
    /// The newest entry.
    last: Option<Mark>,
    /// The record of the ends, which the files are held to.
    anchor: Option<Anchor>,
    /// The entry that each file begins with.
    starts: HashMap<String, Mark>,
    failed: bool,
    problem: Option<String>,
    /// Held as failed only for a last line that waits to be put right.
    held: bool,
    /// What was found failing first, and whether that is still to be written down.
    failure: Option<Failure>,
    unwritten: bool,
    /// The newest entry when it failed: what follows is the log's own.
    failed_at: Option<u64>,
    mend: Option<Mend>,
    /// The kind of the model's question that the newest entry is.
    model_question: Option<&'static str>,
}

type Clock = Box<dyn Fn() -> i64 + Send>;

struct Chain {
    storage: Box<dyn Storage>,
    clock: Clock,
    max_file_bytes: u64,
    max_files: usize,
    opened: bool,
    state: State,
}

impl Chain {
    fn seq(&self) -> u64 {
        self.state.last.as_ref().map_or(0, |last| last.seq)
    }

    fn open(&mut self) -> io::Result<()> {
        self.state = State::default();
        let torn = self.repair_the_end()?;
        let stored = self.load_anchor();
        self.state.anchor.clone_from(&stored);
        self.load_failure();
        // The newest entry may not be named by the record of the ends yet: a stop came between the two.
        let result = self.check(1)?;
        if let Verification::Failed(failure) = &result {
            // A last line that waits to be put right was not changed by anybody: the log is held for it, and no more.
            let waiting = self.state.mend.is_some() && failure.problem == Problem::BadLine;
            self.fail(failure, !waiting);
            self.state.held = waiting && self.state.failure.is_none();
        }
        self.state.last = self.last_good_entry()?;
        if self.state.failed {
            self.state.failed_at = Some(self.seq());
        }
        let intact = matches!(result, Verification::Intact { .. }) && !self.state.failed;
        if intact {
            let last = self.state.last.clone();
            self.settle(stored.as_ref(), last.as_ref())?;
        }
        if torn {
            self.note(TORN);
        }
        if intact && stored.is_none() && self.state.last.is_some() {
            self.note(NO_RECORD);
        }
        Ok(())
    }

    fn append(&mut self, record: &Record, private: bool) -> io::Result<()> {
        self.let_go()?;
        // What could not be written down when it was found is tried again with each entry.
        self.write_failure();
        let (seq, prev) = self.state.last.as_ref().map_or_else(
            || (1, GENESIS.to_string()),
            |last| (last.seq.saturating_add(1), last.hash.clone()),
        );
        let mut entry = entry_of(record, private, seq, timestamp((self.clock)()), prev);
        entry.hash = hash_of(&entry);
        let mut line = serde_json::to_string(&entry).map_err(io::Error::other)?;
        line.push('\n');
        self.mend_the_end()?;
        let file = self.file_for(line.len() as u64)?;
        let before = self.storage.size(&file)?;
        let mark = Mark::of(&entry);
        // The entry is on record once the record of the ends names it: until then a cut of the end would not be found.
        if let Err(error) = self
            .storage
            .append(&file, &line)
            .and_then(|()| self.remember(&mark))
        {
            // What of it reached the file goes again, so that the next one does not run on after it.
            self.state.mend = Some(Mend::Truncate(file, before));
            self.try_to_mend();
            return Err(error);
        }
        let asked = record.event == EventType::Decision
            && record.verdict == Some(Verdict::Ask)
            && record.actor == "model";
        self.state.model_question = record.kind.filter(|_| asked);
        if before == 0 {
            self.state
                .starts
                .entry(file)
                .or_insert_with(|| mark.clone());
        }
        self.state.last = Some(mark);
        if let Err(error) = self.prune() {
            // The entry is on record: the files are tried again with the next one.
            eprintln!("Old Guardian audit files could not be removed: {error}");
        }
        Ok(())
    }

    /// The newest entry is the end of the log; the first is also where it begins.
    fn remember(&mut self, mark: &Mark) -> io::Result<()> {
        if self.state.failed {
            return Ok(());
        }
        let head = self.state.anchor.as_ref().map(|anchor| anchor.head.clone());
        let next = Anchor {
            head: head.unwrap_or_else(|| mark.clone()),
            pruning: None,
            tail: mark.clone(),
        };
        self.store(&next)?;
        self.state.anchor = Some(next);
        Ok(())
    }

    fn store(&self, anchor: &Anchor) -> io::Result<()> {
        self.storage.write_kept(Kept::Anchor, &anchor.to_text())
    }

    /// The record of the ends, where no step waits for it: the next entry writes it again.
    fn keep(&self) {
        if let Some(anchor) = &self.state.anchor
            && let Err(error) = self.store(anchor)
        {
            eprintln!(
                "The record of the ends of the Guardian audit log could not be written: {error}"
            );
        }
    }

    fn recent(&self, limit: usize) -> io::Result<Vec<Entry>> {
        let mut found = Vec::new();
        for name in self.storage.list()?.iter().rev() {
            if found.len() >= limit {
                break;
            }
            let text = self.storage.read(name)?;
            let more = limit - found.len();
            found.extend(
                text.rsplit('\n')
                    .filter_map(|line| parse_entry(line).ok())
                    .take(more),
            );
        }
        Ok(found)
    }

    /// Checks every hash, link and number. A log that fails is failed until it is cleared, and says what it found first
    /// even when its files check out again.
    fn verify(&mut self) -> io::Result<Verification> {
        self.write_failure();
        let result = self.check(0)?;
        match &result {
            // A last line that waits to be put right was not changed by anybody.
            Verification::Failed(failure) if self.state.mend.is_none() => self.fail(failure, true),
            Verification::Intact { .. } => {
                if let Some(failure) = &self.state.failure {
                    return Ok(Verification::Failed(failure.clone()));
                }
            }
            Verification::Failed(_) => {}
        }
        Ok(result)
    }

    /// `unrecorded` is how many entries after the newest one that the record of the ends names are taken for what a stop
    /// leaves.
    fn check(&self, unrecorded: u64) -> io::Result<Verification> {
        let names = self.storage.list()?;
        let anchor = self.state.anchor.as_ref();
        let tail = anchor.map(|anchor| &anchor.tail);
        let mut previous: Option<Mark> = None;
        let mut first_seq = None;
        let mut entries = 0;
        for name in &names {
            let text = self.storage.read(name)?;
            for (index, line) in text.split('\n').enumerate() {
                if line.is_empty() {
                    continue;
                }
                let failed = |problem| {
                    Ok(Verification::Failed(Failure {
                        problem,
                        file: name.clone(),
                        line: index + 1,
                    }))
                };
                let entry = match parse_entry(line) {
                    Ok(entry) => entry,
                    Err(problem) => return failed(problem),
                };
                match &previous {
                    None => {
                        if entry.seq == 1 && entry.prev != GENESIS {
                            return failed(Problem::BrokenChain);
                        }
                        // While the oldest file is being taken away it may begin where it will once that is done.
                        if let Some(anchor) = anchor
                            && !anchor.head.is(&entry)
                            && !anchor.pruning.as_ref().is_some_and(|mark| mark.is(&entry))
                        {
                            return failed(Problem::HeadMissing);
                        }
                    }
                    Some(previous) => {
                        if previous.seq.checked_add(1) != Some(entry.seq) {
                            return failed(Problem::SequenceGap);
                        }
                        if entry.prev != previous.hash {
                            return failed(Problem::BrokenChain);
                        }
                    }
                }
                if hash_of(&entry) != entry.hash {
                    return failed(Problem::HashMismatch);
                }
                if let Some(tail) = tail {
                    if entry.seq == tail.seq && entry.hash != tail.hash {
                        return failed(Problem::HashMismatch);
                    }
                    let own = self.state.failed_at.is_none_or(|at| entry.seq <= at);
                    if entry.seq > tail.seq.saturating_add(unrecorded) && own {
                        return failed(Problem::ExtraEntries);
                    }
                }
                first_seq = first_seq.or(Some(entry.seq));
                entries += 1;
                previous = Some(Mark::of(&entry));
            }
        }
        let last_seq = previous.map(|mark| mark.seq);
        if tail.is_some_and(|tail| last_seq.unwrap_or(0) < tail.seq) {
            return Ok(Verification::Failed(Failure {
                problem: Problem::Truncated,
                file: names.last().cloned().unwrap_or_default(),
                line: 0,
            }));
        }
        Ok(Verification::Intact {
            entries,
            files: names.len(),
            first_seq,
            last_seq,
        })
    }

    /// The log failed its check: what was found first stays found, and is written down unless it is no more than a last
    /// line that waits to be put right.
    fn fail(&mut self, failure: &Failure, lasting: bool) {
        if self.state.failed {
            return;
        }
        self.state.failed = true;
        self.state.failed_at = Some(self.seq());
        self.state.problem = Some(failure.described());
        eprintln!(
            "The Guardian audit log failed its check: {}",
            failure.described()
        );
        if lasting {
            self.state.failure = Some(failure.clone());
            self.state.unwritten = true;
            self.write_failure();
        }
    }

    fn write_failure(&mut self) {
        let failure = self.state.failure.as_ref().filter(|_| self.state.unwritten);
        let Some(text) = failure.map(Failure::to_text) else {
            return;
        };
        match self.storage.write_kept(Kept::Failure, &text) {
            Ok(()) => self.state.unwritten = false,
            Err(error) => {
                eprintln!(
                    "What the Guardian audit log found failing could not be written: {error}"
                );
            }
        }
    }

    /// Failed from now on with what the disk holds, which is not written again.
    fn hold_as_failed(&mut self, failure: Failure) {
        self.state.failed = true;
        self.state.problem = Some(failure.described());
        self.state.failure = Some(failure);
    }

    /// A log that failed a check before is failed from the start, until it is cleared.
    fn load_failure(&mut self) {
        let failure = match self.storage.read_kept(Kept::Failure) {
            Ok(None) => return,
            Ok(Some(text)) => Failure::parse(&text).unwrap_or_else(Failure::unreadable),
            Err(error) => {
                eprintln!("What the Guardian audit log found failing could not be read: {error}");
                Failure::unreadable()
            }
        };
        self.hold_as_failed(failure);
    }

    /// The record of the ends; none when there is none, or what there is is not one (it is made again). One that cannot
    /// be read holds the log as failed: it may name an end that the files no longer have.
    fn load_anchor(&mut self) -> Option<Anchor> {
        match self.storage.read_kept(Kept::Anchor) {
            Ok(text) => text.and_then(|text| Anchor::read(&text)),
            Err(error) => {
                eprintln!(
                    "The record of the ends of the Guardian audit log could not be read: {error}"
                );
                self.hold_as_failed(Failure::unreadable());
                None
            }
        }
    }

    /// A last line that has no end: a write was cut off. A whole entry gets its line break back; half of one is taken
    /// off. Returns whether half of one was taken off.
    fn repair_the_end(&mut self) -> io::Result<bool> {
        let Some(newest) = self.storage.list()?.pop() else {
            return Ok(false);
        };
        let text = self.storage.read(&newest)?;
        if text.is_empty() || text.ends_with('\n') {
            return Ok(false);
        }
        let kept = text.rfind('\n').map_or(0, |at| at + 1);
        let whole = parse_entry(&text[kept..]).is_ok();
        self.state.mend = Some(if whole {
            Mend::LineBreak(newest)
        } else {
            Mend::Truncate(newest, kept as u64)
        });
        Ok(self.try_to_mend() && !whole)
    }

    /// Whether the end of the file is as it should be: nothing is written while it is not.
    fn try_to_mend(&mut self) -> bool {
        self.mend_the_end()
            .inspect_err(|error| {
                eprintln!("The end of a Guardian audit file could not be put right: {error}");
            })
            .is_ok()
    }

    fn mend_the_end(&mut self) -> io::Result<()> {
        match &self.state.mend {
            None => return Ok(()),
            Some(Mend::LineBreak(name)) => self.storage.append(name, "\n")?,
            Some(Mend::Truncate(name, bytes)) => self.storage.truncate(name, *bytes)?,
        }
        self.state.mend = None;
        Ok(())
    }

    /// A log held only because the end of a file waited to be put right is let go once that is done.
    fn let_go(&mut self) -> io::Result<()> {
        if !self.state.held || !self.try_to_mend() {
            return Ok(());
        }
        self.state.held = false;
        self.state.failed = false;
        self.state.failed_at = None;
        self.state.problem = None;
        if let Verification::Failed(failure) = self.check(1)? {
            self.fail(&failure, true);
            return Ok(());
        }
        let stored = self.state.anchor.clone();
        let last = self.last_good_entry()?;
        self.settle(stored.as_ref(), last.as_ref())?;
        if stored.is_none() && last.is_some() {
            self.note(NO_RECORD);
        }
        Ok(())
    }

    /// The files checked out against what was written down: what each begins with is known, and the record of the ends
    /// is brought up to what is there, which is only what a stop left undone.
    fn settle(&mut self, stored: Option<&Anchor>, last: Option<&Mark>) -> io::Result<()> {
        for name in self.storage.list()? {
            if let Some(start) = self.first_entry_of(&name)? {
                self.state.starts.insert(name, start);
            }
        }
        let (Some(head), Some(tail)) = (self.first_entry()?, last) else {
            return Ok(());
        };
        let current = Anchor {
            head,
            pruning: None,
            tail: tail.clone(),
        };
        let stale =
            stored.is_none_or(|stored| stored.pruning.is_some() || stored.tail != current.tail);
        self.state.anchor = Some(current);
        if stale {
            self.keep();
        }
        Ok(())
    }

    fn first_entry(&self) -> io::Result<Option<Mark>> {
        match self.storage.list()?.first() {
            Some(oldest) => self.first_entry_of(oldest),
            None => Ok(None),
        }
    }

    fn first_entry_of(&self, name: &str) -> io::Result<Option<Mark>> {
        let text = self.storage.read(name)?;
        let line = text.split('\n').find(|line| !line.is_empty());
        Ok(line
            .and_then(|line| parse_entry(line).ok())
            .map(|entry| Mark::of(&entry)))
    }

    fn last_good_entry(&self) -> io::Result<Option<Mark>> {
        Ok(self.recent(1)?.first().map(Mark::of))
    }

    /// A note of the log's own.
    fn note(&mut self, text: &str) {
        let record = Record {
            note: Some(text.to_string()),
            ..Record::new(EventType::System, "guardian")
        };
        if let Err(error) = self.append(&record, false) {
            eprintln!("A note could not be written to the Guardian audit log: {error}");
        }
    }

    fn file_for(&self, incoming: u64) -> io::Result<String> {
        let Some(current) = self.storage.list()?.pop() else {
            return Ok(file_name(1));
        };
        let size = self.storage.size(&current)?;
        if size > 0 && size.saturating_add(incoming) > self.max_file_bytes {
            let index = file_index(&current).unwrap_or_default();
            return Ok(file_name(index.saturating_add(1)));
        }
        Ok(current)
    }

    fn prune(&mut self) -> io::Result<()> {
        let names = self.storage.list()?;
        let gone = names.len().saturating_sub(self.max_files);
        for (index, name) in names.iter().take(gone).enumerate() {
            let next = names
                .get(index + 1)
                .and_then(|next| self.state.starts.get(next))
                .cloned();
            // The log begins with what the next file began with once this one is gone. The record of the ends says so
            // before the file goes, and that it has after, so that a stop between the two is not taken for a cut.
            let moves = self.state.anchor.clone().zip(next);
            let moves = moves.filter(|_| !self.state.failed);
            if let Some((anchor, next)) = &moves {
                let marked = Anchor {
                    pruning: Some(next.clone()),
                    ..anchor.clone()
                };
                self.store(&marked)?;
                self.state.anchor = Some(marked);
            }
            self.storage.remove(name)?;
            self.state.starts.remove(name);
            if let Some((anchor, next)) = moves {
                self.state.anchor = Some(Anchor {
                    head: next,
                    pruning: None,
                    tail: anchor.tail,
                });
                self.keep();
            }
        }
        Ok(())
    }

    fn status(&self) -> io::Result<Status> {
        let names = self.storage.list()?;
        let (mut bytes, mut entries) = (0, 0);
        for name in &names {
            // The size is for the screen, and no check.
            bytes += self.storage.size(name).unwrap_or_default();
            let text = self.storage.read(name)?;
            entries += text.split('\n').filter(|line| !line.is_empty()).count();
        }
        Ok(Status {
            entries,
            files: names.len(),
            bytes,
            last_seq: self.seq(),
            last_at: self.recent(1)?.pop().map(|entry| entry.ts),
            healthy: !self.state.failed,
            problem: self.state.problem.clone(),
        })
    }

    /// Deletes every file and starts a new chain, whose first entry says so.
    fn clear(&mut self) -> io::Result<usize> {
        match self.take_everything_away() {
            Ok(removed) => {
                self.state = State::default();
                let record = Record {
                    note: Some(CLEARED.to_string()),
                    ..Record::new(EventType::System, "user")
                };
                self.append(&record, false)?;
                Ok(removed)
            }
            Err(error) => {
                // What is gone of it is told now, not at the next check.
                let _ = self.verify();
                Err(error)
            }
        }
    }

    /// The files, then the record of the ends, then what was found failing, which is forgotten only once nothing is left
    /// that it was found in.
    fn take_everything_away(&self) -> io::Result<usize> {
        let names = self.storage.list()?;
        for name in &names {
            self.storage.remove(name)?;
        }
        self.storage.remove_kept(Kept::Anchor)?;
        self.storage.remove_kept(Kept::Failure)?;
        Ok(names.len())
    }
}

// ---- the log ---------------------------------------------------------------------------------------------------------

/// The audit log, safe to write from several threads: its entries go one after another. It is opened, and its files
/// checked, on the first use.
pub struct AuditLog {
    chain: Mutex<Chain>,
    /// A private session is on: what a step was about is left out.
    private: AtomicBool,
    /// Requests that began in a private session and still run.
    holds: AtomicUsize,
}

/// Held while a request that began in a private session runs: its words stay out of the log, also once it has ended.
pub struct PrivateHold(Arc<AuditLog>);

impl Drop for PrivateHold {
    fn drop(&mut self) {
        self.0.holds.fetch_sub(1, Ordering::SeqCst);
    }
}

impl AuditLog {
    pub fn new(storage: impl Storage + 'static, clock: impl Fn() -> i64 + Send + 'static) -> Self {
        let chain = Chain {
            storage: Box::new(storage),
            clock: Box::new(clock),
            max_file_bytes: MAX_FILE_BYTES,
            max_files: MAX_FILES,
            opened: false,
            state: State::default(),
        };
        Self {
            chain: Mutex::new(chain),
            private: AtomicBool::new(false),
            holds: AtomicUsize::new(0),
        }
    }

    /// A new file begins past `bytes`, and no more than `files` are kept.
    pub fn with_limits(mut self, bytes: u64, files: usize) -> Self {
        let chain = self.chain.get_mut().unwrap_or_else(PoisonError::into_inner);
        chain.max_file_bytes = bytes;
        chain.max_files = files;
        self
    }

    fn chain(&self) -> io::Result<MutexGuard<'_, Chain>> {
        let mut chain = self.chain.lock().unwrap_or_else(PoisonError::into_inner);
        if !chain.opened {
            chain.open()?;
            chain.opened = true;
        }
        Ok(chain)
    }

    /// Writes the records, an entry each, none after one that could not be written: what waits for its entry does not
    /// run when this fails.
    pub fn record(&self, records: &[Record]) -> io::Result<()> {
        if records.is_empty() {
            return Ok(());
        }
        let private = self.private.load(Ordering::SeqCst) || self.holds.load(Ordering::SeqCst) > 0;
        let mut chain = self.chain()?;
        for record in records {
            let repeated =
                record.once && record.kind.is_some() && record.kind == chain.state.model_question;
            if !repeated {
                chain.append(record, private)?;
            }
        }
        Ok(())
    }

    /// What `Platform::record_model_step` carries: a model's step, or what became of a saved workflow.
    pub fn record_step(&self, step: &Value) -> io::Result<()> {
        self.record(&step_records(step, &Local))
    }

    /// The newest entries first; lines that cannot be read are skipped (`verify` reports them).
    pub fn recent(&self, limit: usize) -> io::Result<Vec<Entry>> {
        self.chain()?.recent(limit)
    }

    pub fn status(&self) -> io::Result<Status> {
        self.chain()?.status()
    }

    pub fn verify(&self) -> io::Result<Verification> {
        self.chain()?.verify()
    }

    /// Deletes the log and starts anew; how many files went.
    pub fn clear(&self) -> io::Result<usize> {
        self.chain()?.clear()
    }

    pub fn set_private(&self, on: bool) {
        self.private.store(on, Ordering::SeqCst);
    }

    pub fn hold_private(self: &Arc<Self>) -> PrivateHold {
        self.holds.fetch_add(1, Ordering::SeqCst);
        PrivateHold(Arc::clone(self))
    }
}

/// The log of `folder`, one for the whole process: two would each chain their own entries into its files.
pub fn shared(folder: &Path) -> Arc<AuditLog> {
    static LOGS: Mutex<Vec<(PathBuf, Arc<AuditLog>)>> = Mutex::new(Vec::new());
    let mut logs = LOGS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, log)) = logs.iter().find(|(at, _)| at == folder) {
        return Arc::clone(log);
    }
    let storage = Folder::new(folder.to_path_buf());
    let log = Arc::new(AuditLog::new(storage, || Utc::now().timestamp_millis()));
    logs.push((folder.to_path_buf(), Arc::clone(&log)));
    log
}

// ---- what is put on record -------------------------------------------------------------------------------------------

/// A step of a model, as `Platform::record_model_step` carries it to the log (`AuditLog::record_step`).
pub fn model_step(command: &str, slots: &Value, verdict: &str, read_only: bool) -> Value {
    json!({ "command": command, "verdict": verdict, "slots": slots, "readOnly": read_only })
}

/// Steps of a saved workflow that Guardian keeps off limits ("app-blocked"), refuses in read-only mode ("read-only") or
/// only suggests ("suggest-only"), with how many steps came before them.
pub fn workflow_refused(code: &str, before: usize, steps: &[(&str, Value)]) -> Value {
    json!({ "workflow": "refused", "code": code, "before": before, "steps": steps })
}

/// The answer to the window that lists the steps of a workflow and asks whether to run them.
pub fn workflow_answered(yes: bool, steps: &[(&str, Value)]) -> Value {
    json!({ "workflow": "answered", "yes": yes, "steps": steps })
}

pub fn workflow_started() -> Value {
    json!({ "workflow": "started" })
}

/// `cards` are what the steps came to.
pub fn workflow_ended(stopped: bool, cards: &[Value]) -> Value {
    let outcome = if stopped {
        "cancelled"
    } else if cards.iter().any(|card| card["tone"] == "error") {
        "failed"
    } else {
        "ok"
    };
    json!({ "workflow": "ended", "outcome": outcome })
}

/// A saved workflow that was recorded ("recorded") or changed ("edited") after a yes in a window of the system; none of
/// its words.
pub fn workflow_saved(how: &str, steps: usize) -> Value {
    json!({ "workflow": how, "count": steps })
}

/// What a value of `Platform::record_model_step` puts on record.
pub fn step_records(step: &Value, zone: &dyn Zone) -> Vec<Record> {
    match step["workflow"].as_str() {
        Some(event) => workflow_records(event, step, zone),
        None => vec![model_record(step, zone)],
    }
}

fn model_record(step: &Value, zone: &dyn Zone) -> Record {
    let command = step["command"].as_str().unwrap_or_default();
    let (kind, summary) = step_of(command, &step["slots"], zone);
    let asks_itself = matches!(command, "power" | "recycle-bin");
    let (event, verdict, code, outcome) = match step["verdict"].as_str().unwrap_or_default() {
        "approved" => (EventType::Approval, None, None, Some(Outcome::Approved)),
        // Shutting down, restarting, sleeping and emptying the bin ask on their own.
        "run" if asks_itself => (
            EventType::Decision,
            Some(Verdict::Ask),
            Some("always-ask"),
            None,
        ),
        "run" => (EventType::Decision, Some(Verdict::Allow), None, None),
        "asked" => (EventType::Decision, Some(Verdict::Ask), None, None),
        verdict => {
            let code = match verdict {
                "suggested" => "suggest-only",
                _ if step["readOnly"] == true => "read-only",
                _ if command == "screenshot" => "capability-off",
                _ => "app-blocked",
            };
            (EventType::Decision, Some(Verdict::Deny), Some(code), None)
        }
    };
    Record {
        kind,
        summary,
        verdict,
        code,
        outcome,
        ..Record::new(event, "model")
    }
}

fn workflow_records(event: &str, step: &Value, zone: &dyn Zone) -> Vec<Record> {
    let steps = step["steps"].as_array().into_iter().flatten();
    let before = step["before"].as_u64().unwrap_or_default();
    // A workflow's own words are not copied: its steps are said by their number and command (`underCeiling`).
    let numbered = (1..).zip(steps).map(|(at, one)| {
        let command = one[0].as_str().unwrap_or_default();
        let number = before.saturating_add(at);
        Record {
            kind: step_of(command, &one[1], zone).0,
            summary: Some(format!("Workflow step {number}: {command}")),
            ..Record::new(EventType::Approval, "workflow")
        }
    });
    let task = |note: &str| Record {
        note: Some(note.to_string()),
        ..Record::new(EventType::Task, "workflow")
    };
    match event {
        "refused" => {
            let code = match step["code"].as_str() {
                Some("read-only") => "read-only",
                Some("suggest-only") => "suggest-only",
                _ => "app-blocked",
            };
            numbered
                .map(|record| Record {
                    event: EventType::Decision,
                    verdict: Some(Verdict::Deny),
                    code: Some(code),
                    ..record
                })
                .collect()
        }
        "answered" => {
            let outcome = if step["yes"] == true {
                Outcome::Approved
            } else {
                Outcome::Declined
            };
            numbered
                .map(|record| Record {
                    outcome: Some(outcome),
                    ..record
                })
                .collect()
        }
        "started" => vec![Record {
            summary: Some("Run of a saved workflow".to_string()),
            ..task("started")
        }],
        "ended" => vec![Record {
            outcome: Some(match step["outcome"].as_str() {
                Some("ok") => Outcome::Ok,
                Some("failed") => Outcome::Failed,
                _ => Outcome::Cancelled,
            }),
            ..task("ended")
        }],
        "recorded" | "edited" => {
            let what = if event == "recorded" {
                "Saved a recorded workflow"
            } else {
                "Changed a saved workflow"
            };
            let count = step["count"].as_u64().unwrap_or_default();
            vec![Record {
                summary: Some(format!("{what}: {count} steps")),
                outcome: Some(Outcome::Approved),
                ..Record::new(EventType::Settings, "workflow")
            }]
        }
        _ => Vec::new(),
    }
}

/// The site of a page, never its path or its query, which may carry words.
fn host(slots: &Value) -> String {
    let named = slots["host"].as_str().map(str::to_string);
    named
        .or_else(|| {
            let url = url::Url::parse(slots["url"].as_str()?).ok()?;
            url.host_str().map(str::to_string)
        })
        .unwrap_or_else(|| "a page".to_string())
}

/// The kind of a step of `command` with its `slots`, and what the record says of it, in the words of the Electron app's
/// tools (`commandTools.ts`, `effects.ts`): never the text of a note, the place of a forecast, a word looked up or more
/// of an address than its site.
fn step_of(
    command: &str,
    slots: &Value,
    zone: &dyn Zone,
) -> (Option<&'static str>, Option<String>) {
    let text = |name: &str| slots[name].as_str().unwrap_or_default();
    let action = text("action");
    let when = || {
        let at = zone.local(slots["at"].as_i64().unwrap_or_default());
        at.format("%a %-d %b %H:%M").to_string()
    };
    let (kind, summary): (&str, String) = match command {
        "open-app" => ("app.open", format!("Open {}", text("query"))),
        "close-app" => ("app.close", format!("Close {}", text("query"))),
        "window-control" if action == "close" => ("app.close", "Close the window in front".into()),
        "window-control" => ("app.focus", format!("Switch to {}", text("name"))),
        "open-website" => ("app.open", format!("Open {} in the browser", host(slots))),
        "web-search" => (
            "app.open",
            format!("Search the web for \"{}\"", text("query")),
        ),
        "youtube" => (
            "app.open",
            format!("Search YouTube for \"{}\"", text("query")),
        ),
        "settings-pages" => {
            let page = text("page");
            ("app.open", format!("Open the {page} settings of Windows"))
        }
        "found-file" => ("app.open", "Open a found file".into()),
        "organize-files" => ("file.move", "Sort the files of a folder".into()),
        "rename-files" => ("file.move", "Rename files".into()),
        "undo-file-changes" => ("file.move", "Put files back".into()),
        "find-duplicates" | "suggest-organization" | "search-everything" => {
            ("file.list", "Look through files".into())
        }
        "summarize-document" => ("file.read", "Summarize a document".into()),
        "clipboard-writing" => ("clipboard.read", "Rewrite what was copied".into()),
        "paste-into" => (
            "clipboard.paste",
            "Paste what was copied into an app".into(),
        ),
        "clipboard-history" if action == "list" => {
            ("clipboard.read", "Show the clipboard history".into())
        }
        "clipboard-history" if matches!(action, "recopy" | "pin" | "unpin" | "restore") => {
            ("clipboard.write", "Change the clipboard".into())
        }
        "workspace" if action == "start" => ("app.open", "Start a workspace".into()),
        "workspace" if action == "capture" => ("note.write", "Save a workspace".into()),
        "weather" if text("place").is_empty() => ("info.query", "Look up the weather".into()),
        "weather" => ("info.lookup", "Look up the weather on the internet".into()),
        "define" => (
            "info.lookup",
            "Look up a word in the dictionary on the internet".into(),
        ),
        "calculate" => ("info.query", format!("Calculate {}", text("source"))),
        "convert" => {
            let value = slots["value"].as_f64().unwrap_or_default();
            let (from, to) = (text("from"), text("to"));
            ("info.query", format!("Convert {value} {from} to {to}"))
        }
        "datetime" => ("info.query", "Look up the time".into()),
        "briefing" => ("info.query", "Prepare the daily briefing".into()),
        "battery" => ("system.info", "Read the battery".into()),
        "system-info" => ("system.info", "Read system information".into()),
        "volume" | "brightness" if action == "get" => {
            ("system.info", format!("Read the {command}"))
        }
        "volume" => ("system.volume", "Change the volume".into()),
        "brightness" => ("system.brightness", "Change the brightness".into()),
        "dark-mode" => match text("mode") {
            "" => ("system.theme", "Switch between light and dark mode".into()),
            mode => ("system.theme", format!("Switch to {mode} mode")),
        },
        "lock" => ("power.lock", "Lock the PC".into()),
        "power" if action == "shutdown" => ("power.shutdown", "Shut down the PC".into()),
        "power" if action == "restart" => ("power.restart", "Restart the PC".into()),
        "power" if action == "sleep" => ("power.sleep", "Put the PC to sleep".into()),
        "recycle-bin" => ("trash.empty", "Empty the Recycle Bin".into()),
        "media" => ("input.key", "Control what is playing".into()),
        "screenshot" => ("file.write", "Take a screenshot".into()),
        "timer" | "alarm" | "reminder" if action == "list" => {
            ("info.query", format!("List the {command}s"))
        }
        "timer" | "alarm" | "reminder" if action == "cancel" => {
            ("timer.set", format!("Cancel the {command}s"))
        }
        "timer" => {
            // "5 minute" and not "5-minute": a word of letters and digits is not kept.
            let seconds = slots["durationMs"].as_i64().unwrap_or_default() / 1000;
            let length = match (seconds % 3600, seconds % 60) {
                (0, _) => format!("{} hour", seconds / 3600),
                (_, 0) => format!("{} minute", seconds / 60),
                _ => format!("{seconds} second"),
            };
            let label = match text("label") {
                "" => String::new(),
                label => format!(" for {label}"),
            };
            ("timer.set", format!("Start a {length} timer{label}"))
        }
        "alarm" => ("timer.set", format!("Set an alarm for {}", when())),
        "reminder" => {
            let what = text("text");
            ("timer.set", format!("Remind you \"{what}\" on {}", when()))
        }
        "notes" if action == "add" => ("note.write", "Save a note".into()),
        "notes" if action == "list" => ("info.query", "List the notes".into()),
        "notes" if action == "delete-last" => ("note.delete", "Delete the latest note".into()),
        "notes" if action == "clear" => ("note.clear", "Delete all notes".into()),
        "search-files" => ("file.list", "Look for files and folders".into()),
        "arrange-windows" => ("window.arrange", "Arrange windows".into()),
        "focus" if action == "start" || action == "extend" => {
            ("window.arrange", "Start focus mode".into())
        }
        "dictate" => ("input.type", "Start dictation".into()),
        "circle-to-search" => ("screen.capture", "Open Circle to Search".into()),
        "copy-that" => ("clipboard.write", "Copy the last answer".into()),
        _ => {
            let summary = (!command.is_empty()).then(|| format!("Run {command}"));
            return (None, summary);
        }
    };
    let kind = KINDS.iter().find(|(name, _)| *name == kind);
    (kind.map(|&(name, _)| name), Some(summary))
}

// ---- questions, stops, settings and private sessions -------------------------------------------------------------

/// What happens to a question that waits for a yes (`confirm.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Asked,
    Approved,
    /// By its own Cancel.
    Declined,
    /// A stop, Esc, the bar put away or a forgotten conversation took it away.
    Withdrawn,
    Expired,
    /// What the yes came to.
    Answered(Outcome),
}

impl Confirmation {
    /// What a yes came to, from the answer that its button got.
    pub fn answered(answer: &Value) -> Self {
        Self::Answered(match answer["status"].as_str() {
            Some("executed") if answer["card"]["tone"] != "error" => Outcome::Ok,
            Some("executed" | "failed") => Outcome::Failed,
            _ => Outcome::Cancelled,
        })
    }
}

/// The records of a question or of its answer. A model's steps are written as they are asked and approved
/// (`model_step`), so for them only what the question alone knows is added.
pub fn confirmation_records(pending: &Pending, event: Confirmation) -> Vec<Record> {
    let one = |kind: &'static str, summary: String| vec![(Some(kind), Some(summary))];
    let steps = match pending {
        Pending::ForceClose { name, .. } => one("app.forceClose", format!("Force close {name}")),
        Pending::DeleteNote { .. } => one("note.delete", "Delete the latest note".into()),
        Pending::CancelTimers { kind, ids } => {
            let (count, what) = (ids.len(), kind.name());
            let s = if count == 1 { "" } else { "s" };
            one("timer.set", format!("Cancel {count} {what}{s}"))
        }
        Pending::EmptyBin => one("trash.empty", "Empty the Recycle Bin".into()),
        Pending::ClearClipboard | Pending::ClearNotchClipboard => {
            one("clipboard.write", "Clear the clipboard history".into())
        }
        Pending::Write(_) => one(
            "clipboard.read",
            "Give what was copied to a model in the cloud".into(),
        ),
        Pending::Paste(_) => one(
            "clipboard.paste",
            "Paste what was copied into a window".into(),
        ),
        Pending::StartWorkspace { workspace, .. } => one(
            "app.open",
            format!("Start the workspace {}", workspace.name),
        ),
        Pending::ReplaceWorkspace { workspace, .. } => one(
            "note.write",
            format!("Keep the open windows as the workspace {}", workspace.name),
        ),
        Pending::DeleteWorkspace { .. } => one("note.delete", "Delete a saved workspace".into()),
        Pending::ChangeFiles(plan) if plan.kind == PlanKind::Rename => {
            one("file.move", "Rename files".into())
        }
        Pending::ChangeFiles(_) => one("file.move", "Move files into folders".into()),
        Pending::UndoChange { .. } => one("file.move", "Put files back".into()),
        Pending::RemoveCopies(_) => one("file.delete", "Move copies to the Recycle Bin".into()),
        Pending::Summarize(_) => one(
            "file.read",
            "Give a document to a model in the cloud to summarize".into(),
        ),
        Pending::Power(PowerAction::Shutdown) => one("power.shutdown", "Shut down the PC".into()),
        Pending::Power(PowerAction::Restart) => one("power.restart", "Restart the PC".into()),
        Pending::Power(PowerAction::Sleep) => one("power.sleep", "Put the PC to sleep".into()),
        Pending::Steps { steps, .. } => steps
            .iter()
            .map(|(command, slots)| step_of(command, slots, &Local))
            .collect(),
    };
    let model = matches!(pending, Pending::Steps { .. });
    let actor = if model { "model" } else { "user" };
    let code = (!model).then_some("always-ask");
    let answers = |outcome: Outcome| -> Vec<Record> {
        steps
            .iter()
            .map(|(kind, _)| Record {
                kind: *kind,
                code,
                outcome: Some(outcome),
                ..Record::new(EventType::Approval, actor)
            })
            .collect()
    };
    match event {
        Confirmation::Asked | Confirmation::Approved if model => Vec::new(),
        Confirmation::Asked => steps
            .iter()
            .map(|(kind, summary)| Record {
                kind: *kind,
                verdict: Some(Verdict::Ask),
                code,
                summary: summary.clone(),
                once: true,
                ..Record::new(EventType::Decision, actor)
            })
            .collect(),
        Confirmation::Approved => answers(Outcome::Approved),
        Confirmation::Declined => answers(Outcome::Declined),
        Confirmation::Withdrawn => answers(Outcome::Cancelled),
        Confirmation::Expired => answers(Outcome::Expired),
        Confirmation::Answered(outcome) => {
            let result = |kind| Record {
                kind,
                outcome: Some(outcome),
                ..Record::new(EventType::Result, actor)
            };
            // Which of several steps did not work is not known here: one line says that not all of them did.
            if outcome != Outcome::Ok && steps.len() > 1 {
                return vec![result(None)];
            }
            steps.iter().map(|&(kind, _)| result(kind)).collect()
        }
    }
}

/// Writes down what happened to a question in the log of `folder`; false when it could not be written. Without a folder
/// there is no log.
pub fn note_confirmation(folder: Option<&Path>, pending: &Pending, event: Confirmation) -> bool {
    let Some(folder) = folder else {
        return true;
    };
    shared(folder)
        .record(&confirmation_records(pending, event))
        .inspect_err(|error| eprintln!("Guardian's audit log could not be written: {error}"))
        .is_ok()
}

/// The PC doctor's emptying of the temporary files, which is asked first in a window of the system.
pub fn temp_cleanup(event: Confirmation) -> Record {
    let kind = Some("file.delete");
    let code = Some("always-ask");
    match event {
        Confirmation::Asked => Record {
            kind,
            code,
            verdict: Some(Verdict::Ask),
            summary: Some("Delete old temporary files".into()),
            ..Record::new(EventType::Decision, "user")
        },
        Confirmation::Answered(outcome) => Record {
            kind,
            outcome: Some(outcome),
            ..Record::new(EventType::Result, "user")
        },
        answered => Record {
            kind,
            code,
            outcome: Some(match answered {
                Confirmation::Approved => Outcome::Approved,
                Confirmation::Declined => Outcome::Declined,
                Confirmation::Expired => Outcome::Expired,
                _ => Outcome::Cancelled,
            }),
            ..Record::new(EventType::Approval, "user")
        },
    }
}

/// A stop from `source` ("esc", "voice" or "ui") with how much of what it cancelled (`describeStop`); none when nothing
/// ran.
pub fn stopped(
    source: &'static str,
    cancelled: &[(&str, usize)],
    duration_ms: u64,
) -> Option<Record> {
    let done: Vec<String> = cancelled
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(what, count)| format!("{what} {count}"))
        .collect();
    (!done.is_empty()).then(|| Record {
        note: Some(format!("cancelled {}", done.join(", "))),
        duration_ms: Some(duration_ms),
        ..Record::new(EventType::Stop, source)
    })
}

pub fn private_session(on: bool) -> Record {
    let note = if on {
        "Private session started"
    } else {
        "Private session ended"
    };
    Record {
        note: Some(note.to_string()),
        ..Record::new(EventType::Private, "user")
    }
}

/// Connecting an AI agent to the notch is asked (None), or was answered.
pub fn agent_consent(agent: &str, answer: Option<bool>) -> Record {
    let record = Record {
        kind: Some("file.write"),
        code: Some("always-ask"),
        summary: Some(format!("Connect {agent} to the notch")),
        ..Record::new(EventType::Decision, "user")
    };
    match answer {
        None => Record {
            verdict: Some(Verdict::Ask),
            ..record
        },
        Some(yes) => Record {
            event: EventType::Approval,
            outcome: Some(if yes {
                Outcome::Approved
            } else {
                Outcome::Declined
            }),
            ..record
        },
    }
}

/// A hook of Beekeeper written into an agent's settings, or taken out of them.
pub fn agent_hook(agent: &str, connected: bool, file: &str, done: bool) -> Record {
    let note = match (connected, done) {
        (true, true) => format!("{agent} connected to the notch: hook added to {file}"),
        (false, true) => format!("{agent} disconnected from the notch: hook taken out of {file}"),
        (true, false) => format!("{agent} could not be connected to the notch: {file}"),
        (false, false) => format!("{agent} could not be disconnected from the notch: {file}"),
    };
    Record {
        outcome: Some(if done { Outcome::Ok } else { Outcome::Failed }),
        note: Some(note),
        ..Record::new(EventType::Settings, "settings")
    }
}

/// A yes, a no or a choice given from the notch to an AI agent, and what came of it; `asked` is the agent and what it
/// asked.
pub fn agent_answer(asked: &str, outcome: Outcome) -> Record {
    Record {
        summary: Some(asked.to_string()),
        outcome: Some(outcome),
        ..Record::new(EventType::Approval, "user")
    }
}

/// "C:\Program Files\Notepad\Notepad.EXE" -> "notepad" (`normalizeAppName`).
fn program_name(app: &str) -> String {
    let base = app.trim().rsplit(['\\', '/']).next().unwrap_or_default();
    let base = base.to_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_string()
}

/// The access that holds for each program and window title, the strictest of the rules that name it, with the name as
/// the record may keep it.
fn effective_access(rules: &Value) -> Vec<(String, &str, String)> {
    let strictness = |access: &str| match access {
        "never" => 2,
        "ask" => 1,
        _ => 0,
    };
    let mut found: Vec<(String, &str, String)> = Vec::new();
    for rule in rules.as_array().into_iter().flatten() {
        let app = program_name(rule["app"].as_str().unwrap_or_default());
        let title = rule["title"].as_str().filter(|title| !title.is_empty());
        let access = rule["access"].as_str().unwrap_or_default();
        let key = match title {
            Some(title) => format!("{app} (title \"{title}\")"),
            None => app.clone(),
        };
        if let Some(have) = found.iter_mut().find(|(have, _, _)| *have == key) {
            if strictness(access) > strictness(have.1) {
                have.1 = access;
            }
            continue;
        }
        let shown = match title {
            Some(title) => {
                let title = for_the_name(title);
                format!("{} (title \"{title}\")", for_the_name(&app))
            }
            None => for_the_name(&app),
        };
        found.push((key, access, shown));
    }
    found
}

fn rule_changes(previous: &Value, next: &Value) -> Option<String> {
    let (before, after) = (effective_access(previous), effective_access(next));
    let mut changes = Vec::new();
    for (key, access, shown) in &after {
        match before.iter().find(|(have, _, _)| have == key) {
            None => changes.push(format!("+{shown} {access}")),
            Some((_, was, _)) if was != access => {
                changes.push(format!("{shown} {was} -> {access}"));
            }
            Some(_) => {}
        }
    }
    for (key, _, shown) in &before {
        if !after.iter().any(|(have, _, _)| have == key) {
            changes.push(format!("-{shown}"));
        }
    }
    (!changes.is_empty()).then(|| format!("app rules {}", changes.join(", ")))
}

/// What changed of the Guardian settings and of the permission for the microphone, in one line
/// (`describeGuardianChange`); none when nothing did.
pub fn settings_changed(previous: &Value, next: &Value) -> Option<Record> {
    let (old, new) = (&previous["guardian"], &next["guardian"]);
    let changed = |field: &str| old[field] != new[field];
    let text =
        |settings: &Value, field: &str| settings[field].as_str().unwrap_or_default().to_string();
    let mut parts = Vec::new();
    if changed("autonomy") {
        let (was, is) = (text(old, "autonomy"), text(new, "autonomy"));
        parts.push(format!("autonomy {was} -> {is}"));
    }
    for (field, label) in [
        ("readOnly", "read-only"),
        ("hideSecrets", "hide secrets"),
        ("coverInCaptures", "black out sensitive programs"),
    ] {
        if changed(field) {
            let on = if new[field] == true { "on" } else { "off" };
            parts.push(format!("{label} {on}"));
        }
    }
    for (field, label) in [
        ("screenAccess", "screen access"),
        ("clipboardAccess", "clipboard access"),
        ("fileAccess", "file access"),
        ("diagnosticsAccess", "diagnostics access"),
    ] {
        if changed(field) {
            let (was, is) = (text(old, field), text(new, field));
            parts.push(format!("{label} {was} -> {is}"));
        }
    }
    parts.extend(rule_changes(&old["appRules"], &new["appRules"]));
    let microphone = &next["voice"]["microphoneAllowed"];
    if previous["voice"]["microphoneAllowed"] != *microphone {
        let allowed = if *microphone == true {
            "allowed"
        } else {
            "off"
        };
        parts.push(format!("microphone {allowed}"));
    }
    (!parts.is_empty()).then(|| Record {
        note: Some(parts.join("; ")),
        ..Record::new(EventType::Settings, "settings")
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicI64;

    use super::*;
    use crate::actions::TimerKind;

    const FIRST: &str = "audit-000001.jsonl";

    /// The files of a log in memory, which a test changes as someone with the disk could.
    #[derive(Clone, Default)]
    struct Memory(Arc<Mutex<Disk>>);

    #[derive(Default)]
    struct Disk {
        files: BTreeMap<String, String>,
        anchor: Option<String>,
        failure: Option<String>,
        /// Appending fails half way, as on a full disk.
        full: bool,
    }

    impl Memory {
        fn disk(&self) -> MutexGuard<'_, Disk> {
            self.0.lock().unwrap()
        }

        fn lines(&self) -> Vec<String> {
            self.disk().files[FIRST]
                .lines()
                .map(str::to_string)
                .collect()
        }

        fn set_lines(&self, lines: &[String]) {
            let text = lines.iter().map(|line| format!("{line}\n")).collect();
            self.disk().files.insert(FIRST.to_string(), text);
        }

        fn record(disk: &mut Disk, kept: Kept) -> &mut Option<String> {
            match kept {
                Kept::Anchor => &mut disk.anchor,
                Kept::Failure => &mut disk.failure,
            }
        }
    }

    impl Storage for Memory {
        fn list(&self) -> io::Result<Vec<String>> {
            Ok(self.disk().files.keys().cloned().collect())
        }

        fn read(&self, name: &str) -> io::Result<String> {
            let found = self.disk().files.get(name).cloned();
            found.ok_or_else(|| io::ErrorKind::NotFound.into())
        }

        fn append(&self, name: &str, text: &str) -> io::Result<()> {
            let mut disk = self.disk();
            let full = disk.full;
            let written = if full { &text[..text.len() / 2] } else { text };
            disk.files
                .entry(name.to_string())
                .or_default()
                .push_str(written);
            if full {
                return Err(io::Error::other("full"));
            }
            Ok(())
        }

        fn truncate(&self, name: &str, bytes: u64) -> io::Result<()> {
            if let Some(file) = self.disk().files.get_mut(name) {
                file.truncate(usize::try_from(bytes).unwrap());
            }
            Ok(())
        }

        fn size(&self, name: &str) -> io::Result<u64> {
            Ok(self.disk().files.get(name).map_or(0, String::len) as u64)
        }

        fn remove(&self, name: &str) -> io::Result<()> {
            self.disk().files.remove(name);
            Ok(())
        }

        fn read_kept(&self, kept: Kept) -> io::Result<Option<String>> {
            Ok(Memory::record(&mut self.disk(), kept).clone())
        }

        fn write_kept(&self, kept: Kept, text: &str) -> io::Result<()> {
            *Memory::record(&mut self.disk(), kept) = Some(text.to_string());
            Ok(())
        }

        fn remove_kept(&self, kept: Kept) -> io::Result<()> {
            *Memory::record(&mut self.disk(), kept) = None;
            Ok(())
        }
    }

    /// A log over `memory` whose clock goes a second further at each entry, from 2026 on.
    fn open_log(memory: &Memory) -> AuditLog {
        let at = AtomicI64::new(1_767_225_600_000);
        AuditLog::new(memory.clone(), move || at.fetch_add(1000, Ordering::SeqCst))
    }

    fn note(text: &str) -> Record {
        Record {
            note: Some(text.to_string()),
            ..Record::new(EventType::System, "guardian")
        }
    }

    fn intact(log: &AuditLog) -> (usize, Option<u64>, Option<u64>) {
        match log.verify().unwrap() {
            Verification::Intact {
                entries,
                first_seq,
                last_seq,
                ..
            } => (entries, first_seq, last_seq),
            failed => panic!("{failed:?}"),
        }
    }

    #[test]
    fn entries_chain_and_check_out_also_after_a_restart() {
        let memory = Memory::default();
        let log = open_log(&memory);
        log.record(&[note("one"), note("two"), note("three")])
            .unwrap();
        let entries = log.recent(10).unwrap();
        let notes: Vec<_> = entries.iter().map(|e| e.note.clone().unwrap()).collect();
        assert_eq!(notes, ["three", "two", "one"]);
        assert_eq!(entries[2].prev, GENESIS);
        assert_eq!(entries[1].prev, entries[2].hash);
        assert_eq!(entries[0].ts, "2026-01-01T00:00:02.000Z");
        let status = log.status().unwrap();
        assert!(status.healthy);
        assert_eq!((status.entries, status.files, status.last_seq), (3, 1, 3));
        let again = open_log(&memory);
        again.record(&[note("four")]).unwrap();
        assert_eq!(intact(&again), (4, Some(1), Some(4)));
    }

    #[test]
    fn a_changed_a_dropped_and_a_swapped_entry_are_found_and_stay_found() {
        type Change = fn(&mut Vec<String>);
        let changes: [(Problem, Change); 3] = [
            (Problem::HashMismatch, |lines| {
                lines[1] = lines[1].replace("two", "2wo");
            }),
            (Problem::SequenceGap, |lines| {
                lines.remove(1);
            }),
            (Problem::SequenceGap, |lines| lines.swap(1, 2)),
        ];
        for (problem, change) in changes {
            let memory = Memory::default();
            let log = open_log(&memory);
            log.record(&[note("one"), note("two"), note("three")])
                .unwrap();
            let original = memory.lines();
            let mut lines = original.clone();
            change(&mut lines);
            memory.set_lines(&lines);
            let failed = Verification::Failed(Failure {
                problem,
                file: FIRST.to_string(),
                line: 2,
            });
            assert_eq!(log.verify().unwrap(), failed);
            assert!(!log.status().unwrap().healthy);
            // Put back as it was, and opened again: what was found is still said.
            memory.set_lines(&original);
            assert_eq!(open_log(&memory).verify().unwrap(), failed);
            assert_eq!(log.clear().unwrap(), 1);
            assert_eq!(intact(&log), (1, Some(1), Some(1)));
        }
    }

    #[test]
    fn entries_cut_off_either_end_or_added_to_it_are_found() {
        let problem = |change: &dyn Fn(&Memory)| {
            let memory = Memory::default();
            let log = open_log(&memory);
            log.record(&[note("one"), note("two"), note("three")])
                .unwrap();
            change(&memory);
            match open_log(&memory).verify().unwrap() {
                Verification::Failed(failure) => failure.problem,
                intact => panic!("{intact:?}"),
            }
        };
        let cut = |at: usize| {
            move |memory: &Memory| {
                let mut lines = memory.lines();
                lines.remove(at);
                memory.set_lines(&lines);
            }
        };
        assert_eq!(problem(&cut(2)), Problem::Truncated);
        assert_eq!(problem(&cut(0)), Problem::HeadMissing);
        let added = problem(&|memory| {
            let anchor = memory.disk().anchor.clone();
            open_log(memory)
                .record(&[note("four"), note("five")])
                .unwrap();
            memory.disk().anchor = anchor;
        });
        assert_eq!(added, Problem::ExtraEntries);
    }

    #[test]
    fn a_write_that_fails_or_is_cut_off_leaves_a_whole_chain() {
        let memory = Memory::default();
        let log = open_log(&memory);
        log.record(&[note("one")]).unwrap();
        memory.disk().full = true;
        assert!(log.record(&[note("two")]).is_err());
        memory.disk().full = false;
        log.record(&[note("three")]).unwrap();
        assert_eq!(intact(&log), (2, Some(1), Some(2)));
        // The power goes in the middle of a write.
        memory
            .disk()
            .files
            .get_mut(FIRST)
            .unwrap()
            .push_str("{\"v\":1,\"seq\":3,");
        let log = open_log(&memory);
        assert_eq!(intact(&log), (3, Some(1), Some(3)));
        assert_eq!(log.recent(1).unwrap()[0].note.as_deref(), Some(TORN));
    }

    #[test]
    fn files_are_rotated_and_the_oldest_let_go() {
        let memory = Memory::default();
        let log = open_log(&memory).with_limits(400, 2);
        for number in 0..10 {
            log.record(&[note(&format!("entry {number}"))]).unwrap();
        }
        assert_eq!(log.status().unwrap().files, 2);
        let (entries, first, last) = intact(&log);
        assert!(entries < 10 && first > Some(1));
        assert_eq!(last, Some(10));
        assert_eq!(intact(&open_log(&memory)), (entries, first, last));
    }

    #[test]
    fn appends_from_several_threads_make_one_chain() {
        let log = open_log(&Memory::default());
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let log = &log;
                scope.spawn(move || {
                    for number in 0..5 {
                        log.record(&[note(&format!("{thread} and {number}"))])
                            .unwrap();
                    }
                });
            }
        });
        assert_eq!(intact(&log), (20, Some(1), Some(20)));
    }

    #[test]
    fn words_are_kept_only_when_everything_about_them_is_plain() {
        for plain in [
            "Open Spotify",
            "Search the web for \"cats\"",
            "Start a 5 minute timer for Pasta",
            "Set an alarm for Tue 5 Jan 07:30",
        ] {
            assert_eq!(for_the_record(plain), plain);
        }
        for (text, why) in [
            ("my password is apple", "text that names a secret"),
            ("पासवर्ड रीसेट करें", "text that names a secret"),
            ("call 0123456789", "text with a long or odd word"),
            ("p a s s w o r d", "text with a long or odd word"),
            ("C:\\Users\\me\\a.txt", "text with structure"),
            ("line one\nline two", "text of several lines"),
            (
                "zero\u{200b}width",
                "text with hidden or look-alike characters",
            ),
        ] {
            let kept = for_the_record(text);
            assert!(kept.starts_with(&format!("[{why}, ")), "{text}: {kept}");
        }
        assert_eq!(for_the_name("Password Safe"), "Password Safe");
        assert!(for_the_name("pin: 4937").starts_with("[text that names a secret, 9 "));
    }

    #[test]
    fn a_models_step_is_recorded_without_the_words_that_are_not_kept() {
        let record = |command: &str, slots: Value, verdict: &str| {
            step_records(&model_step(command, &slots, verdict, false), &Utc).remove(0)
        };
        let shut = record("power", json!({ "action": "shutdown" }), "run");
        assert_eq!(
            (shut.kind, shut.verdict, shut.code),
            (
                Some("power.shutdown"),
                Some(Verdict::Ask),
                Some("always-ask")
            )
        );
        let summary = |command: &str, slots: Value| record(command, slots, "run").summary.unwrap();
        let note = summary("notes", json!({ "action": "add", "text": "buy milk" }));
        assert_eq!(note, "Save a note");
        let weather = summary("weather", json!({ "place": "Pune" }));
        assert_eq!(weather, "Look up the weather on the internet");
        let word = summary("define", json!({ "word": "zeal" }));
        assert_eq!(word, "Look up a word in the dictionary on the internet");
        let page = summary(
            "open-website",
            json!({ "url": "https://example.com/s?q=mine" }),
        );
        assert_eq!(page, "Open example.com in the browser");
        let refused = record("close-app", json!({ "query": "cmd" }), "refused");
        assert_eq!(
            (refused.verdict, refused.code),
            (Some(Verdict::Deny), Some("app-blocked"))
        );
    }

    #[test]
    fn a_question_is_recorded_once_with_its_answer_and_its_result() {
        let log = open_log(&Memory::default());
        let shut = Pending::Power(PowerAction::Shutdown);
        let asked_by_model = model_step("power", &json!({ "action": "shutdown" }), "run", false);
        log.record_step(&asked_by_model).unwrap();
        log.record(&confirmation_records(&shut, Confirmation::Asked))
            .unwrap();
        log.record(&confirmation_records(&shut, Confirmation::Approved))
            .unwrap();
        let executed = Confirmation::answered(&json!({ "status": "executed" }));
        log.record(&confirmation_records(&shut, executed)).unwrap();
        // The user's own question after it is written.
        let timers = Pending::CancelTimers {
            kind: TimerKind::Timer,
            ids: vec!["a".into(), "b".into()],
        };
        log.record(&confirmation_records(&timers, Confirmation::Asked))
            .unwrap();
        log.record(&confirmation_records(&timers, Confirmation::Declined))
            .unwrap();
        let entries: Vec<_> = log.recent(10).unwrap().into_iter().rev().collect();
        let told: Vec<_> = entries
            .iter()
            .map(|e| (e.event, e.actor.as_deref().unwrap(), e.outcome))
            .collect();
        assert_eq!(
            told,
            [
                (EventType::Decision, "model", None),
                (EventType::Approval, "user", Some(Outcome::Approved)),
                (EventType::Result, "user", Some(Outcome::Ok)),
                (EventType::Decision, "user", None),
                (EventType::Approval, "user", Some(Outcome::Declined)),
            ]
        );
        assert_eq!(entries[3].summary.as_deref(), Some("Cancel 2 timers"));
    }

    #[test]
    fn a_private_session_leaves_out_what_a_step_was_about() {
        let memory = Memory::default();
        let log = Arc::new(open_log(&memory));
        let step = model_step("open-app", &json!({ "query": "spotify" }), "run", false);
        let held = log.hold_private();
        log.record_step(&step).unwrap();
        drop(held);
        assert!(!memory.disk().files[FIRST].contains("spotify"));
        log.record_step(&step).unwrap();
        let entries = log.recent(2).unwrap();
        assert_eq!(entries[0].summary.as_deref(), Some("Open spotify"));
        assert_eq!(entries[1].summary, None);
        assert_eq!(entries[1].kind.as_deref(), Some("app.open"));
    }

    #[test]
    fn a_cleanup_of_the_doctor_is_asked_answered_and_recorded_as_a_deletion() {
        let memory = Memory::default();
        let log = Arc::new(open_log(&memory));
        log.record(&[
            temp_cleanup(Confirmation::Asked),
            temp_cleanup(Confirmation::Approved),
            temp_cleanup(Confirmation::Answered(Outcome::Ok)),
        ])
        .unwrap();
        let entries = log.recent(3).unwrap();
        assert_eq!(entries[0].outcome, Some(Outcome::Ok));
        assert_eq!(entries[1].outcome, Some(Outcome::Approved));
        assert_eq!(entries[2].kind.as_deref(), Some("file.delete"));
        assert_eq!(entries[2].risk.as_deref(), Some("high"));
    }

    #[test]
    fn a_workflows_steps_are_recorded_by_number_and_command() {
        let steps = [("notes", json!({ "action": "add", "text": "secret plans" }))];
        let records = step_records(&workflow_refused("read-only", 2, &steps), &Utc);
        assert_eq!(
            records[0].summary.as_deref(),
            Some("Workflow step 3: notes")
        );
        assert_eq!(
            (records[0].event, records[0].code),
            (EventType::Decision, Some("read-only"))
        );
        let records = step_records(&workflow_answered(false, &steps), &Utc);
        assert_eq!(records[0].outcome, Some(Outcome::Declined));
        assert_eq!(records[0].kind, Some("note.write"));
    }

    #[test]
    fn a_saved_workflow_is_put_on_record_without_its_words() {
        let record = &step_records(&workflow_saved("edited", 3), &Utc)[0];
        let summary = record.summary.as_deref().unwrap();
        assert_eq!(summary, "Changed a saved workflow: 3 steps");
        assert_eq!(for_the_record(summary), summary);
        assert_eq!(record.event, EventType::Settings);
    }

    #[test]
    fn a_change_of_the_settings_is_said_in_one_line() {
        let before = json!({ "guardian": { "autonomy": "ask", "readOnly": false,
            "appRules": [{ "app": "C:\\Tools\\Slack.exe", "access": "ask" }] },
            "voice": { "microphoneAllowed": true } });
        let after = json!({ "guardian": { "autonomy": "allow-list", "readOnly": false,
            "appRules": [{ "app": "slack", "access": "never" },
                { "app": "chrome", "title": "pin: 4937", "access": "allow" }] },
            "voice": { "microphoneAllowed": false } });
        let note = settings_changed(&before, &after).unwrap().note.unwrap();
        let start = "autonomy ask -> allow-list; app rules slack ask -> never, +chrome (title \"[";
        assert!(note.starts_with(start), "{note}");
        assert!(note.ends_with("allow; microphone off"), "{note}");
        assert!(!note.contains("4937"));
        assert_eq!(settings_changed(&before, &before), None);
        assert_eq!(stopped("esc", &[("commands", 0)], 1), None);
    }

    #[test]
    fn the_folder_keeps_the_log_and_the_record_of_its_ends() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("audit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let log = AuditLog::new(Folder::new(folder.clone()), || 0);
        log.record(&[note("one"), note("two")]).unwrap();
        assert!(folder.join(FIRST).exists() && folder.join("audit-anchor.json").exists());
        assert_eq!(intact(&log), (2, Some(1), Some(2)));
        assert_eq!(log.clear().unwrap(), 1);
        assert_eq!(log.recent(10).unwrap().len(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
