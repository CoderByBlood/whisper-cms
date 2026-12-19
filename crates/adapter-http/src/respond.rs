//! Answering one request: what is asked, what is answered, and what is recorded of it
//! (specs/018-server-runtime contracts/http.md, research R14).

use std::convert::Infallible;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use application::serving::{Answer, Answers};
use application::telemetry::catalogue::{HTTP_REQUEST_DURATION, HTTP_REQUESTS};
use application::telemetry::{Label, Metrics};
use domain::address::HEALTH_ADDRESS;
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::header::{AsHeaderName, CONNECTION, HeaderValue, IF_NONE_MATCH, IF_RANGE, RANGE};
use hyper::{Method, Request, Response};
use jiff::Timestamp;
use tokio::task::spawn_blocking;

use crate::media::deliver;
use crate::pages::{self, Page};
use crate::server::Asked;
use crate::stream::{AnswerBody, Pieces};

/// What every request is answered from.
pub(crate) struct Site<A, C, M> {
    answers: Arc<A>,
    clock: C,
    pub(crate) metrics: M,
    asked: Asked,
    references: References,
}

impl<A, C, M> Site<A, C, M> {
    pub(crate) fn new(answers: Arc<A>, clock: C, metrics: M, asked: Asked) -> Self {
        Self {
            answers,
            clock,
            metrics,
            asked,
            references: References {
                process: RandomState::new().build_hasher().finish() >> 32,
                next: AtomicU64::new(1),
            },
        }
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
}

impl Outcome {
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
        }
    }
}

/// How a request asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Get,
    Head,
    Other,
}

impl Way {
    const fn name(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Head => "head",
            Self::Other => "other",
        }
    }
}

/// What a request asks for. Its other headers have no effect, and its body is not read.
pub(crate) struct Asking {
    way: Way,
    path: String,
    query: Option<String>,
    /// The versions of a file that the visitor has: the values of `If-None-Match`.
    pub(crate) known: Vec<String>,
    /// The part of a file that is wanted.
    pub(crate) range: Option<String>,
    /// The version that the part must be of.
    pub(crate) range_of: Option<String>,
    has_body: bool,
}

impl Asking {
    fn of(request: &Request<Incoming>) -> Self {
        let way = match *request.method() {
            Method::GET => Way::Get,
            Method::HEAD => Way::Head,
            _ => Way::Other,
        };
        Self {
            way,
            path: request.uri().path().to_owned(),
            query: request.uri().query().map(str::to_owned),
            known: values(request, IF_NONE_MATCH),
            // The standard defines parts for `GET` only.
            range: values(request, RANGE).pop().filter(|_| way == Way::Get),
            range_of: values(request, IF_RANGE).pop(),
            has_body: !request.body().is_end_stream(),
        }
    }

    /// The answer that needs nothing of the site, so that it is given however busy the site is.
    fn at_once(&self, finishing: bool) -> Option<(Outcome, Page)> {
        if self.way == Way::Other {
            Some((Outcome::BadMethod, pages::bad_method()))
        } else if self.path == HEALTH_ADDRESS {
            Some((Outcome::Health, pages::health(finishing)))
        } else {
            None
        }
    }
}

/// The values of `name` that are text, in order.
fn values(request: &Request<Incoming>, name: impl AsHeaderName) -> Vec<String> {
    request
        .headers()
        .get_all(name)
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect()
}

/// An answer, and what is recorded of it.
type Reply<F> = (Outcome, Response<AnswerBody<F>>);

/// Answers `request`. An error or a panic ends this request only.
pub(crate) async fn handle<A, C, M>(
    site: Arc<Site<A, C, M>>,
    request: Request<Incoming>,
) -> Result<Response<AnswerBody<A::File>>, Infallible>
where
    A: Answers,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let started = Instant::now();
    let asking = Asking::of(&request);
    let (way, has_body) = (asking.way, asking.has_body);
    let span = request_span(way);
    let at_once = asking.at_once(site.asked.finishing());
    let (outcome, mut answer) = if let Some((outcome, page)) = at_once {
        (outcome, page.map(AnswerBody::Ready))
    } else {
        let (answers, inside) = (Arc::clone(&site.answers), span.clone());
        let moment = (site.clock)();
        spawn_blocking(move || inside.in_scope(|| look_up(&*answers, &asking, moment)))
            .await
            .unwrap_or_else(|_| Err("answering it panicked".to_owned()))
            .unwrap_or_else(|reason| {
                let page = span.in_scope(|| failed(&site.references, &reason));
                (Outcome::Failed, page.map(AnswerBody::Ready))
            })
    };
    if way == Way::Head {
        // Its headers, the length included, are those of the answer to `GET`.
        *answer.body_mut() = AnswerBody::Ready(Bytes::new());
    }
    if has_body {
        answer
            .headers_mut()
            .insert(CONNECTION, HeaderValue::from_static("close"));
    }
    span.record("outcome", outcome.name());
    span.record("status", answer.status().as_u16());
    span.in_scope(|| tracing::info!("request answered"));
    count(&site.metrics, way, outcome);
    site.metrics.record(
        &HTTP_REQUEST_DURATION,
        started.elapsed().as_secs_f64(),
        &[Label::new("outcome", outcome.name())],
    );
    Ok(answer)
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

/// The answer of the site to `asking`, or why there is none. Blocks.
fn look_up<A: Answers>(
    answers: &A,
    asking: &Asking,
    moment: Timestamp,
) -> Result<Reply<A::File>, String> {
    let answer = answers
        .answer(&asking.path, asking.query.as_deref(), moment)
        .map_err(|error| error.to_string())?;
    let (file, media_type) = match page(answer)? {
        Found::Page(outcome, page) => return Ok((outcome, page.map(AnswerBody::Ready))),
        Found::File(file, media_type) => (file, media_type),
    };
    let delivery = deliver(&file, media_type, asking);
    let body = match delivery.bytes {
        Some(bytes) if asking.way == Way::Get => answers
            .open(&file)
            .map_err(|error| error.to_string())
            .and_then(|file| Pieces::read(file, &bytes).map_err(|error| error.to_string()))
            .map(AnswerBody::File)?,
        _ => AnswerBody::Ready(delivery.answer.body().clone()),
    };
    Ok((delivery.outcome, delivery.answer.map(|_| body)))
}

/// What the site has at an address.
enum Found {
    Page(Outcome, Page),
    File(application::serving::MediaFile, domain::media::MediaType),
}

/// How `answer` is said.
fn page(answer: Answer) -> Result<Found, String> {
    match answer {
        Answer::NoTheme => Ok(Found::Page(Outcome::NoTheme, pages::no_theme())),
        Answer::NotFound => Ok(Found::Page(Outcome::NotFound, pages::not_found())),
        Answer::Malformed => Ok(Found::Page(Outcome::Malformed, pages::malformed())),
        Answer::Redirect {
            location,
            permanent,
        } => pages::redirect(&location, permanent).map(|page| Found::Page(Outcome::Redirect, page)),
        Answer::Media { file, media_type } => Ok(Found::File(file, media_type)),
    }
}

/// The page for a request that failed for `reason`, which only the log has.
fn failed(references: &References, reason: &str) -> Page {
    let reference = references.next();
    tracing::error!(reference, reason, "a request could not be answered");
    pages::failed(&reference)
}

/// Counts a request.
fn count(metrics: &impl Metrics, way: Way, outcome: Outcome) {
    metrics.add(
        &HTTP_REQUESTS,
        1,
        &[
            Label::new("method", way.name()),
            Label::new("outcome", outcome.name()),
        ],
    );
}

/// Records what is not a request: its head was too large, or is not HTTP. `hyper` has answered it.
pub(crate) fn unreadable(metrics: &impl Metrics) {
    tracing::info!(outcome = Outcome::Unreadable.name(), "request refused");
    count(metrics, Way::Other, Outcome::Unreadable);
}
