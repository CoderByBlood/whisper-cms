//! What an extension requests and uses: the capabilities in its manifest, and the problems of a
//! module that does not fit them or the host interface (specs/021-extension-sandbox-host research
//! R6, R7).

use std::collections::BTreeSet;
use std::path::Path;

use domain::configuration::InvalidValue;
use domain::extension::{
    Capability, EntryPoint, EventName, ExtensionKind, HostInterface, Manifest, Misuse, ModuleShape,
    Need, Requests,
};
use domain::proposal::ScriptSources;

use crate::configuration::validate::{nested, not_a_table};
use crate::configuration::walk::{Leaf, Walk, shown, suggestion, take};
use crate::configuration::{
    Field, FieldKind, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};

/// The settings of each capability that an extension requests, a `[capabilities.<name>]` table of
/// its manifest.
pub const CAPABILITY_SCHEMA: &[Field] = &[
    Field {
        name: "need",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "`required` if the extension cannot do without it, else `optional`.",
    },
    Field {
        name: "from",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The addresses that its scripts come from, which reports suggest to grant; `add-scripts` only.",
    },
];

/// The settings of a capability other than `add-scripts`.
const PLAIN_SCHEMA: &[Field] = CAPABILITY_SCHEMA.split_at(1).0;

/// The help of a problem inside a capability's table that has none of its own.
const NEED_HELP: &str =
    "write `need = \"required\"`, or `need = \"optional\"` if the extension can do without it";

/// The requests that the table `leaf` makes, and the addresses that it would like to add scripts from.
pub(super) fn requests(leaf: &Leaf<'_>) -> Result<(Requests, ScriptSources), Vec<Problem>> {
    let entries = leaf.table()?;
    let mut problems = Vec::new();
    let mut requests = Requests::new();
    let mut scripts = ScriptSources::default();
    for (key, node) in entries {
        let found = take(Some(request(leaf, key, node)), &mut problems);
        if let Some((capability, need, sources)) = found {
            requests.insert(capability, need);
            if capability == Capability::AddScripts {
                scripts = sources;
            }
        }
    }
    let lacks = !requests.contains_key(&Capability::ProposeResponses);
    if problems.is_empty() && requests.contains_key(&Capability::AddScripts) && lacks {
        let (scripts, proposes) = (Capability::AddScripts, Capability::ProposeResponses);
        let problem = Problem::new(
            ProblemCode::CapabilityNotRequested,
            leaf.file,
            format!(
                "the manifest requests the capability `{scripts}`, which needs `{proposes}` too"
            ),
        );
        problems.push(
            problem
                .at(leaf.node.position)
                .setting(format!("capabilities.{scripts}"))
                .help(Some(format!(
                    "add `[capabilities.{proposes}]` with `need = \"required\"`"
                ))),
        );
    }
    if problems.is_empty() {
        Ok((requests, scripts))
    } else {
        Err(problems)
    }
}

/// The request that `key` makes.
fn request(
    leaf: &Leaf<'_>,
    key: &Key,
    node: &Node,
) -> Result<(Capability, Need, ScriptSources), Vec<Problem>> {
    let setting = format!("capabilities.{}", shown(&key.name));
    let mut problems = Vec::new();
    let capability = Capability::named(&key.name);
    if capability.is_none() {
        problems.push(unknown_capability(
            leaf.file,
            key.position,
            &setting,
            &key.name,
        ));
    }
    if !matches!(node.value, Value::Table(_)) {
        problems.push(not_a_table(leaf, node, &setting, "`need`"));
        return Err(problems);
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let schema = if capability == Some(Capability::AddScripts) {
        CAPABILITY_SCHEMA
    } else {
        PLAIN_SCHEMA
    };
    let walk = Walk::new(&file, schema, leaf.layer, &[]);
    let need = walk.leaf("need").map(|leaf| {
        leaf.string().and_then(|text| {
            leaf.check(Need::named(text).ok_or(InvalidValue::Malformed {
                reason: "must be `required` or `optional`",
            }))
        })
    });
    let mut inner = walk.problems.clone();
    let need = take(need, &mut inner);
    let from = take(walk.leaf("from").map(sources), &mut inner);
    let inner = inner.iter();
    problems.extend(inner.map(|problem| nested(problem, &setting, key.position, NEED_HELP)));
    capability
        .zip(need)
        .filter(|_| problems.is_empty())
        .map(|(capability, need)| (capability, need, from.unwrap_or_default()))
        .ok_or(problems)
}

/// The addresses in the list `leaf`.
fn sources(leaf: &Leaf<'_>) -> Result<ScriptSources, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let mut addresses = Vec::new();
    for element in elements {
        let Value::String(address) = &element.value else {
            return Err(vec![leaf.wrong_type(&element.value).at(element.position)]);
        };
        addresses.push(address);
    }
    ScriptSources::new(&addresses).map_err(|(at, error)| {
        let place = elements.get(at).map(|element| element.position);
        vec![leaf.problem(&error).at(place.unwrap_or(leaf.node.position))]
    })
}

/// The problem that there is no capability `name`, which `setting` of `file` names at `position`.
pub(crate) fn unknown_capability(
    file: &Path,
    position: Position,
    setting: &str,
    name: &str,
) -> Problem {
    let names = || Capability::ALL.iter().map(|one| one.as_str());
    let all: Vec<String> = names().map(|name| format!("`{name}`")).collect();
    let help = suggestion(name, names()).map_or_else(
        || "update WhisperCMS if a later version has it, or delete it".to_owned(),
        |name| format!("did you mean `{name}`?"),
    );
    Problem::new(
        ProblemCode::UnknownCapability,
        file,
        format!(
            "this version of WhisperCMS has no capability `{}`",
            shown(name)
        ),
    )
    .at(position)
    .setting(setting)
    .expected(format!("one of {}", all.join(", ")))
    .help(Some(help))
}

/// The events that the list `leaf` subscribes to, in a manifest of an extension of `kind` that
/// requests `requests`, if these could be read (specs/022-event-bus-phases research R2).
pub(super) fn events(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
) -> Result<BTreeSet<EventName>, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let mut problems = Vec::new();
    let mut events = BTreeSet::new();
    for element in elements {
        let Value::String(name) = &element.value else {
            problems.push(leaf.wrong_type(&element.value).at(element.position));
            continue;
        };
        match EventName::named(name) {
            None => problems.push(unknown_event(leaf.file, element.position, name)),
            Some(event) if !events.insert(event) => problems.push(
                Problem::new(
                    ProblemCode::DuplicateEvent,
                    leaf.file,
                    format!("the manifest subscribes to `{event}` twice"),
                )
                .at(element.position)
                .setting("events")
                .help(Some("delete one of them".to_owned())),
            ),
            Some(_) => {}
        }
    }
    // An empty list says nothing, and what is no event is a problem of its own.
    let of_themes = events
        .iter()
        .all(|event| EventName::OF_THEMES.contains(event));
    if kind == Some(ExtensionKind::Theme) && !of_themes {
        problems.push(
            Problem::new(
                ProblemCode::ThemeEvents,
                leaf.file,
                "a theme subscribes to events that only plugins can have",
            )
            .at(leaf.node.position)
            .setting("events")
            .help(Some(
                "leave only `sitemap.entries` and `sitemap.additions` in `events`; a theme handles its \
                 routes instead of the others, or make it a plugin"
                    .to_owned(),
            )),
        );
    }
    let needed: BTreeSet<Capability> = events.iter().filter_map(|event| event.needs()).collect();
    let unrequested = needed
        .into_iter()
        .filter(|capability| requests.is_some_and(|requests| !requests.contains_key(capability)));
    for capability in unrequested {
        let which = if capability == Capability::GuideCrawlers {
            "events of the sitemap"
        } else {
            "events of visitors' requests"
        };
        let problem = Problem::new(
            ProblemCode::CapabilityNotRequested,
            leaf.file,
            format!(
                "the manifest subscribes to {which}, which need the capability `{capability}`, and \
                 does not request it"
            ),
        );
        problems.push(
            problem
                .at(leaf.node.position)
                .setting("events")
                .help(Some(format!(
                    "add this to extension.toml:\n\n[capabilities.{capability}]\nneed = \"required\""
                ))),
        );
    }
    if problems.is_empty() {
        Ok(events)
    } else {
        Err(problems)
    }
}

/// The problem that there is no event `name`, which `file` names at `position`.
fn unknown_event(file: &Path, position: Position, name: &str) -> Problem {
    let names = || EventName::ALL.iter().map(|one| one.as_str());
    let all: Vec<String> = names().map(|name| format!("`{name}`")).collect();
    let help = suggestion(name, names()).map_or_else(
        || "update WhisperCMS if a later version has it, or delete it".to_owned(),
        |name| format!("did you mean `{name}`?"),
    );
    Problem::new(
        ProblemCode::UnknownEvent,
        file,
        format!("this version of WhisperCMS has no event `{}`", shown(name)),
    )
    .at(position)
    .setting("events")
    .expected(format!("one of {}", all.join(", ")))
    .help(Some(help))
}

/// A handler that a module exports when, and only when, its manifest has something for it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Handler {
    entry: EntryPoint,
    /// What the manifest does that has something for it, and that has nothing.
    does: [&'static str; 2],
    /// The codes of a manifest without a handler, and of a handler without anything in the manifest.
    codes: [ProblemCode; 2],
    /// What to delete, and where to write what is missing.
    help: [&'static str; 2],
}

/// The handler of events, of WhisperCMS and of plugins.
pub(super) const OF_EVENTS: Handler = Handler {
    entry: EntryPoint::Event,
    does: ["subscribes to events", "subscribes to no event"],
    codes: [
        ProblemCode::EventsWithoutHandler,
        ProblemCode::HandlerWithoutEvents,
    ],
    help: [
        "`events` and `listens`",
        "list the events it handles in `events` or `[listens]` of extension.toml",
    ],
};

/// The handler of endpoints.
pub(super) const OF_ENDPOINTS: Handler = Handler {
    entry: EntryPoint::Endpoint,
    does: ["declares endpoints", "declares no endpoint"],
    codes: [
        ProblemCode::EndpointsWithoutHandler,
        ProblemCode::HandlerWithoutEndpoints,
    ],
    help: [
        "`[endpoints]`",
        "declare each endpoint that it answers in `[endpoints]` of extension.toml",
    ],
};

/// The handler of the outcomes of calls to services.
pub(super) const OF_OUTCOMES: Handler = Handler {
    entry: EntryPoint::Outcome,
    does: ["declares services", "declares no service"],
    codes: [
        ProblemCode::ServicesWithoutHandler,
        ProblemCode::HandlerWithoutServices,
    ],
    help: [
        "`[services]`",
        "declare each service that it calls in `[services]` of extension.toml",
    ],
};

impl Handler {
    /// The problem of the module at `path`, of `shape`, that exports it and is not `wanted` to, or the
    /// reverse.
    pub(super) fn unmatched(
        &self,
        path: &Path,
        shape: &ModuleShape,
        wanted: bool,
    ) -> Option<Problem> {
        let export = self.entry.export();
        let exported = shape.exports.iter().any(|(name, _)| name == export);
        let [does, does_not] = self.does;
        let [without, unused] = self.codes;
        let [table, declare] = self.help;
        match (wanted, exported) {
            (true, false) => Some(
                Problem::new(
                    without,
                    path,
                    format!("the manifest {does}, and the module exports no `{export}`"),
                )
                .help(Some(format!(
                    "export the function `{export}` of type {}, or delete {table}",
                    self.entry.signature()
                ))),
            ),
            (false, true) => Some(
                Problem::new(
                    unused,
                    path,
                    format!("the module exports `{export}`, and the manifest {does_not}"),
                )
                .help(Some(format!("{declare}, or delete the export"))),
            ),
            _ => None,
        }
    }
}

/// What a manifest asks for, as far as it could be read: what a module is checked against.
#[derive(Clone, Debug, Default)]
pub(super) struct Wanted {
    /// What it is.
    pub(super) kind: Option<ExtensionKind>,
    /// The capabilities it requests.
    pub(super) requests: Option<Requests>,
    /// Whether it subscribes to any event, of WhisperCMS or of a plugin.
    pub(super) handles: Option<bool>,
    /// Whether it has endpoints.
    pub(super) answers: Option<bool>,
    /// Whether it calls services.
    pub(super) calls: Option<bool>,
}

impl Wanted {
    /// What `manifest` asks for.
    pub(super) fn of(manifest: &Manifest) -> Self {
        Self {
            kind: Some(manifest.kind),
            requests: Some(manifest.capabilities.clone()),
            handles: Some(!manifest.events.is_empty() || !manifest.listens.is_empty()),
            answers: Some(!manifest.endpoints.is_empty()),
            calls: Some(!manifest.services.is_empty()),
        }
    }
}

/// How the module at `path`, of `shape`, does not fit the host interface, and the kind and the
/// requests of its manifest, if these could be read.
pub(super) fn misuses(
    path: &Path,
    shape: &ModuleShape,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
) -> Vec<Problem> {
    // Without requests it cannot be told which are missing.
    let every = || {
        let all = Capability::ALL.iter();
        all.map(|one| (*one, Need::Optional)).collect()
    };
    let requests = requests.cloned().unwrap_or_else(every);
    let found: BTreeSet<Misuse> = HostInterface::misuses(shape, kind, &requests);
    found.iter().map(|misuse| problem(path, misuse)).collect()
}

/// The problem that `misuse` is for the module at `path`.
fn problem(path: &Path, misuse: &Misuse) -> Problem {
    // Only what comes after the common beginning tells names apart.
    let like = |name: &str, beginning: &str, known: Vec<String>| {
        let rest = known.iter().filter_map(|name| name.strip_prefix(beginning));
        name.strip_prefix(beginning)
            .and_then(|name| suggestion(name, rest))
            .map(|name| format!("did you mean `{beginning}{name}`?"))
    };
    let (code, message, help) = match misuse {
        Misuse::UnknownImport { module, name } => {
            let whole = format!("{module}.{name}");
            let known = HostInterface::FUNCTIONS
                .iter()
                .map(|one| format!("{}.{}", one.module, one.name));
            let help = like(&whole, "whispercms:", known.collect()).unwrap_or_else(|| {
                "build the module without it, for example for the target \
                 `wasm32-unknown-unknown`; if a later host interface has it, update WhisperCMS"
                    .to_owned()
            });
            (
                ProblemCode::UnknownImport,
                format!(
                    "the module imports `{}`, which the host interface does not have",
                    shown(&whole)
                ),
                help,
            )
        }
        Misuse::UnknownEntryPoint { name } => {
            let known = EntryPoint::ALL.iter().map(|one| one.export().to_owned());
            let help = like(name, HostInterface::ENTRY_PREFIX, known.collect()).unwrap_or_else(|| {
                format!(
                    "give the export another name; those that begin with `{}` are kept for what \
                     the host calls",
                    HostInterface::ENTRY_PREFIX
                )
            });
            (
                ProblemCode::UnknownEntryPoint,
                format!(
                    "the module exports `{}`, which the host does not call",
                    shown(name)
                ),
                help,
            )
        }
        Misuse::WrongType {
            name,
            expected,
            found,
        } => (
            ProblemCode::WrongImportType,
            format!("`{name}` must be {expected}, but is {found} in the module"),
            "declare it in the extension's source as the host interface has it".to_owned(),
        ),
        Misuse::NotRequested { capability } => (
            ProblemCode::CapabilityNotRequested,
            format!(
                "the module uses the capability `{capability}`, which its manifest does not request"
            ),
            format!(
                "add this to extension.toml:\n\n[capabilities.{capability}]\nneed = \"required\""
            ),
        ),
        Misuse::NoMemory => (
            ProblemCode::NoMemory,
            format!(
                "the module calls functions that read its memory, and exports none as `{}`",
                HostInterface::MEMORY
            ),
            format!("export the module's memory as `{}`", HostInterface::MEMORY),
        ),
        Misuse::NotForKind { name, only } => (
            ProblemCode::NotForKind,
            format!("the module uses or exports `{name}`, which only a {only} may"),
            format!("build the module without it, or make the extension a {only}"),
        ),
        Misuse::NoRoute => (
            ProblemCode::RoutesWithoutHandler,
            format!(
                "the module exports no `{}`, by which a theme answers its routes",
                EntryPoint::Route.export()
            ),
            format!(
                "export the function `{}` of type {}",
                EntryPoint::Route.export(),
                EntryPoint::Route.signature()
            ),
        ),
    };
    Problem::new(code, path, message).help(Some(help))
}
