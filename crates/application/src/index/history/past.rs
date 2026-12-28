//! The site as an earlier commit has it, its files read only when they are needed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use domain::address::{Address, Addresses, InForce, Target};
use domain::configuration::{Fingerprint, SiteConfiguration};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentType, MAX_PAGE_LEVELS, Page,
    TaxonomySlug, Term, TermId, TermPath, TermSet, VisibleFrom,
};
use domain::repository::{BlobId, FileChange, RepositoryPath};
use jiff::Timestamp;

use super::Reader;
use crate::configuration::ConfigurationFiles;
use crate::content::{
    CONTENT_DIRECTORY, FrontMatter, SiteFile, SiteRules, inspect, item_context, site_file,
    term_file,
};
use crate::index::rebuild::page_visibility;
use crate::repository::{GitError, SiteRepository};

/// The pages of some hierarchical kinds, by kind and path.
type Pages<'a> = BTreeMap<(ContentKind, &'a ContentPath), &'a Page>;

/// What a content file holds.
#[derive(Debug)]
enum Held {
    /// The file was not read yet.
    Unread(BlobId),
    /// It was read and holds no valid item.
    Nothing,
    /// The item.
    Item(Box<ContentItem>),
}

/// The site as a commit has it; before the first commit, nothing.
#[derive(Debug, Default)]
pub(super) struct Past {
    settings: Option<SiteConfiguration>,
    /// Every file below the content folder.
    files: BTreeMap<RepositoryPath, BlobId>,
    /// The files that are items' under `settings`.
    items: BTreeMap<ContentId, Held>,
    /// The term files under `settings`.
    term_files: BTreeMap<TaxonomySlug, BlobId>,
    /// What the term files define, once they were read.
    definitions: Option<Vec<(TaxonomySlug, Vec<Term>)>>,
}

/// Whether a content file means the same under `a` and `b`.
fn read_alike(a: &SiteConfiguration, b: &SiteConfiguration) -> bool {
    a.taxonomies() == b.taxonomies() && a.content_types() == b.content_types()
}

/// Whether content that did not change has the same addresses under `a` and `b`.
fn addressed_alike(a: &SiteConfiguration, b: &SiteConfiguration) -> bool {
    read_alike(a, b)
        && a.time_zone() == b.time_zone()
        && a.permalinks() == b.permalinks()
        && a.base_address().path() == b.base_address().path()
}

/// `path` relative to the content folder, if it is below it.
fn in_content(path: &RepositoryPath) -> Option<&Path> {
    Path::new(path.as_str())
        .strip_prefix(CONTENT_DIRECTORY)
        .ok()
}

/// Whether every page above `page` is in `pages`, without a loop or more levels than a site may
/// have. Without one of them, its address was never known.
fn whole(pages: &Pages<'_>, page: &Page) -> bool {
    std::iter::successors(Some(page), |page| {
        page.parent()
            .and_then(|parent| pages.get(&(page.kind(), parent)).copied())
    })
    .take(MAX_PAGE_LEVELS)
    .any(|page| page.parent().is_none())
}

/// The addresses of a site with `settings`.
const fn addresses_of(settings: &SiteConfiguration) -> Addresses<'_> {
    Addresses::new(
        settings.permalinks(),
        settings.content_types(),
        settings.taxonomies(),
        settings.time_zone(),
    )
}

/// Whether visitors see what they see from `visible` on just before `time`.
fn before(visible: VisibleFrom, time: Timestamp) -> bool {
    match visible {
        VisibleFrom::Always => true,
        VisibleFrom::From(instant) => instant < time,
        VisibleFrom::Never => false,
    }
}

/// The `changed` items of `pages` and every page below one of them, in any order.
fn with_descendants(pages: &Pages<'_>, changed: Vec<ContentId>) -> Vec<ContentId> {
    let mut children: BTreeMap<(ContentKind, &ContentPath), Vec<&Page>> = BTreeMap::new();
    for page in pages.values() {
        if let Some(parent) = page.parent() {
            children
                .entry((page.kind(), parent))
                .or_default()
                .push(page);
        }
    }
    let mut found = BTreeSet::new();
    let mut pending = changed;
    while let Some(id) = pending.pop() {
        let below = children.get(&(id.kind(), id.path())).into_iter().flatten();
        let below: Vec<ContentId> = below
            .map(|page| ContentId::new(page.kind(), page.path().clone()))
            .collect();
        if found.insert(id) {
            pending.extend(below);
        }
    }
    found.into_iter().collect()
}

impl Past {
    /// The site with the `files` that a commit has, and its `settings`. Those of the `known` items need not be read.
    pub(super) fn of(
        files: &[FileChange],
        settings: Option<SiteConfiguration>,
        known: &BTreeMap<ContentId, ContentItem>,
    ) -> Self {
        let mut past = Self::default();
        past.apply(files, settings);
        for (id, held) in &mut past.items {
            if let Some(item) = known.get(id) {
                *held = Held::Item(Box::new(item.clone()));
            }
        }
        past
    }

    /// The site configuration of the last commit.
    pub(super) fn into_settings(self) -> Option<SiteConfiguration> {
        self.settings
    }

    /// The site configuration: the commit's, or the last one before it that can be read.
    pub(super) const fn settings(&self) -> Option<&SiteConfiguration> {
        self.settings.as_ref()
    }

    /// The item whose file is at `path`, under the settings.
    fn item_at(&self, path: &RepositoryPath) -> Option<ContentId> {
        match self.file_at(path) {
            Some(SiteFile::Item(id)) => Some(id),
            Some(SiteFile::Terms(_)) | None => None,
        }
    }

    /// What the file at `path` is under the settings.
    fn file_at(&self, path: &RepositoryPath) -> Option<SiteFile> {
        self.settings.as_ref().and_then(|settings| {
            in_content(path).and_then(|path| site_file(path, SiteRules::of(settings)))
        })
    }

    /// Reads the files of `ids` that were not read yet.
    fn read_items<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        ids: &[ContentId],
    ) -> Result<(), GitError> {
        let Some(settings) = &self.settings else {
            return Ok(());
        };
        let rules = SiteRules::of(settings);
        for id in ids {
            if let Some(held) = self.items.get_mut(id)
                && let Held::Unread(blob) = &*held
            {
                *held = reader
                    .bytes(blob)?
                    .and_then(|bytes| {
                        inspect(id, Path::new(""), &bytes, reader.front_matter, rules)
                            .ok()
                            .map(|(_, item, _, _)| Held::Item(Box::new(item)))
                    })
                    .unwrap_or(Held::Nothing);
            }
        }
        Ok(())
    }

    /// What the term files define, reading them when they were not read yet.
    fn read_terms<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
    ) -> Result<Vec<(TaxonomySlug, Vec<Term>)>, GitError> {
        if let Some(definitions) = &self.definitions {
            return Ok(definitions.clone());
        }
        let mut definitions = Vec::new();
        for (slug, blob) in &self.term_files {
            let taxonomy = self
                .settings
                .as_ref()
                .and_then(|settings| settings.taxonomies().get(slug));
            let bytes = reader.bytes(blob)?;
            let defined = taxonomy.zip(bytes).and_then(|(taxonomy, bytes)| {
                term_file(Path::new(""), &bytes, reader.front_matter, taxonomy).ok()
            });
            definitions.extend(defined.map(|defined| {
                let terms = defined.into_iter().map(|(term, _)| term).collect();
                (slug.clone(), terms)
            }));
        }
        self.definitions = Some(definitions.clone());
        Ok(definitions)
    }

    /// The item `id`, if its file was read and holds a valid one.
    fn item(&self, id: &ContentId) -> Option<&ContentItem> {
        match self.items.get(id) {
            Some(Held::Item(item)) => Some(item),
            _ => None,
        }
    }

    /// The pages of `kinds` whose files were read.
    fn pages(&self, kinds: &BTreeSet<ContentKind>) -> Pages<'_> {
        self.items
            .keys()
            .filter(|id| kinds.contains(&id.kind()))
            .filter_map(|id| match self.item(id) {
                Some(ContentItem::Page(page)) => Some(((page.kind(), page.path()), page)),
                _ => None,
            })
            .collect()
    }

    /// The items whose address may change with `changes`, when the settings stay: those whose file
    /// changed or goes, the pages below one of them, and, with the terms, every post, whose
    /// address may have a category's.
    fn may_leave<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        changes: &[FileChange],
        terms: bool,
    ) -> Result<Vec<ContentId>, GitError> {
        let edited: Vec<ContentId> = changes
            .iter()
            .filter(|change| change.was.is_some())
            .filter_map(|change| self.item_at(&change.path))
            .collect();
        let hierarchical = self.hierarchical(edited.iter().map(ContentId::kind));
        let all: Vec<ContentId> = self
            .items
            .keys()
            .filter(|id| hierarchical.contains(&id.kind()))
            .cloned()
            .collect();
        self.read_items(reader, &all)?;
        let mut leaving = if hierarchical.is_empty() {
            edited
        } else {
            with_descendants(&self.pages(&hierarchical), edited)
        };
        if terms {
            leaving.extend(
                self.items
                    .keys()
                    .filter(|id| id.kind() == ContentKind::Post)
                    .cloned(),
            );
        }
        Ok(leaving)
    }

    /// Those of `kinds` whose items are pages, which have an address below their parents'.
    fn hierarchical(&self, kinds: impl Iterator<Item = ContentKind>) -> BTreeSet<ContentKind> {
        kinds
            .filter(|kind| {
                self.settings
                    .as_ref()
                    .and_then(|settings| settings.content_types().get(*kind))
                    .is_some_and(ContentType::hierarchical)
            })
            .collect()
    }

    /// The addresses, from the top of the host, that may not be their holder's after the commit
    /// that makes `changes`, with the site configuration `next` if it changes it, at `time`:
    /// of the items that may leave theirs, where visitors could see them just before `time`, and of
    /// the archives and the listings those are in; and, when a term file or the settings
    /// change, of the archives of the terms defined, which visitors see without an item.
    pub(super) fn leaving<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        changes: &[FileChange],
        next: Option<&SiteConfiguration>,
        time: Timestamp,
    ) -> Result<Vec<(Target, Address)>, GitError> {
        let moved = self
            .settings
            .as_ref()
            .zip(next)
            .is_some_and(|(now, next)| !addressed_alike(now, next));
        let terms = changes
            .iter()
            .any(|change| matches!(self.file_at(&change.path), Some(SiteFile::Terms(_))));
        let ids: Vec<ContentId> = if moved {
            self.items.keys().cloned().collect()
        } else {
            self.may_leave(reader, changes, terms)?
        };
        // Whether visitors see the front page depends on every page above it, also on one that comes back.
        let named = self.settings.as_ref();
        let named = { named.and_then(|now| now.permalinks().front.as_ref()) }
            .map(|front| front.page().kind());
        let fronted = named.is_some_and(|kind| {
            {
                changes
                    .iter()
                    .filter_map(|change| self.item_at(&change.path))
            }
            .any(|id| id.kind() == kind)
        });
        if ids.is_empty() && !moved && !terms && !fronted {
            return Ok(Vec::new());
        }
        self.read_items(reader, &ids)?;
        let definitions = self.read_terms(reader)?;
        let front = self.front(reader, time)?;
        Ok(self.settings.as_ref().map_or_else(Vec::new, |settings| {
            let addresses = addresses_of(settings).at_front(front.as_ref());
            let mut found = self.seen(settings, addresses, &ids, definitions, moved || terms, time);
            // Visitors see these two whatever else there is.
            if moved || fronted {
                let front = front.iter().map(|front| Target::Item(front.page.clone()));
                found.extend(
                    front
                        .chain([Target::Listing(ContentKind::Post)])
                        .filter_map(|target| {
                            addresses.target(&target).map(|address| (target, address))
                        }),
                );
            }
            let host = settings.base_address();
            { found.into_iter() }
                .map(|(target, address)| (target, address.on_host(host)))
                .collect()
        }))
    }

    /// The front page that visitors saw just before `time`, if the settings name one.
    fn front<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        time: Timestamp,
    ) -> Result<Option<InForce>, GitError> {
        let named = { self.settings.as_ref() }.and_then(|now| now.permalinks().front.clone());
        let Some(named) = named else {
            return Ok(None);
        };
        let page = named.page();
        if self.page_seen(reader, &page, time)?.is_none() {
            return Ok(None);
        }
        let posts = match named.posts() {
            Some(posts) => self.page_seen(reader, &posts, time)?,
            None => None,
        };
        Ok(Some(InForce { page, posts }))
    }

    /// The own address of the page `id`, if visitors saw it just before `time`. Only it and the pages above
    /// it are read.
    fn page_seen<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        id: &ContentId,
        time: Timestamp,
    ) -> Result<Option<Address>, GitError> {
        let mut next = Some(id.clone());
        for _ in 0..MAX_PAGE_LEVELS {
            let Some(above) = next.take() else {
                break;
            };
            self.read_items(reader, std::slice::from_ref(&above))?;
            if let Some(ContentItem::Page(page)) = self.item(&above) {
                let parent = page.parent().cloned();
                next = parent.map(|parent| ContentId::new(above.kind(), parent));
            }
        }
        let pages = self.pages(&BTreeSet::from([id.kind()]));
        Ok(match self.item(id) {
            Some(item @ ContentItem::Page(page))
                if whole(&pages, page) && before(page_visibility(&pages, page), time) =>
            {
                let context = item_context(&pages, &TermSet::default(), item);
                let settings = self.settings.as_ref();
                settings.and_then(|settings| addresses_of(settings).item(item, &context))
            }
            _ => None,
        })
    }

    /// The addresses of `ids` that visitors could see just before `time` with `settings`, with those of the
    /// archives and listings they are in, and, when `defined`, of every term of `definitions`.
    fn seen(
        &self,
        settings: &SiteConfiguration,
        addresses: Addresses<'_>,
        ids: &[ContentId],
        definitions: Vec<(TaxonomySlug, Vec<Term>)>,
        defined: bool,
        time: Timestamp,
    ) -> Vec<(Target, Address)> {
        let items: Vec<&ContentItem> = ids.iter().filter_map(|id| self.item(id)).collect();
        let pages = self.pages(&self.hierarchical(items.iter().map(|item| item.kind())));
        let terms = TermSet::of(settings.taxonomies(), definitions, &items);
        let mut found = Vec::new();
        let mut archives: BTreeSet<TermId> = BTreeSet::new();
        let mut listings: BTreeSet<ContentKind> = BTreeSet::new();
        for item in items {
            let visible = match item {
                ContentItem::Post(post) => VisibleFrom::of(post.details()),
                ContentItem::Page(page) if whole(&pages, page) => page_visibility(&pages, page),
                ContentItem::Page(_) => VisibleFrom::Never,
            };
            if before(visible, time) {
                let id = item.id();
                listings.insert(id.kind());
                archives.extend(terms.item_terms(&id).iter().flat_map(|term| {
                    term.path().with_ancestors().map(|path| {
                        TermId::new(term.taxonomy().clone(), TermPath::of_ancestor(path))
                    })
                }));
                let address = addresses.item(item, &item_context(&pages, &terms, item));
                found.extend(address.map(|address| (Target::Item(id), address)));
            }
        }
        if defined {
            let of = settings.taxonomies().iter();
            let all = of.flat_map(|taxonomy| terms.terms(taxonomy.slug()));
            archives.extend(
                all.filter(|term| term.is_defined())
                    .map(|term| term.id().clone()),
            );
        }
        let shared = archives
            .into_iter()
            .map(Target::Term)
            .chain(listings.into_iter().map(Target::Listing))
            .filter_map(|target| addresses.target(&target).map(|address| (target, address)));
        found.extend(shared);
        found
    }

    /// Becomes the site after the commit that makes `changes`, with the site configuration `next`
    /// if it changes it, and gives the items it renames, each with what it becomes.
    pub(super) fn advance<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter>(
        &mut self,
        reader: &Reader<'_, R, F, M>,
        changes: &[FileChange],
        next: Option<SiteConfiguration>,
    ) -> Result<Vec<(ContentId, ContentId)>, GitError> {
        let removed: Vec<(ContentId, &BlobId)> = changes
            .iter()
            .filter(|change| change.is.is_none())
            .filter_map(|change| self.item_at(&change.path).zip(change.was.as_ref()))
            .collect();
        self.apply(changes, next);
        let added: Vec<(ContentId, &BlobId)> = changes
            .iter()
            .filter(|change| change.was.is_none())
            .filter_map(|change| self.item_at(&change.path).zip(change.is.as_ref()))
            .collect();
        if removed.is_empty() || added.is_empty() {
            return Ok(Vec::new());
        }
        let mut bodies: BTreeMap<Fingerprint, (Vec<ContentId>, Vec<ContentId>)> = BTreeMap::new();
        for (id, blob) in removed {
            if let Some(body) = reader.body(blob)? {
                bodies.entry(body).or_default().0.push(id);
            }
        }
        for (id, blob) in added {
            if let Some(body) = reader.body(blob)? {
                bodies.entry(body).or_default().1.push(id);
            }
        }
        Ok(bodies
            .into_values()
            .filter_map(|(mut from, mut to)| {
                let only = from.len() == 1 && to.len() == 1;
                from.pop().zip(to.pop()).filter(|_| only)
            })
            .collect())
    }

    /// Takes `changes` and the settings `next`, if they change.
    fn apply(&mut self, changes: &[FileChange], next: Option<SiteConfiguration>) {
        for change in changes {
            match &change.is {
                Some(blob) => self.files.insert(change.path.clone(), blob.clone()),
                None => self.files.remove(&change.path),
            };
        }
        let same = next.as_ref().is_none_or(|next| {
            self.settings
                .as_ref()
                .is_some_and(|now| read_alike(now, next))
        });
        self.settings = next.or_else(|| self.settings.take());
        if same {
            for change in changes {
                self.place(&change.path, change.is.clone());
            }
        } else {
            self.items.clear();
            self.term_files.clear();
            self.definitions = None;
            let files = std::mem::take(&mut self.files);
            for (path, blob) in &files {
                self.place(path, Some(blob.clone()));
            }
            self.files = files;
        }
    }

    /// Keeps that the file at `path` holds `blob`, or is gone, as the item or the terms it is.
    fn place(&mut self, path: &RepositoryPath, blob: Option<BlobId>) {
        match (self.file_at(path), blob) {
            (Some(SiteFile::Item(id)), Some(blob)) => {
                self.items.insert(id, Held::Unread(blob));
            }
            (Some(SiteFile::Item(id)), None) => {
                self.items.remove(&id);
            }
            (Some(SiteFile::Terms(taxonomy)), blob) => {
                self.definitions = None;
                match blob {
                    Some(blob) => self.term_files.insert(taxonomy.slug().clone(), blob),
                    None => self.term_files.remove(taxonomy.slug()),
                };
            }
            (None, _) => {}
        }
    }
}
