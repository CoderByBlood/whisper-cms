//! The widgets of a site on the pages of the default theme (specs/035-theme-regions-widgets US1).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;

use crate::accessibility::{Element, elements};
use crate::default_theme::test_site;
use crate::menu_pages::{change, serve, site_with};
use crate::serving::Serving;

/// A widget of each kind, for the site that comes with the starter of themes.
pub const EACH: &str = "
[menus]
links = [{ item = \"pages/about\", below = [{ item = \"pages/team\" }] }, { label = \"More\", below = [{ listing = \"recipes\" }] }]

[regions]
sidebar = [
  { widget = \"recent-posts\", dates = true },
  { widget = \"categories\", counts = true },
  { widget = \"tag-cloud\", count = 3 },
  { widget = \"search\" },
  { widget = \"archives\", counts = true },
  { widget = \"menu\", menu = \"links\", title = \"Links\" },
  { widget = \"html\", title = \"About us\", html = \"<p>We <a href='/about/'>sail</a>.\" },
]
";

/// The sidebar of `page`.
pub fn sidebar(page: &str) -> Option<&str> {
    let (_, rest) = page.split_once("<aside aria-labelledby=\"beside\">")?;
    rest.split_once("</aside>").map(|(inner, _)| inner)
}

/// The links in the sidebar of `page`: `*` for a current one, its text, and its address.
fn links(page: &str) -> Vec<String> {
    let found = elements(&format!("<aside>{}</aside>", sidebar(page).unwrap()));
    let links = found.iter().filter(|one| one.name == "a").map(|one| {
        let current = one.get("aria-current").map_or("", |_| "*");
        format!("{current}{} {}", one.read(), one.get("href").unwrap())
    });
    links.collect()
}

/// The headings in the sidebar of `page`, with the one that only screen readers are told.
fn headings(page: &str) -> Vec<String> {
    let found = elements(&format!("<aside>{}</aside>", sidebar(page).unwrap()));
    let headings = found
        .iter()
        .filter(|one| ["h2", "h3"].contains(&one.name.as_str()));
    headings.map(Element::read).collect()
}

#[test]
fn every_kind_of_page_has_each_kind_of_widget() {
    let site = site_with(&test_site(), EACH);
    let server = serve(&site);
    let plain = [
        "First /2026/12/17/first/",
        "Boats /category/boats/",
        "Sails /category/boats/sails/",
        "rope-1 /tag/rope-1/",
        "rope-10 /tag/rope-10/",
        "rope-100 /tag/rope-100/",
        "December 2026 /2026/12/",
        "About /about/",
        "Team /about/team/",
        "Recipes /recipes/",
        "sail /about/",
    ];
    let pages: [(&str, &[&str]); 12] = [
        ("/", &[]),
        ("/page/2/", &[]),
        ("/about/", &["About /about/"]),
        ("/about/team/", &["Team /about/team/"]),
        ("/2026/12/17/first/", &["First /2026/12/17/first/"]),
        ("/category/boats/", &["Boats /category/boats/"]),
        ("/category/boats/page/2/", &["Boats /category/boats/"]),
        ("/tag/rope-1/", &["rope-1 /tag/rope-1/"]),
        ("/recipes/", &["Recipes /recipes/"]),
        ("/2026/12/", &["December 2026 /2026/12/"]),
        ("/search/?q=one", &[]),
        ("/nothing/", &[]),
    ];
    for (address, current) in pages {
        let page = server.get(address).text();
        let found = links(&page);
        let shown: Vec<_> = found
            .iter()
            .map(|line| line.trim_start_matches('*'))
            .collect();
        for line in &plain {
            assert!(shown.contains(line), "{address}: {line}: {shown:?}");
        }
        let marked = found.iter().filter_map(|line| line.strip_prefix('*'));
        assert_eq!(marked.collect::<Vec<_>>(), current, "{address}");
        let expected = [
            "More on this site",
            "Recent posts",
            "Categories",
            "Tags",
            "Search",
            "Archives",
            "Links",
            "About us",
        ];
        assert_eq!(headings(&page), expected, "{address}");
    }
    // An author's page that says all in its own text has nothing beside it (FR-025).
    let landing = server.get("/sail-with-us/").text();
    assert_eq!(sidebar(&landing), None);
}

/// SC-004: no link of a widget leads to a page that is not there, or to a redirect; and each number is what
/// the page has that it is beside.
#[test]
fn every_link_leads_to_a_page_with_as_many_items() {
    let site = site_with(&test_site(), EACH);
    let server = serve(&site);
    let page = server.get("/").text();
    let addresses: BTreeSet<_> = links(&page)
        .iter()
        .map(|line| line.rsplit_once(' ').unwrap().1.to_owned())
        .collect();
    assert!(addresses.len() > 12, "{addresses:?}");
    for address in &addresses {
        assert_eq!(server.get(address).status, 200, "{address}");
    }
    let mut counted = 0;
    let lines = sidebar(&page).unwrap().split("<li").filter_map(|line| {
        let (_, rest) = line.split_once("href=\"")?;
        let address = rest.split('"').next()?;
        let (_, count) = rest.rsplit_once("\">(")?;
        Some((address, count.split(')').next()?.parse::<usize>().ok()?))
    });
    for (address, count) in lines {
        let mut items = 0;
        for number in 1.. {
            let more = if number > 1 {
                format!("page/{number}/")
            } else {
                String::new()
            };
            let list = server.get(&format!("{address}{more}"));
            if list.status != 200 {
                break;
            }
            items += list.text().matches("<article>").count();
        }
        assert_eq!(items, count, "{address}");
        counted += 1;
    }
    // Two categories, three tags, and one month.
    assert_eq!(counted, 6);
}

#[test]
fn the_same_kind_twice_no_title_and_titles_as_text() {
    let widgets = "
[regions]
sidebar = [
  { widget = \"recent-posts\", count = 1, title = \"\" },
  { widget = \"recent-posts\", type = \"recipes\" },
  { widget = \"recent-posts\", term = \"categories:boats/sails\", title = \"<b>Sails</b> & \\\"ropes\\\"\" },
  { widget = \"search\", title = \"من اليمين\" },
  { widget = \"categories\" },
]
";
    let site = site_with(&test_site(), widgets);
    let server = serve(&site);
    let page = server.get("/").text();
    let expected = [
        "More on this site",
        "Recipes",
        "&lt;b&gt;Sails&lt;/b&gt; &amp; &quot;ropes&quot;",
        "من اليمين",
        "Categories",
    ];
    assert_eq!(headings(&page), expected);
    let links = links(&page);
    assert_eq!(
        links[1..3],
        [
            "Soup /recipes/soup/",
            "A hundred tags /2026/12/13/a-hundred-tags/"
        ]
    );
    // The header has a search too, and nothing is on the page twice that must be there once.
    let all = elements(&page);
    let ids: Vec<_> = all.iter().filter_map(|one| one.get("id")).collect();
    assert_eq!(
        ids.len(),
        ids.iter().collect::<BTreeSet<_>>().len(),
        "{ids:?}"
    );
}

/// FR-026: without a widget to show, no page is another than before.
#[test]
fn without_a_widget_to_show_the_pages_are_as_before() {
    let site = site_with(&test_site(), "\n");
    let addresses = ["/", "/about/", "/category/boats/", "/nothing/"];
    let pages = |server: &Serving| addresses.map(|address| server.get(address).text());
    let before = pages(&serve(&site));
    assert!(before.iter().all(|page| !page.contains("<aside")));
    change(&site, |text| {
        format!(
            "{text}[regions]\nsidebar = [{{ widget = \"html\", html = \"\" }}]\nfooter = [{{ widget = \"search\" }}]\n"
        )
    });
    assert_eq!(pages(&serve(&site)), before);
}

/// The addresses of widgets follow the base address, and what the owner wrote stays.
#[test]
fn below_a_path_the_links_lead_to_the_same_pages() {
    let site = site_with(&test_site(), EACH);
    change(&site, |text| {
        text.replace("https://example.com/", "https://example.com/blog/")
    });
    let server = serve(&site);
    let page = server.get("/blog/2026/12/").text();
    for line in [
        "First /blog/2026/12/17/first/",
        "Boats /blog/category/boats/",
        "rope-1 /blog/tag/rope-1/",
        "*December 2026 /blog/2026/12/",
        "Team /blog/about/team/",
    ] {
        assert!(links(&page).contains(&line.to_owned()), "{line}: {page}");
    }
    assert!(
        sidebar(&page)
            .unwrap()
            .contains("<form action=\"/blog/search/\">")
    );
}

/// The host's own words are marked as English on a site in another language, and dates are numbers.
#[test]
fn words_of_the_host_are_marked_on_a_site_in_another_language() {
    let site = site_with(&test_site(), EACH);
    change(&site, |text| {
        text.replace("language = \"en\"", "language = \"de\"")
    });
    let page = serve(&site).get("/").text();
    let shown = sidebar(&page).unwrap();
    for part in [
        "<h3 lang=\"en\">Recent posts</h3>",
        "<h3>Links</h3>",
        "<span lang=\"en\">Search</span>",
        "<bdi>2026-12</bdi>",
        ">2026-12-17</time>",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}
