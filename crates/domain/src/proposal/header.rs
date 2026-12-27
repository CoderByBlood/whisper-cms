//! The headers that a plugin may add (research R9).

use super::ProposalRefusal;
use super::insertion::RELATIONS;
use crate::html::AddressUse;
use crate::theme::{HeaderProblem, PageHeader};

/// What becomes of a header when the page has one of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Joining {
    /// Both are sent.
    Beside,
    /// It takes the place of what WhisperCMS sends when the theme says nothing; the theme's stays.
    Fallback,
    /// The one that is there stays.
    Once,
}

/// The directives of a content policy. None of them sends a report to anyone.
const DIRECTIVES: [&str; 23] = [
    "base-uri",
    "child-src",
    "connect-src",
    "default-src",
    "font-src",
    "form-action",
    "frame-ancestors",
    "frame-src",
    "img-src",
    "manifest-src",
    "media-src",
    "object-src",
    "require-trusted-types-for",
    "sandbox",
    "script-src",
    "script-src-attr",
    "script-src-elem",
    "style-src",
    "style-src-attr",
    "style-src-elem",
    "trusted-types",
    "upgrade-insecure-requests",
    "worker-src",
];

/// The relations of a `Link` header beside [`RELATIONS`]: each only fetches, or prepares to.
const HINTS: [&str; 4] = ["dns-prefetch", "preconnect", "prefetch", "preload"];

/// The parameters of a `Link` header.
const PARAMETERS: [&str; 9] = [
    "as",
    "crossorigin",
    "fetchpriority",
    "hreflang",
    "integrity",
    "media",
    "rel",
    "title",
    "type",
];

/// The policies for `Referer` that tell others no more than browsers do by themselves.
const REFERRER: [&str; 6] = [
    "no-referrer",
    "origin",
    "origin-when-cross-origin",
    "same-origin",
    "strict-origin",
    "strict-origin-when-cross-origin",
];

/// A header that a plugin adds: one that a theme may set, with a value that cannot weaken the page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AddedHeader(PageHeader);

impl AddedHeader {
    /// Checks a header. Its name may be in any case, and spaces around its value are left out.
    ///
    /// ```
    /// use domain::proposal::{AddedHeader, Joining, ProposalRefusal};
    ///
    /// let policy = AddedHeader::new("Content-Security-Policy", "img-src 'self'").unwrap();
    /// assert_eq!(policy.joining(), Joining::Beside);
    /// let reports = AddedHeader::new("Content-Security-Policy", "report-uri /x");
    /// assert_eq!(reports, Err(ProposalRefusal::Value));
    /// ```
    ///
    /// # Errors
    ///
    /// [`ProposalRefusal::Header`], [`ProposalRefusal::Value`], and [`ProposalRefusal::Entry`] for
    /// a link of another relation.
    pub fn new(name: &str, value: &str) -> Result<Self, ProposalRefusal> {
        let header = PageHeader::new(name, value.trim_matches(' ')).map_err(|problem| {
            if problem == HeaderProblem::Name {
                ProposalRefusal::Header
            } else {
                ProposalRefusal::Value
            }
        })?;
        let good = match header.name() {
            "content-security-policy" => is_policy(header.value()),
            "referrer-policy" => header
                .value()
                .split(',')
                .all(|one| listed(&REFERRER, one.trim())),
            "link" => {
                let relation = relation(header.value()).ok_or(ProposalRefusal::Value)?;
                if !listed(&HINTS, relation) && !listed(&RELATIONS, relation) {
                    return Err(ProposalRefusal::Entry);
                }
                true
            }
            _ => true,
        };
        good.then_some(Self(header)).ok_or(ProposalRefusal::Value)
    }

    /// The names of the headers that a plugin may add, in lower case and in order.
    pub fn names() -> impl Iterator<Item = &'static str> {
        PageHeader::names()
    }

    /// Its name, in lower case.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.0.name()
    }

    /// Its value.
    #[must_use]
    pub fn value(&self) -> &str {
        self.0.value()
    }

    /// Whether it says what the one address of the page is.
    #[must_use]
    pub fn is_canonical(&self) -> bool {
        self.name() == "link"
            && relation(self.value()).is_some_and(|one| one.eq_ignore_ascii_case("canonical"))
    }

    /// What becomes of it when the page has one of the same name.
    #[must_use]
    pub fn joining(&self) -> Joining {
        match self.name() {
            "content-security-policy" | "link" | "vary" => Joining::Beside,
            "cache-control" => Joining::Fallback,
            _ => Joining::Once,
        }
    }
}

/// Whether `list` has `text`, in any case.
fn listed(list: &[&str], text: &str) -> bool {
    list.iter().any(|one| one.eq_ignore_ascii_case(text))
}

/// Whether `value` is one content policy with only known directives. A comma would begin another.
fn is_policy(value: &str) -> bool {
    let mut directives = value
        .split(';')
        .filter_map(|one| one.split_ascii_whitespace().next())
        .peekable();
    !value.contains(',')
        && directives.peek().is_some()
        && directives.all(|name| listed(&DIRECTIVES, name))
}

/// The relation of the one link that `value` has; `None` when it is not written as one, or leads
/// where nothing may be loaded from. A comma would begin another link.
fn relation(value: &str) -> Option<&str> {
    let (address, rest) = value.strip_prefix('<')?.split_once('>')?;
    if value.contains(',') || address.contains(' ') || !AddressUse::Load.accepts(address) {
        return None;
    }
    let parameters = rest.trim_start().strip_prefix(';')?;
    let mut seen: Vec<String> = Vec::new();
    let mut relation = None;
    for parameter in parameters.split(';') {
        let (name, value) = parameter
            .split_once('=')
            .map_or((parameter, None), |(name, value)| (name, Some(value)));
        let name = name.trim().to_ascii_lowercase();
        let value = match value {
            Some(value) => Some(unquoted(value.trim())?),
            None => None,
        };
        let bare = value.is_none() && name != "crossorigin";
        if bare || !listed(&PARAMETERS, &name) || seen.contains(&name) {
            return None;
        }
        if name == "rel" {
            relation = value;
        }
        seen.push(name);
    }
    relation
}

/// What a parameter's value says: a word, or text in quotation marks.
fn unquoted(value: &str) -> Option<&str> {
    let quoted = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    match quoted {
        Some(text) => (!text.contains(['"', '\\'])).then_some(text),
        None => (!value.is_empty() && !value.contains(['"', ' ', '<', '>'])).then_some(value),
    }
}
