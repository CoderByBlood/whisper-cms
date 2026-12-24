//! From the name of a service to a connection that nobody else can read (research R5, R6).

use std::future::poll_fn;
use std::net::IpAddr;
use std::pin::pin;
use std::time::Duration;

use domain::service::{CallFailure, HostName, ServiceGrant};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::task::block_in_place;
use tokio::time::{Instant, timeout_at};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::lookup::Lookup;

/// How long it may take until somebody answers.
const CONNECTING: Duration = Duration::from_secs(5);

/// The most addresses that are tried.
const TRIED: usize = 4;

/// Connects to the service of `grant`, at one of the addresses that it permits.
pub(crate) async fn connect(
    lookup: &impl Lookup,
    grant: &ServiceGrant,
) -> Result<TcpStream, CallFailure> {
    let host = grant.host();
    reach(lookup, (host.name(), host.port()), |address| {
        grant.permits(address)
    })
    .await
}

/// Connects to `host` and its port, at one of the addresses that are `permitted`. The address that was
/// checked is the one that is connected to; nothing looks the name up again.
pub(crate) async fn reach(
    lookup: &impl Lookup,
    (host, port): (HostName<'_>, u16),
    permitted: impl Fn(IpAddr) -> bool,
) -> Result<TcpStream, CallFailure> {
    let until = Instant::now() + CONNECTING;
    let mut addresses = match host {
        HostName::Address(address) => vec![address],
        HostName::Name(name) => find(lookup, name, until).await?,
    };
    addresses.retain(|address| permitted(*address));
    addresses.truncate(TRIED);
    let mut left = u32::try_from(addresses.len()).unwrap_or(u32::MAX);
    if left == 0 {
        return Err(CallFailure::NotPermitted);
    }
    for address in addresses {
        // What is left of the time, shared equally by the addresses that are left.
        let now = Instant::now();
        let share = until.saturating_duration_since(now) / left;
        left -= 1;
        let connecting = TcpStream::connect((address, port));
        if let Ok(Ok(stream)) = timeout_at(now + share, connecting).await {
            // A call is sent at once, and not when more of it is there.
            let _ = stream.set_nodelay(true);
            return Ok(stream);
        }
    }
    Err(CallFailure::NoConnection)
}

/// The addresses that `name` leads to, of which there is at least one.
async fn find(
    lookup: &impl Lookup,
    name: &str,
    until: Instant,
) -> Result<Vec<IpAddr>, CallFailure> {
    let found = timeout_at(until, lookup.addresses(name.to_owned())).await;
    let found = found.ok().and_then(Result::ok).unwrap_or_default();
    if found.is_empty() {
        Err(CallFailure::NotFound)
    } else {
        Ok(found)
    }
}

/// Encrypts `stream`, if it was opened, for `host`, which has to prove its name first. Whatever goes wrong
/// here, nothing of the call was sent.
pub(crate) async fn encrypt<S: AsyncRead + AsyncWrite + Unpin>(
    connector: &TlsConnector,
    host: HostName<'_>,
    stream: Result<S, CallFailure>,
) -> Result<TlsStream<S>, CallFailure> {
    let name = match host {
        HostName::Address(address) => Ok(ServerName::from(address)),
        HostName::Name(name) => ServerName::try_from(name.to_owned()),
    };
    let name = name.or(Err(CallFailure::BadCertificate));
    let (name, stream) = stream.and_then(|stream| name.map(|name| (name, stream)))?;
    let mut shaking = pin!(connector.connect(name, stream));
    // The system may ask others whether a certificate is right, and meanwhile other calls go on.
    let shaken = poll_fn(|context| block_in_place(|| shaking.as_mut().poll(context)));
    shaken.await.map_err(|_| CallFailure::BadCertificate)
}
