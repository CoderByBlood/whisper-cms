//! The table of handlers, and the dispatcher that calls them (specs/024-extension-sdk
//! data-model.md, *Handler registration*).

use crate::host::{read_all, read_data, read_event, read_outcome};
use crate::plugin_event::{Values, told};
use crate::{
    Answer, ContentChanged, ContentResolved, EndpointRequest, Event, Host, Outcome, ReadError,
    RequestReceived, ResponseAnswering, ResponseSent, SystemStarted, SystemStopping,
};

/// A handler of the event `E`, given the host `H`.
pub type Handler<E, H> = fn(&E, &H);

/// What handles the events of other plugins, each given by its name and its values. Only
/// [`plugin!`](crate::plugin) makes one.
pub type PluginHandlers<H> = fn(&H, &str, &Values) -> Result<(), ReadError>;

/// What answers at the endpoints, each given by its number. Only [`plugin!`](crate::plugin) makes one.
pub type EndpointHandlers<H> = fn(&H, i32, &EndpointRequest) -> Option<Answer>;

/// What decides about the sitemap, given the question of the host. Only [`plugin!`](crate::plugin) and
/// [`theme!`](crate::theme!) make one.
pub type SitemapHandler<H> = fn(&H, &[u8]) -> Result<(), ReadError>;

/// The number by which the host asks about entries of the sitemap.
const ENTRIES: i32 = 8;

/// The number by which the host asks what to add to the sitemap.
const ADDITIONS: i32 = 9;

/// The number by which the host tells of an event of another plugin.
const OF_A_PLUGIN: i32 = 7;

/// The handlers of a plugin: one for each event that it handles, and its start. Only
/// [`plugin!`](crate::plugin) makes one.
///
/// ```
/// use whispercms::{Handlers, Recorder};
///
/// let none: Handlers<Recorder> = Handlers::NONE;
/// assert!(none.request_received.is_none() && none.start.is_none());
/// ```
#[derive(Debug)]
pub struct Handlers<H> {
    /// Called once when a server starts, before it listens.
    pub start: Option<fn(&H)>,
    /// `request.received`.
    pub request_received: Option<Handler<RequestReceived, H>>,
    /// `content.resolved`.
    pub content_resolved: Option<Handler<ContentResolved, H>>,
    /// `response.answering`.
    pub response_answering: Option<Handler<ResponseAnswering, H>>,
    /// `response.sent`.
    pub response_sent: Option<Handler<ResponseSent, H>>,
    /// `system.started`.
    pub system_started: Option<Handler<SystemStarted, H>>,
    /// `system.stopping`.
    pub system_stopping: Option<Handler<SystemStopping, H>>,
    /// `content.changed`.
    pub content_changed: Option<Handler<ContentChanged, H>>,
    /// The events of other plugins that [`plugin!`](crate::plugin) lists in `events`: handles the one with this name, or
    /// does nothing.
    pub plugin_events: Option<PluginHandlers<H>>,
    /// The endpoints that [`plugin!`](crate::plugin) lists in `endpoints`: answers at the one with this
    /// number, if there is one.
    pub endpoints: Option<EndpointHandlers<H>>,
    /// What came of the calls to the services that [`plugin!`](crate::plugin) lists in `services`.
    pub services: Option<Handler<Outcome, H>>,
    /// `sitemap.entries`.
    pub sitemap: Option<SitemapHandler<H>>,
    /// `sitemap.additions`.
    pub sitemap_additions: Option<SitemapHandler<H>>,
}

impl<H> Handlers<H> {
    /// No handler at all.
    pub const NONE: Self = Self {
        start: None,
        request_received: None,
        content_resolved: None,
        response_answering: None,
        response_sent: None,
        system_started: None,
        system_stopping: None,
        content_changed: None,
        plugin_events: None,
        endpoints: None,
        services: None,
        sitemap: None,
        sitemap_additions: None,
    };
}

/// That handling an event failed, and the reason was written to the log. The export traps.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed;

/// Calls the handler of the event numbered `event`, whose data has `length` bytes: an event without
/// a handler makes no call to the host; another is read and decoded first. Only the exports of
/// [`plugin!`](crate::plugin) call it.
///
/// # Errors
///
/// [`Failed`], after writing the reason at the error level, when the event cannot be read.
#[doc(hidden)]
pub fn dispatch<H: Host>(
    host: &H,
    event: i32,
    length: i32,
    handlers: &Handlers<H>,
) -> Result<(), Failed> {
    let capacity = usize::try_from(length).unwrap_or(0);
    match event {
        RequestReceived::NUMBER => run(host, capacity, handlers.request_received),
        ContentResolved::NUMBER => run(host, capacity, handlers.content_resolved),
        ResponseAnswering::NUMBER => run(host, capacity, handlers.response_answering),
        ResponseSent::NUMBER => run(host, capacity, handlers.response_sent),
        SystemStarted::NUMBER => run(host, capacity, handlers.system_started),
        SystemStopping::NUMBER => run(host, capacity, handlers.system_stopping),
        ContentChanged::NUMBER => run(host, capacity, handlers.content_changed),
        OF_A_PLUGIN => run_plugin_event(host, capacity, handlers.plugin_events),
        ENTRIES => run_sitemap(host, capacity, ("sitemap.entries", handlers.sitemap)),
        ADDITIONS => {
            let handler = ("sitemap.additions", handlers.sitemap_additions);
            run_sitemap(host, capacity, handler)
        }
        _ => Ok(()),
    }
}

/// Answers the request to the endpoint numbered `number`, whose data has `length` bytes. Only the exports
/// of [`plugin!`](crate::plugin) call it.
///
/// # Errors
///
/// [`Failed`], after writing the reason at the error level, when there is no such endpoint, or the
/// request cannot be read.
#[doc(hidden)]
pub fn answer<H: Host>(
    host: &H,
    number: i32,
    length: i32,
    handlers: &Handlers<H>,
) -> Result<(), Failed> {
    let capacity = usize::try_from(length).unwrap_or(0);
    let told = read_all(capacity, |into| host.read_endpoint(into));
    let message = |bytes| read_all(bytes, |into| host.read_message(into)).ok();
    let request = told
        .ok()
        .and_then(|told| EndpointRequest::read(&told, message));
    let answer = request.ok_or("its request cannot be read").map(|request| {
        let answer = handlers.endpoints;
        answer.and_then(|answer| answer(host, number, &request))
    });
    match answer.and_then(|answer| answer.ok_or("the plugin has no such endpoint")) {
        Ok(answer) => {
            let _: i32 = host.write_answer(&answer.head(), answer.bytes());
            Ok(())
        }
        Err(why) => {
            // The invocation ends now, whether or not the line was taken.
            let _ = host.error(&format!("endpoint {number} could not be answered: {why}"));
            Err(Failed)
        }
    }
}

/// Calls the handler of services with what came of a call to the one numbered `number`, whose data has
/// `length` bytes. Only the exports of [`plugin!`](crate::plugin) call it.
///
/// # Errors
///
/// [`Failed`], after writing the reason at the error level, when it cannot be read.
#[doc(hidden)]
pub fn outcome<H: Host>(
    host: &H,
    number: i32,
    length: i32,
    handlers: &Handlers<H>,
) -> Result<(), Failed> {
    let Some(handler) = handlers.services else {
        return Ok(());
    };
    if let Some(outcome) = read_outcome(host, usize::try_from(length).unwrap_or(0)) {
        handler(&outcome, host);
        return Ok(());
    }
    // The invocation ends now, whether or not the line was taken.
    let _ = host.error(&format!(
        "what came of a call to service {number} could not be read"
    ));
    Err(Failed)
}

/// Calls the handler of start, if there is one. Only the exports of [`plugin!`](crate::plugin)
/// call it.
#[doc(hidden)]
pub fn start<H: Host>(host: &H, handlers: &Handlers<H>) {
    if let Some(start) = handlers.start {
        start(host);
    }
}

fn run<E: Event, H: Host>(
    host: &H,
    capacity: usize,
    handler: Option<Handler<E, H>>,
) -> Result<(), Failed> {
    let Some(handler) = handler else {
        return Ok(());
    };
    match read_event::<E, H>(host, capacity) {
        Ok(event) => {
            handler(&event, host);
            Ok(())
        }
        Err(error) => {
            // The invocation ends now, whether or not the line was taken.
            let _ = host.error(&format!("`{}` could not be handled: {error}", E::NAME));
            Err(Failed)
        }
    }
}

/// Reads the question `name` about the sitemap, and gives it to its handler, if there is one.
fn run_sitemap<H: Host>(
    host: &H,
    capacity: usize,
    (name, handler): (&str, Option<SitemapHandler<H>>),
) -> Result<(), Failed> {
    let Some(handler) = handler else {
        return Ok(());
    };
    let answered = read_data(host, capacity).and_then(|data| handler(host, &data));
    answered.map_err(|error| {
        // The invocation ends now, whether or not the line was taken.
        let _ = host.error(&format!("`{name}` could not be handled: {error}"));
        Failed
    })
}

/// Reads an event of another plugin, and calls its handler, if there are `handlers`.
fn run_plugin_event<H: Host>(
    host: &H,
    capacity: usize,
    handlers: Option<PluginHandlers<H>>,
) -> Result<(), Failed> {
    handlers.map_or(Ok(()), |handlers| {
        tell_plugin_event(host, capacity, handlers)
    })
}

/// Reads an event of another plugin, and gives it to `handlers`.
fn tell_plugin_event<H: Host>(
    host: &H,
    capacity: usize,
    handlers: PluginHandlers<H>,
) -> Result<(), Failed> {
    let read = read_data(host, capacity).and_then(|data| told(&data));
    let (event, result) = match read {
        Ok((event, values)) => {
            let result = handlers(host, &event, &values);
            (event, result)
        }
        Err(error) => ("an event of a plugin".to_owned(), Err(error)),
    };
    result.map_err(|error| {
        // The invocation ends now, whether or not the line was taken.
        let _ = host.error(&format!("`{event}` could not be handled: {error}"));
        Failed
    })
}

/// The line that a panic writes at the error level (research R9).
#[doc(hidden)]
#[must_use]
pub fn panic_line(file: &str, line: u32, message: &str) -> String {
    format!("panicked at {file}:{line}: {message}")
}
