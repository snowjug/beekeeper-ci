//! "summarize budget.docx" (`commands/tools/summarizeDocument.ts`, `files/summaries/engine.ts`), while "Summarize
//! documents" is on in Settings > Tools: the document is found by its name, read, its passwords and numbers masked, and
//! summarized by a model on this PC. Only with none there, a model in the cloud gets its words, while Settings let one,
//! after a yes for that document. What is read stays out of the history, "copy that" and what later requests are told.

use std::path::Path;
use std::sync::LazyLock;

use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use regex_lite::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use super::confirm::Done;
use super::files::shown;
use super::{Outcome, Pending, Run, lock};
use crate::document::{self, ExtractError, ReadRefusal, untrusted};
use crate::file_query::{Include, MAX_WORDS, Query};
use crate::file_search::{FoundFile, Limits};
use crate::llm::{self, Provider};
use crate::mask::hide_sensitive;
use crate::smart::{Post, Reply};
use crate::text::{is_js_space, strip_hidden};

/// The most characters of a document given to a model on this PC, and to one in the cloud.
const LOCAL_CHARS: usize = 12_000;
const CLOUD_CHARS: usize = 48_000;
/// The app's own model reads 4096 tokens (`llm_server.rs`): what is left for a document once the instructions and the
/// answer have their part, in tokens as `weight` counts them, generously.
const LOCAL_TOKENS: usize = 2_800;
/// The most that a summary on this PC may take.
const ANSWER_TOKENS: u32 = 700;
/// Masked beyond what is sent, so that a secret across the cut is masked whole.
const MASK_MARGIN: usize = 8_000;
/// An answer that goes on past this is not a summary, and is ended.
const MAX_SUMMARY_CHARS: usize = 8_000;
const MAX_FOUND: usize = 50;
/// The most files that are offered to choose from.
const MAX_CHOICES: usize = 5;
const WRITE: &str = "Write only the summary: one sentence that says what the document is, then its main points as a \
    short list of at most 8 lines, at most 200 words in all. Say nothing that the document does not say, and give no \
    links.";

/// Why there is no summary.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Why {
    Off,
    Denied,
    NotFound,
    Unsupported,
    Binary,
    BadFormat,
    Empty,
    NoModel,
    /// The chosen model on this PC is not ready yet, and why.
    NotReady(String),
    CloudOff,
    Limit,
    ReadOnly,
    /// A list of passwords is not sent to the cloud.
    Credentials,
    ModelChanged,
    NoRecord,
    NoAnswer,
    /// The model would not take the request (400, 413): it may be too long for it.
    ModelRefused,
    ModelFailed,
    Read(ReadRefusal),
    Stopped,
}

/// A document ready for a model in the cloud, waiting for the yes.
#[derive(Clone, PartialEq, Eq)]
pub struct Prepared {
    name: String,
    /// What the model is given: the masked words, marked as data.
    block: String,
    chars: usize,
    cut: bool,
    orders: bool,
    model: Chosen,
}

impl std::fmt::Debug for Prepared {
    /// Never its words.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("chars", &self.chars)
            .field("model", &self.model.model)
            .finish_non_exhaustive()
    }
}

/// The model that was named in the question, and no other.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chosen {
    id: String,
    base_url: String,
    model: String,
}

impl Chosen {
    fn of(provider: &Provider) -> Self {
        Self {
            id: provider.id.clone(),
            base_url: provider.base_url.clone(),
            model: provider.model.clone(),
        }
    }
}

/// The masked start of a document's words.
struct Document {
    name: String,
    words: String,
    /// There is more of it than `words`.
    longer: bool,
    /// Its words try to give orders to a model.
    orders: bool,
}

/// What of a document is given to a model.
struct Part {
    block: String,
    chars: usize,
    tokens: usize,
    cut: bool,
}

impl Document {
    fn new(name: &str, text: &str, most: usize, cut: bool) -> Self {
        let mut rest = text.chars();
        let window: String = rest.by_ref().take(most + MASK_MARGIN).collect();
        Self {
            name: name.to_string(),
            longer: cut || rest.next().is_some(),
            orders: untrusted::gives_orders(&window),
            words: hide_sensitive(&strip_hidden(&window)).text,
        }
    }

    /// The first `chars` characters and no more than `tokens` tokens of it, as data for a model.
    fn part(&self, run: &Run, chars: usize, tokens: usize) -> Part {
        let (end, chars, tokens) = fits(&self.words, chars, tokens);
        let cut = self.longer || end < self.words.len();
        let mut kept = self.words[..end].to_string();
        if cut {
            kept.push_str("\n[the rest was left out]");
        }
        // A name may hold a number as private as those in the file: what a label loses is taken out before the mask.
        let plain = self.name.replace(['"', '<', '>', '&'], "");
        let label = hide_sensitive(&shown(&plain, 255)).text;
        let block = untrusted::block(&kept, &label, &nonce(run, &kept), self.orders);
        Part {
            block,
            chars,
            tokens,
            cut,
        }
    }
}

struct Summary {
    text: String,
    model: String,
    local: bool,
    cut_answer: bool,
}

/// How many hundredths of a token a model may need for this character: rounded up, so that what is sent fits.
fn weight(c: char) -> usize {
    match c {
        ' ' => 20,
        '\n' | '\t' => 100,
        _ if c.is_ascii_alphabetic() => 30,
        _ if c.is_ascii_digit() => 100,
        _ if c.is_ascii() => 80,
        _ if c < '\u{250}' => 70,
        _ if c < '\u{10000}' => 100,
        _ => 300,
    }
}

/// The start of `text` that is at most `chars` characters and `tokens` tokens: its bytes, characters and tokens.
pub(super) fn fits(text: &str, chars: usize, tokens: usize) -> (usize, usize, usize) {
    let most = tokens.saturating_mul(100);
    let (mut count, mut used) = (0_usize, 0_usize);
    for (index, (at, c)) in text.char_indices().enumerate() {
        let next = used + weight(c);
        if index == chars || next > most {
            return (at, index, used.div_ceil(100));
        }
        (count, used) = (index + 1, next);
    }
    (text.len(), count, used.div_ceil(100))
}

/// The name of the marks around a document, which its words cannot know.
fn nonce(run: &Run, words: &str) -> String {
    let mut hash = Sha256::new();
    hash.update((run.new_id)());
    hash.update(run.context.now.to_le_bytes());
    hash.update(words);
    hash.finalize()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Why nothing may be summarized now: the switch, then Guardian's permission to read files.
fn held_by(settings: &Value) -> Option<Why> {
    if settings["tools"]["summaries"] != true {
        return Some(Why::Off);
    }
    (settings["guardian"]["fileAccess"] == "deny").then_some(Why::Denied)
}

/// Whether a model in the cloud may be given a document that the user says yes to: not while questions are kept on this
/// PC, nor with a monthly limit, which this app cannot count.
fn cloud_allowed(settings: &Value) -> bool {
    settings["tools"]["cloudText"] == true
        && settings["ai"]["localOnly"] != true
        && llm::monthly_limit(settings).is_none()
}

/// Still wanted and still allowed: asked before a document is read, before it is sent and after each wait.
fn allowed(run: &Run, local: bool) -> Result<(), Why> {
    // Nor after a private session ended or the history was cleared.
    if run.ticket.ended() || lock(run.recent).cleared() != run.conversation {
        return Err(Why::Stopped);
    }
    let settings = (run.settings_now)();
    if let Some(why) = held_by(&settings) {
        return Err(why);
    }
    if !local {
        if !cloud_allowed(&settings) {
            return Err(Why::CloudOff);
        }
        if (run.read_only)() {
            return Err(Why::ReadOnly);
        }
    }
    Ok(())
}

/// Tone, title and at most one sentence more.
fn words(why: &Why) -> (&'static str, &'static str, &str) {
    match why {
        Why::Off => (
            "neutral",
            "Summarizing documents is off",
            "Turn on “Summarize documents” in Settings > Tools.",
        ),
        Why::Denied => (
            "warning",
            "Reading your files is off",
            "You turned off Beekeeper's permission to read files in Settings > Guardian.",
        ),
        Why::NotFound => (
            "warning",
            "No document with that name",
            "I look in your Documents, Desktop, Downloads and Pictures folders.",
        ),
        Why::Unsupported => (
            "warning",
            "I can't read that kind of file",
            "I read Word, PowerPoint, OpenDocument, web page and text files, not PDF or Excel files.",
        ),
        Why::Binary => ("warning", "That file is not text", ""),
        Why::BadFormat => (
            "warning",
            "I couldn't read that document",
            "It may be damaged or protected by a password.",
        ),
        Why::Empty => (
            "warning",
            "No words in that document",
            "It may hold only pictures.",
        ),
        Why::NoModel => (
            "warning",
            "No AI model is set up",
            "Add one in Settings > AI.",
        ),
        Why::NotReady(reason) => ("neutral", "Your model isn't ready yet", reason.as_str()),
        Why::CloudOff => (
            "warning",
            "No model on this PC can read it",
            "Set one up in Settings > AI, or allow a cloud model in Settings > Tools with “Keep questions on this PC” off.",
        ),
        Why::Limit => (
            "warning",
            "Your monthly limit keeps the model off",
            "It can't be counted here; Settings > AI can remove it.",
        ),
        Why::ReadOnly => (
            "warning",
            "Read-only mode is on",
            "Nothing is sent to the cloud while it is on.",
        ),
        Why::Credentials => (
            "warning",
            "I don't send lists of passwords to the cloud",
            "A model on this PC can summarize it.",
        ),
        Why::ModelChanged => ("warning", "The AI model changed", "Ask again."),
        Why::NoRecord => (
            "error",
            "Nothing was sent",
            "I couldn't write the activity log first.",
        ),
        Why::NoAnswer => ("warning", "The model gave no answer", "Try again."),
        Why::ModelRefused | Why::ModelFailed => (
            "error",
            "The model could not summarize it",
            "Check it in Settings > AI.",
        ),
        Why::Read(ReadRefusal::Gone) => ("warning", "That file is not there any more", ""),
        Why::Read(ReadRefusal::NotAFile) => ("warning", "That is not a file", "Name a document."),
        Why::Read(ReadRefusal::Linked) => ("warning", "I don't read through links", ""),
        Why::Read(ReadRefusal::Hidden) => (
            "warning",
            "That file is hidden",
            "I don't read hidden files.",
        ),
        Why::Read(ReadRefusal::Cloud) => (
            "warning",
            "That file is only in the cloud",
            "Download it first: “Always keep on this device” in File Explorer.",
        ),
        Why::Read(ReadRefusal::TooLarge) => (
            "warning",
            "That document is too large",
            "I read documents of up to 20 MB.",
        ),
        Why::Read(ReadRefusal::Outside) => (
            "warning",
            "I don't read files there",
            "I read your Documents, Desktop, Downloads and Pictures folders.",
        ),
        Why::Read(ReadRefusal::Secret) => ("warning", "I don't read key or password files", ""),
        Why::Read(ReadRefusal::Changed) => {
            ("warning", "The file changed while I read it", "Ask again.")
        }
        Why::Read(ReadRefusal::Unreadable) => (
            "error",
            "I couldn't read that file",
            "Another program may have it open.",
        ),
        Why::Stopped | Why::Read(ReadRefusal::Stopped) => ("neutral", "Stopped", ""),
    }
}

fn refusal(run: &Run, why: &Why) -> Value {
    let (tone, title, detail) = words(why);
    let icon = match why {
        Why::Off => "settings",
        Why::Denied | Why::ReadOnly => "lock",
        Why::NotFound => "search",
        _ => "info",
    };
    run.status(tone, icon, title, Some(detail).filter(|d| !d.is_empty()))
}

/// What is said instead of a summary. A stopped request shows nothing.
fn refused(run: &Run, why: &Why) -> Outcome {
    if matches!(why, Why::Stopped | Why::Read(ReadRefusal::Stopped)) {
        return Outcome {
            keeps_here: true,
            ..Outcome::default()
        };
    }
    let (_, title, _) = words(why);
    Outcome {
        cards: vec![refusal(run, why)],
        speech: Some(format!("{title}.")),
        keeps_here: true,
        ..Outcome::default()
    }
}

pub(super) fn summarize(slots: &Value, run: &Run) -> Outcome {
    if let Err(why) = allowed(run, true) {
        return refused(run, &why);
    }
    let (path, listed) = match chosen(slots, run) {
        Ok(chosen) => chosen,
        Err(outcome) => return *outcome,
    };
    let mut outcome = make(&path, run).unwrap_or_else(|why| refused(run, &why));
    // "summarize it" and "open 1" point at it.
    outcome.context = Some(json!({ "found": listed }));
    outcome
}

/// The document that is meant, with the list that "summarize 2" and "summarize it" point into; or what is said instead.
fn chosen(slots: &Value, run: &Run) -> Result<(String, Value), Box<Outcome>> {
    if slots["kind"] == "number" {
        let listed = slots["listed"].clone();
        let number = slots["number"].as_u64().unwrap_or_default();
        let entry = usize::try_from(number)
            .ok()
            .and_then(|number| listed.get(number.checked_sub(1)?))
            .map(|entry| {
                let path = entry["path"].as_str().map(str::to_string);
                (path, entry["kind"] == "folder")
            });
        return match entry {
            Some((Some(path), false)) => Ok((path, listed)),
            Some(_) => {
                let mut outcome = refused(run, &Why::Read(ReadRefusal::NotAFile));
                outcome.context = Some(json!({ "found": listed }));
                Err(Box::new(outcome))
            }
            None => Err(Box::new(no_number(run, number, &listed))),
        };
    }
    let name = slots["name"].as_str().unwrap_or_default();
    let (mut documents, more) =
        find(name, slots["folder"].as_str(), run).map_err(|why| Box::new(refused(run, &why)))?;
    // A name that more than one file has, or that was not looked for everywhere, is the user's to choose.
    if documents.len() != 1 || more {
        return Err(Box::new(choose(run, &documents, more)));
    }
    let path = documents.remove(0).path.to_string_lossy().into_owned();
    let listed = json!([{ "path": path, "kind": "file" }]);
    Ok((path, listed))
}

fn no_number(run: &Run, number: u64, listed: &Value) -> Outcome {
    let count = listed.as_array().map_or(0, Vec::len);
    let entries = if count == 1 {
        "one entry".to_string()
    } else {
        format!("{count} entries")
    };
    let title = format!("There is no number {number} in that list");
    let detail = format!("It has {entries}.");
    Outcome {
        cards: vec![run.status("warning", "search", &title, Some(&detail))],
        speech: Some(format!("{title}.")),
        context: Some(json!({ "found": listed })),
        keeps_here: true,
        ..Outcome::default()
    }
}

/// Names are compared as a person types them: no case, and straight quotes and dashes for the curly and long ones.
fn fold_name(name: &str) -> String {
    let plain = ComposingNormalizerBorrowed::new_nfkc()
        .normalize(name)
        .to_lowercase()
        .replace(['\u{2018}', '\u{2019}', '\u{2bc}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .replace(['\u{2013}', '\u{2014}'], "-");
    let words: Vec<&str> = plain
        .split(is_js_space)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
}

/// The words of a name, as a search takes them.
fn words_of(name: &str) -> Vec<String> {
    let categories = CodePointMapData::<GeneralCategory>::new();
    let folded = fold_name(name);
    folded
        .split(|c: char| {
            !c.is_alphanumeric() && !GeneralCategoryGroup::Mark.contains(categories.get(c))
        })
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        .map(str::to_string)
        .collect()
}

fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The documents that a name may mean, and whether there may be more: one when the name is one file's own.
fn find(name: &str, folder: Option<&str>, run: &Run) -> Result<(Vec<FoundFile>, bool), Why> {
    let words = words_of(name);
    if words.is_empty() {
        return Err(Why::NotFound);
    }
    let query = Query {
        words,
        include: Include::Files,
        root: folder.map(str::to_lowercase),
        ..Query::default()
    };
    let files = run.platform.user_files();
    let walked = files.search(&query, MAX_FOUND, Limits::default(), &|| run.ticket.ended());
    allowed(run, true)?;
    let mut found = walked.found;
    found.retain(|file| file.size.is_some());
    if found.is_empty() {
        return Err(Why::NotFound);
    }
    let wanted = fold_name(name);
    // A file of that very name is meant, readable or not: one whose name only holds the words never takes its place.
    if found.iter().any(|file| fold_name(&file.name) == wanted) {
        found.retain(|file| fold_name(&file.name) == wanted);
    }
    found.retain(|file| document::document_kind(&file.name).is_some());
    if found.is_empty() {
        return Err(Why::Unsupported);
    }
    let (exact, rest): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|file| fold_name(&file.name) == wanted || fold_name(stem(&file.name)) == wanted);
    let best = if exact.is_empty() { &rest } else { &exact };
    // One file is meant when the name is its own, or nothing else was found: never when not all was looked at.
    let one = !walked.truncated && best.len() == 1;
    let mut chosen: Vec<FoundFile> = match (one, exact.is_empty()) {
        (true, true) => rest,
        (true, false) => exact,
        (false, _) => exact.into_iter().chain(rest).collect(),
    };
    let more = walked.truncated || chosen.len() > MAX_CHOICES;
    chosen.truncate(MAX_CHOICES);
    Ok((chosen, more))
}

/// Several documents may be meant: each is a button that asks for that one by its number.
fn choose(run: &Run, documents: &[FoundFile], more: bool) -> Outcome {
    let listed: Vec<Value> = documents
        .iter()
        .map(|file| json!({ "path": file.path.to_string_lossy(), "kind": "file" }))
        .collect();
    let actions: Vec<Value> = (1..)
        .zip(documents)
        .map(|(number, file): (u32, &FoundFile)| {
            let label = format!(
                "{number}. {} in {}",
                shown(&file.name, 255),
                shown(&file.folder, 255)
            );
            json!({ "type": "command", "label": label, "text": format!("summarize {number}") })
        })
        .collect();
    let detail = if more {
        "There are more: say more of the name, or press one."
    } else {
        "Press one, or say “summarize 1”."
    };
    let title = "Which one should I summarize?";
    let mut card = run.status("neutral", "search", title, Some(detail));
    card["actions"] = json!(actions);
    Outcome {
        cards: vec![card],
        speech: Some(format!("I found more than one. {title}")),
        context: Some(json!({ "found": listed })),
        pin: true,
        keeps_here: true,
        ..Outcome::default()
    }
}

/// Reads the document and has it summarized, or asks before it goes to the cloud.
fn make(path: &str, run: &Run) -> Result<Outcome, Why> {
    let file = Path::new(path);
    let name = file
        .file_name()
        .map_or_else(|| path.into(), |name| name.to_string_lossy());
    let kind = document::document_kind(&name).ok_or(Why::Unsupported)?;
    if document::secret_name(&name) {
        return Err(Why::Read(ReadRefusal::Secret));
    }
    allowed(run, true)?;
    let read = run
        .platform
        .read_document(path, kind.limits(), &|| allowed(run, true).is_ok());
    // A switch turned off while it was read says so, whatever the reading came to.
    allowed(run, true)?;
    let read = read.map_err(Why::Read)?;
    let extracted =
        document::extract_text(kind, &read.bytes, read.cut).map_err(|error| match error {
            ExtractError::Binary => Why::Binary,
            ExtractError::Unreadable => Why::BadFormat,
            ExtractError::Empty => Why::Empty,
        })?;
    let cut = read.cut || extracted.cut;
    drop(read);
    let settings = (run.settings_now)();
    let (local, cloud) = models(run, &settings);
    if !local.is_empty() {
        let document = Document::new(&name, &extracted.text, LOCAL_CHARS, cut);
        return summarize_here(run, &local, &document);
    }
    let cloud = cloud.ok_or_else(|| no_model(run, &settings))?;
    // What may not go to the cloud: a list of passwords, and anything in read-only mode.
    if lists_passwords(&name, &extracted.text) {
        return Err(Why::Credentials);
    }
    if (run.read_only)() {
        return Err(Why::ReadOnly);
    }
    let document = Document::new(&name, &extracted.text, CLOUD_CHARS, cut);
    Ok(ask_to_send(run, &cloud, &document, file))
}

/// Whether a document looks like a list of passwords, by its name or the heads of its columns: a browser's export of
/// them, or a note of them.
fn lists_passwords(name: &str, text: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)pass(?:word|wd|phrase)s?|credentials?|secrets?|logins?|recovery.?codes?|seed.?phrase")
            .expect("a pattern of names")
    });
    static COLUMN: LazyLock<Regex> = LazyLock::new(|| {
        // "password", and an export's "login_password" (Bitwarden) or "Login Password".
        Regex::new(r#"(?i)(?:^|[,;\t])\s*"?(?:[\w-]*|(?:login|user|account|site|web)[ .])(?:password|passwd|pwd)"?\s*(?:[,;\t]|$)"#)
            .expect("a pattern of columns")
    });
    NAME.is_match(name) || text.split('\n').take(3).any(|line| COLUMN.is_match(line))
}

/// The models that a document may go to: those on this PC (at most two are tried), and the one in the cloud that would
/// be asked while Settings let one read documents.
fn models(run: &Run, settings: &Value) -> (Vec<Provider>, Option<Provider>) {
    let (mut local, away): (Vec<Provider>, Vec<Provider>) = run
        .platform
        .word_providers(settings)
        .into_iter()
        .partition(|provider| provider.local);
    local.truncate(2);
    let away = away.into_iter().next().filter(|_| cloud_allowed(settings));
    (local, away)
}

/// Why no model may be given a document.
fn no_model(run: &Run, settings: &Value) -> Why {
    if let Some(why) = run.platform.model_pending(settings) {
        return Why::NotReady(why);
    }
    // Whether one in the cloud is set up that the settings keep from it.
    let mut freed = settings.clone();
    freed["ai"]["localOnly"] = json!(false);
    freed["ai"]["localModel"] = json!(false);
    freed["ai"]["monthlyLimitUsd"] = Value::Null;
    if freed["ai"]["preferredFast"] == "local" {
        freed["ai"]["preferredFast"] = json!("");
    }
    if run
        .platform
        .word_providers(&freed)
        .iter()
        .all(|provider| provider.local)
    {
        Why::NoModel
    } else if llm::monthly_limit(settings).is_some()
        && settings["tools"]["cloudText"] == true
        && settings["ai"]["localOnly"] != true
    {
        Why::Limit
    } else {
        Why::CloudOff
    }
}

/// Asks a model on this PC: the next when one does not answer, and half as much, once, when it was too long for it.
fn summarize_here(run: &Run, local: &[Provider], document: &Document) -> Result<Outcome, Why> {
    let mut why = Why::ModelFailed;
    for provider in local {
        let mut budget = LOCAL_TOKENS;
        loop {
            let part = document.part(run, LOCAL_CHARS, budget);
            match ask(run, provider, &part.block, part.chars) {
                Ok(summary) => {
                    let card = card(run, &document.name, &summary, part.cut, document.orders);
                    return Ok(Outcome {
                        cards: vec![card],
                        speech: Some("Here is the summary.".to_string()),
                        pin: true,
                        keeps_here: true,
                        ..Outcome::default()
                    });
                }
                Err(Why::ModelRefused) if budget == LOCAL_TOKENS && part.tokens > budget / 2 => {
                    budget /= 2;
                }
                Err(failed @ (Why::ModelRefused | Why::ModelFailed)) => {
                    why = failed;
                    break;
                }
                Err(other) => return Err(other),
            }
        }
    }
    Err(why)
}

/// "48,000".
fn thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Where it is, from the folder of the user that holds it: "Downloads\Work".
fn place(run: &Run, path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);
    let files = run.platform.user_files();
    let within = files.folders.iter().find_map(|root| {
        let rest = folder.strip_prefix(&root.path).ok()?;
        let mut parts = vec![root.name.clone()];
        parts.extend(
            rest.components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned()),
        );
        Some(parts.join(std::path::MAIN_SEPARATOR_STR))
    });
    shown(&within.unwrap_or_default(), 60)
}

/// Asks for the yes before a model in the cloud gets the words: which model, and how much of which document.
fn ask_to_send(run: &Run, provider: &Provider, document: &Document, path: &Path) -> Outcome {
    let part = document.part(run, CLOUD_CHARS, usize::MAX);
    let host = Url::parse(&provider.base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_default();
    let first = if part.cut { " (the first part)" } else { "" };
    let detail = format!(
        "{} at {host} would get {} characters of it{first}, from {}, with passwords, card numbers, keys and ID \
         numbers hidden.",
        shown(&provider.model, 60),
        thousands(part.chars),
        place(run, path),
    );
    let title = format!("Send “{}” to a cloud model?", shown(&document.name, 255));
    let prepared = Prepared {
        name: document.name.clone(),
        block: part.block,
        chars: part.chars,
        cut: part.cut,
        orders: document.orders,
        model: Chosen::of(provider),
    };
    let mut outcome = run.ask_first(
        Pending::Summarize(Box::new(prepared)),
        "send-to-cloud",
        &title,
        Some(&detail),
        "Send and summarize",
        "Please confirm before I send it to the cloud.".to_string(),
    );
    if let Some(card) = outcome.cards.first_mut() {
        card["danger"] = json!(false);
        // The summary that follows is private, so "copy that" does not go back to an answer before it.
        card["sensitive"] = json!(true);
        card["summary"] = json!("Asked before a document went to the cloud");
    }
    outcome.keeps_here = true;
    outcome
}

/// The yes: everything is looked at again, and the model that was named, and no other, is asked.
pub(super) fn confirmed(prepared: &Prepared, run: &Run) -> Done {
    match send(prepared, run) {
        Ok(card) => Done::Executed(Some(card)),
        Err(Why::Stopped) => Done::Stopped,
        Err(why) => Done::Executed(Some(refusal(run, &why))),
    }
}

fn send(prepared: &Prepared, run: &Run) -> Result<Value, Why> {
    allowed(run, false)?;
    let settings = (run.settings_now)();
    let provider = models(run, &settings)
        .1
        .filter(|provider| prepared.model == Chosen::of(provider))
        .ok_or(Why::ModelChanged)?;
    let summary = ask(run, &provider, &prepared.block, prepared.chars)?;
    Ok(card(
        run,
        &prepared.name,
        &summary,
        prepared.cut,
        prepared.orders,
    ))
}

/// What a model is asked: the instructions and the document as data. No tool is offered, and nothing else is sent.
fn request(provider: &Provider, block: &str) -> Post {
    let system = format!(
        "You summarize a document for the person whose document it is. {} {WRITE}",
        untrusted::POLICY
    );
    let mut body = json!({
        "model": provider.model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": format!("Summarize this document.\n{block}") },
        ],
        "stream": true,
    });
    if provider.local {
        // llama.cpp and Ollama: no thinking aloud, and an answer that fits the room left for it.
        body["temperature"] = json!(0.2);
        body["max_tokens"] = json!(ANSWER_TOKENS);
        body["chat_template_kwargs"] = json!({ "enable_thinking": false });
    }
    let mut headers = vec![
        ("content-type", "application/json".to_string()),
        ("accept", "text/event-stream".to_string()),
    ];
    if let Some(key) = &provider.key {
        headers.push(("authorization", format!("Bearer {key}")));
    }
    Post {
        url: format!("{}/chat/completions", provider.base_url),
        headers,
        body: body.to_string(),
        patience: None,
    }
}

/// Asks that model for a summary of `block`, written down first, looking as the answer comes whether it may go on.
fn ask(run: &Run, provider: &Provider, block: &str, chars: usize) -> Result<Summary, Why> {
    allowed(run, provider.local)?;
    // Numbers and the model, never a name or a word of the document.
    let record = json!({
        "at": run.context.now,
        "command": "summarize-document",
        "verdict": if provider.local { "run" } else { "approved" },
        "model": provider.model,
        "local": provider.local,
        "chars": chars,
    });
    if !run.platform.record_model_step(&record) {
        return Err(Why::NoRecord);
    }
    // Writing it down took a moment.
    allowed(run, provider.local)?;
    let mut reply = Reply::default();
    let (mut long, mut barred) = (false, None);
    let sent = run
        .platform
        .post_lines(&request(provider, block), &mut |line| {
            // It was given no tool: nothing that it might call is done.
            reply.line(line);
            long = reply.said().len() > MAX_SUMMARY_CHARS
                && reply.said().chars().count() > MAX_SUMMARY_CHARS;
            barred = allowed(run, provider.local).err();
            !long && barred.is_none()
        });
    if let Some(why) = barred {
        return Err(why);
    }
    allowed(run, provider.local)?;
    match sent {
        Ok(status) if (200..300).contains(&status) => {
            reply.finish();
        }
        Err(_) if long => {}
        Ok(400 | 413) => return Err(Why::ModelRefused),
        _ => return Err(Why::ModelFailed),
    }
    let answer = reply.answer().unwrap_or_default();
    let text: String = answer.chars().take(MAX_SUMMARY_CHARS).collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(Why::NoAnswer);
    }
    Ok(Summary {
        text: text.to_string(),
        model: provider.model.clone(),
        local: provider.local,
        cut_answer: long || reply.cut_short(),
    })
}

/// The summary (`summaryCard`): never what "copy that" takes or the history keeps, and its links cannot be opened.
fn card(run: &Run, name: &str, summary: &Summary, cut: bool, orders: bool) -> Value {
    let place = if summary.local {
        "on this PC"
    } else {
        "in the cloud"
    };
    let mut note = format!("Summarized by {} {place}.", shown(&summary.model, 60));
    if cut {
        note.push_str(" Only the first part was read.");
    }
    if summary.cut_answer {
        note.push_str(" The summary was cut short.");
    }
    if orders {
        note.push_str(" It holds words that try to give orders to an AI: check the summary.");
    }
    run.card(
        "text",
        json!({
            "title": format!("Summary of {}", shown(name, 80)),
            "markdown": summary.text,
            "footnote": note,
            "inertLinks": true,
            "sensitive": true,
            "copyText": summary.text,
            "summary": "Summarized a document",
            "announce": "The summary is ready.",
        }),
    )
}
