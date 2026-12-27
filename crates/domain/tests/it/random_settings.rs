//! Random declarations and values are refused or keep every rule (specs/029-extension-configuration
//! SC-003). The rules are written here again, by other means than in the code.

use domain::configuration::{BaseAddress, InvalidValue};
use domain::content::{FieldRules, FieldValue, Written};
use domain::setting::{
    About, FileValues, Reading, SettingDeclaration, SettingDeclarations, SettingName, SettingType,
    Settings,
};
use proptest::prelude::*;

/// Written values of every kind, near the edges of the rules.
fn written() -> impl Strategy<Value = Written<'static>> {
    let texts = prop::sample::select(vec![
        "",
        "a",
        "ab",
        "abc",
        "abcd",
        "a\nb",
        "a\u{0}",
        "#fff",
        "#FFFF",
        "#ggg",
        "/a",
        "//a",
        "/",
        "https://example.org/",
        "http://example.org/",
        "a.jpg",
        "../a.jpg",
        "EUR",
        "</style>",
    ]);
    let dates = prop::sample::select(vec![
        "2026-12-24T08:00:00Z",
        "2026-12-24",
        "2026-12-24T08:00:00+01:00",
        "08:00:00",
    ]);
    let leaf = prop_oneof![
        texts.prop_map(Written::Text),
        (-3_i64..8).prop_map(Written::Integer),
        any::<i64>().prop_map(Written::Integer),
        any::<f64>().prop_map(Written::Decimal),
        any::<bool>().prop_map(Written::Boolean),
        dates.prop_map(Written::Date),
        Just(Written::Nothing),
    ];
    leaf.prop_recursive(2, 12, 4, |inner| {
        let names = prop::sample::select(vec!["one", "two"]);
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Written::List),
            prop::collection::vec((names, inner), 0..3).prop_map(Written::Table),
        ]
    })
}

/// Rules that some types take and others refuse.
fn rules() -> impl Strategy<Value = FieldRules> {
    let small = || prop::option::weighted(0.2, 0_usize..4);
    let bound = || prop::option::weighted(0.2, (-2_i64..6).prop_map(FieldValue::Integer));
    (
        small(),
        small(),
        bound(),
        bound(),
        small(),
        small(),
        any::<bool>(),
    )
        .prop_map(
            |(min_length, max_length, min, max, min_count, max_count, choice)| FieldRules {
                min_length,
                max_length,
                min,
                max,
                min_count,
                max_count,
                values: if choice {
                    vec!["EUR".to_owned()]
                } else {
                    vec![]
                },
                ..FieldRules::default()
            },
        )
}

/// Whether `json`, one value of a setting of `of`, keeps `rules`.
fn keeps(of: SettingType, rules: &FieldRules, json: &serde_json::Value) -> bool {
    let integer = |bound: &Option<FieldValue>| match bound {
        Some(FieldValue::Integer(bound)) => Some(*bound),
        _ => None,
    };
    let Some(text) = json.as_str() else {
        return match of {
            SettingType::Integer => json.as_i64().is_some_and(|number| {
                integer(&rules.min).is_none_or(|min| min <= number)
                    && integer(&rules.max).is_none_or(|max| number <= max)
            }),
            SettingType::Decimal => json.as_f64().is_some_and(f64::is_finite),
            SettingType::Boolean => json.is_boolean(),
            _ => false,
        };
    };
    let length = text.chars().count();
    let sized = rules.min_length.is_none_or(|min| min <= length)
        && rules.max_length.is_none_or(|max| length <= max);
    match of {
        SettingType::Text => sized && !text.is_empty() && !text.contains('\n'),
        SettingType::LongText => sized && !text.is_empty() && !text.contains('\u{0}'),
        SettingType::Date => text == "2026-12-24T08:00:00Z",
        SettingType::Choice => text == "EUR",
        SettingType::Color => {
            matches!(text.len(), 7 | 9) && text.trim_start_matches(['#', 'f']).is_empty()
        }
        SettingType::Address | SettingType::Media => {
            text.starts_with("https://") || text.starts_with("/b/") && !text.contains("..")
        }
        _ => false,
    }
}

proptest! {
    #[test]
    fn a_value_is_refused_or_keeps_every_rule(
        of in prop::sample::select(SettingType::ALL.to_vec()),
        list in any::<bool>(),
        rules in rules(),
        default in prop::option::of(written()),
        value in written(),
    ) {
        let declare = || -> Result<_, InvalidValue> {
            let name = SettingName::new("one")?;
            let about = About::default();
            let one = SettingDeclaration::single(name, about, (of, list), rules.clone(), default.as_ref())?;
            Ok((SettingDeclarations::new(vec![one])?, BaseAddress::parse("https://example.org/b/")?))
        };
        if let Ok((declared, base)) = declare() {
            let (values, problems) = declared.read(&[("one", value)]);
            prop_assert!(problems.is_empty() || values == FileValues::default());
            let settings = Settings::new(&declared, &values, &base, domain::media::Library::NONE);
            let settings = settings.map_err(|_| TestCaseError::fail("a small value that is not needed"))?;
            if let Reading::Value(text) = settings.read("one") {
                let json: serde_json::Value = serde_json::from_str(text)
                    .map_err(|error| TestCaseError::fail(error.to_string()))?;
                if list {
                    let all = json.as_array().cloned().unwrap_or_default();
                    let count = all.len();
                    prop_assert!(count >= rules.min_count.unwrap_or(1));
                    prop_assert!(rules.max_count.is_none_or(|max| count <= max));
                    prop_assert!(all.iter().all(|one| keeps(of, &rules, one)), "{:?} {}", of, text);
                } else {
                    prop_assert!(keeps(of, &rules, &json), "{:?} {}", of, text);
                }
            }
        }
    }
}
