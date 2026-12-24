//! How reports show the services that plugins call (specs/028-outbound-network
//! contracts/configuration.md, *Reports*).

use domain::extension::{Capability, Manifest, ShownText};
use domain::policy::{ExtensionId, PolicySet};
use domain::secrets::SecretName;
use domain::service::{
    KeyKind, KeyNeed, Service, ServiceChange, ServiceGrant, ServiceGrants, ServiceHost, Services,
};
use serde_json::{Value, json};

/// What a plugin that calls services, and learns of visitors, can do.
const TELLS: &str = "  it can send what it learns of visitors to these services\n";

/// The services that `policy` lets the plugin of `manifest` call.
pub fn granted(policy: &PolicySet, manifest: &Manifest) -> ServiceGrants {
    let id = manifest.id();
    let may_call = policy.granted(id).contains(&Capability::CallServices);
    let grants = policy.grants_for(id).filter(|_| may_call);
    grants.map_or_default(|one| one.services().among(&manifest.services))
}

/// The services of `manifest` as lines for people, with what is `granted`, if that is known. Nothing for
/// one that has none.
pub fn lines_of(manifest: &Manifest, granted: Option<&ServiceGrants>) -> String {
    let lines = lines(manifest.id(), &manifest.services, granted, |_| "");
    if lines.is_empty() {
        return lines;
    }
    let tells = if manifest.tells_of_visitors() {
        TELLS
    } else {
        ""
    };
    format!("services\n{lines}{tells}")
}

/// The `services` of the plugin `id`, each with what is `granted`, if that is known, and with what
/// `state` says after the key that it gets.
pub fn lines(
    id: &ExtensionId,
    services: &Services,
    granted: Option<&ServiceGrants>,
    state: impl Fn(&ServiceHost) -> &'static str,
) -> String {
    let all = services.all().iter().map(|(host, service)| {
        let meaning = service.description().map(ShownText::as_str);
        let meaning = meaning.map_or_default(|text| format!("    {text}\n"));
        let key = service.key();
        let key = key.map_or_default(|need| format!("    {}{}\n", key_text(id, need), state(host)));
        let waits = if service.waits() {
            "    callers of its endpoints wait for it\n"
        } else {
            ""
        };
        let grant = granted.map_or_default(|granted| grant_text(id, (host, service), granted));
        format!("  {host}\n{meaning}{key}{waits}{grant}")
    });
    all.collect::<Vec<_>>().concat()
}

/// The services of `manifest`, with what is `granted`, if that is known, as
/// docs/schemas/extension-report.schema.json describes them.
pub fn json_of(manifest: &Manifest, granted: Option<&ServiceGrants>) -> Value {
    let all = manifest.services.all().iter();
    all.map(|one| json(manifest.id(), one, granted)).collect()
}

/// One of them, of the plugin `id`.
pub fn json(
    id: &ExtensionId,
    (host, service): (&ServiceHost, &Service),
    granted: Option<&ServiceGrants>,
) -> Value {
    let key = service.key().map(|need| {
        let (form, user) = match &need.by {
            KeyKind::Bearer => ("bearer", None),
            KeyKind::Header(_) => ("header", None),
            KeyKind::User(name) => ("user", Some(name)),
        };
        json!({
            "form": form,
            "header": need.by.header(),
            "user": user,
            "secret": secret(id, need),
        })
    });
    let grant = granted.and_then(|granted| granted.get(host));
    json!({
        "host": host.as_str(),
        "description": service.description().map(ShownText::as_str),
        "key": key,
        "waits": service.waits(),
        "granted": granted.map(|_| grant.is_some()),
        "internal": grant.map(ServiceGrant::internal),
        "encrypted": grant.map(ServiceGrant::encrypted),
        "wait_granted": grant.map(ServiceGrant::wait),
    })
}

/// How the services of a new version differ from those before, a line for each. Nothing if they do
/// not.
pub fn changes(changes: &[(ServiceHost, ServiceChange)]) -> String {
    let lines = changes
        .iter()
        .map(|(host, change)| format!("  {host}  {}\n", change.as_str()));
    let lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("changed services\n{}", lines.concat())
    }
}

/// What the site grants of a service of the plugin `id`, or what would grant it.
fn grant_text(
    id: &ExtensionId,
    (host, service): (&ServiceHost, &Service),
    granted: &ServiceGrants,
) -> String {
    let Some(grant) = granted.get(host) else {
        let grant = ServiceGrant::wanted(host, service, None);
        return format!(
            "    not granted, so calls are refused; {grant} in `services` of `[grants.\"{id}\"]` \
             grants it\n"
        );
    };
    let more = [
        (grant.internal(), ", also in the own network"),
        (!grant.encrypted(), ", not encrypted"),
        (
            service.waits() && !grant.wait(),
            ", but not to be waited for",
        ),
    ];
    let more = more.iter().filter(|(is, _)| *is);
    let more: String = more.map(|(_, text)| *text).collect();
    format!("    granted{more}\n")
}

/// The full name of the secret that the plugin `id` needs for a key. One that is too long was refused
/// with the package.
fn secret(id: &ExtensionId, need: &KeyNeed) -> Option<String> {
    let name = SecretName::of_plugin(id, &need.secret).ok();
    name.map(|name| name.as_str().to_owned())
}

/// The key that a service of the plugin `id` gets.
fn key_text(id: &ExtensionId, need: &KeyNeed) -> String {
    let secret = secret(id, need).unwrap_or_default();
    match &need.by {
        KeyKind::Bearer => format!("gets the secret `{secret}` as a bearer token"),
        KeyKind::Header(name) => {
            let name = name.as_str();
            format!("gets the secret `{secret}` in the header `{name}`")
        }
        KeyKind::User(name) => format!("gets the secret `{secret}` as the password of `{name}`"),
    }
}
