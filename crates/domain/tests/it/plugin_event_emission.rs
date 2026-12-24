//! Contract tests of what a plugin emits and a subscriber gets (specs/081-plugin-events
//! data-model.md, contracts/host-interface.md).

use std::collections::BTreeMap;

use domain::plugin_event::{
    Declaration, Emission, EmitLimits, EmitRefusal, EventShape, LocalEventName, ValueName, ValueUse,
};
use domain::policy::ExtensionId;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

fn shape(values: &[(&str, &str)]) -> EventShape {
    let values = values.iter().filter_map(|(name, of)| {
        let name = ValueName::new(name).ok()?;
        Some((name, ValueUse::parse(of).ok()?))
    });
    EventShape::new(values).unwrap_or_default()
}

/// The declarations of a plugin with the one event `viewed`, which has `values`.
fn declared(values: &[(&str, &str)]) -> BTreeMap<LocalEventName, Declaration> {
    let declaration = Declaration {
        shape: shape(values),
        description: None,
    };
    let name = LocalEventName::new("viewed").ok();
    name.map(|name| (name, declaration)).into_iter().collect()
}

/// What comes of emitting `viewed` with `data`, written as it is here, where it has `values`: the
/// data that a subscriber to everything gets.
fn emitted(values: &[(&str, &str)], data: &str) -> Result<String, EmitRefusal> {
    let text = format!(r#"{{"event":"viewed","data":{data}}}"#);
    let emission = Emission::parse(text.as_bytes(), &declared(values))?;
    let shop = ExtensionId::parse("acme/shop").ok();
    let event = shop.map(|shop| emission.for_subscriber(&shop, &shape(values)));
    let start = r#"{"event":"acme/shop:viewed","data":"#;
    let data = event.as_ref().and_then(|event| {
        let data = event.data().strip_prefix(start)?;
        data.strip_suffix('}')
    });
    Ok(data.unwrap_or("not in the frame of an event").to_owned())
}

#[test]
fn a_subscriber_gets_the_values_that_it_named_in_the_order_of_their_names() {
    let values = [("product", "text"), ("price", "number"), ("note", "text?")];
    let text = r#"{ "data": {"product": "A-17", "price": 12.5}, "event": "viewed" }"#;
    let emission = Emission::parse(text.as_bytes(), &declared(&values)).unwrap();
    assert_eq!(emission.event().as_str(), "viewed");
    let shop = ExtensionId::parse("acme/shop").unwrap();
    let all = emission.for_subscriber(&shop, &shape(&values));
    assert_eq!(
        all.data(),
        r#"{"event":"acme/shop:viewed","data":{"price":12.5,"product":"A-17"}}"#
    );
    assert_eq!(all.name().to_string(), "acme/shop:viewed");
    let some = emission.for_subscriber(&shop, &shape(&[("product", "text"), ("note", "text?")]));
    assert_eq!(
        some.data(),
        r#"{"event":"acme/shop:viewed","data":{"product":"A-17"}}"#
    );
    let none = emission.for_subscriber(&shop, &EventShape::default());
    assert_eq!(none.data(), r#"{"event":"acme/shop:viewed","data":{}}"#);
}

#[test]
fn each_type_takes_its_own_values_and_no_others() {
    let taken = [
        ("text", r#""""#, r#""""#),
        ("text", r#""\u0041\u00e9\n\"""#, r#""Aé\n\"""#),
        ("integer", "0", "0"),
        ("integer", "9223372036854775807", "9223372036854775807"),
        ("integer", "-9223372036854775808", "-9223372036854775808"),
        ("number", "3", "3.0"),
        ("number", "0.1", "0.1"),
        ("number", "-0.0", "-0.0"),
        (
            "number",
            "1.7976931348623157e308",
            "1.7976931348623157e+308",
        ),
        ("number", "5e-324", "5e-324"),
        ("boolean", "true", "true"),
        ("text[]", "[]", "[]"),
        ("integer[]", "[1, 2]", "[1,2]"),
        ("number[]", "[1, 2.5]", "[1.0,2.5]"),
        ("boolean[]", "[false]", "[false]"),
    ];
    for (of, given, got) in taken {
        let data = format!(r#"{{"v":{given}}}"#);
        let got = Ok(format!(r#"{{"v":{got}}}"#));
        assert_eq!(emitted(&[("v", of)], &data), got, "{of} {given}");
    }
    let refused = [
        ("text", "1"),
        ("text", "null"),
        ("text", r#"["a"]"#),
        ("integer", "1.0"),
        ("integer", "1e3"),
        ("integer", "9223372036854775808"),
        ("integer", r#""1""#),
        ("number", r#""1""#),
        ("number", "true"),
        ("boolean", "0"),
        ("text[]", r#""a""#),
        ("text[]", r#"["a",1]"#),
        ("integer[]", "[[1]]"),
        ("boolean[]", "[null]"),
        ("text?", "null"),
    ];
    for (of, given) in refused {
        let data = format!(r#"{{"v":{given}}}"#);
        let got = emitted(&[("v", of)], &data);
        assert_eq!(got, Err(EmitRefusal::Values), "{of} {given}");
    }
}

#[test]
fn a_value_must_be_declared_and_there_unless_it_may_be_missing() {
    let values = [("a", "text"), ("b", "text?")];
    assert_eq!(
        emitted(&values, r#"{"a":"x"}"#),
        Ok(r#"{"a":"x"}"#.to_owned())
    );
    for data in [
        r#"{"b":"x"}"#,
        "{}",
        r#"{"a":"x","c":"y"}"#,
        r#"{"a":"x","A":"y"}"#,
    ] {
        assert_eq!(emitted(&values, data), Err(EmitRefusal::Values), "{data}");
    }
}

#[test]
fn a_value_that_is_there_twice_is_refused_whatever_texts_contain() {
    let values = [("a", "text"), ("b", "text?")];
    for data in [
        r#"{"a":"x","a":"x"}"#,
        r#"{"a":"x","\u0061":"y"}"#,
        r#"{"a":"x","b":"y","b":"z"}"#,
    ] {
        assert_eq!(emitted(&values, data), Err(EmitRefusal::Values), "{data}");
    }
    let odd = r#"{"a":"\"a\":\"x\\","b":":::"}"#;
    assert_eq!(emitted(&values, odd), Ok(odd.to_owned()));
    let twice = br#"{"event":"viewed","event":"viewed","data":{}}"#;
    assert_eq!(
        Emission::parse(twice, &declared(&[])),
        Err(EmitRefusal::Values)
    );
}

#[test]
fn what_is_not_written_as_an_event_is_refused() {
    let declared = declared(&[]);
    for text in [
        "",
        "[]",
        "viewed",
        r#"{"event":"viewed"}"#,
        r#"{"data":{}}"#,
        r#"{"event":1,"data":{}}"#,
        r#"{"event":"viewed","data":[]}"#,
        r#"{"event":"viewed","data":{},"to":"beta/stats"}"#,
        r#"{"event":"viewed","data":{}} "x""#,
        r#"{"event":"viewed","data":{"n":1e999}}"#,
        r#"{"event":"viewed","data":{"n":NaN}}"#,
    ] {
        let given = Emission::parse(text.as_bytes(), &declared);
        assert_eq!(given, Err(EmitRefusal::Malformed), "{text}");
    }
    let broken = Emission::parse(b"{\"event\":\"viewed\",\"data\":{\"\xff\":1}}", &declared);
    assert_eq!(broken, Err(EmitRefusal::Malformed));
}

#[test]
fn only_declared_events_are_taken() {
    for name in ["bought", "acme/shop:viewed", "Viewed", ""] {
        let text = json!({"event": name, "data": {}}).to_string();
        let given = Emission::parse(text.as_bytes(), &declared(&[]));
        assert_eq!(given, Err(EmitRefusal::NotDeclared), "{name}");
    }
}

#[test]
fn a_value_and_all_data_have_a_largest_size_as_they_are_sent() {
    // The quotes count, and so does what an escape is written with.
    let text = |letters: usize| format!(r#"{{"v":"{}"}}"#, "a".repeat(letters));
    assert!(emitted(&[("v", "text")], &text(EmitLimits::VALUE - 2)).is_ok());
    let more = emitted(&[("v", "text")], &text(EmitLimits::VALUE - 1));
    assert_eq!(more, Err(EmitRefusal::TooLarge));
    let list = format!("{{\"v\":[{}1]}}", "1,".repeat(EmitLimits::VALUE / 2));
    assert_eq!(
        emitted(&[("v", "integer[]")], &list),
        Err(EmitRefusal::TooLarge)
    );

    let names = ["a", "b", "c", "d", "e"];
    let values = names.map(|name| (name, "text"));
    // `{"a":"…","b":"…",…}`: 6 bytes for each value beside its letters, and one for the end.
    let data = |last: usize| {
        let sizes = [4_000, 4_000, 4_000, 4_000, last];
        let data: serde_json::Map<_, _> = names
            .iter()
            .zip(sizes)
            .map(|(name, size)| ((*name).to_owned(), Json::from("a".repeat(size))))
            .collect();
        Json::from(data).to_string()
    };
    let left = EmitLimits::DATA - 16_000 - 5 * 7 + 5 - 6;
    let fitting = (left - 20..left + 20)
        .filter(|size| emitted(&values, &data(*size)).is_ok())
        .max()
        .expect("one that fits");
    assert_eq!(data(fitting).len(), EmitLimits::DATA);
    assert_eq!(
        emitted(&values, &data(fitting + 1)),
        Err(EmitRefusal::TooLarge)
    );
}

#[test]
fn what_is_far_too_long_is_not_even_read() {
    let spaces = " ".repeat(EmitLimits::BYTES);
    let text = format!("{spaces}{{}}");
    let given = Emission::parse(text.as_bytes(), &declared(&[]));
    assert_eq!(given, Err(EmitRefusal::TooLarge));
}

#[test]
fn a_refusal_has_a_number_a_name_and_a_reason() {
    let all: Vec<_> = EmitRefusal::ALL
        .iter()
        .map(|one| (one.number(), one.as_str()))
        .collect();
    assert_eq!(
        all,
        [
            (1, "malformed"),
            (2, "too-many"),
            (3, "too-large"),
            (4, "not-declared"),
            (5, "values"),
        ]
    );
    for one in EmitRefusal::ALL {
        assert_eq!(EmitRefusal::named(one.as_str()), Some(*one));
        assert_ne!(one.to_string(), one.as_str());
    }
    assert_eq!(EmitRefusal::named("fine"), None);
}

proptest! {
    #[test]
    fn every_text_integer_and_number_arrives_as_it_was_sent(
        text in any::<String>().prop_map(|text| text.chars().take(500).collect::<String>()),
        integer in any::<i64>(),
        number in any::<u64>().prop_map(f64::from_bits).prop_filter("finite", |one| one.is_finite()),
    ) {
        let values = [("t", "text"), ("i", "integer"), ("n", "number")];
        let data = json!({"t": text, "i": integer, "n": number});
        let got = emitted(&values, &data.to_string());
        let got: Json = serde_json::from_str(&got.expect("taken")).expect("JSON");
        prop_assert_eq!(&got["t"], &data["t"]);
        prop_assert_eq!(got["i"].as_i64(), Some(integer));
        prop_assert_eq!(got["n"].as_f64().map(f64::to_bits), Some(number.to_bits()));
    }

    #[test]
    fn nothing_that_is_emitted_makes_it_panic(text in any::<Vec<u8>>()) {
        let _ = Emission::parse(&text, &declared(&[("a", "text")]));
    }
}
