//! The plain reading of the rules is itself right for what is written in the spec.

use testkit::plain_menus::{
    BOATS, PlainEntry, PlainPage, PlainSite, PlainTarget, plain_menu, random_entries, random_site,
};

fn page(parent: Option<usize>, from: Option<u8>) -> PlainPage {
    PlainPage { parent, from }
}

/// An entry with the label of its target, and `below` below it.
fn entry(target: PlainTarget, below: Vec<PlainEntry>) -> PlainEntry {
    PlainEntry {
        label: None,
        target,
        below,
    }
}

fn heading(label: &str, below: Vec<PlainEntry>) -> PlainEntry {
    PlainEntry {
        label: Some(label.to_owned()),
        ..entry(PlainTarget::Nowhere, below)
    }
}

fn leaf(target: PlainTarget) -> PlainEntry {
    entry(target, Vec::new())
}

/// What visitors see, a line for each entry: `*` for the current one, `+` for one above it.
fn lines(site: &PlainSite, entries: &[PlainEntry], day: u8, here: Option<&str>) -> Vec<String> {
    let shown = plain_menu(site, entries, day, here).into_iter();
    shown
        .map(|(depth, label, address, current, above)| {
            let marks = "*".repeat(current.into()) + &"+".repeat(above.into());
            let address = address.unwrap_or_default();
            format!("{}{marks}{label} {address}", "-".repeat(depth))
        })
        .collect()
}

#[test]
fn what_is_hidden_takes_what_is_below_it_along_and_empty_headings_go() {
    let site = PlainSite {
        pages: vec![
            page(None, Some(0)),
            page(None, None),
            page(Some(1), Some(0)),
            page(Some(0), Some(5)),
        ],
        first: Some(5),
        ..PlainSite::default()
    };
    let menu = [
        entry(
            PlainTarget::Page(1),
            vec![leaf(PlainTarget::Page(0)), leaf(PlainTarget::Front)],
        ),
        heading("H", vec![leaf(PlainTarget::Page(2))]),
        heading("G", vec![heading("I", vec![leaf(PlainTarget::Page(3))])]),
        leaf(PlainTarget::Page(9)),
        leaf(PlainTarget::Category("gone")),
        leaf(PlainTarget::Category("boats")),
        leaf(PlainTarget::Hot),
        leaf(PlainTarget::Recipes),
    ];
    assert_eq!(lines(&site, &menu, 4, None), [format!("boats {BOATS}")]);
    assert_eq!(
        lines(&site, &menu, 5, Some("/p0/p3/")),
        [
            "+G ".to_owned(),
            "-+I ".to_owned(),
            "--*Page 3 /p0/p3/".to_owned(),
            format!("boats {BOATS}"),
            "hot /tag/hot/".to_owned(),
            "Recipes /recipes/".to_owned(),
        ]
    );
}

#[test]
fn the_front_page_and_the_posts_follow_the_moment() {
    let site = |front, posts| PlainSite {
        pages: vec![page(None, front), page(None, posts)],
        front: Some((0, Some(1))),
        first: None,
    };
    let menu = [leaf(PlainTarget::Posts), leaf(PlainTarget::Page(0))];
    let seen = |site, day| lines(&site, &menu, day, None);
    assert_eq!(seen(site(Some(3), Some(0)), 2), ["Posts /"]);
    let both = ["Posts /p1/", "Page 0 /"];
    assert_eq!(seen(site(Some(3), Some(0)), 3), both);
    assert_eq!(seen(site(Some(0), Some(3)), 2), ["Page 0 /"]);
}

#[test]
fn an_address_is_marked_by_its_page_and_query_and_never_with_a_section() {
    let site = PlainSite::default();
    let marked = |address: &'static str, here| {
        let menu = [leaf(PlainTarget::Address(address))];
        lines(&site, &menu, 1, Some(here))
            .iter()
            .any(|line| line.starts_with('*'))
    };
    for (address, here, current) in [
        ("/p0", "/p0/", true),
        ("/P0/", "/p0/?b=1", true),
        ("https://example.com/", "/", true),
        ("https://other.example/p0/", "/p0/", false),
        ("/p0/#team", "/p0/", false),
        ("/p0/?a=1", "/p0/", false),
        ("/p0/?a=1", "/p0/?a=1", true),
        ("/p0/?a=1", "/p0/?a=2", false),
        ("mailto:ana@example.com", "/", false),
    ] {
        assert_eq!(marked(address, here), current, "{address} on {here}");
    }
}

#[test]
fn random_menus_have_everything_that_the_rules_speak_of() {
    let mut state = 34;
    let (mut shown, mut hidden, mut current, mut levels) = (0, 0, 0, 0);
    for _ in 0..500 {
        let site = random_site(&mut state);
        assert!(site.pages.len() >= 2);
        let menu = random_entries(&mut state, 5);
        let seen = plain_menu(&site, &menu, 10, Some("/"));
        let all = lines(&site, &menu, 30, None).len();
        shown += usize::from(!seen.is_empty());
        hidden += usize::from(seen.len() < all);
        current += seen.iter().filter(|entry| entry.3).count();
        levels = levels.max(seen.iter().map(|entry| entry.0).max().unwrap_or_default());
    }
    assert!(
        shown > 200 && hidden > 10 && current > 50,
        "{shown} {hidden} {current}"
    );
    assert_eq!(levels, 4);
}
