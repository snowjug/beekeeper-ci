//! Small edits to another program's JSON settings that keep every byte they need not change: the order of the keys, the
//! spacing and the rest stay as they were written. Taking out what was added gives back the text as it was.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug)]
pub enum Node {
    Object(Span, Vec<Member>),
    Array(Span, Vec<Node>),
    Leaf(Span),
}

#[derive(Debug)]
pub struct Member {
    pub key: String,
    /// Where its key begins.
    pub start: usize,
    pub value: Node,
}

impl Node {
    pub fn span(&self) -> Span {
        match self {
            Node::Object(span, _) | Node::Array(span, _) | Node::Leaf(span) => *span,
        }
    }

    pub fn members(&self) -> &[Member] {
        match self {
            Node::Object(_, members) => members,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Node] {
        match self {
            Node::Array(_, items) => items,
            _ => &[],
        }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        self.members()
            .iter()
            .find(|m| m.key == key)
            .map(|m| &m.value)
    }
}

/// The document and where each of its parts stands; None for what is not JSON, or has a key twice in an object.
pub fn parse(text: &str) -> Option<(Value, Node)> {
    let value = serde_json::from_str(text).ok()?;
    let node = Scanner { text, at: 0 }.node()?;
    Some((value, node))
}

/// Reads the places of a text that serde_json has accepted.
struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.skip();
        let found = self.peek() == Some(byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn node(&mut self) -> Option<Node> {
        self.skip();
        let start = self.at;
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let mut members: Vec<Member> = Vec::new();
                if !self.eat(b'}') {
                    loop {
                        self.skip();
                        let at = self.at;
                        let key = self.string()?;
                        if members.iter().any(|m| m.key == key) || !self.eat(b':') {
                            return None;
                        }
                        let value = self.node()?;
                        members.push(Member {
                            key,
                            start: at,
                            value,
                        });
                        if !self.eat(b',') {
                            break;
                        }
                    }
                    if !self.eat(b'}') {
                        return None;
                    }
                }
                Some(Node::Object(
                    Span {
                        start,
                        end: self.at,
                    },
                    members,
                ))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                if !self.eat(b']') {
                    loop {
                        items.push(self.node()?);
                        if !self.eat(b',') {
                            break;
                        }
                    }
                    if !self.eat(b']') {
                        return None;
                    }
                }
                Some(Node::Array(
                    Span {
                        start,
                        end: self.at,
                    },
                    items,
                ))
            }
            b'"' => {
                self.string()?;
                Some(Node::Leaf(Span {
                    start,
                    end: self.at,
                }))
            }
            _ => {
                while !matches!(
                    self.peek(),
                    None | Some(b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                ) {
                    self.at += 1;
                }
                (self.at > start).then_some(Node::Leaf(Span {
                    start,
                    end: self.at,
                }))
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let start = self.at;
        if self.peek()? != b'"' {
            return None;
        }
        self.at += 1;
        loop {
            match self.peek()? {
                b'"' => {
                    self.at += 1;
                    return serde_json::from_str(&self.text[start..self.at]).ok();
                }
                b'\\' => self.at += 2,
                _ => self.at += 1,
            }
        }
    }
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// One step of the text's indentation.
fn step(text: &str) -> &str {
    text.lines()
        .map(|l| &l[..l.len() - l.trim_start_matches([' ', '\t']).len()])
        .find(|lead| !lead.is_empty())
        .unwrap_or("  ")
}

/// The white space before `at` on its line, when nothing else stands before it there.
fn indent_at(text: &str, at: usize) -> Option<&str> {
    let line = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..at];
    line.chars().all(|c| c == ' ' || c == '\t').then_some(line)
}

/// The indentation of the line that `at` stands on.
fn indent_of_line(text: &str, at: usize) -> &str {
    let line = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// `value` written to stand on a line indented by `indent`, laid out like the text.
fn written(value: &Value, indent: &str, text: &str) -> String {
    let unit = step(text);
    serde_json::to_string_pretty(value)
        .unwrap_or_default()
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let rest = line.trim_start_matches(' ');
            if i == 0 {
                rest.to_string()
            } else {
                format!(
                    "{indent}{}{rest}",
                    unit.repeat((line.len() - rest.len()) / 2)
                )
            }
        })
        .collect::<Vec<_>>()
        .join(newline(text))
}

fn splice(text: &str, from: usize, to: usize, insert: &str) -> String {
    format!("{}{insert}{}", &text[..from], &text[to..])
}

/// Adds an entry as the last of a container; `entry` writes it for a line of its own, or else on one line.
fn add(
    text: &str,
    container: Span,
    last: Option<(usize, usize)>,
    entry: &dyn Fn(Option<&str>) -> String,
) -> String {
    let nl = newline(text);
    match last {
        Some((start, end)) => match indent_at(text, start) {
            Some(indent) => splice(
                text,
                end,
                end,
                &format!(",{nl}{indent}{}", entry(Some(indent))),
            ),
            None => splice(text, end, end, &format!(",{}", entry(None))),
        },
        None if !text.trim_end().contains('\n') => {
            splice(text, container.start + 1, container.end - 1, &entry(None))
        }
        None => {
            let outer = indent_of_line(text, container.start);
            let inner = format!("{outer}{}", step(text));
            let added = format!("{nl}{inner}{}{nl}{outer}", entry(Some(&inner)));
            splice(text, container.start + 1, container.end - 1, &added)
        }
    }
}

/// `value` added as the last member of `object`.
pub fn add_member(text: &str, object: &Node, key: &str, value: &Value) -> String {
    let key = Value::from(key).to_string();
    let last = object
        .members()
        .last()
        .map(|m| (m.start, m.value.span().end));
    add(text, object.span(), last, &|indent| match indent {
        Some(indent) => format!("{key}: {}", written(value, indent, text)),
        None => format!("{key}:{value}"),
    })
}

/// `value` added as the last item of `array`.
pub fn add_item(text: &str, array: &Node, value: &Value) -> String {
    let last = array.items().last().map(|i| (i.span().start, i.span().end));
    add(text, array.span(), last, &|indent| match indent {
        Some(indent) => written(value, indent, text),
        None => value.to_string(),
    })
}

/// Takes out the member or item `index` of `container`.
pub fn remove(text: &str, container: &Node, index: usize) -> String {
    let span = container.span();
    let children: Vec<(usize, usize)> = match container {
        Node::Object(_, members) => members
            .iter()
            .map(|m| (m.start, m.value.span().end))
            .collect(),
        Node::Array(_, items) => items
            .iter()
            .map(|i| (i.span().start, i.span().end))
            .collect(),
        Node::Leaf(_) => Vec::new(),
    };
    let (from, to) = match index {
        _ if index >= children.len() => return text.to_string(),
        _ if children.len() == 1 => (span.start + 1, span.end - 1),
        0 => (children[0].0, children[1].0),
        i => (children[i - 1].1, children[i].1),
    };
    splice(text, from, to, "")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_added_comes_out_without_a_trace() {
        for text in [
            "{\n    \"z\": 1,\n    \"list\": [\n        \"one\"\n    ],\n    \"a\": \"é\\u00e9{}[],\"\n}\n",
            "{\r\n\t\"list\": [\r\n\t\t\"one\"\r\n\t],\r\n\t\"n\": 1.50e3\r\n}",
            "{\"list\":[\"one\"],\"n\":true}",
            "{ \"list\": [1, 2] }\n",
        ] {
            let (_, root) = parse(text).unwrap();
            let grown = add_member(text, &root, "new", &json!({ "k": [1, { "x": "y\n" }] }));
            let (value, root) = parse(&grown).unwrap();
            assert_eq!(value["new"]["k"][1]["x"], "y\n", "{grown}");
            let list = root.get("list").unwrap();
            let longer = add_item(&grown, list, &json!({ "two": 2 }));
            let (value, root) = parse(&longer).unwrap();
            assert_eq!(
                value["list"].as_array().unwrap().last().unwrap()["two"],
                2,
                "{longer}"
            );
            let list = root.get("list").unwrap();
            let back = remove(&longer, list, list.items().len() - 1);
            let (_, root) = parse(&back).unwrap();
            let at = root.members().iter().position(|m| m.key == "new").unwrap();
            assert_eq!(remove(&back, &root, at), text);
        }
    }

    #[test]
    fn empty_containers_grow_and_shrink() {
        let text = "{}\n";
        let (_, root) = parse(text).unwrap();
        let grown = add_member(text, &root, "a", &json!([]));
        assert_eq!(grown, "{\"a\":[]}\n");
        let (_, root) = parse(&grown).unwrap();
        assert_eq!(remove(&grown, &root, 0), text);
        let text = "{\n  \"a\": {}\n}";
        let (_, root) = parse(text).unwrap();
        let grown = add_member(text, root.get("a").unwrap(), "b", &json!(1));
        assert_eq!(grown, "{\n  \"a\": {\n    \"b\": 1\n  }\n}");
        assert!(parse("{\"a\":1,\"a\":2}").is_none() && parse("{ // no\n}").is_none());
    }
}
