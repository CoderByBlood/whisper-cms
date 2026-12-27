//! The places outside the site where media are kept, in `site.toml`: `[library.<name>]` and `media.variants`
//! (specs/037-media-references contracts/configuration.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::media::{LibraryName, LibrarySource, LibrarySources, SourceValue};
use domain::policy::ExtensionId;
use domain::setting::SettingName;

use super::validate::{nested, not_a_table};
use super::walk::{Leaf, Walk, shown, suggestion, take};
use super::{Field, FieldKind, Key, LIBRARY_SCHEMA, Node, Problem, ProblemCode, SourceFile, Value};

/// The help of a problem with a source that has none of its own.
const HELP: &str = "write it as in `[library.photos]`, with `plugin = \"acme/photocloud\"` \
                    (docs/guide/media.md#media-with-a-service)";

/// The sources that `walk` names, whose problems go into `problems`. Whether their plugins are there, and ask for these
/// values, are questions to more than this file.
pub(super) fn site_library(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> LibrarySources {
    let before = problems.len();
    let all = take(walk.leaf("library").map(sources), problems).unwrap_or_default();
    // With a source that is wrong it is not known whether the name leads to one.
    let sound = problems.len() == before;
    let variants = walk.leaf("media.variants").map(|leaf| {
        let name = leaf.check(LibraryName::new(leaf.string()?))?;
        if sound && !all.contains_key(&name) {
            Err(vec![no_source(leaf, &name, &all)])
        } else {
            Ok(name)
        }
    });
    let variants = take(variants, problems);
    // Both are checked where they are read.
    LibrarySources::new(all, variants).unwrap_or_default()
}

/// The sources in the table `leaf`.
fn sources(leaf: &Leaf<'_>) -> Result<BTreeMap<LibraryName, LibrarySource>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut all = BTreeMap::new();
    for (key, node) in leaf.table()? {
        let setting = format!("library.{}", shown(&key.name));
        let named = LibraryName::new(&key.name).map_err(|error| {
            let message = format!("the name of `{setting}` {error}");
            let problem = Problem::new(ProblemCode::InvalidValue, leaf.file, message);
            vec![problem.at(key.position).setting(&setting)]
        });
        let name = take(Some(named), &mut problems);
        let source = take(Some(source(leaf, &setting, key, node)), &mut problems);
        all.extend(name.zip(source));
    }
    if all.len() > LibrarySources::MAX {
        let max = LibrarySources::MAX;
        problems.push(leaf.problem(&InvalidValue::TooMany { max }));
    }
    if problems.is_empty() {
        Ok(all)
    } else {
        Err(problems)
    }
}

/// The source in the table `node`, which `leaf` has as `setting`, by `key`.
fn source(
    leaf: &Leaf<'_>,
    setting: &str,
    key: &Key,
    node: &Node,
) -> Result<LibrarySource, Vec<Problem>> {
    if !matches!(node.value, Value::Table(_)) {
        return Err(vec![not_a_table(leaf, node, setting, "`plugin`")]);
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, LIBRARY_SCHEMA, leaf.layer, &[]);
    let mut problems = walk.problems.clone();
    let plugin = walk.leaf("plugin");
    let plugin = plugin.map(|leaf| leaf.check(ExtensionId::parse(leaf.string()?)));
    let plugin = take(plugin, &mut problems);
    let values = take(walk.leaf("values").map(values), &mut problems);
    let problems = problems.iter();
    let problems: Vec<_> = problems
        .map(|problem| nested(problem, setting, key.position, HELP))
        .collect();
    let source = plugin.map(|plugin| LibrarySource {
        plugin,
        values: values.unwrap_or_default(),
    });
    source.filter(|_| problems.is_empty()).ok_or(problems)
}

/// What a value is read as.
const VALUE: &Field = &Field {
    name: "values.<value>",
    kind: FieldKind::String,
    required: false,
    default: None,
    summary: "",
};

/// The values in the table `leaf`.
fn values(leaf: &Leaf<'_>) -> Result<BTreeMap<SettingName, SourceValue>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut values = BTreeMap::new();
    for (key, node) in leaf.table()? {
        let own = Leaf {
            file: leaf.file,
            field: VALUE,
            setting: format!("values.{}", shown(&key.name)),
            node,
            layer: leaf.layer,
        };
        let name = own.check(SettingName::new(&key.name));
        let value = match &node.value {
            Value::String(text) => own.check(SourceValue::new(text)),
            other => Err(vec![own.wrong_type(other)]),
        };
        let name = take(Some(name), &mut problems);
        values.extend(name.zip(take(Some(value), &mut problems)));
    }
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems)
    }
}

/// The problem that `name`, which `leaf` has, is none of the sources `all`.
fn no_source(
    leaf: &Leaf<'_>,
    name: &LibraryName,
    all: &BTreeMap<LibraryName, LibrarySource>,
) -> Problem {
    let near = suggestion(name.as_str(), all.keys().map(LibraryName::as_str));
    let help = near.map_or_else(
        || format!("name it as in `[library.{name}]`"),
        |near| format!("did you mean `{near}`?"),
    );
    let message = format!("`media.variants` names `{name}`, and there is no `[library.{name}]`");
    Problem::new(ProblemCode::InvalidValue, leaf.file, message)
        .at(leaf.node.position)
        .setting(&leaf.setting)
        .help(Some(help))
}
