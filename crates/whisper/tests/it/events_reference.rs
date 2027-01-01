//! What handlers of events cost a request: specs/022-event-bus-phases SC-001 to SC-003. Unix only, as `measuring`
//! is.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use domain::extension::PackagePath;
use testkit::http::Connection;
use testkit::packages::{Package, modules};

use crate::events::{listened, listener};
use crate::extensions::acme;
use crate::measuring::{Clock, over, p95};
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
    let clock = Clock::start();
    let mut visitor = over(Connection::open(server.address).unwrap(), 0);
    let mut timed = |number: usize| {
        let (target, status) = if number.is_multiple_of(2) {
            ("/about/".to_owned(), 200)
        } else {
            (format!("/missing/{number}/"), 404)
        };
        let (reply, asked) = visitor.timed(&target);
        assert_eq!(reply.status, status, "{target}");
        asked
    };
    for number in 0..100 {
        timed(number);
    }
    clock.times((0..count).map(timed).collect())
}

/// How long 95 of 100 requests to `server` take at most, of a thousand.
pub fn usual(server: &Serving) -> Duration {
    p95(times(server, 1_000))
}

/// SC-002.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn twenty_handlers_that_do_nothing_cost_at_most_two_milliseconds() {
    let without = usual(&site_of(0, None).1);
    let idle = usual(&site_of(20, Some("")).1);
    println!("95th percentile: without handlers {without:?}, with 20 that do nothing {idle:?}");
    let more = idle.saturating_sub(without);
    assert!(more <= Duration::from_millis(2), "{more:?} more");
}

/// SC-003: those that end without finishing are failures, and soon in quarantine; until then each
/// request runs all of them.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn twenty_handlers_that_use_all_they_may_hold_no_request_up_more_than_fifty_milliseconds() {
    let usual = times(&site_of(0, None).1, 200);
    let (_site, busy) = site_of(20, Some("(loop br 0)"));
    let clock = Clock::start();
    let mut visitor = over(Connection::open(busy.address).unwrap(), 1);
    let asked = (0..20).map(|number| {
        let (reply, asked) = visitor.timed(&format!("/missing/{number}/"));
        assert_eq!(reply.status, 404);
        asked
    });
    let slowest = clock.times(asked.collect()).into_iter().max().unwrap();
    let usual = usual.into_iter().max().unwrap();
    println!("slowest request: without handlers {usual:?}, with 20 that never end {slowest:?}");
    let more = slowest.saturating_sub(usual);
    assert!(more <= Duration::from_millis(50), "{more:?} more");
}
