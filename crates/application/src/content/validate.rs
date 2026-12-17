//! Checking one content file against its kind's schema (FR-002 to FR-013).

use std::path::Path;

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle,
    Dates, Details, Excerpt, FeaturedImage, Page, Post, Slug, WrittenDate,
};
use domain::policy::IdentityName;

use super::{FrontMatter, FrontMatterFormat, PAGE_SCHEMA, POST_SCHEMA, SplitError, split};
use crate::configuration::walk::{Layer, Leaf, Walk, shown, take};
use crate::configuration::{
    FieldKind, Invalid, Node, Position, Problem, ProblemCode, SourceFile, Value,
};

/// A valid content file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentFile {
    /// The format its front matter is written in.
    pub format: FrontMatterFormat,
    /// The item it describes.
    pub item: ContentItem,
    /// Its body, exactly as written.
    pub body: String,
}

/// Where the fields that site-wide rules are about are written, for their problems.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Places {
    pub(crate) slug: Option<Position>,
    pub(crate) author: Option<Position>,
    pub(crate) parent: Option<Position>,
}

/// An item read from a file, where its fields are, and its body.
pub(crate) type Inspected<'a> = (FrontMatterFormat, ContentItem, Places, &'a str);

/// Checks the content file at `path`, holding `bytes`, as the item `id`; dates without an offset
/// are in `zone`. Only the file's own rules are checked: slugs, authors, and parents are rules
/// of the whole site (FR-014).
///
/// # Errors
///
/// [`Invalid`] with every problem of the file, positions counted in the file.
pub fn validate_content_file(
    id: &ContentId,
    path: &Path,
    bytes: &[u8],
    front_matter: &impl FrontMatter,
    zone: &TimeZoneName,
) -> Result<ContentFile, Invalid> {
    inspect(id, path, bytes, front_matter, zone)
        .map(|(format, item, _, body)| ContentFile {
            format,
            item,
            body: body.to_owned(),
        })
        .map_err(Invalid::new)
}

/// [`validate_content_file`], keeping where the fields are and borrowing the body.
pub(crate) fn inspect<'b>(
    id: &ContentId,
    path: &Path,
    bytes: &'b [u8],
    front_matter: &impl FrontMatter,
    zone: &TimeZoneName,
) -> Result<Inspected<'b>, Vec<Problem>> {
    let parts = split(bytes).map_err(|error| vec![split_problem(path, error)])?;
    let shift = parts.first_line - 1;
    let node = front_matter
        .parse(parts.format, parts.front_matter)
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|(position, message)| {
                    Problem::new(ProblemCode::Syntax, path, message)
                        .at(moved(position, shift))
                        .help(Some(format!(
                            "fix the {} here; docs/content.md shows a complete example",
                            parts.format.name()
                        )))
                })
                .collect::<Vec<_>>()
        })?;
    build(id, path, node, zone)
        .map(|(item, places)| {
            let shifted = |place: Option<Position>| place.map(|p| moved(p, shift));
            let places = Places {
                slug: shifted(places.slug),
                author: shifted(places.author),
                parent: shifted(places.parent),
            };
            (parts.format, item, places, parts.body)
        })
        .map_err(|problems| {
            problems
                .into_iter()
                .map(|problem| match problem.position {
                    Some(position) => problem.at(moved(position, shift)),
                    None => problem,
                })
                .collect()
        })
}

/// `position`, `lines` lines further down.
const fn moved(position: Position, lines: u32) -> Position {
    Position::new(position.line.saturating_add(lines), position.column)
}

/// The problem for a file whose front matter cannot be found.
fn split_problem(path: &Path, error: SplitError) -> Problem {
    let problem = |code| Problem::new(code, path, error.to_string());
    match error {
        SplitError::TooLarge { .. } | SplitError::FrontMatterTooLarge { .. } => {
            problem(ProblemCode::TooLarge).help(Some(
                "split it, or move large text out of the front matter".to_owned(),
            ))
        }
        SplitError::ByteOrderMark => problem(ProblemCode::ByteOrderMark).help(Some(
            "save it as UTF-8 without a byte-order mark".to_owned(),
        )),
        SplitError::NotUtf8 { position } => problem(ProblemCode::NotUtf8)
            .at(position)
            .help(Some("save it as UTF-8".to_owned())),
        SplitError::Missing | SplitError::Unclosed { .. } => problem(
            ProblemCode::MissingFrontMatter,
        )
        .expected("a line `+++` or `---`, the fields, then the same line again")
        .help(Some(
            "start the file with `---`, then `title: …` and `author: …` on their own lines, \
                 then `---` again"
                .to_owned(),
        )),
    }
}

/// The item described by the front matter `node`, or every problem in it.
fn build(
    id: &ContentId,
    path: &Path,
    node: Node,
    zone: &TimeZoneName,
) -> Result<(ContentItem, Places), Vec<Problem>> {
    let file = SourceFile {
        path: path.to_path_buf(),
        root: node,
    };
    let (schema, layer) = match id.kind() {
        ContentKind::Post => (POST_SCHEMA, Layer::Post),
        ContentKind::Page => (PAGE_SCHEMA, Layer::Page),
    };
    let walk = Walk::new(&file, schema, layer, &[]);
    let mut problems: Vec<Problem> = walk.problems.iter().cloned().map(with_help).collect();
    let leaf = |name| walk.leaf(name);
    let places = Places {
        slug: leaf("slug").map(|l| l.node.position),
        author: leaf("author").map(|l| l.node.position),
        parent: leaf("parent").map(|l| l.node.position),
    };
    let title = take(text(leaf("title"), ContentTitle::new), &mut problems);
    let slug = match leaf("slug") {
        Some(l) => take(
            Some(string(l).and_then(|s| checked(l, Slug::new(s)))),
            &mut problems,
        ),
        None => default_slug(id, path, &mut problems),
    };
    let status = take(
        Some(leaf("status").map_or(Ok(ContentStatus::Draft), |l| {
            string(l).and_then(|s| checked(l, ContentStatus::parse(s)))
        })),
        &mut problems,
    );
    let author = take(text(leaf("author"), IdentityName::new), &mut problems);
    let date = take(leaf("date").map(|l| date_field(l, zone)), &mut problems);
    let updated = take(leaf("updated").map(|l| date_field(l, zone)), &mut problems);
    let dates = match (leaf("date"), leaf("updated")) {
        (date_leaf, Some(l)) if date_leaf.is_none() || date.is_some() => {
            updated.and_then(|_| take(Some(checked(l, Dates::new(date, updated))), &mut problems))
        }
        _ => Some(Dates::new(date, None).unwrap_or_default()),
    };
    let excerpt = take(text(leaf("excerpt"), Excerpt::new), &mut problems);
    let featured_image = take(
        leaf("featured_image").map(|l| string(l).and_then(|s| checked(l, FeaturedImage::parse(s)))),
        &mut problems,
    );
    let sticky = take(
        Some(leaf("sticky").map_or(Ok(false), |l| boolean(l))),
        &mut problems,
    );
    let parent = take(
        leaf("parent").map(|l| string(l).and_then(|s| checked(l, ContentPath::new(s)))),
        &mut problems,
    );
    let (Some(title), Some(slug), Some(status), Some(author), Some(dates), Some(sticky)) =
        (title, slug, status, author, dates, sticky)
    else {
        return Err(problems);
    };
    if !problems.is_empty() {
        return Err(problems);
    }
    let details = Details {
        title,
        slug,
        status,
        author,
        dates,
        excerpt,
        featured_image,
    };
    let path_in_kind = id.path().clone();
    let item = match id.kind() {
        ContentKind::Post => Post::new(path_in_kind, details, sticky)
            .map(ContentItem::Post)
            .map_err(|error| {
                let status = leaf("status").map(|l| l.node.position);
                let problem = Problem::new(
                    ProblemCode::MissingSetting,
                    path,
                    format!("`date` {error}"),
                )
                .setting("date")
                .expected(FieldKind::DateTime.article())
                .help(Some(
                    "add the date it was published, such as `date: 2026-12-17`, or make it a \
                     draft"
                        .to_owned(),
                ));
                vec![status.map_or(problem.clone(), |p| problem.at(p))]
            })?,
        ContentKind::Page => ContentItem::Page(Page::new(path_in_kind, details, parent)),
    };
    Ok((item, places))
}

/// `problem`, with a fix when the schema walk gave none: what to add for a missing field, and
/// where the fields are listed for an unknown one.
fn with_help(problem: Problem) -> Problem {
    if problem.help.is_some() {
        return problem;
    }
    let help = match (&problem.code, &problem.setting) {
        (ProblemCode::MissingSetting, Some(field)) => {
            format!("add `{field}` to the front matter; docs/content.md lists the fields")
        }
        (ProblemCode::WrongType, None) => {
            "write each field on its own line, as `title: Hello` in YAML or `title = \"Hello\"` in TOML"
                .to_owned()
        }
        _ => "remove it; docs/content.md lists the fields of posts and pages".to_owned(),
    };
    problem.help(Some(help))
}

/// The slug from the file name, when the front matter gives none.
fn default_slug(id: &ContentId, path: &Path, problems: &mut Vec<Problem>) -> Option<Slug> {
    let name = id.path().name();
    Slug::from_file_name(name)
        .map_err(|error| {
            let suggestion = match &error {
                InvalidValue::Slug {
                    suggestion: Some(slug),
                } => format!("add `slug: {}`, or rename the file to `{}.md`", slug.as_str(), slug.as_str()),
                _ => "add a `slug` field".to_owned(),
            };
            problems.push(
                Problem::new(
                    ProblemCode::InvalidValue,
                    path,
                    format!(
                        "the file name `{}` cannot be a slug, which {error}, and no `slug` is given",
                        shown(name)
                    ),
                )
                .setting("slug")
                .help(Some(suggestion)),
            );
        })
        .ok()
}

/// A text field, checked by `check`.
fn text<T>(
    leaf: Option<&Leaf<'_>>,
    check: fn(String) -> Result<T, InvalidValue>,
) -> Option<Result<T, Vec<Problem>>> {
    leaf.map(|l| string(l).and_then(|s| checked(l, check(s.to_owned()))))
}

/// A date field.
fn date_field(leaf: &Leaf<'_>, zone: &TimeZoneName) -> Result<ContentDate, Vec<Problem>> {
    match &leaf.node.value {
        Value::DateTime(text) => checked(
            leaf,
            WrittenDate::parse(text).and_then(|written| ContentDate::new(written, zone)),
        ),
        other => Err(vec![wrong_type(leaf, other)]),
    }
}

/// A boolean field.
fn boolean(leaf: &Leaf<'_>) -> Result<bool, Vec<Problem>> {
    match &leaf.node.value {
        Value::Boolean(value) => Ok(*value),
        other => Err(vec![wrong_type(leaf, other)]),
    }
}

/// A text field's text.
fn string<'a>(leaf: &'a Leaf<'_>) -> Result<&'a str, Vec<Problem>> {
    match &leaf.node.value {
        Value::String(text) => Ok(text),
        other => Err(vec![wrong_type(leaf, other)]),
    }
}

/// The problem for a value of the wrong kind, with how to fix it.
fn wrong_type(leaf: &Leaf<'_>, found: &Value) -> Problem {
    let help = match (leaf.field.kind, found) {
        (_, Value::Nothing) => "give a value, or remove the field",
        (_, Value::Array(_) | Value::Table(_)) => "give a single value",
        (FieldKind::String, _) => "put the value in quotes",
        (FieldKind::DateTime, Value::String(_)) => {
            "write the date without quotes, such as 2026-12-17 or 2026-12-17T09:30:00"
        }
        (FieldKind::Boolean, _) => "write `true` or `false`, without quotes",
        _ => "write a date such as 2026-12-17",
    };
    leaf.wrong_type(found).help(Some(help.to_owned()))
}

/// `result`, with a rejected value turned into a problem that quotes it and says how to fix it.
fn checked<T>(leaf: &Leaf<'_>, result: Result<T, InvalidValue>) -> Result<T, Vec<Problem>> {
    result.map_err(|error| {
        let found = match &leaf.node.value {
            Value::String(text) | Value::DateTime(text) if !text.is_empty() => {
                format!(" (found `{}`)", shown(text))
            }
            _ => String::new(),
        };
        let mut problem = leaf.problem(&error);
        problem.message.push_str(&found);
        vec![problem.help(Some(help(&error, leaf.field.name)))]
    })
}

/// How to fix a rejected value of `field`.
fn help(error: &InvalidValue, field: &str) -> String {
    let text = match error {
        InvalidValue::Slug {
            suggestion: Some(slug),
        } => return format!("use `{}`", slug.as_str()),
        InvalidValue::Slug { suggestion: None } => {
            "use lowercase letters and digits with hyphens, such as `my-first-post`"
        }
        InvalidValue::Status { .. } => "use `draft` or `published`",
        InvalidValue::Date => "for example 2026-12-17T09:30:00+01:00",
        InvalidValue::NoSuchLocalTime | InvalidValue::AmbiguousLocalTime => {
            "add the offset from UTC, such as +01:00"
        }
        InvalidValue::UpdatedBeforeDate => "make `updated` the same as `date` or later",
        InvalidValue::UpdatedWithoutDate => "add a `date`, or remove `updated`",
        InvalidValue::TooLong { max, .. } => {
            return format!("shorten it to at most {max} characters");
        }
        InvalidValue::Empty => "give a value, or remove the field",
        InvalidValue::ControlCharacter if field == "excerpt" => {
            "remove tabs and other control characters; line breaks are allowed"
        }
        InvalidValue::ControlCharacter => "remove line breaks, tabs, and other control characters",
        InvalidValue::SurroundingWhitespace => "remove the spaces at the start and end",
        InvalidValue::Malformed { .. } if field == "author" => {
            "use the name of an admin in `policy/identities.toml`, such as `ana`"
        }
        InvalidValue::Scheme { .. } => "use an `https://` address",
        InvalidValue::Credentials => "remove the user name and password from the address",
        _ if field == "parent" => "use the path of a page under `content/pages/`, without `.md`",
        _ => "use a path inside `media/`, such as `2026/photo.jpg`, or an `https://` address",
    };
    text.to_owned()
}
