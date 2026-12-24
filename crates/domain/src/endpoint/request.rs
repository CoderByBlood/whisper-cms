//! A request as the handler of an endpoint reads it (contracts/host-interface.md).

use std::collections::BTreeMap;

use jiff::Timestamp;
use serde_json::{Map, Value as Json, json};
use url::form_urlencoded;

use super::{Endpoint, EndpointName};

/// What a handler is told of a request, besides the message itself.
#[derive(Clone, Copy, Debug)]
pub struct EndpointRequest<'a> {
    /// The endpoint's name.
    pub name: &'a EndpointName,
    /// What is declared of it.
    pub endpoint: &'a Endpoint,
    /// The path, as the caller wrote it.
    pub path: &'a str,
    /// The values of the named segments.
    pub segments: &'a BTreeMap<String, String>,
    /// The query, as the caller wrote it.
    pub query: Option<&'a str>,
    /// Every header of the request. Only those that the endpoint declares are passed.
    pub headers: &'a [(&'a str, &'a [u8])],
    /// The moment at which the request is answered.
    pub moment: Timestamp,
    /// The bytes of the message.
    pub message: usize,
}

impl EndpointRequest<'_> {
    /// The data, as canonical JSON. The query is decoded as a form is. Several headers of one name are
    /// joined by `, `, and bytes that are no text become `�`. Nothing is cut.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use domain::endpoint::{Endpoint, EndpointName, EndpointRequest, WrittenEndpoint};
    /// use jiff::Timestamp;
    ///
    /// let written = WrittenEndpoint {
    ///     method: Some("GET"),
    ///     path: Some("events.ics"),
    ///     ..WrittenEndpoint::default()
    /// };
    /// let request = EndpointRequest {
    ///     name: &EndpointName::new("calendar").unwrap(),
    ///     endpoint: &Endpoint::read(&written).unwrap(),
    ///     path: "/_whisper/plugins/acme/shop/events.ics",
    ///     segments: &BTreeMap::new(),
    ///     query: Some("q=a+b"),
    ///     headers: &[("Cookie", b"secret")],
    ///     moment: Timestamp::UNIX_EPOCH,
    ///     message: 0,
    /// };
    /// assert_eq!(
    ///     request.to_json(),
    ///     r#"{"endpoint":"calendar","headers":{},"message":0,"method":"GET","moment":"1970-01-01T00:00:00Z","path":"/_whisper/plugins/acme/shop/events.ics","query":{"q":["a b"]},"segments":{}}"#
    /// );
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut query: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        let given = self.query.unwrap_or_default().as_bytes();
        for (name, value) in form_urlencoded::parse(given) {
            let values = query.entry(name.into_owned()).or_default();
            values.push(Json::from(value));
        }
        let headers = self.endpoint.headers().iter().filter_map(|asked| {
            let values = self.headers.iter().filter(|(name, _)| {
                // Names are ASCII.
                name.eq_ignore_ascii_case(asked.as_str())
            });
            let values: Vec<_> = values
                .map(|(_, value)| String::from_utf8_lossy(value))
                .collect();
            (!values.is_empty()).then(|| (asked.as_str().to_owned(), values.join(", ").into()))
        });
        json!({
            "endpoint": self.name.as_str(),
            "headers": headers.collect::<Map<_, _>>(),
            "message": self.message,
            "method": self.endpoint.method().as_str(),
            "moment": self.moment.to_string(),
            "path": self.path,
            "query": query,
            "segments": self.segments,
        })
        .to_string()
    }
}
