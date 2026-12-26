//! The first step: Markdown converted to HTML, and what a body written in it holds
//! (specs/016-content-rendering research R1, R4, R5).

use std::collections::{BTreeMap, BTreeSet};

use application::configuration::Position;
use application::markup::{
    Excess, FoundLink, FoundUse, MarkupReport, MarkupRules, Refused, RefusedHtml, Used,
};
use comrak::nodes::{Node, NodeValue, Sourcepos};
use comrak::{Arena, Options, format_html, parse_document};
use domain::html::{AddressUse, AttributeName, ElementName, PermittedHtml, candidates};

use crate::components::{self, Document, Tag};
use crate::finish::permits_input;
use crate::limits::{self, MAX_ATTRIBUTES};
use crate::sanitize::styles;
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
/// that one left open cannot swallow the Markdown after it. If it can have `components`, each of their tags is a mark.
pub(crate) fn convert(body: &str, components: bool) -> Result<Document, Excess> {
    let arena = Arena::new();
    let mut tags = components.then(|| Marking {
        body,
        source: None,
        tags: Vec::new(),
    });
    let html = to_html(parse_document(&arena, body, &options()), tags.as_mut())?;
    Ok(Document {
        tokens: tags::read(&html),
        tags: tags.map_or_default(|marking| marking.tags),
        html,
    })
}

/// What puts marks in the place of the tags of components.
struct Marking<'a> {
    body: &'a str,
    /// Its lines, once they are needed.
    source: Option<Source<'a>>,
    tags: Vec<Tag>,
}

impl Marking<'_> {
    /// `html`, a piece of the body in `node`, with a mark for each tag of a component; `None` if it has none.
    fn marked(
        &mut self,
        node: Node<'_>,
        html: &str,
        place: Sourcepos,
        block: bool,
    ) -> Option<String> {
        // The name of such a tag has a hyphen.
        let tokens = Some(html)
            .filter(|html| html.contains('-'))
            .map(tags::read)?;
        let is_used = |token: &Token| match token {
            Token::Open(name, _) | Token::Close(name) => {
                name == components::PLACE || components::used(name, &[]).is_some()
            }
            Token::Text(_) => false,
        };
        if !tokens.iter().any(is_used) {
            return None;
        }
        let body = self.body;
        let source = self.source.get_or_insert_with(|| Source::of(body));
        let starts = source.places(place, html, block);
        let is_image = |node: Node<'_>| matches!(node.data().value, NodeValue::Image(_));
        // The first ancestor is the piece itself, whose value is being changed.
        let in_words = node.ancestors().skip(1).any(is_image);
        let scan = tags::scan(html);
        let at = |at| in_body(&starts, at);
        let marked = components::mark_tags(tokens, (html, &scan), at, in_words, &mut self.tags);
        Some(tags::write(&marked))
    }
}

/// The document `root` as HTML, with marks for the tags of components if there is a `marking`.
fn to_html(root: Node<'_>, mut marking: Option<&mut Marking<'_>>) -> Result<String, Excess> {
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
        // Without a parent, it was dropped.
        let there = node.parent().is_some();
        let data = &mut *node.data_mut();
        let block = matches!(data.value, NodeValue::HtmlBlock(_));
        let html = match &mut data.value {
            NodeValue::HtmlInline(html) => html,
            NodeValue::HtmlBlock(block) => &mut block.literal,
            _ => continue,
        };
        let marking = marking.as_mut().filter(|_| there);
        let marked = marking.and_then(|marking| marking.marked(node, html, data.sourcepos, block));
        *html = marked.unwrap_or_else(|| tags::write(&tags::read(html)));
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
    /// What is used, whether its inside is not read as Markdown, and whether its tag ends by `/>`.
    Use(Used, bool, bool),
    /// The end tag of what is used.
    End(Used),
}

/// What `body` holds that a site's check looks at.
pub(crate) fn inspect(body: &str, rules: MarkupRules<'_>) -> MarkupReport {
    let permitted = rules.html;
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options());
    let mut look = Look {
        source: Source::of(body),
        permitted,
        components: rules.components.is_some(),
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
    let excess = if found
        .iter()
        .any(|(_, found)| matches!(found, Found::Use(..) | Found::End(_)))
    {
        convert(body, true).and_then(|document| components::excess(&document, permitted))
    } else {
        to_html(root, None).and_then(|html| limits::check(&html, &tags::read(&html), permitted))
    };
    let excess = excess.err();
    report(body, found, excess)
}

/// The report of what was `found`, each at its byte offset in `body`.
fn report(body: &str, mut found: Vec<(usize, Found)>, excess: Option<Excess>) -> MarkupReport {
    found.sort_by_key(|(offset, _)| *offset);
    let mut report = MarkupReport {
        excess,
        ..MarkupReport::default()
    };
    let mut places = Places::of(body);
    // How many of each have begun and not ended.
    let mut open: BTreeMap<String, usize> = BTreeMap::new();
    for (offset, found) in found {
        let position = places.at(offset);
        match found {
            Found::Link(written, used) => report.links.push(FoundLink {
                written,
                used,
                position,
            }),
            Found::Refused(what) => report.refused.push(RefusedHtml { what, position }),
            Found::Use(used, unformatted, single) => {
                if !single {
                    *open.entry(used.to_string()).or_default() += 1;
                }
                report.uses.push(FoundUse {
                    used,
                    position,
                    unformatted,
                });
            }
            Found::End(used) => match open.get_mut(&used.to_string()) {
                Some(open) if *open > 0 => *open -= 1,
                _ => report.uses.push(FoundUse {
                    used,
                    position,
                    unformatted: false,
                }),
            },
        }
    }
    report
}

/// The lines and characters of places in a body, asked for in their order.
pub(crate) struct Places<'a> {
    body: &'a str,
    read: usize,
    position: Position,
}

impl<'a> Places<'a> {
    pub(crate) const fn of(body: &'a str) -> Self {
        Self {
            body,
            read: 0,
            position: Position::new(1, 1),
        }
    }

    /// The place at the byte `offset`, which is not before the last one.
    pub(crate) fn at(&mut self, offset: usize) -> Position {
        for c in self.body.get(self.read..offset).unwrap_or_default().chars() {
            self.position = if c == '\n' {
                Position::new(self.position.line + 1, 1)
            } else {
                Position::new(self.position.line, self.position.column + 1)
            };
        }
        self.read = self.read.max(offset);
        self.position
    }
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

    /// The offset of the start of `place`.
    fn start(&self, place: Sourcepos) -> usize {
        self.line(place.start.line).0 + place.start.column.saturating_sub(1)
    }

    /// Where each line of the piece `html` starts, in it and in the body: a `block` of whole lines, or one tag among
    /// text.
    fn places(&self, place: Sourcepos, html: &str, block: bool) -> Vec<(usize, usize)> {
        if block {
            self.starts(place.start.line, html)
        } else {
            vec![(0, self.start(place))]
        }
    }
}

/// The place in the body of the byte `at` of a piece whose lines are at `starts`.
fn in_body(starts: &[(usize, usize)], at: usize) -> usize {
    let line = starts.partition_point(|(start, _)| *start <= at);
    let (start, offset) = { starts.get(line.saturating_sub(1)) }
        .copied()
        .unwrap_or_default();
    offset + (at - start)
}

/// Whether text stands in `tokens`, which follow the beginning of the component `name`, before its end.
fn begins_with_text(tokens: &[Token], name: &str) -> bool {
    { tokens.iter() }
        .take_while(|token| !matches!(token, Token::Close(end) if end == name))
        .any(|token| matches!(token, Token::Text(text) if !text.trim().is_empty()))
}

/// Looks through a body for what its check needs.
struct Look<'a> {
    source: Source<'a>,
    permitted: &'a PermittedHtml,
    /// Whether components are for this body.
    components: bool,
    identifiers: BTreeSet<String>,
    found: Vec<(usize, Found)>,
}

impl Look<'_> {
    /// A link or image of Markdown's own.
    fn link(&mut self, place: Sourcepos, written: &str, used: AddressUse) {
        let offset = self.source.start(place);
        self.found
            .push((offset, Found::Link(written.to_owned(), used)));
    }

    /// A piece of HTML: a `block` of whole lines, or one tag among text.
    fn html(&mut self, place: Sourcepos, html: &str, block: bool) {
        let scan = tags::scan(html);
        if scan.most_attributes > MAX_ATTRIBUTES {
            return;
        }
        let starts = self.source.places(place, html, block);
        let offset = |at: usize| in_body(&starts, at);
        let of = |is: bool| { scan.tags.iter() }.filter(move |(_, open)| *open == is);
        let (mut opens, mut ends) = (of(true), of(false));
        let mut tokens = tags::read(html).into_iter();
        while let Some(token) = tokens.next() {
            let (name, attributes) = match token {
                Token::Open(name, attributes) => (name, attributes),
                Token::Close(name) => {
                    let at = ends.next().map_or_default(|(at, _)| offset(*at));
                    let used = components::used(&name, &[]).filter(|_| self.components);
                    self.found.extend(used.map(|used| (at, Found::End(used))));
                    continue;
                }
                Token::Text(_) => continue,
            };
            let start = opens.next().map_or_default(|(at, _)| *at);
            let at = offset(start);
            match components::used(&name, &attributes).filter(|_| self.components) {
                Some(used) => {
                    let unformatted = block && begins_with_text(tokens.as_slice(), &name);
                    let (_, single) = tags::repeated(html, start);
                    self.found.push((at, Found::Use(used, unformatted, single)));
                }
                None => self.element(at, &name, attributes),
            }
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
                let refused = styles(&value)
                    .filter(|property| {
                        !PermittedHtml::permits_style(&property.to_ascii_lowercase())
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
