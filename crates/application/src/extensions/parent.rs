//! What the manifest of a child theme says about its parent, and what it cannot have
//! (specs/033-child-themes contracts/configuration.md).

use domain::extension::{Capability, ExtensionKind, Parent, VersionRange};
use domain::policy::ExtensionId;

use crate::configuration::walk::{Leaf, Walk, shown, take};
use crate::configuration::{Position, Problem, ProblemCode, Value};

/// The table that makes a theme a child.
pub(super) const PARENT: &str = "parent";

/// The table with what a child gives the settings of its parent.
pub(crate) const DEFAULTS: &str = "defaults";

/// The setting that names the parent.
pub(crate) const PARENT_ID: &str = "parent.id";

/// The setting with the versions of the parent.
pub(crate) const PARENT_VERSION: &str = "parent.version";

/// The settings that are for a theme with code, each with what a child does instead.
const OF_CODE: [(&str, &str); 8] = [
    ("routes", "the parent answers, on its routes"),
    ("events", "the parent gets the events that it subscribes to"),
    ("emits", "only plugins define events"),
    ("listens", "only plugins listen to others"),
    ("endpoints", "only plugins have endpoints"),
    ("services", "only plugins call services"),
    ("discovery", "the parent says what crawlers may not read"),
    (
        "templates.hierarchy",
        "the parent says whether WhisperCMS chooses the templates",
    ),
];

/// Whether the manifest that `walk` reads is that of a child theme, of an extension of `kind`.
pub(super) fn is_child(walk: &Walk<'_>, kind: Option<ExtensionKind>) -> bool {
    kind != Some(ExtensionKind::Plugin) && walk.table_at(PARENT).is_some()
}

/// The parent that the manifest that `walk` reads names, of the extension `id` of `kind`. Adds to
/// `problems` what is wrong with it, and what a child must not have.
pub(super) fn parent(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    id: Option<&ExtensionId>,
    problems: &mut Vec<Problem>,
) -> Option<Parent> {
    let named = walk.table_at(PARENT);
    let defaults = walk.leaf(DEFAULTS);
    if !is_child(walk, kind) {
        problems.extend(named.map(|at| no_child(walk, PARENT, at, kind)));
        let without = defaults.map(|leaf| no_child(walk, DEFAULTS, leaf.node.position, kind));
        problems.extend(without);
        return None;
    }
    problems.extend(
        defaults
            .and_then(|leaf| leaf.table().err())
            .into_iter()
            .flatten(),
    );
    let missing = [PARENT_ID, PARENT_VERSION]
        .into_iter()
        .filter(|name| walk.leaf(name).is_none());
    problems.extend(missing.zip(named.into_iter().cycle()).map(|(name, at)| {
        let message = format!("the required setting `{name}` is missing");
        Problem::new(ProblemCode::MissingSetting, walk.file_path(), message)
            .at(at)
            .setting(name)
            .help(Some(
                "write both, as in `id = \"whispercms/default\"` and `version = \"^0.1\"`"
                    .to_owned(),
            ))
    }));
    let named = take(
        walk.leaf(PARENT_ID).map(|leaf| parent_id(leaf, id)),
        problems,
    );
    let versions = walk.leaf(PARENT_VERSION);
    let versions = versions.map(|leaf| leaf.check(VersionRange::parse(leaf.string()?)));
    let versions = take(versions, problems);
    problems.extend(code(walk));
    named
        .zip(versions)
        .map(|(id, versions)| Parent { id, versions })
}

/// The parent in `leaf`, which is not `own`.
fn parent_id(leaf: &Leaf<'_>, own: Option<&ExtensionId>) -> Result<ExtensionId, Vec<Problem>> {
    let id = leaf.check(ExtensionId::parse(leaf.string()?))?;
    if Some(&id) == own {
        let message = "the theme names itself as its parent";
        let problem = Problem::new(ProblemCode::OwnParent, leaf.file, message);
        let help = "name the theme that it builds on, or delete `[parent]`";
        let problem = problem.at(leaf.node.position).setting(PARENT_ID);
        return Err(vec![problem.help(Some(help.to_owned()))]);
    }
    Ok(id)
}

/// The problem that what is no child theme has the table `name` at `position`.
fn no_child(
    walk: &Walk<'_>,
    name: &str,
    position: Position,
    kind: Option<ExtensionKind>,
) -> Problem {
    let plugin = kind == Some(ExtensionKind::Plugin);
    let (message, help) = if plugin {
        (
            format!("a plugin has `[{name}]`, which only themes with a parent have"),
            format!("delete `[{name}]`, or make it a theme"),
        )
    } else {
        (
            format!("the theme has `[{name}]`, which gives values to the settings of a parent, and names no parent"),
            "name the parent in `[parent]`, or give the theme's own settings a `default` in `[settings]`"
                .to_owned(),
        )
    };
    Problem::new(ProblemCode::NotAChild, walk.file_path(), message)
        .at(position)
        .setting(name)
        .help(Some(help))
}

/// A problem for each setting of the child theme that `walk` reads which only code has a use for.
fn code(walk: &Walk<'_>) -> Vec<Problem> {
    let problem = |at, setting: String, instead: &str| {
        let message =
            format!("a theme with a parent has `{setting}`, but no code that could use it");
        Problem::new(ProblemCode::ChildWithCode, walk.file_path(), message)
            .at(at)
            .help(Some(format!("delete it: {instead}")))
            .setting(setting)
    };
    let settings = OF_CODE.iter().filter_map(|(name, instead)| {
        let leaf = walk.leaf(name)?;
        Some(problem(leaf.node.position, (*name).to_owned(), instead))
    });
    let capabilities = walk.leaf("capabilities").map(|leaf| &leaf.node.value);
    let capabilities = match capabilities {
        Some(Value::Table(entries)) => entries.as_slice(),
        _ => &[],
    };
    let capabilities = capabilities.iter().filter(|(key, _)| {
        Capability::named(&key.name).is_some_and(|one| one != Capability::ReadSettings)
    });
    let capabilities = capabilities.map(|(key, _)| {
        let setting = format!("capabilities.{}", shown(&key.name));
        let instead =
            "a theme with a parent can only request `read-settings`, for settings of its own";
        problem(key.position, setting, instead)
    });
    settings.chain(capabilities).collect()
}
