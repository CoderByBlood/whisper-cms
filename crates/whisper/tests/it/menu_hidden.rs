//! A menu tells nothing of what visitors do not see (specs/034-navigation-menus US2, SC-003).

use std::fmt::Write as _;
use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};

use crate::default_theme::test_site;
use crate::menu_pages::{links, serve, site_with};
use crate::site_repository::Site;

/// A page of every kind.
const PAGES: [&str; 11] = [
    "/",
    "/page/2/",
    "/about/",
    "/about/team/",
    "/2026/12/17/first/",
    "/category/boats/",
    "/recipes/",
    "/author/ana/",
    "/2026/",
    "/search/?q=one",
    "/nothing/",
];

/// The settings of a menu with `entries`, in both locations of the default theme.
fn menu(entries: &str) -> String {
    format!(
        "\n[menus]\nmain = [\n{entries}]\n[menu_locations]\nprimary = \"main\"\nfooter = \"main\"\n"
    )
}

/// A file of a page or post titled `The merger` with `fields`.
fn merger(fields: &str) -> String {
    format!("---\ntitle: The merger\nauthor: ana\n{fields}---\nThe merger.\n")
}

/// The files that visitors do not see.
fn hidden() -> [(&'static str, String); 6] {
    [
        ("pages/draft", merger("status: draft\n")),
        ("pages/private", merger("status: private\n")),
        (
            "pages/later",
            merger("status: scheduled\ndate: 2999-01-01T00:00:00Z\n"),
        ),
        (
            "pages/below",
            merger("status: published\nparent: private\n"),
        ),
        (
            "posts/draft",
            merger("status: draft\ntags: [merger]\ndate: 2026-12-01T00:00:00Z\n"),
        ),
        (
            "recipes/old",
            merger("status: private\ndate: 2026-12-01T00:00:00Z\n"),
        ),
    ]
}

/// The site with [`hidden`] and a menu with `entries`.
fn site(entries: &str) -> Site {
    let site = site_with(&test_site(), &menu(entries));
    let files = hidden().map(|(path, text)| (format!("content/{path}.md"), text));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    site.commit("main", &files);
    site
}

/// The status and the body of each of [`PAGES`].
fn answers(site: &Site) -> Vec<(u16, String)> {
    let server = serve(site);
    let replies = PAGES.map(|page| server.get(page));
    replies
        .into_iter()
        .map(|reply| (reply.status, reply.text()))
        .collect()
}

#[test]
fn pages_are_the_same_as_without_the_entries_that_lead_to_what_is_hidden() {
    let about = "{ item = \"pages/about\" },\n";
    let end = "{ term = \"categories:boats\" },\n";
    let without = answers(&site(&format!("{about}{end}")));
    assert!(links(&without.first().unwrap().1, "menu").is_some_and(|links| links.len() == 2));
    let below =
        "below = [{ item = \"posts/first\" }, { address = \"/x/\", label = \"The merger\" }]";
    let targets = hidden()
        .map(|(path, _)| format!("item = \"{path}\""))
        .into_iter()
        .chain(
            ["tags:merger", "tags:gone", "categories:gone"]
                .map(|term| format!("term = \"{term}\"")),
        )
        .chain(["pages/gone", "posts/gone"].map(|item| format!("item = \"{item}\"")));
    let mut entries = about.to_owned();
    for target in targets {
        let labelled = format!("{target}, label = \"The merger\", {below}");
        let _ = writeln!(entries, "{{ {target} }},\n{{ {labelled} }},");
    }
    entries += "{ label = \"The merger\", below = [{ item = \"pages/draft\" }] },\n";
    let with = answers(&site(&format!("{entries}{end}")));
    for ((page, with), without) in PAGES.iter().zip(&with).zip(&without) {
        assert_eq!(with, without, "{page}");
    }
    // The comparison sees an entry that is shown.
    let shown = answers(&site(&format!(
        "{about}{{ item = \"pages/team\" }},\n{end}"
    )));
    assert!(
        shown
            .iter()
            .zip(&without)
            .all(|(shown, without)| shown != without)
    );
}

/// Nothing is done at the moment, and the server is not started again.
#[test]
fn a_scheduled_page_is_in_the_menu_from_its_moment_on() {
    let site = site_with(
        &test_site(),
        &menu(
            "{ item = \"pages/about\" }, { item = \"pages/soon\", below = [{ item = \"pages/team\" }] }",
        ),
    );
    let moment = Timestamp::now() + SignedDuration::from_secs(8);
    let moment = moment.round(jiff::Unit::Second).unwrap();
    let text = merger(&format!("status: scheduled\ndate: {moment}\n"));
    site.commit("main", &[("content/pages/soon.md", text.as_bytes())]);
    let server = serve(&site);
    let (before, after) = (
        ["About /about/"],
        ["About /about/", "The merger /soon/", "Team /about/team/"],
    );
    let (mut asked_before, began) = (0, Instant::now());
    loop {
        let asked = Timestamp::now();
        let page = server.get("/recipes/").text();
        let answered = Timestamp::now();
        let menu = links(&page, "menu").unwrap();
        if answered < moment {
            assert_eq!(menu, before);
            assert!(!page.contains("merger"), "{page}");
            asked_before += 1;
        } else if asked >= moment {
            assert_eq!(menu, after);
            break;
        }
        assert!(began.elapsed() < Duration::from_mins(1));
        thread::sleep(Duration::from_millis(50));
    }
    assert!(asked_before > 0, "the server started too late");
}
