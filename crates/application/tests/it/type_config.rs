//! Contract tests of the content types a site declares in `site.toml`
//! (specs/013-custom-content-types research R1, US1).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Invalid, Key, Node, Position, Problem, Value, validate_site};
use domain::content::{ContentKind, ContentTypes, TypeSlug};
use support::{entry, file, site, site_entries, table, text};

/// A valid site with a `[types]` table holding `types` from line 20, and a `[taxonomies]` table
/// holding `taxonomies` from line 60.
fn site_declaring(
    types: Vec<(Key, Node)>,
    taxonomies: Vec<(Key, Node)>,
) -> Result<domain::configuration::SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    if !types.is_empty() {
        entries.push(entry(20, "types", table(types)));
    }
    if !taxonomies.is_empty() {
        entries.push(entry(60, "taxonomies", table(taxonomies)));
    }
    validate_site(&file(site(), entries))
}

/// The content types of a valid site declaring `types`.
fn types_of(types: Vec<(Key, Node)>) -> ContentTypes {
    site_declaring(types, Vec::new())
        .unwrap()
        .content_types()
        .clone()
}

/// A declaration named `slug`, on `line`, with `settings` on the lines after.
fn declared(line: u32, slug: &str, settings: Vec<(&str, Value)>) -> (Key, Node) {
    let entries = settings
        .into_iter()
        .zip(line + 1..)
        .map(|((name, value), at)| entry(at, name, value))
        .collect();
    entry(line, slug, table(entries))
}

/// A valid dated type named `slug`, on `line`.
fn dated(line: u32, slug: &str) -> (Key, Node) {
    declared(line, slug, vec![("name", text("Recipes"))])
}

/// A taxonomy `slug` on `line` classifying `kinds`.
fn taxonomy(line: u32, slug: &str, kinds: &[&str]) -> (Key, Node) {
    let kinds = Value::Array(
        kinds
            .iter()
            .map(|kind| Node {
                position: Position::new(line + 2, 10),
                value: text(kind),
            })
            .collect(),
    );
    declared(
        line,
        slug,
        vec![("name", text("Cuisines")), ("kinds", kinds)],
    )
}

/// Each problem as (code, setting, line).
fn found(invalid: &Invalid) -> Vec<(&'static str, Option<String>, Option<u32>)> {
    problems(invalid)
        .into_iter()
        .map(|p: Problem| (p.code.as_str(), p.setting, p.position.map(|at| at.line)))
        .collect()
}

fn problems(invalid: &Invalid) -> Vec<Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

fn kind(slug: &str) -> ContentKind {
    ContentKind::Custom(TypeSlug::new(slug).unwrap())
}

#[test]
fn a_site_without_types_has_posts_and_pages_only() {
    assert_eq!(types_of(Vec::new()), ContentTypes::default());
}

#[test]
fn declared_types_follow_posts_and_pages_by_slug() {
    let docs = declared(
        30,
        "docs",
        vec![
            ("name", text("Docs")),
            ("hierarchical", Value::Boolean(true)),
        ],
    );
    let types = types_of(vec![dated(20, "recipes"), docs]);
    let kinds: Vec<ContentKind> = types.kinds().collect();
    assert_eq!(
        kinds,
        [
            ContentKind::Post,
            ContentKind::Page,
            kind("docs"),
            kind("recipes")
        ]
    );
    let recipes = types.get(kind("recipes")).unwrap();
    assert_eq!(recipes.name().as_str(), "Recipes");
    assert!(!recipes.hierarchical(), "dated unless declared otherwise");
    assert_eq!(types.is_hierarchical(kind("docs")), Some(true));
    assert_eq!(types.kind_of("recipes"), Some(kind("recipes")));
}

#[test]
fn a_taxonomy_may_classify_a_declared_type() {
    let site = site_declaring(
        vec![dated(20, "recipes")],
        vec![taxonomy(60, "cuisines", &["recipes", "posts"])],
    )
    .unwrap();
    let cuisines = site
        .taxonomies()
        .get(&domain::content::TaxonomySlug::new("cuisines").unwrap())
        .unwrap();
    assert!(cuisines.classifies(kind("recipes")) && cuisines.classifies(ContentKind::Post));
}

#[test]
fn a_taxonomy_classifying_an_undeclared_type_is_refused() {
    let invalid = site_declaring(
        vec![dated(20, "recipes")],
        vec![taxonomy(60, "cuisines", &["events"])],
    )
    .unwrap_err();
    assert_eq!(
        found(&invalid),
        [(
            "invalid-value",
            Some("taxonomies.cuisines.kinds".to_owned()),
            Some(62)
        )]
    );
    let problem = &problems(&invalid)[0];
    assert!(
        problem.message.contains("a declared type"),
        "{}",
        problem.message
    );
}

#[test]
fn each_type_needs_a_name_and_a_boolean_shape() {
    let invalid = site_declaring(
        vec![
            declared(20, "recipes", Vec::new()),
            declared(
                30,
                "events",
                vec![
                    ("name", text("")),
                    ("hierarchical", text("yes")),
                    ("colour", text("red")),
                ],
            ),
        ],
        Vec::new(),
    )
    .unwrap_err();
    let setting = |slug: &str, name: &str| Some(format!("types.{slug}.{name}"));
    assert_eq!(
        found(&invalid),
        [
            ("missing-setting", setting("recipes", "name"), Some(20)),
            ("invalid-value", setting("events", "name"), Some(31)),
            ("wrong-type", setting("events", "hierarchical"), Some(32)),
            ("unknown-setting", setting("events", "colour"), Some(33)),
        ]
    );
    for problem in problems(&invalid) {
        assert!(problem.message.contains("`types."), "{}", problem.message);
        assert!(problem.help.is_some(), "{problem:?}");
    }
}

#[test]
fn a_reserved_slug_is_a_reserved_name_at_its_key() {
    for slug in ["posts", "pages", "taxonomies", "tags", "cuisines"] {
        let invalid = site_declaring(
            vec![dated(20, slug)],
            vec![taxonomy(60, "cuisines", &["posts"])],
        )
        .unwrap_err();
        assert_eq!(
            found(&invalid),
            [("reserved-name", Some(format!("types.{slug}")), Some(20))],
            "{slug}"
        );
        assert!(problems(&invalid)[0].help.is_some());
    }
}

#[test]
fn a_slug_must_be_short_lowercase_ascii() {
    let too_long = "a".repeat(TypeSlug::MAX + 1);
    for (slug, help) in [
        ("Recipes", Some("use `recipes`")),
        ("recettes-à-la-carte", None),
        (too_long.as_str(), None),
        ("-recipes", None),
    ] {
        let invalid = site_declaring(vec![dated(20, slug)], Vec::new()).unwrap_err();
        assert_eq!(
            found(&invalid),
            [("invalid-value", Some(format!("types.{slug}")), Some(20))],
            "{slug}"
        );
        let problem = &problems(&invalid)[0];
        let given = problem.help.as_deref().unwrap();
        if let Some(help) = help {
            assert!(given.contains(help), "{slug}: {given}");
        }
    }
}

#[test]
fn at_most_32_types_are_declared() {
    let declared: Vec<(Key, Node)> = (0..=ContentTypes::MAX_DECLARED)
        .map(|at| dated(20 + u32::try_from(at).unwrap(), &format!("type-{at}")))
        .collect();
    let invalid = site_declaring(declared, Vec::new()).unwrap_err();
    assert_eq!(
        found(&invalid),
        [("invalid-value", Some("types".to_owned()), Some(20))]
    );
}

#[test]
fn a_type_that_is_not_a_table_is_wrong_type() {
    let invalid =
        site_declaring(vec![entry(20, "recipes", text("Recipes"))], Vec::new()).unwrap_err();
    assert_eq!(
        found(&invalid),
        [("wrong-type", Some("types.recipes".to_owned()), Some(20))]
    );
    let invalid = site_declaring(Vec::new(), Vec::new())
        .and_then(|_| {
            let mut entries = site_entries();
            entries.push(entry(20, "types", text("recipes")));
            validate_site(&file(site(), entries))
        })
        .unwrap_err();
    assert_eq!(
        found(&invalid),
        [("wrong-type", Some("types".to_owned()), Some(20))]
    );
}

// ---- Custom fields (specs/013-custom-content-types US2, data-model.md `FieldDeclaration`) ----

/// A valid site declaring `recipes` (dated) and `docs` (hierarchical) from line 20, with a
/// `[fields]` table holding `kinds` from line 100.
fn site_with_fields(
    kinds: Vec<(Key, Node)>,
) -> Result<domain::configuration::SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    entries.push(entry(
        20,
        "types",
        table(vec![
            dated(21, "recipes"),
            declared(
                24,
                "docs",
                vec![
                    ("name", text("Docs")),
                    ("hierarchical", Value::Boolean(true)),
                ],
            ),
        ]),
    ));
    entries.push(entry(100, "fields", table(kinds)));
    validate_site(&file(site(), entries))
}

/// A list of `values` on `line`.
fn array(line: u32, values: Vec<Value>) -> Value {
    Value::Array(
        values
            .into_iter()
            .map(|value| Node {
                position: Position::new(line, 20),
                value,
            })
            .collect(),
    )
}

/// The fields of one kind, `kind`, on `line`: one field `name` on the next line with
/// `settings` on the lines after.
fn one_field(line: u32, kind: &str, name: &str, settings: Vec<(&str, Value)>) -> Vec<(Key, Node)> {
    vec![entry(
        line,
        kind,
        table(vec![declared(line + 1, name, settings)]),
    )]
}

/// The problems of a site whose `recipes` declare the field `f` with `settings`, from line 111.
fn field_problems(
    settings: Vec<(&str, Value)>,
) -> Vec<(&'static str, Option<String>, Option<u32>)> {
    found(&site_with_fields(one_field(110, "recipes", "f", settings)).unwrap_err())
}

fn date_value(text: &str) -> Value {
    Value::DateTime(text.to_owned())
}

/// A recipe field of every type, with every rule and setting.
fn every_field() -> Vec<(Key, Node)> {
    vec![
        declared(
            111,
            "servings",
            vec![
                ("type", text("integer")),
                ("required", Value::Boolean(true)),
                ("queryable", Value::Boolean(true)),
                ("min", Value::Integer(1)),
                ("max", Value::Integer(50)),
                ("label", text("Servings")),
            ],
        ),
        declared(
            120,
            "cuisine",
            vec![
                ("type", text("choice")),
                ("values", array(121, vec![text("thai"), text("french")])),
                ("default", text("thai")),
            ],
        ),
        declared(
            125,
            "ingredients",
            vec![
                ("type", text("text")),
                ("list", Value::Boolean(true)),
                ("max_count", Value::Integer(100)),
                ("min_count", Value::Integer(1)),
                ("max_length", Value::Integer(200)),
                ("min_length", Value::Integer(2)),
                ("default", array(130, vec![text("salt")])),
            ],
        ),
        declared(
            135,
            "related",
            vec![
                ("type", text("reference")),
                ("list", Value::Boolean(true)),
                ("kinds", array(136, vec![text("recipes"), text("docs")])),
                ("default", array(137, Vec::new())),
            ],
        ),
        declared(
            140,
            "rating",
            vec![("type", text("decimal")), ("default", Value::Integer(3))],
        ),
        declared(
            143,
            "weight",
            vec![("type", text("decimal")), ("min", Value::Float(0.5))],
        ),
        declared(
            146,
            "cooked_on",
            vec![
                ("type", text("date")),
                ("min", date_value("2020-01-01T00:00:00Z")),
                ("default", date_value("2026-01-01T09:00:00Z")),
            ],
        ),
        declared(
            150,
            "parent_recipe",
            vec![
                ("type", text("reference")),
                ("kinds", array(151, vec![text("recipes")])),
                ("default", text("recipes/2026/soup")),
            ],
        ),
        declared(153, "notes", vec![("type", text("long_text"))]),
        declared(
            155,
            "source",
            vec![
                ("type", text("address")),
                ("default", text("https://example.com/")),
            ],
        ),
        declared(
            157,
            "photo",
            vec![("type", text("media")), ("default", text("2026/soup.jpg"))],
        ),
        declared(
            159,
            "vegan",
            vec![
                ("type", text("boolean")),
                ("default", Value::Boolean(false)),
            ],
        ),
    ]
}

#[test]
fn every_type_and_rule_of_a_field_is_read() {
    use domain::content::{FieldName, FieldType, FieldValue};
    let recipes = every_field();
    let kinds = vec![
        entry(110, "recipes", table(recipes)),
        entry(
            170,
            "posts",
            table(vec![declared(
                171,
                "subtitle",
                vec![("type", text("text"))],
            )]),
        ),
    ];
    let site = site_with_fields(kinds).unwrap();
    let types = site.content_types();
    let recipes = types.get(kind("recipes")).unwrap();
    assert_eq!(recipes.fields().len(), 12);
    let field = |name: &str| recipes.field(&FieldName::new(name).unwrap()).unwrap();
    let servings = field("servings");
    assert_eq!(servings.field_type(), FieldType::Integer);
    assert!(servings.options().required && servings.options().queryable);
    assert_eq!(servings.options().rules.max, Some(FieldValue::Integer(50)));
    assert_eq!(servings.label(), "Servings");
    assert_eq!(field("ingredients").options().rules.max_count, Some(100));
    assert_eq!(
        field("related").options().default,
        None,
        "an empty list is no value"
    );
    assert_eq!(field("related").options().rules.kinds.len(), 2);
    assert_eq!(
        field("rating")
            .options()
            .default
            .as_ref()
            .map(ToString::to_string),
        Some("3".to_owned())
    );
    assert_eq!(
        field("cooked_on")
            .options()
            .default
            .as_ref()
            .map(ToString::to_string),
        Some("2026-01-01T09:00:00Z".to_owned())
    );
    assert_eq!(
        field("parent_recipe")
            .options()
            .default
            .as_ref()
            .map(ToString::to_string),
        Some("recipes/2026/soup".to_owned())
    );
    assert_eq!(types.get(ContentKind::Post).unwrap().fields().len(), 1);
    // The fingerprint covers the fields.
    let without = site_with_fields(Vec::new()).unwrap();
    assert_ne!(site.fingerprint(), without.fingerprint());
}

#[test]
fn an_unknown_kind_or_a_kind_or_field_that_is_not_a_table_is_refused() {
    let kinds = vec![
        entry(101, "events", table(Vec::new())),
        entry(102, "recipes", Value::Integer(1)),
        entry(
            103,
            "docs",
            table(vec![entry(104, "summary", text("text"))]),
        ),
        entry(
            105,
            "posts",
            table(vec![declared(
                106,
                "Prep-Time",
                vec![("type", text("text"))],
            )]),
        ),
    ];
    let invalid = site_with_fields(kinds).unwrap_err();
    assert_eq!(
        found(&invalid),
        [
            ("invalid-value", Some("fields.events".to_owned()), Some(101)),
            ("wrong-type", Some("fields.recipes".to_owned()), Some(102)),
            (
                "wrong-type",
                Some("fields.docs.summary".to_owned()),
                Some(104)
            ),
            (
                "invalid-value",
                Some("fields.posts.Prep-Time".to_owned()),
                Some(106)
            ),
        ]
    );
    let all = problems(&invalid);
    assert!(all[0].help.as_deref().unwrap().contains("[types.events]"));
    assert_eq!(all[3].help.as_deref(), Some("use `prep_time`"));
    let unfixable = site_with_fields(one_field(110, "posts", "_x", vec![("type", text("text"))]));
    assert!(
        problems(&unfixable.unwrap_err())[0]
            .help
            .as_deref()
            .unwrap()
            .starts_with("use 1–64")
    );
    // The whole table of a kind, and the `fields` table itself, must be tables.
    let mut entries = site_entries();
    entries.push(entry(100, "fields", Value::Integer(1)));
    let invalid = validate_site(&file(site(), entries)).unwrap_err();
    assert_eq!(
        found(&invalid),
        [("wrong-type", Some("fields".to_owned()), Some(100))]
    );
}

#[test]
fn a_field_needs_a_known_type_and_known_settings() {
    assert_eq!(
        field_problems(vec![("list", Value::Boolean(true))]),
        [(
            "missing-setting",
            Some("fields.recipes.f.type".to_owned()),
            Some(111)
        )]
    );
    assert_eq!(
        field_problems(vec![("type", text("url"))]),
        [(
            "invalid-value",
            Some("fields.recipes.f.type".to_owned()),
            Some(112)
        )]
    );
    assert_eq!(
        field_problems(vec![("type", Value::Integer(1))]),
        [(
            "wrong-type",
            Some("fields.recipes.f.type".to_owned()),
            Some(112)
        )]
    );
    let unknown = field_problems(vec![
        ("type", text("integer")),
        ("maximum", Value::Integer(1)),
    ]);
    assert_eq!(
        unknown,
        [(
            "unknown-setting",
            Some("fields.recipes.f.maximum".to_owned()),
            Some(113)
        )]
    );
    for (setting, value) in [
        ("list", text("yes")),
        ("required", Value::Integer(1)),
        ("queryable", text("no")),
        ("searchable", text("no")),
        ("label", Value::Integer(1)),
        ("min_length", text("1")),
        ("values", text("thai")),
    ] {
        let found = field_problems(vec![("type", text("text")), (setting, value)]);
        assert_eq!(
            found,
            [(
                "wrong-type",
                Some(format!("fields.recipes.f.{setting}")),
                Some(113)
            )],
            "{setting}"
        );
    }
    assert_eq!(
        field_problems(vec![
            ("type", text("choice")),
            ("values", array(113, vec![Value::Integer(1)]))
        ]),
        [(
            "wrong-type",
            Some("fields.recipes.f.values".to_owned()),
            Some(113)
        )]
    );
    assert_eq!(
        field_problems(vec![("type", text("text")), ("label", text("two\nlines"))]),
        [(
            "invalid-value",
            Some("fields.recipes.f.label".to_owned()),
            Some(113)
        )]
    );
}

#[test]
fn a_rule_the_type_does_not_have_is_an_unknown_setting() {
    for (field_type, rule, value) in [
        ("integer", "values", array(113, vec![text("a")])),
        ("integer", "min_length", Value::Integer(1)),
        ("text", "min", Value::Integer(1)),
        ("boolean", "max", Value::Integer(1)),
        ("text", "kinds", array(113, vec![text("recipes")])),
        ("text", "max_count", Value::Integer(3)),
    ] {
        let found = field_problems(vec![("type", text(field_type)), (rule, value)]);
        assert_eq!(
            found,
            [(
                "unknown-setting",
                Some(format!("fields.recipes.f.{rule}")),
                Some(113)
            )],
            "{field_type} {rule}"
        );
    }
    let invalid = site_with_fields(one_field(
        110,
        "recipes",
        "f",
        vec![
            ("type", text("integer")),
            ("values", array(113, vec![text("a")])),
        ],
    ))
    .unwrap_err();
    assert_eq!(
        problems(&invalid)[0].message,
        "`fields.recipes.f.values` `values` is not a rule of integer fields"
    );
}

#[test]
fn refused_declarations_are_placed_at_their_setting() {
    let at = |setting: &str, line| {
        (
            "invalid-value",
            Some(format!("fields.recipes.f{setting}")),
            Some(line),
        )
    };
    assert_eq!(
        field_problems(vec![
            ("type", text("integer")),
            ("min", Value::Integer(10)),
            ("max", Value::Integer(5))
        ]),
        [at("", 111)]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("integer")),
            ("min", Value::Integer(1)),
            ("default", Value::Integer(0))
        ]),
        [at(".default", 114)]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("integer")),
            ("required", Value::Boolean(true)),
            ("default", Value::Integer(0))
        ]),
        [at(".default", 114)]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("long_text")),
            ("queryable", Value::Boolean(true))
        ]),
        [at(".queryable", 113)]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("choice")),
            ("values", array(113, vec![text("a"), text("a")]))
        ]),
        [at(".values", 113)]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("text")),
            ("max_length", Value::Integer(-1))
        ]),
        [at("", 111)]
    );
    assert_eq!(
        field_problems(vec![("type", text("choice"))]),
        [(
            "missing-setting",
            Some("fields.recipes.f".to_owned()),
            Some(111)
        )]
    );
}

#[test]
fn defaults_and_bounds_must_be_values_of_the_field_s_type() {
    let at = |code, setting: &str| (code, Some(format!("fields.recipes.f.{setting}")), Some(113));
    for (field_type, list, value, code) in [
        ("integer", false, text("x"), "wrong-type"),
        ("text", true, text("x"), "wrong-type"),
        ("decimal", false, Value::Float(f64::NAN), "invalid-value"),
        ("date", false, date_value("2026-13-01"), "invalid-value"),
        ("date", false, date_value("2026-01-01"), "invalid-value"),
        (
            "date",
            false,
            date_value("2026-01-01T09:00"),
            "invalid-value",
        ),
        (
            "date",
            false,
            date_value("2026-01-01T09:00:00+01:00"),
            "invalid-value",
        ),
        ("reference", false, text("events/a"), "invalid-value"),
        ("reference", false, text("soup"), "invalid-value"),
        ("reference", false, text("recipes/"), "invalid-value"),
        (
            "address",
            false,
            text("http://example.com/"),
            "invalid-value",
        ),
        ("media", false, text("../x.jpg"), "invalid-value"),
        ("text", false, text(""), "invalid-value"),
        ("long_text", false, text("\u{7}"), "invalid-value"),
    ] {
        let mut settings = vec![("default", value), ("type", text(field_type))];
        settings.swap(0, 1);
        if field_type == "reference" {
            settings.insert(1, ("kinds", array(112, vec![text("recipes")])));
            settings.swap(1, 2);
        }
        if list {
            settings.push(("list", Value::Boolean(true)));
        }
        let found = field_problems(settings);
        assert_eq!(
            found.first(),
            Some(&at(code, "default")),
            "{field_type} {found:?}"
        );
    }
    assert_eq!(
        field_problems(vec![("type", text("integer")), ("min", text("1"))]),
        [at("wrong-type", "min")]
    );
    assert_eq!(
        field_problems(vec![
            ("type", text("reference")),
            ("kinds", array(113, vec![text("events")]))
        ]),
        [at("invalid-value", "kinds")]
    );
}

#[test]
fn a_kind_declares_at_most_64_fields_8_of_them_queryable() {
    let fields = |count: u32, queryable: bool| -> Vec<(Key, Node)> {
        (0..count)
            .map(|n| {
                declared(
                    200 + n * 3,
                    &format!("f{n}"),
                    vec![
                        ("type", text("integer")),
                        ("queryable", Value::Boolean(queryable)),
                    ],
                )
            })
            .collect()
    };
    for (count, queryable) in [(65, false), (9, true)] {
        let invalid =
            site_with_fields(vec![entry(110, "recipes", table(fields(count, queryable)))])
                .unwrap_err();
        assert_eq!(
            found(&invalid),
            [(
                "invalid-value",
                Some("fields.recipes".to_owned()),
                Some(110)
            )],
            "{count}"
        );
    }
    site_with_fields(vec![entry(110, "recipes", table(fields(64, false)))]).unwrap();
}

/// The kinds that are always there are known also when a declaration of a type is wrong.
#[test]
fn kinds_are_checked_beside_a_wrong_type() {
    let wrong = declared(20, "recipes", vec![("name", text(""))]);
    let kinds = ["posts", "pages", "recipes", "nowhere"];
    let invalid = site_declaring(vec![wrong], vec![taxonomy(60, "series", &kinds)]).unwrap_err();
    let problems = invalid.files.iter().flat_map(|(_, all)| all.iter());
    let told: Vec<_> = problems
        .map(|one| (one.setting.clone().unwrap(), one.position.unwrap().line))
        .collect();
    assert_eq!(
        told,
        [
            ("types.recipes.name".to_owned(), 21),
            ("taxonomies.series.kinds".to_owned(), 62),
        ]
    );
}
