//! Contract tests of what plugins declare and subscribe to (specs/081-plugin-events data-model.md,
//! research R3, R4).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::extension::{Need, ShownText};
use domain::plugin_event::{
    Declaration, Emission, EventShape, LocalEventName, Mismatch, PluginEventName,
    PluginSubscription, ValueKind, ValueName, ValueType, ValueUse,
};
use domain::policy::ExtensionId;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

/// The shape with `values`, each a name and its type as a manifest has them.
fn shape(values: &[(&str, &str)]) -> Result<EventShape, InvalidValue> {
    values
        .iter()
        .map(|(name, text)| Ok((ValueName::new(name)?, ValueUse::parse(text)?)))
        .collect::<Result<Vec<_>, _>>()
        .and_then(EventShape::new)
}

fn named(name: &str) -> Option<ValueName> {
    ValueName::new(name).ok()
}

#[test]
fn the_name_of_an_event_has_parts_of_letters_digits_and_hyphens() {
    let longest = "a".repeat(LocalEventName::MAX);
    for name in [
        "viewed",
        "product.viewed",
        "a.b.c",
        "order-2.paid",
        &longest,
    ] {
        let read = LocalEventName::new(name).map(|name| name.to_string());
        assert_eq!(read, Ok(name.to_owned()));
    }
    for name in [
        "", ".", "a.", ".a", "a..b", "A", "a b", "2a", "a.2b", "-a", "a-", "a-.b", "a_b", "é",
        "a:b", "a/b",
    ] {
        let read = LocalEventName::new(name);
        assert!(
            matches!(read, Err(InvalidValue::Malformed { .. })),
            "{name}"
        );
    }
    let long = "a".repeat(LocalEventName::MAX + 1);
    let too_long = InvalidValue::TooLong {
        max: 100,
        found: 101,
    };
    assert_eq!(LocalEventName::new(&long), Err(too_long));
    assert_eq!(LocalEventName::new("a.b").unwrap().as_str(), "a.b");
}

#[test]
fn a_full_name_has_the_plugin_and_its_event() {
    let name = PluginEventName::parse("acme/shop:product.viewed").unwrap();
    assert_eq!(name.to_string(), "acme/shop:product.viewed");
    assert_eq!(name.emitter(), &ExtensionId::parse("acme/shop").unwrap());
    assert_eq!(
        name.event(),
        &LocalEventName::new("product.viewed").unwrap()
    );
    let made = PluginEventName::new(name.emitter().clone(), name.event().clone());
    assert_eq!(made, name);
    for text in [
        "product.viewed",
        "acme/shop",
        "acme:viewed",
        "acme/shop:",
        ":viewed",
        "acme/shop:a:b",
        "acme/shop:A",
    ] {
        assert!(PluginEventName::parse(text).is_err(), "{text}");
    }
}

#[test]
fn the_name_of_a_value_can_be_that_of_a_field_in_code() {
    let longest = "a".repeat(ValueName::MAX);
    for name in ["a", "product", "price_2", "a__b", &longest] {
        let read = ValueName::new(name).unwrap();
        assert_eq!((read.as_str(), read.to_string()), (name, name.to_owned()));
    }
    for name in ["", "_a", "2a", "A", "a-b", "a.b", "a b", "é"] {
        let read = ValueName::new(name);
        assert!(
            matches!(read, Err(InvalidValue::Malformed { .. })),
            "{name}"
        );
    }
    let long = "a".repeat(ValueName::MAX + 1);
    assert!(matches!(
        ValueName::new(&long),
        Err(InvalidValue::TooLong { max: 50, found: 51 })
    ));
}

#[test]
fn a_type_is_written_as_it_is_read() {
    let kinds = [
        ("text", ValueKind::Text),
        ("integer", ValueKind::Integer),
        ("number", ValueKind::Number),
        ("boolean", ValueKind::Boolean),
    ];
    assert_eq!(kinds.map(|(_, kind)| kind), ValueKind::ALL);
    for (name, kind) in kinds {
        for (list, ending) in [(false, ""), (true, "[]")] {
            for (optional, mark) in [(false, ""), (true, "?")] {
                let text = format!("{name}{ending}{mark}");
                let value = ValueUse {
                    of: ValueType { kind, list },
                    optional,
                };
                assert_eq!(ValueUse::parse(&text), Ok(value), "{text}");
                assert_eq!(value.to_string(), text);
            }
        }
    }
    for text in [
        "", "Text", "string", "text?[]", "text[][]", "text??", " text", "[]", "?",
    ] {
        let read = ValueUse::parse(text);
        assert!(
            matches!(read, Err(InvalidValue::Malformed { .. })),
            "{text}"
        );
    }
}

#[test]
fn an_event_has_at_most_fifty_values() {
    let values = |count: usize| {
        EventShape::new((0..count).map(|at| {
            let value = ValueUse::parse("text").expect("a type");
            (named(&format!("v{at}")).expect("a name"), value)
        }))
    };
    assert_eq!(values(0), Ok(EventShape::default()));
    assert_eq!(values(50).map(|shape| shape.values().len()), Ok(50));
    assert_eq!(values(51), Err(InvalidValue::TooMany { max: 50 }));
}

#[test]
fn a_subscription_is_required_unless_it_says_otherwise() {
    let subscription = PluginSubscription::default();
    assert_eq!(subscription.need, Need::Required);
    assert_eq!(subscription.shape, EventShape::default());
}

#[test]
fn values_that_a_subscriber_does_not_name_do_not_matter() {
    let declared = shape(&[("a", "text"), ("b", "integer[]?"), ("c", "number")]).unwrap();
    for used in [
        shape(&[]),
        shape(&[("a", "text")]),
        shape(&[("a", "text?"), ("b", "integer[]?")]),
    ] {
        assert_eq!(used.unwrap().fits(&declared), Ok(()));
    }
}

#[test]
fn everything_that_does_not_fit_is_told_in_the_order_of_the_names() {
    let declared = shape(&[
        ("a", "text"),
        ("b", "integer?"),
        ("c", "number"),
        ("d", "text"),
    ]);
    let used = shape(&[
        ("a", "text[]"),
        ("b", "integer"),
        ("c", "integer?"),
        ("e", "text?"),
    ]);
    let wrong = used.unwrap().fits(&declared.unwrap()).unwrap_err();
    let of = |text: &str| ValueUse::parse(text).unwrap().of;
    assert_eq!(
        wrong,
        [
            Mismatch::OtherType {
                value: named("a").unwrap(),
                used: of("text[]"),
                declared: of("text"),
            },
            Mismatch::MayBeMissing {
                value: named("b").unwrap()
            },
            Mismatch::OtherType {
                value: named("c").unwrap(),
                used: of("integer"),
                declared: of("number"),
            },
            Mismatch::NoValue {
                value: named("e").unwrap()
            },
        ]
    );
    let told: Vec<_> = wrong.iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "`a` is `text`, and not `text[]`",
            "`b` may be missing, and is used as if it were always there",
            "`c` is `number`, and not `integer`",
            "the event has no value `e`",
        ]
    );
}

#[test]
fn a_mismatch_without_a_value_says_what_is_missing() {
    let told = [Mismatch::NoEmitter, Mismatch::NoEvent].map(|one| one.to_string());
    assert_eq!(
        told,
        [
            "the plugin that sends it is not installed, or not loaded",
            "that plugin does not declare this event",
        ]
    );
}

/// Any type of a value.
fn any_use() -> impl Strategy<Value = ValueUse> {
    let kind = proptest::sample::select(ValueKind::ALL.to_vec());
    (kind, any::<bool>(), any::<bool>()).prop_map(|(kind, list, optional)| ValueUse {
        of: ValueType { kind, list },
        optional,
    })
}

/// Any shape with values of a few names, so that two of them have some in common.
fn any_shape() -> impl Strategy<Value = EventShape> {
    let name = "[a-f]".prop_filter_map("a name", |name| named(&name));
    proptest::collection::btree_map(name, any_use(), 0..6)
        .prop_map(|values| EventShape::new(values).unwrap_or_default())
}

/// Data for `shape`: everything, or only what must be there.
fn data(shape: &EventShape, all: bool) -> Json {
    let values = shape
        .values()
        .iter()
        .filter(|(_, value)| all || !value.optional);
    values
        .map(|(name, value)| {
            let one = match value.of.kind {
                ValueKind::Text => json!("é\n"),
                ValueKind::Integer => json!(-7),
                ValueKind::Number => json!(0.1),
                ValueKind::Boolean => json!(true),
            };
            let one = if value.of.list { json!([one]) } else { one };
            (name.to_string(), one)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// The data that a subscriber using `used` gets of an event `e` of `declared` with `data`.
fn received(used: &EventShape, declared: &EventShape, data: &Json) -> Option<Json> {
    let name = LocalEventName::new("e").ok()?;
    let declaration = Declaration {
        shape: declared.clone(),
        description: None,
    };
    let emission = json!({"event": "e", "data": data}).to_string();
    let emission =
        Emission::parse(emission.as_bytes(), &BTreeMap::from([(name, declaration)])).ok()?;
    let event = emission.for_subscriber(&ExtensionId::parse("acme/shop").ok()?, used);
    let event: Json = serde_json::from_str(event.data()).ok()?;
    event.get("data").cloned()
}

/// Whether `data` is right for a handler that uses `used`.
fn right(used: &EventShape, data: &Json) -> bool {
    received(used, used, data).as_ref() == Some(data)
}

proptest! {
    #[test]
    fn a_subscription_that_fits_can_be_given_every_event(used in any_shape(), declared in any_shape()) {
        let fits = used.fits(&declared).is_ok();
        let given = [true, false].map(|all| {
            let data = data(&declared, all);
            received(&used, &declared, &data).is_some_and(|data| right(&used, &data))
        });
        // An integer is a number too, and the types must be the same even so.
        let only_numbers = used.values().iter().any(|(name, value)| {
            let declared = declared.values().get(name).map(|one| one.of.kind);
            value.of.kind == ValueKind::Number && declared == Some(ValueKind::Integer)
        });
        // A value that is optional and unknown is never missed, and yet is a mistake.
        let unknown = used.values().keys().any(|name| !declared.values().contains_key(name));
        prop_assert!(!fits || given == [true, true]);
        prop_assert!(fits || given != [true, true] || only_numbers || unknown);
    }
}

#[test]
fn a_description_is_that_of_a_declaration() {
    let description = ShownText::new("A visitor looks at it.", ShownText::DESCRIPTION).ok();
    let declaration = Declaration {
        shape: EventShape::default(),
        description,
    };
    let text = declaration.description.as_ref().map(ShownText::as_str);
    assert_eq!(text, Some("A visitor looks at it."));
}
