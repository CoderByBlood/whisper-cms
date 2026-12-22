//! What a plugin may add to a page, and where (research R3, R4, R7).

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};

use super::script::{self, Loading};
use super::{ProposalLimits, ProposalRefusal, ScriptSources};
use crate::address::MAX_REQUEST;
use crate::configuration::BaseAddress;
use crate::html::AddressUse;
use crate::theme::PageKind;

/// The relations of links that a plugin may add. None of them loads anything.
pub(super) const RELATIONS: [&str; 10] = [
    "alternate",
    "author",
    "canonical",
    "help",
    "license",
    "me",
    "next",
    "prev",
    "search",
    "webmention",
];

/// The names of `meta` that decide about privacy or appearance, which are the theme's.
const KEPT_NAMES: [&str; 4] = ["color-scheme", "referrer", "theme-color", "viewport"];

/// The most characters of a name of `meta`.
const NAME: usize = 100;

/// The most page kinds of a condition.
const KINDS: usize = 20;

/// Where in a page something is inserted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// After `<head>`.
    HeadStart,
    /// Before `</head>`.
    HeadEnd,
    /// After `<body>`.
    BodyStart,
    /// Before `</body>`.
    BodyEnd,
}

impl Place {
    /// Every place, in the order of a page.
    pub const ALL: &'static [Self] = &[
        Self::HeadStart,
        Self::HeadEnd,
        Self::BodyStart,
        Self::BodyEnd,
    ];

    /// Its name in proposals.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HeadStart => "head-start",
            Self::HeadEnd => "head-end",
            Self::BodyStart => "body-start",
            Self::BodyEnd => "body-end",
        }
    }

    /// Whether it is in the head.
    #[must_use]
    pub const fn is_in_head(self) -> bool {
        matches!(self, Self::HeadStart | Self::HeadEnd)
    }
}

/// What is inserted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inserted {
    /// A `meta` entry.
    Meta {
        /// Whether it has a `property` and no `name`.
        property: bool,
        /// The name.
        name: String,
        /// What it says.
        content: String,
    },
    /// A `link` entry.
    Link {
        /// The relation.
        relation: &'static str,
        /// The address.
        href: String,
        /// `hreflang`, `title`, and `type`, as far as they are given.
        more: BTreeMap<&'static str, String>,
    },
    /// HTML that is whole by itself.
    Html(String),
    /// A script.
    Script {
        /// Its address.
        address: String,
        /// When it runs.
        loading: Loading,
        /// The digest that it must have.
        integrity: Option<String>,
        /// Its `data-` attributes, without the prefix.
        data: BTreeMap<String, String>,
    },
}

/// Which pages an insertion is for; every one unless it says otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Condition {
    kinds: Vec<PageKind>,
    path: Option<String>,
}

/// Something to add to a page at a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    place: Place,
    inserted: Inserted,
    condition: Condition,
    html: String,
}

impl Insertion {
    /// Where it belongs.
    #[must_use]
    pub const fn place(&self) -> Place {
        self.place
    }

    /// What it is.
    #[must_use]
    pub const fn inserted(&self) -> &Inserted {
        &self.inserted
    }

    /// What the page gets, whole by itself.
    #[must_use]
    pub fn html(&self) -> &str {
        &self.html
    }

    /// Whether it is for a page of `kind`, which an address of the theme's own does not have, that
    /// was asked for at `path`.
    #[must_use]
    pub fn applies(&self, kind: Option<&PageKind>, path: &str) -> bool {
        let Condition { kinds, path: start } = &self.condition;
        (kinds.is_empty() || kind.is_some_and(|kind| kinds.contains(kind)))
            && start.as_ref().is_none_or(|start| path.starts_with(start))
    }

    /// The insertion as a module writes it.
    pub(super) fn to_json(&self) -> Json {
        let text = |text: &str| Json::from(text);
        let (name, value, more) = match &self.inserted {
            Inserted::Meta {
                property,
                name,
                content,
            } => {
                let key = if *property { "property" } else { "name" };
                let entry = [(key, text(name)), ("content", text(content))];
                ("meta", object(entry), Vec::new())
            }
            Inserted::Link {
                relation,
                href,
                more,
            } => {
                let entry = [("rel", text(relation)), ("href", text(href))];
                let more = more.iter().map(|(name, value)| (*name, text(value)));
                ("link", object(entry.into_iter().chain(more)), Vec::new())
            }
            Inserted::Html(html) => ("html", text(html), Vec::new()),
            Inserted::Script {
                address,
                loading,
                integrity,
                data,
            } => {
                let loading = (*loading != Loading::Defer).then(|| text(loading.as_str()));
                let more = [
                    ("load", loading),
                    ("integrity", integrity.as_deref().map(text)),
                    ("data", (!data.is_empty()).then(|| json!(data))),
                ];
                ("script", text(address), more.into())
            }
        };
        let kinds = self.condition.kinds.iter().map(ToString::to_string);
        let kinds = (!self.condition.kinds.is_empty()).then(|| kinds.collect::<Json>());
        let path = self.condition.path.as_deref().map(text);
        let when = [("kinds", kinds), ("path", path)];
        let when = object(given(when));
        let when = (when != json!({})).then_some(when);
        let own = [("insert", text(self.place.as_str())), (name, value)];
        let more = more.into_iter().chain([("when", when)]);
        object(own.into_iter().chain(given(more)))
    }
}

/// An object of JSON with `fields`.
pub(super) fn object<'a>(fields: impl IntoIterator<Item = (&'a str, Json)>) -> Json {
    let fields = fields.into_iter();
    fields
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// The fields that have a value.
fn given<'a>(
    fields: impl IntoIterator<Item = (&'a str, Option<Json>)>,
) -> impl Iterator<Item = (&'a str, Json)> {
    let fields = fields.into_iter();
    fields.filter_map(|(name, value)| value.map(|value| (name, value)))
}

/// Reads an insertion at `place`, with its other `fields`.
pub(super) fn parse(
    place: &Json,
    mut fields: Map<String, Json>,
    base: &BaseAddress,
    clean: impl FnOnce(&str) -> Option<String>,
) -> Result<Insertion, ProposalRefusal> {
    let condition = condition(fields.remove("when"), base.path())?;
    let mut fields = fields.into_iter();
    let (Some(place), Some((name, value)), None) = (place.as_str(), fields.next(), fields.next())
    else {
        return Err(ProposalRefusal::Malformed);
    };
    let place = at(place);
    match name.as_str() {
        "meta" => {
            let meta = meta(value)?;
            finished(place?, true, meta, condition)
        }
        "link" => {
            let link = link(value)?;
            finished(place?, true, link, condition)
        }
        "html" => {
            let html = value.as_str().ok_or(ProposalRefusal::Malformed)?;
            let place = place?;
            if place.is_in_head() {
                Err(ProposalRefusal::Place)
            } else if html.is_empty() {
                Err(ProposalRefusal::Value)
            } else if html.len() > ProposalLimits::INSERTION {
                Err(ProposalRefusal::TooLarge)
            } else {
                let html = clean(html).ok_or(ProposalRefusal::Markup)?;
                // Cleaning repeats formatting that is never closed, and escapes text.
                if html.len() > ProposalLimits::INSERTION {
                    return Err(ProposalRefusal::TooLarge);
                }
                finished(place, false, Inserted::Html(html), condition)
            }
        }
        _ => Err(ProposalRefusal::Malformed),
    }
}

/// Reads a script, which may be at every place.
pub(super) fn parse_script(
    mut fields: Map<String, Json>,
    sources: &ScriptSources,
) -> Result<Insertion, ProposalRefusal> {
    let place = fields.remove("insert");
    let place = place.as_ref().and_then(Json::as_str);
    let place = at(place.ok_or(ProposalRefusal::Malformed)?);
    let condition = condition(fields.remove("when"), "/")?;
    let script = script::parse(fields, sources)?;
    let place = place?;
    finished(place, place.is_in_head(), script, condition)
}

/// The place named `name`.
fn at(name: &str) -> Result<Place, ProposalRefusal> {
    let mut places = Place::ALL.iter().copied();
    places
        .find(|place| place.as_str() == name)
        .ok_or(ProposalRefusal::Place)
}

/// The insertion of `inserted`, if it belongs in the head as `place` does, or not, and fits.
fn finished(
    place: Place,
    in_head: bool,
    inserted: Inserted,
    condition: Condition,
) -> Result<Insertion, ProposalRefusal> {
    let html = written(&inserted);
    if place.is_in_head() != in_head {
        Err(ProposalRefusal::Place)
    } else if html.len() > ProposalLimits::INSERTION {
        Err(ProposalRefusal::TooLarge)
    } else {
        Ok(Insertion {
            place,
            inserted,
            condition,
            html,
        })
    }
}

/// Reads for which pages an insertion is, on a site whose path begins with `base`.
fn condition(json: Option<Json>, base: &str) -> Result<Condition, ProposalRefusal> {
    let mut fields = match json {
        None => return Ok(Condition::default()),
        Some(Json::Object(fields)) => fields,
        Some(_) => return Err(ProposalRefusal::Malformed),
    };
    let kinds = match fields.remove("kinds") {
        None => Vec::new(),
        Some(kinds) => {
            let kinds: Option<Vec<&str>> = kinds
                .as_array()
                .and_then(|kinds| kinds.iter().map(Json::as_str).collect());
            let kinds = kinds.ok_or(ProposalRefusal::Malformed)?;
            Some(kinds)
                .filter(|kinds| (1..=KINDS).contains(&kinds.len()))
                .and_then(|kinds| kinds.into_iter().map(PageKind::parse).collect())
                .ok_or(ProposalRefusal::Value)?
        }
    };
    let path = match fields.remove("path") {
        None => None,
        Some(Json::String(path)) => {
            let good = path.starts_with(base)
                && path.len() <= MAX_REQUEST
                && path.bytes().all(|byte| byte.is_ascii_graphic());
            Some(good.then_some(path).ok_or(ProposalRefusal::Value)?)
        }
        Some(_) => return Err(ProposalRefusal::Malformed),
    };
    if fields.is_empty() {
        Ok(Condition { kinds, path })
    } else {
        Err(ProposalRefusal::Malformed)
    }
}

/// The fields of `json`, each of which has to be text.
pub(super) fn texts(json: Json) -> Result<BTreeMap<String, String>, ProposalRefusal> {
    let Json::Object(fields) = json else {
        return Err(ProposalRefusal::Malformed);
    };
    fields
        .into_iter()
        .map(|(name, value)| match value {
            Json::String(text) => Ok((name, text)),
            _ => Err(ProposalRefusal::Malformed),
        })
        .collect()
}

/// Whether `text` has no control characters, line breaks included.
pub(super) fn is_line(text: &str) -> bool {
    !text.contains(char::is_control)
}

fn meta(json: Json) -> Result<Inserted, ProposalRefusal> {
    let mut fields = texts(json)?;
    let content = fields.remove("content");
    let named = (fields.remove("name"), fields.remove("property"));
    let (property, name) = match named {
        (Some(name), None) => (false, name),
        (None, Some(name)) => (true, name),
        _ => return Err(ProposalRefusal::Malformed),
    };
    let content = content
        .filter(|_| fields.is_empty())
        .ok_or(ProposalRefusal::Malformed)?;
    let good = (1..=NAME).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_:.".contains(&byte));
    if KEPT_NAMES.iter().any(|one| one.eq_ignore_ascii_case(&name)) {
        Err(ProposalRefusal::Entry)
    } else if good && is_line(&content) {
        Ok(Inserted::Meta {
            property,
            name,
            content,
        })
    } else {
        Err(ProposalRefusal::Value)
    }
}

fn link(json: Json) -> Result<Inserted, ProposalRefusal> {
    let mut fields = texts(json)?;
    let (Some(relation), Some(href)) = (fields.remove("rel"), fields.remove("href")) else {
        return Err(ProposalRefusal::Malformed);
    };
    let more: BTreeMap<_, _> = ["hreflang", "title", "type"]
        .into_iter()
        .filter_map(|name| fields.remove(name).map(|value| (name, value)))
        .collect();
    if !fields.is_empty() {
        return Err(ProposalRefusal::Malformed);
    }
    let relation = RELATIONS
        .into_iter()
        .find(|one| one.eq_ignore_ascii_case(&relation))
        .ok_or(ProposalRefusal::Entry)?;
    let good = !href.starts_with('#')
        && AddressUse::Link.accepts(&href)
        && more.values().all(|value| is_line(value));
    good.then_some(Inserted::Link {
        relation,
        href,
        more,
    })
    .ok_or(ProposalRefusal::Value)
}

/// `text` as the value of an attribute in quotation marks.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// What a page gets.
fn written(inserted: &Inserted) -> String {
    let attribute = |name: &str, value: &str| format!(" {name}=\"{}\"", escaped(value));
    match inserted {
        Inserted::Meta {
            property,
            name,
            content,
        } => {
            let key = if *property { "property" } else { "name" };
            let (name, content) = (attribute(key, name), attribute("content", content));
            format!("<meta{name}{content}>")
        }
        Inserted::Link {
            relation,
            href,
            more,
        } => {
            let more: String = more
                .iter()
                .map(|(name, value)| attribute(name, value))
                .collect();
            let (relation, href) = (attribute("rel", relation), attribute("href", href));
            format!("<link{relation}{href}{more}>")
        }
        Inserted::Html(html) => html.clone(),
        Inserted::Script {
            address,
            loading,
            integrity,
            data,
        } => {
            let source = attribute("src", address);
            let loading = loading.attribute();
            let integrity = integrity.as_ref().map(|digest| {
                attribute("integrity", digest) + &attribute("crossorigin", "anonymous")
            });
            let data: String = data
                .iter()
                .map(|(name, value)| attribute(&format!("data-{name}"), value))
                .collect();
            let integrity = integrity.unwrap_or_default();
            format!("<script{source} {loading}{integrity}{data}></script>")
        }
    }
}
