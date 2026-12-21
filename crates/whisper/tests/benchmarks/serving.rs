//! What a server does for a request: deciding the answer, giving rendered content that it kept
//! (specs/018-server-runtime research R15), and all of it with HTTP (specs/019-ingress-controller
//! research R10).

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use adapter_cache::MemoryItems;
use adapter_git::{CommitMedia, GixRepositories};
use adapter_http::{IngressRules, Limits, Listening, Server};
use adapter_index::RedbIndex;
use adapter_markup::Markdown;
use application::extensions::{AnswerFacts, RequestFacts, RequestPhases, SentFacts};
use application::index::IndexStore;
use application::repository::{SiteRepositories, SiteRepository};
use application::serving::{Answer, Answers, ServedSite};
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::ingress::{RateLimit, TrustedProxies};
use domain::serving_way::LoopbackAddress;
use testkit::http::Connection;

use crate::sites::{ITEMS, MOMENT, MOVED, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

/// The phases of requests of a site without extensions.
struct NoExtensions;

impl RequestPhases for NoExtensions {
    type State = ();

    fn observes(&self) -> bool {
        false
    }

    fn observed(&self, _: impl FnOnce() -> (RequestFacts, AnswerFacts)) {}

    fn proposing(&self, (): &mut ()) {}

    fn applying(&self, (): &mut ()) {}

    fn finalizing(&self, (): (), _: SentFacts) {}
}

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "serving/answer",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: answer,
    },
    Benchmark {
        name: "serving/reuse",
        rounds: 60_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: reuse,
    },
    Benchmark {
        name: "serving/request",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: request,
    },
];

type Served = ServedSite<
    <RedbIndex as IndexStore>::Index,
    CommitMedia,
    MemoryItems,
    Markdown,
    &'static Discarded,
>;

/// The site as `whisper serve` serves it.
fn served(site: &Site, folder: &Path) -> Result<Served, String> {
    let path = site.repository();
    let repository = GixRepositories::default()
        .open(&path)
        .map_err(text)?
        .ok_or("there is no repository")?;
    let commit = repository
        .checked_out()
        .map_err(text)?
        .ok_or("nothing is checked out")?
        .commit;
    Ok(ServedSite {
        index: site.index().open().map_err(text)?,
        site: site.configuration()?,
        media: CommitMedia::open(&path, &commit, &folder.join("media")).map_err(text)?,
        rendered: MemoryItems::new(32 * 1024 * 1024),
        markup: Markdown,
        metrics: &Discarded,
    })
}

/// The address of the post `index`.
fn post(index: usize) -> String {
    let (month, day) = (1 + index % 12, 1 + index % 28);
    format!("/2026/{month:02}/{day:02}/p{index}/")
}

/// Answers in turn for a post, one that has moved, a file that is not there, and an address that
/// names nothing.
fn answer(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let half = u32::try_from(MOVED / 2).map_err(text)?;
    timed(rounds, |round| {
        let place = usize::try_from(round / 4 % half).map_err(text)?;
        let (request, right): (String, fn(&Answer) -> bool) = match round % 4 {
            0 => (post((MOVED + 2 * place) % ITEMS), |answer| {
                matches!(answer, Answer::NoTheme { item: Some(_) })
            }),
            1 => (post(2 * place), |answer| {
                matches!(answer, Answer::Redirect { .. })
            }),
            2 => (format!("/media/{place}.jpg"), |answer| {
                *answer == Answer::NotFound
            }),
            _ => (format!("/nothing-{place}/"), |answer| {
                *answer == Answer::NotFound
            }),
        };
        let answer = served.answer(&request, None, moment).map_err(text)?;
        expect(right(&answer), (request, &answer))
    })
}

/// Gives an ordinary post again and again, rendered once.
fn reuse(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::plain(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    let first = served.rendered(&id, moment).map_err(text)?;
    let first = first.ok_or("the post is missing")?;
    timed(rounds, |_| {
        let again = served.rendered(&id, moment).map_err(text)?;
        let same = again.is_some_and(|again| Arc::ptr_eq(&first, &again));
        expect(same, same)
    })
}

/// Sends requests as a browser does over one connection to a server in this process, for a post, a
/// post that has moved, and an address that names nothing.
fn request(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Arc::new(served(&Site::full(folder), folder)?);
    let moment = MOMENT.parse().map_err(text)?;
    let listen = "127.0.0.1:0".parse().map_err(text)?;
    let listen = LoopbackAddress::new(listen).ok_or("no loopback address")?;
    let server = Server::bind(Listening::SameMachine(listen)).map_err(text)?;
    let (address, stopper) = (server.address(), server.stopper());
    let rules = IngressRules {
        trusted_proxies: TrustedProxies::default(),
        rate_limit: Some(RateLimit::new(1_000_000, Some(1_000_000)).map_err(text)?),
        cors: site.site.cors().clone(),
        base_address: site.site.base_address().clone(),
    };
    let running = thread::spawn(move || {
        let phases = Arc::new(NoExtensions);
        server.run(
            Limits::default(),
            rules,
            site,
            phases,
            move || moment,
            &Discarded,
        )
    });
    let half = u32::try_from(MOVED / 2).map_err(text)?;
    let connection = RefCell::new(Connection::open(address).map_err(text)?);
    let measured = timed(rounds, |round| {
        let place = usize::try_from(round / 3 % half).map_err(text)?;
        let (path, status) = match round % 3 {
            0 => (post((MOVED + 2 * place) % ITEMS), 503),
            1 => (post(2 * place), 301),
            _ => ("/nothing/".to_owned(), 404),
        };
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: example.com\r\nUser-Agent: Mozilla/5.0\r\n\
             Accept: text/html,application/xhtml+xml\r\nAccept-Language: en\r\n\
             Accept-Encoding: gzip, deflate, br\r\nConnection: keep-alive\r\n\
             X-Forwarded-For: 203.0.113.9\r\n\r\n"
        );
        let mut connection = connection.borrow_mut();
        let reply = connection
            .send(&request)
            .and_then(|()| connection.answer())
            .map_err(text)?;
        expect(reply.status == status, (path, reply.status))
    });
    drop(connection);
    stopper.stop();
    running.join().map_err(text)?;
    measured
}
