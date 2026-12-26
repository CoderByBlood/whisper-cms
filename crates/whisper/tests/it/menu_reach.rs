//! Visitors reach everything by links alone (specs/034-navigation-menus SC-005).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::accessibility::pages;
use crate::default_theme::test_site;
use crate::menu_pages::{serve, site_with};

/// The end of each page links the first twenty of the pages at the top. A site with more has them in its
/// menus.
#[test]
fn every_page_of_a_site_with_many_is_reached_from_the_front_page() {
    let mut menus = "\n[menus]\nmain = [\n".to_owned();
    for page in 0..25 {
        let _ = writeln!(menus, "  {{ item = \"pages/top-{page}\" }},");
    }
    menus += "]\nfoot = [{ item = \"pages/about\" }, { item = \"pages/sail-with-us\" }, \
              { listing = \"recipes\" }]\n\n[menu_locations]\nprimary = \"main\"\nfooter = \"foot\"\n";
    let site = site_with(&test_site(), &menus);
    let page = |title: &str, more: &str| {
        format!("---\ntitle: {title}\nauthor: ana\nstatus: published\n{more}---\nText.\n")
    };
    let mut files = Vec::new();
    let mut addresses = BTreeSet::new();
    for top in 0..25 {
        let path = format!("content/pages/top-{top}.md");
        files.push((path, page(&format!("Top {top}"), "")));
        addresses.insert(format!("/top-{top}/"));
        for below in 0..2 {
            let path = format!("content/pages/below-{top}-{below}.md");
            let parent = format!("parent: top-{top}\n");
            files.push((path, page(&format!("Below {top} {below}"), &parent)));
            addresses.insert(format!("/top-{top}/below-{top}-{below}/"));
        }
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    site.commit("main", &files);
    let found = pages(&serve(&site), &[]);
    for address in &addresses {
        assert!(found.contains_key(address), "{address}");
    }
    for address in ["/about/team/", "/sail-with-us/", "/recipes/soup/"] {
        assert!(found.contains_key(address), "{address}");
    }
}
