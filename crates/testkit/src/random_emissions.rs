//! Random events of a hostile plugin: some that fit what it declares, and most that try to get
//! something else to a subscriber (specs/081-plugin-events SC-005).

use serde_json::Value;

use crate::random_answers::{below, one, quoted};
use crate::random_templates::HOSTILE;

/// The table of the manifest in which the hostile plugin declares its only event.
pub const DECLARED: &str = "[emits.made]\nvalues = { text = \"text\", whole = \"integer\", \
     number = \"number\", yes = \"boolean\", texts = \"text[]\", maybe = \"integer[]?\" }\n";

/// The values of [`DECLARED`] that a subscriber uses: all but `text`.
pub const USED: &str = "values = { whole = \"integer\", number = \"number\", yes = \"boolean\", \
     texts = \"text[]\", maybe = \"integer[]?\" }\n";

/// Values that fit, for each name of [`DECLARED`].
const GOOD: [(&str, [&str; 4]); 6] = [
    (
        "text",
        ["\"a\"", "\"\"", "\"\\u0000\\\"\"", "\"\\ud83d\\ude00\""],
    ),
    (
        "whole",
        ["0", "-1", "9223372036854775807", "-9223372036854775808"],
    ),
    ("number", ["0.1", "-0", "1e308", "5"]),
    ("yes", ["true", "false", "true", "false"]),
    ("texts", ["[]", "[\"a\"]", "[\"a\",\"b:c\"]", "[\"\\\\\"]"]),
    ("maybe", ["[]", "[1]", "[1,-2]", "[0,0,0]"]),
];

/// Values that fit nothing, or not what they are given to.
const BAD: [&str; 16] = [
    "null",
    "{}",
    "{\"event\":\"x\"}",
    "[[1]]",
    "[1,\"a\"]",
    "[null]",
    "1.5",
    "1e999",
    "9223372036854775808",
    "NaN",
    "\"true\"",
    "\"\\ud800\"",
    "-",
    "\"a",
    "\"\n\"",
    "[1,]",
];

/// Names of events: that of the declared one, then others.
const EVENTS: [&str; 6] = [
    "Made",
    "other",
    "",
    "acme/evil:made",
    "made ",
    "content.resolved",
];

/// The event number `seed`, always the same, as it is given to the host.
///
/// ```
/// use testkit::random_emissions::emission;
///
/// assert_eq!(emission(3), emission(3));
/// ```
#[must_use]
pub fn emission(seed: u64) -> Vec<u8> {
    let state = &mut { seed };
    // Three in four try something at one of their values.
    let wrong = below(state, 8);
    let mut values: Vec<String> = Vec::new();
    for (at, (name, good)) in GOOD.iter().enumerate() {
        let value = match below(state, 40) {
            _ if wrong != at => one(state, good).to_owned(),
            0..24 => one(state, &BAD).to_owned(),
            24..32 => format!("[{}]", vec![quoted(one(state, &HOSTILE)); 40].join(",")),
            32..36 => quoted(&"é".repeat(below(state, 4_096))),
            _ => continue,
        };
        values.push(format!("\"{name}\":{value}"));
    }
    match below(state, 16) {
        0 => values.push(format!("{}:1", quoted(one(state, &HOSTILE)))),
        1 => values.extend(values.first().cloned()),
        2 => values.push("\"text\":\"later\"".to_owned()),
        _ => {}
    }
    let data = format!("{{{}}}", values.join(","));
    let event = if below(state, 16) == 0 {
        one(state, &EVENTS)
    } else {
        "made"
    };
    let json = match below(state, 32) {
        0 => format!("{{\"data\":{data}}}"),
        1 => format!("{{\"event\":\"{event}\",\"data\":{data},\"to\":\"acme/victim\"}}"),
        2 => format!("{{\"event\":\"{event}\",\"data\":[{data}]}}"),
        3 => format!("{{\"event\":\"other\",\"event\":\"{event}\",\"data\":{data}}}"),
        _ => format!("{{\"event\":\"{event}\",\"data\":{data}}}"),
    };
    let mut bytes = json.into_bytes();
    let end = below(state, bytes.len());
    match below(state, 32) {
        0 => bytes.truncate(end),
        1 => bytes.splice(end..end, [0xff]).for_each(drop),
        _ => {}
    }
    bytes
}

/// Why `event`, which a subscriber that names [`USED`] got, is not what it may get.
#[must_use]
pub fn problem(event: &str) -> Option<String> {
    let whole = |value: &Value| value.is_i64();
    let all = |value: &Value, fits: fn(&Value) -> bool| {
        value.as_array().is_some_and(|items| items.iter().all(fits))
    };
    let read: Value = serde_json::from_str(event).unwrap_or_default();
    let fits = |name: &str, value: &Value| match name {
        "whole" => whole(value),
        "number" => value.is_f64(),
        "yes" => value.is_boolean(),
        "texts" => all(value, Value::is_string),
        "maybe" => all(value, Value::is_i64),
        _ => false,
    };
    let named = read.get("event").and_then(Value::as_str) == Some("acme/evil:made");
    let data = read.get("data").and_then(Value::as_object);
    let good = data.is_some_and(|data| {
        let needed = ["whole", "number", "yes", "texts"];
        needed.iter().all(|name| data.contains_key(*name))
            && data.iter().all(|(name, value)| fits(name, value))
    });
    let alone = read.as_object().is_some_and(|fields| fields.len() == 2);
    (!(named && good && alone)).then(|| format!("{event:?} is not what is declared"))
}
