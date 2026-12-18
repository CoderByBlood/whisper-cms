//! Request addresses (specs/014-permalinks-url-resolution data-model.md `RequestPath`,
//! `Malformed`, `PageNumber`; research R5 steps 1 and 2).

use domain::address::{Address, Malformed, PageNumber, RequestPath, Segment};
use domain::configuration::{BaseAddress, InvalidValue};
use proptest::prelude::*;

fn base(text: &str) -> Result<BaseAddress, InvalidValue> {
    BaseAddress::parse(text)
}

fn parse(request: &str, at: &str) -> Result<(Vec<String>, bool), Malformed> {
    let base = BaseAddress::parse(at).map_err(|_| Malformed::OutsideBase)?;
    RequestPath::parse(request, &base).map(|path| (path.segments().to_vec(), path.is_canonical()))
}

fn segments(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

const ROOT: &str = "https://example.com/";

#[test]
fn a_canonical_path_parses_to_its_segments() {
    assert_eq!(parse("/", ROOT), Ok((segments(&[]), true)));
    assert_eq!(
        parse("/2026/12/17/hello-world/", ROOT),
        Ok((segments(&["2026", "12", "17", "hello-world"]), true))
    );
    assert_eq!(parse("/caf%C3%A9/", ROOT), Ok((segments(&["café"]), true)));
    assert_eq!(
        parse("https://example.com/about/", ROOT),
        Ok((segments(&["about"]), true))
    );
    assert_eq!(
        parse("HTTPS://Example.COM/about/", ROOT),
        Ok((segments(&["about"]), true))
    );
}

#[test]
fn a_query_and_fragment_are_dropped() {
    for request in [
        "/about/?x=1",
        "/about/#top",
        "/about/?x=1#top",
        "/about/#a?b",
    ] {
        assert_eq!(
            parse(request, ROOT),
            Ok((segments(&["about"]), true)),
            "{request}"
        );
    }
}

#[test]
fn other_writings_of_a_path_are_not_canonical() {
    for request in [
        "/about",
        "/caf%c3%a9/",
        "/café/",
        "/cafe%CC%81/",
        "/%61bout/",
    ] {
        let parsed = parse(request, ROOT);
        assert_eq!(
            parsed.as_ref().map(|(_, canonical)| *canonical),
            Ok(false),
            "{request}"
        );
    }
    assert_eq!(
        parse("/cafe%CC%81/", ROOT).map(|(s, _)| s),
        Ok(segments(&["café"]))
    );
    assert_eq!(
        parse("/About", ROOT).map(|(s, _)| s),
        Ok(segments(&["About"]))
    );
    assert_eq!(parse("/About/", ROOT), Ok((segments(&["About"]), true)));
}

#[test]
fn a_path_below_a_base_with_a_path_drops_the_base_s_segments() {
    let at = "https://example.com/blog";
    assert_eq!(parse("/blog/", at), Ok((segments(&[]), true)));
    assert_eq!(parse("/blog/about/", at), Ok((segments(&["about"]), true)));
    assert_eq!(parse("/Blog/about/", at), Ok((segments(&["about"]), false)));
    assert_eq!(parse("/blog", at), Ok((segments(&[]), false)));
    assert_eq!(
        parse("https://example.com/blog/about/", at),
        Ok((segments(&["about"]), true))
    );
    for outside in [
        "/",
        "/about/",
        "/blogs/about/",
        "https://example.com/about/",
    ] {
        assert_eq!(parse(outside, at), Err(Malformed::OutsideBase), "{outside}");
    }
}

#[test]
fn addresses_of_other_sites_and_relative_paths_are_outside_the_base() {
    for outside in [
        "https://other.example/about/",
        "http://example.com/about/",
        "about/",
        "",
        "https://example.com",
        "https:",
    ] {
        assert_eq!(
            parse(outside, ROOT),
            Err(Malformed::OutsideBase),
            "{outside}"
        );
    }
}

#[test]
fn malformed_paths_name_nothing() {
    let cases = [
        ("//", Malformed::EmptySegment),
        ("//x/", Malformed::EmptySegment),
        ("/a//b/", Malformed::EmptySegment),
        ("/a///", Malformed::EmptySegment),
        ("/%", Malformed::BadEncoding),
        ("/%4/", Malformed::BadEncoding),
        ("/%zz/", Malformed::BadEncoding),
        ("/%FF/", Malformed::BadEncoding),
        ("/a%2Fb/", Malformed::EncodedSlash),
        ("/a%2fb/", Malformed::EncodedSlash),
        ("/a%00b/", Malformed::ControlCharacter),
        ("/a\u{7}b/", Malformed::ControlCharacter),
        ("/../etc/", Malformed::DotSegment),
        ("/./", Malformed::DotSegment),
        ("/%2E%2E/", Malformed::DotSegment),
    ];
    for (request, expected) in cases {
        assert_eq!(parse(request, ROOT), Err(expected), "{request}");
    }
}

#[test]
fn requests_longer_than_2048_bytes_are_refused_before_decoding() {
    let fits = format!("/{}/", "a".repeat(2046));
    assert_eq!(fits.len(), 2048);
    assert!(parse(&fits, ROOT).is_ok());
    let long = format!("/{}/", "a".repeat(2047));
    assert_eq!(parse(&long, ROOT), Err(Malformed::TooLong));
    let long_and_broken = format!("/%{}", "a".repeat(2047));
    assert_eq!(parse(&long_and_broken, ROOT), Err(Malformed::TooLong));
}

#[test]
fn malformed_requests_explain_themselves() {
    for (case, message) in [
        (
            Malformed::OutsideBase,
            "is not below the site's base address",
        ),
        (Malformed::TooLong, "is longer than 2,048 bytes"),
        (
            Malformed::BadEncoding,
            "has invalid percent-encoding or is not UTF-8",
        ),
        (Malformed::EncodedSlash, "has an encoded `/`"),
        (Malformed::ControlCharacter, "has a control character"),
        (Malformed::EmptySegment, "has an empty segment"),
        (Malformed::DotSegment, "has a `.` or `..` segment"),
    ] {
        assert_eq!(case.to_string(), message);
    }
}

#[test]
fn a_numbered_page_is_split_off() -> Result<(), InvalidValue> {
    let root = base(ROOT)?;
    let page = Segment::new("page")?;
    let split = |request: &str| {
        RequestPath::parse(request, &root)
            .map(|path| {
                let (rest, number) = path.split_page(&page);
                (
                    rest.segments().to_vec(),
                    number.map(PageNumber::get),
                    rest.is_canonical(),
                )
            })
            .ok()
    };
    assert_eq!(split("/page/2/"), Some((segments(&[]), Some(2), true)));
    assert_eq!(
        split("/category/news/page/3/"),
        Some((segments(&["category", "news"]), Some(3), true))
    );
    assert_eq!(split("/page/1/"), Some((segments(&[]), Some(1), true)));
    assert_eq!(split("/Page/2/"), Some((segments(&[]), Some(2), true)));
    assert_eq!(
        split("/page/999999/"),
        Some((segments(&[]), Some(999_999), true))
    );
    for whole in [
        "/page/0/",
        "/page/01/",
        "/page/1000000/",
        "/page/x/",
        "/page/",
        "/2/",
        "/pages/2/",
    ] {
        let parsed = split(whole);
        assert_eq!(
            parsed.as_ref().and_then(|(_, number, _)| *number),
            None,
            "{whole}"
        );
    }
    assert_eq!(
        split("/page/x/").map(|(s, _, _)| s),
        Some(segments(&["page", "x"]))
    );
    Ok(())
}

#[test]
fn a_request_is_written_as_an_address_when_canonical_and_equal() -> Result<(), InvalidValue> {
    let root = base(ROOT)?;
    let about = Address::new(["about"])?;
    let written = |request: &str| {
        RequestPath::parse(request, &root)
            .map(|path| path.is_written_as(&about))
            .ok()
    };
    assert_eq!(written("/about/"), Some(true));
    assert_eq!(written("/about"), Some(false));
    assert_eq!(written("/About/"), Some(false));
    assert_eq!(written("/other/"), Some(false));
    assert_eq!(
        RequestPath::parse("/About/", &root).map(|p| p.key()).ok(),
        Some(about.key())
    );
    assert_eq!(PageNumber::FIRST.get(), 1);
    assert_eq!(PageNumber::parse("3").map(|p| p.offset(10)), Some(20));
    assert_eq!(PageNumber::FIRST.offset(10), 0);
    Ok(())
}

proptest! {
    #[test]
    fn every_written_address_parses_back_canonically(
        parts in prop::collection::vec("[a-zà-ÿ0-9~._ -]{1,12}", 0..5),
        with_path in any::<bool>(),
    ) {
        let parts: Vec<String> = parts
            .into_iter()
            .filter(|part| part != "." && part != "..")
            .collect();
        let at = if with_path { "https://example.com/blog/" } else { ROOT };
        let root = BaseAddress::parse(at).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let address = Address::new(&parts).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let written = address.written(&root);
        let parsed = RequestPath::parse(&written, &root)
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(parsed.key(), address.key());
        prop_assert!(parsed.is_written_as(&address));
        let path = format!("{}{}", root.path(), address.to_string().trim_start_matches('/'));
        let again = RequestPath::parse(&path, &root)
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert!(again.is_written_as(&address));
    }
}
