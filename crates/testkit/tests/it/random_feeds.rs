//! Random sites are the same for the same seed, and have what makes their feeds worth comparing.

use std::iter;

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use domain::feed::{Feed, FeedFormat, FeedOf, Identity};
use domain::template::{RenderReason, TemplateName};
use testkit::fakes::{FakeFeedMarkup, FakeTemplates};
use testkit::random_feeds::{Compared, FeedSite, compare, no_theme};

const SOURCES: [(&str, &str); 6] = [
    ("item", ""),
    ("listing", ""),
    ("search", ""),
    ("not-found", ""),
    ("feed.rss.xml", "<rss version=\"2.0\"/>"),
    ("feed.atom.xml", "no feed"),
];

#[test]
fn a_site_is_the_same_for_the_same_seed() {
    let items = |seed| FeedSite::random(seed).items;
    assert_eq!(items(7), items(7));
    assert_ne!(items(7), items(8));
}

#[test]
fn sites_have_hidden_items_and_dates_that_are_the_same() {
    let sites: Vec<FeedSite> = (0..50).map(FeedSite::random).collect();
    let mut shown = 0;
    for site in &sites {
        let moments = site.moments();
        let last = *moments.last().unwrap();
        assert!(site.visible(last).items.len() < site.items.len());
        shown += site.expected(&FeedOf::Posts, last).len();
        assert_eq!(site.expected(&FeedOf::Posts, moments[0]).len(), 0);
        assert_eq!(site.turned().items.len(), site.items.len());
    }
    assert!(shown > 50, "{shown}");
}

/// An engine that writes always the same makes no feeds, which the comparison finds.
#[test]
fn wrong_feeds_are_found() {
    let themes = no_theme(FakeTemplates::default(), &SOURCES);
    let site = FeedSite::random(1);
    let moment = *site.moments().last().unwrap();
    let feed = |format| Feed {
        of: FeedOf::Posts,
        format,
    };
    let rss = site.feed(&themes, &feed(FeedFormat::Rss), moment);
    assert_eq!(rss, Ok(Some("<rss version=\"2.0\"/>".to_owned())));
    let found = compare(&themes, &Judging(None), 0..50).unwrap_err();
    assert!(found.starts_with("site "), "{found}");
    // Nothing is wrong with one that has nothing where nothing is to be seen.
    let none = Judging(Some(Vec::new()));
    let found = |seed| compare(&themes, &none, iter::once(seed));
    let good: Vec<Compared> = (0..50).filter_map(|seed| found(seed).ok()).collect();
    assert!(good.iter().any(|one| one.feeds == 1), "{good:?}");
    assert!(good.contains(&Compared::default()), "{good:?}");
    // The entries are there, but not their titles.
    let base = site.settings.base_address();
    let all = site.items.iter();
    let all = all.map(|item| Identity::of_item(base, &item.item.id()));
    let all = Judging(Some(all.collect()));
    let wrong = (0..50).find_map(|seed| site.compare(&themes, &all, seed).err());
    assert!(wrong.unwrap().contains("it has [] of [2"));
    // None is made.
    let name = TemplateName::new("feed.rss.xml").unwrap();
    let engine = FakeTemplates::default().failing(&name, RenderReason::TooMuchWork);
    let failed = no_theme(engine, &SOURCES);
    let found = compare(&failed, &none, 0..50).unwrap_err();
    assert!(found.contains("not a built-in feed"), "{found}");
}

/// Markup that finds these entries in every feed, or what is there.
struct Judging(Option<Vec<Identity>>);

impl FeedMarkup for Judging {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        match &self.0 {
            Some(entries) => {
                let places = self.feed_places(&text, rules.format);
                Ok(CheckedFeed::new(text, entries.clone(), places))
            }
            None => FakeFeedMarkup.check(text, rules),
        }
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeFeedMarkup.feed_places(feed, format)
    }
}
