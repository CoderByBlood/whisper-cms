//! Contract tests of checking certificates and putting them in use (specs/019-ingress-controller
//! FR-031, FR-032, research R17).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_http::ServingCertificates;
use application::certificates::{CertificateError, CertificateUse, Proof};
use domain::certificate::CertificatePair;
use domain::configuration::BaseAddress;
use domain::secrets::SecretValue;
use domain::serving_way::{HostName, SiteHosts};
use jiff::Timestamp;
use testkit::certificates::{ISSUER, KeyKind, TestAuthority};
use testkit::conformance::certificate_use::{Samples, check};
use testkit::fakes::FakeAnswers;

use crate::support::{Encrypted, HOST};

fn time(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// The hosts of a site at `base` with `additional` ones.
fn hosts(base: &str, additional: &[&str]) -> SiteHosts {
    SiteHosts::new(
        &BaseAddress::parse(base).unwrap(),
        additional
            .iter()
            .map(|host| HostName::parse(host).unwrap())
            .collect(),
    )
}

fn pair(chain: &str, key: &[u8]) -> CertificatePair {
    CertificatePair::new(chain.to_owned(), SecretValue::new(key.to_vec()).unwrap()).unwrap()
}

#[test]
fn certificates_in_use_conform_to_the_port() {
    let authority = TestAuthority::new().unwrap();
    let (begin, end) = (time("2026-01-01T00:00:00Z"), time("2026-04-01T00:00:00Z"));
    for kind in [KeyKind::Ecdsa, KeyKind::Rsa] {
        let made = || {
            authority
                .certificate(&["example.com"], (begin, end), kind)
                .unwrap()
        };
        let good = made();
        let samples = Samples {
            good: &good,
            mismatched: &pair(good.chain(), made().key().expose()),
            unreadable: &pair("no certificate", good.key().expose()),
            hosts: &hosts("https://example.com/", &[]),
            others: &hosts("https://example.org/", &[]),
            now: time("2026-02-01T00:00:00Z"),
        };
        assert_eq!(check(&ServingCertificates::default(), &samples), Ok(()));
    }
}

#[test]
fn a_certificate_tells_its_names_issuer_and_lifetime() {
    let authority = TestAuthority::new().unwrap();
    let (begin, end) = (time("2026-01-01T00:00:00Z"), time("2026-04-01T00:00:00Z"));
    let names = ["example.com", "*.example.com", "192.0.2.1", "2001:db8::1"];
    // What is no host is not told.
    let all = [&names[..], &["me@example.com"]].concat();
    let pair = authority
        .certificate(&all, (begin, end), KeyKind::Ecdsa)
        .unwrap();
    let covered = hosts("https://example.com/", &["www.example.com"]);
    let shown = ServingCertificates::default();
    let facts = shown.check(&pair, &covered, begin).unwrap();
    assert_eq!(facts.names(), names);
    assert!(facts.issuer().contains(ISSUER), "{}", facts.issuer());
    assert_eq!((facts.not_before(), facts.not_after()), (begin, end));
    for address in ["https://192.0.2.1/", "https://[2001:db8::1]/"] {
        assert!(shown.check(&pair, &hosts(address, &[]), begin).is_ok());
    }
}

#[test]
fn the_first_host_without_a_certificate_is_named() {
    let authority = TestAuthority::new().unwrap();
    let shown = ServingCertificates::default();
    for (names, missing) in [
        (&["example.com"][..], "www.example.com"),
        (&["*.example.com"], "example.com"),
        // A wildcard stands for one label only.
        (&["example.com", "*.com"], "www.example.com"),
    ] {
        let error = shown
            .check(
                &authority.valid(names).unwrap(),
                &hosts("https://example.com/", &["www.example.com"]),
                Timestamp::now(),
            )
            .unwrap_err();
        assert!(
            matches!(&error, CertificateError::NotCovered { host } if host == missing),
            "{error}"
        );
    }
}

/// A certificate in PEM whose content is `content`.
fn damaged(content: &str) -> String {
    format!("-----BEGIN CERTIFICATE-----\n{content}\n-----END CERTIFICATE-----\n")
}

#[test]
fn what_cannot_be_read_is_told_without_any_of_it() {
    let authority = TestAuthority::new().unwrap();
    let good = authority.valid(&[HOST]).unwrap();
    let key = good.key().expose();
    let chain = good.chain();
    let half = &chain[..chain.len() / 4];
    let unknown = "-----BEGIN PRIVATE KEY-----\nU0VDUkVU\n-----END PRIVATE KEY-----\n";
    let shown = ServingCertificates::default();
    for pair in [pair(half, key), pair(chain, unknown.as_bytes())] {
        let host = HOST.to_owned();
        assert!(shown.prove(Proof::Tls { host, pair }).is_err());
    }
    for (pair, reason) in [
        (pair("text", key), "there is no certificate in it"),
        (pair(half, key), "it is not written in PEM"),
        (
            pair(&damaged("U0VDUkVU"), key),
            "the first certificate is damaged",
        ),
        (pair(chain, b"SECRET"), "its key is no private key in PEM"),
        (
            pair(chain, chain.as_bytes()),
            "its key is no private key in PEM",
        ),
        (
            pair(chain, unknown.as_bytes()),
            "its key is of a kind that is not known",
        ),
    ] {
        let hosts = hosts("https://example.com/", &[]);
        let checked = shown.check(&pair, &hosts, Timestamp::now()).unwrap_err();
        assert_eq!(
            checked,
            CertificateError::Unreadable {
                reason: reason.to_owned()
            }
        );
        let used = shown.put_in_use(&pair).unwrap_err();
        assert!(
            matches!(used, CertificateError::Unreadable { .. }),
            "{used}"
        );
        assert!(!format!("{checked} {used:?}").contains("SECRET"));
    }
    assert_eq!(
        format!("{shown:?}"),
        "ServingCertificates { in_use: false, .. }"
    );
}

#[test]
fn a_new_certificate_is_for_the_next_connection_and_an_open_one_goes_on() {
    let site = Encrypted::new(FakeAnswers::default());
    let shown = |connection: &testkit::http::Connection| {
        let session = connection.session().unwrap();
        session.peer_certificates().unwrap()[0].to_vec()
    };
    let mut open = site.connect(HOST).unwrap();
    let first = shown(&open);
    let request = "GET / HTTP/1.1\r\nHost: example.com\r\n\r\n";
    open.send(request).unwrap();
    assert_eq!(open.answer().unwrap().status, 404);
    // One that cannot be used changes nothing.
    let wrong = pair("text", b"key");
    assert!(site.certificates.put_in_use(&wrong).is_err());
    assert_eq!(shown(&site.connect(HOST).unwrap()), first);

    let next = site.authority.valid(&[HOST]).unwrap();
    site.certificates.put_in_use(&next).unwrap();
    let mut after = site.connect(HOST).unwrap();
    assert_ne!(shown(&after), first);
    for connection in [&mut open, &mut after] {
        connection.send(request).unwrap();
        assert_eq!(connection.answer().unwrap().status, 404);
    }
}
