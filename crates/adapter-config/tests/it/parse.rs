//! Contract tests of `parse`: positions, value kinds, and syntax errors (research R1).

use adapter_config::parse;
use application::configuration::{Node, Position, Value};

fn entries(node: &Node) -> Vec<(String, Position, Node)> {
    match &node.value {
        Value::Table(entries) => entries
            .iter()
            .map(|(key, value)| (key.name.clone(), key.position, value.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

#[test]
fn keys_and_values_have_one_based_positions_in_file_order() {
    let root = parse("zeta = 1\nalpha = \"a\"\n\n[site]\ntitle = \"T\"\n").unwrap();
    let top = entries(&root);
    let names: Vec<&str> = top.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, vec!["zeta", "alpha", "site"]);
    assert_eq!(top[0].1, Position::new(1, 1));
    assert_eq!(top[0].2.position, Position::new(1, 8));
    assert_eq!(top[1].2.position, Position::new(2, 9));
    assert_eq!(top[2].1, Position::new(4, 2));
    let site = entries(&top[2].2);
    assert_eq!(site[0].1, Position::new(5, 1));
    assert_eq!(site[0].2.position, Position::new(5, 9));
}

#[test]
fn columns_count_characters_after_multi_byte_text() {
    let root = parse("title = \"Café ☕\"; x = 1").unwrap_err();
    assert_eq!(root[0].0.line, 1);
    let root = parse("a = \"é☕\"\nb = \"ü\" \nc = 2").unwrap();
    let top = entries(&root);
    assert_eq!(top[2].1, Position::new(3, 1));
    let root = parse("a = { \"ü☕\" = 1, b = 2 }").unwrap();
    let inner = entries(&entries(&root)[0].2);
    assert_eq!(inner[1].1, Position::new(1, 17));
}

#[test]
fn every_value_kind_maps_to_a_value() {
    let root = parse(
        "s = \"text\"\ni = 0x1F\nn = -1_000\nf = 1.5e3\nb = true\nd = 1979-05-27T07:32:00Z\na = [1, \"two\"]\nt = { k = 1 }\n",
    )
    .unwrap();
    let values: Vec<Value> = entries(&root)
        .into_iter()
        .map(|(_, _, node)| node.value)
        .collect();
    assert_eq!(values[0], Value::String("text".to_owned()));
    assert_eq!(values[1], Value::Integer(31));
    assert_eq!(values[2], Value::Integer(-1000));
    assert_eq!(values[3], Value::Float(1500.0));
    assert_eq!(values[4], Value::Boolean(true));
    assert_eq!(
        values[5],
        Value::DateTime("1979-05-27T07:32:00Z".to_owned())
    );
    assert!(matches!(&values[6], Value::Array(items) if items.len() == 2));
    assert!(matches!(&values[7], Value::Table(entries) if entries.len() == 1));
}

#[test]
fn several_syntax_errors_are_all_returned_with_positions() {
    let errors = parse("a = \nb = 1\nb = 2\n[c\nd = \"unterminated\n").unwrap_err();
    assert!(errors.len() >= 3, "{errors:#?}");
    let lines: Vec<u32> = errors.iter().map(|(p, _)| p.line).collect();
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    assert_eq!(lines, sorted, "in position order");
    assert!(lines.contains(&1) && lines.contains(&3), "{errors:#?}");
    assert!(errors.iter().all(|(_, message)| !message.is_empty()));
}

#[test]
fn a_duplicate_key_is_a_syntax_error() {
    let errors = parse("title = \"a\"\ntitle = \"b\"\n").unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].0.line, 2);
}

#[test]
fn an_integer_out_of_range_is_a_syntax_error() {
    let errors = parse("schema = 99999999999999999999\n").unwrap_err();
    assert_eq!(
        errors,
        vec![(Position::new(1, 10), "integer out of range".to_owned())]
    );
}

#[test]
fn an_empty_document_is_an_empty_table() {
    assert_eq!(
        parse("").unwrap(),
        Node {
            position: Position::new(1, 1),
            value: Value::Table(Vec::new())
        }
    );
}
