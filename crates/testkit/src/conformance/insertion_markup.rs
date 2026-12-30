//! The conformance suite of the `InsertionMarkup` port.

use std::collections::BTreeSet;

use application::proposals::{InsertionMarkup, PagePlaces};
use domain::html::{ElementName, PermittedHtml};
use domain::proposal::Place;

use super::verdict;

/// Snippets that are permitted, and what each becomes.
const WHOLE: [(&str, &str); 8] = [
    ("<p>Closed on Monday.</p>", "<p>Closed on Monday.</p>"),
    (
        "<p>To <a href=\"/a/\">us</a></p>",
        "<p>To <a href=\"/a/\">us</a></p>",
    ),
    ("<p>a<br>b</p>", "<p>a<br>b</p>"),
    ("<div><em>open", "<div><em>open</em></div>"),
    ("</div></body></html>after", "after"),
    ("<p>a</p></p-->", "<p>a</p>"),
    ("<p>a<!-- </body> --></p>", "<p>a</p>"),
    ("", ""),
];

/// Snippets that have what content may not have.
const REFUSED: [&str; 19] = [
    "<script>alert(1)</script>",
    "<p>a</p><script src=\"https://a.example/s.js\"></script>",
    "<p onclick=\"alert(1)\">a</p>",
    "<a href=\"javascript:alert(1)\">a</a>",
    "<img src=\"http://a.example/a.png\">",
    "<style>p{}</style>",
    "<iframe src=\"https://a.example/\"></iframe>",
    "<form action=\"/a\">a</form>",
    "<body class=\"a\">a",
    "<base href=\"https://a.example/\">",
    "<p>a</p><p title=\"a",
    "<title>a</title>",
    // What follows a comment that never ends would be a part of it.
    "<p>a</p><!-- a",
    "<!-- a --",
    "<!--!>a",
    "<p>a</p><!a",
    "<p>a</p><?a",
    "<p>a</p></\"a",
    "<p>a</p></",
];

/// A page in which `|` is before what has to be inserted at each of its places, in their order.
const PAGES: [(&str, [bool; 4]); 7] = [
    (
        "<!DOCTYPE html><html><head>|<title>a</title>|</head><body class=\"a\">|<p>b</p>|</body></html>",
        [true; 4],
    ),
    (
        "<html><HEAD lang=\"en\">|<title></head><body></title>|</HEAD>\n<Body title=\"</body>\">|b|</BODY></html>",
        [true; 4],
    ),
    (
        "<html><head>|<script>\"</head><body>\"</script><!-- </head> -->|</head>\
         <body>|<!-- </body> --><textarea></body></textarea><script>'</body>'</script>|</body>",
        [true; 4],
    ),
    (
        "<html><head>|<meta name=\"a\" content=\"</head><body>\">|</head><body>|写</body>真|</body></html>",
        [true; 4],
    ),
    ("<title>a</title><p>b</p>", [false; 4]),
    ("<html><body>|<p>b</p>", [false, false, true, false]),
    ("", [false; 4]),
];

/// Pages, and the links in each that say what its address is.
const CANONICAL: [(&str, &[&str]); 6] = [
    (
        "<html><head><link rel=\"canonical\" href=\"/a/\"></head><body></body></html>",
        &["<link rel=\"canonical\" href=\"/a/\">"],
    ),
    (
        "<head><LINK href=\"/a>/\" REL=\" Canonical \"><title>a</title><link rel=\"canonical\" href=\"/b/\"/></head>",
        &[
            "<LINK href=\"/a>/\" REL=\" Canonical \">",
            "<link rel=\"canonical\" href=\"/b/\"/>",
        ],
    ),
    (
        "<head><link rel=\"alternate\" href=\"/a/\"><link rel=\"canonical next\" href=\"/a/\"><link href=\"/a/\"></head>",
        &[],
    ),
    (
        "<head><title><link rel=\"canonical\"></title><!-- <link rel=\"canonical\"> --><meta name=\"a\" content=\"<link rel=canonical>\"></head>",
        &[],
    ),
    (
        "<head></head><body><link rel=\"canonical\" href=\"/a/\"></body>",
        &[],
    ),
    ("<link rel=\"canonical\" href=\"/a/\">", &[]),
];

/// Whether `markup` finds the links that say what the address of each page is, whole.
fn finds_canonical(markup: &impl InsertionMarkup) -> bool {
    CANONICAL.iter().all(|(page, expected)| {
        let found = markup.places(page).canonical;
        let found = found.into_iter().map(|place| page.get(place));
        found.eq(expected.iter().map(|link| Some(*link)))
    })
}

/// The page of `marked` without its marks, and where they were.
fn page(marked: &str, has: [bool; 4]) -> (String, PagePlaces) {
    let mut parts = marked.split('|');
    let mut page = parts.next().unwrap_or_default().to_owned();
    let mut at = has.map(|has| {
        has.then(|| {
            let offset = page.len();
            page.push_str(parts.next().unwrap_or_default());
            offset
        })
    });
    let places = PagePlaces {
        head_start: at[0].take(),
        head_end: at[1].take(),
        body_start: at[2].take(),
        body_end: at[3].take(),
        canonical: Vec::new(),
    };
    (page, places)
}

/// Whether `markup` finds what each page has.
fn finds(markup: &impl InsertionMarkup) -> bool {
    PAGES.iter().all(|(marked, has)| {
        let (page, expected) = page(marked, *has);
        let found = markup.places(&page);
        Place::ALL
            .iter()
            .all(|place| found.at(*place) == expected.at(*place))
    })
}

/// Checks through the port only that `markup` follows the rules of
/// specs/026-plugin-response-proposals contracts/library-api.md.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(markup: &impl InsertionMarkup) -> Result<(), String> {
    let permitted = PermittedHtml::built_in();
    let snippet = |html: &str| markup.snippet(html, &permitted);
    let video = ElementName::parse("video").and_then(|name| {
        PermittedHtml::built_in().with(BTreeSet::new(), [(name, BTreeSet::new())].into())
    });
    let own = video.is_ok_and(|own| {
        markup.snippet("<video>a</video>", &own).as_deref() == Some("<video>a</video>")
            && snippet("<video>a</video>").is_none()
    });
    verdict(
        "InsertionMarkup",
        [
            (
                WHOLE
                    .iter()
                    .all(|(html, whole)| snippet(html).as_deref() == Some(whole)),
                "a permitted snippet must be given whole by itself",
            ),
            (
                WHOLE
                    .iter()
                    .filter_map(|(html, _)| snippet(html))
                    .all(|whole| snippet(&whole).as_ref() == Some(&whole)),
                "its own result must be given unchanged",
            ),
            (
                REFUSED.iter().all(|html| snippet(html).is_none()),
                "what content may not have must be refused",
            ),
            (own, "what a site permits by itself must be permitted"),
            (
                finds(markup),
                "the places must be those of the document, and not of what looks like them",
            ),
            (
                finds_canonical(markup),
                "each link of the head that is only `canonical` must be found, whole",
            ),
        ],
    )
}
