//! A call as a plugin hands it over, checked (contracts/services.md, *A call*).

use std::fmt;
use std::time::Duration;

use serde_json::Value as Json;

use super::ServiceHost;
use crate::endpoint::HeaderName;

/// The most that a call may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceCallLimits;

impl ServiceCallLimits {
    /// The bytes of its head, as JSON. It is more than a head that is right can have.
    pub const HEAD: usize = 256 << 10;
    /// The bytes of its path, with the query.
    pub const PATH: usize = 8_192;
    /// The number of its headers.
    pub const HEADERS: usize = 40;
    /// The bytes of their names and values.
    pub const HEADER_BYTES: usize = 16 << 10;
    /// The bytes of its message.
    pub const MESSAGE: usize = 1 << 20;
    /// The bytes of its note.
    pub const NOTE: usize = 4_096;
    /// The seconds that an attempt may take, which is also what it takes unless it says less.
    pub const SECONDS: u64 = 30;
}

/// How the headers begin that say through what a request went.
const PREFIXES: [&str; 2] = ["x-forwarded-", "proxy-"];

/// The other headers that only WhisperCMS sets, or that nobody does.
const KEPT: [&str; 15] = [
    "host",
    "connection",
    "keep-alive",
    "content-length",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
    "expect",
    "http2-settings",
    "accept-encoding",
    "user-agent",
    "via",
    "forwarded",
    "x-real-ip",
];

/// Whether `name` is a header that neither a plugin nor a key may be in.
pub(super) fn is_kept(name: &HeaderName) -> bool {
    let name = name.as_str();
    KEPT.contains(&name) || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// The method of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ServiceMethod {
    /// `GET`.
    Get,
    /// `HEAD`.
    Head,
    /// `POST`.
    Post,
    /// `PUT`.
    Put,
    /// `PATCH`.
    Patch,
    /// `DELETE`.
    Delete,
}

impl ServiceMethod {
    /// Every method there is.
    pub const ALL: [Self; 6] = [
        Self::Get,
        Self::Head,
        Self::Post,
        Self::Put,
        Self::Patch,
        Self::Delete,
    ];

    /// The method as HTTP writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// Whether a call has no message.
    const fn reads(self) -> bool {
        matches!(self, Self::Get | Self::Head)
    }

    /// Whether HTTP says that doing it twice is as doing it once.
    const fn is_idempotent(self) -> bool {
        !matches!(self, Self::Post | Self::Patch)
    }
}

impl fmt::Display for ServiceMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a call was not taken. The codes are those of the host interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum CallRefusal {
    /// No call may be made in this phase.
    #[error("no service can be called here")]
    Phase,
    /// The capability is not granted.
    #[error("the site does not grant this capability")]
    Capability,
    /// It is no call by the rules.
    #[error("the call is not written as it has to be")]
    Malformed,
    /// The service is not declared, not granted, or not granted for waiting.
    #[error("the service is not declared, or the site does not grant it")]
    Service,
    /// Too many calls wait, are under way, or were handed over by this handler.
    #[error("there is no room for another call")]
    Room,
    /// There were too many calls in this minute.
    #[error("there were too many calls in this minute")]
    Minute,
    /// The call would be one too many in a chain of calls that each follow from the one before.
    #[error("too many calls follow from each other")]
    Chain,
    /// The time for waiting is used up.
    #[error("the time for waiting is used up")]
    Time,
}

impl CallRefusal {
    /// Every reason there is, in the order of the codes.
    pub const ALL: [Self; 8] = [
        Self::Phase,
        Self::Capability,
        Self::Malformed,
        Self::Service,
        Self::Room,
        Self::Minute,
        Self::Chain,
        Self::Time,
    ];

    /// The code that a module gets.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::Phase => -1,
            Self::Capability => -2,
            Self::Malformed => -3,
            Self::Service => -4,
            Self::Room => -5,
            Self::Minute => -6,
            Self::Chain => -7,
            Self::Time => -8,
        }
    }

    /// The name in logs and in test files, which never changes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Capability => "capability",
            Self::Malformed => "malformed",
            Self::Service => "service",
            Self::Room => "room",
            Self::Minute => "minute",
            Self::Chain => "chain",
            Self::Time => "time",
        }
    }
}

/// A call that is right by itself; whether the plugin may make it is not said. It is made only by
/// [`ServiceCall::parse`], so that nothing else can reach a service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceCall {
    service: ServiceHost,
    method: ServiceMethod,
    path: String,
    headers: Vec<(HeaderName, String)>,
    message: Vec<u8>,
    note: String,
    time: Duration,
    repeat: bool,
}

impl ServiceCall {
    /// Reads the call that a module gave, of which nothing is to be trusted.
    ///
    /// ```
    /// use domain::service::{CallRefusal, ServiceCall};
    ///
    /// let head = br#"{"service":"api.mail.example","method":"POST","path":"/v1/send"}"#;
    /// assert!(ServiceCall::parse(head, b"{}".to_vec()).is_ok());
    /// let away = br#"{"service":"api.mail.example","method":"GET","path":"//other.example\r\n"}"#;
    /// assert_eq!(ServiceCall::parse(away, Vec::new()), Err(CallRefusal::Malformed));
    /// ```
    ///
    /// # Errors
    ///
    /// [`CallRefusal::Malformed`] for a head that is not an object of JSON with a service, a method,
    /// and a path; for a field that calls do not have; and for all that exceeds
    /// [`ServiceCallLimits`] or that contracts/services.md does not permit.
    pub fn parse(head: &[u8], message: Vec<u8>) -> Result<Self, CallRefusal> {
        read(head, message).ok_or(CallRefusal::Malformed)
    }

    /// The service that a `head` names, which may be none that can be. It is for the log, when the call
    /// is refused.
    #[must_use]
    pub fn named_in(head: &[u8]) -> Option<String> {
        let head: Json = serde_json::from_slice(head).ok()?;
        head.get("service")?.as_str().map(str::to_owned)
    }

    /// The service.
    #[must_use]
    pub const fn service(&self) -> &ServiceHost {
        &self.service
    }

    /// The method.
    #[must_use]
    pub const fn method(&self) -> ServiceMethod {
        self.method
    }

    /// The path, with the query.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The headers that the plugin sets, with names in lower case.
    #[must_use]
    pub fn headers(&self) -> &[(HeaderName, String)] {
        &self.headers
    }

    /// The message.
    #[must_use]
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// What the plugin wants to be told with the outcome. It is never sent.
    #[must_use]
    pub fn note(&self) -> &str {
        &self.note
    }

    /// The time that an attempt may take.
    #[must_use]
    pub const fn time(&self) -> Duration {
        self.time
    }

    /// Whether it does no harm if the service gets it twice: by its method, or as the plugin says.
    #[must_use]
    pub const fn can_be_repeated(&self) -> bool {
        self.repeat || self.method.is_idempotent()
    }

    /// The bytes of its message and its note, which are held until its outcome is told.
    #[must_use]
    pub const fn held(&self) -> usize {
        self.message.len() + self.note.len()
    }
}

/// Reads a call, or says that it is none.
fn read(head: &[u8], message: Vec<u8>) -> Option<ServiceCall> {
    if head.len() > ServiceCallLimits::HEAD || message.len() > ServiceCallLimits::MESSAGE {
        return None;
    }
    let Ok(Json::Object(mut fields)) = serde_json::from_slice(head) else {
        return None;
    };
    let service = ServiceHost::parse(fields.remove("service")?.as_str()?).ok()?;
    let method = fields.remove("method")?;
    let method = ServiceMethod::ALL
        .into_iter()
        .find(|one| method == one.as_str())?;
    let path = fields.remove("path")?.as_str().and_then(read_path)?;
    let headers = fields
        .remove("headers")
        .map_or(Some(Vec::new()), |json| read_headers(&json))?;
    let note = fields.remove("note");
    let note = note.map_or(Some(String::new()), |note| {
        let note = note.as_str()?;
        (note.len() <= ServiceCallLimits::NOTE).then(|| note.to_owned())
    })?;
    let repeat = fields
        .remove("repeat")
        .map_or(Some(false), |json| json.as_bool())?;
    let most = ServiceCallLimits::SECONDS;
    let seconds = fields.remove("seconds").map_or(Some(most), |json| {
        json.as_u64().filter(|seconds| (1..=most).contains(seconds))
    })?;
    let right = fields.is_empty() && (message.is_empty() || !method.reads());
    right.then_some(ServiceCall {
        service,
        method,
        path,
        headers,
        message,
        note,
        time: Duration::from_secs(seconds),
        repeat,
    })
}

/// Reads a path with its query.
fn read_path(text: &str) -> Option<String> {
    let right = |byte: u8| byte.is_ascii_graphic() && !matches!(byte, b'#' | b'\\');
    let right =
        text.starts_with('/') && text.len() <= ServiceCallLimits::PATH && text.bytes().all(right);
    right.then(|| text.to_owned())
}

/// Reads headers: pairs of a name and a value.
fn read_headers(json: &Json) -> Option<Vec<(HeaderName, String)>> {
    let one = |pair: &Json| {
        let [name, value] = pair.as_array()?.as_slice() else {
            return None;
        };
        let (name, value) = (HeaderName::new(name.as_str()?).ok()?, value.as_str()?);
        let line = value
            .bytes()
            .all(|byte| matches!(byte, b'\t' | b' '..=b'~'));
        (line && !is_kept(&name)).then(|| (name, value.to_owned()))
    };
    let headers: Vec<_> = json.as_array()?.iter().map(one).collect::<Option<_>>()?;
    let bytes: usize = headers
        .iter()
        .map(|(name, value)| name.as_str().len() + value.len())
        .sum();
    let fits =
        headers.len() <= ServiceCallLimits::HEADERS && bytes <= ServiceCallLimits::HEADER_BYTES;
    fits.then_some(headers)
}
