//! What an extension requests and uses: the capabilities in its manifest, and the problems of a
//! module that does not fit them or the host interface (specs/021-extension-sandbox-host research
//! R6, R7).

use std::collections::BTreeSet;
use std::path::Path;

use domain::configuration::InvalidValue;
use domain::extension::{
    Capability, EntryPoint, HostInterface, Misuse, ModuleShape, Need, Requests,
};

use crate::configuration::validate::{nested, not_a_table};
use crate::configuration::walk::{Leaf, Walk, shown, suggestion, take};
use crate::configuration::{
    Field, FieldKind, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};

/// The settings of each capability that an extension requests, a `[capabilities.<name>]` table of
/// its manifest.
pub const CAPABILITY_SCHEMA: &[Field] = &[Field {
    name: "need",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "`required` if the extension cannot do without it, else `optional`.",
}];

/// The help of a problem inside a capability's table that has none of its own.
const NEED_HELP: &str =
    "write `need = \"required\"`, or `need = \"optional\"` if the extension can do without it";

/// The requests that the table `leaf` makes.
pub(super) fn requests(leaf: &Leaf<'_>) -> Result<Requests, Vec<Problem>> {
    let entries = leaf.table()?;
    let mut problems = Vec::new();
    let requests = entries
        .iter()
        .filter_map(|(key, node)| take(Some(request(leaf, key, node)), &mut problems))
        .collect();
    if problems.is_empty() {
        Ok(requests)
    } else {
        Err(problems)
    }
}

/// The request that `key` makes.
fn request(leaf: &Leaf<'_>, key: &Key, node: &Node) -> Result<(Capability, Need), Vec<Problem>> {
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
    let walk = Walk::new(&file, CAPABILITY_SCHEMA, leaf.layer, &[]);
    let need = walk.leaf("need").map(|leaf| {
        leaf.string().and_then(|text| {
            leaf.check(Need::named(text).ok_or(InvalidValue::Malformed {
                reason: "must be `required` or `optional`",
            }))
        })
    });
    let mut inner = walk.problems.clone();
    let need = take(need, &mut inner);
    let inner = inner.iter();
    problems.extend(inner.map(|problem| nested(problem, &setting, key.position, NEED_HELP)));
    capability
        .zip(need)
        .filter(|_| problems.is_empty())
        .ok_or(problems)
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

/// How the module at `path`, of `shape`, does not fit the host interface and the requests of its
/// manifest, if these could be read.
pub(super) fn misuses(
    path: &Path,
    shape: &ModuleShape,
    requests: Option<&Requests>,
) -> Vec<Problem> {
    // Without requests it cannot be told which are missing.
    let every = || {
        let all = Capability::ALL.iter();
        all.map(|one| (*one, Need::Optional)).collect()
    };
    let requests = requests.cloned().unwrap_or_else(every);
    let found: BTreeSet<Misuse> = HostInterface::misuses(shape, &requests);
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
                .map(|one| format!("{}.{}", one.capability.import_module(), one.name));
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
    };
    Problem::new(code, path, message).help(Some(help))
}
