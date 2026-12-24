//! What the log says of a proxy that does not do its work (FR-034): in a binary of its own, as it captures the
//! telemetry of every thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io;
use std::net::{IpAddr, TcpListener};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use adapter_outbound::{Lookup, OutboundServices};
use application::configuration::{OutboundProxy, outbound_proxy};
use application::extensions::outbound::{ServiceCaller, ServiceKeys};
use domain::configuration::OutboundSettings;
use domain::secrets::SecretValue;
use domain::service::{
    CallFailure, Service, ServiceAnswer, ServiceGrant, ServiceHost, WrittenService,
};
use testkit::certificates::TestAuthority;
use testkit::conformance::service_caller;
use testkit::proxy::{Proxying, TestProxy};
use testkit::telemetry::capture_process;

type Attempted = Result<ServiceAnswer, CallFailure>;

/// Finds nothing.
#[derive(Clone, Debug)]
struct Nowhere;

impl Lookup for Nowhere {
    fn addresses(&self, _: String) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send {
        std::future::ready(Err(io::ErrorKind::NotFound.into()))
    }
}

/// The proxy that `HTTPS_PROXY` names with `address`.
fn proxy_at(address: &str) -> OutboundProxy {
    let variable = |name: &str| (name == "HTTPS_PROXY").then(|| address.into());
    let password = |_: &_| Ok(SecretValue::new(b"unused".to_vec()).unwrap());
    let (proxy, _) = outbound_proxy(&OutboundSettings::Variables, variable, password);
    proxy.unwrap()
}

/// What comes of a call of `client` that may take `seconds`.
fn call<L: Lookup>(client: &OutboundServices<L>, seconds: u8) -> Attempted {
    let service = Service::read(&WrittenService::default()).unwrap();
    let host = ServiceHost::parse("api.mail.example").unwrap();
    let grant = ServiceGrant::new(host, false, true, false).unwrap();
    let more = format!(r#""method":"GET","path":"/","seconds":{seconds}"#);
    let service = (&service, |_: &_| ServiceKeys::default());
    let ready = service_caller::ready(&grant, service, &more, b"").unwrap();
    let (sender, receiver) = mpsc::channel();
    client.call(ready, move |result| drop(sender.send(result)));
    receiver.recv_timeout(Duration::from_secs(20)).unwrap()
}

#[test]
fn the_log_says_once_when_a_proxy_begins_and_stops_to_refuse() {
    let captured = capture_process();
    let server = TestProxy::start(None).unwrap();
    server.ask_for("whisper", "hunter2-hunter2");
    let address = format!("http://whisper:hunter2-hunter2@{}", server.address());
    let client = OutboundServices::with_lookup(Some(&proxy_at(&address)), Vec::new(), Nowhere);
    let call = || call(&client, 2);
    // Leads to nobody, or to somebody who is no service: what matters here is the tunnel.
    server.lead("api.mail.example:443", server.address());

    server.change(Proxying::Refuse("403 Forbidden"));
    assert_eq!(call(), Err(CallFailure::NoProxy));
    assert_eq!(call(), Err(CallFailure::NoProxy));
    server.ask_for("whisper", "another");
    server.change(Proxying::Tunnel);
    assert_eq!(call(), Err(CallFailure::NoProxy));
    server.ask_for("whisper", "hunter2-hunter2");
    assert_ne!(call(), Err(CallFailure::NoProxy));
    assert_ne!(call(), Err(CallFailure::NoProxy));

    // Everything else that a proxy can do wrong.
    let certified = TestAuthority::new().unwrap();
    let certified = certified.valid(&["127.0.0.1"]).unwrap();
    let certified = TestProxy::start(Some(&certified)).unwrap();
    let ending = TcpListener::bind("127.0.0.1:0").unwrap();
    let ends = ending.local_addr().unwrap();
    thread::spawn(move || ending.incoming().for_each(drop));
    let silent = TestProxy::start(None).unwrap();
    silent.change(Proxying::Silent);
    let wrong = [
        (
            "socks5://127.0.0.1:1080".to_owned(),
            "its address or password cannot be used",
        ),
        (
            "http://proxy.example:3128".to_owned(),
            "it cannot be reached",
        ),
        (
            "https://proxy.example:3128".to_owned(),
            "it cannot be reached",
        ),
        (
            format!("https://{}", certified.address()),
            "its certificate does not prove its name",
        ),
        (format!("http://{ends}"), "it broke off"),
        (format!("http://{}", silent.address()), "it does not answer"),
    ];
    for (address, _) in &wrong {
        let client = OutboundServices::with_lookup(Some(&proxy_at(address)), Vec::new(), Nowhere);
        assert_eq!(
            self::call(&client, 15),
            Err(CallFailure::NoProxy),
            "{address}"
        );
    }

    let events = captured().events;
    let reasons: Vec<_> = events
        .iter()
        .filter_map(|one| one.fields.get("reason").map(String::as_str))
        .collect();
    assert_eq!(reasons[2..], wrong.each_ref().map(|(_, reason)| *reason));
    assert!(!format!("{events:?}").contains("hunter2"), "{events:?}");
    let ours = events
        .iter()
        .filter(|one| one.message.starts_with("the proxy"))
        .take(3);
    let ours: Vec<_> = ours
        .map(|one| {
            assert_eq!(one.fields["service"], "api.mail.example");
            assert_eq!(one.fields["proxy"], server.address().to_string());
            let reason = one.fields.get("reason").map(String::as_str);
            (one.message.as_str(), reason)
        })
        .collect();
    let refuses = "the proxy does not lead to a service";
    assert_eq!(
        ours,
        [
            (refuses, Some("it refuses with the status 403 Forbidden")),
            (refuses, Some("it asks for another user or password")),
            ("the proxy leads to a service again", None),
        ]
    );
}
