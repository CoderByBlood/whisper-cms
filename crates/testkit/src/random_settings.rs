//! Random settings files: some that fit what an extension declares, and most that do not
//! (specs/029-extension-configuration SC-003).

use serde_json::Value;

use crate::random_answers::{below, one, quoted};
use crate::random_templates::HOSTILE;

/// What the extension declares: every type, with rules, lists, and groups.
pub const DECLARED: &str = r#"
[settings.text]
type = "text"
min_length = 2
max_length = 9

[settings.long]
type = "long_text"
max_length = 40

[settings.whole]
type = "integer"
min = -5
max = 90
default = 7

[settings.number]
type = "decimal"
min = 0
max = 1.5

[settings.yes]
type = "boolean"

[settings.day]
type = "date"
min = 2026-01-01T00:00:00Z
max = 2026-12-31T00:00:00Z

[settings.pick]
type = "choice"
values = ["one", "two"]
list = true
max_count = 2

[settings.color]
type = "color"

[settings.link]
type = "address"

[settings.logo]
type = "media"

[settings.rows]
type = "group"
max_count = 3

[settings.rows.fields.name]
type = "text"
max_length = 2
required = true

[settings.rows.fields.price]
type = "decimal"
min = 0
default = 4.5
"#;

/// Values that fit, for each name of [`DECLARED`] but `rows`.
const GOOD: [(&str, [&str; 4]); 10] = [
    (
        "text",
        [r#""ab""#, r#""äöü""#, r#""a\"b""#, r#""123456789""#],
    ),
    (
        "long",
        [
            r#""a\nb""#,
            "\"\"\"\na\nb\"\"\"",
            r#""a""#,
            r#""</script>""#,
        ],
    ),
    ("whole", ["-5", "90", "0", "0x10"]),
    ("number", ["0", "1.5", "1", "1e-300"]),
    ("yes", ["true", "false", "true", "false"]),
    (
        "day",
        [
            "2026-01-01T00:00:00Z",
            "2026-12-31T00:00:00Z",
            "2026-06-01T12:00:00.5Z",
            "2026-02-28 23:59:59Z",
        ],
    ),
    (
        "pick",
        [r#"["one"]"#, r#"["two", "one"]"#, "[]", r#"["two"]"#],
    ),
    (
        "color",
        [
            r##""#c0ffee""##,
            r##""#C0FFEE80""##,
            r##""#000000""##,
            r##""#ffffff00""##,
        ],
    ),
    (
        "link",
        [
            r#""https://example.com/a?b=c""#,
            r#""/about/""#,
            r#""https://example.com/#a""#,
            r#""/""#,
        ],
    ),
    (
        "logo",
        [
            r#""a.png""#,
            r#""2026/a b.jpg""#,
            r#""ä.svg""#,
            r#""a/b/c.png""#,
        ],
    ),
];

/// Values that fit nothing, or not what they are given to.
const BAD: [&str; 39] = [
    r#""""#,
    r#""a""#,
    r#""1234567890""#,
    r#""a\u0000b""#,
    r#""a\nb""#,
    "-6",
    "91",
    "1.6",
    "-0.1",
    "nan",
    "inf",
    "-inf",
    "1e999",
    "9223372036854775807",
    "9223372036854775808",
    r#""true""#,
    "2025-12-31T23:59:59Z",
    "2026-06-01T12:00:00+02:00",
    "2026-06-01T12:00:00",
    "2026-06-01",
    "12:00:00",
    r#""2026-06-01T12:00:00Z""#,
    r#"["one", "one"]"#,
    r#"["three"]"#,
    r#"["one", "two", "one"]"#,
    "[1]",
    "[[]]",
    "{}",
    "{ a = 1 }",
    r##""#c0ffe""##,
    r#""red;}body{""#,
    r#""javascript:alert(1)""#,
    r#""http://evil.example/""#,
    r#""mailto:a@evil.example""#,
    r#""https://a:b@evil.example/""#,
    r#""//evil.example/""#,
    r#""../../policy/roles.toml""#,
    r#""C:\\a.png""#,
    "\"a",
];

/// The settings file number `seed`, always the same.
///
/// ```
/// use testkit::random_settings::file;
///
/// assert_eq!(file(3), file(3));
/// ```
#[must_use]
pub fn file(seed: u64) -> Vec<u8> {
    let state = &mut { seed };
    // One in three tries nothing wrong.
    let wrong = below(state, 26);
    let mut lines = Vec::new();
    for (at, (name, good)) in GOOD.iter().enumerate() {
        let value = match below(state, 8) {
            0 | 1 => continue,
            _ if at != wrong => one(state, good).to_owned(),
            2 => quoted(one(state, &HOSTILE)),
            3 => one(state, &["\"ab\"", "0", "true", "[\"one\"]", "\"#c0ffee\""]).to_owned(),
            _ => one(state, &BAD).to_owned(),
        };
        lines.push(format!("{name} = {value}\n"));
    }
    if wrong == 10 {
        lines.push(format!("{} = 1\n", quoted(one(state, &HOSTILE))));
    }
    let entries = below(state, if wrong == 11 { 6 } else { 4 });
    for _ in 0..entries {
        let name = if wrong == 12 {
            one(state, &BAD)
        } else {
            "\"AT\""
        };
        lines.push(format!("[[settings.rows]]\nname = {name}\n"));
        match below(state, 4) {
            0 => lines.push("price = 6\n".to_owned()),
            1 if wrong == 13 => lines.push(format!("price = {}\n", one(state, &BAD))),
            _ => {}
        }
    }
    let mut bytes = format!("schema = 1\n[settings]\n{}", lines.concat()).into_bytes();
    let end = below(state, bytes.len());
    match wrong {
        14 => bytes.truncate(end),
        15 => bytes.splice(end..end, [0xff]).for_each(drop),
        16 => bytes.splice(end..end, *b"\"").for_each(drop),
        _ => {}
    }
    bytes
}

/// Why `settings`, the JSON that the extension reads, breaks a rule of [`DECLARED`]. Judged with other
/// code than that of WhisperCMS. The site is at `https://example.org/blog/`.
#[must_use]
pub fn problem(settings: &str) -> Option<String> {
    let read: Value = serde_json::from_str(settings).unwrap_or_default();
    let Some(all) = read.as_object() else {
        return Some(format!("{settings:?} is no object"));
    };
    let wrong = all.iter().find(|(name, value)| !fits(name, value));
    wrong.map(|(name, value)| format!("{name} is {value}"))
}

/// Whether `value` is one of the setting `name`.
fn fits(name: &str, value: &Value) -> bool {
    let text = |least: usize, most: usize, breaks: bool| {
        value.as_str().is_some_and(|text| {
            let count = text.chars().count();
            let plain = |one: char| !one.is_control() || (breaks && matches!(one, '\n' | '\t'));
            (least..=most).contains(&count) && text.chars().all(plain)
        })
    };
    let number = |least: f64, most: f64| {
        let number = value.as_f64();
        number.is_some_and(|number| (least..=most).contains(&number))
    };
    match name {
        "text" => text(2, 9, false),
        "long" => text(1, 40, true),
        "whole" => value.is_i64() && number(-5.0, 90.0),
        "number" => number(0.0, 1.5),
        "yes" => value.is_boolean(),
        // Of one form and in UTC, so the order of the texts is that of the moments.
        "day" => value.as_str().is_some_and(|day| {
            ("2026-01-01T00:00:00Z"..="2026-12-31T00:00:00Z").contains(&day) && day.ends_with('Z')
        }),
        "pick" => value.as_array().is_some_and(|all| {
            let known = all.iter().all(|one| one == "one" || one == "two");
            known && matches!(all.len(), 1 | 2) && all.first() != all.get(1)
        }),
        "color" => value.as_str().is_some_and(|color| {
            let digits = color.strip_prefix('#').unwrap_or_default();
            let small = |one: u8| matches!(one, b'0'..=b'9' | b'a'..=b'f');
            matches!(digits.len(), 6 | 8) && digits.bytes().all(small)
        }),
        "link" => value
            .as_str()
            .is_some_and(|link| link.starts_with("/blog/") || link.starts_with("https://")),
        "logo" => value.as_str().is_some_and(|logo| {
            // Elsewhere too, as an image of content may be.
            let here =
                logo.starts_with("/blog/media/") && !logo.split('/').any(|part| part == "..");
            here || logo.starts_with("https://")
        }),
        "rows" => value.as_array().is_some_and(|rows| {
            let row = |row: &Value| {
                let name = row["name"].as_str().map_or(0, |name| name.chars().count());
                let price = row["price"].as_f64().is_some_and(|price| price >= 0.0);
                let fields = row.as_object().map_or(0, serde_json::Map::len);
                matches!(name, 1 | 2) && price && fields == 2
            };
            matches!(rows.len(), 1..=3) && rows.iter().all(row)
        }),
        _ => false,
    }
}
