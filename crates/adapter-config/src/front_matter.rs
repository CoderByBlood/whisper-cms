//! The `FrontMatter` port over the TOML and YAML readers, and the writer of both formats.

use std::fmt::Write as _;

use application::configuration::{Node, Position};
use application::content::{FieldValue, FrontMatter, FrontMatterFormat, fields};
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
        let separator = match format {
            FrontMatterFormat::Toml => " = ",
            FrontMatterFormat::Yaml => ": ",
        };
        fields(item)
            .into_iter()
            .fold(String::new(), |mut text, (name, value)| {
                let value = match value {
                    FieldValue::Text(value) => quoted(&value),
                    FieldValue::Boolean(value) => value.to_string(),
                    FieldValue::Date(date) => date.to_string(),
                    FieldValue::List(texts) => {
                        let quoted: Vec<String> = texts.iter().map(|t| quoted(t)).collect();
                        format!("[{}]", quoted.join(", "))
                    }
                };
                let _ = writeln!(text, "{name}{separator}{value}");
                text
            })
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
