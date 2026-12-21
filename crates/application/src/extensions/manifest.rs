//! Reading a manifest, `extension.toml`: its schema, and every problem at its place
//! (specs/020-extension-packages/contracts/manifest.md).

use std::collections::BTreeSet;

use domain::configuration::{InvalidValue, SchemaVersion};
use domain::extension::{
    EventName, ExtensionKind, ExtensionVersion, HomePage, HostRequirement, Manifest, Requests,
    ShownText, installed_at,
};
use domain::policy::ExtensionId;

use super::requests::{events, requests};
use crate::configuration::walk::{Layer, Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Position, Problem, SourceFile};

/// The settings of a manifest. `docs/extensions.md` has the same table, which a test compares.
pub const MANIFEST_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The schema version of this file.",
    },
    Field {
        name: "id",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The publisher and the extension's name, as `publisher/name`.",
    },
    Field {
        name: "version",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The extension's version, a semantic version such as `1.2.0`.",
    },
    Field {
        name: "kind",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What the extension is: `plugin` or `theme`.",
    },
    Field {
        name: "host_interface",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The versions of the host interface it works with, such as `^0.3`.",
    },
    Field {
        name: "name",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The extension's name for people, at most 200 characters.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it does, on one line of at most 500 characters.",
    },
    Field {
        name: "license",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Its licence, such as `Apache-2.0`, at most 100 characters.",
    },
    Field {
        name: "homepage",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Where to read more: an `https` or `http` address without credentials.",
    },
    Field {
        name: "capabilities",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The capabilities it requests, each a `[capabilities.<name>]` table.",
    },
    Field {
        name: "events",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The events it subscribes to, such as `[\"request.received\"]`; plugins only.",
    },
];

/// Settings that later versions of WhisperCMS will support. A manifest that has one is refused, as
/// the extension would not work as its author meant.
pub const RESERVED_MANIFEST_SETTINGS: &[&str] = &["routes", "configuration", "agents"];

/// What could be read of a manifest.
#[derive(Debug, Default)]
pub(super) struct ManifestRead {
    /// The whole manifest, if it has no problem.
    pub(super) manifest: Option<Manifest>,
    /// Who the extension is, and where that stands.
    pub(super) id: Option<(ExtensionId, Position)>,
    /// What it is.
    pub(super) kind: Option<ExtensionKind>,
    /// What it requires, and where that stands.
    pub(super) host: Option<(HostRequirement, Position)>,
    /// The capabilities it requests, unless a problem hides some.
    pub(super) requests: Option<Requests>,
    /// The events it subscribes to, unless a problem hides some.
    pub(super) events: Option<BTreeSet<EventName>>,
    /// Every problem.
    pub(super) problems: Vec<Problem>,
}

/// Reads the manifest in `file`. When its schema version is not supported, that is the only problem,
/// because the rest follows another schema.
pub(super) fn read_manifest(file: &SourceFile) -> ManifestRead {
    let walk = Walk::new(file, MANIFEST_SCHEMA, Layer::Manifest, &[]);
    if let Some(problem) = walk.unsupported_schema(SchemaVersion::manifest) {
        return ManifestRead {
            problems: vec![problem],
            ..ManifestRead::default()
        };
    }
    let mut problems = walk.problems.clone();
    take(
        walk.leaf("schema").map(|leaf| leaf.integer().map(drop)),
        &mut problems,
    );
    let id = value(&walk, "id", &mut problems, |text| {
        ExtensionId::parse(text).and_then(|id| installed_at(&id).map(|_| id))
    });
    let version = value(&walk, "version", &mut problems, ExtensionVersion::parse);
    let kind = value(&walk, "kind", &mut problems, |text| {
        ExtensionKind::named(text).ok_or(InvalidValue::Malformed {
            reason: "must be `plugin` or `theme`",
        })
    });
    let host = value(
        &walk,
        "host_interface",
        &mut problems,
        HostRequirement::parse,
    );
    let name = value(&walk, "name", &mut problems, |text| {
        ShownText::new(text, ShownText::NAME)
    });
    let description = value(&walk, "description", &mut problems, |text| {
        ShownText::new(text, ShownText::DESCRIPTION)
    });
    let license = value(&walk, "license", &mut problems, |text| {
        ShownText::new(text, ShownText::LICENSE)
    });
    let homepage = value(&walk, "homepage", &mut problems, HomePage::parse);
    let capabilities = take(
        Some(
            walk.leaf("capabilities")
                .map_or(Ok(Requests::new()), requests),
        ),
        &mut problems,
    );
    let events = take(
        Some(walk.leaf("events").map_or(Ok(BTreeSet::new()), |leaf| {
            events(leaf, kind, capabilities.as_ref())
        })),
        &mut problems,
    );
    let place = |setting| walk.leaf(setting).map(|leaf| leaf.node.position);
    let required = id
        .clone()
        .zip(version)
        .zip(kind.zip(host.clone()))
        .filter(|_| problems.is_empty());
    let manifest = required
        .and_then(|((id, version), (kind, host))| Manifest::new(id, version, kind, host).ok())
        .map(|mut manifest| {
            manifest.name = name;
            manifest.description = description;
            manifest.license = license;
            manifest.homepage = homepage;
            manifest.capabilities = capabilities.clone().unwrap_or_default();
            manifest.events = events.clone().unwrap_or_default();
            manifest
        });
    ManifestRead {
        manifest,
        id: id.zip(place("id")),
        kind,
        host: host.zip(place("host_interface")),
        requests: capabilities,
        events,
        problems,
    }
}

/// The value of the text `setting`, read by `parse`, if the manifest has it and it is valid.
fn value<T>(
    walk: &Walk<'_>,
    setting: &str,
    problems: &mut Vec<Problem>,
    parse: impl FnOnce(&str) -> Result<T, InvalidValue>,
) -> Option<T> {
    let read = |leaf: &Leaf<'_>| leaf.string().and_then(|text| leaf.check(parse(text)));
    take(walk.leaf(setting).map(read), problems)
}
