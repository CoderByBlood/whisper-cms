//! The rules for a finished feed (specs/031-feeds contracts/host-interface.md, *What is checked*).

use std::borrow::Cow;
use std::collections::BTreeSet;

use application::feeds::{FeedFault, FeedPlaces, FeedRule, FeedRules};
use application::proposals::InsertionMarkup;
use domain::feed::{FeedFormat, FeedLimits, Identity, is_whole};
use domain::html::whole;
use roxmltree::{Document, Error, Node};

use super::short::short;
use super::{ATOM, CONTENT, children, name, places};
use crate::Insertions;

/// The namespaces whose elements a browser would show or run.
const FOREIGN: [&str; 3] = [
    "http://www.w3.org/1999/xhtml",
    "http://www.w3.org/2000/svg",
    "http://www.w3.org/1998/Math/MathML",
];
/// The attributes without a namespace that hold an address, on every element.
const ADDRESSES: [&str; 5] = ["href", "src", "url", "uri", "img"];

/// Checks `text`, and gives the identities of its entries and its places.
pub(super) fn check(
    text: &str,
    rules: &FeedRules<'_>,
) -> Result<(Vec<Identity>, FeedPlaces), FeedFault> {
    start(text)?;
    let with_places = |text: &str| read(text, rules, |document| places::of(document, rules.format));
    let short = short(text, rules.given);
    let good = short.and_then(|short| {
        let (entries, places) = with_places(&short.text).ok()?;
        Some((entries, short.whole(places)))
    });
    // The whole says where it breaks a rule, and may keep to one that what is left of it does not.
    good.map_or_else(|| with_places(text), Ok)
}

/// Checks `rest`, of which little was given.
pub(super) fn check_rest(rest: &str, rules: &FeedRules<'_>) -> Result<(), FeedFault> {
    start(rest)?;
    read(rest, rules, |_| ()).map(|_| ())
}

/// The rules for the size and the start of `text`.
fn start(text: &str) -> Result<(), FeedFault> {
    let start = |rule| FeedFault {
        rule,
        line: 1,
        column: 1,
    };
    if text.len() > FeedLimits::FEED {
        return Err(start(FeedRule::Size));
    }
    declaration(text).map_or(Ok(()), |rule| Err(start(rule)))
}

/// Reads `text`, whose size and declaration are good, and checks the rest. Gives the identities of its entries, and
/// what `then` finds in it.
fn read<T>(
    text: &str,
    rules: &FeedRules<'_>,
    then: impl FnOnce(&Document<'_>) -> T,
) -> Result<(Vec<Identity>, T), FeedFault> {
    let document = Document::parse(text).map_err(|error| FeedFault {
        rule: if matches!(error, Error::DtdDetected) {
            FeedRule::Declaration
        } else {
            FeedRule::Xml
        },
        line: error.pos().row,
        column: error.pos().col,
    })?;
    let reader = Reader {
        document: &document,
        rules,
    };
    document
        .descendants()
        .try_for_each(|node| reader.anywhere(node))?;
    let entries = match rules.format {
        FeedFormat::Rss => reader.rss(document.root_element()),
        FeedFormat::Atom => reader.atom(document.root_element()),
    };
    entries.map(|entries| (entries, then(&document)))
}

/// The attributes that the declaration of XML may have, in their order.
const DECLARED: [&[&str]; 4] = [
    &["version"],
    &["version", "encoding"],
    &["version", "standalone"],
    &["version", "encoding", "standalone"],
];

/// The rule that the declaration of `text` breaks, if it has one that does. The parser is not strict about it,
/// and does not say what it has.
fn declaration(text: &str) -> Option<FeedRule> {
    let text = text.trim_start_matches('\u{feff}');
    let declaration = text.strip_prefix("<?xml")?;
    let (declaration, _) = declaration.split_once("?>")?;
    if !declaration.starts_with(SPACES) {
        // Another instruction, which the parser finds.
        return None;
    }
    let Some(pairs) = pairs(declaration) else {
        return Some(FeedRule::Xml);
    };
    let names: Vec<&str> = pairs.iter().map(|(name, _)| *name).collect();
    let good = pairs.iter().all(|(name, value)| match *name {
        "version" => *value == "1.0",
        "standalone" => ["yes", "no"].contains(value),
        _ => true,
    });
    if !good || !DECLARED.contains(&names.as_slice()) {
        return Some(FeedRule::Xml);
    }
    let mut encodings = pairs.iter().filter(|(name, _)| *name == "encoding");
    let other = encodings.any(|(_, value)| !value.eq_ignore_ascii_case("utf-8"));
    other.then_some(FeedRule::Declaration)
}

/// Whether each name in the first tag of `element` has at most one prefix, with something on both sides of its
/// colon, which the parser is not strict about either.
fn is_well_named(element: &str) -> bool {
    let mut rest = element.trim_start_matches('<');
    while let Some(at) = rest.find(['"', '\'', '>']) {
        let (names, after) = rest.split_at(at);
        let mut names = names.split(|c| SPACES.contains(&c) || c == '=' || c == '/');
        let good = |name: &str| match name.split_once(':') {
            Some((prefix, local)) => {
                let starts = |c: char| c != ':' && c != '-' && c != '.' && !c.is_ascii_digit();
                !prefix.is_empty() && local.starts_with(starts) && !local.contains(':')
            }
            None => true,
        };
        if !names.all(good) {
            return false;
        }
        let mut after = after.chars();
        let quote = after.next().filter(|c| *c != '>');
        let value = quote.and_then(|quote| after.as_str().split_once(quote));
        match value {
            Some((_, after)) => rest = after,
            None => break,
        }
    }
    true
}

/// What separates names in XML.
const SPACES: [char; 4] = [' ', '\t', '\r', '\n'];

/// The names and values in `declaration`, each after a space, if they are well-formed.
fn pairs(declaration: &str) -> Option<Vec<(&str, &str)>> {
    let mut found = Vec::new();
    let mut rest = declaration;
    loop {
        let next = rest.trim_start_matches(SPACES);
        if next.is_empty() {
            return Some(found);
        }
        let (name, value) = next.split_once('=').filter(|_| next.len() < rest.len())?;
        let mut value = value.trim_start_matches(SPACES).chars();
        let quote = value.next().filter(|c| ['"', '\''].contains(c))?;
        let (value, after) = value.as_str().split_once(quote)?;
        found.push((name.trim_end_matches(SPACES), value));
        rest = after;
    }
}

struct Reader<'a, 'i> {
    document: &'a Document<'i>,
    rules: &'a FeedRules<'a>,
}

impl<'a, 'i> Reader<'a, 'i> {
    /// That `node` breaks `rule`.
    fn fault(&self, rule: FeedRule, node: Node<'_, '_>) -> FeedFault {
        let at = self.document.text_pos_at(node.range().start);
        FeedFault {
            rule,
            line: at.row,
            column: at.col,
        }
    }

    /// Nothing when `held`, or that `node` breaks `rule`.
    fn holds(&self, held: bool, rule: FeedRule, node: Node<'_, '_>) -> Result<(), FeedFault> {
        held.then_some(()).ok_or_else(|| self.fault(rule, node))
    }

    /// The one child of `node` with the name `wanted`.
    fn one(
        &self,
        node: Node<'a, 'i>,
        wanted: (&'static str, &'static str),
    ) -> Result<Node<'a, 'i>, FeedFault> {
        let mut found = children(node, wanted);
        found
            .next()
            .filter(|_| found.next().is_none())
            .ok_or_else(|| self.fault(FeedRule::One(wanted.1), node))
    }

    /// The text of `node`, without spaces around it. Comments do not count, and elements are none.
    fn text(&self, node: Node<'a, 'i>) -> Result<Cow<'a, str>, FeedFault> {
        let elements = node.children().any(|child| child.is_element());
        self.holds(!elements, FeedRule::Text, node)?;
        let parts: Vec<&str> = node
            .children()
            .filter(Node::is_text)
            .filter_map(|child| child.text())
            .collect();
        // Most are in one part, and may be a whole post.
        Ok(match parts.as_slice() {
            [one] => Cow::Borrowed(one.trim()),
            parts => Cow::Owned(parts.concat().trim().to_owned()),
        })
    }

    /// What holds for `node` wherever it is.
    fn anywhere(&self, node: Node<'a, 'i>) -> Result<(), FeedFault> {
        self.holds(!node.is_pi(), FeedRule::Declaration, node)?;
        if !node.is_element() {
            return Ok(());
        }
        let tag = self.document.input_text().get(node.range());
        self.holds(tag.is_some_and(is_well_named), FeedRule::Xml, node)?;
        let (namespace, local) = name(node);
        let foreign = local.eq_ignore_ascii_case("script") || FOREIGN.contains(&namespace);
        self.holds(!foreign, FeedRule::Foreign, node)?;
        let addresses = node
            .attributes()
            .filter(|one| one.namespace().is_none() && ADDRESSES.contains(&one.name()))
            .all(|one| is_whole(one.value()));
        self.holds(addresses, FeedRule::Address, node)?;
        match (namespace, local) {
            ("", "item") | (ATOM, "entry") => {
                let wanted = if local == "item" {
                    ("", "channel")
                } else {
                    (ATOM, "feed")
                };
                let inside = node.parent().is_some_and(|parent| name(parent) == wanted);
                self.holds(inside, FeedRule::Place, node)
            }
            ("", "link" | "url" | "comments" | "docs") | (ATOM, "icon" | "logo" | "uri") => {
                self.holds(is_whole(&self.text(node)?), FeedRule::Address, node)
            }
            ("", "pubDate" | "lastBuildDate") => self.date(FeedFormat::Rss, node),
            (ATOM, "published" | "updated") => self.date(FeedFormat::Atom, node),
            ("", "description") | (CONTENT, "encoded") => self.html(node),
            (ATOM, "title" | "subtitle" | "summary" | "content" | "rights") => {
                match node.attribute("type") {
                    None | Some("text") => self.text(node).map(|_| ()),
                    Some("html") => self.html(node),
                    Some(_) => {
                        let elsewhere = local == "content" && node.has_attribute("src");
                        self.holds(elsewhere, FeedRule::Text, node)
                    }
                }
            }
            (ATOM, "author") => self.one(node, (ATOM, "name")).map(|_| ()),
            _ => Ok(()),
        }
    }

    fn date(&self, format: FeedFormat, node: Node<'a, 'i>) -> Result<(), FeedFault> {
        self.holds(format.reads_date(&self.text(node)?), FeedRule::Date, node)
    }

    /// Checks the HTML that `node` has as text: it was given, or has only what content may have, and
    /// whole addresses.
    fn html(&self, node: Node<'a, 'i>) -> Result<(), FeedFault> {
        let text = self.text(node)?;
        // Cleaning takes time to prepare, and leaves a text without tags and references as it is.
        let good = !text.contains(['<', '&'])
            || self.rules.given.gave_text(&text)
            || Insertions
                .snippet(&text, self.rules.permitted)
                .is_some_and(|clean| whole(&clean, "-", "-") == clean);
        self.holds(good, FeedRule::Text, node)
    }

    /// The identity that `node` has, which must be one that was given and is not yet in `seen`.
    fn identity(
        &self,
        node: Node<'a, 'i>,
        seen: &mut BTreeSet<Cow<'a, str>>,
    ) -> Result<Identity, FeedFault> {
        let text = self.text(node)?;
        let given = self.rules.given.entry(&text);
        given
            .filter(|_| seen.insert(text.clone()))
            .cloned()
            .ok_or_else(|| self.fault(FeedRule::Identity, node))
    }

    fn rss(&self, root: Node<'a, 'i>) -> Result<Vec<Identity>, FeedFault> {
        let right = name(root) == ("", "rss") && root.attribute("version") == Some("2.0");
        self.holds(right, FeedRule::Root, root)?;
        let channel = self.one(root, ("", "channel"))?;
        for needed in ["title", "link", "description"] {
            self.one(channel, ("", needed))?;
        }
        let mut seen = BTreeSet::new();
        children(channel, ("", "item"))
            .map(|item| {
                let mut words = 0;
                for text in ["title", "description"] {
                    let count = children(item, ("", text)).count();
                    self.holds(count < 2, FeedRule::One(text), item)?;
                    words += count;
                }
                self.holds(words > 0, FeedRule::Titled, item)?;
                let guid = self.one(item, ("", "guid"))?;
                let no_link = guid.attribute("isPermaLink") == Some("false");
                self.holds(no_link, FeedRule::Identity, guid)?;
                self.identity(guid, &mut seen)
            })
            .collect()
    }

    fn atom(&self, root: Node<'a, 'i>) -> Result<Vec<Identity>, FeedFault> {
        self.holds(name(root) == (ATOM, "feed"), FeedRule::Root, root)?;
        for needed in ["title", "updated"] {
            self.one(root, (ATOM, needed))?;
        }
        let id = self.one(root, (ATOM, "id"))?;
        let own = self.rules.given.feed().as_str();
        let own = self.text(id).is_ok_and(|text| text == own);
        self.holds(own, FeedRule::Identity, id)?;
        let author = |node| children(node, (ATOM, "author")).next().is_some();
        let mut seen = BTreeSet::new();
        children(root, (ATOM, "entry"))
            .map(|entry| {
                for needed in ["title", "updated"] {
                    self.one(entry, (ATOM, needed))?;
                }
                self.holds(author(entry) || author(root), FeedRule::Author, entry)?;
                self.identity(self.one(entry, (ATOM, "id"))?, &mut seen)
            })
            .collect()
    }
}
