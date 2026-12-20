//! What the operator is told about a certificate: in the log, in metrics, and as events for the
//! command that serves. Nothing here is generic, so that each message exists once.

use domain::certificate::{CertificateFacts, CertificateState};
use jiff::{SignedDuration, Timestamp};

use super::CertificateError;
use crate::telemetry::Metrics;
use crate::telemetry::catalogue::{CERTIFICATE_IN_USE, CERTIFICATE_REMAINING};

/// How long until someone looks again.
const LOOK: SignedDuration = SignedDuration::from_secs(30);

/// How long until a reminder is repeated.
const DAY: SignedDuration = SignedDuration::from_hours(24);

/// What one step did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The certificate in use.
    pub in_use: Option<CertificateFacts>,
    /// What happened.
    pub happened: Vec<Event>,
    /// When to do the next step.
    pub next: Timestamp,
}

/// Something that the operator should know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// This certificate is in use from now on.
    InUse(CertificateFacts),
    /// The files hold no certificate that can be used. The one in use stays.
    FilesRefused(CertificateError),
    /// No certificate was obtained. The one in use stays.
    NotObtained {
        /// Why.
        reason: String,
        /// When the next attempt is.
        next: Timestamp,
    },
    /// The certificate in use could not be stored, so another is asked for after the next start.
    NotStored {
        /// Why.
        reason: String,
    },
    /// The certificate should have been renewed. Told once a day.
    NotRenewed {
        /// When it ends.
        ends: Timestamp,
        /// Whether it ends within 7 days, or has ended.
        last_days: bool,
    },
}

impl Event {
    /// Writes it to the log.
    fn log(&self) {
        match self {
            Self::InUse(facts) => tracing::info!(
                names = facts.names().join(","),
                issuer = facts.issuer(),
                ends = %facts.not_after(),
                "a certificate is in use"
            ),
            Self::FilesRefused(error) => tracing::warn!(
                reason = error.kind(),
                error = %error,
                "the certificate's files cannot be used"
            ),
            Self::NotObtained { reason, next } => tracing::warn!(
                error = reason,
                next = %next,
                "no certificate was obtained"
            ),
            Self::NotStored { reason } => {
                tracing::error!(error = reason, "the certificate could not be stored");
            }
            Self::NotRenewed {
                ends,
                last_days: false,
            } => tracing::warn!(ends = %ends, "the certificate was not renewed"),
            Self::NotRenewed { ends, .. } => {
                tracing::error!(ends = %ends, "the certificate was not renewed and ends soon");
            }
        }
    }
}

/// The certificate in use, and what was last said about it.
#[derive(Debug, Default)]
pub(super) struct Told {
    in_use: Option<CertificateFacts>,
    reminded: Option<(Timestamp, bool)>,
}

impl Told {
    /// The certificate in use.
    pub(super) const fn in_use(&self) -> Option<&CertificateFacts> {
        self.in_use.as_ref()
    }

    /// Whether the certificate in use is valid at `now`.
    pub(super) fn is_valid(&self, now: Timestamp) -> bool {
        self.in_use
            .as_ref()
            .is_some_and(|facts| facts.state(now) != CertificateState::Ended)
    }

    /// The certificate with `facts` is in use from now on.
    pub(super) fn put_in_use(&mut self, facts: CertificateFacts, metrics: &impl Metrics) -> Event {
        if let Some(before) = self.in_use.replace(facts.clone()) {
            metrics.set_certificate(&CERTIFICATE_IN_USE, 0.0, &before);
        }
        self.reminded = None;
        Event::InUse(facts)
    }

    /// Ends a step in which `happened` all this: adds the day's reminder, and records it all.
    pub(super) fn step(
        &mut self,
        mut happened: Vec<Event>,
        now: Timestamp,
        metrics: &impl Metrics,
    ) -> Step {
        happened.extend(self.remind(now));
        happened.iter().for_each(Event::log);
        if let Some(facts) = &self.in_use {
            let remaining = facts.not_after().duration_since(now).as_secs_f64();
            metrics.set(&CERTIFICATE_REMAINING, remaining, &[]);
            metrics.set_certificate(&CERTIFICATE_IN_USE, 1.0, facts);
        }
        Step {
            in_use: self.in_use.clone(),
            happened,
            next: later(now, LOOK),
        }
    }

    /// The reminder that is due at `now`.
    fn remind(&mut self, now: Timestamp) -> Option<Event> {
        let facts = self.in_use.as_ref()?;
        let last_days = match facts.state(now) {
            CertificateState::NotYet | CertificateState::Current => return None,
            CertificateState::Due => false,
            CertificateState::LastDays | CertificateState::Ended => true,
        };
        let told = self
            .reminded
            .is_some_and(|(at, said)| said == last_days && now < later(at, DAY));
        (!told).then(|| {
            self.reminded = Some((now, last_days));
            Event::NotRenewed {
                ends: facts.not_after(),
                last_days,
            }
        })
    }
}

/// `time`, later by `by`.
pub(super) fn later(time: Timestamp, by: SignedDuration) -> Timestamp {
    time.checked_add(by).unwrap_or(Timestamp::MAX)
}
