//! Answering one request: what is asked, what is answered, and what is recorded of it
//! (specs/018-server-runtime contracts/http.md, research R14).

use std::convert::Infallible;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use application::extensions::{AnswerFacts, Applied, RequestFacts, RequestPhases};
use application::serving::{Answer, Answers, FoundItem};
use application::telemetry::catalogue::{
    HTTP_CONNECTIONS_REFUSED, HTTP_REQUEST_DURATION, HTTP_REQUESTS, TLS_HANDSHAKES,
};
use application::telemetry::{Label, Metrics};
use domain::address::HEALTH_ADDRESS;
use hyper::body::{Bytes, Incoming};
use hyper::header::{CONNECTION, HeaderMap, HeaderValue};
use hyper::{Request, Response, Version};
use jiff::Timestamp;
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use crate::budget::Asking;
use crate::ingress::{Admitted, Decided, Ingress, Way};
use crate::media::deliver;
use crate::pages::{self, Page};
use crate::server::{Asked, Port};
use crate::stream::{AnswerBody, Content, Finish, HTTP_2_PIECE, PIECE, Pieces};
use crate::tls::Handshake;

/// What every request is answered from.
pub(crate) struct Site<A, P, C, M> {
    answers: Arc<A>,
    /// Runs the phases of each request that is answered from the site.
    pub(crate) phases: Arc<P>,
    clock: C,
    pub(crate) metrics: M,
    asked: Asked,
    pub(crate) ingress: Ingress,
    references: References,
    /// Each request has a permit until it is finalized.
    unfinished: Arc<Semaphore>,
}

/// More requests than can be unfinished at the same moment.
const REQUESTS: u32 = u32::MAX >> 3;

impl<A, P, C, M> Site<A, P, C, M> {
    pub(crate) fn new(
        answers: Arc<A>,
        phases: Arc<P>,
        clock: C,
        metrics: M,
        asked: Asked,
        ingress: Ingress,
    ) -> Self {
        Self {
            answers,
            phases,
            clock,
            metrics,
            asked,
            ingress,
            references: References {
                process: RandomState::new().build_hasher().finish() >> 32,
                next: AtomicU64::new(1),
            },
            // As many as every platform allows: a semaphore holds an eighth of a `usize`.
            unfinished: Arc::new(Semaphore::new(REQUESTS as usize)),
        }
    }

    /// Returns once every request that was answered is finalized. Call it when no more can come.
    pub(crate) async fn finalized(&self) {
        let _ = self.unfinished.acquire_many(REQUESTS).await;
    }
}

/// Names each internal error, so that a visitor can say which one they met: a random part for the
/// process, and a number.
struct References {
    process: u64,
    /// Interior mutability: requests on every thread count together.
    next: AtomicU64,
}

impl References {
    fn next(&self) -> String {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        format!("{:08x}-{number}", self.process)
    }
}

/// How a request was answered, as telemetry names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Health,
    NoTheme,
    Redirect,
    Media,
    NotModified,
    Partial,
    BadRange,
    NotFound,
    Malformed,
    BadMethod,
    Failed,
    Unreadable,
    HeadTooLarge,
    RateLimited,
    BadHost,
    RepeatedHeader,
    AddressTooLong,
    BodyTooLarge,
    Preflight,
    Misdirected,
    OtherHost,
    ToHttps,
    Proof,
}

impl Outcome {
    /// Of what is not a request.
    const fn of_unreadable(too_large: bool) -> Self {
        if too_large {
            Self::HeadTooLarge
        } else {
            Self::Unreadable
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::NoTheme => "no_theme",
            Self::Redirect => "redirect",
            Self::Media => "media",
            Self::NotModified => "not_modified",
            Self::Partial => "partial",
            Self::BadRange => "bad_range",
            Self::NotFound => "not_found",
            Self::Malformed => "malformed",
            Self::BadMethod => "bad_method",
            Self::Failed => "failed",
            Self::Unreadable => "unreadable",
            Self::HeadTooLarge => "head_too_large",
            Self::RateLimited => "rate_limited",
            Self::BadHost => "bad_host",
            Self::RepeatedHeader => "repeated_header",
            Self::AddressTooLong => "address_too_long",
            Self::BodyTooLarge => "body_too_large",
            Self::Preflight => "preflight",
            Self::Misdirected => "misdirected",
            Self::OtherHost => "other_host",
            Self::ToHttps => "to_https",
            Self::Proof => "proof",
        }
    }
}

/// An answer, and what is recorded of it.
type Reply<F> = (Outcome, Response<Content<F>>);

/// Whose requests are answered, and how they reached the server.
pub(crate) struct Visit<A, P, C, M> {
    pub(crate) site: Arc<Site<A, P, C, M>>,
    pub(crate) port: Arc<Port>,
    /// The machine that they came from.
    pub(crate) peer: IpAddr,
}

// Derived, it would ask that the answers and the metrics can be cloned too.
impl<A, P, C, M> Clone for Visit<A, P, C, M> {
    fn clone(&self) -> Self {
        Self {
            site: Arc::clone(&self.site),
            port: Arc::clone(&self.port),
            peer: self.peer,
        }
    }
}

/// Answers `request` of `visit`, which is counted as `asking` over HTTP/2. An error or a panic ends
/// this request only.
pub(crate) async fn handle<A, P, C, M>(
    visit: Visit<A, P, C, M>,
    asking: Option<Asking>,
    request: Request<Incoming>,
) -> Result<Response<AnswerBody<A::File, P>>, Infallible>
where
    A: Answers,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let started = Instant::now();
    let Visit { site, port, peer } = visit;
    let unfinished = Arc::clone(&site.unfinished).try_acquire_owned().ok();
    let Decided {
        way,
        has_body,
        telling,
        visitor,
        admitted,
    } = site.ingress.decide(peer, &port, &request);
    let http2 = request.version() == Version::HTTP_2;
    let protocol = protocol(request.version());
    let span = request_span(way);
    // Health needs nothing of the site, so that it is told however busy the site is.
    let wanted = admitted.and_then(|wanted| {
        if wanted.path() == HEALTH_ADDRESS {
            Err((Outcome::Health, pages::health(site.asked.finishing())))
        } else {
            Ok(wanted)
        }
    });
    let mut share = None;
    let mut applied = None;
    let (outcome, mut answer) = match wanted {
        Err((outcome, page)) => (outcome, page.map(Content::Ready)),
        Ok(wanted) => {
            // One visitor's answers wait for each other, and nobody else's do.
            if let Some(visitor) = visitor {
                share = Some(site.ingress.share(visitor).await);
            }
            let preparing = match &share {
                Some(share) => Some(share.prepare().await),
                None => None,
            };
            let (visiting, inside) = (Arc::clone(&site), span.clone());
            // Only what is observed is gathered.
            let headers = site.phases.observes().then(|| request.headers().clone());
            let moment = (site.clock)();
            let piece = if http2 { HTTP_2_PIECE } else { PIECE };
            let answered = spawn_blocking(move || {
                let _preparing = preparing;
                inside.in_scope(|| {
                    answer_and_observe(&visiting, &wanted, headers.as_ref(), moment, piece)
                })
            });
            let (reply, done) = answered.await.unwrap_or_else(|_| {
                let page = span.in_scope(|| failed(&site.references, "answering it panicked"));
                ((Outcome::Failed, page.map(Content::Ready)), None)
            });
            applied = done;
            reply
        }
    };
    telling.tell(answer.headers_mut());
    if way == Way::Head {
        // Its headers, the length included, are those of the answer to `GET`.
        *answer.body_mut() = Content::Ready(Bytes::new());
    }
    // Over HTTP/2, only the request ends. A finishing server closes the connection as well; the
    // visitor is told here, as the connection may not have noticed yet.
    if (has_body || site.asked.finishing()) && !http2 {
        answer
            .headers_mut()
            .insert(CONNECTION, HeaderValue::from_static("close"));
    }
    span.record("outcome", outcome.name());
    span.record("status", answer.status().as_u16());
    span.in_scope(|| tracing::info!("request answered"));
    count(&site.metrics, way, outcome, protocol);
    site.metrics.record(
        &HTTP_REQUEST_DURATION,
        started.elapsed().as_secs_f64(),
        &[Label::new("outcome", outcome.name())],
    );
    let finish = applied.map(|applied| Finish {
        phases: Arc::clone(&site.phases),
        applied,
        status: answer.status().as_u16(),
        started,
        runtime: Handle::current(),
        unfinished,
    });
    Ok(answer.map(|content| AnswerBody::new(content, share, asking, finish)))
}

/// The answer of `site` to `wanted`, or the page of its failure, after the phases before it is sent
/// have run. Blocks.
fn answer_and_observe<A, P, C, M>(
    site: &Site<A, P, C, M>,
    wanted: &Admitted,
    headers: Option<&HeaderMap>,
    moment: Timestamp,
    piece: usize,
) -> (Reply<A::File>, Option<Applied<P::State>>)
where
    A: Answers,
    P: RequestPhases,
{
    let (reply, item) = look_up(&*site.answers, wanted, moment, piece).unwrap_or_else(|reason| {
        let page = failed(&site.references, &reason);
        ((Outcome::Failed, page.map(Content::Ready)), None)
    });
    let phases = &site.phases;
    let observed = phases.observe(|| facts(wanted, headers, &reply.1, item));
    let applied = phases.apply(phases.propose(observed));
    (reply, Some(applied))
}

/// What the phases of a request are told of it: what `wanted` asked with `headers`, and `answer`,
/// which found `item`.
fn facts<F>(
    wanted: &Admitted,
    headers: Option<&HeaderMap>,
    answer: &Response<Content<F>>,
    item: Option<FoundItem>,
) -> (RequestFacts, AnswerFacts) {
    let pairs = |headers: &HeaderMap| {
        let pair = |(name, value): (&_, &HeaderValue)| {
            (
                String::from(hyper::header::HeaderName::as_str(name)),
                value.as_bytes().to_vec(),
            )
        };
        headers.iter().map(pair).collect()
    };
    let request = RequestFacts {
        method: if wanted.head_only() { "HEAD" } else { "GET" }.to_owned(),
        path: wanted.path().to_owned(),
        query: wanted.query().map(str::to_owned),
        headers: headers.map_or_default(pairs),
    };
    let answer = AnswerFacts {
        status: answer.status().as_u16(),
        headers: pairs(answer.headers()),
        item,
    };
    (request, answer)
}

/// How `version` is named in telemetry.
fn protocol(version: Version) -> &'static str {
    match version {
        Version::HTTP_2 => "2",
        Version::HTTP_10 => "1.0",
        _ => "1.1",
    }
}

/// The span of a request, in which it is answered.
fn request_span(way: Way) -> tracing::Span {
    tracing::info_span!(
        "whisper.http.request",
        method = way.name(),
        outcome = tracing::field::Empty,
        status = tracing::field::Empty,
    )
}

/// The answer of the site to `asking`, and the item that it found, or why there is none. Blocks.
fn look_up<A: Answers>(
    answers: &A,
    asking: &Admitted,
    moment: Timestamp,
    piece: usize,
) -> Result<(Reply<A::File>, Option<FoundItem>), String> {
    let answer = answers
        .answer(asking.path(), asking.query(), moment)
        .map_err(|error| error.to_string())?;
    let (file, media_type) = match page(answer)? {
        (Found::Page(outcome, page), item) => {
            return Ok(((outcome, page.map(Content::Ready)), item));
        }
        (Found::File(file, media_type), _) => (file, media_type),
    };
    let delivery = deliver(&file, media_type, asking);
    let body = match delivery.bytes {
        Some(bytes) if !asking.head_only() => answers
            .open(&file)
            .map_err(|error| error.to_string())
            .and_then(|file| Pieces::read(file, &bytes, piece).map_err(|error| error.to_string()))
            .map(Content::File)?,
        _ => Content::Ready(delivery.answer.body().clone()),
    };
    Ok(((delivery.outcome, delivery.answer.map(|_| body)), None))
}

/// What the site has at an address.
enum Found {
    Page(Outcome, Page),
    File(application::serving::MediaFile, domain::media::MediaType),
}

/// How `answer` is said, and the item that it found.
fn page(answer: Answer) -> Result<(Found, Option<FoundItem>), String> {
    let found = match answer {
        Answer::NoTheme { item } => {
            return Ok((Found::Page(Outcome::NoTheme, pages::no_theme()), item));
        }
        Answer::NotFound => Found::Page(Outcome::NotFound, pages::not_found()),
        Answer::Malformed => Found::Page(Outcome::Malformed, pages::malformed()),
        Answer::Redirect {
            location,
            permanent,
        } => Found::Page(Outcome::Redirect, pages::redirect(&location, permanent)?),
        Answer::Media { file, media_type } => Found::File(file, media_type),
    };
    Ok((found, None))
}

/// The page for a request that failed for `reason`, which only the log has.
fn failed(references: &References, reason: &str) -> Page {
    let reference = references.next();
    tracing::error!(reference, reason, "a request could not be answered");
    pages::failed(&reference)
}

/// Counts a request.
fn count(metrics: &impl Metrics, way: Way, outcome: Outcome, protocol: &'static str) {
    metrics.add(
        &HTTP_REQUESTS,
        1,
        &[
            Label::new("method", way.name()),
            Label::new("outcome", outcome.name()),
            Label::new("protocol", protocol),
        ],
    );
}

/// Records what is not a request: its head was `too_large`, or is not HTTP. `hyper` has answered it.
pub(crate) fn unreadable(metrics: &impl Metrics, too_large: bool) {
    let outcome = Outcome::of_unreadable(too_large);
    tracing::info!(outcome = outcome.name(), "request refused");
    count(metrics, Way::Other, outcome, "1.1");
}

/// Records a connection that was closed for `reason`.
pub(crate) fn connection_refused(metrics: &impl Metrics, reason: &'static str) {
    tracing::info!(reason, "connection refused");
    metrics.add(
        &HTTP_CONNECTIONS_REFUSED,
        1,
        &[Label::new("reason", reason)],
    );
}

/// Records how a handshake ended: well, unless there is a `failure`.
pub(crate) fn handshake_ended(metrics: &impl Metrics, failure: Option<Handshake>) {
    let outcome = failure.map_or("ok", Handshake::name);
    metrics.add(&TLS_HANDSHAKES, 1, &[Label::new("outcome", outcome)]);
}
