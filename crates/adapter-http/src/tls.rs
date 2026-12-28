//! Encryption: the certificate in use, and the proofs that an authority looks for
//! (specs/019-ingress-controller research R14 and R17).

mod certificate;
mod handshake;

use std::sync::{Arc, PoisonError, RwLock};

use application::certificates::{CertificateError, CertificateUse, Proof};
use domain::certificate::{CertificateFacts, CertificatePair};
use domain::serving_way::SiteHosts;
use jiff::Timestamp;
use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;

pub(crate) use handshake::{Handshake, Secured, shake};

/// What the authority looks for at the moment.
enum Waiting {
    Tls {
        host: String,
        config: Arc<ServerConfig>,
    },
    Http {
        token: String,
        text: String,
    },
}

/// The certificate that visitors are encrypted for with.
struct InUse {
    /// The first of its chain.
    first: CertificateDer<'static>,
    config: Arc<ServerConfig>,
}

/// What is shown to those who connect.
#[derive(Default)]
struct Shown {
    in_use: Option<InUse>,
    waiting: Option<Waiting>,
}

/// The certificate that a server shows its visitors, and the proofs it shows an authority. Every clone
/// is the same one, so that whoever renews the certificate can put it in use while the server runs.
///
/// Until one is in use, encrypted connections are refused.
#[derive(Clone, Default)]
pub struct ServingCertificates(
    /// Interior mutability: read at each handshake, and written when a certificate changes.
    Arc<RwLock<Shown>>,
);

impl std::fmt::Debug for ServingCertificates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServingCertificates")
            .field("in_use", &self.in_use().is_some())
            .finish_non_exhaustive()
    }
}

impl ServingCertificates {
    /// What `read` finds.
    fn read<T>(&self, read: impl FnOnce(&Shown) -> T) -> T {
        read(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Changes what is shown.
    fn change(&self, change: impl FnOnce(&mut Shown)) {
        change(&mut self.0.write().unwrap_or_else(PoisonError::into_inner));
    }

    /// How visitors are encrypted for.
    fn in_use(&self) -> Option<Arc<ServerConfig>> {
        self.read(|shown| { shown.in_use.as_ref() }.map(|used| Arc::clone(&used.config)))
    }

    /// The proof for a handshake with `host`.
    fn proof_for(&self, host: Option<&str>) -> Option<Arc<ServerConfig>> {
        self.read(|shown| match (&shown.waiting, host) {
            (Some(Waiting::Tls { host, config }), Some(asked))
                if host.eq_ignore_ascii_case(asked) =>
            {
                Some(Arc::clone(config))
            }
            _ => None,
        })
    }

    /// The text that proves `token`.
    pub(crate) fn text_of(&self, token: &str) -> Option<String> {
        self.read(|shown| match &shown.waiting {
            Some(Waiting::Http { token: known, text }) if known == token => Some(text.clone()),
            _ => None,
        })
    }
}

impl CertificateUse for ServingCertificates {
    fn check(
        &self,
        pair: &CertificatePair,
        hosts: &SiteHosts,
        now: Timestamp,
    ) -> Result<CertificateFacts, CertificateError> {
        certificate::check(pair, hosts, now)
    }

    fn put_in_use(&self, pair: &CertificatePair) -> Result<(), CertificateError> {
        certificate::for_visitors(pair).map(|(first, config)| {
            let config = Arc::new(config);
            self.change(|shown| shown.in_use = Some(InUse { first, config }));
        })
    }

    fn lacks(&self, hosts: &SiteHosts) -> Option<String> {
        self.read(|shown| {
            let used = shown.in_use.as_ref();
            let covers =
                |host: &&str| used.is_some_and(|used| certificate::covers(&used.first, host));
            hosts.names().find(|host| !covers(host)).map(str::to_owned)
        })
    }

    fn prove(&self, proof: Proof) -> Result<(), CertificateError> {
        let waiting = match proof {
            Proof::Http { token, text } => Ok(Waiting::Http { token, text }),
            Proof::Tls { host, pair } => {
                certificate::for_authority(&pair).map(|config| Waiting::Tls {
                    host,
                    config: Arc::new(config),
                })
            }
        };
        self.withdraw();
        waiting.map(|waiting| self.change(|shown| shown.waiting = Some(waiting)))
    }

    fn withdraw(&self) {
        self.change(|shown| shown.waiting = None);
    }
}
