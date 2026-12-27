//! Checking one content file against its kind's schema (FR-002 to FR-013).

use std::collections::BTreeSet;
use std::path::Path;

use domain::address::Permalinks;
use domain::component::Components;
use domain::configuration::{BaseAddress, InvalidValue, SiteConfiguration, TimeZoneName};
use domain::content::{
    Assignments, ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
    ContentTitle, ContentType, ContentTypes, Dates, Details, Excerpt, FieldName, Page, Post, Slug,
    Taxonomies, Taxonomy, TaxonomySlug, TermPath,
};
use domain::discovery::DiscoveryFiles;
use domain::html::PermittedHtml;
use domain::media::{Attachments, Gallery, Library, MediaReference, Medium};
use domain::policy::IdentityName;
use domain::redirect::Redirects;
use domain::search::Language;
use domain::template::TemplateName;

use super::fields::{item_fields, moved_field_help};
use super::media::{self, MediaPlace, Placed, placed};
use super::terms::path_help;
use super::{FrontMatter, FrontMatterFormat, PAGE_SCHEMA, POST_SCHEMA, SplitError, split};
use crate::configuration::walk::{Layer, Leaf, Walk, shown, suggestion, take};
use crate::configuration::{
    Field, FieldKind, Invalid, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};
use crate::markup::MarkupRules;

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
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    pub(crate) slug: Option<Position>,
    pub(crate) author: Option<Position>,
    pub(crate) parent: Option<Position>,
    /// Each term reference: its taxonomy, the reference, and where it is written.
    pub(crate) terms: Vec<(TaxonomySlug, TermPath, Position)>,
    /// Each custom field given and where its value is written.
    pub(crate) fields: Vec<(FieldName, Position)>,
    /// Each medium given.
    pub(crate) media: Vec<Placed>,
}

/// What a site's items are checked against: the time zone its addresses show dates in, its
/// taxonomies, and its content types (specs/013-custom-content-types research R3).
#[derive(Clone, Copy, Debug)]
pub struct SiteRules<'a> {
    /// The time zone addresses show dates in.
    pub zone: &'a TimeZoneName,
    /// The taxonomies: a field named after one lists terms.
    pub taxonomies: &'a Taxonomies,
    /// The content types: their kinds, shapes, and fields.
    pub types: &'a ContentTypes,
    /// The permalink settings items' addresses follow (specs/014-permalinks-url-resolution).
    pub permalinks: &'a Permalinks,
    /// The redirects the site declares, and whether changed addresses redirect
    /// (specs/015-redirects).
    pub redirects: &'a Redirects,
    /// The site's base address, which its redirects were read with.
    pub base: &'a BaseAddress,
    /// The HTML its content may hold (specs/016-content-rendering).
    pub html: &'a PermittedHtml,
    /// The language whose rules a search goes by (specs/030-site-search).
    pub language: Option<&'a Language>,
    /// The components of the plugins in force (specs/036-content-components).
    pub components: &'a Components,
    /// The sources of media that it names (specs/037-media-references research R8).
    pub library: &'a Library,
    /// The files for crawlers that it has (specs/038-sitemaps-discovery research R15).
    pub files: DiscoveryFiles,
    /// The icon that it names (specs/038-sitemaps-discovery research R14).
    pub icon: Option<&'a MediaReference>,
}

impl<'a> SiteRules<'a> {
    /// The rules of `site`, as if it named no source of media and no plugin had components.
    #[must_use]
    pub fn of(site: &'a SiteConfiguration) -> Self {
        Self {
            zone: site.time_zone(),
            taxonomies: site.taxonomies(),
            types: site.content_types(),
            permalinks: site.permalinks(),
            redirects: site.redirects(),
            base: site.base_address(),
            html: site.html(),
            language: site.language(),
            components: Components::NONE,
            library: Library::NONE,
            files: site.discovery_files(),
            icon: site.icon(),
        }
    }

    /// What these rules say of the HTML of a body.
    #[must_use]
    pub const fn markup(self) -> MarkupRules<'a> {
        MarkupRules {
            html: self.html,
            components: Some((self.components, self.zone)),
        }
    }

    /// These rules with the components of the plugins in force.
    #[must_use]
    pub const fn with_components(self, components: &'a Components) -> Self {
        Self { components, ..self }
    }

    /// These rules with the sources of media that the site names.
    #[must_use]
    pub const fn with_library(self, library: &'a Library) -> Self {
        Self { library, ..self }
    }
}

/// An item's body, and how many lines of its file are before it.
#[derive(Clone, Copy)]
pub(crate) struct Body<'a> {
    pub(crate) text: &'a str,
    pub(crate) before: u32,
}

/// An item read from a file, where its fields are, and its body.
pub(crate) type Inspected<'a> = (FrontMatterFormat, ContentItem, Places, Body<'a>);

/// Checks the content file at `path`, holding `bytes`, as the item `id`, against `rules`: dates
/// are in UTC, a field named after one of its taxonomies lists terms
/// (specs/012-taxonomies research R3), and the item has the shape its kind has. Only the file's
/// own rules are checked: slugs, authors, parents, and whether terms are defined are rules of the
/// whole site (FR-014).
///
/// # Errors
///
/// [`Invalid`] with every problem of the file, positions counted in the file.
pub fn validate_content_file(
    id: &ContentId,
    path: &Path,
    bytes: &[u8],
    front_matter: &impl FrontMatter,
    rules: SiteRules<'_>,
) -> Result<ContentFile, Invalid> {
    inspect(id, path, bytes, front_matter, rules)
        .map(|(format, item, _, body)| ContentFile {
            format,
            item,
            body: body.text.to_owned(),
        })
        .map_err(Invalid::new)
}

/// [`validate_content_file`], keeping where the fields are and borrowing the body.
pub(crate) fn inspect<'b>(
    id: &ContentId,
    path: &Path,
    bytes: &'b [u8],
    front_matter: &impl FrontMatter,
    rules: SiteRules<'_>,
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
                            "fix the {} here; docs/guide/content.md shows a complete example",
                            parts.format.name()
                        )))
                })
                .collect::<Vec<_>>()
        })?;
    build(id, path, node, rules)
        .map(|(item, places)| {
            let shifted = |place: Option<Position>| place.map(|p| moved(p, shift));
            let places = Places {
                slug: shifted(places.slug),
                author: shifted(places.author),
                parent: shifted(places.parent),
                terms: places
                    .terms
                    .into_iter()
                    .map(|(taxonomy, term, at)| (taxonomy, term, moved(at, shift)))
                    .collect(),
                fields: places
                    .fields
                    .into_iter()
                    .map(|(name, at)| (name, moved(at, shift)))
                    .collect(),
                media: { places.media.into_iter() }
                    .map(|one| Placed {
                        at: moved(one.at, shift),
                        ..one
                    })
                    .collect(),
            };
            let body = Body {
                text: parts.body,
                before: lines_before(bytes, parts.body),
            };
            (parts.format, item, places, body)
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

/// How many lines of the file `bytes` are before its last part, `body`.
fn lines_before(bytes: &[u8], body: &str) -> u32 {
    let lines = bytes
        .iter()
        .take(bytes.len().saturating_sub(body.len()))
        .filter(|byte| **byte == b'\n')
        .count();
    u32::try_from(lines).unwrap_or(u32::MAX)
}

/// `position`, `lines` lines further down.
pub(crate) const fn moved(position: Position, lines: u32) -> Position {
    Position::new(position.line.saturating_add(lines), position.column)
}

/// The problem for a file whose front matter cannot be found.
pub(super) fn split_problem(path: &Path, error: SplitError) -> Problem {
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

/// The terms each of `fields` lists for an item of `kind`, and where each reference is. The
/// problems of the fields are added to `problems`.
fn assigned(
    kind: ContentKind,
    fields: &[(Key, Node, Taxonomy)],
    path: &Path,
    problems: &mut Vec<Problem>,
) -> (Assignments, Vec<(TaxonomySlug, TermPath, Position)>) {
    let mut terms = Assignments::default();
    let mut places = Vec::new();
    for (key, node, taxonomy) in fields {
        match term_field(kind, taxonomy, key, node, path) {
            Ok(listed) => {
                let (references, positions): (Vec<TermPath>, Vec<Position>) =
                    listed.into_iter().unzip();
                places.extend(
                    references
                        .iter()
                        .zip(positions)
                        .map(|(term, at)| (taxonomy.slug().clone(), term.clone(), at)),
                );
                // Every rule of `with` is checked above, so it does not fail.
                terms = terms
                    .clone()
                    .with(taxonomy.slug().clone(), references)
                    .unwrap_or(terms);
            }
            Err(found) => problems.extend(found),
        }
    }
    (terms, places)
}

/// The media of an item besides those of its fields.
struct GivenMedia {
    featured_image: Option<Medium>,
    gallery: Gallery,
    attachments: Attachments,
}

impl GivenMedia {
    /// Those of the front matter in `walk`, without what is a problem.
    fn of(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Self {
        let featured_image = walk.leaf("featured_image").map(|leaf| media::medium(leaf));
        Self {
            featured_image: take(featured_image, problems),
            gallery: take(media::gallery(walk.leaf("gallery")), problems).unwrap_or_default(),
            attachments: take(media::attachments(walk.leaf("attachments")), problems)
                .unwrap_or_default(),
        }
    }

    /// Where in the front matter in `walk` each of them is.
    fn places(&self, walk: &Walk<'_>) -> Vec<Placed> {
        let given = [
            (
                "featured_image",
                MediaPlace::FeaturedImage,
                self.featured_image.as_slice(),
            ),
            ("gallery", MediaPlace::Gallery, self.gallery.media()),
            (
                "attachments",
                MediaPlace::Attachments,
                self.attachments.media(),
            ),
        ];
        let places = given.into_iter().filter_map(|(name, place, media)| {
            let leaf = walk.leaf(name)?;
            Some(placed(place, leaf.node, media))
        });
        places.flatten().collect()
    }
}

/// The item described by the front matter `node`, or every problem in it.
fn build(
    id: &ContentId,
    path: &Path,
    node: Node,
    rules: SiteRules<'_>,
) -> Result<(ContentItem, Places), Vec<Problem>> {
    let taxonomies = rules.taxonomies;
    let (declared, schema, layer) = shape(id, path, rules.types)?;
    let (node, term_fields) = taxonomy_fields(node, taxonomies);
    let file = SourceFile {
        path: path.to_path_buf(),
        root: node,
    };
    let walk = Walk::new(&file, schema, layer, &[]);
    let mut problems: Vec<Problem> = walk
        .problems
        .iter()
        .cloned()
        .map(|problem| with_taxonomy_help(problem, taxonomies, id.kind()))
        .map(with_help)
        .map(|problem| moved_field_help(problem, declared))
        .collect();
    let (terms, term_places) = assigned(id.kind(), &term_fields, path, &mut problems);
    let leaf = |name| walk.leaf(name);
    let (fields, field_places, field_media) = take(
        Some(item_fields(path, leaf("fields"), declared, rules.types)),
        &mut problems,
    )
    .unwrap_or_default();
    let mut places = Places {
        media: Vec::new(),
        slug: leaf("slug").map(|l| l.node.position),
        author: leaf("author").map(|l| l.node.position),
        parent: leaf("parent").map(|l| l.node.position),
        terms: term_places,
        fields: field_places,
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
    let date = take(leaf("date").map(|l| date_field(l)), &mut problems);
    let updated = take(leaf("updated").map(|l| date_field(l)), &mut problems);
    let dates = match (leaf("date"), leaf("updated")) {
        (date_leaf, Some(l)) if date_leaf.is_none() || date.is_some() => {
            updated.and_then(|_| take(Some(checked(l, Dates::new(date, updated))), &mut problems))
        }
        _ => Some(Dates::new(date, None).unwrap_or_default()),
    };
    let excerpt = take(text(leaf("excerpt"), Excerpt::new), &mut problems);
    let given = GivenMedia::of(&walk, &mut problems);
    let template = take(
        text(leaf("template"), |name| page_template(&name)),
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
    places.media = given.places(&walk);
    places.media.extend(field_media);
    let details = Details {
        fields,
        title,
        slug,
        status,
        author,
        dates,
        excerpt,
        featured_image: given.featured_image,
        gallery: given.gallery,
        attachments: given.attachments,
        template,
        terms,
    };
    let path_in_kind = id.path().clone();
    let item = if declared.hierarchical() {
        Page::new(id.kind(), path_in_kind, details, parent).map(ContentItem::Page)
    } else {
        Post::new(id.kind(), path_in_kind, details, sticky).map(ContentItem::Post)
    }
    .map_err(|error| undated(path, &error, leaf("status").map(|l| l.node.position)))?;
    Ok((item, places))
}

/// The name of a template that shows pages, which one of XML does not.
fn page_template(name: &str) -> Result<TemplateName, InvalidValue> {
    TemplateName::new(name).and_then(|name| {
        let none = InvalidValue::Malformed {
            reason: "must be the name of a template that shows pages, without its ending, such as `landing`",
        };
        Some(name).filter(|name| !name.is_xml()).ok_or(none)
    })
}

/// The problem of an item that needs a date and has none, `error`, at its `status`.
fn undated(path: &Path, error: &InvalidValue, status: Option<Position>) -> Vec<Problem> {
    let problem = Problem::new(ProblemCode::MissingSetting, path, format!("`date` {error}"))
        .setting("date")
        .expected(FieldKind::DateTime.article())
        .help(Some(
            "add the date it is published at, such as `date: 2026-12-17T08:30:00Z`, or make it a draft"
                .to_owned(),
        ));
    vec![status.map_or(problem.clone(), |p| problem.at(p))]
}

/// The type of the item `id`, the schema of its front matter, and the layer it is walked as; or
/// the problem of a file whose kind the site does not have.
fn shape<'t>(
    id: &ContentId,
    path: &Path,
    types: &'t ContentTypes,
) -> Result<(&'t ContentType, &'static [Field], Layer), Vec<Problem>> {
    let custom = match id.kind() {
        ContentKind::Custom(slug) => Some(slug),
        ContentKind::Post | ContentKind::Page => None,
    };
    types
        .get(id.kind())
        .map(|declared| {
            let hierarchical = declared.hierarchical();
            let schema = if hierarchical {
                PAGE_SCHEMA
            } else {
                POST_SCHEMA
            };
            let layer = Layer::Item {
                hierarchical,
                custom,
            };
            (declared, schema, layer)
        })
        .ok_or_else(|| vec![undeclared(id, path)])
}

/// The problem of a file whose kind the site does not have.
fn undeclared(id: &ContentId, path: &Path) -> Problem {
    Problem::new(
        ProblemCode::UnexpectedFile,
        path,
        format!("no type `{}` is declared", id.kind().folder()),
    )
    .help(Some(format!(
        "declare `[types.{}]` in site.toml, or move the file to another kind's folder",
        id.kind().folder()
    )))
}

/// The fields of `node` named after a taxonomy of `taxonomies`, taken out of it, with their
/// taxonomy; and `node` without them, for the schema walk.
fn taxonomy_fields(node: Node, taxonomies: &Taxonomies) -> (Node, Vec<(Key, Node, Taxonomy)>) {
    let Node {
        position,
        value: Value::Table(entries),
    } = node
    else {
        return (node, Vec::new());
    };
    let mut fields = Vec::new();
    let mut rest = Vec::new();
    for (key, value) in entries {
        let taxonomy = TaxonomySlug::new(key.name.as_str())
            .ok()
            .and_then(|slug| taxonomies.get(&slug).cloned());
        match taxonomy {
            Some(taxonomy) => fields.push((key, value, taxonomy)),
            None => rest.push((key, value)),
        }
    }
    let node = Node {
        position,
        value: Value::Table(rest),
    };
    (node, fields)
}

/// The references of the field `key`, of `taxonomy`, holding `node`, each with where it is
/// written; or every problem of the field (specs/012-taxonomies research R3).
fn term_field(
    kind: ContentKind,
    taxonomy: &Taxonomy,
    key: &Key,
    node: &Node,
    path: &Path,
) -> Result<Vec<(TermPath, Position)>, Vec<Problem>> {
    let name = key.name.as_str();
    let problem = |code, at: Position, message: String, help: String| {
        Problem::new(code, path, message)
            .at(at)
            .setting(name)
            .help(Some(help))
    };
    if !taxonomy.classifies(kind) {
        let kinds: Vec<&str> = taxonomy.kinds().iter().map(ContentKind::folder).collect();
        return Err(vec![problem(
            ProblemCode::WrongKind,
            key.position,
            format!("`{name}` does not classify {}", kind.folder()),
            format!("remove it; `{name}` classifies {}", kinds.join(" and ")),
        )]);
    }
    let Value::Array(elements) = &node.value else {
        return Err(vec![
            problem(
                ProblemCode::WrongType,
                node.position,
                format!(
                    "`{name}` must be an array of strings, but is {}",
                    node.value.kind()
                ),
                format!("list its terms, such as `{name} = [\"news\"]` or `{name}: [news]`"),
            )
            .expected(FieldKind::StringArray.article()),
        ]);
    };
    if elements.len() > Assignments::MAX_TERMS {
        return Err(vec![problem(
            ProblemCode::InvalidValue,
            node.position,
            format!(
                "`{name}` lists {} terms; at most {} are allowed",
                elements.len(),
                Assignments::MAX_TERMS
            ),
            "remove some of them".to_owned(),
        )]);
    }
    let mut problems = Vec::new();
    let mut listed: Vec<(TermPath, Position)> = Vec::new();
    let mut seen: BTreeSet<TermPath> = BTreeSet::new();
    for element in elements {
        let at = element.position;
        let Value::String(text) = &element.value else {
            problems.push(
                problem(
                    ProblemCode::WrongType,
                    at,
                    format!(
                        "each term of `{name}` must be a string, but one is {}",
                        element.value.kind()
                    ),
                    "put the term in quotes".to_owned(),
                )
                .expected("a string"),
            );
            continue;
        };
        match TermPath::new(text) {
            Err(error) => problems.push(problem(
                ProblemCode::InvalidValue,
                at,
                format!("a term of `{name}` {error} (found `{}`)", shown(text)),
                path_help(&error),
            )),
            Ok(term) if !taxonomy.hierarchical() && term.depth() > 1 => problems.push(problem(
                ProblemCode::WrongKind,
                at,
                format!(
                    "`{name}` is flat, so its term `{}` cannot be below another",
                    shown(text)
                ),
                format!("use one slug, such as `{}`", term.last()),
            )),
            Ok(term) if seen.contains(&term) => problems.push(problem(
                ProblemCode::DuplicateTerm,
                at,
                format!("`{name}` lists `{term}` twice"),
                "remove one of them".to_owned(),
            )),
            Ok(term) => {
                seen.insert(term.clone());
                listed.push((term, at));
            }
        }
    }
    if problems.is_empty() {
        Ok(listed)
    } else {
        Err(problems)
    }
}

/// `problem`, with a "did you mean" for an unknown field close to the name of a taxonomy of
/// `kind`, which the schema walk does not know of.
fn with_taxonomy_help(problem: Problem, taxonomies: &Taxonomies, kind: ContentKind) -> Problem {
    if problem.code != ProblemCode::UnknownSetting || problem.help.is_some() {
        return problem;
    }
    let near = problem.setting.as_deref().and_then(|name| {
        suggestion(name, taxonomies.for_kind(kind).map(|t| t.slug().as_str()))
            .map(|slug| format!("did you mean `{slug}`?"))
    });
    match near {
        Some(help) => problem.help(Some(help)),
        None => problem,
    }
}

/// `problem`, with a fix when the schema walk gave none: what to add for a missing field, and
/// where the fields are listed for an unknown one.
fn with_help(problem: Problem) -> Problem {
    if problem.help.is_some() {
        return problem;
    }
    let help = match (&problem.code, &problem.setting) {
        (ProblemCode::MissingSetting, Some(field)) => {
            format!("add `{field}` to the front matter; docs/guide/content.md lists the fields")
        }
        (ProblemCode::WrongType, None) => {
            "write each field on its own line, as `title: Hello` in YAML or `title = \"Hello\"` in TOML"
                .to_owned()
        }
        _ => "remove it; docs/guide/content.md lists the fields of posts and pages".to_owned(),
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
fn date_field(leaf: &Leaf<'_>) -> Result<ContentDate, Vec<Problem>> {
    match &leaf.node.value {
        Value::DateTime(text) => checked(leaf, ContentDate::parse(text)),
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
pub(super) fn wrong_type(leaf: &Leaf<'_>, found: &Value) -> Problem {
    let help = match (leaf.field.kind, found) {
        (_, Value::Nothing) => "give a value, or remove the field",
        (FieldKind::StringOrTable, _) => {
            "write its file in quotes, or a table such as `{ file = \"2026/soup.jpg\", alt = \"A bowl of soup\" }`"
        }
        (FieldKind::StringOrTableArray, _) => {
            "write a list in brackets, with a comma between its media"
        }
        (_, Value::Array(_) | Value::Table(_)) => "give a single value",
        (FieldKind::String, _) => "put the value in quotes",
        (FieldKind::DateTime, Value::String(_)) => {
            "write the date without quotes, such as 2026-12-17T08:30:00Z"
        }
        (FieldKind::Boolean, _) => "write `true` or `false`, without quotes",
        _ => "write a date such as 2026-12-17T08:30:00Z",
    };
    leaf.wrong_type(found).help(Some(help.to_owned()))
}

/// `result`, with a rejected value turned into a problem that quotes it and says how to fix it.
pub(super) fn checked<T>(
    leaf: &Leaf<'_>,
    result: Result<T, InvalidValue>,
) -> Result<T, Vec<Problem>> {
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

/// How to fix the value of the `key` of a medium that has `problem`.
fn medium_help(key: &str, problem: &InvalidValue) -> String {
    match (key, problem) {
        ("file", InvalidValue::Malformed { .. }) => {
            "give `file`, such as `{ file = \"2026/soup.jpg\", alt = \"A bowl of soup\" }`".to_owned()
        }
        ("decorative", _) => {
            "write `alt` for a picture that means something, or `decorative = true` for one that does not"
                .to_owned()
        }
        ("width", _) => {
            "give `width` and `height` in pixels, or neither; a file in `media/` needs none".to_owned()
        }
        _ => help(problem, key),
    }
}

/// How to fix a rejected value of `field`.
pub(super) fn help(error: &InvalidValue, field: &str) -> String {
    let text = match error {
        InvalidValue::Slug {
            suggestion: Some(slug),
        } => return format!("use `{}`", slug.as_str()),
        InvalidValue::Slug { suggestion: None } => {
            "use lowercase letters and digits with hyphens, such as `my-first-post`"
        }
        InvalidValue::Status => "use `draft`, `published`, `scheduled`, or `private`",
        InvalidValue::Date | InvalidValue::NotUtc => {
            "write the time in UTC, ending in `Z`, such as 2026-12-17T08:30:00Z"
        }
        InvalidValue::UpdatedBeforeDate => "make `updated` the same as `date` or later",
        InvalidValue::UpdatedWithoutDate => "add a `date`, or remove `updated`",
        InvalidValue::TooLong { max, .. } => {
            return format!("shorten it to at most {max} characters");
        }
        InvalidValue::Empty => "give a value, or remove the field",
        InvalidValue::ControlCharacter if matches!(field, "excerpt" | "alt" | "caption") => {
            "remove tabs and other control characters; line breaks are allowed"
        }
        InvalidValue::ControlCharacter => "remove line breaks, tabs, and other control characters",
        InvalidValue::SurroundingWhitespace => "remove the spaces at the start and end",
        InvalidValue::MediumKey { key, problem } => return medium_help(key, problem),
        InvalidValue::MediumKeys => {
            "use only these: `alt` says what a picture shows, and `name` what a file is called"
        }
        InvalidValue::TooMany { max } => return format!("keep at most {max}"),
        InvalidValue::Malformed { .. } if field == "author" => {
            "use the name of an admin in `policy/identities.toml`, such as `ana`"
        }
        InvalidValue::Scheme { .. } => "use an `https://` address",
        InvalidValue::Credentials => "remove the user name and password from the address",
        _ if field == "parent" => "use the path of a page under `content/pages/`, without `.md`",
        InvalidValue::LibraryMedium => {
            "write `library:`, the name of a source in `site.toml`, `/`, and the name of the medium; or without `library:` \
             the path of a file in `media/`"
        }
        _ => {
            "use a path inside `media/`, such as `2026/photo.jpg`, a medium with a service, such as \
             `library:photos/2026/photo.jpg`, or an `https://` address"
        }
    };
    text.to_owned()
}
