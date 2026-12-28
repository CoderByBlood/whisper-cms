//! Answering one request: what is asked, what is answered, and what is recorded of it
//! (specs/018-server-runtime contracts/http.md, research R14).

use std::convert::Infallible;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::IpAddr;
use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::available_parallelism;
use std::time::Instant;

use application::extensions::{AnswerFacts, Applied, RequestFacts, RequestPhases, TraceHeaders};
use application::proposals::Made;
use application::serving::{Answer, Answers, Current, Finding, Place, TextFile, UNTIL_WRITTEN};
use application::telemetry::catalogue::{
    HTTP_CONNECTIONS_REFUSED, HTTP_REQUEST_DURATION, HTTP_REQUESTS, TLS_HANDSHAKES,
};
use application::telemetry::{Label, Metrics};
use domain::address::{HEALTH_ADDRESS, Target};
use domain::ingress::VisitorAddress;
use hyper::body::{Bytes, Incoming};
use hyper::header::{CONNECTION, HeaderMap, HeaderName, HeaderValue};
use hyper::{Request, Response, Version};
use jiff::Timestamp;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::spawn_blocking;

use crate::budget::Asking;
use crate::endpoint::{self, Call, Endpoints};
use crate::ingress::{Admitted, Decided, Goal, Ingress, Preparing, Share, Way, X_ROBOTS_TAG};
use crate::instance::{InstanceOf, Instances};
use crate::media::deliver;
use crate::notice::{self, Receiving};
use crate::page::{self, Pending, Room};
use crate::pages::{self, Page};
use crate::server::{ANSWERING_THREADS, Asked, Port};
use crate::stream::{AnswerBody, Content, Finish, Pieces, Sizes};
use crate::text;
use crate::tls::Handshake;

/// The site that one of `I` answers from.
type AnswersOf<I> = <<I as Instances>::Answers as Current>::Answers;

/// An open file of the site that one of `I` answers from.
pub(crate) type FileOf<I> = <AnswersOf<I> as Answers>::File;

/// A request in the phases of one of `I`.
pub(crate) type StateOf<I> = <<I as Instances>::Phases as RequestPhases>::State;

/// What answers one request: the server, and the instance that the request took.
pub(crate) type Visiting<'a, I, C, M> = (&'a Arc<Site<I, C, M>>, &'a Arc<InstanceOf<I>>);

/// What every request is answered from.
pub(crate) struct Site<I, C, M> {
    /// Gives what each request is answered from, which it takes once.
    pub(crate) instances: I,
    pub(crate) clock: C,
    pub(crate) metrics: M,
    asked: Asked,
    pub(crate) ingress: Ingress,
    references: References,
    room: Room,
    pub(crate) endpoints: Endpoints,
    /// What takes notices, if any are taken.
    pub(crate) receiving: Option<Receiving>,
    /// The places of the pages that are being made. The others wait, without a thread.
    making: Arc<Semaphore>,
    /// Each request has a permit until it is finalized.
    unfinished: Arc<Semaphore>,
    /// The places of requests that are being finalized. The others wait, without a thread.
    finalizing: Arc<Semaphore>,
}

/// More requests than can be unfinished at the same moment.
const REQUESTS: u32 = u32::MAX >> 3;

/// The most pages that are made at the same moment, on whatever machine: as many as there are threads for.
const MOST_PAGES: u16 = 64;

/// How many pages are made at the same moment, unless a server is told otherwise: four for each thing that the
/// machine can do at once. Making a page is work for the processor, so with many more they only interrupt each
/// other, and each visitor waits longer. Some more than the machine can do, as a page may wait for the disk.
pub(crate) fn pages() -> u16 {
    let processors = available_parallelism().map_or(1, NonZero::get);
    // The bound is a small number, so that the other one is as well.
    let processors = u16::try_from(processors).unwrap_or(MOST_PAGES);
    processors.saturating_mul(4).min(MOST_PAGES)
}

/// How many requests are finalized at the same moment: half as many as the machine can do things at
/// once, so that their work leaves room for the visitors who still wait for an answer. At least one,
/// and never most of the threads that answer.
fn finalizing() -> usize {
    let half = available_parallelism().map_or(1, NonZero::get) / 2;
    half.clamp(1, ANSWERING_THREADS / 4)
}

impl<I, C, M> Site<I, C, M> {
    #[expect(
        clippy::too_many_arguments,
        reason = "each is one part of the server, made in one place"
    )]
    pub(crate) fn new(
        instances: I,
        clock: C,
        metrics: M,
        asked: Asked,
        ingress: Ingress,
        room: Room,
        endpoints: Endpoints,
        receiving: Option<Receiving>,
        pages: u16,
    ) -> Self {
        Self {
            instances,
            clock,
            metrics,
            asked,
            ingress,
            references: References {
                process: RandomState::new().build_hasher().finish() >> 32,
                next: AtomicU64::new(1),
            },
            room,
            endpoints,
            receiving,
            making: Arc::new(Semaphore::new(usize::from(pages))),
            // As many as every platform allows: a semaphore holds an eighth of a `usize`.
            unfinished: Arc::new(Semaphore::new(REQUESTS as usize)),
            finalizing: Arc::new(Semaphore::new(finalizing())),
        }
    }

    /// The page for a request that failed for `reason`, which only the log has.
    pub(crate) fn failed(&self, reason: &str) -> Page {
        failed(&self.references, reason)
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
    Page,
    BuiltIn,
    ThemeFailed,
    ThemeUnavailable,
    SearchBusy,
    FeedBusy,
    Sitemap,
    Robots,
    SitemapWriting,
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
    Endpoint,
    EndpointUnavailable,
    Unproven,
    MessageTooSlow,
    Notice,
    NoticeBusy,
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
            Self::Page => "page",
            Self::BuiltIn => "built_in",
            Self::ThemeFailed => "theme_failed",
            Self::ThemeUnavailable => "theme_unavailable",
            Self::SearchBusy => "search_busy",
            Self::FeedBusy => "feed_busy",
            Self::Sitemap => "sitemap",
            Self::Robots => "robots",
            Self::SitemapWriting => "sitemap_writing",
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
            Self::Endpoint => "endpoint",
            Self::EndpointUnavailable => "endpoint_unavailable",
            Self::Unproven => "unproven",
            Self::MessageTooSlow => "message_too_slow",
            Self::Notice => "notice",
            Self::NoticeBusy => "notice_busy",
        }
    }
}

/// An answer, and what is recorded of it.
type Reply<F> = (Outcome, Response<Content<F>>);

/// A request that is answered from the site or by a plugin.
pub(crate) struct Asks {
    pub(crate) wanted: Admitted,
    pub(crate) headers: HeaderMap,
    /// Whose share of the server it takes, if that is known.
    pub(crate) visitor: Option<VisitorAddress>,
    /// The span of the request.
    pub(crate) span: tracing::Span,
}

/// An answer, and what is held until it is sent.
pub(crate) struct Answered<F, S> {
    pub(crate) reply: Reply<F>,
    /// The phases of the request, if it had any.
    pub(crate) applied: Option<Applied<S>>,
    pub(crate) share: Option<Share>,
    /// Kept until there is room for the page, so that one visitor's pages do not wait without end.
    pub(crate) preparing: Option<Preparing>,
    /// Whether the request has a body that was not read to its end.
    pub(crate) unread: bool,
}

impl<F, S> Answered<F, S> {
    /// A `reply` for which nothing was asked.
    pub(crate) const fn by_server(reply: Reply<F>, unread: bool) -> Self {
        Self {
            reply,
            applied: None,
            share: None,
            preparing: None,
            unread,
        }
    }
}

/// Whose requests are answered, and how they reached the server.
pub(crate) struct Visit<I, C, M> {
    pub(crate) site: Arc<Site<I, C, M>>,
    pub(crate) port: Arc<Port>,
    /// The machine that they came from.
    pub(crate) peer: IpAddr,
}

// Derived, it would ask that the answers and the metrics can be cloned too.
impl<I, C, M> Clone for Visit<I, C, M> {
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
pub(crate) async fn handle<I, C, M>(
    visit: Visit<I, C, M>,
    asking: Option<Asking>,
    mut request: Request<Incoming>,
) -> Result<Response<AnswerBody<I>>, Infallible>
where
    I: Instances,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let started = Instant::now();
    let Visit { site, port, peer } = visit;
    let instance = site.instances.present();
    let unfinished = Arc::clone(&site.unfinished).try_acquire_owned().ok();
    let Decided {
        way,
        has_body,
        telling,
        visitor,
        admitted,
        goal,
    } = {
        let endpoints = instance.phases.endpoints().table();
        let own = (endpoints, site.receiving.as_ref());
        let rules = (&instance.rules, &instance.hosts);
        site.ingress.decide(rules, (peer, &port), own, &request)
    };
    let http2 = request.version() == Version::HTTP_2;
    let protocol = protocol(request.version());
    let span = request_span(way);
    let wanted = admitted.and_then(|wanted| unless_health(wanted, site.asked.finishing()));
    let headers = std::mem::take(request.headers_mut());
    let asking_for = wanted.map(|wanted| Asks {
        wanted,
        headers,
        visitor,
        span: span.clone(),
    });
    let Answered {
        reply: (outcome, mut answer),
        applied,
        share,
        preparing,
        unread,
    } = match (asking_for, goal) {
        (Err((outcome, page)), _) => {
            Answered::by_server((outcome, page.map(Content::Ready)), has_body)
        }
        (Ok(asks), Goal::Endpoint(found)) => {
            let method = request.method().clone();
            let call = Call {
                found,
                method,
                body: request.into_body(),
                asking: asking.as_ref(),
            };
            endpoint::answer((&site, &instance), asks, call).await
        }
        (Ok(asks), Goal::Notice(receiving)) => {
            let asked = (asks, request.into_body());
            notice::answer(&site, receiving, asked, asking.as_ref()).await
        }
        (Ok(asks), Goal::Site) => {
            let sizes = if http2 { Sizes::HTTP_2 } else { Sizes::HTTP_1 };
            let answered = from_site((&site, &instance), asks, sizes).await;
            Answered {
                unread: has_body,
                ..answered
            }
        }
    };
    telling.tell(answer.headers_mut());
    if way == Way::Head {
        // Its headers, the length included, are those of the answer to `GET`.
        *answer.body_mut() = Content::Ready(Bytes::new());
    }
    if let (
        Outcome::Page | Outcome::BuiltIn | Outcome::Endpoint | Outcome::Sitemap,
        Content::Ready(bytes),
    ) = (outcome, answer.body_mut())
    {
        *bytes = site.room.take(std::mem::take(bytes)).await;
    }
    drop(preparing);
    // Over HTTP/2, only the request ends. A finishing server closes the connection as well; the
    // visitor is told here, as the connection may not have noticed yet.
    if (unread || site.asked.finishing()) && !http2 {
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
        phases: Arc::downgrade(&instance.phases),
        left: Arc::clone(&instance.left),
        applied,
        status: answer.status().as_u16(),
        started,
        runtime: Handle::current(),
        unfinished,
        places: Arc::clone(&site.finalizing),
    });
    Ok(answer.map(|content| AnswerBody::new(content, share, asking, finish)))
}

/// What is `wanted`, unless that is the health of a server, which may be `finishing`: it needs nothing of the site, so
/// that it is told however busy the site is.
fn unless_health(wanted: Admitted, finishing: bool) -> Result<Admitted, (Outcome, Page)> {
    if wanted.path() == HEALTH_ADDRESS {
        Err((Outcome::Health, pages::health(finishing)))
    } else {
        Ok(wanted)
    }
}

/// The answer to `asks`, whose files are sent in pieces of these `sizes`.
async fn from_site<I, C, M>(
    (site, instance): Visiting<'_, I, C, M>,
    asks: Asks,
    sizes: Sizes,
) -> Answered<FileOf<I>, StateOf<I>>
where
    I: Instances,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let Asks {
        wanted,
        headers,
        visitor,
        span,
    } = asks;
    // One visitor's answers wait for each other, and nobody else's do.
    let share = match visitor {
        Some(visitor) => Some(site.ingress.share(visitor).await),
        None => None,
    };
    let preparing = match &share {
        Some(share) => Some(share.prepare().await),
        None => None,
    };
    let place = Arc::clone(&site.making).acquire_owned().await.ok();
    let (visiting, inside) = ((Arc::clone(site), Arc::clone(instance)), span.clone());
    let moment = (site.clock)();
    let answered = spawn_blocking(move || {
        let visiting = (&*visiting.0, &*visiting.1);
        inside.in_scope(|| answer_and_observe(visiting, &wanted, &headers, moment, sizes, place))
    });
    let (reply, applied) = answered.await.unwrap_or_else(|_| {
        let page = span.in_scope(|| site.failed(PANICKED));
        ((Outcome::Failed, page.map(Content::Ready)), None)
    });
    Answered {
        reply,
        applied,
        share,
        preparing,
        unread: false,
    }
}

/// Why a request failed whose answering ended in a panic.
pub(crate) const PANICKED: &str = "answering it panicked";

/// The answer to `wanted` with `headers`, or the page of its failure, made in the phases
/// before it is sent. It has a `place` until then; a search or a feed gives it back as soon as it is known to be
/// one, as it waits for a place of its own and pages must not wait with it. Blocks.
fn answer_and_observe<I, C, M>(
    (site, instance): (&Site<I, C, M>, &InstanceOf<I>),
    wanted: &Admitted,
    headers: &HeaderMap,
    moment: Timestamp,
    sizes: Sizes,
    place: Option<OwnedSemaphorePermit>,
) -> (Reply<FileOf<I>>, Option<Applied<StateOf<I>>>)
where
    I: Instances,
    C: Fn() -> Timestamp,
{
    let (now, phases) = (instance.answers.now(), &instance.phases);
    let answers = &*now;
    let asked = || asked(wanted, headers);
    let finding = answers.find(wanted.path(), wanted.query(), moment);
    let searching = finding.as_ref().is_ok_and(|found| {
        matches!(&found.place, Place::Shown { target, .. } if target.target == Target::Search)
    });
    let item = || finding.as_ref().ok().and_then(|found| found.item.clone());
    let feed = finding.as_ref().ok().and_then(|found| found.feed);
    let _place = place.filter(|_| !searching && feed.is_none());
    let observed = phases.observe(feed, || (asked(), item()));
    let shown = finding.as_ref().ok().and_then(Finding::shown).cloned();
    let reading = answers.reading(shown, moment);
    let (proposed, before) = phases.propose(observed, &reading);
    let make = || {
        let prepared = |answers: &AnswersOf<I>, finding: Result<Finding, _>, moment| {
            finding
                .and_then(|finding| answers.answer(finding, &before, asked, moment))
                .map_err(|error| error.to_string())
                .and_then(|answer| prepare(answers, &site.references, answer, wanted, sizes))
        };
        let made = match prepared(answers, finding, moment) {
            // Another sitemap may have come since the request did, so the one there is now is given, if any.
            Ok(Prepared::Other((Outcome::SitemapWriting, _))) => {
                let (now, moment) = (instance.answers.now(), (site.clock)());
                let finding = now.find(wanted.path(), wanted.query(), moment);
                prepared(&now, finding, moment)
            }
            made => made,
        };
        made.unwrap_or_else(|reason| {
            let page = failed(&site.references, &reason);
            Prepared::Other((Outcome::Failed, page.map(Content::Ready)))
        })
    };
    let told = |prepared: &Prepared<_>| match prepared {
        Prepared::Page(page) => facts(page.told(wanted)),
        Prepared::Detour(_, (_, answer)) | Prepared::Other((_, answer)) => facts(answer),
    };
    let (answered, prepared) = phases.answer(proposed, make, told, &reading);
    let ((applied, trace), (outcome, mut answer)) = match prepared {
        Prepared::Page(mut page) => {
            let done = page.change(|page| phases.apply(answered, page.made()));
            let (outcome, answer) = page.finish(wanted);
            (done, (outcome, answer.map(Content::Ready)))
        }
        Prepared::Detour(route, reply) => {
            let done = phases.apply(answered, Made::Detour(route.as_deref()));
            (done, reply)
        }
        Prepared::Other(reply) => (phases.apply(answered, Made::Other), reply),
    };
    show(trace, answer.headers_mut());
    if searching {
        // Beside what the theme says: of several, search engines follow each.
        let never = HeaderValue::from_static("noindex");
        answer.headers_mut().append(X_ROBOTS_TAG, never);
    }
    ((outcome, answer), Some(applied))
}

/// Adds the headers of `trace` to `headers`.
pub(crate) fn show(trace: TraceHeaders, headers: &mut HeaderMap) {
    let shown = trace.into_iter().filter_map(|(name, value)| {
        let value = HeaderValue::from_str(&value).ok();
        value.map(|value| (HeaderName::from_static(name), value))
    });
    headers.extend(shown);
}

/// What the phases of a request are told of `answer`.
pub(crate) fn facts<B>(answer: &Response<B>) -> AnswerFacts {
    AnswerFacts {
        status: answer.status().as_u16(),
        headers: pairs(answer.headers()),
    }
}

/// What `wanted` asked with `headers`, as the phases of a request and the theme are told.
pub(crate) fn asked(wanted: &Admitted, headers: &HeaderMap) -> RequestFacts {
    RequestFacts {
        method: if wanted.head_only() { "HEAD" } else { "GET" }.to_owned(),
        path: wanted.path().to_owned(),
        query: wanted.query().map(str::to_owned),
        headers: pairs(headers),
    }
}

/// `headers` by their names in lower case.
fn pairs(headers: &HeaderMap) -> Vec<(String, Vec<u8>)> {
    let pair = |(name, value): (&HeaderName, &HeaderValue)| {
        (name.as_str().to_owned(), value.as_bytes().to_vec())
    };
    headers.iter().map(pair).collect()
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

/// An answer before the phase in which proposals are applied.
enum Prepared<F> {
    /// A page of the theme, or a feed.
    Page(Pending),
    /// Another address to ask at, as the theme says at this route, or a plugin when there is none.
    Detour(Option<String>, Reply<F>),
    /// Anything else.
    Other(Reply<F>),
}

/// `answer` as it is sent to who asked `asking`, but for what is applied to it, or why it cannot be
/// sent. Blocks.
fn prepare<A: Answers>(
    answers: &A,
    references: &References,
    answer: Answer,
    asking: &Admitted,
    sizes: Sizes,
) -> Result<Prepared<A::File>, String> {
    let ready = |outcome, page: Page| Ok(Prepared::Other((outcome, page.map(Content::Ready))));
    let (file, media_type, lasting) = match answer {
        Answer::Page(page) => return Ok(Prepared::Page(Pending::new(page))),
        Answer::BuiltIn(page) => {
            let (outcome, page) = page::built_in(page);
            return ready(outcome, page);
        }
        Answer::ThemeFailed { reason } => {
            return ready(Outcome::ThemeFailed, failed(references, &reason));
        }
        Answer::SearchBusy { retry } => {
            return ready(Outcome::SearchBusy, pages::search_busy(retry));
        }
        Answer::FeedBusy { retry } => {
            return ready(Outcome::FeedBusy, pages::feed_busy(retry));
        }
        Answer::Text(file) => {
            return crawler_file(answers, file, asking);
        }
        Answer::Unwritten { retry } => {
            return ready(Outcome::SitemapWriting, pages::unwritten(retry));
        }
        Answer::ThemeUnavailable { retry } => {
            return ready(Outcome::ThemeUnavailable, pages::unavailable(retry));
        }
        Answer::NoFeed { status } => {
            let reply = (
                Outcome::NotFound,
                pages::no_feed(status).map(Content::Ready),
            );
            return Ok(Prepared::Detour(None, reply));
        }
        Answer::NotFound => return ready(Outcome::NotFound, pages::not_found()),
        Answer::Malformed => return ready(Outcome::Malformed, pages::malformed()),
        Answer::Redirect {
            location,
            permanent,
        } => return ready(Outcome::Redirect, pages::redirect(&location, permanent)?),
        Answer::Detour {
            location,
            permanent,
            route,
        } => {
            let page = pages::redirect(&location, permanent);
            let reply = page.map(|page| (Outcome::Redirect, page.map(Content::Ready)));
            return reply.map(|reply| Prepared::Detour(route, reply));
        }
        Answer::Media {
            file,
            media_type,
            lasting,
        } => (file, media_type, lasting),
    };
    let delivery = deliver(&file, media_type, lasting, asking);
    let body = match delivery.bytes {
        Some(bytes) if !asking.head_only() => answers
            .open(&file, bytes.start)
            .map_err(|error| error.to_string())
            .and_then(|file| {
                let left = bytes.end.saturating_sub(bytes.start);
                Pieces::read(file, left, sizes).map_err(|error| error.to_string())
            })
            .map(Content::File)?,
        _ => Content::Ready(delivery.answer.body().clone()),
    };
    let answer = delivery.answer.map(|_| body);
    Ok(Prepared::Other((delivery.outcome, answer)))
}

/// The answer with `file`, which is opened if who asked wants its text.
fn crawler_file<A: Answers>(
    answers: &A,
    file: TextFile,
    asking: &Admitted,
) -> Result<Prepared<A::File>, String> {
    let (outcome, page) = text::deliver(&file, asking);
    let ready = |outcome, page: Page| Prepared::Other((outcome, page.map(Content::Ready)));
    let (file, stored) = match file {
        TextFile::Sitemap { file, stored }
            if outcome == Outcome::Sitemap && !asking.head_only() =>
        {
            (file, stored)
        }
        _ => return Ok(ready(outcome, page)),
    };
    let opened = answers.open_sitemap(&file, &stored);
    opened
        .map_err(|error| error.to_string())
        .and_then(|opened| match opened {
            // Another sitemap came between finding this file and opening it.
            None => {
                let page = pages::unwritten(UNTIL_WRITTEN);
                Ok(ready(Outcome::SitemapWriting, page))
            }
            Some(file) => Pieces::read(file, stored.length, Sizes::SITEMAP)
                .map(|body| Prepared::Other((outcome, page.map(|_| Content::File(body)))))
                .map_err(|error| error.to_string()),
        })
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

/// `headers` by their names.
pub(crate) fn named(headers: &HeaderMap) -> Vec<(&str, &[u8])> {
    let pairs = headers.iter();
    pairs
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .collect()
}
