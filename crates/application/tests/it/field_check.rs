//! Contract tests of custom fields in front matter: `fields` checked against the declarations of
//! the item's kind, file by file through `validate_content_file` and site-wide through
//! `check_content` (specs/013-custom-content-types US2, research R5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::Path;

use application::configuration::{Invalid, Key, Node, Position, Problem, Value};
use application::content::{
    CheckedContent, ContentFile, FrontMatterFormat, SiteRules, check_content, validate_content_file,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentTypes, FieldDeclaration, FieldName, FieldOptions,
    FieldType, FieldValue, TypeSlug,
};
use support::{abs, entry, table, text};
use testkit::content::{sample_field_types, sample_taxonomies, sample_types};
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMetrics};

const FRONT: &str = "front matter\n";

fn recipes() -> ContentKind {
    ContentKind::Custom(TypeSlug::new("recipes").unwrap())
}

fn recipe_id(path: &str) -> ContentId {
    ContentId::new(recipes(), ContentPath::new(path).unwrap())
}

fn array(line: u32, values: Vec<Value>) -> Value {
    Value::Array(
        values
            .into_iter()
            .zip(0..)
            .map(|(value, n)| Node {
                position: Position::new(line, 20 + n * 10),
                value,
            })
            .collect(),
    )
}

/// The front matter of a draft recipe, with a `fields` table on line 4 holding `fields` from
/// line 5 when there are any.
fn recipe(fields: Vec<(&str, Value)>) -> Vec<(Key, Node)> {
    let mut entries = vec![
        entry(1, "title", text("Soup")),
        entry(2, "author", text("ana")),
    ];
    if !fields.is_empty() {
        let fields = fields
            .into_iter()
            .zip(5..)
            .map(|((name, value), line)| entry(line, name, value))
            .collect();
        entries.push(entry(4, "fields", table(fields)));
    }
    entries
}

/// The bytes of a file whose front matter is `front`, read by the fake as `entries`.
fn written(
    front_matter: FakeFrontMatter,
    front: &str,
    entries: Vec<(Key, Node)>,
) -> (FakeFrontMatter, String) {
    let root = Node {
        position: Position::new(1, 1),
        value: table(entries),
    };
    let front_matter = front_matter.with_document(FrontMatterFormat::Toml, front, root);
    (front_matter, format!("+++\n{front}+++\nThe body.\n"))
}

fn validate_with(
    types: &ContentTypes,
    id: &ContentId,
    entries: Vec<(Key, Node)>,
) -> Result<ContentFile, Invalid> {
    let (front_matter, bytes) = written(FakeFrontMatter::default(), FRONT, entries);
    validate_content_file(
        id,
        Path::new("/site/content/x.md"),
        bytes.as_bytes(),
        &front_matter,
        SiteRules {
            zone: &TimeZoneName::parse("Europe/London").unwrap(),
            taxonomies: &sample_taxonomies(),
            types,
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
    )
}

fn validate(entries: Vec<(Key, Node)>) -> Result<ContentFile, Invalid> {
    validate_with(&sample_field_types(), &recipe_id("2026/soup"), entries)
}

fn all(invalid: &Invalid) -> Vec<Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned())
        .collect()
}

/// A problem as (code, setting, line and column).
type Found = (&'static str, Option<String>, Option<(u32, u32)>);

/// Each problem as (code, setting, line, column).
fn found(invalid: &Invalid) -> Vec<Found> {
    all(invalid)
        .into_iter()
        .map(|p| {
            (
                p.code.as_str(),
                p.setting,
                p.position.map(|at| (at.line, at.column)),
            )
        })
        .collect()
}

/// The problems of a recipe giving the one field `name` the value `value`, on line 5.
fn one(name: &str, value: Value) -> Vec<Found> {
    found(&validate(recipe(vec![(name, value)])).unwrap_err())
}

fn name(text: &str) -> FieldName {
    FieldName::new(text).unwrap()
}

#[test]
fn a_value_of_each_type_is_read_and_an_empty_list_is_no_value() {
    let file = validate(recipe(vec![
        ("servings", Value::Integer(4)),
        ("rating", Value::Float(4.5)),
        (
            "cooked_on",
            Value::DateTime("2026-12-17T09:30:00Z".to_owned()),
        ),
        ("cuisine", text("thai")),
        ("vegan", Value::Boolean(true)),
        ("ingredients", array(10, vec![text("salt"), text("rice")])),
        ("related", array(11, Vec::new())),
        ("notes", text("Stir.\nServe.")),
        ("source", text("https://example.com/soup")),
        ("photo", text("2026/soup.jpg")),
    ]))
    .unwrap();
    let fields = &file.item.details().fields;
    assert_eq!(fields.len(), 9, "{fields:?}");
    assert_eq!(fields.get(&name("servings")), Some(&FieldValue::Integer(4)));
    assert_eq!(fields.get(&name("related")), None);
    let shown = |field: &str| fields.get(&name(field)).map(ToString::to_string);
    assert_eq!(shown("rating").as_deref(), Some("4.5"));
    assert_eq!(shown("cooked_on").as_deref(), Some("2026-12-17T09:30:00Z"));
    assert_eq!(shown("ingredients").as_deref(), Some("salt, rice"));
    assert_eq!(shown("photo").as_deref(), Some("2026/soup.jpg"));
    // A whole number is a decimal, and a reference names a kind and a path.
    let file = validate(recipe(vec![
        ("rating", Value::Integer(4)),
        ("related", array(5, vec![text("recipes/2026/stew")])),
    ]))
    .unwrap();
    let fields = &file.item.details().fields;
    assert_eq!(
        fields
            .get(&name("related"))
            .map(ToString::to_string)
            .as_deref(),
        Some("recipes/2026/stew")
    );
    assert_eq!(
        fields
            .get(&name("rating"))
            .map(ToString::to_string)
            .as_deref(),
        Some("4")
    );
    // Posts declare their own fields, and an item without `fields` has none.
    let post = ContentId::new(ContentKind::Post, ContentPath::new("2026/hello").unwrap());
    let mut entries = recipe(vec![("subtitle", text("A greeting"))]);
    entries.push(entry(
        3,
        "date",
        Value::DateTime("2026-12-17T00:00:00Z".to_owned()),
    ));
    let file = validate_with(&sample_field_types(), &post, entries).unwrap();
    assert_eq!(file.item.details().fields.len(), 1);
    let file = validate(recipe(Vec::new())).unwrap();
    assert!(file.item.details().fields.is_empty());
}

#[test]
fn a_date_that_is_not_in_utc_is_refused() {
    let invalid = validate(recipe(vec![(
        "cooked_on",
        Value::DateTime("2026-12-17T09:30:00+01:00".to_owned()),
    )]))
    .unwrap_err();
    let problem = &all(&invalid)[0];
    assert_eq!(
        problem.message,
        "`fields.cooked_on` must be a date and time in UTC, such as 2026-12-17T08:30:00Z"
    );
}

#[test]
fn a_value_of_the_wrong_type_is_refused_where_it_is_written() {
    let wrong = |field: &str, line: u32, column: u32| {
        vec![(
            "wrong-type",
            Some(format!("fields.{field}")),
            Some((line, column)),
        )]
    };
    for (field, value) in [
        ("servings", text("4")),
        ("rating", text("1.5")),
        ("vegan", text("yes")),
        ("cooked_on", text("2026-01-01")),
        ("cuisine", Value::Integer(1)),
        ("ingredients", text("salt")),
    ] {
        let column = u32::try_from(field.len()).unwrap() + 4;
        assert_eq!(one(field, value), wrong(field, 6, column), "{field}");
    }
    // An entry of a list is placed at itself.
    assert_eq!(
        one(
            "ingredients",
            array(5, vec![text("salt"), Value::Integer(1)])
        ),
        wrong("ingredients", 6, 30)
    );
    let problem = &all(&validate(recipe(vec![("servings", text("4"))])).unwrap_err())[0];
    assert_eq!(
        problem.message,
        "`fields.servings` must be an integer, but is a string"
    );
    assert_eq!(problem.expected.as_deref(), Some("an integer"));
    assert_eq!(
        problem.help.as_deref(),
        Some(
            "change the value, or the field's declaration `[fields.recipes.servings]` in site.toml"
        )
    );
}

#[test]
fn a_value_a_rule_refuses_is_an_invalid_value() {
    let list = |values: Vec<Value>| array(5, values);
    for (field, value, code, says) in [
        (
            "servings",
            Value::Integer(0),
            "invalid-value",
            "is below the minimum, 1",
        ),
        (
            "servings",
            Value::Integer(51),
            "invalid-value",
            "is above the maximum, 50",
        ),
        (
            "cuisine",
            text("greek"),
            "invalid-value",
            "must be one of `thai` or `french`",
        ),
        (
            "ingredients",
            list(vec![text("s")]),
            "invalid-value",
            "at least 2 characters",
        ),
        (
            "ingredients",
            list(vec![text("a\nb")]),
            "invalid-value",
            "must be one line",
        ),
        (
            "ingredients",
            list(vec![text("ab"), text("ab")]),
            "invalid-value",
            "the same value twice",
        ),
        (
            "source",
            text("http://example.com/"),
            "invalid-value",
            "must use `https`",
        ),
        ("photo", text("../x.jpg"), "invalid-value", "`fields.photo`"),
        ("notes", text(""), "invalid-value", "`fields.notes`"),
        (
            "rating",
            Value::Float(f64::INFINITY),
            "invalid-value",
            "`fields.rating`",
        ),
        (
            "cooked_on",
            Value::DateTime("2026-13-40".to_owned()),
            "invalid-value",
            "`fields.cooked_on`",
        ),
        (
            "related",
            list(vec![text("soup")]),
            "invalid-value",
            "kind and path",
        ),
        (
            "related",
            list(vec![text("recipes/")]),
            "invalid-value",
            "`fields.related`",
        ),
        (
            "related",
            list(vec![text("pages/about")]),
            "wrong-kind",
            "must name an item of `recipes`",
        ),
        (
            "related",
            list(vec![text("events/x")]),
            "wrong-kind",
            "the kind `events`",
        ),
    ] {
        let problems = all(&validate(recipe(vec![(field, value)])).unwrap_err());
        assert_eq!(problems.len(), 1, "{problems:?}");
        let problem = &problems[0];
        assert_eq!(problem.code.as_str(), code, "{problem:?}");
        assert_eq!(
            problem.setting.as_deref(),
            Some(format!("fields.{field}").as_str())
        );
        assert!(problem.message.contains(says), "{}", problem.message);
        assert!(
            problem.position.is_some() && problem.help.is_some(),
            "{problem:?}"
        );
    }
}

#[test]
fn an_unknown_field_suggests_the_closest_declared_one() {
    assert_eq!(
        one("serving", Value::Integer(4)),
        [(
            "unknown-setting",
            Some("fields.serving".to_owned()),
            Some((6, 1))
        )]
    );
    let problem = |field: &str| {
        all(&validate(recipe(vec![(field, Value::Integer(4))])).unwrap_err()).remove(0)
    };
    let close = problem("serving");
    assert_eq!(close.message, "recipes have no field `serving`");
    assert_eq!(close.help.as_deref(), Some("did you mean `servings`?"));
    let far = problem("Zebra");
    assert_eq!(
        far.help.as_deref(),
        Some("declare it in site.toml as `[fields.recipes.Zebra]`")
    );
}

#[test]
fn a_custom_field_at_the_top_level_is_moved_under_fields() {
    let mut entries = recipe(Vec::new());
    entries.push(entry(3, "servings", Value::Integer(4)));
    entries.push(entry(4, "flavour", text("salty")));
    let problems = all(&validate(entries).unwrap_err());
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(problems[0].code.as_str(), "unknown-setting");
    assert_eq!(
        problems[0].help.as_deref(),
        Some("custom fields go under `fields`: move `servings` there")
    );
    assert!(
        !problems[1]
            .help
            .as_deref()
            .unwrap_or_default()
            .contains("under `fields`")
    );
}

#[test]
fn fields_must_be_a_table() {
    let mut entries = recipe(Vec::new());
    entries.push(entry(4, "fields", text("servings")));
    let problems = all(&validate(entries).unwrap_err());
    assert_eq!(
        problems
            .iter()
            .map(|p| (p.code.as_str(), p.setting.as_deref()))
            .collect::<Vec<_>>(),
        [("wrong-type", Some("fields"))]
    );
    assert_eq!(
        problems[0].help.as_deref(),
        Some("write the item's custom fields as a table under `fields`, one key a field")
    );
}

/// `recipes` whose `servings` and `steps` (a list) are required and `cuisine` defaults to
/// `thai`.
fn required_types() -> ContentTypes {
    let declare = |field: &str, field_type, options| {
        FieldDeclaration::new(name(field), field_type, options).unwrap()
    };
    let required = |list| FieldOptions {
        list,
        required: true,
        ..FieldOptions::default()
    };
    let fields = vec![
        declare("servings", FieldType::Integer, required(false)),
        declare("steps", FieldType::Text, required(true)),
        declare(
            "cuisine",
            FieldType::Text,
            FieldOptions {
                default: Some(FieldValue::Text(
                    domain::content::FieldText::new("thai").unwrap(),
                )),
                ..FieldOptions::default()
            },
        ),
    ];
    sample_types().with_fields(recipes(), fields).unwrap()
}

#[test]
fn a_required_field_needs_a_value_and_defaults_are_not_added() {
    let id = recipe_id("2026/soup");
    let missing = |setting: &str, at| ("missing-setting", Some(setting.to_owned()), at);
    // Without `fields`, the problems have no place; with it, they are at the table.
    let invalid = validate_with(&required_types(), &id, recipe(Vec::new())).unwrap_err();
    assert_eq!(
        found(&invalid),
        [
            missing("fields.servings", None),
            missing("fields.steps", None)
        ]
    );
    let entries = recipe(vec![("steps", array(5, Vec::new()))]);
    let invalid = validate_with(&required_types(), &id, entries).unwrap_err();
    assert_eq!(
        found(&invalid),
        [
            missing("fields.servings", Some((5, 10))),
            missing("fields.steps", Some((5, 10)))
        ]
    );
    let problem = &all(&invalid)[0];
    assert_eq!(problem.message, "`fields.servings` is required for recipes");
    assert_eq!(
        problem.help.as_deref(),
        Some("add `servings` under `fields`")
    );
    // A value with a problem is not also missing.
    let entries = recipe(vec![
        ("servings", text("4")),
        ("steps", array(6, vec![text("Stir")])),
    ]);
    let invalid = validate_with(&required_types(), &id, entries).unwrap_err();
    assert_eq!(found(&invalid).len(), 1);
    let entries = recipe(vec![
        ("servings", Value::Integer(4)),
        ("steps", array(6, vec![text("Stir")])),
    ]);
    let file = validate_with(&required_types(), &id, entries).unwrap();
    assert_eq!(file.item.details().fields.get(&name("cuisine")), None);
}

fn repository() -> &'static Path {
    Path::new(abs("/site/repository"))
}

/// Checks a site of the recipes `entries`, each `(path, entries)`, and a post `2026/hello`.
fn check_site(recipes: Vec<(&str, Vec<(Key, Node)>)>) -> CheckedContent {
    let mut post = recipe(Vec::new());
    post.push(entry(
        3,
        "date",
        Value::DateTime("2026-12-17T00:00:00Z".to_owned()),
    ));
    let all = recipes
        .into_iter()
        .map(|(path, entries)| (format!("recipes/{path}.md"), entries))
        .chain([("posts/2026/hello.md".to_owned(), post)]);
    let (front_matter, files) = all.zip(0..).fold(
        (FakeFrontMatter::default(), FakeContentFiles::default()),
        |(front_matter, files), ((path, entries), n)| {
            let (front_matter, bytes) = written(front_matter, &format!("file {n}\n"), entries);
            let file = repository().join("content").join(path);
            (front_matter, files.with_file(&file, bytes))
        },
    );
    check_content(
        &files,
        application::content::Formats {
            front_matter: &front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &sample_taxonomies(),
            types: &sample_field_types(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    )
}

fn site_problems(checked: &CheckedContent) -> Vec<(&'static str, Option<String>, Option<u32>)> {
    checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter())
        .map(|p| {
            (
                p.code.as_str(),
                p.setting.clone(),
                p.position.map(|at| at.line),
            )
        })
        .collect()
}

#[test]
fn a_reference_must_name_an_item_of_a_kind_its_field_takes() {
    let related = |targets: &[&str]| {
        let mut entries = recipe(vec![(
            "related",
            array(5, targets.iter().map(|target| text(target)).collect()),
        )]);
        entries.push(entry(3, "slug", text(&targets.len().to_string())));
        entries
    };
    let checked = check_site(vec![
        ("2026/soup", related(&["recipes/2026/stew"])),
        (
            "2026/stew",
            related(&["recipes/2026/soup", "recipes/2026/stew"]),
        ),
        (
            "2026/bread",
            related(&["recipes/2026/cake", "recipes/2026/cake", "recipes/x"]),
        ),
    ]);
    assert_eq!(
        site_problems(&checked),
        [("invalid-value", Some("fields.related".to_owned()), Some(6))],
        "a list naming a value twice is refused in its file, whose references are then not checked"
    );
    let checked = check_site(vec![
        (
            "2026/bread",
            related(&["recipes/2026/cake", "recipes/x", "recipes/2026/soup"]),
        ),
        ("2026/soup", related(&["recipes/2026/bread"])),
    ]);
    let problems: Vec<Problem> = checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter().cloned())
        .collect();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(problems[0].code.as_str(), "unknown-reference");
    assert_eq!(
        problems[0].message,
        "`fields.related` names `recipes/2026/cake`, which is not an item"
    );
    assert_eq!(problems[1].position.map(|at| at.line), Some(6));
    let checked = check_site(vec![("2026/soup", related(&["posts/2026/hello"]))]);
    assert_eq!(
        site_problems(&checked),
        [("wrong-kind", Some("fields.related".to_owned()), Some(6))]
    );
}
