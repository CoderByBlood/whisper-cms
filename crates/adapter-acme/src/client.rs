//! How the authority is reached: directly, or through the proxy of the server (specs/028-outbound-network
//! research R5a; FR-035). The proxy is asked for a tunnel, and sees nothing of what is said.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use application::certificates::AuthorityError;
use application::configuration::OutboundProxy;
use domain::secrets::SecretValue;
use hyper::Uri;
use hyper_rustls::HttpsConnectorBuilder;
use hyper_rustls::builderstates::WantsSchemes;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::connect::proxy::Tunnel;
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use hyper_util::rt::TokioExecutor;
use instant_acme::{Account, AccountBuilder};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls::{ClientConfig, RootCertStore};

/// How long the proxy may take to accept a connection.
const CONNECTING: Duration = Duration::from_secs(5);

/// What stands for a proxy whose address cannot be used, so that the hosts that go around it are found.
const UNUSABLE: &str = "http://unusable.invalid:1";

/// The way to the authority.
#[derive(Clone, Debug)]
pub(crate) enum Way {
    Direct,
    Through(Intercept),
    /// There is a proxy that cannot be asked, and nothing goes around it.
    Closed,
}

impl Way {
    /// The way to the authority at `address`, on a server with `proxy`.
    pub(crate) fn new(address: &str, proxy: Option<&OutboundProxy>) -> Self {
        let Some(proxy) = proxy else {
            return Self::Direct;
        };
        let known = proxy.address().map(SecretValue::expose);
        let known = known.and_then(|known| str::from_utf8(known).ok());
        let matcher = Matcher::builder()
            .https(known.unwrap_or(UNUSABLE))
            .no(proxy.direct())
            .build();
        let uri: Option<Uri> = address.parse().ok();
        match uri.and_then(|uri| matcher.intercept(&uri)) {
            None => Self::Direct,
            Some(_) if known.is_none() => Self::Closed,
            Some(through) => Self::Through(through),
        }
    }

    /// Begins to speak with the authority, whose certificate is signed with `root`, or by one that
    /// everyone trusts.
    pub(crate) fn builder(&self, root: Option<&Path>) -> Result<AccountBuilder, AuthorityError> {
        match self {
            Self::Direct => root
                .map_or_else(Account::builder, Account::builder_with_root)
                .map_err(|error| AuthorityError::Invalid {
                    reason: format!("its root certificate cannot be used: {error}"),
                }),
            Self::Through(proxy) => through(proxy, root),
            Self::Closed => Err(AuthorityError::Proxy {
                reason: "its address or password cannot be used".to_owned(),
            }),
        }
    }
}

/// What a connector has when it is known which certificates it trusts.
type Trusting = HttpsConnectorBuilder<WantsSchemes>;

/// Trusts the certificates that the operating system does.
fn everyone() -> Option<Trusting> {
    let builder = HttpsConnectorBuilder::new();
    let builder = builder.with_provider_and_platform_verifier(default_provider());
    builder.ok()
}

/// Trusts only what the certificate in the file `root` has signed.
fn only(root: &Path) -> Option<Trusting> {
    let mut roots = RootCertStore::empty();
    let root = CertificateDer::from_pem_file(root).ok();
    let known = root.and_then(|root| roots.add(root).ok());
    let builder = ClientConfig::builder_with_provider(Arc::new(default_provider()));
    let builder = builder.with_safe_default_protocol_versions().ok();
    known.and(builder).map(|builder| {
        let config = builder.with_root_certificates(roots).with_no_client_auth();
        HttpsConnectorBuilder::new().with_tls_config(config)
    })
}

/// The way through `proxy`, whose own certificate, if it has one, everyone trusts.
fn through(proxy: &Intercept, root: Option<&Path>) -> Result<AccountBuilder, AuthorityError> {
    let mut plain = HttpConnector::new();
    // Also takes the addresses that are to be encrypted.
    plain.enforce_http(false);
    plain.set_connect_timeout(Some(CONNECTING));
    let both = everyone().zip(root.map_or_else(everyone, only));
    let client = both.map(|(to_proxy, to_authority)| {
        let to_proxy = to_proxy
            .https_or_http()
            .enable_http1()
            .wrap_connector(plain);
        let mut tunnel = Tunnel::new(proxy.uri().clone(), to_proxy);
        if let Some(password) = proxy.basic_auth() {
            tunnel = tunnel.with_auth(password.clone());
        }
        let connector = to_authority.https_only().enable_http1();
        Client::builder(TokioExecutor::new()).build(connector.wrap_connector(tunnel))
    });
    client
        .map(|client| Account::builder_with_http(Box::new(client)))
        .ok_or(AuthorityError::Invalid {
            reason: "its root certificate, or those that the system trusts, cannot be used"
                .to_owned(),
        })
}
