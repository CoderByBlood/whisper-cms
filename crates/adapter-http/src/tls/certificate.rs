//! Reading and checking certificates. No error holds any text of a key.

use std::net::IpAddr;
use std::sync::Arc;

use application::certificates::CertificateError;
use domain::certificate::{CertificateFacts, CertificatePair, CertificateState};
use domain::serving_way::SiteHosts;
use jiff::Timestamp;
use rustls::client::verify_server_name;
use rustls::crypto::CryptoProvider;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::server::{ParsedCertificate, WantsServerCert};
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use rustls::{ConfigBuilder, InconsistentKeys, ServerConfig};
use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer, X509Certificate};

/// The protocols that visitors may choose from, the better one first.
const PROTOCOLS: [&[u8]; 2] = [super::handshake::HTTP_2, b"http/1.1"];

/// The certificates of a chain, and the key of the first.
type Read = (Vec<CertificateDer<'static>>, PrivateKeyDer<'static>);

/// Checks `pair` for `hosts` at `now`.
pub(super) fn check(
    pair: &CertificatePair,
    hosts: &SiteHosts,
    now: Timestamp,
) -> Result<CertificateFacts, CertificateError> {
    let (chain, key) = read(pair)?;
    let (first, facts) = chain
        .first()
        .cloned()
        .ok_or_else(empty)
        .and_then(|first| facts(&first).map(|facts| (first, facts)))?;
    config(chain, key)?;
    let missing = hosts.names().find(|host| !covers(&first, host));
    if let Some(host) = missing {
        return Err(CertificateError::NotCovered {
            host: host.to_owned(),
        });
    }
    match facts.state(now) {
        CertificateState::NotYet => Err(CertificateError::NotYetValid {
            from: facts.not_before(),
            now,
        }),
        CertificateState::Ended => Err(CertificateError::Ended {
            at: facts.not_after(),
            now,
        }),
        _ => Ok(facts),
    }
}

/// How visitors are encrypted for with `pair`.
pub(super) fn for_visitors(pair: &CertificatePair) -> Result<ServerConfig, CertificateError> {
    let (chain, key) = read(pair)?;
    config(chain, key).map(|mut config| {
        config.alpn_protocols = PROTOCOLS.map(<[u8]>::to_vec).to_vec();
        // Data sent before the handshake ends could be sent again by someone else.
        config.max_early_data_size = 0;
        config
    })
}

/// How `pair`, which is a proof, is shown to an authority. `rustls` does not compare it with its key, as
/// it refuses the mark that makes it a proof.
pub(super) fn for_authority(pair: &CertificatePair) -> Result<ServerConfig, CertificateError> {
    let (chain, key) = read(pair)?;
    let provider = default_provider();
    let key = provider
        .key_provider
        .load_private_key(key)
        .map_err(no_key)?;
    let shown = SingleCertAndKey::from(CertifiedKey::new(chain, key));
    builder(provider).map(|builder| {
        let mut config = builder.with_cert_resolver(Arc::new(shown));
        config.alpn_protocols = vec![super::handshake::PROOF.to_vec()];
        config
    })
}

/// How connections are encrypted with the certificate `chain` and its `key`.
fn config(
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<ServerConfig, CertificateError> {
    builder(default_provider())
        .and_then(|builder| builder.with_single_cert(chain, key).map_err(refused))
}

/// TLS 1.3 and 1.2 with the methods of `provider`, which are all safe, for visitors who need no
/// certificate.
fn builder(
    provider: CryptoProvider,
) -> Result<ConfigBuilder<ServerConfig, WantsServerCert>, CertificateError> {
    ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map(ConfigBuilder::<ServerConfig, _>::with_no_client_auth)
        .map_err(refused)
}

/// Reads the text of `pair`.
fn read(pair: &CertificatePair) -> Result<Read, CertificateError> {
    let chain = CertificateDer::pem_slice_iter(pair.chain().as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| unreadable("it is not written in PEM"))?;
    if chain.is_empty() {
        return Err(empty());
    }
    PrivateKeyDer::from_pem_slice(pair.key().expose())
        .map(|key| (chain, key))
        .map_err(|_| unreadable("its key is no private key in PEM"))
}

/// The error for a file without a certificate.
fn empty() -> CertificateError {
    unreadable("there is no certificate in it")
}

/// The error for a key of a kind that is not known.
fn no_key(_: rustls::Error) -> CertificateError {
    unreadable("its key is of a kind that is not known")
}

/// Why `rustls` does not take a certificate.
fn refused(error: rustls::Error) -> CertificateError {
    match error {
        rustls::Error::InconsistentKeys(InconsistentKeys::KeyMismatch) => {
            CertificateError::KeyDoesNotFit
        }
        rustls::Error::InvalidCertificate(_) => unreadable("the first certificate is damaged"),
        error => no_key(error),
    }
}

fn unreadable(reason: &str) -> CertificateError {
    CertificateError::Unreadable {
        reason: reason.to_owned(),
    }
}

/// What `certificate` says of itself.
fn facts(certificate: &CertificateDer<'_>) -> Result<CertificateFacts, CertificateError> {
    X509Certificate::from_der(certificate)
        .ok()
        .and_then(|(_, certificate)| {
            let validity = certificate.validity();
            let time = |seconds| Timestamp::from_second(seconds).ok();
            let begin = time(validity.not_before.timestamp());
            let issuer = certificate.issuer().to_string();
            let issuer = issuer.chars().filter(|c| !c.is_control()).collect();
            begin
                .zip(time(validity.not_after.timestamp()))
                .and_then(|(begin, end)| {
                    CertificateFacts::new(names(&certificate), issuer, begin, end).ok()
                })
        })
        .ok_or_else(|| unreadable("the first certificate is damaged"))
}

/// The host names and IP addresses that `certificate` is for.
fn names(certificate: &X509Certificate<'_>) -> Vec<String> {
    let all = certificate.subject_alternative_name().ok().flatten();
    let all = all.map(|all| &all.value.general_names);
    all.into_iter()
        .flatten()
        .filter_map(|name| match name {
            GeneralName::DNSName(name) => Some((*name).to_owned()),
            GeneralName::IPAddress(bytes) => address(bytes).map(|address| address.to_string()),
            _ => None,
        })
        .collect()
}

/// The IP address of 4 or 16 `bytes`.
fn address(bytes: &[u8]) -> Option<IpAddr> {
    let four = <[u8; 4]>::try_from(bytes).map(IpAddr::from);
    four.or_else(|_| <[u8; 16]>::try_from(bytes).map(IpAddr::from))
        .ok()
}

/// Whether `certificate` is for `host`, as browsers see it.
fn covers(certificate: &CertificateDer<'_>, host: &str) -> bool {
    ParsedCertificate::try_from(certificate).is_ok_and(|certificate| {
        ServerName::try_from(host).is_ok_and(|host| verify_server_name(&certificate, &host).is_ok())
    })
}
