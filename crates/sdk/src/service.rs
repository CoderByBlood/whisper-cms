//! The services of others that a plugin calls: [`service!`](crate::service), what it asks of them, and
//! what they answer (docs/guide/extensions.md, *Calling services*).

use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::ReadError;
use crate::endpoint::{check_secret, is_visible};
use crate::section::same;

/// Declares a service that a plugin calls: the type for it, and its host as grants write it, with the port
/// if it is not 443. The comment above it is the description that an administrator reads. If the service
/// wants a key, one field says how it is sent and gives the name of the secret that it is; the server
/// adds it, and the plugin never sees it:
///
/// - `bearer: "mail"`: as `Authorization: Bearer`.
/// - `header: ("X-Api-Key", "payments")`: alone in this header.
/// - `user: ("shop", "printer")`: as the password of this user.
///
/// `wait: true` says that endpoints wait for its answers, which a site grants separately.
///
/// [`Host::call`](crate::Host::call) hands a call over, which is made afterwards, and the handler of
/// `services` in [`plugin!`](crate::plugin) is told what came of it. [`Host::wait`](crate::Host::wait)
/// waits for the answer, at an endpoint.
///
/// ```
/// use whispercms::{
///     Answer, EndpointRequest, Host, Outcome, Recorder, ServiceAnswer, ServiceRequest,
/// };
///
/// whispercms::endpoint! { OrderPaid = POST "order-paid" at "orders/{number}/paid" {} }
///
/// whispercms::service! {
///     /// Sends the confirmation of an order.
///     pub Mail = "api.mail.example" { bearer: "mail" }
/// }
///
/// whispercms::service! {
///     /// Says whether an order was paid.
///     pub Payments = "pay.example:8443" { header: ("X-Api-Key", "payments"), wait: true }
/// }
///
/// fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
///     let number = request.segment("number").unwrap_or_default();
///     match host.wait(&Payments, ServiceRequest::get(format!("/orders/{number}"))) {
///         Ok(answer) if answer.status() == 200 => {
///             let mail = ServiceRequest::post("/v1/send").json("{}").note(number);
///             let _ = host.call(&Mail, mail);
///             Answer::text("paid")
///         }
///         _ => Answer::status(502),
///     }
/// }
///
/// fn answered(outcome: &Outcome, host: &impl Host) {
///     if let Err(failure) = outcome.result() {
///         let _ = host.warning(&format!("order {}: {failure}", outcome.note()));
///     }
/// }
///
/// whispercms::plugin! {
///     endpoints: [OrderPaid => order_paid],
///     services: [Mail, Payments] => answered,
/// }
///
/// let host = Recorder::new().with_answer(&Payments, Ok(ServiceAnswer::new(200)));
/// let request = EndpointRequest::new().with_segment("number", "17");
/// assert_eq!(order_paid(&request, &host), Answer::text("paid"));
/// let calls = host.calls();
/// assert_eq!((calls[0].service.as_str(), calls[0].waited), ("pay.example:8443", true));
/// assert_eq!(calls[1].request, ServiceRequest::post("/v1/send").json("{}").note("17"));
/// ```
///
/// A host has no scheme, no path, and no capital letters, and the port 443 is left out (E0080):
///
/// ```compile_fail,E0080
/// whispercms::service! { Mail = "https://api.mail.example" {} }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::service! { Mail = "api.mail.example:443" {} }
/// ```
///
/// A key has the name of a secret, and is sent in one way (E0080); there is no other field (E0560):
///
/// ```compile_fail,E0080
/// whispercms::service! { Mail = "api.mail.example" { bearer: "Not A Name" } }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::service! {
///     Mail = "api.mail.example" { bearer: "mail", header: ("X-Api-Key", "mail") }
/// }
/// ```
///
/// ```compile_fail,E0560
/// whispercms::service! { Mail = "api.mail.example" { token: "mail" } }
/// ```
///
/// Nobody waits for a service that does not say `wait: true` (E0277):
///
/// ```compile_fail,E0277
/// use whispercms::{Host, ServiceRequest};
///
/// whispercms::service! { Mail = "api.mail.example" { bearer: "mail" } }
///
/// fn send(host: &impl Host) {
///     let _ = host.wait(&Mail, ServiceRequest::get("/"));
/// }
/// ```
///
/// Services have a handler (E0308), and no two have the same host (E0080):
///
/// ```compile_fail,E0308
/// whispercms::service! { Mail = "api.mail.example" {} }
///
/// whispercms::plugin! { services: [Mail] }
/// ```
///
/// ```compile_fail,E0080
/// # use whispercms::{Host, Outcome};
/// whispercms::service! { Mail = "api.mail.example" {} }
/// whispercms::service! { Again = "api.mail.example" {} }
///
/// fn answered(_: &Outcome, _: &impl Host) {}
///
/// whispercms::plugin! { services: [Mail, Again] => answered }
/// ```
#[macro_export]
macro_rules! service {
    (
        $(#[$($attribute:tt)*])*
        $visible:vis $service:ident = $host:literal { $($fields:tt)* }
    ) => {
        $(#[$($attribute)*])*
        #[derive(Clone, Copy, Debug)]
        $visible struct $service;

        $crate::__whispercms_service!(
            $service $host [$($crate::__whispercms_about!($($attribute)*)),*] $($fields)*
        );
        $crate::__whispercms_awaited!($service $($fields)*);
    };
}

/// What [`service!`] says of a service.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_service {
    ($service:ident $host:literal $about:tt $($field:ident : $value:expr),* $(,)?) => {
        impl $crate::Service for $service {
            const HOST: &'static str = $host;
            // A declaration of every field leaves nothing for `..NONE` to fill.
            #[allow(clippy::needless_update)]
            const DECLARED: $crate::__private::DeclaredService =
                $crate::__private::DeclaredService {
                    host: $host,
                    about: &$about,
                    $($field: $crate::__whispercms_service_field!($field $value),)*
                    ..$crate::__private::DeclaredService::NONE
                };
        }

        const _: () = $crate::__private::check_service(&<$service as $crate::Service>::DECLARED);
    };
}

/// The value of a field of [`service!`], as [`DeclaredService`] has it.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_service_field {
    (wait $value:expr) => {
        $value
    };
    ($other:ident $value:expr) => {
        ::core::option::Option::Some($value)
    };
}

/// Makes a service one that is waited for, if its fields have `wait: true`.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_awaited {
    ($service:ident) => {};
    ($service:ident wait: true $($rest:tt)*) => {
        impl $crate::Awaited for $service {}
    };
    ($service:ident $other:tt $($rest:tt)*) => {
        $crate::__whispercms_awaited!($service $($rest)*);
    };
}

/// A service that a plugin calls. Only [`service!`](crate::service) makes types for them.
pub trait Service {
    /// Its host, such as `api.mail.example` or `pay.example:8443`.
    const HOST: &'static str;

    /// What the manifest says of it.
    #[doc(hidden)]
    const DECLARED: DeclaredService;
}

/// A service for whose answers endpoints wait: one that is declared with `wait: true`.
#[diagnostic::on_unimplemented(
    message = "the service `{Self}` is not declared as one to wait for",
    label = "nobody may wait for this service",
    note = "add `wait: true` to its `service!`; a site has to grant it"
)]
pub trait Awaited: Service {}

/// What a manifest says of a service.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct DeclaredService {
    /// Its host.
    pub host: &'static str,
    /// The lines of the comment above it, and `None` for each other attribute.
    pub about: &'static [Option<&'static str>],
    /// The name of the secret that is sent as `Authorization: Bearer`.
    pub bearer: Option<&'static str>,
    /// The header of the key, and the name of its secret.
    pub header: Option<(&'static str, &'static str)>,
    /// The user whose password is the key, and the name of its secret.
    pub user: Option<(&'static str, &'static str)>,
    /// Whether endpoints wait for it.
    pub wait: bool,
}

impl DeclaredService {
    /// One that says nothing.
    pub const NONE: Self = Self {
        host: "",
        about: &[],
        bearer: None,
        header: None,
        user: None,
        wait: false,
    };
}

/// Whether `text` ends with `end`.
const fn ends_with(mut text: &[u8], end: &[u8]) -> bool {
    while let [_, rest @ ..] = text {
        if same(text, end) {
            return true;
        }
        text = rest;
    }
    false
}

/// Whether `host` has only what a host with a port can have. The build checks more.
const fn is_host(host: &str) -> bool {
    let mut rest = host.as_bytes();
    while let [byte, more @ ..] = rest {
        let plain = byte.is_ascii_lowercase() || byte.is_ascii_digit();
        if !(plain || matches!(*byte, b'.' | b'-' | b':' | b'[' | b']')) {
            return false;
        }
        rest = more;
    }
    !host.is_empty() && !ends_with(host.as_bytes(), b":443")
}

/// Stops the compiler when `service` is none that a manifest can have.
#[doc(hidden)]
pub const fn check_service(service: &DeclaredService) {
    assert!(
        is_host(service.host),
        "the host of a service is in lower case, with a port if it is not 443, such as \
         `api.mail.example` or `pay.example:8443`, without `https://`, a path, or `*`"
    );
    let ways = service.bearer.is_some() as u8
        + service.header.is_some() as u8
        + service.user.is_some() as u8;
    assert!(
        ways <= 1,
        "the key of a service is sent in one way: `bearer`, `header`, or `user`"
    );
    if let Some(secret) = service.bearer {
        check_secret(secret);
    }
    if let Some((header, secret)) = service.header {
        assert!(is_visible(header), "the header of a key has a name");
        check_secret(secret);
    }
    if let Some((user, secret)) = service.user {
        assert!(is_visible(user), "the user of a key has a visible name");
        check_secret(secret);
    }
}

/// Stops the compiler when two of `services` have the same host.
#[doc(hidden)]
pub const fn check_services(mut services: &[DeclaredService]) {
    while let [one, rest @ ..] = services {
        let mut others = rest;
        while let [other, more @ ..] = others {
            assert!(
                !same(one.host.as_bytes(), other.host.as_bytes()),
                "two services have the same host"
            );
            others = more;
        }
        services = rest;
    }
}

/// What a plugin asks of a service.
///
/// The server refuses what is against the rules: a path that does not begin with `/`, headers that only
/// the server sets, and more than there may be.
///
/// ```
/// use whispercms::ServiceRequest;
///
/// let request = ServiceRequest::post("/v1/send?draft=0")
///     .header("X-Kind", "order")
///     .form([("to", "a@b.example"), ("text", "Hello, you & I")])
///     .note("order 17")
///     .repeat()
///     .seconds(10);
/// assert_eq!(request.message, b"to=a%40b.example&text=Hello%2C+you+%26+I");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceRequest {
    /// The method, such as `POST`.
    pub method: &'static str,
    /// The path, with the query.
    pub path: String,
    /// The names and values of the headers.
    pub headers: Vec<(String, String)>,
    /// The message.
    pub message: Vec<u8>,
    /// What the plugin is told with the outcome. The service never gets it.
    pub note: String,
    /// Whether it does no harm if the service gets it twice, though its method is `POST` or `PATCH`.
    pub repeat: bool,
    /// The seconds that an attempt may take, from 1 to 30, which is also what it takes without this.
    pub seconds: Option<u8>,
}

impl ServiceRequest {
    /// The methods there are.
    #[cfg(not(target_arch = "wasm32"))]
    const METHODS: [&'static str; 6] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

    fn new(method: &'static str, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            headers: Vec::new(),
            message: Vec::new(),
            note: String::new(),
            repeat: false,
            seconds: None,
        }
    }

    /// `GET`s `path`, which has the query.
    #[must_use]
    pub fn get(path: impl Into<String>) -> Self {
        Self::new("GET", path)
    }

    /// Asks only for the headers of `path`.
    #[must_use]
    pub fn head(path: impl Into<String>) -> Self {
        Self::new("HEAD", path)
    }

    /// `POST`s to `path`.
    #[must_use]
    pub fn post(path: impl Into<String>) -> Self {
        Self::new("POST", path)
    }

    /// `PUT`s to `path`.
    #[must_use]
    pub fn put(path: impl Into<String>) -> Self {
        Self::new("PUT", path)
    }

    /// `PATCH`es `path`.
    #[must_use]
    pub fn patch(path: impl Into<String>) -> Self {
        Self::new("PATCH", path)
    }

    /// `DELETE`s `path`.
    #[must_use]
    pub fn delete(path: impl Into<String>) -> Self {
        Self::new("DELETE", path)
    }

    /// The same with one more header.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The same with this `message` of a `kind`.
    fn message(self, kind: &str, message: impl Into<Vec<u8>>) -> Self {
        self.header("Content-Type", kind).bytes(message)
    }

    /// The same with the message `json`, which is JSON, and its `Content-Type`.
    #[must_use]
    pub fn json(self, json: impl Into<Vec<u8>>) -> Self {
        self.message("application/json", json)
    }

    /// The same with the message `text`, and its `Content-Type`.
    #[must_use]
    pub fn text(self, text: impl Into<String>) -> Self {
        self.message("text/plain; charset=utf-8", text.into())
    }

    /// The same with the names and values of a form as its message, and its `Content-Type`.
    #[must_use]
    pub fn form<'a>(self, fields: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut form = String::new();
        for (name, value) in fields {
            if !form.is_empty() {
                form.push('&');
            }
            encode(&mut form, name);
            form.push('=');
            encode(&mut form, value);
        }
        self.message("application/x-www-form-urlencoded", form)
    }

    /// The same with the message `bytes`; [`Self::header`] says what they are.
    #[must_use]
    pub fn bytes(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.message = bytes.into();
        self
    }

    /// The same with a note, which the plugin is told with the outcome. The service never gets it.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// The same, which does no harm if the service gets it twice: the server also tries a `POST` or a
    /// `PATCH` again then.
    #[must_use]
    pub const fn repeat(mut self) -> Self {
        self.repeat = true;
        self
    }

    /// The same, of which an attempt may take this many seconds, from 1 to 30.
    #[must_use]
    pub const fn seconds(mut self, seconds: u8) -> Self {
        self.seconds = Some(seconds);
        self
    }

    /// Its head for the service at `host`, as the host takes it.
    pub(crate) fn head_for(&self, host: &str) -> Vec<u8> {
        let mut head = Map::new();
        head.insert("service".to_owned(), host.into());
        head.insert("method".to_owned(), self.method.into());
        head.insert("path".to_owned(), self.path.as_str().into());
        if !self.headers.is_empty() {
            let headers = self.headers.iter();
            let headers = headers.map(|(name, value)| Value::from([name.as_str(), value.as_str()]));
            head.insert("headers".to_owned(), headers.collect());
        }
        if !self.note.is_empty() {
            head.insert("note".to_owned(), self.note.as_str().into());
        }
        if self.repeat {
            head.insert("repeat".to_owned(), true.into());
        }
        if let Some(seconds) = self.seconds {
            head.insert("seconds".to_owned(), seconds.into());
        }
        Value::from(head).to_string().into_bytes()
    }
}

/// Adds `text` to `form` as forms write it.
fn encode(form: &mut String, text: &str) {
    const DIGITS: [char; 16] = [
        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
    ];
    for byte in text.bytes() {
        match byte {
            b' ' => form.push('+'),
            b'*' | b'-' | b'.' | b'_' => form.push(byte.into()),
            _ if byte.is_ascii_alphanumeric() => form.push(byte.into()),
            _ => {
                let digit = |of: u8| DIGITS.get(usize::from(of)).copied().unwrap_or_default();
                form.extend(['%', digit(byte >> 4), digit(byte & 15)]);
            }
        }
    }
}

/// Why the host did not take a call.
///
/// ```
/// use whispercms::CallRefusal;
///
/// assert_eq!(CallRefusal::from_number(-5), CallRefusal::Room);
/// assert_eq!(CallRefusal::from_number(-99), CallRefusal::Other(-99));
/// assert_eq!(CallRefusal::Room.name(), "room");
/// assert_eq!(CallRefusal::Room.to_string(), "there is no room for another call");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CallRefusal {
    /// No service can be called where it was: in `start`, for example, or while the page is made.
    Phase,
    /// The site does not grant `call-services`, or `wait-for-services` for one that is waited for.
    Capability,
    /// The call is against the rules.
    Malformed,
    /// The service is not in the manifest, or the site does not grant it, or not for waiting.
    Service,
    /// Too many calls wait, are under way, or were handed over by this handler.
    Room,
    /// There were too many calls in this minute.
    Minute,
    /// Too many calls follow from each other, each made when the one before was answered.
    Chain,
    /// The time for waiting is used up.
    Time,
    /// A reason that this version of the SDK does not know, by its number.
    Other(i32),
}

impl CallRefusal {
    /// Every reason that has a name, in the order of their numbers.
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

    /// The reason with the number that the host gave.
    #[must_use]
    pub fn from_number(number: i32) -> Self {
        let known = Self::ALL.into_iter().find(|one| one.number() == number);
        known.unwrap_or(Self::Other(number))
    }

    /// Its number, which the host gives.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Phase => -1,
            Self::Capability => -2,
            Self::Malformed => -3,
            Self::Service => -4,
            Self::Room => -5,
            Self::Minute => -6,
            Self::Chain => -7,
            Self::Time => -8,
            Self::Other(number) => number,
        }
    }

    /// Its name, as test files and logs have it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Capability => "capability",
            Self::Malformed => "malformed",
            Self::Service => "service",
            Self::Room => "room",
            Self::Minute => "minute",
            Self::Chain => "chain",
            Self::Time => "time",
            Self::Other(_) => "other",
        }
    }

    /// What the host's `number` says of a call.
    pub(crate) fn result(number: i32) -> Result<(), Self> {
        match number {
            0 => Ok(()),
            other => Err(Self::from_number(other)),
        }
    }
}

impl fmt::Display for CallRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Phase => "no service can be called here",
            Self::Capability => "the site does not grant this capability",
            Self::Malformed => "the call is not written as it has to be",
            Self::Service => "the service is not declared, or the site does not grant it",
            Self::Room => "there is no room for another call",
            Self::Minute => "there were too many calls in this minute",
            Self::Chain => "too many calls follow from each other",
            Self::Time => "the time for waiting is used up",
            Self::Other(number) => {
                return write!(f, "the host's reason has the number {number}");
            }
        })
    }
}

impl std::error::Error for CallRefusal {}

/// Why a call that was taken has no answer. As text it is its name, such as `timed-out`.
///
/// ```
/// use whispercms::CallFailure;
///
/// assert_eq!(CallFailure::named("no-key"), CallFailure::NoKey);
/// assert_eq!(CallFailure::named("new"), CallFailure::Other);
/// assert_eq!(CallFailure::TimedOut.to_string(), "timed-out");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CallFailure {
    /// The name leads only to addresses that the grant does not permit.
    NotPermitted,
    /// The name leads nowhere.
    NotFound,
    /// The server's proxy is not reached, or refuses the call.
    NoProxy,
    /// Nobody answers at the addresses.
    NoConnection,
    /// The service cannot prove its name, or cannot encrypt.
    BadCertificate,
    /// The time was over. The service may have got the call.
    TimedOut,
    /// The connection ended before the answer did. The service may have got the call.
    BrokenOff,
    /// The answer is larger than one may be.
    TooLarge,
    /// What came is no answer, or compressed.
    BadAnswer,
    /// The key is in the answer, which is why nobody is told of it.
    GaveKey,
    /// The server does not have the key.
    NoKey,
    /// The service failed too often, and is left alone for a while.
    Paused,
    /// Something that this version of the SDK does not know.
    Other,
}

impl CallFailure {
    /// Every failure that has a name of its own.
    pub const ALL: [Self; 12] = [
        Self::NotPermitted,
        Self::NotFound,
        Self::NoProxy,
        Self::NoConnection,
        Self::BadCertificate,
        Self::TimedOut,
        Self::BrokenOff,
        Self::TooLarge,
        Self::BadAnswer,
        Self::GaveKey,
        Self::NoKey,
        Self::Paused,
    ];

    /// The failure with this name.
    #[must_use]
    pub fn named(name: &str) -> Self {
        let known = Self::ALL.into_iter().find(|one| one.name() == name);
        known.unwrap_or(Self::Other)
    }

    /// Its name, as the host, test files, and logs have it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotPermitted => "not-permitted",
            Self::NotFound => "not-found",
            Self::NoProxy => "no-proxy",
            Self::NoConnection => "no-connection",
            Self::BadCertificate => "bad-certificate",
            Self::TimedOut => "timed-out",
            Self::BrokenOff => "broken-off",
            Self::TooLarge => "too-large",
            Self::BadAnswer => "bad-answer",
            Self::GaveKey => "gave-key",
            Self::NoKey => "no-key",
            Self::Paused => "paused",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for CallFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl std::error::Error for CallFailure {}

/// Why there is no answer that was waited for.
///
/// ```
/// use whispercms::{CallFailure, CallRefusal, WaitError};
///
/// let late = WaitError::Failed(CallFailure::TimedOut);
/// assert_eq!(late.to_string(), "the service did not answer: timed-out");
/// let refused = WaitError::Refused(CallRefusal::Time);
/// assert_eq!(refused.to_string(), "the call is refused: the time for waiting is used up");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitError {
    /// The host did not take the call.
    Refused(CallRefusal),
    /// The service did not answer.
    Failed(CallFailure),
}

impl fmt::Display for WaitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => write!(f, "the call is refused: {refusal}"),
            Self::Failed(failure) => write!(f, "the service did not answer: {failure}"),
        }
    }
}

impl std::error::Error for WaitError {}

/// What a service answered. Whatever its status is, it is an answer, and what it says is not to be
/// trusted.
///
/// ```
/// use whispercms::ServiceAnswer;
///
/// let answer = ServiceAnswer::new(202)
///     .with_header("Content-Type", "application/json")
///     .with_content("{}");
/// assert_eq!((answer.status(), answer.header("content-type")), (202, Some("application/json")));
/// assert_eq!((answer.content(), answer.text()), (&b"{}"[..], Some("{}")));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceAnswer {
    status: u16,
    headers: Vec<(String, String)>,
    content: Vec<u8>,
}

impl ServiceAnswer {
    /// An answer with this status, without headers and content, for tests of handlers.
    #[must_use]
    pub const fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            content: Vec::new(),
        }
    }

    /// The same answer with one more header.
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        let name = name.to_ascii_lowercase();
        self.headers.push((name, value.to_owned()));
        self
    }

    /// The same answer with this content.
    #[must_use]
    pub fn with_content(mut self, content: impl Into<Vec<u8>>) -> Self {
        self.content = content.into();
        self
    }

    /// Its status, from 200 to 599.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// The first value of the header `name`, in capital letters or not.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let header = headers.find(|(one, _)| one.eq_ignore_ascii_case(name));
        header.map(|(_, value)| value.as_str())
    }

    /// The content, byte for byte.
    #[must_use]
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    /// The content, if it is UTF-8.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.content).ok()
    }
}

/// What came of a call that a plugin handed over.
///
/// ```
/// use whispercms::{CallFailure, Outcome, ServiceAnswer};
///
/// whispercms::service! { Mail = "api.mail.example" {} }
/// whispercms::service! { Spam = "spam.example" {} }
///
/// let sent = Outcome::new(&Mail, "17", Ok(ServiceAnswer::new(202)));
/// assert!(sent.is_from(&Mail) && !sent.is_from(&Spam));
/// assert_eq!((sent.note(), sent.result().map(ServiceAnswer::status)), ("17", Ok(202)));
///
/// let late = Outcome::new(&Mail, "17", Err(CallFailure::TimedOut));
/// assert_eq!(late.result(), Err(CallFailure::TimedOut));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    service: String,
    note: String,
    result: Result<ServiceAnswer, CallFailure>,
}

/// The same, as the host tells of it.
#[derive(Deserialize)]
struct Told {
    service: String,
    note: String,
    status: Option<u16>,
    #[serde(default)]
    headers: Vec<(String, String)>,
    /// The bytes of the content.
    #[serde(default)]
    content: usize,
    failure: Option<String>,
}

impl Outcome {
    /// What came of a call to the service with this `note`, for tests of handlers.
    #[must_use]
    pub fn new<S: Service>(_: &S, note: &str, result: Result<ServiceAnswer, CallFailure>) -> Self {
        Self {
            service: S::HOST.to_owned(),
            note: note.to_owned(),
            result,
        }
    }

    /// Reads what the host `told`, whose content of so many bytes `content` gives.
    pub(crate) fn read(
        told: &[u8],
        content: impl FnOnce(usize) -> Result<Vec<u8>, ReadError>,
    ) -> Option<Self> {
        let told: Told = serde_json::from_slice(told).ok()?;
        let result = match (told.failure, told.status) {
            (Some(failure), _) => Err(CallFailure::named(&failure)),
            (None, status) => Ok(ServiceAnswer {
                status: status?,
                headers: told.headers,
                content: content(told.content).ok()?,
            }),
        };
        Some(Self {
            service: told.service,
            note: told.note,
            result,
        })
    }

    /// The host of the service.
    #[must_use]
    pub fn service(&self) -> &str {
        &self.service
    }

    /// Whether it is of a call to this service.
    #[must_use]
    pub fn is_from<S: Service>(&self, _: &S) -> bool {
        self.service == S::HOST
    }

    /// The note of the call.
    #[must_use]
    pub fn note(&self) -> &str {
        &self.note
    }

    /// What the service answered.
    ///
    /// # Errors
    ///
    /// The [`CallFailure`], when there is no answer.
    pub const fn result(&self) -> Result<&ServiceAnswer, CallFailure> {
        match &self.result {
            Ok(answer) => Ok(answer),
            Err(failure) => Err(*failure),
        }
    }

    /// The same, as it was waited for.
    pub(crate) fn answer(self) -> Result<ServiceAnswer, CallFailure> {
        self.result
    }
}

/// A call that a [`Recorder`](crate::Recorder) was given.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedCall {
    /// The host of the service.
    pub service: String,
    /// What was asked.
    pub request: ServiceRequest,
    /// Whether the handler waited for the answer.
    pub waited: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl RecordedCall {
    /// Reads a call as the host is given it, if it is one.
    pub(crate) fn read(head: &[u8], message: &[u8], waited: bool) -> Option<Self> {
        #[derive(Deserialize)]
        struct Head {
            service: String,
            method: String,
            path: String,
            #[serde(default)]
            headers: Vec<(String, String)>,
            #[serde(default)]
            note: String,
            #[serde(default)]
            repeat: bool,
            seconds: Option<u8>,
        }
        let head: Head = serde_json::from_slice(head).ok()?;
        let mut methods = ServiceRequest::METHODS.into_iter();
        let method = methods.find(|method| head.method == *method)?;
        Some(Self {
            service: head.service,
            request: ServiceRequest {
                method,
                path: head.path,
                headers: head.headers,
                message: message.to_vec(),
                note: head.note,
                repeat: head.repeat,
                seconds: head.seconds,
            },
            waited,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Outcome {
    /// What came of `call`, as the host tells of it, and its content.
    pub(crate) fn told(
        call: &RecordedCall,
        result: Result<ServiceAnswer, CallFailure>,
    ) -> (Vec<u8>, Vec<u8>) {
        let (service, note) = (&call.service, &call.request.note);
        let (told, content) = match result {
            Ok(answer) => (
                serde_json::json!({
                    "content": answer.content.len(),
                    "headers": answer.headers,
                    "note": note,
                    "service": service,
                    "status": answer.status,
                }),
                answer.content,
            ),
            Err(failure) => (
                serde_json::json!({ "failure": failure.name(), "note": note, "service": service }),
                Vec::new(),
            ),
        };
        (told.to_string().into_bytes(), content)
    }
}
