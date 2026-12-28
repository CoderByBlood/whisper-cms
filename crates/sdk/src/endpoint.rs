//! Addresses at which a plugin answers: [`endpoint!`](crate::endpoint), which declares one, and the
//! request that its handler gets (specs/027-plugin-endpoints contracts/sdk.md).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::section::same;

/// Declares an address at which the plugin answers.
///
/// It is below `/_whisper/plugins/<publisher>/<name>/`, and a part of the path in braces is any one
/// segment. `GET` reads something, and answers `HEAD` too; `POST` receives a message. The comment
/// above tells administrators what it is for. In the braces after it there may be, each once:
///
/// | Field | Meaning |
/// |-------|---------|
/// | `headers: ["webhook-id"]` | the headers of a request that the handler is given |
/// | `largest_message: 16_384` | the most bytes of a message, up to 1 MiB; 64 KiB without it |
/// | `signature: Stripe("signing")` | the form of the signature that proves who sent a message, one of [`Signature`], and the secret's name |
/// | `token: ("X-Token", "signing")` | the header that has the secret itself, and the secret's name |
///
/// Without `signature` or `token`, anybody can send messages to it.
///
/// ```
/// use whispercms::{Answer, EndpointRequest, Host, Recorder};
///
/// whispercms::endpoint! {
///     /// The payment provider says that an order was paid.
///     pub OrderPaid = POST "order-paid" at "orders/{number}/paid" {
///         headers: ["webhook-id"],
///         largest_message: 16_384,
///         signature: Stripe("signing"),
///     }
/// }
///
/// whispercms::endpoint! {
///     /// What happens soon, for calendars.
///     Calendar = GET "calendar" at "events.ics" {}
/// }
///
/// fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
///     let Some(number) = request.segment("number") else {
///         return Answer::status(400);
///     };
///     let _ = host.info(&format!("{number} was paid"));
///     Answer::json(&format!("{{\"order\":\"{number}\"}}"))
/// }
///
/// fn calendar(_: &EndpointRequest, _: &impl Host) -> Answer {
///     Answer::calendar("BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n")
/// }
///
/// whispercms::plugin! {
///     endpoints: [OrderPaid => order_paid, Calendar => calendar],
/// }
///
/// let request = EndpointRequest::new().with_segment("number", "17");
/// let answer = order_paid(&request, &Recorder::new());
/// assert_eq!(answer, Answer::json(r#"{"order":"17"}"#));
/// assert_eq!(answer.check(), Ok(()));
/// ```
///
/// A `GET` has no message, and so neither a signature nor a largest one (E0080):
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = GET "orders" at "orders" { signature: Github("signing") } }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = GET "orders" at "orders" { largest_message: 100 } }
/// ```
///
/// Nor is there one of another method, or with a name, a path, or a limit that none can have (E0080):
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = PUT "orders" at "orders" {} }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = POST "Orders" at "orders" {} }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = POST "orders" at "/orders" {} }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::endpoint! { Orders = POST "orders" at "orders" { largest_message: 2_000_000 } }
/// ```
///
/// Only one of `signature` and `token` proves who sent a message (E0080), and there is no other field
/// (E0560):
///
/// ```compile_fail,E0080
/// whispercms::endpoint! {
///     Orders = POST "orders" at "orders" {
///         signature: Github("signing"),
///         token: ("X-Token", "signing"),
///     }
/// }
/// ```
///
/// ```compile_fail,E0560
/// whispercms::endpoint! { Orders = POST "orders" at "orders" { largest: 100 } }
/// ```
///
/// Each has a handler (E0308), and no two have the same name (E0080):
///
/// ```compile_fail,E0308
/// whispercms::endpoint! { Orders = POST "orders" at "orders" {} }
///
/// whispercms::plugin! { endpoints: [Orders] }
/// ```
///
/// ```compile_fail,E0080
/// # use whispercms::{Answer, EndpointRequest, Host};
/// whispercms::endpoint! { Orders = POST "orders" at "orders" {} }
/// whispercms::endpoint! { Again = POST "orders" at "again" {} }
///
/// fn orders(_: &EndpointRequest, _: &impl Host) -> Answer { Answer::status(202) }
///
/// whispercms::plugin! { endpoints: [Orders => orders, Again => orders] }
/// ```
#[macro_export]
macro_rules! endpoint {
    (
        $(#[$($attribute:tt)*])*
        $visible:vis $endpoint:ident = $method:ident $name:literal at $path:literal {
            $($field:ident : $value:expr),* $(,)?
        }
    ) => {
        $(#[$($attribute)*])*
        #[derive(Clone, Copy, Debug)]
        $visible struct $endpoint;

        impl $crate::Endpoint for $endpoint {
            const NAME: &'static str = $name;
            // A declaration of every field leaves nothing for `..NONE` to fill.
            #[allow(clippy::needless_update)]
            const DECLARED: $crate::__private::DeclaredEndpoint =
                $crate::__private::DeclaredEndpoint {
                    name: $name,
                    about: &[$($crate::__whispercms_about!($($attribute)*)),*],
                    method: stringify!($method),
                    path: $path,
                    $($field: $crate::__whispercms_endpoint_field!($field $value),)*
                    ..$crate::__private::DeclaredEndpoint::NONE
                };
        }

        const _: () =
            $crate::__private::check_endpoint(&<$endpoint as $crate::Endpoint>::DECLARED);
    };
}

/// The value of a field of [`endpoint!`], as [`DeclaredEndpoint`] has it.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_endpoint_field {
    (headers $value:expr) => {
        &$value
    };
    (signature $value:expr) => {{
        use $crate::Signature::*;
        ::core::option::Option::Some($value)
    }};
    ($other:ident $value:expr) => {
        ::core::option::Option::Some($value)
    };
}

/// An address at which a plugin answers. Only [`endpoint!`](crate::endpoint) makes types for them.
pub trait Endpoint {
    /// Its name, such as `order-paid`.
    const NAME: &'static str;

    /// What the manifest says of it.
    #[doc(hidden)]
    const DECLARED: DeclaredEndpoint;
}

/// How the service that sends a message signs it, each with the name of the secret, such as `signing`.
///
/// ```
/// use whispercms::Signature;
///
/// assert_eq!(Signature::StandardWebhooks("signing").parts(), ("standard-webhooks", "signing"));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    /// As GitHub does.
    Github(&'static str),
    /// As Forgejo does.
    Forgejo(&'static str),
    /// As Stripe does.
    Stripe(&'static str),
    /// As Shopify does.
    Shopify(&'static str),
    /// As Slack does.
    Slack(&'static str),
    /// As Standard Webhooks say, which many services use.
    StandardWebhooks(&'static str),
}

impl Signature {
    /// The name of the form in manifests, and that of the secret.
    #[must_use]
    pub const fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Github(secret) => ("github", secret),
            Self::Forgejo(secret) => ("forgejo", secret),
            Self::Stripe(secret) => ("stripe", secret),
            Self::Shopify(secret) => ("shopify", secret),
            Self::Slack(secret) => ("slack", secret),
            Self::StandardWebhooks(secret) => ("standard-webhooks", secret),
        }
    }
}

/// What a manifest says of an endpoint.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct DeclaredEndpoint {
    /// Its name.
    pub name: &'static str,
    /// The lines of the comment above it, and `None` for each other attribute.
    pub about: &'static [Option<&'static str>],
    /// Its method.
    pub method: &'static str,
    /// Its path below the plugin's address.
    pub path: &'static str,
    /// The headers that its handler is given.
    pub headers: &'static [&'static str],
    /// The most bytes of a message.
    pub largest_message: Option<usize>,
    /// The form of the signature, and the name of its secret.
    pub signature: Option<Signature>,
    /// The header of the token, and the name of its secret.
    pub token: Option<(&'static str, &'static str)>,
}

impl DeclaredEndpoint {
    /// One that says nothing.
    pub const NONE: Self = Self {
        name: "",
        about: &[],
        method: "",
        path: "",
        headers: &[],
        largest_message: None,
        signature: None,
        token: None,
    };
}

/// Whether `text` is a name as those of endpoints and secrets are.
const fn named(text: &str) -> bool {
    let mut rest = text.as_bytes();
    let first = matches!(rest, [first, ..] if first.is_ascii_lowercase());
    let ends = matches!(rest, [.., last] if *last != b'-');
    while let [byte, more @ ..] = rest {
        if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-') {
            return false;
        }
        rest = more;
    }
    first && ends && text.len() <= 32
}

/// Whether `path` has segments, none of them empty, without spaces and what a path cannot have. The
/// build checks more.
const fn is_path(path: &str) -> bool {
    let mut rest = path.as_bytes();
    let mut empty = true;
    while let [byte, more @ ..] = rest {
        let separates = *byte == b'/';
        if separates && empty || !byte.is_ascii_graphic() || matches!(*byte, b'?' | b'#' | b'\\') {
            return false;
        }
        empty = separates;
        rest = more;
    }
    !empty
}

/// Stops the compiler when `endpoint` is none that a manifest can have.
#[doc(hidden)]
pub const fn check_endpoint(endpoint: &DeclaredEndpoint) {
    let reads = same(endpoint.method.as_bytes(), b"GET");
    assert!(
        reads || same(endpoint.method.as_bytes(), b"POST"),
        "the method of an endpoint is `GET` or `POST`"
    );
    assert!(
        named(endpoint.name),
        "the name of an endpoint has at most 32 lower-case letters, digits, and `-`, beginning with a \
         letter and not ending with `-`"
    );
    assert!(
        is_path(endpoint.path),
        "the path of an endpoint is below the plugin's address, such as `orders/paid`, and \
         neither begins nor ends with `/`"
    );
    if let Some(bytes) = endpoint.largest_message {
        assert!(!reads, "a `GET` has no message, and so no largest one");
        assert!(
            bytes >= 1 && bytes <= 1 << 20,
            "the largest message is from 1 to 1048576 bytes"
        );
    }
    if let Some(signature) = endpoint.signature {
        assert!(!reads, "a `GET` has no message that could be signed");
        assert!(
            endpoint.token.is_none(),
            "an endpoint has either a `signature` or a `token`"
        );
        check_secret(signature.parts().1);
    }
    if let Some((_, secret)) = endpoint.token {
        check_secret(secret);
    }
}

/// Whether `text` has at least one character, and only visible ones of ASCII without `:`.
pub(crate) const fn is_visible(text: &str) -> bool {
    let mut rest = text.as_bytes();
    while let [byte, more @ ..] = rest {
        if !byte.is_ascii_graphic() || *byte == b':' {
            return false;
        }
        rest = more;
    }
    !text.is_empty()
}

/// Stops the compiler when `secret` is no name of a secret.
pub(crate) const fn check_secret(secret: &str) {
    assert!(
        named(secret),
        "the name of a secret has at most 32 lower-case letters, digits, and `-`, beginning with a \
         letter and not ending with `-`"
    );
}

/// The number of the endpoint called `name` among `all`: its place in the order of the names. Stops the
/// compiler when two have it.
#[doc(hidden)]
#[must_use]
pub const fn endpoint_number(name: &str, mut all: &[DeclaredEndpoint]) -> i32 {
    let (mut before, mut equal) = (0, 0);
    while let [one, rest @ ..] = all {
        if same(one.name.as_bytes(), name.as_bytes()) {
            equal += 1;
        } else if less(one.name.as_bytes(), name.as_bytes()) {
            before += 1;
        }
        all = rest;
    }
    assert!(equal == 1, "two endpoints have the same name");
    before
}

/// Whether `a` comes before `b`.
const fn less(mut a: &[u8], mut b: &[u8]) -> bool {
    loop {
        match (a, b) {
            ([x, more_a @ ..], [y, more_b @ ..]) if *x == *y => {
                a = more_a;
                b = more_b;
            }
            ([x, ..], [y, ..]) => return *x < *y,
            (_, rest) => return !rest.is_empty(),
        }
    }
}

/// A request to an endpoint. What proved who sent it is not in it.
///
/// ```
/// use whispercms::EndpointRequest;
///
/// let request = EndpointRequest::new()
///     .with_segment("number", "17")
///     .with_query("source", "shop")
///     .with_header("Webhook-Id", "m_1")
///     .with_message("paid");
/// assert_eq!(request.segment("number"), Some("17"));
/// assert_eq!((request.query("source"), request.query("q")), (Some("shop"), None));
/// assert_eq!(request.header("webhook-id"), Some("m_1"));
/// assert_eq!((request.message(), request.text()), (&b"paid"[..], Some("paid")));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EndpointRequest {
    /// Its method: `GET`, also when a caller asks only for the headers, or `POST`.
    pub method: String,
    /// The path, as the caller wrote it.
    pub path: String,
    /// When it arrived, such as `2026-12-23T10:00:00Z`.
    pub moment: String,
    segments: BTreeMap<String, String>,
    query: BTreeMap<String, Vec<String>>,
    headers: BTreeMap<String, String>,
    message: Vec<u8>,
}

/// The same, as the host tells of it.
#[derive(Deserialize)]
struct Told {
    method: String,
    path: String,
    moment: String,
    segments: BTreeMap<String, String>,
    query: BTreeMap<String, Vec<String>>,
    headers: BTreeMap<String, String>,
    /// The bytes of the message.
    message: usize,
}

impl EndpointRequest {
    /// A request with nothing in it, for tests of handlers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads what the host `told` of a request, whose message of so many bytes `message` gives.
    pub(crate) fn read(
        told: &[u8],
        message: impl FnOnce(usize) -> Option<Vec<u8>>,
    ) -> Option<Self> {
        let told: Told = serde_json::from_slice(told).ok()?;
        Some(Self {
            method: told.method,
            path: told.path,
            moment: told.moment,
            segments: told.segments,
            query: told.query,
            headers: told.headers,
            message: message(told.message)?,
        })
    }

    /// The segment of the path that the endpoint calls `name`, decoded.
    #[must_use]
    pub fn segment(&self, name: &str) -> Option<&str> {
        self.segments.get(name).map(String::as_str)
    }

    /// The first value called `name` in the query.
    #[must_use]
    pub fn query(&self, name: &str) -> Option<&str> {
        self.queries(name).first().map(String::as_str)
    }

    /// Every value called `name` in the query.
    #[must_use]
    pub fn queries(&self, name: &str) -> &[String] {
        self.query.get(name).map_or(&[], Vec::as_slice)
    }

    /// The header `name`, if the endpoint asks for it and the caller sent it.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let value = self.headers.get(&name.to_ascii_lowercase());
        value.map(String::as_str)
    }

    /// The message, byte for byte.
    #[must_use]
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// The message, if it is UTF-8.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.message).ok()
    }

    /// The same request, whose segment `name` is `value`.
    #[must_use]
    pub fn with_segment(mut self, name: &str, value: &str) -> Self {
        self.segments.insert(name.to_owned(), value.to_owned());
        self
    }

    /// The same request with one more `value` called `name` in the query.
    #[must_use]
    pub fn with_query(mut self, name: &str, value: &str) -> Self {
        let values = self.query.entry(name.to_owned()).or_default();
        values.push(value.to_owned());
        self
    }

    /// The same request with the header `name`.
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        let name = name.to_ascii_lowercase();
        self.headers.insert(name, value.to_owned());
        self
    }

    /// The same request with this `message`.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<Vec<u8>>) -> Self {
        self.message = message.into();
        self
    }
}
