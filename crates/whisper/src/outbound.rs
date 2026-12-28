//! Calls to other people's services, made for the plugins of the site that is served
//! (specs/028-outbound-network research R4, R9, R12).

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use adapter_outbound::OutboundServices;
use adapter_sandbox::{Locked, WasmSandbox};
use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_telemetry::OtelMetrics;
use application::configuration::OutboundProxy;
use application::extensions::SecretProblem;
use application::extensions::outbound::{
    Calls, KeyWarning, Outbound, ServiceKeys, ServiceTable, take_keys,
};
use application::secrets::{TrustedReader, read_secret};
use domain::configuration::EnvironmentName;

use crate::announce::Voice;
use crate::make::Bus;

/// What the event bus needs so that plugins can call services.
type Needed = (WasmSandbox, OutboundServices, Outbound<Locked<Calls>>);

/// The keys of `environment` for the services of `table`, and what the event bus needs so that plugins
/// can call them, through `proxy` if there is one; nothing if there are none. Warns with `voice` of what is not there: such
/// calls fail.
pub fn services(
    table: &ServiceTable,
    (environment, store, keys): (&EnvironmentName, &FileSecretsStore, &AnyKeySource),
    proxy: Option<&OutboundProxy>,
    (metrics, voice): (&OtelMetrics, &Voice),
) -> (ServiceKeys, Option<Needed>) {
    if table.is_empty() {
        return (ServiceKeys::default(), None);
    }
    let reader = TrustedReader::ServiceKeys;
    let (taken, warnings) = take_keys(table, |name| {
        read_secret(store, keys, metrics, reader, environment, name)
    });
    let caller = OutboundServices::new(proxy, Vec::new());
    let warnings = warnings.iter().map(|one| key_text(one, environment));
    for text in warnings.chain(caller.problem().map(str::to_owned)) {
        voice.warn(&text);
    }
    let outbound = Outbound::new(table, &taken);
    (taken, Some((WasmSandbox::default(), caller, outbound)))
}

/// What the operator is told of a service without its key for `environment`, and what they can do.
fn key_text(warning: &KeyWarning, environment: &EnvironmentName) -> String {
    let KeyWarning {
        plugin,
        service,
        secret,
        problem,
    } = warning;
    let problem = match problem {
        SecretProblem::Unread(error) => error.to_string(),
        SecretProblem::Unfit(error) => format!("the secret `{secret}` {error}"),
    };
    format!(
        "warning: {plugin} cannot call the service `{service}`, as its key cannot be sent: \
         {problem}\n  = help: store the secret with `whisper secret set {secret} --environment \
         {environment}`, and start the server again\n"
    )
}

/// The thread that makes the calls of an instance, and tells plugins what came of them.
pub struct Calling {
    bus: Arc<Bus>,
    thread: Option<JoinHandle<()>>,
}

impl Calling {
    /// Starts it, if a plugin of `bus` may call anything.
    pub fn start(bus: &Arc<Bus>) -> Self {
        let thread = bus.service_sandbox().map(|_| {
            let bus = Arc::clone(bus);
            thread::spawn(move || {
                let mut until = None;
                while bus.rest(until) {
                    until = bus.work(Instant::now());
                }
            })
        });
        Self {
            bus: Arc::clone(bus),
            thread,
        }
    }

    /// Ends it, with the instance. What is left to be done is lost, which the log says.
    pub fn stop(self) {
        self.bus.stop_services();
        // Whatever ended the thread before was in the log.
        let _ = self.thread.map(JoinHandle::join);
    }
}
