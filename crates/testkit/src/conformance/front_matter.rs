//! The conformance suite of the `FrontMatter` port.

use application::configuration::{Node, Value};
use application::content::{FrontMatter, FrontMatterFormat, document};
use domain::content::ContentItem;

use super::verdict;

/// The texts [`check`] parses, in each format: `same` gives the same values in both, as for
/// `title`, a list, a table, a whole number, a decimal number, `true`, and a date; `duplicate`
/// gives one key twice; `broken` is not valid in its format.
pub struct Samples<'a> {
    /// The same values in TOML and in YAML.
    pub same: [&'a str; 2],
    /// A key given twice, in TOML and in YAML.
    pub duplicate: [&'a str; 2],
    /// Text that is not valid TOML, and text that is not valid YAML.
    pub broken: [&'a str; 2],
    /// Items to render and read back.
    pub items: &'a [ContentItem],
}

/// Checks through the port only that the two `same` texts give trees with equal values whatever
/// their positions; that empty front matter is an empty table in both formats; and that a
/// duplicate key and broken text are syntax errors with positions, in order; and that each of
/// `items` rendered in either format parses to the values of its document.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(front_matter: &impl FrontMatter, samples: &Samples<'_>) -> Result<(), String> {
    let [toml, yaml] = samples.same;
    let same = match (
        front_matter.parse(FrontMatterFormat::Toml, toml),
        front_matter.parse(FrontMatterFormat::Yaml, yaml),
    ) {
        (Ok(a), Ok(b)) => values(&a) == values(&b) && matches!(a.value, Value::Table(_)),
        _ => false,
    };
    let empty = FrontMatterFormat::ALL.iter().all(|format| {
        front_matter
            .parse(*format, "")
            .is_ok_and(|node| node.value == Value::Table(Vec::new()))
    });
    let refused = |texts: [&str; 2]| {
        FrontMatterFormat::ALL
            .iter()
            .zip(texts)
            .all(|(format, text)| {
                front_matter.parse(*format, text).is_err_and(|errors| {
                    !errors.is_empty()
                        && errors.iter().all(|(p, _)| p.line >= 1 && p.column >= 1)
                        && errors.windows(2).all(|w| matches!(w, [a, b] if a.0 <= b.0))
                })
            })
    };
    let rendered = samples.items.iter().all(|item| {
        let expected = values(&document(item));
        FrontMatterFormat::ALL.iter().all(|format| {
            let text = front_matter.render(*format, item);
            text.ends_with('\n')
                && front_matter
                    .parse(*format, &text)
                    .is_ok_and(|node| values(&node) == expected)
        })
    });
    verdict(
        "FrontMatter",
        [
            (
                rendered,
                "a rendered item must parse to the values of its document",
            ),
            (
                same,
                "the same values in TOML and YAML must give the same tree",
            ),
            (empty, "empty front matter must be an empty table"),
            (
                refused(samples.duplicate),
                "a key given twice must be a syntax error with a position",
            ),
            (
                refused(samples.broken),
                "invalid text must be a syntax error with positions, in order",
            ),
        ],
    )
}

/// The values of `node`, without positions, for comparison.
fn values(node: &Node) -> String {
    match &node.value {
        Value::Table(entries) => {
            let inner: Vec<String> = entries
                .iter()
                .map(|(key, node)| format!("{:?}={}", key.name, values(node)))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(values).collect();
            format!("[{}]", inner.join(","))
        }
        other => format!("{other:?}"),
    }
}
