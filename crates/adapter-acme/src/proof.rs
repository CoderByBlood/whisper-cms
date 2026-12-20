//! What the authority looks for at this server.

use application::certificates::{Proof, ProofWay};
use domain::certificate::CertificatePair;
use domain::secrets::SecretValue;
use instant_acme::{ChallengeType, KeyAuthorization};
use rcgen::{
    CertificateParams, CustomExtension, DistinguishedName, KeyPair, PKCS_ECDSA_P256_SHA256,
};

/// A certificate request, and the key it is for in PEM.
pub(crate) type Request = (Vec<u8>, SecretValue);

/// How the protocol names `way`.
pub(crate) const fn challenge(way: ProofWay) -> ChallengeType {
    match way {
        ProofWay::Tls => ChallengeType::TlsAlpn01,
        ProofWay::Http => ChallengeType::Http01,
    }
}

/// The proof of `host` for the challenge with `token`; `None` when the system gives no keys.
pub(crate) fn proof(
    way: ProofWay,
    host: &str,
    token: &str,
    text: &KeyAuthorization,
) -> Option<Proof> {
    match way {
        ProofWay::Http => Some(Proof::Http {
            token: token.to_owned(),
            text: text.as_str().to_owned(),
        }),
        ProofWay::Tls => {
            let mark = CustomExtension::new_acme_identifier(text.digest().as_ref());
            named(&[host.to_owned()])
                .and_then(|(mut params, key)| {
                    params.custom_extensions = vec![mark];
                    params.self_signed(&key).ok().zip(pem(&key))
                })
                .and_then(|(certificate, key)| CertificatePair::new(certificate.pem(), key).ok())
                .map(|pair| Proof::Tls {
                    host: host.to_owned(),
                    pair,
                })
        }
    }
}

/// A request for a certificate for `names`, with a new key.
pub(crate) fn request(names: &[String]) -> Option<Request> {
    named(names).and_then(|(params, key)| {
        let request = params.serialize_request(&key).ok();
        request.map(|request| request.der().to_vec()).zip(pem(&key))
    })
}

/// `key` in PEM.
fn pem(key: &KeyPair) -> Option<SecretValue> {
    SecretValue::new(key.serialize_pem().into_bytes()).ok()
}

/// What a certificate for `names` says, and a new key for it: ECDSA on the curve P-256.
fn named(names: &[String]) -> Option<(CertificateParams, KeyPair)> {
    CertificateParams::new(names.to_vec())
        .ok()
        .map(|mut params| {
            params.distinguished_name = DistinguishedName::new();
            params
        })
        .zip(KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).ok())
}
