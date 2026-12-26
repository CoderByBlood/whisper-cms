//! A widget tells nothing of what visitors do not see (specs/035-theme-regions-widgets US2, SC-002).

use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};

use crate::default_theme::test_site;
use crate::menu_pages::{serve, site_with};
use crate::region_pages::sidebar;
use crate::site_repository::Site;

/// Everything that a widget can list, with every number.
const WIDGETS: &str = "
[menus]
m = [{ front_page = true, label = \"Home\" }, { item = \"posts/later\" }, { term = \"tags:merger\" }]

[regions]
sidebar = [
  { widget = \"recent-posts\", count = 20, dates = true },
  { widget = \"recent-posts\", type = \"recipes\", count = 20 },
  { widget = \"recent-posts\", term = \"categories:deals\", title = \"Deals\" },
  { widget = \"categories\", counts = true },
  { widget = \"categories\", counts = true, nested = false },
  { widget = \"tag-cloud\", count = 100 },
  { widget = \"tag-cloud\", taxonomy = \"topics\" },
  { widget = \"archives\", counts = true },
  { widget = \"archives\", by = \"year\", counts = true },
  { widget = \"menu\", menu = \"m\" },
]
";

/// A page of every kind.
const PAGES: [&str; 12] = [
    "/",
    "/page/2/",
    "/about/",
    "/about/team/",
    "/2026/12/17/first/",
    "/category/boats/",
    "/tag/wood/",
    "/recipes/",
    "/author/ana/",
    "/2026/",
    "/search/?q=one",
    "/nothing/",
];

/// Categories of which one is only of what is hidden.
const TERMS: &str = "[[terms]]\npath = \"boats\"\nname = \"Boats\"\n\
                     [[terms]]\npath = \"boats/sails\"\nname = \"Sails\"\n\
                     [[terms]]\npath = \"deals\"\nname = \"The merger\"\n";

/// A post titled `The merger` with `fields`, in a category, a tag, a month, and a year of its own, and in others.
fn merger(fields: &str) -> String {
    format!(
        "---\ntitle: The merger\nauthor: ana\ncategories: [deals, boats]\ntags: [merger, wood]\n\
         {fields}---\nThe merger.\n"
    )
}

/// The site with `files` and [`WIDGETS`].
fn site(files: &[(&str, String)]) -> Site {
    let site = site_with(&test_site(), WIDGETS);
    let terms = ("content/taxonomies/categories.toml", TERMS.as_bytes());
    let files = files.iter().map(|(path, text)| (*path, text.as_bytes()));
    let files: Vec<_> = files.chain([terms]).collect();
    site.commit("main", &files);
    site
}

/// The status and the body of each of [`PAGES`].
fn answers(site: &Site) -> Vec<(u16, String)> {
    let server = serve(site);
    let replies = PAGES.map(|page| server.get(page));
    let replies = replies.into_iter();
    replies.map(|reply| (reply.status, reply.text())).collect()
}

#[test]
fn pages_are_the_same_as_without_what_is_hidden() {
    let old = "date: 2019-03-05T00:00:00Z\n";
    let hidden = [
        ("content/posts/draft.md", format!("status: draft\n{old}")),
        (
            "content/posts/private.md",
            format!("status: private\n{old}"),
        ),
        (
            "content/posts/later.md",
            "status: scheduled\ndate: 2999-01-01T00:00:00Z\n".to_owned(),
        ),
        (
            "content/posts/coming.md",
            "status: published\ndate: 2999-01-01T00:00:00Z\n".to_owned(),
        ),
    ]
    .map(|(path, fields)| (path, merger(&fields)));
    let stew = format!("---\ntitle: The merger\nauthor: ana\nstatus: private\n{old}---\nStew.\n");
    let stew = ("content/recipes/stew.md", stew);
    let hidden: Vec<_> = hidden.into_iter().chain([stew]).collect();
    let without = answers(&site(&[]));
    let sidebars = without.iter().map(|(_, page)| sidebar(page));
    assert!(sidebars.clone().all(|shown| shown.is_some()));
    assert!(sidebars.flatten().all(|shown| !shown.contains("merger")));
    let with = answers(&site(&hidden));
    for ((page, with), without) in PAGES.iter().zip(&with).zip(&without) {
        assert_eq!(with, without, "{page}");
    }
    // The comparison sees a post that is shown.
    let shown = [(
        "content/posts/draft.md",
        merger(&format!("status: published\n{old}")),
    )];
    let shown = answers(&site(&shown));
    assert!(shown.iter().zip(&without).all(|(one, other)| one != other));
}

/// Nothing is done at the moment, and the server is not started again.
#[test]
fn a_scheduled_post_is_in_every_widget_from_its_moment_on() {
    let moment = Timestamp::now() + SignedDuration::from_secs(8);
    let moment = moment.round(jiff::Unit::Second).unwrap();
    let text = merger(&format!("status: scheduled\ndate: {moment}\n"));
    let site = site(&[("content/posts/soon.md", text)]);
    let server = serve(&site);
    let parts = [
        ">The merger</a> <span class=\"quiet\"><time",
        "<h3>Deals</h3>",
        "href=\"/category/deals/\"",
        "href=\"/tag/merger/\"",
    ];
    let (mut asked_before, began) = (0, Instant::now());
    loop {
        let asked = Timestamp::now();
        let page = server.get("/about/").text();
        let answered = Timestamp::now();
        let shown = sidebar(&page).unwrap();
        if answered < moment {
            assert!(!page.contains("merger"), "{page}");
            asked_before += 1;
        } else if asked >= moment {
            for part in parts {
                assert!(shown.contains(part), "{part}: {shown}");
            }
            break;
        }
        assert!(began.elapsed() < Duration::from_mins(1));
        thread::sleep(Duration::from_millis(50));
    }
    assert!(asked_before > 0, "the server started too late");
    // What the owner publishes is there as soon as the server has the commit.
    let new = merger("status: published\ndate: 2026-12-20T00:00:00Z\n");
    let new = new.replace("title: The merger", "title: Another one");
    site.commit("main", &[("content/posts/new.md", new.as_bytes())]);
    drop(server);
    let page = serve(&site).get("/about/").text();
    assert!(sidebar(&page).unwrap().contains(">Another one</a>"));
}
