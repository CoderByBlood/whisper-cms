//! What calls to services cost those who read pages, and how soon a plugin has its answer:
//! specs/028-outbound-network SC-001 to SC-003 and SC-005. The bounds of time are the spec's in builds without
//! debug assertions and ten times them otherwise. Unix only, as the measures of `whisper serve` are.
#![cfg(unix)]
#![expect(clippy::expect_used, reason = "test helpers: a failure fails the test")]

use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use domain::extension::{Capability, Need};
use serde_json::json;
use testkit::http::Connection;
use testkit::packages::services::{Calling, Made};
use testkit::packages::{Package, modules};
use testkit::service::Answering;

use crate::callers::{endpoint, post};
use crate::endpoints_timing::{p95, served};
use crate::events_timing::best;
use crate::extensions::acme;
use crate::proposals::site;
use crate::serve_timing::{MEASURING, SLACK, over, usage};
use crate::services::{SENT, declared, head, plugin, service};
use crate::serving::Serving;
use crate::site_repository::Site;

/// The most memory in kilobytes that calls to services take (specs/028-outbound-network research R11).
const CALLS: u64 = 56 * 1024;

/// The plugin `id` that makes `calls` to `hosts` after each page.
fn after_pages(id: &str, hosts: &[&str], calls: &[Made<'_>]) -> (String, Package) {
    let calling = Calling {
        at_events: &[(SENT, calls)],
        ..Calling::default()
    };
    let services: String = hosts.iter().map(|host| declared(host, "")).collect();
    (id.to_owned(), plugin(id, &services, &calling))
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

/// SC-001, as far as one version can tell: pages of a site whose plugin has a service, which it does not
/// call, cost what they cost with a plugin that has none. Three starts of each kind are compared, as in
/// `events_timing`.
#[test]
fn services_cost_those_who_read_pages_nothing() {
    let _measuring = MEASURING.lock();
    let (_quiet, host) = service(vec![Answering::Echo]);
    let sites: Vec<(Site, Serving)> = [false, true, false, true, false, true]
        .into_iter()
        .map(|has| {
            let shop = if has {
                after_pages("acme/shop", &[&host], &[])
            } else {
                without_services("acme/shop")
            };
            served(&[shop])
        })
        .collect();
    for (_, server) in &sites {
        // A site whose plugin is refused would be measured without any.
        let extensions = &server.report["extensions"];
        assert_eq!(extensions["refused"], json!([]));
        assert_eq!(
            extensions["handlers"][0]["extensions"],
            json!(["acme/shop"])
        );
    }
    let servers: [&Serving; 6] = std::array::from_fn(|at| &sites.get(at).unwrap().1);
    let [first, has_first, second, has_second, third, has_third] = best(servers, 11);
    println!(
        "95th percentile: without services {:?}, with one {:?}",
        [first, second, third],
        [has_first, has_second, has_third]
    );
    let fastest = first.min(second).min(third);
    let slowest = first.max(second).max(third);
    // How far servers of the same kind differ is what measuring alone adds.
    let allowed = fastest + fastest * 2 * SLACK / 100 + slowest.abs_diff(fastest);
    let has = has_first.min(has_second).min(has_third);
    assert!(has <= allowed, "{has:?} is more than {allowed:?}");
}

/// SC-002: four plugins call as often as they may after each page, one service that never answers, one
/// that answers without end, and one that is not there.
#[test]
fn services_that_misbehave_do_not_slow_those_who_read_pages() {
    let _measuring = MEASURING.lock();
    let (_silent, first) = service(vec![Answering::Silent]);
    let begins = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    let chunk = [b"4000\r\n", &[b'a'; 0x4000][..], b"\r\n"].concat();
    let (_endless, second) = service(vec![Answering::Endless(begins, chunk)]);
    let gone = TcpListener::bind("127.0.0.1:0").unwrap();
    let third = gone.local_addr().unwrap().to_string();
    drop(gone);
    let hosts = [first.as_str(), &second, &third];
    let heads = hosts.map(|host| head(host, "POST", "/", ""));
    let message = vec![b'a'; 100_000];
    let calls = (0..16).filter_map(|at| heads.get(at % 3));
    let calls: Vec<Made<'_>> = calls
        .map(|head| (head.as_str(), message.as_slice()))
        .collect();
    let plugins = ["acme/a", "acme/b", "acme/c", "acme/d"];
    let packages = plugins.map(|id| after_pages(id, &hosts, &calls));
    let packages: Vec<_> = packages
        .iter()
        .map(|(id, one)| (id.as_str(), one))
        .collect();
    let granted = site(&packages);
    // The same plugins, of which each call is refused.
    let refused = site(&packages);
    let grants =
        plugins.map(|id| format!("[grants.\"{id}\"]\ncapabilities = [\"observe-requests\"]\n"));
    let grants = format!("schema = 1\nkind = \"grants\"\n\n{}", grants.concat());
    refused.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let (_, without) = read_pages(&refused);
    let (times, with) = read_pages(&granted);
    let slowest = p95(times);
    println!(
        "95th percentile of pages beside services that misbehave: {slowest:?}; at most {with} KB, \
         and {without} KB without their calls"
    );
    assert!(slowest < Duration::from_millis(50) * SLACK, "{slowest:?}");
    let more = with.saturating_sub(without);
    assert!(more < CALLS, "{more} KB");
}

/// Reads pages of `site` as four visitors, and gives how long each took, and the most
/// memory in kilobytes that the server was seen to take.
fn read_pages(site: &Site) -> (Vec<Duration>, u64) {
    let server = Serving::start(site, &[]);
    let (address, id) = (server.address, server.child.id());
    let reading = AtomicBool::new(true);
    thread::scope(|scope| {
        let watching = scope.spawn(|| {
            let mut most = 0;
            while reading.load(Ordering::Relaxed) {
                most = usage(id).0.max(most);
                thread::sleep(Duration::from_millis(20));
            }
            most
        });
        let readers = [1, 2, 3, 4].map(|visitor| {
            scope.spawn(move || {
                let connection = Connection::open(address).expect("no connection");
                let mut ask = over(connection, visitor);
                let times = (0..1_000).map(|_| {
                    let began = Instant::now();
                    assert_eq!(ask("/about/").status, 200);
                    began.elapsed()
                });
                times.collect::<Vec<_>>()
            })
        });
        let times = readers.map(thread::ScopedJoinHandle::join);
        // Answers without end arrive until each is over its limit.
        thread::sleep(Duration::from_secs(1));
        reading.store(false, Ordering::Relaxed);
        let times = times.into_iter().flat_map(Result::unwrap).collect();
        (times, watching.join().expect("it failed"))
    })
}

/// SC-005: whatever services do, and however many calls a handler waits for, its caller has an answer
/// after three seconds and what the request takes besides. Others are answered meanwhile.
#[test]
fn nobody_waits_longer_than_three_seconds_for_services() {
    let _measuring = MEASURING.lock();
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
    thread::scope(|scope| {
        let callers = [0, 1, 0, 1].map(|at| {
            scope.spawn(move || {
                let began = Instant::now();
                let id = ids.get(at).expect("no plugin");
                let reply = post(address, &format!("/_whisper/plugins/{id}/hook"), b"");
                (reply.status, began.elapsed())
            })
        });
        let mut ask = over(Connection::open(address).expect("no connection"), 1);
        while !callers.iter().all(thread::ScopedJoinHandle::is_finished) {
            let began = Instant::now();
            assert_eq!(ask("/about/").status, 200);
            pages.push(began.elapsed());
        }
        for caller in callers {
            let (status, took) = caller.join().expect("it failed");
            assert_eq!(status, 200, "{}", server.log());
            waited.push(took);
        }
    });
    let longest = waited.iter().max().copied().unwrap();
    let slowest = p95(pages);
    println!("handlers that waited took {longest:?} at most, and pages meanwhile {slowest:?}");
    let most = Duration::from_secs(3) + Duration::from_millis(100) * SLACK;
    assert!(longest < most, "{longest:?}");
    assert!(slowest < Duration::from_millis(50) * SLACK, "{slowest:?}");
}

/// SC-003: each call is made and told, and the plugin's next call, which it makes when it is told, is at
/// another service. All of that together takes less than the time for the first part alone.
#[test]
fn a_plugin_has_its_answer_within_a_hundred_milliseconds() {
    let _measuring = MEASURING.lock();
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
    assert!(slowest < Duration::from_millis(100) * SLACK, "{slowest:?}");
}
