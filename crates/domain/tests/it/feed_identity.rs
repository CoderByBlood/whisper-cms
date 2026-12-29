//! Contract tests of the names of feeds and their entries (specs/031-feeds research R4), and of what
//! a feed lists.

use std::collections::BTreeSet;

use domain::address::{Address, ArchiveDate, Target};
use domain::configuration::{BaseAddress, InvalidValue};
use domain::content::{
    ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath, TypeSlug,
};
use domain::feed::{Feed, FeedFormat, FeedOf, Identity};
use domain::policy::IdentityName;
use proptest::prelude::*;

type TestResult = Result<(), InvalidValue>;

fn item(kind: ContentKind, path: &str) -> Result<ContentId, InvalidValue> {
    Ok(ContentId::new(kind, ContentPath::new(path)?))
}

fn named(base: &str, kind: ContentKind, path: &str) -> Result<String, InvalidValue> {
    let base = BaseAddress::parse(base)?;
    Ok(Identity::of_item(&base, &item(kind, path)?).to_string())
}

/// Readers know entries by these names, so no release may change them.
#[test]
fn the_names_are_fixed() -> TestResult {
    let base = BaseAddress::parse("https://example.com/")?;
    assert_eq!(
        named("https://example.com/", ContentKind::Post, "hello")?,
        "urn:uuid:84d1d15d-6fd0-8514-b49d-d2f7edded5ee"
    );
    let feed = Identity::of_feed(&base, &FeedOf::Posts);
    assert_eq!(
        feed.as_str(),
        "urn:uuid:24e406d8-1b87-82e1-9367-e6374dd69eeb"
    );
    Ok(())
}

/// A set of names can be asked for one that is written somewhere.
#[test]
fn a_name_is_found_by_its_text() -> TestResult {
    let base = BaseAddress::parse("https://example.com/")?;
    let name = Identity::of_feed(&base, &FeedOf::Posts);
    let text = name.to_string();
    let names = BTreeSet::from([name]);
    assert!(names.contains(text.as_str()));
    assert!(!names.contains("urn:uuid:another"));
    Ok(())
}

#[test]
fn a_name_is_a_uuid_of_version_8() -> TestResult {
    for path in ["a", "b", "c/d", "long-name-of-a-post"] {
        let name = named("https://example.com/", ContentKind::Page, path)?;
        let uuid = name.strip_prefix("urn:uuid:").ok_or(InvalidValue::Empty)?;
        let parts: Vec<&str> = uuid.split('-').collect();
        let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
        assert_eq!(lengths, [8, 4, 4, 4, 12], "{uuid}");
        let digits = |c: char| c == '-' || matches!(c, '0'..='9' | 'a'..='f');
        assert!(uuid.chars().all(digits), "{uuid}");
        assert!(matches!(uuid.get(14..15), Some("8")), "{uuid}");
        assert!(
            matches!(uuid.get(19..20), Some("8" | "9" | "a" | "b")),
            "{uuid}"
        );
    }
    Ok(())
}

#[test]
fn only_the_site_and_the_file_decide_a_name() -> TestResult {
    let usual = named("https://example.com/", ContentKind::Post, "hello")?;
    for same in [
        "http://example.com/",
        "https://EXAMPLE.com/",
        "https://example.com:443/",
    ] {
        assert_eq!(named(same, ContentKind::Post, "hello")?, usual, "{same}");
    }
    let others = [
        named("https://www.example.com/", ContentKind::Post, "hello")?,
        named("https://example.com:8443/", ContentKind::Post, "hello")?,
        named("https://example.com/blog/", ContentKind::Post, "hello")?,
        named("https://example.com/", ContentKind::Page, "hello")?,
        named("https://example.com/", ContentKind::Post, "hello-2")?,
    ];
    let all: BTreeSet<&String> = others.iter().chain([&usual]).collect();
    assert_eq!(all.len(), 6);
    Ok(())
}

/// Every target with a feed, with what the feed lists.
fn listed() -> Result<Vec<(Target, FeedOf)>, InvalidValue> {
    let recipes = TypeSlug::new("recipes")?;
    let term = TermId::new(TaxonomySlug::categories(), TermPath::new("water/sailing")?);
    let ana = IdentityName::new("ana")?;
    let author = Target::Author {
        kind: ContentKind::Post,
        name: ana.clone(),
    };
    Ok(vec![
        (Target::Listing(ContentKind::Post), FeedOf::Posts),
        (
            Target::Listing(ContentKind::Custom(recipes)),
            FeedOf::Type(recipes),
        ),
        (Target::Term(term.clone()), FeedOf::Term(term)),
        (author, FeedOf::Author(ana)),
    ])
}

#[test]
fn feeds_have_names_of_their_own() -> TestResult {
    let base = BaseAddress::parse("https://example.com/")?;
    let mut names = BTreeSet::from([
        Identity::of_address(&base, &Address::new(["podcast"])?),
        Identity::of_address(&base, &Address::new(["news"])?),
        Identity::of_item(&base, &item(ContentKind::Post, "posts")?),
    ]);
    for (_, of) in listed()? {
        names.insert(Identity::of_feed(&base, &of));
    }
    assert_eq!(names.len(), 7);
    Ok(())
}

#[test]
fn listings_terms_and_authors_have_feeds_and_nothing_else() -> TestResult {
    for (target, of) in listed()? {
        assert_eq!(FeedOf::of(&target), Some(of.clone()));
        assert_eq!(of.page(), target);
    }
    let rss = Target::Feed(Feed {
        of: FeedOf::Posts,
        format: FeedFormat::Rss,
    });
    for none in [
        Target::Item(item(ContentKind::Post, "hello")?),
        Target::Listing(ContentKind::Page),
        Target::Date {
            kind: ContentKind::Post,
            date: ArchiveDate::new(2026, None, None)?,
        },
        Target::Search,
        rss,
    ] {
        assert_eq!(FeedOf::of(&none), None, "{none:?}");
    }
    Ok(())
}

#[test]
fn a_format_has_a_name_and_a_type() {
    let names = FeedFormat::ALL.map(|format| format.to_string());
    assert_eq!(names, ["rss", "atom"]);
    let types = FeedFormat::ALL.map(FeedFormat::media_type);
    assert_eq!(
        types,
        [
            "application/rss+xml; charset=utf-8",
            "application/atom+xml; charset=utf-8"
        ]
    );
}

proptest! {
    /// No two items of a site share a name.
    #[test]
    fn items_have_different_names(paths in proptest::collection::btree_set("[a-z]{1,4}(/[a-z]{1,4}){0,2}", 1..40)) {
        let base = BaseAddress::parse("https://example.com/").map_err(|e| TestCaseError::fail(e.to_string()))?;
        let mut names = BTreeSet::new();
        let mut items = 0;
        for path in &paths {
            for kind in [ContentKind::Post, ContentKind::Page] {
                let id = item(kind, path).map_err(|e| TestCaseError::fail(e.to_string()))?;
                names.insert(Identity::of_item(&base, &id));
                items += 1;
            }
        }
        prop_assert_eq!(names.len(), items);
    }
}
