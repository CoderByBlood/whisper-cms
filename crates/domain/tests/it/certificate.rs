//! Contract tests of certificates and of how often an authority is asked
//! (specs/019-ingress-controller data-model.md, research R19 and R20).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;

use domain::certificate::{
    Attempts, CertificateFacts, CertificatePair, CertificateState, Due, Kept, KeptError, MAX_CHAIN,
    MAX_KEY,
};
use domain::configuration::InvalidValue;
use domain::secrets::SecretValue;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;

const DAY: i64 = 24 * 60 * 60;

fn second(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn secret(text: &str) -> SecretValue {
    SecretValue::new(text.as_bytes().to_vec()).unwrap()
}

/// A certificate valid from the 0th to the `days`th day.
fn lasting(days: i64) -> CertificateFacts {
    let names = vec!["example.com".to_owned()];
    CertificateFacts::new(names, "Test".to_owned(), second(0), second(days * DAY)).unwrap()
}

#[test]
fn a_certificate_is_renewed_from_a_third_of_its_lifetime_before_its_end() {
    let facts = lasting(90);
    assert_eq!(facts.renew_from(), second(60 * DAY));
    for (at, state) in [
        (-1, CertificateState::NotYet),
        (0, CertificateState::Current),
        (60 * DAY - 1, CertificateState::Current),
        (60 * DAY, CertificateState::Due),
        (83 * DAY - 1, CertificateState::Due),
        (83 * DAY, CertificateState::LastDays),
        (90 * DAY - 1, CertificateState::LastDays),
        (90 * DAY, CertificateState::Ended),
    ] {
        assert_eq!(facts.state(second(at)), state, "{at}");
    }
    // One that lasts less than a week is not in its last days from the start.
    let short = lasting(6);
    assert_eq!(short.state(second(3 * DAY)), CertificateState::Current);
    assert_eq!(short.state(second(4 * DAY)), CertificateState::LastDays);
    assert_eq!(
        (facts.names(), facts.issuer()),
        (&["example.com".to_owned()][..], "Test")
    );
    assert_eq!(
        (facts.not_before(), facts.not_after()),
        (second(0), second(90 * DAY))
    );
}

#[test]
fn a_certificate_and_its_key_have_a_largest_size() {
    assert_eq!((MAX_CHAIN, MAX_KEY), (49_152, 8_192));
}

#[test]
fn a_certificate_ends_after_it_begins() {
    let refused = CertificateFacts::new(vec![], String::new(), second(5), second(5));
    assert!(matches!(refused, Err(InvalidValue::Malformed { .. })));
}

#[test]
fn a_pair_hides_its_key_and_is_of_a_usual_size() {
    let pair = CertificatePair::new("CHAIN".to_owned(), secret("KEY-TEXT")).unwrap();
    assert_eq!(
        (pair.chain(), pair.key().expose()),
        ("CHAIN", &b"KEY-TEXT"[..])
    );
    assert!(!format!("{pair:?}").contains("KEY-TEXT"));
    let other = |chain: &str, key| CertificatePair::new(chain.to_owned(), secret(key)).unwrap();
    assert!(pair.is(&other("CHAIN", "KEY-TEXT")));
    assert!(!pair.is(&other("CHAIN", "other")));
    assert!(!pair.is(&other("other", "KEY-TEXT")));

    let sized = |chain: usize, key: usize| {
        CertificatePair::new("c".repeat(chain), secret(&"k".repeat(key))).is_ok()
    };
    assert!(sized(MAX_CHAIN, MAX_KEY));
    assert!(!sized(MAX_CHAIN + 1, 1));
    assert!(!sized(1, MAX_KEY + 1));
    assert!(!sized(0, 1));
}

#[test]
fn an_authority_is_asked_when_a_certificate_is_needed() {
    let none = Attempts::default();
    let facts = lasting(90);
    assert_eq!(none.due(None, None, second(5)), Due::Now);
    let due = |advised, at| none.due(Some(&facts), advised, second(at));
    assert_eq!(due(None, 0), Due::At(second(60 * DAY)));
    assert_eq!(due(None, 60 * DAY), Due::Now);
    assert_eq!(due(Some(second(DAY)), 0), Due::At(second(DAY)));
    assert_eq!(due(Some(second(DAY)), DAY), Due::Now);
    // Advice never makes it later.
    assert_eq!(due(Some(second(80 * DAY)), 60 * DAY), Due::Now);

    let failed = none.failed(second(100), false, None);
    assert_eq!(failed.due(None, None, second(159)), Due::At(second(160)));
    assert_eq!(failed.due(None, None, second(160)), Due::Now);
}

/// The minutes waited after each of five failures in a row.
fn waits(has_certificate: bool) -> Vec<i64> {
    (0..5)
        .scan((Attempts::default(), second(0)), |(attempts, now), _| {
            *attempts = attempts.failed(*now, has_certificate, None);
            let wait = attempts.not_before().duration_since(*now);
            *now = attempts.not_before();
            Some(wait.as_mins())
        })
        .collect()
}

#[test]
fn each_failure_is_followed_by_a_longer_wait() {
    assert_eq!(Attempts::default().failures(), 0);
    assert_eq!(waits(true), [1, 10, 100, 1440, 1440]);
    assert_eq!(waits(false), [1, 10, 60, 60, 60]);
    let told = Attempts::default().failed(second(0), true, Some(second(5 * DAY)));
    assert_eq!((told.not_before(), told.failures()), (second(5 * DAY), 1));
    let earlier = Attempts::default().failed(second(0), true, Some(second(1)));
    assert_eq!(earlier.not_before(), second(60));
    let last = Attempts::default().failed(Timestamp::MAX, true, None);
    assert_eq!(last.not_before(), Timestamp::MAX);
}

proptest! {
    /// However often the server looks, and wherever it is started again, it asks at the same
    /// moments, and never sooner than the waits allow.
    #[test]
    fn looking_more_often_or_starting_again_never_asks_sooner(
        mut looks in prop::collection::vec(0..(3 * DAY), 1..200),
        has_certificate in any::<bool>(),
    ) {
        looks.sort_unstable();
        let facts = has_certificate.then(|| lasting(1));
        let begin = DAY;
        let mut attempts = Attempts::default();
        let mut asked: Vec<i64> = Vec::new();
        for look in looks {
            let now = second(begin + look);
            // Each look reads what the one before has stored, as a new start does.
            let mut kept = Kept::new("https://a.test/", vec!["a.test".to_owned()]);
            kept.attempts = attempts;
            let read = Kept::parse(&kept.to_secret().unwrap()).unwrap().attempts;
            prop_assert_eq!(read, attempts);
            if read.due(facts.as_ref(), None, now) == Due::Now {
                asked.push(look);
                attempts = read.failed(now, has_certificate, None);
            }
        }
        for (count, pair) in asked.windows(2).enumerate() {
            let waited = SignedDuration::from_secs(pair[1] - pair[0]).as_mins();
            let least = match (count, has_certificate) {
                (0, _) => 1,
                (1, _) => 10,
                (2, true) => 100,
                (_, false) => 60,
                (_, true) => 1440,
            };
            prop_assert!(waited >= least, "{asked:?}");
        }
    }
}

/// Something kept, with every part.
fn kept() -> Kept {
    let names = vec!["example.com".to_owned(), "www.example.com".to_owned()];
    Kept {
        account: Some(Arc::new(secret("{\"account\": 1}"))),
        pair: CertificatePair::new("CHAIN\n".to_owned(), secret("KEY\n")).ok(),
        attempts: Attempts::default().failed(Timestamp::from_nanosecond(5).unwrap(), true, None),
        ..Kept::new("https://acme.example/dir", names)
    }
}

/// What can be compared of `kept`.
fn shown(
    kept: &Kept,
) -> (
    String,
    Vec<String>,
    Option<Vec<u8>>,
    Option<String>,
    Attempts,
) {
    (
        kept.authority.clone(),
        kept.names.clone(),
        kept.account
            .as_ref()
            .map(|account| account.expose().to_vec()),
        kept.pair.as_ref().map(|pair| {
            format!(
                "{}{}",
                pair.chain(),
                String::from_utf8_lossy(pair.key().expose())
            )
        }),
        kept.attempts,
    )
}

#[test]
fn what_is_kept_is_read_back() {
    let whole = kept();
    let read = Kept::parse(&whole.to_secret().unwrap()).unwrap();
    assert_eq!(shown(&read), shown(&whole));
    let empty = Kept::new("https://acme.example/dir", vec!["a.test".to_owned()]);
    let read = Kept::parse(&empty.to_secret().unwrap()).unwrap();
    assert_eq!(shown(&read), shown(&empty));
    assert!(!format!("{whole:?}").contains("KEY"));

    // The largest pair fits into a secret.
    let mut largest = kept();
    largest.pair = CertificatePair::new("c".repeat(MAX_CHAIN), secret(&"k".repeat(MAX_KEY))).ok();
    assert!(largest.to_secret().is_ok());
}

#[test]
fn what_cannot_be_read_is_refused() {
    let whole = String::from_utf8(kept().to_secret().unwrap().expose().to_vec()).unwrap();
    let parsed = |text: &str| Kept::parse(&secret(text)).map(drop);
    assert_eq!(parsed(&whole), Ok(()));
    assert_eq!(
        parsed(&whole.replace("format 1", "format 2")),
        Err(KeptError::Newer)
    );
    let binary = SecretValue::new(vec![0xff]).unwrap();
    assert!(matches!(Kept::parse(&binary), Err(KeptError::Damaged)));
    for damaged in [
        "x".to_owned(),
        "something\nelse".to_owned(),
        "format 1\n".to_owned(),
        whole.replace("names ", "named "),
        whole.replace("failures 1", "failures many"),
        whole.replace("failures ", "failed "),
        whole.replace("not_before ", "not_before x"),
        whole.replace("not_before ", "before "),
        whole.replace("account ", "account !"),
        whole.replace("key ", "key !"),
        whole.replace("key ", "no_key "),
        // A chain without a key, a key without a chain, and an empty chain.
        whole.replace("\n\nCHAIN\n", "\n"),
        whole.replace("CHAIN\n", ""),
    ] {
        assert_eq!(parsed(&damaged), Err(KeptError::Damaged), "{damaged}");
    }
}

#[test]
fn what_is_kept_for_other_names_or_another_authority_is_not_used() {
    let names = kept().names;
    let same = kept().for_settings("https://acme.example/dir", names.clone());
    assert_eq!(shown(&same), shown(&kept()));
    let others = kept().for_settings("https://acme.example/dir", vec!["a.test".to_owned()]);
    assert!(others.account.is_some() && others.pair.is_none());
    assert_eq!(others.attempts, Attempts::default());
    let elsewhere = kept().for_settings("https://other.example/", names);
    assert!(elsewhere.account.is_none() && elsewhere.pair.is_none());
}
