//! Menus: their names, entries, and limits, and what visitors see of them
//! (specs/034-navigation-menus data-model.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::BTreeMap;

use domain::address::AddressKey;
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, SiteConfiguration,
    SiteTitle, TimeZoneName,
};
use domain::content::{ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath};
use domain::menu::{
    Entry, Label, LeadsTo, LocationName, Menu, MenuAddress, MenuName, MenuTarget, Menus, Seen,
    ShownEntry,
};
use proptest::prelude::*;

fn page(path: &str) -> MenuTarget {
    MenuTarget::Item(ContentId::new(
        ContentKind::Page,
        ContentPath::new(path).unwrap(),
    ))
}

fn address(text: &str) -> MenuTarget {
    MenuTarget::Address(MenuAddress::new(text).unwrap())
}

fn label(text: &str) -> Option<Label> {
    let label = Label::new(text);
    assert!(label.is_ok(), "{text}");
    label.ok()
}

fn entry(label: Option<Label>, target: Option<MenuTarget>, below: Vec<Entry>) -> Entry {
    Entry::new(label, target, below).unwrap()
}

/// A link with a label of its own.
fn link(text: &str) -> Entry {
    entry(label(text), Some(address(&format!("/{text}/"))), Vec::new())
}

fn menu(entries: Vec<Entry>) -> Menu {
    Menu::new(entries).unwrap()
}

/// The labels of `entries` with those below them in brackets.
fn outline(entries: &[ShownEntry]) -> String {
    let one = |entry: &ShownEntry| match outline(&entry.below) {
        below if below.is_empty() => entry.label.clone(),
        below => format!("{}[{below}]", entry.label),
    };
    entries.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// Sees every target but the pages below `hidden/`.
fn see(target: &MenuTarget) -> Option<Seen> {
    let name = match target {
        MenuTarget::Item(id) => id.path().as_str().to_owned(),
        other => format!("{other:?}"),
    };
    (!name.starts_with("hidden")).then(|| Seen {
        address: format!("https://example.com/{name}/"),
        name: format!("The {name}"),
    })
}

#[test]
fn names_are_short_words_that_begin_with_a_letter() {
    let longest = "a".repeat(32);
    for name in ["main", "a", "side-bar_2", &longest] {
        assert_eq!(MenuName::new(name).unwrap().as_str(), name);
    }
    for name in ["primary", "below_article2", &longest] {
        let checked = LocationName::new(name).unwrap();
        assert_eq!((checked.as_str(), checked.to_string()), (name, name.into()));
    }
    let too_long = "a".repeat(33);
    for name in ["", "2nd", "_a", "-a", "Main", "a b", "a.b", "é", &too_long] {
        let refused = MenuName::new(name).unwrap_err().to_string();
        assert!(refused.contains("starting with a letter"), "{name}");
        assert!(LocationName::new(name).is_err(), "{name}");
    }
    assert!(LocationName::new("side-bar").is_err());
    assert_eq!(
        LocationName::primary(),
        LocationName::new("primary").unwrap()
    );
}

#[test]
fn labels_are_one_line_that_keeps_its_direction() {
    let longest = "é".repeat(Label::MAX);
    for text in ["About us", "<b>&amp;", "اتصل بنا", &longest] {
        assert_eq!(Label::new(text).unwrap().as_str(), text);
    }
    assert_eq!(Label::new(""), Err(InvalidValue::Empty));
    let too_long = InvalidValue::TooLong {
        max: 200,
        found: 201,
    };
    assert_eq!(Label::new(&"é".repeat(201)), Err(too_long));
    assert_eq!(Label::new(" a"), Err(InvalidValue::SurroundingWhitespace));
    assert_eq!(Label::new("a\nb"), Err(InvalidValue::ControlCharacter));
    let turned = InvalidValue::DirectionCharacter;
    assert_eq!(Label::new("a\u{202e}b"), Err(turned));
}

#[test]
fn addresses_follow_the_rules_of_links_in_content() {
    let longest = format!("/{}", "a".repeat(1_999));
    for text in [
        "/",
        "/shop/?sort=price#boats",
        "https://example.org/a",
        "http://example.org/",
        "mailto:a@example.org",
        "tel:+31201234567",
        &longest,
    ] {
        assert_eq!(MenuAddress::new(text).unwrap().as_str(), text);
    }
    for text in [
        "",
        "#top",
        "about/",
        "//example.org/",
        "javascript:alert(1)",
        "data:text/html,x",
        "https://ann@example.org/",
        "https://ann:x@example.org/",
        "/a\\b",
        " /a",
        "/a\n",
    ] {
        let refused = MenuAddress::new(text).unwrap_err().to_string();
        assert!(refused.starts_with("must be a path on the site"), "{text}");
    }
    let too_long = InvalidValue::TooLong {
        max: 2_000,
        found: 2_001,
    };
    assert_eq!(MenuAddress::new(&format!("{longest}a")), Err(too_long));
}

#[test]
fn an_entry_has_something_to_read_and_somewhere_to_go() {
    let about = entry(None, Some(page("about")), Vec::new());
    assert_eq!(
        (about.label(), about.target()),
        (None, Some(&page("about")))
    );
    assert_eq!(about.below(), []);
    let heading = entry(label("More"), None, vec![about.clone()]);
    assert_eq!((heading.count(), heading.levels()), (2, 2));
    for (label, target, below, reason) in [
        (label("More"), None, vec![], "neither a target nor entries"),
        (None, None, vec![], "neither a target nor entries"),
        (None, None, vec![about], "no target to be named after"),
        (None, Some(address("/a")), vec![], "an address has no name"),
    ] {
        let refused = Entry::new(label, target, below).unwrap_err().to_string();
        assert!(refused.contains(reason), "{refused}");
    }
}

/// `levels` entries, each below the one before.
fn deep(levels: usize) -> Entry {
    (1..levels).fold(link("last"), |below, level| {
        entry(label(&format!("level{level}")), None, vec![below])
    })
}

#[test]
fn a_menu_has_at_most_five_hundred_entries_on_five_levels() {
    assert_eq!(Menu::new(Vec::new()), Ok(Menu::default()));
    let full = vec![entry(label("all"), None, vec![link("one"); 499])];
    assert!(Menu::new(full.clone()).is_ok());
    let more = full.into_iter().chain([link("more")]).collect();
    assert_eq!(Menu::new(more), Err(InvalidValue::TooMany { max: 500 }));
    assert!(Menu::new(vec![deep(5)]).is_ok());
    let deeper = Menu::new(vec![link("one"), deep(6)]);
    assert_eq!(deeper, Err(InvalidValue::TooDeep { max: 5 }));
}

#[test]
fn every_entry_has_a_place() {
    let nested = entry(label("b"), None, vec![link("c"), link("d")]);
    let menu = menu(vec![link("a"), nested, link("e")]);
    let places: Vec<String> = menu
        .walk()
        .iter()
        .map(|(place, entry)| format!("{place}={}", entry.label().unwrap().as_str()))
        .collect();
    assert_eq!(
        places,
        [
            "[0]=a",
            "[1]=b",
            "[1].below[0]=c",
            "[1].below[1]=d",
            "[2]=e"
        ]
    );
    assert_eq!(menu.walk()[3].0.steps(), [1, 1]);
}

#[test]
fn a_site_has_menus_and_assigns_them() {
    let name = |text: &str| MenuName::new(text).unwrap();
    let location = |text: &str| LocationName::new(text).unwrap();
    let menus = BTreeMap::from([(name("main"), menu(vec![link("a")]))]);
    let assigned = BTreeMap::from([
        (location("footer"), name("main")),
        (location("primary"), name("main")),
    ]);
    let site = Menus::new(menus.clone(), assigned.clone()).unwrap();
    assert_eq!((site.all(), site.assigned()), (&menus, &assigned));
    assert_eq!(site.at(&location("footer")), menus.get(&name("main")));
    assert_eq!(site.at(&location("side")), None);
    let unknown = Menus::new(menus, BTreeMap::from([(location("side"), name("other"))]));
    let error = InvalidValue::UnknownMenu {
        menu: name("other"),
    };
    assert_eq!(
        error.to_string(),
        "names menu `other`, which does not exist"
    );
    assert_eq!(unknown, Err(error));
    let many = |count: usize| {
        let all = (0..count).map(|n| (name(&format!("m{n}")), Menu::default()));
        Menus::new(all.collect(), BTreeMap::new())
    };
    assert!(many(32).is_ok());
    assert_eq!(many(33), Err(InvalidValue::TooMany { max: 32 }));
}

#[test]
fn visitors_see_labels_names_and_addresses() {
    let menu = menu(vec![
        entry(None, Some(page("about")), Vec::new()),
        entry(label("Us"), Some(page("team")), Vec::new()),
        entry(label("Cart"), Some(address("/cart?a#b")), Vec::new()),
    ]);
    let asked = RefCell::new(0);
    let shown = menu.shown(|target| {
        *asked.borrow_mut() += 1;
        see(target)
    });
    let of = |label: &str, address: &str| ShownEntry {
        label: label.into(),
        address: Some(address.into()),
        below: Vec::new(),
    };
    assert_eq!(
        shown,
        [
            of("The about", "https://example.com/about/"),
            of("Us", "https://example.com/team/"),
            of("Cart", "/cart?a#b"),
        ]
    );
    // An address as written is nobody's question.
    assert_eq!(asked.into_inner(), 2);
}

#[test]
fn an_entry_that_is_not_seen_takes_what_is_below_it_along() {
    let hidden = |below| entry(None, Some(page("hidden/x")), below);
    for (entries, outline_of) in [
        (vec![link("a"), hidden(vec![link("b")]), link("c")], "a c"),
        // A heading with nothing left goes too, on every level.
        (
            vec![entry(
                label("H"),
                None,
                vec![entry(label("I"), None, vec![hidden(vec![])])],
            )],
            "",
        ),
        (
            vec![entry(label("H"), None, vec![hidden(vec![]), link("b")])],
            "H[b]",
        ),
        // A target of its own keeps an entry.
        (
            vec![entry(None, Some(page("a")), vec![hidden(vec![])])],
            "The a",
        ),
        (vec![], ""),
    ] {
        assert_eq!(outline(&menu(entries).shown(see)), outline_of);
    }
}

/// A site without anything of its own.
fn plain_site() -> SiteConfiguration {
    let production = EnvironmentName::new("production").unwrap();
    let main = BranchName::new("main").unwrap();
    SiteConfiguration::new(
        SiteTitle::new("Example").unwrap(),
        None,
        BaseAddress::parse("https://example.com/").unwrap(),
        TimeZoneName::utc(),
        Environments::new(BTreeMap::from([(production, main)])).unwrap(),
    )
}

/// Random entries, some of which nobody sees.
fn entries() -> impl Strategy<Value = Vec<Entry>> {
    let target = prop_oneof![
        Just(None),
        "[a-c]".prop_map(|name| Some(page(&name))),
        "[a-c]".prop_map(|name| Some(page(&format!("hidden/{name}")))),
        "[a-c]".prop_map(|name| Some(address(&format!("/{name}")))),
    ];
    let leaf = target.clone().prop_map(|target| (target, Vec::new()));
    let made = |(target, below): (Option<MenuTarget>, Vec<Entry>)| {
        Entry::new(label("x"), target, below).ok()
    };
    let one = leaf.prop_map(made).prop_recursive(4, 60, 4, move |inner| {
        let below = proptest::collection::vec(inner, 0..4);
        let below = below.prop_map(|all| all.into_iter().flatten().collect());
        (target.clone(), below).prop_map(made)
    });
    proptest::collection::vec(one, 0..5).prop_map(|all| all.into_iter().flatten().collect())
}

/// `entries` without what nobody sees, as if nobody had written it.
fn without(entries: &[Entry]) -> Vec<Entry> {
    let seen = entries.iter().filter(|entry| {
        entry.target().is_none_or(|target| match target {
            MenuTarget::Item(_) => see(target).is_some(),
            _ => true,
        })
    });
    seen.filter_map(|entry| {
        let below = without(entry.below());
        Entry::new(entry.label().cloned(), entry.target().cloned(), below).ok()
    })
    .collect()
}

proptest! {
    #[test]
    fn what_is_not_seen_is_as_if_it_was_never_written(entries in entries()) {
        let written = menu(entries.clone()).shown(see);
        prop_assert_eq!(written, menu(without(&entries)).shown(|target| {
            // None of the targets that are left is hidden.
            Some(see(target).unwrap())
        }));
    }

    #[test]
    fn no_text_makes_an_address_panic(text in ".*", base in "(/[a-z]{1,3}){0,2}") {
        let base = BaseAddress::parse(&format!("https://example.com{base}/")).unwrap();
        let _ = LeadsTo::of(&text, &base);
        let _ = MenuAddress::new(&text);
    }
}

#[test]
fn an_address_leads_to_a_page() {
    let base = BaseAddress::parse("https://example.com/blog/").unwrap();
    let key = |segments: &[&str]| -> AddressKey {
        domain::address::Address::new(segments).unwrap().key()
    };
    let is = |address: &str, segments: &[&str], query: Option<&str>| {
        LeadsTo::of(address, &base).is_some_and(|leads| leads.is(&key(segments), query))
    };
    // Written in any way that leads there.
    for address in [
        "/blog/caf%C3%A9/",
        "/blog/café",
        "/blog/CAFÉ/",
        "https://example.com/blog/caf%c3%a9",
    ] {
        assert!(is(address, &["café"], None), "{address}");
        assert!(is(address, &["café"], Some("x=1")), "{address}");
        assert!(!is(address, &["tea"], None), "{address}");
    }
    assert!(is("/blog/", &[], None));
    // With a query only on the same request.
    assert!(is("/blog/a/?x=1", &["a"], Some("x=1")));
    assert!(!is("/blog/a/?x=1", &["a"], Some("x=2")));
    assert!(!is("/blog/a/?x=1", &["a"], None));
    // To a part of a page, outside the site, elsewhere, and nowhere.
    for address in [
        "/blog/a/#b",
        "/a/",
        "https://example.org/blog/a/",
        "mailto:a@example.com",
        "/blog/%zz",
    ] {
        assert_eq!(LeadsTo::of(address, &base), None, "{address}");
    }
}

#[test]
fn the_fingerprint_has_every_choice_of_a_menu() {
    let term = TermId::new(TaxonomySlug::tags(), TermPath::new("rust").unwrap());
    let name = |text: &str| MenuName::new(text).unwrap();
    let with = |entries: Vec<Entry>, location: Option<&str>| {
        let menus = BTreeMap::from([(name("main"), menu(entries))]);
        let assigned = location
            .map(|location| (LocationName::new(location).unwrap(), name("main")))
            .into_iter()
            .collect();
        let site = plain_site();
        let site = site.with_menus(Menus::new(menus, assigned).unwrap());
        assert_eq!(site.menus().all().len(), 1);
        site.fingerprint()
    };
    let one = |label: Option<Label>, target| vec![entry(label, Some(target), Vec::new())];
    let nested = entry(label("a"), None, vec![link("b")]);
    let all = [
        plain_site().fingerprint(),
        with(vec![], None),
        with(vec![], Some("primary")),
        with(vec![], Some("footer")),
        with(one(None, MenuTarget::FrontPage), None),
        with(one(None, page("a")), None),
        with(one(label("a"), page("a")), None),
        with(one(None, MenuTarget::Term(term)), None),
        with(one(None, MenuTarget::Listing(ContentKind::Post)), None),
        with(one(label("a"), address("/a")), None),
        with(vec![nested], None),
        with(vec![link("a"), link("b")], None),
        with(vec![link("b"), link("a")], None),
    ];
    for (index, one) in all.iter().enumerate() {
        let same = all.iter().filter(|other| *other == one).count();
        assert_eq!(same, 1, "{index}");
    }
    let empty = plain_site().with_menus(Menus::default());
    assert_eq!(empty.fingerprint(), all[0]);
}
