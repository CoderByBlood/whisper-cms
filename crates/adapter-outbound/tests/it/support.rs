//! Services at names that only tests know, and calls to them.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::future::ready;
use std::io::{self, ErrorKind};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use adapter_outbound::{Lookup, OutboundServices};
use application::configuration::{OutboundProxy, outbound_proxy};
use application::extensions::outbound::{Ready, ServiceCaller, ServiceKeys, take_keys};
use domain::configuration::OutboundSettings;
use domain::secrets::SecretValue;
use domain::service::{
    CallFailure, Service, ServiceAnswer, ServiceGrant, ServiceHost, WrittenKey, WrittenService,
};
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use testkit::certificates::TestAuthority;
use testkit::conformance::service_caller;

/// What came of an attempt.
pub type Attempted = Result<ServiceAnswer, CallFailure>;

/// Knows what tests tell it, and keeps what it was asked.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The addresses of each name, for one lookup after the other; the last ones hold on.
    pub known: BTreeMap<&'static str, Vec<Vec<IpAddr>>>,
    pub asked: Arc<Mutex<Vec<String>>>,
}

impl Names {
    /// Names that all lead to this machine.
    pub fn here(names: &[&'static str]) -> Self {
        let here = vec![vec![IpAddr::from([127, 0, 0, 1])]];
        Self {
            known: names.iter().map(|name| (*name, here.clone())).collect(),
            ..Self::default()
        }
    }
}

impl Lookup for Names {
    fn addresses(&self, name: String) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send {
        let mut asked = self.asked.lock().unwrap();
        let before = asked.iter().filter(|one| **one == name).count();
        let known = self.known.get(name.as_str());
        let known = known.and_then(|all| all.get(before).or_else(|| all.last()));
        asked.push(name);
        ready(known.cloned().ok_or_else(|| ErrorKind::NotFound.into()))
    }
}

pub fn grant(host: &str, internal: bool, encrypted: bool) -> ServiceGrant {
    let host = ServiceHost::parse(host).unwrap();
    ServiceGrant::new(host, internal, encrypted, false).unwrap()
}

/// A client that trusts `authority`, and finds `names`.
pub fn client(authority: &TestAuthority, names: Names) -> OutboundServices<Names> {
    client_through(None, authority, names)
}

/// The same, which reaches others through `proxy`.
pub fn client_through(
    proxy: Option<&OutboundProxy>,
    authority: &TestAuthority,
    names: Names,
) -> OutboundServices<Names> {
    let root = CertificateDer::from_pem_slice(authority.pem().as_bytes()).unwrap();
    let client = OutboundServices::with_lookup(proxy, vec![root], names);
    assert_eq!(client.problem(), None);
    client
}

/// A call to the service of `grant`, with a key if there is one.
pub fn attempt(
    grant: &ServiceGrant,
    key: Option<(WrittenKey<'_>, &str)>,
    more: &str,
    message: &[u8],
) -> Ready {
    let written = WrittenService {
        key: key.map(|(written, _)| written),
        ..WrittenService::default()
    };
    let service = Service::read(&written).unwrap();
    let keys = |table: &_| {
        key.map_or_else(ServiceKeys::default, |(_, secret)| {
            let read = |_: &_| Ok(SecretValue::new(secret.as_bytes().to_vec()).unwrap());
            take_keys(table, read).0
        })
    };
    service_caller::ready(grant, (&service, keys), more, message).unwrap()
}

/// What `client` gets for `ready`.
pub fn result(client: &impl ServiceCaller, ready: Ready) -> Attempted {
    let (sender, receiver) = mpsc::channel();
    client.call(ready, move |result| drop(sender.send(result)));
    receiver.recv_timeout(Duration::from_secs(40)).unwrap()
}

/// The proxy at `address`, as `HTTPS_PROXY` names it, and `direct`, as `NO_PROXY` does.
pub fn proxy(address: &str, direct: &str) -> OutboundProxy {
    let variable = |name: &str| match name {
        "HTTPS_PROXY" => Some(address.into()),
        "NO_PROXY" => Some(direct.into()),
        _ => None,
    };
    let password = |_: &_| Ok(SecretValue::new(b"unused".to_vec()).unwrap());
    outbound_proxy(&OutboundSettings::Variables, variable, password)
        .0
        .unwrap()
}
