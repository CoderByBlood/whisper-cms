//! Contract tests of whole addresses in HTML that is read elsewhere (specs/031-feeds research R8).

use domain::html::{candidates, whole};

const SITE: &str = "https://example.com";
const OWN: &str = "https://example.com/blog/hello/";

/// `html` with whole addresses.
fn made(html: &str) -> String {
    whole(html, SITE, OWN)
}

#[test]
fn every_attribute_that_holds_an_address_is_made_whole() {
    for (html, expected) in [
        (
            "<a href=\"/a/\">x</a>",
            "<a href=\"https://example.com/a/\">x</a>",
        ),
        (
            "<img src=\"/a.png\" alt=\"/a\">",
            "<img src=\"https://example.com/a.png\" alt=\"/a\">",
        ),
        (
            "<q cite=\"/a/\">x</q>",
            "<q cite=\"https://example.com/a/\">x</q>",
        ),
        (
            "<a title=\"/t\" href=\"/\">x</a>",
            "<a title=\"/t\" href=\"https://example.com/\">x</a>",
        ),
        (
            "<a href=\"#fn-1\">1</a>",
            "<a href=\"https://example.com/blog/hello/#fn-1\">1</a>",
        ),
        (
            "<a href=\"https:/a.example/b/\">x</a>",
            "<a href=\"https://a.example/b/\">x</a>",
        ),
        (
            "<a href=\"HTTP:a.example\">x</a>",
            "<a href=\"HTTP://a.example\">x</a>",
        ),
        (
            "<a href=\"/blog/other/?a=1&amp;b=2#c\">x</a>",
            "<a href=\"https://example.com/blog/other/?a=1&amp;b=2#c\">x</a>",
        ),
    ] {
        assert_eq!(made(html), expected);
    }
}

#[test]
fn each_address_of_a_srcset_is_made_whole() {
    assert_eq!(
        made("<img srcset=\"/a.png 1x, https://cdn.example/b,c.png 2x, /d.png\" src=\"/a.png\">"),
        "<img srcset=\"https://example.com/a.png 1x, https://cdn.example/b,c.png 2x, \
         https://example.com/d.png\" src=\"https://example.com/a.png\">"
    );
    assert_eq!(made("<img srcset=\"\">"), "<img srcset=\"\">");
}

#[test]
fn an_address_that_is_whole_already_stays() {
    for html in [
        "<a href=\"https://other.example/\">x</a>",
        "<a href=\"mailto:a@example.com\">x</a>",
        "<a href=\"tel:+491234\">x</a>",
        "<a href=\"\">x</a>",
    ] {
        assert_eq!(made(html), html);
    }
}

#[test]
fn text_that_looks_like_an_attribute_stays() {
    for html in [
        "",
        "plain text with href=\"/a/\"",
        "<p>href=\"/a/\" &lt;a href=\"/b/\"&gt;</p>",
        "<p title=\"<a href='/a/'> b=\">x</p>",
        "<p title=\"src=\" id=\"/x\">x</p>",
        "<input disabled=\"\" type=\"checkbox\">",
        "<br>",
        "<p>a > b</p>",
        "<p>wörter → ünd <b>mehr</b></p>",
    ] {
        assert_eq!(made(html), html);
    }
}

/// An own address with `&` is written as HTML writes it.
#[test]
fn the_own_address_is_escaped() {
    assert_eq!(
        whole("<a href=\"#x\">x</a>", SITE, "https://example.com/a&b/"),
        "<a href=\"https://example.com/a&amp;b/#x\">x</a>"
    );
}

#[test]
fn a_srcset_is_read_as_browsers_read_it() {
    assert_eq!(candidates(" , "), []);
    assert_eq!(candidates("a.png,"), [("a.png", "")]);
    assert_eq!(
        candidates("a.png 1x,b.png, c,d.png  2w "),
        [("a.png", "1x"), ("b.png", ""), ("c,d.png", "2w")]
    );
}
