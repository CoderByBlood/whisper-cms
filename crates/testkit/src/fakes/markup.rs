//! The in-memory fake of the `ContentMarkup` port.

use std::collections::BTreeSet;

use application::configuration::Position;
use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::markup::{
    ContentMarkup, Excess, FoundLink, LinkAnswer, MarkupReport, Refused, RefusedHtml,
};
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::feed::FeedFormat;
use domain::html::{
    AddressUse, Anchor, AttributeName, ElementName, OutlineEntry, PermittedHtml, RenderedContent,
};

use super::{FakeFeedMarkup, FakeInsertionMarkup};

/// Reads a small part of Markdown, one thing on each line: `[text](address)`, `![text](address)`,
/// `# heading` (one to six `#`), an element as `<name attribute="value">text</name>`, and any other
/// text, which is a paragraph. `>` at the start of a line quotes it, and more than 100 of them are
/// over the limit on nesting.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeMarkup;

/// One line of a body: an element with its attributes and text.
struct Line {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
}

impl Line {
    fn new(name: &str, attributes: &[(&str, &str)], text: &str) -> Self {
        Self {
            name: name.to_owned(),
            attributes: attributes
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            text: text.to_owned(),
        }
    }

    /// The element written on `line`, without the `>` before it.
    fn read(line: &str) -> Self {
        element(line)
            .or_else(|| {
                let (text, address) = link(line.strip_prefix('!')?)?;
                Some(Self::new("img", &[("src", address), ("alt", text)], ""))
            })
            .or_else(|| {
                link(line).map(|(text, address)| Self::new("a", &[("href", address)], text))
            })
            .or_else(|| {
                let text = line.trim_start_matches('#');
                let level = line.len() - text.len();
                let text = text
                    .strip_prefix(' ')
                    .filter(|_| (1..=6).contains(&level))?;
                Some(Self::new(&format!("h{level}"), &[], text))
            })
            .unwrap_or_else(|| Self::new("p", &[], line))
    }

    /// The heading's level, if it is one.
    fn level(&self) -> Option<u8> {
        self.name.strip_prefix('h')?.parse().ok()
    }

    /// The element as HTML.
    fn html(&self) -> String {
        let attributes = self
            .attributes
            .iter()
            .fold(String::new(), |before, (name, value)| {
                format!("{before} {name}=\"{}\"", escaped(value))
            });
        let (name, text) = (&self.name, escaped(&self.text));
        if name == "img" {
            format!("<img{attributes}>\n")
        } else {
            format!("<{name}{attributes}>{text}</{name}>\n")
        }
    }
}

/// The text and address of `[text](address)`.
fn link(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix('[')?.strip_suffix(')')?.split_once("](")
}

/// The element `<name attribute="value">text</name>`, or one without text.
fn element(line: &str) -> Option<Line> {
    let (tag, rest) = line.strip_prefix('<')?.split_once('>')?;
    let (name, written) = tag.split_once(' ').unwrap_or((tag, ""));
    let attributes: Vec<(String, String)> = written
        .split("\" ")
        .filter_map(|attribute| attribute.split_once("=\""))
        .map(|(name, value)| (name.to_owned(), unescaped(value.trim_end_matches('"'))))
        .collect();
    let text = rest.strip_suffix(&format!("</{name}>")).unwrap_or(rest);
    Some(Line {
        name: name.to_owned(),
        attributes,
        text: unescaped(text),
    })
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn unescaped(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

/// The lines of `body`, each with its number, and whether one is quoted too deeply.
fn lines(body: &str) -> (Vec<(u32, Line)>, Option<Excess>) {
    let mut deepest = 0;
    let read = (1..)
        .zip(body.lines())
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            let text = line.trim_start_matches(['>', ' ']);
            let quotes = line
                .strip_suffix(text)
                .map_or(0, |start| start.matches('>').count());
            deepest = deepest.max(quotes);
            (number, Line::read(text))
        })
        .collect();
    (read, (deepest > 100).then_some(Excess::Nesting))
}

/// What makes pages also checks feeds, as [`FakeFeedMarkup`] does.
impl FeedMarkup for FakeMarkup {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        FakeFeedMarkup.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeFeedMarkup.feed_places(feed, format)
    }
}

/// What an owner writes into a widget, as [`FakeInsertionMarkup`] does it.
impl InsertionMarkup for FakeMarkup {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        FakeInsertionMarkup.snippet(html, permitted)
    }

    fn places(&self, page: &str) -> PagePlaces {
        FakeInsertionMarkup.places(page)
    }
}

impl ContentMarkup for FakeMarkup {
    fn inspect(&self, body: &str, permitted: &PermittedHtml) -> MarkupReport {
        let (read, excess) = lines(body);
        let mut report = MarkupReport {
            excess,
            ..MarkupReport::default()
        };
        for (number, line) in &read {
            let position = Position::new(*number, 1);
            let mut refuse = |what| report.refused.push(RefusedHtml { what, position });
            if !permitted.permits(&line.name) {
                refuse(Refused::Element(ElementName::known(&line.name)));
                continue;
            }
            for (name, value) in &line.attributes {
                if !permitted.permits_attribute(&line.name, name, value) {
                    refuse(Refused::Attribute(AttributeName::known(name)));
                } else if let Some(used) = PermittedHtml::address_use(name) {
                    report.links.push(FoundLink {
                        written: value.clone(),
                        used,
                        position,
                    });
                }
            }
        }
        report
    }

    fn render(
        &self,
        body: &str,
        permitted: &PermittedHtml,
        mut answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
    ) -> Result<RenderedContent, Excess> {
        let (read, excess) = lines(body);
        if let Some(excess) = excess {
            return Err(excess);
        }
        let mut content = RenderedContent::default();
        let mut taken = BTreeSet::new();
        for (_, mut line) in read {
            if !permitted.permits(&line.name) {
                line = Line::new("p", &[], &line.text);
            }
            let name = line.name.clone();
            line.attributes
                .retain(|(attribute, value)| permitted.permits_attribute(&name, attribute, value));
            let mut led = line.attributes.clone();
            let leads =
                led.iter_mut().all(|(attribute, value)| {
                    match PermittedHtml::address_use(attribute).map(|used| answer(value, used)) {
                        Some(LinkAnswer::Nowhere) => false,
                        Some(LinkAnswer::Leads(address)) => {
                            *value = address;
                            true
                        }
                        None => true,
                    }
                });
            if leads {
                line.attributes = led;
            } else {
                let alternative = line.attributes.iter().find(|(name, _)| name == "alt");
                let text = alternative.map_or(line.text.clone(), |(_, text)| text.clone());
                line = Line::new("p", &[], &text);
            }
            if let Some(level) = line.level() {
                let own = line.attributes.iter().find(|(name, _)| name == "id");
                let first =
                    own.map_or_else(|| Anchor::of(&line.text), |(_, id)| Anchor::written(id));
                let anchor = std::iter::once(first.clone())
                    .chain((1..=u32::MAX).map(|number| first.numbered(number)))
                    .find(|anchor| !taken.contains(anchor))
                    .unwrap_or(first);
                taken.insert(anchor.clone());
                line.attributes = vec![("id".to_owned(), anchor.to_string())];
                content.outline.push(OutlineEntry {
                    level,
                    text: line.text.clone(),
                    anchor,
                });
            }
            content.html.push_str(&line.html());
        }
        Ok(content)
    }
}
