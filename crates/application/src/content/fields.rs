//! Reading custom field values from parsed TOML or YAML, as a field's declaration types them
//! (specs/013-custom-content-types research R5): the values of `fields` in front matter, and
//! the `default`, `min`, and `max` of a declaration in `site.toml`.

use std::collections::BTreeSet;
use std::path::Path;

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentPath, ContentType, ContentTypes, Decimal, FeaturedImage,
    FieldDeclaration, FieldName, FieldProblem, FieldText, FieldType, FieldValue, Fields,
    WrittenDate,
};

use crate::configuration::validate::code_of;
use crate::configuration::walk::{Leaf, shown, suggestion};
use crate::configuration::{Key, Node, Position, Problem, ProblemCode, Value};

/// Why a node is not a value of a field's type.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NotAValue {
    /// A value of another kind than the type's, or a single value where a list is needed, or
    /// the reverse.
    WrongType {
        /// What was expected.
        expected: String,
        /// What was found, with an article.
        found: &'static str,
    },
    /// A value of the right kind that its type refuses.
    Invalid(InvalidValue),
    /// A reference whose kind is not one of the site's.
    UnknownKind {
        /// The kind written.
        kind: String,
    },
}

/// What the site gives values meaning: dates are in its time zone, and references name its
/// kinds.
#[derive(Clone, Copy)]
pub(crate) struct ValueRules<'a> {
    /// The site's time zone.
    pub zone: &'a TimeZoneName,
    /// The site's kinds.
    pub types: &'a ContentTypes,
}

/// The value `node` gives a field of `field_type`, a list of them when `list`: `None` for an
/// empty list, which is no value; or where it is not one, and why.
pub(crate) fn field_value(
    node: &Node,
    field_type: FieldType,
    list: bool,
    rules: ValueRules<'_>,
) -> Result<Option<FieldValue>, (Position, NotAValue)> {
    match (list, &node.value) {
        (true, Value::Array(nodes)) if nodes.is_empty() => Ok(None),
        (true, Value::Array(nodes)) => nodes
            .iter()
            .map(|node| single(node, field_type, rules))
            .collect::<Result<Vec<_>, _>>()
            .map(|values| Some(FieldValue::List(values))),
        (true, other) => Err((
            node.position,
            NotAValue::WrongType {
                expected: format!("an array of {}", field_type.expected()),
                found: other.kind(),
            },
        )),
        (false, _) => single(node, field_type, rules).map(Some),
    }
}

/// The single value `node` gives a field of `field_type`.
fn single(
    node: &Node,
    field_type: FieldType,
    rules: ValueRules<'_>,
) -> Result<FieldValue, (Position, NotAValue)> {
    let invalid = |error| (node.position, NotAValue::Invalid(error));
    match (field_type, &node.value) {
        (FieldType::Text, Value::String(text)) => FieldText::new(text.as_str())
            .map(FieldValue::Text)
            .map_err(invalid),
        (FieldType::LongText, Value::String(text)) => FieldText::new(text.as_str())
            .map(FieldValue::LongText)
            .map_err(invalid),
        (FieldType::Integer, Value::Integer(number)) => Ok(FieldValue::Integer(*number)),
        (FieldType::Decimal, Value::Float(number)) => Decimal::new(*number)
            .map(FieldValue::Decimal)
            .map_err(invalid),
        (FieldType::Decimal, Value::Integer(number)) => {
            // Every i64 reads as the nearest f64, which is finite.
            Decimal::new(number.to_string().parse().unwrap_or_default())
                .map(FieldValue::Decimal)
                .map_err(invalid)
        }
        (FieldType::Boolean, Value::Boolean(value)) => Ok(FieldValue::Boolean(*value)),
        (FieldType::Date, Value::DateTime(text)) => WrittenDate::parse(text)
            .and_then(|written| ContentDate::new(written, rules.zone))
            .map(FieldValue::Date)
            .map_err(invalid),
        (FieldType::Choice, Value::String(text)) => Ok(FieldValue::Choice(text.clone())),
        (FieldType::Address, Value::String(text)) => FieldValue::address(text).map_err(invalid),
        (FieldType::Media, Value::String(text)) => FeaturedImage::parse(text)
            .map(FieldValue::Media)
            .map_err(invalid),
        (FieldType::Reference, Value::String(text)) => {
            reference(text, rules.types).map_err(|reason| (node.position, reason))
        }
        (_, other) => Err((
            node.position,
            NotAValue::WrongType {
                expected: field_type.expected().to_owned(),
                found: other.kind(),
            },
        )),
    }
}

/// The item `text`, written `<kind>/<path>`, names.
fn reference(text: &str, types: &ContentTypes) -> Result<FieldValue, NotAValue> {
    let (kind, path) = text
        .split_once('/')
        .ok_or(NotAValue::Invalid(InvalidValue::Malformed {
            reason: "must be the kind and path of an item, such as `recipes/2026/soup`",
        }))?;
    let kind = types.kind_of(kind).ok_or_else(|| NotAValue::UnknownKind {
        kind: kind.to_owned(),
    })?;
    ContentPath::new(path)
        .map(|path| FieldValue::Reference(ContentId::new(kind, path)))
        .map_err(NotAValue::Invalid)
}

/// The custom fields of an item, and where each value is written.
pub(crate) type ItemFields = (Fields, Vec<(FieldName, Position)>);

/// The help of a `fields` that is not a table.
const FIELDS_HELP: &str =
    "write the item's custom fields as a table under `fields`, one key a field";

/// The custom fields the front matter of an item of `declared`, in the file `path`, gives in
/// its `fields` table, `leaf`, and where each value is written; or every problem of them. An
/// empty list is no value. Defaults are not added: they are values of the declaration.
pub(crate) fn item_fields(
    path: &Path,
    leaf: Option<&Leaf<'_>>,
    declared: &ContentType,
    rules: ValueRules<'_>,
) -> Result<ItemFields, Vec<Problem>> {
    let entries = match leaf {
        None => &[][..],
        Some(leaf) => leaf.table().map_err(|problems| {
            problems
                .into_iter()
                .map(|problem| problem.help(Some(FIELDS_HELP.to_owned())))
                .collect::<Vec<_>>()
        })?,
    };
    let mut problems = Vec::new();
    let mut values = Vec::new();
    let mut places = Vec::new();
    let mut given = BTreeSet::new();
    for (key, node) in entries {
        let field = FieldName::new(&key.name)
            .ok()
            .and_then(|name| declared.field(&name));
        let Some(field) = field else {
            problems.push(unknown(path, key, declared));
            continue;
        };
        let value = match field_value(node, field.field_type(), field.options().list, rules) {
            Ok(Some(value)) => value,
            Ok(None) => continue,
            Err((at, reason)) => {
                given.insert(field.name());
                problems.push(not_a_value(path, field, declared, at, reason));
                continue;
            }
        };
        given.insert(field.name());
        match field.check(&value) {
            Ok(()) => {
                places.push((field.name().clone(), node.position));
                values.push((field.name().clone(), value));
            }
            Err(problem) => problems.push(refused(path, field, declared, node.position, &problem)),
        }
    }
    problems.extend(
        declared
            .fields()
            .iter()
            .filter(|field| field.options().required && !given.contains(field.name()))
            .map(|field| missing(path, leaf, field, declared)),
    );
    if problems.is_empty() {
        Ok((values.into_iter().collect(), places))
    } else {
        Err(problems)
    }
}

/// The help of a problem with a value of `field`, of `declared`.
fn value_help(field: &FieldDeclaration, declared: &ContentType) -> String {
    format!(
        "change the value, or the field's declaration `[fields.{}.{}]` in site.toml",
        declared.kind().folder(),
        field.name()
    )
}

/// The problem with the field `key`, which `declared` does not declare.
fn unknown(path: &Path, key: &Key, declared: &ContentType) -> Problem {
    let kind = declared.kind();
    let kind = kind.folder();
    let names = declared.fields().iter().map(|field| field.name().as_str());
    let help = suggestion(&key.name, names).map_or_else(
        || {
            format!(
                "declare it in site.toml as `[fields.{kind}.{}]`",
                shown(&key.name)
            )
        },
        |name| format!("did you mean `{name}`?"),
    );
    Problem::new(
        ProblemCode::UnknownSetting,
        path,
        format!("{kind} have no field `{}`", shown(&key.name)),
    )
    .at(key.position)
    .setting(format!("fields.{}", shown(&key.name)))
    .help(Some(help))
}

/// The problem with a node that is no value of `field`, at `at`.
fn not_a_value(
    path: &Path,
    field: &FieldDeclaration,
    declared: &ContentType,
    at: Position,
    reason: NotAValue,
) -> Problem {
    let setting = format!("fields.{}", field.name());
    let problem = match reason {
        NotAValue::WrongType { expected, found } => Problem::new(
            ProblemCode::WrongType,
            path,
            format!("`{setting}` must be {expected}, but is {found}"),
        )
        .expected(expected),
        NotAValue::Invalid(error) => {
            Problem::new(code_of(&error), path, format!("`{setting}` {error}"))
        }
        NotAValue::UnknownKind { kind } => Problem::new(
            ProblemCode::WrongKind,
            path,
            format!(
                "`{setting}` names the kind `{}`, which this site does not have",
                shown(&kind)
            ),
        ),
    };
    problem
        .at(at)
        .setting(setting)
        .help(Some(value_help(field, declared)))
}

/// The problem with a value of `field`, at `at`, that a rule of the field refuses.
fn refused(
    path: &Path,
    field: &FieldDeclaration,
    declared: &ContentType,
    at: Position,
    problem: &FieldProblem,
) -> Problem {
    let code = if matches!(problem, FieldProblem::ReferenceKind { .. }) {
        ProblemCode::WrongKind
    } else {
        ProblemCode::InvalidValue
    };
    let setting = format!("fields.{}", field.name());
    Problem::new(code, path, format!("`{setting}` {problem}"))
        .at(at)
        .setting(setting)
        .help(Some(value_help(field, declared)))
}

/// The problem of an item of `declared` without the required `field`, at its `fields` table.
fn missing(
    path: &Path,
    leaf: Option<&Leaf<'_>>,
    field: &FieldDeclaration,
    declared: &ContentType,
) -> Problem {
    let setting = format!("fields.{}", field.name());
    let problem = Problem::new(
        ProblemCode::MissingSetting,
        path,
        format!("`{setting}` is required for {}", declared.kind().folder()),
    )
    .setting(&setting)
    .expected(field.field_type().expected())
    .help(Some(format!("add `{}` under `fields`", field.name())));
    match leaf {
        Some(leaf) => problem.at(leaf.node.position),
        None => problem,
    }
}

/// `problem` with help to move a field under `fields`, when it is an unknown setting of the
/// front matter named after a field `declared` declares.
pub(crate) fn moved_field_help(problem: Problem, declared: &ContentType) -> Problem {
    let field = problem
        .setting
        .as_deref()
        .filter(|_| problem.code == ProblemCode::UnknownSetting)
        .and_then(|name| FieldName::new(name).ok())
        .filter(|name| declared.field(name).is_some());
    match field {
        Some(name) => problem.help(Some(format!(
            "custom fields go under `fields`: move `{name}` there"
        ))),
        None => problem,
    }
}
