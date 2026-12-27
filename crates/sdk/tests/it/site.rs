//! The published content of a site for plugins (specs/038-sitemaps-discovery contracts/sdk.md).

use std::cell::RefCell;

use whispercms::site::{Around, Item, Items, ListingLink, LookupError};
use whispercms::{Host, Level, Recorder};

/// A host that keeps what it is asked, and answers `gives`.
struct Asked {
    gives: Result<&'static str, i32>,
    lookups: RefCell<Vec<String>>,
}

impl Asked {
    const fn new(gives: Result<&'static str, i32>) -> Self {
        Self {
            gives,
            lookups: RefCell::new(Vec::new()),
        }
    }
}

impl Host for Asked {
    fn write(&self, _: Level, text: &str) -> i32 {
        self.lookups.borrow_mut().push(text.to_owned());
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        0
    }

    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        let mut lookups = self.lookups.borrow_mut();
        lookups.push(String::from_utf8_lossy(lookup).into_owned());
        self.gives.map_or_else(
            |error| error,
            |gives| i32::try_from(gives.len()).unwrap_or(-1),
        )
    }

    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        let gives = self.gives.unwrap_or_default().as_bytes();
        into.copy_from_slice(gives);
        i32::try_from(gives.len()).unwrap_or(-1)
    }
}

/// A host of a handler that can look nothing up.
struct Bare;

impl Host for Bare {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        0
    }
}

#[test]
fn a_lookup_is_what_the_host_reads() {
    let host = Asked::new(Ok("null"));
    let site = host.site();
    assert_eq!(site.shown(), Ok(None));
    assert_eq!(site.shown_text(), Ok(None));
    assert_eq!(site.item("/a/"), Ok(None));
    assert_eq!(site.item_text("/a/"), Ok(None));
    assert_eq!(site.around("/a/"), Ok(None));
    assert_eq!(
        site.items(&Items::of("post").with_text())
            .map(|all| all.total),
        Ok(0)
    );
    assert_eq!(
        *host.lookups.borrow(),
        [
            r#"{"shown":{}}"#,
            r#"{"shown":{},"text":true}"#,
            r#"{"item":"/a/","body":false}"#,
            r#"{"item":"/a/","body":false,"text":true}"#,
            r#"{"around":"/a/"}"#,
            r#"{"items":"post","bodies":false,"text":true}"#,
        ]
    );
}

#[test]
fn the_listings_are_asked_for() {
    let host = Asked::new(Ok("[]"));
    assert_eq!(host.site().listings(), Ok(Vec::new()));
    assert_eq!(*host.lookups.borrow(), [r#"{"listings":true}"#]);
}

#[test]
fn a_refused_lookup_says_why() {
    let refusals = [
        (-1, LookupError::NotHere),
        (-2, LookupError::Denied),
        (-3, LookupError::TooMany),
        (-4, LookupError::NoSearch),
        (-5, LookupError::Busy),
    ];
    for (code, error) in refusals {
        assert_eq!(Asked::new(Err(code)).site().item("/a/"), Err(error));
    }
    assert_eq!(Bare.site().item("/a/"), Err(LookupError::Denied));
    assert_eq!(Bare.read_lookup(&mut []), -1);
}

#[test]
fn a_text_comes_with_whether_it_was_cut() {
    let host = Asked::new(Ok(r#"{"title":"Soup","text":"Hot","text_cut":true}"#));
    let item = host
        .site()
        .shown_text()
        .unwrap_or_default()
        .unwrap_or_default();
    assert_eq!((item.text.as_deref(), item.text_cut), (Some("Hot"), true));
    let host = Asked::new(Ok("5"));
    assert_eq!(host.site().shown(), Ok(None));
    let told = host.lookups.borrow().concat();
    assert!(told.contains("the host's data is malformed"), "{told}");
}

#[test]
fn a_recorder_has_the_content_that_a_test_gives() {
    let soup = Item {
        title: "Soup".to_owned(),
        text: Some("Hot".to_owned()),
        ..Item::default()
    };
    let around = Around {
        older: Some(soup.clone()),
        newer: None,
    };
    let host = Recorder::new()
        .with_shown(soup.clone())
        .with_item("/soup/", soup.clone())
        .with_around("/bread/", around.clone())
        .with_listings(vec![ListingLink::default()]);
    let site = host.site();
    assert_eq!(site.shown_text(), Ok(Some(soup.clone())));
    assert_eq!(site.item_text("/soup/"), Ok(Some(soup)));
    assert_eq!(site.around("/bread/"), Ok(Some(around)));
    assert_eq!(site.listings().map(|all| all.len()), Ok(1));
    assert_eq!(Recorder::new().site().shown(), Ok(None));
}
