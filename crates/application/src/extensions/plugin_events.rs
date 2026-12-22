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

use crate::configuration::validate::{nested, not_a_table};
use crate::configuration::walk::{Leaf, Walk, shown, take};
use crate::configuration::{Field, FieldKind, Key, Problem, ProblemCode, SourceFile, Value};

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

/// The help of a problem inside the table of an event that has none of its own.
const VALUES_HELP: &str = "write the values as `values = { price = \"number\", note = \"text?\" }`";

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
    problems.extend(both.and_then(|(requests, emits)| unmatched(walk, requests, emits)));
    declared
}

/// The events that the table `leaf` declares.
fn declared(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
) -> Result<BTreeMap<LocalEventName, Declaration>, Vec<Problem>> {
    events(leaf, kind, EMITS_SCHEMA, |setting, key, walk, problems| {
        let name = checked(leaf, setting, key, LocalEventName::new(&key.name), problems);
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
    events(
        leaf,
        kind,
        LISTENS_SCHEMA,
        |setting, key, walk, problems| {
            let name = PluginEventName::parse(&key.name).and_then(|name| {
                if own == Some(name.emitter()) {
                    Err(InvalidValue::Malformed {
                        reason: "is an event of this plugin itself, which it is never told of",
                    })
                } else {
                    Ok(name)
                }
            });
            let name = checked(leaf, setting, key, name, problems);
            let need = walk.leaf("need").map(|leaf| {
                let need = Need::named(leaf.string()?).ok_or(InvalidValue::Malformed {
                    reason: "must be `required` or `optional`",
                });
                leaf.check(need)
            });
            let need = take(need, problems).unwrap_or(Need::Required);
            let shape = shape(walk, problems);
            name.map(|name| (name, PluginSubscription { shape, need }))
        },
    )
}

/// The events in the table `leaf`, each a table with the settings of `schema` that `read` reads. The
/// walk that it gets has the settings of that table alone.
fn events<N: Ord, E>(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    schema: &'static [Field],
    read: impl Fn(&str, &Key, &Walk<'_>, &mut Vec<Problem>) -> Option<(N, E)>,
) -> Result<BTreeMap<N, E>, Vec<Problem>> {
    let entries = leaf.table()?;
    let mut problems = Vec::new();
    if kind == Some(ExtensionKind::Theme) {
        let message = format!("a theme has `[{}]`, which only plugins have", leaf.setting);
        let help = format!("delete `[{}]`, or make it a plugin", leaf.setting);
        problems.push(problem(leaf, message, Some(help)));
    }
    if entries.len() > EmitLimits::DECLARED {
        let max = EmitLimits::DECLARED;
        let message = format!("`{}` {}", leaf.setting, InvalidValue::TooMany { max });
        problems.push(problem(leaf, message, None));
    }
    let mut events = BTreeMap::new();
    for (key, node) in entries {
        let setting = format!("{}.\"{}\"", leaf.setting, shown(&key.name));
        if !matches!(node.value, Value::Table(_)) {
            problems.push(not_a_table(leaf, node, &setting, "`values`"));
            continue;
        }
        let file = SourceFile {
            path: leaf.file.to_path_buf(),
            root: node.clone(),
        };
        let walk = Walk::new(&file, schema, leaf.layer, &[]);
        // Those of the name are complete, and those of the table know only their part of the place.
        let mut inner = walk.problems.clone();
        events.extend(read(&setting, key, &walk, &mut inner));
        problems.extend(inner.iter().map(|problem| {
            if problem.setting.as_deref() == Some(&setting) {
                problem.clone()
            } else {
                nested(problem, &setting, key.position, VALUES_HELP)
            }
        }));
    }
    if problems.is_empty() {
        Ok(events)
    } else {
        Err(problems)
    }
}

/// `name`, which `key` has, or its problem at `setting`.
fn checked<T>(
    leaf: &Leaf<'_>,
    setting: &str,
    key: &Key,
    name: Result<T, InvalidValue>,
    problems: &mut Vec<Problem>,
) -> Option<T> {
    name.map_err(|error| {
        let named = problem(leaf, format!("`{setting}` {error}"), None);
        problems.push(named.at(key.position).setting(setting));
    })
    .ok()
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
            problems.push(problem(leaf, message, None).at(place).setting(&setting));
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
        problems.push(problem(leaf, format!("`{}` {error}", leaf.setting), None));
        EventShape::default()
    })
}

/// The problem `message` of what `leaf` says about events, at its place.
fn problem(leaf: &Leaf<'_>, message: String, help: Option<String>) -> Problem {
    Problem::new(ProblemCode::PluginEvent, leaf.file, message)
        .at(leaf.node.position)
        .setting(&leaf.setting)
        .help(help)
}

/// The problems of a manifest that requests to emit events and declares none, or declares events
/// and does not request that.
fn unmatched(
    walk: &Walk<'_>,
    requests: &Requests,
    emits: &BTreeMap<LocalEventName, Declaration>,
) -> Option<Problem> {
    let capability = Capability::EmitEvents;
    // What is said of a table is said where it is.
    let at = |setting: &str, problem: Problem| {
        let leaf = walk.leaf(setting).into_iter();
        leaf.fold(problem, |problem, leaf| problem.at(leaf.node.position))
    };
    match (requests.contains_key(&capability), emits.is_empty()) {
        (true, true) => {
            let message = format!(
                "the manifest requests the capability `{capability}`, and declares no event in \
                 `[emits]`"
            );
            let help = format!(
                "declare each event that it emits, as in `[emits.\"product.viewed\"]`, or delete \
                 `[capabilities.{capability}]`"
            );
            let problem = Problem::new(ProblemCode::PluginEvent, walk.file_path(), message)
                .setting(format!("capabilities.{capability}"))
                .help(Some(help));
            Some(at("capabilities", problem))
        }
        (false, false) => {
            let code = ProblemCode::CapabilityNotRequested;
            let message = format!(
                "the manifest declares events in `[emits]`, which needs the capability \
                 `{capability}`, and does not request it"
            );
            let help = format!(
                "add this to extension.toml:\n\n[capabilities.{capability}]\nneed = \"required\""
            );
            let problem = Problem::new(code, walk.file_path(), message)
                .setting("emits")
                .help(Some(help));
            Some(at("emits", problem))
        }
        _ => None,
    }
}
