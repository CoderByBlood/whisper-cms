//! What the default theme costs visitors (specs/032-default-theme SC-002; also specs/025-theme-runtime SC-001, as
//! the starter of themes is this theme). Unix only, as `measuring` is.
#![cfg(unix)]

use std::time::Duration;

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::measuring::{fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn fifty_visitors_are_shown_the_pages_of_the_default_theme_in_fifty_milliseconds() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/01/01/p1/", "/tag/t1/"] {
        let page = server.get(address).text();
        assert!(page.contains("id=\"mode\""), "{address}: {page}");
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}
