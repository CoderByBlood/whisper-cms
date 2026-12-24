//! The way through the proxy of the server (specs/028-outbound-network research R5a). The proxy is asked for a
//! tunnel to a service, looks the name up itself, and sees nothing of what goes through.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use application::configuration::OutboundProxy;
use domain::secrets::SecretValue;
use domain::service::{CallFailure, HostName, ServiceHost};
use http_body_util::Full;
use hyper::client::conn::http1::Builder;
use hyper::header::{HOST, PROXY_AUTHORIZATION};
use hyper::upgrade::{self, Upgraded};
use hyper::{Method, Request, StatusCode, Uri};
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use crate::connect::{encrypt, reach};
use crate::exchange::begin;
use crate::lookup::Lookup;

/// How long the proxy may take to open a tunnel, for which it has to reach the service.
const OPENING: Duration = Duration::from_secs(10);

/// What stands for a proxy whose address cannot be used, so that the hosts that go around it are found.
const UNUSABLE: &str = "http://unusable.invalid:1";

/// Why the proxy opened no tunnel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    /// Its address cannot be used. The operator was told so at the start.
    Unusable,
    /// Nobody answers at its address.
    NotReached,
    /// It cannot prove its own name.
    Unproved,
    /// It ends the connection, or does not speak HTTP.
    BrokenOff,
    /// It does not answer in time.
    Silent,
    /// It asks for a user and password, or for others.
    Password,
    /// It refuses with this status.
    Refused(StatusCode),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unusable => "its address or password cannot be used",
            Self::NotReached => "it cannot be reached",
            Self::Unproved => "its certificate does not prove its name",
            Self::BrokenOff => "it broke off",
            Self::Silent => "it does not answer",
            Self::Password => "it asks for another user or password",
            Self::Refused(status) => return write!(f, "it refuses with the status {status}"),
        })
    }
}

/// The proxy of the server.
#[derive(Clone, Debug)]
pub(crate) struct Proxy(Arc<Known>);

/// What is known of the proxy.
#[derive(Debug)]
struct Known {
    matcher: Matcher,
    /// Its host and port, for people.
    host: Option<String>,
    usable: bool,
    /// Why it opened no tunnel to a service the last time.
    failing: Mutex<BTreeMap<ServiceHost, Refusal>>,
}

/// The way to a service through the proxy.
pub(crate) struct Way<'a> {
    proxy: &'a Known,
    to: Intercept,
}

impl Proxy {
    /// The proxy that `settings` describe.
    pub(crate) fn new(settings: &OutboundProxy) -> Self {
        let address = settings.address().map(SecretValue::expose);
        let address = address.and_then(|address| str::from_utf8(address).ok());
        let matcher = Matcher::builder()
            .https(address.unwrap_or(UNUSABLE))
            .no(settings.direct());
        Self(Arc::new(Known {
            matcher: matcher.build(),
            host: settings.host().map(ToOwned::to_owned),
            usable: address.is_some(),
            failing: Mutex::default(),
        }))
    }

    /// The way to `host`, unless it is reached directly.
    pub(crate) fn way(&self, host: &ServiceHost) -> Option<Way<'_>> {
        let uri = format!("https://{}/", authority(host)).parse().ok();
        let to = uri.and_then(|uri| self.0.matcher.intercept(&uri))?;
        Some(Way { proxy: &self.0, to })
    }
}

/// `host` with its port, also when that is the usual one.
fn authority(host: &ServiceHost) -> String {
    if host.port() == 443 {
        format!("{host}:443")
    } else {
        host.as_str().to_owned()
    }
}

impl Way<'_> {
    /// Opens a tunnel to `host`. The log says when the proxy begins to refuse, and when it stops.
    pub(crate) async fn open(
        &self,
        lookup: &impl Lookup,
        connector: &TlsConnector,
        host: &ServiceHost,
    ) -> Result<TokioIo<Upgraded>, CallFailure> {
        let opened = if self.proxy.usable {
            let opening = timeout(OPENING, self.ask(lookup, connector, host)).await;
            opening.unwrap_or(Err(Refusal::Silent))
        } else {
            Err(Refusal::Unusable)
        };
        self.note(host, opened.as_ref().err().copied());
        opened.map_err(|_| CallFailure::NoProxy)
    }

    /// Reaches the proxy, and asks it for a tunnel to `host`.
    async fn ask(
        &self,
        lookup: &impl Lookup,
        connector: &TlsConnector,
        host: &ServiceHost,
    ) -> Result<TokioIo<Upgraded>, Refusal> {
        let uri = self.to.uri();
        let encrypted = uri.scheme_str() == Some("https");
        let (name, port) = place(uri, encrypted);
        let address = name.parse().ok();
        let name = address.map_or(HostName::Name(name), HostName::Address);
        let stream = reach(lookup, (name, port), |_| true).await;
        let stream = stream.or(Err(Refusal::NotReached));
        if encrypted {
            let stream = encrypt(connector, name, Ok(stream?)).await;
            self.tunnel(stream.or(Err(Refusal::Unproved)), host).await
        } else {
            self.tunnel(stream, host).await
        }
    }

    /// Asks for a tunnel to `host` over `stream`, which leads to the proxy if it was opened.
    async fn tunnel(
        &self,
        stream: Result<impl AsyncRead + AsyncWrite + Send + Unpin + 'static, Refusal>,
        host: &ServiceHost,
    ) -> Result<TokioIo<Upgraded>, Refusal> {
        let authority = authority(host);
        let mut request = Request::builder()
            .method(Method::CONNECT)
            .uri(&authority)
            .header(HOST, &authority);
        if let Some(password) = self.to.basic_auth() {
            request = request.header(PROXY_AUTHORIZATION, password);
        }
        let request = request.body(Full::default()).ok();
        let begun = begin(&Builder::new(), stream, request, Refusal::BrokenOff).await;
        let (mut sender, connection, request) = begun?;
        // Ends with this, when nobody waits for the proxy any more.
        let mut driving = JoinSet::new();
        driving.spawn(connection.with_upgrades());
        let answer = sender.send_request(request).await;
        let answer = answer.map_err(|_| Refusal::BrokenOff)?;
        match answer.status() {
            status if status.is_success() => {
                let opened = upgrade::on(answer).await;
                opened.map(TokioIo::new).map_err(|_| Refusal::BrokenOff)
            }
            StatusCode::PROXY_AUTHENTICATION_REQUIRED => Err(Refusal::Password),
            status => Err(Refusal::Refused(status)),
        }
    }

    /// Logs a change of what the proxy does for `host`.
    fn note(&self, host: &ServiceHost, refusal: Option<Refusal>) {
        let failing = self.proxy.failing.lock();
        let mut failing = failing.unwrap_or_else(PoisonError::into_inner);
        let before = match refusal {
            Some(refusal) => failing.insert(host.clone(), refusal),
            None => failing.remove(host),
        };
        let proxy = self.proxy.host.as_deref();
        match refusal {
            Some(refusal) if before != Some(refusal) => {
                tracing::warn!(proxy, service = %host, reason = %refusal, "the proxy does not lead to a service");
            }
            None if before.is_some() => {
                tracing::info!(proxy, service = %host, "the proxy leads to a service again");
            }
            _ => {}
        }
    }
}

/// The name and the port of the proxy at `uri`, which is reached `encrypted` or not.
fn place(uri: &Uri, encrypted: bool) -> (&str, u16) {
    let name = uri.host().unwrap_or_default();
    let name = name.trim_start_matches('[').trim_end_matches(']');
    let usual = if encrypted { 443 } else { 80 };
    (name, uri.port_u16().unwrap_or(usual))
}
