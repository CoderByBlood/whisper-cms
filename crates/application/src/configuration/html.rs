//! The HTML that `site.toml` lets content hold beyond the built-in list: its `[html]` table
//! (specs/016-content-rendering research R8).

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::InvalidValue;
use domain::html::{AttributeName, ElementName, PermittedHtml};

use super::walk::{Leaf, Walk, shown, take};
use super::{FieldKind, Node, Position, Problem, ProblemCode, Value};

/// The help of attributes that are not written as a list of names.
const LIST_HELP: &str = "list the attributes' names, such as `[\"src\", \"width\"]`";

/// The help of a name HTML does not have.
const NAME_HELP: &str = "write the name as HTML has it, in lowercase";

/// The HTML `walk` permits; its problems go into `problems`.
pub(super) fn site_html(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<PermittedHtml> {
    let everywhere = take(
        Some(
            walk.leaf("html.attributes")
                .map_or(Ok(BTreeSet::new()), |leaf| {
                    attributes(leaf, &leaf.setting, leaf.node)
                }),
        ),
        problems,
    );
    let Some(leaf) = walk.leaf("html.elements") else {
        return PermittedHtml::built_in()
            .with(everywhere?, BTreeMap::new())
            .ok();
    };
    let elements = take(Some(elements(leaf)), problems);
    take(
        Some(
            PermittedHtml::built_in()
                .with(everywhere?, elements?)
                .map_err(|error| vec![refused(leaf, &leaf.setting, leaf.node.position, &error)]),
        ),
        problems,
    )
}

/// The elements of the table `leaf`, each with its attributes.
fn elements(
    leaf: &Leaf<'_>,
) -> Result<BTreeMap<ElementName, BTreeSet<AttributeName>>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut elements = BTreeMap::new();
    for (key, node) in leaf.table()? {
        let setting = format!("{}.{}", leaf.setting, shown(&key.name));
        let name = ElementName::parse(&key.name).map_err(|error| {
            let help = if ElementName::known(&key.name).is_some() {
                "remove it"
            } else {
                NAME_HELP
            };
            vec![refused(leaf, &setting, key.position, &error).help(Some(help.to_owned()))]
        });
        let name = take(Some(name), &mut problems);
        let own = take(Some(attributes(leaf, &setting, node)), &mut problems);
        elements.extend(name.zip(own));
    }
    if problems.is_empty() {
        Ok(elements)
    } else {
        Err(problems)
    }
}

/// The attributes that `node`, the value of `setting`, lists.
fn attributes(
    leaf: &Leaf<'_>,
    setting: &str,
    node: &Node,
) -> Result<BTreeSet<AttributeName>, Vec<Problem>> {
    let Value::Array(listed) = &node.value else {
        let message = format!(
            "`{setting}` must be {}, but is {}",
            FieldKind::StringArray.article(),
            node.value.kind()
        );
        return Err(vec![wrong_type(leaf, setting, node.position, message)]);
    };
    let mut problems = Vec::new();
    let mut names = BTreeSet::new();
    for entry in listed {
        let name = match &entry.value {
            Value::String(text) => AttributeName::parse(text).map_err(|error| {
                let help = if AttributeName::known(text).is_some() || text.starts_with("on") {
                    "remove it"
                } else {
                    NAME_HELP
                };
                let message = format!("a name in `{setting}` {error}");
                Problem::new(ProblemCode::InvalidValue, leaf.file, message)
                    .at(entry.position)
                    .setting(setting)
                    .help(Some(help.to_owned()))
            }),
            other => {
                let message = format!(
                    "each of `{setting}` must be a string, but one is {}",
                    other.kind()
                );
                Err(wrong_type(leaf, setting, entry.position, message))
            }
        };
        match name {
            Ok(name) => {
                names.insert(name);
            }
            Err(problem) => problems.push(problem),
        }
    }
    let most = PermittedHtml::built_in().with(names.clone(), BTreeMap::new());
    problems.extend(
        most.err()
            .map(|error| refused(leaf, setting, node.position, &error)),
    );
    if problems.is_empty() {
        Ok(names)
    } else {
        Err(problems)
    }
}

/// The problem of a value of `setting` at `position` that is not a list of names.
fn wrong_type(leaf: &Leaf<'_>, setting: &str, position: Position, message: String) -> Problem {
    Problem::new(ProblemCode::WrongType, leaf.file, message)
        .at(position)
        .setting(setting)
        .expected(FieldKind::StringArray.article())
        .help(Some(LIST_HELP.to_owned()))
}

/// The problem of `setting`, at `position`, that is refused for `error`.
fn refused(leaf: &Leaf<'_>, setting: &str, position: Position, error: &InvalidValue) -> Problem {
    Problem::new(
        ProblemCode::InvalidValue,
        leaf.file,
        format!("`{setting}` {error}"),
    )
    .at(position)
    .setting(setting)
    .help(Some("remove those no content uses".to_owned()))
}
