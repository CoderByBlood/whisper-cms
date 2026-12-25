//! The addresses of one site: of its items, archives, listings, and numbered pages, and the
//! shapes requests and items are recognized by (specs/014-permalinks-url-resolution research R2,
//! R5, R7).

use super::path::fold;
use super::{
    Address, AddressKey, ArchiveDate, InForce, PageNumber, Part, Permalinks, RequestPath, Reserved,
    Segment, Target, Token,
};
use crate::configuration::TimeZoneName;
use crate::content::{
    ContentItem, ContentKind, ContentTypes, Slug, Taxonomies, TaxonomySlug, TermId, TermPath,
};
use crate::feed::{Feed, FeedFormat};
use crate::policy::IdentityName;

/// What an item's address needs besides the item: the slugs of the items above it, top first,
/// for a hierarchical kind, and the full path of its first category, or of the default one, for
/// a post.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AddressContext {
    /// The slugs of its ancestors, top first.
    pub ancestors: Vec<Slug>,
    /// The category `{category}` stands for.
    pub category: Option<TermPath>,
}

/// The addresses of a site with these settings, types, taxonomies, and time zone.
#[derive(Clone, Copy, Debug)]
pub struct Addresses<'a> {
    permalinks: &'a Permalinks,
    types: &'a ContentTypes,
    taxonomies: &'a Taxonomies,
    zone: &'a TimeZoneName,
    front: Option<&'a InForce>,
}

impl<'a> Addresses<'a> {
    /// The addresses of a site whose latest posts are at its home address. The settings are expected to have passed
    /// [`Permalinks::check`] against `types` and `taxonomies`.
    #[must_use]
    pub const fn new(
        permalinks: &'a Permalinks,
        types: &'a ContentTypes,
        taxonomies: &'a Taxonomies,
        zone: &'a TimeZoneName,
    ) -> Self {
        Self {
            permalinks,
            types,
            taxonomies,
            zone,
            front: None,
        }
    }

    /// The same addresses at a moment at which visitors see the front page `front`, if there is one: it
    /// has the home address, and the listing of the posts that of the posts page, or none. The archives
    /// of dates and the feeds stay where they are (specs/032-default-theme research R2).
    #[must_use]
    pub const fn at_front(self, front: Option<&'a InForce>) -> Self {
        Self { front, ..self }
    }

    /// The settings.
    #[must_use]
    pub const fn permalinks(&self) -> &'a Permalinks {
        self.permalinks
    }

    /// The canonical address of `item` (FR-001 – FR-003): a dated item by its kind's structure,
    /// its date in the site's time zone; a hierarchical one by its ancestors' slugs and its own,
    /// under its type's base. `None` when its kind is not the site's, or its structure needs a
    /// date or category it does not have.
    #[must_use]
    pub fn item(&self, item: &ContentItem, context: &AddressContext) -> Option<Address> {
        let details = item.details();
        match item {
            ContentItem::Post(post) => {
                let structure = self.permalinks.structure(post.kind(), self.types)?;
                let date = details
                    .dates
                    .date()
                    .map(|date| date.instant().to_zoned_datetime(self.zone.zone()).date());
                structure
                    .parts()
                    .iter()
                    .map(|part| match part {
                        Part::Literal(segment) => Some(vec![segment.as_str().to_owned()]),
                        Part::Token(Token::Year) => date.map(|d| vec![format!("{:04}", d.year())]),
                        Part::Token(Token::Month) => {
                            date.map(|d| vec![format!("{:02}", d.month())])
                        }
                        Part::Token(Token::Day) => date.map(|d| vec![format!("{:02}", d.day())]),
                        Part::Token(Token::Slug) => Some(vec![details.slug.as_str().to_owned()]),
                        Part::Token(Token::Author) => {
                            Some(vec![details.author.as_str().to_owned()])
                        }
                        Part::Token(Token::Category) => context
                            .category
                            .as_ref()
                            .map(|path| path.as_str().split('/').map(str::to_owned).collect()),
                    })
                    .collect::<Option<Vec<Vec<String>>>>()
                    .map(|parts| Address::of(parts.into_iter().flatten().collect()))
            }
            ContentItem::Page(page) => self.root(page.kind()).map(|root| {
                root.join(
                    context
                        .ancestors
                        .iter()
                        .chain([&details.slug])
                        .map(|slug| slug.as_str().to_owned()),
                )
            }),
        }
    }

    /// The archive address of `term`: its taxonomy's base, then its path.
    #[must_use]
    pub fn term(&self, term: &TermId) -> Address {
        Address::of(
            [self
                .permalinks
                .taxonomy_base(term.taxonomy(), self.taxonomies)]
            .into_iter()
            .chain(term.path().as_str().split('/'))
            .map(str::to_owned)
            .collect(),
        )
    }

    /// The listing of `kind`: the home address for posts, or what the front page leaves them;
    /// `/<base>/` for a declared type, and none for pages or a kind the site does not have.
    #[must_use]
    pub fn listing(&self, kind: ContentKind) -> Option<Address> {
        match (kind, self.front) {
            (ContentKind::Post, Some(front)) => front.posts.clone(),
            _ => self.top(kind),
        }
    }

    /// What the archives of dates and the feed of `kind` are below: its listing without a front page.
    fn top(&self, kind: ContentKind) -> Option<Address> {
        match kind {
            ContentKind::Page => None,
            _ => self.root(kind),
        }
    }

    /// The address of `target`; `None` for an item but the front page, whose address the index keeps,
    /// and for what [`Self::listing`], [`Self::search`], or [`Self::feed`] gives none.
    #[must_use]
    pub fn target(&self, target: &Target) -> Option<Address> {
        match target {
            Target::Item(id) => {
                let front = self.front.filter(|front| front.page == *id);
                front.map(|_| Address::home())
            }
            Target::Term(term) => Some(self.term(term)),
            Target::Listing(kind) => self.listing(*kind),
            Target::Date { kind, date } => self.top(*kind).map(|listing| {
                listing.join(
                    self.permalinks
                        .date_base
                        .iter()
                        .map(|base| base.as_str().to_owned())
                        .chain(date_segments(*date)),
                )
            }),
            Target::Author { name, .. } => Some(Address::of(vec![
                self.permalinks.author_base.as_str().to_owned(),
                name.as_str().to_owned(),
            ])),
            Target::Search => self.search(),
            Target::Feed(feed) => self.feed(feed),
        }
    }

    /// The address of `feed`: that of the page that it belongs to, then the segment of feeds, and
    /// `atom` for Atom; `None` when the site has no feeds, or not the type that `feed` lists
    /// (specs/031-feeds research R1).
    #[must_use]
    pub fn feed(&self, feed: &Feed) -> Option<Address> {
        let base = self.permalinks.feeds.as_ref()?;
        let format = match feed.format {
            FeedFormat::Rss => None,
            FeedFormat::Atom => Some("atom".to_owned()),
        };
        let page = match feed.of.page() {
            Target::Listing(kind) => self.top(kind),
            page => self.target(&page),
        }?;
        Some(page.join([base.as_str().to_owned()].into_iter().chain(format)))
    }

    /// The key of the page whose feed would have `address`, whether or not that page exists or has one;
    /// `None` when `address` is not written like a feed's, or the site has none.
    ///
    /// ```
    /// # use domain::address::{Address, Addresses, Permalinks};
    /// # use domain::configuration::TimeZoneName;
    /// # use domain::content::{ContentTypes, Taxonomies};
    /// let (types, taxonomies) = (ContentTypes::default(), Taxonomies::default());
    /// let (permalinks, zone) = (Permalinks::default(), TimeZoneName::utc());
    /// let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    /// let page = Address::new(["tag", "rust"])?;
    /// for feed in [&["tag", "Rust", "feed"][..], &["tag", "rust", "feed", "atom"]] {
    ///     let feed = Address::new(feed.iter().copied())?;
    ///     assert_eq!(addresses.feed_page(&feed), Some(page.key()));
    /// }
    /// assert_eq!(addresses.feed_page(&page), None);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn feed_page(&self, address: &Address) -> Option<AddressKey> {
        let base = self.permalinks.feeds.as_ref()?;
        let (page, ..) = RequestPath::of(address, true).split_feed(base)?;
        Some(page.key())
    }

    /// The listings that have a feed: of the posts, and of each type that has one.
    fn listings(&self) -> impl Iterator<Item = Address> + '_ {
        let kinds = self.types.kinds();
        kinds.filter_map(|kind| self.top(kind))
    }

    /// The address of the search page; `None` when the site has no search.
    #[must_use]
    pub fn search(&self) -> Option<Address> {
        let base = self.permalinks.search.as_ref();
        base.map(|base| Address::of(vec![base.as_str().to_owned()]))
    }

    /// Whether `segment` is that of the search page.
    fn is_search(&self, segment: &str) -> bool {
        let base = self.permalinks.search.as_ref();
        base.is_some_and(|base| base.as_str() == fold(segment))
    }

    /// `address`'s page `page`: the address itself for the first page, and
    /// `<address><page_base>/<page>/` for the others.
    #[must_use]
    pub fn paged(&self, address: Address, page: PageNumber) -> Address {
        if page == PageNumber::FIRST {
            address
        } else {
            address.join([
                self.permalinks.page_base.as_str().to_owned(),
                page.get().to_string(),
            ])
        }
    }

    /// Why no item may have `address`: it has the shape of a numbered page, a date archive, or
    /// an author archive, or lies under a taxonomy's, the author, or the search base (research R7), or below
    /// `/media/`, or is that of a feed of a listing, whether or not that page exists.
    #[must_use]
    pub fn reserved(&self, address: &Address) -> Option<Reserved> {
        let segments = address.segments();
        let first = segments.first().map(|first| fold(first));
        let numbered = matches!(segments, [.., base, number]
            if fold(base) == self.permalinks.page_base.as_str()
                && PageNumber::parse(number).is_some());
        if numbered {
            Some(Reserved::NumberedPage)
        } else if first.as_deref() == Some(self.permalinks.author_base.as_str()) {
            Some(Reserved::AuthorBase)
        } else if segments.first().is_some_and(|first| self.is_search(first)) {
            Some(Reserved::SearchBase)
        } else if let Some(taxonomy) = self.taxonomies.iter().find(|taxonomy| {
            first.as_deref()
                == Some(
                    self.permalinks
                        .taxonomy_base(taxonomy.slug(), self.taxonomies),
                )
        }) {
            Some(Reserved::TaxonomyBase {
                setting: base_setting(taxonomy.slug()),
            })
        } else if self.date(segments).is_some() {
            Some(Reserved::DateArchive)
        } else if segments.len() > 1 && first.as_deref() == Some("media") {
            Some(Reserved::Media)
        } else if self
            .feed_page(address)
            .is_some_and(|page| self.listings().any(|listing| listing.key() == page))
        {
            Some(Reserved::Feed)
        } else {
            None
        }
    }

    /// The segments of one address of each shape that [`Self::reserved`] knows, or the first of them,
    /// for addresses with `count` segments.
    pub(crate) fn reserved_examples(&self, count: usize) -> Vec<Vec<String>> {
        let page_base = self.permalinks.page_base.as_str().to_owned();
        let numbered = count.checked_sub(2).map(|before| {
            let others = std::iter::repeat_n("a".to_owned(), before);
            others.chain([page_base, "2".to_owned()]).collect()
        });
        let bases = self.taxonomies.iter().map(|taxonomy| {
            let slug = taxonomy.slug();
            self.permalinks.taxonomy_base(slug, self.taxonomies)
        });
        let search = self.permalinks.search.as_ref().map(Segment::as_str);
        let firsts = bases
            .chain([self.permalinks.author_base.as_str(), "media"])
            .chain(search);
        let day = ArchiveDate::new(2026, Some(1), Some(1)).ok();
        let days = day.into_iter().flat_map(|date| {
            let kinds = self.types.kinds();
            kinds.filter_map(move |kind| self.target(&Target::Date { kind, date }))
        });
        let feeds = self.permalinks.feeds.iter().flat_map(|base| {
            // Without the last segment, it is the other feed.
            let ending = move || [base.as_str().to_owned(), "atom".to_owned()];
            let feeds = self.listings().map(move |listing| listing.join(ending()));
            feeds.map(|feed| feed.segments().to_vec())
        });
        firsts
            .map(|first| vec![first.to_owned()])
            .chain(days.map(|day| day.segments().to_vec()))
            .chain(feeds)
            .chain(numbered)
            .collect()
    }

    /// The search page, or the date or author archive `segments` have the shape of, if any: a request's segments
    /// after a numbered page is split off (research R5 step 4).
    #[must_use]
    pub fn shape(&self, segments: &[String]) -> Option<Target> {
        match segments {
            [base, name] if fold(base) == self.permalinks.author_base.as_str() => {
                IdentityName::new(fold(name))
                    .ok()
                    .map(|name| Target::Author {
                        kind: ContentKind::Post,
                        name,
                    })
            }
            [base] if self.is_search(base) => Some(Target::Search),
            _ => self.date(segments),
        }
    }

    /// The date archive `segments` have the shape of: a dated kind's listing, the date base if
    /// any, then a year, a month, and a day, the last two optional.
    fn date(&self, segments: &[String]) -> Option<Target> {
        self.types
            .kinds()
            .filter(|kind| self.permalinks.structure(*kind, self.types).is_some())
            .filter_map(|kind| self.top(kind).map(|listing| (kind, listing)))
            .find_map(|(kind, listing)| {
                let prefix: Vec<String> = listing
                    .segments()
                    .iter()
                    .cloned()
                    .chain(
                        self.permalinks
                            .date_base
                            .iter()
                            .map(|b| b.as_str().to_owned()),
                    )
                    .collect();
                let rest = segments.get(prefix.len()..)?;
                let same = segments
                    .iter()
                    .zip(&prefix)
                    .all(|(given, expected)| fold(given) == *expected);
                let date = same.then(|| archive_date(rest)).flatten()?;
                Some(Target::Date { kind, date })
            })
    }

    /// The segments a kind's addresses start with: none for posts and pages, the base for a
    /// declared type; `None` for a kind the site does not have.
    fn root(&self, kind: ContentKind) -> Option<Address> {
        match kind {
            ContentKind::Post | ContentKind::Page => Some(Address::home()),
            ContentKind::Custom(_) => self
                .types
                .get(kind)
                .map(|declared| Address::of(vec![declared.base_name().to_owned()])),
        }
    }
}

/// The setting that gives `taxonomy`'s archive base.
fn base_setting(taxonomy: &TaxonomySlug) -> String {
    if *taxonomy == TaxonomySlug::categories() {
        "permalinks.category_base".to_owned()
    } else if *taxonomy == TaxonomySlug::tags() {
        "permalinks.tag_base".to_owned()
    } else {
        format!("taxonomies.{taxonomy}.base")
    }
}

/// A date archive's segments: four digits, then two, then two.
fn date_segments(date: ArchiveDate) -> Vec<String> {
    [Some(format!("{:04}", date.year()))]
        .into_iter()
        .chain([
            date.month().map(|month| format!("{month:02}")),
            date.day().map(|day| format!("{day:02}")),
        ])
        .flatten()
        .collect()
}

/// The period `segments` write, if they write one: a four-digit year, then a two-digit month
/// and day, each optional after the year.
fn archive_date(segments: &[String]) -> Option<ArchiveDate> {
    let number = |text: &String, digits: usize| {
        Some(text)
            .filter(|text| text.len() == digits && text.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|text| text.parse::<i16>().ok())
    };
    let small = |text: &String| number(text, 2).and_then(|n| i8::try_from(n).ok());
    match segments {
        [year] => ArchiveDate::new(number(year, 4)?, None, None).ok(),
        [year, month] => ArchiveDate::new(number(year, 4)?, Some(small(month)?), None).ok(),
        [year, month, day] => {
            ArchiveDate::new(number(year, 4)?, Some(small(month)?), Some(small(day)?)).ok()
        }
        _ => None,
    }
}
