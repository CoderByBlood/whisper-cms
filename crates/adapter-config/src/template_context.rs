//! A template context written in TOML, the file format of WhisperCMS (specs/023-template-engine
//! research R4).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use application::configuration::{Invalid, Node, Problem, ProblemCode, Value as Document};
use domain::template::{CleanedHtml, Decimal, Value};

use crate::parse::parse;

/// The name of the one key of a table that holds HTML, such as `{ "$html" = "<b>x</b>" }`.
const HTML: &str = "$html";

/// The context written in `text`, the file `file`. Tables, arrays, text, integers, numbers, and
/// booleans are what they are; dates and times are text as written. A table whose one key is
/// `$html` holds text that `clean` makes HTML, or refuses with a code and a message. Nothing else
/// is HTML.
///
/// # Errors
///
/// Every problem of the file, each at its line and column: its syntax, a number that is not finite,
/// a `$html` table with other keys or a value that is not text, and what `clean` refuses.
pub fn template_context(
    file: &Path,
    text: &str,
    mut clean: impl FnMut(&str) -> Result<CleanedHtml, (ProblemCode, String)>,
) -> Result<Value, Invalid> {
    let root = parse(text).map_err(|errors| {
        Invalid::new(
            errors
                .into_iter()
                .map(|(position, message)| {
                    Problem::new(ProblemCode::Syntax, file, message)
                        .at(position)
                        .help(Some(
                            "see how values are written at https://toml.io".to_owned(),
                        ))
                })
                .collect(),
        )
    })?;
    let mut problems = Vec::new();
    let context = Reader {
        file,
        clean: &mut clean,
        problems: &mut problems,
    }
    .value(&root);
    if problems.is_empty() {
        Ok(context)
    } else {
        Err(Invalid::new(problems))
    }
}

/// Reads the values of one file, and keeps its problems.
struct Reader<'a, C> {
    file: &'a Path,
    clean: &'a mut C,
    problems: &'a mut Vec<Problem>,
}

impl<C> Reader<'_, C>
where
    C: FnMut(&str) -> Result<CleanedHtml, (ProblemCode, String)>,
{
    /// The value of `node`; where it has a problem, the problem is kept and nothing stands for it.
    fn value(&mut self, node: &Node) -> Value {
        match &node.value {
            Document::String(text) | Document::DateTime(text) => Value::text(text),
            Document::Integer(number) => Value::Integer(*number),
            Document::Float(number) if number.is_finite() => {
                Decimal::new(*number).map_or(Value::Integer(0), Value::Decimal)
            }
            Document::Boolean(yes) => Value::Bool(*yes),
            Document::Array(items) => {
                Value::List(items.iter().map(|item| self.value(item)).collect())
            }
            Document::Table(entries) => match entries.as_slice() {
                [(key, html)] if key.name == HTML => self.html(html),
                entries if entries.iter().any(|(key, _)| key.name == HTML) => self.problem(
                    node,
                    ProblemCode::InvalidValue,
                    "a table with `$html` has other keys",
                    "write HTML as `{ \"$html\" = \"…\" }`, alone in its table",
                ),
                entries => Value::Fields(
                    entries
                        .iter()
                        .map(|(key, value)| (key.name.clone(), self.value(value)))
                        .collect::<BTreeMap<_, _>>()
                        .into(),
                ),
            },
            // A number that is not finite; TOML has no empty value.
            _ => self.problem(
                node,
                ProblemCode::InvalidValue,
                "a number that is not finite",
                "write a number such as `2.5`",
            ),
        }
    }

    /// The HTML of the text of `node`, cleaned.
    fn html(&mut self, node: &Node) -> Value {
        let Document::String(text) = &node.value else {
            return self.problem(
                node,
                ProblemCode::WrongType,
                "the value of `$html` is not text",
                "write HTML as text, such as `{ \"$html\" = \"<b>x</b>\" }`",
            );
        };
        match (self.clean)(text) {
            Ok(html) => Value::Html(html),
            Err((code, message)) => self.problem(
                node,
                code,
                &message,
                "write only the elements and attributes that content may have",
            ),
        }
    }

    /// Keeps the problem `code` of `node`, and gives what stands for its value.
    fn problem(&mut self, node: &Node, code: ProblemCode, message: &str, help: &str) -> Value {
        self.problems.push(
            Problem::new(code, self.file, message)
                .at(node.position)
                .help(Some(help.to_owned())),
        );
        Value::Fields(Arc::default())
    }
}
