//! How long calls to services hold up those who read pages, and how soon a plugin has its answer:
//! specs/028-outbound-network SC-001 to SC-003 and SC-005. Unix only, as `measuring` is.
#![cfg(unix)]
#![expect(clippy::expect_used, reason = "a test fails by panicking")]

use std::thread;
use std::time::{Duration, Instant};

use domain::extension::{Capability, Need};
use serde_json::json;
use testkit::http::Connection;
use testkit::packages::services::{Calling, Made};
use testkit::packages::{Package, modules};
use testkit::service::Answering;

use crate::callers::{endpoint, post};
use crate::endpoints_reference::served;
use crate::events_reference::usual;
use crate::extensions::acme;
use crate::measuring::{Clock, Visitor, over, p95};
use crate::misbehaving::{after_pages, read_pages, sites};
use crate::services::{SENT, declared, head, plugin, service};

/// SC-002.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn services_that_misbehave_do_not_slow_those_who_read_pages() {
    let (granted, _, _services) = sites();
    let (times, _) = read_pages(&granted);
    let slowest = p95(times);
    println!("95th percentile of pages beside services that misbehave: {slowest:?}");
    assert!(slowest < Duration::from_millis(50), "{slowest:?}");
}

/// SC-005: whatever services do, and however many calls a handler waits for, its caller has an answer
/// after three seconds and what the request takes besides. Others are answered meanwhile.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn nobody_waits_longer_than_three_seconds_for_services() {
    let (_silent, first) = service(vec![Answering::Silent]);
    let begins = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    let slow = Answering::Say(vec![begins; 100], Duration::from_millis(200));
    let (_slow, second) = service(vec![slow]);
    let heads = [&first, &second].map(|host| head(host, "GET", "/", ""));
    let [one, other] = &heads;
    let waits: [Made<'_>; 4] = [(other, b""), (one, b""), (other, b""), (one, b"")];
    let calling = Calling {
        at_endpoints: Some(&[]),
        waits: &waits,
        ..Calling::default()
    };
    let hook = endpoint("hook", "POST", "hook", "");
    let tables = declared(&first, "wait = true") + &declared(&second, "wait = true") + &hook;
    let ids = ["acme/a", "acme/b"];
    let plugins = ids.map(|id| (id.to_owned(), plugin(id, &tables, &calling)));
    let (_site, server) = served(&plugins);
    let address = server.address;
    let (mut waited, mut pages) = (Vec::new(), Vec::new());
    let clock = Clock::start();
    thread::scope(|scope| {
        let callers = [0, 1, 0, 1].map(|at| {
            scope.spawn(move || {
                let mut connection = Connection::open(address).expect("no connection");
                let port = connection.local().expect("no port").port();
                let mut caller = Visitor::new(port, |id: &str| {
                    let head = format!(
                        "POST /_whisper/plugins/{id}/hook HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n"
                    );
                    connection.send(&head).expect("not sent");
                    connection.answer().expect("no answer")
                });
                let (reply, asked) = caller.timed(ids.get(at).expect("no plugin"));
                (reply.status, asked)
            })
        });
        let mut reader = over(Connection::open(address).expect("no connection"), 1);
        while !callers.iter().all(thread::ScopedJoinHandle::is_finished) {
            let (reply, asked) = reader.timed("/about/");
            assert_eq!(reply.status, 200);
            pages.push(asked);
        }
        for caller in callers {
            let (status, took) = caller.join().expect("it failed");
            assert_eq!(status, 200, "{}", server.log());
            waited.push(took);
        }
    });
    let callers = waited.len();
    let mut waited = clock.times([waited, pages].concat());
    let slowest = p95(waited.split_off(callers));
    let longest = waited.into_iter().max().unwrap();
    println!("handlers that waited took {longest:?} at most, and pages meanwhile {slowest:?}");
    let most = Duration::from_secs(3) + Duration::from_millis(100);
    assert!(longest < most, "{longest:?}");
    assert!(slowest < Duration::from_millis(50), "{slowest:?}");
}

/// SC-003: each call is made and told, and the plugin's next call, which it makes when it is told, is at
/// another service. All of that together takes less than the time for the first part alone.
#[test]
fn a_plugin_has_its_answer_within_a_hundred_milliseconds() {
    let (_mail, first) = service(vec![Answering::Echo]);
    let (told, second) = service(vec![Answering::Echo]);
    let (call, next) = (head(&first, "POST", "/", ""), head(&second, "GET", "/", ""));
    let calling = Calling {
        at_endpoints: Some(&[(&call, b"{}")]),
        at_outcomes: &[(&next, b"")],
        ..Calling::default()
    };
    let hook = endpoint("hook", "POST", "hook", "");
    let tables = declared(&first, "") + &declared(&second, "") + &hook;
    // Each may make 120 calls in a minute, and a chain has five.
    let ids = ["a", "b", "c", "d", "e"].map(|name| format!("acme/{name}"));
    let plugins = ids
        .each_ref()
        .map(|id| (id.clone(), plugin(id, &tables, &calling)));
    let (_site, server) = served(&plugins);
    let mut times = Vec::new();
    for _ in 0..20 {
        for id in &ids {
            let before = told.received().len();
            let began = Instant::now();
            let reply = post(server.address, &format!("/_whisper/plugins/{id}/hook"), b"");
            assert_eq!(reply.text(), "0");
            while told.received().len() == before {
                assert!(
                    began.elapsed() < Duration::from_secs(10),
                    "{}",
                    server.log()
                );
                thread::sleep(Duration::from_micros(200));
            }
            times.push(began.elapsed());
            // The rest of the chain is done before the next one is measured.
            while told.received().len() < before + 4 {
                assert!(
                    began.elapsed() < Duration::from_secs(10),
                    "{}",
                    server.log()
                );
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
    let slowest = p95(times);
    println!("95th percentile until a plugin was told, and called again: {slowest:?}");
    assert!(slowest < Duration::from_millis(100), "{slowest:?}");
}

/// The plugin `id` that is told of each page like those of [`after_pages`], and knows nothing of services.
/// Its memory is as large and begins with as many bytes at the same place, as preparing these for each call
/// takes time that has nothing to do with services.
fn without_services(id: &str) -> (String, Package) {
    let module = modules::text(&format!(
        r#"(module
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            (memory (export "memory") 19)
            (data (i32.const 1179648) "{data}")
            (func (export "whispercms_event") (param $event i32) (param i32)
                (if (i32.eq (local.get $event) (i32.const {SENT})) (then))))"#,
        data = "a".repeat(34),
    ));
    let plugin = Package::plugin(id, "1.0.0")
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .subscribing(&["response.sent"])
        .with("module.wasm", &module);
    (id.to_owned(), plugin.signed(&acme()).expect("not signed"))
}

/// SC-001, as far as one version can tell: pages of a site whose plugin has a service, which it does not call, take at
/// most a fiftieth longer than with a plugin that has none.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn services_cost_those_who_read_pages_nothing() {
    let (_quiet, host) = service(vec![Answering::Echo]);
    let [without, with] = [
        without_services("acme/shop"),
        after_pages("acme/shop", &[&host], &[]),
    ]
    .map(|shop| {
        let (_site, server) = served(&[shop]);
        // A site whose plugin is refused would be measured without any.
        let extensions = &server.report["extensions"];
        assert_eq!(extensions["refused"], json!([]));
        assert_eq!(
            extensions["handlers"][0]["extensions"],
            json!(["acme/shop"])
        );
        usual(&server)
    });
    println!("95th percentile: without a service {without:?}, with one {with:?}");
    assert!(with <= without + without * 2 / 100, "{with:?}, {without:?}");
}
