//! What the handler of an endpoint answers, checked, and as it is sent (contracts/http.md, *What a
//! plugin can answer*).

use std::fmt;

use serde_json::Value as Json;

use crate::address::RequestPath;
use crate::configuration::BaseAddress;
use crate::theme::header::check_value;
use crate::theme::{HeaderProblem, SitePath};

/// The most that an answer may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndpointAnswerLimits;

impl EndpointAnswerLimits {
    /// The bytes of its head, as JSON.
    pub const HEAD: usize = 16 << 10;
    /// The bytes of its content.
    pub const CONTENT: usize = 1 << 20;
}

/// The statuses that an endpoint may answer with content or without.
const STATUSES: [u16; 11] = [200, 201, 202, 400, 403, 404, 409, 410, 422, 429, 503];
/// The status that never has content.
const EMPTY: u16 = 204;
/// The statuses of redirects.
const REDIRECTS: [u16; 3] = [301, 302, 303];

/// The headers that every answer of an endpoint has, which no plugin can change.
pub const ENDPOINT_HEADERS: [(&str, &str); 3] = [
    ("x-content-type-options", "nosniff"),
    (
        "content-security-policy",
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox",
    ),
    ("referrer-policy", "no-referrer"),
];

/// The type of an answer's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentType {
    /// `text/plain`.
    Text,
    /// `text/csv`.
    Csv,
    /// `text/calendar`.
    Calendar,
    /// `application/json`.
    Json,
    /// `application/problem+json`.
    Problem,
    /// `application/feed+json`.
    JsonFeed,
    /// `application/rss+xml`.
    Rss,
    /// `application/atom+xml`.
    Atom,
    /// `image/svg+xml`.
    Svg,
    /// `image/png`.
    Png,
    /// `image/jpeg`.
    Jpeg,
    /// `image/gif`.
    Gif,
    /// `image/webp`.
    Webp,
    /// `image/avif`.
    Avif,
}

impl ContentType {
    /// Every type there is.
    pub const ALL: [Self; 14] = [
        Self::Text,
        Self::Csv,
        Self::Calendar,
        Self::Json,
        Self::Problem,
        Self::JsonFeed,
        Self::Rss,
        Self::Atom,
        Self::Svg,
        Self::Png,
        Self::Jpeg,
        Self::Gif,
        Self::Webp,
        Self::Avif,
    ];

    /// The type as a handler names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text/plain",
            Self::Csv => "text/csv",
            Self::Calendar => "text/calendar",
            Self::Json => "application/json",
            Self::Problem => "application/problem+json",
            Self::JsonFeed => "application/feed+json",
            Self::Rss => "application/rss+xml",
            Self::Atom => "application/atom+xml",
            Self::Svg => "image/svg+xml",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
        }
    }

    /// The type that a handler names `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }

    /// Whether it is text, which must be UTF-8.
    #[must_use]
    pub const fn is_text(self) -> bool {
        !matches!(
            self,
            Self::Png | Self::Jpeg | Self::Gif | Self::Webp | Self::Avif
        )
    }

    /// The value of `Content-Type`.
    #[must_use]
    pub fn sent(self) -> String {
        let charset = if self.is_text() {
            "; charset=utf-8"
        } else {
            ""
        };
        format!("{}{charset}", self.as_str())
    }
}

impl fmt::Display for ContentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A header that a handler sets: one of a fixed list, with a value as those of themes have.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointHeader {
    name: &'static str,
    value: String,
}

impl EndpointHeader {
    /// The names, as they are sent.
    pub const NAMES: [&'static str; 5] = [
        "cache-control",
        "content-language",
        "retry-after",
        "vary",
        "x-robots-tag",
    ];

    /// Checks a header. Its name may be in any case.
    ///
    /// # Errors
    ///
    /// [`HeaderProblem::Name`], [`HeaderProblem::Value`], and [`HeaderProblem::Directive`].
    pub fn new(name: &str, value: &str) -> Result<Self, HeaderProblem> {
        let name = Self::NAMES
            .into_iter()
            .find(|one| one.eq_ignore_ascii_case(name))
            .ok_or(HeaderProblem::Name)?;
        check_value(name, value).map(|()| Self {
            name,
            value: value.to_owned(),
        })
    }

    /// Its name, in lower case.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Its value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// Why an answer is refused. It never has anything of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum EndpointAnswerProblem {
    /// There is none.
    #[error("the handler gave no answer")]
    Missing,
    /// Its head has more than [`EndpointAnswerLimits::HEAD`].
    #[error("the head of the answer is larger than 16 KiB")]
    HeadTooLarge,
    /// Its content has more than [`EndpointAnswerLimits::CONTENT`].
    #[error("the content of the answer is larger than 1 MiB")]
    ContentTooLarge,
    /// Its head is not an object of JSON.
    #[error("the head of the answer is not an object of JSON")]
    NotJson,
    /// It has a field that answers do not have.
    #[error("the head of the answer has a field that it may not have")]
    UnknownField,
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
    /// There is content, and nothing says of what type.
    #[error("the answer has content and no `type`")]
    NoType,
    /// A redirect or a 204 has content or a type.
    #[error("an answer with this status has no content")]
    NoContent,
    /// Content of a text type is not UTF-8.
    #[error("the content of the answer is not UTF-8")]
    NotText,
    /// A redirect leads to an address that is not below the site's base address.
    #[error("the redirect leads away from the site")]
    Elsewhere,
}

/// What an endpoint answers. It is made only by [`EndpointAnswer::parse`], so that nothing else can
/// reach a caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointAnswer {
    status: u16,
    headers: Vec<EndpointHeader>,
    kind: Kind,
}

/// The rest of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    /// It has content of this type.
    Content(ContentType, Vec<u8>),
    /// It has none.
    Empty,
    /// It leads to another address.
    Redirect(SitePath),
}

/// An answer as it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// The status.
    pub status: u16,
    /// Every header but for those of the connection, the length, and the tag.
    pub headers: Vec<(&'static str, String)>,
    /// The content.
    pub content: Vec<u8>,
}

impl EndpointAnswer {
    /// Reads the answer that a module gave, of which nothing is to be trusted, on the site with this
    /// `base` address.
    ///
    /// ```
    /// use domain::configuration::BaseAddress;
    /// use domain::endpoint::{EndpointAnswer, EndpointAnswerProblem};
    ///
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// let head = br#"{"status":201,"type":"application/json"}"#;
    /// assert!(EndpointAnswer::parse(head, b"{}".to_vec(), &base).is_ok());
    /// let away = br#"{"redirect":"//example.org/"}"#;
    /// assert!(EndpointAnswer::parse(away, Vec::new(), &base).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`EndpointAnswerProblem`].
    pub fn parse(
        head: &[u8],
        content: Vec<u8>,
        base: &BaseAddress,
    ) -> Result<Self, EndpointAnswerProblem> {
        if head.len() > EndpointAnswerLimits::HEAD {
            return Err(EndpointAnswerProblem::HeadTooLarge);
        }
        if content.len() > EndpointAnswerLimits::CONTENT {
            return Err(EndpointAnswerProblem::ContentTooLarge);
        }
        let Ok(Json::Object(mut fields)) = serde_json::from_slice(head) else {
            return Err(EndpointAnswerProblem::NotJson);
        };
        let redirect = fields.remove("redirect");
        let status = fields.remove("status");
        let of = fields.remove("type");
        let headers = fields.remove("headers");
        if !fields.is_empty() {
            return Err(EndpointAnswerProblem::UnknownField);
        }
        let headers = headers.map_or(Ok(Vec::new()), |json| read_headers(&json))?;
        let (status, kind) = if let Some(to) = redirect {
            (
                read_status(status, 303, &REDIRECTS, "301, 302, or 303")?,
                Kind::Redirect(read_redirect(&to, base)?),
            )
        } else {
            let expected = "one that endpoints may answer";
            let status = match status {
                Some(status) if status == EMPTY => EMPTY,
                status => read_status(status, 200, &STATUSES, expected)?,
            };
            (status, Kind::Empty)
        };
        let kind = match (kind, of) {
            (Kind::Empty, Some(of)) if status != EMPTY => read_content(&of, content)?,
            (Kind::Empty, None) if status != EMPTY && !content.is_empty() => {
                return Err(EndpointAnswerProblem::NoType);
            }
            (kind, None) if content.is_empty() => kind,
            _ => return Err(EndpointAnswerProblem::NoContent),
        };
        Ok(Self {
            status,
            headers,
            kind,
        })
    }

    /// Its status.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// It as it is sent from an endpoint that is `proven` when it needs a proof: with the headers of
    /// [`ENDPOINT_HEADERS`], and `Cache-Control: no-store` unless the plugin says otherwise. After a
    /// proof it may not, as a cache would give the answer to anybody.
    #[must_use]
    pub fn sent(self, proven: bool) -> Sent {
        let cache = self
            .headers
            .iter()
            .find(|header| header.name == "cache-control" && !proven);
        let cache = cache.map_or("no-store", EndpointHeader::value).to_owned();
        let own = self
            .headers
            .iter()
            .filter(|header| header.name != "cache-control")
            .map(|header| (header.name, header.value.clone()));
        let fixed = ENDPOINT_HEADERS.map(|(name, value)| (name, value.to_owned()));
        let mut headers: Vec<_> = std::iter::once(("cache-control", cache))
            .chain(own)
            .chain(fixed)
            .collect();
        let content = match self.kind {
            Kind::Content(of, content) => {
                headers.push(("content-type", of.sent()));
                content
            }
            Kind::Redirect(to) => {
                headers.push(("location", to.as_str().to_owned()));
                Vec::new()
            }
            Kind::Empty => Vec::new(),
        };
        Sent {
            status: self.status,
            headers,
            content,
        }
    }
}

/// Reads a status that is one of `known`, or `usual` when the answer has none.
fn read_status(
    status: Option<Json>,
    usual: u16,
    known: &[u16],
    expected: &'static str,
) -> Result<u16, EndpointAnswerProblem> {
    let Some(status) = status else {
        return Ok(usual);
    };
    known
        .iter()
        .copied()
        .find(|known| status == *known)
        .ok_or(EndpointAnswerProblem::Field {
            field: "status",
            expected,
        })
}

/// Reads the address that a redirect leads to on the site with this `base` address.
fn read_redirect(to: &Json, base: &BaseAddress) -> Result<SitePath, EndpointAnswerProblem> {
    let to = to
        .as_str()
        .and_then(SitePath::new)
        .ok_or(EndpointAnswerProblem::Field {
            field: "redirect",
            expected: "an address on the site that begins with `/`",
        })?;
    RequestPath::parse(to.as_str(), base)
        .map(|_| to)
        .map_err(|_| EndpointAnswerProblem::Elsewhere)
}

/// Reads content whose type is `of`.
fn read_content(of: &Json, content: Vec<u8>) -> Result<Kind, EndpointAnswerProblem> {
    let of = of
        .as_str()
        .and_then(ContentType::named)
        .ok_or(EndpointAnswerProblem::Field {
            field: "type",
            expected: "a type that endpoints may answer",
        })?;
    if of.is_text() && std::str::from_utf8(&content).is_err() {
        Err(EndpointAnswerProblem::NotText)
    } else {
        Ok(Kind::Content(of, content))
    }
}

/// Reads the headers of an answer, each of which may be there once.
fn read_headers(json: &Json) -> Result<Vec<EndpointHeader>, EndpointAnswerProblem> {
    let field = EndpointAnswerProblem::Field {
        field: "headers",
        expected: "a list of names with their values",
    };
    let mut headers: Vec<EndpointHeader> = Vec::new();
    for (at, header) in json.as_array().ok_or(field)?.iter().enumerate() {
        let Some([Json::String(name), Json::String(value)]) = header.as_array().map(Vec::as_slice)
        else {
            return Err(field);
        };
        let refused = |problem| EndpointAnswerProblem::Header {
            position: at + 1,
            problem,
        };
        let header = EndpointHeader::new(name, value).map_err(refused)?;
        if headers.iter().any(|one| one.name == header.name) {
            return Err(refused(HeaderProblem::Repeated));
        }
        headers.push(header);
    }
    Ok(headers)
}
