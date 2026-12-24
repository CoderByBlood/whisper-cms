//! Calls to other people's services, made for plugins (specs/028-outbound-network). This crate is
//! the only code that opens a connection for a plugin: it looks a name up, checks the addresses, and
//! connects to one that it checked. It follows no redirect and keeps nothing between calls.

mod connect;
mod exchange;
mod lookup;
mod proxy;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use application::configuration::OutboundProxy;
use application::extensions::outbound::{Ready, ServiceCaller};
use domain::service::{CallFailure, ServiceAnswer};
use rustls::ClientConfig;
use rustls::client::Resumption;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::Verifier;
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use crate::connect::{connect, encrypt};
use crate::exchange::exchange;
pub use crate::lookup::{Lookup, SystemLookup};
use crate::proxy::Proxy;

/// The most threads that wait for the system, such as to look a name up. There are no more calls at a
/// time than with 16 plugins, and 8 handlers that wait.
const WAITING: usize = 24;

/// What came of an attempt.
type Attempted = Result<ServiceAnswer, CallFailure>;

/// Calls services over the network, on a thread of its own.
#[derive(Debug)]
pub struct OutboundServices<L = SystemLookup> {
    /// Ends when this is dropped, and with it all that is under way. `None` if the system gives none.
    runtime: Option<Runtime>,
    client: Client<L>,
}

/// What every call needs.
#[derive(Clone, Debug)]
struct Client<L> {
    lookup: L,
    /// Encrypts, if the certificates that the system trusts can be read.
    encryption: Result<Encryption, String>,
    /// What others are reached through.
    proxy: Option<Proxy>,
}

/// How calls are encrypted.
#[derive(Clone)]
struct Encryption(TlsConnector);

impl std::fmt::Debug for Encryption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Encryption")
    }
}

impl OutboundServices {
    /// Services that prove their names with certificates that the operating system trusts, or one of
    /// `roots`, which are for tests. Those outside the own network are reached through `proxy`, if there is one.
    #[must_use]
    pub fn new(proxy: Option<&OutboundProxy>, roots: Vec<CertificateDer<'static>>) -> Self {
        Self::with_lookup(proxy, roots, SystemLookup)
    }
}

impl<L: Lookup> OutboundServices<L> {
    /// The same, which finds the addresses of names with `lookup`.
    #[must_use]
    pub fn with_lookup(
        proxy: Option<&OutboundProxy>,
        roots: Vec<CertificateDer<'static>>,
        lookup: L,
    ) -> Self {
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(WAITING)
            .thread_name("services")
            .enable_all()
            .build();
        let encryption = encryption(roots).map_err(|error| {
            format!(
                "warning: no service can be called over an encrypted connection: the certificates that \
                 the system trusts cannot be read: {error}\n  = help: install the certificates of \
                 public authorities, such as the package `ca-certificates`, and start the server \
                 again\n"
            )
        });
        Self {
            runtime: runtime.ok(),
            client: Client {
                lookup,
                encryption,
                proxy: proxy.map(Proxy::new),
            },
        }
    }

    /// What to tell the operator when no encrypted call can be made. Those end as [`CallFailure::BadCertificate`].
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.client.encryption.as_ref().err().map(String::as_str)
    }
}

impl<L> Drop for OutboundServices<L> {
    /// Does not wait for what is under way, such as a name that is looked up.
    fn drop(&mut self) {
        let _ = self.runtime.take().map(Runtime::shutdown_background);
    }
}

/// How to encrypt for a service, whose certificate the system or one of `roots` must vouch for. No
/// session is kept to be resumed.
fn encryption(roots: Vec<CertificateDer<'static>>) -> Result<Encryption, rustls::Error> {
    let provider = Arc::new(default_provider());
    let verifier = Verifier::new_with_extra_roots(roots, Arc::clone(&provider));
    let builder =
        ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions();
    let (builder, verifier) =
        builder.and_then(|builder| verifier.map(|verifier| (builder, verifier)))?;
    let mut config = builder
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config.resumption = Resumption::disabled();
    Ok(Encryption(TlsConnector::from(Arc::new(config))))
}

/// Gives what came of an attempt once, also when nobody makes it any more.
struct Done<F: FnOnce(Attempted)>(Option<F>);

impl<F: FnOnce(Attempted)> Done<F> {
    fn give(&mut self, result: Attempted) {
        let _ = self.0.take().map(|done| done(result));
    }
}

impl<F: FnOnce(Attempted)> Drop for Done<F> {
    fn drop(&mut self) {
        self.give(Err(CallFailure::BrokenOff));
    }
}

impl<L: Lookup> ServiceCaller for OutboundServices<L> {
    fn call(&self, ready: Ready, done: impl FnOnce(Attempted) + Send + 'static) {
        let mut done = Done(Some(done));
        let client = self.client.clone();
        let work = async move {
            let time = ready.time();
            let sent = Arc::new(AtomicBool::new(false));
            // In a task of its own, so that the time is over also while the system is asked whether a
            // certificate is right, which nothing can interrupt.
            let mut attempt = tokio::spawn(attempt(client, ready, Arc::clone(&sent)));
            let result = timeout(time, &mut attempt).await;
            attempt.abort();
            let sent = sent.load(Ordering::SeqCst);
            let late = |_| Ok(Err(CallFailure::TimedOut { sent }));
            let result = result.unwrap_or_else(late);
            done.give(result.unwrap_or(Err(CallFailure::BrokenOff)));
        };
        let _ = self.runtime.as_ref().map(|runtime| runtime.spawn(work));
    }
}

/// Makes the call of `ready`, and says in `sent` when something of it may have reached the service.
async fn attempt<L: Lookup>(client: Client<L>, ready: Ready, sent: Arc<AtomicBool>) -> Attempted {
    let grant = ready.grant();
    let host = grant.host();
    let connector = client.encryption.as_ref().ok();
    let connector = connector.map(|Encryption(connector)| connector);
    // What is in the own network is never asked of the proxy, and only that may be not encrypted.
    let proxy = client.proxy.as_ref().filter(|_| !grant.internal());
    if let Some(way) = proxy.and_then(|proxy| proxy.way(host)) {
        let connector = connector.ok_or(CallFailure::BadCertificate)?;
        let stream = way.open(&client.lookup, connector, host).await;
        // The proxy looked the name up, so nothing is sent before the other side has proved it.
        let stream = encrypt(connector, host.name(), stream).await;
        return exchange(stream, ready, &sent).await;
    }
    let stream = connect(&client.lookup, grant).await;
    if !grant.encrypted() {
        return exchange(stream, ready, &sent).await;
    }
    let connector = connector.ok_or(CallFailure::BadCertificate)?;
    let stream = encrypt(connector, host.name(), stream).await;
    exchange(stream, ready, &sent).await
}
