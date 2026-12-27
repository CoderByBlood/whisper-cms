//! Contract tests of field declarations (specs/013-custom-content-types data-model.md
//! `FieldName`, `FieldType`, `FieldRules`, `FieldDeclaration`; research R6).

use std::collections::BTreeSet;

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentKind, ContentPath, Decimal, FieldDeclaration, FieldName,
    FieldOptions, FieldProblem, FieldRules, FieldText, FieldType, FieldValue, TermName, TypeSlug,
    WrittenDate,
};
use domain::media::{MediaReference, Medium};
use proptest::prelude::*;

type TestResult = Result<(), InvalidValue>;

fn name(text: &str) -> Result<FieldName, InvalidValue> {
    FieldName::new(text)
}

fn declare(field_type: FieldType, options: FieldOptions) -> Result<FieldDeclaration, InvalidValue> {
    FieldDeclaration::new(name("f")?, field_type, options)
}

fn with_rules(field_type: FieldType, rules: FieldRules) -> Result<FieldDeclaration, InvalidValue> {
    declare(
        field_type,
        FieldOptions {
            rules,
            ..FieldOptions::default()
        },
    )
}

fn text(value: &str) -> Result<FieldValue, InvalidValue> {
    FieldText::new(value).map(FieldValue::Text)
}

fn long(value: &str) -> Result<FieldValue, InvalidValue> {
    FieldText::new(value).map(FieldValue::LongText)
}

fn decimal(value: f64) -> Result<FieldValue, InvalidValue> {
    Decimal::new(value).map(FieldValue::Decimal)
}

fn date(value: &str) -> Result<FieldValue, InvalidValue> {
    WrittenDate::parse(value)
        .and_then(|written| ContentDate::new(written, &TimeZoneName::utc()))
        .map(FieldValue::Date)
}

fn custom(slug: &str) -> Result<ContentKind, InvalidValue> {
    TypeSlug::new(slug).map(ContentKind::Custom)
}

fn reference(kind: ContentKind, path: &str) -> Result<FieldValue, InvalidValue> {
    ContentPath::new(path).map(|path| FieldValue::Reference(ContentId::new(kind, path)))
}

fn choices(values: &[&str]) -> FieldRules {
    FieldRules {
        values: values.iter().map(|v| (*v).to_owned()).collect(),
        ..FieldRules::default()
    }
}

fn kinds(kinds: &[ContentKind]) -> FieldRules {
    FieldRules {
        kinds: kinds.iter().copied().collect(),
        ..FieldRules::default()
    }
}

#[test]
fn a_field_name_is_lowercase_ascii_starting_with_a_letter() -> TestResult {
    for valid in ["a", "servings", "prep_time_2", &"x".repeat(64)] {
        assert_eq!(name(valid)?.as_str(), valid);
    }
    for invalid in [
        "",
        "2nd",
        "_x",
        "Servings",
        "prep-time",
        "café",
        &"x".repeat(65),
    ] {
        assert_eq!(name(invalid), Err(InvalidValue::FieldName), "{invalid}");
    }
    assert_eq!(name("servings")?.to_string(), "servings");
    assert_eq!(
        format!("{:?}", name("servings")?),
        "FieldName(\"servings\")"
    );
    Ok(())
}

#[test]
fn every_type_reads_back_from_its_setting() {
    for field_type in FieldType::ALL {
        assert_eq!(FieldType::parse(field_type.as_str()), Some(field_type));
        assert_ne!(field_type.expected(), "");
    }
    assert_eq!(FieldType::parse("url"), None);
    let queryable: Vec<FieldType> = FieldType::ALL
        .into_iter()
        .filter(|t| !t.is_queryable())
        .collect();
    assert_eq!(
        queryable,
        [FieldType::LongText, FieldType::Address, FieldType::Media]
    );
    let searchable = FieldType::ALL.into_iter().filter(|t| t.is_searchable());
    assert_eq!(
        searchable.collect::<Vec<_>>(),
        [FieldType::Text, FieldType::LongText, FieldType::Choice]
    );
}

#[test]
fn only_a_field_that_holds_words_is_searchable() {
    let options = |list| FieldOptions {
        searchable: true,
        list,
        ..FieldOptions::default()
    };
    for (field_type, list) in [(FieldType::Text, true), (FieldType::LongText, false)] {
        let declared = declare(field_type, options(list));
        assert!(declared.is_ok_and(|field| field.options().searchable));
    }
    // A reference needs kinds before anything else.
    let others = FieldType::ALL.into_iter();
    let others = others.filter(|t| !t.is_searchable() && *t != FieldType::Reference);
    for field_type in others {
        let refused = declare(field_type, options(false)).err();
        assert_eq!(
            refused,
            Some(InvalidValue::NotSearchable {
                field_type: field_type.as_str()
            })
        );
    }
}

#[test]
fn each_rule_belongs_to_its_types_only() -> TestResult {
    let refused = |field_type: FieldType, rules: FieldRules| with_rules(field_type, rules).err();
    let lengths = FieldRules {
        min_length: Some(1),
        ..FieldRules::default()
    };
    let max_length = FieldRules {
        max_length: Some(5),
        ..FieldRules::default()
    };
    let min = FieldRules {
        min: Some(FieldValue::Integer(1)),
        ..FieldRules::default()
    };
    let max = FieldRules {
        max: Some(FieldValue::Integer(1)),
        ..FieldRules::default()
    };
    let not_allowed = |rule, field_type| Some(InvalidValue::RuleNotAllowed { rule, field_type });
    assert_eq!(
        refused(FieldType::Integer, lengths.clone()),
        not_allowed("min_length", "integer")
    );
    assert_eq!(
        refused(FieldType::Choice, max_length.clone()),
        not_allowed("max_length", "choice")
    );
    assert_eq!(
        refused(FieldType::Text, min.clone()),
        not_allowed("min", "text")
    );
    assert_eq!(
        refused(FieldType::Boolean, max.clone()),
        not_allowed("max", "boolean")
    );
    // A bound of another type than the field's.
    assert_eq!(
        refused(FieldType::Decimal, min.clone()),
        not_allowed("min", "decimal")
    );
    assert_eq!(
        refused(FieldType::Text, choices(&["a"])),
        not_allowed("values", "text")
    );
    assert_eq!(
        refused(FieldType::Text, kinds(&[ContentKind::Post])),
        not_allowed("kinds", "text")
    );
    let counts = FieldRules {
        min_count: Some(1),
        ..FieldRules::default()
    };
    assert_eq!(
        refused(FieldType::Text, counts),
        not_allowed("min_count", "single-valued")
    );
    let max_count = FieldRules {
        max_count: Some(1),
        ..FieldRules::default()
    };
    assert_eq!(
        refused(FieldType::Text, max_count),
        not_allowed("max_count", "single-valued")
    );
    assert_eq!(
        refused(FieldType::Choice, FieldRules::default()),
        Some(InvalidValue::RuleMissing {
            rule: "values",
            field_type: "choice"
        })
    );
    assert_eq!(
        refused(FieldType::Reference, FieldRules::default()),
        Some(InvalidValue::RuleMissing {
            rule: "kinds",
            field_type: "reference"
        })
    );
    // And each is accepted where it belongs.
    with_rules(FieldType::Text, lengths)?;
    with_rules(FieldType::LongText, max_length)?;
    with_rules(FieldType::Integer, min)?;
    with_rules(FieldType::Integer, max)?;
    with_rules(
        FieldType::Date,
        FieldRules {
            min: Some(date("2026-01-01")?),
            ..FieldRules::default()
        },
    )?;
    declare(
        FieldType::Text,
        FieldOptions {
            list: true,
            rules: FieldRules {
                min_count: Some(1),
                max_count: Some(1_000),
                ..FieldRules::default()
            },
            ..FieldOptions::default()
        },
    )?;
    Ok(())
}

#[test]
fn bounds_and_minimums_above_maximums_are_refused() -> TestResult {
    let lengths = |min, max| FieldRules {
        min_length: min,
        max_length: max,
        ..FieldRules::default()
    };
    let range = |min, max| Err(InvalidValue::OutOfRange { min, max });
    assert_eq!(
        with_rules(FieldType::Text, lengths(Some(0), None)),
        range(1, 10_000)
    );
    assert_eq!(
        with_rules(FieldType::Text, lengths(None, Some(10_001))),
        range(1, 10_000)
    );
    assert_eq!(
        with_rules(FieldType::Text, lengths(Some(5), Some(4))),
        Err(InvalidValue::MinAboveMax)
    );
    let counts = |min, max| FieldOptions {
        list: true,
        rules: FieldRules {
            min_count: min,
            max_count: max,
            ..FieldRules::default()
        },
        ..FieldOptions::default()
    };
    assert_eq!(
        declare(FieldType::Integer, counts(Some(0), None)),
        range(1, 1_000)
    );
    assert_eq!(
        declare(FieldType::Integer, counts(None, Some(1_001))),
        range(1, 1_000)
    );
    assert_eq!(
        declare(FieldType::Integer, counts(Some(3), Some(2))),
        Err(InvalidValue::MinAboveMax)
    );
    let bounds = FieldRules {
        min: Some(decimal(2.5)?),
        max: Some(decimal(-1.0)?),
        ..FieldRules::default()
    };
    assert_eq!(
        with_rules(FieldType::Decimal, bounds),
        Err(InvalidValue::MinAboveMax)
    );
    Ok(())
}

#[test]
fn a_choice_has_1_to_100_unique_values_each_a_name() -> TestResult {
    let many: Vec<String> = (0..101).map(|n| format!("v{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(
        with_rules(FieldType::Choice, choices(&many)),
        Err(InvalidValue::TooMany { max: 100 })
    );
    with_rules(
        FieldType::Choice,
        choices(many.get(..100).unwrap_or_default()),
    )?;
    assert_eq!(
        with_rules(FieldType::Choice, choices(&["thai", "thai"])),
        Err(InvalidValue::Duplicate)
    );
    assert_eq!(
        with_rules(FieldType::Choice, choices(&["two\nlines"])),
        Err(TermName::new("two\nlines").unwrap_err())
    );
    Ok(())
}

#[test]
fn required_queryable_and_default_settings_are_checked() -> TestResult {
    assert_eq!(
        declare(
            FieldType::Integer,
            FieldOptions {
                required: true,
                default: Some(FieldValue::Integer(1)),
                ..FieldOptions::default()
            }
        ),
        Err(InvalidValue::RequiredWithDefault)
    );
    for field_type in [FieldType::LongText, FieldType::Address, FieldType::Media] {
        assert_eq!(
            declare(
                field_type,
                FieldOptions {
                    queryable: true,
                    ..FieldOptions::default()
                }
            ),
            Err(InvalidValue::NotQueryable {
                field_type: field_type.as_str()
            })
        );
    }
    let refused = declare(
        FieldType::Integer,
        FieldOptions {
            default: Some(FieldValue::Integer(0)),
            rules: FieldRules {
                min: Some(FieldValue::Integer(1)),
                ..FieldRules::default()
            },
            ..FieldOptions::default()
        },
    );
    assert_eq!(
        refused,
        Err(InvalidValue::DefaultRefused {
            reason: "is below the minimum, 1".to_owned()
        })
    );
    let labelled = declare(
        FieldType::Boolean,
        FieldOptions {
            queryable: true,
            default: Some(FieldValue::Boolean(false)),
            label: Some(TermName::new("Vegetarian")?),
            ..FieldOptions::default()
        },
    )?;
    assert_eq!(labelled.label(), "Vegetarian");
    assert_eq!(labelled.name().as_str(), "f");
    assert_eq!(labelled.field_type(), FieldType::Boolean);
    assert_eq!(labelled.options().default, Some(FieldValue::Boolean(false)));
    assert_eq!(
        declare(FieldType::Boolean, FieldOptions::default())?.label(),
        "f"
    );
    Ok(())
}

#[test]
fn a_value_of_another_type_is_refused_with_what_was_expected() -> TestResult {
    let integer = declare(FieldType::Integer, FieldOptions::default())?;
    assert_eq!(
        integer.check(&text("1")?),
        Err(FieldProblem::WrongType {
            expected: "an integer".to_owned()
        })
    );
    assert_eq!(
        integer.check(&FieldValue::List(vec![FieldValue::Integer(1)])),
        Err(FieldProblem::WrongType {
            expected: "an integer".to_owned()
        })
    );
    let list = declare(
        FieldType::Integer,
        FieldOptions {
            list: true,
            ..FieldOptions::default()
        },
    )?;
    assert_eq!(
        list.check(&FieldValue::Integer(1)),
        Err(FieldProblem::WrongType {
            expected: "an array of an integer".to_owned()
        })
    );
    assert_eq!(
        list.check(&FieldValue::List(vec![FieldValue::Integer(1)])),
        Ok(())
    );
    assert_eq!(
        list.check(&FieldValue::List(vec![text("x")?])),
        Err(FieldProblem::WrongType {
            expected: "an integer".to_owned()
        })
    );
    Ok(())
}

#[test]
fn every_rule_is_applied_to_values() -> TestResult {
    let lengths = with_rules(
        FieldType::Text,
        FieldRules {
            min_length: Some(2),
            max_length: Some(3),
            ..FieldRules::default()
        },
    )?;
    assert_eq!(
        lengths.check(&text("a")?),
        Err(FieldProblem::TooShort { min: 2 })
    );
    assert_eq!(
        lengths.check(&text("abcd")?),
        Err(FieldProblem::TooLong { max: 3 })
    );
    assert_eq!(lengths.check(&text("abc")?), Ok(()));
    assert_eq!(lengths.check(&text("a\nb")?), Err(FieldProblem::LineBreak));
    let long_text = declare(FieldType::LongText, FieldOptions::default())?;
    assert_eq!(long_text.check(&long("a\r\nb")?), Ok(()));

    let range = |min: FieldValue, max: FieldValue, field_type| {
        with_rules(
            field_type,
            FieldRules {
                min: Some(min),
                max: Some(max),
                ..FieldRules::default()
            },
        )
    };
    let integers = range(
        FieldValue::Integer(1),
        FieldValue::Integer(50),
        FieldType::Integer,
    )?;
    assert_eq!(
        integers.check(&FieldValue::Integer(0)),
        Err(FieldProblem::BelowMin {
            min: "1".to_owned()
        })
    );
    assert_eq!(
        integers.check(&FieldValue::Integer(51)),
        Err(FieldProblem::AboveMax {
            max: "50".to_owned()
        })
    );
    assert_eq!(integers.check(&FieldValue::Integer(50)), Ok(()));
    let numbers = range(decimal(0.5)?, decimal(1.5)?, FieldType::Decimal)?;
    assert_eq!(
        numbers.check(&decimal(0.25)?),
        Err(FieldProblem::BelowMin {
            min: "0.5".to_owned()
        })
    );
    let dates = range(
        date("2026-01-01")?,
        date("2026-12-31T23:59:59Z")?,
        FieldType::Date,
    )?;
    assert_eq!(
        dates.check(&date("2027-01-01")?),
        Err(FieldProblem::AboveMax {
            max: "2026-12-31T23:59:59Z".to_owned()
        })
    );
    assert_eq!(dates.check(&date("2026-06-01")?), Ok(()));
    Ok(())
}

#[test]
fn choices_references_and_types_without_rules_are_checked() -> TestResult {
    let cuisine = with_rules(FieldType::Choice, choices(&["thai", "french", "mexican"]))?;
    assert_eq!(
        cuisine.check(&FieldValue::Choice("thai".to_owned())),
        Ok(())
    );
    let refused = cuisine.check(&FieldValue::Choice("greek".to_owned()));
    assert_eq!(
        refused.clone().map_err(|p| p.to_string()),
        Err("must be one of `thai`, `french`, or `mexican`".to_owned())
    );
    let two = with_rules(FieldType::Choice, choices(&["a", "b"]))?;
    let one = with_rules(FieldType::Choice, choices(&["a"]))?;
    assert_eq!(
        two.check(&FieldValue::Choice("c".to_owned()))
            .map_err(|p| p.to_string()),
        Err("must be one of `a` or `b`".to_owned())
    );
    assert_eq!(
        one.check(&FieldValue::Choice("c".to_owned()))
            .map_err(|p| p.to_string()),
        Err("must be one of `a`".to_owned())
    );

    let recipes = custom("recipes")?;
    let related = with_rules(FieldType::Reference, kinds(&[recipes, ContentKind::Page]))?;
    assert_eq!(related.check(&reference(recipes, "2026/soup")?), Ok(()));
    assert_eq!(
        related.check(&reference(ContentKind::Post, "hello")?),
        Err(FieldProblem::ReferenceKind {
            allowed: vec!["pages".to_owned(), "recipes".to_owned()]
        })
    );
    // Types without rules take any value of their type.
    for (field_type, value) in [
        (FieldType::Boolean, FieldValue::Boolean(true)),
        (
            FieldType::Address,
            FieldValue::address("https://example.com/")?,
        ),
        (
            FieldType::Media,
            FieldValue::Media(Medium::new(MediaReference::parse("2026/photo.jpg")?)),
        ),
    ] {
        assert_eq!(
            declare(field_type, FieldOptions::default())?.check(&value),
            Ok(())
        );
    }
    Ok(())
}

#[test]
fn lists_have_counts_and_no_value_twice() -> TestResult {
    let tags = declare(
        FieldType::Text,
        FieldOptions {
            list: true,
            rules: FieldRules {
                min_count: Some(2),
                max_count: Some(3),
                ..FieldRules::default()
            },
            ..FieldOptions::default()
        },
    )?;
    let of = |values: &[&str]| -> Result<FieldValue, InvalidValue> {
        values
            .iter()
            .map(|v| text(v))
            .collect::<Result<_, _>>()
            .map(FieldValue::List)
    };
    assert_eq!(
        tags.check(&of(&["a"])?),
        Err(FieldProblem::TooFewEntries { min: 2 })
    );
    assert_eq!(
        tags.check(&of(&["a", "b", "c", "d"])?),
        Err(FieldProblem::TooManyEntries { max: 3 })
    );
    assert_eq!(tags.check(&of(&["a", "a"])?), Err(FieldProblem::Duplicate));
    assert_eq!(tags.check(&of(&["a", "b"])?), Ok(()));
    let unbounded = declare(
        FieldType::Text,
        FieldOptions {
            list: true,
            ..FieldOptions::default()
        },
    )?;
    assert_eq!(
        unbounded.check(&of(&[])?),
        Err(FieldProblem::TooFewEntries { min: 1 })
    );
    let many: Vec<String> = (0..1_001).map(|n| n.to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(
        unbounded.check(&of(&many)?),
        Err(FieldProblem::TooManyEntries { max: 1_000 })
    );
    Ok(())
}

#[test]
fn every_problem_reads_as_a_sentence_ending() {
    for (problem, message) in [
        (FieldProblem::Unknown, "is not a field of this type"),
        (FieldProblem::Missing, "is required"),
        (FieldProblem::Duplicate, "lists the same value twice"),
        (
            FieldProblem::LineBreak,
            "must be one line; declare the field `long_text` for several",
        ),
    ] {
        assert_eq!(problem.to_string(), message);
    }
}

/// A declaration of each type, with and without `list`, and a value it accepts.
fn accepted() -> impl Strategy<Value = (FieldType, bool, i64)> {
    (
        prop::sample::select(FieldType::ALL.to_vec()),
        any::<bool>(),
        -1_000i64..1_000,
    )
}

/// A value of `field_type` made from `n`.
fn value_of(field_type: FieldType, n: i64) -> Result<FieldValue, InvalidValue> {
    let recipes = custom("recipes")?;
    match field_type {
        FieldType::Text => text(&format!("t{n}")),
        FieldType::LongText => long(&format!("l\n{n}")),
        FieldType::Integer => Ok(FieldValue::Integer(n)),
        FieldType::Decimal => decimal(i32::try_from(n).map_or(0.0, f64::from) / 4.0),
        FieldType::Boolean => Ok(FieldValue::Boolean(n % 2 == 0)),
        FieldType::Date => date(&format!("2026-01-{:02}", n.rem_euclid(28) + 1)),
        FieldType::Choice => Ok(FieldValue::Choice(format!("c{}", n.rem_euclid(3)))),
        FieldType::Address => FieldValue::address(&format!("https://example.com/{n}")),
        FieldType::Media => MediaReference::parse(&format!("m/{}.jpg", n.rem_euclid(9)))
            .map(Medium::new)
            .map(FieldValue::Media),
        FieldType::Reference => reference(recipes, &format!("r{}", n.rem_euclid(9))),
    }
}

/// The rules a declaration of `field_type` needs: values for a choice, kinds for a reference.
fn needed(field_type: FieldType) -> Result<FieldRules, InvalidValue> {
    Ok(match field_type {
        FieldType::Choice => choices(&["c0", "c1", "c2"]),
        FieldType::Reference => kinds(&[custom("recipes")?]),
        _ => FieldRules::default(),
    })
}

proptest! {
    #[test]
    fn a_default_new_accepts_passes_check((field_type, list, n) in accepted()) {
        let value = value_of(field_type, n).unwrap();
        let default = if list { FieldValue::List(vec![value]) } else { value };
        let declaration = declare(
            field_type,
            FieldOptions {
                list,
                default: Some(default.clone()),
                rules: needed(field_type).unwrap(),
                ..FieldOptions::default()
            },
        )
        .unwrap();
        prop_assert_eq!(declaration.check(&default), Ok(()));
        let default = declaration.options().default.clone().unwrap();
        prop_assert_eq!(declaration.check(&default), Ok(()));
    }

    #[test]
    fn the_order_of_one_type_s_values_is_total_and_agrees_with_equality(
        field_type in prop::sample::select(FieldType::ALL.to_vec()),
        a in -50i64..50,
        b in -50i64..50,
        c in -50i64..50,
    ) {
        let (a, b, c) = (
            value_of(field_type, a).unwrap(),
            value_of(field_type, b).unwrap(),
            value_of(field_type, c).unwrap(),
        );
        prop_assert_eq!(a.cmp(&b) == std::cmp::Ordering::Equal, a == b);
        prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
        if a <= b && b <= c {
            prop_assert!(a <= c);
        }
        prop_assert_eq!(a.partial_cmp(&b), Some(a.cmp(&b)));
    }
}

#[test]
fn values_of_different_types_order_by_type() -> TestResult {
    let ordered = [
        text("z")?,
        long("a")?,
        FieldValue::Integer(9),
        decimal(-1.0)?,
        FieldValue::Boolean(false),
        date("2026-01-01")?,
        FieldValue::Choice("a".to_owned()),
        FieldValue::address("https://a.example/")?,
        FieldValue::Media(Medium::new(MediaReference::parse("a.jpg")?)),
        reference(ContentKind::Post, "a")?,
        FieldValue::List(Vec::new()),
    ];
    assert!(
        FieldValue::List(vec![FieldValue::Integer(1)])
            < FieldValue::List(vec![FieldValue::Integer(2)])
    );
    let sorted: BTreeSet<&FieldValue> = ordered.iter().collect();
    assert_eq!(
        sorted.into_iter().collect::<Vec<_>>(),
        ordered.iter().collect::<Vec<_>>()
    );
    Ok(())
}
