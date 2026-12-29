//! What an extension declares about its settings: in its manifest, and in its project, from which the
//! manifest is made (specs/029-extension-configuration contracts/configuration.md, *Manifest*).

use domain::component::ComponentValue;
use domain::configuration::InvalidValue;
use domain::content::{FieldRules, FieldValue, NotOfType, Written};
use domain::extension::{Capability, Requests, ShownText};
use domain::setting::{
    About, GroupField, SettingDeclaration, SettingDeclarations, SettingName, SettingProblem,
    SettingType,
};

use super::super::tables::Paired;
use super::refused;
use crate::configuration::fields::{self, FieldLeaves, count, field_name, rule_problem, strings};
use crate::configuration::validate::{nested, not_a_table};
use crate::configuration::walk::{Leaf, Walk, shown, take};
use crate::configuration::{Field, FieldKind, Key, Node, Problem, ProblemCode, SourceFile, Value};
use crate::content::fields::written;

/// The settings of a declaration, a `[settings.<name>]` table of a manifest.
/// `docs/guide/extensions.md` has the same table, which a test compares.
pub const SETTING_SCHEMA: &[Field] = &[
    Field {
        name: "type",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The type of its value, or `group`.",
    },
    Field {
        name: "label",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Its name for people, at most 200 characters.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it does, on one line of at most 500 characters.",
    },
    Field {
        name: "required",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether a site must give a value; not with a `default`.",
    },
    Field {
        name: "default",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The value when a site gives none; an array of tables for a group.",
    },
    Field {
        name: "list",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether its value is a list of values of its type; not for a group.",
    },
    Field {
        name: "min_count",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The fewest values of a list, or entries of a group.",
    },
    Field {
        name: "max_count",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The most values of a list, or entries of a group; at most 1000.",
    },
    Field {
        name: "min",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The least integer, number, or date.",
    },
    Field {
        name: "max",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The greatest integer, number, or date.",
    },
    Field {
        name: "min_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The fewest characters of a text.",
    },
    Field {
        name: "max_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The most characters of a text; at most 10000.",
    },
    Field {
        name: "values",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The values of a choice, which needs 1 to 100.",
    },
    Field {
        name: "fields",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The fields of each entry of a group, which needs some; declared as settings are, but never a group.",
    },
];

/// The settings of a value of a component, a `[components.<component>.values.<value>]` table of a manifest
/// (specs/036-content-components contracts/configuration.md).
pub const VALUE_SCHEMA: &[Field] = &[
    Field {
        name: "type",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "`text`, `integer`, `decimal`, `boolean`, `choice`, `date`, `address`, or `media`.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it is, on one line of at most 500 characters.",
    },
    Field {
        name: "required",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether every use must give it; not with a `default`.",
    },
    Field {
        name: "default",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The value when a use gives none. That of an `address` is a full `https` one or begins with `/`, that of a `media` is an `https` one.",
    },
    Field {
        name: "min",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The least `integer`, `decimal`, or `date`.",
    },
    Field {
        name: "max",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The greatest `integer`, `decimal`, or `date`.",
    },
    Field {
        name: "min_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The fewest characters of a `text`.",
    },
    Field {
        name: "max_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The most characters of a `text`; at most 10000.",
    },
    Field {
        name: "values",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The values of a `choice`, which needs 1 to 100.",
    },
];

/// The help of a problem inside a declaration that has none of its own.
const HELP: &str = "a setting has a `type`, and optionally `label`, `description`, `required` or `default`, \
     `list`, and the rules of its type (docs/guide/extensions.md#settings)";

/// The name of the type that is no type of a value.
const GROUP: &str = "group";

const READ: Paired = Paired {
    capability: Capability::ReadSettings,
    table: "settings",
    one: "setting",
    many: "settings",
    example: "declare each setting, as in `[settings.days]` with `type = \"integer\"`",
    code: ProblemCode::CapabilityNotRequested,
};

/// The settings that the manifest that `walk` reads declares, of an extension that requests `requests`,
/// if these could be read; nothing if any has a problem.
pub(in super::super) fn settings(
    walk: &Walk<'_>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<SettingDeclarations> {
    let leaf = walk.leaf("settings");
    let declared = leaf.map_or(Ok(SettingDeclarations::default()), |leaf| {
        read(leaf, Dates::OfToml)
    });
    let declared = take(Some(declared), problems);
    let known = requests.zip(declared.as_ref());
    problems.extend(
        known.and_then(|(requests, settings)| READ.unmatched(walk, requests, settings.is_empty())),
    );
    declared
}

/// The settings that a project declares in `node`, which `file` has as `setting`. JSON has no dates, so
/// each is a text there.
///
/// # Errors
///
/// Every problem, as a manifest with these declarations has it.
pub fn declarations(
    file: &std::path::Path,
    setting: &str,
    node: &Node,
) -> Result<SettingDeclarations, Vec<Problem>> {
    let field = MANIFEST_FIELD;
    let leaf = Leaf {
        file,
        field,
        setting: setting.to_owned(),
        node,
        layer: crate::configuration::walk::Layer::Manifest,
    };
    read(&leaf, Dates::OfText)
}

/// What a project's declarations are read as: the table `settings` of a manifest.
const MANIFEST_FIELD: &Field = &Field {
    name: "settings",
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "",
};

/// How the values of something are declared, and how problems with that are told.
struct Declares {
    /// The settings of a declaration.
    schema: &'static [Field],
    /// The types that one can have, without `group`.
    types: &'static [SettingType],
    /// Whether one can be a `group` too.
    groups: bool,
    /// The help of a problem inside a declaration that has none of its own.
    help: &'static str,
}

/// The settings of an extension.
const SETTINGS: Declares = Declares {
    schema: SETTING_SCHEMA,
    types: &SettingType::ALL,
    groups: true,
    help: HELP,
};

/// The fields of a group.
const FIELDS: Declares = Declares {
    groups: false,
    ..SETTINGS
};

/// The values of a component.
const VALUES: Declares = Declares {
    schema: VALUE_SCHEMA,
    types: &ComponentValue::TYPES,
    groups: false,
    help: "a value has a `type`, and optionally `description`, `required` or `default`, and the rules of its \
           type (docs/guide/components.md#values)",
};

/// The values that the table `leaf` of a component declares.
pub(in super::super) fn values(
    leaf: &Leaf<'_>,
    dates: Dates,
) -> Result<Vec<ComponentValue>, Vec<Problem>> {
    all(leaf, |setting, key, node| {
        with_leaves(
            &VALUES,
            leaf,
            (setting, key, node),
            |leaves, name, problems| {
                let field = single(&VALUES, leaves, key, name, dates, problems)?;
                let value = ComponentValue::new(field);
                let value = value.map_err(|error| vec![fields::refused(leaves, key, &error)]);
                take(Some(value), problems)
            },
        )
    })
}

/// How dates are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Dates {
    /// As TOML has them, without quotes.
    OfToml,
    /// As texts.
    OfText,
}

impl Dates {
    /// The value at `node` of a setting of `of`.
    fn written(self, node: &Node, of: SettingType) -> Written<'_> {
        self.dated(written(node), of)
    }

    /// `value` with its texts as dates, if they are meant as such.
    fn dated(self, value: Written<'_>, of: SettingType) -> Written<'_> {
        match value {
            Written::Text(text) if self == Self::OfText && of == SettingType::Date => {
                Written::Date(text)
            }
            Written::List(items) => {
                Written::List(items.into_iter().map(|item| self.dated(item, of)).collect())
            }
            other => other,
        }
    }

    /// The entries at `node` of a group with `fields`.
    fn entries<'a>(self, node: &'a Node, fields: &[GroupField]) -> Written<'a> {
        let entry = |entry| match entry {
            Written::Table(values) => {
                let values = values.into_iter().map(|(name, value)| {
                    let field = fields.iter().find(|field| field.name().as_str() == name);
                    // What is no field stays as it is, and is refused as such.
                    let of = field.map_or(SettingType::Text, |field| field.single().setting_type());
                    (name, self.dated(value, of))
                });
                Written::Table(values.collect())
            }
            other => other,
        };
        match written(node) {
            Written::List(entries) => Written::List(entries.into_iter().map(entry).collect()),
            other => other,
        }
    }
}

/// The settings that the table `leaf` declares.
fn read(leaf: &Leaf<'_>, dates: Dates) -> Result<SettingDeclarations, Vec<Problem>> {
    let declared = all(leaf, |setting, key, node| {
        with_leaves(
            &SETTINGS,
            leaf,
            (setting, key, node),
            |leaves, name, problems| declared(leaves, key, name, dates, problems),
        )
    })?;
    SettingDeclarations::new(declared).map_err(|error| {
        let code = match error {
            InvalidValue::TooMany { .. } => ProblemCode::TooManySettings,
            _ => ProblemCode::InvalidValue,
        };
        let message = format!("`{}`, with the fields of groups, {error}", leaf.setting);
        let help = "a setting may be a list or a group, which has many values in one";
        vec![
            Problem::new(code, leaf.file, message)
                .at(leaf.node.position)
                .setting(&leaf.setting)
                .help(Some(help.to_owned())),
        ]
    })
}

/// What `read` makes of each entry of the table `leaf`, or every problem of them.
fn all<T>(
    leaf: &Leaf<'_>,
    read: impl Fn(&str, &Key, &Node) -> Result<T, Vec<Problem>>,
) -> Result<Vec<T>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut found = Vec::new();
    for (key, node) in leaf.table()? {
        let setting = format!("{}.{}", leaf.setting, shown(&key.name));
        found.extend(take(Some(read(&setting, key, node)), &mut problems));
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(problems)
    }
}

/// What `read` makes of the declaration at `node`, which `leaf` has as `setting`, given its settings and
/// its name. A problem of either refuses it.
fn with_leaves<T>(
    declares: &Declares,
    leaf: &Leaf<'_>,
    (setting, key, node): (&str, &Key, &Node),
    read: impl FnOnce(&FieldLeaves<'_>, Option<SettingName>, &mut Vec<Problem>) -> Option<T>,
) -> Result<T, Vec<Problem>> {
    let name = field_name(leaf, "setting", setting, key);
    if !matches!(node.value, Value::Table(_)) {
        let table = not_a_table(leaf, node, setting, "a `type`");
        return Err(name.err().into_iter().flatten().chain([table]).collect());
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let leaves = FieldLeaves {
        file: leaf.file,
        setting: setting.to_owned(),
        walk: Walk::new(&file, declares.schema, leaf.layer, &[]),
        layer: leaf.layer,
        help: declares.help,
    };
    let mut problems: Vec<Problem> = leaves
        .walk
        .problems
        .iter()
        .map(|problem| nested(problem, setting, key.position, declares.help))
        .collect();
    // A name that is refused does not hide what else is wrong.
    let name = take(Some(name), &mut problems);
    read(&leaves, name, &mut problems)
        .filter(|_| problems.is_empty())
        .ok_or(problems)
}

/// The setting that `leaves` declares.
fn declared(
    leaves: &FieldLeaves<'_>,
    key: &Key,
    name: Option<SettingName>,
    dates: Dates,
    problems: &mut Vec<Problem>,
) -> Option<SettingDeclaration> {
    let of = leaves.get("type");
    let is_group = of
        .as_ref()
        .is_some_and(|leaf| leaf.string().is_ok_and(|text| text == GROUP));
    if is_group {
        group(leaves, key, name, dates, problems)
    } else {
        single(&SETTINGS, leaves, key, name, dates, problems).map(SettingDeclaration::from)
    }
}

/// What `leaves` says to people, and whether a value is needed.
fn about(leaves: &FieldLeaves<'_>, problems: &mut Vec<Problem>) -> About {
    let mut text = |name: &str, most| {
        let leaf = leaves.get(name);
        let text = leaf.as_ref().map(|leaf| {
            let text = leaf.string()?;
            leaf.check(ShownText::new(text, most))
        });
        take(text, problems)
    };
    About {
        label: text("label", ShownText::NAME),
        description: text("description", ShownText::DESCRIPTION),
        required: flag(leaves, "required", problems),
    }
}

/// The setting `name`, which is `true` or `false`.
fn flag(leaves: &FieldLeaves<'_>, name: &str, problems: &mut Vec<Problem>) -> bool {
    let leaf = leaves.get(name);
    take(leaf.as_ref().map(Leaf::boolean), problems).unwrap_or_default()
}

/// The setting `name`, which is a number of characters, values, or entries.
fn counted(leaves: &FieldLeaves<'_>, name: &str, problems: &mut Vec<Problem>) -> Option<usize> {
    let leaf = leaves.get(name);
    take(leaf.as_ref().map(count), problems)
}

/// The type that `leaf` names.
fn setting_type(declares: &Declares, leaf: &Leaf<'_>) -> Result<SettingType, Vec<Problem>> {
    leaf.string().and_then(|text| {
        let of = SettingType::parse(text).filter(|of| declares.types.contains(of));
        of.ok_or_else(|| {
            let types = declares.types.iter().map(|one| one.as_str());
            let types: Vec<_> = types.chain(declares.groups.then_some(GROUP)).collect();
            let setting = &leaf.setting;
            let message = if text == GROUP {
                format!("`{setting}` is `group`, which only a setting can be: a group has no groups in it")
            } else {
                format!("`{setting}` names no type: `{}`", shown(text))
            };
            vec![
                Problem::new(ProblemCode::InvalidValue, leaf.file, message)
                    .at(leaf.node.position)
                    .setting(&leaf.setting)
                    .expected(format!("one of `{}`", types.join("`, `"))),
            ]
        })
    })
}

/// The setting, or field of a group, that `leaves` declares with a single value or a list.
fn single(
    declares: &Declares,
    leaves: &FieldLeaves<'_>,
    key: &Key,
    name: Option<SettingName>,
    dates: Dates,
    problems: &mut Vec<Problem>,
) -> Option<GroupField> {
    let about = about(leaves, problems);
    let of = leaves.get("type");
    let of = take(
        of.as_ref().map(|leaf| setting_type(declares, leaf)),
        problems,
    )?;
    let list = flag(leaves, "list", problems);
    let mut bound = |name: &str| {
        let leaf = leaves.get(name);
        take(
            leaf.as_ref()
                .map(|leaf| bound(leaf, of, dates, leaves.help)),
            problems,
        )
    };
    let (min, max) = (bound("min"), bound("max"));
    let values = take(leaves.get("values").as_ref().map(strings), problems);
    let rules = FieldRules {
        min_length: counted(leaves, "min_length", problems),
        max_length: counted(leaves, "max_length", problems),
        min_count: counted(leaves, "min_count", problems),
        max_count: counted(leaves, "max_count", problems),
        min,
        max,
        values: values.unwrap_or_default(),
        ..FieldRules::default()
    };
    problems.extend(foreign(leaves, &["fields"], of.as_str()));
    let name = name.filter(|_| problems.is_empty())?;
    let make = |default: Option<&Written<'_>>| {
        let (name, about, rules) = (name.clone(), about.clone(), rules.clone());
        GroupField::new(name, about, (of, list), rules, default)
    };
    let default = leaves.get("default");
    let default = default.map(|leaf| (leaf.node, dates.written(leaf.node, of)));
    made(
        leaves,
        key,
        default.as_ref(),
        make,
        GroupField::check,
        problems,
    )
}

/// The group that `leaves` declares.
fn group(
    leaves: &FieldLeaves<'_>,
    key: &Key,
    name: Option<SettingName>,
    dates: Dates,
    problems: &mut Vec<Problem>,
) -> Option<SettingDeclaration> {
    let about = about(leaves, problems);
    let counts = (
        counted(leaves, "min_count", problems),
        counted(leaves, "max_count", problems),
    );
    let single_only = ["list", "min", "max", "min_length", "max_length", "values"];
    problems.extend(foreign(leaves, &single_only, GROUP));
    let fields = leaves.get("fields").map(|leaf| {
        all(&leaf, |setting, key, node| {
            with_leaves(
                &FIELDS,
                &leaf,
                (setting, key, node),
                |leaves, name, problems| single(&FIELDS, leaves, key, name, dates, problems),
            )
        })
    });
    let fields = fields.unwrap_or_else(|| {
        let missing = InvalidValue::RuleMissing {
            rule: "fields",
            field_type: GROUP,
        };
        Err(vec![fields::refused(leaves, key, &missing)])
    });
    let fields: Vec<GroupField> = take(Some(fields), problems)?;
    let name = name.filter(|_| problems.is_empty())?;
    let default = leaves.get("default");
    let default = default.map(|leaf| (leaf.node, dates.entries(leaf.node, &fields)));
    let make = |default: Option<&Written<'_>>| {
        let (name, about) = (name.clone(), about.clone());
        SettingDeclaration::group(name, about, fields.clone(), counts, default)
    };
    let check = SettingDeclaration::check;
    made(leaves, key, default.as_ref(), make, check, problems)
}

/// The declaration that `make` makes with the `default` at its place. What is wrong with the default is
/// found by `check`, each part at its place.
fn made<T>(
    leaves: &FieldLeaves<'_>,
    key: &Key,
    default: Option<&(&Node, Written<'_>)>,
    make: impl Fn(Option<&Written<'_>>) -> Result<T, InvalidValue>,
    check: impl Fn(
        &T,
        &Written<'_>,
    ) -> Result<Option<domain::setting::SettingValue>, Vec<SettingProblem>>,
    problems: &mut Vec<Problem>,
) -> Option<T> {
    let setting = format!("{}.default", leaves.setting);
    let checked = make(None).map_err(|error| vec![fields::refused(leaves, key, &error)]);
    let checked = checked.and_then(|bare| match default {
        None => Ok(bare),
        Some((node, value)) => {
            check(&bare, value).map_err(|wrong| {
                let wrong = wrong.iter();
                wrong
                    .map(|problem| {
                        let help = Some("change the default, or the rule".to_owned());
                        refused(leaves.file, &setting, node, problem).help(help)
                    })
                    .collect::<Vec<_>>()
            })?;
            make(Some(value)).map_err(|error| vec![fields::refused(leaves, key, &error)])
        }
    });
    take(Some(checked), problems)
}

/// The problems with those of the settings `names` that are there, which declarations of `of` do not have.
fn foreign(leaves: &FieldLeaves<'_>, names: &[&str], of: &'static str) -> Vec<Problem> {
    let there = names.iter().filter_map(|name| leaves.get(name));
    there
        .map(|leaf| rule_problem(&leaf, leaf.field.name, of, leaves.help))
        .collect()
}

/// A `min` or `max`: a value of the type, for a type with a range.
fn bound(
    leaf: &Leaf<'_>,
    of: SettingType,
    dates: Dates,
    help: &str,
) -> Result<FieldValue, Vec<Problem>> {
    let field_type = of.field_type();
    if !field_type.has_range() {
        return Err(vec![rule_problem(leaf, leaf.field.name, of.as_str(), help)]);
    }
    let value = dates.written(leaf.node, of);
    field_type.read(&value).map_err(|reason| {
        vec![match reason {
            NotOfType::Invalid(error) => leaf.problem(&error),
            NotOfType::WrongType => Problem::new(
                ProblemCode::WrongType,
                leaf.file,
                format!(
                    "`{}` must be {}, but is {}",
                    leaf.setting,
                    of.expected(),
                    leaf.node.value.kind()
                ),
            )
            .at(leaf.node.position)
            .setting(&leaf.setting)
            .expected(of.expected()),
        }]
    })
}
