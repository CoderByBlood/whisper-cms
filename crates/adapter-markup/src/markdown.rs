//! The first step: Markdown converted to HTML, and what a body written in it holds
//! (specs/016-content-rendering research R1, R4, R5).

use std::collections::{BTreeMap, BTreeSet};

use application::configuration::Position;
use application::markup::{Excess, FoundLink, MarkupReport, Refused, RefusedHtml};
use comrak::nodes::{Node, NodeValue, Sourcepos};
use comrak::{Arena, Options, format_html, parse_document};
use domain::html::{AddressUse, AttributeName, ElementName, PermittedHtml};

use crate::finish::{candidates, permits_input};
use crate::limits::{self, MAX_ATTRIBUTES};
use crate::tags::{self, Pair, Token, name_of, raw_kind};

/// `CommonMark` with GitHub's extensions and footnotes. HTML is kept, for the sanitizer to judge.
fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    options.render.r#unsafe = true;
    options
}

/// The HTML written in `value`, if it is HTML.
fn html_of(value: &NodeValue) -> Option<&str> {
    match value {
        NodeValue::HtmlInline(html) => Some(html),
        NodeValue::HtmlBlock(block) => Some(&block.literal),
        _ => None,
    }
}

/// `body` as HTML. Each piece of HTML in it is read by itself and written out as whole tags, so
/// that one left open cannot swallow the Markdown after it.
pub(crate) fn convert(body: &str) -> Result<String, Excess> {
    let arena = Arena::new();
    to_html(parse_document(&arena, body, &options()))
}

/// The document `root` as HTML.
fn to_html(root: Node<'_>) -> Result<String, Excess> {
    let nodes: Vec<Node<'_>> = root.descendants().collect();
    let crowded = nodes.iter().any(|node| {
        html_of(&node.data().value)
            .is_some_and(|html| tags::scan(html).most_attributes > MAX_ATTRIBUTES)
    });
    if crowded {
        return Err(Excess::Attributes);
    }
    for node in nodes {
        drop_raw_content(node);
        match &mut node.data_mut().value {
            NodeValue::HtmlInline(html) => *html = tags::write(&tags::read(html)),
            NodeValue::HtmlBlock(block) => block.literal = tags::write(&tags::read(&block.literal)),
            _ => {}
        }
    }
    let mut html = String::new();
    // Writing to a `String` cannot fail.
    format_html(root, &options(), &mut html).unwrap_or_default();
    Ok(html)
}

/// Takes out the children of `parent` between the tags of an element whose content is not read as
/// HTML, such as `<script>`, with its end tag: Markdown reads that content as its own. A tag
/// without its end tag takes nothing with it.
fn drop_raw_content(parent: Node<'_>) {
    let named = |node: Node<'_>, close: bool| -> Option<String> {
        let data = node.data();
        let NodeValue::HtmlInline(html) = &data.value else {
            return None;
        };
        let name = name_of(html.strip_prefix(if close { "</" } else { "<" })?);
        raw_kind(&name).map(|_| name)
    };
    let last: BTreeMap<String, usize> = parent
        .children()
        .enumerate()
        .filter_map(|(index, node)| named(node, true).map(|name| (name, index)))
        .collect();
    if last.is_empty() {
        return;
    }
    let children: Vec<Node<'_>> = parent.children().collect();
    let mut open: Option<String> = None;
    for (index, node) in children.into_iter().enumerate() {
        if open.is_some() {
            if named(node, true) == open {
                open = None;
            }
            node.detach();
        } else {
            open = named(node, false).filter(|name| last.get(name).is_some_and(|end| *end > index));
        }
    }
}

/// Something found in a body, before its place is known as a line and character.
enum Found {
    Link(String, AddressUse),
    Refused(Refused),
}

/// What `body` holds that a site's check looks at.
pub(crate) fn inspect(body: &str, permitted: &PermittedHtml) -> MarkupReport {
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options());
    let mut look = Look {
        source: Source::of(body),
        permitted,
        identifiers: BTreeSet::new(),
        found: Vec::new(),
    };
    for node in root.descendants() {
        let data = node.data();
        match &data.value {
            NodeValue::Link(link) => look.link(data.sourcepos, &link.url, AddressUse::Link),
            NodeValue::Image(image) => look.link(data.sourcepos, &image.url, AddressUse::Load),
            value => {
                if let Some(html) = html_of(value) {
                    let block = matches!(value, NodeValue::HtmlBlock(_));
                    look.html(data.sourcepos, html, block);
                }
            }
        }
    }
    let found = look.found;
    let excess = to_html(root)
        .and_then(|html| limits::check(&html, &tags::read(&html), permitted))
        .err();
    report(body, found, excess)
}

/// The report of what was `found`, each at its byte offset in `body`.
fn report(body: &str, mut found: Vec<(usize, Found)>, excess: Option<Excess>) -> MarkupReport {
    found.sort_by_key(|(offset, _)| *offset);
    let mut report = MarkupReport {
        excess,
        ..MarkupReport::default()
    };
    let mut position = Position::new(1, 1);
    let mut read = 0;
    for (offset, found) in found {
        for c in body.get(read..offset).unwrap_or_default().chars() {
            position = if c == '\n' {
                Position::new(position.line + 1, 1)
            } else {
                Position::new(position.line, position.column + 1)
            };
        }
        read = read.max(offset);
        match found {
            Found::Link(written, used) => report.links.push(FoundLink {
                written,
                used,
                position,
            }),
            Found::Refused(what) => report.refused.push(RefusedHtml { what, position }),
        }
    }
    report
}

/// The lines of a body, as Markdown counts them, each with its byte offset.
struct Source<'a>(Vec<(usize, &'a str)>);

impl<'a> Source<'a> {
    fn of(body: &'a str) -> Self {
        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(rest) = body.get(start..).filter(|rest| !rest.is_empty()) {
            let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
            let (line, after) = rest.split_at(end);
            lines.push((start, line));
            let ending = if after.starts_with("\r\n") { 2 } else { 1 };
            start += end + ending;
        }
        Self(lines)
    }

    /// The line `number`, counted from 1, with its offset.
    fn line(&self, number: usize) -> (usize, &'a str) {
        self.0
            .get(number.saturating_sub(1))
            .copied()
            .unwrap_or_default()
    }

    /// Where each line of `html` starts, in `html` and in the body: `html` starts on the line
    /// `first` and has the beginnings of its lines, such as `> `, taken off.
    fn starts(&self, first: usize, html: &str) -> Vec<(usize, usize)> {
        let mut start = 0;
        (first..)
            .zip(html.split_inclusive('\n'))
            .map(|(number, written)| {
                let (offset, line) = self.line(number);
                let kept = written.trim_end_matches(['\n', '\r']);
                let taken = line.strip_suffix(kept).map_or(0, str::len);
                let found = (start, offset + taken);
                start += written.len();
                found
            })
            .collect()
    }
}

/// Looks through a body for what its check needs.
struct Look<'a> {
    source: Source<'a>,
    permitted: &'a PermittedHtml,
    identifiers: BTreeSet<String>,
    found: Vec<(usize, Found)>,
}

impl Look<'_> {
    /// The offset of the start of `place`.
    fn start(&self, place: Sourcepos) -> usize {
        self.source.line(place.start.line).0 + place.start.column.saturating_sub(1)
    }

    /// A link or image of Markdown's own.
    fn link(&mut self, place: Sourcepos, written: &str, used: AddressUse) {
        let offset = self.start(place);
        self.found
            .push((offset, Found::Link(written.to_owned(), used)));
    }

    /// A piece of HTML: a `block` of whole lines, or one tag among text.
    fn html(&mut self, place: Sourcepos, html: &str, block: bool) {
        let scan = tags::scan(html);
        if scan.most_attributes > MAX_ATTRIBUTES {
            return;
        }
        let starts = if block {
            self.source.starts(place.start.line, html)
        } else {
            vec![(0, self.start(place))]
        };
        let offset = |at: usize| {
            let line = starts.partition_point(|(start, _)| *start <= at);
            let (start, offset) = starts
                .get(line.saturating_sub(1))
                .copied()
                .unwrap_or_default();
            offset + (at - start)
        };
        let opens = tags::read(html)
            .into_iter()
            .filter_map(|token| match token {
                Token::Open(name, attributes) => Some((name, attributes)),
                _ => None,
            });
        for (at, (name, attributes)) in scan.opens.iter().zip(opens) {
            self.element(offset(*at), &name, attributes);
        }
        // In a paragraph, only the tag itself is dropped, not the text after it.
        let unclosed = scan.unclosed.filter(|_| block).filter(|at| {
            // An element that is not permitted is reported already.
            html.get(at + 1..).is_some_and(|rest| {
                let name = rest.get(..6).unwrap_or_default().to_ascii_lowercase();
                self.permitted.permits(if name == "iframe" {
                    "iframe"
                } else {
                    "textarea"
                })
            })
        });
        for at in scan.unfinished.into_iter().chain(unclosed) {
            self.refuse(offset(at), Refused::Unfinished);
        }
    }

    fn refuse(&mut self, offset: usize, what: Refused) {
        self.found.push((offset, Found::Refused(what)));
    }

    /// The start tag of the element `name`.
    fn element(&mut self, offset: usize, name: &str, attributes: Vec<Pair>) {
        if !self.permitted.permits(name) {
            self.refuse(offset, Refused::Element(ElementName::known(name)));
            return;
        }
        if name == "input" && !permits_input(self.permitted, &attributes) {
            self.refuse(offset, Refused::Attribute(Some("type")));
            return;
        }
        for (attribute, value) in attributes {
            let repeated = attribute == "id" && !self.identifiers.insert(value.clone());
            if repeated || !self.permitted.permits_attribute(name, &attribute, &value) {
                self.refuse(offset, Refused::Attribute(AttributeName::known(&attribute)));
            } else if attribute == "style" {
                let refused = value
                    .split(';')
                    .filter(|declaration| !declaration.trim().is_empty())
                    .map(|declaration| declaration.split(':').next().unwrap_or_default())
                    .filter(|property| {
                        !PermittedHtml::permits_style(&property.trim().to_ascii_lowercase())
                    })
                    .count();
                for _ in 0..refused {
                    self.refuse(offset, Refused::StyleProperty);
                }
            } else if let Some(used) = PermittedHtml::address_use(&attribute) {
                let addresses: Vec<String> = if attribute == "srcset" {
                    candidates(&value)
                        .into_iter()
                        .map(|(address, _)| address.to_owned())
                        .collect()
                } else {
                    vec![value]
                };
                for written in addresses {
                    self.found.push((offset, Found::Link(written, used)));
                }
            }
        }
    }
}
