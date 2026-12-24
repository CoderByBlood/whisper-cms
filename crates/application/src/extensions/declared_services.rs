//! What a manifest says of the services that a plugin calls (specs/028-outbound-network
//! contracts/configuration.md, *Manifest*).

use std::collections::BTreeMap;

use domain::extension::{Capability, ExtensionKind, Requests};
use domain::policy::ExtensionId;
use domain::service::{Service, ServiceHost, Services, WrittenKey, WrittenService, WrittenUser};

use super::tables::{Entries, Paired};
use crate::configuration::walk::{Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Problem, ProblemCode};

/// The settings of a service that a plugin calls, a `[services."<host>"]` table of its manifest.
pub const SERVICES_SCHEMA: &[Field] = &[
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it is for, on one line of at most 500 characters.",
    },
    Field {
        name: "key.bearer",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What the plugin calls the secret that is sent as `Authorization: Bearer`.",
    },
    Field {
        name: "key.header",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The header that has the secret, instead of `bearer`.",
    },
    Field {
        name: "key.user",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The user whose password is the secret, instead of `bearer`.",
    },
    Field {
        name: "key.secret",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What the plugin calls the secret for `header` or `user`.",
    },
    Field {
        name: "wait",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether its endpoints may wait for an answer of the service.",
    },
];

const ENTRIES: Entries = Entries {
    schema: SERVICES_SCHEMA,
    code: ProblemCode::Service,
    needs: "`description`, `key`, and `wait`, which may all be left out",
    help: "write the service as in `[services.\"api.mail.example\"]`, with `key = { bearer = \
           \"mail\" }` if it needs one",
};

const CALLED: Paired = Paired {
    capability: Capability::CallServices,
    table: "services",
    one: "service",
    many: "services",
    example: "declare each service, as in `[services.\"api.mail.example\"]`",
    code: ProblemCode::Service,
};

const WAITED_FOR: Paired = Paired {
    capability: Capability::WaitForServices,
    one: "service with `wait = true`",
    many: "services with `wait = true`",
    example: "write `wait = true` in the table of each service that endpoints wait for",
    ..CALLED
};

/// The services that the manifest that `walk` reads declares, of the extension `own` of `kind` that
/// requests `requests`, if these could be read; nothing if any has a problem.
pub(super) fn services(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<Services> {
    let leaf = walk.leaf("services");
    let declared = leaf.map_or(Ok(Services::default()), |leaf| declared(leaf, kind, own));
    let declared = take(Some(declared), problems);
    if let Some((requests, services)) = requests.zip(declared.as_ref()) {
        let none_waits = !services.all().values().any(Service::waits);
        problems.extend(CALLED.unmatched(walk, requests, services.is_empty()));
        problems.extend(WAITED_FOR.unmatched(walk, requests, none_waits));
    }
    declared
}

/// The services that the table `leaf` declares, each alone and all together.
fn declared(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
) -> Result<Services, Vec<Problem>> {
    // Two names may be the same host, one with the port that is meant without one. Only with its place
    // does each stay, so that the later one can be told.
    let found = ENTRIES.read(leaf, kind, |setting, key, walk, problems| {
        let host = ENTRIES.name(leaf, setting, key, ServiceHost::parse(&key.name), problems);
        let service = service(walk, problems);
        host.zip(service)
            .map(|(host, service)| ((key.position, host), service))
    })?;
    let mut places = BTreeMap::new();
    let mut services = BTreeMap::new();
    let mut twice = Vec::new();
    for ((position, host), service) in found {
        if places.insert(host.clone(), position).is_some() {
            let message = format!("the service `{host}` is declared twice");
            let problem = ENTRIES.problem(leaf, message, Some("delete one of them".to_owned()));
            twice.push(problem.at(position).setting(setting_of(leaf, &host, "")));
        }
        services.insert(host, service);
    }
    if !twice.is_empty() {
        return Err(twice);
    }
    let services = Services::new(services).map_err(|error| {
        vec![ENTRIES.problem(leaf, format!("`{}` {error}", leaf.setting), None)]
    })?;
    // The full name of a secret has that of the plugin, and may be too long only with it.
    let secrets = own.map_or(Ok(()), |own| services.secrets(own).map(drop));
    secrets.map_err(|(host, error)| {
        let message = format!(
            "the full name of the key of the service `{host}`, which has the plugin's name in it, \
             {error}"
        );
        let place = places.get(&host).copied();
        vec![
            ENTRIES
                .problem(leaf, message, None)
                .at(place.unwrap_or(leaf.node.position))
                .setting(setting_of(leaf, &host, ".key")),
        ]
    })?;
    Ok(services)
}

/// The setting `part` of the service at `host`.
fn setting_of(leaf: &Leaf<'_>, host: &ServiceHost, part: &str) -> String {
    format!("{}.\"{host}\"{part}", leaf.setting)
}

/// The service that `walk` reads, unless `problems` has or gets one of it.
fn service(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Service> {
    let mut text = |setting: &str| {
        let leaf = walk.leaf(setting)?;
        take(Some(leaf.string()), problems)
    };
    let description = text("description");
    let [bearer, header, user, secret] =
        ["key.bearer", "key.header", "key.user", "key.secret"].map(&mut text);
    let waits = take(walk.leaf("wait").map(Leaf::boolean), problems);
    let place = walk.table_at("key");
    let written = WrittenService {
        description,
        key: place.map(|_| WrittenKey {
            bearer,
            header,
            user: user.map(WrittenUser),
            secret,
        }),
        waits: waits.unwrap_or_default(),
    };
    Service::read(&written)
        .map_err(|wrong| {
            let wrong = wrong.iter();
            let wrong = wrong.map(|problem| (problem.at.as_str(), problem.to_string()));
            ENTRIES.tell(walk, place, wrong, problems);
        })
        .ok()
}
