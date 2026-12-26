//! What the handler of a route answers, checked (contracts/host-interface.md *An answer*).

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

use super::PageHeader;
use crate::template::{Decimal, TemplateName, Value};

/// The most that an answer may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnswerLimits;

impl AnswerLimits {
    /// Its bytes.
    pub const BYTES: usize = 1 << 20;
    /// How deep the values of its context may be nested.
    pub const DEPTH: usize = 32;
    /// Its headers.
    pub const HEADERS: usize = 20;
    /// The bytes of its headers together, names and values.
    pub const HEADER_BYTES: usize = 8 << 10;
}

/// Why a header is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum HeaderProblem {
    /// It is none of those that may be set.
    #[error("it is not one that may be set")]
    Name,
    /// Its value is empty, too long, or has something other than visible ASCII characters and
    /// single spaces inside.
    #[error("its value must be 1 to 4096 visible ASCII characters and spaces")]
    Value,
    /// `Cache-Control` has a directive that is not known, or one without or with a number that
    /// should be otherwise.
    #[error("`Cache-Control` has a directive that is not known")]
    Directive,
    /// It is there already, and may be there once.
    #[error("it may be given only once")]
    Repeated,
}

/// Why an answer is refused. It never holds a value of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum AnswerProblem {
    /// There is none.
    #[error("the handler gave no answer")]
    Missing,
    /// It has more than [`AnswerLimits::BYTES`].
    #[error("the answer is larger than 1 MiB")]
    TooLarge,
    /// It is not an object of JSON.
    #[error("the answer is not an object of JSON")]
    NotJson,
    /// It has a field that answers do not have, or fields of a page and of a redirect.
    #[error("the answer has a field that it may not have")]
    UnknownField,
    /// It has neither a template, nor asks for one, nor is a redirect.
    #[error("the answer has none of `template`, `hierarchy`, and `redirect`")]
    Neither,
    /// One of its fields is not what it has to be.
    #[error("`{field}` of the answer must be {expected}")]
    Field {
        /// The field.
        field: &'static str,
        /// What it has to be.
        expected: &'static str,
    },
    /// One of its headers is refused.
    #[error("header {position} of the answer is refused: {problem}")]
    Header {
        /// Its position, from 1.
        position: usize,
        /// Why.
        problem: HeaderProblem,
    },
    /// Its headers are more than [`AnswerLimits::HEADERS`] or [`AnswerLimits::HEADER_BYTES`].
    #[error("the answer has more than 20 headers, or more than 8 KiB of them")]
    TooManyHeaders,
    /// Values of its context are nested deeper than [`AnswerLimits::DEPTH`].
    #[error("the context is nested deeper than 32 levels")]
    TooDeep,
    /// A name in its context begins with `$`, and is not `$value` alone with a path.
    #[error(
        "a name in the context begins with `$`, which only `$value` may, alone and with a path"
    )]
    Dollar,
    /// A path names a lookup that the handler did not make.
    #[error("the context refers to a lookup that was not made")]
    NoLookup,
    /// A feed is answered with a template of HTML.
    #[error("a feed needs a template whose name ends in `.xml`")]
    FeedTemplate,
    /// A page is answered with a template of XML.
    #[error("a template whose name ends in `.xml` makes a feed, and this route answers with pages")]
    PageTemplate,
    /// It leaves the choice of the template to the host, and the manifest does not say that it may.
    #[error(
        "the answer has `hierarchy`, and the manifest has no `hierarchy = true` in `[templates]`"
    )]
    NoHierarchy,
    /// It leaves the choice of the template to the host for a feed, or for an address of the theme's own.
    #[error(
        "only a page of the site has a template hierarchy, and no feed or address of the theme's own"
    )]
    NoStep,
    /// No template of the theme fits the page.
    #[error("no-template: the theme has none of the templates that fit the page, not even `index`")]
    NoTemplate,
    /// A redirect leads to an address that is not below the site's base address.
    #[error("the redirect leads away from the site")]
    Elsewhere,
}

/// The status of a page: 200 to 203, or 400 to 599.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageStatus(u16);

impl PageStatus {
    /// Checks a status.
    ///
    /// ```
    /// use domain::theme::PageStatus;
    ///
    /// assert_eq!(PageStatus::new(404).map(|status| status.get()), Some(404));
    /// assert_eq!(PageStatus::new(301), None);
    /// ```
    #[must_use]
    pub const fn new(status: u16) -> Option<Self> {
        match status {
            200..=203 | 400..=599 => Some(Self(status)),
            _ => None,
        }
    }

    /// The status.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// An address on the site's host, with a query if it has one: visible ASCII that begins with one
/// `/`, so that a browser cannot take it for another site's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SitePath(String);

impl SitePath {
    /// Checks an address.
    ///
    /// ```
    /// use domain::theme::SitePath;
    ///
    /// assert!(SitePath::new("/search/?q=boats").is_some());
    /// assert!(SitePath::new("//example.org/").is_none());
    /// ```
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let good = text.starts_with('/')
            && !text.starts_with("//")
            && text.len() <= crate::address::MAX_REQUEST
            && text.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
        good.then(|| Self(text.to_owned()))
    }

    /// The address.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a value that the host gave is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueRoot {
    /// In what was found at the address.
    Found,
    /// In the answer of a lookup, counted from 0. It is written from 1.
    Lookup(usize),
}

/// The name of a value that the host gave, such as `found.item.body` or `lookup.1.items.0`: a root,
/// then fields and positions, at most [`ValuePath::PARTS`] parts altogether.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ValuePath {
    root: ValueRoot,
    parts: Vec<String>,
}

impl ValuePath {
    /// The most parts of a path.
    pub const PARTS: usize = 16;

    /// Reads a path.
    ///
    /// ```
    /// use domain::theme::{ValuePath, ValueRoot};
    ///
    /// assert_eq!(ValuePath::parse("lookup.2.items").map(|path| path.root()), Some(ValueRoot::Lookup(1)));
    /// assert_eq!(ValuePath::parse("request.path"), None);
    /// ```
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('.').take(Self::PARTS + 1).collect();
        if parts.len() > Self::PARTS || parts.iter().any(|part| part.is_empty()) {
            return None;
        }
        let (root, rest) = match parts.as_slice() {
            ["found", rest @ ..] => (ValueRoot::Found, rest),
            ["lookup", number, rest @ ..] => {
                let number: usize = number.parse().ok()?;
                (ValueRoot::Lookup(number.checked_sub(1)?), rest)
            }
            _ => return None,
        };
        Some(Self {
            root,
            parts: rest.iter().map(|part| (*part).to_owned()).collect(),
        })
    }

    /// Where it begins.
    #[must_use]
    pub const fn root(&self) -> ValueRoot {
        self.root
    }

    /// The value at this path in `found` and `lookups`; `None` inside when the host's value has
    /// nothing there, as a post without an image has none.
    fn resolve(
        &self,
        found: &Value,
        lookups: &[Option<Value>],
    ) -> Result<Option<Value>, AnswerProblem> {
        let root = match self.root {
            ValueRoot::Found => Some(found),
            ValueRoot::Lookup(number) => {
                let lookup = lookups.get(number).ok_or(AnswerProblem::NoLookup)?;
                lookup.as_ref()
            }
        };
        let mut parts = self.parts.iter();
        let inner = root.and_then(|root| parts.try_fold(root, |value, part| value.part(part)));
        Ok(inner.cloned())
    }
}

/// A value of an answer's context.
#[derive(Clone, Debug, PartialEq)]
pub enum ContextValue {
    /// Nothing: a template sees it as missing.
    Null,
    /// Text, which is escaped wherever a template shows it.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction, or one that no `i64` can hold.
    Decimal(Decimal),
    /// True or false.
    Bool(bool),
    /// Values in order.
    List(Vec<ContextValue>),
    /// Named values.
    Fields(BTreeMap<String, ContextValue>),
    /// The host's own value of this name.
    Value(ValuePath),
}

impl ContextValue {
    /// Reads a value that is `depth` levels deep.
    fn read(json: Json, depth: usize) -> Result<Self, AnswerProblem> {
        if depth > AnswerLimits::DEPTH {
            return Err(AnswerProblem::TooDeep);
        }
        Ok(match json {
            Json::Null => Self::Null,
            Json::Bool(truth) => Self::Bool(truth),
            Json::String(text) => Self::Text(text),
            Json::Number(number) => number.as_i64().map_or_else(
                // A number of JSON is finite.
                || {
                    let number = Decimal::new(number.as_f64().unwrap_or_default());
                    number.map_or(Self::Null, Self::Decimal)
                },
                Self::Integer,
            ),
            Json::Array(items) => Self::List(
                items
                    .into_iter()
                    .map(|item| Self::read(item, depth + 1))
                    .collect::<Result<_, _>>()?,
            ),
            Json::Object(fields) => return Self::read_fields(fields, depth),
        })
    }

    /// Reads named values, or the name of a value of the host.
    fn read_fields(fields: Map<String, Json>, depth: usize) -> Result<Self, AnswerProblem> {
        if let Some(path) = fields.get("$value") {
            return path
                .as_str()
                .filter(|_| fields.len() == 1)
                .and_then(ValuePath::parse)
                .map(Self::Value)
                .ok_or(AnswerProblem::Dollar);
        }
        if fields.keys().any(|name| name.starts_with('$')) {
            return Err(AnswerProblem::Dollar);
        }
        fields
            .into_iter()
            .map(|(name, value)| Self::read(value, depth + 1).map(|value| (name, value)))
            .collect::<Result<_, _>>()
            .map(Self::Fields)
    }

    /// The value for a template, with those of the host in their places: `found` is what was found,
    /// and `lookups` what each lookup gave, if anything. What is missing is left out of its list or fields, and
    /// is `None` here.
    ///
    /// # Errors
    ///
    /// [`AnswerProblem::NoLookup`].
    pub fn resolve(
        &self,
        found: &Value,
        lookups: &[Option<Value>],
    ) -> Result<Option<Value>, AnswerProblem> {
        Ok(match self {
            Self::Null => None,
            Self::Text(text) => Some(Value::text(text)),
            Self::Integer(number) => Some(Value::Integer(*number)),
            Self::Decimal(number) => Some(Value::Decimal(*number)),
            Self::Bool(truth) => Some(Value::Bool(*truth)),
            Self::List(items) => {
                let items: Vec<Option<Value>> = items
                    .iter()
                    .map(|item| item.resolve(found, lookups))
                    .collect::<Result<_, _>>()?;
                Some(Value::list(items.into_iter().flatten()))
            }
            Self::Fields(fields) => Some(Value::fields(resolve_fields(fields, found, lookups)?)),
            Self::Value(path) => path.resolve(found, lookups)?,
        })
    }
}

/// `fields` for a template, as [`ContextValue::resolve`] gives them.
///
/// # Errors
///
/// [`AnswerProblem::NoLookup`].
fn resolve_fields<'a>(
    fields: &'a BTreeMap<String, ContextValue>,
    found: &Value,
    lookups: &[Option<Value>],
) -> Result<Vec<(&'a str, Value)>, AnswerProblem> {
    let resolved: Vec<(&str, Option<Value>)> = fields
        .iter()
        .map(|(name, value)| {
            value
                .resolve(found, lookups)
                .map(|value| (name.as_str(), value))
        })
        .collect::<Result<_, _>>()?;
    Ok(resolved
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
        .collect())
}

/// Which template a page is rendered from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The one that the handler names.
    Named(TemplateName),
    /// The most specific one of the theme that fits the page (specs/032-default-theme).
    Hierarchy,
}

/// What the handler of a route answers.
#[derive(Clone, Debug, PartialEq)]
pub enum ThemeAnswer {
    /// A page.
    Page {
        /// Its status, when it is not that of its kind.
        status: Option<PageStatus>,
        /// The headers that the theme sets, at most one of a name that may be there once.
        headers: Vec<PageHeader>,
        /// The template that it is rendered from.
        template: Choice,
        /// What the template is rendered with.
        context: BTreeMap<String, ContextValue>,
    },
    /// Another address to ask at.
    Redirect {
        /// The address.
        to: SitePath,
        /// Whether it is for good.
        permanent: bool,
    },
}

impl ThemeAnswer {
    /// Reads the answer that a module gave, of which nothing is to be trusted.
    ///
    /// ```
    /// use domain::theme::{AnswerProblem, ThemeAnswer};
    ///
    /// let page = br#"{"template":"post","context":{"post":{"$value":"found.item"}},"status":200}"#;
    /// assert!(matches!(ThemeAnswer::parse(page), Ok(ThemeAnswer::Page { .. })));
    /// let cookie = br#"{"template":"post","headers":[["set-cookie","a=b"]]}"#;
    /// assert!(matches!(ThemeAnswer::parse(cookie), Err(AnswerProblem::Header { position: 1, .. })));
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`AnswerProblem`].
    pub fn parse(bytes: &[u8]) -> Result<Self, AnswerProblem> {
        if bytes.len() > AnswerLimits::BYTES {
            return Err(AnswerProblem::TooLarge);
        }
        let Ok(Json::Object(mut fields)) = serde_json::from_slice(bytes) else {
            return Err(AnswerProblem::NotJson);
        };
        let template = fields.remove("template").map(|json| named(&json));
        let hierarchy = fields.remove("hierarchy").map(|json| hierarchy(&json));
        let answer = match (template, hierarchy, fields.remove("redirect")) {
            (Some(choice), None, None) | (None, Some(choice), None) => page(choice?, &mut fields)?,
            (None, None, Some(redirect)) => {
                let to = redirect.as_str().and_then(SitePath::new);
                Self::Redirect {
                    to: to.ok_or(AnswerProblem::Field {
                        field: "redirect",
                        expected: "an address on the site that begins with `/`",
                    })?,
                    permanent: take(&mut fields, "permanent", "true or false", |json| {
                        json.as_bool()
                    })?
                    .unwrap_or(false),
                }
            }
            (None, None, None) => return Err(AnswerProblem::Neither),
            _ => return Err(AnswerProblem::UnknownField),
        };
        if fields.is_empty() {
            Ok(answer)
        } else {
            Err(AnswerProblem::UnknownField)
        }
    }

    /// The context of a page for its template: with the values of the host in their places, and with
    /// `site`, the theme's `settings`, if it may read them, and the `menus` of its locations, if it has any,
    /// unless the handler gave a value of that name.
    /// That of a redirect is empty.
    ///
    /// # Errors
    ///
    /// [`AnswerProblem::NoLookup`].
    pub fn context(
        &self,
        found: &Value,
        lookups: &[Option<Value>],
        site: &Value,
        settings: Option<&Value>,
        menus: Option<Value>,
    ) -> Result<Value, AnswerProblem> {
        let Self::Page { context, .. } = self else {
            return Ok(Value::fields([]));
        };
        resolve_fields(context, found, lookups).map(|own| {
            let site = std::iter::once(("site", site.clone()));
            let settings = settings.map(|settings| ("settings", settings.clone()));
            let menus = menus.map(|menus| ("menus", menus));
            Value::fields(site.chain(settings).chain(menus).chain(own))
        })
    }
}

/// The field `name` of `fields` if it is there, as `read` reads it.
fn take<T>(
    fields: &mut Map<String, Json>,
    field: &'static str,
    expected: &'static str,
    read: impl FnOnce(&Json) -> Option<T>,
) -> Result<Option<T>, AnswerProblem> {
    fields
        .remove(field)
        .map(|json| read(&json).ok_or(AnswerProblem::Field { field, expected }))
        .transpose()
}

/// The template that `json` names.
fn named(json: &Json) -> Result<Choice, AnswerProblem> {
    json.as_str()
        .and_then(|name| TemplateName::new(name).ok())
        .map(Choice::Named)
        .ok_or(AnswerProblem::Field {
            field: "template",
            expected: "the name of a template",
        })
}

/// The choice of the host, which `json` asks for if it is `true`.
fn hierarchy(json: &Json) -> Result<Choice, AnswerProblem> {
    let asks = json.as_bool() == Some(true);
    asks.then_some(Choice::Hierarchy)
        .ok_or(AnswerProblem::Field {
            field: "hierarchy",
            expected: "`true`",
        })
}

/// Reads the answer that is a page of `template`, with the other `fields`.
fn page(template: Choice, fields: &mut Map<String, Json>) -> Result<ThemeAnswer, AnswerProblem> {
    let status = take(fields, "status", "200 to 203, or 400 to 599", |json| {
        json.as_u64()
            .and_then(|status| u16::try_from(status).ok())
            .and_then(PageStatus::new)
    })?;
    let headers = fields
        .remove("headers")
        .map_or(Ok(Vec::new()), |json| headers(&json))?;
    let context = match fields
        .remove("context")
        .map(|json| ContextValue::read(json, 0))
    {
        None => BTreeMap::new(),
        Some(Ok(ContextValue::Fields(context))) => context,
        Some(Ok(_)) => {
            return Err(AnswerProblem::Field {
                field: "context",
                expected: "fields with names",
            });
        }
        Some(Err(problem)) => return Err(problem),
    };
    Ok(ThemeAnswer::Page {
        status,
        headers,
        template,
        context,
    })
}

/// Reads the headers of an answer: a list of pairs of a name and a value.
fn headers(json: &Json) -> Result<Vec<PageHeader>, AnswerProblem> {
    let wrong = AnswerProblem::Field {
        field: "headers",
        expected: "a list of pairs of a name and a value",
    };
    let pairs: Vec<(&str, &str)> = json
        .as_array()
        .and_then(|pairs| {
            pairs
                .iter()
                .map(|pair| match pair.as_array()?.as_slice() {
                    [name, value] => name.as_str().zip(value.as_str()),
                    _ => None,
                })
                .collect()
        })
        .ok_or(wrong)?;
    let bytes: usize = pairs
        .iter()
        .map(|(name, value)| name.len() + value.len())
        .sum();
    if pairs.len() > AnswerLimits::HEADERS || bytes > AnswerLimits::HEADER_BYTES {
        return Err(AnswerProblem::TooManyHeaders);
    }
    let mut headers: Vec<PageHeader> = Vec::new();
    for (at, (name, value)) in pairs.into_iter().enumerate() {
        let refused = |problem| AnswerProblem::Header {
            position: at + 1,
            problem,
        };
        let header = PageHeader::new(name, value).map_err(refused)?;
        let there = headers.iter().any(|one| one.name() == header.name());
        if there && !header.repeats() {
            return Err(refused(HeaderProblem::Repeated));
        }
        headers.push(header);
    }
    Ok(headers)
}
