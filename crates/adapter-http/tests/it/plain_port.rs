//! Contract tests of the plain port beside HTTPS (specs/019-ingress-controller contracts/http.md, The
//! plain port; FR-026, FR-034).

use std::net::SocketAddr;

use adapter_http::{IngressRules, Listening, Server, ServingCertificates};
use application::certificates::{CertificateUse, Proof};
use application::serving::Answer;
use domain::address::HEALTH_ADDRESS;
use domain::configuration::BaseAddress;
use domain::ingress::{RateLimit, TrustedProxies};
use domain::serving_way::SiteHosts;
use testkit::fakes::FakeAnswers;
use testkit::http::{Connection, Reply};

use crate::support::{ANY, Encrypted, limits, rules};

/// The answer of `address` to `text`, sent as it is.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn raw(address: SocketAddr, text: &str) -> Reply {
    let mut connection = Connection::open(address).unwrap();
    connection.send(text).unwrap();
    if text.starts_with("HEAD") {
        connection.head().unwrap()
    } else {
        connection.answer().unwrap()
    }
}

#[test]
fn everyone_is_sent_to_the_same_address_of_the_site() {
    let site = Encrypted::new(FakeAnswers::default().with("/", Answer::NoTheme { item: None }));
    for (target, host) in [
        ("/", "example.com"),
        ("/a/b?c=d&e", "example.com:80"),
        ("/a%20b", "www.example.com"),
        // Never to the host that was asked for.
        ("/", "evil.example"),
        ("//evil.example/a", "example.com"),
        (HEALTH_ADDRESS, "192.0.2.1"),
        ("/.well-known/acme-challenge/unknown", "example.com"),
        ("/.well-known/acme-challenge/", "example.com"),
    ] {
        for method in ["GET", "HEAD"] {
            let reply = raw(
                site.plain,
                &format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
            );
            assert_eq!(reply.status, 301, "{target}");
            let location = format!("https://example.com{target}");
            assert_eq!(reply.header("location"), Some(location.as_str()));
            assert_eq!(reply.header("strict-transport-security"), None);
        }
    }
    assert_eq!(raw(site.plain, "GET /a HTTP/1.0\r\n\r\n").status, 301);
    // The host in the address, which means the same as the header.
    let whole = "GET http://example.com/a?b HTTP/1.1\r\nHost: example.com\r\n\r\n";
    let reply = raw(site.plain, whole);
    assert_eq!(reply.header("location"), Some("https://example.com/a?b"));
    assert_eq!(site.site.asked(), 0);
}

#[test]
fn the_way_to_the_site_has_its_port() {
    let base = BaseAddress::parse("https://example.com:8443/blog/").unwrap();
    let rules = IngressRules {
        base_address: base,
        ..rules()
    };
    let site = Encrypted::by(rules, limits(), FakeAnswers::default());
    let reply = raw(
        site.plain,
        "GET /blog/a HTTP/1.1\r\nHost: example.com\r\n\r\n",
    );
    let location = reply.header("location");
    assert_eq!(location, Some("https://example.com:8443/blog/a"));
}

#[test]
fn requests_are_checked_before_they_are_sent_on() {
    let once = IngressRules {
        trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
        rate_limit: RateLimit::new(1, Some(8)).ok(),
        ..rules()
    };
    let site = Encrypted::by(once, limits(), FakeAnswers::default());
    let long = format!("/{}", "a".repeat(8_192));
    let asks = "Origin: https://a.example\r\nAccess-Control-Request-Method: GET\r\n";
    for (text, status) in [
        ("GET / HTTP/1.1\r\n\r\n".to_owned(), 400),
        ("GET / HTTP/1.1\r\nHost: a b\r\n\r\n".to_owned(), 400),
        (format!("GET {long} HTTP/1.1\r\nHost: a\r\n\r\n"), 414),
        (
            "GET / HTTP/1.1\r\nHost: a\r\nContent-Length: 2000000\r\n\r\n".to_owned(),
            413,
        ),
        ("POST / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(), 405),
        (format!("OPTIONS / HTTP/1.1\r\nHost: a\r\n{asks}\r\n"), 405),
        ("GET / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(), 301),
        ("GET / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(), 301),
        ("GET / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(), 429),
    ] {
        let reply = raw(site.plain, &text);
        assert_eq!(reply.status, status, "{text:.60}");
        assert_eq!(reply.header("strict-transport-security"), None);
        assert_eq!(reply.header("access-control-allow-origin"), None);
    }
}

#[test]
fn a_proof_is_shown_while_the_authority_waits_for_it() {
    let site = Encrypted::new(FakeAnswers::default());
    let ask = |token: &str| {
        raw(
            site.plain,
            &format!(
                "GET /.well-known/acme-challenge/{token} HTTP/1.1\r\nHost: example.com\r\n\r\n"
            ),
        )
    };
    let proof = |token: &str| Proof::Http {
        token: token.to_owned(),
        text: format!("{token}.thumbprint"),
    };
    site.certificates.prove(proof("first")).unwrap();
    let reply = ask("first");
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (200, "first.thumbprint")
    );
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    assert_eq!(ask("other").status, 301);
    site.certificates.prove(proof("second")).unwrap();
    assert_eq!((ask("first").status, ask("second").status), (301, 200));
    site.certificates.withdraw();
    assert_eq!(ask("second").status, 301);
    // Only there, and not on the encrypted port.
    site.certificates.prove(proof("third")).unwrap();
    let there = "GET /.well-known/acme-challenge/third HTTP/1.1\r\nHost: example.com\r\n\r\n";
    assert_eq!(site.raw(there).status, 404);
}

#[test]
fn both_ports_stop_together() {
    let site = Encrypted::new(FakeAnswers::default());
    let (address, plain) = (site.site.address, site.plain);
    site.site.stopper.stop();
    assert_eq!(site.site.stopped().closed, 0);
    for address in [address, plain] {
        assert!(Connection::open(address).is_err());
    }
}

#[test]
fn both_ports_are_listened_on_or_none() {
    let taken = std::net::TcpListener::bind(ANY).unwrap();
    let address = taken.local_addr().unwrap();
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let listening = |listen, http| Listening::Encrypted {
        listen,
        http,
        hosts: SiteHosts::new(&base, Vec::new()),
        certificates: ServingCertificates::default(),
    };
    let free = ANY.parse().unwrap();
    let error = Server::bind(listening(free, Some(address))).unwrap_err();
    assert_eq!(error.address, address);
    let error = Server::bind(listening(address, Some(free))).unwrap_err();
    assert_eq!(error.address, address);
    let alone = Server::bind(listening(free, None)).unwrap();
    assert_eq!(alone.plain_address(), None);
}
