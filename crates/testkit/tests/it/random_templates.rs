//! Random templates are the same for the same seed, and show hostile values in every place.

use testkit::random_templates::{HOSTILE, INVALID, Piece, allowed, percent, template};

#[test]
fn a_template_is_the_same_for_the_same_seed() {
    assert_eq!(template(7), template(7));
    assert_ne!(template(7), template(8));
}

#[test]
fn templates_show_values_in_every_place_and_wrapped_in_tags() {
    let texts: Vec<String> = (0..1_000).map(|seed| template(seed).text).collect();
    for place in [
        "<b>{{",
        "<TITLE>{{",
        "<textarea>{{",
        "<li>{{",
        "<span title=\"{{",
        "<span class='{{",
        "<P DATA-X=\"x {{",
        "<input value='a&amp;{{",
        "<a href=\"{{",
        "<IMG SRC=\"{{",
        "<a href=\"/tags/{{",
        "<img srcset='{{",
        "<svg><title>{{",
        "<svg><a xlink:href=\"{{",
        "{% if v",
        "{% for one in range(1) %}",
    ] {
        assert!(texts.iter().any(|text| text.contains(place)), "{place}");
    }
}

#[test]
fn values_are_hostile_and_their_pieces_say_how_they_read_back() {
    let templates: Vec<_> = (0..1_000).map(template).collect();
    let pieces: Vec<&Piece> = templates.iter().flat_map(|one| &one.pieces).collect();
    let attributes = || {
        pieces.iter().filter_map(|piece| match piece {
            Piece::Open(_, attributes) => attributes.first(),
            _ => None,
        })
    };
    assert!(attributes().any(|(_, value)| value == INVALID));
    assert!(attributes().any(|(name, value)| name == "href" && value.starts_with("https://")));
    assert!(pieces.contains(&&Piece::Text("<script>alert(1)</script>".to_owned())));
    let shown = format!("{templates:?}");
    assert!(
        HOSTILE
            .iter()
            .filter(|one| shown.contains(&format!("{one:?}")))
            .count()
            > 20
    );
}

#[test]
fn the_rules_of_addresses_are_those_of_research_r3() {
    for address in [
        "https://a",
        "HTTP://a",
        "mailto:a",
        "tel:1",
        "/a:b",
        "a?b:c",
        "#x:y",
        "a.png",
        "",
    ] {
        assert!(allowed(address), "{address}");
    }
    for address in [
        "javascript:x",
        " \u{1}JavaScript:x",
        "java\tscript:x",
        "data:x",
        "a b:c",
    ] {
        assert!(!allowed(address), "{address}");
    }
    assert_eq!(percent("a/b c:d~é"), "a/b%20c%3Ad~%C3%A9");
}
