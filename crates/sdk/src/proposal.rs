//! What a plugin may propose for the answer to a visitor, and what the host says to it
//! (docs/guide/extensions.md, *Proposals*).

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value, json};

use crate::element::{Element, OfEntry, OfFeed};
use crate::feed::Format;

/// A proposal, as the host gets it: what [`Recorder::proposals`](crate::Recorder::proposals) gives to
/// a native test, which compares it with the same proposal.
///
/// ```
/// use whispercms::{Proposal, Status};
///
/// assert_eq!(Proposal::from(Status::GONE).to_string(), r#"{"status":410}"#);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal(Value);

impl Proposal {
    /// The proposal that is written as `json`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn read(json: &[u8]) -> Option<Self> {
        serde_json::from_slice(json).ok().map(Self)
    }

    /// The proposal with `fields` for the pages of these `kinds`, at `path`, and in feeds of `format`, as far as
    /// they are given.
    pub(crate) fn for_pages(
        mut fields: Map<String, Value>,
        kinds: Vec<String>,
        path: Option<String>,
        format: Option<Format>,
    ) -> Self {
        let mut when = Map::new();
        if !kinds.is_empty() {
            when.insert("kinds".to_owned(), Value::from(kinds));
        }
        if let Some(path) = path {
            when.insert("path".to_owned(), Value::String(path));
        }
        if let Some(format) = format {
            when.insert("format".to_owned(), Value::from(format.as_str()));
        }
        if !when.is_empty() {
            fields.insert("when".to_owned(), Value::Object(when));
        }
        Self(Value::Object(fields))
    }
}

impl fmt::Display for Proposal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What [`Host::propose`](crate::Host::propose) takes: a [`Status`], a [`Redirect`], a [`Header`], an
/// [`Insert`] of [`Meta`], [`Link`], [`Html`], or an [`Element`] of a feed, a
/// [`MenuItem`](crate::MenuItem) at one end of a location of the theme, and what a
/// [`Widget`](crate::Widget) of the plugin shows. A [`Script`] needs a capability
/// of its own, and so goes to [`Host::add_script`](crate::Host::add_script).
///
/// ```compile_fail
/// use whispercms::{Host, Insert, Recorder, Script};
///
/// let script = Insert::body_end(Script::new("https://stats.example/s.js"));
/// let _ = Recorder::new().propose(script);
/// ```
pub trait Propose: Into<Proposal> + sealed::Sealed {}

pub(crate) mod sealed {
    /// Keeps other crates from implementing the traits of this module.
    pub trait Sealed {}
}

/// Another status for the answer, with the theme's page for what was not found. It is possible while
/// handling `request.received` and `content.resolved`.
///
/// ```
/// use whispercms::{Host, Recorder, Status};
///
/// assert_eq!(Recorder::new().propose(Status::GONE), Ok(()));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Status(u16);

impl Status {
    /// 403: the visitor may not see it.
    pub const FORBIDDEN: Self = Self(403);
    /// 404: it is not there.
    pub const NOT_FOUND: Self = Self(404);
    /// 410: it is gone for good.
    pub const GONE: Self = Self(410);
    /// 451: the law does not permit to show it.
    pub const UNAVAILABLE_FOR_LEGAL_REASONS: Self = Self(451);
    /// 503: it is not available now.
    pub const SERVICE_UNAVAILABLE: Self = Self(503);

    /// The status `code`. The host refuses one that is none of the constants of this type.
    #[must_use]
    pub const fn new(code: u16) -> Self {
        Self(code)
    }
}

impl sealed::Sealed for Status {}
impl Propose for Status {}

impl From<Status> for Proposal {
    fn from(status: Status) -> Self {
        Self(json!({ "status": status.0 }))
    }
}

/// Another address of the site to send the visitor to. It is possible while handling
/// `request.received` and `content.resolved`.
///
/// ```
/// use whispercms::{Host, Recorder, Redirect};
///
/// assert_eq!(Recorder::new().propose(Redirect::to("/new/").permanent()), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Redirect {
    to: String,
    permanent: bool,
}

impl Redirect {
    /// To `address`, such as `/new/`, for now.
    #[must_use]
    pub fn to(address: &str) -> Self {
        Self {
            to: address.to_owned(),
            permanent: false,
        }
    }

    /// The same redirect, for good.
    #[must_use]
    pub fn permanent(mut self) -> Self {
        self.permanent = true;
        self
    }
}

impl sealed::Sealed for Redirect {}
impl Propose for Redirect {}

impl From<Redirect> for Proposal {
    fn from(redirect: Redirect) -> Self {
        Self(json!({ "redirect": redirect.to, "permanent": redirect.permanent }))
    }
}

/// A header of the answer, one of those that a plugin may add.
///
/// ```
/// use whispercms::{Header, Host, Recorder};
///
/// assert_eq!(Recorder::new().propose(Header::new("x-robots-tag", "noindex")), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Header {
    name: String,
    value: String,
}

impl Header {
    /// The header `name` with `value`.
    #[must_use]
    pub fn new(name: &str, value: &str) -> Self {
        Self {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }
}

impl sealed::Sealed for Header {}
impl Propose for Header {}

impl From<Header> for Proposal {
    fn from(header: Header) -> Self {
        Self(json!({ "header": [header.name, header.value] }))
    }
}

/// What an [`Insert`] adds to a page or a feed.
pub trait Entry: sealed::Sealed {
    /// Adds its fields to those of a proposal.
    #[doc(hidden)]
    fn describe(self, fields: &mut Map<String, Value>);
}

/// An entry that belongs in the head of a page: [`Meta`], [`Link`], and [`Script`].
pub trait HeadEntry: Entry {}

/// An entry that belongs in the body of a page: [`Html`] and [`Script`].
pub trait BodyEntry: Entry {}

/// A `meta` entry: what a page says about itself.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Meta {
    key: &'static str,
    name: String,
    content: String,
}

impl Meta {
    /// The entry with this `name`, such as `description`.
    #[must_use]
    pub fn name(name: &str, content: &str) -> Self {
        Self {
            key: "name",
            name: name.to_owned(),
            content: content.to_owned(),
        }
    }

    /// The entry with this `property`, such as `og:title`.
    #[must_use]
    pub fn property(property: &str, content: &str) -> Self {
        Self {
            key: "property",
            ..Self::name(property, content)
        }
    }
}

impl sealed::Sealed for Meta {}
impl HeadEntry for Meta {}

impl Entry for Meta {
    fn describe(self, fields: &mut Map<String, Value>) {
        let meta = json!({ self.key: self.name, "content": self.content });
        fields.insert("meta".to_owned(), meta);
    }
}

/// A `link` entry, which loads nothing, such as `canonical`.
///
/// ```
/// use whispercms::{Host, Insert, Link, Recorder};
///
/// let german = Link::new("alternate", "https://example.com/de/").hreflang("de");
/// assert_eq!(Recorder::new().propose(Insert::head_end(german)), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Link(BTreeMap<&'static str, String>);

impl Link {
    /// The entry with the relation `rel` to `href`.
    #[must_use]
    pub fn new(rel: &str, href: &str) -> Self {
        Self(BTreeMap::from([
            ("rel", rel.to_owned()),
            ("href", href.to_owned()),
        ]))
    }

    /// The same entry, for what is in the language `tag`, such as `de`.
    #[must_use]
    pub fn hreflang(self, tag: &str) -> Self {
        self.with("hreflang", tag)
    }

    /// The same entry, with `title`.
    #[must_use]
    pub fn title(self, title: &str) -> Self {
        self.with("title", title)
    }

    /// The same entry, for a file of `media_type`, such as `application/rss+xml`.
    #[must_use]
    pub fn media_type(self, media_type: &str) -> Self {
        self.with("type", media_type)
    }

    fn with(mut self, name: &'static str, value: &str) -> Self {
        self.0.insert(name, value.to_owned());
        self
    }
}

impl sealed::Sealed for Link {}
impl HeadEntry for Link {}

impl Entry for Link {
    fn describe(self, fields: &mut Map<String, Value>) {
        fields.insert("link".to_owned(), json!(self.0));
    }
}

/// HTML that is whole by itself, of what the site permits in content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Html(String);

impl Html {
    /// The HTML `html`.
    #[must_use]
    pub fn new(html: impl Into<String>) -> Self {
        Self(html.into())
    }
}

impl sealed::Sealed for Html {}
impl BodyEntry for Html {}

impl Entry for Html {
    fn describe(self, fields: &mut Map<String, Value>) {
        fields.insert("html".to_owned(), Value::String(self.0));
    }
}

/// A script from an address that the site grants. It runs when the page is read, unless it says
/// otherwise.
///
/// ```
/// use whispercms::{Host, Insert, Recorder, Script};
///
/// let script = Script::new("https://stats.example/js/s.js").data("domain", "example.com");
/// assert_eq!(Recorder::new().add_script(Insert::body_end(script)), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Script {
    address: String,
    load: &'static str,
    integrity: Option<String>,
    data: BTreeMap<String, String>,
}

impl Script {
    /// The script at `address`, such as `https://stats.example/js/s.js`.
    #[must_use]
    pub fn new(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            load: "defer",
            integrity: None,
            data: BTreeMap::new(),
        }
    }

    /// The same script, which runs as soon as it is loaded.
    #[must_use]
    pub fn load_async(mut self) -> Self {
        self.load = "async";
        self
    }

    /// The same script, as a module.
    #[must_use]
    pub fn module(mut self) -> Self {
        self.load = "module";
        self
    }

    /// The same script, which browsers run only if it has the digest `integrity`, such as `sha384-…`.
    #[must_use]
    pub fn integrity(mut self, integrity: &str) -> Self {
        self.integrity = Some(integrity.to_owned());
        self
    }

    /// The same script, with the attribute `data-` and `name`.
    #[must_use]
    pub fn data(mut self, name: &str, value: &str) -> Self {
        self.data.insert(name.to_owned(), value.to_owned());
        self
    }
}

impl sealed::Sealed for Script {}
impl HeadEntry for Script {}
impl BodyEntry for Script {}

impl Entry for Script {
    fn describe(self, fields: &mut Map<String, Value>) {
        fields.insert("script".to_owned(), Value::String(self.address));
        fields.insert("load".to_owned(), Value::from(self.load));
        if let Some(integrity) = self.integrity {
            fields.insert("integrity".to_owned(), Value::String(integrity));
        }
        if !self.data.is_empty() {
            fields.insert("data".to_owned(), json!(self.data));
        }
    }
}

/// Something to add to a page or to a feed, and where. It is for every one, unless it says otherwise.
///
/// ```
/// use whispercms::{Host, Html, Insert, Recorder};
///
/// let notice = Html::new("<p>Closed on Monday.</p>");
/// let insert = Insert::body_end(notice).on_kind("post").below("/blog/");
/// assert_eq!(Recorder::new().propose(insert), Ok(()));
/// ```
///
/// An entry that does not belong at a place does not compile:
///
/// ```compile_fail
/// use whispercms::{Insert, Meta};
///
/// let _ = Insert::body_end(Meta::name("description", "Boats"));
/// ```
///
/// Nothing of a page belongs in a feed, and no script:
///
/// ```compile_fail
/// use whispercms::{Insert, Script};
///
/// let _ = Insert::entry_text_end(Script::new("https://stats.example/js/s.js"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Insert<E> {
    place: &'static str,
    entry: E,
    kinds: Vec<String>,
    path: Option<String>,
    format: Option<Format>,
}

impl<E> Insert<E> {
    const fn at(place: &'static str, entry: E) -> Self {
        Self {
            place,
            entry,
            kinds: Vec::new(),
            path: None,
            format: None,
        }
    }

    /// Only on pages of `kind`, such as `post`; called again, also on those of that kind. In a feed, the page
    /// is that of the entry, or for an element of the feed the one with the same items.
    #[must_use]
    pub fn on_kind(mut self, kind: &str) -> Self {
        self.kinds.push(kind.to_owned());
        self
    }

    /// Only on pages at `path`, such as `/blog/`, and below it.
    #[must_use]
    pub fn below(mut self, path: &str) -> Self {
        self.path = Some(path.to_owned());
        self
    }

    /// Only in feeds of `format`. The host refuses it for what is inserted into pages.
    #[must_use]
    pub fn only(mut self, format: Format) -> Self {
        self.format = Some(format);
        self
    }
}

impl<E: HeadEntry> Insert<E> {
    /// At the start of the head.
    #[must_use]
    pub const fn head_start(entry: E) -> Self {
        Self::at("head-start", entry)
    }

    /// At the end of the head.
    #[must_use]
    pub const fn head_end(entry: E) -> Self {
        Self::at("head-end", entry)
    }
}

impl<E: BodyEntry> Insert<E> {
    /// At the start of the body.
    #[must_use]
    pub const fn body_start(entry: E) -> Self {
        Self::at("body-start", entry)
    }

    /// At the end of the body.
    #[must_use]
    pub const fn body_end(entry: E) -> Self {
        Self::at("body-end", entry)
    }
}

impl<P: OfFeed> Insert<Element<P>> {
    /// Among what a feed says about itself.
    ///
    /// ```
    /// use whispercms::feed::Format;
    /// use whispercms::{Element, Host, Insert, Recorder};
    ///
    /// let hourly = Insert::feed(Element::ttl(60)).only(Format::Rss);
    /// assert_eq!(Recorder::new().propose(hourly), Ok(()));
    /// ```
    #[must_use]
    pub const fn feed(element: Element<P>) -> Self {
        Self::at("feed", element)
    }
}

impl<P: OfEntry> Insert<Element<P>> {
    /// Into each entry of a feed.
    #[must_use]
    pub const fn entry(element: Element<P>) -> Self {
        Self::at("entry", element)
    }
}

impl Insert<Html> {
    /// Before the text of each entry of a feed.
    #[must_use]
    pub const fn entry_text_start(html: Html) -> Self {
        Self::at("entry-text-start", html)
    }

    /// After the text of each entry of a feed.
    ///
    /// ```
    /// use whispercms::{Host, Html, Insert, Recorder};
    ///
    /// let thanks = Html::new("<p>Thank you for reading.</p>");
    /// let insert = Insert::entry_text_end(thanks).on_kind("post");
    /// assert_eq!(Recorder::new().propose(insert), Ok(()));
    /// ```
    #[must_use]
    pub const fn entry_text_end(html: Html) -> Self {
        Self::at("entry-text-end", html)
    }
}

impl<E> sealed::Sealed for Insert<E> {}
impl Propose for Insert<Meta> {}
impl Propose for Insert<Link> {}
impl Propose for Insert<Html> {}
impl<P> Propose for Insert<Element<P>> {}

impl<E: Entry> From<Insert<E>> for Proposal {
    fn from(insert: Insert<E>) -> Self {
        let mut fields = Map::new();
        fields.insert("insert".to_owned(), Value::from(insert.place));
        insert.entry.describe(&mut fields);
        Self::for_pages(fields, insert.kinds, insert.path, insert.format)
    }
}

/// Why the host refuses a proposal.
///
/// ```
/// use whispercms::Refusal;
///
/// assert_eq!(Refusal::from_number(6), Refusal::Address);
/// assert_eq!(Refusal::Address.number(), 6);
/// assert_eq!(Refusal::from_number(99), Refusal::Other(99));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// It is not written as a proposal is.
    Malformed,
    /// The handler made as many as it may, or the plugin added as many entries to the menus of the page.
    TooMany,
    /// It, or all insertions and widgets of the handler together, are too large.
    TooLarge,
    /// A status, a redirect, an entry of a menu, or a widget, and the page is made.
    TooLate,
    /// A status that a plugin may not propose.
    Status,
    /// A redirect that leads elsewhere, or nowhere else, or an address that a feed or a menu may not have.
    Address,
    /// A header that a plugin may not add.
    Header,
    /// A value that is not valid, or that would weaken the page.
    Value,
    /// An entry that does not belong at its place.
    Place,
    /// A name of a `meta` entry, a relation of a link, or an element of a feed, that is not permitted.
    Entry,
    /// HTML that the site does not permit in content, or a widget with an `id`.
    Markup,
    /// A script from an address that the site does not grant.
    Source,
    /// A reason that this version of the SDK does not know, by its number.
    Other(i32),
}

/// Every reason that has a name.
const KNOWN: [Refusal; 12] = [
    Refusal::Malformed,
    Refusal::TooMany,
    Refusal::TooLarge,
    Refusal::TooLate,
    Refusal::Status,
    Refusal::Address,
    Refusal::Header,
    Refusal::Value,
    Refusal::Place,
    Refusal::Entry,
    Refusal::Markup,
    Refusal::Source,
];

impl Refusal {
    /// The reason with the number that the host gave.
    #[must_use]
    pub fn from_number(number: i32) -> Self {
        KNOWN
            .into_iter()
            .find(|known| known.number() == number)
            .unwrap_or(Self::Other(number))
    }

    /// Its number, which the host gives.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Malformed => 1,
            Self::TooMany => 2,
            Self::TooLarge => 3,
            Self::TooLate => 4,
            Self::Status => 5,
            Self::Address => 6,
            Self::Header => 7,
            Self::Value => 8,
            Self::Place => 9,
            Self::Entry => 10,
            Self::Markup => 11,
            Self::Source => 12,
            Self::Other(number) => number,
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("it is not written as a proposal is"),
            Self::TooMany => f.write_str("the handler made as many as it may"),
            Self::TooLarge => f.write_str("it is too large"),
            Self::TooLate => f.write_str("the page is made already"),
            Self::Status => f.write_str("a plugin may not propose this status"),
            Self::Address => f.write_str("it must lead to another address of the site, or in a feed begin with `/` or `https://`"),
            Self::Header => f.write_str("a plugin may not add this header"),
            Self::Value => f.write_str("one of its values is not permitted"),
            Self::Place => f.write_str("it does not belong at this place"),
            Self::Entry => f.write_str("this name, relation, or element is not permitted"),
            Self::Markup => f.write_str("it has HTML that the site does not permit in content, or is a widget with an `id`"),
            Self::Source => f.write_str("the site does not grant scripts from this address"),
            Self::Other(number) => write!(f, "the host's reason has the number {number}"),
        }
    }
}

/// Why a proposal was not taken. It is no failure of the plugin, which may go on.
///
/// ```
/// use whispercms::{ProposeError, Refusal};
///
/// let error = ProposeError::Refused(Refusal::Header);
/// assert_eq!(error.to_string(), "the proposal is refused: a plugin may not add this header");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProposeError {
    /// It is not one that the host takes.
    Refused(Refusal),
    /// The site does not grant the capability that it needs.
    Denied,
    /// Nothing can be proposed where it was, as in `start`.
    OutOfPhase,
}

impl ProposeError {
    /// The number that the host gives for it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn number(self) -> i32 {
        match self {
            Self::Refused(refusal) => refusal.number(),
            Self::Denied => -2,
            Self::OutOfPhase => -1,
        }
    }

    /// What the host's `number` says of a proposal.
    pub(crate) fn result(number: i32) -> Result<(), Self> {
        match number {
            0 => Ok(()),
            -1 => Err(Self::OutOfPhase),
            -2 => Err(Self::Denied),
            other => Err(Self::Refused(Refusal::from_number(other))),
        }
    }
}

impl fmt::Display for ProposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => write!(f, "the proposal is refused: {refusal}"),
            Self::Denied => f.write_str("the site does not grant what the proposal needs"),
            Self::OutOfPhase => f.write_str("nothing can be proposed here"),
        }
    }
}

impl std::error::Error for ProposeError {}
