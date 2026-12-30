//! What the records of a site are made from, for a rebuild and an update alike
//! (specs/039-live-content-updates research R1).

use std::collections::BTreeMap;
use std::path::Path;

use domain::address::{Address, Addresses, FrontPage, Target};
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentTypes, PatternName, Taxonomies, Term, TermSet,
    VisibleFrom,
};
use domain::media::LibraryName;
use domain::search::Vocabulary;

use super::digest::{MadeOf, facts, shown};
use super::media::{Files, Referenced};
use super::ports::{IndexBuild, IndexedItem, IndexedTerm, UsesNotShown};
use super::rebuild::{RebuildError, number, visible_from};
use super::redirects::Present;
use super::rendered::{Linked, final_content};
use super::states::{Asked, ItemState, Used};
use super::words::{TermNames, Texts};
use crate::components::wrong_in_patterns;
use crate::content::{CheckedContent, ContentFiles, SiteRules, item_context, pages_of};
use crate::markup::ContentMarkup;
use crate::media::PictureReader;

/// An item with from when visitors see it, and its address.
pub(super) type Placed<'a> = (&'a ContentItem, VisibleFrom, Option<&'a Address>);

/// Everything about the records of a site that needs no HTML.
pub(super) struct Prepared<'a> {
    rules: SiteRules<'a>,
    checked: &'a CheckedContent,
    /// For each item, in their order, from when visitors see it, and its address.
    places: Vec<(VisibleFrom, Option<Address>)>,
    /// Every term, with how many items have it.
    pub(super) terms: Vec<IndexedTerm>,
    names: TermNames<'a>,
    /// What has an address that the index stores.
    pub(super) targets: Vec<(Target, Option<Address>)>,
    /// Where everything is now, for the redirects.
    pub(super) present: Present,
    /// The front page, if visitors see it at some moment.
    front: Option<&'a FrontPage>,
    home: Address,
    /// What each file that was read uses of plugins, by its path.
    used: BTreeMap<String, Used>,
}

/// What has an address that the index stores: each listing of `types` that has one, then `items`
/// and `terms`, each with its address.
fn with_addresses(
    addresses: Addresses<'_>,
    items: impl Iterator<Item = (ContentId, Option<Address>)>,
    terms: &[IndexedTerm],
    types: &ContentTypes,
) -> Vec<(Target, Option<Address>)> {
    let listings = types.kinds().filter_map(|kind| {
        addresses
            .listing(kind)
            .map(|address| (Target::Listing(kind), Some(address)))
    });
    let items = items.map(|(id, address)| (Target::Item(id), address));
    let terms = terms.iter().map(|term| {
        (
            Target::Term(term.term.id().clone()),
            Some(term.address.clone()),
        )
    });
    listings.chain(items).chain(terms).collect()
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

impl<'a> Prepared<'a> {
    /// The site with `rules` that was `checked` and is valid.
    pub(super) fn new(rules: SiteRules<'a>, checked: &'a CheckedContent) -> Self {
        let pages = pages_of(&checked.set);
        let addresses = Addresses::new(rules.permalinks, rules.types, rules.taxonomies, rules.zone);
        let places: Vec<_> = { checked.set.items() }
            .map(|item| {
                let context = item_context(&pages, &checked.terms, item);
                (visible_from(&pages, item), addresses.item(item, &context))
            })
            .collect();
        let terms = indexed_terms(addresses, rules.taxonomies, &checked.terms);
        let all = { rules.taxonomies.iter() }.flat_map(|one| checked.terms.terms(one.slug()));
        let names = TermNames::new(&checked.terms, all.map(Term::id));
        let ids = checked.set.items().map(ContentItem::id);
        let items = ids.zip(places.iter().map(|(_, address)| address.clone()));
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
        Self {
            rules,
            checked,
            places,
            terms,
            names,
            targets,
            present,
            front,
            home: Address::home(),
            used: used_by_file(checked, rules),
        }
    }

    /// Its items, in their order.
    pub(super) fn items(&'a self) -> impl Iterator<Item = Placed<'a>> {
        let places = self.places.iter();
        let items = self.checked.set.items().zip(places);
        items.map(|(item, (visible_from, address))| (item, *visible_from, address.as_ref()))
    }

    /// What a link to each item needs. Whoever sees the front page sees it at the home address, and so does a link
    /// to it.
    pub(super) fn linked(&self) -> Linked<'_> {
        let items = self.items();
        let mut linked: Linked<'_> = items
            .map(|(item, visible_from, address)| (item.id(), (visible_from, address)))
            .collect();
        if let Some((_, at)) = { self.front }.and_then(|front| linked.get_mut(&front.page())) {
            *at = Some(&self.home);
        }
        linked
    }

    /// The record of the item that is `placed`, without its body and what is known of its media.
    fn indexed(&self, (item, visible_from, address): Placed<'_>) -> IndexedItem {
        IndexedItem {
            item: item.clone(),
            body: String::new(),
            visible_from,
            terms: self.checked.terms.item_terms(&item.id()).to_vec(),
            address: address.cloned(),
            media: Vec::new(),
        }
    }

    /// The digest of what the site says of the item that is `placed`.
    pub(super) fn facts(&self, placed: Placed<'_>) -> Fingerprint {
        let indexed = self.indexed(placed);
        facts(&indexed, &self.names.of(&indexed.terms))
    }

    /// What the files that hold no item use: the patterns, and the settings of the site.
    pub(super) fn used_beside_items(&self) -> impl Iterator<Item = &Used> {
        let patterns = self.checked.patterns.keys().map(PatternName::file);
        let files = patterns.chain([SITE_CONFIGURATION_FILE.to_owned()]);
        files.filter_map(|file| self.used.get(&file))
    }

    /// What the words of an item are read from.
    fn texts(&self) -> Texts<'_> {
        Texts {
            types: self.rules.types,
        }
    }
}

/// What each file that was `checked` uses of plugins, on a site with `rules`.
fn used_by_file(checked: &CheckedContent, rules: SiteRules<'_>) -> BTreeMap<String, Used> {
    let mut used: BTreeMap<String, Used> = BTreeMap::new();
    for document in &checked.uses {
        let missing = number(document.missing(rules.components));
        used.entry(document.path.clone()).or_default().missing += missing;
    }
    for one in &checked.from_library {
        let of = used.entry(one.path.clone()).or_default();
        of.sources.insert(one.source.clone());
    }
    used
}

/// Sums up what items and other files use.
#[derive(Default)]
pub(super) struct Sum {
    not_shown: UsesNotShown,
    from_library: BTreeMap<LibraryName, u64>,
}

impl Sum {
    /// Adds what an item with this `state` uses.
    pub(super) fn item(&mut self, state: &ItemState) {
        self.not_shown.mistakes += state.mistakes;
        self.file(&state.used);
    }

    /// Adds what a file uses.
    fn file(&mut self, used: &Used) {
        self.not_shown.missing += used.missing;
        for source in &used.sources {
            *self.from_library.entry(source.clone()).or_insert(0) += 1;
        }
    }

    /// The `build` record of `site` with the sum of all, once each item was added.
    pub(super) fn of_site(
        mut self,
        site: &Prepared<'_>,
        markup: &impl ContentMarkup,
        build: IndexBuild,
    ) -> IndexBuild {
        let wrong = wrong_in_patterns(markup, site.rules.markup(), &site.checked.patterns);
        self.not_shown.mistakes += number(wrong);
        site.used_beside_items().for_each(|used| self.file(used));
        IndexBuild {
            not_shown: self.not_shown,
            from_library: self.from_library,
            ..build
        }
    }
}

/// Makes the records of items.
pub(super) struct Making<'a, F, M> {
    site: &'a Prepared<'a>,
    linked: Linked<'a>,
    markup: &'a M,
    media: Files<'a, F, M>,
    /// Without a search page, no words are read.
    vocabulary: Option<Vocabulary>,
}

impl<'a, F: ContentFiles, M: ContentMarkup + PictureReader> Making<'a, F, M> {
    /// Those of `site`, whose files are in the folder `top` of `files`.
    pub(super) fn new(
        site: &'a Prepared<'a>,
        (files, top): (&'a F, &'a Path),
        markup: &'a M,
    ) -> Self {
        let searched = site.rules.permalinks.search.as_ref();
        Self {
            site,
            linked: site.linked(),
            markup,
            media: Files::new(files, top, site.checked.media.clone(), markup),
            vocabulary: searched.map(|_| Vocabulary::new(site.rules.language)),
        }
    }

    /// The items of its site, in their order.
    pub(super) fn items(&self) -> impl Iterator<Item = Placed<'a>> + use<'a, F, M> {
        self.site.items()
    }

    /// The record of the item that is `placed`, with this `body`, and what else is made of it. `used` is what its
    /// file uses, if that was not read.
    pub(super) fn made(
        &mut self,
        placed: Placed<'_>,
        body: String,
        used: Option<Used>,
    ) -> Result<(IndexedItem, MadeOf), RebuildError> {
        let (item, visible_from, _) = placed;
        let (id, rules, checked) = (item.id(), self.site.rules, self.site.checked);
        let mut media = Referenced::of(&mut self.media, item, rules.types.get(item.kind()));
        let site = (&self.linked, &checked.patterns);
        let content = final_content(self.markup, rules, site, &mut media, &id, &body);
        let (content, mistakes, asked) =
            content.map_or_default(|made| (Some(made.content), made.mistakes, made.asked));
        let texts = self.site.texts();
        let of_terms = self.site.names.of(checked.terms.item_terms(&id));
        let words = self.vocabulary.as_mut().map(|vocabulary| {
            let text = content.as_ref().map(|content| content.content.text());
            texts.words(vocabulary, item, &of_terms, &text.unwrap_or_default())
        });
        let named = media.named().iter().cloned().map(Asked::Medium);
        let asked = asked.into_iter().chain(named).collect();
        let indexed = IndexedItem {
            body,
            media: media.all()?,
            ..self.site.indexed(placed)
        };
        let at = self.linked.get(&id).and_then(|(_, address)| *address);
        let state = ItemState {
            facts: facts(&indexed, &of_terms),
            shown: shown(visible_from, at),
            mistakes: number(mistakes),
            used: used.unwrap_or_else(|| {
                self.site
                    .used
                    .get(&id.to_string())
                    .cloned()
                    .unwrap_or_default()
            }),
        };
        let made = MadeOf {
            content,
            words,
            asked,
            state,
        };
        Ok((indexed, made))
    }
}
