//! The ports of certificates.

use std::path::Path;

use domain::certificate::{CertificateFacts, CertificatePair};
use domain::secrets::SecretValue;
use domain::serving_way::SiteHosts;
use jiff::Timestamp;

use super::{AuthorityError, CertificateError};

/// The part of a server that shows certificates to visitors.
pub trait CertificateUse {
    /// Checks that visitors can be served with `pair` at `now`: it is readable, its key fits, it is
    /// for every one of `hosts`, and it is valid. Who issued it is not checked. Changes nothing.
    ///
    /// # Errors
    ///
    /// [`CertificateError::Unreadable`], [`CertificateError::KeyDoesNotFit`],
    /// [`CertificateError::NotCovered`], [`CertificateError::NotYetValid`], and
    /// [`CertificateError::Ended`], the first that holds in this order.
    fn check(
        &self,
        pair: &CertificatePair,
        hosts: &SiteHosts,
        now: Timestamp,
    ) -> Result<CertificateFacts, CertificateError>;

    /// Shows `pair` to everyone who connects from now on. Open connections go on.
    ///
    /// # Errors
    ///
    /// [`CertificateError::Unreadable`] and [`CertificateError::KeyDoesNotFit`]; then nothing changes.
    fn put_in_use(&self, pair: &CertificatePair) -> Result<(), CertificateError>;

    /// The first of `hosts` that the certificate in use is not for. While none is in use, that is the first.
    fn lacks(&self, hosts: &SiteHosts) -> Option<String>;

    /// Shows `proof` to an authority that asks for it, instead of any earlier one, until
    /// [`withdraw`](Self::withdraw).
    ///
    /// # Errors
    ///
    /// As [`put_in_use`](Self::put_in_use); then no proof is shown.
    fn prove(&self, proof: Proof) -> Result<(), CertificateError>;

    /// Shows no proof any more.
    fn withdraw(&self);
}

/// The files of a certificate that the operator looks after.
pub trait CertificateFiles {
    /// Reads the certificate, with those that lead to its authority, at `chain`, and its key at `key`.
    ///
    /// # Errors
    ///
    /// [`CertificateError::Io`], [`CertificateError::KeyFileExposed`],
    /// [`CertificateError::TooLarge`], and [`CertificateError::Unreadable`] for an empty file or
    /// one that is no text.
    fn read(&self, chain: &Path, key: &Path) -> Result<CertificatePair, CertificateError>;
}

/// A certificate authority.
pub trait CertificateAuthority {
    /// Makes an account with the authority, and gives what identifies it later.
    ///
    /// # Errors
    ///
    /// [`AuthorityError::Unreachable`], [`AuthorityError::TimedOut`], [`AuthorityError::Refused`], and
    /// [`AuthorityError::Invalid`].
    fn register(&self) -> Result<SecretValue, AuthorityError>;

    /// Obtains a certificate. The authority looks at the server for the proofs, which `proofs` shows;
    /// they are withdrawn before this returns. Takes at most 5 minutes, and does not change what is in
    /// use.
    ///
    /// # Errors
    ///
    /// Every [`AuthorityError`].
    fn obtain(
        &self,
        order: &Order<'_>,
        proofs: &impl CertificateUse,
    ) -> Result<CertificatePair, AuthorityError>;

    /// When the authority advises to renew `pair`; `None` when it gives no advice.
    ///
    /// # Errors
    ///
    /// As [`register`](Self::register).
    fn advice(
        &self,
        account: &SecretValue,
        pair: &CertificatePair,
    ) -> Result<Option<Timestamp>, AuthorityError>;
}

/// What to ask an authority for.
#[derive(Clone, Copy, Debug)]
pub struct Order<'a> {
    /// What identifies the server, as [`CertificateAuthority::register`] gave it.
    pub account: &'a SecretValue,
    /// The host names of the certificate.
    pub names: &'a [String],
    /// The certificate it replaces.
    pub replaces: Option<&'a CertificatePair>,
    /// How the host names are proved.
    pub way: ProofWay,
}

/// How an authority sees that a host name leads to a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofWay {
    /// In a handshake at port 443 (`tls-alpn-01`, RFC 8737).
    Tls,
    /// At an address on port 80 (`http-01`, RFC 8555).
    Http,
}

/// What an authority looks for.
#[derive(Debug)]
pub enum Proof {
    /// A certificate for the handshake with `host` that asks for `acme-tls/1`.
    Tls {
        /// The host name.
        host: String,
        /// The certificate.
        pair: CertificatePair,
    },
    /// The text at `/.well-known/acme-challenge/TOKEN`.
    Http {
        /// The token.
        token: String,
        /// The text.
        text: String,
    },
}

impl<T: CertificateUse> CertificateUse for &T {
    fn check(
        &self,
        pair: &CertificatePair,
        hosts: &SiteHosts,
        now: Timestamp,
    ) -> Result<CertificateFacts, CertificateError> {
        (**self).check(pair, hosts, now)
    }

    fn put_in_use(&self, pair: &CertificatePair) -> Result<(), CertificateError> {
        (**self).put_in_use(pair)
    }

    fn lacks(&self, hosts: &SiteHosts) -> Option<String> {
        (**self).lacks(hosts)
    }

    fn prove(&self, proof: Proof) -> Result<(), CertificateError> {
        (**self).prove(proof)
    }

    fn withdraw(&self) {
        (**self).withdraw();
    }
}

impl<T: CertificateFiles> CertificateFiles for &T {
    fn read(&self, chain: &Path, key: &Path) -> Result<CertificatePair, CertificateError> {
        (**self).read(chain, key)
    }
}

impl<T: CertificateAuthority> CertificateAuthority for &T {
    fn register(&self) -> Result<SecretValue, AuthorityError> {
        (**self).register()
    }

    fn obtain(
        &self,
        order: &Order<'_>,
        proofs: &impl CertificateUse,
    ) -> Result<CertificatePair, AuthorityError> {
        (**self).obtain(order, proofs)
    }

    fn advice(
        &self,
        account: &SecretValue,
        pair: &CertificatePair,
    ) -> Result<Option<Timestamp>, AuthorityError> {
        (**self).advice(account, pair)
    }
}
