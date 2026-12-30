//! A reference model of automatic redirects (specs/015-redirects SC-004): every commit of a
//! history computed in full, then FR-001 to FR-005 applied as they are written.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexedItem};
use domain::address::{Address, AddressKey, FrontPage, InForce, RequestPath, Target};
use domain::configuration::{BaseAddress, SiteConfiguration};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentSet, MAX_PAGE_LEVELS, TaxonomySlug, Term, TermId,
    TermPath, TermSet, VisibleFrom,
};
use domain::redirect::Holder;
use domain::repository::CommitId;
use jiff::Timestamp;

use super::addressed_items;
use crate::content::with_sample_media;

/// A site as one commit of its history has it.
#[derive(Clone, Debug)]
pub struct PastSite {
    /// The commit.
    pub commit: CommitId,
    /// When it was made.
    pub time: Timestamp,
    /// Its site configuration.
    pub settings: SiteConfiguration,
    /// The terms each term file defines.
    pub definitions: Vec<(TaxonomySlug, Vec<Term>)>,
    /// Every content file: the item's identity, the item if the file is valid, and the body.
    pub files: Vec<(ContentId, Option<ContentItem>, String)>,
}

impl PastSite {
    /// The terms of `item`, and every term there is with it.
    fn terms_of(&self, item: &ContentItem) -> TermSet {
        let ids: Vec<ContentId> = self.files.iter().map(|(id, _, _)| id.clone()).collect();
        let others: Vec<ContentId> = ids.into_iter().filter(|id| *id != item.id()).collect();
        let (alone, _) = ContentSet::check(vec![item.clone()], &others, None);
        TermSet::check(self.settings.taxonomies(), self.definitions.clone(), &alone).0
    }

    /// From when visitors see `item`: when they see it and every item above it, all of which must
    /// be there, up to one without a parent.
    fn visible_from(&self, item: &ContentItem) -> VisibleFrom {
        let mut latest = VisibleFrom::of(item.details());
        let mut next = item.clone();
        for _ in 0..MAX_PAGE_LEVELS {
            let ContentItem::Page(page) = &next else {
                return latest;
            };
            let Some(parent) = page.parent() else {
                return latest;
            };
            let above = self
                .files
                .iter()
                .find(|(id, _, _)| id.kind() == page.kind() && id.path() == parent)
                .and_then(|(_, item, _)| item.clone());
            let Some(above) = above else {
                return VisibleFrom::Never;
            };
            latest = latest.later(VisibleFrom::of(above.details()));
            next = above;
        }
        VisibleFrom::Never
    }

    /// A build record with the settings, for its addresses.
    fn build(&self) -> IndexBuild {
        IndexBuild {
            schema_version: INDEX_SCHEMA_VERSION,
            program: application::index::PROGRAM.to_owned(),
            commit: self.commit.clone(),
            zone: self.settings.time_zone().clone(),
            posts: 0,
            pages: 0,
            taxonomies: self.settings.taxonomies().clone(),
            types: self.settings.content_types().clone(),
            custom: BTreeMap::new(),
            permalinks: self.settings.permalinks().clone(),
            redirects: self
                .settings
                .redirects()
                .digest(self.settings.base_address()),
            html: domain::html::PermittedHtml::built_in().digest(),
            components: domain::component::Components::NONE.digest(),
            library: domain::media::Library::NONE.digest(crate::content::sample_base()),
            authors: domain::configuration::Fingerprint::of(b"ana"),
            from_library: std::collections::BTreeMap::new(),
            not_shown: application::index::UsesNotShown::default(),
            language: None,
            former_page_bases: Vec::new(),
            line: 1,
            digest: domain::configuration::Fingerprint::of(b"index"),
        }
    }

    /// Every valid item, with its terms, address, and from when visitors see it.
    fn items(&self, build: &IndexBuild) -> Vec<IndexedItem> {
        let items: Vec<IndexedItem> = self
            .files
            .iter()
            .filter_map(|(_, item, body)| item.as_ref().map(|item| (item, body)))
            .map(|(item, body)| IndexedItem {
                item: item.clone(),
                body: body.clone(),
                visible_from: self.visible_from(item),
                terms: self.terms_of(item).item_terms(&item.id()).to_vec(),
                address: None,
                media: Vec::new(),
            })
            .map(with_sample_media)
            .collect();
        addressed_items(build, &items)
    }

    /// The terms the files define without a mistake.
    fn defined(&self) -> BTreeSet<TermId> {
        let (terms, _) = TermSet::check(
            self.settings.taxonomies(),
            self.definitions.clone(),
            &ContentSet::default(),
        );
        self.settings
            .taxonomies()
            .iter()
            .flat_map(|taxonomy| terms.terms(taxonomy.slug()))
            .map(|term| term.id().clone())
            .collect()
    }

    /// Everything that visitors see just before `moment`, with its address from the top of the
    /// host.
    fn seen_before(&self, moment: Timestamp) -> Vec<(Target, String)> {
        let build = self.build();
        let items = self.items(&build);
        let page = |id: &ContentId| {
            let page = items.iter().find(|item| item.item.id() == *id);
            let page = page.filter(|page| before(page.visible_from, moment));
            page.and_then(|page| page.address.clone())
        };
        let named = build.permalinks.front.as_ref();
        let front = named.filter(|named| page(&named.page()).is_some());
        let front = front.map(|named| InForce {
            page: named.page(),
            posts: named.posts().and_then(|posts| page(&posts)),
        });
        let addresses = build.addresses().at_front(front.as_ref());
        let posts = Target::Listing(ContentKind::Post);
        let home = front
            .iter()
            .map(|front| (Target::Item(front.page.clone()), Address::home()));
        let home: Vec<(Target, Address)> = home.collect();
        let mut seen: BTreeMap<Target, Option<Address>> = self
            .defined()
            .into_iter()
            .map(|term| (Target::Term(term.clone()), Some(addresses.term(&term))))
            .collect();
        // It is there also before the first post.
        seen.insert(posts, addresses.listing(ContentKind::Post));
        for indexed in items {
            if before(indexed.visible_from, moment) {
                let kind = indexed.item.kind();
                seen.insert(Target::Listing(kind), addresses.listing(kind));
                for term in with_above(&indexed.terms) {
                    seen.insert(Target::Term(term.clone()), Some(addresses.term(&term)));
                }
                seen.insert(Target::Item(indexed.item.id()), indexed.address);
            }
        }
        seen.into_iter()
            .filter_map(|(target, address)| address.map(|address| (target, address)))
            // The front page has its own address too, which led home.
            .chain(home)
            .map(|(target, address)| (target, on_host(&address, self.settings.base_address())))
            .collect()
    }

    /// Everything the site has, seen or not, with the key of its address, if it has one.
    #[must_use]
    pub fn present(&self) -> BTreeMap<Target, Option<AddressKey>> {
        let build = self.build();
        let addresses = build.addresses();
        let items = self.items(&build);
        // Where the listing of the posts is at every moment.
        let page = |id: ContentId| {
            let page = items.iter().find(|item| item.item.id() == id);
            let page = page.filter(|page| page.visible_from == VisibleFrom::Always);
            page.and_then(|page| page.address.clone())
        };
        let front = build.permalinks.front.as_ref();
        let front = front.filter(|front| page(front.page()).is_some());
        let posts = front.and_then(FrontPage::posts).and_then(page);
        let terms = self.defined().into_iter().chain(
            items
                .iter()
                .flat_map(|indexed| indexed.terms.iter().cloned()),
        );
        terms
            .map(|term| {
                let key = addresses.term(&term).key();
                (Target::Term(term), Some(key))
            })
            .chain(build.types.kinds().filter_map(|kind| {
                let posts = posts.clone().filter(|_| kind == ContentKind::Post);
                let listing = posts.or_else(|| addresses.listing(kind));
                listing.map(|listing| (Target::Listing(kind), Some(listing.key())))
            }))
            .chain(items.iter().map(|indexed| {
                let key = indexed.address.as_ref().map(Address::key);
                (Target::Item(indexed.item.id()), key)
            }))
            .collect()
    }
}

/// Whether visitors saw what they see from `visible` on just before `moment`.
fn before(visible: VisibleFrom, moment: Timestamp) -> bool {
    match visible {
        VisibleFrom::Always => true,
        VisibleFrom::From(instant) => instant < moment,
        VisibleFrom::Never => false,
    }
}

/// `terms` and every term above one of them.
fn with_above(terms: &[TermId]) -> BTreeSet<TermId> {
    terms
        .iter()
        .flat_map(|term| {
            std::iter::successors(Some(term.path().clone()), TermPath::parent)
                .map(|path| TermId::new(term.taxonomy().clone(), path))
        })
        .collect()
}

/// The path a browser asks for to get `address` of a site at `base`.
fn on_host(address: &Address, base: &BaseAddress) -> String {
    let origin = base.as_str().len() - base.path().len();
    address
        .written(base)
        .get(origin..)
        .unwrap_or_default()
        .to_owned()
}

/// The items that became others between `before` and `after`: a file removed and one added with the
/// same body, not empty, that no other file removed or added then has.
fn renamed(before: &PastSite, after: &PastSite) -> Vec<(ContentId, ContentId)> {
    let only_in = |these: &PastSite, those: &PastSite| -> Vec<(ContentId, String)> {
        these
            .files
            .iter()
            .filter(|(id, _, _)| !those.files.iter().any(|(other, _, _)| other == id))
            .map(|(id, _, body)| (id.clone(), body.clone()))
            .collect()
    };
    let removed = only_in(before, after);
    let added = only_in(after, before);
    let once = |files: &[(ContentId, String)], body: &str| {
        files.iter().filter(|(_, other)| other == body).count() == 1
    };
    removed
        .iter()
        .filter(|(_, body)| !body.is_empty() && once(&removed, body) && once(&added, body))
        .filter_map(|(from, body)| {
            added
                .iter()
                .find(|(_, other)| other == body)
                .map(|(to, _)| (from.clone(), to.clone()))
        })
        .collect()
}

/// The addresses that lead somewhere by themselves at the last site of `line`, whose sites are the
/// commits of a branch, oldest first: in the order of their keys, each with what had it and is
/// there now at another address, the last to leave it first.
///
/// For every two neighbouring commits, everything visitors saw just before the later one is
/// noted, whether or not it changed; an item keeps what was noted of it when it is renamed.
#[must_use]
pub fn former_reference(line: &[PastSite]) -> Vec<(Address, Vec<Holder>)> {
    let mut noted: BTreeMap<(Target, String), usize> = BTreeMap::new();
    for (place, (before, after)) in line.iter().zip(line.iter().skip(1)).enumerate() {
        for seen in before.seen_before(after.time) {
            noted.insert(seen, place + 1);
        }
        for (from, to) in renamed(before, after) {
            let from = Target::Item(from);
            let moved: Vec<(String, usize)> = noted
                .iter()
                .filter(|((target, _), _)| *target == from)
                .map(|((_, address), place)| (address.clone(), *place))
                .collect();
            noted.retain(|(target, _), _| *target != from);
            for (address, place) in moved {
                let last = noted
                    .entry((Target::Item(to.clone()), address))
                    .or_default();
                *last = place.max(*last);
            }
        }
    }
    let Some(now) = line.last() else {
        return Vec::new();
    };
    let present = now.present();
    let mut found: BTreeMap<AddressKey, (Address, BTreeMap<Target, usize>)> = BTreeMap::new();
    for ((target, path), place) in noted {
        let Ok(request) = RequestPath::parse(&path, now.settings.base_address()) else {
            continue;
        };
        let key = request.key();
        let elsewhere = present
            .get(&target)
            .is_some_and(|address| address.as_ref() != Some(&key));
        if elsewhere && !request.segments().is_empty() {
            let (_, holders) = found
                .entry(key)
                .or_insert_with(|| (request.address(), BTreeMap::new()));
            let last = holders.entry(target).or_default();
            *last = place.max(*last);
        }
    }
    found
        .into_values()
        .map(|(address, holders)| {
            let mut holders: Vec<(Target, usize)> = holders.into_iter().collect();
            holders.sort_by_key(|(_, place)| Reverse(*place));
            let holders = holders
                .into_iter()
                .filter_map(|(target, place)| {
                    line.get(place).map(|site| Holder {
                        target,
                        since: site.commit.clone(),
                    })
                })
                .collect();
            (address, holders)
        })
        .collect()
}
