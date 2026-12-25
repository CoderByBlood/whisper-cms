//! Where something can be added to a feed (specs/031-feeds research R12).

use application::feeds::{ElementPlace, EntryPlaces, FeedPlaces, TextPlace};
use domain::feed::FeedFormat;
use roxmltree::{Document, Node};

use super::{ATOM, CONTENT, Name, children, name};

/// The names in a feed of a format.
struct Names {
    /// Its entries, their identities, and its title.
    entry: Name<'static>,
    identity: Name<'static>,
    title: Name<'static>,
    /// The texts of an entry, the whole one first, with whether each says that it is HTML.
    texts: [Name<'static>; 2],
    says_html: bool,
}

const fn names(format: FeedFormat) -> Names {
    match format {
        FeedFormat::Rss => Names {
            entry: ("", "item"),
            identity: ("", "guid"),
            title: ("", "title"),
            texts: [(CONTENT, "encoded"), ("", "description")],
            says_html: false,
        },
        FeedFormat::Atom => Names {
            entry: (ATOM, "entry"),
            identity: (ATOM, "id"),
            title: (ATOM, "title"),
            texts: [(ATOM, "content"), (ATOM, "summary")],
            says_html: true,
        },
    }
}

/// The places of `feed`, or none when it is not one.
pub(super) fn places(feed: &str, format: FeedFormat) -> FeedPlaces {
    Document::parse(feed).map_or_else(|_| FeedPlaces::default(), |read| of(&read, format))
}

/// The places of the feed that was read as `document`, or none when it is not one.
pub(super) fn of(document: &Document<'_>, format: FeedFormat) -> FeedPlaces {
    let feed = document.input_text();
    let names = names(format);
    let root = document.root_element();
    let about = match format {
        FeedFormat::Rss => children(root, ("", "channel")).next(),
        FeedFormat::Atom => Some(root),
    };
    let Some(about) = about else {
        return FeedPlaces::default();
    };
    let first = children(about, names.entry).next();
    let first = first.map(|entry| entry.range().start);
    let entries = children(about, names.entry).map(|entry| EntryPlaces {
        identity: text_of(entry, names.identity),
        elements: elements(feed, entry, None),
        text: names
            .texts
            .into_iter()
            .find_map(|wanted| text(feed, children(entry, wanted).next()?, names.says_html)),
    });
    FeedPlaces {
        feed: elements(feed, about, first),
        title: text_of(about, names.title),
        entries: entries.collect(),
    }
}

/// The text of the child `wanted` of `node`, without spaces around it.
fn text_of(node: Node<'_, '_>, wanted: Name<'static>) -> String {
    let texts = children(node, wanted).map(|child| {
        let parts = child.children().filter(Node::is_text);
        let text: String = parts.filter_map(|part| part.text()).collect();
        text.trim().to_owned()
    });
    texts.collect()
}

/// The place of the elements of `node` in `feed`: `before`, or its end.
fn elements(feed: &str, node: Node<'_, '_>, before: Option<usize>) -> ElementPlace {
    let namespaces = node.namespaces().map(|one| {
        let prefix = one.name().unwrap_or_default();
        (prefix.to_owned(), one.uri().to_owned())
    });
    let there = node.children().filter(Node::is_element).map(|child| {
        let (space, local) = name(child);
        let rel = child.attribute("rel").map(str::to_owned);
        (space.to_owned(), local.to_owned(), rel)
    });
    ElementPlace {
        at: before.or_else(|| end(feed, node)).unwrap_or_default(),
        namespaces: namespaces.collect(),
        there: there.collect(),
    }
}

/// Where the end tag of `node` is, unless its only tag is both.
fn end(feed: &str, node: Node<'_, '_>) -> Option<usize> {
    let range = node.range();
    let written = feed.get(range.clone()).unwrap_or_default();
    // An attribute cannot have `<`, and nothing comes after the end tag.
    written.rfind("</").map(|at| range.start + at)
}

/// The place of the HTML that `node` has as text, if it does.
fn text(feed: &str, node: Node<'_, '_>, says_html: bool) -> Option<TextPlace> {
    if says_html && node.attribute("type") != Some("html") {
        return None;
    }
    let end = end(feed, node)?;
    let start = node.range().start;
    let mut quote = None;
    let written = feed.get(start..end).unwrap_or_default();
    // The first `>` that is not in an attribute.
    let open = written.find(|c: char| {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
        quote.is_none() && c == '>'
    });
    Some(TextPlace {
        start: start + open.map_or(0, |open| open + 1),
        end,
    })
}
