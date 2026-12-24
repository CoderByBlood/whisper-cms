//! Process tests of services that are slow or broken, and of plugins that call too much
//! (specs/028-outbound-network US4). What takes minutes, as the pauses of a service do, is shown with
//! moments that a test gives, in `application`.

use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use testkit::packages::Package;
use testkit::packages::services::{Calling, Made};
use testkit::service::Answering;

use crate::callers::{SHOP, endpoint, post};
use crate::proposals::site;
use crate::serve_stop::{CTRL_C, serving, terminal};
use crate::services::{declared, head, plugin, received, service};
use crate::serving::Serving;

/// The plugin `id` whose endpoint `hook` makes `calls` to `hosts`.
fn hook(id: &str, hosts: &[&str], calls: &[Made<'_>]) -> Package {
    let calling = Calling {
        at_endpoints: Some(calls),
        ..Calling::default()
    };
    let services: String = hosts.iter().map(|host| declared(host, "")).collect();
    let tables = services + &endpoint("hook", "POST", "hook", "");
    plugin(id, &tables, &calling)
}

/// What the endpoint of `acme/shop` says of its calls.
fn told(address: SocketAddr) -> String {
    let reply = post(address, &format!("{SHOP}hook"), b"");
    assert_eq!(reply.status, 200);
    reply.text()
}

/// Scenario 1.
#[test]
fn a_call_that_is_not_answered_ends_in_time() {
    let (silent, host) = service(vec![Answering::Silent]);
    let head = head(&host, "POST", "/", r#""seconds":1"#);
    let shop = hook("acme/shop", &[&host], &[(&head, b"{}")]);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let began = Instant::now();
    assert_eq!(told(server.address), "0");
    let log = server.log_with(&["timed-out"]);
    assert!(log.contains(r#"\"failure\":\"timed-out\""#), "{log}");
    assert!(began.elapsed() >= Duration::from_secs(1));
    // It may have done what it was asked for, and is not asked again.
    assert_eq!(silent.received().len(), 1);
}

/// Scenarios 2 and 3.
#[test]
fn a_service_that_fails_is_left_alone_and_others_are_called() {
    let garbage = Answering::Say(vec![b"220 mail ready\r\n".to_vec()], Duration::ZERO);
    let (broken, first) = service(vec![garbage]);
    let (good, second) = service(vec![Answering::Echo]);
    let heads = [&first, &second].map(|host| head(host, "POST", "/", ""));
    let calls = heads.each_ref().map(|head| (head.as_str(), &b""[..]));
    let shop = hook("acme/shop", &[&first, &second], &calls);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    for count in 1..=5 {
        assert_eq!(told(server.address), "00");
        assert_eq!(received(&good, count).len(), count, "{}", server.log());
        assert_eq!(received(&broken, count).len(), count, "{}", server.log());
    }
    let paused = "is not called for this time";
    let log = server.log_with(&[paused]);
    let said: Vec<_> = log.lines().filter(|line| line.contains(paused)).collect();
    assert!(
        matches!(said[..], [one] if one.contains(&first) && one.contains("acme/shop")),
        "{log}"
    );
    for count in 6..=8 {
        assert_eq!(told(server.address), "00");
        assert_eq!(received(&good, count).len(), count, "{}", server.log());
    }
    let log = server.log_with(&[r#"\"failure\":\"paused\""#]);
    assert!(log.contains(r#"\"failure\":\"paused\""#), "{log}");
    assert_eq!(broken.connections(), 5);
}

/// Scenario 4.
#[test]
fn a_plugin_that_calls_too_much_takes_nothing_from_others() {
    let (_silent, first) = service(vec![Answering::Silent]);
    let (good, second) = service(vec![Answering::Echo]);
    let head_of_many = head(&first, "GET", "/", "");
    let many: Vec<Made<'_>> = (0..17).map(|_| (head_of_many.as_str(), &b""[..])).collect();
    let shop = hook("acme/shop", &[&first], &many);
    let one = head(&second, "GET", "/", "");
    let other = hook("acme/other", &[&second], &[(&one, b"")]);
    let site = site(&[("acme/other", &other), ("acme/shop", &shop)]);
    let server = Serving::start(&site, &[]);
    // The seventeenth of a handler is one too many.
    assert_eq!(told(server.address), "0".repeat(16) + "5");
    let mut last = String::new();
    for _ in 0..5 {
        last = told(server.address);
    }
    assert_eq!(last, "5".repeat(17));
    let reply = post(server.address, "/_whisper/plugins/acme/other/hook", b"");
    assert_eq!(reply.text(), "0");
    assert_eq!(received(&good, 1).len(), 1, "{}", server.log());
}

/// Scenario 5: nothing listens there at first.
#[test]
fn a_call_that_did_not_arrive_is_repeated() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let host = address.to_string();
    let head = head(&host, "POST", "/", "");
    let shop = hook("acme/shop", &[&host], &[(&head, b"order")]);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let began = Instant::now();
    assert_eq!(told(server.address), "0");
    // The first attempt fails at once, and the plugin is told only when the last one did.
    let log = server.log_with(&["no-connection"]);
    let log = if log.contains("no-connection") {
        log
    } else {
        server.log_with(&["no-connection"])
    };
    assert!(log.contains(r#"\"failure\":\"no-connection\""#), "{log}");
    assert!(
        began.elapsed() >= Duration::from_secs(12),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(log.matches(r#"\"failure\":"#).count(), 1, "{log}");
}

/// Scenario 6.
#[test]
fn a_stop_says_how_many_calls_are_lost() {
    let (silent, host) = service(vec![Answering::Silent]);
    let head = head(&host, "GET", "/", "");
    let calls: Vec<Made<'_>> = (0..6).map(|_| (head.as_str(), &b""[..])).collect();
    let shop = hook("acme/shop", &[&host], &calls);
    let site = site(&[("acme/shop", &shop)]);
    let mut server = terminal(&site, &[]);
    let address = serving(&mut server);
    assert_eq!(told(address), "000000");
    // Four are under way, and two wait.
    assert_eq!(received(&silent, 4).len(), 4);
    let began = Instant::now();
    server.type_keys(CTRL_C);
    let (succeeded, shown) = server.finish();
    assert!(succeeded, "{shown}");
    assert!(began.elapsed() < Duration::from_secs(20));
    assert!(shown.contains("are lost, as the server stopped"), "{shown}");
    assert!(
        shown.contains("acme/shop") && shown.contains('6'),
        "{shown}"
    );
}
