//! TOML text to a format-neutral [`Node`] tree with positions (research R1).

use std::ops::Range;

use application::configuration::{Key, Node, Position, Value};
use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// Parses `text` as a TOML document.
///
/// Keys of each table are in file order, and every key and value carries the [`Position`] it
/// starts at.
///
/// # Errors
///
/// Every syntax error found, including duplicate keys and integers out of range, each with its
/// position and the parser's message, in position order.
pub fn parse(text: &str) -> Result<Node, Vec<(Position, String)>> {
    let lines = Lines::new(text);
    let (document, errors) = DeTable::parse_recoverable(text);
    let mut errors: Vec<(Position, String)> = errors
        .iter()
        .map(|error| {
            let start = error.span().map_or(0, |span| span.start);
            (lines.position(start), error.message().trim().to_owned())
        })
        .collect();
    let root = table(&lines, document.span(), document.get_ref(), &mut errors);
    if errors.is_empty() {
        Ok(root)
    } else {
        errors.sort_by_key(|(position, _)| *position);
        errors.dedup();
        Err(errors)
    }
}

/// A table node, its entries in file order.
fn table(
    lines: &Lines<'_>,
    span: Range<usize>,
    entries: &DeTable<'_>,
    errors: &mut Vec<(Position, String)>,
) -> Node {
    let mut entries: Vec<_> = entries.iter().collect();
    entries.sort_by_key(|(key, _)| key.span().start);
    let entries = entries
        .into_iter()
        .map(|(key, value)| {
            let key_node = Key {
                name: key.get_ref().to_string(),
                position: lines.position(key.span().start),
            };
            (key_node, node(lines, value, errors))
        })
        .collect();
    Node {
        position: lines.position(span.start),
        value: Value::Table(entries),
    }
}

/// The node for one value.
fn node(
    lines: &Lines<'_>,
    value: &Spanned<DeValue<'_>>,
    errors: &mut Vec<(Position, String)>,
) -> Node {
    let position = lines.position(value.span().start);
    let value = match value.get_ref() {
        DeValue::String(text) => Value::String(text.to_string()),
        DeValue::Integer(integer) => {
            let digits: String = integer.as_str().chars().filter(|c| *c != '_').collect();
            Value::Integer(
                i64::from_str_radix(&digits, integer.radix()).unwrap_or_else(|_| {
                    errors.push((position, "integer out of range".to_owned()));
                    0
                }),
            )
        }
        DeValue::Float(float) => {
            Value::Float(float.as_str().replace('_', "").parse().unwrap_or(f64::NAN))
        }
        DeValue::Boolean(boolean) => Value::Boolean(*boolean),
        DeValue::Datetime(datetime) => Value::DateTime(datetime.to_string()),
        DeValue::Array(items) => {
            Value::Array(items.iter().map(|item| node(lines, item, errors)).collect())
        }
        DeValue::Table(entries) => return table(lines, value.span(), entries, errors),
    };
    Node { position, value }
}

/// Converts byte offsets into line and character-column positions, each without reading the text
/// before its line again: a file may hold thousands of keys.
pub(crate) struct Lines<'a> {
    text: &'a str,
    /// Where each line after the first starts, in order.
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            text,
            starts: text.match_indices('\n').map(|(at, _)| at + 1).collect(),
        }
    }

    /// The position of byte `offset`; offsets past the end, or inside a character, count from the
    /// last character boundary before them.
    pub(crate) fn position(&self, offset: usize) -> Position {
        let offset = self.text.floor_char_boundary(offset);
        let after_first = self.starts.partition_point(|start| *start <= offset);
        let start = self.starts.iter().take(after_first).next_back();
        let before = self.text.get(start.copied().unwrap_or_default()..offset);
        let column = before.unwrap_or_default().chars().count() + 1;
        Position::new(saturate(after_first + 1), saturate(column))
    }
}

/// `value` as a `u32`, or `u32::MAX` if it does not fit.
fn saturate(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
