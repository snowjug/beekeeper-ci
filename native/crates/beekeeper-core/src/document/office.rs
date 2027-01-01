//! The words of a Word, PowerPoint or OpenDocument file (`extract.ts`), from its XML: read forwards, in time that grows
//! with the part, however its tags are broken.

use std::collections::HashMap;
use std::rc::Rc;

use url::Url;

use super::zip::{self, Entry};
use super::{DocumentKind, decode_entities, number};
use crate::text::is_js_space;

/// The most that one part of a package may be once inflated: more is a bomb, or a document larger than is summarized.
pub const MAX_PART_BYTES: usize = 8 * 1024 * 1024;
/// The most slides of one presentation that are read.
pub const MAX_SLIDES: usize = 500;
/// The deepest that the elements of a presentation's list of slides are followed.
const MAX_DEPTH: usize = 64;
/// The most namespaces in scope, and the longest of their addresses: a presentation has a few short ones, and each
/// element that adds one copies those in scope.
const MAX_SPACES: usize = 64;
const MAX_SPACE_BYTES: usize = 512;

/// The words of a package, and whether some of them were left out; None when it cannot be read.
pub(super) fn text(kind: DocumentKind, bytes: &[u8]) -> Option<(String, bool)> {
    let entries = zip::entries(bytes)?;
    match kind {
        DocumentKind::Word => {
            let xml = part(bytes, &entries, "word/document.xml")?;
            Some((runs_text(&xml, 'w'), false))
        }
        DocumentKind::Slides => slides_text(bytes, &entries),
        DocumentKind::OpenDocument => {
            let xml = part(bytes, &entries, "content.xml")?;
            // What was deleted while changes were tracked, and the comments, are not text.
            let body = without(&without(&xml, "text:tracked-changes"), "office:annotation");
            Some((open_document_text(&body), false))
        }
        DocumentKind::Text | DocumentKind::Html => None,
    }
}

/// The part with this name, as text without its comments and instructions.
fn part(bytes: &[u8], entries: &[Entry], name: &str) -> Option<String> {
    let entry = entries.iter().find(|entry| entry.name == name)?;
    let content = zip::read(bytes, entry, MAX_PART_BYTES)?;
    Some(without_asides(&String::from_utf8_lossy(&content)))
}

/// The pieces of XML that may hold "<" or ">", and where: comments, CDATA, instructions, tags (whose values may), and a
/// "<" that begins none of them.
fn markup(xml: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + xml[at..].find('<')?;
        let rest = &xml[start..];
        let length = if let Some(comment) = rest.strip_prefix("<!--") {
            comment.find("-->").map_or(rest.len(), |end| end + 7)
        } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
            data.find("]]>").map_or(rest.len(), |end| end + 12)
        } else if let Some(instruction) = rest.strip_prefix("<?") {
            instruction.find("?>").map_or(rest.len(), |end| end + 4)
        } else {
            tag_length(rest).unwrap_or(1)
        };
        at = start + length;
        Some((start, &rest[..length]))
    })
}

/// The length of the tag at the start of `rest` (a "<"), where one is written as XML writes it.
fn tag_length(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut at = 1;
    while at < bytes.len() {
        match bytes[at] {
            b'>' => return Some(at + 1),
            b'<' => return None,
            quote @ (b'"' | b'\'') => at += 2 + rest[at + 1..].find(char::from(quote))?,
            _ => at += 1,
        }
    }
    None
}

/// The XML without its comments and processing instructions, which are not part of what the document says.
fn without_asides(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut from = 0;
    for (at, piece) in markup(xml) {
        if piece.starts_with("<!--") || piece.starts_with("<?") {
            out.push_str(&xml[from..at]);
            from = at + piece.len();
        }
    }
    out.push_str(&xml[from..]);
    out
}

/// The XML without the whole of each element of exactly this name (they do not hold one another), an empty one as its
/// tag alone. Only a tag ends an element; what follows a "<" that is not written as XML writes it is not taken.
fn without(xml: &str, name: &str) -> String {
    let opens = |piece: &str| {
        piece
            .strip_prefix('<')
            .and_then(|rest| rest.strip_prefix(name))
            .is_some_and(|rest| rest.starts_with(|c: char| c == '/' || c == '>' || is_js_space(c)))
    };
    let closes = |piece: &str| {
        piece
            .strip_prefix("</")
            .and_then(|rest| rest.strip_prefix(name))
            .and_then(|rest| rest.strip_suffix('>'))
            .is_some_and(|rest| rest.chars().all(is_js_space))
    };
    let mut out = String::with_capacity(xml.len());
    let mut from = 0;
    let mut inside = false;
    for (at, piece) in markup(xml) {
        if piece == "<" {
            if !inside {
                out.push_str(&xml[from..at]);
            }
            return out;
        }
        if !inside && opens(piece) {
            out.push_str(&xml[from..at]);
            if piece.ends_with("/>") {
                from = at + piece.len();
            } else {
                inside = true;
            }
        } else if inside && closes(piece) {
            inside = false;
            from = at + piece.len();
        }
    }
    if !inside {
        out.push_str(&xml[from..]);
    }
    out
}

/// The characters that the entities of XML, and the common ones of HTML, stand for.
fn unescape(text: &str) -> String {
    decode_entities(text, |name| {
        if let Some(digits) = name.strip_prefix('#') {
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => number(hex, 16, 6),
                None => number(digits, 10, 7),
            }?;
            return char::from_u32(code).filter(|&c| c != '\0');
        }
        Some(match name.to_ascii_lowercase().as_str() {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            _ => return None,
        })
    })
}

/// The words of the run whose tag goes on with `after` ("<w:t" is gone), and how far it goes to the end of `close`.
fn run_text<'a>(after: &'a str, close: &str) -> Option<(&'a str, usize)> {
    if !(after.starts_with('>') || after.starts_with(is_js_space)) {
        return None;
    }
    let open = after
        .find(['<', '>'])
        .filter(|&at| after.as_bytes()[at] == b'>')?;
    let content = &after[open + 1..];
    let stop = content.find('<')?;
    content[stop..]
        .starts_with(close)
        .then(|| (&content[..stop], open + 1 + stop + close.len()))
}

/// The length of the empty element that begins `rest` with this name ("<w:tab/>").
fn empty_tag(rest: &str, name: &str) -> Option<usize> {
    let after = rest.strip_prefix(name)?;
    if after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let end = after.find(['<', '>'])?;
    (after.as_bytes()[end] == b'>' && after[..end].ends_with('/')).then_some(name.len() + end + 1)
}

/// The text of the runs of a part of a Word ("w") or PowerPoint ("a") file, in their order, with the breaks and tabs
/// between them.
fn runs_text(xml: &str, prefix: char) -> String {
    let (run, close) = (format!("<{prefix}:t"), format!("</{prefix}:t>"));
    let (tab, line) = (format!("<{prefix}:tab"), format!("<{prefix}:br"));
    let paragraph = format!("</{prefix}:p>");
    let mut text = String::new();
    let mut from = 0;
    while let Some(found) = xml[from..].find('<') {
        let at = from + found;
        let rest = &xml[at..];
        from = at + 1;
        if rest.starts_with(&paragraph) {
            text.push('\n');
            from = at + paragraph.len();
        } else if let Some((words, length)) = rest
            .strip_prefix(&run)
            .and_then(|after| run_text(after, &close))
        {
            text.push_str(&unescape(words));
            from = at + run.len() + length;
        } else if let Some(length) = empty_tag(rest, &tab) {
            text.push('\t');
            from = at + length;
        } else if let Some(length) = empty_tag(rest, &line) {
            text.push('\n');
            from = at + length;
        }
    }
    text
}

/// The words of an OpenDocument's content, its paragraphs and line breaks as lines.
fn open_document_text(body: &str) -> String {
    let breaks = |tag: &str| {
        tag == "</text:p>"
            || tag == "</text:h>"
            || tag
                .strip_prefix("<text:line-break")
                .and_then(|rest| rest.strip_suffix("/>"))
                .is_some_and(|rest| rest.chars().all(is_js_space))
    };
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest[1..].find(['<', '>']).map(|end| end + 1) else {
            break;
        };
        if rest.as_bytes()[end] == b'<' {
            out.push('<');
            rest = &rest[1..];
            continue;
        }
        if breaks(&rest[..=end]) {
            out.push('\n');
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    unescape(&out)
}

fn slide_number(name: &str) -> Option<u32> {
    let digits = name
        .strip_prefix("ppt/slides/slide")?
        .strip_suffix(".xml")?;
    number(digits, 10, 6)
}

/// The slides, numbered by their place in the presentation, or by the number of their part when it does not say their
/// order.
fn slides_text(bytes: &[u8], entries: &[Entry]) -> Option<(String, bool)> {
    let slides: Vec<(String, u32)> = match slide_order(bytes, entries) {
        Some(order) => order.into_iter().zip(1..).collect(),
        None => {
            let mut numbered: Vec<(String, u32)> = entries
                .iter()
                .filter_map(|entry| Some((entry.name.clone(), slide_number(&entry.name)?)))
                .collect();
            numbered.sort_by_key(|&(_, number)| number);
            numbered
        }
    };
    let mut texts = Vec::new();
    let mut taken = 0;
    let mut cut = slides.len() > MAX_SLIDES;
    for (name, number) in slides.iter().take(MAX_SLIDES) {
        let xml = part(bytes, entries, name)?;
        // What all the slides take is bounded as one part is.
        taken += xml.len();
        if taken > MAX_PART_BYTES {
            cut = true;
            break;
        }
        texts.push(format!("Slide {number}:\n{}", runs_text(&xml, 'a')));
    }
    Some((texts.join("\n"), cut))
}

/// The parts of the slides in the order of the presentation, as its list of slides and their relationships say, or None
/// when it lists none. A listed slide that they do not lead to is a part that is not there, so that the presentation is
/// not read at all rather than in part.
fn slide_order(bytes: &[u8], entries: &[Entry]) -> Option<Vec<String>> {
    let presentation = part(bytes, entries, "ppt/presentation.xml")?;
    let relations = part(bytes, entries, "ppt/_rels/presentation.xml.rels").unwrap_or_default();
    let mut targets = HashMap::new();
    for relation in tags(&relations) {
        if relation.close || relation.name.rsplit(':').next() != Some("Relationship") {
            continue;
        }
        if let (Some(id), Some(target)) = (
            value_of(&relation, |name| name == "Id"),
            value_of(&relation, |name| name == "Target"),
        ) {
            targets.insert(id, part_named(&target));
        }
    }
    let Some(listed) = listed_slides(&presentation) else {
        return Some(vec![String::new()]);
    };
    let relation_id = |name: &str| {
        name.strip_suffix(":id")
            .is_some_and(|prefix| !prefix.is_empty() && !prefix.contains(':'))
    };
    let parts: Vec<String> = listed
        .iter()
        .map(|slide| {
            value_of(slide, relation_id)
                .and_then(|id| targets.get(&id).cloned())
                .unwrap_or_default()
        })
        .collect();
    (!parts.is_empty()).then_some(parts)
}

/// The part that a relationship of the presentation means by its target: a URI, relative to ppt/presentation.xml or
/// from the root of the package. Empty, which is no part, when it names none there.
fn part_named(target: &str) -> String {
    let named = Url::parse("pack://package/ppt/presentation.xml")
        .and_then(|base| base.join(target))
        .ok();
    named
        .filter(|url| url.scheme() == "pack" && url.host_str() == Some("package"))
        .and_then(|url| percent_decoded(url.path().strip_prefix('/')?))
        .unwrap_or_default()
}

fn percent_decoded(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let high = char::from(bytes.next()?).to_digit(16)?;
        let low = char::from(bytes.next()?).to_digit(16)?;
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(out).ok()
}

/// A start or end tag, or an empty element.
struct Tag<'a> {
    close: bool,
    name: &'a str,
    attributes: Vec<(&'a str, &'a str)>,
    empty: bool,
    length: usize,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-')
}

/// The tag at the start of `rest`, when one is there.
fn tag(rest: &str) -> Option<Tag<'_>> {
    let blank = |at: usize| rest.len() - rest[at..].trim_start_matches(is_js_space).len();
    let name_end = |at: usize| {
        rest[at..]
            .find(|c: char| !is_name(c))
            .map_or(rest.len(), |end| at + end)
    };
    let close = rest.starts_with("</");
    let from = if close { 2 } else { 1 };
    let mut at = name_end(from);
    if at == from {
        return None;
    }
    let name = &rest[from..at];
    let mut attributes = Vec::new();
    loop {
        let start = blank(at);
        let end = name_end(start);
        let equals = blank(end);
        if start == at || end == start || !rest[equals..].starts_with('=') {
            break;
        }
        let value = blank(equals + 1);
        let Some(quote) = rest[value..]
            .chars()
            .next()
            .filter(|&c| c == '"' || c == '\'')
        else {
            break;
        };
        let Some(length) = rest[value + 1..].find(quote) else {
            break;
        };
        attributes.push((&rest[start..end], &rest[value + 1..value + 1 + length]));
        at = value + 2 + length;
    }
    at = blank(at);
    let empty = rest[at..].starts_with('/');
    at += usize::from(empty);
    rest[at..].starts_with('>').then(|| Tag {
        close,
        name,
        attributes,
        empty,
        length: at + 1,
    })
}

/// The start and end tags of an XML text, and its empty elements.
fn tags(xml: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let at = from + xml[from..].find('<')?;
            match tag(&xml[at..]) {
                Some(found) => {
                    from = at + found.length;
                    return Some(found);
                }
                None => from = at + 1,
            }
        }
    })
}

fn value_of(tag: &Tag, wanted: impl Fn(&str) -> bool) -> Option<String> {
    tag.attributes
        .iter()
        .find(|(name, _)| wanted(name))
        .map(|(_, value)| unescape(value))
}

/// An open element's namespaces, and whether it is the list of slides.
type Open<'p> = (Rc<HashMap<&'p str, Rc<str>>>, bool);

/// The tags of the slides of the presentation's list of slides: the list that is a child of its root, and its children,
/// in the namespace of the root (its sections, further in, name the slides again, by number alone). A prefix means what
/// the element, or one around it, declares for it. None when the elements are nested too deep, or declare more or longer
/// namespaces than a presentation does, to be followed.
fn listed_slides(presentation: &str) -> Option<Vec<Tag<'_>>> {
    let mut listed = Vec::new();
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut root_space: Option<Rc<str>> = None;
    for found in tags(presentation) {
        if found.close {
            open.pop();
            continue;
        }
        let mut spaces = open
            .last()
            .map(|(spaces, _)| Rc::clone(spaces))
            .unwrap_or_default();
        for &(name, value) in &found.attributes {
            let prefix = match name.strip_prefix("xmlns") {
                Some("") => "",
                Some(rest) => match rest.strip_prefix(':') {
                    Some(prefix) => prefix,
                    None => continue,
                },
                None => continue,
            };
            let address = unescape(value);
            let scope = Rc::make_mut(&mut spaces);
            scope.insert(prefix, address.as_str().into());
            if address.len() > MAX_SPACE_BYTES || scope.len() > MAX_SPACES {
                return None;
            }
        }
        let (prefix, local) = found.name.split_once(':').unwrap_or(("", found.name));
        // A prefix that is bound to nothing stands for itself.
        let space: Rc<str> = spaces
            .get(prefix)
            .cloned()
            .unwrap_or_else(|| format!("unbound {prefix}").into());
        let own = root_space.get_or_insert_with(|| Rc::clone(&space));
        let in_list = open.last().is_some_and(|(_, list)| *list);
        let is_list = open.len() == 1 && local == "sldIdLst" && space == *own;
        let slide = in_list && local == "sldId" && space == *own;
        if !found.empty {
            if open.len() >= MAX_DEPTH {
                return None;
            }
            open.push((spaces, is_list));
        }
        if slide {
            listed.push(found);
        }
    }
    Some(listed)
}
