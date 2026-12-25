//! The elements that plugins can add to feeds (specs/031-feeds research R12, contracts/host-interface.md
//! *Elements*).

use std::collections::BTreeMap;

use super::{FeedFormat, escape_xml, is_xml};
use crate::html::AddressUse;
use crate::proposal::ProposalRefusal;

/// Where in a feed something is inserted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeedPlace {
    /// Among what a feed says about itself.
    Feed,
    /// Into each entry.
    Entry,
    /// Before the text of each entry.
    EntryTextStart,
    /// After the text of each entry.
    EntryTextEnd,
}

impl FeedPlace {
    /// Every place, in the order of the documentation.
    pub const ALL: &'static [Self] = &[
        Self::Feed,
        Self::Entry,
        Self::EntryTextStart,
        Self::EntryTextEnd,
    ];

    /// Its name in proposals.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Feed => "feed",
            Self::Entry => "entry",
            Self::EntryTextStart => "entry-text-start",
            Self::EntryTextEnd => "entry-text-end",
        }
    }

    /// Whether it takes HTML, and no elements.
    #[must_use]
    pub const fn is_text(self) -> bool {
        matches!(self, Self::EntryTextStart | Self::EntryTextEnd)
    }
}

/// What a text or an attribute of an element can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// Text of at most 4,000 characters.
    Text,
    /// One line of at most so many characters.
    Words(usize),
    /// An address that begins with `/`, on the site, or with `https://`.
    Address,
    /// A whole number, at least this one.
    Number(u64),
    /// A number that may have a fraction.
    Decimal,
    /// One of these.
    Choice(&'static [&'static str]),
    /// A media type, such as `audio/mpeg`.
    MediaType,
    /// The tag of a language, such as `de`.
    Language,
    /// Seconds, or `[h:]mm:ss`.
    Duration,
    /// A UUID.
    Uuid,
}

/// The most characters of a text.
const TEXT: usize = 4_000;

impl Sort {
    /// Checks that `text` is of this sort.
    fn check(self, text: &str) -> Result<(), ProposalRefusal> {
        let digits = |text: &str| {
            (1..=18).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
        };
        let good = match self {
            Self::Text => {
                let kept = |c: char| is_xml(c) && (!c.is_control() || matches!(c, '\n' | '\t'));
                !text.trim().is_empty() && text.chars().count() <= TEXT && text.chars().all(kept)
            }
            Self::Words(most) => {
                let kept = |c: char| is_xml(c) && !c.is_control();
                !text.trim().is_empty() && text.chars().count() <= most && text.chars().all(kept)
            }
            Self::Address => {
                let good = !text.starts_with('#')
                    && AddressUse::Load.accepts(text)
                    && text.chars().all(|c| is_xml(c) && !c.is_whitespace());
                return good.then_some(()).ok_or(ProposalRefusal::Address);
            }
            Self::Number(least) => {
                digits(text) && text.parse::<u64>().is_ok_and(|number| number >= least)
            }
            Self::Decimal => {
                let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
                digits(whole) && digits(fraction)
            }
            Self::Choice(all) => all.contains(&text),
            Self::MediaType => text.split_once('/').is_some_and(|(kind, subtype)| {
                text.len() <= 127 && is_token(kind) && is_token(subtype)
            }),
            Self::Language => text.len() <= 35 && text.split('-').all(is_subtag),
            Self::Duration => {
                let mut parts = text.split(':');
                let first = parts.next().is_some_and(digits);
                let rest: Vec<&str> = parts.collect();
                let below = |part: &&str| {
                    part.len() == 2
                        && digits(part)
                        && part.starts_with(|c| ('0'..='5').contains(&c))
                };
                first && rest.len() <= 2 && rest.iter().all(below)
            }
            Self::Uuid => {
                let lengths = [8, 4, 4, 4, 12];
                text.split('-').map(str::len).eq(lengths)
                    && text.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
            }
        };
        good.then_some(()).ok_or(ProposalRefusal::Value)
    }
}

/// Whether `text` is a part of a media type.
fn is_token(text: &str) -> bool {
    let kept = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&byte);
    !text.is_empty() && text.bytes().all(kept)
}

/// Whether `text` is a part of the tag of a language.
fn is_subtag(text: &str) -> bool {
    (1..=8).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// An attribute that an element can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttributeRule {
    /// Its name.
    pub name: &'static str,
    /// What it can be.
    pub sort: Sort,
    /// Whether the element needs it.
    pub needed: bool,
}

/// An element that a plugin can add at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElementRule {
    /// Its name in proposals.
    pub name: &'static str,
    /// The places that it can be at.
    pub places: &'static [FeedPlace],
    /// Whether there is at most one at a place.
    pub once: bool,
    /// The one format that has it; `None` for both.
    pub format: Option<FeedFormat>,
    /// What its text can be, if it has one.
    pub text: Option<Sort>,
    /// Its attributes.
    pub attributes: &'static [AttributeRule],
    /// Whether another of this name can be inside it.
    pub nests: bool,
}

impl ElementRule {
    /// The rule for the element `name` at `place`.
    fn of(place: FeedPlace, name: &str) -> Result<&'static Self, ProposalRefusal> {
        let mut named = ELEMENTS.iter().filter(|rule| rule.name == name).peekable();
        named.peek().ok_or(ProposalRefusal::Entry)?;
        named
            .find(|rule| rule.places.contains(&place))
            .ok_or(ProposalRefusal::Place)
    }
}

const F: &[FeedPlace] = &[FeedPlace::Feed];
const E: &[FeedPlace] = &[FeedPlace::Entry];
const FE: &[FeedPlace] = &[FeedPlace::Feed, FeedPlace::Entry];
const RSS: Option<FeedFormat> = Some(FeedFormat::Rss);

/// What all rules have that say nothing else.
const PLAIN: ElementRule = ElementRule {
    name: "",
    places: &[],
    once: false,
    format: None,
    text: None,
    attributes: &[],
    nests: false,
};

/// An attribute that an element needs.
macro_rules! needs {
    ($name:literal, $sort:expr) => {
        AttributeRule {
            name: $name,
            sort: $sort,
            needed: true,
        }
    };
}

/// An attribute that an element may have.
macro_rules! may {
    ($name:literal, $sort:expr) => {
        AttributeRule {
            name: $name,
            sort: $sort,
            needed: false,
        }
    };
}

/// An element with its places, its text, its attributes, and the fields in which it differs from [`PLAIN`].
macro_rules! element {
    ($name:literal, $places:expr, $text:expr, [$($attribute:expr),*] $(, $field:ident: $value:expr)*) => {
        ElementRule {
            name: $name,
            places: $places,
            text: $text,
            attributes: &[$($attribute),*],
            $($field: $value,)*
            ..PLAIN
        }
    };
}

/// The most characters of the words in an attribute, and of some texts.
const SHORT: Sort = Sort::Words(128);

/// Every element that plugins can add, in the order of the documentation. One that differs between places is
/// there for each.
pub const ELEMENTS: &[ElementRule] = &[
    element!(
        "link",
        F,
        None,
        [
            needs!(
                "rel",
                Sort::Choice(&["alternate", "related", "license", "payment", "via", "hub"])
            ),
            needs!("href", Sort::Address),
            may!("type", Sort::MediaType),
            may!("title", SHORT),
            may!("hreflang", Sort::Language)
        ]
    ),
    element!(
        "link",
        E,
        None,
        [
            needs!(
                "rel",
                Sort::Choice(&["alternate", "related", "license", "payment", "via"])
            ),
            needs!("href", Sort::Address),
            may!("type", Sort::MediaType),
            may!("title", SHORT),
            may!("hreflang", Sort::Language)
        ]
    ),
    element!("category", FE, Some(Sort::Words(TEXT)), []),
    element!("copyright", F, Some(Sort::Text), [], once: true),
    element!("image", F, None, [needs!("url", Sort::Address)], once: true),
    element!("enclosure", E, None, [needs!("url", Sort::Address), needs!("length", Sort::Number(0)), needs!("type", Sort::MediaType)], once: true),
    element!("ttl", F, Some(Sort::Number(1)), [], once: true, format: RSS),
    element!("dc:creator", FE, Some(Sort::Text), []),
    element!("dc:subject", FE, Some(Sort::Text), []),
    element!("dc:rights", FE, Some(Sort::Text), []),
    element!("sy:updatePeriod", F, Some(Sort::Choice(&["hourly", "daily", "weekly", "monthly", "yearly"])), [], once: true),
    element!("sy:updateFrequency", F, Some(Sort::Number(1)), [], once: true),
    element!(
        "media:content",
        E,
        None,
        [
            needs!("url", Sort::Address),
            may!("type", Sort::MediaType),
            may!(
                "medium",
                Sort::Choice(&["image", "audio", "video", "document", "executable"])
            ),
            may!("width", Sort::Number(1)),
            may!("height", Sort::Number(1)),
            may!("duration", Sort::Number(0))
        ]
    ),
    element!(
        "media:thumbnail",
        E,
        None,
        [
            needs!("url", Sort::Address),
            may!("width", Sort::Number(1)),
            may!("height", Sort::Number(1))
        ]
    ),
    element!("media:description", E, Some(Sort::Text), [], once: true),
    element!("media:credit", E, Some(Sort::Text), [], once: true),
    element!("itunes:author", FE, Some(Sort::Text), [], once: true, format: RSS),
    element!("itunes:title", FE, Some(Sort::Text), [], once: true, format: RSS),
    element!("itunes:subtitle", FE, Some(Sort::Text), [], once: true, format: RSS),
    element!("itunes:summary", FE, Some(Sort::Text), [], once: true, format: RSS),
    element!("itunes:image", FE, None, [needs!("href", Sort::Address)], once: true, format: RSS),
    element!("itunes:category", F, None, [needs!("text", SHORT)], format: RSS, nests: true),
    element!("itunes:explicit", FE, Some(Sort::Choice(&["true", "false"])), [], once: true, format: RSS),
    element!("itunes:type", F, Some(Sort::Choice(&["episodic", "serial"])), [], once: true, format: RSS),
    element!("itunes:new-feed-url", F, Some(Sort::Address), [], once: true, format: RSS),
    element!("itunes:block", FE, Some(Sort::Choice(&["Yes"])), [], once: true, format: RSS),
    element!("itunes:complete", F, Some(Sort::Choice(&["Yes"])), [], once: true, format: RSS),
    element!("itunes:duration", E, Some(Sort::Duration), [], once: true, format: RSS),
    element!("itunes:episode", E, Some(Sort::Number(1)), [], once: true, format: RSS),
    element!("itunes:season", E, Some(Sort::Number(1)), [], once: true, format: RSS),
    element!("itunes:episodeType", E, Some(Sort::Choice(&["full", "trailer", "bonus"])), [], once: true, format: RSS),
    element!("podcast:guid", F, Some(Sort::Uuid), [], once: true, format: RSS),
    element!("podcast:locked", F, Some(Sort::Choice(&["yes", "no"])), [], once: true, format: RSS),
    element!("podcast:medium", F, Some(Sort::Choice(&["podcast", "music", "video", "film", "audiobook", "newsletter", "blog", "course"])), [], once: true, format: RSS),
    element!("podcast:funding", FE, Some(SHORT), [needs!("url", Sort::Address)], format: RSS),
    element!("podcast:person", FE, Some(SHORT), [may!("role", SHORT), may!("group", SHORT), may!("img", Sort::Address), may!("href", Sort::Address)], format: RSS),
    element!("podcast:location", FE, Some(SHORT), [may!("rel", Sort::Choice(&["subject", "creator"])), may!("geo", SHORT), may!("osm", SHORT), may!("country", SHORT)], format: RSS),
    element!("podcast:license", FE, Some(SHORT), [may!("url", Sort::Address)], once: true, format: RSS),
    element!("podcast:txt", FE, Some(Sort::Text), [may!("purpose", SHORT)], format: RSS),
    element!("podcast:transcript", E, None, [needs!("url", Sort::Address), needs!("type", Sort::MediaType), may!("language", Sort::Language), may!("rel", Sort::Choice(&["captions"]))], format: RSS),
    element!("podcast:chapters", E, None, [needs!("url", Sort::Address), needs!("type", Sort::MediaType)], once: true, format: RSS),
    element!("podcast:season", E, Some(Sort::Number(0)), [may!("name", SHORT)], once: true, format: RSS),
    element!("podcast:episode", E, Some(Sort::Decimal), [may!("display", Sort::Words(32))], once: true, format: RSS),
];

/// The namespace of Atom.
const ATOM: &str = "http://www.w3.org/2005/Atom";

/// The namespace that `prefix` stands for in what WhisperCMS writes into a feed of `format`.
const fn namespace(prefix: &str, format: FeedFormat) -> &'static str {
    match prefix.as_bytes() {
        b"dc" => "http://purl.org/dc/elements/1.1/",
        b"sy" => "http://purl.org/rss/1.0/modules/syndication/",
        b"media" => "http://search.yahoo.com/mrss/",
        b"itunes" => "http://www.itunes.com/dtds/podcast-1.0.dtd",
        b"podcast" => "https://podcastindex.org/namespace/1.0",
        b"" if matches!(format, FeedFormat::Rss) => "",
        _ => ATOM,
    }
}

/// An element as a plugin gives it, before it is checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RawElement {
    pub(crate) name: String,
    pub(crate) text: Option<String>,
    pub(crate) attributes: BTreeMap<String, String>,
    pub(crate) children: Vec<Self>,
}

/// One element of [`ELEMENTS`], with a text and attributes that are of their sorts. Only a proposal has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    rule: &'static ElementRule,
    text: Option<String>,
    attributes: Vec<(&'static str, String)>,
    child: Option<Box<Self>>,
}

/// How an element is written into a feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writing<'a> {
    /// The format of the feed.
    pub format: FeedFormat,
    /// What comes before the path in an address on the site, such as `https://example.com`.
    pub origin: &'a str,
    /// The title of the feed, and the page that it belongs to, which the image of RSS needs too.
    pub about: (&'a str, &'a str),
}

impl Element {
    /// The element `raw` for `place`.
    ///
    /// # Errors
    ///
    /// [`ProposalRefusal::Entry`] for a name that is not in the table, [`ProposalRefusal::Place`] for one that
    /// is not for `place`, [`ProposalRefusal::Address`], and [`ProposalRefusal::Value`] for all else.
    pub(crate) fn new(place: FeedPlace, raw: RawElement) -> Result<Self, ProposalRefusal> {
        let rule = ElementRule::of(place, &raw.name)?;
        let mut element = Self::by(rule, raw.text, raw.attributes)?;
        let mut children = raw.children.into_iter();
        element.child = match (children.next(), children.next()) {
            (None, _) => None,
            (Some(child), None)
                if rule.nests && child.name == rule.name && child.children.is_empty() =>
            {
                Some(Box::new(Self::by(rule, child.text, child.attributes)?))
            }
            _ => return Err(ProposalRefusal::Value),
        };
        Ok(element)
    }

    fn by(
        rule: &'static ElementRule,
        text: Option<String>,
        mut given: BTreeMap<String, String>,
    ) -> Result<Self, ProposalRefusal> {
        match (rule.text, &text) {
            (Some(sort), Some(text)) => sort.check(text)?,
            (None, None) => {}
            _ => return Err(ProposalRefusal::Value),
        }
        let mut attributes = Vec::new();
        for AttributeRule { name, sort, needed } in rule.attributes {
            match given.remove(*name) {
                Some(value) => {
                    sort.check(&value)?;
                    attributes.push((*name, value));
                }
                None if *needed => return Err(ProposalRefusal::Value),
                None => {}
            }
        }
        let known = given.is_empty();
        known
            .then_some(Self {
                rule,
                text,
                attributes,
                child: None,
            })
            .ok_or(ProposalRefusal::Value)
    }

    /// The rule that it keeps to.
    #[must_use]
    pub const fn rule(&self) -> &'static ElementRule {
        self.rule
    }

    /// Its text.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Its attributes.
    pub fn attributes(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let attributes = self.attributes.iter();
        attributes.map(|(name, value)| (*name, value.as_str()))
    }

    /// The element inside it.
    #[must_use]
    pub fn child(&self) -> Option<&Self> {
        self.child.as_deref()
    }

    /// The prefix and the name that it has in a feed of `format`.
    fn tag(&self, format: FeedFormat) -> (&'static str, &'static str) {
        match (self.rule.name, format) {
            ("link", FeedFormat::Rss) => ("atom", "link"),
            ("copyright", FeedFormat::Atom) => ("", "rights"),
            ("image", FeedFormat::Atom) => ("", "logo"),
            ("enclosure", FeedFormat::Atom) => ("", "link"),
            (name, _) => name.split_once(':').unwrap_or(("", name)),
        }
    }

    /// What it is in a feed of `format`: its namespace, or nothing, its name, and for a link its relation.
    /// Another element that is the same is the same thing said again.
    #[must_use]
    pub fn is(&self, format: FeedFormat) -> (&'static str, &'static str, Option<&str>) {
        let (prefix, name) = self.tag(format);
        let rel = match self.rule.name {
            "enclosure" if format == FeedFormat::Atom => Some("enclosure"),
            _ => { self.attributes().find(|(name, _)| *name == "rel") }.map(|(_, value)| value),
        };
        (namespace(prefix, format), name, rel)
    }

    /// It as a feed gets it. `declared` says whether a prefix, or none, stands for a namespace at its place;
    /// if not, the element says so itself.
    #[must_use]
    pub fn xml(&self, writing: &Writing<'_>, declared: impl Fn(&str, &str) -> bool) -> String {
        let (prefix, name) = self.tag(writing.format);
        let space = namespace(prefix, writing.format);
        let own = match prefix {
            _ if declared(prefix, space) => String::new(),
            "" => format!(" xmlns=\"{space}\""),
            _ => format!(" xmlns:{prefix}=\"{space}\""),
        };
        let tag = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}:{name}")
        };
        self.written(&tag, &own, writing)
    }

    /// It with the name `tag`, which has the namespaces of `own`.
    fn written(&self, tag: &str, own: &str, writing: &Writing<'_>) -> String {
        let whole = |sort: Sort, value: &str| {
            let on_site = sort == Sort::Address && value.starts_with('/');
            let origin = if on_site { writing.origin } else { "" };
            escape_xml(&format!("{origin}{value}"))
        };
        let of = |name: &str| {
            let rule = self.rule.attributes.iter().find(|rule| rule.name == name);
            let value = self.attributes.iter().find(|(one, _)| *one == name);
            rule.zip(value)
                .map_or_default(|(rule, (_, value))| whole(rule.sort, value))
        };
        match (self.rule.name, writing.format) {
            ("image", FeedFormat::Atom) => return format!("<{tag}{own}>{}</{tag}>", of("url")),
            ("image", FeedFormat::Rss) => {
                let (title, link) = writing.about;
                return format!(
                    "<image><url>{}</url><title>{}</title><link>{}</link></image>",
                    of("url"),
                    escape_xml(title),
                    escape_xml(link)
                );
            }
            ("category", FeedFormat::Atom) => {
                let term = escape_xml(self.text.as_deref().unwrap_or_default());
                return format!("<{tag}{own} term=\"{term}\"/>");
            }
            ("enclosure", FeedFormat::Atom) => {
                return format!(
                    "<{tag}{own} rel=\"enclosure\" href=\"{}\" length=\"{}\" type=\"{}\"/>",
                    of("url"),
                    of("length"),
                    of("type")
                );
            }
            _ => {}
        }
        let mut attributes = String::new();
        for (name, _) in &self.attributes {
            attributes.extend([" ", name, "=\"", &of(name), "\""]);
        }
        let text = self.rule.text.zip(self.text.as_ref());
        let text = text.map(|(sort, text)| whole(sort, text));
        let child = self.child.as_ref();
        let child = child.map(|child| child.written(tag, "", writing));
        match text.or(child) {
            Some(inside) => format!("<{tag}{own}{attributes}>{inside}</{tag}>"),
            None => format!("<{tag}{own}{attributes}/>"),
        }
    }
}
