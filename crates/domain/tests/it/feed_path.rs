//! Contract tests of how a request for a feed is recognized (specs/031-feeds research R1).

use domain::address::{Malformed, RequestPath, Segment};
use domain::configuration::{BaseAddress, InvalidValue};
use domain::feed::FeedFormat::{self, Atom, Rss};

type TestResult = Result<(), InvalidValue>;

/// What `request` asks for: the page's segments, the format, and whether it ends canonically.
fn split(
    request: &str,
    base: &str,
) -> Result<Option<(Vec<String>, FeedFormat, bool)>, InvalidValue> {
    let site = BaseAddress::parse("https://example.com/")?;
    let path = RequestPath::parse(request, &site).map_err(|_: Malformed| InvalidValue::Empty)?;
    let split = path.split_feed(&Segment::new(base)?);
    Ok(split.map(|(page, format, canonical)| (page.segments().to_vec(), format, canonical)))
}

#[test]
fn each_ending_names_a_format() -> TestResult {
    for (request, page, format, canonical) in [
        ("/feed/", &[][..], Rss, true),
        ("/feed", &[], Rss, true),
        ("/feed/atom/", &[], Atom, true),
        ("/feed/rss2/", &[], Rss, false),
        ("/feed/rss/", &[], Rss, false),
        ("/feed/rdf/", &[], Rss, false),
        ("/Feed/", &[], Rss, false),
        ("/feed/Atom/", &[], Atom, false),
        ("/FEED/atom/", &[], Atom, false),
        (
            "/category/sailing/feed/",
            &["category", "sailing"],
            Rss,
            true,
        ),
        (
            "/category/sailing/feed/atom/",
            &["category", "sailing"],
            Atom,
            true,
        ),
        ("/tag/caf%C3%A9/feed/", &["tag", "café"], Rss, true),
        ("/feed/feed/", &["feed"], Rss, true),
        ("/feed/atom/feed/", &["feed", "atom"], Rss, true),
    ] {
        let page = page.iter().map(|&segment| segment.to_owned()).collect();
        assert_eq!(
            split(request, "feed")?,
            Some((page, format, canonical)),
            "{request}"
        );
    }
    Ok(())
}

#[test]
fn other_addresses_name_no_feed() -> TestResult {
    for request in [
        "/",
        "/feeds/",
        "/feed/json/",
        "/feed/atom/2/",
        "/feed/page/2/",
        "/my-feed/",
        "/atom/",
        "/about/",
        "/feed/about/team/",
    ] {
        assert_eq!(split(request, "feed")?, None, "{request}");
    }
    Ok(())
}

#[test]
fn the_word_is_the_site_s_own() -> TestResult {
    assert_eq!(split("/feed/", "news")?, None);
    assert_eq!(
        split("/news/atom/", "news")?,
        Some((Vec::new(), Atom, true))
    );
    // A word that is also the name of a format.
    assert_eq!(split("/atom/", "atom")?, Some((Vec::new(), Rss, true)));
    assert_eq!(
        split("/atom/atom/", "atom")?,
        Some((Vec::new(), Atom, true))
    );
    Ok(())
}

/// The rest is still written as the request was, so that the page's address can be compared.
#[test]
fn the_page_keeps_how_it_was_written() -> TestResult {
    let site = BaseAddress::parse("https://example.com/")?;
    let base = Segment::new("feed")?;
    for (request, canonical, slash) in [
        ("/tag/a/feed/", true, true),
        ("/tag/a/feed", false, false),
        ("/tag/%61/feed/", false, true),
    ] {
        let path = RequestPath::parse(request, &site).map_err(|_| InvalidValue::Empty)?;
        let (page, ..) = path.split_feed(&base).ok_or(InvalidValue::Empty)?;
        assert_eq!(
            (page.is_canonical(), page.ends_in_slash()),
            (canonical, slash),
            "{request}"
        );
    }
    Ok(())
}
