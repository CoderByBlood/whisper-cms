//! What events of plugins cost a request: specs/081-plugin-events SC-001 to SC-003. The bounds of time
//! are the spec's in builds without debug assertions and ten times them otherwise. Unix only, as the
//! measures of `whisper serve` are.
#![cfg(unix)]

use std::time::{Duration, Instant};

use domain::extension::EventName;
use testkit::http::Connection;
use testkit::packages::{Package, modules};

use crate::events_timing::best;
use crate::proposals::site;
use crate::serve_timing::{MEASURING, SLACK, over};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::tellers::plugin;

/// The events of a request.
const OF_REQUESTS: [EventName; 4] = [
    EventName::RequestReceived,
    EventName::ContentResolved,
    EventName::ResponseAnswering,
    EventName::ResponseSent,
];

/// The site that shows everything with `plugins`, and its server.
fn served(plugins: &[(String, Package)]) -> (Site, Serving) {
    let plugins: Vec<_> = plugins.iter().map(|(id, one)| (id.as_str(), one)).collect();
    let site = site(&plugins);
    let server = Serving::start(&site, &[]);
    (site, server)
}

/// The plugin `acme/shop`, which emits `count` events of 1 KB at each of `events`, and `listeners`
/// plugins that do `body` when they are told of one.
fn shop(
    events: &[EventName],
    count: usize,
    listeners: usize,
    body: &str,
) -> Vec<(String, Package)> {
    let text = "a".repeat(990);
    let event = format!(r#"{{"event":"x","data":{{"text":"{text}"}}}}"#);
    let each = events.iter().flat_map(|one| vec![*one; count]);
    let actions: Vec<_> = each.map(|one| (one.number(), "emit", &*event)).collect();
    let names: Vec<_> = events.iter().map(|one| one.as_str()).collect();
    let emits = "[emits.x]\nvalues = { text = \"text\" }\n";
    let shop = plugin("acme/shop", &names, emits, &modules::acting(&actions, ""));
    let module = modules::acting(&[], body);
    let listens = "[listens.\"acme/shop:x\"]\nvalues = { text = \"text\" }\n";
    let listeners = (0..listeners).map(|number| {
        let id = format!("acme/z{number:02}");
        let one = plugin(&id, &[], listens, &module);
        (id, one)
    });
    listeners.chain([("acme/shop".to_owned(), shop)]).collect()
}

/// Three plugins that only watch requests, and may emit an event if `may`, which they never do.
fn watching(may: bool) -> Vec<(String, Package)> {
    let tables = if may { "[emits.x]\n" } else { "" };
    let events = ["request.received", "content.resolved", "response.answering"];
    let module = modules::acting(&[], "");
    let ids = (0..3).map(|number| format!("acme/p{number}"));
    ids.map(|id| {
        let one = plugin(&id, &events, tables, &module);
        (id, one)
    })
    .collect()
}

/// SC-001, as far as one version can tell: plugins that may emit and do not cost what those cost that
/// may not. Three starts of each kind are compared, as in `events_timing`.
#[test]
fn plugins_that_emit_nothing_cost_what_those_cost_that_only_watch() {
    let _measuring = MEASURING.lock();
    let sites: Vec<(Site, Serving)> = [false, true, false, true, false, true]
        .into_iter()
        .map(|may| served(&watching(may)))
        .collect();
    let servers: [&Serving; 6] = std::array::from_fn(|at| &sites.get(at).unwrap().1);
    let [first, may_first, second, may_second, third, may_third] = best(servers, 11);
    let watch = [first, second, third];
    let may = [may_first, may_second, may_third];
    println!("95th percentile: only watching {watch:?}, emitting nothing {may:?}");
    let fastest = first.min(second).min(third);
    let slowest = first.max(second).max(third);
    // How far servers of the same kind differ is what measuring alone adds.
    let allowed = fastest + fastest * 2 * SLACK / 100 + slowest.abs_diff(fastest);
    let may = may_first.min(may_second).min(may_third);
    assert!(may <= allowed, "{may:?} is more than {allowed:?}");
}

/// SC-002.
#[test]
fn one_event_to_twenty_plugins_costs_at_most_three_milliseconds() {
    let _measuring = MEASURING.lock();
    let (_a, without) = served(&[]);
    let (_b, with) = served(&shop(&[EventName::RequestReceived], 1, 20, ""));
    let [without, with] = best([&without, &with], 3);
    println!("95th percentile: without plugins {without:?}, with one event to 20 {with:?}");
    let more = with.saturating_sub(without);
    assert!(more <= Duration::from_millis(3) * SLACK, "{more:?} more");
}

/// SC-003. A subscriber that uses up its part is no failure, so every request runs all of them.
#[test]
fn plugins_that_emit_and_use_all_they_may_hold_no_request_up_more_than_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let (_a, without) = served(&[]);
    for (count, listeners) in [(16, 20), (8, 20), (1, 20), (1, 1)] {
        let (_b, busy) = served(&shop(&OF_REQUESTS, count, listeners, "(loop br 0)"));
        let slowest = |server: &Serving| {
            let mut ask = over(Connection::open(server.address).unwrap(), 0);
            let times = (0..40).map(|_| {
                let started = Instant::now();
                assert_eq!(ask("/about/").status, 200);
                started.elapsed()
            });
            times.max().unwrap()
        };
        let (usual, slowest) = (slowest(&without), slowest(&busy));
        println!("{count} events to {listeners}: the slowest {slowest:?}, without {usual:?}");
        let more = slowest.saturating_sub(usual);
        assert!(more <= Duration::from_millis(50) * SLACK, "{more:?} more");
    }
}
