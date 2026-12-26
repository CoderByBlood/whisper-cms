//! What menus cost visitors (specs/034-navigation-menus SC-007). The bound is the spec's in builds without
//! debug assertions and ten times it otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
use std::fmt::Write as _;
use std::time::Duration;

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::menu_pages::links;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// A menu with a hundred entries in both locations: posts, tags, and addresses.
fn menus() -> String {
    let mut menus = "\n[menus]\nmain = [\n".to_owned();
    for at in 0..50 {
        let _ = writeln!(menus, "  {{ item = \"posts/p{at}\" }},");
    }
    for at in 0..30 {
        let _ = writeln!(menus, "  {{ term = \"tags:t{at}\" }},");
    }
    for at in 0..20 {
        let _ = writeln!(menus, "  {{ address = \"/a{at}/\", label = \"A {at}\" }},");
    }
    menus + "]\n\n[menu_locations]\nprimary = \"main\"\nfooter = \"main\"\n"
}

#[test]
fn fifty_visitors_are_shown_menus_of_a_hundred_entries_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site_with(&(site_toml(ONE) + &menus()), 10_000, 10);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/01/01/p1/", "/tag/t1/"] {
        let page = server.get(address).text();
        for id in ["menu", "foot"] {
            let entries = links(&page, id).map(|lines| lines.len());
            assert_eq!(entries, Some(100), "{address}: {id}");
        }
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
