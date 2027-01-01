//! The words of a web page (the text of `main/hive/web/htmlText.ts`): what a person who looked at it would read, without
//! markup, scripts, styles and what is hidden. Read forwards; not a browser's parser.

use std::collections::HashMap;

use super::{decode_entities, number};
use crate::text::is_js_space;

/// The most elements that are kept as open.
const MAX_OPEN: usize = 512;
const MAX_ALT_CHARS: usize = 200;

/// Elements that have no content, and no end.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
/// Elements whose content is not words: dropped to the closing tag.
const DROPPED: &[&str] = &[
    "script", "style", "template", "noscript", "svg", "iframe", "object", "canvas",
];
/// Elements that may hold one of their own name.
const NESTS: &[&str] = &["template", "svg", "object", "canvas"];
/// Drawings and formulas, the only ones in which a slash before the `>` ends the element.
const FOREIGN: &[&str] = &["svg", "math"];
const PARAGRAPH_BREAKS: &[&str] = &["p", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote"];
const LINE_BREAKS: &[&str] = &[
    "div",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "ul",
    "ol",
    "li",
    "table",
    "tr",
    "pre",
    "hr",
    "form",
    "fieldset",
    "figure",
    "figcaption",
    "dl",
    "dt",
    "dd",
    "details",
    "summary",
    "address",
    "caption",
    "thead",
    "tbody",
    "tfoot",
    "center",
];
/// Elements that a browser does not show though nothing on the page hides them.
const NOT_SHOWN: &[&str] = &["datalist", "noembed", "noframes", "rp", "audio", "video"];
/// Elements whose content is text and not elements.
const TEXT_ELEMENTS: &[&str] = &[
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "noscript",
];
/// The attributes that are read.
const WANTED: &[&str] = &["alt", "style", "hidden", "aria-hidden", "open"];

/// The open elements that a start tag ends, as a page may leave their end tags out.
fn ends(name: &str) -> &'static [&'static str] {
    match name {
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "tr" => &["td", "th", "tr"],
        "td" | "th" => &["td", "th"],
        "option" => &["option"],
        _ => &[],
    }
}

fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "laquo" => '«',
        "raquo" => '»',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "euro" => '€',
        "pound" => '£',
        "yen" => '¥',
        "cent" => '¢',
        "deg" => '°',
        "plusmn" => '±',
        "times" => '×',
        "divide" => '÷',
        "frac12" => '½',
        "sect" => '§',
        "para" => '¶',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        "darr" => '↓',
        "check" => '✓',
        "hearts" => '♥',
        _ => return None,
    })
}

fn entity(name: &str) -> Option<char> {
    if let Some(digits) = name.strip_prefix('#') {
        let code = match digits.strip_prefix(['x', 'X']) {
            Some(hex) => number(hex, 16, 6),
            None => number(digits, 10, 8),
        }?;
        // Not a control, save a tab or a line break.
        let text = code == 0x09 || code == 0x0a || (code >= 0x20 && !(0x7f..=0x9f).contains(&code));
        return char::from_u32(code).filter(|_| text);
    }
    let letters = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && (2..=32).contains(&name.len())
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if !letters {
        return None;
    }
    named(name).or_else(|| named(&name.to_ascii_lowercase()))
}

fn decoded(text: &str) -> String {
    decode_entities(text, entity)
}

/// What is written for a reader: words with one space between, lines with the breaks that the elements ask for.
struct Writer {
    out: String,
    chars: usize,
    limit: usize,
    truncated: bool,
    /// The line breaks that the next words are put after.
    pending: u8,
    space: bool,
    /// What stands in front of the next words: the mark of a list item or the sign between two cells.
    marker: &'static str,
    cells: usize,
}

impl Writer {
    fn words(&mut self, raw: &str) {
        if self.truncated || raw.is_empty() {
            return;
        }
        let body: Vec<&str> = raw
            .split(is_js_space)
            .filter(|part| !part.is_empty())
            .collect();
        if body.is_empty() {
            self.space = true;
            return;
        }
        self.space |= raw.starts_with(is_js_space);
        self.put(&body.join(" "), false);
        self.space |= raw.ends_with(is_js_space);
    }

    /// Text that is kept as it is, with its spaces and lines (inside a `pre`).
    fn verbatim(&mut self, raw: &str) {
        if !self.truncated && !raw.is_empty() {
            self.put(&raw.replace("\r\n", "\n").replace('\r', "\n"), true);
        }
    }

    fn block(&mut self, lines: u8) {
        self.pending = self.pending.max(lines);
    }

    fn put(&mut self, body: &str, keep_leading: bool) {
        let mut piece = String::new();
        if !self.out.is_empty() {
            if self.pending > 0 {
                piece.push_str(if self.pending == 1 { "\n" } else { "\n\n" });
            } else if self.space && !keep_leading {
                piece.push(' ');
            }
        }
        (self.pending, self.space) = (0, false);
        piece.push_str(std::mem::take(&mut self.marker));
        piece.push_str(body);
        let room = self.limit - self.chars;
        let count = piece.chars().count();
        if count > room {
            self.out.extend(piece.chars().take(room));
            (self.chars, self.truncated) = (self.limit, true);
        } else {
            self.out.push_str(&piece);
            self.chars += count;
        }
    }
}

struct Tag {
    name: String,
    closing: bool,
    self_closing: bool,
    attributes: Vec<(String, String)>,
    /// The byte after the `>`.
    end: usize,
}

impl Tag {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The byte after the run from `from` of the bytes that `takes`.
fn run_end(bytes: &[u8], from: usize, takes: impl Fn(u8) -> bool) -> usize {
    from + bytes[from..]
        .iter()
        .take_while(|&&byte| takes(byte))
        .count()
}

/// The tag that begins at `from` (a `<`), or None where the markup ends before it does.
fn read_tag(html: &str, from: usize) -> Option<Tag> {
    let bytes = html.as_bytes();
    let closing = bytes.get(from + 1) == Some(&b'/');
    let name_from = from + 1 + usize::from(closing);
    let mut at = run_end(bytes, name_from, |byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-')
    });
    let name = html[name_from..at].to_ascii_lowercase();
    let mut attributes: Vec<(String, String)> = Vec::new();
    let mut self_closing = false;
    let blank = |at: usize| run_end(bytes, at, |byte| byte.is_ascii_whitespace());
    while at < bytes.len() {
        match bytes[at] {
            b'>' => {
                return Some(Tag {
                    name,
                    closing,
                    self_closing,
                    attributes,
                    end: at + 1,
                });
            }
            byte if byte.is_ascii_whitespace() => at += 1,
            b'/' => {
                self_closing = bytes.get(at + 1) == Some(&b'>');
                at += 1;
            }
            _ => {
                let start = at;
                at = run_end(bytes, at, |byte| {
                    !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/')
                });
                // A "=" with no name before it.
                at += usize::from(at == start);
                let key = html[start..at].to_ascii_lowercase();
                at = blank(at);
                let mut value = "";
                if bytes.get(at) == Some(&b'=') {
                    at = blank(at + 1);
                    match bytes.get(at) {
                        Some(&quote @ (b'"' | b'\'')) => {
                            let close = at + 1 + html[at + 1..].find(char::from(quote))?;
                            value = &html[at + 1..close];
                            at = close + 1;
                        }
                        _ => {
                            let start = at;
                            at = run_end(bytes, at, |byte| {
                                !byte.is_ascii_whitespace() && byte != b'>'
                            });
                            value = &html[start..at];
                        }
                    }
                }
                if WANTED.contains(&key.as_str()) && !attributes.iter().any(|(k, _)| *k == key) {
                    attributes.push((key, value.to_string()));
                }
            }
        }
    }
    None
}

/// Where the closing tag of an element that is read as it stands is, and the byte after it; the end of the page when
/// there is none. For an element that may hold one of its own name (`nests`), the one that no inner element opened for.
fn closing_of(html: &str, name: &str, from: usize, nests: bool) -> (usize, usize) {
    let over = (html.len(), html.len());
    let mut at = from;
    if !nests {
        while let Some(found) = html[at..].find("</") {
            let start = at + found;
            let after = start + 2 + name.len();
            let same = html
                .get(start + 2..after)
                .is_some_and(|written| written.eq_ignore_ascii_case(name));
            if same
                && html[after..]
                    .starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            {
                let end = html[after..]
                    .find('>')
                    .map_or(html.len(), |end| after + end + 1);
                return (start, end);
            }
            at = start + 2;
        }
        return over;
    }
    let mut depth = 1;
    while let Some(found) = html[at..].find('<') {
        let open = at + found;
        if html[open..].starts_with("<!--") {
            match html[open + 4..].find("-->") {
                Some(close) => at = open + 4 + close + 3,
                None => return over,
            }
            continue;
        }
        let next = html.as_bytes().get(open + 1).copied().unwrap_or_default();
        if next == b'!' || next == b'?' {
            match html[open + 2..].find('>') {
                Some(close) => at = open + 2 + close + 1,
                None => return over,
            }
            continue;
        }
        if !(next.is_ascii_alphabetic() || next == b'/') {
            at = open + 1;
            continue;
        }
        // A tag is read to its end, so that a value with a tag in it is not taken for one.
        let Some(tag) = read_tag(html, open) else {
            return over;
        };
        at = tag.end;
        if tag.name == name {
            if tag.closing {
                depth -= 1;
                if depth == 0 {
                    return (open, tag.end);
                }
            } else if !(tag.self_closing && FOREIGN.contains(&name)) {
                depth += 1;
            }
        } else if !tag.closing && TEXT_ELEMENTS.contains(&tag.name.as_str()) {
            at = closing_of(html, &tag.name, at, false).1;
        }
    }
    over
}

/// A style's declarations without comments, blanks and "!important", in small letters.
fn css_of(style: &str) -> String {
    let mut css = String::new();
    let mut rest = style;
    while let Some(at) = rest.find("/*") {
        css.push_str(&rest[..at]);
        let comment = &rest[at + 2..];
        rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
    }
    css.push_str(rest);
    let css = css.to_lowercase().replace("!important", "");
    css.split(is_js_space).collect()
}

/// A size of nothing: "0", "0.0", ".0px"…
fn is_zero(value: &str) -> bool {
    let rest = value.trim_start_matches('0');
    let zeros = value.len() - rest.len();
    let rest = match rest.strip_prefix('.') {
        Some(after) => {
            let trimmed = after.trim_start_matches('0');
            if zeros == 0 && trimmed.len() == after.len() {
                return false;
            }
            trimmed
        }
        None if zeros == 0 => return false,
        None => rest,
    };
    !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.')
}

/// Whether a style hides what is in it from a reader: gone, invisible, of no size, clear, or put far off the page.
fn hides_by(style: &str) -> bool {
    let far = |value: &str| {
        value
            .strip_prefix('-')
            .is_some_and(|digits| digits.bytes().take_while(u8::is_ascii_digit).count() >= 4)
    };
    let (mut no_width, mut no_height, mut clipped) = (false, false, false);
    for (name, value) in css_of(style)
        .split(';')
        .filter_map(|declaration| declaration.split_once(':'))
    {
        let hides = match name {
            "display" => value.starts_with("none"),
            "visibility" => value.starts_with("hidden") || value.starts_with("collapse"),
            "font-size" | "opacity" => is_zero(value),
            "color" => value.starts_with("transparent"),
            "left" | "right" | "top" | "bottom" | "text-indent" => far(value),
            "clip" => value
                .replace("px", "")
                .replace(',', "")
                .starts_with("rect(0000)"),
            "width" | "max-width" => {
                no_width |= is_zero(value);
                false
            }
            "height" | "max-height" => {
                no_height |= is_zero(value);
                false
            }
            "overflow" => {
                clipped |= value.starts_with("hidden");
                false
            }
            _ => false,
        };
        if hides {
            return true;
        }
    }
    (no_width && no_height) || ((no_width || no_height) && clipped)
}

struct Open {
    name: String,
    /// A `details` that is closed: it shows its summary and nothing else.
    collapsed: bool,
    /// A closed `details` whose summary has begun.
    summed: bool,
    /// For the summary of a closed `details`: where the hiding of the `details` stands, which comes back after it.
    resume: Option<usize>,
}

struct Page {
    writer: Writer,
    open: Vec<Open>,
    counts: HashMap<String, usize>,
    /// Elements opened while the list of open ones was full: only their names are counted.
    lost: HashMap<String, usize>,
    lost_count: usize,
    lost_hider: usize,
    /// From which open element on what follows is hidden.
    hidden_from: Option<usize>,
    pre_depth: usize,
}

impl Page {
    fn show(&mut self, raw: &str) {
        if self.hidden_from.is_some() || self.writer.truncated {
            return;
        }
        let text = decoded(raw);
        if self.pre_depth > 0 {
            self.writer.verbatim(&text);
        } else {
            self.writer.words(&text);
        }
    }

    fn top(&self) -> &str {
        self.open.last().map_or("", |open| open.name.as_str())
    }

    fn pop_to(&mut self, index: usize) {
        if self.open.len() > index {
            // The elements that were not kept were opened in one that now ends.
            if self.lost_count > 0 {
                self.lost.clear();
                (self.lost_count, self.lost_hider) = (0, 0);
            }
            for gone in self.open.split_off(index).into_iter().rev() {
                if let Some(count) = self.counts.get_mut(&gone.name) {
                    *count = count.saturating_sub(1);
                }
                if gone.name == "pre" {
                    self.pre_depth = self.pre_depth.saturating_sub(1);
                }
                if self.hidden_from.is_none() {
                    self.hidden_from = gone.resume;
                }
            }
        }
        if self.hidden_from.is_some_and(|from| self.open.len() <= from) {
            self.hidden_from = None;
        }
    }

    fn close(&mut self, name: &str) {
        let visible = self.hidden_from.is_none();
        if let Some(unkept) = self.lost.get_mut(name).filter(|count| **count > 0) {
            *unkept -= 1;
            self.lost_count -= 1;
            if self.lost_hider > self.lost_count {
                self.hidden_from = None;
                self.lost_hider = 0;
            }
        } else if self.counts.get(name).is_some_and(|&count| count > 0) {
            let index = self.open.iter().rposition(|open| open.name == name);
            self.pop_to(index.unwrap_or_default());
        }
        if visible {
            if name == "li" {
                self.writer.marker = "";
                self.writer.block(1);
            } else if PARAGRAPH_BREAKS.contains(&name) {
                self.writer.block(2);
            } else if LINE_BREAKS.contains(&name) {
                self.writer.block(1);
            }
        }
    }

    /// Ends what this start tag ends, and says whether what is in it is hidden.
    fn enter(&mut self, tag: &Tag) -> bool {
        let name = tag.name.as_str();
        // A paragraph that is not closed, a list item or a cell.
        while ends(name).contains(&self.top()) {
            self.pop_to(self.open.len() - 1);
        }
        if self.top() == "p" && (PARAGRAPH_BREAKS.contains(&name) || LINE_BREAKS.contains(&name)) {
            self.pop_to(self.open.len() - 1);
        }
        tag.attribute("hidden").is_some()
            || tag
                .attribute("aria-hidden")
                .is_some_and(|value| decoded(value).trim().eq_ignore_ascii_case("true"))
            || tag
                .attribute("style")
                .is_some_and(|style| hides_by(&decoded(style)))
            || NOT_SHOWN.contains(&name)
            || (name == "dialog" && tag.attribute("open").is_none())
    }

    fn start(&mut self, tag: &Tag, self_closing: bool, hides: bool) {
        let name = tag.name.as_str();
        // A `details` that is not open shows its first summary and nothing else of what it holds.
        let collapses = name == "details" && tag.attribute("open").is_none() && !hides;
        let summary_of = name == "summary"
            && self
                .open
                .last()
                .is_some_and(|details| details.collapsed && !details.summed)
            && self.hidden_from == self.open.len().checked_sub(1);
        if !VOID.contains(&name) && !self_closing {
            if self.open.len() < MAX_OPEN {
                let mut entry = Open {
                    name: name.to_string(),
                    collapsed: false,
                    summed: false,
                    resume: None,
                };
                if (hides || collapses) && self.hidden_from.is_none() {
                    self.hidden_from = Some(self.open.len());
                    entry.collapsed = collapses;
                } else if summary_of {
                    if let Some(details) = self.open.last_mut() {
                        details.summed = true;
                    }
                    if !hides {
                        entry.resume = self.hidden_from.take();
                    }
                }
                *self.counts.entry(entry.name.clone()).or_default() += 1;
                self.pre_depth += usize::from(name == "pre");
                self.open.push(entry);
            } else {
                *self.lost.entry(name.to_string()).or_default() += 1;
                self.lost_count += 1;
                if (hides || collapses) && self.hidden_from.is_none() {
                    self.hidden_from = Some(MAX_OPEN);
                    self.lost_hider = self.lost_count;
                }
            }
        }
        // A hidden element that has no end is hidden for itself only.
        if self.hidden_from.is_none() && !(hides && VOID.contains(&name)) {
            self.start_block(tag);
        }
    }

    /// What a start tag does to the lines: the breaks of its element, the marks of items and cells, a picture's words.
    fn start_block(&mut self, tag: &Tag) {
        let name = tag.name.as_str();
        let writer = &mut self.writer;
        match name {
            "br" => writer.pending = (writer.pending + 1).min(2),
            "img" => {
                let alt = decoded(tag.attribute("alt").unwrap_or_default());
                let alt = alt.split(is_js_space).filter(|part| !part.is_empty());
                let alt: String = alt
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(MAX_ALT_CHARS)
                    .collect();
                if !alt.is_empty() {
                    writer.words(&format!(" [image: {alt}] "));
                }
            }
            "li" => {
                writer.block(1);
                writer.marker = "- ";
            }
            "td" | "th" => {
                if writer.cells > 0 {
                    (writer.space, writer.marker) = (true, "| ");
                }
                writer.cells += 1;
            }
            "tr" => {
                writer.block(1);
                writer.cells = 0;
            }
            _ if PARAGRAPH_BREAKS.contains(&name) => writer.block(2),
            _ if LINE_BREAKS.contains(&name) => writer.block(1),
            _ => {}
        }
    }
}

/// The words of the page that a reader sees, at most `limit` characters of them.
pub(super) fn to_text(html: &str, limit: usize) -> String {
    let mut page = Page {
        writer: Writer {
            out: String::new(),
            chars: 0,
            limit,
            truncated: false,
            pending: 0,
            space: false,
            marker: "",
            cells: 0,
        },
        open: Vec::new(),
        counts: HashMap::new(),
        lost: HashMap::new(),
        lost_count: 0,
        lost_hider: 0,
        hidden_from: None,
        pre_depth: 0,
    };
    let mut at = 0;
    while at < html.len() && !page.writer.truncated {
        let Some(next) = html[at..].find('<').map(|found| at + found) else {
            page.show(&html[at..]);
            break;
        };
        if next > at {
            page.show(&html[at..next]);
        }
        at = next;
        if html[at..].starts_with("<!--") {
            at = html[at + 4..]
                .find("-->")
                .map_or(html.len(), |end| at + 4 + end + 3);
            continue;
        }
        let after = html.as_bytes().get(at + 1).copied().unwrap_or_default();
        if after == b'!' || after == b'?' {
            at = html[at + 2..]
                .find('>')
                .map_or(html.len(), |end| at + 2 + end + 1);
            continue;
        }
        if !(after.is_ascii_alphabetic() || after == b'/') {
            page.show("<");
            at += 1;
            continue;
        }
        // The markup ends inside a tag: a browser shows nothing of it.
        let Some(tag) = read_tag(html, at) else {
            break;
        };
        at = tag.end;
        if tag.closing {
            page.close(&tag.name);
            continue;
        }
        // Anywhere but in a drawing or a formula a slash before the `>` is ignored.
        let name = tag.name.as_str();
        let self_closing = tag.self_closing
            && (FOREIGN.contains(&name) || page.counts.get("math").is_some_and(|&n| n > 0));
        if name == "title" {
            at = closing_of(html, name, at, false).1;
        } else if DROPPED.contains(&name) {
            if !self_closing {
                at = closing_of(html, name, at, NESTS.contains(&name)).1;
            }
        } else {
            let hides = page.enter(&tag);
            if name != "textarea" {
                page.start(&tag, self_closing, hides);
                continue;
            }
            // Its words are text, not elements.
            let (close, end) = closing_of(html, name, at, false);
            let inner = &html[at..close];
            let inner = inner
                .strip_prefix("\r\n")
                .or_else(|| inner.strip_prefix(['\r', '\n']))
                .unwrap_or(inner);
            at = end;
            if !hides {
                page.pre_depth += 1;
                page.show(inner);
                page.pre_depth -= 1;
            }
        }
    }
    page.pop_to(0);
    page.writer.out.trim_end().to_string()
}
