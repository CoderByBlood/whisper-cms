//! What handlers of events cost a request: specs/022-event-bus-phases SC-001 to SC-003. The bounds
//! of time are the spec's in builds without debug assertions and ten times them otherwise. Unix
//! only, as the measures of `whisper serve` are.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::time::{Duration, Instant};

use domain::extension::PackagePath;
use testkit::http::Connection;
use testkit::packages::{Package, modules};

use crate::events::{listened, listener};
use crate::extensions::acme;
use crate::serve_timing::{MEASURING, SLACK, over};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

/// The events that handlers of requests subscribe to.
const OF_REQUESTS: [&str; 4] = [
    "request.received",
    "content.resolved",
    "response.answering",
    "response.sent",
];

/// A site with a page and `count` plugins, each with a handler of the events of requests that runs `body`, or
/// none if there is no body.
fn site_of(count: usize, body: Option<&str>) -> (Site, Serving) {
    let packages: Vec<(String, Package)> = (0..count)
        .map(|number| {
            let id = format!("acme/p{number:02}");
            let package = match body {
                Some(body) => {
                    let module = modules::text(&format!(
                        "(module (memory (export \"memory\") 1)
                            (func (export \"whispercms_event\") (param i32 i32) {body}))"
                    ));
                    listener(&id, &OF_REQUESTS).with(PackagePath::MODULE, &module)
                }
                None => Package::plugin(&id, "1.0.0"),
            };
            (id, package.signed(&acme()).unwrap())
        })
        .collect();
    let packages: Vec<(&str, &Package)> = packages
        .iter()
        .map(|(id, package)| (id.as_str(), package))
        .collect();
    let site = listened(&packages);
    // One visitor asks for all.
    let fast = format!(
        "{}\n[rate_limit]\nrequests_per_minute = 1000000\nburst = 1000000\n",
        site_toml(ONE)
    );
    site.commit("main", &[("site.toml", fast.as_bytes())]);
    let server = Serving::start(&site, &[]);
    (site, server)
}

/// How long each of `count` requests to `server` took, one after another over one connection,
/// after a few that are not counted.
fn times(server: &Serving, count: usize) -> Vec<Duration> {
    let mut ask = over(Connection::open(server.address).unwrap(), 0);
    let mut timed = |number: usize| {
        let (target, status) = if number.is_multiple_of(2) {
            ("/about/".to_owned(), 200)
        } else {
            (format!("/missing/{number}/"), 404)
        };
        let started = Instant::now();
        let reply = ask(&target);
        let took = started.elapsed();
        assert_eq!(reply.status, status, "{target}");
        took
    };
    for number in 0..100 {
        timed(number);
    }
    (0..count).map(timed).collect()
}

/// The 95th percentile of `times`.
fn p95(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times.get(times.len() * 95 / 100).copied().unwrap()
}

/// The best 95th percentile of each server of `servers` in `rounds` rounds of 1,000 requests, which
/// take turns so that what slows the machine slows each alike.
pub fn best<const N: usize>(servers: [&Serving; N], rounds: usize) -> [Duration; N] {
    let mut best = [Duration::MAX; N];
    for _ in 0..rounds {
        for (server, best) in servers.iter().zip(&mut best) {
            *best = (*best).min(p95(times(server, 1_000)));
        }
    }
    best
}

/// Fails if pages take longer from a server that has `what` than from one that has not, as `start` starts them.
///
/// One start of a server is some percent faster or slower than another of the same kind, for as long as it runs: that
/// is more than the bound, so three starts of each kind are compared. By chance the fastest of all may be one without
/// `what`: only if the others seem slower, more servers are started, twice at most, and the best of all starts are
/// compared. What is allowed for the differences between starts stays that of the first three.
pub fn costs_nothing(what: &str, start: impl Fn(bool) -> (Site, Serving)) {
    let mut fastest = [Duration::MAX; 2];
    let mut differs = None;
    for _ in 0..3 {
        let sites = [false, true, false, true, false, true].map(&start);
        let [first, with_first, second, with_second, third, with_third] =
            best(sites.each_ref().map(|(_, server)| server), 11);
        let without = [first, second, third];
        let with = [with_first, with_second, with_third];
        println!("95th percentile: without {what} {without:?}, with it {with:?}");
        let [least, least_with] = [without, with].map(|times| times.into_iter().min().unwrap());
        // How far servers of the same kind differ is what measuring alone adds.
        let differ = without.into_iter().max().unwrap().abs_diff(least);
        let differ = *differs.get_or_insert(differ);
        let [without, with] = fastest;
        let (without, with) = (without.min(least), with.min(least_with));
        fastest = [without, with];
        if with <= without + without * 2 * SLACK / 100 + differ {
            return;
        }
    }
    let [without, with] = fastest;
    panic!(
        "{with:?} with {what} is more than {without:?} without it and {differs:?} that starts differ"
    );
}

/// SC-001.
#[test]
fn extensions_without_subscriptions_cost_requests_nothing() {
    let _measuring = MEASURING.lock();
    costs_nothing("three extensions that subscribe to nothing", |has| {
        site_of(if has { 3 } else { 0 }, None)
    });
}

/// SC-002.
#[test]
fn twenty_handlers_that_do_nothing_cost_at_most_two_milliseconds() {
    let _measuring = MEASURING.lock();
    let (_a, without) = site_of(0, None);
    let (_b, idle) = site_of(20, Some(""));
    let [without, idle] = best([&without, &idle], 3);
    println!("95th percentile: without handlers {without:?}, with 20 that do nothing {idle:?}");
    let more = idle.saturating_sub(without);
    assert!(more <= Duration::from_millis(2) * SLACK, "{more:?} more");
}

/// SC-003: those that end without finishing are failures, and soon in quarantine; until then each
/// request runs all of them.
#[test]
fn twenty_handlers_that_use_all_they_may_hold_no_request_up_more_than_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let (_a, without) = site_of(0, None);
    let (_b, busy) = site_of(20, Some("(loop br 0)"));
    let usual = times(&without, 200);
    let mut ask = over(Connection::open(busy.address).unwrap(), 1);
    let slowest = (0..20)
        .map(|number| {
            let started = Instant::now();
            assert_eq!(ask(&format!("/missing/{number}/")).status, 404);
            started.elapsed()
        })
        .max()
        .unwrap();
    let usual = usual.into_iter().max().unwrap();
    println!("slowest request: without handlers {usual:?}, with 20 that never end {slowest:?}");
    let more = slowest.saturating_sub(usual);
    assert!(more <= Duration::from_millis(50) * SLACK, "{more:?} more");
}
