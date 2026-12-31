//! Plugins that call services, the services, and sites with both, for the process tests of
//! specs/028-outbound-network.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;
use std::thread;
use std::time::Duration;

use domain::extension::{Capability, EventName, Need};
use testkit::packages::Package;
use testkit::packages::services::{self, Calling};
use testkit::service::{Answering, Received, TestService};

use crate::extensions::acme;

/// The number of `response.sent`.
pub const SENT: i32 = EventName::ResponseSent.number();

/// A service that gives `answers`, one after the other, and its host as a manifest writes it. It is on
/// this machine and does not encrypt, so it must be granted as internal.
pub fn service(answers: Vec<Answering>) -> (TestService, String) {
    let service = TestService::start(answers, None).unwrap();
    let host = service.address().to_string();
    #[cfg(unix)]
    if let Some(machine) = crate::machine::Machine::reference() {
        machine.reach(service.address().port());
    }
    (service, host)
}

/// The head of a call to `host` with `more`, such as `"note":"17"`.
pub fn head(host: &str, method: &str, path: &str, more: &str) -> String {
    let comma = if more.is_empty() { "" } else { "," };
    format!(r#"{{"service":"{host}","method":"{method}","path":"{path}"{comma}{more}}}"#)
}

/// The table of the service at `host`, with `more` lines.
pub fn declared(host: &str, more: &str) -> String {
    format!("[services.\"{host}\"]\n{more}\n")
}

/// The plugin `id` that does what `calling` says, with `tables` for its services and endpoints. Signed.
pub fn plugin(id: &str, tables: &str, calling: &Calling<'_>) -> Package {
    unsigned(id, tables, calling).signed(&acme()).unwrap()
}

/// The same, not signed.
pub fn unsigned(id: &str, tables: &str, calling: &Calling<'_>) -> Package {
    let numbers: BTreeSet<_> = calling.at_events.iter().map(|(event, _)| *event).collect();
    let events = EventName::ALL.iter();
    let events = events.filter(|event| numbers.contains(&event.number()));
    let events: Vec<_> = events.map(|event| event.as_str()).collect();
    let mut plugin = Package::plugin(id, "1.0.0")
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::CallServices, Need::Optional);
    if !events.is_empty() {
        plugin = plugin
            .subscribing(&events)
            .requesting(Capability::ObserveRequests, Need::Optional);
    }
    if calling.at_endpoints.is_some() {
        plugin = plugin.requesting(Capability::ServeEndpoints, Need::Optional);
    }
    if tables.contains("wait = true") {
        plugin = plugin.requesting(Capability::WaitForServices, Need::Optional);
    }
    // Subscribing gives it a module that handles events, which this replaces.
    plugin
        .with("module.wasm", &services::calling(calling))
        .stating(tables)
}

/// The first `count` calls that `service` got, once they are there.
pub fn received(service: &TestService, count: usize) -> Vec<Received> {
    for _ in 0..400 {
        let received = service.received();
        if received.len() >= count {
            return received;
        }
        thread::sleep(Duration::from_millis(25));
    }
    service.received()
}
