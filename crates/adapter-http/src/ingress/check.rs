//! What is checked of a request itself, in this order: its host, the headers it may have once, the
//! length of its address, its stated body, and its method, or the endpoint that it is for (specs/027-plugin-endpoints
//! research R4) (specs/019-ingress-controller research R2
//! and R3). `hyper` has checked its head before.

use std::net::Ipv6Addr;

use domain::address::{HEALTH_ADDRESS, ServersOwn, servers_own};
use domain::endpoint::{EndpointTable, Lookup};
use domain::serving_way::{HostRole, SiteHosts};
use hyper::body::Body;
use hyper::header::{
    ACCESS_CONTROL_REQUEST_METHOD, HOST, HeaderName, HeaderValue, IF_RANGE, ORIGIN, RANGE,
};
use hyper::http::uri::Authority;
use hyper::{Method, Request, Version};

use super::{Goal, Refusal, Way};
use crate::notice::Receiving;
use crate::server::Port;

/// The headers that decide an answer and that a request may have once.
const ONCE: [HeaderName; 4] = [ORIGIN, RANGE, IF_RANGE, ACCESS_CONTROL_REQUEST_METHOD];

/// The most headers of a request, which `hyper` checks for HTTP/1.1 only.
const HEADERS: usize = 100;

/// What a request is checked against.
pub(super) struct Against<'a, 'e> {
    /// The longest address, in bytes.
    pub(super) address_bytes: usize,
    /// The largest stated body, in bytes.
    pub(super) body_bytes: u64,
    /// Where it came to.
    pub(super) port: &'a Port,
    /// The hosts of the site.
    pub(super) hosts: &'a SiteHosts,
    /// The endpoints that there are.
    pub(super) endpoints: &'e EndpointTable,
    /// What takes notices, if any are taken.
    pub(super) receiving: Option<&'e Receiving>,
}

/// The first fault of `request`, which asks in this `way`, when it is held `against` the limits. Gives
/// what the host is to the site, where that matters, and who answers.
pub(super) fn check<'e, B: Body>(
    request: &Request<B>,
    way: Way,
    against: &Against<'_, 'e>,
) -> Result<(HostRole, Goal<'e>), Refusal> {
    let headers = request.headers();
    let http2 = request.version() == Version::HTTP_2;
    if http2 && headers.len() > HEADERS {
        return Err(Refusal::TooManyHeaders);
    }
    let hosts = match against.port {
        Port::Encrypted { .. } => Some(against.hosts),
        Port::Plain { .. } | Port::Redirect { .. } => None,
    };
    let host = host(request)?;
    let role = hosts.map_or(HostRole::Site, |hosts| {
        host.map_or(HostRole::Unknown, |host| hosts.role(host.host()))
    });
    let serves = !matches!(against.port, Port::Redirect { .. });
    let path = request.uri().path();
    let own = servers_own(path).filter(|own| serves && *own != ServersOwn::Health);
    // A notice has a limit of its own.
    let notice = against
        .receiving
        .filter(|_| own == Some(ServersOwn::Notice));
    if ONCE
        .iter()
        .any(|name| headers.get_all(name).iter().nth(1).is_some())
    {
        Err(Refusal::RepeatedHeader)
    } else if role == HostRole::Unknown && path != HEALTH_ADDRESS {
        Err(Refusal::Misdirected)
    } else if address_length(request) > against.address_bytes {
        Err(Refusal::AddressTooLong)
    } else if notice.is_none() && request.body().size_hint().lower() > against.body_bytes {
        Err(Refusal::BodyTooLarge)
    } else if serves && asks_in_advance(request) {
        Err(Refusal::Preflight)
    } else if let Some(receiving) = notice {
        if request.method() == Method::POST {
            Ok((role, Goal::Notice(receiving)))
        } else {
            Err(Refusal::OtherMethod("POST".to_owned()))
        }
    } else if own.is_some() {
        match against.endpoints.find(path, request.method().as_str()) {
            Lookup::Found(found) => Ok((role, Goal::Endpoint(found))),
            Lookup::OtherMethods(methods) => Err(Refusal::OtherMethod(methods.join(", "))),
            Lookup::Nothing => Err(Refusal::Nothing),
        }
    } else if way == Way::Other {
        Err(Refusal::BadMethod)
    } else {
        Ok((role, Goal::Site))
    }
}

/// The one host that `request` names, in a valid form, in its `Host` header, in its address, or in
/// both. HTTP/1.0 may name none. That of the address holds, and over HTTP/2 the other must be the same.
fn host<B>(request: &Request<B>) -> Result<Option<Authority>, Refusal> {
    let mut stated = request.headers().get_all(HOST).iter();
    let (first, second) = (stated.next(), stated.next());
    let header = first.map(parsed);
    let address = request.uri().authority().map(|authority| {
        // It was read as one, but may hold what no host does.
        Some(authority.clone()).filter(is_host)
    });
    match (header, address) {
        _ if second.is_some() => Err(Refusal::BadHost),
        (Some(Some(header)), Some(Some(address)))
            if request.version() != Version::HTTP_2 || same(&header, &address) =>
        {
            Ok(Some(address))
        }
        (Some(Some(host)), None) | (None, Some(Some(host))) => Ok(Some(host)),
        (None, None) if request.version() == Version::HTTP_10 => Ok(None),
        _ => Err(Refusal::BadHost),
    }
}

/// The host in `value`, with or without a port.
fn parsed(value: &HeaderValue) -> Option<Authority> {
    Authority::try_from(value.as_bytes()).ok().filter(is_host)
}

/// Whether two hosts are the same one, with the same port, of which HTTPS has a usual one.
fn same(one: &Authority, other: &Authority) -> bool {
    let port = |host: &Authority| host.port_u16().unwrap_or(443);
    one.host().eq_ignore_ascii_case(other.host()) && port(one) == port(other)
}

/// Whether `authority` is a host, with or without a port.
fn is_host(authority: &Authority) -> bool {
    let host = authority.host();
    let after = authority.as_str().strip_prefix(host);
    let port = after.map(|after| after.strip_prefix(':').unwrap_or(after));
    let literal = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    !host.is_empty()
        // Also refuses a user name, which is before the host.
        && port.is_some_and(|port| port.is_empty() || is_port(port))
        && literal.is_none_or(|literal| literal.parse::<Ipv6Addr>().is_ok())
}

/// Whether `text` is the number of a port.
fn is_port(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit()) && text.parse::<u16>().is_ok()
}

/// The length of the address asked for, with its query.
fn address_length<B>(request: &Request<B>) -> usize {
    let query = request
        .uri()
        .query()
        .map_or(0, |query| query.len().saturating_add(1));
    request.uri().path().len().saturating_add(query)
}

/// Whether a browser asks, before a script of another website may, what that script may do.
fn asks_in_advance<B>(request: &Request<B>) -> bool {
    let has = |name| request.headers().contains_key(name);
    request.method() == Method::OPTIONS && has(ORIGIN) && has(ACCESS_CONTROL_REQUEST_METHOD)
}
