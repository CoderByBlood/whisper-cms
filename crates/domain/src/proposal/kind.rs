//! A response proposal, and how the one that a module makes is read.

use serde_json::{Map, Value as Json, json};

use super::insertion::{self, Inserted};
use super::{
    AddedHeader, Insertion, MenuProposal, ProposalRefusal, ScriptSources, WidgetProposal, menu,
    widget,
};
use crate::address::RequestPath;
use crate::configuration::BaseAddress;
use crate::theme::SitePath;

/// The most that proposals may be (FR-004).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProposalLimits;

impl ProposalLimits {
    /// The proposals of one handler.
    pub const PROPOSALS: usize = 16;
    /// The entries that one plugin adds to the menus of a page, with all of its handlers, those below
    /// others included.
    pub const ENTRIES: usize = 20;
    /// The bytes of one insertion, or of the HTML of one widget, as the page gets it.
    pub const INSERTION: usize = 16 << 10;
    /// The bytes of the insertions and widgets of one handler, and of one answer.
    pub const INSERTIONS: usize = 128 << 10;
    /// The bytes of one proposal, as it is written: an insertion may be written with escapes.
    pub const BYTES: usize = 128 << 10;

    /// The units of work, as those of a module, that cleaning the HTML of the proposal in `bytes`
    /// takes; none if it has no HTML. They depend on nothing but its length (research R6).
    ///
    /// ```
    /// use domain::proposal::ProposalLimits;
    ///
    /// let html = br#"{"insert":"body-end","html":"<hr>"}"#;
    /// assert_eq!(ProposalLimits::cleaning(html), 10_400);
    /// assert_eq!(ProposalLimits::cleaning(br#"{"status":410}"#), 0);
    /// ```
    #[must_use]
    pub fn cleaning(bytes: &[u8]) -> u64 {
        let fields = fields(bytes).unwrap_or_default();
        let html = fields.get("html").and_then(Json::as_str);
        html.map_or(0, |html| 10_000 + 100 * html.len() as u64)
    }
}

/// The status of an answer that a plugin may suggest: an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ErrorStatus(u16);

impl ErrorStatus {
    /// The numbers.
    const NUMBERS: [u16; 5] = [403, 404, 410, 451, 503];

    /// The status `number`, if it is on the list.
    ///
    /// ```
    /// use domain::proposal::ErrorStatus;
    ///
    /// assert_eq!(ErrorStatus::new(410).map(ErrorStatus::get), Some(410));
    /// assert_eq!(ErrorStatus::new(200), None);
    /// ```
    #[must_use]
    pub fn new(number: u16) -> Option<Self> {
        Self::NUMBERS.contains(&number).then_some(Self(number))
    }

    /// Every status of the list.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::NUMBERS.into_iter().map(Self)
    }

    /// Its number.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// An answer other than the page that was asked for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Detour {
    /// The page for what is not there, with this status.
    Status(ErrorStatus),
    /// Another address of the site.
    Redirect {
        /// The address.
        to: SitePath,
        /// Whether it is for good.
        permanent: bool,
    },
}

/// What kind a proposal is of, in metrics and traces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProposalKind {
    /// A status.
    Status,
    /// A redirect.
    Redirect,
    /// A header.
    Header,
    /// A `meta` entry of the head.
    Meta,
    /// A `link` entry of the head.
    Link,
    /// HTML of the body, or of the texts of a feed.
    Html,
    /// An element of a feed.
    Element,
    /// A script.
    Script,
    /// An entry of a menu.
    Menu,
    /// The content of a widget.
    Widget,
}

impl ProposalKind {
    /// Every kind there is.
    pub const ALL: &'static [Self] = &[
        Self::Status,
        Self::Redirect,
        Self::Header,
        Self::Meta,
        Self::Link,
        Self::Html,
        Self::Element,
        Self::Script,
        Self::Menu,
        Self::Widget,
    ];

    /// Its name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Redirect => "redirect",
            Self::Header => "header",
            Self::Meta => "meta",
            Self::Link => "link",
            Self::Html => "html",
            Self::Element => "element",
            Self::Script => "script",
            Self::Menu => "menu",
            Self::Widget => "widget",
        }
    }
}

/// What a check needs besides the proposal itself.
#[derive(Clone, Copy, Debug)]
pub struct ProposalRules<'a> {
    /// Where the site is.
    pub base: &'a BaseAddress,
    /// The path that the visitor asked for.
    pub path: &'a str,
    /// Whether the page is made, so that it is too late for another answer, for the entries of menus,
    /// and for widgets.
    pub made: bool,
}

/// A suggestion for one answer. There is none that was not checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proposal {
    /// Another answer.
    Detour(Detour),
    /// A header to add.
    Header(AddedHeader),
    /// Something to insert into the page.
    Insertion(Insertion),
    /// An entry to add to a menu.
    Menu(MenuProposal),
    /// What a widget of the plugin shows.
    Widget(WidgetProposal),
}

impl Proposal {
    /// Reads the proposal that a module makes, of which nothing is to be trusted. `clean` gives the
    /// HTML of an insertion or of a widget as it may be in the site's content and whole by itself, or `None` if it
    /// has anything else.
    ///
    /// ```
    /// use domain::configuration::BaseAddress;
    /// use domain::proposal::{Proposal, ProposalRefusal, ProposalRules};
    ///
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// let rules = ProposalRules { base: &base, path: "/old/", made: false };
    /// let parse = |json: &str| Proposal::parse(json.as_bytes(), &rules, |_| None);
    /// assert!(parse(r#"{"redirect":"/new/"}"#).is_ok());
    /// assert_eq!(parse(r#"{"redirect":"https://example.org/"}"#), Err(ProposalRefusal::Address));
    /// assert_eq!(parse(r#"{"status":200}"#), Err(ProposalRefusal::Status));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`ProposalRefusal`].
    pub fn parse(
        bytes: &[u8],
        rules: &ProposalRules<'_>,
        clean: impl FnOnce(&str) -> Option<String>,
    ) -> Result<Self, ProposalRefusal> {
        let mut fields = fields(bytes)?;
        let first = ["status", "redirect", "header", "menu", "widget", "insert"]
            .into_iter()
            .find_map(|name| fields.remove(name).map(|value| (name, value)));
        let Some((name, value)) = first else {
            return Err(ProposalRefusal::Malformed);
        };
        match name {
            "status" => status(&value, &fields, rules),
            "redirect" => redirect(&value, fields, rules),
            "header" => header(&value, &fields),
            "menu" => menu(&value, fields, rules),
            "widget" => widget(&value, fields, rules)?
                .cleaned(clean)
                .map(Self::Widget),
            _ => insertion::parse(&value, fields, rules.base, clean).map(Self::Insertion),
        }
    }

    /// Reads the script that a module proposes, of which nothing is to be trusted. It must come
    /// from one of `sources`.
    ///
    /// ```
    /// use domain::proposal::{Proposal, ProposalRefusal, ScriptSources};
    ///
    /// let sources = ScriptSources::new(&["https://stats.example/js/"]).unwrap();
    /// let script = br#"{"insert":"body-end","script":"https://stats.example/js/s.js"}"#;
    /// assert!(Proposal::parse_script(script, &sources).is_ok());
    /// let none = Proposal::parse_script(script, &ScriptSources::default());
    /// assert_eq!(none, Err(ProposalRefusal::Source));
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`ProposalRefusal`].
    pub fn parse_script(bytes: &[u8], sources: &ScriptSources) -> Result<Self, ProposalRefusal> {
        insertion::parse_script(fields(bytes)?, sources).map(Self::Insertion)
    }

    /// Reads the proposal `json` that a test of an extension is about, a script or anything else, as
    /// [`Self::parse`] does. The address of a script counts as granted.
    ///
    /// ```
    /// use domain::configuration::BaseAddress;
    /// use domain::proposal::{Proposal, ProposalRefusal, ProposalRules};
    /// use serde_json::json;
    ///
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// let rules = ProposalRules { base: &base, path: "/", made: false };
    /// let read = |address: &str| {
    ///     let script = json!({"insert": "body-end", "script": address});
    ///     Proposal::of_a_test(&script, &rules, |_| None)
    /// };
    /// assert!(read("https://stats.example/js/s.js?v=1").is_ok());
    /// assert_eq!(read("http://stats.example/js/s.js"), Err(ProposalRefusal::Value));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`ProposalRefusal`].
    pub fn of_a_test(
        json: &Json,
        rules: &ProposalRules<'_>,
        clean: impl FnOnce(&str) -> Option<String>,
    ) -> Result<Self, ProposalRefusal> {
        let bytes = json.to_string();
        let Some(script) = json.get("script") else {
            return Self::parse(bytes.as_bytes(), rules, clean);
        };
        // A grant has no query.
        let address = script
            .as_str()
            .and_then(|address| address.split('?').next());
        let folder = address.and_then(|address| address.get(..=address.rfind('/')?));
        let sources = [folder, address]
            .into_iter()
            .flatten()
            .find_map(|one| ScriptSources::new(&[one]).ok());
        Self::parse_script(bytes.as_bytes(), &sources.unwrap_or_default())
    }

    /// The proposal as a module writes it, without what is so anyway. That of HTML has what cleaning
    /// gave.
    #[must_use]
    pub fn to_json(&self) -> Json {
        match self {
            Self::Detour(Detour::Status(status)) => json!({"status": status.get()}),
            Self::Detour(Detour::Redirect { to, permanent }) => {
                let permanent = permanent.then_some(("permanent", Json::Bool(true)));
                let to = ("redirect", Json::from(to.as_str()));
                insertion::object(std::iter::once(to).chain(permanent))
            }
            Self::Header(header) => json!({"header": [header.name(), header.value()]}),
            Self::Insertion(insertion) => insertion.to_json(),
            Self::Menu(menu) => menu.to_json(),
            Self::Widget(widget) => widget.to_json(),
        }
    }

    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> ProposalKind {
        match self {
            Self::Detour(Detour::Status(_)) => ProposalKind::Status,
            Self::Detour(Detour::Redirect { .. }) => ProposalKind::Redirect,
            Self::Header(_) => ProposalKind::Header,
            Self::Insertion(insertion) => insertion.kind(),
            Self::Menu(_) => ProposalKind::Menu,
            Self::Widget(_) => ProposalKind::Widget,
        }
    }

    /// Its kind, and which header, place, location, or widget it is for: what may be told of it without its values.
    #[must_use]
    pub fn label(&self) -> String {
        let kind = self.kind().as_str();
        match self {
            Self::Detour(_) => kind.to_owned(),
            Self::Header(header) => format!("{kind} {}", header.name()),
            Self::Insertion(insertion) => format!("{kind} {}", insertion.place().as_str()),
            Self::Menu(menu) => format!("{kind} {}", menu.location()),
            Self::Widget(widget) => format!("{kind} {}", widget.name()),
        }
    }
}

impl Insertion {
    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> ProposalKind {
        match self.inserted() {
            Inserted::Meta { .. } => ProposalKind::Meta,
            Inserted::Link { .. } => ProposalKind::Link,
            Inserted::Html(_) => ProposalKind::Html,
            Inserted::Element(_) => ProposalKind::Element,
            Inserted::Script { .. } => ProposalKind::Script,
        }
    }
}

/// The fields of a proposal.
fn fields(bytes: &[u8]) -> Result<Map<String, Json>, ProposalRefusal> {
    if bytes.len() > ProposalLimits::BYTES {
        return Err(ProposalRefusal::TooLarge);
    }
    match serde_json::from_slice(bytes) {
        Ok(Json::Object(fields)) => Ok(fields),
        _ => Err(ProposalRefusal::Malformed),
    }
}

/// Refuses what is possible only before the page is made.
const fn in_time(rules: &ProposalRules<'_>) -> Result<(), ProposalRefusal> {
    if rules.made {
        Err(ProposalRefusal::TooLate)
    } else {
        Ok(())
    }
}

/// Whether `to` is an address of the site that visitors do not come from, however it is written.
fn is_another(to: &str, rules: &ProposalRules<'_>) -> bool {
    RequestPath::parse(to, rules.base).is_ok_and(|to| {
        RequestPath::parse(rules.path, rules.base).map_or(true, |from| from.key() != to.key())
    })
}

// What follows is not generic, so it is made once whatever cleans the HTML.

/// The status that is written as `value`.
fn status(
    value: &Json,
    others: &Map<String, Json>,
    rules: &ProposalRules<'_>,
) -> Result<Proposal, ProposalRefusal> {
    let number = value.as_u64().filter(|_| others.is_empty());
    let number = number.ok_or(ProposalRefusal::Malformed)?;
    in_time(rules)?;
    u16::try_from(number)
        .ok()
        .and_then(ErrorStatus::new)
        .map(|status| Proposal::Detour(Detour::Status(status)))
        .ok_or(ProposalRefusal::Status)
}

/// The redirect to the address that is written as `value`.
fn redirect(
    value: &Json,
    mut others: Map<String, Json>,
    rules: &ProposalRules<'_>,
) -> Result<Proposal, ProposalRefusal> {
    let permanent = others.remove("permanent").unwrap_or(Json::Bool(false));
    let (Some(to), Some(permanent), true) =
        (value.as_str(), permanent.as_bool(), others.is_empty())
    else {
        return Err(ProposalRefusal::Malformed);
    };
    in_time(rules)?;
    let to = SitePath::new(to)
        .filter(|to| is_another(to.as_str(), rules))
        .ok_or(ProposalRefusal::Address)?;
    Ok(Proposal::Detour(Detour::Redirect { to, permanent }))
}

/// The header whose name and value are the list `value`.
fn header(value: &Json, others: &Map<String, Json>) -> Result<Proposal, ProposalRefusal> {
    let parts: Option<Vec<&str>> = value
        .as_array()
        .filter(|_| others.is_empty())
        .and_then(|parts| parts.iter().map(Json::as_str).collect());
    match parts.as_deref() {
        Some([name, value]) => AddedHeader::new(name, value).map(Proposal::Header),
        _ => Err(ProposalRefusal::Malformed),
    }
}

/// The entry for the menu at the location `value`.
fn menu(
    value: &Json,
    others: Map<String, Json>,
    rules: &ProposalRules<'_>,
) -> Result<Proposal, ProposalRefusal> {
    let read = menu::parse(value, others, rules.base);
    if read != Err(ProposalRefusal::Malformed) {
        in_time(rules)?;
    }
    read.map(Proposal::Menu)
}

/// What the widget `value` shows, whose HTML is not cleaned yet.
fn widget(
    value: &Json,
    others: Map<String, Json>,
    rules: &ProposalRules<'_>,
) -> Result<widget::Written, ProposalRefusal> {
    let read = widget::parse(value, others, rules.base);
    if !matches!(read, Err(ProposalRefusal::Malformed)) {
        in_time(rules)?;
    }
    read
}
