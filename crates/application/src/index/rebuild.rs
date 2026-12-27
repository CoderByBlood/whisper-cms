//! Rebuilding the index from the checked-out commit (specs/010-content-index research R4, R6,
//! R12).

use crate::content::{item_context, pages_of};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use domain::address::{Address, Addresses, FrontPage, Target};
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE};
use domain::content::PatternName;
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentSet, ContentTypes, MAX_PAGE_LEVELS,
    Page, Taxonomies, TermSet, VisibleFrom,
};
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::policy::PolicySet;
use domain::repository::{CommitId, RepositoryPath, UncommittedChange};
use domain::search::Vocabulary;
use tracing::Span;

use super::commit_content::CommitContent;
use super::digest::Digested;
use super::media::{Files, Referenced};
use super::ports::{
    INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore, IndexedItem,
    IndexedTerm, UsesNotShown,
};
use super::redirects::{Kept, Present, declared_redirects, kept_redirects};
use super::rendered::{Linked, final_content};
use super::words::Texts;
use crate::components::wrong_in_patterns;
use crate::configuration::{ConfigurationFiles, Invalid};
use crate::content::{
    CONTENT_DIRECTORY, CheckedContent, ContentFiles, Formats, FrontMatter, SiteRules,
    check_content, split,
};
use crate::markup::ContentMarkup;
use crate::media::{PictureReader, files_by_source};
use crate::policy::POLICY_DIRECTORY;
use crate::repository::{GitError, READ_LIMIT, SiteRepository};
use crate::telemetry::catalogue::{INDEX_ITEMS, INDEX_REBUILD_DURATION};
use crate::telemetry::{Label, Metrics};

/// From when visitors see `page`: no earlier than it and every item of its kind above it
/// (specs/011-publishing-states research R1). The content check has refused loops and hierarchies
/// deeper than [`MAX_PAGE_LEVELS`], so the walk ends.
pub(crate) fn page_visibility(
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

/// From when visitors see `item`, one of a site with `pages`.
pub(crate) fn visible_from(
    pages: &BTreeMap<(ContentKind, &ContentPath), &Page>,
    item: &ContentItem,
) -> VisibleFrom {
    match item {
        ContentItem::Post(post) => VisibleFrom::of(post.details()),
        ContentItem::Page(page) => page_visibility(pages, page),
    }
}

/// The items' addresses, in item order.
type ItemAddresses = Vec<(ContentId, Option<Address>)>;

/// What has an address that the index stores: each listing of `types` that has one, then `items`
/// and `terms`, each with its address.
fn with_addresses(
    addresses: Addresses<'_>,
    items: ItemAddresses,
    terms: &[IndexedTerm],
    types: &ContentTypes,
) -> Vec<(Target, Option<Address>)> {
    let listings = types.kinds().filter_map(|kind| {
        addresses
            .listing(kind)
            .map(|address| (Target::Listing(kind), Some(address)))
    });
    let items = items
        .into_iter()
        .map(|(id, address)| (Target::Item(id), address));
    let terms = terms.iter().map(|term| {
        (
            Target::Term(term.term.id().clone()),
            Some(term.address.clone()),
        )
    });
    listings.chain(items).chain(terms).collect()
}

/// Stores each address of `targets`, and gives how many there are.
fn put_addresses(
    rebuild: &mut Digested<impl IndexRebuild>,
    targets: &[(Target, Option<Address>)],
) -> Result<u64, IndexError> {
    targets
        .iter()
        .filter_map(|(target, address)| address.as_ref().map(|address| (address, target)))
        .try_fold(0_u64, |count, (address, target)| {
            rebuild.put_address(address, target).map(|()| count + 1)
        })
}

/// What a rebuild built, and how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct Rebuilt {
    /// The build record committed.
    pub build: IndexBuild,
    /// The number of terms indexed.
    pub terms: u64,
    /// The number of addresses stored: of items, term archives, and listings
    /// (specs/014-permalinks-url-resolution research R10).
    pub addresses: u64,
    /// The number of redirects the site declares (specs/015-redirects).
    pub declared: u64,
    /// The number of addresses that redirect because what they named has another one now.
    pub automatic: u64,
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
    /// The working copy has uncommitted changes to the site's settings, policy, content, or extensions.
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
        addresses = tracing::field::Empty,
        redirects = tracing::field::Empty,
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
/// to `site.toml`, `policy/`, `content/`, or `extensions/`. The content is then checked as `whisper validate`
/// checks it, against `rules`, and authors checked when `policy` is given; only valid content is
/// written, every item of every kind with its body, its final HTML, and its terms, in identity order, then every
/// term with the numbers of items of each kind holding it, and committed whole. Opens span `whisper.index.rebuild`, and records `whisper.index.items` by kind and
/// `whisper.index.rebuild.duration` for each build.
///
/// # Errors
///
/// A [`RebuildError`]; whatever it is, the previous index is unchanged.
pub fn rebuild_index(
    repository: &impl SiteRepository,
    configurations: &impl ConfigurationFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    store: &impl IndexStore,
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
) -> Result<Rebuilt, RebuildError> {
    observed(metrics, || {
        let content = CommitContent::new(repository, ready(repository)?);
        let kept = kept_of(&content, configurations, formats.front_matter, rules);
        let source = (&content, Path::new(""), &content.commit);
        build(source, formats, store, metrics, rules, policy, kept)
    })
}

/// Builds the index of `store` from `content`, the content of a commit that the caller has found to
/// be verified, as [`rebuild_index`] builds it from the checked-out commit: without its conditions on
/// what is checked out and on the working copy, which is not read (specs/018-server-runtime
/// research R4).
///
/// # Errors
///
/// [`RebuildError::Invalid`], [`RebuildError::Git`], or [`RebuildError::Index`]; whatever it is, the
/// previous index is unchanged.
pub fn index_commit(
    content: &CommitContent<'_, impl SiteRepository>,
    configurations: &impl ConfigurationFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    store: &impl IndexStore,
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
) -> Result<Rebuilt, RebuildError> {
    observed(metrics, || {
        let kept = kept_of(content, configurations, formats.front_matter, rules);
        let source = (content, Path::new(""), &content.commit);
        build(source, formats, store, metrics, rules, policy, kept)
    })
}

/// Builds the index of `store` from the site in the folder `top` as [`index_commit`] builds it from a
/// commit with the same files and no history: only declared redirects are kept. The build record has
/// `commit`, which the folder has none of (specs/025-theme-runtime research R16).
///
/// # Errors
///
/// As [`index_commit`].
pub fn index_files(
    (files, top): (&impl ContentFiles, &Path),
    commit: &CommitId,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    store: &impl IndexStore,
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
) -> Result<Rebuilt, RebuildError> {
    observed(metrics, || {
        let kept = |present: &Present| Ok(declared_redirects(rules, present));
        let source = (files, top, commit);
        build(source, formats, store, metrics, rules, None, kept)
    })
}

/// What finds the redirects that the history of `content` keeps.
fn kept_of<R: SiteRepository>(
    content: &CommitContent<'_, R>,
    configurations: &impl ConfigurationFiles,
    front_matter: &impl FrontMatter,
    rules: SiteRules<'_>,
) -> impl FnOnce(&Present) -> Result<Kept, GitError> {
    move |present| {
        let (repository, commit) = (content.repository, &content.commit);
        kept_redirects(
            repository,
            configurations,
            front_matter,
            commit,
            rules,
            present,
        )
    }
}

/// Checks and writes the index of the site whose files are in the folder that `source` names, of the
/// commit it names. `kept` finds its redirects.
fn build(
    (files, top, commit): (&impl ContentFiles, &Path, &CommitId),
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    store: &impl IndexStore,
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
    kept: impl FnOnce(&Present) -> Result<Kept, GitError>,
) -> Result<Rebuilt, RebuildError> {
    let checked = check_content(files, formats, metrics, top, rules, policy);
    if let Some(invalid) = checked.invalid {
        return Err(RebuildError::Invalid(invalid));
    }
    let pages = pages_of(&checked.set);
    let addresses = Addresses::new(rules.permalinks, rules.types, rules.taxonomies, rules.zone);
    let items: ItemAddresses = checked
        .set
        .items()
        .map(|item| {
            let context = item_context(&pages, &checked.terms, item);
            (item.id(), addresses.item(item, &context))
        })
        .collect();
    let terms = indexed_terms(addresses, rules.taxonomies, &checked.terms);
    let targets = with_addresses(addresses, items, &terms, rules.types);
    let from = |id: &ContentId| {
        let item = checked.set.get(id);
        item.map_or(VisibleFrom::Never, |item| visible_from(&pages, item))
    };
    let front = rules.permalinks.front.as_ref();
    let front = front.filter(|front| from(&front.page()) != VisibleFrom::Never);
    let mut present: Present = targets
        .iter()
        .map(|(target, address)| (target.clone(), address.as_ref().map(Address::key)))
        .collect();
    // The listing of the posts is where the posts page is, and does not redirect from there. If either page
    // has a date, it does until then: the index does not know the moment.
    let always = |id: &ContentId| from(id) == VisibleFrom::Always;
    let posts = front
        .filter(|front| always(&front.page()))
        .and_then(FrontPage::posts)
        .filter(always);
    if let Some(at) = posts.and_then(|id| present.get(&Target::Item(id)).cloned()) {
        present.insert(Target::Listing(ContentKind::Post), at);
    }
    let kept = kept(&present)?;
    let mut rebuild = Digested::new(store.rebuild(rules.types)?);
    let addresses = targets
        .iter()
        .filter(|(target, _)| matches!(target, Target::Item(_)))
        .map(|(_, address)| address.as_ref());
    let listed: Vec<_> = checked
        .set
        .items()
        .zip(addresses)
        .map(|(item, address)| (item.id(), (visible_from(&pages, item), address)))
        .collect();
    let home = Address::home();
    let linked = with_front(listed.iter().cloned().collect(), front, &home);
    // Without a search page, no words are read.
    let texts = Texts {
        types: rules.types,
        terms: &checked.terms,
    };
    let searched = rules.permalinks.search.as_ref();
    let mut vocabulary = searched.map(|_| Vocabulary::new(rules.language));
    let mut mistakes = wrong_in_patterns(formats.markup, rules.markup(), &checked.patterns);
    let mut media = Files::new(files, top, checked.media.clone(), formats.markup);
    for (item, (id, (visible_from, address))) in checked.set.items().zip(&listed) {
        let mut media = Referenced::of(&mut media, item, rules.types.get(item.kind()));
        let body = body(files, &checked.files, item)?;
        let site = (&linked, &checked.patterns);
        let content = final_content(formats.markup, rules, site, &mut media, id, &body);
        let content = content.map(|(content, wrong)| {
            mistakes += wrong;
            content
        });
        let words = vocabulary.as_mut().map(|vocabulary| {
            let text = content.as_ref().map(|content| content.content.text());
            texts.words(vocabulary, item, &text.unwrap_or_default())
        });
        let stored = content.map_or(Ok(()), |content| rebuild.put_content(id, &content));
        let item = IndexedItem {
            item: item.clone(),
            body,
            visible_from: *visible_from,
            terms: checked.terms.item_terms(id).to_vec(),
            address: address.cloned(),
            media: media.all()?,
        };
        stored.and_then(|()| rebuild.put(&item, words.as_ref()))?;
    }
    put_patterns_and_terms(&mut rebuild, &checked.patterns, &terms)?;
    let stored = put_addresses(&mut rebuild, &targets)?;
    for redirect in &kept.redirects {
        rebuild.put_redirect(redirect)?;
    }
    let build = build_record(commit.clone(), rules, &checked.set, &kept);
    let build = with_uses(build, &checked, mistakes, rules);
    Ok(Rebuilt {
        build: rebuild.commit(build)?,
        terms: number(terms.len()),
        addresses: stored,
        declared: number(rules.redirects.declared().len()),
        automatic: number(kept.automatic()),
        elapsed: Duration::ZERO,
    })
}

/// `linked`, with the page of `front` at `home`: whoever sees the front page sees it at the home address, and so does a
/// link to it.
fn with_front<'a>(
    mut linked: Linked<'a>,
    front: Option<&FrontPage>,
    home: &'a Address,
) -> Linked<'a> {
    if let Some((_, at)) = front.and_then(|front| linked.get_mut(&front.page())) {
        *at = Some(home);
    }
    linked
}

/// Runs `rebuild` in a span of its own with its outcome, and adds how long it took and, when it built
/// an index, its metrics.
fn observed(
    metrics: &impl Metrics,
    rebuild: impl FnOnce() -> Result<Rebuilt, RebuildError>,
) -> Result<Rebuilt, RebuildError> {
    let started = Instant::now();
    let span = rebuild_span();
    let result = span.in_scope(rebuild);
    span.record("outcome", outcome(result.as_ref().map(drop)));
    result.map(|rebuilt| {
        record_build(&span, &rebuilt.build);
        span.record("addresses", rebuilt.addresses);
        span.record("redirects", kept_count(&rebuilt));
        let elapsed = started.elapsed();
        record(metrics, &rebuilt.build, elapsed);
        Rebuilt { elapsed, ..rebuilt }
    })
}

/// How many redirects `rebuilt` stored: the declared and the automatic ones.
const fn kept_count(rebuilt: &Rebuilt) -> u64 {
    rebuilt.declared.saturating_add(rebuilt.automatic)
}

/// `count`, as reports give it.
fn number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// `build` with what `checked` uses and visitors get less of: components, of which `mistakes` are wrong, and
/// media of libraries.
fn with_uses(
    build: IndexBuild,
    checked: &CheckedContent,
    mistakes: usize,
    rules: SiteRules<'_>,
) -> IndexBuild {
    IndexBuild {
        not_shown: UsesNotShown {
            mistakes: number(mistakes),
            missing: number(checked.missing(rules.components)),
        },
        from_library: { files_by_source(&checked.from_library).into_iter() }
            .map(|(source, files)| (source.clone(), number(files.len())))
            .collect(),
        ..build
    }
}

/// The record of an index of `set` and `kept`, at `commit` with `rules`.
fn build_record(
    commit: CommitId,
    rules: SiteRules<'_>,
    set: &ContentSet,
    kept: &Kept,
) -> IndexBuild {
    // The items of each custom kind that has any: every item is of a kind `rules` declares.
    let custom = set
        .items()
        .filter_map(|item| match item.kind() {
            ContentKind::Custom(slug) => Some(slug),
            ContentKind::Post | ContentKind::Page => None,
        })
        .fold(BTreeMap::new(), |mut counts, slug| {
            *counts.entry(slug).or_insert(0_u64) += 1;
            counts
        });
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        commit,
        zone: rules.zone.clone(),
        posts: number(set.count(ContentKind::Post)),
        pages: number(set.count(ContentKind::Page)),
        taxonomies: rules.taxonomies.clone(),
        types: rules.types.clone(),
        custom,
        permalinks: rules.permalinks.clone(),
        language: rules.language.cloned(),
        redirects: rules.redirects.digest(rules.base),
        html: rules.html.digest(),
        components: rules.components.digest(),
        library: rules.library.digest(),
        from_library: BTreeMap::new(),
        not_shown: UsesNotShown::default(),
        former_page_bases: kept.page_bases.clone(),
        // The digest of nothing: the commit replaces it by that of what was put.
        digest: Fingerprint::of(b""),
    }
}

/// Every term of `terms`, taxonomy by taxonomy, with the numbers of items of each kind holding it
/// or a term below it, of any status.
fn indexed_terms(
    addresses: Addresses<'_>,
    taxonomies: &Taxonomies,
    terms: &TermSet,
) -> Vec<IndexedTerm> {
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
                address: addresses.term(term.id()),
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
    // What plugins offer is part of the index too, so an uncommitted one would make it differ.
    let watched = [
        SITE_CONFIGURATION_FILE,
        POLICY_DIRECTORY,
        CONTENT_DIRECTORY,
        EXTENSIONS_DIRECTORY,
    ];
    let watched = watched.into_iter();
    let watched: Vec<RepositoryPath> = watched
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
fn body(
    files: &impl ContentFiles,
    places: &BTreeMap<ContentId, PathBuf>,
    item: &ContentItem,
) -> Result<String, RebuildError> {
    let file = places.get(&item.id()).cloned().unwrap_or_default();
    let bytes = files
        .read(&file, READ_LIMIT)
        .map_err(|error| GitError::Damaged {
            reason: format!("{}: {error:?}", file.display()),
        })?;
    // The check has split these very bytes already: a commit's files cannot change.
    Ok(split(&bytes).map_or_default(|parts| parts.body.to_owned()))
}

/// Puts all `patterns` and `terms` into `rebuild`.
fn put_patterns_and_terms<R: IndexRebuild>(
    rebuild: &mut Digested<R>,
    patterns: &BTreeMap<PatternName, String>,
    terms: &[IndexedTerm],
) -> Result<(), IndexError> {
    let put = { patterns.iter() }.try_for_each(|(name, body)| rebuild.put_pattern(name, body));
    put.and_then(|()| terms.iter().try_for_each(|term| rebuild.put_term(term)))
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
