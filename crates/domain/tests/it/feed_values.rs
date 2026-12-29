//! Contract tests of the values in a feed (specs/031-feeds contracts/host-interface.md, *What is
//! checked*).

use std::borrow::Cow;

use domain::feed::{FeedFormat, escape_xml, in_xml, is_whole, is_xml, xml_length};

#[test]
fn rss_reads_dates_of_rfc_822_with_whole_years() {
    for date in [
        "Sun, 20 Dec 2026 08:00:00 +0000",
        "20 Dec 2026 08:00 GMT",
        "Sun, 20 Dec 2026 08:00:00 -0530",
        " Sun, 20 Dec 2026 08:00:00 +0000",
    ] {
        assert!(FeedFormat::Rss.reads_date(date), "{date}");
    }
    for date in [
        "",
        "2026-12-20T08:00:00Z",
        "Sun, 20 Dec 26 08:00:00 +0000",
        "Mon, 20 Dec 2026 08:00:00 +0000",
        "So, 20 Dez 2026 08:00:00 +0000",
        "Sun, 20 Dec 2026",
        "Sun, 20 Dec 26 08:00:00 +0000 (in 2026 )",
        "Sun, 32 Dec 2026 08:00:00 +0000",
    ] {
        assert!(!FeedFormat::Rss.reads_date(date), "{date}");
    }
}

#[test]
fn atom_reads_dates_of_rfc_3339() {
    for date in [
        "2026-12-20T08:00:00Z",
        "2026-12-20T08:00:00.5Z",
        "2026-12-20T08:00:00+02:00",
        "1970-01-01T00:00:00Z",
    ] {
        assert!(FeedFormat::Atom.reads_date(date), "{date}");
    }
    for date in [
        "",
        "2026-12-20",
        "2026-12-20T08:00Z",
        "2026-12-20 08:00:00Z",
        "2026-12-20t08:00:00z",
        "2026-12-20T08:00:00",
        "2026-12-20T08:00:00+0200",
        "2026-12-20T08:00:00+02:00[Europe/Berlin]",
        "2026-13-20T08:00:00Z",
        "Sun, 20 Dec 2026 08:00:00 +0000",
    ] {
        assert!(!FeedFormat::Atom.reads_date(date), "{date}");
    }
}

#[test]
fn a_whole_address_needs_no_page() {
    for address in [
        "https://example.com/",
        "HTTP://example.com",
        "mailto:a@example.com",
        "https://example.com/ä?a=b#c",
    ] {
        assert!(is_whole(address), "{address}");
    }
    for address in [
        "",
        "/a/",
        "//example.com/",
        "#a",
        "a.html",
        "https://",
        "tel:1",
        "javascript:alert(1)",
        "data:text/html,a",
        " https://example.com/",
        "https://example.com/a b",
        "https://example.com/\u{7f}",
        "héllo://example.com",
    ] {
        assert!(!is_whole(address), "{address}");
    }
}

#[test]
fn a_text_is_written_so_that_a_reader_finds_it_again() {
    let text = "<a href=\"b\">'c' & d</a>\r\n\u{0}";
    let written = "&lt;a href=&quot;b&quot;&gt;&#39;c&#39; &amp; d&lt;/a&gt;&#13;\n";
    assert_eq!(escape_xml(text), written);
    assert_eq!(xml_length(text), written.len());
}

#[test]
fn characters_that_xml_cannot_hold_are_left_out() {
    assert_eq!(
        in_xml("a\t\n\r b\u{85}\u{fffd}\u{10ffff}"),
        "a\t\n\r b\u{85}\u{fffd}\u{10ffff}"
    );
    assert_eq!(
        in_xml("a\0\u{8}\u{b}\u{c}\u{e}\u{1f}\u{fffe}\u{ffff}b"),
        "ab"
    );
    assert!(is_xml('\u{20}') && !is_xml('\u{1f}'));
    // What XML can hold is not copied.
    for text in ["plain", "\u{fffd}é"] {
        assert!(matches!(in_xml(text), Cow::Borrowed(_)), "{text}");
    }
}

/// Lengths and escapes are found for many bytes at once, so each place in such a part, and between two, counts.
#[test]
fn a_special_character_counts_wherever_it_is() {
    for special in ["<", ">", "&", "'", "\"", "\r", "\u{0}", "\u{ffff}", "é"] {
        for before in 0..70 {
            let text = "a".repeat(before) + special + &"b".repeat(70 - before);
            assert_eq!(
                xml_length(&text),
                escape_xml(&text).len(),
                "{special:?} after {before}"
            );
        }
        let many = special.repeat(1_000);
        assert_eq!(xml_length(&many), escape_xml(&many).len(), "{special:?}");
    }
}
