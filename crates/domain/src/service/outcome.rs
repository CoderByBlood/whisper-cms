//! What came of a call (contracts/services.md, *Failures*).

use std::fmt;

use serde_json::json;

use super::{ServiceAnswer, ServiceCall, ServiceHost};

/// Why a call that was taken has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallFailure {
    /// The name leads only to addresses that the grant does not permit.
    NotPermitted,
    /// The name leads nowhere.
    NotFound,
    /// The server's proxy is not reached, or refuses the call.
    NoProxy,
    /// Nobody answers at the addresses.
    NoConnection,
    /// The service cannot prove its name, or cannot encrypt.
    BadCertificate,
    /// The time was over.
    TimedOut {
        /// Whether something of the call may have reached the service.
        sent: bool,
    },
    /// The connection ended before the answer did.
    BrokenOff,
    /// The answer exceeds a limit.
    TooLarge,
    /// What came is no answer, or compressed.
    BadAnswer,
    /// The key is in the answer.
    GaveKey,
    /// The server does not have the key.
    NoKey,
    /// The service failed too often, and is left alone for a while.
    Paused,
}

impl CallFailure {
    /// Every failure there is.
    pub const ALL: [Self; 12] = [
        Self::NotPermitted,
        Self::NotFound,
        Self::NoProxy,
        Self::NoConnection,
        Self::BadCertificate,
        Self::TimedOut { sent: true },
        Self::BrokenOff,
        Self::TooLarge,
        Self::BadAnswer,
        Self::GaveKey,
        Self::NoKey,
        Self::Paused,
    ];

    /// The name that plugins get, which never changes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotPermitted => "not-permitted",
            Self::NotFound => "not-found",
            Self::NoProxy => "no-proxy",
            Self::NoConnection => "no-connection",
            Self::BadCertificate => "bad-certificate",
            Self::TimedOut { .. } => "timed-out",
            Self::BrokenOff => "broken-off",
            Self::TooLarge => "too-large",
            Self::BadAnswer => "bad-answer",
            Self::GaveKey => "gave-key",
            Self::NoKey => "no-key",
            Self::Paused => "paused",
        }
    }

    /// The failure named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }

    /// Whether it says something about the service, so that it counts towards a pause.
    #[must_use]
    pub const fn counts(self) -> bool {
        !matches!(self, Self::NoKey | Self::Paused)
    }

    /// Whether a call after it is tried again, if it `can_be_repeated` once the service has it.
    const fn repeats(self, can_be_repeated: bool) -> bool {
        match self {
            Self::NotFound | Self::NoProxy | Self::NoConnection | Self::BadCertificate => true,
            Self::TimedOut { sent } => !sent || can_be_repeated,
            Self::BrokenOff => can_be_repeated,
            Self::NotPermitted
            | Self::TooLarge
            | Self::BadAnswer
            | Self::GaveKey
            | Self::NoKey
            | Self::Paused => false,
        }
    }
}

impl fmt::Display for CallFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The statuses with which a service, or what is before it, says that it is not able to answer now.
const AGAIN: [u16; 3] = [502, 503, 504];

/// What came of a call, as its plugin is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    service: ServiceHost,
    note: String,
    result: Result<ServiceAnswer, CallFailure>,
}

impl Outcome {
    /// What came of `call`.
    #[must_use]
    pub fn of(call: &ServiceCall, result: Result<ServiceAnswer, CallFailure>) -> Self {
        Self {
            service: call.service().clone(),
            note: call.note().to_owned(),
            result,
        }
    }

    /// The service.
    #[must_use]
    pub const fn service(&self) -> &ServiceHost {
        &self.service
    }

    /// The answer, or why there is none.
    ///
    /// # Errors
    ///
    /// The [`CallFailure`].
    pub const fn result(&self) -> Result<&ServiceAnswer, CallFailure> {
        match &self.result {
            Ok(answer) => Ok(answer),
            Err(failure) => Err(*failure),
        }
    }

    /// The content of the answer; empty without one.
    #[must_use]
    pub fn content(&self) -> &[u8] {
        self.result().map_or(&[], ServiceAnswer::content)
    }

    /// The name in telemetry: `answered`, or that of the failure.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match &self.result {
            Ok(_) => "answered",
            Err(failure) => failure.as_str(),
        }
    }

    /// Whether it counts as a failure of the service: no answer, or a status of 500 or above.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.result().map_or(true, |answer| answer.status() >= 500)
    }

    /// Whether `call`, of which it is, may be tried again: it did not reach the service, or it can be
    /// repeated and got no answer or one that says to come back.
    #[must_use]
    pub fn repeats(&self, call: &ServiceCall) -> bool {
        let often = call.can_be_repeated();
        match self.result() {
            Ok(answer) => often && AGAIN.contains(&answer.status()),
            Err(failure) => failure.repeats(often),
        }
    }

    /// It as canonical JSON, with the number of bytes of the content instead of the content.
    ///
    /// ```
    /// use domain::service::{CallFailure, Outcome, ServiceCall};
    ///
    /// let head = br#"{"service":"api.mail.example","method":"GET","path":"/","note":"17"}"#;
    /// let call = ServiceCall::parse(head, Vec::new())?;
    /// assert_eq!(
    ///     Outcome::of(&call, Err(CallFailure::NotFound)).to_json(),
    ///     r#"{"failure":"not-found","note":"17","service":"api.mail.example"}"#
    /// );
    /// # Ok::<(), domain::service::CallRefusal>(())
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let (service, note) = (self.service.as_str(), &self.note);
        match self.result() {
            Ok(answer) => json!({
                "content": answer.content().len(),
                "headers": answer.headers(),
                "note": note,
                "service": service,
                "status": answer.status(),
            }),
            Err(failure) => json!({
                "failure": failure.as_str(),
                "note": note,
                "service": service,
            }),
        }
        .to_string()
    }
}
