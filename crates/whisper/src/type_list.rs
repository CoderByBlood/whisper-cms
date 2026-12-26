//! `whisper type list`: posts, pages, and every declared type, each with its custom fields and how
//! many items of it the content index holds (specs/013-custom-content-types/contracts/whisper-cli.md).

use std::fmt::Write as _;

use application::content::SiteRules;
use application::telemetry::Metrics;
use application::visibility::{ListedType, TypeListing, list_types};
use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, FieldDeclaration, FieldValue};
use serde_json::{Map, Value, json};

use crate::cli::TypeListArgs;
use crate::content_list::{Refusal, listed};
use crate::report::ExitStatus;

/// `whisper type list`.
pub fn run(args: &TypeListArgs, metrics: &impl Metrics) -> ExitStatus {
    listed(
        &args.instance,
        None,
        args.format,
        metrics,
        |store, commit, (site, components), _| {
            list_types(
                store,
                commit,
                SiteRules::of(site).with_components(components),
            )
            .map_err(Refusal::from)
        },
        human,
        json,
    )
}

/// The settings of `field` after its name and type, as `site.toml` writes them: `list`,
/// `required`, `queryable`, `searchable`, its label and default, then its rules.
fn traits(field: &FieldDeclaration) -> Vec<String> {
    let options = field.options();
    let flags = [
        ("list", options.list),
        ("required", options.required),
        ("queryable", options.queryable),
        ("searchable", options.searchable),
    ];
    let mut traits: Vec<String> = flags
        .into_iter()
        .filter(|(_, set)| *set)
        .map(|(name, _)| name.to_owned())
        .collect();
    traits.extend(
        options
            .label
            .as_ref()
            .map(|label| format!("label {}", label.as_str())),
    );
    traits.extend(
        options
            .default
            .as_ref()
            .map(|value| format!("default {value}")),
    );
    traits.extend(
        rules(field)
            .into_iter()
            .map(|(name, value)| format!("{name} {}", shown(&value))),
    );
    traits
}

/// `value` as the human listing shows it: a string without quotes, a list joined by `, `.
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(values) => values.iter().map(shown).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// The rules `field` declares, by their settings' names, in the order of docs/guide/configuration.md.
fn rules(field: &FieldDeclaration) -> Vec<(&'static str, Value)> {
    let rules = &field.options().rules;
    let count = |count: Option<usize>| count.map(|count| json!(count));
    let strings = |values: Vec<&str>| (!values.is_empty()).then(|| json!(values));
    [
        ("min_length", count(rules.min_length)),
        ("max_length", count(rules.max_length)),
        ("min", rules.min.as_ref().map(value)),
        ("max", rules.max.as_ref().map(value)),
        (
            "values",
            strings(rules.values.iter().map(String::as_str).collect()),
        ),
        (
            "kinds",
            strings(rules.kinds.iter().map(ContentKind::folder).collect()),
        ),
        ("min_count", count(rules.min_count)),
        ("max_count", count(rules.max_count)),
    ]
    .into_iter()
    .filter_map(|(name, value)| value.map(|value| (name, value)))
    .collect()
}

/// `value` as front matter writes it: numbers and booleans as such, a list as an array, and
/// every other value as a string.
fn value(value: &FieldValue) -> Value {
    match value {
        FieldValue::Integer(number) => json!(number),
        FieldValue::Decimal(number) => json!(number.get()),
        FieldValue::Boolean(value) => json!(value),
        FieldValue::List(values) => Value::Array(values.iter().map(self::value).collect()),
        other => json!(other.to_string()),
    }
}

/// `count` items: `1 item`, `2 items`.
fn items(count: u64) -> String {
    if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    }
}

/// The human listing.
fn human(listing: &TypeListing, _: &TimeZoneName) -> String {
    let fields = || listing.types.iter().flat_map(|t| t.content_type.fields());
    let names = fields()
        .map(|field| field.name().as_str().chars().count())
        .max()
        .unwrap_or(0);
    let types = fields()
        .map(|field| field.field_type().as_str().len())
        .max()
        .unwrap_or(0);
    let mut text = String::new();
    for (
        at,
        ListedType {
            content_type,
            items: count,
        },
    ) in listing.types.iter().enumerate()
    {
        let shape = if content_type.hierarchical() {
            "hierarchical"
        } else {
            "dated"
        };
        let _ = writeln!(
            text,
            "{}{}  {}  {shape}  {}",
            if at == 0 { "" } else { "\n" },
            content_type.kind().folder(),
            content_type.name().as_str(),
            items(*count)
        );
        if content_type.fields().is_empty() {
            text.push_str("  (no fields)\n");
        }
        for field in content_type.fields() {
            let line = format!(
                "  {:names$}  {:types$}  {}",
                field.name().as_str(),
                field.field_type().as_str(),
                traits(field).join("  ")
            );
            let _ = writeln!(text, "{}", line.trim_end());
        }
    }
    text
}

/// One field, as docs/schemas/content-types.schema.json describes it.
fn field_json(field: &FieldDeclaration) -> Value {
    let options = field.options();
    let rules: Map<String, Value> = rules(field)
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    json!({
        "name": field.name().as_str(),
        "label": field.label(),
        "type": field.field_type().as_str(),
        "list": options.list,
        "required": options.required,
        "queryable": options.queryable,
        "searchable": options.searchable,
        "default": options.default.as_ref().map(value),
        "rules": rules,
    })
}

/// The JSON listing, as docs/schemas/content-types.schema.json describes it.
fn json(listing: &TypeListing) -> Value {
    let types: Vec<Value> = listing
        .types
        .iter()
        .map(|listed| {
            let content_type = &listed.content_type;
            json!({
                "kind": content_type.kind().folder(),
                "name": content_type.name().as_str(),
                "hierarchical": content_type.hierarchical(),
                "items": listed.items,
                "fields": content_type.fields().iter().map(field_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "outcome": "listed",
        "commit": listing.commit.as_str(),
        "types": types,
    })
}
