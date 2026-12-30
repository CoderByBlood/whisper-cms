//! What a plugin's HTML becomes, and where the places of a page are, as a browser reads both
//! (specs/026-plugin-response-proposals research R3, R5).

use std::collections::BTreeMap;

use adapter_markup::Insertions;
use application::proposals::{InsertionMarkup as _, PagePlaces};
use domain::html::{AttributeName, PermittedHtml};
use domain::proposal::Place;
use proptest::prelude::*;
use proptest::sample::select;

use testkit::tree::{Part, element, read};

fn snippet(html: &str) -> Option<String> {
    Insertions.snippet(html, &PermittedHtml::built_in())
}

#[test]
fn a_snippet_is_whole_and_keeps_its_headings_and_identifiers() {
    for (html, whole) in [
        ("<h2>More</h2>", "<h2>More</h2>"),
        ("<h2 id=\"a\">More</h2>", "<h2 id=\"a\">More</h2>"),
        ("<li>a<ul><li>b", "a<ul><li>b</li></ul>"),
        ("a & b < c", "a &amp; b &lt; c"),
        (
            "<input type=\"checkbox\" disabled>",
            "<input type=\"checkbox\" disabled=\"\">",
        ),
    ] {
        assert_eq!(snippet(html).as_deref(), Some(whole), "{html}");
    }
}

#[test]
fn a_snippet_with_anything_that_is_not_permitted_is_refused() {
    let attributes = many_attributes(101);
    for html in [
        "<plaintext>a",
        "<p>a</p><PLAINTEXT>",
        "<p>a</p><a href=\"/b\"",
        "<p>a</p></p",
        "<p style=\"color: red\">a</p>",
        "<input type=\"password\">",
        "<img srcset=\"/a.png 1x, http://b.example/b.png 2x\">",
        "<svg><a href=\"/a\">a</a></svg>",
        "<textarea>a",
        &format!("<b{attributes}>a</b>"),
        &"<div>".repeat(101),
        &format!(
            "<p><b title=\"{}\">{}",
            "a".repeat(1_000),
            "<p>a".repeat(1_100)
        ),
    ] {
        assert_eq!(snippet(html), None, "{}", html.get(..60).unwrap_or(html));
    }
}

#[test]
fn a_tag_of_a_snippet_has_at_most_a_hundred_attributes() {
    let tag = |count: usize| snippet(&format!("<b{}>a</b>", " title=x".repeat(count)));
    assert_eq!(tag(100).as_deref(), Some("<b title=\"x\">a</b>"));
    assert_eq!(tag(101), None);
}

/// In `<svg>` a style has elements, and after it, or beside one that is closed at once, it has text.
#[test]
fn a_page_ends_where_a_browser_sees_the_end() {
    let end = |page: &str| Insertions.places(page).body_end;
    let page = "<head></head><body><svg><style></svg>";
    assert_eq!(end(&format!("{page}</body>")), Some(page.len()));
    for page in [
        "<head></head><body><svg/><script>'</body>'</script>",
        "<head></head><body><svg></svg><script>'</body>'</script>",
    ] {
        assert_eq!(end(page), None, "{page}");
    }
}

#[test]
fn a_style_that_a_site_permits_sets_only_the_properties_of_content() {
    let everywhere = AttributeName::parse("style").into_iter().collect();
    let permitted = PermittedHtml::built_in().with(everywhere, BTreeMap::new());
    let snippet = |style: &str| {
        let html = format!("<p style=\"{style}\">a</p>");
        let permitted = permitted.as_ref().ok()?;
        Insertions.snippet(&html, permitted)
    };
    assert_eq!(
        snippet("color: red;").as_deref(),
        Some("<p style=\"color:red\">a</p>")
    );
    for style in [
        "position: fixed",
        "Color: red",
        "color: red; z-index: 9",
        "color: url(/a)",
    ] {
        assert_eq!(snippet(style), None, "{style}");
    }
}

#[test]
fn a_page_with_a_tag_of_very_many_attributes_has_no_places() {
    let page = |count: usize| {
        let attributes = many_attributes(count);
        format!("<head></head><body{attributes}></body>")
    };
    assert!(Insertions.places(&page(1_000)).body_start.is_some());
    assert_eq!(Insertions.places(&page(1_001)), PagePlaces::default());
}

/// `count` attributes of a tag, each with a name of its own.
fn many_attributes(count: usize) -> String {
    let names = (0..count).map(|number| format!(" a{number}"));
    names.collect::<Vec<_>>().concat()
}

/// What a page may have in its head.
const IN_HEAD: [&str; 12] = [
    "<title></head><body></title>",
    "<TITLE>a</TITLE>",
    "<script>\"</head>\"</script>",
    "<script><!-- <script></script></head> --></script>",
    "<style></head><head></style>",
    "<noscript></head></noscript>",
    "<!-- </head><body> -->",
    "<!--><meta name=\"a\">",
    "<meta name=\"</head>\" content='<body>'>",
    "<link rel=icon href=/a>",
    "\n",
    "<template><p></body></template>",
];

/// What a page may have in its body.
const IN_BODY: [&str; 20] = [
    "a",
    "<p>b</p>",
    "<p>open",
    "<header>c</header>",
    "<!-- </body> -->",
    "<!d </body>",
    "<textarea></body></textarea>",
    "<script>'</body>'</script>",
    "<xmp></body></xmp>",
    "<a title=\"</body>\">d</a>",
    "<a title='</head' href=</body>e</a>",
    "<svg><title>f</title><style>g</style></svg>",
    "<svg/>",
    "<svg><style><a title=\"</style></body>\"></a></style></svg>",
    "<math><mi>h</mi></math>",
    "<table><tr><td>i</td></tr></table>",
    "<body class=\"j\">",
    "</p>",
    "< /body>",
    "写真\u{0}\r\n",
];

fn some_of(parts: &'static [&'static str]) -> impl Strategy<Value = String> {
    prop::collection::vec(select(parts), 0..8).prop_map(|parts| parts.concat())
}

/// `page` with a comment at each of its places, which has the name of the place.
fn marked(page: &str, places: &PagePlaces) -> String {
    let mut marked = String::new();
    let mut from = 0;
    for place in Place::ALL {
        let at = places.at(*place).unwrap_or(from);
        marked.push_str(page.get(from..at).unwrap_or_default());
        marked.extend(["<!--", &format!("{place:?}"), "-->"]);
        from = at;
    }
    marked + page.get(from..).unwrap_or_default()
}

fn mark(place: Place) -> Part {
    Part::Comment(format!("{place:?}"))
}

proptest! {
    #[test]
    fn the_places_are_those_of_the_tree_that_a_browser_makes(
        head in some_of(&IN_HEAD),
        body in some_of(&IN_BODY),
        opens in select(&["<body>", "<BODY\nclass='a>b'>", "<body title=\"</head>\">"][..]),
        closes in select(&["</body></html>", "</Body ></html>", "</body>"][..]),
    ) {
        let page = format!("<!DOCTYPE html><html><head lang=a>{head}</head>\n{opens}{body}{closes}");
        let places = Insertions.places(&page);
        prop_assert!(Place::ALL.iter().all(|place| places.at(*place).is_some()), "{places:?}");
        let tree = read(&marked(&page, &places));
        let ends = |name: &str| {
            let parts = element(&tree, name).map_or(&[][..], Part::parts);
            (parts.first().cloned(), parts.last().cloned())
        };
        let (first, last) = ends("head");
        prop_assert_eq!(first, Some(mark(Place::HeadStart)));
        prop_assert_eq!(last, Some(mark(Place::HeadEnd)));
        prop_assert_eq!(ends("body").0, Some(mark(Place::BodyStart)));
        // What is open at the end of the page holds the mark, as it holds everything there.
        let all = tree.all();
        let body_end = all.iter().position(|part| **part == mark(Place::BodyEnd));
        prop_assert_eq!(body_end, Some(all.len() - 1));
        let marks = |text: &str| Place::ALL.iter().any(|place| format!("{place:?}") == text);
        prop_assert_eq!(tree.without(&marks), read(&page).without(&marks));
    }

    #[test]
    fn a_page_is_the_same_tree_around_a_snippet(body in some_of(&IN_BODY)) {
        if let Some(whole) = snippet(&body) {
            let page = |inside: &str| {
                read(&format!("<head></head><body><hr>{inside}<!--end--><hr></body>"))
            };
            let tree = page(&whole);
            let parts = element(&tree, "body").map_or(&[][..], Part::parts);
            let ends = [parts.first().map(Part::name), parts.last().map(Part::name)];
            prop_assert_eq!(ends, [Some("hr"), Some("hr")]);
            prop_assert_eq!(parts.iter().rev().nth(1), Some(&Part::Comment("end".to_owned())));
            prop_assert_eq!(snippet(&whole), Some(whole));
        }
    }
}

/// specs/038-sitemaps-discovery research R13.
#[test]
fn the_links_that_say_the_address_of_a_page_are_those_a_browser_sees_in_its_head() {
    let link = "<link rel=canonical href=/a/>";
    let found = |page: &str| {
        let places = Insertions.places(page).canonical;
        let links = places.into_iter().map(|at| page.get(at).map(str::to_owned));
        links.collect::<Option<Vec<_>>>().unwrap_or_default()
    };
    for page in [
        format!("<head>{link}</head>"),
        // The head ends where the body begins, or never.
        format!("<head>{link}<body>{link}</body>"),
        format!("<head>{link}"),
        format!("<head><script>'{link}'</script>{link}</head><!-- {link} -->"),
        format!("<HEAD\n>{link}</hEad >{link}"),
        format!("<head><svg><title></svg></title>{link}</head>"),
    ] {
        assert_eq!(found(&page), [link], "{page}");
    }
    let odd = "<link rel='canonical' rel='next' href='>'>";
    assert_eq!(found(&format!("<head>{odd}{link}</head>")), [odd, link]);
    for page in [
        // Without its end it is no tag, and what looks like the head is none.
        "<head><link rel=canonical href=/a/".to_owned(),
        format!("<header>{link}</header>"),
        format!("<head><links rel=canonical></head>{link}"),
        format!(
            "<head><link{} rel=canonical></head>",
            many_attributes(1_001)
        ),
    ] {
        assert_eq!(
            found(&page),
            Vec::<String>::new(),
            "{}",
            page.get(..60).unwrap_or(&page)
        );
    }
}

proptest! {
    /// A feed's texts without tags and references are not cleaned, as nothing in them could be refused or changed
    /// but how it is written (specs/089-page-feed-repairs research R11).
    #[test]
    fn a_text_without_tags_and_references_is_always_a_snippet(
        text in "[^<&\0\u{feff}]{0,300}|[ \r\n\t>\"'=/a-c-]{0,300}|a{0,9000}",
    ) {
        let clean = snippet(&text);
        prop_assert!(clean.is_some());
        let clean = clean.unwrap();
        prop_assert_eq!(domain::html::whole(&clean, "-", "-"), clean.clone());
        let read = clean.replace("&gt;", ">").replace("&nbsp;", "\u{a0}");
        prop_assert_eq!(read, text.replace("\r\n", "\n").replace('\r', "\n"));
    }
}
