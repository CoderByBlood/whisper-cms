//! What the handler of an endpoint answers (specs/027-plugin-endpoints contracts/sdk.md).

use serde_json::{Value, json};

/// The statuses that an endpoint may answer, with content or without. 204 never has any.
const STATUSES: [u16; 12] = [200, 201, 202, 204, 400, 403, 404, 409, 410, 422, 429, 503];

/// The statuses that lead to another address.
const REDIRECTS: [u16; 3] = [301, 302, 303];

/// The most bytes of the content.
const CONTENT: usize = 1 << 20;

/// The type of what an endpoint answers. `text/html` is not among them: pages are the theme's.
///
/// ```
/// use whispercms::ContentType;
///
/// assert_eq!(ContentType::Calendar.as_str(), "text/calendar");
/// ```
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

    /// The type as the host takes it. What is text is sent as UTF-8.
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

    /// Whether it is text, which must be UTF-8.
    const fn is_text(self) -> bool {
        !matches!(
            self,
            Self::Png | Self::Jpeg | Self::Gif | Self::Webp | Self::Avif
        )
    }
}

/// A header that an endpoint may set.
///
/// ```
/// use whispercms::EndpointHeader;
///
/// assert_eq!(EndpointHeader::RetryAfter.as_str(), "retry-after");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndpointHeader {
    /// `Cache-Control`; without it, nobody keeps the answer. It is not sent when the endpoint needs a
    /// proof.
    CacheControl,
    /// `Content-Language`.
    ContentLanguage,
    /// `Retry-After`.
    RetryAfter,
    /// `Vary`.
    Vary,
    /// `X-Robots-Tag`.
    RobotsTag,
}

impl EndpointHeader {
    /// Every header there is.
    pub const ALL: [Self; 5] = [
        Self::CacheControl,
        Self::ContentLanguage,
        Self::RetryAfter,
        Self::Vary,
        Self::RobotsTag,
    ];

    /// The names, in the order of [`Self::ALL`].
    const NAMES: [&'static str; 5] = [
        "cache-control",
        "content-language",
        "retry-after",
        "vary",
        "x-robots-tag",
    ];

    /// Its name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        let [cache, language, retry, vary, robots] = Self::NAMES;
        match self {
            Self::CacheControl => cache,
            Self::ContentLanguage => language,
            Self::RetryAfter => retry,
            Self::Vary => vary,
            Self::RobotsTag => robots,
        }
    }
}

/// What an answer is, besides its status and headers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Body {
    Empty,
    Content(ContentType, Vec<u8>),
    Redirect(String),
}

/// What the handler of an endpoint answers: content of one of the types that the host sends, only a
/// status, or another address of the site.
///
/// ```
/// use whispercms::{Answer, EndpointHeader};
///
/// let calendar = Answer::calendar("BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n").cache_for(3600);
/// assert_eq!(calendar.check(), Ok(()));
/// let later = Answer::status(503).with_header(EndpointHeader::RetryAfter, "60");
/// assert_eq!(later.check(), Ok(()));
/// let wrong = Answer::redirect("https://example.org/").check();
/// assert_eq!(wrong, Err("a redirect leads to an address of the site, which begins with one `/`"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    status: u16,
    body: Body,
    headers: Vec<(EndpointHeader, String)>,
}

impl Answer {
    const fn new(status: u16, body: Body) -> Self {
        Self {
            status,
            body,
            headers: Vec::new(),
        }
    }

    /// The bytes `content` of the type `of`, with the status 200.
    #[must_use]
    pub fn content(of: ContentType, content: impl Into<Vec<u8>>) -> Self {
        Self::new(200, Body::Content(of, content.into()))
    }

    /// The JSON `text`.
    #[must_use]
    pub fn json(text: &str) -> Self {
        Self::content(ContentType::Json, text)
    }

    /// The plain `text`.
    #[must_use]
    pub fn text(text: &str) -> Self {
        Self::content(ContentType::Text, text)
    }

    /// The iCalendar `text`.
    #[must_use]
    pub fn calendar(text: &str) -> Self {
        Self::content(ContentType::Calendar, text)
    }

    /// The SVG picture `text`.
    #[must_use]
    pub fn svg(text: &str) -> Self {
        Self::content(ContentType::Svg, text)
    }

    /// Only a status, such as 202 or 400.
    #[must_use]
    pub const fn status(status: u16) -> Self {
        Self::new(status, Body::Empty)
    }

    /// Another address of the site to go to, such as `/thanks/`, with the status 303.
    #[must_use]
    pub fn redirect(address: &str) -> Self {
        Self::new(303, Body::Redirect(address.to_owned()))
    }

    /// The same answer with `status`.
    #[must_use]
    pub const fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    /// The same answer, which everybody may keep for so many `seconds`.
    #[must_use]
    pub fn cache_for(self, seconds: u32) -> Self {
        let value = format!("public, max-age={seconds}");
        self.with_header(EndpointHeader::CacheControl, &value)
    }

    /// The same answer with `header`, in the place of one that it had.
    #[must_use]
    pub fn with_header(mut self, header: EndpointHeader, value: &str) -> Self {
        self.headers.retain(|(before, _)| *before != header);
        self.headers.push((header, value.to_owned()));
        self
    }

    /// Whether the host would send it, for tests of handlers. The host also checks what
    /// `Cache-Control` says, and that a redirect stays on the site.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn check(&self) -> Result<(), &'static str> {
        let statuses = match self.body {
            Body::Redirect(_) => &REDIRECTS[..],
            _ => &STATUSES[..],
        };
        if !statuses.contains(&self.status) {
            return Err("it has a status that such an answer cannot have");
        }
        match &self.body {
            Body::Redirect(to) if !to.starts_with('/') || to.starts_with("//") => {
                return Err(
                    "a redirect leads to an address of the site, which begins with one `/`",
                );
            }
            Body::Content(..) if self.status == 204 => return Err("a 204 has no content"),
            Body::Content(_, content) if content.len() > CONTENT => {
                return Err("its content is larger than 1 MiB");
            }
            Body::Content(of, content) if of.is_text() && std::str::from_utf8(content).is_err() => {
                return Err("its content is text, and is not UTF-8");
            }
            _ => {}
        }
        let good = |value: &str| {
            let visible = value.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
            visible && !value.is_empty() && value.trim() == value
        };
        if self.headers.iter().all(|(_, value)| good(value)) {
            Ok(())
        } else {
            Err("the value of a header must be visible ASCII characters")
        }
    }

    /// Its head, as the host takes it.
    pub(crate) fn head(&self) -> Vec<u8> {
        let headers = self.headers.iter();
        let headers: Vec<_> = headers
            .map(|(name, value)| [name.as_str(), value.as_str()])
            .collect();
        let fields = [
            Some(("status", json!(self.status))),
            (!headers.is_empty()).then(|| ("headers", json!(headers))),
            match &self.body {
                Body::Empty => None,
                Body::Content(of, _) => Some(("type", json!(of.as_str()))),
                Body::Redirect(to) => Some(("redirect", json!(to))),
            },
        ];
        let fields = fields.into_iter().flatten();
        let fields = fields.map(|(name, value)| (name.to_owned(), value));
        Value::Object(fields.collect()).to_string().into_bytes()
    }

    /// Its content.
    pub(crate) fn bytes(&self) -> &[u8] {
        match &self.body {
            Body::Content(_, content) => content,
            _ => &[],
        }
    }
}
