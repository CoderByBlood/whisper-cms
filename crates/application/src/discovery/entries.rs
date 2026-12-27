//! What a sitemap leads to: everything that visitors see, in one pass
//! (specs/038-sitemaps-discovery research R3).

use std::collections::{BTreeMap, BTreeSet};

use domain::address::{Address, Target};
use domain::configuration::{SiteConfiguration, SitemapSettings};
use domain::content::{
    ContentDate, ContentId, ContentKind, Sticky, TaxonomySlug, TermId, TermPath,
};
use domain::discovery::{Entry, EntryKind, Section};
use domain::policy::IdentityName;
use jiff::Timestamp;

use crate::index::{ContentIndex, IndexError, IndexedItem};
use crate::visibility::Visitors;

/// How many items are looked up at a time.
const WINDOW: u64 = 2_000;

/// An entry, and the item that it leads to if it leads to one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The entry.
    pub entry: Entry,
    /// The item.
    pub item: Option<ContentId>,
}

/// A pass over what visitors see.
pub struct Pass<'a, I> {
    visitors: Visitors<'a, I>,
    site: &'a SiteConfiguration,
    /// The items that have another place than among those of their kind: the front page and the posts page.
    placed: Vec<ContentId>,
    /// How many visible items each term has, with those of the terms below it.
    terms: BTreeMap<TaxonomySlug, BTreeMap<TermPath, u64>>,
    /// How many visible posts each author has.
    authors: BTreeMap<IdentityName, u64>,
    /// How many addresses were too long for a sitemap.
    pub too_long: u64,
}

impl<'a, I: ContentIndex> Pass<'a, I> {
    /// A pass over what `visitors` see of `site`.
    pub const fn new(visitors: Visitors<'a, I>, site: &'a SiteConfiguration) -> Self {
        Self {
            visitors,
            site,
            placed: Vec::new(),
            terms: BTreeMap::new(),
            authors: BTreeMap::new(),
            too_long: 0,
        }
    }

    const fn settings(&self) -> &'a SitemapSettings {
        self.site.sitemap()
    }

    /// Gives `take` each entry, but not what the site leaves out: the front page, the listings, the items
    /// of each kind, the terms of each taxonomy, and the authors. The same content gives the same entries
    /// in the same order.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`], and the errors of `take`.
    pub fn run(
        &mut self,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        self.front(take)?;
        let kinds: Vec<_> = self.visitors.index().build().types.kinds().collect();
        for kind in &kinds {
            self.listing(*kind, take)?;
        }
        for kind in &kinds {
            self.items(*kind, take)?;
        }
        self.terms(take)?;
        self.authors(take)
    }

    /// Gives `take` what is at `address`, of `kind`, unless its address is too long.
    fn give(
        &mut self,
        section: Section,
        (kind, items): (EntryKind, Option<u64>),
        address: &Address,
        item: Option<(ContentId, Option<Timestamp>)>,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let (item, changed) = item.unzip();
        let address = address.written(self.site.base_address());
        if let Ok(entry) = Entry::new(kind, address, changed.flatten()) {
            let entry = match items {
                Some(items) => entry.with_items(items),
                None => entry,
            };
            take(section, Found { entry, item })
        } else {
            self.too_long += 1;
            Ok(())
        }
    }

    /// The home address, with the page that is there or the latest posts.
    fn front(
        &mut self,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let mut item = None;
        if let Some(front) = self.visitors.front()? {
            let page = self.visitors.item(&front.page)?;
            item = page.map(|page| (page.item.id(), changed(&page)));
            self.placed.push(front.page);
            let build = self.visitors.index().build();
            let posts = build.permalinks.front.as_ref();
            let posts = posts.and_then(domain::address::FrontPage::posts);
            self.placed.extend(front.posts.and(posts));
        }
        let kind = (EntryKind::Front, None);
        self.give(Section::Site, kind, &Address::home(), item, take)
    }

    /// The listing of `kind`, if it has one that is not at the home address and visitors see it.
    fn listing(
        &mut self,
        kind: ContentKind,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let target = Target::Listing(kind);
        if self.settings().without_types.contains(&kind) {
            return Ok(());
        }
        let address = self.visitors.address_of(&target)?;
        let address = address.filter(|address| !address.segments().is_empty());
        if let Some(address) = address {
            let items = if self.has_parents(kind) {
                self.visitors.count(&target, kind)
            } else {
                self.count(kind)
            }?;
            let kind = (EntryKind::Listing(kind), Some(items));
            return self.give(Section::Site, kind, &address, None, take);
        }
        Ok(())
    }

    fn has_parents(&self, kind: ContentKind) -> bool {
        let types = &self.visitors.index().build().types;
        types.is_hierarchical(kind) == Some(true)
    }

    /// At most `limit` items of the dated `kind` from position `offset`, newest first.
    fn dated(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let moment = self.visitors.moment();
        let index = self.visitors.index();
        index.visible(moment, kind, Sticky::Any, offset, limit)
    }

    /// How many visible items the dated `kind` has, without having them all in memory.
    fn count(&self, kind: ContentKind) -> Result<u64, IndexError> {
        let there = |position| self.dated(kind, position, 1).map(|found| !found.is_empty());
        let (mut least, mut most) = (0, WINDOW);
        while there(most)? {
            (least, most) = (most + 1, most * 2);
        }
        while least < most {
            let middle = least.midpoint(most);
            if there(middle)? {
                least = middle + 1;
            } else {
                most = middle;
            }
        }
        Ok(least)
    }

    /// The items of `kind`: the oldest first, so that a new one changes only the last file, or each
    /// before those below it.
    fn items(
        &mut self,
        kind: ContentKind,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        if self.has_parents(kind) {
            let mut waiting = self.visitors.visible_children(kind, None)?;
            waiting.reverse();
            while let Some(id) = waiting.pop() {
                self.item(&id, take)?;
                let below = self.visitors.visible_children(kind, Some(id.path()))?;
                waiting.extend(below.into_iter().rev());
            }
            return Ok(());
        }
        let mut end = self.count(kind)?;
        while end > 0 {
            let start = end.saturating_sub(WINDOW);
            for id in self.dated(kind, start, end - start)?.iter().rev() {
                self.item(id, take)?;
            }
            end = start;
        }
        Ok(())
    }

    /// The item `id`, which counts for its terms and its author also when it is left out itself.
    fn item(
        &mut self,
        id: &ContentId,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let kind = id.kind();
        let item = self.visitors.item(id)?;
        let item = item.inspect(|item| self.count_in(item));
        let shown = !self.settings().without_types.contains(&kind) && !self.placed.contains(id);
        let item = item.filter(|_| shown);
        let changed = item.as_ref().and_then(changed);
        if let Some(address) = item.and_then(|item| item.address) {
            let (section, item) = (Section::Items(kind), Some((id.clone(), changed)));
            return self.give(section, (EntryKind::Item(kind), None), &address, item, take);
        }
        Ok(())
    }

    /// Counts `item` for its terms and those above them, each once, and a post for its author.
    fn count_in(&mut self, item: &IndexedItem) {
        let settings = self.settings();
        let wanted = item
            .terms
            .iter()
            .filter(|term| !settings.without_taxonomies.contains(term.taxonomy()));
        let terms: BTreeSet<(&TaxonomySlug, &str)> = wanted
            .flat_map(|term| {
                let paths = term.path().with_ancestors();
                paths.map(|path| (term.taxonomy(), path))
            })
            .collect();
        for (taxonomy, path) in terms {
            let counts = self.terms.entry(taxonomy.clone()).or_default();
            *counts.entry(TermPath::of_ancestor(path)).or_default() += 1;
        }
        if settings.authors && item.item.kind() == ContentKind::Post {
            let author = item.item.details().author.clone();
            *self.authors.entry(author).or_default() += 1;
        }
    }

    /// The archives of the terms that have a visible item.
    fn terms(
        &mut self,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        for (taxonomy, counts) in std::mem::take(&mut self.terms) {
            for (path, items) in counts {
                let term = Target::Term(TermId::new(taxonomy.clone(), path));
                let kind = (EntryKind::Term(taxonomy.clone()), Some(items));
                self.archive(Section::Terms(taxonomy.clone()), kind, &term, take)?;
            }
        }
        Ok(())
    }

    /// The archives of the authors who have a visible post.
    fn authors(
        &mut self,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        for (name, items) in std::mem::take(&mut self.authors) {
            let kind = ContentKind::Post;
            let author = Target::Author { kind, name };
            let kind = (EntryKind::Author, Some(items));
            self.archive(Section::Authors, kind, &author, take)?;
        }
        Ok(())
    }

    /// The archive `target`.
    fn archive(
        &mut self,
        section: Section,
        kind: (EntryKind, Option<u64>),
        target: &Target,
        take: &mut impl FnMut(Section, Found) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let address = self.visitors.address_now(target);
        address.and_then(|address| {
            address.map_or(Ok(()), |address| {
                self.give(section, kind, &address, None, take)
            })
        })
    }
}

/// When `item` was changed last: its update, or else its publication.
fn changed(item: &IndexedItem) -> Option<Timestamp> {
    let dates = &item.item.details().dates;
    dates.updated().or(dates.date()).map(ContentDate::instant)
}
