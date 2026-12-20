//! The in-memory fake of the `CertificateAuthority` port.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use application::certificates::{
    AuthorityError, CertificateAuthority, CertificateUse, Order, Proof, ProofWay,
};
use domain::certificate::CertificatePair;
use domain::secrets::SecretValue;
use jiff::{SignedDuration, Timestamp};

use super::fake_pair;

/// What a [`FakeCertificateAuthority`] was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// For an account.
    Register,
    /// For a certificate.
    Obtain {
        /// The account.
        account: String,
        /// The host names.
        names: Vec<String>,
        /// How they are proved.
        way: ProofWay,
        /// Whether the order names a certificate that it replaces.
        replaces: bool,
    },
    /// For advice.
    Advice,
}

#[derive(Debug, Default)]
struct Held {
    asked: Vec<Asked>,
    answers: VecDeque<AuthorityError>,
    advice: Option<Timestamp>,
    begin: Timestamp,
    names: Option<Vec<String>>,
}

/// An authority that gives certificates of [`fake_pair`], valid for 90 days from the moment it was told last.
/// It fails with the errors it was told, one for each question.
#[derive(Debug, Default)]
pub struct FakeCertificateAuthority(Mutex<Held>);

impl FakeCertificateAuthority {
    /// How long its certificates are valid.
    pub const LIFETIME: SignedDuration = SignedDuration::from_hours(90 * 24);

    /// What it was asked so far.
    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        self.with(|held| held.asked.clone())
    }

    /// Answers the next question that has no answer yet with `error`.
    pub fn fail(&self, error: AuthorityError) {
        self.with(|held| held.answers.push_back(error));
    }

    /// Its certificates are valid from `now` on.
    pub fn at(&self, now: Timestamp) {
        self.with(|held| held.begin = now);
    }

    /// Advises to renew at `advice`.
    pub fn advise(&self, advice: Option<Timestamp>) {
        self.with(|held| held.advice = advice);
    }

    /// Gives certificates for `names`, whatever is ordered.
    pub fn give_names(&self, names: &[&str]) {
        self.with(|held| held.names = Some(names.iter().map(|&name| name.to_owned()).collect()));
    }

    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Remembers the question, and gives the error that is to answer it.
    fn ask(&self, asked: Asked) -> Result<(), AuthorityError> {
        self.with(|held| {
            held.asked.push(asked);
            held.answers.pop_front().map_or(Ok(()), Err)
        })
    }
}

/// What a wrong text leads to.
fn invalid() -> AuthorityError {
    AuthorityError::Invalid {
        reason: "the fake authority makes no such certificate".to_owned(),
    }
}

impl CertificateAuthority for FakeCertificateAuthority {
    fn register(&self) -> Result<SecretValue, AuthorityError> {
        self.ask(Asked::Register)?;
        let number = self
            .asked()
            .iter()
            .filter(|a| **a == Asked::Register)
            .count();
        SecretValue::new(format!("account {number}").into_bytes())
            .ok()
            .ok_or_else(invalid)
    }

    fn obtain(
        &self,
        order: &Order<'_>,
        proofs: &impl CertificateUse,
    ) -> Result<CertificatePair, AuthorityError> {
        let shown = proofs.prove(Proof::Http {
            token: "token".to_owned(),
            text: "text".to_owned(),
        });
        let answer = shown.map_err(|_| invalid()).and_then(|()| {
            self.ask(Asked::Obtain {
                account: String::from_utf8_lossy(order.account.expose()).into_owned(),
                names: order.names.to_vec(),
                way: order.way,
                replaces: order.replaces.is_some(),
            })
        });
        proofs.withdraw();
        answer?;
        let (begin, names) = self.with(|held| (held.begin, held.names.clone()));
        let names = names.unwrap_or_else(|| order.names.to_vec());
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let end = begin.checked_add(Self::LIFETIME).unwrap_or(Timestamp::MAX);
        fake_pair(&names, (begin, end), "Fake authority", "key").ok_or_else(invalid)
    }

    fn advice(
        &self,
        _: &SecretValue,
        _: &CertificatePair,
    ) -> Result<Option<Timestamp>, AuthorityError> {
        self.ask(Asked::Advice)
            .map(|()| self.with(|held| held.advice))
    }
}
