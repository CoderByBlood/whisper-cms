//! Certificates: what one says, when it is renewed, and how often an authority may be asked
//! (specs/019-ingress-controller data-model.md, research R19 and R20). Time is always an argument.

use std::sync::Arc;

use base64ct::{Base64, Encoding};
use jiff::{SignedDuration, Timestamp};
use zeroize::Zeroizing;

use crate::configuration::InvalidValue;
use crate::secrets::SecretValue;

/// The most bytes of a certificate and those that lead to its authority.
pub const MAX_CHAIN: usize = 48 * 1024;

/// The most bytes of a certificate's key.
pub const MAX_KEY: usize = 8 * 1024;

/// How long before its end a certificate that was not renewed is an error.
const LAST_DAYS: SignedDuration = SignedDuration::from_hours(7 * 24);

/// A certificate with those that lead to its authority, and its key, in PEM.
///
/// Its `Debug` hides the key, and it cannot be cloned.
#[derive(Debug)]
pub struct CertificatePair {
    chain: String,
    key: SecretValue,
}

impl CertificatePair {
    /// Pairs `chain` and `key`, which are not compared here.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] without a chain, and [`InvalidValue::Malformed`] when either is larger
    /// than any that is in use.
    pub fn new(chain: String, key: SecretValue) -> Result<Self, InvalidValue> {
        if chain.is_empty() {
            Err(InvalidValue::Empty)
        } else if chain.len() > MAX_CHAIN || key.expose().len() > MAX_KEY {
            Err(InvalidValue::Malformed {
                reason: "must have at most 48 KiB of certificates and a key of at most 8 KiB",
            })
        } else {
            Ok(Self { chain, key })
        }
    }

    /// The certificate, followed by those that lead to its authority.
    #[must_use]
    pub fn chain(&self) -> &str {
        &self.chain
    }

    /// The key.
    #[must_use]
    pub const fn key(&self) -> &SecretValue {
        &self.key
    }

    /// Whether `other` holds the same text.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        self.chain == other.chain && self.key.expose() == other.key.expose()
    }
}

/// Where a certificate is in its lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateState {
    /// It is not valid yet.
    NotYet,
    /// It is valid, and need not be renewed.
    Current,
    /// It should have been renewed: a third of its lifetime or less is left.
    Due,
    /// It should have been renewed, and ends within 7 days.
    LastDays,
    /// It has run out.
    Ended,
}

/// What a certificate says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertificateFacts {
    names: Vec<String>,
    issuer: String,
    not_before: Timestamp,
    not_after: Timestamp,
}

impl CertificateFacts {
    /// A certificate for `names` by `issuer`, valid from `not_before` to `not_after`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] when it ends before it begins.
    pub fn new(
        names: Vec<String>,
        issuer: String,
        not_before: Timestamp,
        not_after: Timestamp,
    ) -> Result<Self, InvalidValue> {
        if not_before < not_after {
            Ok(Self {
                names,
                issuer,
                not_before,
                not_after,
            })
        } else {
            Err(InvalidValue::Malformed {
                reason: "must not end before it begins",
            })
        }
    }

    /// The names it is for, as it has them.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Who issued it, for people.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// When it begins to be valid.
    #[must_use]
    pub const fn not_before(&self) -> Timestamp {
        self.not_before
    }

    /// When it ends.
    #[must_use]
    pub const fn not_after(&self) -> Timestamp {
        self.not_after
    }

    /// When it has to be renewed: with a third of its lifetime left.
    #[must_use]
    pub fn renew_from(&self) -> Timestamp {
        let third = self.not_after.duration_since(self.not_before) / 3;
        earlier(self.not_after, third)
    }

    /// Where it is in its lifetime at `now`.
    #[must_use]
    pub fn state(&self, now: Timestamp) -> CertificateState {
        if now < self.not_before {
            CertificateState::NotYet
        } else if now >= self.not_after {
            CertificateState::Ended
        } else if now < self.renew_from() {
            CertificateState::Current
        } else if now < earlier(self.not_after, LAST_DAYS) {
            CertificateState::Due
        } else {
            CertificateState::LastDays
        }
    }
}

/// `time`, earlier by `by`.
fn earlier(time: Timestamp, by: SignedDuration) -> Timestamp {
    time.checked_sub(by).unwrap_or(Timestamp::MIN)
}

/// When something has to be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// At once.
    Now,
    /// Then, and not earlier.
    At(Timestamp),
}

/// How often an authority was asked in vain, and when it may be asked again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempts {
    failures: u32,
    not_before: Timestamp,
}

impl Default for Attempts {
    /// None yet.
    fn default() -> Self {
        Self {
            failures: 0,
            not_before: Timestamp::UNIX_EPOCH,
        }
    }
}

impl Attempts {
    /// The failures in a row.
    #[must_use]
    pub const fn failures(self) -> u32 {
        self.failures
    }

    /// When the authority may be asked again.
    #[must_use]
    pub const fn not_before(self) -> Timestamp {
        self.not_before
    }

    /// When to ask for a certificate, at `now`: at once without one; otherwise when a third of the
    /// lifetime of the one that `facts` tell of is left, or earlier when the authority `advised` it;
    /// and never before the wait after a failure is over.
    #[must_use]
    pub fn due(
        self,
        facts: Option<&CertificateFacts>,
        advised: Option<Timestamp>,
        now: Timestamp,
    ) -> Due {
        let wanted = facts.map_or(now, |facts| {
            let latest = facts.renew_from();
            advised.map_or(latest, |advised| advised.min(latest))
        });
        let at = wanted.max(self.not_before);
        if at <= now { Due::Now } else { Due::At(at) }
    }

    /// These and one more that failed at `now`. The next waits longer, up to an hour without a valid
    /// certificate in use and up to a day with one (`has_certificate`), and at least until the
    /// authority `told` to come back.
    ///
    /// ```
    /// use domain::certificate::Attempts;
    /// use jiff::{SignedDuration, Timestamp};
    ///
    /// let now = Timestamp::UNIX_EPOCH;
    /// let once = Attempts::default().failed(now, true, None);
    /// assert_eq!(once.not_before(), now + SignedDuration::from_mins(1));
    /// ```
    #[must_use]
    pub fn failed(self, now: Timestamp, has_certificate: bool, told: Option<Timestamp>) -> Self {
        let failures = self.failures.saturating_add(1);
        let minutes = match (failures, has_certificate) {
            (1, _) => 1,
            (2, _) => 10,
            (_, false) => 60,
            (3, true) => 100,
            (_, true) => 24 * 60,
        };
        let next = now
            .checked_add(SignedDuration::from_mins(minutes))
            .unwrap_or(Timestamp::MAX);
        Self {
            failures,
            not_before: told.map_or(next, |told| told.max(next)),
        }
    }
}

/// What a server keeps of the certificates it obtains by itself.
#[derive(Debug)]
pub struct Kept {
    /// The address of the authority.
    pub authority: String,
    /// The names asked for, in order.
    pub names: Vec<String>,
    /// What the server identifies itself with to the authority.
    pub account: Option<Arc<SecretValue>>,
    /// The certificate and its key.
    pub pair: Option<CertificatePair>,
    /// The attempts to renew it, or to obtain the first.
    pub attempts: Attempts,
}

/// The first line of what is kept.
const FORMAT: &str = "format 1";

/// Why what is kept cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeptError {
    /// It was written by a newer release.
    #[error("it was written by a newer release of WhisperCMS")]
    Newer,
    /// It is not what this server writes.
    #[error(
        "it is damaged; remove it with `whisper secret remove tls.automatic`, and the server asks \
             for a new certificate"
    )]
    Damaged,
}

impl Kept {
    /// Nothing yet, for `names` from `authority`.
    #[must_use]
    pub fn new(authority: &str, names: Vec<String>) -> Self {
        Self {
            authority: authority.to_owned(),
            names,
            account: None,
            pair: None,
            attempts: Attempts::default(),
        }
    }

    /// This, when it is for `names` from `authority`. Otherwise nothing, apart from the account with
    /// the same authority, which serves any names.
    #[must_use]
    pub fn for_settings(self, authority: &str, names: Vec<String>) -> Self {
        let known = self.authority == authority;
        if known && self.names == names {
            self
        } else {
            Self {
                account: self.account.filter(|_| known),
                ..Self::new(authority, names)
            }
        }
    }

    /// Its text, a line for each part and then the chain as it is, as it is sealed in the secrets
    /// store.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::SecretValueSize`] when it is larger than a secret may be.
    pub fn to_secret(&self) -> Result<SecretValue, InvalidValue> {
        let mut text = Zeroizing::new(format!(
            "{FORMAT}\nauthority {}\nnames {}\nfailures {}\nnot_before {}\n",
            self.authority,
            self.names.join(","),
            self.attempts.failures,
            self.attempts.not_before,
        ));
        let mut part = |name: &str, bytes: &[u8]| {
            let encoded = Zeroizing::new(Base64::encode_string(bytes));
            for piece in [name, " ", &encoded, "\n"] {
                text.push_str(piece);
            }
        };
        if let Some(account) = &self.account {
            part("account", account.expose());
        }
        if let Some(pair) = &self.pair {
            part("key", pair.key.expose());
            text.push('\n');
            text.push_str(&pair.chain);
        }
        SecretValue::new(text.as_bytes().to_vec())
    }

    /// Reads what [`to_secret`](Self::to_secret) wrote.
    ///
    /// # Errors
    ///
    /// [`KeptError`].
    pub fn parse(value: &SecretValue) -> Result<Self, KeptError> {
        let text = std::str::from_utf8(value.expose()).map_err(|_| KeptError::Damaged)?;
        let (format, rest) = text.split_once('\n').ok_or(KeptError::Damaged)?;
        if format != FORMAT {
            return Err(if format.starts_with("format ") {
                KeptError::Newer
            } else {
                KeptError::Damaged
            });
        }
        Self::parts(rest).ok_or(KeptError::Damaged)
    }

    /// The parts in the lines of `text`, and the chain after an empty one.
    fn parts(text: &str) -> Option<Self> {
        let (text, chain) = text
            .split_once("\n\n")
            .map_or((text, None), |(text, chain)| (text, Some(chain)));
        let part = |wanted: &str| {
            text.lines()
                .filter_map(|line| line.split_once(' '))
                .find_map(|(name, value)| (name == wanted).then_some(value))
        };
        let secret = |name| {
            part(name)
                .map(|value| {
                    Base64::decode_vec(value)
                        .ok()
                        .and_then(|bytes| SecretValue::new(bytes).ok())
                })
                .map_or(Some(None), |read| read.map(Some))
        };
        let pair = match (chain, secret("key")?) {
            (None, None) => None,
            (Some(chain), Some(key)) => Some(CertificatePair::new(chain.to_owned(), key).ok()?),
            _ => return None,
        };
        Some(Self {
            authority: part("authority")?.to_owned(),
            names: part("names")?.split(',').map(str::to_owned).collect(),
            account: secret("account")?.map(Arc::new),
            pair,
            attempts: Attempts {
                failures: part("failures")?.parse().ok()?,
                not_before: part("not_before")?.parse().ok()?,
            },
        })
    }
}
