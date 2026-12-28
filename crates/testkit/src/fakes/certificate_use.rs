//! The in-memory fake of the `CertificateUse` port, and the certificates it understands.

use std::sync::{Mutex, PoisonError};

use application::certificates::{CertificateError, CertificateUse, Proof};
use domain::certificate::{CertificateFacts, CertificatePair, CertificateState};
use domain::secrets::SecretValue;
use domain::serving_way::SiteHosts;
use jiff::Timestamp;

/// A certificate that only the fakes understand: for `names`, from `begin` to `end`, by `issuer`, with
/// the key `key`. `None` when a part is not valid.
#[must_use]
pub fn fake_pair(
    names: &[&str],
    (begin, end): (Timestamp, Timestamp),
    issuer: &str,
    key: &str,
) -> Option<CertificatePair> {
    let chain = format!("{}\n{begin}\n{end}\n{issuer}\n{key}", names.join(","));
    SecretValue::new(key.as_bytes().to_vec())
        .and_then(|key| CertificatePair::new(chain, key))
        .ok()
}

/// What a [`FakeCertificateUse`] shows.
#[derive(Debug, Default)]
struct Shown {
    in_use: Vec<CertificateFacts>,
    proof: Option<Proof>,
    withdrawn: usize,
    refuses: Option<CertificateError>,
}

/// Shows certificates made by [`fake_pair`] to nobody, and remembers what it was given. It can be told to
/// refuse what it checked before.
#[derive(Debug, Default)]
pub struct FakeCertificateUse(Mutex<Shown>);

impl FakeCertificateUse {
    /// The certificates that were put in use, the newest last.
    #[must_use]
    pub fn in_use(&self) -> Vec<CertificateFacts> {
        self.with(|shown| shown.in_use.clone())
    }

    /// What `look` finds in the proof that is shown.
    pub fn proof<T>(&self, look: impl FnOnce(Option<&Proof>) -> T) -> T {
        self.with(|shown| look(shown.proof.as_ref()))
    }

    /// How often the proof was withdrawn.
    #[must_use]
    pub fn withdrawn(&self) -> usize {
        self.with(|shown| shown.withdrawn)
    }

    /// Refuses to put any certificate in use with `error`, or not any more.
    pub fn refuse(&self, error: Option<CertificateError>) {
        self.with(|shown| shown.refuses = error);
    }

    fn with<T>(&self, f: impl FnOnce(&mut Shown) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Reads a certificate of [`fake_pair`], whose key must be its own.
fn read(pair: &CertificatePair) -> Result<CertificateFacts, CertificateError> {
    let mut lines = pair.chain().lines();
    let mut line = || lines.next().unwrap_or_default();
    let names = line().split(',').map(str::to_owned).collect();
    let (begin, end) = (line().parse(), line().parse());
    let (issuer, key) = (line().to_owned(), line());
    let facts = begin
        .ok()
        .zip(end.ok())
        .and_then(|(begin, end)| CertificateFacts::new(names, issuer, begin, end).ok())
        .ok_or_else(|| CertificateError::Unreadable {
            reason: "it is no certificate of the fakes".to_owned(),
        })?;
    if key.as_bytes() == pair.key().expose() {
        Ok(facts)
    } else {
        Err(CertificateError::KeyDoesNotFit)
    }
}

/// The first of `hosts` that the certificate of these `facts` is not for.
fn lacking(facts: &CertificateFacts, hosts: &SiteHosts) -> Option<String> {
    let mut names = hosts.names();
    names
        .find(|host| facts.names().iter().all(|name| name != host))
        .map(str::to_owned)
}

impl CertificateUse for FakeCertificateUse {
    fn check(
        &self,
        pair: &CertificatePair,
        hosts: &SiteHosts,
        now: Timestamp,
    ) -> Result<CertificateFacts, CertificateError> {
        let facts = read(pair)?;
        let missing = lacking(&facts, hosts);
        match (missing, facts.state(now)) {
            (Some(host), _) => Err(CertificateError::NotCovered { host }),
            (None, CertificateState::NotYet) => Err(CertificateError::NotYetValid {
                from: facts.not_before(),
                now,
            }),
            (None, CertificateState::Ended) => Err(CertificateError::Ended {
                at: facts.not_after(),
                now,
            }),
            (None, _) => Ok(facts),
        }
    }

    fn put_in_use(&self, pair: &CertificatePair) -> Result<(), CertificateError> {
        read(pair).and_then(|facts| {
            self.with(|shown| {
                if let Some(error) = &shown.refuses {
                    Err(error.clone())
                } else {
                    shown.in_use.push(facts);
                    Ok(())
                }
            })
        })
    }

    fn lacks(&self, hosts: &SiteHosts) -> Option<String> {
        self.with(|shown| {
            shown.in_use.last().map_or_else(
                || hosts.names().next().map(str::to_owned),
                |used| lacking(used, hosts),
            )
        })
    }

    fn prove(&self, proof: Proof) -> Result<(), CertificateError> {
        self.with(|shown| {
            shown.proof = shown.refuses.is_none().then_some(proof);
            shown.refuses.clone().map_or(Ok(()), Err)
        })
    }

    fn withdraw(&self) {
        self.with(|shown| {
            shown.proof = None;
            shown.withdrawn += 1;
        });
    }
}
