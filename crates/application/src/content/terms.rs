//! Checking one taxonomy's term file, `content/taxonomies/<taxonomy>.toml` (specs/012-taxonomies
//! research R2).

use std::fmt::Write as _;
use std::path::Path;

use domain::configuration::InvalidValue;
use domain::content::{Taxonomy, Term, TermDescription, TermId, TermName, TermPath};

use super::{FrontMatter, FrontMatterFormat};
use crate::configuration::walk::{Layer, Leaf, Walk, shown, take};
use crate::configuration::{
    Field, FieldKind, Node, Position, Problem, ProblemCode, SourceFile, Value,
};

/// The folder of `content/` that holds the term files.
pub const TAXONOMIES_DIRECTORY: &str = "taxonomies";

/// The most terms one file may define.
pub const MAX_TERMS_A_FILE: usize = 10_000;

/// The settings of a term file (data-model.md `TERMS_SCHEMA`).
pub const TERMS_SCHEMA: &[Field] = &[Field {
    name: "terms",
    kind: FieldKind::TableArray,
    required: false,
    default: Some("no terms"),
    summary: "The taxonomy's terms, each a `[[terms]]` table, parents before their children.",
}];

/// The settings of each `[[terms]]` table.
pub const TERM_SCHEMA: &[Field] = &[
    Field {
        name: "path",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "Where the term is: its slug, after its parent's path and a `/` when it has one, such as `guides/rust`; at most 10 slugs.",
    },
    Field {
        name: "name",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The name visitors see: 1–200 characters on one line.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it is about: 1–1,000 characters of plain text; line breaks are allowed.",
    },
];

/// The terms a file of `taxonomy` defines, in file order, each with where its `path` is written.
pub(crate) type Definitions = Vec<(Term, Position)>;

/// Checks the term file at `path`, holding `bytes`, of `taxonomy`. Only the file's own rules are
/// checked: duplicate paths and missing parents are rules of the whole set of terms.
///
/// # Errors
///
/// Every problem of the file, positions counted in the file.
pub(crate) fn term_file(
    path: &Path,
    bytes: &[u8],
    front_matter: &impl FrontMatter,
    taxonomy: &Taxonomy,
) -> Result<Definitions, Vec<Problem>> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        vec![
            Problem::new(ProblemCode::NotUtf8, path, "the file is not UTF-8 text")
                .help(Some("save it as UTF-8".to_owned())),
        ]
    })?;
    let root = front_matter
        .parse(FrontMatterFormat::Toml, text)
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|(position, message)| {
                    Problem::new(ProblemCode::Syntax, path, message)
                        .at(position)
                        .help(Some(
                            "fix the TOML here; docs/guide/content.md shows a term file".to_owned(),
                        ))
                })
                .collect::<Vec<_>>()
        })?;
    let file = SourceFile {
        path: path.to_path_buf(),
        root,
    };
    let walk = Walk::new(&file, TERMS_SCHEMA, Layer::Site, &[]);
    let mut problems = walk.problems.clone();
    let tables =
        take(walk.leaf("terms").map(|leaf| tables(leaf)), &mut problems).unwrap_or_default();
    let mut definitions = Vec::new();
    for node in tables {
        match term(path, node, taxonomy) {
            Ok(definition) => definitions.push(definition),
            Err(found) => problems.extend(found),
        }
    }
    if problems.is_empty() {
        Ok(definitions)
    } else {
        Err(problems)
    }
}

/// The tables of the `terms` setting, at most [`MAX_TERMS_A_FILE`].
fn tables<'a>(leaf: &Leaf<'a>) -> Result<&'a [Node], Vec<Problem>> {
    let tables = match &leaf.node.value {
        Value::Array(tables) if tables.iter().all(|t| matches!(t.value, Value::Table(_))) => tables,
        other => {
            return Err(vec![
                leaf.wrong_type(other)
                    .help(Some("write each term as a `[[terms]]` table".to_owned())),
            ]);
        }
    };
    if tables.len() > MAX_TERMS_A_FILE {
        let problem = leaf.problem(&InvalidValue::TooMany {
            max: MAX_TERMS_A_FILE,
        });
        return Err(vec![problem.help(Some(
            "move some terms below fewer parents, or remove unused ones".to_owned(),
        ))]);
    }
    Ok(tables)
}

/// The term the `[[terms]]` table `node` defines, with where its `path` is written.
fn term(path: &Path, node: &Node, taxonomy: &Taxonomy) -> Result<(Term, Position), Vec<Problem>> {
    let file = SourceFile {
        path: path.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, TERM_SCHEMA, Layer::Site, &[]);
    let mut problems: Vec<Problem> = walk
        .problems
        .iter()
        .cloned()
        .map(|problem| {
            let help = problem.help.clone().or_else(|| {
                Some(
                    "give each term a `path` and a `name`, and optionally a `description`"
                        .to_owned(),
                )
            });
            problem.help(help)
        })
        .collect();
    // Each text setting given, with its leaf; a value that is not text is a problem.
    let text_of = |name: &str| {
        walk.leaf(name)
            .map(|leaf| leaf.string().map(|text| (leaf, text.to_owned())))
    };
    let term_path = take(
        text_of("path").map(|found| {
            found.and_then(|(leaf, text)| {
                TermPath::new(&text)
                    .map(|term| (term, leaf.node.position))
                    .map_err(|error| vec![value_problem(leaf, &error, &text, path_help(&error))])
            })
        }),
        &mut problems,
    );
    let name = take(
        text_of("name").map(|found| {
            found.and_then(|(leaf, text)| {
                TermName::new(text.clone()).map_err(|error| {
                    let help = "give a name of 1–200 characters on one line".to_owned();
                    vec![value_problem(leaf, &error, &text, help)]
                })
            })
        }),
        &mut problems,
    );
    let description = take(
        text_of("description").map(|found| {
            found.and_then(|(leaf, text)| {
                TermDescription::new(text.clone()).map_err(|error| {
                    let help = "give 1–1,000 characters of plain text".to_owned();
                    vec![value_problem(leaf, &error, &text, help)]
                })
            })
        }),
        &mut problems,
    );
    match (term_path, name) {
        (Some((term_path, at)), Some(name)) if problems.is_empty() => {
            let id = TermId::new(taxonomy.slug().clone(), term_path);
            Ok((Term::defined(id, name, description), at))
        }
        _ => Err(problems),
    }
}

/// The problem for a value of `leaf` the domain refuses, quoting it.
fn value_problem(leaf: &Leaf<'_>, error: &InvalidValue, text: &str, help: String) -> Problem {
    let mut problem = leaf.problem(error);
    if !text.is_empty() {
        let _ = write!(problem.message, " (found `{}`)", shown(text));
    }
    problem.help(Some(help))
}

/// How to fix a term path the domain refuses.
pub(crate) fn path_help(error: &InvalidValue) -> String {
    match error {
        InvalidValue::TooDeep { max } => format!("use a path of at most {max} slugs"),
        InvalidValue::Slug {
            suggestion: Some(slug),
        } => format!("use `{}` for that slug", slug.as_str()),
        _ => "use lowercase slugs separated by `/`, such as `guides/rust`".to_owned(),
    }
}
