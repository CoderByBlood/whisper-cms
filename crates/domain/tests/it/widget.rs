//! Widgets: their names, settings, and limits, and what visitors see of them
//! (specs/035-theme-regions-widgets data-model.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, SiteConfiguration,
    SiteTitle, TimeZoneName,
};
use domain::content::{ContentKind, TaxonomySlug, TermId, TermPath};
use domain::html::RenderedContent;
use domain::menu::{LocationName, MenuName, ShownEntry};
use domain::template::CleanedHtml;
use domain::widget::{
    Count, Heading, Kind, Link, Periods, PluginWidget, Regions, Shown, ShownDate, ShownItem,
    ShownPeriod, ShownTag, ShownTerm, Title, Widget, WidgetHtml, WidgetName, sizes,
};
use proptest::prelude::*;

fn region(name: &str) -> LocationName {
    LocationName::new(name).unwrap()
}

fn taxonomy(slug: &str) -> TaxonomySlug {
    TaxonomySlug::new(slug).unwrap()
}

fn widget(kind: Kind) -> Widget {
    let heading = Heading::Usual;
    Widget { heading, kind }
}

fn link(name: &str, address: &str) -> Link {
    let [name, address] = [name, address].map(str::to_owned);
    Link { name, address }
}

fn cleaned(html: &str) -> CleanedHtml {
    let html = html.to_owned();
    let outline = Vec::new();
    CleanedHtml::from(RenderedContent {
        html,
        outline,
        uses: Vec::new(),
    })
}

/// A site with `widgets` in its sidebar.
fn site(widgets: Vec<Widget>) -> SiteConfiguration {
    let production = EnvironmentName::new("production").unwrap();
    let main = BranchName::new("main").unwrap();
    let site = SiteConfiguration::new(
        SiteTitle::new("Example").unwrap(),
        None,
        BaseAddress::parse("https://example.com/").unwrap(),
        TimeZoneName::utc(),
        Environments::new(BTreeMap::from([(production, main)])).unwrap(),
    );
    if widgets.is_empty() {
        return site;
    }
    let regions = BTreeMap::from([(region("sidebar"), widgets)]);
    site.with_regions(Regions::new(regions).unwrap())
}

/// One widget of each kind, with settings that differ from each other.
fn each() -> Vec<Kind> {
    let boats = TermId::new(taxonomy("tags"), TermPath::new("boats").unwrap());
    vec![
        Kind::RecentPosts {
            kind: ContentKind::Post,
            term: None,
            count: Count::new(5).unwrap(),
            dates: false,
        },
        Kind::RecentPosts {
            kind: ContentKind::Post,
            term: Some(boats),
            count: Count::new(5).unwrap(),
            dates: false,
        },
        Kind::Categories {
            taxonomy: taxonomy("categories"),
            counts: false,
            nested: true,
        },
        Kind::Categories {
            taxonomy: taxonomy("categories"),
            counts: true,
            nested: false,
        },
        Kind::TagCloud {
            taxonomy: taxonomy("tags"),
            count: Count::new(45).unwrap(),
        },
        Kind::Search,
        Kind::Archives {
            by: Periods::Month,
            count: Count::new(12).unwrap(),
            counts: false,
        },
        Kind::Archives {
            by: Periods::Year,
            count: Count::new(12).unwrap(),
            counts: false,
        },
        Kind::Html(WidgetHtml::new("<p>a</p>").unwrap()),
        Kind::Menu(MenuName::new("main").unwrap()),
        Kind::Plugin(PluginWidget::parse("acme/shop:offers").unwrap()),
    ]
}

#[test]
fn names_and_titles_have_their_forms() {
    let longest = "a".repeat(32);
    for name in ["offers", "a", "top-10", &longest] {
        let checked = WidgetName::new(name).unwrap();
        assert_eq!((checked.as_str(), checked.to_string()), (name, name.into()));
    }
    let too_long = "a".repeat(33);
    for name in ["", "2nd", "-a", "Offers", "a_b", "a b", "é", &too_long] {
        let refused = WidgetName::new(name).unwrap_err().to_string();
        assert!(refused.contains("starting with a letter"), "{name}");
    }
    let longest = "é".repeat(200);
    for title in ["<b>&", "عروض", &longest] {
        assert_eq!(Title::new(title).unwrap().as_str(), title);
    }
    assert_eq!(Title::new(""), Err(InvalidValue::Empty));
    assert!(Title::new(&"é".repeat(201)).is_err());
    assert!(Title::new("a\nb").is_err());
}

#[test]
fn a_widget_of_a_plugin_is_named_with_its_plugin() {
    let offers = PluginWidget::parse("acme/shop:offers").unwrap();
    assert_eq!(offers.plugin.to_string(), "acme/shop");
    assert_eq!(offers.name.as_str(), "offers");
    for wrong in [
        "offers",
        "acme/shop",
        "acme:offers",
        "acme/shop:",
        "acme/shop:a:b",
        "/:a",
    ] {
        assert!(PluginWidget::parse(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn numbers_and_html_have_limits() {
    assert_eq!(Count::<120>::new(1).unwrap().get(), 1);
    assert_eq!(Count::<120>::new(120).unwrap().get(), 120);
    let refused = Err(InvalidValue::OutOfRange { min: 1, max: 120 });
    for number in [i64::MIN, -1, 0, 121, 256, 257, i64::MAX] {
        assert_eq!(Count::<120>::new(number), refused, "{number}");
    }
    assert_eq!(WidgetHtml::MAX, 16_384);
    let longest = "a".repeat(WidgetHtml::MAX);
    assert_eq!(WidgetHtml::new(&longest).unwrap().as_str(), longest);
    assert!(WidgetHtml::new(&format!("{longest}a")).is_err());
}

#[test]
fn a_site_can_fill_16_regions_with_32_widgets_each() {
    let widgets = |many| vec![widget(Kind::Search); many];
    let named = |many: usize| (0..many).map(|n| (region(&format!("r{n}")), widgets(1)));
    let all = Regions::new(named(16).collect()).unwrap();
    assert_eq!(all.all().len(), 16);
    let too_many = Err(InvalidValue::TooMany { max: 16 });
    assert_eq!(Regions::new(named(17).collect()), too_many);
    let one = |many| Regions::new(BTreeMap::from([(region("sidebar"), widgets(many))]));
    assert_eq!(one(33), Err(InvalidValue::TooMany { max: 32 }));
    let full = one(32).unwrap();
    assert_eq!(full.at(&region("sidebar")).len(), 32);
    assert_eq!(full.at(&region("footer")), []);
}

#[test]
fn every_kind_has_a_name_and_only_a_plugins_is_written_otherwise() {
    let kinds = each();
    let names: BTreeSet<_> = kinds.iter().map(Kind::name).collect();
    let mut expected = BTreeSet::from(Kind::CORE);
    expected.insert("plugin");
    assert_eq!(names, expected);
    for kind in &kinds {
        let written = match kind {
            Kind::Plugin(_) => "acme/shop:offers",
            core => core.name(),
        };
        assert_eq!(kind.written(), written);
    }
}

#[test]
fn every_change_of_a_widget_changes_the_fingerprint_and_no_widget_does_not() {
    let titled = |heading| Widget {
        heading,
        kind: Kind::Search,
    };
    let own = Heading::Own(Title::new("none").unwrap());
    let mut sites = vec![site(Vec::new())];
    sites.extend(each().into_iter().map(|kind| site(vec![widget(kind)])));
    sites.extend([Heading::None, own].map(|heading| site(vec![titled(heading)])));
    let [one, two] = [Kind::Search, Kind::Html(WidgetHtml::new("").unwrap())].map(widget);
    sites.push(site(vec![one.clone(), two.clone()]));
    sites.push(site(vec![two, one]));
    let prints: BTreeSet<_> = sites.iter().map(SiteConfiguration::fingerprint).collect();
    assert_eq!(prints.len(), sites.len());
    let none = site(Vec::new()).with_regions(Regions::default());
    assert_eq!(none.fingerprint(), site(Vec::new()).fingerprint());
}

#[test]
fn sizes_are_even_steps_from_the_fewest_to_the_most() {
    assert_eq!(sizes(&[]), Vec::<u8>::new());
    assert_eq!(sizes(&[3]), [1]);
    assert_eq!(sizes(&[1, 2, 3, 4, 5]), [1, 2, 3, 4, 5]);
    assert_eq!(sizes(&[0, u64::MAX, u64::MAX / 2]), [1, 5, 2]);
}

proptest! {
    #[test]
    fn more_items_never_make_a_smaller_tag(counts in prop::collection::vec(0_u64..500, 1..40)) {
        let sizes = sizes(&counts);
        let mut both: Vec<_> = counts.iter().zip(&sizes).collect();
        both.sort();
        prop_assert!(both.is_sorted_by_key(|(_, size)| **size));
        prop_assert_eq!(sizes.iter().min(), Some(&1));
        let differ = counts.iter().min() != counts.iter().max();
        prop_assert_eq!(sizes.iter().max(), Some(if differ { &5 } else { &1 }));
    }

    #[test]
    fn no_text_or_address_can_leave_its_place(name in "[<>&\"'a]{0,12}", address in "[<>&\"'a/]{0,12}") {
        let link = Link { name: name.clone(), address: address.clone() };
        let entry = ShownEntry { label: name.clone(), address: None, below: Vec::new() };
        let term = ShownTerm { link: link.clone(), count: None, below: Vec::new() };
        for shown in [Shown::Categories(vec![term]), Shown::Menu(vec![entry]), Shown::Search(address)] {
            let html = shown.plain(None, |_| true);
            // Each kind has a fixed number of tags and of quotes, whatever is in it.
            let same = match &shown {
                Shown::Categories(_) => "<ul><li><a href=\"\" aria-current=\"\"><bdi></bdi></a></li></ul>",
                Shown::Menu(_) => "<ul><li><bdi></bdi></li></ul>",
                _ => "<form action=\"\"><label><span></span><input type=\"\" name=\"\" maxlength=\"\">\
                      </label><button type=\"\"></button></form>",
            };
            for character in ['<', '>', '"'] {
                let count = |text: &str| text.matches(character).count();
                prop_assert_eq!(count(html.as_str()), count(same), "{}", html.as_str());
            }
        }
    }
}

/// A list with a term below another.
fn terms(count: Option<u64>) -> Shown {
    let sail = ShownTerm {
        link: link("Sail", "/c/boats/sail/"),
        count,
        below: Vec::new(),
    };
    Shown::Categories(vec![ShownTerm {
        link: link("Boats", "/c/boats/"),
        count,
        below: vec![sail],
    }])
}

#[test]
fn lists_have_a_plain_form_with_the_current_link_marked() {
    let date = ShownDate {
        instant: "2026-12-25T23:30:00Z".to_owned(),
        day: "2026-12-26".to_owned(),
    };
    let item = |name, address, date| ShownItem {
        link: link(name, address),
        date,
    };
    let posts = Shown::RecentPosts(vec![
        item("One", "/one/", Some(date)),
        item("Two", "/two/", None),
    ]);
    assert_eq!(
        posts.plain(None, |address| address == "/two/").as_str(),
        "<ul>\n<li><a href=\"/one/\"><bdi>One</bdi></a> \
         <time datetime=\"2026-12-25T23:30:00Z\">2026-12-26</time></li>\n\
         <li><a href=\"/two/\" aria-current=\"page\"><bdi>Two</bdi></a></li>\n</ul>"
    );
    assert_eq!(posts.addresses(), ["/one/", "/two/"]);
    assert_eq!(
        terms(Some(2))
            .plain(None, |address| address == "/c/boats/sail/")
            .as_str(),
        "<ul>\n<li><a href=\"/c/boats/\"><bdi>Boats</bdi></a> (2)\n<ul>\n\
         <li><a href=\"/c/boats/sail/\" aria-current=\"page\"><bdi>Sail</bdi></a> (2)</li>\n\
         </ul>\n</li>\n</ul>"
    );
    let uncounted = terms(None);
    assert!(!uncounted.plain(None, |_| false).as_str().contains('('));
    assert_eq!(uncounted.addresses(), ["/c/boats/", "/c/boats/sail/"]);
    let tag = ShownTag {
        link: link("عروض", "/t/a/"),
        count: 12,
        size: 5,
    };
    let tags = Shown::TagCloud(vec![tag]);
    assert_eq!(
        tags.plain(None, |_| false).as_str(),
        "<ul>\n<li><a href=\"/t/a/\"><bdi>عروض</bdi></a> (12)</li>\n</ul>"
    );
    assert_eq!(tags.addresses(), ["/t/a/"]);
}

#[test]
fn periods_are_written_in_numbers() {
    let period = |month, address: &str, count| ShownPeriod {
        year: 987,
        month,
        address: address.to_owned(),
        count,
    };
    let archives = Shown::Archives(vec![
        period(Some(3), "/m/", Some(4)),
        period(None, "/y/", None),
    ]);
    assert_eq!(
        archives.plain(None, |address| address == "/y/").as_str(),
        "<ul>\n<li><a href=\"/m/\"><bdi>0987-03</bdi></a> (4)</li>\n\
         <li><a href=\"/y/\" aria-current=\"page\"><bdi>0987</bdi></a></li>\n</ul>"
    );
    assert_eq!(archives.addresses(), ["/m/", "/y/"]);
}

#[test]
fn a_menu_keeps_its_levels_and_its_headings() {
    let entry = |label: &str, address: Option<&str>, below| ShownEntry {
        label: label.to_owned(),
        address: address.map(str::to_owned),
        below,
    };
    let below = vec![entry("Team", Some("/team/"), Vec::new())];
    let menu = Shown::Menu(vec![entry("About", None, below)]);
    assert_eq!(
        menu.plain(None, |_| true).as_str(),
        "<ul>\n<li><bdi>About</bdi>\n<ul>\n<li><a href=\"/team/\" aria-current=\"page\">\
         <bdi>Team</bdi></a></li>\n</ul>\n</li>\n</ul>"
    );
    assert_eq!(menu.addresses(), ["/team/"]);
}

#[test]
fn the_hosts_words_are_marked_on_a_site_in_another_language() {
    let search = Shown::Search("/search/".to_owned());
    let html = search.plain(None, |_| true);
    assert!(html.as_str().starts_with("<form action=\"/search/\">"));
    assert!(!html.as_str().contains("lang="));
    let marked = search.plain(Some("en"), |_| true);
    assert!(marked.as_str().contains("<span lang=\"en\">Search</span>"));
    assert!(
        marked
            .as_str()
            .contains("<button type=\"submit\" lang=\"en\">Find</button>")
    );
    assert_eq!(search.addresses().len(), 0);
}

#[test]
fn the_owners_html_stays_as_it_was_cleaned() {
    let html = cleaned("<p>a <a href=\"/a/\">b</a></p>");
    let shown = Shown::Html(html.clone());
    assert_eq!(shown.plain(Some("en"), |_| true), html);
    assert_eq!(shown.addresses().len(), 0);
}

#[test]
fn no_plain_form_has_an_identifier_a_class_or_a_landmark() {
    let shown = [terms(Some(1)), Shown::Search("/s/".to_owned())];
    for html in shown.map(|shown| shown.plain(Some("en"), |_| true)) {
        assert!(!domain::html::has_identifiers(html.as_str()));
        for never in [
            "class=",
            "role=",
            "<nav",
            "<search",
            "<section",
            "aria-label",
        ] {
            assert!(!html.as_str().contains(never), "{never}");
        }
    }
}

#[test]
fn a_widget_with_nothing_in_it_is_empty() {
    let empty = [
        Shown::RecentPosts(Vec::new()),
        Shown::Categories(Vec::new()),
        Shown::TagCloud(Vec::new()),
        Shown::Archives(Vec::new()),
        Shown::Html(cleaned(" \n")),
        Shown::Menu(Vec::new()),
    ];
    assert!(empty.iter().all(Shown::is_empty));
    let full = [
        terms(None),
        Shown::Search(String::new()),
        Shown::Html(cleaned("a")),
    ];
    assert!(!full.iter().any(Shown::is_empty));
}
