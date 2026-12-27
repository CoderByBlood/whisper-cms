//! The conformance suite of the `ServiceCaller` port.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use application::extensions::outbound::{
    Due, Origin, Ready, Reserved, ServiceCaller, ServiceKeys, ServiceTable,
};
use domain::policy::ExtensionId;
use domain::service::{
    CallFailure, Service, ServiceAnswer, ServiceCall, ServiceGrant, ServiceGrants, Services,
};

use super::verdict;
use crate::fakes::FakeOutbound;

/// The services that the suite calls.
#[derive(Clone, Debug)]
pub struct ServiceSamples {
    /// Answers 200 with the method, a space, the path, a line break, and the message.
    pub echo: ServiceGrant,
    /// Takes calls, and never answers.
    pub silent: ServiceGrant,
    /// Cannot be reached.
    pub nowhere: ServiceGrant,
    /// Has only addresses that its grant does not permit.
    pub forbidden: ServiceGrant,
}

/// The attempt of a call of the plugin `acme/caller` to the service of `grant`, with a head that has
/// `more`, such as `"method":"GET","path":"/"`, and `message`. `keys` are for that plugin and service,
/// which is declared as `service`. `None` if there is no such call, or it is refused.
#[must_use]
pub fn ready(
    grant: &ServiceGrant,
    (service, keys): (&Service, impl FnOnce(&ServiceTable) -> ServiceKeys),
    more: &str,
    message: &[u8],
) -> Option<Ready> {
    let host = grant.host();
    let head = format!(r#"{{"service":"{host}",{more}}}"#);
    let call = ServiceCall::parse(head.as_bytes(), message.to_vec()).ok();
    let plugin = ExtensionId::parse("acme/caller").ok();
    let services = Services::new([(host.clone(), service.clone())].into()).ok();
    let grants = ServiceGrants::new(vec![grant.clone()]).ok();
    let ((plugin, services), (grants, call)) = plugin.zip(services).zip(grants.zip(call))?;
    let table = ServiceTable::new([(plugin.clone(), services, grants)]);
    let outbound = FakeOutbound::new(&table, &keys(&table));
    let now = Instant::now();
    let reserved = outbound.reserve(&plugin, Origin::first(false), 0, call, now);
    let _ = reserved.map(Reserved::commit);
    match outbound.due(now) {
        Due::Attempt(ready) => Some(ready),
        _ => None,
    }
}

/// What came of an attempt, how long it took, and whether nothing came after it.
type Came = (Result<ServiceAnswer, CallFailure>, Duration, bool);

/// Lets `caller` make the attempt of a call to the service of `grant`, as [`ready`] makes it.
fn attempt(
    caller: &impl ServiceCaller,
    grant: &ServiceGrant,
    more: &str,
    message: &[u8],
) -> Option<Came> {
    let none = |_: &ServiceTable| ServiceKeys::default();
    let ready = ready(grant, (&Service::default(), none), more, message);
    let (sender, receiver) = mpsc::channel();
    let began = Instant::now();
    let _ = ready.map(|ready| caller.call(ready, move |result| drop(sender.send(result))));
    let result = receiver.recv_timeout(Duration::from_secs(10)).ok();
    result.map(|result| {
        let took = began.elapsed();
        let once = receiver.recv_timeout(Duration::from_secs(10)).is_err();
        (result, took, once)
    })
}

/// Checks that `caller` makes calls to `services`.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(caller: &impl ServiceCaller, services: &ServiceSamples) -> Result<(), String> {
    let answers = |more: &str, message: &[u8], expected: &[u8]| {
        let came = attempt(caller, &services.echo, more, message);
        came.is_some_and(|(result, _, once)| {
            let right =
                |answer: &ServiceAnswer| answer.status() == 200 && answer.content() == expected;
            once && result.as_ref().is_ok_and(right)
        })
    };
    let fails = |grant, right: fn(CallFailure) -> bool| {
        let came = attempt(
            caller,
            grant,
            r#""method":"GET","path":"/","seconds":1"#,
            b"",
        );
        came.is_some_and(|(result, took, _)| {
            result.is_err_and(right) && took < Duration::from_secs(3)
        })
    };
    verdict(
        "ServiceCaller",
        [
            (
                answers(
                    r#""method":"POST","path":"/v1?a=b""#,
                    b"\0\xff",
                    b"POST /v1?a=b\n\0\xff",
                ),
                "a service must get the call, and its answer must come once",
            ),
            (
                answers(r#""method":"GET","path":"/""#, b"", b"GET /\n"),
                "a call without a message must be made",
            ),
            (
                fails(&services.silent, |failure| {
                    matches!(failure, CallFailure::TimedOut { .. })
                }),
                "a call must end when its time is over",
            ),
            (
                fails(&services.nowhere, |failure| {
                    matches!(failure, CallFailure::NotFound | CallFailure::NoConnection)
                }),
                "a service that cannot be reached must be told of",
            ),
            (
                fails(&services.forbidden, |failure| {
                    failure == CallFailure::NotPermitted
                }),
                "an address that is not permitted may not be called",
            ),
        ],
    )
}
