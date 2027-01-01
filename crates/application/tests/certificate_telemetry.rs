//! What keeping a certificate records, in a test binary of its own for the reason that
//! `repository_telemetry.rs` gives (specs/019-ingress-controller FR-037, FR-038, research R22).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use application::certificates::{AuthorityError, KeepAutomatic, KeepOwn, Places};
use domain::certificate::CertificatePair;
use domain::configuration::{BaseAddress, EnvironmentName};
use domain::serving_way::SiteHosts;
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{
    FakeCertificateAuthority, FakeCertificateFiles, FakeCertificateUse, FakeKeySource,
    FakeSecretsStore, Recorded, fake_pair,
};
use testkit::telemetry::{Captured, capture};
use tracing::Level;

fn day(days: i64) -> Timestamp {
    Timestamp::UNIX_EPOCH + SignedDuration::from_hours(days * 24)
}

fn pair(from: i64, to: i64, key: &str) -> CertificatePair {
    fake_pair(&["a.test"], (day(from), day(to)), "Fake", key).unwrap()
}

fn hosts() -> SiteHosts {
    SiteHosts::new(&BaseAddress::parse("https://a.test/").unwrap(), Vec::new())
}

/// The values of the metric `name`.
fn values<'a>(captured: &'a Captured, name: &str) -> Vec<&'a Recorded> {
    let metrics = captured.metrics.iter();
    metrics.filter(|recorded| recorded.name == name).collect()
}

/// The events at `info` and above, in order.
fn said(captured: &Captured) -> Vec<(Level, &str)> {
    let events = captured.events.iter();
    events
        .filter(|event| event.level <= Level::INFO)
        .filter(|event| event.target.contains("certificates"))
        .map(|event| (event.level, event.message.as_str()))
        .collect()
}

#[test]
fn ones_own_certificate_is_described_and_its_end_foretold() {
    let first = pair(0, 90, "SECRET one");
    let files = FakeCertificateFiles::new(&first);
    let shown = FakeCertificateUse::default();
    let ((), captured) = capture(|metrics| {
        let paths = (PathBuf::from("chain.pem"), PathBuf::from("key.pem"));
        let mut keep = KeepOwn::new((&files, &shown, metrics), paths, hosts());
        keep.step(day(1));
        keep.step(day(60));
        keep.step(day(84));
        files.replace(&pair(84, 174, "SECRET two"));
        keep.step(day(85));
    });
    assert_eq!(
        said(&captured),
        [
            (Level::INFO, "a certificate is in use"),
            (Level::WARN, "the certificate was not renewed"),
            (
                Level::ERROR,
                "the certificate was not renewed and ends soon"
            ),
            (Level::INFO, "a certificate is in use"),
        ]
    );
    let remaining: Vec<f64> = values(&captured, "whisper.certificate.remaining")
        .iter()
        .map(|recorded| recorded.value / 86_400.0)
        .collect();
    assert!(
        remaining
            .iter()
            .zip([89.0, 30.0, 6.0, 89.0])
            .all(|(found, expected)| (found - expected).abs() < 0.01),
        "{remaining:?}"
    );
    let in_use = values(&captured, "whisper.certificate.in_use");
    let ends = |recorded: &Recorded| recorded.certificate.as_ref().unwrap().not_after();
    // The one that was replaced is no longer in use.
    assert!(
        in_use
            .iter()
            .any(|recorded| recorded.value < 0.5 && ends(recorded) == day(90))
    );
    assert!(in_use.last().is_some_and(|recorded| recorded.value > 0.5));
    assert!(!format!("{captured:?}").contains("SECRET"));
}

/// What is said when the first start of a server makes the key.
const MADE: &str = "made the protection key; nothing opens this site's secrets without it, so back it up, apart \
                    from the secrets";

/// A certificate that could not be stored, and an authority that does not say when to renew.
#[test]
fn what_went_wrong_beside_a_certificate_is_told() {
    let authority = FakeCertificateAuthority::default();
    let shown = FakeCertificateUse::default();
    let store = Arc::new(FakeSecretsStore::default());
    let ((), captured) = capture(|metrics| {
        let places = Places {
            store: Arc::clone(&store),
            keys: Arc::new(FakeKeySource::making()),
            environment: EnvironmentName::new("production").unwrap(),
            shown: &shown,
        };
        let named = (&authority, "https://acme.example/dir");
        let mut keep = KeepAutomatic::open(named, places, metrics, hosts(), false).unwrap();
        let clock = || day(0);
        keep.step(&clock);
        store.fail_writes_after(2);
        keep.step(&clock);
        authority.fail(AuthorityError::TimedOut);
        keep.step(&clock);
    });
    assert_eq!(
        said(&captured),
        [
            (Level::WARN, MADE),
            (Level::INFO, "a certificate is in use"),
            (Level::ERROR, "the certificate could not be stored"),
            (Level::INFO, "the certificate authority gave no advice"),
        ]
    );
}

#[test]
fn attempts_are_counted_and_traced_with_their_outcome() {
    let authority = FakeCertificateAuthority::default();
    let shown = FakeCertificateUse::default();
    let now = Cell::new(day(0));
    let ((), captured) = capture(|metrics| {
        let places = Places {
            store: Arc::new(FakeSecretsStore::default()),
            keys: Arc::new(FakeKeySource::making()),
            environment: EnvironmentName::new("production").unwrap(),
            shown: &shown,
        };
        let named = (&authority, "https://acme.example/dir");
        let mut keep = KeepAutomatic::open(named, places, metrics, hosts(), false).unwrap();
        let clock = || now.get();
        keep.step(&clock);
        authority.fail(AuthorityError::TimedOut);
        let step = keep.step(&clock);
        now.set(step.next + SignedDuration::from_hours(2));
        authority.at(now.get());
        keep.step(&clock);
    });
    let attempts: Vec<_> = values(&captured, "whisper.certificate.attempts")
        .iter()
        .map(|recorded| recorded.labels.clone())
        .collect();
    assert_eq!(
        attempts,
        [[("outcome", "timed_out")], [("outcome", "success")]]
    );
    let spans: Vec<&str> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.certificate.attempt")
        .map(|span| span.fields["outcome"].as_str())
        .collect();
    assert_eq!(spans, ["timed_out", "success"]);
    assert_eq!(
        said(&captured),
        [
            (Level::WARN, MADE),
            (Level::WARN, "no certificate was obtained"),
            (Level::INFO, "a certificate is in use"),
        ]
    );
    let everything = format!("{captured:?}");
    assert!(!everything.contains("account 1"), "{everything}");
}
