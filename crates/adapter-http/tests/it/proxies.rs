//! Contract tests of whose request it is (specs/019-ingress-controller FR-013 and FR-015, User
//! Story 3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_http::{IngressRules, Limits};
use domain::ingress::{Network, RateLimit, TrustedProxies};
use testkit::fakes::{FakeAnswers, page};

use crate::support::{Running, limits, rules};

/// A server that admits one request of each visitor, and trusts `proxies`.
fn site(proxies: &[&str]) -> Running {
    within(limits(), proxies)
}

/// The same, within `limits`.
fn within(limits: Limits, proxies: &[&str]) -> Running {
    let networks = proxies.iter().map(|text| Network::parse(text).unwrap());
    let rules = IngressRules {
        trusted_proxies: TrustedProxies::new(networks.collect()).unwrap(),
        rate_limit: Some(RateLimit::new(1, Some(1)).unwrap()),
        ..rules()
    };
    Running::by(
        rules,
        limits,
        FakeAnswers::default().with("/", page("hello")),
    )
}

impl Running {
    /// Whether a request with `headers` is admitted.
    fn admits(&self, headers: &[&str]) -> bool {
        let status = self.ask("GET", "/", headers).status;
        assert!(matches!(status, 429 | 200), "{status}");
        status == 200
    }
}

#[test]
fn visitors_behind_a_trusted_proxy_are_told_apart() {
    let site = site(&["127.0.0.0/8"]);
    assert!(site.admits(&["X-Forwarded-For: 192.0.2.1"]));
    assert!(site.admits(&["X-Forwarded-For: 192.0.2.2"]));
    assert!(!site.admits(&["X-Forwarded-For: 192.0.2.1"]));
    // What the visitor made up themselves is left of what the proxy added.
    assert!(!site.admits(&["X-Forwarded-For: 203.0.113.1, 192.0.2.1"]));
    assert!(!site.admits(&["X-Forwarded-For: 203.0.113.1", "X-Forwarded-For: 192.0.2.1"]));
    // Through a second proxy on the same machine.
    assert!(!site.admits(&["X-Forwarded-For: 192.0.2.1, 127.0.0.1"]));
}

#[test]
fn nobody_else_can_speak_for_a_visitor() {
    let site = site(&["192.0.2.77"]);
    assert!(site.admits(&["X-Forwarded-For: 192.0.2.1"]));
    assert!(!site.admits(&["X-Forwarded-For: 192.0.2.2"]));
    assert!(!site.admits(&[]));
}

#[test]
fn a_visitor_whom_a_proxy_does_not_name_is_not_limited() {
    let site = site(&["127.0.0.0/8"]);
    for stated in [
        &[][..],
        &["X-Forwarded-For: unknown"],
        &["X-Forwarded-For:"],
        &["X-Forwarded-For: 192.0.2.1\u{e9}"],
        &["Forwarded: for=192.0.2.1"],
    ] {
        for _ in 0..3 {
            assert!(site.admits(stated), "{stated:?}");
        }
    }
}

#[test]
fn a_trusted_proxy_may_have_any_number_of_connections() {
    let one = Limits {
        visitor_connections: 1,
        ..limits()
    };
    let site = within(one, &["127.0.0.0/8"]);
    let mut open: Vec<_> = (0..5).map(|_| site.asking("/")).collect();
    for connection in &mut open {
        assert_eq!(connection.answer().unwrap().status, 200);
    }
}
