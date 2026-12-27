//! The suites of `InsertionMarkup` and `KeptSnippets` against their fakes, and against
//! implementations that break each rule, which the suites must reject
//! (specs/026-plugin-response-proposals contracts/library-api.md).

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::proposals::{InsertionMarkup, KeptSnippets, PagePlaces};
use domain::feed::FeedFormat;
use domain::html::PermittedHtml;
use testkit::conformance::{insertion_markup, kept_snippets};
use testkit::fakes::{FakeFeedMarkup, FakeInsertionMarkup, FakeKeptSnippets, FakeMarkup};

#[test]
fn the_fakes_pass() {
    assert_eq!(insertion_markup::check(&FakeInsertionMarkup), Ok(()));
    // What makes pages checks HTML in the same way.
    assert_eq!(insertion_markup::check(&FakeMarkup), Ok(()));
    let kept = FakeKeptSnippets::new(kept_snippets::LIMIT);
    assert_eq!(kept_snippets::check(&kept), Ok(()));
}

/// The rule that a [`BrokenMarkup`] breaks.
#[derive(Clone, Copy, Debug)]
enum Rule {
    AsItIs,
    Grows,
    PermitsAll,
    BuiltInOnly,
    SearchesText,
    NoLinks,
}

struct BrokenMarkup(Rule);

impl FeedMarkup for BrokenMarkup {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        FakeFeedMarkup.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeFeedMarkup.feed_places(feed, format)
    }
}

impl InsertionMarkup for BrokenMarkup {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        let clean = |permitted| FakeInsertionMarkup.snippet(html, permitted);
        match self.0 {
            Rule::AsItIs => clean(permitted).map(|_| html.to_owned()),
            Rule::Grows => clean(permitted).map(|clean| clean + " "),
            Rule::PermitsAll => clean(permitted).or_else(|| Some(html.to_owned())),
            Rule::BuiltInOnly => clean(&PermittedHtml::built_in()),
            Rule::SearchesText | Rule::NoLinks => clean(permitted),
        }
    }

    fn places(&self, page: &str) -> PagePlaces {
        if matches!(self.0, Rule::SearchesText) {
            return PagePlaces {
                head_end: page.find("</head>"),
                ..FakeInsertionMarkup.places(page)
            };
        }
        let mut places = FakeInsertionMarkup.places(page);
        if matches!(self.0, Rule::NoLinks) {
            places.canonical.clear();
        }
        places
    }
}

#[test]
fn markup_that_breaks_a_rule_fails_with_a_message() {
    for (rule, message) in [
        (Rule::AsItIs, "whole by itself"),
        (Rule::Grows, "unchanged"),
        (Rule::PermitsAll, "must be refused"),
        (Rule::BuiltInOnly, "a site permits by itself"),
        (Rule::SearchesText, "not of what looks like them"),
        (Rule::NoLinks, "only `canonical` must be found"),
    ] {
        let found = insertion_markup::check(&BrokenMarkup(rule));
        let found = found.err().unwrap_or_default();
        assert!(found.contains(message), "{rule:?}: {found}");
    }
}

/// The rule that a [`BrokenKept`] breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keeping {
    Nothing,
    OneForAll,
    Refusals,
    Everything,
    NothingAtAll,
}

struct BrokenKept {
    rule: Keeping,
    kept: Mutex<BTreeMap<String, Option<String>>>,
}

impl KeptSnippets for BrokenKept {
    fn get_or_make(&self, html: &str, make: impl FnOnce() -> Option<String>) -> Option<String> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let key = if self.rule == Keeping::OneForAll {
            ""
        } else {
            html
        };
        if let Some(found) = kept.get(key) {
            return found.clone();
        }
        let result = make().filter(|_| self.rule != Keeping::NothingAtAll);
        let keeps = self.rule != Keeping::Nothing;
        if keeps && (result.is_some() || self.rule == Keeping::Refusals) {
            kept.insert(key.to_owned(), result.clone());
        }
        result
    }
}

#[test]
fn a_store_of_snippets_that_breaks_a_rule_fails_with_a_message() {
    for (rule, message) in [
        (Keeping::NothingAtAll, "not kept must be made"),
        (Keeping::NothingAtAll, "whatever is kept"),
        (Keeping::Nothing, "must be reused"),
        (Keeping::Nothing, "within the limit must be kept"),
        (Keeping::OneForAll, "a result of its own"),
        (Keeping::Refusals, "given and not kept"),
        (Keeping::Everything, "no more than the limit"),
    ] {
        let kept = BrokenKept {
            rule,
            kept: Mutex::default(),
        };
        let found = kept_snippets::check(&kept).err().unwrap_or_default();
        assert!(found.contains(message), "{rule:?}: {found}");
    }
}
