//! The events that the host dispatches to extensions, and what each carries
//! (specs/022-event-bus-phases research R1, R5).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use super::{Capability, Phase, PluginOrder};
use crate::content::{ContentChange, ContentKind};
use crate::discovery::{Answered, Entry};
use crate::feed::FeedFormat;
use crate::plugin_event::{EventShape, PluginEventName, PluginSubscription};
use crate::policy::ExtensionId;
use crate::repository::CommitId;

/// An event that extensions can subscribe to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventName {
    /// A request passed ingress, and is not for the health address.
    RequestReceived,
    /// The request's address was resolved to an item that visitors see.
    ContentResolved,
    /// The response's status and headers are known, and nothing is written yet.
    ResponseAnswering,
    /// The response was written, or writing it ended.
    ResponseSent,
    /// The server is ready, and does not listen yet.
    SystemStarted,
    /// The server was asked to stop, and refuses new requests.
    SystemStopping,
    /// Some entries are about to be written into the sitemap (specs/038-sitemaps-discovery research R4).
    SitemapEntries,
    /// The sitemap is about to be written, and other addresses can be added.
    SitemapAdditions,
    /// Visitors find published content different (specs/039-live-content-updates research R13).
    ContentChanged,
}

impl EventName {
    /// Every event there is, in the order of their numbers.
    pub const ALL: &'static [Self] = &[
        Self::RequestReceived,
        Self::ContentResolved,
        Self::ResponseAnswering,
        Self::ResponseSent,
        Self::SystemStarted,
        Self::SystemStopping,
        Self::SitemapEntries,
        Self::SitemapAdditions,
        Self::ContentChanged,
    ];

    /// The events that a step of a test can send. For the others it writes a sitemap
    /// (specs/038-sitemaps-discovery contracts/sdk.md).
    pub const SENT: &'static [Self] = &[
        Self::RequestReceived,
        Self::ContentResolved,
        Self::ResponseAnswering,
        Self::ResponseSent,
        Self::SystemStarted,
        Self::SystemStopping,
        Self::ContentChanged,
    ];

    /// The events that a theme can subscribe to as well as a plugin.
    pub const OF_THEMES: [Self; 2] = [Self::SitemapEntries, Self::SitemapAdditions];

    /// The name in manifests, reports, and metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RequestReceived => "request.received",
            Self::ContentResolved => "content.resolved",
            Self::ResponseAnswering => "response.answering",
            Self::ResponseSent => "response.sent",
            Self::SystemStarted => "system.started",
            Self::SystemStopping => "system.stopping",
            Self::SitemapEntries => "sitemap.entries",
            Self::SitemapAdditions => "sitemap.additions",
            Self::ContentChanged => "content.changed",
        }
    }

    /// The event named `name`.
    ///
    /// ```
    /// use domain::extension::EventName;
    ///
    /// assert_eq!(EventName::named("request.received"), Some(EventName::RequestReceived));
    /// assert_eq!(EventName::named("init"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }

    /// The number that the host passes to `whispercms_event`, in the order of [`Self::ALL`]. There is no 7: that
    /// is [an event of a plugin](crate::plugin_event::PluginEvent::NUMBER).
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::RequestReceived => 1,
            Self::ContentResolved => 2,
            Self::ResponseAnswering => 3,
            Self::ResponseSent => 4,
            Self::SystemStarted => 5,
            Self::SystemStopping => 6,
            Self::SitemapEntries => 8,
            Self::SitemapAdditions => 9,
            Self::ContentChanged => 10,
        }
    }

    /// Its family: `request`, `content`, `response`, `system`, or `sitemap`.
    #[must_use]
    pub fn family(self) -> &'static str {
        self.as_str().split('.').next().unwrap_or_default()
    }

    /// The capability that subscribing to it needs, if any: request-time events tell what visitors
    /// ask for, those of the sitemap decide what search engines find, and changes tell what is published.
    #[must_use]
    pub const fn needs(self) -> Option<Capability> {
        match self {
            Self::RequestReceived
            | Self::ContentResolved
            | Self::ResponseAnswering
            | Self::ResponseSent => Some(Capability::ObserveRequests),
            Self::SystemStarted | Self::SystemStopping => None,
            Self::SitemapEntries | Self::SitemapAdditions => Some(Capability::GuideCrawlers),
            Self::ContentChanged => Some(Capability::FollowContent),
        }
    }

    /// The phase in which its handlers run (research R6).
    #[must_use]
    pub const fn phase(self) -> Phase {
        match self {
            Self::RequestReceived | Self::ContentResolved | Self::ResponseAnswering => {
                Phase::Propose
            }
            Self::ResponseSent => Phase::Finalize,
            Self::SystemStarted | Self::SystemStopping | Self::ContentChanged => Phase::System,
            Self::SitemapEntries | Self::SitemapAdditions => Phase::Sitemap,
        }
    }

    /// Whether it is dispatched for a request, while a visitor may wait.
    #[must_use]
    pub const fn of_a_request(self) -> bool {
        matches!(self.needs(), Some(Capability::ObserveRequests))
    }

    /// What it shows an extension, for the administrator who decides.
    #[must_use]
    pub const fn shows(self) -> &'static str {
        match self {
            Self::RequestReceived => {
                "each visitor request: its method, path, query, and some of its headers"
            }
            Self::ContentResolved => "the kind and address of the item that a request asks for",
            Self::ResponseAnswering => "the status and some headers of each response",
            Self::ResponseSent => "the status and size of each response, and how long it took",
            Self::SystemStarted => "that the server is ready, and the commit it serves",
            Self::SystemStopping => "that the server stops, and the commit it served",
            Self::SitemapEntries => {
                "the kind, address, and date of each entry of the sitemap, before it is written"
            }
            Self::SitemapAdditions => "that the sitemap is about to be written",
            Self::ContentChanged => {
                "the kind and address of each published item that appears, changes, or is taken away"
            }
        }
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The most that an event may pass to an extension. Sizes are in bytes of its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventLimits;

impl EventLimits {
    /// All of an event's data.
    pub const EVENT: usize = 16 << 10;
    /// One value of it.
    pub const VALUE: usize = 4 << 10;
    /// What is kept for the names, the punctuation, and the list of what was cut.
    const FRAME: usize = 1 << 10;
}

/// The request headers that an event passes, when the request has them, in this order. No other
/// header is ever passed: not cookies, credentials, or anything that names the visitor's address.
pub const REQUEST_HEADERS: [&str; 9] = [
    "accept",
    "accept-language",
    "content-length",
    "content-type",
    "if-modified-since",
    "if-none-match",
    "origin",
    "referer",
    "user-agent",
];

/// The response headers that an event passes, when the response has them, in this order.
pub const RESPONSE_HEADERS: [&str; 6] = [
    "cache-control",
    "content-length",
    "content-type",
    "etag",
    "last-modified",
    "location",
];

/// One event with its data: canonical JSON, the same bytes on every platform, at most
/// [`EventLimits::EVENT`] long. Only the constructors make one, so nothing gets in that the rules
/// leave out.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Event {
    name: EventName,
    data: String,
    cut: Vec<String>,
}

impl Event {
    /// [`EventName::RequestReceived`] for a request with `method`, `path`, `query`, and `headers`, for a
    /// `feed` of a format or for something else, of which only those of [`REQUEST_HEADERS`] are passed,
    /// each the first time its name occurs, whatever its case.
    #[must_use]
    pub fn request(
        method: &str,
        path: &str,
        query: Option<&str>,
        feed: Option<FeedFormat>,
        headers: &[(&str, &[u8])],
    ) -> Self {
        let mut data = Data::new();
        data.text("method", method);
        data.text("path", path);
        match query {
            Some(query) => data.text("query", query),
            None => data.null("query"),
        }
        data.feed(feed);
        data.headers(&REQUEST_HEADERS, headers);
        data.finish(EventName::RequestReceived)
    }

    /// [`EventName::ContentResolved`] for an item of `kind` at `address`.
    #[must_use]
    pub fn content(kind: &ContentKind, address: &str) -> Self {
        let mut data = Data::new();
        data.text("kind", kind.name());
        data.text("address", address);
        data.finish(EventName::ContentResolved)
    }

    /// [`EventName::ResponseAnswering`] for a response with `status` and `headers`, a `feed` or not, of
    /// which only those of [`RESPONSE_HEADERS`] are passed.
    #[must_use]
    pub fn answering(status: u16, feed: Option<FeedFormat>, headers: &[(&str, &[u8])]) -> Self {
        let mut data = Data::new();
        data.number("status", u64::from(status));
        data.feed(feed);
        data.headers(&RESPONSE_HEADERS, headers);
        data.finish(EventName::ResponseAnswering)
    }

    /// [`EventName::ResponseSent`] for a response with `status`, a `feed` or not, of which `bytes` of the
    /// body were written, to the end when `complete`, `milliseconds` after the request was admitted.
    #[must_use]
    pub fn sent(
        status: u16,
        feed: Option<FeedFormat>,
        bytes: u64,
        complete: bool,
        milliseconds: u64,
    ) -> Self {
        let mut data = Data::new();
        data.number("status", u64::from(status));
        data.feed(feed);
        data.number("bytes", bytes);
        data.boolean("complete", complete);
        data.number("milliseconds", milliseconds);
        data.finish(EventName::ResponseSent)
    }

    /// [`EventName::SystemStarted`] of a server that serves `commit`.
    #[must_use]
    pub fn started(commit: &CommitId) -> Self {
        Self::system(EventName::SystemStarted, commit)
    }

    /// [`EventName::SystemStopping`] of a server that served `commit`.
    #[must_use]
    pub fn stopping(commit: &CommitId) -> Self {
        Self::system(EventName::SystemStopping, commit)
    }

    fn system(name: EventName, commit: &CommitId) -> Self {
        // Nothing of a commit id is ever cut, so there is no list of what was.
        Event {
            name,
            data: format!("{{\"commit\":\"{}\"}}", commit.as_str()),
            cut: Vec::new(),
        }
    }

    /// [`EventName::SitemapEntries`] for the first of `entries`, on a site with this `origin`, such as
    /// `https://example.com`: at most [`Answered::ENTRIES`], and as many as fit. Gives also how many these
    /// are, which is never 0 if there are any.
    #[must_use]
    pub fn entries<'a>(
        entries: impl IntoIterator<Item = &'a Entry>,
        origin: &str,
    ) -> (Self, usize) {
        let mut data = String::from("{\"entries\":[");
        let mut count = 0;
        for entry in entries.into_iter().take(Answered::ENTRIES) {
            let written = entry_data(entry, origin);
            // The comma before it, and the end.
            if data.len() + written.len() + 3 > EventLimits::EVENT {
                break;
            }
            if count > 0 {
                data.push(',');
            }
            data.push_str(&written);
            count += 1;
        }
        data.push_str("]}");
        let event = Self {
            name: EventName::SitemapEntries,
            data,
            cut: Vec::new(),
        };
        (event, count)
    }

    /// [`EventName::SitemapAdditions`] for the question with this `number`, from 0.
    #[must_use]
    pub fn additions(number: usize) -> Self {
        Self {
            name: EventName::SitemapAdditions,
            data: format!("{{\"number\":{number}}}"),
            cut: Vec::new(),
        }
    }

    /// At most so many changes are told at once.
    pub const CHANGES: usize = 50;

    /// [`EventName::ContentChanged`] for `changes`, in as many parts as they need, in their order: each has at most
    /// [`Self::CHANGES`]. No part for no changes.
    #[must_use]
    pub fn changed(changes: &[ContentChange]) -> Vec<Self> {
        // The names around the changes, and two numbers.
        const AROUND: usize = 80;
        let mut parts: Vec<(usize, String)> = Vec::new();
        for change in changes {
            let written = change.to_json();
            let fits = |(count, part): &&mut (usize, String)| {
                let long = part.len() + 1 + written.len() + AROUND;
                *count < Self::CHANGES && long <= EventLimits::EVENT
            };
            if let Some((count, part)) = parts.last_mut().filter(fits) {
                *count += 1;
                part.push(',');
                part.push_str(&written);
            } else {
                parts.push((1, written));
            }
        }
        let all = parts.len();
        let event =
            |(part, (_, changes)): (usize, (usize, String))| Self::part(&changes, part, all);
        (1..).zip(parts).map(event).collect()
    }

    /// The only part that tells `changes`, or as many of them as one part can. A test may tell none.
    pub(super) fn only_part(changes: &[ContentChange]) -> Self {
        let changes = changes.get(..Self::CHANGES).unwrap_or(changes);
        let written: Vec<String> = changes.iter().map(ContentChange::to_json).collect();
        Self::part(&written.join(","), 1, 1)
    }

    /// The `part` of `parts` that tells `changes`, which are JSON.
    fn part(changes: &str, part: usize, parts: usize) -> Self {
        Self {
            name: EventName::ContentChanged,
            data: format!("{{\"changes\":[{changes}],\"part\":{part},\"parts\":{parts}}}"),
            cut: Vec::new(),
        }
    }

    /// Which event it is.
    #[must_use]
    pub const fn name(&self) -> EventName {
        self.name
    }

    /// Its data, as the extension reads it.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The names of the values that were cut or changed, such as `path` or `headers.user-agent`.
    #[must_use]
    pub fn cut(&self) -> &[String] {
        &self.cut
    }
}

/// An `entry` of the sitemap of the site with this `origin`, as JSON. Its address is shorter than 2,048
/// characters, so it always fits into an event.
fn entry_data(entry: &Entry, origin: &str) -> String {
    let address = entry.address();
    let address = address.strip_prefix(origin).unwrap_or(address);
    let text = |value: &str| {
        let escaped: String = value.chars().map(escape).collect();
        format!("\"{escaped}\"")
    };
    let kind = entry.kind();
    let mut data = format!("{{\"kind\":\"{}\"", kind.as_str());
    if let Some(of) = kind.of() {
        let _ = write!(data, ",\"type\":{}", text(of));
    }
    let _ = write!(data, ",\"address\":{}", text(address));
    if let Some(changed) = entry.changed() {
        let _ = write!(data, ",\"changed\":\"{changed}\"");
    }
    if let Some(items) = entry.items() {
        let _ = write!(data, ",\"items\":{items}");
    }
    data.push('}');
    data
}

/// Makes the data of one event: an object whose values are added in the documented order.
struct Data {
    json: String,
    /// The bytes left for values.
    left: usize,
    cut: Vec<String>,
}

impl Data {
    fn new() -> Self {
        Self {
            json: String::from("{"),
            left: EventLimits::EVENT - EventLimits::FRAME,
            cut: Vec::new(),
        }
    }

    fn key(&mut self, name: &str) {
        if self.json.len() > 1 {
            self.json.push(',');
        }
        let _ = write!(self.json, "\"{name}\":");
    }

    fn text(&mut self, name: &str, value: &str) {
        self.key(name);
        let room = self.left.min(EventLimits::VALUE);
        let (quoted, whole) = quoted(value, room);
        self.left = self.left.saturating_sub(quoted.len());
        self.json.push_str(&quoted);
        if !whole {
            self.cut.push(name.to_owned());
        }
    }

    /// The format of the feed that the request is for, or `null` when it is for none.
    fn feed(&mut self, feed: Option<FeedFormat>) {
        match feed {
            Some(format) => self.text("feed", format.as_str()),
            None => self.null("feed"),
        }
    }

    fn null(&mut self, name: &str) {
        self.key(name);
        self.json.push_str("null");
    }

    fn number(&mut self, name: &str, value: u64) {
        self.key(name);
        let _ = write!(self.json, "{value}");
    }

    fn boolean(&mut self, name: &str, value: bool) {
        self.key(name);
        let _ = write!(self.json, "{value}");
    }

    /// The headers of `passed` that `headers` has, each the first time its name occurs.
    fn headers(&mut self, passed: &[&str], headers: &[(&str, &[u8])]) {
        self.key("headers");
        self.json.push('{');
        let mut first = true;
        for name in passed {
            let value = headers
                .iter()
                .find(|(one, _)| one.eq_ignore_ascii_case(name))
                .map(|(_, value)| *value);
            let Some(value) = value else { continue };
            if !first {
                self.json.push(',');
            }
            first = false;
            let _ = write!(self.json, "\"{name}\":");
            let (text, changed) = visible(value);
            let room = self.left.min(EventLimits::VALUE);
            let (quoted, whole) = quoted(&text, room);
            self.left = self.left.saturating_sub(quoted.len());
            self.json.push_str(&quoted);
            if changed || !whole {
                self.cut.push(format!("headers.{name}"));
            }
        }
        self.json.push('}');
    }

    fn finish(mut self, name: EventName) -> Event {
        self.key("cut");
        self.json.push('[');
        let names: Vec<String> = self.cut.iter().map(|one| format!("\"{one}\"")).collect();
        self.json.push_str(&names.join(","));
        self.json.push_str("]}");
        Event {
            name,
            data: self.json,
            cut: self.cut,
        }
    }
}

/// `value` as a JSON string of at most `room` bytes, quotes included, and whether all of it is in
/// it. It is cut at a character.
fn quoted(value: &str, room: usize) -> (String, bool) {
    let mut out = String::from("\"");
    let mut whole = true;
    for character in value.chars() {
        let escaped = escape(character);
        if out.len() + escaped.len() + 1 > room {
            whole = false;
            break;
        }
        out.push_str(&escaped);
    }
    out.push('"');
    (out, whole)
}

/// `character` as JSON writes it inside a string.
fn escape(character: char) -> String {
    match character {
        '"' => "\\\"".to_owned(),
        '\\' => "\\\\".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        control if u32::from(control) < 0x20 => format!("\\u{:04x}", u32::from(control)),
        other => other.to_string(),
    }
}

/// `value` with every byte that is not visible ASCII or a space replaced by U+FFFD, and whether any
/// was.
fn visible(value: &[u8]) -> (String, bool) {
    let shown = |byte: &u8| byte.is_ascii_graphic() || *byte == b' ' || *byte == b'\t';
    let changed = !value.iter().all(shown);
    let text = value
        .iter()
        .map(|byte| {
            if shown(byte) {
                char::from(*byte)
            } else {
                char::REPLACEMENT_CHARACTER
            }
        })
        .collect();
    (text, changed)
}

/// A plugin that subscribes to an event of another (specs/081-plugin-events).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscriber {
    /// The plugin.
    pub extension: ExtensionId,
    /// The values that it gets.
    pub shape: EventShape,
    /// Whether it is granted `observe-requests`, without which it is not told of what is emitted
    /// during the events of a request.
    pub observes: bool,
}

/// Which extensions receive each event, registered once when a server starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subscriptions {
    by_event: BTreeMap<EventName, Vec<ExtensionId>>,
    of_plugins: BTreeMap<PluginEventName, Vec<Subscriber>>,
}

impl Subscriptions {
    /// The subscriptions of `extensions`, each with the events it receives. Each event's
    /// extensions are kept in this `order`, and those that it does not name after the others, in the
    /// order of their full names; each once.
    #[must_use]
    pub fn new<'a>(
        order: &PluginOrder,
        extensions: impl IntoIterator<Item = (&'a ExtensionId, &'a BTreeSet<EventName>)>,
    ) -> Self {
        let mut by_event: BTreeMap<EventName, BTreeSet<(usize, ExtensionId)>> = BTreeMap::new();
        for (id, events) in extensions {
            let place = (order.rank(id), id);
            for event in events {
                by_event
                    .entry(*event)
                    .or_default()
                    .insert((place.0, place.1.clone()));
            }
        }
        let by_event = by_event
            .into_iter()
            .map(|(event, ids)| (event, ids.into_iter().map(|(_, id)| id).collect()))
            .collect();
        Self {
            by_event,
            ..Self::default()
        }
    }

    /// These, and the subscriptions of `plugins` to events of other plugins, each with whether it is
    /// granted `observe-requests`. The subscribers of each event are kept in the same `order`.
    #[must_use]
    pub fn with_plugin_events<'a>(
        mut self,
        order: &PluginOrder,
        plugins: impl IntoIterator<
            Item = (
                &'a ExtensionId,
                &'a BTreeMap<PluginEventName, PluginSubscription>,
                bool,
            ),
        >,
    ) -> Self {
        for (id, listens, observes) in plugins {
            for (event, subscription) in listens {
                let subscriber = Subscriber {
                    extension: id.clone(),
                    shape: subscription.shape.clone(),
                    observes,
                };
                let all = self.of_plugins.entry(event.clone()).or_default();
                all.push(subscriber);
                let rank = |of: &Subscriber| order.rank(&of.extension);
                all.sort_by(|one, other| {
                    let by_name = || one.extension.cmp(&other.extension);
                    rank(one).cmp(&rank(other)).then_with(by_name)
                });
            }
        }
        self
    }

    /// The plugins that subscribe to `event` of another, in the order they are invoked.
    #[must_use]
    pub fn subscribers(&self, event: &PluginEventName) -> &[Subscriber] {
        self.of_plugins.get(event).map_or(&[], Vec::as_slice)
    }

    /// The extensions that receive `event`, in the order they are invoked.
    #[must_use]
    pub fn handlers(&self, event: EventName) -> &[ExtensionId] {
        self.by_event.get(&event).map_or(&[], Vec::as_slice)
    }

    /// How many handlers a request has before its response is written: those of
    /// `request.received`, `content.resolved`, and `response.answering`.
    #[must_use]
    pub fn request_handlers(&self) -> usize {
        [
            EventName::RequestReceived,
            EventName::ContentResolved,
            EventName::ResponseAnswering,
        ]
        .into_iter()
        .map(|event| self.handlers(event).len())
        .sum()
    }

    /// Whether nothing is subscribed to any event of a request.
    #[must_use]
    pub fn none_for_requests(&self) -> bool {
        EventName::ALL
            .iter()
            .filter(|event| event.of_a_request())
            .all(|event| self.handlers(*event).is_empty())
    }

    /// Whether nothing is subscribed at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_event.is_empty() && self.of_plugins.is_empty()
    }

    /// One line for each event and its extensions, for fingerprints.
    #[must_use]
    pub fn text(&self) -> String {
        let events = self.by_event.iter().map(|(event, ids)| {
            let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
            format!("{event} {}\n", ids.join(" "))
        });
        let of_plugins = self.of_plugins.iter().map(|(event, all)| {
            let ids: Vec<_> = all.iter().map(|one| one.extension.to_string()).collect();
            format!("{event} {}\n", ids.join(" "))
        });
        events.chain(of_plugins).collect()
    }
}
