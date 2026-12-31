//! Plugins that call services that misbehave, and what a server takes meanwhile.

#![expect(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use testkit::http::Connection;
use testkit::packages::Package;
use testkit::packages::services::{Calling, Made};
use testkit::service::{Answering, TestService};

use crate::measuring::{Clock, over, usage};
use crate::proposals::site;
use crate::services::{SENT, declared, head, plugin, service};
use crate::serving::Serving;
use crate::site_repository::Site;

/// The plugin `id` that makes `calls` to `hosts` after each page.
pub fn after_pages(id: &str, hosts: &[&str], calls: &[Made<'_>]) -> (String, Package) {
    let calling = Calling {
        at_events: &[(SENT, calls)],
        ..Calling::default()
    };
    let services: String = hosts.iter().map(|host| declared(host, "")).collect();
    (id.to_owned(), plugin(id, &services, &calling))
}

/// Reads pages of `site` as four visitors, and gives how long each took, and the most
/// memory in kilobytes that the server was seen to take.
pub fn read_pages(site: &Site) -> (Vec<Duration>, u64) {
    let server = Serving::start(site, &[]);
    let (address, id) = (server.address, server.child.id());
    let (clock, reading) = (Clock::start(), AtomicBool::new(true));
    let (asked, most) = thread::scope(|scope| {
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
                let mut reader = over(connection, visitor);
                let times = (0..1_000).map(|_| {
                    let (reply, asked) = reader.timed("/about/");
                    assert_eq!(reply.status, 200);
                    asked
                });
                times.collect::<Vec<_>>()
            })
        });
        let times = readers.map(thread::ScopedJoinHandle::join);
        // Answers without end arrive until each is over its limit.
        thread::sleep(Duration::from_secs(1));
        reading.store(false, Ordering::Relaxed);
        let asked = times.into_iter().flat_map(Result::unwrap).collect();
        (asked, watching.join().expect("it failed"))
    });
    (clock.times(asked), most)
}

/// Two sites whose four plugins call as often as they may after each page, one service that never answers, one that
/// answers without end, and one that is not there; in the second, each call is refused. With the services, which are
/// there as long as they are kept.
pub fn sites() -> (Site, Site, [TestService; 2]) {
    let (silent, first) = service(vec![Answering::Silent]);
    let begins = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    let chunk = [b"4000\r\n", &[b'a'; 0x4000][..], b"\r\n"].concat();
    let (endless, second) = service(vec![Answering::Endless(begins, chunk)]);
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
    (granted, refused, [silent, endless])
}
