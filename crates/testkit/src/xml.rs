//! A small strict reader of XML 1.0 with namespaces, written apart from the one that WhisperCMS uses,
//! so that tests have a second opinion on every feed.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The namespace that the prefix `xml` always has.
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// A name: its namespace, or nothing, and the part after the prefix.
pub type Name = (String, String);

/// What an element has inside, besides comments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Child {
    /// The element at this position of [`Xml::elements`].
    Element(usize),
    /// Text, with its references replaced.
    Text(String),
}

/// An element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// Its name.
    pub name: Name,
    /// The position of the element around it.
    pub parent: Option<usize>,
    /// Its attributes, without those that declare namespaces.
    pub attributes: Vec<(Name, String)>,
    /// What is inside.
    pub children: Vec<Child>,
    /// The line on which it begins, from 1.
    pub line: u32,
    /// The character in that line, from 1.
    pub column: u32,
    /// The byte at which it begins, in the text without a mark at its start and with its line breaks as XML
    /// reads them.
    pub start: usize,
    /// The bytes between its tags, if it has two.
    pub inside: Option<Range<usize>>,
    /// The namespaces that are declared for what is inside: that without a prefix under nothing.
    pub spaces: BTreeMap<String, String>,
}

impl Element {
    /// The value of the attribute `name` without a namespace.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        let found = self
            .attributes
            .iter()
            .find(|((space, local), _)| space.is_empty() && local == name);
        found.map(|(_, value)| value.as_str())
    }

    /// Whether it is called `name` in `space`.
    #[must_use]
    pub fn is(&self, space: &str, name: &str) -> bool {
        self.name.0 == space && self.name.1 == name
    }
}

/// A document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Xml {
    /// Its elements, in the order in which they begin. The first one is the root.
    pub elements: Vec<Element>,
    /// The encoding that it says it has.
    pub encoding: Option<String>,
    /// Where it has a processing instruction or a document type, if it does.
    pub instruction: Option<(u32, u32)>,
}

impl Xml {
    /// The element at `position`, which this document gave.
    ///
    /// # Panics
    ///
    /// If it has none there.
    #[must_use]
    #[expect(clippy::indexing_slicing, reason = "the document gave the position")]
    pub fn element(&self, position: usize) -> &Element {
        &self.elements[position]
    }

    #[expect(clippy::indexing_slicing, reason = "the document gave the position")]
    fn element_mut(&mut self, position: usize) -> &mut Element {
        &mut self.elements[position]
    }

    /// The elements directly inside the one at `parent` that are called `name` in `space`.
    pub fn inside<'a>(
        &'a self,
        parent: usize,
        space: &'a str,
        name: &'a str,
    ) -> impl Iterator<Item = (usize, &'a Element)> {
        let children = self.elements.get(parent).map(|one| one.children.as_slice());
        children
            .unwrap_or_default()
            .iter()
            .filter_map(|child| match child {
                Child::Element(at) => self.elements.get(*at).map(|element| (*at, element)),
                Child::Text(_) => None,
            })
            .filter(move |(_, element)| element.is(space, name))
    }

    /// The text of `element`, without spaces around it, or `None` when it has elements.
    #[must_use]
    pub fn text(&self, element: &Element) -> Option<String> {
        let parts: Option<Vec<&str>> = element
            .children
            .iter()
            .map(|child| match child {
                Child::Text(text) => Some(text.as_str()),
                Child::Element(_) => None,
            })
            .collect();
        parts.map(|parts| parts.concat().trim().to_owned())
    }
}

/// Reads a document.
///
/// ```
/// use testkit::xml::read;
///
/// let document = read("<a b='1'><c>x &amp; y</c></a>")?;
/// let (_, inside) = document.inside(0, "", "c").next().unwrap();
/// assert_eq!(document.text(inside).as_deref(), Some("x & y"));
/// assert_eq!(read("<a>&nbsp;</a>"), Err((1, 4)));
/// # Ok::<(), (u32, u32)>(())
/// ```
///
/// # Errors
///
/// The line and column at which the document is not well formed.
pub fn read(text: &str) -> Result<Xml, (u32, u32)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut reader = Reader {
        text: &text,
        at: 0,
        line: 1,
        column: 1,
        xml: Xml::default(),
        open: Vec::new(),
        spaces: Vec::new(),
    };
    reader
        .document()
        .map(|()| std::mem::take(&mut reader.xml))
        .ok_or((reader.line, reader.column))
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    column: u32,
    xml: Xml,
    /// The elements that are open: where each is, its name as written, and how many namespaces were
    /// declared before it.
    open: Vec<(usize, &'a str, usize)>,
    /// The namespaces that are declared, the nearest last.
    spaces: Vec<(&'a str, String)>,
}

/// Whether XML may have `one`.
fn allowed(one: char) -> bool {
    matches!(one, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}

/// Whether a name may begin with `one`.
fn begins(one: char) -> bool {
    one == '_' || one.is_alphabetic()
}

/// The prefix and the rest of the name `written`.
fn split(written: &str) -> (&str, &str) {
    written.split_once(':').unwrap_or(("", written))
}

/// Whether `written` is a name.
fn is_name(written: &str) -> bool {
    let (prefix, local) = split(written);
    let good = |part: &str| {
        part.starts_with(begins)
            && part
                .chars()
                .all(|c| begins(c) || c.is_numeric() || "-.\u{b7}".contains(c))
    };
    good(local) && (good(prefix) || !written.contains(':'))
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or_default()
    }

    /// Goes over the next `length` bytes, which must all be characters that XML may have.
    fn take(&mut self, length: usize) -> Option<&'a str> {
        let (taken, _) = self.rest().split_at(length);
        for one in taken.chars() {
            if !allowed(one) {
                return None;
            }
            if one == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.at += length;
        Some(taken)
    }

    /// Goes over `wanted`, if it is next.
    fn eat(&mut self, wanted: &str) -> bool {
        self.rest().starts_with(wanted) && self.take(wanted.len()).is_some()
    }

    /// Goes over everything before `end`, and `end`.
    fn until(&mut self, end: &str) -> Option<&'a str> {
        let length = self.rest().find(end)?;
        let taken = self.take(length)?;
        self.take(end.len()).map(|_| taken)
    }

    /// Goes over spaces, and says whether there were any.
    fn space(&mut self) -> bool {
        let rest = self.rest();
        let length = rest.len() - rest.trim_start_matches([' ', '\t', '\n']).len();
        self.take(length).is_some_and(|taken| !taken.is_empty())
    }

    /// Goes over a name.
    fn name(&mut self) -> Option<&'a str> {
        let rest = self.rest();
        let end = |c: char| " \t\n=/>?<\"'&".contains(c);
        self.take(rest.find(end).unwrap_or(rest.len()))
            .filter(|name| is_name(name))
    }

    /// Goes over `name = "value"`, and gives the value as written.
    fn pair(&mut self) -> Option<(&'a str, &'a str)> {
        let name = self.name()?;
        self.space();
        if !self.eat("=") {
            return None;
        }
        self.space();
        let quote = if self.eat("\"") { "\"" } else { "'" };
        if quote == "'" && !self.eat("'") {
            return None;
        }
        self.until(quote).map(|value| (name, value))
    }

    fn document(&mut self) -> Option<()> {
        if ["<?xml ", "<?xml\t", "<?xml\n"]
            .iter()
            .any(|start| self.rest().starts_with(start))
        {
            self.declaration()?;
        }
        while !self.rest().is_empty() {
            self.piece()?;
        }
        (self.open.is_empty() && !self.xml.elements.is_empty()).then_some(())
    }

    /// `<?xml version="1.0" encoding="…" standalone="…"?>`
    fn declaration(&mut self) -> Option<()> {
        self.eat("<?xml");
        let mut names = Vec::new();
        loop {
            let spaced = self.space();
            if self.eat("?>") {
                break;
            }
            let (name, value) = self.pair().filter(|_| spaced)?;
            let known = match name {
                "version" => value == "1.0",
                "standalone" => value == "yes" || value == "no",
                _ => true,
            };
            known.then_some(())?;
            if name == "encoding" {
                self.xml.encoding = Some(value.to_owned());
            }
            names.push(name);
        }
        let known = [
            vec!["version"],
            vec!["version", "encoding"],
            vec!["version", "standalone"],
            vec!["version", "encoding", "standalone"],
        ];
        known.contains(&names).then_some(())
    }

    /// One tag, comment, or run of text.
    fn piece(&mut self) -> Option<()> {
        let here = (self.line, self.column);
        let start = self.at;
        if self.eat("<!--") {
            let inside = self.until("--")?;
            return (self.eat(">") && !inside.ends_with('-')).then_some(());
        }
        if self.eat("<![CDATA[") {
            let inside = self.until("]]>")?;
            return self.push_text(inside.to_owned());
        }
        if self.rest().starts_with("<!DOCTYPE") && self.xml.elements.is_empty() {
            self.xml.instruction = Some(here);
            // The rest is not read: a feed must not have it.
            self.at = self.text.len();
            self.xml.elements.push(Element {
                name: Name::default(),
                parent: None,
                attributes: Vec::new(),
                children: Vec::new(),
                line: here.0,
                column: here.1,
                start: self.at,
                inside: None,
                spaces: BTreeMap::new(),
            });
            return Some(());
        }
        if self.eat("<?") {
            let name = self
                .name()
                .filter(|name| !name.eq_ignore_ascii_case("xml"))?;
            self.until("?>")
                .filter(|rest| rest.is_empty() || !name.is_empty())?;
            self.xml.instruction = self.xml.instruction.or(Some(here));
            return Some(());
        }
        if self.eat("</") {
            let name = self.name()?;
            self.space();
            let (at, opened, spaces) = self.open.pop()?;
            let inside = self.xml.element_mut(at).inside.iter_mut();
            inside.for_each(|inside| inside.end = start);
            self.spaces.truncate(spaces);
            return (opened == name && self.eat(">")).then_some(());
        }
        if self.eat("<") {
            return self.start(here, start);
        }
        let rest = self.rest();
        let length = rest.find('<').unwrap_or(rest.len());
        let written = rest.get(..length).filter(|text| !text.contains("]]>"))?;
        let text = self.replaced(written)?;
        self.take(length)?;
        self.push_text(text)
    }

    /// Adds `text` to the element that is open. Outside the root there are only spaces.
    fn push_text(&mut self, text: String) -> Option<()> {
        let Some((at, _, _)) = self.open.last() else {
            return text
                .trim_matches([' ', '\t', '\n'])
                .is_empty()
                .then_some(());
        };
        let around = self.xml.element_mut(*at);
        around.children.push(Child::Text(text));
        Some(())
    }

    /// `written` with its references replaced. Goes to a reference that is wrong.
    fn replaced(&mut self, written: &str) -> Option<String> {
        let mut read = String::new();
        let mut rest = written;
        while let Some((before, after)) = rest.split_once('&') {
            read.push_str(before);
            let one = after.split_once(';').and_then(|(name, after)| {
                rest = after;
                match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => {
                        let number = name.strip_prefix('#')?;
                        let (digits, base) = number
                            .strip_prefix('x')
                            .map_or((number, 10), |digits| (digits, 16));
                        let digits = Some(digits).filter(|digits| !digits.starts_with('+'))?;
                        let code = u32::from_str_radix(digits, base).ok()?;
                        char::from_u32(code).filter(|one| allowed(*one))
                    }
                }
            });
            let Some(one) = one else {
                self.take(written.len() - after.len() - 1);
                return None;
            };
            read.push(one);
        }
        read.push_str(rest);
        Some(read)
    }

    /// The namespace that `prefix` stands for.
    fn space_of(&self, prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some(XML.to_owned());
        }
        let declared = self.spaces.iter().rev().find(|(name, _)| *name == prefix);
        declared
            .map(|(_, space)| space.clone())
            .or_else(|| prefix.is_empty().then(String::new))
    }

    /// A start tag, after its `<`.
    fn start(&mut self, (line, column): (u32, u32), start: usize) -> Option<()> {
        let written = self.name()?;
        let spaces = self.spaces.len();
        let mut attributes = Vec::new();
        let mut names = BTreeSet::new();
        let closed = loop {
            let apart = self.space();
            if self.eat("/>") {
                break true;
            }
            if self.eat(">") {
                break false;
            }
            let (name, value) = self.pair().filter(|_| apart)?;
            let plain = value.replace(['\t', '\n'], " ");
            let value = Some(plain).filter(|value| !value.contains('<'))?;
            let value = self.replaced(&value)?;
            names.insert(name).then_some(())?;
            match split(name) {
                ("", "xmlns") => self.spaces.push(("", value)),
                ("xmlns", prefix) => {
                    let good = !value.is_empty() && prefix != "xmlns" && prefix != "xml";
                    good.then(|| self.spaces.push((prefix, value)))?;
                }
                (prefix, local) => attributes.push((prefix, local, value)),
            }
        };
        let (prefix, local) = split(written);
        let name = (self.space_of(prefix)?, local.to_owned());
        let mut known = BTreeSet::new();
        let mut found = Vec::new();
        for (prefix, local, value) in attributes {
            // The namespace that is declared without a prefix is only for elements.
            let space = if prefix.is_empty() {
                String::new()
            } else {
                self.space_of(prefix)?
            };
            let name = (space, local.to_owned());
            known.insert(name.clone()).then_some(())?;
            found.push((name, value));
        }
        let parent = self.open.last().map(|(at, _, _)| *at);
        let at = self.xml.elements.len();
        match parent {
            Some(parent) => {
                let around = self.xml.element_mut(parent);
                around.children.push(Child::Element(at));
            }
            None if at > 0 => return None,
            None => {}
        }
        self.xml.elements.push(Element {
            name,
            parent,
            attributes: found,
            children: Vec::new(),
            line,
            column,
            start,
            inside: (!closed).then_some(self.at..self.at),
            spaces: self
                .spaces
                .iter()
                .map(|(prefix, space)| ((*prefix).to_owned(), space.clone()))
                .collect(),
        });
        if closed {
            self.spaces.truncate(spaces);
        } else {
            self.open.push((at, written, spaces));
        }
        Some(())
    }
}
