//! The sitemap within the bounds of specs/038-sitemaps-discovery SC-002 and SC-003. The bounds of time are
//! the spec's in builds without debug assertions and ten times them otherwise. Unix only, as `serve_timing`
//! is.
#![cfg(unix)]
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_index::{SiteIndex, SiteSitemap};
use application::configuration::load_site;
use application::discovery::{SitemapStore as _, Stored, write};
use application::index::{ContentIndex as _, IndexRebuild as _, IndexStore as _};
use domain::address::{Address, RequestPath};
use domain::configuration::Fingerprint;
use domain::discovery::{DiscoveryFile, SitemapFile};
use jiff::Timestamp;
use testkit::content::{GeneratedPost, generated_indexed_items};
use testkit::fakes::{FakeFilters, FakeMetrics};
use testkit::http::Connection;

use crate::crawling::{addresses, crawled};
use crate::feeds_timing::{beside_feeds, fifty_readers};
use crate::serve_timing::{MEASURING, SLACK, over, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// SC-002, and the part of SC-003 on the memory of the server.
#[test]
fn a_sitemap_of_ten_thousand_posts_is_sent_within_the_bound() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 10);
    let server = Serving::start(&site, &[]);
    let whole = crawled(&server, "/sitemap.xml").text();
    let files: Vec<_> = addresses(&whole)
        .iter()
        .map(|address| address.replace("http://localhost:8080", ""))
        .collect();
    let listed: usize = files
        .iter()
        .map(|file| addresses(&server.get(file).text()).len())
        .sum();
    // With the front page, an author, and 50 tags.
    assert_eq!(listed, 10_052);
    let all = [
        files,
        vec!["/sitemap.xml".to_owned(), "/robots.txt".to_owned()],
    ]
    .concat();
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
    let slow = fifty_readers(connect, &all);
    let (after, _) = usage(server.child.id());
    println!("{idle} KB, {before} KB after 50 visitors of pages, and {after} KB after 50 crawlers");
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
    // Each file is sent in small pieces, and none is kept.
    let grown = after.saturating_sub(before);
    assert!(grown < 10 * 1024, "{grown} KB");

    let slow = beside_feeds(connect, &all);
    assert!(slow < Duration::from_millis(50) * SLACK, "beside: {slow:?}");
}

/// The part of SC-003 on a large site. Its index is made directly, as its content would take minutes.
#[test]
fn the_sitemap_of_a_hundred_thousand_items_is_complete() {
    let _measuring = MEASURING.lock();
    let small = site_with(&site_toml(ONE), 1, 1);
    drop(Serving::start(&small, &[]));
    let like = SiteIndex::new(small.work.join("site").join("index"));
    let build = like.open().unwrap().build().clone();
    let (site, _) = load_site(&TomlFiles, &FakeMetrics::default(), &small.repository()).unwrap();

    let folder = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(folder.path().to_path_buf());
    // Published, each an hour after the one before, for some months.
    let posts: Vec<GeneratedPost> = (0..100_000_i32)
        .map(|at| (1, i16::try_from(at % 2_400).unwrap(), false, 0))
        .collect();
    let items = generated_indexed_items(&posts).into_iter().enumerate();
    let mut rebuild = index.rebuild(&build.types).unwrap();
    for (at, item) in items {
        let address = Address::new(["archive".to_owned(), format!("p{at}")]).unwrap();
        rebuild
            .put(&item.with_address(Some(address)), None)
            .unwrap();
    }
    rebuild.commit(&build).unwrap();

    let store = SiteSitemap::new(&index);
    let (reader, key) = (index.open().unwrap(), Fingerprint::of(b"a site"));
    let now: Timestamp = "2027-01-01T00:00:00Z".parse().unwrap();
    let began = Instant::now();
    let written = write(
        (&reader, &site),
        &FakeFilters::default(),
        &store,
        key,
        now,
        &|| true,
    );
    let written = written.unwrap().unwrap();
    println!(
        "{} entries in {} files written in {:?}",
        written.made.entries,
        written.files,
        began.elapsed()
    );

    let text = |file: &SitemapFile| match store.file(&key, now, file).unwrap() {
        Stored::File(found) => {
            let text = store.text(file, &found.tag).unwrap().unwrap();
            std::io::read_to_string(text).unwrap()
        }
        other => panic!("{other:?}"),
    };
    let mut listed = BTreeSet::new();
    let mut entries = 0;
    for address in addresses(&text(&SitemapFile::Whole)) {
        let path = address.replace("http://localhost:8080/", "/");
        let request = RequestPath::parse(&path, site.base_address()).unwrap();
        let Some(DiscoveryFile::Sitemap(file)) = DiscoveryFile::of(&request) else {
            panic!("{address}");
        };
        let part = text(&file);
        assert!(part.len() <= 1024 * 1024);
        let part = addresses(&part);
        assert!(part.len() <= 2_000);
        entries += part.len();
        listed.extend(part);
    }
    // None twice.
    assert_eq!(entries, listed.len());
    assert_eq!(u64::try_from(entries).unwrap(), written.made.entries);
    for post in [0, 1, 49_999, 99_999] {
        let address = format!("http://localhost:8080/archive/p{post}/");
        assert!(listed.contains(&address), "{address}");
    }
    assert!(entries >= 100_000);
}
