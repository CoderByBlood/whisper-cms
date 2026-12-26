//! What the default theme costs visitors (specs/032-default-theme SC-002; also specs/025-theme-runtime
//! SC-001, as the starter of themes is this theme). The bound is the spec's in builds without debug
//! assertions and ten times it otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
use std::time::Duration;

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

#[test]
fn fifty_visitors_are_shown_the_pages_of_the_default_theme_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 10);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/01/01/p1/", "/tag/t1/"] {
        let page = server.get(address).text();
        assert!(page.contains("id=\"mode\""), "{address}: {page}");
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
