//! What a request for files and folders comes to (`shared/hive/tools/fileQuery.ts` and `fileKinds.ts`): read by rules and
//! no model. A name is what is left once the words of a place, a time, a size and a kind are taken out; the words after
//! "named" or "called" are the name as they stand.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use serde::Serialize;

use crate::commands::Zone;
use crate::commands::web::js::{self, patterns};
use crate::text::{js_trim, strip_hidden};

/// What the words of a name may come to at most.
pub const MAX_WORDS: usize = 8;
const MAX_WORD_UNITS: usize = 40;
const MAX_INPUT_UNITS: usize = 400;

/// The kinds of file that a person names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Document,
    Spreadsheet,
    Presentation,
    Image,
    Video,
    Audio,
    Archive,
    Installer,
}

impl Kind {
    const ALL: [Kind; 8] = [
        Kind::Document,
        Kind::Spreadsheet,
        Kind::Presentation,
        Kind::Image,
        Kind::Video,
        Kind::Audio,
        Kind::Archive,
        Kind::Installer,
    ];

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Kind::Document => &[".doc", ".docx", ".odt", ".rtf", ".txt", ".md", ".pdf"],
            Kind::Spreadsheet => &[".xls", ".xlsx", ".ods", ".csv", ".tsv"],
            Kind::Presentation => &[".ppt", ".pptx", ".odp", ".key"],
            Kind::Image => &[
                ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".heic", ".tif", ".tiff", ".svg",
            ],
            Kind::Video => &[".mp4", ".mov", ".mkv", ".avi", ".wmv", ".webm", ".m4v"],
            Kind::Audio => &[".mp3", ".wav", ".flac", ".m4a", ".aac", ".ogg", ".wma"],
            Kind::Archive => &[".zip", ".7z", ".rar", ".tar", ".gz", ".tgz"],
            Kind::Installer => &[".exe", ".msi", ".msix", ".appx"],
        }
    }

    /// The kind that a command's slot names ("image").
    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The kind that a file name is of, by its extension.
    pub fn of_file(name: &str) -> Option<Kind> {
        let extension = extension_of(name)?;
        Kind::ALL
            .into_iter()
            .find(|kind| kind.extensions().contains(&extension.as_str()))
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Document => "document",
            Kind::Spreadsheet => "spreadsheet",
            Kind::Presentation => "presentation",
            Kind::Image => "image",
            Kind::Video => "video",
            Kind::Audio => "audio",
            Kind::Archive => "archive",
            Kind::Installer => "installer",
        }
    }

    fn of_word(word: &str) -> Option<Kind> {
        Some(match word {
            "document" | "documents" | "doc" | "docs" => Kind::Document,
            "spreadsheet" | "spreadsheets" | "excel" | "workbook" | "workbooks" => {
                Kind::Spreadsheet
            }
            "presentation" | "presentations" | "slide" | "slides" | "slideshow" | "slideshows"
            | "powerpoint" | "deck" | "decks" => Kind::Presentation,
            "image" | "images" | "photo" | "photos" | "picture" | "pictures" | "pic" | "pics"
            | "screenshot" | "screenshots" => Kind::Image,
            "video" | "videos" | "movie" | "movies" | "film" | "films" => Kind::Video,
            "song" | "songs" | "music" | "audio" => Kind::Audio,
            "zip" | "zips" | "archive" | "archives" => Kind::Archive,
            "installer" | "installers" => Kind::Installer,
            _ => return None,
        })
    }
}

/// The extension of a file name, lower case and with its dot; none for a name that has none (`.gitignore` is all name).
pub fn extension_of(name: &str) -> Option<String> {
    let dot = name.rfind('.')?;
    (dot > 0 && dot + 1 < name.len()).then(|| name[dot..].to_lowercase())
}

/// What may be found: a request about a kind or a size is about files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Include {
    Files,
    Folders,
    #[default]
    Both,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    /// The words that a name must hold, all of them.
    pub words: Vec<String>,
    pub kinds: Vec<Kind>,
    /// What the extension must be one of; none: any.
    pub extensions: Vec<String>,
    pub include: Include,
    /// Epoch milliseconds: changed at this moment or later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_after: Option<i64>,
    /// Epoch milliseconds: changed before this moment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_before: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// The name of the one folder to look in (`downloads`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
}

macro_rules! number {
    () => {
        r"(\d{1,7}(?:\.\d{1,3})?)"
    };
}
macro_rules! size_unit {
    () => {
        "kilobytes?|megabytes?|gigabytes?|kib|mib|gib|kb|mb|gb|bytes?"
    };
}
macro_rules! month {
    () => {
        "january|february|march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|aug|sept|sep|oct|nov|dec"
    };
}

patterns! {
    BETWEEN = concat!(r"\bbetween\s+", number!(), r"\s*(", size_unit!(), r")?\s+and\s+", number!(), r"\s*(", size_unit!(), r")\b");
    AT_LEAST = concat!(r"\b(?:(?:bigger|larger|greater|more|heavier)(?:\s+than)?|over|above|at\s+least)\s+", number!(), r"\s*(", size_unit!(), r")\b");
    AT_MOST = concat!(r"\b(?:(?:smaller|less|lighter)(?:\s+than)?|under|below|at\s+most)\s+", number!(), r"\s*(", size_unit!(), r")\b");
    HUGE_WORD = r"\bhuge\b";
    LARGE_WORD = r"\b(?:large|big)\b";
    COUNTED = r"\b(?:(?:in|from|during|within|over)\s+)?(?:the\s+)?(?:last|past)\s+(\d{1,3})\s+(hours?|days?|weeks?|months?|years?)\b";
    OLDER = r"\b(?:older|earlier)\s+than\s+(\d{1,3})\s+(days?|weeks?|months?|years?)\b";
    NAMED_DAY = r"\b(?:(from|in|during|of|since)\s+)?(today|yesterday)\b";
    PERIOD = r"\b(?:(from|in|during|of|since)\s+)?(this|last|previous)\s+(week|month|year)\b";
    PLACED = concat!(r"\b(from|in|during|of|since|before|after|until)\s+(?:the\s+)?(?:(", month!(), r")(?:\s+(\d{4}))?|(\d{4}))\b");
    DATED = concat!(r"\b(", month!(), r")\s+(\d{4})\b");
    RECENT = r"\b(?:recent|recently)\b";
    ROOT = r"\b(?:in|inside|under|on|from|within)\s+(?:(?:my|the|your)\s+)?(documents|downloads|desktop|pictures|videos|music)(?:\s+folder)?\b";
    INTRODUCES_NAME = r#"\b(?:named|called)(?=\s|["'“‘]|$)"#;
    QUOTED_NAME = r#"^\s*(?:["“]([^"”]*)["”]|['‘]([^'’]*)['’](?=\s|$))"#;
    FILE_NAME_END = r"[^\s.*]\.(?=[a-z0-9]*[a-z])[a-z0-9]{1,8}[^\p{L}\p{N}]*$";
    SIZE_WORD = concat!("^", number!(), "(?:", size_unit!(), r")\b");
    TYPED_EXTENSION = r"^\*?(\.[a-z0-9]{1,8})$";
    EDGE = r"^[^\p{L}\p{N}.*_-]+|[^\p{L}\p{N}_-]+$";
    LETTER_OR_NUMBER_END = r"[\p{L}\p{N}]$";
    SEPARATORS = r"[\s._-]+";
    LATIN_MARKS = r"(\p{Script=Latin})\p{M}+";
}

const KB: u64 = 1024;
const MB: u64 = KB * 1024;
const GB: u64 = MB * 1024;

/// The extensions that are named by themselves ("pdfs", "docx files").
const EXTENSION_WORDS: [&str; 20] = [
    "pdf", "docx", "xlsx", "pptx", "xls", "ppt", "csv", "txt", "rtf", "png", "jpg", "jpeg", "gif",
    "mp3", "mp4", "wav", "mov", "mkv", "exe", "msi",
];

/// Words that say what is asked and not what the name is.
const STOP_WORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "my",
    "our",
    "your",
    "any",
    "all",
    "some",
    "every",
    "each",
    "file",
    "files",
    "folder",
    "folders",
    "directory",
    "directories",
    "named",
    "called",
    "name",
    "names",
    "with",
    "in",
    "on",
    "at",
    "from",
    "of",
    "for",
    "about",
    "that",
    "which",
    "this",
    "these",
    "those",
    "i",
    "me",
    "show",
    "find",
    "search",
    "look",
    "locate",
    "list",
    "where",
    "is",
    "are",
    "was",
    "were",
    "did",
    "do",
    "does",
    "have",
    "has",
    "had",
    "what",
    "whats",
    "what's",
    "please",
    "last",
    "ending",
    "ends",
    "and",
    "or",
    "to",
    "it",
    "there",
    "changed",
    "modified",
    "edited",
    "created",
    "saved",
    "updated",
    "anything",
    "something",
    "everything",
    "stuff",
    "up",
];
const ARTICLES: [&str; 6] = ["a", "an", "the", "my", "our", "your"];

/// The text up to so many UTF-16 units, as JavaScript's `slice` cuts it.
fn prefix(text: &str, units: usize) -> &str {
    let mut taken = 0;
    for (at, c) in text.char_indices() {
        taken += c.len_utf16();
        if taken > units {
            return &text[..at];
        }
    }
    text
}

// Time, in the time zone of the PC.

fn midnight(zone: &dyn Zone, date: NaiveDate) -> i64 {
    zone.epoch_ms(date.and_time(NaiveTime::MIN))
}

fn add_days(date: NaiveDate, days: i64) -> NaiveDate {
    let moved = if days < 0 {
        date.checked_sub_days(Days::new(days.unsigned_abs()))
    } else {
        date.checked_add_days(Days::new(days.unsigned_abs()))
    };
    moved.unwrap_or(date)
}

/// The first of the month that is `month0` months after January of `year`, `month0` below 0 or above 11 too.
fn first_of(year: i32, month0: i64) -> NaiveDate {
    let months = i64::from(year) * 12 + month0;
    let year = i32::try_from(months.div_euclid(12)).unwrap_or(year);
    let month = u32::try_from(months.rem_euclid(12)).unwrap_or_default() + 1;
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default()
}

/// A month later or earlier, on the same day, or the last day of a shorter month.
fn add_months(date: NaiveDate, months: i64) -> NaiveDate {
    let first = first_of(date.year(), i64::from(date.month0()) + months);
    let last = add_days(first_of(first.year(), i64::from(first.month0()) + 1), -1).day();
    first.with_day(date.day().min(last)).unwrap_or(first)
}

fn start_of_week(date: NaiveDate) -> NaiveDate {
    add_days(date, -i64::from(date.weekday().num_days_from_monday()))
}

/// The moment that is so many units before now: the start of that day for days and longer.
fn ago(zone: &dyn Zone, now: i64, count: i64, unit: &str) -> i64 {
    let today = zone.local(now).date();
    let date = match unit.trim_end_matches('s') {
        "hour" => return now - count * 3_600_000,
        "day" => add_days(today, -count),
        "week" => add_days(today, -7 * count),
        "month" => add_months(today, -count),
        _ => add_months(today, -12 * count),
    };
    midnight(zone, date)
}

/// The month and year that the words name, as its first day: with no year, the last one that began by now.
fn month_start(zone: &dyn Zone, now: i64, name: &str, year: Option<&str>) -> Option<NaiveDate> {
    let month = match name.get(..3)? {
        "jan" => 0,
        "feb" => 1,
        "mar" => 2,
        "apr" => 3,
        "may" => 4,
        "jun" => 5,
        "jul" => 6,
        "aug" => 7,
        "sep" => 8,
        "oct" => 9,
        "nov" => 10,
        "dec" => 11,
        _ => return None,
    };
    if let Some(year) = year {
        let year: i32 = year.parse().ok()?;
        return (1990..=2100).contains(&year).then(|| first_of(year, month));
    }
    let this_year = zone.local(now).year();
    let start = first_of(this_year, month);
    Some(if midnight(zone, start) <= now {
        start
    } else {
        first_of(this_year - 1, month)
    })
}

#[derive(Default, Clone, Copy)]
struct Span {
    after: Option<i64>,
    before: Option<i64>,
}

fn span(zone: &dyn Zone, start: NaiveDate, next: NaiveDate) -> Span {
    Span {
        after: Some(midnight(zone, start)),
        before: Some(midnight(zone, next)),
    }
}

/// A phrase of time that leaves no moment between the two ends replaces what was known.
fn take_span(query: &mut Query, found: Span) {
    let after = found.after.or(query.modified_after);
    let before = found.before.or(query.modified_before);
    if after
        .zip(before)
        .is_some_and(|(after, before)| after >= before)
    {
        query.modified_after = None;
        query.modified_before = None;
    }
    query.modified_after = found.after.or(query.modified_after);
    query.modified_before = found.before.or(query.modified_before);
}

fn period_of(zone: &dyn Zone, now: i64, which: &str, unit: &str) -> Span {
    let today = zone.local(now).date();
    let offset: i32 = if which == "this" { 0 } else { -1 };
    match unit {
        "week" => {
            let start = add_days(start_of_week(today), 7 * i64::from(offset));
            span(zone, start, add_days(start, 7))
        }
        "month" => {
            let month = i64::from(today.month0()) + i64::from(offset);
            span(
                zone,
                first_of(today.year(), month),
                first_of(today.year(), month + 1),
            )
        }
        _ => span(
            zone,
            first_of(today.year() + offset, 0),
            first_of(today.year() + offset + 1, 0),
        ),
    }
}

/// What "in march", "since 2023" or "before june 2025" cover; none for a year that is no year.
fn placed_span(zone: &dyn Zone, now: i64, groups: &[Option<&str>]) -> Option<Span> {
    let preposition = groups[1]?;
    let (start, next) = match groups[2] {
        Some(month) => {
            let start = month_start(zone, now, month, groups[3])?;
            (start, first_of(start.year(), i64::from(start.month0()) + 1))
        }
        None => {
            let year: i32 = groups[4]?.parse().ok()?;
            if !(1990..=2100).contains(&year) {
                return None;
            }
            (first_of(year, 0), first_of(year + 1, 0))
        }
    };
    let (start_ms, next_ms) = (midnight(zone, start), midnight(zone, next));
    Some(match preposition {
        "since" => Span {
            after: Some(start_ms),
            before: None,
        },
        "after" => Span {
            after: Some(next_ms),
            before: None,
        },
        "before" => Span {
            after: None,
            before: Some(start_ms),
        },
        "until" => Span {
            after: None,
            before: Some(next_ms),
        },
        _ => span(zone, start, next),
    })
}

/// The match taken out, a space in its place.
fn cut(regex: &js::Regex, text: &str) -> String {
    js::replace_first(regex, text, " ")
}

fn bytes_of(amount: &str, unit: &str) -> u64 {
    let scale = match unit.bytes().next() {
        Some(b'k') => KB,
        Some(b'm') => MB,
        Some(b'g') => GB,
        _ => 1,
    };
    (amount.parse::<f64>().unwrap_or_default() * scale as f64).round() as u64
}

fn sizes(query: &mut Query, mut rest: String) -> String {
    if let Some(found) = js::captures(&BETWEEN, &rest) {
        let unit = found[4].unwrap_or("mb");
        query.min_bytes = Some(bytes_of(found[1].unwrap_or("0"), found[2].unwrap_or(unit)));
        query.max_bytes = Some(bytes_of(found[3].unwrap_or("0"), unit));
        rest = cut(&BETWEEN, &rest);
    }
    if let Some(found) = js::captures(&AT_LEAST, &rest) {
        query.min_bytes = Some(bytes_of(
            found[1].unwrap_or("0"),
            found[2].unwrap_or_default(),
        ));
        rest = cut(&AT_LEAST, &rest);
    }
    if let Some(found) = js::captures(&AT_MOST, &rest) {
        query.max_bytes = Some(bytes_of(
            found[1].unwrap_or("0"),
            found[2].unwrap_or_default(),
        ));
        rest = cut(&AT_MOST, &rest);
    }
    if js::test(&HUGE_WORD, &rest) {
        query.min_bytes.get_or_insert(GB);
        rest = cut(&HUGE_WORD, &rest);
    }
    if js::test(&LARGE_WORD, &rest) {
        query.min_bytes.get_or_insert(100 * MB);
        rest = cut(&LARGE_WORD, &rest);
    }
    rest
}

fn times(query: &mut Query, zone: &dyn Zone, now: i64, mut rest: String) -> String {
    let count = |text: Option<&str>| text.and_then(|text| text.parse::<i64>().ok()).unwrap_or(0);
    if let Some(found) = js::captures(&COUNTED, &rest) {
        let after = ago(zone, now, count(found[1]), found[2].unwrap_or("day"));
        take_span(
            query,
            Span {
                after: Some(after),
                before: None,
            },
        );
        rest = cut(&COUNTED, &rest);
    }
    if let Some(found) = js::captures(&OLDER, &rest) {
        let before = ago(zone, now, count(found[1]), found[2].unwrap_or("day"));
        take_span(
            query,
            Span {
                after: None,
                before: Some(before),
            },
        );
        rest = cut(&OLDER, &rest);
    }
    if let Some(found) = js::captures(&NAMED_DAY, &rest) {
        let today = zone.local(now).date();
        let covered = if found[2] == Some("today") {
            span(zone, today, add_days(today, 1))
        } else {
            span(zone, add_days(today, -1), today)
        };
        let covered = match found[1] {
            Some("since") => Span {
                before: None,
                ..covered
            },
            _ => covered,
        };
        take_span(query, covered);
        rest = cut(&NAMED_DAY, &rest);
    }
    if let Some(found) = js::captures(&PERIOD, &rest) {
        let which = if found[2] == Some("this") {
            "this"
        } else {
            "last"
        };
        let covered = period_of(zone, now, which, found[3].unwrap_or("week"));
        let covered = match found[1] {
            Some("since") => Span {
                before: None,
                ..covered
            },
            _ => covered,
        };
        take_span(query, covered);
        rest = cut(&PERIOD, &rest);
    }
    if let Some(covered) =
        js::captures(&PLACED, &rest).and_then(|found| placed_span(zone, now, &found))
    {
        take_span(query, covered);
        rest = cut(&PLACED, &rest);
    }
    if let Some(start) = js::captures(&DATED, &rest)
        .and_then(|found| month_start(zone, now, found[1].unwrap_or_default(), found[2]))
    {
        let next = first_of(start.year(), i64::from(start.month0()) + 1);
        take_span(query, span(zone, start, next));
        rest = cut(&DATED, &rest);
    }
    if js::test(&RECENT, &rest) {
        let after = ago(zone, now, 7, "day");
        // The vaguest of them all: it gives way to a date that it contradicts.
        if query.modified_before.is_none_or(|before| after < before) {
            take_span(
                query,
                Span {
                    after: Some(after),
                    before: None,
                },
            );
        }
        rest = cut(&RECENT, &rest);
    }
    rest
}

/// The runs of characters that are no space, with where each begins and ends.
fn tokens(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        match (js::is_space(c), start) {
            (true, Some(from)) => {
                found.push((from, at));
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    if let Some(from) = start {
        found.push((from, text.len()));
    }
    found
}

/// The name that follows "named" or "called", taken out so that nothing in it is read as a time, a size or a place.
fn take_name(text: &str) -> (String, String) {
    let Some((_, start)) = js::find_from(&INTRODUCES_NAME, text, 0) else {
        return (text.to_string(), String::new());
    };
    let tail = &text[start..];
    let (taken, name) = match js::find_from(&QUOTED_NAME, tail, 0) {
        Some((_, end)) => {
            let found = js::captures(&QUOTED_NAME, tail).unwrap_or_default();
            let name = found.get(1).copied().flatten();
            let name = name.or_else(|| found.get(2).copied().flatten());
            (end, name.unwrap_or_default().to_string())
        }
        None => {
            let words: Vec<(usize, usize)> = tokens(tail)
                .into_iter()
                .filter(|&(from, to)| !ARTICLES.contains(&&tail[from..to]))
                .collect();
            let last = words
                .iter()
                .find(|&&(from, to)| {
                    let token = &tail[from..to];
                    js::test(&FILE_NAME_END, token) && !js::test(&SIZE_WORD, token)
                })
                .or_else(|| words.first());
            let taken = last.map_or(0, |&(_, to)| to);
            (taken, tail[..taken].to_string())
        }
    };
    (format!("{} {}", &text[..start], &tail[taken..]), name)
}

fn tidy_word(word: &str) -> String {
    prefix(&js::replace_all(&EDGE, word, ""), MAX_WORD_UNITS).to_string()
}

fn push_new<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// What the words of a request come to.
pub fn parse(raw: &str, now: i64, zone: &dyn Zone) -> Query {
    let mut query = Query::default();
    let composed = ComposingNormalizerBorrowed::new_nfkc()
        .normalize(&strip_hidden(raw))
        .to_lowercase();
    let single = js::single_spaces(&composed);
    let (text, name) = take_name(&format!(" {} ", prefix(js_trim(&single), MAX_INPUT_UNITS)));
    let text = sizes(&mut query, text);
    let mut text = times(&mut query, zone, now, text);
    if let Some(found) = js::captures(&ROOT, &text) {
        query.root = found[1].map(str::to_string);
        text = cut(&ROOT, &text);
    }

    // What follows "named" or "called" is the name as it stands: a kind in it stays part of the name.
    let mut parts = js::split(&INTRODUCES_NAME, &text).into_iter();
    let before = parts.next().unwrap_or_default();
    let after: Vec<&str> = std::iter::once(name.as_str()).chain(parts).collect();
    let after = after.join(" ");
    let mut words: Vec<String> = Vec::new();
    let mut extensions: Vec<String> = Vec::new();
    let mut kinds: Vec<Kind> = Vec::new();
    let (mut saw_files, mut saw_folders) = (false, false);
    for token in before.split(' ').filter(|token| !token.is_empty()) {
        if let Some(typed) = js::captures(&TYPED_EXTENSION, token) {
            push_new(&mut extensions, typed[1].unwrap_or_default().to_string());
            continue;
        }
        let word = tidy_word(token);
        if word.is_empty() {
            continue;
        }
        saw_files |= word == "file" || word == "files";
        saw_folders |= word == "folder" || word == "folders";
        let singular = word.strip_suffix('s').unwrap_or(&word);
        let extension = [word.as_str(), singular]
            .into_iter()
            .find(|candidate| EXTENSION_WORDS.contains(candidate));
        if let Some(extension) = extension {
            push_new(&mut extensions, format!(".{extension}"));
            continue;
        }
        if let Some(kind) = Kind::of_word(&word) {
            push_new(&mut kinds, kind);
            if word == "screenshot" || word == "screenshots" {
                words.push("screenshot".to_string());
            }
            continue;
        }
        if !STOP_WORDS.contains(&word.as_str()) {
            words.push(word);
        }
    }
    for token in after.split(' ') {
        let word = tidy_word(token);
        if !word.is_empty() && !ARTICLES.contains(&word.as_str()) {
            words.push(word);
        }
    }

    for kind in Kind::ALL {
        if !kinds.contains(&kind) {
            continue;
        }
        query.kinds.push(kind);
        for extension in kind.extensions() {
            push_new(&mut extensions, (*extension).to_string());
        }
    }
    query.extensions = extensions;
    for word in words {
        push_new(&mut query.words, word);
    }
    query.words.truncate(MAX_WORDS);

    let by_size = query.min_bytes.is_some() || query.max_bytes.is_some();
    query.include = if !query.extensions.is_empty() || by_size {
        Include::Files
    } else if saw_files && saw_folders {
        Include::Both
    } else if saw_folders {
        Include::Folders
    } else if saw_files {
        Include::Files
    } else {
        Include::Both
    };
    query
}

/// A name as names and requests are compared: lower case, composed one way, without the accents of Latin letters.
pub fn fold(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return lower;
    }
    let decomposed = DecomposingNormalizerBorrowed::new_nfd().normalize(&lower);
    let bare = js::replace_each(&LATIN_MARKS, &decomposed, |found| {
        found.chars().take(1).collect()
    });
    ComposingNormalizerBorrowed::new_nfkc()
        .normalize(&bare)
        .into_owned()
}

impl Query {
    /// It asks for nothing that would tell one file from another: every file there is.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.extensions.is_empty()
            && self.modified_after.is_none()
            && self.modified_before.is_none()
            && self.min_bytes.is_none()
            && self.max_bytes.is_none()
            && self.include != Include::Folders
    }

    /// The name has every word, and one of the extensions asked for.
    pub fn matches_name(&self, name: &str) -> bool {
        let folded = fold(name);
        self.words.iter().all(|word| folded.contains(&fold(word)))
            && (self.extensions.is_empty()
                || extension_of(name).is_some_and(|ext| self.extensions.contains(&ext)))
    }

    /// Whether a file (`size` given) or a folder is what is asked for.
    pub fn matches(&self, name: &str, size: Option<u64>, modified: i64) -> bool {
        let wanted = match size {
            // A folder answers a request about names, or one that asks for folders.
            None => {
                self.include != Include::Files
                    && (self.include != Include::Both || !self.words.is_empty())
            }
            Some(_) => self.include != Include::Folders,
        };
        wanted
            && self.matches_name(name)
            && self.modified_after.is_none_or(|after| modified >= after)
            && self.modified_before.is_none_or(|before| modified < before)
            && size.is_none_or(|size| {
                self.min_bytes.is_none_or(|least| size >= least)
                    && self.max_bytes.is_none_or(|most| size <= most)
            })
    }

    /// How well a name answers the words: the whole name, then its beginning, then each word that stands on its own.
    pub fn rank(&self, name: &str) -> u32 {
        if self.words.is_empty() {
            return 0;
        }
        let lower = fold(name);
        let words: Vec<String> = self.words.iter().map(|word| fold(word)).collect();
        let stem = match lower.rfind('.') {
            Some(dot) if extension_of(name).is_some() => &lower[..dot],
            _ => lower.as_str(),
        };
        let mut score = 0;
        if js_trim(&js::replace_all(&SEPARATORS, stem, " ")) == words.join(" ") {
            score += 4;
        }
        if lower.starts_with(words[0].as_str()) {
            score += 2;
        }
        for word in &words {
            if let Some(at) = lower.find(word.as_str())
                && !js::test(&LETTER_OR_NUMBER_END, &lower[..at])
            {
                score += 1;
            }
        }
        score
    }

    /// The request as it was understood.
    pub fn describe(&self, zone: &dyn Zone) -> String {
        let covered: Vec<&str> = self
            .kinds
            .iter()
            .flat_map(|kind| kind.extensions().iter().copied())
            .collect();
        let typed = self
            .extensions
            .iter()
            .filter(|ext| !covered.contains(&ext.as_str()));
        let labels: Vec<String> = self
            .kinds
            .iter()
            .map(|kind| kind.name().to_string())
            .chain(typed.map(|ext| ext[1..].to_uppercase()))
            .collect();
        let noun = if !labels.is_empty() {
            format!("{} files", labels.join(" or "))
        } else {
            match self.include {
                Include::Folders => "folders",
                Include::Files => "files",
                Include::Both => "files and folders",
            }
            .to_string()
        };
        let mut clauses = Vec::new();
        if !self.words.is_empty() {
            clauses.push(format!("named \"{}\"", self.words.join(" ")));
        }
        match (self.min_bytes, self.max_bytes) {
            (Some(least), Some(most)) => clauses.push(format!(
                "between {} and {}",
                size_text(least),
                size_text(most)
            )),
            (Some(least), None) => clauses.push(format!("of at least {}", size_text(least))),
            (None, Some(most)) => clauses.push(format!("of at most {}", size_text(most))),
            (None, None) => {}
        }
        clauses.extend(when_text(zone, self.modified_after, self.modified_before));
        if let Some(root) = &self.root {
            let mut chars = root.chars();
            let capital: String = chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            });
            clauses.push(format!("in {capital}"));
        }
        if clauses.is_empty() {
            noun
        } else {
            format!("{noun} {}", clauses.join(", "))
        }
    }
}

pub fn size_text(bytes: u64) -> String {
    let tenths = |value: f64| {
        let rounded = (value * 10.0).round() / 10.0;
        format!("{rounded}")
    };
    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < MB {
        format!("{} KB", (bytes as f64 / KB as f64).round())
    } else if bytes < GB {
        format!("{} MB", tenths(bytes as f64 / MB as f64))
    } else {
        format!("{} GB", tenths(bytes as f64 / GB as f64))
    }
}

/// A day as "Nov 2, 2026".
pub fn day_text(zone: &dyn Zone, moment: i64) -> String {
    zone.local(moment).format("%b %-d, %Y").to_string()
}

/// What a time that was asked for is: a whole year or month, a day, a week, or the moments at its ends.
fn when_text(zone: &dyn Zone, after: Option<i64>, before: Option<i64>) -> Option<String> {
    let day = |moment| day_text(zone, moment);
    let (after, before) = match (after, before) {
        (None, None) => return None,
        (Some(after), None) => return Some(format!("changed since {}", day(after))),
        (None, Some(before)) => return Some(format!("last changed before {}", day(before))),
        (Some(after), Some(before)) => (after, before),
    };
    let start: NaiveDateTime = zone.local(after);
    let end = zone.local(before);
    let first = start.day() == 1 && start.hour() == 0;
    let ends = |date| before == midnight(zone, date);
    Some(
        if first
            && start.month0() == 0
            && end.year() == start.year() + 1
            && end.month0() == 0
            && end.day() == 1
        {
            format!("changed in {}", start.year())
        } else if first && ends(first_of(start.year(), i64::from(start.month0()) + 1)) {
            format!("changed in {}", start.format("%B %Y"))
        } else if ends(add_days(start.date(), 1)) {
            format!("changed on {}", day(after))
        } else if ends(add_days(start.date(), 7)) && start.weekday() == chrono::Weekday::Mon {
            format!("changed in the week of {}", day(after))
        } else {
            format!("changed between {} and {}", day(after), day(before))
        },
    )
}
