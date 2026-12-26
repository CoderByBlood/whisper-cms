//! Random widgets on random sites at random moments, against a plain reading of the rules
//! (specs/035-theme-regions-widgets SC-003).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::menus::Here;
use application::regions::{PreparedRegions, for_page, prepare};
use application::serving::Validity;
use application::visibility::Visitors;
use domain::address::RequestPath;
use domain::template::Value;
use testkit::content::sample_base;
use testkit::plain_regions::{
    CATEGORIES, PlainLine, PlainPost, PlainWidget, plain_address, plain_widget, random_posts,
    random_widget,
};
use testkit::random_answers::below;

use crate::history::{SITE, published};
use crate::region_prepare::{sidebar, text, widgets_of, with_sidebar};
use crate::served::Served;
use crate::themed::site_with;

/// The moments at which each site is looked at, as days of June 2026.
const DAYS: [&str; 4] = ["2026-06-01", "2026-06-05", "2026-06-11", "2026-06-22"];

fn served(posts: &[PlainPost]) -> Served {
    let categories = CATEGORIES.map(|path| {
        let name = path.rsplit('/').next().unwrap();
        format!("[[terms]]\npath = \"{path}\"\nname = \"{name}\"\n")
    });
    let list = |terms: Vec<&str>| {
        let terms: Vec<_> = terms.iter().map(|term| format!("\"{term}\"")).collect();
        terms.join(", ")
    };
    let mut files = vec![(
        "content/taxonomies/categories.toml".to_owned(),
        categories.concat(),
    )];
    for (number, post) in posts.iter().enumerate() {
        let fields = format!(
            "date = {}T00:00:00Z\nsticky = {}\ncategories = [{}]\ntags = [{}]",
            post.day,
            post.sticky,
            list(post.categories.iter().copied().collect()),
            list(post.tags.iter().copied().collect()),
        );
        let text = published(&fields, "Hi\n")
            .replace("title = \"T\"", &format!("title = \"Post {number}\""));
        let text = if post.draft {
            text.replace("published", "draft")
        } else {
            text
        };
        files.push((format!("content/posts/p{number}.md"), text));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    site_with(SITE, "", &files)
}

/// The settings of `widget`.
fn settings(widget: &PlainWidget) -> String {
    match widget {
        PlainWidget::Recent(term, count, dates) => {
            let term = term.map(|term| format!(", term = \"categories:{term}\""));
            let term = term.unwrap_or_default();
            format!("widget = \"recent-posts\", count = {count}, dates = {dates}{term}")
        }
        PlainWidget::Categories(counts, nested) => {
            format!("widget = \"categories\", counts = {counts}, nested = {nested}")
        }
        PlainWidget::Cloud(tags, count) => {
            let taxonomy = if *tags { "tags" } else { "categories" };
            format!("widget = \"tag-cloud\", taxonomy = \"{taxonomy}\", count = {count}")
        }
        PlainWidget::Archives(years, count, counts) => {
            let by = if *years { "year" } else { "month" };
            format!("widget = \"archives\", by = \"{by}\", count = {count}, counts = {counts}")
        }
    }
}

/// What a template gets of `list`, in the form of the plain reading, and which addresses are marked.
fn read(list: &Value, depth: usize, shown: &mut Vec<PlainLine>, marked: &mut Vec<String>) {
    for entry in list.entries() {
        let more = ["date", "count", "size"].map(|name| {
            let part = entry.part(name);
            part.map_or_else(String::new, |_| text(entry, name))
        });
        let name = entry.part("title").or(entry.part("name")).unwrap();
        let address = text(entry, "address");
        if text(entry, "current") == "true" {
            marked.push(address.clone());
        }
        let more = more.join(" ").trim().to_owned();
        shown.push((depth, name.written().unwrap().to_owned(), address, more));
        if let Some(below) = entry.part("below") {
            read(below, depth + 1, shown, marked);
        }
    }
}

/// The widgets of `regions` on the page `here`: for each its lines, and the addresses that are marked, in its values
/// and in its plain form alike.
fn on_page(regions: &PreparedRegions, here: Option<&str>) -> Vec<(Vec<PlainLine>, Vec<String>)> {
    let request = here.map(|here| RequestPath::parse(here, sample_base()).unwrap());
    let key = request.map(|request| request.key());
    let here = key.as_ref().map(|page| Here { page, query: None });
    let page = for_page(regions, [&sidebar()], &[], here).value();
    let widgets = widgets_of(&page, "sidebar").into_iter().map(|widget| {
        let lists = ["items", "terms", "periods"];
        let list = lists.iter().find_map(|name| widget.part(name)).unwrap();
        let (mut shown, mut marked) = (Vec::new(), Vec::new());
        read(list, 0, &mut shown, &mut marked);
        let html = text(&widget, "html");
        assert_eq!(html.matches("<li>").count(), shown.len(), "{html}");
        for (_, name, address, _) in &shown {
            let current = if marked.contains(address) {
                " aria-current=\"page\""
            } else {
                ""
            };
            let link = format!("<a href=\"{address}\"{current}><bdi>{name}</bdi></a>");
            assert!(html.contains(&link), "{link}: {html}");
        }
        (shown, marked)
    });
    widgets.collect()
}

/// Compares the site number `seed` with the plain reading, with several widgets, days, and pages. Gives how many
/// links were marked, and for how many days widgets were used again.
pub fn compare(seed: u64) -> (usize, usize) {
    let mut state = seed;
    let posts = random_posts(&mut state);
    let mut site = served(&posts);
    let (mut marks, mut reused) = (0, 0);
    // Making the site takes most of the time, so it is used for more than one sidebar.
    for _ in 0..5 {
        let count = 1 + below(&mut state, 3);
        let widgets: Vec<_> = (0..count).map(|_| random_widget(&mut state)).collect();
        let written: Vec<_> = widgets.iter().map(settings).collect();
        let written: Vec<_> = written.iter().map(String::as_str).collect();
        site = with_sidebar(site, &written);
        let mut kept: Option<(PreparedRegions, Validity)> = None;
        for day in DAYS {
            let now = format!("{day}T00:00:00Z").parse().unwrap();
            let old = kept.take().filter(|(_, validity)| validity.holds(now));
            reused += usize::from(old.is_some());
            let visitors = Visitors::new(&site.index, now);
            let regions =
                old.unwrap_or_else(|| prepare(&visitors, &site.site, &site.markup).unwrap());
            let pages = posts.iter().enumerate().take(3);
            let pages = pages.map(|(number, post)| plain_address(number, post));
            let archives = [
                "/2026/06/",
                "/2026/",
                "/category/boats/sail/",
                "/tag/a/",
                "/",
            ];
            let pages: Vec<_> = pages.chain(archives.map(str::to_owned)).collect();
            for here in std::iter::once(None).chain(pages.iter().map(|page| Some(page.as_str()))) {
                let expected = widgets.iter().map(|one| plain_widget(&posts, one, day));
                let expected = expected.filter(|lines| !lines.is_empty()).map(|lines| {
                    let marked = lines.iter().map(|line| line.2.clone());
                    let marked = marked.filter(|address| here == Some(address.as_str()));
                    let marked: Vec<_> = marked.collect();
                    (lines, marked)
                });
                let expected: Vec<_> = expected.collect();
                let shown = on_page(&regions.0, here);
                assert_eq!(
                    shown, expected,
                    "{seed}, {day}, {here:?}: {posts:?} {widgets:?}"
                );
                marks += shown.iter().map(|(_, marked)| marked.len()).sum::<usize>();
            }
            kept = Some(regions);
        }
    }
    (marks, reused)
}

#[test]
fn random_widgets_are_what_the_rules_say() {
    let all: Vec<_> = (0..40).map(compare).collect();
    let marks: usize = all.iter().map(|(marks, _)| marks).sum();
    let reused: usize = all.iter().map(|(_, reused)| reused).sum();
    assert!(marks > 100 && reused > 50, "{marks} {reused}");
}
