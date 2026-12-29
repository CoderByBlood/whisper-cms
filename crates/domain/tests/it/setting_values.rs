//! Contract tests of the values of settings (specs/029-extension-configuration data-model.md
//! `SettingValue`, `Color`, `SettingAddress`, `Settings`; contracts/host-interface.md).

use domain::configuration::{BaseAddress, InvalidValue};
use domain::content::{
    FieldDeclaration, FieldName, FieldOptions, FieldProblem, FieldRules, FieldType, FieldValue,
    NotOfType, Written,
};
use domain::media::Library;
use domain::setting::{
    About, Color, FileValues, GroupField, Reading, Refusal, SettingAddress, SettingDeclaration,
    SettingDeclarations, SettingName, SettingType, Settings, Source, Unresolved,
};
use domain::template::Value;

type TestResult = Result<(), InvalidValue>;

fn declare(
    of: SettingType,
    list: bool,
    rules: FieldRules,
) -> Result<SettingDeclaration, InvalidValue> {
    let name = SettingName::new("one")?;
    SettingDeclaration::single(name, About::default(), (of, list), rules, None)
}

fn base() -> Result<BaseAddress, InvalidValue> {
    BaseAddress::parse("https://example.org/blog/")
}

fn text(value: &str) -> Written<'_> {
    Written::Text(value)
}

/// Rules, and written values to judge by them.
type Case<'a> = (FieldType, bool, FieldRules, Vec<Written<'a>>);

/// Values on both sides of each rule of the types that custom fields and settings share.
fn cases<'a>() -> Vec<Case<'a>> {
    let none = FieldRules::default;
    let date = |text| FieldType::Date.read(&Written::Date(text)).ok();
    let ranged = |min, max| FieldRules { min, max, ..none() };
    let lengths = FieldRules {
        min_length: Some(2),
        max_length: Some(3),
        ..none()
    };
    let counts = FieldRules {
        min_count: Some(2),
        max_count: Some(3),
        ..none()
    };
    let choice = FieldRules {
        values: vec!["EUR".to_owned(), "USD".to_owned()],
        ..none()
    };
    let all = || {
        vec![
            text("ab"),
            text(""),
            text("a\nb"),
            text("a\u{7}"),
            Written::Integer(4),
            Written::Decimal(4.5),
            Written::Decimal(f64::NAN),
            Written::Boolean(true),
            Written::Date("2026-12-24T08:00:00Z"),
            Written::Date("2026-12-24T08:00:00+01:00"),
            Written::Date("2026-12-24"),
            Written::Date("08:00:00"),
            Written::List(vec![]),
            Written::Table(vec![]),
            Written::Nothing,
            text("https://example.org/a"),
            text("http://example.org/a"),
            text("https://ana:pw@example.org/"),
            text("2026/a.jpg"),
            text("../a.jpg"),
        ]
    };
    let mut cases: Vec<Case<'a>> = FieldType::ALL
        .into_iter()
        .filter(|of| !matches!(of, FieldType::Reference | FieldType::Choice))
        .flat_map(|of| [(of, false, none(), all()), (of, true, none(), all())])
        .collect();
    let texts = || ["a", "ab", "abc", "abcd", "äöü"].map(text).to_vec();
    let integers = || [-1, 0, 5, 6].map(Written::Integer).to_vec();
    let dates = [
        "2025-12-31T23:59:59Z",
        "2026-01-01T00:00:00Z",
        "2027-01-01T00:00:01Z",
    ];
    cases.extend([
        (FieldType::Text, false, lengths.clone(), texts()),
        (FieldType::LongText, false, lengths, texts()),
        (
            FieldType::Integer,
            false,
            ranged(Some(FieldValue::Integer(0)), Some(FieldValue::Integer(5))),
            integers(),
        ),
        (
            FieldType::Decimal,
            false,
            ranged(FieldType::Decimal.read(&Written::Decimal(0.5)).ok(), None),
            [0.4, 0.5]
                .map(Written::Decimal)
                .into_iter()
                .chain(integers())
                .collect(),
        ),
        (
            FieldType::Date,
            false,
            ranged(date("2026-01-01T00:00:00Z"), date("2027-01-01T00:00:00Z")),
            dates.map(Written::Date).to_vec(),
        ),
        (
            FieldType::Choice,
            false,
            choice,
            vec![text("EUR"), text("eur"), text(""), Written::Integer(1)],
        ),
        (
            FieldType::Integer,
            true,
            counts,
            vec![
                Written::List(integers()),
                Written::List([1].map(Written::Integer).to_vec()),
                Written::List([1, 2].map(Written::Integer).to_vec()),
                Written::List([1, 1].map(Written::Integer).to_vec()),
                Written::List(vec![Written::Integer(1), text("2")]),
                Written::Integer(1),
            ],
        ),
    ]);
    cases
}

/// Whether a custom field with these rules takes `written`, read as the content of a site is.
fn as_field(
    of: FieldType,
    list: bool,
    rules: FieldRules,
    written: &Written<'_>,
) -> Result<bool, InvalidValue> {
    let options = FieldOptions {
        list,
        rules,
        ..FieldOptions::default()
    };
    let declared = FieldDeclaration::new(FieldName::new("one")?, of, options)?;
    let value = match (list, written) {
        (true, Written::List(items)) if items.is_empty() => return Ok(true),
        (true, Written::List(items)) => {
            let items: Result<Vec<_>, _> = items.iter().map(|item| of.read(item)).collect();
            items.map(FieldValue::List)
        }
        (true, _) => Err(NotOfType::WrongType),
        (false, one) => of.read(one),
    };
    Ok(value.is_ok_and(|value| declared.check(&value).is_ok()))
}

/// FR-002.
#[test]
fn settings_take_what_custom_fields_take() -> TestResult {
    let mut judged = [0, 0];
    for (of, list, rules, written) in cases() {
        let shared = SettingType::parse(of.as_str()).ok_or(InvalidValue::Empty)?;
        let setting = declare(shared, list, rules.clone())?;
        for one in written {
            let expected = as_field(of, list, rules.clone(), &one)?;
            assert_eq!(
                setting.check(&one).is_ok(),
                expected,
                "{of:?} {list} {rules:?} {one:?}"
            );
            judged[usize::from(expected)] += 1;
        }
    }
    assert!(judged.iter().all(|count| *count > 25), "{judged:?}");
    // The one type of custom fields that is none of settings, and is not read without a site.
    let reference = FieldType::Reference.read(&text("recipes/soup"));
    assert_eq!(reference, Err(NotOfType::WrongType));
    Ok(())
}

/// What `of` makes of `written` as JSON, or the problems.
fn given(of: SettingType, list: bool, written: &Written<'_>) -> Result<String, InvalidValue> {
    let declared = declare(of, list, FieldRules::default())?;
    let base = base()?;
    Ok(match declared.check(written) {
        Ok(value) => value.map_or_else(
            || "nothing".to_owned(),
            |value| domain::theme::to_json(&value.given(&base, Library::NONE), ""),
        ),
        Err(problems) => {
            let problems: Vec<_> = problems.iter().map(ToString::to_string).collect();
            problems.join("; ")
        }
    })
}

#[test]
fn every_type_is_given_as_the_host_interface_says() -> TestResult {
    let single = [
        (SettingType::Text, text("a \"b\""), r#""a \"b\"""#),
        (SettingType::LongText, text("a\nb"), r#""a\nb""#),
        (SettingType::Integer, Written::Integer(-3), "-3"),
        (SettingType::Decimal, Written::Decimal(2.5), "2.5"),
        (SettingType::Decimal, Written::Integer(6), "6.0"),
        (SettingType::Boolean, Written::Boolean(true), "true"),
        (SettingType::Boolean, Written::Boolean(false), "false"),
        (
            SettingType::Date,
            Written::Date("2026-12-24 08:00:00+00:00"),
            r#""2026-12-24T08:00:00Z""#,
        ),
        (SettingType::Color, text("#F0a"), r##""#ff00aa""##),
        (SettingType::Color, text("#F0a8"), r##""#ff00aa88""##),
        (SettingType::Color, text("#12345678"), r##""#12345678""##),
        (
            SettingType::Address,
            text("https://example.com/?a=1"),
            r#""https://example.com/?a=1""#,
        ),
        (
            SettingType::Address,
            text("/shop/?a=1"),
            r#""/blog/shop/?a=1""#,
        ),
        (SettingType::Address, text("/"), r#""/blog/""#),
        (
            SettingType::Media,
            text("2026/a b.jpg"),
            r#""/blog/media/2026/a%20b.jpg""#,
        ),
        (
            SettingType::Media,
            text("https://example.com/a.jpg"),
            r#""https://example.com/a.jpg""#,
        ),
    ];
    for (of, written, expected) in single {
        assert_eq!(given(of, false, &written)?, expected, "{of:?}");
        let list = Written::List(vec![written]);
        assert_eq!(given(of, true, &list)?, format!("[{expected}]"), "{of:?}");
    }
    assert_eq!(
        given(SettingType::Integer, true, &Written::List(vec![]))?,
        "nothing"
    );
    Ok(())
}

#[test]
fn a_value_of_another_form_is_refused_without_repeating_it() -> TestResult {
    let refused = [
        (
            SettingType::Integer,
            text("vierzehn"),
            "must be an integer, but is a string",
        ),
        (
            SettingType::Text,
            Written::Integer(7),
            "must be a string, but is an integer",
        ),
        (SettingType::Text, text(""), "must not be empty"),
        (
            SettingType::Integer,
            Written::Decimal(1.5),
            "must be an integer, but is a floating-point number",
        ),
        (
            SettingType::Color,
            Written::Integer(7),
            "must be a colour such as `#1a2b3c`, but is an integer",
        ),
        (
            SettingType::Address,
            Written::Table(vec![]),
            "must be an `https://` address or a path on the site, but is a table",
        ),
        (
            SettingType::Address,
            text("http://example.org/"),
            "must use `https`",
        ),
        (
            SettingType::Address,
            text("//example.org/"),
            "must be a path on the site: one `/`, then visible ASCII without `\\`",
        ),
        (
            SettingType::Date,
            Written::Date("2026-12-24"),
            "must be a date and time in UTC, such as 2026-12-17T08:30:00Z",
        ),
        (
            SettingType::Date,
            text("2026-12-24T08:00:00Z"),
            "must be a date and time in UTC, but is a string",
        ),
        (
            SettingType::Boolean,
            Written::Nothing,
            "must be `true` or `false`, but is an empty value",
        ),
        (
            SettingType::Boolean,
            Written::List(vec![]),
            "must be `true` or `false`, but is an array",
        ),
        (
            SettingType::Boolean,
            Written::Date("x"),
            "must be `true` or `false`, but is a date-time",
        ),
        (
            SettingType::Choice,
            Written::Boolean(true),
            "must be a string, but is a boolean",
        ),
    ];
    let choice = || FieldRules {
        values: vec!["EUR".to_owned()],
        ..FieldRules::default()
    };
    for (of, written, expected) in refused {
        let rules = if of == SettingType::Choice {
            choice()
        } else {
            FieldRules::default()
        };
        let problems = declare(of, false, rules)?.check(&written).unwrap_err();
        let said: Vec<_> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(said, [format!("`one` {expected}")]);
        assert!(!format!("{problems:?}").contains("vierzehn"));
    }
    assert_eq!(
        given(SettingType::Integer, true, &Written::Integer(1))?,
        "`one` must be an array of an integer, but is an integer"
    );
    let two = Written::List(vec![text("a"), Written::Integer(1), text("b")]);
    assert_eq!(
        given(SettingType::Integer, true, &two)?,
        "`one[1]` must be an integer, but is a string; `one[3]` must be an integer, but is a string"
    );
    Ok(())
}

#[test]
fn a_colour_has_3_4_6_or_8_hexadecimal_digits() {
    for good in ["#abc", "#ABCD", "#a1b2c3", "#A1B2C3D4"] {
        assert!(Color::parse(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "#",
        "abc",
        "#ab",
        "#abcde",
        "#abcdefa",
        "#abcdefabc",
        "#ggg",
        "red",
        "#äb",
        "# abc",
        "#abc;",
        "rgb(1,2,3)",
    ] {
        assert!(Color::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn an_address_is_https_or_on_the_site() {
    assert!(matches!(
        SettingAddress::parse("https://example.org/"),
        Ok(SettingAddress::Https(_))
    ));
    assert!(matches!(
        SettingAddress::parse("/a"),
        Ok(SettingAddress::OnSite(_))
    ));
    for bad in [
        "",
        "a",
        "//a",
        "/\\a",
        "/ä",
        "/a b",
        "javascript:alert(1)",
        "https://a:b@c/",
    ] {
        assert!(SettingAddress::parse(bad).is_err(), "{bad}");
    }
}

/// `currency`, which is needed; `days`, by default 14; `note`, without a default; and `rates`, entries of a
/// `country`, a `price`, and `tags`.
fn shop() -> Result<SettingDeclarations, InvalidValue> {
    let needed = || About {
        required: true,
        ..About::default()
    };
    let none = FieldRules::default;
    let name = SettingName::new;
    let rates = vec![
        GroupField::new(
            name("country")?,
            needed(),
            (SettingType::Text, false),
            none(),
            None,
        )?,
        GroupField::new(
            name("price")?,
            About::default(),
            (SettingType::Decimal, false),
            none(),
            Some(&Written::Decimal(4.5)),
        )?,
        GroupField::new(
            name("tags")?,
            About::default(),
            (SettingType::Text, true),
            none(),
            None,
        )?,
    ];
    SettingDeclarations::new(vec![
        SettingDeclaration::single(
            name("currency")?,
            needed(),
            (SettingType::Text, false),
            none(),
            None,
        )?,
        SettingDeclaration::single(
            name("days")?,
            About::default(),
            (SettingType::Integer, false),
            none(),
            Some(&Written::Integer(14)),
        )?,
        SettingDeclaration::single(
            name("note")?,
            About::default(),
            (SettingType::LongText, false),
            none(),
            None,
        )?,
        SettingDeclaration::group(
            name("rates")?,
            About::default(),
            rates,
            (Some(2), Some(3)),
            None,
        )?,
    ])
}

/// An entry of `rates`.
fn rate<'a>(fields: &[(&'a str, Written<'a>)]) -> Written<'a> {
    Written::Table(fields.to_vec())
}

#[test]
fn an_entry_of_a_group_has_the_defaults_of_its_fields() -> TestResult {
    let entries = Written::List(vec![
        rate(&[("country", text("AT"))]),
        rate(&[
            ("price", Written::Integer(7)),
            ("country", text("DE")),
            ("tags", Written::List(vec![text("a"), text("b")])),
        ]),
    ]);
    let (values, problems) = shop()?.read(&[("currency", text("EUR")), ("rates", entries)]);
    assert_eq!(problems, []);
    let settings = Settings::new(&shop()?, &values, &base()?, Library::NONE)
        .map_err(|_| InvalidValue::Empty)?;
    assert_eq!(
        settings.read("rates"),
        Reading::Value(
            r#"[{"country":"AT","price":4.5},{"country":"DE","price":7.0,"tags":["a","b"]}]"#
        )
    );
    // No entries are no value.
    let (values, problems) = shop()?.read(&[("rates", Written::List(vec![]))]);
    assert_eq!((values, problems), (FileValues::default(), vec![]));
    Ok(())
}

#[test]
fn every_mistake_in_a_file_is_told_with_its_place() -> TestResult {
    let country = || rate(&[("country", text("AT"))]);
    let of_rates = |entries| -> Result<Vec<String>, InvalidValue> {
        let (values, problems) = shop()?.read(&[("rates", entries)]);
        assert_eq!(values, FileValues::default());
        assert!(problems.iter().all(|problem| problem.setting == "rates"));
        Ok(problems.iter().map(ToString::to_string).collect())
    };
    assert_eq!(
        of_rates(Written::Integer(1))?,
        ["`rates` must be an array of tables, but is an integer"]
    );
    assert_eq!(
        of_rates(Written::List(vec![country()]))?,
        ["`rates` must list at least 2 values"]
    );
    let four = Written::List(vec![country(), country(), country(), country()]);
    assert_eq!(of_rates(four)?, ["`rates` must list at most 3 values"]);
    let wrong = Written::List(vec![
        Written::Integer(1),
        rate(&[
            ("cuntry", text("AT")),
            ("price", text("4")),
            ("tags", Written::List(vec![text("a"), Written::Integer(1)])),
        ]),
        rate(&[
            ("country", text("AT")),
            ("tags", Written::List(vec![text("a"), text("")])),
        ]),
    ]);
    assert_eq!(
        of_rates(wrong)?,
        [
            "`rates[1]` must be a table, but is an integer",
            "`rates[2].cuntry` is not a field of this group",
            "`rates[2].country` is required",
            "`rates[2].price` must be a number, but is a string",
            "`rates[2].tags[2]` must be a string, but is an integer",
            "`rates[3].tags[2]` must not be empty",
        ]
    );

    // The others are kept.
    let given = [
        ("curency", text("EUR")),
        ("days", Written::Integer(3)),
        ("currency", Written::Boolean(true)),
    ];
    let (values, problems) = shop()?.read(&given);
    assert!(values.has(&SettingName::new("days")?));
    let found: Vec<_> = problems
        .iter()
        .map(|one| (one.place(), one.refusal.clone()))
        .collect();
    assert_eq!(
        found.first(),
        Some(&("curency".to_owned(), Refusal::UnknownSetting))
    );
    assert_eq!(
        found.last(),
        Some(&(
            "currency".to_owned(),
            Refusal::WrongType {
                expected: "a string".to_owned(),
                found: "a boolean"
            }
        ))
    );
    assert_eq!(found.len(), 2);
    Ok(())
}

#[test]
fn a_rule_that_is_broken_is_named() -> TestResult {
    let rules = FieldRules {
        max_length: Some(2),
        ..FieldRules::default()
    };
    let problems = declare(SettingType::Text, false, rules)?
        .check(&text("AUT"))
        .unwrap_err();
    let refusals: Vec<_> = problems.into_iter().map(|one| one.refusal).collect();
    assert_eq!(refusals, [Refusal::Rule(FieldProblem::TooLong { max: 2 })]);
    Ok(())
}

/// data-model.md, *Which value applies*.
#[test]
fn the_value_of_the_environment_comes_first_then_the_shared_one_then_the_default() -> TestResult {
    let shop = shop()?;
    let file = |given: &[(&str, Written<'_>)]| shop.read(given).0;
    let countries = |all: &[&'static str]| {
        let entries = all.iter().map(|one| rate(&[("country", text(one))]));
        ("rates", Written::List(entries.collect()))
    };
    let shared = file(&[
        ("currency", text("EUR")),
        ("days", Written::Integer(30)),
        countries(&["AT", "DE", "CH"]),
    ]);
    let own = file(&[("days", Written::Integer(1)), countries(&["US", "CA"])]);
    let empty = file(&[("rates", Written::List(vec![]))]);
    let settings = |values: &FileValues| {
        Settings::new(&shop, values, &base()?, Library::NONE).map_err(|_| InvalidValue::Empty)
    };
    let days = |values: &FileValues| -> Result<String, InvalidValue> {
        Ok(format!("{:?}", settings(values)?.read("days")))
    };
    assert_eq!(days(&own.over(&shared))?, "Value(\"1\")");
    assert_eq!(days(&shared)?, "Value(\"30\")");
    assert_eq!(days(&file(&[("currency", text("EUR"))]))?, "Value(\"14\")");
    // A group takes the place of another as a whole, and an empty one of none.
    let rates = |values: &FileValues| -> Result<usize, InvalidValue> {
        let all = settings(values)?;
        Ok(all.values().part("rates").map_or(0, |rates| {
            (0..9)
                .filter(|at| rates.part(&at.to_string()).is_some())
                .count()
        }))
    };
    assert_eq!(rates(&own.over(&shared))?, 2);
    assert_eq!(rates(&empty.over(&shared))?, 3);

    let child = file(&[
        ("days", Written::Integer(2)),
        ("currency", text("USD")),
        ("note", text("n")),
    ]);
    let source = |name: &str| {
        let declared = shop.all().iter().find(|one| one.name().as_str() == name);
        declared.map(|one| Source::of(one, &own, &shared, &child).as_str())
    };
    assert_eq!(source("days"), Some("own"));
    assert_eq!(source("currency"), Some("shared"));
    assert_eq!(source("note"), Some("child"));
    let days = shop.all().iter().find(|one| one.name().as_str() == "days");
    let none = FileValues::default();
    let source = |child: &FileValues| days.map(|one| Source::of(one, &none, &none, child).as_str());
    assert_eq!(source(&none), Some("default"));
    assert_eq!(source(&child), Some("child"));
    let motto = shop.all().iter().find(|one| one.name().as_str() == "note");
    let source = motto.map(|one| Source::of(one, &none, &none, &none).as_str());
    assert_eq!(source, Some("none"));
    Ok(())
}

#[test]
fn settings_are_read_by_name() -> TestResult {
    let shop = shop()?;
    let base = base()?;
    let missing = Settings::new(&shop, &FileValues::default(), &base, Library::NONE);
    let currency = SettingName::new("currency")?;
    assert_eq!(missing, Err(Unresolved::Missing(vec![currency])));

    let (values, _) = shop.read(&[("currency", text("EUR"))]);
    let settings =
        Settings::new(&shop, &values, &base, Library::NONE).map_err(|_| InvalidValue::Empty)?;
    assert_eq!(settings.read("currency"), Reading::Value("\"EUR\""));
    assert_eq!(settings.read("note"), Reading::NoValue);
    assert_eq!(settings.read("curency"), Reading::Unknown);
    assert_eq!(settings.read(""), Reading::Unknown);
    assert_eq!(settings.count(), 4);
    assert_eq!(settings.json(), r#"{"currency":"EUR","days":14}"#);
    assert_eq!(
        settings.values().part("currency"),
        Some(&Value::text("EUR"))
    );
    assert_eq!(settings.values().part("note"), None);
    // No value gets into a log by accident.
    let shown = format!("{settings:?}");
    assert!(
        shown.contains("currency") && !shown.contains("EUR"),
        "{shown}"
    );

    let (other, _) = shop.read(&[("currency", text("USD"))]);
    let other =
        Settings::new(&shop, &other, &base, Library::NONE).map_err(|_| InvalidValue::Empty)?;
    assert_ne!(settings, other);
    assert_eq!(settings, settings.clone());
    Ok(())
}

#[test]
fn all_values_together_take_at_most_64_kib() -> TestResult {
    let many: Result<Vec<_>, _> = (0..10)
        .map(|at| {
            let name = SettingName::new(&format!("s{at}"))?;
            let of = (SettingType::LongText, false);
            SettingDeclaration::single(name, About::default(), of, FieldRules::default(), None)
        })
        .collect();
    let declared = SettingDeclarations::new(many?)?;
    let names: Vec<String> = (0..10).map(|at| format!("s{at}")).collect();
    // Each takes `"s0":"…",`, so 8 bytes besides its text, and all the two braces less a comma.
    let sized = |total: usize| -> Result<Result<usize, Unresolved>, InvalidValue> {
        let last = total - 81 - 9 * 6_500;
        let texts: Vec<String> = (0..10)
            .map(|at| "x".repeat(if at == 0 { last } else { 6_500 }))
            .collect();
        let given: Vec<_> = names
            .iter()
            .zip(&texts)
            .map(|(name, one)| (name.as_str(), text(one)))
            .collect();
        let (values, problems) = declared.read(&given);
        assert_eq!(problems, []);
        Ok(Settings::new(&declared, &values, &base()?, Library::NONE).map(|all| all.json().len()))
    };
    assert_eq!(sized(65_536)?, Ok(65_536));
    assert_eq!(sized(65_537)?, Err(Unresolved::TooLarge(65_537)));
    Ok(())
}

/// A list that needs several values has as many in its example, each another one.
#[test]
fn an_example_of_a_list_has_as_many_values_as_it_needs() -> Result<(), InvalidValue> {
    let rules = || FieldRules {
        min_count: Some(3),
        ..FieldRules::default()
    };
    for (of, expected) in [
        (SettingType::Integer, "[1, 2, 3]"),
        (SettingType::Decimal, "[1.0, 2.0, 3.0]"),
        (SettingType::Text, r#"["text", "text-2", "text-3"]"#),
    ] {
        let one = SettingName::new("one")?;
        let list =
            SettingDeclaration::single(one.clone(), About::default(), (of, true), rules(), None)?;
        let declared = SettingDeclarations::new(vec![list])?;
        assert_eq!(
            declared.to_set(&[one]),
            format!("[settings]\none = {expected}\n")
        );
    }
    Ok(())
}

/// Each value of a list that is of another type is named by its place.
#[test]
fn a_wrong_value_of_a_list_is_told_at_its_place() -> TestResult {
    let mixed = Written::List(vec![Written::Integer(1), text("x"), Written::Boolean(true)]);
    let told = given(SettingType::Integer, true, &mixed)?;
    for place in ["`one[2]`", "`one[3]`"] {
        assert!(told.contains(place), "{told}");
    }
    assert!(!told.contains("`one[1]`"), "{told}");
    Ok(())
}

/// So is each that breaks a rule.
#[test]
fn a_value_of_a_list_that_breaks_a_rule_is_told_at_its_place() -> TestResult {
    let rules = FieldRules {
        max: Some(FieldValue::Integer(5)),
        ..FieldRules::default()
    };
    let list = Written::List([6, 5, 7].map(Written::Integer).to_vec());
    let checked = declare(SettingType::Integer, true, rules)?.check(&list);
    let problems = checked.unwrap_err();
    let entries: Vec<_> = problems.iter().map(|problem| problem.entry).collect();
    assert_eq!(entries, [Some(0), Some(2)]);
    Ok(())
}
