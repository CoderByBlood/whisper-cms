//! Answering a request to an endpoint of a plugin: its proof, its message, a place for its handler, and
//! the answer (specs/027-plugin-endpoints contracts/http.md, research R5, R6, R8, and R11).

use std::collections::HashMap;
use std::num::NonZero;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::available_parallelism;
use std::time::{Duration, Instant};

use application::extensions::{
    Applied, EndpointAsked, EndpointOutcome, Need, RequestFacts, RequestPhases,
};
use application::proposals::Made;
use application::serving::Answers;
use application::telemetry::catalogue::{
    ENDPOINT_DURATION, ENDPOINT_MESSAGES_HELD, ENDPOINT_REQUESTS, ENDPOINT_UNPROVEN,
};
use application::telemetry::{Label, Metrics};
use domain::endpoint::{EndpointAnswer, EndpointMethod, EndpointName, EndpointTable, Found};
use domain::extension::Digest;
use domain::policy::ExtensionId;
use domain::proof::{Proven, Unproven};
use hyper::body::{Body, Bytes, Incoming};
use hyper::header::{CONTENT_LENGTH, CONTENT_TYPE, ETAG, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, StatusCode};
use jiff::Timestamp;
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tracing::Instrument;

use crate::budget::Asking;
use crate::ingress::{Admitted, Preparing, Share};
use crate::message::{Messages, NotTaken};
use crate::pages::{self, Page};
use crate::places::{HandlerPlaces, TakenPlace};
use crate::range::names;
use crate::respond::{Answered, Asks, Outcome, PANICKED, Site, asked, facts, show};
use crate::server::Limits;
use crate::stream::Content;

/// How long the same reason of a refusal is not said again.
const QUIET: Duration = Duration::from_mins(1);

/// How many handlers of endpoints run at the same moment, unless a server is told otherwise: half as
/// many as the machine can do things at once, so that callers leave room for those who read pages.
pub(crate) fn places() -> usize {
    let half = available_parallelism().map_or(1, NonZero::get) / 2;
    half.clamp(1, 8)
}

/// What the endpoints of a server share.
pub(crate) struct Endpoints {
    messages: Arc<Messages>,
    message_time: Duration,
    places: HandlerPlaces,
    wait: Duration,
    /// When a reason was last said of an endpoint. It cannot grow beyond the endpoints there are.
    /// Interior mutability: requests on every thread are refused.
    said: Mutex<HashMap<(ExtensionId, EndpointName, Unproven), Instant>>,
}

impl Endpoints {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            messages: Arc::new(Messages::new(limits.messages, limits.visitor_messages)),
            message_time: limits.message_time,
            places: HandlerPlaces::new(limits.endpoint_places),
            wait: limits.endpoint_wait,
            said: Mutex::default(),
        }
    }

    /// Whether to say now that a request to the endpoint that was `found` was refused for `reason`.
    fn says(&self, found: &Found<'_>, reason: Unproven) -> bool {
        let key = (found.plugin.clone(), found.name.clone(), reason);
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        let quiet = said
            .get(&key)
            .is_some_and(|then| now.duration_since(*then) < QUIET);
        if !quiet {
            said.insert(key, now);
        }
        !quiet
    }
}

/// How a request to an endpoint ended, as telemetry names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Answered,
    NotModified,
    Failed,
    Quarantined,
    Busy,
    NoSecret,
    Unproven,
    TooLarge,
    TooSlow,
    NoRoom,
    Left,
}

impl Ended {
    const fn name(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::NotModified => "not-modified",
            Self::Failed => "failed",
            Self::Quarantined => "quarantined",
            Self::Busy => "busy",
            Self::NoSecret => "no-secret",
            Self::Unproven => "unproven",
            Self::TooLarge => "too-large",
            Self::TooSlow => "too-slow",
            Self::NoRoom => "no-room",
            Self::Left => "left",
        }
    }

    /// How the request as such is recorded.
    const fn outcome(self) -> Outcome {
        match self {
            Self::Answered => Outcome::Endpoint,
            Self::NotModified => Outcome::NotModified,
            Self::Failed => Outcome::Failed,
            Self::Quarantined | Self::Busy | Self::NoSecret | Self::NoRoom => {
                Outcome::EndpointUnavailable
            }
            Self::Unproven => Outcome::Unproven,
            Self::TooLarge => Outcome::BodyTooLarge,
            Self::TooSlow => Outcome::MessageTooSlow,
            Self::Left => Outcome::Unreadable,
        }
    }
}

/// When to ask again if there was no room or no place.
const SOON: Duration = Duration::from_secs(1);

impl NotTaken {
    /// How the request ended, and what is answered.
    fn refused(self) -> (Ended, Page) {
        match self {
            Self::TooLarge => (Ended::TooLarge, pages::body_too_large()),
            Self::TooSlow => (Ended::TooSlow, pages::message_too_slow()),
            Self::NoRoom => (Ended::NoRoom, pages::not_now(Some(SOON))),
            // Most often nobody is left to read it.
            Self::Left => (
                Ended::Left,
                pages::bad_request("The request is not complete."),
            ),
        }
    }
}

/// Records a request to an endpoint when it is dropped: also one whose caller left.
struct Recording<'a, M: Metrics> {
    metrics: &'a M,
    messages: &'a Messages,
    span: tracing::Span,
    began: Instant,
    ended: Ended,
}

impl<M: Metrics> Drop for Recording<'_, M> {
    fn drop(&mut self) {
        let outcome = self.ended.name();
        self.span.record("outcome", outcome);
        let labels = [Label::new("outcome", outcome)];
        self.metrics.add(&ENDPOINT_REQUESTS, 1, &labels);
        let took = self.began.elapsed().as_secs_f64();
        self.metrics.record(&ENDPOINT_DURATION, took, &labels);
        tell_held(self.metrics, self.messages);
    }
}

/// Records how much room messages take now.
#[expect(
    clippy::cast_precision_loss,
    reason = "the limit of all messages is far below what a float holds exactly"
)]
fn tell_held(metrics: &impl Metrics, messages: &Messages) {
    metrics.set(&ENDPOINT_MESSAGES_HELD, messages.held() as f64, &[]);
}

/// What a request to an endpoint has besides what every request has.
pub(crate) struct Call<'a> {
    pub(crate) found: Found<'a>,
    pub(crate) method: Method,
    pub(crate) body: Incoming,
    /// How it is counted over HTTP/2.
    pub(crate) asking: Option<&'a Asking>,
}

/// How a request ended before its answer is sent.
struct Served<S> {
    ended: Ended,
    page: Page,
    /// Its phases, if it had any.
    applied: Option<Applied<S>>,
    preparing: Option<Preparing>,
    /// Whether some of its message was not read.
    unread: bool,
}

impl<S> Served<S> {
    /// One that the handler was not asked.
    fn refused((ended, page): (Ended, Page), unread: bool) -> Self {
        Self {
            ended,
            page,
            applied: None,
            preparing: None,
            unread,
        }
    }
}

/// Answers `call`, which `asks` at an endpoint.
pub(crate) async fn answer<A, P, C, M>(
    site: &Arc<Site<A, P, C, M>>,
    asks: Asks,
    call: Call<'_>,
) -> Answered<A::File, P::State>
where
    A: Answers,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let span = span_of(&asks.span, &call.found);
    let mut recording = Recording {
        metrics: &site.metrics,
        messages: &site.endpoints.messages,
        span: span.clone(),
        began: Instant::now(),
        ended: Ended::Left,
    };
    // One caller's requests wait for each other, and nobody else's do.
    let share = match asks.visitor {
        Some(visitor) => Some(site.ingress.share(visitor).await),
        None => None,
    };
    let served = serve(site, asks, call, share.as_ref())
        .instrument(span)
        .await;
    recording.ended = served.ended;
    Answered {
        reply: (served.ended.outcome(), served.page.map(Content::Ready)),
        applied: served.applied,
        share,
        preparing: served.preparing,
        unread: served.unread,
    }
}

/// The span of a request to the endpoint that was `found`, within that of the request.
fn span_of(parent: &tracing::Span, found: &Found<'_>) -> tracing::Span {
    tracing::info_span!(
        parent: parent,
        "whisper.endpoint.request",
        plugin = %found.plugin,
        endpoint = %found.name,
        address = EndpointTable::address(found.plugin, found.endpoint),
        outcome = tracing::field::Empty,
    )
}

/// Checks and reads what `call` sent, and asks its handler.
async fn serve<A, P, C, M>(
    site: &Arc<Site<A, P, C, M>>,
    asks: Asks,
    call: Call<'_>,
    share: Option<&Share>,
) -> Served<P::State>
where
    A: Answers,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let (found, unread) = (call.found, !call.body.is_end_stream());
    let moment = (site.clock)();
    let key = match site.phases.endpoints().need(&found) {
        Need::Nothing => None,
        Need::Proof(key) => Some(key),
        Need::Secret => {
            return Served::refused((Ended::NoSecret, pages::not_now(None)), unread);
        }
    };
    let limit = found.endpoint.limit().bytes();
    if call.body.size_hint().lower() > limit as u64 {
        return Served::refused(NotTaken::TooLarge.refused(), unread);
    }
    // What can be judged without the message is judged before any of it is read.
    let pending = key
        .map(|key| key.begin(&pairs(&asks.headers), moment))
        .transpose();
    let pending = match pending {
        Ok(pending) => pending,
        Err(reason) => return unproven(site, &found, reason),
    };
    if let Some(asking) = call.asking {
        asking.reads(limit);
    }
    let endpoints = &site.endpoints;
    let time = endpoints.message_time;
    let read = Messages::read(&endpoints.messages, asks.visitor, call.body, limit, time).await;
    let (message, taken) = match read {
        Ok(read) => read,
        Err(why) => return Served::refused(why.refused(), true),
    };
    tell_held(&site.metrics, &endpoints.messages);
    let proven = match pending {
        Some(pending) => pending.finish(message),
        None => Proven::needless(found.endpoint, message).ok_or(Unproven::Missing),
    };
    let message = match proven {
        Ok(message) => message,
        Err(reason) => return unproven(site, &found, reason),
    };
    let request = RequestFacts {
        method: call.method.as_str().to_owned(),
        ..asked(&asks.wanted, &asks.headers)
    };
    let asked = EndpointAsked::new(&found, &request, moment, message);
    let kind = Kind {
        reads: found.endpoint.method() == EndpointMethod::Get,
        proven: key.is_some(),
    };
    // Who waits for a place takes no thread.
    let waiting = async {
        let preparing = match share {
            Some(share) => Some(share.prepare().await),
            None => None,
        };
        (preparing, endpoints.places.take().await)
    };
    let Ok((preparing, mut place)) = timeout(endpoints.wait, waiting).await else {
        return Served::refused((Ended::Busy, pages::not_now(Some(SOON))), false);
    };
    let (inside, visiting) = (tracing::Span::current(), Arc::clone(site));
    // It ends, and keeps its place and its message until then, also when the caller leaves.
    let ran = spawn_blocking(move || {
        let ran = inside.in_scope(|| {
            let asked = (asked, &mut place);
            run(&visiting, &asks.wanted, (request, moment), asked, kind)
        });
        drop((place, taken));
        tell_held(&visiting.metrics, &visiting.endpoints.messages);
        ran
    });
    let ((ended, page), applied) = ran
        .await
        .unwrap_or_else(|_| ((Ended::Failed, site.failed(PANICKED)), None));
    Served {
        ended,
        page,
        applied,
        preparing,
        unread: false,
    }
}

/// `headers` by their names.
fn pairs(headers: &HeaderMap) -> Vec<(&str, &[u8])> {
    let pairs = headers.iter();
    pairs
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .collect()
}

/// The answer to a request to what was `found` that has no right proof, for this `reason`. Its
/// connection is always closed, so that all are the same.
fn unproven<A, P, C, M: Metrics, S>(
    site: &Site<A, P, C, M>,
    found: &Found<'_>,
    reason: Unproven,
) -> Served<S> {
    let label = Label::new("reason", reason.as_str());
    site.metrics.add(&ENDPOINT_UNPROVEN, 1, &[label]);
    if site.endpoints.says(found, reason) {
        tracing::warn!(
            plugin = %found.plugin,
            endpoint = %found.name,
            address = EndpointTable::address(found.plugin, found.endpoint),
            reason = reason.as_str(),
            "a request without the right proof was refused"
        );
    }
    Served::refused((Ended::Unproven, pages::unproven()), true)
}

/// What of an endpoint matters for sending its answers.
#[derive(Clone, Copy)]
struct Kind {
    /// Whether it is only read, so that an answer can be known already.
    reads: bool,
    /// Whether it needs a proof, so that nobody may keep its answers.
    proven: bool,
}

/// Runs the phases of `request`, which came at `moment`, in which the handler is `asked`. Blocks.
fn run<A: Answers, P: RequestPhases, C, M>(
    site: &Site<A, P, C, M>,
    wanted: &Admitted,
    (request, moment): (RequestFacts, Timestamp),
    (asked, place): (EndpointAsked, &mut TakenPlace),
    kind: Kind,
) -> ((Ended, Page), Option<Applied<P::State>>) {
    let phases = &site.phases;
    // What a caller sends in the query may be for the plugin alone.
    let told = RequestFacts {
        query: None,
        ..request
    };
    let observed = phases.observe(None, || (told, None));
    // Only pages can be elsewhere.
    let reading = site.answers.reading(None, moment);
    let (proposed, _) = phases.propose(observed, &reading);
    let make = |outcome| match outcome {
        EndpointOutcome::Answered(answer) => of_plugin(answer, wanted, kind),
        EndpointOutcome::Failed { reason } => (Ended::Failed, site.failed(&reason)),
        EndpointOutcome::Quarantined { retry } => (Ended::Quarantined, pages::not_now(Some(retry))),
        EndpointOutcome::Busy => (Ended::Busy, pages::not_now(Some(SOON))),
    };
    let (answered, (ended, mut page)) = phases.endpoint(
        proposed,
        asked,
        place,
        (make, |(_, page): &_| facts(page)),
        &reading,
    );
    let (applied, trace) = phases.apply(answered, Made::Endpoint);
    show(trace, page.headers_mut());
    ((ended, page), Some(applied))
}

/// The `answer` of an endpoint of this `kind` as it is sent, or that who asked for `wanted` has it.
fn of_plugin(answer: EndpointAnswer, wanted: &Admitted, kind: Kind) -> (Ended, Page) {
    let sent = answer.sent(kind.proven);
    // Both were checked: there are only statuses and values that HTTP has.
    let status = StatusCode::from_u16(sent.status).unwrap_or(StatusCode::OK);
    let tag = (kind.reads && status == StatusCode::OK).then(|| {
        let of = sent
            .headers
            .iter()
            .find(|(name, _)| *name == "content-type");
        let of = of.map_or("", |(_, value)| value);
        format!(
            "\"{}\"",
            Digest::of(&[of.as_bytes(), b"\n", &sent.content].concat())
        )
    });
    let mut page = pages::answer(status, sent.content.into(), &[]);
    let headers = page.headers_mut();
    if status == StatusCode::NO_CONTENT {
        headers.remove(CONTENT_LENGTH);
    }
    let named = sent.headers.into_iter();
    let named = named.map(|(name, value)| (HeaderName::from_static(name), value));
    let tagged = tag.iter().map(|tag| (ETAG, tag.clone()));
    let all = named
        .chain(tagged)
        .flat_map(|(name, value)| HeaderValue::from_str(&value).map(|value| (name, value)));
    for (name, value) in all {
        // Each is there once, also one that every page has.
        headers.insert(name, value);
    }
    let mut known = wanted.known().iter().map(String::as_str);
    if tag.is_some_and(|tag| names(&mut known, &tag)) {
        headers.remove(CONTENT_LENGTH);
        headers.remove(CONTENT_TYPE);
        *page.status_mut() = StatusCode::NOT_MODIFIED;
        *page.body_mut() = Bytes::new();
        return (Ended::NotModified, page);
    }
    (Ended::Answered, page)
}
