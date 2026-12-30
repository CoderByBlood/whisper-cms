//! A reference model of address resolution (specs/014-permalinks-url-resolution SC-002): every
//! address a site's items, terms, and settings give, and the resolution of any request at any
//! moment, computed from the items themselves without the index, so a resolver over an index can
//! be compared with it. Its redirects follow FR-007 of specs/015-redirects.

mod former;

pub use former::{PastSite, former_reference};

use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, IndexedTerm,
};
use application::visibility::Visitors;
use domain::address::{
    Address, AddressContext, AddressKey, ArchiveDate, FrontPage, InForce, PageNumber, Paged,
    Permalinks, RequestPath, Resolution, Segment, Target,
};
use domain::configuration::{BaseAddress, TimeZoneName};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentType, ContentTypes, MAX_PAGE_LEVELS,
    TaxonomySlug, TermId, TermPath,
};
use domain::feed::{Feed, FeedOf};
use domain::redirect::{Declared, Destination, Holder, MAX_CHAIN, RedirectReason, StoredRedirect};
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::content::{
    GeneratedPost, SAMPLE_ZONE, generated_indexed_items, indexed_terms, sample_custom_items,
    sample_taxonomies, sample_types,
};

/// `items` with the address each has under `build`'s settings: a page's under its parents'
/// slugs, and a post's `{category}` its first category, the way the rebuild computes them.
#[must_use]
pub fn addressed_items(build: &IndexBuild, items: &[IndexedItem]) -> Vec<IndexedItem> {
    let addresses = build.addresses();
    let pages: BTreeMap<(ContentKind, &ContentPath), &ContentItem> = items
        .iter()
        .filter(|indexed| matches!(indexed.item, ContentItem::Page(_)))
        .map(|indexed| ((indexed.item.kind(), indexed.item.path()), &indexed.item))
        .collect();
    items
        .iter()
        .map(|indexed| {
            let context = AddressContext {
                ancestors: ancestors(&pages, &indexed.item),
                category: category(indexed),
            };
            indexed
                .clone()
                .with_address(addresses.item(&indexed.item, &context))
        })
        .collect()
}

/// The slugs of `item`'s parent pages, top first: no more than a site may have above a page, as
/// the parents of a past commit may loop.
fn ancestors(
    pages: &BTreeMap<(ContentKind, &ContentPath), &ContentItem>,
    item: &ContentItem,
) -> Vec<domain::content::Slug> {
    let parent = |item: &ContentItem| match item {
        ContentItem::Page(page) => page
            .parent()
            .and_then(|parent| pages.get(&(item.kind(), parent)).copied()),
        ContentItem::Post(_) => None,
    };
    let mut slugs: Vec<_> = std::iter::successors(parent(item), |page| parent(page))
        .take(MAX_PAGE_LEVELS)
        .map(|page| page.details().slug.clone())
        .collect();
    slugs.reverse();
    slugs
}

/// The category `indexed`'s addresses take: the term its first written category names, by path
/// or last slug, or the one category it holds when it lists none (the default category).
fn category(indexed: &IndexedItem) -> Option<TermPath> {
    let categories = TaxonomySlug::categories();
    let held: Vec<&TermPath> = indexed
        .terms
        .iter()
        .filter(|term| *term.taxonomy() == categories)
        .map(TermId::path)
        .collect();
    let written = indexed.item.details().terms.get(&categories);
    match written.first() {
        Some(first) => held
            .into_iter()
            .find(|path| *path == first || path.last() == first.as_str()),
        None => held.into_iter().next(),
    }
    .cloned()
}

/// A site as the reference model reads it: its build record, its items with their addresses, its
/// terms, and its redirects.
#[derive(Clone, Copy, Debug)]
pub struct Site<'a> {
    /// What the index is built from: the settings, types, taxonomies, and time zone.
    pub build: &'a IndexBuild,
    /// Every item, with its address.
    pub items: &'a [IndexedItem],
    /// Every term, with its address.
    pub terms: &'a [IndexedTerm],
    /// The redirects from each address.
    pub redirects: &'a [StoredRedirect],
}

impl Site<'_> {
    /// Every address the site stores, with what it names: each item's that has one, each term's
    /// archive, and each kind's listing.
    #[must_use]
    pub fn stored(&self) -> Vec<(Address, Target)> {
        let addresses = self.build.addresses();
        let items = self.items.iter().filter_map(|indexed| {
            indexed
                .address
                .clone()
                .map(|address| (address, Target::Item(indexed.item.id())))
        });
        let terms = self
            .terms
            .iter()
            .map(|term| (term.address.clone(), Target::Term(term.term.id().clone())));
        let listings = self.build.types.kinds().filter_map(|kind| {
            addresses
                .listing(kind)
                .map(|address| (address, Target::Listing(kind)))
        });
        items.chain(terms).chain(listings).collect()
    }

    /// The own address of the page `id`, if visitors see it at `moment`.
    fn page_seen(&self, id: &ContentId, moment: Timestamp) -> Option<Address> {
        let page = self.items.iter().find(|item| item.item.id() == *id);
        let page = page.filter(|page| page.visible_from.at(moment));
        page.and_then(|page| page.address.clone())
    }

    /// The front page at `moment`: the page that is named, with the address of the posts page, if visitors
    /// see them. Without the first, the second does not count (specs/032-default-theme FR-013).
    fn front(&self, moment: Timestamp) -> Option<InForce> {
        let named = self.build.permalinks.front.as_ref()?;
        self.page_seen(&named.page(), moment)?;
        let posts = named.posts();
        Some(InForce {
            page: named.page(),
            posts: posts.and_then(|id| self.page_seen(&id, moment)),
        })
    }

    /// Where a link to the file of the item `to`, followed by `suffix`, leads visitors at
    /// `moment` on a site at `base`: below the base address, to the item's address; `None` when
    /// visitors do not see the item, it has no address, or the site has no such item
    /// (specs/016-content-rendering SC-003).
    #[must_use]
    pub fn link_reference(
        &self,
        to: &ContentId,
        suffix: &str,
        base: &BaseAddress,
        moment: Timestamp,
    ) -> Option<String> {
        let item = self.items.iter().find(|item| item.item.id() == *to)?;
        let address = item
            .address
            .as_ref()
            .filter(|_| item.visible_from.at(moment))?;
        let front = self.front(moment).is_some_and(|front| front.page == *to);
        let home = Address::home();
        let address = if front { &home } else { address };
        // The whole address without its scheme and host.
        let whole = address.written(base);
        let path = whole.splitn(4, '/').nth(3).unwrap_or_default();
        Some(format!("/{path}{suffix}"))
    }

    /// What `request` names for visitors at `moment`, as [`Model::resolve`] says.
    #[must_use]
    pub fn resolve(&self, request: &RequestPath, moment: Timestamp) -> Resolution {
        Model::of(self).resolve(request, moment)
    }
}

/// A site and what has each address it stores, found once for all requests.
struct Model<'a> {
    site: &'a Site<'a>,
    stored: BTreeMap<AddressKey, Target>,
    redirects: BTreeMap<AddressKey, &'a StoredRedirect>,
    /// The declared redirects, each after the key of the address it leads from.
    declared: Vec<(AddressKey, &'a Declared)>,
}

impl<'a> Model<'a> {
    /// The model of `site`; what is stored first keeps an address.
    fn of(site: &'a Site<'a>) -> Self {
        let mut stored = BTreeMap::new();
        for (address, target) in site.stored() {
            stored.entry(address.key()).or_insert(target);
        }
        let redirects = site.redirects.iter();
        let declared = redirects.clone().filter_map(StoredRedirect::declared);
        let declared = declared.map(|redirect| (redirect.from().key(), redirect));
        Self {
            site,
            stored,
            redirects: redirects
                .map(|redirect| (redirect.address().key(), redirect))
                .collect(),
            declared: declared.collect(),
        }
    }

    /// What `request` names for visitors at `moment`, computed from the items, as FR-007 of
    /// specs/015-redirects orders it: what visitors see there; the redirect declared from it, or
    /// from the longest address above it with everything below; what had the address; or nothing.
    /// Declared redirects are followed to the last address, at most [`MAX_CHAIN`] of them.
    ///
    /// The feed of a page is where the page is, also when a redirect leads to the page
    /// (specs/031-feeds research R1).
    fn resolve(&self, request: &RequestPath, moment: Timestamp) -> Resolution {
        let (mut last, followed) = (request.clone(), self.resolve_page(request, moment));
        let mut for_good = true;
        // Where redirects lead when nothing is there: perhaps to a feed.
        if let Resolution::Redirect {
            to: Destination::Site { address, slash },
            target: None,
            permanent,
            ..
        } = &followed
        {
            last = RequestPath::of(address, *slash);
            for_good = *permanent;
        } else if followed != Resolution::NotFound {
            return followed;
        }
        let there = followed != Resolution::NotFound;
        // The feed of the posts is at the top, whatever is at the home address.
        let posts = Paged {
            target: FeedOf::Posts.page(),
            page: PageNumber::FIRST,
        };
        let split = self.site.build.permalinks.feeds.as_ref();
        let Some((page, format, _)) = split.and_then(|base| last.split_feed(base)) else {
            return followed;
        };
        let (paged, permanent, reason) = match self.resolve_page(&page, moment) {
            _ if page.address() == Address::home() => {
                (Some(posts), true, RedirectReason::Canonical)
            }
            Resolution::Found { target, .. } => (Some(target), true, RedirectReason::Canonical),
            Resolution::Redirect {
                target,
                permanent,
                reason,
                ..
            } => (target, permanent, reason),
            // The model has no files for crawlers.
            Resolution::File(_) | Resolution::NotFound => (None, true, RedirectReason::Canonical),
        };
        let of = paged
            .filter(|paged| paged.page == PageNumber::FIRST)
            .and_then(|paged| FeedOf::of(&paged.target));
        let target = of.map(|of| Target::Feed(Feed { of, format }));
        let address = target
            .as_ref()
            .and_then(|target| self.site.build.addresses().target(target));
        match target.zip(address) {
            None => followed,
            Some((target, address)) => {
                let target = Paged {
                    target,
                    page: PageNumber::FIRST,
                };
                if !there && reason == RedirectReason::Canonical && last.is_written_as(&address) {
                    return Resolution::Found { target, address };
                }
                Resolution::Redirect {
                    to: Destination::site(address),
                    target: Some(target),
                    permanent: permanent && for_good,
                    reason: if there {
                        RedirectReason::Declared
                    } else {
                        reason
                    },
                }
            }
        }
    }

    /// As [`Self::resolve`], without feeds.
    fn resolve_page(&self, request: &RequestPath, moment: Timestamp) -> Resolution {
        let mut request = request.clone();
        let mut followed: Vec<(Destination, bool)> = Vec::new();
        while followed.len() <= MAX_CHAIN {
            let seen = self.seen(&request, moment);
            let declared = self.declared(&request).filter(|_| seen.is_none());
            if let Some(redirect) = declared {
                let to = redirect.destination(&request.address(), request.ends_in_slash());
                followed.push((to.clone(), redirect.permanent()));
                if let Destination::Site { address, slash } = to {
                    request = RequestPath::of(&address, slash);
                    continue;
                }
            }
            let automatic = seen.is_none();
            let found = match seen {
                Some(seen) => Some(seen),
                None if declared.is_some() => None,
                None => self.former(&request, moment),
            };
            let for_good = followed.iter().all(|(_, permanent)| *permanent);
            let last = followed.pop().map(|(to, _)| to);
            return match (found, last) {
                (Some((target, address)), Some(_)) => Resolution::Redirect {
                    to: Destination::site(address),
                    target: Some(target),
                    permanent: for_good,
                    reason: RedirectReason::Declared,
                },
                (None, Some(to)) => Resolution::Redirect {
                    to,
                    target: None,
                    permanent: for_good,
                    reason: RedirectReason::Declared,
                },
                (Some((target, address)), None) if automatic => Resolution::Redirect {
                    to: Destination::site(address),
                    target: Some(target),
                    permanent: true,
                    reason: RedirectReason::Automatic,
                },
                (Some((target, address)), None) if request.is_written_as(&address) => {
                    Resolution::Found { target, address }
                }
                (Some((target, address)), None) => Resolution::canonical(target, address),
                (None, None) => Resolution::NotFound,
            };
        }
        Resolution::NotFound
    }

    /// What visitors see at `request` at `moment`, and its canonical address: a trailing numbered
    /// page split off, the rest looked up among the stored addresses or read as the shape of an
    /// archive, and found while it holds what visitors see.
    fn seen(&self, request: &RequestPath, moment: Timestamp) -> Option<(Paged, Address)> {
        let (rest, page) = request
            .clone()
            .split_page(&self.site.build.permalinks.page_base);
        let page = page.unwrap_or(PageNumber::FIRST);
        self.page(self.named(&rest, page, moment)?, page, moment)
    }

    /// What has page `page` of the address of `request` at `moment`. Only the first page of the home address
    /// is the front page's.
    fn named(&self, request: &RequestPath, page: PageNumber, moment: Timestamp) -> Option<Target> {
        if request.segments().is_empty()
            && page == PageNumber::FIRST
            && let Some(front) = self.site.front(moment)
        {
            return Some(Target::Item(front.page));
        }
        self.stored
            .get(&request.key())
            .cloned()
            .or_else(|| self.site.build.addresses().shape(request.segments()))
    }

    /// Page `page` of `target` and its address, if visitors see it at `moment`.
    fn page(
        &self,
        target: Target,
        page: PageNumber,
        moment: Timestamp,
    ) -> Option<(Paged, Address)> {
        // While the posts page counts, the listing of the posts stands in its place.
        let front = self.site.front(moment);
        let named = self.site.build.permalinks.front.as_ref();
        let posts = named.and_then(FrontPage::posts).map(Target::Item);
        let listed =
            front.is_some_and(|front| front.posts.is_some()) && posts.as_ref() == Some(&target);
        let target = if listed {
            Target::Listing(ContentKind::Post)
        } else {
            target
        };
        self.canonical(&target, page, moment)
            .map(|address| (Paged { target, page }, address))
    }

    /// The declared redirect that applies to `request`: of those that cover it, the one from the
    /// longest address.
    fn declared(&self, request: &RequestPath) -> Option<&Declared> {
        let key = request.key();
        self.declared
            .iter()
            .filter(|(from, redirect)| *from == key || (redirect.below() && key.is_below(from)))
            .map(|(_, redirect)| *redirect)
            .max_by_key(|redirect| redirect.from().segments().len())
    }

    /// What visitors see at `moment` of what `request`, or the address it is a numbered page of,
    /// used to name; or of the archive it is a numbered page of with a former page base.
    fn former(&self, request: &RequestPath, moment: Timestamp) -> Option<(Paged, Address)> {
        let held = |request: &RequestPath, page| {
            self.redirects
                .get(&request.key())
                .into_iter()
                .flat_map(|redirect| redirect.holders())
                .find_map(|holder| self.page(holder.target.clone(), page, moment))
        };
        let present = [self.site.build.permalinks.page_base.clone()];
        let bases = present.iter().chain(&self.site.build.former_page_bases);
        held(request, PageNumber::FIRST).or_else(|| {
            bases
                .filter_map(|base| match request.clone().split_page(base) {
                    (rest, Some(page)) => Some((rest, page)),
                    _ => None,
                })
                .find_map(|(rest, page)| {
                    self.named(&rest, page, moment)
                        .filter(|target| !matches!(target, Target::Item(_)))
                        .and_then(|target| self.page(target, page, moment))
                        .or_else(|| held(&rest, page))
                })
        })
    }

    /// The canonical address of `target`'s page `page` if visitors see it at `moment`: an item
    /// visible then, on its first page only; any other target while it holds a visible item at
    /// the page's first position, or a defined term's archive on its first page.
    fn canonical(&self, target: &Target, page: PageNumber, moment: Timestamp) -> Option<Address> {
        let front = self.site.front(moment);
        let addresses = self.site.build.addresses().at_front(front.as_ref());
        let offset = page.offset(self.site.build.permalinks.per_page.get());
        let first = page == PageNumber::FIRST;
        let visible = |kind: ContentKind| {
            self.site.items.iter().filter(move |indexed| {
                indexed.item.kind() == kind && indexed.visible_from.at(moment)
            })
        };
        let dated = |kind: ContentKind| {
            visible(kind).filter(|indexed| matches!(indexed.item, ContentItem::Post(_)))
        };
        let beyond = |count: usize| u64::try_from(count).unwrap_or(u64::MAX) > offset;
        let holds = match target {
            Target::Item(id) => {
                let own = self.site.page_seen(id, moment).filter(|_| first);
                return own.map(|own| addresses.target(target).unwrap_or(own));
            }
            // It is there also before the first post.
            Target::Listing(ContentKind::Post) if first => true,
            Target::Term(id) => {
                let defined = self
                    .site
                    .terms
                    .iter()
                    .any(|term| term.term.id() == id && term.term.is_defined());
                let kinds = self
                    .site
                    .build
                    .taxonomies
                    .get(id.taxonomy())
                    .map_or_else(BTreeSet::new, |taxonomy| taxonomy.kinds().clone());
                (first && defined)
                    || kinds.into_iter().any(|kind| {
                        beyond(
                            visible(kind)
                                .filter(|indexed| holds_term(indexed, id))
                                .count(),
                        )
                    })
            }
            Target::Listing(kind) => beyond(visible(*kind).count()),
            // Feeds are looked up through their pages, never here.
            Target::Search | Target::Feed(_) => true,
            Target::Date { kind, date } => {
                let (from, until) = date.range(&self.site.build.zone);
                beyond(
                    dated(*kind)
                        .filter(|indexed| {
                            indexed
                                .visible_from
                                .instant()
                                .is_some_and(|instant| from <= instant && instant < until)
                        })
                        .count(),
                )
            }
            Target::Author { kind, name } => beyond(
                dated(*kind)
                    .filter(|indexed| indexed.item.details().author == *name)
                    .count(),
            ),
        };
        holds
            .then(|| addresses.target(target))
            .flatten()
            .map(|address| addresses.paged(address, page))
    }
}

/// Whether `indexed` holds `term` or a term below it.
fn holds_term(indexed: &IndexedItem, term: &TermId) -> bool {
    indexed.terms.iter().any(|held| {
        held.taxonomy() == term.taxonomy()
            && std::iter::successors(Some(held.path().clone()), TermPath::parent)
                .any(|path| path == *term.path())
    })
}

/// Requests worth asking `site` about, written under `base`: each stored address, written canonically, in
/// capitals, without its trailing `/`, with `page/1/` to `page/3/`, also with each former page base, with
/// `below`, and with the endings of feeds; each address with a redirect, likewise; each date archive of an
/// item's date and each author archive, likewise; and malformed requests.
#[must_use]
pub fn requests(site: &Site<'_>, base: &BaseAddress) -> Vec<String> {
    let addresses = site.build.addresses();
    let zone = jiff::tz::TimeZone::get(site.build.zone.as_str()).unwrap_or(jiff::tz::TimeZone::UTC);
    let archives = site.items.iter().flat_map(|indexed| {
        let kind = indexed.item.kind();
        let date = indexed
            .item
            .details()
            .dates
            .date()
            .map(|date| date.instant().to_zoned_datetime(zone.clone()).date());
        let dates = date.into_iter().flat_map(|date| {
            [
                ArchiveDate::new(date.year(), None, None),
                ArchiveDate::new(date.year(), Some(date.month()), None),
                ArchiveDate::new(date.year(), Some(date.month()), Some(date.day())),
            ]
            .into_iter()
            .flatten()
        });
        dates
            .map(move |date| Target::Date { kind, date })
            .chain([Target::Author {
                kind,
                name: indexed.item.details().author.clone(),
            }])
            .collect::<Vec<_>>()
    });
    let named: BTreeSet<Address> = site
        .stored()
        .into_iter()
        .map(|(address, _)| address)
        .chain(
            site.redirects
                .iter()
                .map(|redirect| redirect.address().clone()),
        )
        .chain(archives.filter_map(|target| addresses.target(&target)))
        .chain(addresses.target(&Target::Search))
        .collect();
    let page_bases: Vec<&Segment> = std::iter::once(&site.build.permalinks.page_base)
        .chain(&site.build.former_page_bases)
        .collect();
    named
        .iter()
        .flat_map(|address| {
            let written = address.written(base);
            let pages: Vec<String> = page_bases
                .iter()
                .flat_map(|base| (1..=3).map(|page| format!("{written}{}/{page}/", base.as_str())))
                .chain([format!("{written}below")])
                .chain(
                    ["feed/", "feed/atom/", "Feed/rss2", "feed/page/2/"]
                        .map(|feed| format!("{written}{feed}")),
                )
                .collect();
            [
                written.clone(),
                written.to_uppercase(),
                written.trim_end_matches('/').to_owned(),
            ]
            .into_iter()
            .chain(pages)
            .collect::<Vec<_>>()
        })
        .chain(
            ["../", "a//b/", "a%2Fb/", "%ZZ/", "a/%00/"]
                .into_iter()
                .map(|bad| format!("{}{bad}", base.path())),
        )
        .collect()
}

/// Moments worth asking at: the earliest and latest instants, and at most `at_most` of the items'
/// visible-from instants, evenly spread, each with the nanosecond before it.
#[must_use]
pub fn moments(items: &[IndexedItem], at_most: usize) -> Vec<Timestamp> {
    let nanosecond = jiff::SignedDuration::from_nanos(1);
    let instants: Vec<Timestamp> = items
        .iter()
        .filter_map(|indexed| indexed.visible_from.instant())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let step = instants.len() / at_most.max(1) + 1;
    instants
        .into_iter()
        .step_by(step)
        .flat_map(|instant| [Some(instant), instant.checked_sub(nanosecond).ok()])
        .flatten()
        .chain([Timestamp::MIN, Timestamp::MAX])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Whether `index`, built from `site`, resolves every one of [`requests`] at every one of
/// `moments` as the model does; the first difference otherwise. A request that cannot be parsed
/// never reaches the index, and names nothing.
///
/// # Errors
///
/// The first request answered otherwise, or a failing index.
pub fn resolves_as_model(
    index: &impl ContentIndex,
    site: &Site<'_>,
    base: &BaseAddress,
    moments: &[Timestamp],
) -> Result<(), String> {
    let parsed: Vec<(String, RequestPath)> = requests(site, base)
        .into_iter()
        .filter_map(|text| {
            RequestPath::parse(&text, base)
                .ok()
                .map(|request| (text, request))
        })
        .collect();
    let model = Model::of(site);
    moments.iter().try_for_each(|moment| {
        let visitors = Visitors::new(index, *moment);
        parsed.iter().try_for_each(|(text, request)| {
            let expected = Ok(model.resolve(request, *moment));
            let found = visitors.resolve(request);
            if found == expected {
                Ok(())
            } else {
                Err(format!(
                    "`{text}` at {moment}: resolved as {found:?}, the model says {expected:?}"
                ))
            }
        })
    })
}

/// A site to resolve against, under `permalinks`: the items `posts` generates with the sample
/// items, and the sample custom items, each with its address; their terms, each with its archive's
/// address; and the build record, of the sample types and taxonomies, in the sample time zone.
#[must_use]
pub fn generated_site(
    permalinks: Permalinks,
    posts: &[GeneratedPost],
) -> (IndexBuild, Vec<IndexedItem>, Vec<IndexedTerm>) {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([3; 20]),
        zone: TimeZoneName::parse(SAMPLE_ZONE)
            .ok()
            .unwrap_or_else(TimeZoneName::utc),
        posts: 0,
        pages: 0,
        taxonomies: sample_taxonomies(),
        types: addressable_types(),
        custom: BTreeMap::new(),
        permalinks,
        redirects: crate::content::default_redirects().digest(crate::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(crate::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Segment::new("seite").into_iter().collect(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    // The generated items include the sample items.
    let items = [generated_indexed_items(posts), sample_custom_items()].concat();
    let items = addressed_items(&build, &items);
    let addresses = build.addresses();
    let terms = indexed_terms(&items)
        .into_iter()
        .map(|term| IndexedTerm {
            address: addresses.term(term.term.id()),
            ..term
        })
        .collect();
    (build, items, terms)
}

/// Redirects for a site that stores the addresses `stored`, hidden items' included: each address
/// below `/was/` used to name what has it now; `/shared/` named the first twenty in turn; and of
/// the declared ones, `/all/` covers everything below it, `/chain/` leads to another,
/// `/chain/elsewhere/` to another site for now, and `/lost/` nowhere, and the first term's former
/// address is also declared.
///
/// # Panics
///
/// Never: the redirects are valid.
#[must_use]
#[expect(clippy::unwrap_used, reason = "the redirects are valid")]
pub fn generated_redirects(stored: &[(Address, Target)]) -> Vec<StoredRedirect> {
    let since = CommitId::from_bytes([4; 20]);
    let holder = |target: &Target| Holder {
        target: target.clone(),
        since: since.clone(),
    };
    let base = crate::content::sample_base();
    let declared = |from: Address, to: &str, permanent, below| {
        let to = Destination::parse(to, base).unwrap();
        Declared::new(from, to, permanent, below).unwrap()
    };
    let at = |from: &str| Declared::source(from, base).unwrap();
    let mut both = true;
    let former = stored.iter().map(|(address, target)| {
        let was = Address::new(
            std::iter::once("was").chain(address.segments().iter().map(String::as_str)),
        )
        .unwrap();
        let beside = matches!(target, Target::Term(_)) && std::mem::take(&mut both);
        let beside = beside.then(|| declared(was.clone(), "/", false, false));
        StoredRedirect::new(was, beside, vec![holder(target)]).unwrap()
    });
    let first = stored.iter().take(20).map(|(_, target)| holder(target));
    let shared = StoredRedirect::new(at("/shared/"), None, first.collect()).unwrap();
    let declared = [
        ("/all/", "/", true, true),
        ("/all/was/", "/lost/", false, true),
        ("/chain/", "/all/shared/", true, false),
        ("/chain/elsewhere/", "https://example.net/", false, false),
        ("/lost/", "/nothing/there", true, false),
        ("/first/", "/chain/", true, false),
    ]
    .map(|(from, to, permanent, below)| {
        let redirect = declared(at(from), to, permanent, below);
        StoredRedirect::new(at(from), Some(redirect), Vec::new()).unwrap()
    });
    former.chain([shared]).chain(declared).collect()
}

/// The sample types, the hierarchical `docs` given the base `handbook`, so its listing is not
/// the address of the sample page `docs`: types a site of the sample items may declare without
/// an address collision.
#[must_use]
pub fn addressable_types() -> ContentTypes {
    let handbook = Segment::new("handbook").ok();
    sample_types()
        .declared()
        .map(|declared| {
            let base = handbook.clone().filter(|_| declared.hierarchical());
            declared.clone().with_address(base, None)
        })
        .collect::<Result<Vec<ContentType>, _>>()
        .and_then(ContentTypes::new)
        .unwrap_or_default()
}

/// Writes `site` into `store` through its rebuild port: every item, term, stored address, and
/// redirect, then the build record.
///
/// # Errors
///
/// The store's error.
pub fn store_site(store: &impl IndexStore, site: &Site<'_>) -> Result<(), IndexError> {
    store.rebuild(&site.build.types).and_then(|mut rebuild| {
        site.items
            .iter()
            .try_for_each(|item| rebuild.put(item, None))
            .and_then(|()| {
                site.terms
                    .iter()
                    .try_for_each(|term| rebuild.put_term(term))
            })
            .and_then(|()| {
                site.stored()
                    .iter()
                    .try_for_each(|(address, target)| rebuild.put_address(address, target))
            })
            .and_then(|()| {
                site.redirects
                    .iter()
                    .try_for_each(|redirect| rebuild.put_redirect(redirect))
            })
            .and_then(|()| rebuild.commit(site.build))
    })
}
