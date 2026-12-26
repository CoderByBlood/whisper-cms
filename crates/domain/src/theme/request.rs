//! The request as a theme's handler reads it (data-model.md *The data that a theme gets*).

use std::collections::BTreeMap;

use jiff::Timestamp;
use serde_json::Value as Json;
use url::form_urlencoded;

use super::to_json;
use crate::extension::Event;
use crate::template::Value;

/// The most bytes that the values of a request's query take, as JSON. What is more is left out, so
/// that all of the request stays below 64 KiB.
const QUERY: usize = 32 << 10;

/// What the data of a request is made of.
#[derive(Clone, Copy, Debug)]
pub struct RouteRequest<'a> {
    /// The target of the route, as the manifest writes it.
    pub route: &'a str,
    /// The method of the route.
    pub method: &'a str,
    /// The path, as the visitor asked for it.
    pub path: &'a str,
    /// The query, as the visitor wrote it.
    pub query: Option<&'a str>,
    /// Every header of the request. Only those that events show are passed.
    pub headers: &'a [(&'a str, &'a [u8])],
    /// The values of the named segments of a theme's own address.
    pub segments: &'a BTreeMap<String, String>,
    /// The moment that the answer is made for.
    pub moment: Timestamp,
    /// The site.
    pub site: &'a Value,
    /// The kind of what was found.
    pub found: &'a str,
    /// The status that the page has whatever the answer says, when a plugin proposed one and the theme
    /// accepts it (specs/026-plugin-response-proposals research R8).
    pub status: Option<u16>,
    /// What each location of the theme shows, in short; `None` for a theme without locations, and for a feed
    /// (specs/034-navigation-menus contracts/host-interface.md).
    pub menus: Option<&'a Value>,
}

impl RouteRequest<'_> {
    /// The data, as JSON. The query is given as names with their values in order, decoded as a form
    /// is; `cut` names what was shortened, as in the event `request.received`.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use domain::template::Value;
    /// use domain::theme::RouteRequest;
    /// use jiff::Timestamp;
    ///
    /// let request = RouteRequest {
    ///     route: "home",
    ///     method: "GET",
    ///     path: "/",
    ///     query: Some("q=a+b&q=c"),
    ///     headers: &[("Cookie", b"secret"), ("Accept-Language", b"en")],
    ///     segments: &BTreeMap::new(),
    ///     moment: Timestamp::UNIX_EPOCH,
    ///     site: &Value::fields([]),
    ///     found: "home",
    ///     status: None,
    ///     menus: None,
    /// };
    /// assert_eq!(
    ///     request.to_json(),
    ///     r#"{"cut":[],"found":"home","headers":{"accept-language":"en"},"method":"GET","moment":"1970-01-01T00:00:00Z","path":"/","query":{"q":["a b","c"]},"route":"home","segments":{},"site":{}}"#
    /// );
    /// let gone = RouteRequest { status: Some(410), ..request };
    /// assert!(gone.to_json().ends_with(r#""site":{},"status":410}"#));
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let (query, whole) = query(self.query.unwrap_or_default());
        let (headers, mut cut) = headers(self.headers);
        if !whole {
            cut.insert(0, "query".to_owned());
        }
        let text = |text: &String| Value::text(text);
        let segments = self.segments.iter();
        let status = self.status.map(|status| Value::Integer(status.into()));
        let status = status.map(|status| ("status", status));
        let menus = self.menus.map(|menus| ("menus", menus.clone()));
        let fields = [
            ("route", Value::text(self.route)),
            ("method", Value::text(self.method)),
            ("path", Value::text(self.path)),
            ("query", query),
            (
                "segments",
                Value::fields(segments.map(|(name, value)| (name.as_str(), text(value)))),
            ),
            (
                "headers",
                Value::fields(
                    headers
                        .iter()
                        .map(|(name, value)| (name.as_str(), text(value))),
                ),
            ),
            ("cut", Value::list(cut.iter().map(text))),
            ("moment", Value::text(&self.moment.to_string())),
            ("site", self.site.clone()),
            ("found", Value::text(self.found)),
        ];
        to_json(
            &Value::fields(fields.into_iter().chain(status).chain(menus)),
            "request",
        )
    }
}

/// The names of `query` with their values, and whether all of them are there.
fn query(query: &str) -> (Value, bool) {
    let mut names: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut left = QUERY;
    let mut whole = true;
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        // Quotes, a colon, brackets, and commas come around each.
        let size = |text: &str| Json::from(text).to_string().len();
        let size = size(&name) + size(&value) + 5;
        if size > left {
            whole = false;
            break;
        }
        left -= size;
        let values = names.entry(name.into_owned()).or_default();
        values.push(Value::text(&value));
    }
    let names = names
        .iter()
        .map(|(name, values)| (name.as_str(), Value::list(values.iter().cloned())));
    (Value::fields(names), whole)
}

/// The headers of a request that events show, and which of them were cut, both exactly as in the
/// event `request.received`.
fn headers(headers: &[(&str, &[u8])]) -> (BTreeMap<String, String>, Vec<String>) {
    let event = Event::request("", "", None, None, headers);
    let data: Json = serde_json::from_str(event.data()).unwrap_or_default();
    let shown = data.get("headers").and_then(Json::as_object);
    let shown = shown.into_iter().flatten();
    let texts = shown
        .filter_map(|(name, value)| value.as_str().map(|text| (name.clone(), text.to_owned())));
    (texts.collect(), event.cut().to_vec())
}
