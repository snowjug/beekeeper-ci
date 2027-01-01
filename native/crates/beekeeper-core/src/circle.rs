//! Circle to Search (`src/main/circle`): where a selection drawn on the overlay lies in the picture, what was read
//! there, and what the results' buttons open. The overlay works in its own logical pixels (DIPs), the picture in the
//! screen's.

use chrono::{FixedOffset, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::{Value, json};

use crate::actions::{Platform, Ticket, encode_component};
use crate::bar::Rect;
use crate::commands::info::math::{self, Read};
use crate::commands::words::format_number;
use crate::security::safe_url;

const EPSILON: f64 = 1e-6;
/// The smallest side of a crop, so that a thin stroke still gives something.
const MIN_SIDE: f64 = 8.0;
/// Half the region read around a tap: a wide, short band, one line and its neighbours.
const TAP_HALF: (f64, f64) = (340.0, 70.0);
/// How near a word a tap counts.
const TAP_SLOP: f64 = 10.0;
/// What a tapped word's selection stands out by.
const TAP_PAD: f64 = 6.0;
/// The most of a text that goes into a search link, in characters and once encoded.
const MAX_QUERY: usize = 1000;
const MAX_ENCODED_QUERY: usize = 1900;
/// When a date without a time reminds.
const REMINDER_HOUR: u32 = 9;

/// The overlay's size, in its DIPs, and the picture's, in its pixels.
#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    pub image_width: u32,
    pub image_height: u32,
}

/// A part of the picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

fn normalized(rect: Rect) -> Rect {
    Rect {
        x: rect.x + rect.width.min(0.0),
        y: rect.y + rect.height.min(0.0),
        width: rect.width.abs(),
        height: rect.height.abs(),
    }
}

fn padded(rect: Rect, pad: f64) -> Rect {
    let rect = normalized(rect);
    let (width, height) = (
        (rect.width + 2.0 * pad).max(0.0),
        (rect.height + 2.0 * pad).max(0.0),
    );
    Rect {
        x: rect.x + (rect.width - width) / 2.0,
        y: rect.y + (rect.height - height) / 2.0,
        width,
        height,
    }
}

fn contains(rect: Rect, x: f64, y: f64) -> bool {
    let rect = normalized(rect);
    x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
}

/// What both cover; none when they only touch.
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (a, b) = (normalized(a), normalized(b));
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (right, bottom) = (
        (a.x + a.width).min(b.x + b.width),
        (a.y + a.height).min(b.y + b.height),
    );
    (right > x && bottom > y).then_some(Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

/// A side of at least `MIN_SIDE` around the middle of `start..end`, within `0..limit`.
fn fit_axis(start: f64, end: f64, limit: f64) -> (f64, f64) {
    let wanted = MIN_SIDE.min(limit);
    if end - start >= wanted {
        return (start, end);
    }
    let from = ((start + end) / 2.0 - wanted / 2.0)
        .round()
        .clamp(0.0, limit - wanted);
    (from, from + wanted)
}

impl Geometry {
    /// Pixels of the picture per DIP of the overlay, on each axis.
    fn scale(&self) -> (f64, f64) {
        let of = |image: u32, bounds: f64| {
            if image > 0 && bounds > 0.0 {
                f64::from(image) / bounds
            } else {
                1.0
            }
        };
        (
            of(self.image_width, self.width),
            of(self.image_height, self.height),
        )
    }

    fn screen(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            width: self.width,
            height: self.height,
        }
    }

    /// The pixels of the picture that a selection touches, at least 8 a side; none for no picture.
    pub fn crop(&self, selection: Rect) -> Option<Crop> {
        let selection = normalized(selection);
        let finite = [selection.x, selection.y, selection.width, selection.height]
            .iter()
            .all(|value| value.is_finite());
        if self.image_width == 0 || self.image_height == 0 || !finite {
            return None;
        }
        let (sx, sy) = self.scale();
        let (width, height) = (f64::from(self.image_width), f64::from(self.image_height));
        let (left, top) = (selection.x * sx, selection.y * sy);
        let (right, bottom) = (left + selection.width * sx, top + selection.height * sy);
        let x0 = (left.clamp(0.0, width) + EPSILON).floor();
        let y0 = (top.clamp(0.0, height) + EPSILON).floor();
        let x1 = (right.clamp(0.0, width) - EPSILON).ceil();
        let y1 = (bottom.clamp(0.0, height) - EPSILON).ceil();
        let (from_x, to_x) = fit_axis(x0, x0.max(x1), width);
        let (from_y, to_y) = fit_axis(y0, y0.max(y1), height);
        // Whole numbers within the picture.
        Some(Crop {
            x: from_x as u32,
            y: from_y as u32,
            width: (to_x - from_x) as u32,
            height: (to_y - from_y) as u32,
        })
    }
}

/// How many times a crop is enlarged before it is read, so that small letters are about 20 px high.
pub fn upscale(crop: Crop, scale_factor: f64) -> f64 {
    let pixels = u64::from(crop.width) * u64::from(crop.height);
    if scale_factor >= 1.75 || pixels > 2_000_000 {
        1.0
    } else if pixels > 700_000 {
        1.5
    } else {
        2.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub bbox: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
}

impl Line {
    /// The words a space apart, but for Chinese and Japanese, which put none between them while Windows' reader gives
    /// each character as a word.
    pub(crate) fn text(&self) -> String {
        let mut text = String::new();
        let words = self.words.iter().map(|word| word.text.trim());
        for word in words.filter(|word| !word.is_empty()) {
            let joined = text.chars().next_back().is_some_and(unspaced)
                && word.chars().next().is_some_and(unspaced);
            if !text.is_empty() && !joined {
                text.push(' ');
            }
            text.push_str(word);
        }
        text
    }

    fn bbox(&self) -> Rect {
        let mut boxes = self.words.iter().map(|word| normalized(word.bbox));
        let Some(first) = boxes.next() else {
            return Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
        };
        boxes.fold(first, |all, one| {
            let (x, y) = (all.x.min(one.x), all.y.min(one.y));
            Rect {
                x,
                y,
                width: (all.x + all.width).max(one.x + one.width) - x,
                height: (all.y + all.height).max(one.y + one.height) - y,
            }
        })
    }
}

/// A character of Chinese or Japanese writing, their punctuation and full-width forms included (Korean writes spaces).
fn unspaced(c: char) -> bool {
    matches!(
        c,
        '\u{3000}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FF00}'..='\u{FF9F}'
            | '\u{20000}'..='\u{3FFFF}'
    )
}

/// Lines that stand on one row next to each other, as one: Windows' reader splits text set in columns, as in Notepad or
/// a code editor, into a line a word. Words more than two letters' height apart stay apart, as a page's columns do.
pub fn joined(lines: Vec<Line>) -> Vec<Line> {
    fn root(group: &mut [usize], mut at: usize) -> usize {
        while group[at] != at {
            group[at] = group[group[at]];
            at = group[at];
        }
        at
    }
    let boxes: Vec<Rect> = lines.iter().map(Line::bbox).collect();
    let mut group: Vec<usize> = (0..lines.len()).collect();
    for (one, a) in boxes.iter().enumerate() {
        for (other, b) in boxes.iter().enumerate().skip(one + 1) {
            let height = a.height.min(b.height);
            let level = ((a.y + a.height / 2.0) - (b.y + b.height / 2.0)).abs() <= height / 2.0;
            let gap = (b.x - (a.x + a.width)).max(a.x - (b.x + b.width));
            if level && gap <= 2.0 * height {
                let (one, other) = (root(&mut group, one), root(&mut group, other));
                group[one.max(other)] = one.min(other);
            }
        }
    }
    // In the order of the first line of each, its words from left to right.
    let mut rows: Vec<(usize, Vec<Word>)> = Vec::new();
    for (at, line) in lines.into_iter().enumerate() {
        let first = root(&mut group, at);
        match rows.iter_mut().find(|(of, _)| *of == first) {
            Some((_, words)) => words.extend(line.words),
            None => rows.push((first, line.words)),
        }
    }
    rows.into_iter()
        .map(|(_, mut words)| {
            words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            Line { words }
        })
        .collect()
}

/// What was read in `crop` enlarged `factor` times, placed in the overlay.
pub fn placed(lines: Vec<Line>, crop: Crop, factor: f64, geometry: Geometry) -> Vec<Line> {
    let (sx, sy) = geometry.scale();
    let place = |bbox: Rect| Rect {
        x: (f64::from(crop.x) + bbox.x / factor) / sx,
        y: (f64::from(crop.y) + bbox.y / factor) / sy,
        width: bbox.width / factor / sx,
        height: bbox.height / factor / sy,
    };
    lines
        .into_iter()
        .map(|line| Line {
            words: line
                .words
                .into_iter()
                .map(|word| Word {
                    bbox: place(word.bbox),
                    ..word
                })
                .collect(),
        })
        .filter(|line| !line.words.is_empty())
        .collect()
}

pub fn rect_json(rect: Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height })
}

/// The page's `OcrResultDto`. Windows says nothing of how sure it is.
pub fn reading(lines: &[Line], took_ms: u64) -> Value {
    let word =
        |word: &Word| json!({ "text": word.text, "confidence": 1, "bbox": rect_json(word.bbox) });
    let text: Vec<String> = lines.iter().map(Line::text).collect();
    let words: Vec<Value> = lines
        .iter()
        .flat_map(|line| line.words.iter().map(word))
        .collect();
    let lines: Vec<Value> = lines
        .iter()
        .map(|line| {
            let words: Vec<Value> = line.words.iter().map(word).collect();
            json!({
                "text": line.text(), "confidence": 1, "bbox": rect_json(line.bbox()), "words": words,
            })
        })
        .collect();
    json!({
        "text": text.join("\n"),
        "confidence": 1,
        "lines": lines,
        "words": words,
        "durationMs": took_ms,
    })
}

/// The region that is read around a tap.
pub fn tap_band(x: f64, y: f64, geometry: Geometry) -> Rect {
    let band = Rect {
        x: x - TAP_HALF.0,
        y: y - TAP_HALF.1,
        width: TAP_HALF.0 * 2.0,
        height: TAP_HALF.1 * 2.0,
    };
    overlap(band, geometry.screen()).unwrap_or_else(|| geometry.screen())
}

/// The word under the pointer, else the nearest one within a few pixels: its line's place and its own.
pub fn tapped(lines: &[Line], x: f64, y: f64) -> Option<(usize, usize)> {
    let mut best: Option<((usize, usize), f64)> = None;
    for (line_at, line) in lines.iter().enumerate() {
        for (word_at, word) in line.words.iter().enumerate() {
            if word.text.trim().is_empty() {
                continue;
            }
            let distance = if contains(word.bbox, x, y) {
                0.0
            } else if contains(padded(word.bbox, TAP_SLOP), x, y) {
                let center = (
                    word.bbox.x + word.bbox.width / 2.0,
                    word.bbox.y + word.bbox.height / 2.0,
                );
                (center.0 - x).hypot(center.1 - y) + 1.0
            } else {
                continue;
            };
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some(((line_at, word_at), distance));
            }
        }
    }
    best.map(|(hit, _)| hit)
}

/// What a tap picked, a word or (for a double tap) its whole line, and the selection around it.
pub fn picked(
    lines: &[Line],
    (line_at, word_at): (usize, usize),
    whole_line: bool,
    geometry: Geometry,
) -> Option<(Rect, Vec<Line>)> {
    let line = lines.get(line_at)?;
    let word = line.words.get(word_at)?;
    let source = if whole_line { line.bbox() } else { word.bbox };
    let around = padded(source, TAP_PAD);
    let around = overlap(around, geometry.screen()).unwrap_or(around);
    let chosen = if whole_line {
        line.clone()
    } else {
        Line {
            words: vec![word.clone()],
        }
    };
    Some((around, vec![chosen]))
}

/// The text cleaned and cut so that it fits into a link.
fn query(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cut: String = cleaned.chars().take(MAX_QUERY).collect();
    while encode_component(&cut).len() > MAX_ENCODED_QUERY {
        cut.pop();
    }
    cut.trim().to_string()
}

/// The link that opens the read text: Bing's search, or its translator into English. None for no text.
pub fn text_link(kind: &str, text: &str) -> Option<String> {
    let text = query(text);
    if text.is_empty() {
        return None;
    }
    let encoded = encode_component(&text);
    Some(match kind {
        "translate" => {
            format!("https://www.bing.com/translator?text={encoded}&from=auto&to=en")
        }
        _ => format!("https://www.bing.com/search?q={encoded}"),
    })
}

/// Where the cut picture is pasted to search with it.
pub const VISUAL_SEARCH: &str = "https://www.bing.com/visualsearch";

fn mailto(address: &str) -> Option<String> {
    let address = address.trim();
    if !(6..=254).contains(&address.len()) {
        return None;
    }
    let (local, domain) = address.split_once('@')?;
    let atom = |c: char| c.is_ascii_alphanumeric() || "_%+-".contains(c);
    let local_ok = local.len() <= 64
        && local
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(atom));
    let labels: Vec<&str> = domain.split('.').collect();
    let label_ok = |label: &&str| {
        (1..=63).contains(&label.len())
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let tld_ok = labels.last().is_some_and(|tld| {
        ((2..=24).contains(&tld.len()) && tld.chars().all(|c| c.is_ascii_alphabetic()))
            || tld.starts_with("xn--")
    });
    (local_ok && domain.len() <= 253 && labels.len() >= 2 && labels.iter().all(label_ok) && tld_ok)
        .then(|| format!("mailto:{}@{domain}", local.replace('%', "%25")))
}

/// When "2026-11-10", "2026-11-10T15:30" or "2026-11-10T15:30:45+05:30" reminds, in ms since the epoch, after `now`: a
/// time that names its zone is that instant, one without is local, and a date alone reminds at nine. Anything else, a
/// zone that cannot be one too, is none.
fn reminder_time<Z: TimeZone>(iso: &str, now: i64, zone: &Z) -> Option<i64> {
    let (date, time) = match iso.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (iso, None),
    };
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let (clock, named) = match time {
        Some(time) => time.split_at(time.find(['Z', 'z', '+', '-']).unwrap_or(time.len())),
        None => ("", ""),
    };
    let (hour, minute, second) = match time {
        Some(_) => {
            let mut parts = clock.split(':');
            let hour = parts.next()?.parse().ok()?;
            let minute = parts.next()?.parse().ok()?;
            let second = match parts.next() {
                Some(seconds) => whole_seconds(seconds)?,
                None => 0,
            };
            if parts.next().is_some() {
                return None;
            }
            (hour, minute, second)
        }
        None => (REMINDER_HOUR, 0, 0),
    };
    let written = date.and_hms_opt(hour, minute, second)?;
    let at = if named.is_empty() {
        zone.from_local_datetime(&written)
            .earliest()?
            .timestamp_millis()
    } else {
        offset(named)?
            .from_local_datetime(&written)
            .single()?
            .timestamp_millis()
    };
    (at > now).then_some(at)
}

/// The seconds of "45" or "45.250".
fn whole_seconds(seconds: &str) -> Option<u32> {
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
    let digits = !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| whole.parse().ok()).flatten()
}

/// The offset that "Z", "+05:30" or "-0800" names.
fn offset(zone: &str) -> Option<FixedOffset> {
    if zone.eq_ignore_ascii_case("Z") {
        return FixedOffset::east_opt(0);
    }
    let sign = match zone.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let digits = zone.get(1..)?.replacen(':', "", 1);
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits.get(..2)?.parse().ok()?;
    let minutes: i32 = digits.get(2..)?.parse().ok()?;
    if minutes > 59 {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

/// Why an action of the overlay does not go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Stopped,
    Closed,
    ReadOnly,
}

impl Refusal {
    pub fn message(self) -> &'static str {
        match self {
            Refusal::Stopped => "Stopped",
            Refusal::Closed => "Circle to Search was closed",
            Refusal::ReadOnly => "Read-only mode is on",
        }
    }
}

/// What the overlay's actions may still do, asked right before each thing that they do: nothing once Esc or "stop" came
/// since the overlay was asked for or once it closed, and in read-only mode nothing is opened, copied, saved or set.
pub struct Gate<'a> {
    pub stop: &'a Ticket,
    /// Whether the overlay that the action is of is still open.
    pub open: &'a dyn Fn() -> bool,
    pub read_only: &'a dyn Fn() -> bool,
}

impl Gate<'_> {
    pub fn pass(&self) -> Result<(), Refusal> {
        if self.stop.ended() {
            Err(Refusal::Stopped)
        } else if !(self.open)() {
            Err(Refusal::Closed)
        } else if (self.read_only)() {
            Err(Refusal::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn check(&self) -> Result<(), String> {
        self.pass().map_err(|refusal| refusal.message().to_string())
    }
}

/// "Copy image".
pub fn copy_image(platform: &dyn Platform, gate: &Gate<'_>, png: &[u8]) -> Result<(), String> {
    gate.check()?;
    platform.copy_image(png).map_err(|error| error.message)
}

/// "Copy text", of what was read.
pub fn copy_text(platform: &dyn Platform, gate: &Gate<'_>, text: &str) -> Result<(), String> {
    gate.check()?;
    match platform.copy_text(text) {
        true => Ok(()),
        false => Err("The text could not be copied".to_string()),
    }
}

/// "Save image": into Pictures/Beekeeper, as the overlay and PRIVACY.md say, not into the folder set for screenshots.
/// The path it was saved at.
pub fn save_image(
    platform: &dyn Platform,
    gate: &Gate<'_>,
    png: &[u8],
    now: NaiveDateTime,
) -> Result<String, String> {
    gate.check()?;
    platform
        .save_picture(&format!("Circle-{}", now.format("%Y-%m-%d-%H-%M-%S")), png)
        .map_err(|error| error.message)
}

/// "Search with image": Bing's visual search takes no file from an app, so the part is copied, to be pasted there.
/// Whether the browser opened.
pub fn search_image(platform: &dyn Platform, gate: &Gate<'_>, png: &[u8]) -> Result<bool, String> {
    copy_image(platform, gate, png)?;
    gate.check()?;
    Ok(platform.open_url(VISUAL_SEARCH))
}

/// "Search" or "Translate" for what was read. Whether the browser opened.
pub fn open_text(
    platform: &dyn Platform,
    gate: &Gate<'_>,
    kind: &str,
    text: &str,
) -> Result<bool, String> {
    let Some(link) = text_link(kind, text) else {
        return Ok(false);
    };
    gate.check()?;
    Ok(platform.open_url(&link))
}

/// A link that the overlay's page opens (`app:openExternal`): a web address that may be opened, held back as what else
/// the overlay does.
pub fn open_link(platform: &dyn Platform, gate: &Gate<'_>, url: &str) -> Result<bool, String> {
    let Some(url) = safe_url(url) else {
        return Ok(false);
    };
    gate.check()?;
    Ok(platform.open_url(&url))
}

/// What one of the smart actions found in the text does.
#[derive(Debug, PartialEq)]
pub enum Smart {
    /// A web address, for the browser.
    Open(String),
    /// A `mailto:` of a validated address, for the mail app.
    Mail(String),
    CopyPhone(String),
    /// A reminder at this time, in ms since the epoch.
    Remind(i64),
    /// The result, to be copied, and what is said of it.
    Calculated {
        result: String,
        message: String,
    },
    Refused(&'static str),
}

/// Does `smart`, as the page is told (`SmartActionResult`); `remind` schedules the reminder, asking the check that it
/// is given once it may wait no more. A calculation that may not be copied (read-only mode) is still shown.
pub fn perform(
    platform: &dyn Platform,
    gate: &Gate<'_>,
    smart: Smart,
    remind: impl FnOnce(i64, &dyn Fn() -> bool) -> bool,
) -> Value {
    let done = |ok: bool, message: &str| json!({ "ok": ok, "message": message });
    let refused = gate.pass().err();
    match (smart, refused) {
        (Smart::Refused(message), _) => done(false, message),
        (Smart::Calculated { result, message }, None | Some(Refusal::ReadOnly)) => {
            let copied = refused.is_none() && platform.copy_text(&result);
            let message = if copied {
                format!("{message} (copied)")
            } else {
                message
            };
            json!({ "ok": true, "message": message, "resultText": result })
        }
        (_, Some(refusal)) => done(false, refusal.message()),
        (Smart::Open(link), None) => match platform.open_url(&link) {
            true => json!({ "ok": true }),
            false => done(false, "It could not be opened."),
        },
        (Smart::Mail(link), None) => match platform.open_mail(&link) {
            true => json!({ "ok": true }),
            false => done(false, "No mail app could be opened."),
        },
        (Smart::CopyPhone(number), None) => match platform.copy_text(&number) {
            true => done(true, "Phone number copied."),
            false => done(false, "It could not be copied."),
        },
        (Smart::Remind(at), None) => match remind(at, &|| gate.pass().is_ok()) {
            true => done(true, "Reminder added."),
            false => done(
                false,
                gate.pass()
                    .err()
                    .map_or("The reminder could not be saved.", Refusal::message),
            ),
        },
    }
}

pub fn smart_action<Z: TimeZone>(kind: &str, value: &str, now: i64, zone: &Z) -> Smart {
    match kind {
        // Web addresses only: a mailto: here would carry headers that nobody validated (see "email").
        "url" => match safe_url(value) {
            Some(link) => Smart::Open(link),
            None => Smart::Refused("That link cannot be opened."),
        },
        "email" => match mailto(value) {
            Some(link) => Smart::Mail(link),
            None => Smart::Refused("That e-mail address looks invalid."),
        },
        "phone" => Smart::CopyPhone(value.to_string()),
        "date" => match reminder_time(value, now, zone) {
            Some(at) => Smart::Remind(at),
            None => Smart::Refused("That date has already passed."),
        },
        "math" => match math::evaluate(&value.to_lowercase()) {
            Read::Value { value: total, .. } => {
                let result = format_number(total, 10);
                Smart::Calculated {
                    message: format!("{value} = {result}"),
                    result,
                }
            }
            _ => Smart::Refused("I could not calculate that."),
        },
        _ => Smart::Refused("That did not work."),
    }
}
