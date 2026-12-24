//! What a manifest says of the events of plugins: those it emits, and those of others that it
//! listens to (specs/081-plugin-events contracts/configuration.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::extension::{Capability, ExtensionKind, Need, Requests, ShownText};
use domain::plugin_event::{
    Declaration, EmitLimits, EventShape, LocalEventName, PluginEventName, PluginSubscription,
    ValueName, ValueUse,
};
use domain::policy::ExtensionId;

use super::tables::{Entries, Paired};
use crate::configuration::walk::{Leaf, Walk, shown, take};
use crate::configuration::{Field, FieldKind, Key, Problem, ProblemCode, Value};

/// The settings of an event that a plugin emits, an `[emits."<name>"]` table of its manifest.
pub const EMITS_SCHEMA: &[Field] = &[
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What the event means, on one line of at most 500 characters.",
    },
    VALUES,
];

/// The settings of an event that a plugin listens to, a `[listens."<publisher>/<plugin>:<name>"]`
/// table of its manifest.
pub const LISTENS_SCHEMA: &[Field] = &[
    Field {
        name: "need",
        kind: FieldKind::String,
        required: false,
        default: Some("`required`"),
        summary: "`required` if the plugin cannot do without the event, else `optional`.",
    },
    VALUES,
];

const VALUES: Field = Field {
    name: "values",
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "The event's values, each with its type, such as `{ price = \"number\" }`; at most 50.",
};

/// How the entries of `[emits]` and `[listens]` are read.
const EMITS: Entries = Entries {
    schema: EMITS_SCHEMA,
    code: ProblemCode::PluginEvent,
    needs: "`values`",
    help: "write the values as `values = { price = \"number\", note = \"text?\" }`",
};
const LISTENS: Entries = Entries {
    schema: LISTENS_SCHEMA,
    ..EMITS
};

const PAIRED: Paired = Paired {
    capability: Capability::EmitEvents,
    table: "emits",
    one: "event",
    many: "events",
    example: "declare each event that it emits, as in `[emits.\"product.viewed\"]`",
    code: ProblemCode::PluginEvent,
};

/// The events that the manifest that `walk` reads declares, of an extension of `kind` that requests
/// `requests`, if these could be read; nothing if any has a problem.
pub(super) fn emits(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<BTreeMap<LocalEventName, Declaration>> {
    let leaf = walk.leaf("emits");
    let declared = leaf.map_or(Ok(BTreeMap::new()), |leaf| declared(leaf, kind));
    let declared = take(Some(declared), problems);
    let both = requests.zip(declared.as_ref());
    problems.extend(
        both.and_then(|(requests, emits)| PAIRED.unmatched(walk, requests, emits.is_empty())),
    );
    declared
}

/// The events that the table `leaf` declares.
fn declared(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
) -> Result<BTreeMap<LocalEventName, Declaration>, Vec<Problem>> {
    events(EMITS, leaf, kind, |setting, key, walk, problems| {
        let name = LocalEventName::new(&key.name);
        let name = EMITS.name(leaf, setting, key, name, problems);
        let description = walk.leaf("description").map(|leaf| {
            let text = leaf.string()?;
            leaf.check(ShownText::new(text, ShownText::DESCRIPTION))
        });
        let description = take(description, problems);
        let shape = shape(walk, problems);
        name.map(|name| (name, Declaration { shape, description }))
    })
}

/// The events that the manifest that `walk` reads subscribes to, of the extension `own` of `kind`, if
/// these could be read; nothing if any has a problem.
pub(super) fn listens(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
    problems: &mut Vec<Problem>,
) -> Option<BTreeMap<PluginEventName, PluginSubscription>> {
    let leaf = walk.leaf("listens");
    let read = leaf.map_or(Ok(BTreeMap::new()), |leaf| subscribed(leaf, kind, own));
    take(Some(read), problems)
}

/// The events that the table `leaf` subscribes to.
fn subscribed(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
) -> Result<BTreeMap<PluginEventName, PluginSubscription>, Vec<Problem>> {
    events(LISTENS, leaf, kind, |setting, key, walk, problems| {
        let name = PluginEventName::parse(&key.name).and_then(|name| {
            if own == Some(name.emitter()) {
                Err(InvalidValue::Malformed {
                    reason: "is an event of this plugin itself, which it is never told of",
                })
            } else {
                Ok(name)
            }
        });
        let name = LISTENS.name(leaf, setting, key, name, problems);
        let need = walk.leaf("need").map(|leaf| {
            let need = Need::named(leaf.string()?).ok_or(InvalidValue::Malformed {
                reason: "must be `required` or `optional`",
            });
            leaf.check(need)
        });
        let need = take(need, problems).unwrap_or(Need::Required);
        let shape = shape(walk, problems);
        name.map(|name| (name, PluginSubscription { shape, need }))
    })
}

/// Reads the events in the table `leaf` as [`Entries::read`] does, and checks how many there are.
fn events<N: Ord, E>(
    entries: Entries,
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    read: impl Fn(&str, &Key, &Walk<'_>, &mut Vec<Problem>) -> Option<(N, E)>,
) -> Result<BTreeMap<N, E>, Vec<Problem>> {
    let found = entries.read(leaf, kind, read)?;
    let max = EmitLimits::DECLARED;
    if found.len() > max {
        let message = format!("`{}` {}", leaf.setting, InvalidValue::TooMany { max });
        return Err(vec![entries.problem(leaf, message, None)]);
    }
    Ok(found)
}

/// The values that the table of an event names, without those that have a problem.
fn shape(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> EventShape {
    let Some(leaf) = walk.leaf("values") else {
        return EventShape::default();
    };
    let values = match leaf.table() {
        Ok(values) => values,
        Err(wrong) => {
            problems.extend(wrong);
            return EventShape::default();
        }
    };
    let mut found = Vec::new();
    for (key, node) in values {
        let setting = format!("{}.{}", leaf.setting, shown(&key.name));
        let mut wrong = |error: &InvalidValue, place| {
            let message = format!("`{setting}` {error}");
            problems.push(
                EMITS
                    .problem(leaf, message, None)
                    .at(place)
                    .setting(&setting),
            );
        };
        let name = ValueName::new(&key.name).map_err(|error| wrong(&error, key.position));
        // What is no text has no type either.
        let text = match &node.value {
            Value::String(text) => text.as_str(),
            _ => "",
        };
        let of = ValueUse::parse(text).map_err(|error| wrong(&error, node.position));
        found.extend(name.ok().zip(of.ok()));
    }
    EventShape::new(found).unwrap_or_else(|error| {
        problems.push(EMITS.problem(leaf, format!("`{}` {error}", leaf.setting), None));
        EventShape::default()
    })
}
