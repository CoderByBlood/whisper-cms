//! The proxy through which `whisper serve` calls services and its certificate authority
//! (specs/028-outbound-network contracts/configuration.md, *Instance settings*; FR-034, FR-035).

use std::env::var_os;

use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_telemetry::OtelMetrics;
use application::configuration::{OutboundProxy, ProxyOrigin, ProxyWarning, outbound_proxy};
use application::secrets::{TrustedReader, read_secret};
use domain::configuration::{EnvironmentName, InstanceSettings};
use domain::serving_way::CertificateSource;
use serde_json::{Value, json};

use crate::announce::Voice;

/// The proxy that `settings` or the usual variables name, with the password of the environment. Warns with
/// `voice` when it cannot be used: what would go through it fails then. `None` also when the server neither `calls`
/// services nor obtains certificates, as nothing else goes through it.
pub fn proxy(
    settings: &InstanceSettings,
    calls: bool,
    (environment, store, keys): (&EnvironmentName, &FileSecretsStore, &AnyKeySource),
    metrics: &OtelMetrics,
    voice: &Voice,
) -> Option<OutboundProxy> {
    let certificate = settings.server().certificate.as_ref();
    let obtains = matches!(certificate, Some(CertificateSource::Automatic(_)));
    if !(calls || obtains) {
        return None;
    }
    let reader = TrustedReader::OutboundProxy;
    let (proxy, warning) = outbound_proxy(
        settings.outbound(),
        |name| var_os(name),
        |name| read_secret(store, keys, metrics, reader, environment, name),
    );
    if let Some(warning) = warning {
        voice.warn(&warning_text(&warning, environment));
    }
    proxy
}

/// What the operator is told of a proxy that cannot be used, and what they can do.
fn warning_text(warning: &ProxyWarning, environment: &EnvironmentName) -> String {
    let help = match warning {
        ProxyWarning::Variable(name) => format!(
            "correct `{name}`, or name the proxy, or `none`, with `proxy` under `[outbound]` in the \
             instance settings"
        ),
        ProxyWarning::Password(_) | ProxyWarning::Unfit => format!(
            "store it with `whisper secret set outbound.proxy.password --environment {environment}`"
        ),
    };
    format!(
        "warning: services cannot be called and certificates cannot be obtained through the proxy: \
         {warning}\n  = help: {help}, and start the server again\n"
    )
}

/// What names a proxy.
const fn origin(origin: ProxyOrigin) -> &'static str {
    match origin {
        ProxyOrigin::Setting => "outbound.proxy",
        ProxyOrigin::Variable(name) => name,
    }
}

/// Which proxy is used, without its user and password; empty if there is none.
pub fn line(proxy: Option<&OutboundProxy>) -> String {
    let named = proxy.and_then(|proxy| proxy.host().zip(Some(origin(proxy.origin()))));
    named.map_or_else(String::new, |(host, origin)| {
        format!("proxy       {host}, from `{origin}`\n")
    })
}

/// The same as docs/schemas/serve.schema.json describes it.
pub fn report(proxy: Option<&OutboundProxy>) -> Value {
    proxy.map_or(Value::Null, |proxy| {
        json!({
            "host": proxy.host(),
            "from": origin(proxy.origin()),
            "usable": proxy.address().is_some(),
        })
    })
}
