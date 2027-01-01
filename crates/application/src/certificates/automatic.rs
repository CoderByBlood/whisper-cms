//! Obtaining and renewing a certificate without anyone's help (research R18 to R21).

use std::sync::Arc;

use domain::certificate::{Attempts, CertificateFacts, CertificatePair, Due, Kept};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};
use domain::serving_way::SiteHosts;
use jiff::{SignedDuration, Timestamp};
use tracing::Span;

use super::tell::{Told, later};
use super::{
    AuthorityError, CertificateAuthority, CertificateError, CertificateUse, Event, OpenError,
    Order, ProofWay, Step,
};
use crate::secrets::{
    KeySource, SecretsError, SecretsStore, TrustedReader, keep_certificate, read_secret,
    ready_store,
};
use crate::telemetry::catalogue::CERTIFICATE_ATTEMPTS;
use crate::telemetry::{Label, Metrics};

/// How often the authority is asked for its advice.
const ADVICE: SignedDuration = SignedDuration::from_hours(12);

/// Where a server keeps its certificate, and what shows it.
#[derive(Debug)]
pub struct Places<S, K, U> {
    /// The secrets store.
    pub store: Arc<S>,
    /// The key of the store.
    pub keys: Arc<K>,
    /// The environment whose secret it is.
    pub environment: EnvironmentName,
    /// What shows it to visitors.
    pub shown: U,
}

/// Why an attempt failed.
enum Failure {
    Authority(AuthorityError),
    /// The attempt could not be stored, so it was not made.
    NotStored(String),
}

impl From<AuthorityError> for Failure {
    fn from(error: AuthorityError) -> Self {
        Self::Authority(error)
    }
}

impl Failure {
    /// Its kind, as the `outcome` label of `whisper.certificate.attempts`.
    const fn kind(&self) -> &'static str {
        match self {
            Self::Authority(error) => error.kind(),
            Self::NotStored(_) => "not_stored",
        }
    }

    /// When the authority may be asked again, if it says.
    const fn not_before(&self) -> Option<Timestamp> {
        match self {
            Self::Authority(error) => error.not_before(),
            Self::NotStored(_) => None,
        }
    }

    /// For the operator.
    fn reason(self) -> String {
        match self {
            Self::Authority(error) => error.to_string(),
            Self::NotStored(reason) => reason,
        }
    }
}

/// Obtains a certificate, and renews it in time.
#[derive(Debug)]
pub struct KeepAutomatic<A, S, K, U, M> {
    authority: A,
    places: Places<S, K, U>,
    metrics: M,
    hosts: SiteHosts,
    http: bool,
    kept: Kept,
    told: Told,
    started: bool,
    advised: Option<Timestamp>,
    ask_advice: Timestamp,
}

impl<A, S, K, U, M> KeepAutomatic<A, S, K, U, M>
where
    A: CertificateAuthority,
    S: SecretsStore,
    K: KeySource,
    U: CertificateUse,
    M: Metrics,
{
    /// Reads what was kept before of certificates for `hosts` from the authority at `address`, which is
    /// `authority`. With `http`, the server also answers at port 80, so host names can be proved there
    /// too. The authority is not asked.
    ///
    /// # Errors
    ///
    /// [`OpenError`], when the secrets store cannot be opened or what is kept cannot be read.
    pub fn open(
        (authority, address): (A, &str),
        places: Places<S, K, U>,
        metrics: M,
        hosts: SiteHosts,
        http: bool,
    ) -> Result<Self, OpenError> {
        let names: Vec<String> = hosts.names().map(str::to_owned).collect();
        read_secret(
            &*places.store,
            &*places.keys,
            &metrics,
            TrustedReader::CertificateKeeper,
            &places.environment,
            &SecretName::automatic_certificate(),
        )
        .map(Some)
        .or_else(|error| none_yet(error, &*places.store, &*places.keys))
        .map_err(OpenError::Secrets)
        .and_then(|stored| {
            stored.map_or_else(
                || Ok(Kept::new(address, names.clone())),
                |stored| Kept::parse(&stored).map_err(OpenError::Kept),
            )
        })
        .map(|kept| Self {
            authority,
            places,
            metrics,
            hosts,
            http,
            kept: kept.for_settings(address, names),
            told: Told::default(),
            started: false,
            advised: None,
            ask_advice: Timestamp::MIN,
        })
    }

    /// Does what is due. The first step only puts a certificate in use that was kept, which needs no
    /// network. Every other one asks the authority for its advice twice a day, and for a certificate when
    /// one is due, which can take minutes; `clock` tells the time before and after.
    pub fn step(&mut self, clock: &impl Fn() -> Timestamp) -> Step {
        let happened = if self.started {
            self.renew(clock)
        } else {
            self.started = true;
            self.start(clock()).into_iter().collect()
        };
        let now = clock();
        let step = self.told.step(happened, now, &self.metrics);
        Step {
            next: match self.due(now) {
                Due::Now => now,
                Due::At(due) => due.min(step.next),
            },
            ..step
        }
    }

    /// When to ask for a certificate.
    fn due(&self, now: Timestamp) -> Due {
        self.kept
            .attempts
            .due(self.told.in_use(), self.advised, now)
    }

    /// Puts the certificate in use that was kept, if it can still be used.
    fn start(&mut self, now: Timestamp) -> Option<Event> {
        self.kept
            .pair
            .as_ref()
            .and_then(|pair| self.show(pair, now).ok())
            .map(|facts| self.told.put_in_use(facts, &self.metrics))
    }

    /// Checks `pair`, and shows it to visitors.
    fn show(
        &self,
        pair: &CertificatePair,
        now: Timestamp,
    ) -> Result<CertificateFacts, CertificateError> {
        let shown = &self.places.shown;
        shown
            .check(pair, &self.hosts, now)
            .and_then(|facts| shown.put_in_use(pair).map(|()| facts))
    }

    /// Asks for advice and for a certificate, when they are due.
    fn renew(&mut self, clock: &impl Fn() -> Timestamp) -> Vec<Event> {
        let now = clock();
        self.take_advice(now);
        match self.due(now) {
            Due::Now => self.attempt(now, clock),
            Due::At(_) => Vec::new(),
        }
    }

    /// Asks the authority when to renew, twice a day. Without an answer, the last one holds.
    fn take_advice(&mut self, now: Timestamp) {
        let known = self.kept.account.as_ref().zip(self.kept.pair.as_ref());
        if let Some((account, pair)) = known.filter(|_| now >= self.ask_advice) {
            self.ask_advice = later(now, ADVICE);
            self.advised = advised(self.authority.advice(account, pair), self.advised);
        }
    }

    /// Asks for a certificate, and puts it in use.
    fn attempt(&mut self, now: Timestamp, clock: &impl Fn() -> Timestamp) -> Vec<Event> {
        let span = attempt_span();
        let _entered = span.enter();
        let before = self.kept.attempts;
        let result = self.ask(before, now, clock);
        let outcome = result.as_ref().map_or_else(Failure::kind, |_| "success");
        span.record("outcome", outcome);
        self.metrics
            .add(&CERTIFICATE_ATTEMPTS, 1, &[Label::new("outcome", outcome)]);
        let now = clock();
        match result {
            Ok((pair, facts)) => {
                self.advised = None;
                self.ask_advice = Timestamp::MIN;
                self.kept.pair = Some(pair);
                self.kept.attempts = Attempts::default();
                let stored = self.store(now).err().map(|failure| Event::NotStored {
                    reason: failure.reason(),
                });
                let in_use = self.told.put_in_use(facts, &self.metrics);
                std::iter::once(in_use).chain(stored).collect()
            }
            Err(failure) => {
                if matches!(failure, Failure::Authority(AuthorityError::UnknownAccount)) {
                    self.kept.account = None;
                }
                let valid = self.told.is_valid(now);
                let attempts = before.failed(now, valid, failure.not_before());
                self.kept.attempts = attempts;
                // When this cannot be stored, the wait that was stored before the attempt holds.
                let _ = self.store(now);
                vec![Event::NotObtained {
                    reason: failure.reason(),
                    next: attempts.not_before(),
                }]
            }
        }
    }

    /// Asks for a certificate, and shows it. That it was asked is stored first, so that a server that is
    /// started again does not ask sooner.
    fn ask(
        &mut self,
        before: Attempts,
        now: Timestamp,
        clock: &impl Fn() -> Timestamp,
    ) -> Result<(CertificatePair, CertificateFacts), Failure> {
        self.kept.attempts = before.failed(now, self.told.is_valid(now), None);
        self.store(now)?;
        let account = self.account(now)?;
        let order = Order {
            account: &account,
            names: &self.kept.names,
            replaces: self.kept.pair.as_ref(),
            way: if self.http && before.failures() % 2 == 1 {
                ProofWay::Http
            } else {
                ProofWay::Tls
            },
        };
        let pair = self.authority.obtain(&order, &self.places.shown)?;
        let facts = self
            .show(&pair, clock())
            .map_err(|error| unusable(&error))?;
        Ok((pair, facts))
    }

    /// What identifies this server to the authority. Made once, and stored before it is used.
    fn account(&mut self, now: Timestamp) -> Result<Arc<SecretValue>, Failure> {
        if let Some(account) = &self.kept.account {
            return Ok(Arc::clone(account));
        }
        let account = Arc::new(self.authority.register()?);
        self.kept.account = Some(Arc::clone(&account));
        self.store(now).map(|()| account)
    }

    /// Stores what is kept.
    fn store(&self, now: Timestamp) -> Result<(), Failure> {
        let places = &self.places;
        self.kept.to_secret().map_err(not_stored).and_then(|value| {
            keep_certificate(
                &*places.store,
                &*places.keys,
                &self.metrics,
                &places.environment,
                value,
                now,
            )
            .map(tell_place)
            .map_err(not_stored)
        })
    }
}

/// What is kept could not be stored, for `error`.
fn not_stored<E: std::fmt::Display>(error: E) -> Failure {
    Failure::NotStored(error.to_string())
}

/// The span of one attempt.
fn attempt_span() -> Span {
    tracing::info_span!(
        "whisper.certificate.attempt",
        outcome = tracing::field::Empty
    )
}

/// The authority's `answer` to when to renew, or what it advised `before`.
fn advised(
    answer: Result<Option<Timestamp>, AuthorityError>,
    before: Option<Timestamp>,
) -> Option<Timestamp> {
    answer.unwrap_or_else(|error| {
        tracing::info!(error = %error, "the certificate authority gave no advice");
        before
    })
}

/// An authority gave a certificate that visitors cannot be served with.
fn unusable(error: &CertificateError) -> AuthorityError {
    AuthorityError::Invalid {
        reason: error.to_string(),
    }
}

/// Tells the operator where the protection key was made, if it was: nobody is asked at a server's start.
fn tell_place(place: Option<String>) {
    if let Some(place) = place {
        tracing::warn!(
            place,
            "made the protection key; nothing opens this site's secrets without it, so back it up, apart \
             from the secrets"
        );
    }
}

/// Nothing, when `error` only says that nothing was kept yet, and something can be: there must be a key to
/// keep it with, as a server that cannot would ask the authority again at every start.
fn none_yet(
    error: SecretsError,
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<Option<SecretValue>, SecretsError> {
    match error {
        SecretsError::Missing { .. } => ready_store(store, keys).map(|place| {
            tell_place(place);
            None
        }),
        error => Err(error),
    }
}
