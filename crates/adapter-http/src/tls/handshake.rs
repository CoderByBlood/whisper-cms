//! The beginning of an encrypted connection: the visitor's greeting decides what they are shown
//! (specs/019-ingress-controller research R14).

use std::io;

use domain::serving_way::{HostRole, SiteHosts};
use rustls::server::Acceptor;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio_rustls::LazyConfigAcceptor;
use tokio_rustls::server::TlsStream;

use super::ServingCertificates;

/// How a greeting names HTTP/2.
pub(super) const HTTP_2: &[u8] = b"h2";

/// How an authority asks for a proof (RFC 8737).
pub(super) const PROOF: &[u8] = b"acme-tls/1";

/// The alert that says the host name is not known here.
const UNRECOGNIZED_NAME: u8 = 112;

/// The alert that says the server cannot go on.
const INTERNAL_ERROR: u8 = 80;

/// How a handshake ended without a visitor to serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handshake {
    /// An authority was shown a proof.
    Proof,
    UnknownName,
    NoCertificate,
    NotTls,
    TimedOut,
    Failed,
}

impl Handshake {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Proof => "proof",
            Self::UnknownName => "unknown_name",
            Self::NoCertificate => "no_certificate",
            Self::NotTls => "not_tls",
            Self::TimedOut => "timed_out",
            Self::Failed => "failed",
        }
    }
}

/// An encrypted connection, and whether the visitor speaks HTTP/2.
pub(crate) struct Secured<S> {
    pub(crate) stream: TlsStream<S>,
    pub(crate) http2: bool,
}

/// Encrypts `stream` for a visitor who greets one of the `hosts` at that moment, or none, with the certificate in use; or
/// shows an authority its proof, if it waits for one. Everyone else is refused.
pub(crate) async fn shake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    hosts: impl Fn() -> SiteHosts,
    certificates: &ServingCertificates,
) -> Result<Secured<S>, Handshake> {
    let greeted = LazyConfigAcceptor::new(Acceptor::default(), stream)
        .await
        .map_err(|error| not_greeted(&error))?;
    let greeting = greeted.client_hello();
    let name = greeting.server_name().map(str::to_owned);
    let wants_proof = greeting
        .alpn()
        .is_some_and(|mut protocols| protocols.any(|protocol| protocol == PROOF));
    if wants_proof {
        let Some(proof) = certificates.proof_for(name.as_deref()) else {
            return Err(refuse(greeted.io, UNRECOGNIZED_NAME, Handshake::UnknownName).await);
        };
        let shown = greeted.into_stream(proof).await;
        let mut stream = shown.map_err(|_| Handshake::Failed)?;
        let _ = stream.shutdown().await;
        return Err(Handshake::Proof);
    }
    if name.is_some_and(|name| hosts().role(&name) == HostRole::Unknown) {
        return Err(refuse(greeted.io, UNRECOGNIZED_NAME, Handshake::UnknownName).await);
    }
    let Some(config) = certificates.in_use() else {
        return Err(refuse(greeted.io, INTERNAL_ERROR, Handshake::NoCertificate).await);
    };
    greeted
        .into_stream(config)
        .await
        .map(|stream| {
            let http2 = stream.get_ref().1.alpn_protocol() == Some(HTTP_2);
            Secured { stream, http2 }
        })
        .map_err(|_| Handshake::Failed)
}

/// What came instead of a greeting.
fn not_greeted(error: &io::Error) -> Handshake {
    let inner = error.get_ref().and_then(|e| e.downcast_ref());
    if matches!(inner, Some(rustls::Error::InvalidMessage(_))) {
        Handshake::NotTls
    } else {
        Handshake::Failed
    }
}

/// Ends the connection with `alert`, and gives `why`. The visitor may have left already.
async fn refuse<S: AsyncWrite + Unpin>(mut stream: S, alert: u8, why: Handshake) -> Handshake {
    // A fatal alert, as RFC 8446 writes it in plain text.
    let _ = stream.write_all(&[21, 3, 3, 0, 2, 2, alert]).await;
    let _ = stream.shutdown().await;
    why
}
