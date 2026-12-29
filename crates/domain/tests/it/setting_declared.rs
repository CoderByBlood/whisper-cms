//! Contract tests of what an extension declares about its settings
//! (specs/029-extension-configuration data-model.md `SettingDeclaration`, `Shape`, `GroupField`,
//! `SettingDeclarations`).

use domain::configuration::InvalidValue;
use domain::content::{FieldRules, FieldValue, Written};
use domain::extension::ShownText;
use domain::setting::{
    About, GroupField, SettingDeclaration, SettingDeclarations, SettingName, SettingType, Settings,
    Shape,
};

type TestResult = Result<(), InvalidValue>;
type Declared = Result<SettingDeclaration, InvalidValue>;

/// What says that a value is needed.
fn needed() -> About {
    About {
        required: true,
        ..About::default()
    }
}

fn single(of: SettingType, rules: FieldRules, default: Option<&Written<'_>>) -> Declared {
    let name = SettingName::new("one")?;
    SettingDeclaration::single(name, About::default(), (of, false), rules, default)
}

fn list(of: SettingType, rules: FieldRules, default: Option<&Written<'_>>) -> Declared {
    let name = SettingName::new("many")?;
    SettingDeclaration::single(name, About::default(), (of, true), rules, default)
}

fn field(name: &str, of: SettingType, about: About) -> Result<GroupField, InvalidValue> {
    GroupField::new(
        SettingName::new(name)?,
        about,
        (of, false),
        FieldRules::default(),
        None,
    )
}

/// A group of rates with a country, which each needs, and `more` fields.
fn rates(
    counts: (Option<usize>, Option<usize>),
    more: Vec<GroupField>,
    default: Option<&Written<'_>>,
) -> Declared {
    let country = field("country", SettingType::Text, needed())?;
    let fields = std::iter::once(country).chain(more).collect();
    let name = SettingName::new("rates")?;
    SettingDeclaration::group(name, About::default(), fields, counts, default)
}

fn values(values: &[&str]) -> FieldRules {
    FieldRules {
        values: values.iter().map(|one| (*one).to_owned()).collect(),
        ..FieldRules::default()
    }
}

#[test]
fn every_type_reads_back_from_its_name() {
    for of in SettingType::ALL {
        assert_eq!(SettingType::parse(of.as_str()), Some(of));
        assert_ne!(of.expected(), "");
    }
    assert_eq!(SettingType::parse("group"), None);
    assert_eq!(SettingType::Color.as_str(), "color");
    assert_eq!(SettingType::LongText.as_str(), "long_text");
}

#[test]
fn a_declaration_is_what_it_was_made_of() -> TestResult {
    let about = About {
        label: Some(ShownText::new("Days", ShownText::NAME)?),
        description: Some(ShownText::new("To pay.", ShownText::DESCRIPTION)?),
        required: false,
    };
    let rules = FieldRules {
        max: Some(FieldValue::Integer(90)),
        ..FieldRules::default()
    };
    let days = SettingDeclaration::single(
        SettingName::new("days")?,
        about.clone(),
        (SettingType::Integer, false),
        rules.clone(),
        Some(&Written::Integer(14)),
    )?;
    assert_eq!((days.name().as_str(), days.about()), ("days", &about));
    let Shape::Single(of) = days.shape() else {
        return Err(InvalidValue::Empty);
    };
    assert_eq!(
        (of.setting_type(), of.is_list()),
        (SettingType::Integer, false)
    );
    assert_eq!(of.rules(), &rules);
    assert_eq!(Ok(of.default().cloned()), days.check(&Written::Integer(14)));
    assert_eq!(days.default(), of.default());

    let price = field("price", SettingType::Decimal, About::default())?;
    let entries = Written::List(vec![Written::Table(vec![("country", Written::Text("AT"))])]);
    let group = rates((Some(1), Some(3)), vec![price.clone()], Some(&entries))?;
    let Shape::Group(of) = group.shape() else {
        return Err(InvalidValue::Empty);
    };
    assert_eq!(of.counts(), (Some(1), Some(3)));
    assert_eq!(of.fields().last(), Some(&price));
    assert_eq!(price.name().as_str(), "price");
    assert!(!price.about().required);
    assert_eq!(price.single().setting_type(), SettingType::Decimal);
    assert_eq!(Ok(of.default().cloned()), group.check(&entries));
    assert_eq!(group.default(), of.default());
    Ok(())
}

#[test]
fn a_rule_is_only_for_its_types() {
    let refused = |rule, field_type| Err(InvalidValue::RuleNotAllowed { rule, field_type });
    let length = || FieldRules {
        max_length: Some(5),
        ..FieldRules::default()
    };
    assert_eq!(
        single(SettingType::Color, length(), None),
        refused("max_length", "color")
    );
    assert_eq!(
        single(SettingType::Address, length(), None),
        refused("max_length", "address")
    );
    assert_eq!(
        single(SettingType::Date, length(), None),
        refused("max_length", "date")
    );
    let counted = || FieldRules {
        max_count: Some(5),
        ..FieldRules::default()
    };
    let one = refused("max_count", "single-valued");
    assert_eq!(single(SettingType::Color, counted(), None), one);
    for of in SettingType::ALL {
        let rules = FieldRules {
            max_count: Some(5),
            ..if of == SettingType::Choice {
                values(&["a"])
            } else {
                FieldRules::default()
            }
        };
        assert!(list(of, rules, None).is_ok(), "{of:?}");
    }
    let missing = InvalidValue::RuleMissing {
        rule: "values",
        field_type: "choice",
    };
    let none = FieldRules::default;
    assert_eq!(single(SettingType::Choice, none(), None), Err(missing));
}

#[test]
fn a_default_keeps_the_rules_of_its_own_declaration() -> TestResult {
    let rules = || FieldRules {
        max: Some(FieldValue::Integer(90)),
        ..FieldRules::default()
    };
    assert!(single(SettingType::Integer, rules(), Some(&Written::Integer(90))).is_ok());
    let refused = |reason: &str| {
        Err(InvalidValue::DefaultRefused {
            reason: reason.to_owned(),
        })
    };
    assert_eq!(
        single(SettingType::Integer, rules(), Some(&Written::Integer(91))),
        refused("`one` is above the maximum, 90")
    );
    let two = Written::List(vec![Written::Text("red"), Written::Integer(1)]);
    assert_eq!(
        list(SettingType::Color, FieldRules::default(), Some(&two)),
        refused(
            "`many[1]` must be a colour of the form `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa`; \
             `many[2]` must be a colour such as `#1a2b3c`, but is an integer"
        )
    );
    let entries = Written::List(vec![Written::Table(vec![])]);
    assert_eq!(
        rates((None, None), vec![], Some(&entries)),
        refused("`rates[1].country` is required")
    );
    // An empty list is no value, so it is no default either.
    let empty = Written::List(vec![]);
    let without = list(SettingType::Text, FieldRules::default(), Some(&empty))?;
    assert_eq!(without.default(), None);
    Ok(())
}

#[test]
fn a_needed_value_has_no_default() -> TestResult {
    let both = Err(InvalidValue::RequiredWithDefault);
    let of = (SettingType::Integer, false);
    let (five, rules) = (Written::Integer(5), FieldRules::default);
    let name = || SettingName::new("one");
    let declared = SettingDeclaration::single(name()?, needed(), of, rules(), Some(&five));
    assert_eq!(declared, both);
    let inner = GroupField::new(name()?, needed(), of, rules(), Some(&five));
    assert_eq!(inner.map(drop), Err(InvalidValue::RequiredWithDefault));
    let fields = vec![field("a", SettingType::Text, About::default())?];
    let entries = Written::List(vec![]);
    let counts = (None, None);
    let group = SettingDeclaration::group(name()?, needed(), fields, counts, Some(&entries));
    assert_eq!(group, both);
    Ok(())
}

#[test]
fn a_group_has_fields_of_different_names_and_1_to_1000_entries() -> TestResult {
    let name = SettingName::new("rates")?;
    let empty = SettingDeclaration::group(name, About::default(), vec![], (None, None), None);
    assert_eq!(empty, Err(InvalidValue::TooFew { min: 1 }));
    let again = vec![field("country", SettingType::Date, About::default())?];
    assert_eq!(
        rates((None, None), again, None),
        Err(InvalidValue::Duplicate)
    );
    let range = Err(InvalidValue::OutOfRange { min: 1, max: 1_000 });
    assert_eq!(rates((Some(0), None), vec![], None), range);
    assert_eq!(rates((None, Some(1_001)), vec![], None), range);
    assert_eq!(
        rates((Some(3), Some(2)), vec![], None),
        Err(InvalidValue::MinAboveMax)
    );
    let declared = SettingDeclarations::new(vec![
        rates((Some(1), Some(1_000)), vec![], None)?,
        single(SettingType::Text, FieldRules::default(), None)?,
    ])?;
    assert_eq!(declared.names(), ["rates", "one"]);
    assert_eq!(declared.fields_of("rates"), ["country"]);
    // One that is no group, and one that is not there.
    assert_eq!(declared.fields_of("one"), Vec::<&str>::new());
    assert_eq!(declared.fields_of("two"), Vec::<&str>::new());
    assert!(rates((Some(2), Some(2)), vec![], None).is_ok());
    Ok(())
}

/// `count` settings of a text each.
fn many(count: usize) -> Result<Vec<SettingDeclaration>, InvalidValue> {
    let about = About::default;
    let of = (SettingType::LongText, false);
    (0..count)
        .map(|at| {
            let name = SettingName::new(&format!("s{at}"))?;
            SettingDeclaration::single(name, about(), of, FieldRules::default(), None)
        })
        .collect()
}

#[test]
fn an_extension_has_at_most_100_settings_the_fields_of_groups_counted() -> TestResult {
    let hundred = SettingDeclarations::new(many(100)?)?;
    assert_eq!(hundred.all().len(), 100);
    // In the order in which they were declared.
    let names: Vec<_> = hundred
        .all()
        .iter()
        .map(|one| one.name().as_str())
        .collect();
    assert_eq!(names.get(..3), Some(&["s0", "s1", "s2"][..]));
    assert!(!hundred.is_empty());
    assert!(SettingDeclarations::default().is_empty());

    let too_many = Err(InvalidValue::TooMany { max: 100 });
    assert_eq!(SettingDeclarations::new(many(101)?), too_many);
    let with_group = |count| -> Result<_, InvalidValue> {
        let mut all = many(count)?;
        all.push(rates((None, None), vec![], None)?);
        SettingDeclarations::new(all)
    };
    assert!(with_group(98).is_ok());
    assert_eq!(with_group(99), too_many);

    let twice = many(1)?.into_iter().chain(many(1)?).collect();
    assert_eq!(
        SettingDeclarations::new(twice),
        Err(InvalidValue::Duplicate)
    );
    Ok(())
}

#[test]
fn defaults_take_at_most_64_kib_together() {
    let long = "x".repeat(9_000);
    let with_defaults = |count: usize| -> Result<_, InvalidValue> {
        let all: Result<Vec<_>, _> = (0..count)
            .map(|at| {
                SettingDeclaration::single(
                    SettingName::new(&format!("s{at}"))?,
                    About::default(),
                    (SettingType::LongText, false),
                    FieldRules::default(),
                    Some(&Written::Text(&long)),
                )
            })
            .collect();
        SettingDeclarations::new(all?)
    };
    assert_eq!(Settings::MAX, 65_536);
    assert!(with_defaults(7).is_ok());
    assert_eq!(
        with_defaults(8),
        Err(InvalidValue::Malformed {
            reason: "have defaults that take more than 64 KiB together",
        })
    );
}

/// Contracts/configuration.md, *Reports*: what an install over an older version tells.
#[test]
fn versions_differ_by_rules_and_not_by_words() -> TestResult {
    let one = |name: &str, about: About, max: Option<i64>| {
        let rules = FieldRules {
            max: max.map(FieldValue::Integer),
            ..FieldRules::default()
        };
        let of = (SettingType::Integer, false);
        SettingDeclaration::single(SettingName::new(name)?, about, of, rules, None)
    };
    let labelled = About {
        label: Some(ShownText::new("Days", ShownText::NAME)?),
        ..About::default()
    };
    let plain = About::default;
    let before = SettingDeclarations::new(vec![
        one("same", plain(), None)?,
        one("gone", plain(), None)?,
        one("rule", plain(), Some(3))?,
        one("need", plain(), None)?,
    ])?;
    let after = SettingDeclarations::new(vec![
        one("new", plain(), None)?,
        one("need", needed(), None)?,
        one("rule", plain(), Some(4))?,
        one("same", labelled, None)?,
    ])?;
    let changes = after.changes(&before);
    let changes: Vec<_> = changes
        .iter()
        .map(|(name, change)| (name.as_str(), change.as_str()))
        .collect();
    let expected = [
        ("gone", "removed"),
        ("need", "changed"),
        ("new", "added"),
        ("rule", "changed"),
    ];
    assert_eq!(changes, expected);
    assert_eq!(after.changes(&after), []);
    Ok(())
}
