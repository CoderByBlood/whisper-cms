//! Contract tests of the YAML front matter reader (specs/009-posts-and-pages research R2).

use adapter_config::{MAX_YAML_DEPTH, parse_yaml};
use application::configuration::{Key, Node, Position, Value};
use proptest::prelude::*;

/// The value of `name` in `text`, a YAML mapping.
fn value(text: &str, name: &str) -> Option<Value> {
    match parse_yaml(text).ok()?.value {
        Value::Table(entries) => entries
            .into_iter()
            .find(|(key, _)| key.name == name)
            .map(|(_, node)| node.value),
        _ => None,
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the optional values of the table it fills"
)]
fn string(text: &str) -> Option<Value> {
    Some(Value::String(text.to_owned()))
}

#[test]
fn plain_values_have_the_same_types_as_toml() {
    let cases = [
        ("a: true", Some(Value::Boolean(true))),
        ("a: false", Some(Value::Boolean(false))),
        ("a: 12", Some(Value::Integer(12))),
        ("a: -3", Some(Value::Integer(-3))),
        ("a: +7", Some(Value::Integer(7))),
        ("a: 99999999999999999999", Some(Value::Float(1e20))),
        ("a: 1.5", Some(Value::Float(1.5))),
        ("a: -1e3", Some(Value::Float(-1000.0))),
        (
            "a: 2026-12-17",
            Some(Value::DateTime("2026-12-17".to_owned())),
        ),
        (
            "a: 2026-12-17 09:30",
            Some(Value::DateTime("2026-12-17 09:30".to_owned())),
        ),
        (
            "a: 2026-12-17T09:30:00+01:00",
            Some(Value::DateTime("2026-12-17T09:30:00+01:00".to_owned())),
        ),
        ("a: 09:30:00", Some(Value::DateTime("09:30:00".to_owned()))),
        ("a:", Some(Value::Nothing)),
        ("a: ~", Some(Value::Nothing)),
        ("a: null", Some(Value::Nothing)),
        ("a: 'true'", string("true")),
        ("a: \"12\"", string("12")),
        ("a: no", string("no")),
        ("a: yes", string("yes")),
        ("a: on", string("on")),
        ("a: True", string("True")),
        ("a: .inf", string(".inf")),
        ("a: inf", string("inf")),
        ("a: -nan", string("-nan")),
        ("a: abc12", string("abc12")),
        ("a: 12:x5", string("12:x5")),
        ("a: 1.2.3", string("1.2.3")),
        ("a: 12abc", string("12abc")),
        ("a: 0x1F", string("0x1F")),
        ("a: 2026-12-17 launch", string("2026-12-17 launch")),
        ("a: Hello # comment", string("Hello")),
        ("a: |\n  one\n  two\n", string("one\ntwo\n")),
        ("a: >-\n  one\n  two\n", string("one two")),
        ("a: \"tab\\there\"", string("tab\there")),
    ];
    for (text, expected) in cases {
        assert_eq!(value(text, "a"), expected, "{text}");
    }
}

#[test]
fn lists_and_tables_keep_their_order_and_positions() {
    let node = parse_yaml("b: [1, x]\na:\n  z: 1\n  y: true\n").unwrap();
    let Value::Table(entries) = node.value else {
        panic!("not a table")
    };
    let names: Vec<&str> = entries.iter().map(|(k, _)| k.name.as_str()).collect();
    assert_eq!(names, ["b", "a"]);
    assert_eq!(entries[0].0.position, Position::new(1, 1));
    assert_eq!(
        entries[0].1,
        Node {
            position: Position::new(1, 4),
            value: Value::Array(vec![
                Node {
                    position: Position::new(1, 5),
                    value: Value::Integer(1)
                },
                Node {
                    position: Position::new(1, 8),
                    value: Value::String("x".to_owned())
                },
            ])
        }
    );
    let Value::Table(inner) = &entries[1].1.value else {
        panic!("not a table")
    };
    assert_eq!(
        inner[1],
        (
            Key {
                name: "y".to_owned(),
                position: Position::new(4, 3)
            },
            Node {
                position: Position::new(4, 6),
                value: Value::Boolean(true)
            }
        )
    );
}

#[test]
fn an_empty_value_is_placed_at_its_key() {
    let node = parse_yaml("title: a\nslug:\n").unwrap();
    let Value::Table(entries) = node.value else {
        panic!("not a table")
    };
    assert_eq!(entries[1].1.position, Position::new(2, 1));
}

#[test]
fn quoted_keys_are_keys() {
    assert_eq!(value("\"title\": a", "title"), string("a"));
    assert_eq!(value("'x y': 1", "x y"), Some(Value::Integer(1)));
}

#[test]
fn empty_front_matter_is_an_empty_table() {
    for text in ["", "# only a comment\n", "\n\n"] {
        assert_eq!(
            parse_yaml(text).map(|n| n.value),
            Ok(Value::Table(Vec::new()))
        );
    }
    assert_eq!(
        parse_yaml("- a\n").map(|n| n.value),
        Ok(Value::Array(vec![Node {
            position: Position::new(1, 3),
            value: Value::String("a".to_owned())
        }]))
    );
    assert_eq!(
        parse_yaml("plain").map(|n| n.value),
        Ok(Value::String("plain".to_owned()))
    );
}

#[test]
fn windows_line_endings_are_read() {
    assert_eq!(value("a: x\r\nb: 1\r\n", "b"), Some(Value::Integer(1)));
    assert_eq!(value("a: |\r\n  x\r\n  y\r\n", "a"), string("x\ny\n"));
}

/// The errors for `text`, by line and column.
fn errors(text: &str) -> Vec<(u32, u32)> {
    parse_yaml(text).map_or_else(
        |errors| errors.iter().map(|(p, _)| (p.line, p.column)).collect(),
        |_| Vec::new(),
    )
}

#[test]
fn expansion_and_guessing_are_refused_where_they_are() {
    let cases = [
        ("a: &x 1\n", vec![(1, 4)]),
        ("a: &x 1\nb: *x\n", vec![(1, 4), (2, 4)]),
        ("a: !!str 1\n", vec![(1, 4)]),
        ("a: !custom x\n", vec![(1, 4)]),
        ("a: &x [1]\n", vec![(1, 4)]),
        ("a: !!map {b: 1}\n", vec![(1, 4)]),
        ("a: 1\n<<: {b: 1}\n", vec![(2, 1)]),
        ("a: 1\na: 2\n", vec![(2, 1)]),
        ("a: 1\nb: 1\na: 2\nb: 2\n", vec![(3, 1), (4, 1)]),
        ("a: 2026-13-45\n", vec![(1, 4)]),
        ("a: 2026-12-17T25:00\n", vec![(1, 4)]),
    ];
    for (text, expected) in cases {
        assert_eq!(errors(text), expected, "{text:?}");
    }
    let messages: Vec<String> = parse_yaml("a: &x 1\nb: *x\nc: !t 1\nd: 1\nd: 2\n<<: {}\n")
        .unwrap_err()
        .into_iter()
        .map(|(_, m)| m)
        .collect();
    assert_eq!(
        messages,
        [
            "anchors (`&`) are not allowed; write the value where it is used",
            "aliases (`*`) are not allowed; write the value where it is used",
            "tags (`!`) are not allowed; write the value without one",
            "duplicate key `d`",
            "merge keys (`<<`) are not allowed; write the keys themselves",
        ]
    );
}

#[test]
fn keys_that_are_not_text_and_further_documents_are_refused() {
    assert_eq!(errors("? [a]\n: 1\n"), vec![(1, 3)]);
    assert_eq!(errors("{a: 1}: 2\n"), vec![(1, 1)]);
    assert_eq!(errors("a: 1\n...\nb: 2\n"), vec![(3, 1)]);
    assert_eq!(errors("a: 1\n...\n"), Vec::<(u32, u32)>::new());
    assert_eq!(errors("%YAML 1.2\n"), vec![(2, 1)]);
}

#[test]
fn syntax_errors_stop_reading_with_their_place() {
    assert_eq!(errors("a: [1, 2\n"), vec![(2, 1)]);
    assert_eq!(errors("a: \"unclosed\n"), vec![(1, 4)]);
    assert_eq!(errors("a:\n\tb: 1\n"), vec![(2, 2)]);
}

/// `levels` mappings, one inside the other.
fn nested(levels: usize) -> String {
    (0..levels).fold(String::new(), |text, level| {
        text + &"  ".repeat(level) + "a:\n"
    }) + &"  ".repeat(levels)
        + "x"
}

#[test]
fn nesting_is_limited_to_16_levels() {
    assert_eq!(MAX_YAML_DEPTH, 16);
    assert!(parse_yaml(&nested(16)).is_ok());
    assert_eq!(errors(&nested(17)), vec![(17, 33)]);
    assert!(parse_yaml(&"[".repeat(10_000)).is_err());
    let started = std::time::Instant::now();
    assert!(parse_yaml(&"- ".repeat(30_000)).is_err());
    assert!(parse_yaml(&"? ".repeat(30_000)).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

proptest! {
    #[test]
    fn any_text_is_read_or_refused_in_order(text in "[a-z:#&*!<>\\[\\]{}?,'\" \\n\\t|>~.0-9-]{0,80}") {
        if let Err(errors) = parse_yaml(&text) {
            prop_assert!(!errors.is_empty());
            prop_assert!(errors.windows(2).all(|w| w[0].0 <= w[1].0));
            prop_assert!(errors.iter().all(|(p, _)| p.line >= 1 && p.column >= 1));
        }
    }
}

#[test]
fn an_alias_as_a_key_is_refused_and_keys_are_quoted_cut_and_escaped() {
    assert_eq!(errors("a: &x k\n*x : 2\n"), vec![(1, 4), (2, 1)]);
    let long = "k".repeat(70);
    let messages: Vec<String> = parse_yaml(&format!(
        "{long}: 1\n{long}: 2\n\"a\\u0007\": 1\n\"a\\u0007\": 2\n"
    ))
    .unwrap_err()
    .into_iter()
    .map(|(_, message)| message)
    .collect();
    assert_eq!(
        messages,
        [
            format!("duplicate key `{}…`", "k".repeat(60)),
            "duplicate key `a\\u{7}`".to_owned(),
        ]
    );
}

/// A time has no zone, as it has no date.
#[test]
fn a_time_with_a_zone_is_refused() {
    for time in ["09:30:00Z", "09:30:00+01:00", "09:61:00"] {
        assert!(parse_yaml(&format!("a: {time}")).is_err(), "{time}");
    }
}
