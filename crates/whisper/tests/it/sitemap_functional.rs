//! The sitemap of a large site is complete (specs/038-sitemaps-discovery SC-003). So many items need a release build.

use std::collections::BTreeSet;
use std::time::Instant;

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

use crate::crawling::addresses;
use crate::indexed::present;
use crate::measuring::site_with;
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// The part of SC-003 on a large site. Its index is made directly, as its content would take minutes.
#[test]
fn the_sitemap_of_a_hundred_thousand_items_is_complete() {
    let small = site_with(&site_toml(ONE), 1, 1);
    drop(Serving::start(&small, &[]));
    let like = present(&small);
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
