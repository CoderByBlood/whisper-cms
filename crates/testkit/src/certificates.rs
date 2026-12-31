//! An authority that gives certificates to tests, and what clients need to trust it.

use std::sync::Arc;
use std::time::Duration;

use domain::certificate::CertificatePair;
use domain::secrets::SecretValue;
use jiff::Timestamp;
use rcgen::{
    BasicConstraints, CertificateParams, CertificateSigningRequestParams, DnType,
    ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, PKCS_ECDSA_P256_SHA256, PKCS_RSA_SHA256,
    SanType, date_time_ymd, string::Ia5String,
};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls::{ClientConfig, RootCertStore, SupportedProtocolVersion};

/// The name of the authority, which its certificates have as their issuer.
pub const ISSUER: &str = "WhisperCMS test authority";

/// The kind of a certificate's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// ECDSA on the curve P-256.
    Ecdsa,
    /// RSA with 2,048 bits.
    Rsa,
}

/// An authority that no one outside a test trusts.
#[derive(Debug)]
pub struct TestAuthority {
    pem: String,
    issuer: Issuer<'static, KeyPair>,
}

impl TestAuthority {
    /// A new authority; `None` when the system gives no keys.
    #[must_use]
    pub fn new() -> Option<Self> {
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, ISSUER);
        KeyPair::generate().ok().and_then(|key| {
            params.self_signed(&key).ok().map(|certificate| Self {
                pem: certificate.pem(),
                issuer: Issuer::new(params, key),
            })
        })
    }

    /// Its own certificate in PEM.
    #[must_use]
    pub fn pem(&self) -> &str {
        &self.pem
    }

    /// A certificate for `names`, which may be host names, with `*` too, IP addresses, and e-mail
    /// addresses, with this
    /// `validity`, its begin and its end, and a key of `kind`; `None` when a part of it is not valid.
    #[must_use]
    pub fn certificate(
        &self,
        names: &[&str],
        validity: (Timestamp, Timestamp),
        kind: KeyKind,
    ) -> Option<CertificatePair> {
        let algorithm = match kind {
            KeyKind::Ecdsa => &PKCS_ECDSA_P256_SHA256,
            KeyKind::Rsa => &PKCS_RSA_SHA256,
        };
        KeyPair::generate_for(algorithm).ok().and_then(|key| {
            let names = names.iter().map(|name| (*name).to_owned());
            let (people, hosts): (Vec<String>, Vec<_>) = names.partition(|name| name.contains('@'));
            let people = people.into_iter().map(Ia5String::try_from);
            CertificateParams::new(hosts)
                .ok()
                .and_then(|mut params| {
                    params
                        .subject_alt_names
                        .extend(people.flatten().map(SanType::Rfc822Name));
                    limit(&mut params, validity);
                    params.signed_by(&key, &self.issuer).ok()
                })
                .and_then(|certificate| {
                    let chain = format!("{}{}", certificate.pem(), self.pem);
                    SecretValue::new(key.serialize_pem().into_bytes())
                        .and_then(|key| CertificatePair::new(chain, key))
                        .ok()
                })
        })
    }

    /// A certificate in PEM, with this authority's own after it, for the `request` of a server, with this
    /// `validity`; `None` when it is no request.
    #[must_use]
    pub fn sign(&self, request: &[u8], validity: (Timestamp, Timestamp)) -> Option<String> {
        CertificateSigningRequestParams::from_der(&request.to_vec().into())
            .ok()
            .and_then(|mut request| {
                limit(&mut request.params, validity);
                request.signed_by(&self.issuer).ok()
            })
            .map(|certificate| format!("{}{}", certificate.pem(), self.pem))
    }

    /// A certificate for `names` that is valid today and for 89 days more.
    #[must_use]
    pub fn valid(&self, names: &[&str]) -> Option<CertificatePair> {
        let day = Duration::from_hours(24);
        let now = Timestamp::now();
        now.checked_sub(day)
            .ok()
            .zip(now.checked_add(day * 89).ok())
            .and_then(|validity| self.certificate(names, validity, KeyKind::Ecdsa))
    }

    /// How a client that trusts this authority encrypts: with one of `versions`, speaking one of
    /// `protocols`. `None` when it cannot.
    #[must_use]
    pub fn client(
        &self,
        versions: &[&'static SupportedProtocolVersion],
        protocols: &[&str],
    ) -> Option<Arc<ClientConfig>> {
        trusting(&self.pem, versions, protocols)
    }
}

/// How a client that trusts only the authority whose certificate is `pem` encrypts: with one of `versions`,
/// speaking one of `protocols`. `None` when it cannot.
#[must_use]
pub fn trusting(
    pem: &str,
    versions: &[&'static SupportedProtocolVersion],
    protocols: &[&str],
) -> Option<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    CertificateDer::from_pem_slice(pem.as_bytes())
        .ok()
        .and_then(|root| roots.add(root).ok())
        .and_then(|()| {
            ClientConfig::builder_with_provider(Arc::new(default_provider()))
                .with_protocol_versions(versions)
                .ok()
        })
        .map(|builder| {
            let mut config = builder.with_root_certificates(roots).with_no_client_auth();
            config.alpn_protocols = protocols
                .iter()
                .map(|protocol| protocol.as_bytes().to_vec())
                .collect();
            Arc::new(config)
        })
}

/// Makes a certificate valid from `begin` to `end`, in whole seconds, and from 1970 on.
fn limit(params: &mut CertificateParams, (begin, end): (Timestamp, Timestamp)) {
    let moment = |time: Timestamp| {
        let seconds = u64::try_from(time.as_second()).unwrap_or_default();
        date_time_ymd(1970, 1, 1) + Duration::from_secs(seconds)
    };
    params.not_before = moment(begin);
    params.not_after = moment(end);
    params.use_authority_key_identifier_extension = true;
    // As every certificate of a server says, which some systems demand.
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
}
