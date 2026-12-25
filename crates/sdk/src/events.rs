//! The data of each event of host interface 0.3.0, as the host sends it: canonical JSON, read value
//! for value (docs/guide/extensions.md, *The data of an event*).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ReadError;
use crate::feed::Format;

mod sealed {
    /// Only the SDK's own event types are events.
    pub trait Sealed {}
}

/// An event that a plugin can handle. Only the types of this crate are events.
///
/// ```
/// use whispercms::{Event, SystemStarted};
///
/// assert_eq!(SystemStarted::NAME, "system.started");
/// assert_eq!(SystemStarted::NUMBER, 5);
/// let started = SystemStarted::from_json(br#"{"commit":"abc123"}"#)?;
/// assert_eq!(started.commit, "abc123");
/// # Ok::<(), whispercms::ReadError>(())
/// ```
pub trait Event: sealed::Sealed + Sized {
    /// Its name, as a manifest's `events` has it.
    const NAME: &'static str;
    /// Its number, which the host passes to `whispercms_event`.
    const NUMBER: i32;

    /// Reads the data that the host sends for it. Values that this version does not know are
    /// ignored.
    ///
    /// # Errors
    ///
    /// [`ReadError::Malformed`], naming the value, when one is missing or of another type.
    fn from_json(data: &[u8]) -> Result<Self, ReadError>;

    /// The data as the host would send it.
    #[doc(hidden)]
    fn to_json(&self) -> Vec<u8>;
}

/// The headers of a request that the host passes, each when the request has it.
///
/// ```
/// use whispercms::RequestHeaders;
///
/// let headers = RequestHeaders { accept: Some("text/html".to_owned()), ..RequestHeaders::default() };
/// assert_eq!(headers.user_agent, None);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct RequestHeaders {
    /// `accept`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accept: Option<String>,
    /// `accept-language`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accept_language: Option<String>,
    /// `content-length`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_length: Option<String>,
    /// `content-type`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// `if-modified-since`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub if_modified_since: Option<String>,
    /// `if-none-match`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub if_none_match: Option<String>,
    /// `origin`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// `referer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// `user-agent`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
}

/// The headers of a response that the host passes, each when the response has it.
///
/// ```
/// use whispercms::ResponseHeaders;
///
/// let headers = ResponseHeaders { etag: Some("\"1\"".to_owned()), ..ResponseHeaders::default() };
/// assert_eq!(headers.location, None);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct ResponseHeaders {
    /// `cache-control`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_control: Option<String>,
    /// `content-length`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_length: Option<String>,
    /// `content-type`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// `etag`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    /// `last-modified`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    /// `location`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// `request.received`: a visitor's request has arrived, before it is answered.
///
/// ```
/// use whispercms::{Event, RequestReceived};
///
/// let data = br#"{"method":"GET","path":"/blog/","query":"page=2","headers":{"accept":"text/html"},"cut":["path"]}"#;
/// let request = RequestReceived::from_json(data)?;
/// assert_eq!((request.method.as_str(), request.query.as_deref()), ("GET", Some("page=2")));
/// assert!(request.was_cut("path"));
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RequestReceived {
    /// The method, such as `GET`.
    pub method: String,
    /// The path, such as `/blog/`.
    pub path: String,
    /// The query, without `?`, if there is one.
    pub query: Option<String>,
    /// The format of the feed that is at the address, if it is one.
    pub feed: Option<Format>,
    /// The headers that the host passes.
    pub headers: RequestHeaders,
    /// The values that the host cut or changed, such as `path` or `headers.user-agent`.
    pub cut: Vec<String>,
}

/// `content.resolved`: the request's address was found to be an item of content.
///
/// ```
/// use whispercms::{ContentResolved, Event};
///
/// let content = ContentResolved::from_json(br#"{"kind":"post","address":"/hello/","cut":[]}"#)?;
/// assert_eq!((content.kind.as_str(), content.address.as_str()), ("post", "/hello/"));
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ContentResolved {
    /// `post`, `page`, or the name of a declared type.
    pub kind: String,
    /// The item's address.
    pub address: String,
    /// The values that the host cut or changed.
    pub cut: Vec<String>,
}

/// `response.answering`: the answer is ready, before it is sent.
///
/// ```
/// use whispercms::{Event, ResponseAnswering};
///
/// let answer = ResponseAnswering::from_json(br#"{"status":404,"headers":{},"cut":[]}"#)?;
/// assert_eq!(answer.status, 404);
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ResponseAnswering {
    /// The status, such as `200`.
    pub status: u16,
    /// The format of the feed that is at the address, if it is one.
    pub feed: Option<Format>,
    /// The headers that the host passes.
    pub headers: ResponseHeaders,
    /// The values that the host cut or changed.
    pub cut: Vec<String>,
}

/// `response.sent`: the answer was sent, or the visitor went away.
///
/// ```
/// use whispercms::{Event, ResponseSent};
///
/// let data = br#"{"status":200,"bytes":512,"complete":true,"milliseconds":3,"cut":[]}"#;
/// let sent = ResponseSent::from_json(data)?;
/// assert!(sent.complete && sent.bytes == 512);
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ResponseSent {
    /// The status.
    pub status: u16,
    /// The format of the feed that is at the address, if it is one.
    pub feed: Option<Format>,
    /// The bytes of the body that were sent.
    pub bytes: u64,
    /// Whether the body was sent to its end.
    pub complete: bool,
    /// The milliseconds from the request to the end.
    pub milliseconds: u64,
    /// The values that the host cut or changed.
    pub cut: Vec<String>,
}

/// `system.started`: the server has started, before it listens.
///
/// ```
/// use whispercms::{Event, SystemStarted};
///
/// assert_eq!(SystemStarted::from_json(br#"{"commit":"abc"}"#)?.commit, "abc");
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SystemStarted {
    /// The commit that the site is served from.
    pub commit: String,
    /// The values that the host cut or changed; none, for a commit is never cut.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
}

/// `system.stopping`: the server was told to stop, before it closes.
///
/// ```
/// use whispercms::{Event, SystemStopping};
///
/// assert_eq!(SystemStopping::from_json(br#"{"commit":"abc"}"#)?.commit, "abc");
/// # Ok::<(), whispercms::ReadError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SystemStopping {
    /// The commit that the site was served from.
    pub commit: String,
    /// The values that the host cut or changed; none, for a commit is never cut.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
}

impl RequestReceived {
    /// A request as the host would send it for `GET path`, without a query or headers, for tests.
    ///
    /// ```
    /// use whispercms::RequestReceived;
    ///
    /// let request = RequestReceived::example("/hello");
    /// assert_eq!((request.method.as_str(), request.path.as_str()), ("GET", "/hello"));
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn example(path: &str) -> Self {
        Self {
            method: "GET".to_owned(),
            path: path.to_owned(),
            ..Self::default()
        }
    }
}

/// The JSON object of an event's data, read value by value.
struct Object(Map<String, Value>);

impl Object {
    fn parse(data: &[u8]) -> Result<Self, ReadError> {
        match serde_json::from_slice(data) {
            Ok(Value::Object(map)) => Ok(Self(map)),
            _ => Err(malformed("the data", "is not a JSON object")),
        }
    }

    fn value(&self, name: &str) -> Result<&Value, ReadError> {
        self.0
            .get(name)
            .ok_or_else(|| malformed(name, "is missing"))
    }

    fn text(&self, name: &str) -> Result<String, ReadError> {
        self.value(name).and_then(|value| text(name, value))
    }

    fn optional_text(&self, name: &str) -> Result<Option<String>, ReadError> {
        match self.value(name)? {
            Value::Null => Ok(None),
            value => text(name, value).map(Some),
        }
    }

    fn number(&self, name: &str) -> Result<u64, ReadError> {
        self.value(name)?
            .as_u64()
            .ok_or_else(|| malformed(name, "is not a whole number of 0 or more"))
    }

    fn status(&self) -> Result<u16, ReadError> {
        self.number("status").and_then(|status| {
            u16::try_from(status).or(Err(malformed("status", "is more than 65535")))
        })
    }

    fn boolean(&self, name: &str) -> Result<bool, ReadError> {
        self.value(name)?
            .as_bool()
            .ok_or_else(|| malformed(name, "is not true or false"))
    }

    /// The format of the feed, if it is one. A host of before feeds does not say.
    fn feed(&self) -> Result<Option<Format>, ReadError> {
        match self.0.get("feed") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => Format::deserialize(value)
                .map(Some)
                .or(Err(malformed("feed", "is not a format of feeds"))),
        }
    }

    /// The headers, each a text when it is there.
    fn headers(&self) -> Result<Headers<'_>, ReadError> {
        match self.value("headers")? {
            Value::Object(map) => Ok(Headers(map)),
            _ => Err(malformed("headers", "is not an object")),
        }
    }

    /// What was cut, which system events do not have.
    fn cut(&self) -> Result<Vec<String>, ReadError> {
        let Some(value) = self.0.get("cut") else {
            return Ok(Vec::new());
        };
        let names = value.as_array().map(|names| {
            names
                .iter()
                .map(|name| name.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        });
        names
            .flatten()
            .ok_or_else(|| malformed("cut", "is not a list of names"))
    }
}

/// The headers of an event.
struct Headers<'a>(&'a Map<String, Value>);

impl Headers<'_> {
    fn get(&self, name: &str) -> Result<Option<String>, ReadError> {
        self.0
            .get(name)
            .map(|value| text(&format!("headers.{name}"), value))
            .transpose()
    }
}

fn text(name: &str, value: &Value) -> Result<String, ReadError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| malformed(name, "is not text"))
}

fn malformed(name: &str, what: &str) -> ReadError {
    ReadError::Malformed {
        reason: format!("{name} {what}"),
    }
}

/// The data of `event`, as the host sends it.
fn json(event: &impl Serialize) -> Vec<u8> {
    // Serializing these types cannot fail: their keys are names, and their values text, numbers,
    // and booleans.
    serde_json::to_vec(event).unwrap_or_default()
}

impl sealed::Sealed for RequestReceived {}
impl sealed::Sealed for ContentResolved {}
impl sealed::Sealed for ResponseAnswering {}
impl sealed::Sealed for ResponseSent {}
impl sealed::Sealed for SystemStarted {}
impl sealed::Sealed for SystemStopping {}

impl Event for RequestReceived {
    const NAME: &'static str = "request.received";
    const NUMBER: i32 = 1;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        let (method, path) = (object.text("method")?, object.text("path")?);
        let query = object.optional_text("query")?;
        let headers = object.headers()?;
        Ok(Self {
            method,
            path,
            query,
            feed: object.feed()?,
            headers: RequestHeaders {
                accept: headers.get("accept")?,
                accept_language: headers.get("accept-language")?,
                content_length: headers.get("content-length")?,
                content_type: headers.get("content-type")?,
                if_modified_since: headers.get("if-modified-since")?,
                if_none_match: headers.get("if-none-match")?,
                origin: headers.get("origin")?,
                referer: headers.get("referer")?,
                user_agent: headers.get("user-agent")?,
            },
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

impl Event for ContentResolved {
    const NAME: &'static str = "content.resolved";
    const NUMBER: i32 = 2;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        Ok(Self {
            kind: object.text("kind")?,
            address: object.text("address")?,
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

impl Event for ResponseAnswering {
    const NAME: &'static str = "response.answering";
    const NUMBER: i32 = 3;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        let status = object.status()?;
        let headers = object.headers()?;
        Ok(Self {
            status,
            feed: object.feed()?,
            headers: ResponseHeaders {
                cache_control: headers.get("cache-control")?,
                content_length: headers.get("content-length")?,
                content_type: headers.get("content-type")?,
                etag: headers.get("etag")?,
                last_modified: headers.get("last-modified")?,
                location: headers.get("location")?,
            },
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

impl Event for ResponseSent {
    const NAME: &'static str = "response.sent";
    const NUMBER: i32 = 4;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        Ok(Self {
            status: object.status()?,
            feed: object.feed()?,
            bytes: object.number("bytes")?,
            complete: object.boolean("complete")?,
            milliseconds: object.number("milliseconds")?,
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

impl Event for SystemStarted {
    const NAME: &'static str = "system.started";
    const NUMBER: i32 = 5;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        Ok(Self {
            commit: object.text("commit")?,
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

impl Event for SystemStopping {
    const NAME: &'static str = "system.stopping";
    const NUMBER: i32 = 6;

    fn from_json(data: &[u8]) -> Result<Self, ReadError> {
        let object = Object::parse(data)?;
        Ok(Self {
            commit: object.text("commit")?,
            cut: object.cut()?,
        })
    }

    fn to_json(&self) -> Vec<u8> {
        json(self)
    }
}

/// Whether `cut` names `value`.
fn named(cut: &[String], value: &str) -> bool {
    cut.iter().any(|name| name == value)
}

macro_rules! was_cut {
    ($($event:ty),*) => {
        $(
            impl $event {
                /// Whether the host cut or changed `value`, such as `path` or
                /// `headers.user-agent`.
                #[must_use]
                pub fn was_cut(&self, value: &str) -> bool {
                    named(&self.cut, value)
                }
            }
        )*
    };
}

was_cut!(
    RequestReceived,
    ContentResolved,
    ResponseAnswering,
    ResponseSent,
    SystemStarted,
    SystemStopping
);
