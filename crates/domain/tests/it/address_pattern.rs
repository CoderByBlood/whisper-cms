//! Contract tests of patterns of addresses, which the routes of themes and the endpoints of plugins
//! have (specs/027-plugin-endpoints data-model.md `address::Pattern`, research R3).

use domain::address::{Address, Pattern, RequestPath};
use domain::configuration::InvalidValue;

fn at(segments: &[&str]) -> Result<RequestPath, InvalidValue> {
    Address::new(segments).map(|address| RequestPath::of(&address, false))
}

#[test]
fn a_pattern_is_written_as_it_is_read_without_a_slash_at_either_end() {
    let longest = format!("{{{}}}", "a".repeat(32));
    for text in [
        "a",
        "Orders/{number}/paid",
        "events.ics",
        "1/2/3/4/5/6/7/8",
        "café",
        &longest,
    ] {
        let read = Pattern::parse(text).map(|pattern| pattern.to_string());
        assert_eq!(read, Ok(text.to_owned()));
    }
    let too_long = format!("{{{}}}", "a".repeat(33));
    for text in [
        "",
        "/",
        "/a",
        "a/",
        "a//b",
        "1/2/3/4/5/6/7/8/9",
        ".",
        "a/..",
        "{A}",
        "{}",
        "{1}",
        "{a-b}",
        "{a}/{a}",
        "a{b}",
        "a b",
        "a%20b",
        "a?b",
        "a#b",
        "a\\b",
        "a\"b",
        &too_long,
    ] {
        let read = Pattern::parse(text);
        assert!(
            matches!(read, Err(InvalidValue::Malformed { .. })),
            "{text}"
        );
    }
}

#[test]
fn a_pattern_matches_what_is_written_like_it_and_gives_the_named_segments() {
    let pattern = Pattern::parse("Orders/{number}/paid").unwrap();
    assert_eq!(
        (pattern.first().as_deref(), pattern.segments()),
        (Some("orders"), 3)
    );
    let matched = pattern
        .matches(&at(&["ORDERS", "Zwölf", "paid"]).unwrap())
        .unwrap();
    assert_eq!(
        matched.segments.get("number").map(String::as_str),
        Some("Zwölf")
    );
    assert_eq!(
        matched.address,
        Address::new(["Orders", "Zwölf", "paid"]).unwrap()
    );
    for other in [
        &["orders", "1"][..],
        &["orders", "1", "due"],
        &["orders", "1", "paid", "2"],
    ] {
        assert_eq!(pattern.matches(&at(other).unwrap()), None, "{other:?}");
    }
    assert!(pattern.covers(&matched.address));
    assert_eq!(pattern.fixed(), None);
    let fixed = Pattern::parse("a/b").unwrap();
    assert_eq!(fixed.fixed(), Address::new(["a", "b"]).ok());
    assert_eq!(Pattern::parse("{a}").unwrap().first(), None);
}

#[test]
fn patterns_overlap_when_an_address_is_that_of_both() {
    for (one, another, overlap) in [
        ("a/{x}", "{y}/b", true),
        ("a", "A", true),
        ("a/{x}", "b/{x}", false),
        ("a/{x}", "a/{x}/c", false),
    ] {
        let (one, another) = (
            Pattern::parse(one).unwrap(),
            Pattern::parse(another).unwrap(),
        );
        assert_eq!(one.overlaps(&another), overlap);
        assert_eq!(another.overlaps(&one), overlap);
    }
}

#[test]
fn a_segment_matches_in_any_case_and_form_also_beyond_ascii() {
    // The last is the sign for kelvin, whose lowercase is an ASCII letter.
    for (written, asked) in [
        ("café", "CAFÉ"),
        ("CAFÉ", "cafe\u{301}"),
        ("kiosk", "\u{212A}iosk"),
    ] {
        let pattern = Pattern::parse(written).unwrap();
        assert!(pattern.matches(&at(&[asked]).unwrap()).is_some(), "{asked}");
        assert!(pattern.matches(&at(&["cafe"]).unwrap()).is_none());
    }
}
