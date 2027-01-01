//! What events of plugins cost a request: specs/081-plugin-events SC-001 to SC-003. Unix only, as `measuring` is.
#![cfg(unix)]

use std::time::Duration;

use domain::extension::EventName;
use testkit::http::Connection;
use testkit::packages::{Package, modules};

use crate::events_reference::usual;
use crate::measuring::{Clock, over};
use crate::proposals::site;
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

/// SC-002.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn one_event_to_twenty_plugins_costs_at_most_three_milliseconds() {
    let without = usual(&served(&[]).1);
    let with = usual(&served(&shop(&[EventName::RequestReceived], 1, 20, "")).1);
    println!("95th percentile: without plugins {without:?}, with one event to 20 {with:?}");
    let more = with.saturating_sub(without);
    assert!(more <= Duration::from_millis(3), "{more:?} more");
}

/// SC-003. A subscriber that uses up its part is no failure, so every request runs all of them.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn plugins_that_emit_and_use_all_they_may_hold_no_request_up_more_than_fifty_milliseconds() {
    let slowest = |plugins: &[(String, Package)]| {
        let (_site, server) = served(plugins);
        let clock = Clock::start();
        let mut visitor = over(Connection::open(server.address).unwrap(), 0);
        let asked = (0..40).map(|_| {
            let (reply, asked) = visitor.timed("/about/");
            assert_eq!(reply.status, 200);
            asked
        });
        clock.times(asked.collect()).into_iter().max().unwrap()
    };
    for (count, listeners) in [(16, 20), (8, 20), (1, 20), (1, 1)] {
        let usual = slowest(&[]);
        let slowest = slowest(&shop(&OF_REQUESTS, count, listeners, "(loop br 0)"));
        println!("{count} events to {listeners}: the slowest {slowest:?}, without {usual:?}");
        let more = slowest.saturating_sub(usual);
        assert!(more <= Duration::from_millis(50), "{more:?} more");
    }
}
