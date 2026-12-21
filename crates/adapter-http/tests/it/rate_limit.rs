//! Contract tests of how often one visitor may ask, and of how many connections they may have
//! (specs/019-ingress-controller FR-008 to FR-012, contracts/http.md rows 1 and 3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Limits};
use application::serving::Answer;
use domain::ingress::{RateLimit, TrustedProxies};
use domain::media::MediaType;
use testkit::fakes::{FakeAnswers, Gate};
use testkit::http::{Connection, Reply};

use crate::support::{Running, limits, rules};

fn limited(requests_per_minute: i64, burst: i64) -> IngressRules {
    IngressRules {
        rate_limit: Some(RateLimit::new(requests_per_minute, Some(burst)).unwrap()),
        ..rules()
    }
}

/// `rules`, with every machine speaking for itself.
fn direct(rules: IngressRules) -> IngressRules {
    IngressRules {
        trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
        ..rules
    }
}

fn site(rules: IngressRules, limits: Limits) -> Running {
    Running::by(
        rules,
        limits,
        FakeAnswers::default().with("/", Answer::NoTheme { item: None }),
    )
}

impl Running {
    /// The answer to a request of the visitor at `address`, through a proxy on this machine.
    fn visitor(&self, address: &str) -> Reply {
        self.ask("GET", "/", &[&format!("X-Forwarded-For: {address}")])
    }
}

#[test]
fn after_the_burst_a_visitor_is_refused_until_the_time_they_are_told() {
    let site = site(direct(limited(30, 3)), limits());
    for _ in 0..3 {
        assert_eq!(site.get("/").status, 503);
    }
    let refused = site.get("/");
    assert_eq!(refused.status, 429);
    assert_eq!(refused.header("cache-control"), Some("no-store"));
    assert!(refused.text().contains("<h1>Too many requests</h1>"));
    assert_eq!(site.asked(), 3);
    let wait: u64 = refused.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=2).contains(&wait), "{wait}");
    std::thread::sleep(Duration::from_secs(wait));
    assert_eq!(site.get("/").status, 503);
}

#[test]
fn each_visitor_has_an_allowance_of_their_own() {
    let site = site(limited(1, 2), limits());
    for address in ["192.0.2.1", "192.0.2.2", "2001:db8:0:1::1"] {
        let statuses = [(); 3].map(|()| site.visitor(address).status);
        assert_eq!(statuses, [503, 503, 429], "{address}");
    }
    // The same network, and the same address written as IPv6.
    assert_eq!(site.visitor("2001:db8:0:1::2").status, 429);
    assert_eq!(site.visitor("::ffff:192.0.2.1").status, 429);
    assert_eq!(site.visitor("2001:db8:0:2::1").status, 503);
}

#[test]
fn every_request_counts_but_those_for_health_and_those_that_are_not_http() {
    let health = "/_whisper/health";
    let site = site(direct(limited(1, 2)), limits());
    for _ in 0..4 {
        assert_eq!(site.get(health).status, 200);
        let mut connection = Connection::open(site.address).unwrap();
        connection.send("hello there\r\n\r\n").unwrap();
        assert_eq!(connection.answer().unwrap().status, 400);
    }
    // Requests that are refused for another reason.
    assert_eq!(site.ask("POST", "/", &[]).status, 405);
    assert_eq!(site.ask("GET", "/", &["Host: b"]).status, 400);
    assert_eq!(site.ask("POST", "/", &[]).status, 429);
    assert_eq!(site.get("/").status, 429);
    assert_eq!(site.get(health).status, 200);
    assert_eq!(site.asked(), 0);
}

#[test]
fn the_wait_told_is_in_whole_seconds_rounded_up() {
    let site = site(direct(limited(1, 1)), limits());
    assert_eq!(site.get("/").status, 503);
    let refused = site.get("/");
    let wait: u64 = refused.header("retry-after").unwrap().parse().unwrap();
    assert!((30..=60).contains(&wait), "{wait}");
}

#[test]
fn a_site_may_have_no_limit() {
    let none = IngressRules {
        rate_limit: None,
        ..rules()
    };
    let site = site(direct(none), limits());
    for _ in 0..700 {
        assert_eq!(site.get("/").status, 503);
    }
}

#[test]
fn when_too_many_are_remembered_the_one_who_is_limited_still_is() {
    let few = Limits {
        visitors: 8,
        ..limits()
    };
    let site = site(limited(1, 4), few);
    for expected in [503, 503, 503, 503, 429] {
        assert_eq!(site.visitor("192.0.2.1").status, expected);
    }
    for n in 0..100 {
        assert_eq!(site.visitor(&format!("198.51.100.{n}")).status, 503);
    }
    assert_eq!(site.visitor("192.0.2.1").status, 429);
    // The first of the others was forgotten, and has a full allowance.
    for expected in [503, 503, 503, 503, 429] {
        assert_eq!(site.visitor("198.51.100.0").status, expected);
    }
}

#[test]
fn a_server_that_can_remember_nearly_nobody_answers_everyone() {
    for visitors in 0..3 {
        let few = Limits {
            visitors,
            ..limits()
        };
        let site = site(limited(1, 1), few);
        for n in 0..10 {
            assert_eq!(site.visitor(&format!("198.51.100.{n}")).status, 503);
        }
    }
}

#[test]
fn forgetting_leaves_those_who_have_used_their_allowance() {
    let often = Limits {
        forgetting: Duration::from_millis(20),
        ..limits()
    };
    let site = site(limited(60, 1), often);
    assert_eq!(site.visitor("192.0.2.1").status, 503);
    assert_eq!(site.visitor("192.0.2.1").status, 429);
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    let refused = site.visitor("192.0.2.1").status;
    // Unless this machine took so long that the allowance was back.
    assert!(refused == 429 || started.elapsed() > Duration::from_millis(500));
    std::thread::sleep(Duration::from_millis(1_100));
    assert_eq!(site.visitor("192.0.2.1").status, 503);
}

#[test]
fn a_visitor_has_at_most_so_many_connections() {
    let two = Limits {
        visitor_connections: 2,
        ..limits()
    };
    let site = site(direct(rules()), two);
    let mut open: Vec<Connection> = (0..2).map(|_| site.asking("/")).collect();
    for connection in &mut open {
        assert_eq!(connection.answer().unwrap().status, 503);
    }
    let mut third = Connection::open(site.address).unwrap();
    // It may be closed before this is sent.
    let _ = third.send("GET / HTTP/1.1\r\nHost: a\r\n\r\n");
    assert!(third.answer().is_err());
    assert_eq!(open.len(), 2);
    drop(open.pop());
    let started = Instant::now();
    let again = || {
        let mut connection = Connection::open(site.address).unwrap();
        let _ = connection.send("GET / HTTP/1.1\r\nHost: a\r\n\r\n");
        connection.answer().is_ok_and(|reply| reply.status == 503)
    };
    while !again() {
        assert!(started.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A connection on which the visitor at `address`, through a proxy on this machine, asked for `path`.
fn asking(site: &Running, address: &str, path: &str) -> Connection {
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send(&format!(
            "GET {path} HTTP/1.1\r\nHost: a\r\nX-Forwarded-For: {address}\r\n\r\n"
        ))
        .unwrap();
    connection
}

/// Long enough for a request that does not wait to reach the site.
const SHORT: Duration = Duration::from_millis(300);

#[test]
fn one_visitor_cannot_have_every_answer_prepared_for_them() {
    let gate = Gate::default();
    let few = Limits {
        visitor_answers: 2,
        ..limits()
    };
    let answers = FakeAnswers::default()
        .with("/", Answer::NoTheme { item: None })
        .waiting("/slow", &gate);
    let site = Running::within(few, answers);
    let ask = |address| asking(&site, address, "/slow");
    let mut first = [ask("192.0.2.1"), ask("192.0.2.1"), ask("192.0.2.1")];
    gate.reached(2);
    std::thread::sleep(SHORT);
    assert_eq!(site.asked(), 2);
    // Someone else is answered, with a share of their own.
    assert_eq!(site.visitor("192.0.2.2").status, 503);
    let mut second = ask("192.0.2.2");
    gate.reached(3);
    gate.open();
    for connection in first.iter_mut().chain([&mut second]) {
        assert_eq!(connection.answer().unwrap().status, 503);
    }
    assert_eq!(site.asked(), 5);
}

#[test]
fn answers_wait_when_a_visitor_has_not_read_the_ones_before() {
    let few = Limits {
        visitor_unfinished: 2,
        ..limits()
    };
    let answers = FakeAnswers::default()
        .with("/", Answer::NoTheme { item: None })
        .with_file("/large", &vec![7; 16 * 1024 * 1024], MediaType::UNKNOWN);
    let site = Running::within(few, answers);
    let mut unread = [
        asking(&site, "192.0.2.1", "/large"),
        asking(&site, "192.0.2.1", "/large"),
    ];
    let heads = unread
        .each_mut()
        .map(|connection| connection.head().unwrap());
    let mut waiting = asking(&site, "192.0.2.1", "/");
    std::thread::sleep(SHORT);
    assert_eq!(site.asked(), 2);
    assert_eq!(site.visitor("192.0.2.2").status, 503);
    // Once one was read, the next is answered.
    assert_eq!(unread[0].body(&heads[0]).unwrap().len(), 16 * 1024 * 1024);
    assert_eq!(waiting.answer().unwrap().status, 503);
    assert_eq!(site.asked(), 4);
}

#[test]
fn a_visitor_who_leaves_while_waiting_gives_their_place_back() {
    let gate = Gate::default();
    let one = Limits {
        visitor_answers: 1,
        visitor_unfinished: 1,
        ..limits()
    };
    let answers = FakeAnswers::default()
        .with("/", Answer::NoTheme { item: None })
        .waiting("/slow", &gate);
    let site = Running::within(one, answers);
    let mut slow = asking(&site, "192.0.2.1", "/slow");
    gate.reached(1);
    drop(asking(&site, "192.0.2.1", "/slow"));
    gate.open();
    assert_eq!(slow.answer().unwrap().status, 503);
    for _ in 0..3 {
        assert_eq!(site.visitor("192.0.2.1").status, 503);
    }
}
