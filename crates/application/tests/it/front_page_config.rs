//! Contract tests of `[front_page]` (specs/032-default-theme contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Key, Node, Problem, Value, validate_site};
use domain::address::FrontPage;
use domain::configuration::SiteConfiguration;
use domain::content::ContentPath;
use support::{entry, file, site, site_entries, table, text};

/// The site with `[front_page]` and `front` in it.
fn read(front: Vec<(Key, Node)>) -> Result<SiteConfiguration, Vec<Problem>> {
    let mut entries = site_entries();
    entries.push(entry(20, "front_page", table(front)));
    validate_site(&file(site(), entries)).map_err(|invalid| {
        let files = invalid.files.iter();
        files
            .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
            .collect()
    })
}

/// The one problem of a site: its code, setting, line, and message with its help.
fn refused(front: Vec<(Key, Node)>) -> (&'static str, String, u32, String) {
    let problems = read(front).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let problem = problems.first().unwrap();
    let help = problem.help.as_deref().unwrap_or_default();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        problem.position.unwrap().line,
        format!("{} {help}", problem.message),
    )
}

fn front(page: &str, posts: Option<&str>) -> Option<FrontPage> {
    let path = |text| ContentPath::new(text).unwrap();
    FrontPage::new(path(page), posts.map(path))
}

#[test]
fn a_site_names_a_front_page_and_a_posts_page_or_neither() {
    let plain = validate_site(&file(site(), site_entries())).unwrap();
    assert_eq!(plain.permalinks().front, None);
    let page = entry(21, "page", text("welcome"));
    let alone = read(vec![page.clone()]).unwrap();
    assert_eq!(alone.permalinks().front, front("welcome", None));
    let both = read(vec![page, entry(22, "posts", text("team/news"))]).unwrap();
    let expected = front("welcome", Some("team/news"));
    assert_eq!(both.permalinks().front, expected);
    // The index of one site is not that of another.
    let prints = [&plain, &alone, &both].map(SiteConfiguration::fingerprint);
    assert_ne!(prints[0], prints[1]);
    assert_ne!(prints[1], prints[2]);
}

#[test]
fn the_table_needs_the_front_page() {
    for given in [vec![], vec![entry(21, "posts", text("news"))]] {
        let (code, setting, line, said) = refused(given);
        let found = (code, setting.as_str(), line);
        assert_eq!(found, ("missing-setting", "front_page.page", 20));
        assert!(said.contains("remove the table"), "{said}");
    }
}

#[test]
fn a_page_is_named_once_and_by_its_path() {
    let page = entry(21, "page", text("welcome"));
    let same = vec![page.clone(), entry(22, "posts", text("welcome"))];
    let (code, setting, line, said) = refused(same);
    let found = (code, setting.as_str(), line);
    assert_eq!(found, ("invalid-value", "front_page.posts", 22));
    assert!(said.contains("name another page"), "{said}");
    for wrong in ["", "/welcome", "../welcome", "a//b"] {
        let (code, setting, ..) = refused(vec![entry(21, "page", text(wrong))]);
        assert_eq!(
            (code, setting.as_str()),
            ("invalid-value", "front_page.page")
        );
        let posts = entry(22, "posts", text(wrong));
        let (code, setting, ..) = refused(vec![page.clone(), posts]);
        assert_eq!(
            (code, setting.as_str()),
            ("invalid-value", "front_page.posts")
        );
    }
    let (code, ..) = refused(vec![entry(21, "page", Value::Integer(1))]);
    assert_eq!(code, "wrong-type");
}
