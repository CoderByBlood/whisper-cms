//! Checking every file under `content/` together (FR-014, FR-018 to FR-021).

use super::addresses::{ItemPlace, address_problems, file_shown};
use super::front_page::unknown_pages;
use super::icon::wrong_icon;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use domain::component::{Components, Found};
use domain::content::{
    Conflict, ContentConflict, ContentId, ContentItem, ContentKind, ContentPath, ContentSet,
    ContentType, ContentTypes, MAX_PAGE_LEVELS, PatternName, Taxonomies, Taxonomy, TaxonomySlug,
    Term, TermConflict, TermPath, TermPlace, TermReason, TermSet,
};
use domain::media::{Library, LibraryName, MediaReference};
use domain::policy::{IdentityName, PolicySet};

use super::links::{FileLinks, FoundInBody, body_problems, unknown_links};
use super::media::{Wanted, in_front, not_there};
use super::media_files::{MediaFiles, MediaFolder};
use super::patterns::{PATTERNS_DIRECTORY, Patterns, identify_pattern};
use super::split::split;
use super::terms::{TAXONOMIES_DIRECTORY, term_file};
use super::validate::{Places, SiteRules, inspect, moved};
use super::{ContentEntry, ContentFiles, EntryKind, Formats, FrontMatter};
use super::{KIND_LABELS, kind_label};
use crate::configuration::walk::{shown, suggestion};
use crate::configuration::{Invalid, Position, Problem, ProblemCode, ReadError};
use crate::extensions::Notice;
use crate::markup::{ContentMarkup, FoundUse, Used};
use crate::media::PictureReader;
use crate::repository::READ_LIMIT;
use crate::telemetry::catalogue::CONTENT_ITEMS;
use crate::telemetry::{Label, Metrics};

/// The folder of a site repository that holds content.
pub const CONTENT_DIRECTORY: &str = "content";

/// The most unknown parents for which a similar page is looked for, so a site of broken links
/// cannot make the check slow.
const PARENT_SUGGESTIONS: usize = 100;

/// The most pages of a loop shown in its message.
const LOOP_SHOWN: usize = 10;

/// The site configuration file, where `site.default_category` is set.
const SITE_FILE: &str = "site.toml";

/// What checking a site's content found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedContent {
    /// The valid items that fit together.
    pub set: ContentSet,
    /// The terms of the site and of each item (specs/012-taxonomies research R4).
    pub terms: TermSet,
    /// The file of each item that could be read. Its name may write an accent as a character of its
    /// own, while the item's path is always composed, so the one does not give the other.
    pub files: BTreeMap<ContentId, PathBuf>,
    /// The bodies of the patterns (specs/036-content-components research R7).
    pub patterns: BTreeMap<PatternName, String>,
    /// The bodies that use components or patterns, and what they use, in path order. A mistake in it is no problem
    /// here, as it must never keep a site from being served.
    pub uses: Vec<Document>,
    /// What is worth knowing of the media.
    pub notices: Vec<Notice>,
    /// The files in `media/`, if the content names one of them (specs/037-media-references research R4).
    pub media: Option<Arc<MediaFiles>>,
    /// Every use of a source of media, in path order (specs/037-media-references research R8).
    pub from_library: Vec<FromLibrary>,
    /// Every problem, grouped by file in path order, if there is any.
    pub invalid: Option<Invalid>,
}

/// A use of a source of media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FromLibrary {
    /// The source.
    pub source: LibraryName,
    /// The file that names it, from the top of the repository.
    pub path: String,
    /// Where it does, if that is known.
    pub position: Option<Position>,
}

impl FromLibrary {
    /// Where it is, as `content/posts/hello.md:14:1`.
    #[must_use]
    pub fn place(&self) -> String {
        let at = self
            .position
            .map(|Position { line, column }| format!(":{line}:{column}"));
        self.path.clone() + &at.unwrap_or_default()
    }
}

/// A body that uses components or patterns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Its file.
    pub file: PathBuf,
    /// The same from the top of the repository, in the letters that links use.
    pub path: String,
    /// The pattern that it is, if it is no item.
    pub pattern: Option<PatternName>,
    /// How many lines of the file are before it.
    pub before: u32,
    /// What it uses, in order.
    pub uses: Vec<FoundUse>,
}

impl Document {
    /// How many uses it has of components that are missing where a site has `components`.
    #[must_use]
    pub fn missing(&self, components: &Components) -> usize {
        let is_missing = |used: &Used| match used {
            Used::Component(tag) => components.find(tag) == Found::Missing,
            Used::Pattern(_) => false,
        };
        self.uses.iter().filter(|one| is_missing(&one.used)).count()
    }
}

impl CheckedContent {
    /// Everything that is used, with the body that uses it.
    pub fn used(&self) -> impl Iterator<Item = (&Document, &FoundUse)> {
        { self.uses.iter() }
            .flat_map(|document| document.uses.iter().map(move |one| (document, one)))
    }
}

/// One item read, and where it came from.
struct Read {
    entry: usize,
    id: ContentId,
    file: PathBuf,
    places: Places,
    links: FileLinks,
    /// Whether its file was not read, so that its places and links are missing.
    is_known: bool,
}

/// The path of every page of `items` and `others`.
fn page_paths(items: &[ContentItem], others: &[ContentId]) -> Vec<String> {
    items
        .iter()
        .map(ContentItem::id)
        .chain(others.iter().cloned())
        .filter(|id| id.kind() == ContentKind::Page)
        .map(|id| id.path().as_str().to_owned())
        .collect()
}

/// Where each item of `read` is, its file shown relative to `repository`.
fn item_places<'a>(read: &'a [Read], repository: &Path) -> BTreeMap<ContentId, ItemPlace<'a>> {
    read.iter()
        .map(|read| {
            let place = ItemPlace {
                entry: read.entry,
                file: &read.file,
                shown: file_shown(&read.file, repository),
                slug: read.places.slug,
            };
            (read.id.clone(), place)
        })
        .collect()
}

/// One valid term file, and where it came from.
struct TermFile {
    entry: usize,
    file: PathBuf,
    /// Where each definition's `path` is written, in file order.
    places: Vec<Position>,
}

/// Checks every file under `<repository>/content/`: each on its own, then all together, against
/// `rules`: addresses show dates in its zone, term fields and the term files of
/// `content/taxonomies/` are checked against its taxonomies, and each declared type's items are
/// in the folder named after it (specs/013-custom-content-types research R7), and the links and
/// HTML of each body (specs/016-content-rendering FR-010), and the icon of the site
/// (specs/038-sitemaps-discovery FR-024). Authors are checked only when `policy` is given. A missing
/// `content` folder holds no items. Files and folders whose name starts with `.` are ignored.
/// Reads nothing outside the folder and changes nothing (FR-020).
///
/// Opens span `whisper.content.check` and adds to `whisper.content.items` for each kind and
/// outcome.
#[must_use]
pub fn check_content(
    files: &impl ContentFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    metrics: &impl Metrics,
    repository: &Path,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
) -> CheckedContent {
    let known = BTreeMap::new();
    check_changed(files, formats, metrics, repository, rules, policy, &known)
}

/// Checks the content as [`check_content`] does, and finds the same problems, but does not read the files of the
/// `known` items (specs/039-live-content-updates research R1). Those are as the check found them in a site that was
/// valid with the same `rules` and `policy`: their files did not change, and everything that they link to or show
/// is still there. A known item without a file is passed over. The file of one that a problem is about is read
/// after all, so that the problem has its place.
///
/// The `uses`, the `notices`, and `from_library` of the outcome are those of the files that were read.
///
/// Opens span `whisper.content.check` and adds to `whisper.content.items` for each kind and
/// outcome.
#[must_use]
pub fn check_changed(
    files: &impl ContentFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    metrics: &impl Metrics,
    repository: &Path,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
    known: &BTreeMap<ContentId, ContentItem>,
) -> CheckedContent {
    let root = repository.join(CONTENT_DIRECTORY);
    let span = check_span(&root);
    let _entered = span.enter();
    let mut doubted = BTreeSet::new();
    let fitted = loop {
        let gathered = gather(files, formats, &root, rules, (known, &doubted));
        let fitted = fit((files, formats.markup), repository, rules, policy, gathered);
        let before = doubted.len();
        doubted.extend(fitted.doubted.iter().cloned());
        if doubted.len() == before {
            break fitted;
        }
    };
    let Fitted {
        content,
        others,
        conflicts,
        ..
    } = fitted;
    record(metrics, &content.set, &others, &conflicts);
    let valid = content.invalid.is_none();
    span.record("outcome", if valid { "valid" } else { "invalid" });
    content
}

/// What the files of a site hold, each by itself.
struct Gathered {
    /// How many entries the content folder has.
    entries: usize,
    /// Each problem with the place of its entry, so that sorting keeps them in path order.
    problems: Vec<(usize, Problem)>,
    items: Vec<ContentItem>,
    /// Where each of `items` is.
    read: Vec<Read>,
    /// The items whose files hold none.
    others: Vec<ContentId>,
    defined: TermFiles,
    patterns: Patterns,
}

/// Reads the files of the content folder `root`, but for those of the `known` items that are not `doubted`.
fn gather(
    files: &impl ContentFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup>,
    root: &Path,
    rules: SiteRules<'_>,
    (known, doubted): (&BTreeMap<ContentId, ContentItem>, &BTreeSet<ContentId>),
) -> Gathered {
    let (entries, unreadable) = entries_of(files, root);
    let mut problems: Vec<(usize, Problem)> = unreadable.into_iter().collect();
    let mut items = Vec::new();
    let mut read = Vec::new();
    let mut others = Vec::new();
    let mut defined = TermFiles::default();
    let mut patterns = Patterns::default();
    for (index, entry) in entries.iter().enumerate() {
        let file = root.join(&entry.path);
        match identify(entry, rules) {
            Identified::Hidden => {}
            Identified::Problem(problem) => problems.push((index, problem.at_file(&file))),
            Identified::Terms(taxonomy) => {
                let checked = { files.read(&file, READ_LIMIT) }
                    .map_err(|error| vec![read_problem(&file, error)])
                    .and_then(|bytes| term_file(&file, &bytes, formats.front_matter, &taxonomy));
                let slug = taxonomy.slug().clone();
                defined.add(index, file, slug, checked, &mut problems);
            }
            Identified::Pattern(name) => {
                let found = patterns.read((files, formats.markup), index, (name, file), rules);
                problems.extend(found.into_iter().map(|problem| (index, problem)));
            }
            Identified::Item(id) => {
                let as_known = known.get(&id).filter(|_| !doubted.contains(&id));
                let is_known = as_known.is_some();
                let found = as_known.map_or_else(
                    || {
                        let item = read_item(files, formats, &id, &file, rules);
                        item.map(|(item, places, found)| (item, places, patterns.take(found)))
                    },
                    |item| Ok((item.clone(), Places::default(), Default::default())),
                );
                let found = match found {
                    Ok((item, places, (links, found))) => {
                        read.push(Read {
                            entry: index,
                            id,
                            file,
                            places,
                            links,
                            is_known,
                        });
                        items.push(item);
                        found
                    }
                    Err(found) => {
                        others.push(id);
                        found
                    }
                };
                problems.extend(found.into_iter().map(|problem| (index, problem)));
            }
        }
    }
    Gathered {
        entries: entries.len(),
        problems,
        items,
        read,
        others,
        defined,
        patterns,
    }
}

/// What the files of a site hold together.
struct Fitted {
    content: CheckedContent,
    /// The items whose files hold none.
    others: Vec<ContentId>,
    conflicts: Vec<ContentConflict>,
    /// The items that a problem is about, and whose files were not read.
    doubted: Vec<ContentId>,
}

/// Applies every rule between the files of `repository` to what was `gathered` of them.
fn fit(
    (files, pictures): (&impl ContentFiles, &impl PictureReader),
    repository: &Path,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
    gathered: Gathered,
) -> Fitted {
    let Gathered {
        entries: last,
        mut problems,
        items,
        read,
        others,
        defined,
        patterns,
    } = gathered;
    let site = repository.join(SITE_FILE);
    let folder = MediaFolder::new(files, repository, None);
    let there = (&folder, pictures, rules);
    problems.extend(lead_nowhere(
        there,
        &read,
        &others,
        &patterns,
        (last, &site),
    ));
    let from_library = from_library(&read, &patterns, rules.icon);
    let authors: Option<BTreeSet<IdentityName>> =
        policy.map(|set| set.admins().map(|admin| admin.name().clone()).collect());
    let pages = page_paths(&items, &others);
    let (set, conflicts) = ContentSet::check(items, &others, authors.as_ref());
    problems.extend(conflict_problems(
        &read,
        &conflicts,
        authors.as_ref(),
        &pages,
    ));
    let (terms, term_conflicts) = TermSet::check(rules.taxonomies, defined.definitions, &set);
    let places = TermPlaces {
        items: read.iter().map(|read| (read.id.clone(), read)).collect(),
        files: &defined.files,
        site,
        last,
    };
    problems.extend(term_problems(
        &term_conflicts,
        &defined.broken,
        &places,
        &terms,
    ));
    let item_places = item_places(&read, repository);
    problems.extend(address_problems(
        &set,
        &terms,
        rules,
        &item_places,
        (places.last, &places.site),
    ));
    let unknown = unknown_pages(rules.permalinks, &pages, &places.site);
    problems.extend(unknown.into_iter().map(|problem| (places.last, problem)));
    problems.sort_by_key(|(entry, _)| *entry);
    let about: BTreeSet<usize> = problems.iter().map(|(entry, _)| *entry).collect();
    let doubted = { read.iter() }.filter(|read| read.is_known && about.contains(&read.entry));
    let doubted = doubted.map(|read| read.id.clone()).collect();
    let problems: Vec<Problem> = problems.into_iter().map(|(_, problem)| problem).collect();
    let content = CheckedContent {
        set,
        terms,
        files: read.into_iter().map(|read| (read.id, read.file)).collect(),
        patterns: patterns.bodies,
        uses: patterns.uses,
        notices: patterns.notices,
        media: folder.known(),
        from_library,
        invalid: (!problems.is_empty()).then(|| Invalid::new(problems)),
    };
    Fitted {
        content,
        others,
        conflicts,
        doubted,
    }
}

/// The problems of what the items `read` and `patterns` name and is not there: neither among those read and the
/// `others`, nor in `folder`, nor of a source of `rules`; and those of the icon that `rules` name, which `pictures`
/// reads, in the site configuration `site`, the `last` entry.
fn lead_nowhere(
    (folder, pictures, rules): (
        &MediaFolder<'_, impl ContentFiles>,
        &impl PictureReader,
        SiteRules<'_>,
    ),
    read: &[Read],
    others: &[ContentId],
    patterns: &Patterns,
    (last, site): (usize, &Path),
) -> Vec<(usize, Problem)> {
    let links = { read.iter() }.map(|read| (read.entry, &read.file, &read.links));
    let links: Vec<_> = links.chain(patterns.links()).collect();
    let known = read.iter().map(|read| &read.id).chain(others);
    let mut problems = unknown_links(links.iter().copied(), known);
    problems.extend(unknown_media(folder, rules.library, &links));
    let icon = wrong_icon(folder, pictures, rules, site);
    problems.extend(icon.into_iter().map(|problem| (last, problem)));
    problems
}

/// Every use of a source of media in the items `read` and in `patterns`: in front matter, in bodies, and in the values of
/// components; and that by the `icon` of the site.
fn from_library(
    read: &[Read],
    patterns: &Patterns,
    icon: Option<&MediaReference>,
) -> Vec<FromLibrary> {
    let items = { read.iter() }.map(|read| (read.entry, read.id.to_string(), &read.links));
    let bodies = patterns.named_links();
    let named = items.chain(bodies).flat_map(|(_, path, links)| {
        let from = links.media.iter().filter_map(move |one| match &one.wanted {
            Wanted::Library(source, _) => Some(FromLibrary {
                source: source.clone(),
                path: path.clone(),
                position: Some(one.at),
            }),
            Wanted::File(_) => None,
        });
        from.collect::<Vec<_>>()
    });
    let in_values = patterns.uses.iter().flat_map(|document| {
        let uses = document.uses.iter();
        uses.flat_map(move |one| {
            one.library.iter().map(move |source| FromLibrary {
                source: source.clone(),
                path: document.path.clone(),
                position: Some(moved(one.position, document.before)),
            })
        })
    });
    let of_site = { icon.and_then(Wanted::of) }.and_then(|wanted| match wanted {
        Wanted::Library(source, _) => Some(FromLibrary {
            source,
            path: SITE_FILE.to_owned(),
            position: None,
        }),
        Wanted::File(_) => None,
    });
    let mut all: Vec<_> = named.chain(in_values).chain(of_site).collect();
    all.sort_by(|one, other| {
        let place = |of: &FromLibrary| of.position.map(|at| (at.line, at.column));
        { one.path.cmp(&other.path) }.then_with(|| place(one).cmp(&place(other)))
    });
    all
}

/// The problem of each medium that `links`, each with its entry and file, name and that is neither a file in `folder`
/// that visitors get nor of `library`.
fn unknown_media(
    folder: &MediaFolder<'_, impl ContentFiles>,
    library: &Library,
    links: &[(usize, &PathBuf, &FileLinks)],
) -> Vec<(usize, Problem)> {
    let mut finder = None;
    let some = links.iter().filter(|(_, _, links)| !links.media.is_empty());
    let wrong = some.flat_map(|(entry, file, links)| {
        let problems = not_there(folder, library, &mut finder, file, &links.media);
        problems.into_iter().map(|problem| (*entry, problem))
    });
    wrong.collect()
}

/// The problem of each of `conflicts` between the items `read`, with its entry. `authors` are those that the site has,
/// if that is known, and `pages` its pages.
fn conflict_problems(
    read: &[Read],
    conflicts: &[ContentConflict],
    authors: Option<&BTreeSet<IdentityName>>,
    pages: &[String],
) -> Vec<(usize, Problem)> {
    let mut by_item: BTreeMap<usize, Vec<&ContentConflict>> = BTreeMap::new();
    for conflict in conflicts {
        by_item.entry(conflict.index).or_default().push(conflict);
    }
    let mut looked_up = 0;
    let mut problems = Vec::new();
    for (place, read) in read.iter().enumerate() {
        for conflict in by_item.remove(&place).into_iter().flatten() {
            let problem = conflict_problem(conflict, read, authors, pages, &mut looked_up);
            problems.push((read.entry, problem));
        }
    }
    problems
}

/// The body of the item in `file`; `None` if it cannot be read any more.
pub(crate) fn body_of(files: &impl ContentFiles, file: &Path) -> Option<String> {
    let bytes = files.read(file, READ_LIMIT).ok()?;
    split(&bytes).ok().map(|parts| parts.body.to_owned())
}

/// The item `id` in `file`, where its fields are, and what is found in its body; or the problems that leave no item.
fn read_item(
    files: &impl ContentFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup>,
    id: &ContentId,
    file: &Path,
    rules: SiteRules<'_>,
) -> Result<(ContentItem, Places, FoundInBody), Vec<Problem>> {
    files
        .read(file, READ_LIMIT)
        .map_err(|error| vec![read_problem(file, error)])
        .and_then(|bytes| {
            let read = inspect(id, file, &bytes, formats.front_matter, rules)?;
            let (format, item, places, body) = read;
            let place = (&*id.to_string(), file);
            let media = in_front(place, format, &places.media);
            let body = body_problems(formats.markup, place, body, rules);
            let found = FoundInBody {
                problems: [media.problems, body.problems].concat(),
                notices: [media.notices, body.notices].concat(),
                links: FileLinks {
                    media: [media.named, body.links.media].concat(),
                    ..body.links
                },
                ..body
            };
            Ok((item, places, found))
        })
}

/// The entries of the content folder `root`, none when it is missing, and the problem of one that
/// cannot be listed.
fn entries_of(
    files: &impl ContentFiles,
    root: &Path,
) -> (Vec<ContentEntry>, Option<(usize, Problem)>) {
    match files.entries(root) {
        Ok(entries) => (entries, None),
        Err(ReadError::NotFound) => (Vec::new(), None),
        Err(error) => (Vec::new(), Some((0, read_problem(root, error)))),
    }
}

/// The span of one check of the content folder `root`. It is not generic, so that one test with a
/// subscriber covers it whatever ports the other tests use.
fn check_span(root: &Path) -> tracing::Span {
    let span = tracing::info_span!("whisper.content.check", outcome = tracing::field::Empty);
    span.in_scope(|| tracing::debug!(path = %root.display(), "checking content"));
    span
}

/// What an entry of the content folder is.
pub(super) enum Identified {
    /// A name starting with `.`, which is ignored.
    Hidden,
    /// Not a content file.
    Problem(Placed),
    /// The content file of this item.
    Item(ContentId),
    /// The term file of this declared taxonomy.
    Terms(Taxonomy),
    /// The file of this pattern.
    Pattern(PatternName),
}

/// What a file of the content folder is to its site.
pub(crate) enum SiteFile {
    /// The content file of this item.
    Item(ContentId),
    /// The term file of this declared taxonomy.
    Terms(Taxonomy),
}

/// What the file at `path`, relative to the content folder, is to a site with `rules`; `None` for
/// one the content check ignores or refuses.
pub(crate) fn site_file(path: &Path, rules: SiteRules<'_>) -> Option<SiteFile> {
    let entry = ContentEntry {
        path: path.to_path_buf(),
        kind: EntryKind::File,
    };
    match identify(&entry, rules) {
        // A pattern has no address, and nothing links to it.
        Identified::Hidden | Identified::Problem(_) | Identified::Pattern(_) => None,
        Identified::Item(id) => Some(SiteFile::Item(id)),
        Identified::Terms(taxonomy) => Some(SiteFile::Terms(taxonomy)),
    }
}

/// A problem whose file is not known yet.
pub(super) struct Placed(Problem);

impl Placed {
    pub(super) fn new(
        code: ProblemCode,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Self {
        Self(Problem::new(code, Path::new(""), message).help(Some(help.into())))
    }

    fn at_file(self, file: &Path) -> Problem {
        Problem {
            file: file.to_path_buf(),
            ..self.0
        }
    }
}

/// What `entry` is.
fn identify(entry: &ContentEntry, rules: SiteRules<'_>) -> Identified {
    let names: Vec<&OsStr> = entry
        .path
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    if names.len() != entry.path.components().count() {
        return Identified::Problem(Placed::new(
            ProblemCode::UnexpectedFile,
            "its path is not a plain path inside `content/`",
            "move it into `content/posts/` or `content/pages/`",
        ));
    }
    if names
        .iter()
        .any(|name| name.as_encoded_bytes().first() == Some(&b'.'))
    {
        return Identified::Hidden;
    }
    let kind = match &entry.kind {
        EntryKind::Link => Some(Placed::new(
            ProblemCode::IsLink,
            "it is a link, which is never followed",
            "replace the link with the file or folder itself",
        )),
        EntryKind::Unreadable(reason) => Some(Placed::new(
            ProblemCode::Unreadable,
            format!("it cannot be read: {reason}"),
            "make it readable, or move it out of `content/`",
        )),
        EntryKind::Other => Some(Placed::new(
            ProblemCode::UnexpectedFile,
            "it is not a file or a folder",
            "move it out of `content/`",
        )),
        EntryKind::File => None,
    };
    if let Some(problem) = kind {
        return Identified::Problem(problem);
    }
    let Some(text) = names
        .iter()
        .map(|name| name.to_str())
        .collect::<Option<Vec<_>>>()
    else {
        return Identified::Problem(Placed::new(
            ProblemCode::InvalidValue,
            "its name is not valid Unicode",
            "rename it",
        ));
    };
    if text.first() == Some(&TAXONOMIES_DIRECTORY) {
        return identify_terms(&text, rules.taxonomies);
    }
    if text.first() == Some(&PATTERNS_DIRECTORY) {
        return identify_pattern(&text);
    }
    let kind = text.first().and_then(|folder| rules.types.kind_of(folder));
    let (Some(kind), true) = (kind, text.len() > 1) else {
        return Identified::Problem(unexpected_folder(&text, rules.types));
    };
    let relative = text.get(1..).unwrap_or_default().join("/");
    let Some(stem) = relative.strip_suffix(".md") else {
        let help = if relative.to_lowercase().ends_with(".md") || relative.ends_with(".markdown") {
            "rename it to end in `.md`"
        } else {
            "move it out of `content/`; images belong in `media/`"
        };
        return Identified::Problem(Placed::new(
            ProblemCode::UnexpectedFile,
            "only Markdown files ending in `.md` may be in `content/`",
            help,
        ));
    };
    match ContentPath::new(stem) {
        Ok(path) => Identified::Item(ContentId::new(kind, path)),
        Err(error) => Identified::Problem(Placed::new(
            ProblemCode::InvalidValue,
            format!("its path {error}"),
            "rename it",
        )),
    }
}

/// The problem of an entry at `text` (its names below `content/`) that is in no kind's folder:
/// directly in `content/`, or in a folder no type is declared for, with the closest declared
/// type as help (specs/013-custom-content-types research R7).
fn unexpected_folder(text: &[&str], types: &ContentTypes) -> Placed {
    let folders: Vec<String> = types
        .kinds()
        .map(|kind| format!("`{}`", kind.folder()))
        .chain([TAXONOMIES_DIRECTORY, PATTERNS_DIRECTORY].map(|name| format!("`{name}`")))
        .collect();
    let message = format!(
        "only the folders {} may be in `content/`",
        folders.join(", ")
    );
    match text {
        [folder, _, ..] => {
            let declared: Vec<ContentKind> = types.declared().map(ContentType::kind).collect();
            let similar = suggestion(folder, declared.iter().map(ContentKind::folder));
            let help = similar.map_or_else(
                || format!("declare `[types.{folder}]` in site.toml to add the type, or move it"),
                |similar| {
                    format!(
                        "did you mean `{similar}`? declare `[types.{folder}]` in site.toml to add \
                         the type"
                    )
                },
            );
            Placed::new(
                ProblemCode::UnexpectedFile,
                format!("no type `{folder}` is declared; {message}"),
                help,
            )
        }
        _ => Placed::new(
            ProblemCode::UnexpectedFile,
            message,
            "move it into the folder of its kind, such as `content/posts/`, or out of `content/`"
                .to_owned(),
        ),
    }
}

/// What the entry at `text` (its names below `content/`, the first being `taxonomies`) is: the
/// term file of a declared taxonomy, or a problem.
fn identify_terms(text: &[&str], taxonomies: &Taxonomies) -> Identified {
    let name = match text {
        [_, name] => name.strip_suffix(".toml"),
        _ => None,
    };
    let Some(name) = name else {
        return Identified::Problem(Placed::new(
            ProblemCode::UnexpectedFile,
            "only `<taxonomy>.toml` files may be in `content/taxonomies/`",
            "move it out of `content/taxonomies/`",
        ));
    };
    let declared = TaxonomySlug::new(name)
        .ok()
        .and_then(|slug| taxonomies.get(&slug).cloned());
    if let Some(taxonomy) = declared {
        return Identified::Terms(taxonomy);
    }
    let similar = suggestion(name, taxonomies.iter().map(|t| t.slug().as_str()));
    let help = similar.map_or_else(
        || {
            format!(
                "declare `[taxonomies.{}]` in `site.toml`, or remove the file",
                shown(name)
            )
        },
        |slug| format!("did you mean `{slug}.toml`?"),
    );
    Identified::Problem(Placed(
        Problem::new(
            ProblemCode::UnexpectedFile,
            Path::new(""),
            format!("`{}` is not a taxonomy of the site", shown(name)),
        )
        .help(Some(help)),
    ))
}

/// The term files read: the terms each defines, where each definition is, and the taxonomies
/// whose file is invalid.
#[derive(Default)]
struct TermFiles {
    definitions: Vec<(TaxonomySlug, Vec<Term>)>,
    files: BTreeMap<TaxonomySlug, TermFile>,
    broken: BTreeSet<TaxonomySlug>,
}

impl TermFiles {
    /// Adds what the term file `file` of `taxonomy`, at `entry`, was found to hold: its terms, or
    /// its problems, which go into `problems`.
    fn add(
        &mut self,
        entry: usize,
        file: PathBuf,
        taxonomy: TaxonomySlug,
        checked: Result<Vec<(Term, Position)>, Vec<Problem>>,
        problems: &mut Vec<(usize, Problem)>,
    ) {
        match checked {
            Ok(found) => {
                let (terms, places): (Vec<Term>, Vec<Position>) = found.into_iter().unzip();
                self.definitions.push((taxonomy.clone(), terms));
                let read = TermFile {
                    entry,
                    file,
                    places,
                };
                self.files.insert(taxonomy, read);
            }
            Err(found) => {
                self.broken.insert(taxonomy);
                problems.extend(found.into_iter().map(|problem| (entry, problem)));
            }
        }
    }
}

/// The problems of `conflicts`, each with the place of its entry, leaving out those of a
/// taxonomy whose term file is in `broken`: its terms are unknown, so its references are too.
fn term_problems(
    conflicts: &[TermConflict],
    broken: &BTreeSet<TaxonomySlug>,
    places: &TermPlaces<'_>,
    terms: &TermSet,
) -> Vec<(usize, Problem)> {
    conflicts
        .iter()
        .filter(|conflict| !broken.contains(place_taxonomy(&conflict.place)))
        .map(|conflict| term_problem(conflict, places, terms))
        .collect()
}

/// Where term conflicts are put: the items read and the term files, by what they hold, and the
/// site configuration.
struct TermPlaces<'a> {
    items: BTreeMap<ContentId, &'a Read>,
    files: &'a BTreeMap<TaxonomySlug, TermFile>,
    site: PathBuf,
    /// The entry after the last, so problems of the site configuration come last.
    last: usize,
}

/// The taxonomy a conflict is about.
fn place_taxonomy(place: &TermPlace) -> &TaxonomySlug {
    static CATEGORIES: std::sync::LazyLock<TaxonomySlug> =
        std::sync::LazyLock::new(TaxonomySlug::categories);
    match place {
        TermPlace::Definition { taxonomy, .. } | TermPlace::Reference { taxonomy, .. } => taxonomy,
        TermPlace::DefaultCategory { .. } => &CATEGORIES,
    }
}

/// The problem for one term conflict, with the entry it belongs to.
fn term_problem(
    conflict: &TermConflict,
    places: &TermPlaces<'_>,
    terms: &TermSet,
) -> (usize, Problem) {
    let taxonomy = place_taxonomy(&conflict.place);
    // A definition's file and a reference's item are always among those read: the conflicts are
    // of what was read. The site file stands in otherwise, so no branch is left untested.
    let site = (places.site.as_path(), places.last);
    // The file, the entry, where, the setting, and the term as written.
    let (file, entry, at, setting, written): (&Path, usize, Option<Position>, String, &TermPath) =
        match &conflict.place {
            TermPlace::Definition { path, index, .. } => {
                let found = places.files.get(taxonomy);
                let (file, entry) = found.map_or(site, |f| (f.file.as_path(), f.entry));
                let at = found.and_then(|f| f.places.get(*index).copied());
                (file, entry, at, "path".to_owned(), path)
            }
            TermPlace::Reference {
                item, reference, ..
            } => {
                let read = places.items.get(item);
                let (file, entry) = read.map_or(site, |r| (r.file.as_path(), r.entry));
                let at = read.and_then(|r| {
                    r.places
                        .terms
                        .iter()
                        .find(|(slug, term, _)| slug == taxonomy && term == reference)
                        .map(|(_, _, at)| *at)
                });
                (file, entry, at, taxonomy.to_string(), reference)
            }
            TermPlace::DefaultCategory { path } => (
                places.site.as_path(),
                places.last,
                None,
                "site.default_category".to_owned(),
                path,
            ),
        };
    let shown_term = shown(written.as_str());
    let (code, message, help) = match &conflict.reason {
        TermReason::DuplicateTerm { other } => (
            ProblemCode::DuplicateTerm,
            format!(
                "`{shown_term}` is defined twice in this file, first by term {}",
                other + 1
            ),
            "remove one of them, or change its `path`".to_owned(),
        ),
        TermReason::MissingParent { parent } => (
            ProblemCode::MissingParent,
            format!("`{shown_term}` is below `{parent}`, which this file does not define"),
            format!("define `{parent}` too, or move `{shown_term}`"),
        ),
        TermReason::NestedFlatTerm => (
            ProblemCode::WrongKind,
            format!("`{taxonomy}` is flat, so `{shown_term}` cannot be below another term"),
            format!("use one slug, such as `{}`", written.last()),
        ),
        TermReason::UndefinedTerm => {
            let similar = suggestion(
                written.as_str(),
                terms.terms(taxonomy).map(|term| term.id().path().as_str()),
            );
            (
                ProblemCode::UnknownTerm,
                format!("`{setting}` names `{shown_term}`, which is not a term of `{taxonomy}`"),
                similar.map_or_else(
                    || format!("define it in `content/taxonomies/{taxonomy}.toml`"),
                    |path| format!("did you mean `{path}`?"),
                ),
            )
        }
        TermReason::AmbiguousTerm { paths } => {
            let paths: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
            (
                ProblemCode::AmbiguousTerm,
                format!("`{shown_term}` could name any of {}", paths.join(", ")),
                "write the term's whole path".to_owned(),
            )
        }
        TermReason::DuplicateAssignment { term } => (
            ProblemCode::DuplicateTerm,
            format!("`{shown_term}` names `{term}`, which `{setting}` already names"),
            "remove one of them".to_owned(),
        ),
    };
    let problem = Problem::new(code, file, message)
        .setting(setting)
        .help(Some(help));
    (entry, at.map_or(problem.clone(), |at| problem.at(at)))
}

/// The problem for a content file, or the content folder, that cannot be read.
pub(super) fn read_problem(file: &Path, error: ReadError) -> Problem {
    let (code, message, help) = match error {
        ReadError::IsLink => (
            ProblemCode::IsLink,
            "it is a link, which is never followed".to_owned(),
            "replace the link with the file or folder itself",
        ),
        ReadError::TooLarge { limit } => (
            ProblemCode::TooLarge,
            format!("the file is larger than {limit} bytes"),
            "split it into smaller items",
        ),
        ReadError::NotFound => (
            ProblemCode::NotFound,
            "it disappeared while it was being checked".to_owned(),
            "check again",
        ),
        ReadError::Unreadable { reason } => (
            ProblemCode::Unreadable,
            format!("it cannot be read: {reason}"),
            "make it readable, or move it out of `content/`",
        ),
        other => (
            ProblemCode::Unreadable,
            format!("it cannot be read: {other:?}"),
            "make it readable, or move it out of `content/`",
        ),
    };
    Problem::new(code, file, message).help(Some(help.to_owned()))
}

/// The problem for one conflict between items.
fn conflict_problem(
    conflict: &ContentConflict,
    read: &Read,
    authors: Option<&BTreeSet<IdentityName>>,
    pages: &[String],
    looked_up: &mut usize,
) -> Problem {
    let file = &read.file;
    let places = &read.places;
    let at = |problem: Problem, place: Option<crate::configuration::Position>| match place {
        Some(position) => problem.at(position),
        None => problem,
    };
    match &conflict.conflict {
        Conflict::DuplicateSlug { slug, other } => {
            let help = if conflict.id.kind() == ContentKind::Page {
                "pages with the same parent need different slugs; change one of them"
            } else {
                "every post needs its own slug; change one of them"
            };
            at(
                Problem::new(
                    ProblemCode::DuplicateSlug,
                    file,
                    format!("the slug `{}` is also used by `{other}`", slug.as_str()),
                )
                .setting("slug")
                .help(Some(help.to_owned())),
                places.slug,
            )
        }
        Conflict::DuplicatePath { other } => Problem::new(
            ProblemCode::DuplicatePath,
            file,
            format!(
                "its path differs from `{other}` only in capitals or in how accents are stored, \
                 so the two cannot both exist on macOS and Windows"
            ),
        )
        .help(Some("rename one of them".to_owned())),
        Conflict::UnknownAuthor { author } => {
            let help = authors
                .and_then(|names| suggestion(author.as_str(), names.iter().map(IdentityName::as_str)))
                .map_or_else(
                    || format!("add `{author}` to `policy/identities.toml` as an admin, or name another author"),
                    |name| format!("did you mean `{name}`?"),
                );
            at(
                Problem::new(
                    ProblemCode::UnknownAuthor,
                    file,
                    format!("`author` names `{author}`, who is not an admin in the policy"),
                )
                .setting("author")
                .help(Some(help)),
                places.author,
            )
        }
        Conflict::UnknownParent { parent, is_post } => at(
            unknown_parent(file, parent, *is_post, pages, looked_up),
            places.parent,
        ),
        Conflict::PageCycle { pages } => at(page_cycle(file, pages), places.parent),
        Conflict::PageTooDeep { levels } => at(
            Problem::new(
                ProblemCode::PageTooDeep,
                file,
                format!("the page is {levels} levels deep; at most {MAX_PAGE_LEVELS} are allowed"),
            )
            .setting("parent")
            .help(Some(
                "move it, or one of its ancestors, higher in the hierarchy".to_owned(),
            )),
            places.parent,
        ),
        Conflict::UnknownReference { field, target } => at(
            Problem::new(
                ProblemCode::UnknownReference,
                file,
                format!(
                    "`fields.{field}` names `{}/{}`, which is not an item",
                    target.kind().folder(),
                    target.path().as_str()
                ),
            )
            .setting(format!("fields.{field}"))
            .help(Some(
                "name an item by its kind and path under `content/`, such as `recipes/2026/soup`"
                    .to_owned(),
            )),
            places
                .fields
                .iter()
                .find(|(name, _)| name == field)
                .map(|(_, at)| *at),
        ),
    }
}

/// Adds the items checked to `whisper.content.items`, by kind and outcome.
fn record(
    metrics: &impl Metrics,
    set: &ContentSet,
    others: &[ContentId],
    conflicts: &[ContentConflict],
) {
    let conflicted: BTreeSet<usize> = conflicts.iter().map(|c| c.index).collect();
    for label in KIND_LABELS {
        let valid = set
            .items()
            .filter(|item| kind_label(item.kind()) == label)
            .count();
        let invalid = others
            .iter()
            .filter(|id| kind_label(id.kind()) == label)
            .count()
            + conflicts
                .iter()
                .filter(|c| kind_label(c.id.kind()) == label && conflicted.contains(&c.index))
                .map(|c| c.index)
                .collect::<BTreeSet<_>>()
                .len();
        for (outcome, count) in [("valid", valid), ("invalid", invalid)] {
            if count > 0 {
                metrics.add(
                    &CONTENT_ITEMS,
                    u64::try_from(count).unwrap_or(u64::MAX),
                    &[Label::new("kind", label), Label::new("outcome", outcome)],
                );
            }
        }
    }
}

/// The problem for a parent that is not a page; looks for a similar page only for the first
/// [`PARENT_SUGGESTIONS`] of them.
fn unknown_parent(
    file: &Path,
    parent: &ContentPath,
    is_post: bool,
    pages: &[String],
    looked_up: &mut usize,
) -> Problem {
    let what = if is_post {
        "which is a post, not a page"
    } else {
        "which is not a page"
    };
    *looked_up += 1;
    let similar = (*looked_up <= PARENT_SUGGESTIONS)
        .then(|| suggestion(parent.as_str(), pages.iter().map(String::as_str)))
        .flatten();
    let help = similar.map_or_else(
        || "use the path of a page under `content/pages/`, without `.md`".to_owned(),
        |page| format!("did you mean `{page}`?"),
    );
    Problem::new(
        ProblemCode::UnknownParent,
        file,
        format!("`parent` names `{}`, {what}", shown(parent.as_str())),
    )
    .setting("parent")
    .help(Some(help))
}

/// The problem for a page in a loop of `pages`, showing at most [`LOOP_SHOWN`] of them.
fn page_cycle(file: &Path, pages: &[ContentPath]) -> Problem {
    let mut shown_pages: Vec<&str> = pages
        .iter()
        .take(LOOP_SHOWN)
        .map(ContentPath::as_str)
        .collect();
    if pages.len() > LOOP_SHOWN {
        shown_pages.push("…");
    } else {
        shown_pages.extend(pages.first().map(ContentPath::as_str));
    }
    Problem::new(
        ProblemCode::PageCycle,
        file,
        format!("the page is its own ancestor: {}", shown_pages.join(" → ")),
    )
    .setting("parent")
    .help(Some("remove `parent` from one of these pages".to_owned()))
}
