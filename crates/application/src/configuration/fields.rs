//! The custom fields a site declares in `site.toml`, each a `[fields.<kind>.<name>]` table
//! (specs/013-custom-content-types research R1, R6).

use std::collections::BTreeSet;

use domain::configuration::InvalidValue;
use domain::content::{
    ContentKind, ContentTypes, FieldDeclaration, FieldName, FieldOptions, FieldRules, FieldType,
    FieldValue, TermName,
};

use super::validate::{code_of, nested, not_a_table};
use super::walk::{Leaf, Walk, shown, take};
use super::{FIELD_SCHEMA, Key, Node, Problem, ProblemCode, SourceFile, Value};
use crate::content::fields::{NotAValue, field_value};

/// The help of a problem inside a field's table that has none of its own.
const FIELD_HELP: &str = "a field has a `type`, and optionally `list`, `required`, `default`, `queryable`, \
     `searchable`, `label`, \
     and the rules of its type (docs/guide/configuration.md#custom-fields)";

/// `types` with the fields the `fields` table of `walk` declares, dates in `zone`; their
/// problems go into `problems`.
pub(super) fn site_fields(
    walk: &Walk<'_>,
    types: ContentTypes,
    problems: &mut Vec<Problem>,
) -> Option<ContentTypes> {
    match walk.leaf("fields") {
        None => Some(types),
        Some(leaf) => take(
            Some(
                leaf.table()
                    .and_then(|entries| declared_kinds(leaf, entries, types)),
            ),
            problems,
        ),
    }
}

/// `types` with the fields of each entry of the `fields` table.
fn declared_kinds(
    leaf: &Leaf<'_>,
    entries: &[(Key, Node)],
    types: ContentTypes,
) -> Result<ContentTypes, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut declared = Vec::new();
    for (key, node) in entries {
        match kind_fields(leaf, key, node, &types) {
            Ok(fields) => declared.push(fields),
            Err(found) => problems.extend(found),
        }
    }
    let types = declared
        .into_iter()
        .try_fold(types, |types, (key, kind, fields)| {
            types.with_fields(kind, fields).map_err(|error| {
                let setting = format!("fields.{}", key.name);
                vec![
                    Problem::new(code_of(&error), leaf.file, format!("`{setting}` {error}"))
                        .at(key.position)
                        .setting(setting)
                        .help(Some(FIELD_HELP.to_owned())),
                ]
            })
        });
    match types {
        Ok(types) if problems.is_empty() => Ok(types),
        Ok(_) => Err(problems),
        Err(found) => Err(problems.into_iter().chain(found).collect()),
    }
}

/// The kind `key` names and the fields its table declares.
fn kind_fields<'k>(
    leaf: &Leaf<'_>,
    key: &'k Key,
    node: &Node,
    types: &ContentTypes,
) -> Result<(&'k Key, ContentKind, Vec<FieldDeclaration>), Vec<Problem>> {
    let setting = format!("fields.{}", shown(&key.name));
    let kind = types.kind_of(&key.name).ok_or_else(|| {
        let kinds: Vec<String> = types.kinds().map(|k| format!("`{}`", k.folder())).collect();
        vec![
            Problem::new(
                ProblemCode::InvalidValue,
                leaf.file,
                format!("`{setting}` {}", InvalidValue::UnknownKind),
            )
            .at(key.position)
            .setting(&setting)
            .help(Some(format!(
                "use {}, or declare the type in `[types.{}]`",
                kinds.join(", "),
                shown(&key.name)
            ))),
        ]
    });
    let fields = match &node.value {
        Value::Table(entries) => {
            let mut problems = Vec::new();
            let mut fields = Vec::new();
            for (name, field) in entries {
                match declared_field(leaf, &setting, name, field, types) {
                    Ok(declared) => fields.push(declared),
                    Err(found) => problems.extend(found),
                }
            }
            if problems.is_empty() {
                Ok(fields)
            } else {
                Err(problems)
            }
        }
        _ => Err(vec![not_a_table(
            leaf,
            node,
            &setting,
            "a table for each field",
        )]),
    };
    match (kind, fields) {
        (Ok(kind), Ok(fields)) => Ok((key, kind, fields)),
        (kind, fields) => Err(kind
            .err()
            .into_iter()
            .flatten()
            .chain(fields.err().into_iter().flatten())
            .collect()),
    }
}

/// The settings of a field's table, or of another one that declares values as fields do.
pub(crate) struct FieldLeaves<'a> {
    pub(crate) file: &'a std::path::Path,
    /// The setting that the table is.
    pub(crate) setting: String,
    pub(crate) walk: Walk<'a>,
    pub(crate) layer: super::walk::Layer,
    /// The help of a problem that has none of its own.
    pub(crate) help: &'static str,
}

impl FieldLeaves<'_> {
    /// Its setting `name`, called by its whole name.
    pub(crate) fn get(&self, name: &str) -> Option<Leaf<'_>> {
        self.walk.leaf(name).map(|found| Leaf {
            file: self.file,
            field: found.field,
            setting: format!("{}.{name}", self.setting),
            node: found.node,
            layer: self.layer,
        })
    }
}

/// The name `key` of a `noun`, which is at `setting`.
pub(crate) fn field_name(
    leaf: &Leaf<'_>,
    noun: &str,
    setting: &str,
    key: &Key,
) -> Result<FieldName, Vec<Problem>> {
    FieldName::new(&key.name).map_err(|error| {
        let lower = key.name.to_lowercase().replace('-', "_");
        let help = FieldName::new(&lower).map_or_else(
            |_| "use 1–64 lowercase letters, digits, and `_`, starting with a letter".to_owned(),
            |_| format!("use `{lower}`"),
        );
        vec![
            Problem::new(
                code_of(&error),
                leaf.file,
                format!("the {noun} name `{}` {error}", shown(&key.name)),
            )
            .at(key.position)
            .setting(setting)
            .help(Some(help)),
        ]
    })
}

/// Checks the field `key` declares at `kind_setting`: its name, then its settings.
fn declared_field(
    leaf: &Leaf<'_>,
    kind_setting: &str,
    key: &Key,
    node: &Node,
    types: &ContentTypes,
) -> Result<FieldDeclaration, Vec<Problem>> {
    let setting = format!("{kind_setting}.{}", shown(&key.name));
    let name = field_name(leaf, "field", &setting, key);
    let Value::Table(_) = &node.value else {
        return Err(name
            .err()
            .into_iter()
            .flatten()
            .chain([not_a_table(leaf, node, &setting, "a `type`")])
            .collect());
    };
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let leaves = FieldLeaves {
        file: leaf.file,
        setting: setting.clone(),
        walk: Walk::new(&file, FIELD_SCHEMA, leaf.layer, &[]),
        layer: leaf.layer,
        help: FIELD_HELP,
    };
    let mut problems: Vec<Problem> = leaves
        .walk
        .problems
        .iter()
        .map(|problem| nested(problem, &setting, key.position, FIELD_HELP))
        .collect();
    problems.extend(name.as_ref().err().cloned().unwrap_or_default());
    let field_type = take(leaves.get("type").as_ref().map(field_type), &mut problems);
    let options = field_type.and_then(|field_type| {
        take(Some(options(&leaves, field_type, types)), &mut problems)
            .map(|options| (field_type, options))
    });
    match (name, options) {
        (Ok(name), Some((field_type, options))) if problems.is_empty() => {
            FieldDeclaration::new(name, field_type, options)
                .map_err(|error| vec![refused(&leaves, key, &error)])
        }
        _ => Err(problems),
    }
}

/// The type `leaf` names.
fn field_type(leaf: &Leaf<'_>) -> Result<FieldType, Vec<Problem>> {
    leaf.string().and_then(|text| {
        FieldType::parse(text).ok_or_else(|| {
            let types: Vec<&str> = FieldType::ALL.iter().map(|t| t.as_str()).collect();
            vec![
                Problem::new(
                    ProblemCode::InvalidValue,
                    leaf.file,
                    format!("`{}` names no field type: `{}`", leaf.setting, shown(text)),
                )
                .at(leaf.node.position)
                .setting(&leaf.setting)
                .expected(format!("one of `{}`", types.join("`, `"))),
            ]
        })
    })
}

/// The settings of a field of `field_type` besides its name and type.
fn options(
    leaves: &FieldLeaves<'_>,
    field_type: FieldType,
    types: &ContentTypes,
) -> Result<FieldOptions, Vec<Problem>> {
    let mut problems = Vec::new();
    let flag = |name: &str, problems: &mut Vec<Problem>| {
        take(
            Some(leaves.get(name).as_ref().map_or(Ok(false), boolean)),
            problems,
        )
        .unwrap_or_default()
    };
    let list = flag("list", &mut problems);
    let required = flag("required", &mut problems);
    let queryable = flag("queryable", &mut problems);
    let searchable = flag("searchable", &mut problems);
    let count = |name: &str, problems: &mut Vec<Problem>| {
        take(leaves.get(name).as_ref().map(count), problems)
    };
    let (min_length, max_length) = (
        count("min_length", &mut problems),
        count("max_length", &mut problems),
    );
    let (min_count, max_count) = (
        count("min_count", &mut problems),
        count("max_count", &mut problems),
    );
    let bound = |name: &str, problems: &mut Vec<Problem>| {
        take(
            leaves
                .get(name)
                .as_ref()
                .map(|leaf| bound_value(leaf, field_type, types)),
            problems,
        )
    };
    let (min, max) = (bound("min", &mut problems), bound("max", &mut problems));
    let values =
        take(leaves.get("values").as_ref().map(strings), &mut problems).unwrap_or_default();
    let kinds = take(
        leaves.get("kinds").as_ref().map(|leaf| kinds(leaf, types)),
        &mut problems,
    )
    .unwrap_or_default();
    let label = take(
        leaves.get("label").as_ref().map(|leaf| {
            leaf.string()
                .and_then(|text| leaf.check(TermName::new(text)))
        }),
        &mut problems,
    );
    let default = take(
        leaves
            .get("default")
            .as_ref()
            .map(|leaf| value(leaf, field_type, list, types)),
        &mut problems,
    )
    .flatten();
    if problems.is_empty() {
        Ok(FieldOptions {
            list,
            required,
            default,
            rules: FieldRules {
                min_length,
                max_length,
                min,
                max,
                values,
                kinds,
                min_count,
                max_count,
            },
            queryable,
            searchable,
            label,
        })
    } else {
        Err(problems)
    }
}

/// A boolean setting.
fn boolean(leaf: &Leaf<'_>) -> Result<bool, Vec<Problem>> {
    match leaf.node.value {
        Value::Boolean(value) => Ok(value),
        ref other => Err(vec![leaf.wrong_type(other)]),
    }
}

/// A length or count: a whole number, which the field's declaration bounds. A negative number
/// is out of every bound.
pub(crate) fn count(leaf: &Leaf<'_>) -> Result<usize, Vec<Problem>> {
    leaf.integer()
        .map(|number| usize::try_from(number).unwrap_or_default())
}

/// A list of strings.
pub(crate) fn strings(leaf: &Leaf<'_>) -> Result<Vec<String>, Vec<Problem>> {
    match &leaf.node.value {
        Value::Array(nodes) => nodes
            .iter()
            .map(|node| match &node.value {
                Value::String(text) => Ok(text.clone()),
                other => Err(vec![leaf.wrong_type(other).at(node.position)]),
            })
            .collect(),
        other => Err(vec![leaf.wrong_type(other)]),
    }
}

/// The kinds a reference may name: each a kind of `types`.
fn kinds(leaf: &Leaf<'_>, types: &ContentTypes) -> Result<BTreeSet<ContentKind>, Vec<Problem>> {
    strings(leaf).and_then(|names| {
        names
            .iter()
            .map(|name| {
                types.kind_of(name).ok_or_else(|| {
                    vec![leaf.problem(&InvalidValue::UnknownKind).help(Some(format!(
                        "declare the type in `[types.{}]`",
                        shown(name)
                    )))]
                })
            })
            .collect()
    })
}

/// A `min` or `max`: a value of the field's type, for a type with a range.
fn bound_value(
    leaf: &Leaf<'_>,
    field_type: FieldType,
    types: &ContentTypes,
) -> Result<FieldValue, Vec<Problem>> {
    if field_type.has_range() {
        value(leaf, field_type, false, types)
            .map(|value| value.unwrap_or(FieldValue::Boolean(false)))
    } else {
        let rule = if leaf.field.name == "min" {
            "min"
        } else {
            "max"
        };
        Err(vec![rule_problem(
            leaf,
            rule,
            field_type.as_str(),
            FIELD_HELP,
        )])
    }
}

/// The problem with the rule `rule`, which fields of `field_type` do not have, at `leaf`.
pub(crate) fn rule_problem(
    leaf: &Leaf<'_>,
    rule: &'static str,
    field_type: &'static str,
    help: &str,
) -> Problem {
    let error = InvalidValue::RuleNotAllowed { rule, field_type };
    Problem::new(ProblemCode::UnknownSetting, leaf.file, error.to_string())
        .at(leaf.node.position)
        .setting(&leaf.setting)
        .help(Some(help.to_owned()))
}

/// A value of the field's type, a list when `list`: `None` for an empty list.
fn value(
    leaf: &Leaf<'_>,
    field_type: FieldType,
    list: bool,
    types: &ContentTypes,
) -> Result<Option<FieldValue>, Vec<Problem>> {
    field_value(leaf.node, field_type, list, types).map_err(|(position, reason)| {
        let problem = match reason {
            NotAValue::WrongType { expected, found } => Problem::new(
                ProblemCode::WrongType,
                leaf.file,
                format!("`{}` must be {expected}, but is {found}", leaf.setting),
            )
            .expected(expected),
            NotAValue::Invalid(error) => leaf.problem(&error),
            NotAValue::UnknownKind { kind } => leaf.problem(&InvalidValue::UnknownKind).help(Some(
                format!("`{}` is not a kind of this site", shown(&kind)),
            )),
        };
        vec![problem.at(position).setting(&leaf.setting)]
    })
}

/// The problem with a declaration the domain refuses, at the setting it is about.
pub(crate) fn refused(leaves: &FieldLeaves<'_>, key: &Key, error: &InvalidValue) -> Problem {
    let about = match error {
        InvalidValue::RuleNotAllowed { rule, .. } => Some(*rule),
        InvalidValue::DefaultRefused { .. } | InvalidValue::RequiredWithDefault => Some("default"),
        InvalidValue::NotQueryable { .. } => Some("queryable"),
        InvalidValue::NotSearchable { .. } => Some("searchable"),
        InvalidValue::TooMany { .. } | InvalidValue::Duplicate => Some("values"),
        _ => None,
    };
    let at = about.and_then(|name| leaves.get(name));
    let (setting, position) = at.as_ref().map_or_else(
        || (leaves.setting.clone(), key.position),
        |leaf| (leaf.setting.clone(), leaf.node.position),
    );
    let code = match error {
        InvalidValue::RuleNotAllowed { .. } => ProblemCode::UnknownSetting,
        InvalidValue::RuleMissing { .. } => ProblemCode::MissingSetting,
        other => code_of(other),
    };
    Problem::new(code, leaves.file, format!("`{setting}` {error}"))
        .at(position)
        .setting(setting)
        .help(Some(leaves.help.to_owned()))
}
