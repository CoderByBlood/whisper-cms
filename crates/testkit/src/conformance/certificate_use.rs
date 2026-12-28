//! The conformance suite of the `CertificateUse` port.

use application::certificates::{CertificateError, CertificateUse};
use domain::certificate::CertificatePair;
use domain::serving_way::SiteHosts;
use jiff::Timestamp;

use super::verdict;

/// What the suite needs, made so that the implementation can read it.
#[derive(Debug)]
pub struct Samples<'a> {
    /// A certificate for every one of `hosts`, valid at `now`.
    pub good: &'a CertificatePair,
    /// One with the key of another.
    pub mismatched: &'a CertificatePair,
    /// One that is no certificate.
    pub unreadable: &'a CertificatePair,
    /// The hosts of `good`.
    pub hosts: &'a SiteHosts,
    /// Hosts that `good` is not for.
    pub others: &'a SiteHosts,
    /// When `good` is valid.
    pub now: Timestamp,
}

/// Checks that `shown` tells each reason against a certificate, the first that holds, and that nothing is
/// put in use that cannot be, and which host the one in use lacks. Nothing may be in use before.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(shown: &impl CertificateUse, samples: &Samples<'_>) -> Result<(), String> {
    let Samples {
        good,
        mismatched,
        unreadable,
        hosts,
        others,
        now,
    } = *samples;
    let facts = shown.check(good, hosts, now);
    let covers = facts.is_ok();
    let (begin, end) = facts.map_or((now, now), |f| (f.not_before(), f.not_after()));
    let before = begin.checked_sub(std::time::Duration::from_secs(1));
    let none = shown.lacks(hosts);
    let early = before.map(|before| shown.check(good, hosts, before));
    verdict(
        "CertificateUse",
        [
            (covers, "a certificate that fits must be accepted"),
            (
                matches!(
                    shown.check(unreadable, others, end),
                    Err(CertificateError::Unreadable { .. })
                ),
                "one that cannot be read must be Unreadable, whatever else is wrong",
            ),
            (
                matches!(
                    shown.check(mismatched, others, end),
                    Err(CertificateError::KeyDoesNotFit)
                ),
                "another key must be KeyDoesNotFit, before hosts and time",
            ),
            (
                matches!(
                    shown.check(good, others, end),
                    Err(CertificateError::NotCovered { .. })
                ),
                "a host without a certificate must be NotCovered, before time",
            ),
            (
                matches!(early, Ok(Err(CertificateError::NotYetValid { from, .. })) if from == begin),
                "before it begins it must be NotYetValid",
            ),
            (
                matches!(shown.check(good, hosts, end), Err(CertificateError::Ended { at, .. }) if at == end),
                "at its end it must be Ended",
            ),
            (
                shown.put_in_use(good).is_ok(),
                "a certificate that fits must be put in use",
            ),
            (
                matches!(
                    shown.put_in_use(mismatched),
                    Err(CertificateError::KeyDoesNotFit)
                ) && matches!(
                    shown.put_in_use(unreadable),
                    Err(CertificateError::Unreadable { .. })
                ),
                "one that cannot be used must not be put in use",
            ),
            (
                none.as_deref() == hosts.names().next(),
                "while none is in use, the first host must lack one",
            ),
            (
                shown.lacks(hosts).is_none(),
                "the hosts of the one in use must lack nothing",
            ),
            (
                shown.lacks(others).as_deref() == others.names().next(),
                "a host that the one in use is not for must be named",
            ),
        ],
    )
}
