//! The host's values as a theme reads them (research R5).

use crate::template::Value;

/// `value` as JSON, the same bytes on every platform: fields in the order of their names. In place
/// of HTML it has `{"$value": "<path>"}`, with the path by which an answer refers to it; `at` is
/// the path of `value` itself, such as `found`.
///
/// ```
/// use domain::html::RenderedContent;
/// use domain::template::{CleanedHtml, Value};
/// use domain::theme::to_json;
///
/// let body = RenderedContent { html: "<p>Hi</p>".to_owned(), outline: Vec::new(), uses: Vec::new() };
/// let item = Value::fields([
///     ("title", Value::text("A \"b\"")),
///     ("body", Value::Html(CleanedHtml::from(body))),
/// ]);
/// assert_eq!(
///     to_json(&item, "found.item"),
///     r#"{"body":{"$value":"found.item.body"},"title":"A \"b\""}"#
/// );
/// ```
#[must_use]
pub fn to_json(value: &Value, at: &str) -> String {
    let mut out = String::new();
    write(value, &mut at.to_owned(), &mut out);
    out
}

/// Appends `value`, which is at `path`, to `out`.
fn write(value: &Value, path: &mut String, out: &mut String) {
    match value {
        Value::Text(text) => string(text, out),
        Value::Integer(number) => out.push_str(&number.to_string()),
        Value::Decimal(number) => out.push_str(&serde_json::Value::from(number.get()).to_string()),
        Value::Bool(truth) => out.push_str(&truth.to_string()),
        Value::List(items) => {
            let items = items.iter().enumerate();
            group(('[', ']'), items, path, out, |(at, item), path, out| {
                within(path, &at.to_string(), |path| write(item, path, out));
            });
        }
        Value::Fields(fields) => {
            let fields = fields.iter();
            group(('{', '}'), fields, path, out, |(name, item), path, out| {
                string(name, out);
                out.push(':');
                within(path, name, |path| write(item, path, out));
            });
        }
        Value::Html(_) => {
            out.push_str("{\"$value\":");
            string(path, out);
            out.push('}');
        }
    }
}

/// Appends `items` between `ends`, with commas in between, each as `each` writes it.
fn group<T>(
    (begin, end): (char, char),
    items: impl Iterator<Item = T>,
    path: &mut String,
    out: &mut String,
    each: impl Fn(T, &mut String, &mut String),
) {
    out.push(begin);
    for (position, item) in items.enumerate() {
        if position > 0 {
            out.push(',');
        }
        each(item, path, out);
    }
    out.push(end);
}

/// Does `work` with `part` appended to `path`.
fn within(path: &mut String, part: &str, work: impl FnOnce(&mut String)) {
    let length = path.len();
    path.push('.');
    path.push_str(part);
    work(path);
    path.truncate(length);
}

/// Appends `text` as a string of JSON.
fn string(text: &str, out: &mut String) {
    let plain = |byte: &u8| *byte >= b' ' && *byte != b'"' && *byte != b'\\';
    if text.as_bytes().iter().all(plain) {
        out.push('"');
        out.push_str(text);
        out.push('"');
    } else {
        out.push_str(&serde_json::Value::from(text).to_string());
    }
}
