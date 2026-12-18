//! Checking every file under `content/` together (FR-014, FR-018 to FR-021).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use domain::configuration::TimeZoneName;
use domain::content::{
    Conflict, ContentConflict, ContentId, ContentItem, ContentKind, ContentPath, ContentSet,
    MAX_PAGE_LEVELS,
};
use domain::policy::{IdentityName, PolicySet};

use super::validate::{Places, inspect};
use super::{ContentEntry, ContentFiles, EntryKind, FrontMatter};
use crate::configuration::walk::{shown, suggestion};
use crate::configuration::{Invalid, Problem, ProblemCode, ReadError};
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

/// What checking a site's content found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedContent {
    /// The valid items that fit together.
    pub set: ContentSet,
    /// Every problem, grouped by file in path order, if there is any.
    pub invalid: Option<Invalid>,
}

/// One item read, and where it came from.
struct Read {
    entry: usize,
    file: PathBuf,
    places: Places,
}

/// Checks every file under `<repository>/content/`: each on its own, then all together. Dates
/// without an offset are in `zone`. Authors are checked only when `policy` is given. A missing
/// `content` folder holds no items. Files and folders whose name starts with `.` are ignored.
/// Reads nothing outside the folder and changes nothing (FR-020).
///
/// Opens span `whisper.content.check` and adds to `whisper.content.items` for each kind and
/// outcome.
#[must_use]
pub fn check_content(
    files: &impl ContentFiles,
    front_matter: &impl FrontMatter,
    metrics: &impl Metrics,
    repository: &Path,
    zone: &TimeZoneName,
    policy: Option<&PolicySet>,
) -> CheckedContent {
    let root = repository.join(CONTENT_DIRECTORY);
    let span = check_span(&root);
    let _entered = span.enter();
    // Each problem with the place of its entry, so that sorting keeps them in path order.
    let mut problems: Vec<(usize, Problem)> = Vec::new();
    let entries = match files.entries(&root) {
        Ok(entries) => entries,
        Err(ReadError::NotFound) => Vec::new(),
        Err(error) => {
            problems.push((0, read_problem(&root, error)));
            Vec::new()
        }
    };
    let mut items = Vec::new();
    let mut read = Vec::new();
    let mut others = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let file = root.join(&entry.path);
        match identify(entry) {
            Identified::Hidden => {}
            Identified::Problem(problem) => problems.push((index, problem.at_file(&file))),
            Identified::Item(id) => {
                let inspected = files
                    .read(&file, READ_LIMIT)
                    .map_err(|error| vec![read_problem(&file, error)])
                    .and_then(|bytes| {
                        inspect(&id, &file, &bytes, front_matter, zone)
                            .map(|(_, item, places, _)| (item, places))
                    });
                match inspected {
                    Ok((item, places)) => {
                        items.push(item);
                        read.push(Read {
                            entry: index,
                            file,
                            places,
                        });
                    }
                    Err(found) => {
                        others.push(id);
                        problems.extend(found.into_iter().map(|problem| (index, problem)));
                    }
                }
            }
        }
    }
    let authors: Option<BTreeSet<IdentityName>> =
        policy.map(|set| set.admins().map(|admin| admin.name().clone()).collect());
    let pages: Vec<String> = items
        .iter()
        .map(ContentItem::id)
        .chain(others.iter().cloned())
        .filter(|id| id.kind() == ContentKind::Page)
        .map(|id| id.path().as_str().to_owned())
        .collect();
    let (set, conflicts) = ContentSet::check(items, &others, authors.as_ref());
    let mut by_item: BTreeMap<usize, Vec<&ContentConflict>> = BTreeMap::new();
    for conflict in &conflicts {
        by_item.entry(conflict.index).or_default().push(conflict);
    }
    let mut looked_up = 0;
    for (place, read) in read.iter().enumerate() {
        for conflict in by_item.remove(&place).into_iter().flatten() {
            let problem =
                conflict_problem(conflict, read, authors.as_ref(), &pages, &mut looked_up);
            problems.push((read.entry, problem));
        }
    }
    record(metrics, &set, &others, &conflicts);
    problems.sort_by_key(|(entry, _)| *entry);
    let problems: Vec<Problem> = problems.into_iter().map(|(_, problem)| problem).collect();
    let valid = problems.is_empty();
    span.record("outcome", if valid { "valid" } else { "invalid" });
    CheckedContent {
        set,
        invalid: (!valid).then(|| Invalid::new(problems)),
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
enum Identified {
    /// A name starting with `.`, which is ignored.
    Hidden,
    /// Not a content file.
    Problem(Placed),
    /// The content file of this item.
    Item(ContentId),
}

/// A problem whose file is not known yet.
struct Placed(Problem);

impl Placed {
    fn new(code: ProblemCode, message: impl Into<String>, help: &str) -> Self {
        Self(Problem::new(code, Path::new(""), message).help(Some(help.to_owned())))
    }

    fn at_file(self, file: &Path) -> Problem {
        Problem {
            file: file.to_path_buf(),
            ..self.0
        }
    }
}

/// What `entry` is.
fn identify(entry: &ContentEntry) -> Identified {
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
    let kind = text
        .first()
        .and_then(|folder| ContentKind::from_folder(folder));
    let (Some(kind), true) = (kind, text.len() > 1) else {
        return Identified::Problem(Placed::new(
            ProblemCode::UnexpectedFile,
            "only the folders `posts` and `pages` may be in `content/`",
            "move it into `content/posts/` or `content/pages/`, or out of `content/`",
        ));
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

/// The problem for a content file, or the content folder, that cannot be read.
fn read_problem(file: &Path, error: ReadError) -> Problem {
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
    let places = read.places;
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
    for kind in ContentKind::ALL {
        let valid = match kind {
            ContentKind::Post => set.posts().count(),
            ContentKind::Page => set.pages().count(),
        };
        let invalid = others.iter().filter(|id| id.kind() == kind).count()
            + conflicts
                .iter()
                .filter(|c| c.id.kind() == kind && conflicted.contains(&c.index))
                .map(|c| c.index)
                .collect::<BTreeSet<_>>()
                .len();
        for (outcome, count) in [("valid", valid), ("invalid", invalid)] {
            if count > 0 {
                metrics.add(
                    &CONTENT_ITEMS,
                    u64::try_from(count).unwrap_or(u64::MAX),
                    &[
                        Label::new("kind", kind.name()),
                        Label::new("outcome", outcome),
                    ],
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
