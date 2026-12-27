//! What widgets cost visitors (specs/035-theme-regions-widgets SC-006). The bound is the spec's in builds without
//! debug assertions and ten times it otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
use std::time::Duration;

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::region_pages::sidebar;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// A widget of each kind, each with the most that it can show.
const WIDGETS: &str = "
[menus]
links = [{ item = \"posts/p1\" }, { front_page = true, label = \"Home\" }]

[regions]
sidebar = [
  { widget = \"recent-posts\", count = 20, dates = true },
  { widget = \"categories\", counts = true },
  { widget = \"tag-cloud\", count = 100 },
  { widget = \"search\" },
  { widget = \"archives\", count = 120, counts = true },
  { widget = \"menu\", menu = \"links\", title = \"Links\" },
  { widget = \"html\", html = \"<p>We sail.</p>\" },
]
";

#[test]
fn fifty_visitors_are_shown_a_sidebar_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site_with(&(site_toml(ONE) + WIDGETS), 10_000, 10);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/01/01/p1/", "/tag/t1/"] {
        let page = server.get(address).text();
        let links = sidebar(&page).unwrap_or_default().matches("<a ").count();
        // Twenty posts, the fifty tags of the site, and its month, front page, and first post.
        assert!(links >= 73, "{address}: {links}");
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    println!("95 % within {slow:?}");
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
