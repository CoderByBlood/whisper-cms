//! The in-memory fake of the `FeedMarkup` port.

use std::collections::BTreeSet;

use application::feeds::{
    CheckedFeed, ElementPlace, EntryPlaces, FeedFault, FeedMarkup, FeedPlaces, FeedRule, FeedRules,
    TextPlace,
};
use application::proposals::InsertionMarkup;
use domain::feed::{FeedFormat, FeedLimits, Identity, is_whole};

use super::FakeInsertionMarkup;
use crate::xml::{Child, Element, Xml, read};

const ATOM: &str = "http://www.w3.org/2005/Atom";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

/// Reads feeds with the reader of [`crate::xml`], and the simple HTML of tests as
/// [`FakeInsertionMarkup`] does.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeFeedMarkup;

impl FeedMarkup for FakeFeedMarkup {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        entries(&text, rules).map(|entries| {
            let places = self.feed_places(&text, rules.format);
            CheckedFeed::new(text, entries, places)
        })
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        read(feed)
            .ok()
            .and_then(|xml| places(&xml, format))
            .unwrap_or_default()
    }
}

/// The places of the feed `xml`, if it is one.
fn places(xml: &Xml, format: FeedFormat) -> Option<FeedPlaces> {
    let atom = format == FeedFormat::Atom;
    let (space, entry, identity) = if atom {
        (ATOM, "entry", "id")
    } else {
        ("", "item", "guid")
    };
    let about = if atom {
        0
    } else {
        xml.inside(0, "", "channel").next()?.0
    };
    let first = xml.inside(about, space, entry).next();
    let word = |at, name| {
        let found = xml.inside(at, space, name).next();
        found.and_then(|(_, element)| xml.text(element))
    };
    let entries = xml.inside(about, space, entry).map(|(at, _)| {
        let texts = if atom {
            [(ATOM, "content"), (ATOM, "summary")]
        } else {
            [(CONTENT, "encoded"), ("", "description")]
        };
        EntryPlaces {
            identity: word(at, identity).unwrap_or_default(),
            elements: elements(xml, at, None),
            text: texts.into_iter().find_map(|(space, name)| {
                let (_, element) = xml.inside(at, space, name).next()?;
                let html = !atom || element.attribute("type") == Some("html");
                let inside = element.inside.clone().filter(|_| html)?;
                Some(TextPlace {
                    start: inside.start,
                    end: inside.end,
                })
            }),
        }
    });
    Some(FeedPlaces {
        feed: elements(xml, about, first.map(|(_, element)| element.start)),
        title: word(about, "title").unwrap_or_default(),
        entries: entries.collect(),
    })
}

/// The place of the elements in the one at `position`: `before`, or its end.
fn elements(xml: &Xml, position: usize, before: Option<usize>) -> ElementPlace {
    let around = xml.element(position);
    let children = xml.elements.iter();
    let children = children.filter(|child| child.parent == Some(position));
    let end = around.inside.as_ref().map(|inside| inside.end);
    ElementPlace {
        at: before.or(end).unwrap_or_default(),
        namespaces: around.spaces.clone(),
        there: children
            .map(|child| {
                let rel = child.attribute("rel").map(str::to_owned);
                (child.name.0.clone(), child.name.1.clone(), rel)
            })
            .collect(),
    }
}

/// That something at a line and column breaks `rule`.
const fn at((line, column): (u32, u32), rule: FeedRule) -> FeedFault {
    FeedFault { rule, line, column }
}

/// That `element` breaks `rule`.
const fn broken(element: &Element, rule: FeedRule) -> FeedFault {
    at((element.line, element.column), rule)
}

fn entries(text: &str, rules: &FeedRules<'_>) -> Result<Vec<Identity>, FeedFault> {
    if text.len() > FeedLimits::FEED {
        return Err(at((1, 1), FeedRule::Size));
    }
    let xml = read(text).map_err(|place| at(place, FeedRule::Xml))?;
    let other = xml
        .encoding
        .as_deref()
        .is_some_and(|name| !name.eq_ignore_ascii_case("utf-8"));
    if let Some(place) = xml.instruction.or(other.then_some((1, 1))) {
        return Err(at(place, FeedRule::Declaration));
    }
    let wrong = xml
        .elements
        .iter()
        .find_map(|element| everywhere(&xml, element, rules).map(|rule| broken(element, rule)));
    if let Some(fault) = wrong {
        return Err(fault);
    }
    let root = (0, xml.element(0));
    let (space, feed, entry, name, needed): (_, _, _, _, &[&'static str]) = match rules.format {
        FeedFormat::Rss if root.1.is("", "rss") && root.1.attribute("version") == Some("2.0") => {
            let feed = only(&xml, root, "", "channel")?;
            ("", feed, "item", "guid", &["title", "link", "description"])
        }
        FeedFormat::Atom if root.1.is(ATOM, "feed") => {
            (ATOM, root, "entry", "id", &["title", "id", "updated"])
        }
        _ => return Err(broken(root.1, FeedRule::Root)),
    };
    for needed in needed {
        only(&xml, feed, space, needed)?;
    }
    if space == ATOM {
        let own = xml.inside(feed.0, ATOM, "id").next();
        let id = own.map_or(root.1, |(_, id)| id);
        if xml.text(id).as_deref() != Some(rules.given.feed().as_str()) {
            return Err(broken(id, FeedRule::Identity));
        }
    }
    let mut seen = BTreeSet::new();
    xml.inside(feed.0, space, entry)
        .map(|(position, element)| {
            let count = |name: &'static str| xml.inside(position, space, name).count();
            if space == ATOM {
                only(&xml, (position, element), ATOM, "title")?;
                only(&xml, (position, element), ATOM, "updated")?;
                if count("author") + xml.inside(feed.0, ATOM, "author").count() == 0 {
                    return Err(broken(element, FeedRule::Author));
                }
            } else if let Some(twice) = ["title", "description"]
                .into_iter()
                .find(|name| count(name) > 1)
            {
                return Err(broken(element, FeedRule::One(twice)));
            } else if count("title") + count("description") == 0 {
                return Err(broken(element, FeedRule::Titled));
            }
            let (_, id) = only(&xml, (position, element), space, name)?;
            let linked = space.is_empty() && id.attribute("isPermaLink") != Some("false");
            xml.text(id)
                .and_then(|text| rules.given.entry(&text))
                .filter(|identity| !linked && seen.insert((*identity).clone()))
                .cloned()
                .ok_or_else(|| broken(id, FeedRule::Identity))
        })
        .collect()
}

/// An element with its position.
type Placed<'a> = (usize, &'a Element);

/// The only element `name` inside `parent`.
fn only<'a>(
    xml: &'a Xml,
    parent: Placed<'_>,
    space: &'a str,
    name: &'static str,
) -> Result<Placed<'a>, FeedFault> {
    let mut found = xml.inside(parent.0, space, name);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(broken(parent.1, FeedRule::One(name))),
    }
}

/// The rule that `text` breaks: that of texts if there is none, and `rule` if it is not `good`.
fn judged(text: Option<String>, good: impl Fn(&str) -> bool, rule: FeedRule) -> Option<FeedRule> {
    match text {
        None => Some(FeedRule::Text),
        Some(text) => (!good(&text)).then_some(rule),
    }
}

/// The rule that `element` breaks wherever it is, if it breaks one.
fn everywhere(xml: &Xml, element: &Element, rules: &FeedRules<'_>) -> Option<FeedRule> {
    let (space, name) = (element.name.0.as_str(), element.name.1.as_str());
    let foreign = ["1999/xhtml", "2000/svg", "1998/Math/MathML"]
        .iter()
        .any(|end| space.strip_prefix("http://www.w3.org/") == Some(end));
    if foreign || name.eq_ignore_ascii_case("script") {
        return Some(FeedRule::Foreign);
    }
    let addresses = ["href", "src", "url", "uri", "img"];
    let mut addresses = addresses.iter().filter_map(|name| element.attribute(name));
    if !addresses.all(is_whole) {
        return Some(FeedRule::Address);
    }
    let parent = element.parent.and_then(|parent| xml.elements.get(parent));
    let inside = |space, name| parent.is_some_and(|parent| parent.is(space, name));
    let text = xml.text(element);
    let html = |text: &str| {
        let own = |clean: &str| clean.contains("=\"/") || clean.contains("=\"#");
        rules.given.gave_text(text)
            || FakeInsertionMarkup
                .snippet(text, rules.permitted)
                .is_some_and(|clean| !own(&clean))
    };
    match (space, name) {
        ("", "item") => (!inside("", "channel")).then_some(FeedRule::Place),
        (ATOM, "entry") => (!inside(ATOM, "feed")).then_some(FeedRule::Place),
        ("", "link" | "url" | "comments" | "docs") | (ATOM, "icon" | "logo" | "uri") => {
            judged(text, is_whole, FeedRule::Address)
        }
        ("", "pubDate" | "lastBuildDate") => judged(
            text,
            |text| FeedFormat::Rss.reads_date(text),
            FeedRule::Date,
        ),
        (ATOM, "published" | "updated") => judged(
            text,
            |text| FeedFormat::Atom.reads_date(text),
            FeedRule::Date,
        ),
        ("", "description") | (CONTENT, "encoded") => judged(text, html, FeedRule::Text),
        (ATOM, "title" | "subtitle" | "summary" | "content" | "rights") => {
            match element.attribute("type").unwrap_or("text") {
                "text" => judged(text, |_| true, FeedRule::Text),
                "html" => judged(text, html, FeedRule::Text),
                _ if name == "content" && element.attribute("src").is_some() => None,
                _ => Some(FeedRule::Text),
            }
        }
        (ATOM, "author") => {
            let names = { element.children.iter() }.filter(
                |child| matches!(child, Child::Element(at) if xml.element(*at).is(ATOM, "name")),
            );
            (names.count() != 1).then_some(FeedRule::One("name"))
        }
        _ => None,
    }
}
