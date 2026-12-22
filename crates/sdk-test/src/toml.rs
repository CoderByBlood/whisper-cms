//! The text of test files.

use std::fmt::Write as _;

use serde_json::{Map, Value};

/// `text` as a basic string of TOML.
pub fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(quoted, "\\u{:04X}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// `key` as a key of TOML: bare when it can be.
fn key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if bare { key.to_owned() } else { quoted(key) }
}

/// `pairs` as an inline table of TOML.
pub fn table(pairs: &[(String, String)]) -> String {
    let pairs: Vec<String> = pairs
        .iter()
        .map(|(name, value)| format!("{} = {value}", key(name)))
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

/// `fields`, after `first`, as an inline table of TOML, which has no `null`: what is `null` is left out.
pub fn object(first: Option<(String, String)>, fields: &Map<String, Value>) -> String {
    let fields = fields
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), written(value)?)));
    table(&first.into_iter().chain(fields).collect::<Vec<_>>())
}

/// `value` as TOML writes it, if it does.
fn written(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Bool(value) => Some(value.to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) => Some(quoted(text)),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().filter_map(written).collect();
            Some(format!("[{}]", items.join(", ")))
        }
        Value::Object(fields) => Some(object(None, fields)),
    }
}
