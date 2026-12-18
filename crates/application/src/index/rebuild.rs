//! Rebuilding the index from the checked-out commit (specs/010-content-index research R4, R6,
//! R12).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use domain::configuration::SITE_CONFIGURATION_FILE;
use domain::content::{
    ContentItem, ContentKind, ContentPath, MAX_PAGE_LEVELS, Page, Taxonomies, TermSet, VisibleFrom,
};
use domain::policy::PolicySet;
use domain::repository::{CommitId, RepositoryPath, UncommittedChange};
use tracing::Span;

use super::commit_content::CommitContent;
use super::ports::{
    INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore, IndexedItem,
    IndexedTerm,
};
use crate::configuration::Invalid;
use crate::content::{
    CONTENT_DIRECTORY, ContentFiles, FrontMatter, SiteRules, check_content, split,
};
use crate::policy::POLICY_DIRECTORY;
use crate::repository::{GitError, READ_LIMIT, SiteRepository};
use crate::telemetry::catalogue::{INDEX_ITEMS, INDEX_REBUILD_DURATION};
use crate::telemetry::{Label, Metrics};

/// From when visitors see `page`: no earlier than it and every item of its kind above it
/// (specs/011-publishing-states research R1). The content check has refused loops and hierarchies
/// deeper than [`MAX_PAGE_LEVELS`], so the walk ends.
fn page_visibility(
    pages: &BTreeMap<(ContentKind, &ContentPath), &Page>,
    page: &Page,
) -> VisibleFrom {
    std::iter::successors(Some(page), |page| {
        page.parent()
            .and_then(|parent| pages.get(&(page.kind(), parent)).copied())
    })
    .take(MAX_PAGE_LEVELS)
    .map(|page| VisibleFrom::of(page.details()))
    .fold(VisibleFrom::Always, VisibleFrom::later)
}

/// What a rebuild built, and how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct Rebuilt {
    /// The build record committed.
    pub build: IndexBuild,
    /// The number of terms indexed.
    pub terms: u64,
    /// The time from the first check to the commit.
    pub elapsed: Duration,
}

/// Why the index was not rebuilt. The previous index, if any, is unchanged.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum RebuildError {
    /// The site directory holds no repository.
    #[error("the site directory holds no repository; run `whisper init` or `whisper pull` first")]
    NoRepository,
    /// No branch is checked out.
    #[error("the repository has nothing checked out; run `whisper pull` first")]
    NothingCheckedOut,
    /// A working-copy update was interrupted.
    #[error(
        "an update of the working copy to {target} was interrupted; run `whisper pull` to finish it"
    )]
    UnfinishedUpdate {
        /// The commit it was writing.
        target: CommitId,
    },
    /// The checked-out commit is not in the history of its branch's verified commit.
    #[error("the checked-out commit {commit} is not verified; run `whisper pull` to verify it")]
    Unverified {
        /// The checked-out commit.
        commit: CommitId,
    },
    /// The working copy has uncommitted changes to the site's settings, policy, or content.
    #[error("the working copy has uncommitted changes; commit or discard them first")]
    Uncommitted(Vec<UncommittedChange>),
    /// The content is not valid.
    #[error(transparent)]
    Invalid(Invalid),
    /// The repository could not be read.
    #[error(transparent)]
    Git(GitError),
    /// The index could not be written.
    #[error(transparent)]
    Index(#[from] IndexError),
}

impl RebuildError {
    /// A short, stable name for the error: the JSON `error` code of `whisper rebuild-index`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NoRepository => "no_repository",
            Self::NothingCheckedOut => "nothing_checked_out",
            Self::UnfinishedUpdate { .. } => "unfinished_update",
            Self::Unverified { .. } => "unverified",
            Self::Uncommitted(_) => "uncommitted",
            Self::Invalid(_) => "invalid",
            Self::Git(error) => error.kind(),
            Self::Index(IndexError::InUse) => "in_use",
            Self::Index(IndexError::Unwritable { .. }) => "unwritable",
            Self::Index(_) => "io",
        }
    }
}

impl From<GitError> for RebuildError {
    fn from(error: GitError) -> Self {
        match error {
            GitError::NoRepository { .. } => Self::NoRepository,
            other => Self::Git(other),
        }
    }
}

/// The span of one rebuild. Its fields never hold paths, titles, slugs, bodies, or commits: once
/// built, only how many items of declared types it holds and how many fields are queryable.
fn rebuild_span() -> Span {
    tracing::info_span!(
        "whisper.index.rebuild",
        outcome = tracing::field::Empty,
        custom_items = tracing::field::Empty,
        queryable_fields = tracing::field::Empty,
    )
}

/// Records in `span` how many items of declared types `build` holds and how many queryable
/// fields its types declare.
fn record_build(span: &Span, build: &IndexBuild) {
    span.record("custom_items", build.custom.values().sum::<u64>());
    span.record(
        "queryable_fields",
        build
            .types
            .iter()
            .map(|declared| declared.queryable().count())
            .sum::<usize>(),
    );
}

/// What a rebuild's result is called in its span: `built`, `refused` when a precondition or the
/// content stopped it, or `failed`.
fn outcome(result: Result<(), &RebuildError>) -> &'static str {
    match result {
        Ok(()) => "built",
        Err(RebuildError::Git(_) | RebuildError::Index(_)) => "failed",
        Err(_) => "refused",
    }
}

/// Rebuilds the index of `store` from the commit `repository` has checked out, read from its Git
/// tree, after checking in order that something is checked out, that no working-copy update is
/// unfinished, that the commit is verified, and that the working copy has no uncommitted change
/// to `site.toml`, `policy/`, or `content/`. The content is then checked as `whisper validate`
/// checks it, against `rules`, and authors checked when `policy` is given; only valid content is
/// written, every item of every kind with its body and its terms, in identity order, then every
/// term with the numbers of items of each kind holding it, and committed whole. Opens span `whisper.index.rebuild`, and records `whisper.index.items` by kind and
/// `whisper.index.rebuild.duration` for each build.
///
/// # Errors
///
/// A [`RebuildError`]; whatever it is, the previous index is unchanged.
pub fn rebuild_index(
    repository: &impl SiteRepository,
    front_matter: &impl FrontMatter,
    store: &impl IndexStore,
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
) -> Result<Rebuilt, RebuildError> {
    let started = Instant::now();
    let span = rebuild_span();
    let result = span.in_scope(|| {
        let commit = ready(repository)?;
        let files = CommitContent::new(repository, commit.clone());
        let checked = check_content(&files, front_matter, metrics, Path::new(""), rules, policy);
        if let Some(invalid) = checked.invalid {
            return Err(RebuildError::Invalid(invalid));
        }
        let items: Vec<ContentItem> = checked.set.items().cloned().collect();
        let pages: BTreeMap<(ContentKind, &ContentPath), &Page> = checked
            .set
            .pages()
            .map(|page| ((page.kind(), page.path()), page))
            .collect();
        let mut rebuild = store.rebuild()?;
        for item in items.iter().cloned() {
            let body = body(&files, &item)?;
            let visible_from = match &item {
                ContentItem::Post(post) => VisibleFrom::of(post.details()),
                ContentItem::Page(page) => page_visibility(&pages, page),
            };
            let terms = checked.terms.item_terms(&item.id()).to_vec();
            rebuild.put(&IndexedItem {
                item,
                body,
                visible_from,
                terms,
            })?;
        }
        let terms = indexed_terms(rules.taxonomies, &checked.terms);
        for term in &terms {
            rebuild.put_term(term)?;
        }
        let count = |kind| {
            let found = items.iter().filter(|item| item.kind() == kind).count();
            u64::try_from(found).unwrap_or(u64::MAX)
        };
        // The items of each custom kind that has any: every item is of a kind `rules` declares.
        let custom = items
            .iter()
            .filter_map(|item| match item.kind() {
                ContentKind::Custom(slug) => Some(slug),
                ContentKind::Post | ContentKind::Page => None,
            })
            .fold(BTreeMap::new(), |mut counts, slug| {
                *counts.entry(slug).or_insert(0_u64) += 1;
                counts
            });
        let build = IndexBuild {
            schema_version: INDEX_SCHEMA_VERSION,
            commit,
            zone: rules.zone.clone(),
            posts: count(ContentKind::Post),
            pages: count(ContentKind::Page),
            taxonomies: rules.taxonomies.clone(),
            types: rules.types.clone(),
            custom,
        };
        rebuild.commit(&build)?;
        Ok((build, u64::try_from(terms.len()).unwrap_or(u64::MAX)))
    });
    span.record("outcome", outcome(result.as_ref().map(drop)));
    result.map(|(build, terms)| {
        record_build(&span, &build);
        let elapsed = started.elapsed();
        record(metrics, &build, elapsed);
        Rebuilt {
            build,
            terms,
            elapsed,
        }
    })
}

/// Every term of `terms`, taxonomy by taxonomy, with the numbers of items of each kind holding it
/// or a term below it, of any status.
fn indexed_terms(taxonomies: &Taxonomies, terms: &TermSet) -> Vec<IndexedTerm> {
    let counts = terms.counts();
    taxonomies
        .iter()
        .flat_map(|taxonomy| terms.terms(taxonomy.slug()))
        .map(|term| {
            let count = counts.get(term.id()).cloned().unwrap_or_default();
            IndexedTerm {
                posts: count.posts,
                pages: count.pages,
                custom: count.custom,
                term: term.clone(),
            }
        })
        .collect()
}

/// The checked-out commit, once every precondition holds (research R4).
fn ready(repository: &impl SiteRepository) -> Result<CommitId, RebuildError> {
    let held = repository
        .checked_out()?
        .ok_or(RebuildError::NothingCheckedOut)?;
    if let Some(target) = repository.unfinished_update()? {
        return Err(RebuildError::UnfinishedUpdate { target });
    }
    let verified = repository.verified()?;
    let trusted = match verified.get(&held.branch) {
        Some(recorded) => repository.contains(recorded, &held.commit)?,
        None => false,
    };
    if !trusted {
        return Err(RebuildError::Unverified {
            commit: held.commit,
        });
    }
    let watched: Vec<RepositoryPath> =
        [SITE_CONFIGURATION_FILE, POLICY_DIRECTORY, CONTENT_DIRECTORY]
            .into_iter()
            .filter_map(|name| RepositoryPath::new(name).ok())
            .collect();
    let changes = repository.uncommitted(&watched)?;
    if changes.is_empty() {
        Ok(held.commit)
    } else {
        Err(RebuildError::Uncommitted(changes))
    }
}

/// The body of `item`, read again from the commit (research R6).
fn body(files: &impl ContentFiles, item: &ContentItem) -> Result<String, RebuildError> {
    let id = item.id();
    let file = Path::new(CONTENT_DIRECTORY)
        .join(id.kind().folder())
        .join(format!("{}.md", id.path().as_str()));
    let bytes = files
        .read(&file, READ_LIMIT)
        .map_err(|error| GitError::Damaged {
            reason: format!("{}: {error:?}", file.display()),
        })?;
    // The check has split these very bytes already: a commit's files cannot change.
    Ok(split(&bytes).map_or_default(|parts| parts.body.to_owned()))
}

/// Records the items written and the time taken.
fn record(metrics: &impl Metrics, build: &IndexBuild, elapsed: Duration) {
    for (label, count) in [
        ("post", build.posts),
        ("page", build.pages),
        ("custom", build.custom.values().sum()),
    ] {
        if label != "custom" || count > 0 {
            metrics.add(&INDEX_ITEMS, count, &[Label::new("kind", label)]);
        }
    }
    metrics.record(&INDEX_REBUILD_DURATION, elapsed.as_secs_f64(), &[]);
}
