//! Random sites, their built-in feeds, and what a plain look at every item says must be in them
//! (specs/031-feeds SC-004).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::fakes::FakePlaces;
use application::extensions::RequestFacts;
use application::feeds::{self, FeedMarkup, FeedRules, Given};
use application::index::{
    ContentIndex as _, IndexBuild, IndexStore as _, IndexedItem, IndexedTerm,
};
use application::places::Places as _;
use application::serving::{AboutSite, Reader, SiteView};
use application::templates::TemplateEngine;
use application::themes::{BuiltInPages, Shown, Themes, Wanted};
use application::visibility::Visitors;
use domain::address::{PageNumber, Paged, Permalinks, RequestPath, Resolution, Target};
use domain::configuration::{
    BranchName, EnvironmentName, Environments, FeedEntries, FeedSettings, FeedText,
    SiteConfiguration, SiteDescription, SiteTitle,
};
use domain::content::{ContentItem, ContentKind, ContentTitle, Details, Excerpt, TermId};
use domain::feed::{Feed, FeedFormat, FeedOf, Identity, in_xml};
use jiff::Timestamp;

use crate::content::{sample_base, term_id};
use crate::fakes::{
    FakeExtensionStates, FakeIndexStore, FakeMarkup, FakeMetrics, FakeRenderedItems, FakeSandbox,
};
use crate::random_answers::{below, one};
use crate::random_modules::next;
use crate::resolution::{addressed_items, generated_site};
use crate::xml::read;

/// Pieces of titles, excerpts, and descriptions, most of which mean something in XML or in HTML.
const PIECES: [&str; 14] = [
    "Boats",
    " & ",
    "&amp;",
    "<b>",
    "</title>",
    "<script>alert(1)</script>",
    "]]>",
    "<![CDATA[",
    "\"quoted\"",
    "it's",
    "<!--",
    "\u{fffe}",
    "Élan 😀",
    "東京",
];

/// Lines of bodies, as [`FakeMarkup`] reads them.
const LINES: [&str; 10] = [
    "Words & more <of them",
    "# A heading",
    "[inside](/about/)",
    "[beside](#part)",
    "[outside](https://example.net/?a=1&b=2)",
    "![picture](/media/a.png)",
    "]]> and </channel>",
    "<em title=\"a \u{fffe} b\">said</em>",
    "",
    "東京 😀",
];

/// Up to four pieces, as one text.
fn text(state: &mut u64) -> String {
    let pieces = 1 + below(state, 4);
    (0..pieces).map(|_| one(state, &PIECES)).collect()
}

/// `details` with a random title, and perhaps an excerpt.
fn details(state: &mut u64, details: &Details) -> Details {
    let title = ContentTitle::new(text(state)).unwrap_or_else(|_| details.title.clone());
    let excerpt = Excerpt::new(text(state)).ok();
    Details {
        title,
        excerpt: excerpt.filter(|_| below(state, 2) == 0),
        ..details.clone()
    }
}

/// The settings of the site of `build`.
#[expect(clippy::unwrap_used, reason = "the settings are valid")]
fn settings(state: &mut u64, build: &IndexBuild) -> SiteConfiguration {
    let environment = (
        EnvironmentName::new("production").unwrap(),
        BranchName::new("main").unwrap(),
    );
    let limit = u64::try_from(1 + below(state, 12)).unwrap_or(1);
    let site = SiteConfiguration::new(
        SiteTitle::new(text(state))
            .or_else(|_| SiteTitle::new("A site"))
            .unwrap(),
        SiteDescription::new(text(state)).ok(),
        sample_base().clone(),
        build.zone.clone(),
        Environments::new([environment].into()).unwrap(),
    );
    let feeds = FeedSettings {
        entries: FeedEntries::new(limit).unwrap(),
        text: if below(state, 3) == 0 {
            FeedText::Summary
        } else {
            FeedText::Full
        },
    };
    let site = site.with_taxonomies(build.taxonomies.clone());
    site.with_content_types(build.types.clone())
        .unwrap()
        .with_feeds(feeds)
}

/// Themes without an active one, with only the built-in pages that `sources` are for `engine`.
pub type NoTheme<E> = Themes<FakeSandbox, FakeExtensionStates, E>;

/// A site whose built-in templates `engine` compiles from `sources`, each a name and a text.
#[must_use]
pub fn no_theme<E: TemplateEngine>(engine: E, sources: &[(&str, &str)]) -> NoTheme<E> {
    Themes {
        sandbox: FakeSandbox::default(),
        states: FakeExtensionStates::default(),
        built_in: BuiltInPages::compile(&engine, sources),
        engine,
        active: None,
        began: Instant::now(),
    }
}

/// A site.
#[derive(Clone, Debug)]
pub struct FeedSite {
    /// Its settings.
    pub settings: SiteConfiguration,
    build: IndexBuild,
    /// Everything that it has, hidden or not.
    pub items: Vec<IndexedItem>,
    terms: Vec<IndexedTerm>,
}

/// What a comparison found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    /// How many feeds there were.
    pub feeds: usize,
    /// How many entries they had.
    pub entries: usize,
    /// How many items were hidden while a feed was made.
    pub hidden: usize,
}

impl Compared {
    /// Both together.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self {
            feeds: self.feeds + other.feeds,
            entries: self.entries + other.entries,
            hidden: self.hidden + other.hidden,
        }
    }
}

impl FeedSite {
    /// The site of `seed`: always the same for the same one.
    #[must_use]
    pub fn random(seed: u64) -> Self {
        let mut state = seed;
        let state = &mut state;
        let posts: Vec<_> = (0..below(state, 9))
            .map(|_| {
                let [status, low, high, bits, ..] = next(state).to_le_bytes();
                (status, i16::from_le_bytes([low, high]), bits & 8 == 0, bits)
            })
            .collect();
        let (build, mut items, terms) = generated_site(Permalinks::default(), &posts);
        for item in &mut items {
            let details = details(state, item.item.details());
            item.item = with(&item.item, details);
            let lines = below(state, 5);
            let lines: Vec<&str> = (0..lines).map(|_| one(state, &LINES)).collect();
            item.body = lines.join("\n");
        }
        let items = addressed_items(&build, &items);
        let settings = settings(state, &build);
        Self {
            settings,
            build,
            items,
            terms,
        }
    }

    /// This site without the items that are hidden at `moment`.
    #[must_use]
    pub fn visible(&self, moment: Timestamp) -> Self {
        let mut site = self.clone();
        site.items.retain(|item| item.visible_from.at(moment));
        site
    }

    /// This site with its items added in the opposite order.
    #[must_use]
    pub fn turned(&self) -> Self {
        let mut site = self.clone();
        site.items.reverse();
        site
    }

    /// Moments of which each shows other items: one far back, and those right before and at which some
    /// item appears.
    #[must_use]
    pub fn moments(&self) -> Vec<Timestamp> {
        let nanosecond = Duration::from_nanos(1);
        let appear: BTreeSet<Timestamp> = self
            .items
            .iter()
            .filter_map(|item| item.visible_from.instant())
            .collect();
        let around = appear.into_iter().flat_map(|moment| {
            [moment.checked_sub(nanosecond).ok(), Some(moment)]
                .into_iter()
                .flatten()
        });
        [Timestamp::UNIX_EPOCH].into_iter().chain(around).collect()
    }

    /// Everything that may have a feed.
    #[must_use]
    pub fn listed(&self) -> Vec<FeedOf> {
        let types = self.build.types.kinds().filter_map(|kind| match kind {
            ContentKind::Custom(slug) => Some(FeedOf::Type(slug)),
            _ => None,
        });
        let terms = self.terms.iter().map(|term| term.term.id().clone());
        let authors: BTreeSet<_> = self
            .items
            .iter()
            .map(|item| item.item.details().author.clone())
            .collect();
        [FeedOf::Posts]
            .into_iter()
            .chain(types)
            .chain(terms.map(FeedOf::Term))
            .chain(term_id("tags", "nothing").map(FeedOf::Term))
            .chain(authors.into_iter().map(FeedOf::Author))
            .collect()
    }

    /// The items that the feed of `of` may show at `moment`, by a look at every one, the newest first.
    #[must_use]
    pub fn expected(&self, of: &FeedOf, moment: Timestamp) -> Vec<(Timestamp, &IndexedItem)> {
        let kind = |item: &IndexedItem| item.item.kind();
        let taxonomy = |id: &TermId| self.build.taxonomies.get(id.taxonomy());
        let mut found: Vec<_> = self
            .items
            .iter()
            .filter(|item| item.visible_from.at(moment))
            .filter(|item| match of {
                FeedOf::Posts => kind(item) == ContentKind::Post,
                FeedOf::Type(slug) => kind(item) == ContentKind::Custom(*slug),
                FeedOf::Term(id) => {
                    let applies = taxonomy(id).is_some_and(|one| one.kinds().contains(&kind(item)));
                    applies
                        && item.terms.iter().any(|held| {
                            let below = held.path().as_str().strip_prefix(id.path().as_str());
                            let below =
                                below.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
                            held.taxonomy() == id.taxonomy() && below
                        })
                }
                FeedOf::Author(name) => {
                    kind(item) == ContentKind::Post && item.item.details().author == *name
                }
            })
            .filter_map(|item| Some((item.item.details().dates.date()?.instant(), item)))
            .collect();
        found.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
        found
    }

    /// The built-in `feed` at `moment`, or nothing if the site has none.
    ///
    /// # Errors
    ///
    /// Why it cannot be made.
    ///
    /// # Panics
    ///
    /// Never: its index can be read.
    #[expect(clippy::unwrap_used, reason = "the index is whole")]
    pub fn feed<E: TemplateEngine>(
        &self,
        themes: &NoTheme<E>,
        feed: &Feed,
        moment: Timestamp,
    ) -> Result<Option<String>, String> {
        let index = FakeIndexStore::default()
            .with_terms_index(self.build.clone(), &self.items, &self.terms)
            .open()
            .unwrap();
        let target = Target::Feed(feed.clone());
        let base = self.settings.base_address();
        let address = index.build().addresses().feed(feed);
        let request = address.and_then(|address| {
            let path = base.path().trim_end_matches('/').to_owned() + &address.to_string();
            RequestPath::parse(&path, base).ok()
        });
        let visitors = Visitors::new(&index, moment);
        let there = request.map(|request| visitors.resolve(&request));
        match there {
            Some(Ok(Resolution::Found { target: found, .. })) if found.target == target => {}
            _ => return Ok(None),
        }
        let places = FakePlaces::one();
        let view = SiteView {
            index: &index,
            site: &self.settings,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            about: &AboutSite::default(),
            rendered: &FakeRenderedItems::new(1 << 20),
            markup: &FakeMarkup,
            metrics: &FakeMetrics::default(),
            turn: places.turn(),
            moment,
            reader: Reader::default(),
            kept_out: false,
            icon: None,
        };
        let wanted = Paged {
            target,
            page: PageNumber::FIRST,
        };
        let asked = RequestFacts {
            method: "GET".to_owned(),
            path: "/feed/".to_owned(),
            query: None,
            headers: Vec::new(),
        };
        match feeds::make(themes, &view, &Wanted::Page(Some(&wanted)), &asked) {
            Ok(Shown::BuiltIn { page, .. }) => Ok(Some(page.html)),
            other => Err(format!("it is not a built-in feed: {other:?}")),
        }
    }

    /// Whether `xml`, the `feed` at `moment`, is valid for `markup` and shows what it must, and is the `same`
    /// whatever is hidden.
    fn check(
        &self,
        (markup, same): (&impl FeedMarkup, bool),
        xml: &str,
        feed: &Feed,
        moment: Timestamp,
    ) -> Result<usize, String> {
        let base = self.settings.base_address();
        let expected = self.expected(&feed.of, moment);
        let identity = |item: &IndexedItem| Identity::of_item(base, &item.item.id());
        let mut given = Given::new(Identity::of_feed(base, &feed.of));
        for (_, item) in &expected {
            given.give_entry(identity(item));
        }
        let rules = FeedRules {
            format: feed.format,
            given: &given,
            permitted: self.settings.html(),
        };
        // It finds no text that was not given, so that each has to be harmless and whole by itself.
        let checked = markup.check(xml.to_owned(), &rules);
        let checked = checked.map_err(|fault| fault.to_string())?;
        let entries = checked.entries();
        let limit = usize::from(self.settings.feeds().entries.get());
        let shown: Vec<&(Timestamp, &IndexedItem)> = entries
            .iter()
            .filter_map(|one| expected.iter().find(|(_, item)| identity(item) == *one))
            .collect();
        // Items of the same date may stand in any order here: the tests of the listings know it.
        let dates = |all: &[&(Timestamp, &IndexedItem)]| -> Vec<Timestamp> {
            all.iter().map(|(date, _)| *date).collect()
        };
        let newest: Vec<_> = expected.iter().take(limit).collect();
        let titles: Vec<String> = shown
            .iter()
            .map(|(_, item)| in_xml(item.item.details().title.as_str()).trim().to_owned())
            .collect();
        let found = titles_in(xml, feed.format);
        let (listed, wanted) = (dates(&shown), dates(&newest));
        if same && entries.len() == wanted.len() && listed == wanted && found == titles {
            Ok(shown.len())
        } else {
            Err(format!(
                "it has {found:?} of {listed:?} instead of {titles:?} of {wanted:?}, or changes with what \
                 is hidden"
            ))
        }
    }

    /// Compares one random feed of this site, of either format, at one random moment, read by `markup`.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn compare<E: TemplateEngine>(
        &self,
        themes: &NoTheme<E>,
        markup: &impl FeedMarkup,
        seed: u64,
    ) -> Result<Compared, String> {
        let mut state = seed;
        let (listed, moments) = (self.listed(), self.moments());
        let of = picked(&listed, below(&mut state, listed.len())).clone();
        // The later of two, as early ones show little.
        let moment = below(&mut state, moments.len()).max(below(&mut state, moments.len()));
        let moment = *picked(&moments, moment);
        let format = if below(&mut state, 2) == 0 {
            FeedFormat::Rss
        } else {
            FeedFormat::Atom
        };
        let feed = Feed { of, format };
        let made = self.feed(themes, &feed, moment)?;
        // What is hidden, and the order in which items were added, change nothing.
        let others = [self.visible(moment), self.turned()];
        let others = others.map(|other| other.feed(themes, &feed, moment));
        let same = others.iter().all(|other| other.as_ref() == Ok(&made));
        let xml = match made {
            None if same => return Ok(Compared::default()),
            made => made.unwrap_or_default(),
        };
        let entries = self
            .check((markup, same), &xml, &feed, moment)
            .map_err(|error| format!("{feed:?} at {moment}: {error}\n{xml}"))?;
        Ok(Compared {
            feeds: 1,
            entries,
            hidden: self.items.len() - self.visible(moment).items.len(),
        })
    }
}

/// Compares the sites of `seeds`, one feed of each, read by `markup`.
///
/// # Errors
///
/// What is wrong with the first that is not as expected.
pub fn compare<E: TemplateEngine>(
    themes: &NoTheme<E>,
    markup: &impl FeedMarkup,
    seeds: impl Iterator<Item = u64>,
) -> Result<Compared, String> {
    seeds
        .into_iter()
        .try_fold(Compared::default(), |all, seed| {
            let found = FeedSite::random(seed).compare(themes, markup, seed);
            found
                .map(|found| all.and(found))
                .map_err(|error| format!("site {seed}: {error}"))
        })
}

/// `item` with `details` instead of its own.
fn with(item: &ContentItem, details: Details) -> ContentItem {
    let same = item.clone();
    let made = match item {
        ContentItem::Post(post) => {
            let path = post.path().clone();
            domain::content::Post::new(post.kind(), path, details, post.sticky())
                .map(ContentItem::Post)
        }
        ContentItem::Page(page) => {
            let (path, parent) = (page.path().clone(), page.parent().cloned());
            domain::content::Page::new(page.kind(), path, details, parent).map(ContentItem::Page)
        }
    };
    made.unwrap_or(same)
}

/// The one of `all` at `position`.
#[expect(
    clippy::indexing_slicing,
    reason = "the position is below their number"
)]
fn picked<T>(all: &[T], position: usize) -> &T {
    &all[position]
}

/// The titles of the entries of the feed `xml`, in their order; none if it is no XML.
fn titles_in(xml: &str, format: FeedFormat) -> Vec<String> {
    let xml = read(xml).unwrap_or_default();
    let (space, entry) = match format {
        FeedFormat::Rss => ("", "item"),
        FeedFormat::Atom => ("http://www.w3.org/2005/Atom", "entry"),
    };
    let entries = (0..).zip(&xml.elements);
    let entries = entries.filter(|(_, element)| element.is(space, entry));
    entries
        .filter_map(|(at, _)| xml.inside(at, space, "title").next())
        .filter_map(|(_, title)| xml.text(title))
        .collect()
}
