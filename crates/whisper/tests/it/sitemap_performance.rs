//! What memory sending a sitemap takes (specs/038-sitemaps-discovery SC-003). Unix only, for `ps`.
#![cfg(unix)]

use testkit::http::Connection;

use crate::crawling::{addresses, all_files};
use crate::measuring::{fifty_readers, over, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// The part of SC-003 on the memory of the server.
#[test]
fn sending_a_sitemap_of_ten_thousand_posts_takes_little_memory() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    let server = Serving::start(&site, &[]);
    // With the front page, an author, and 50 tags.
    let all = all_files(&server, 10_052);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);

    // Any fifty visitors make the server grow, as the allocator keeps freed memory for each thread. So others
    // read pages first, and what the crawlers add to that is the sitemap's.
    let posts = server.get("/sitemap-items-posts-1.xml").text();
    let pages: Vec<_> = addresses(&posts)
        .iter()
        .take(500)
        .map(|address| address.replace("http://localhost:8080", ""))
        .collect();
    assert_eq!(pages.len(), 500);
    let (idle, _) = usage(server.child.id());
    fifty_readers(connect, &pages);
    let (before, _) = usage(server.child.id());
    fifty_readers(connect, &all);
    let (after, _) = usage(server.child.id());
    println!("{idle} KB, {before} KB after 50 visitors of pages, and {after} KB after 50 crawlers");
    // Each file is sent in small pieces, and none is kept.
    let grown = after.saturating_sub(before);
    assert!(grown < 10 * 1024, "{grown} KB");
}
