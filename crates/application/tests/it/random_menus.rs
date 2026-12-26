//! Random menus on random sites at random moments, against a plain reading of the rules
//! (specs/034-navigation-menus SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::menus::{Here, KeptMenus, for_page, prepare};
use application::visibility::Visitors;
use domain::address::RequestPath;
use domain::content::{
    ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath, TypeSlug,
};
use domain::menu::{Entry, Label, LocationName, Menu, MenuAddress, MenuName, MenuTarget, Menus};
use domain::template::Value;
use jiff::Timestamp;
use testkit::content::sample_base;
use testkit::plain_menus::{
    BOATS, PlainEntry, PlainShown, PlainSite, PlainTarget, plain_menu, random_entries, random_site,
};
use testkit::random_answers::below;

use crate::history::{SITE, published};
use crate::menu_prepare::BOATS as TERMS;
use crate::served::Served;
use crate::themed::{post, site_with};

/// The start of the day `day` of June 2026.
fn moment(day: u8) -> Timestamp {
    format!("2026-06-{day:02}T00:00:00Z").parse().unwrap()
}

/// `site` with a post in the category `boats`.
fn served(site: &PlainSite) -> Served {
    let pages = site.pages.iter().enumerate().map(|(number, page)| {
        let parent = page.parent.map(|parent| format!("parent = \"p{parent}\""));
        let date = page.from.filter(|from| *from > 0);
        let date = date.map(|from| format!("date = 2026-06-{from:02}T00:00:00Z"));
        let fields: Vec<String> = parent.into_iter().chain(date).collect();
        let text = published(&fields.join("\n"), "Text\n")
            .replace("title = \"T\"", &format!("title = \"Page {number}\""));
        let text = if page.from.is_none() {
            text.replace("published", "draft")
        } else {
            text
        };
        (format!("content/pages/p{number}.md"), text)
    });
    let first = |text: String| match site.first {
        Some(day) => text.replace("2026-01-03", &format!("2026-06-{day:02}")),
        None => text.replace("published", "draft"),
    };
    let hot = first(post("Hot", 3, "tags = [\"hot\"]", "Hi\n"));
    let soup = first(post("Soup", 3, "", "Hot\n"));
    let a = post("A", 2, "categories = [\"boats\"]", "Hi\n");
    let files: Vec<_> = pages
        .chain([
            ("content/posts/a.md".to_owned(), a),
            ("content/posts/hot.md".to_owned(), hot),
            ("content/recipes/soup.md".to_owned(), soup),
            (
                "content/taxonomies/categories.toml".to_owned(),
                TERMS.to_owned(),
            ),
        ])
        .collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let front = site.front.map_or_else(String::new, |(front, posts)| {
        let posts = posts.map(|posts| format!("posts = \"p{posts}\"\n"));
        let posts = posts.unwrap_or_default();
        format!("[front_page]\npage = \"p{front}\"\n{posts}")
    });
    site_with(&(SITE.to_owned() + &front), "", &files)
}

fn entry(plain: &PlainEntry) -> Entry {
    let target = match &plain.target {
        PlainTarget::Nowhere => None,
        PlainTarget::Front => Some(MenuTarget::FrontPage),
        PlainTarget::Page(page) => {
            let path = ContentPath::new(&format!("p{page}")).unwrap();
            Some(MenuTarget::Item(ContentId::new(ContentKind::Page, path)))
        }
        PlainTarget::Category(category) => {
            let path = TermPath::new(category).unwrap();
            Some(MenuTarget::Term(TermId::new(
                TaxonomySlug::new("categories").unwrap(),
                path,
            )))
        }
        PlainTarget::Hot => {
            let path = TermPath::new("hot").unwrap();
            let tags = TaxonomySlug::new("tags").unwrap();
            Some(MenuTarget::Term(TermId::new(tags, path)))
        }
        PlainTarget::Recipes => {
            let recipes = TypeSlug::new("recipes").unwrap();
            Some(MenuTarget::Listing(ContentKind::Custom(recipes)))
        }
        PlainTarget::Posts => Some(MenuTarget::Listing(ContentKind::Post)),
        PlainTarget::Address(address) => {
            Some(MenuTarget::Address(MenuAddress::new(address).unwrap()))
        }
    };
    let label = plain
        .label
        .as_deref()
        .map(|label| Label::new(label).unwrap());
    Entry::new(label, target, plain.below.iter().map(entry).collect()).unwrap()
}

/// What a template gets of `list`, in the form of the plain reading.
fn read(list: &Value, depth: usize, shown: &mut Vec<PlainShown>) {
    for entry in list.entries() {
        let is = |name| entry.part(name) == Some(&Value::Bool(true));
        let text = |name| entry.part(name).and_then(Value::written).map(str::to_owned);
        shown.push((
            depth,
            text("label").unwrap(),
            text("address"),
            is("current"),
            is("above_current"),
        ));
        read(entry.part("below").unwrap(), depth + 1, shown);
    }
}

fn on_page(kept: &KeptMenus, primary: &LocationName, here: Option<&str>) -> Vec<PlainShown> {
    let request = here.map(|here| RequestPath::parse(here, sample_base()).unwrap());
    let key = request.map(|request| request.key());
    let query = here.and_then(|here| here.split_once('?'));
    let here = key.as_ref().map(|page| Here {
        page,
        query: query.map(|(_, query)| query),
    });
    let menus = for_page(&kept.menus, [primary], here).value();
    let list = menus.part("primary").and_then(|menu| menu.part("entries"));
    let mut shown = Vec::new();
    read(list.unwrap(), 0, &mut shown);
    shown
}

/// Compares the menu number `seed` with the plain reading, on several days and pages. Gives how many entries were
/// marked, and how many days a menu was reused for.
pub fn compare(seed: u64) -> (usize, usize) {
    let mut state = seed;
    let site = random_site(&mut state);
    let served = served(&site);
    let (name, primary) = (
        MenuName::new("main").unwrap(),
        LocationName::new("primary").unwrap(),
    );
    let (mut marks, mut reused) = (0, 0);
    // Making the site takes most of the time, so it is used for more than one menu.
    for _ in 0..5 {
        let entries = random_entries(&mut state, 5);
        let menu = Menu::new(entries.iter().map(entry).collect()).unwrap();
        let menus = Menus::new(
            [(name.clone(), menu)].into(),
            [(primary.clone(), name.clone())].into(),
        );
        let settings = served.site.clone().with_menus(menus.unwrap());
        let mut kept: Option<KeptMenus> = None;
        for day in [1, 8, 15, 22] {
            let at = moment(day);
            let old = kept.take().filter(|kept| kept.validity.holds(at));
            reused += usize::from(old.is_some());
            let visitors = Visitors::new(&served.index, at);
            let menus = old.unwrap_or_else(|| prepare(&visitors, &settings).unwrap());
            let mut pages = vec!["/".to_owned(), "/?a=1".to_owned(), BOATS.to_owned()];
            let visible = (0..site.pages.len()).filter(|page| site.sees(*page, day));
            pages.extend(
                visible.map(|page| site.address(page) + &"?a=1".repeat(below(&mut state, 2))),
            );
            for here in std::iter::once(None).chain(pages.iter().map(|page| Some(page.as_str()))) {
                let shown = on_page(&menus, &primary, here);
                let expected = plain_menu(&site, &entries, day, here);
                assert_eq!(
                    shown, expected,
                    "{seed}, day {day}, {here:?}: {site:?} {entries:?}"
                );
                marks += shown.iter().filter(|entry| entry.3).count();
            }
            kept = Some(menus);
        }
    }
    (marks, reused)
}

#[test]
fn random_menus_are_what_the_rules_say() {
    let all: Vec<_> = (0..40).map(compare).collect();
    let marks: usize = all.iter().map(|(marks, _)| marks).sum();
    let reused: usize = all.iter().map(|(_, reused)| reused).sum();
    assert!(marks > 100 && reused > 50, "{marks} {reused}");
}
