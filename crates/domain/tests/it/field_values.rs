//! Contract tests of field values and of a type's fields (specs/013-custom-content-types
//! data-model.md `FieldValue`, `Decimal`, `FieldText`, `Fields`, `ContentType`, `ContentTypes`).

use std::collections::BTreeMap;

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentType, ContentTypes,
    Decimal, FieldDeclaration, FieldName, FieldOptions, FieldProblem, FieldRules, FieldText,
    FieldType, FieldValue, Fields, Post, TermName, TypeSlug, WrittenDate,
};
use domain::media::{MediaReference, Medium};

type TestResult = Result<(), InvalidValue>;

fn name(text: &str) -> Result<FieldName, InvalidValue> {
    FieldName::new(text)
}

fn field(
    text: &str,
    field_type: FieldType,
    options: FieldOptions,
) -> Result<FieldDeclaration, InvalidValue> {
    FieldDeclaration::new(name(text)?, field_type, options)
}

fn recipes() -> Result<ContentKind, InvalidValue> {
    TypeSlug::new("recipes").map(ContentKind::Custom)
}

/// `recipes` with a required `servings`, a `vegetarian` defaulting to false, and a queryable
/// `cuisine`.
fn recipe_type() -> Result<ContentType, InvalidValue> {
    ContentType::new(recipes()?, TermName::new("Recipes")?, false).with_fields(vec![
        field(
            "servings",
            FieldType::Integer,
            FieldOptions {
                required: true,
                queryable: true,
                ..FieldOptions::default()
            },
        )?,
        field(
            "vegetarian",
            FieldType::Boolean,
            FieldOptions {
                default: Some(FieldValue::Boolean(false)),
                ..FieldOptions::default()
            },
        )?,
        field(
            "cuisine",
            FieldType::Choice,
            FieldOptions {
                queryable: true,
                rules: FieldRules {
                    values: vec!["thai".to_owned()],
                    ..FieldRules::default()
                },
                ..FieldOptions::default()
            },
        )?,
    ])
}

#[test]
fn a_decimal_is_finite_and_ordered_totally() -> TestResult {
    for refused in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(Decimal::new(refused), Err(InvalidValue::NotFinite));
    }
    let zero = Decimal::new(0.0)?;
    let negative_zero = Decimal::new(-0.0)?;
    assert_eq!(zero, negative_zero);
    assert_eq!(negative_zero.get().to_bits(), 0.0f64.to_bits());
    let state = std::hash::RandomState::new();
    assert_eq!(
        std::hash::BuildHasher::hash_one(&state, zero),
        std::hash::BuildHasher::hash_one(&state, negative_zero)
    );
    assert_ne!(
        std::hash::BuildHasher::hash_one(&state, zero),
        std::hash::BuildHasher::hash_one(&state, Decimal::new(1.5)?)
    );
    assert!(Decimal::new(-1.5)? < zero);
    assert_eq!(
        Decimal::new(2.5)?.partial_cmp(&zero),
        Some(std::cmp::Ordering::Greater)
    );
    Ok(())
}

#[test]
fn field_text_refuses_control_characters_other_than_line_breaks() -> TestResult {
    assert_eq!(FieldText::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        FieldText::new("x".repeat(10_001)),
        Err(InvalidValue::TooLong {
            max: 10_000,
            found: 10_001
        })
    );
    assert_eq!(FieldText::new("a\tb"), Err(InvalidValue::ControlCharacter));
    let text = FieldText::new("one\r\ntwo")?;
    assert!(text.has_line_break());
    assert_eq!(text.as_str(), "one\r\ntwo");
    assert!(!FieldText::new("one")?.has_line_break());
    FieldText::new("x".repeat(10_000))?;
    Ok(())
}

#[test]
fn an_address_is_https_without_credentials() -> TestResult {
    assert_eq!(
        FieldValue::address("https://example.com/a")?,
        FieldValue::Address("https://example.com/a".to_owned())
    );
    assert_eq!(
        FieldValue::address("media/photo.jpg"),
        Err(InvalidValue::Scheme {
            allowed: &["https"]
        })
    );
    assert_eq!(
        FieldValue::address("http://example.com/"),
        Err(InvalidValue::Scheme {
            allowed: &["https"]
        })
    );
    assert_eq!(
        FieldValue::address("https://ana:secret@example.com/"),
        Err(InvalidValue::Credentials)
    );
    Ok(())
}

#[test]
fn every_value_shows_as_front_matter_writes_it() -> TestResult {
    let date = ContentDate::new(WrittenDate::parse("2026-12-17")?, &TimeZoneName::utc())?;
    let target = ContentId::new(recipes()?, ContentPath::new("2026/soup")?);
    for (value, shown) in [
        (FieldValue::Text(FieldText::new("a")?), "a"),
        (FieldValue::LongText(FieldText::new("a\nb")?), "a\nb"),
        (FieldValue::Integer(-3), "-3"),
        (FieldValue::Decimal(Decimal::new(2.5)?), "2.5"),
        (FieldValue::Boolean(true), "true"),
        (FieldValue::Date(date), "2026-12-17T00:00:00Z"),
        (FieldValue::Choice("thai".to_owned()), "thai"),
        (
            FieldValue::address("https://example.com/")?,
            "https://example.com/",
        ),
        (
            FieldValue::Media(Medium::new(MediaReference::parse("a.jpg")?)),
            "a.jpg",
        ),
        (FieldValue::Reference(target), "recipes/2026/soup"),
        (
            FieldValue::List(vec![FieldValue::Integer(1), FieldValue::Integer(2)]),
            "1, 2",
        ),
    ] {
        assert_eq!(value.to_string(), shown);
        assert_eq!(
            value.field_type().map(FieldType::as_str),
            match value {
                FieldValue::List(_) => None,
                _ => FieldType::parse(match shown {
                    "a" => "text",
                    "a\nb" => "long_text",
                    "-3" => "integer",
                    "2.5" => "decimal",
                    "true" => "boolean",
                    "2026-12-17T00:00:00Z" => "date",
                    "thai" => "choice",
                    "https://example.com/" => "address",
                    "a.jpg" => "media",
                    _ => "reference",
                })
                .map(FieldType::as_str),
            }
        );
    }
    Ok(())
}

#[test]
fn fields_hold_values_by_name() -> TestResult {
    let fields: Fields = [
        (name("b")?, FieldValue::Integer(2)),
        (name("a")?, FieldValue::Integer(1)),
    ]
    .into_iter()
    .collect();
    assert_eq!(fields.len(), 2);
    assert!(!fields.is_empty());
    assert!(Fields::default().is_empty());
    assert_eq!(fields.get(&name("a")?), Some(&FieldValue::Integer(1)));
    let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(
        Fields::new(BTreeMap::from([(name("a")?, FieldValue::Integer(1))])),
        [(name("a")?, FieldValue::Integer(1))].into_iter().collect()
    );
    Ok(())
}

#[test]
fn a_type_checks_unknown_missing_and_refused_fields_in_name_order() -> TestResult {
    let recipe = recipe_type()?;
    assert_eq!(recipe.fields().len(), 3);
    assert_eq!(
        recipe
            .field(&name("servings")?)
            .map(FieldDeclaration::field_type),
        Some(FieldType::Integer)
    );
    assert_eq!(recipe.field(&name("serving")?), None);
    let fields: Fields = [
        (name("serving")?, FieldValue::Integer(2)),
        (name("cuisine")?, FieldValue::Choice("greek".to_owned())),
        (name("aaa")?, FieldValue::Boolean(true)),
        (name("vegetarian")?, FieldValue::Boolean(true)),
    ]
    .into_iter()
    .collect();
    let problems = recipe.check_fields(&fields).unwrap_err();
    let found: Vec<(&str, &FieldProblem)> = problems
        .iter()
        .map(|(name, problem)| (name.as_str(), problem))
        .collect();
    assert_eq!(
        found,
        [
            ("aaa", &FieldProblem::Unknown),
            (
                "cuisine",
                &FieldProblem::NotAChoice {
                    values: vec!["thai".to_owned()]
                }
            ),
            ("serving", &FieldProblem::Unknown),
            ("servings", &FieldProblem::Missing),
        ]
    );
    let valid: Fields = [(name("servings")?, FieldValue::Integer(4))]
        .into_iter()
        .collect();
    assert_eq!(recipe.check_fields(&valid), Ok(()));
    Ok(())
}

#[test]
fn complete_adds_defaults_and_never_changes_a_written_value() -> TestResult {
    let recipe = recipe_type()?;
    let written: Fields = [(name("servings")?, FieldValue::Integer(4))]
        .into_iter()
        .collect();
    let complete = recipe.complete(&written);
    assert_eq!(
        complete.get(&name("vegetarian")?),
        Some(&FieldValue::Boolean(false))
    );
    assert_eq!(
        complete.get(&name("servings")?),
        Some(&FieldValue::Integer(4))
    );
    assert_eq!(complete.get(&name("cuisine")?), None);
    let vegetarian: Fields = [(name("vegetarian")?, FieldValue::Boolean(true))]
        .into_iter()
        .collect();
    assert_eq!(
        recipe.complete(&vegetarian).get(&name("vegetarian")?),
        Some(&FieldValue::Boolean(true))
    );
    Ok(())
}

#[test]
fn queryable_fields_are_numbered_in_declaration_order() -> TestResult {
    let recipe = recipe_type()?;
    let numbered: Vec<(u8, &str)> = recipe
        .queryable()
        .map(|(number, field)| (number, field.name().as_str()))
        .collect();
    assert_eq!(numbered, [(0, "servings"), (1, "cuisine")]);
    Ok(())
}

#[test]
fn a_type_declares_at_most_64_fields_8_queryable_each_name_once() -> TestResult {
    let kind = recipes()?;
    let empty = || -> Result<ContentType, InvalidValue> {
        Ok(ContentType::new(kind, TermName::new("Recipes")?, false))
    };
    let many = |count: usize, queryable: bool| -> Result<Vec<FieldDeclaration>, InvalidValue> {
        (0..count)
            .map(|n| {
                field(
                    &format!("f{n}"),
                    FieldType::Integer,
                    FieldOptions {
                        queryable,
                        ..FieldOptions::default()
                    },
                )
            })
            .collect()
    };
    assert_eq!(
        empty()?.with_fields(many(65, false)?),
        Err(InvalidValue::TooMany { max: 64 })
    );
    empty()?.with_fields(many(64, false)?)?;
    assert_eq!(
        empty()?.with_fields(many(9, true)?),
        Err(InvalidValue::TooManyQueryable { max: 8 })
    );
    empty()?.with_fields(many(8, true)?)?;
    let twice = vec![
        field("a", FieldType::Integer, FieldOptions::default())?,
        field("a", FieldType::Boolean, FieldOptions::default())?,
    ];
    assert_eq!(empty()?.with_fields(twice), Err(InvalidValue::Duplicate));
    Ok(())
}

#[test]
fn fields_are_declared_for_any_kind_the_site_has() -> TestResult {
    let kind = recipes()?;
    let types = ContentTypes::new(vec![ContentType::new(
        kind,
        TermName::new("Recipes")?,
        false,
    )])?;
    let subtitle = field("subtitle", FieldType::Text, FieldOptions::default())?;
    let types = types
        .with_fields(ContentKind::Post, vec![subtitle.clone()])?
        .with_fields(kind, vec![subtitle.clone()])?;
    assert_eq!(
        types.get(ContentKind::Post).map(|t| t.fields().len()),
        Some(1)
    );
    assert_eq!(types.get(kind).map(|t| t.fields().len()), Some(1));
    assert_eq!(
        types.get(ContentKind::Page).map(|t| t.fields().len()),
        Some(0)
    );
    let events = TypeSlug::new("events").map(ContentKind::Custom)?;
    assert_eq!(
        types.clone().with_fields(events, vec![subtitle]),
        Err(InvalidValue::UnknownKind)
    );
    let related = field(
        "related",
        FieldType::Reference,
        FieldOptions {
            rules: FieldRules {
                kinds: [events].into_iter().collect(),
                ..FieldRules::default()
            },
            ..FieldOptions::default()
        },
    )?;
    assert_eq!(
        types.clone().with_fields(kind, vec![related]),
        Err(InvalidValue::UnknownKind)
    );
    let queryable = (0..9)
        .map(|n| {
            field(
                &format!("q{n}"),
                FieldType::Integer,
                FieldOptions {
                    queryable: true,
                    ..FieldOptions::default()
                },
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        types.with_fields(ContentKind::Page, queryable),
        Err(InvalidValue::TooManyQueryable { max: 8 })
    );
    Ok(())
}

#[test]
fn an_item_takes_its_fields_and_keeps_everything_else() -> TestResult {
    let details = domain::content::Details {
        title: domain::content::ContentTitle::new("Soup")?,
        slug: domain::content::Slug::new("soup")?,
        status: domain::content::ContentStatus::Draft,
        author: domain::policy::IdentityName::new("ana")?,
        dates: domain::content::Dates::default(),
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: domain::content::Assignments::default(),
        fields: Fields::default(),
    };
    let post = ContentItem::Post(Post::new(
        recipes()?,
        ContentPath::new("soup")?,
        details.clone(),
        true,
    )?);
    let fields: Fields = [(name("servings")?, FieldValue::Integer(4))]
        .into_iter()
        .collect();
    let with = post.clone().with_fields(fields.clone());
    assert_eq!(with.details().fields, fields);
    assert_eq!(with.id(), post.id());
    assert_eq!(with.clone().with_fields(Fields::default()), post);
    let page = ContentItem::Page(domain::content::Page::new(
        ContentKind::Page,
        ContentPath::new("about")?,
        details,
        None,
    )?);
    assert_eq!(page.with_fields(fields.clone()).details().fields, fields);
    Ok(())
}

#[test]
fn only_texts_choices_and_lists_of_them_have_words() -> TestResult {
    let text = |text: &str| FieldText::new(text);
    let two = FieldValue::List(vec![
        FieldValue::Choice("sweet".to_owned()),
        FieldValue::Integer(4),
        FieldValue::LongText(text("two\nlines")?),
    ]);
    assert_eq!(two.words(), ["sweet", "two\nlines"]);
    assert_eq!(FieldValue::Text(text("one")?).words(), ["one"]);
    assert_eq!(FieldValue::Boolean(true).words(), [""; 0]);
    Ok(())
}

/// Values of different types are in the order in which the types are listed.
#[test]
fn values_of_different_types_are_ordered_by_type() -> TestResult {
    let text = |text: &str| FieldText::new(text);
    let post = ContentId::new(ContentKind::Post, ContentPath::new("a")?);
    let zone = TimeZoneName::parse("UTC")?;
    let ordered = [
        FieldValue::Text(text("z")?),
        FieldValue::LongText(text("y")?),
        FieldValue::Integer(9),
        FieldValue::Decimal(Decimal::new(8.5)?),
        FieldValue::Boolean(true),
        FieldValue::Date(ContentDate::new(WrittenDate::parse("2026-01-01")?, &zone)?),
        FieldValue::Choice("x".to_owned()),
        FieldValue::address("https://example.com/")?,
        FieldValue::Media(Medium::new(MediaReference::parse("a.jpg")?)),
        FieldValue::Reference(post),
        FieldValue::List(Vec::new()),
    ];
    let mut sorted = ordered.to_vec();
    sorted.reverse();
    sorted.sort();
    assert_eq!(sorted, ordered);
    Ok(())
}
