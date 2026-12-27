//! The `FrontMatter` port over the TOML and YAML readers, and the writer of both formats.

use std::fmt::Write as _;

use application::configuration::{Node, Position};
use application::content::{FieldValue, FrontMatter, FrontMatterFormat, custom_fields, fields};
use domain::content::ContentItem;

use crate::{parse, parse_yaml};

/// Reads TOML front matter with the configuration parser, and YAML with the restricted YAML
/// reader, so both give the same tree for the same values; writes text in double quotes with
/// JSON's escapes, which both formats read the same way (research R11).
#[derive(Clone, Copy, Debug, Default)]
pub struct DocumentFrontMatter;

impl FrontMatter for DocumentFrontMatter {
    fn parse(
        &self,
        format: FrontMatterFormat,
        text: &str,
    ) -> Result<Node, Vec<(Position, String)>> {
        match format {
            FrontMatterFormat::Toml => parse(text),
            FrontMatterFormat::Yaml => parse_yaml(text),
        }
    }

    fn render(&self, format: FrontMatterFormat, item: &ContentItem) -> String {
        let (separator, table, indent) = match format {
            FrontMatterFormat::Toml => (" = ", "[fields]", ""),
            FrontMatterFormat::Yaml => (": ", "fields:", "  "),
        };
        let lines = |text: &mut String, indent: &str, fields: Vec<(String, FieldValue)>| {
            for (name, value) in fields {
                let _ = writeln!(
                    text,
                    "{indent}{name}{separator}{}",
                    rendered(&value, separator)
                );
            }
        };
        let mut text = String::new();
        lines(&mut text, "", fields(item));
        let custom = custom_fields(item);
        if !custom.is_empty() {
            let _ = writeln!(text, "{table}");
            lines(&mut text, indent, custom);
        }
        text
    }
}

/// `value` as both formats read it: text quoted, the rest bare, lists in brackets, and tables in braces with
/// `separator` between a name and its value.
fn rendered(value: &FieldValue, separator: &str) -> String {
    match value {
        FieldValue::Text(value) => quoted(value),
        FieldValue::Boolean(value) => value.to_string(),
        FieldValue::Date(date) => date.to_string(),
        FieldValue::Number(number) => number.clone(),
        FieldValue::List(values) => {
            let values = values.iter().map(|value| rendered(value, separator));
            format!("[{}]", values.collect::<Vec<_>>().join(", "))
        }
        FieldValue::Table(entries) => {
            let one = |(name, value): &(&str, FieldValue)| {
                format!("{name}{separator}{}", rendered(value, separator))
            };
            format!(
                "{{ {} }}",
                entries.iter().map(one).collect::<Vec<_>>().join(", ")
            )
        }
    }
}

/// `text` in double quotes, with `"` and `\` escaped, and every character that either format
/// would refuse or change written as an escape.
fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            c if c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{FEFF}' | '\u{FFFE}' | '\u{FFFF}'
                ) =>
            {
                let _ = write!(quoted, "\\u{:04X}", u32::from(c));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}
