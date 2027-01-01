//! How soon a sitemap is sent (specs/038-sitemaps-discovery SC-002). Unix only, as `measuring` is.
#![cfg(unix)]

use std::time::Duration;

use testkit::http::Connection;

use crate::crawling::all_files;
use crate::feeds_reference::beside_feeds;
use crate::measuring::{fifty_readers, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// SC-002.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn a_sitemap_of_ten_thousand_posts_is_sent_within_the_bound() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    let server = Serving::start(&site, &[]);
    // With the front page, an author, and 50 tags.
    let all = all_files(&server, 10_052);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = fifty_readers(connect, &all);
    assert!(slow < Duration::from_millis(50), "{slow:?}");
    let slow = beside_feeds(connect, &all);
    assert!(slow < Duration::from_millis(50), "beside: {slow:?}");
}
