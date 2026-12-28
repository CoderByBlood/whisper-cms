//! Process tests of a sitemap that cannot be written (specs/038-sitemaps-discovery FR-031, US9).

use std::thread;
use std::time::Duration;

use adapter_index::{SiteIndex, SiteSitemap};
use application::discovery::SitemapStore as _;

use crate::crawling::{crawled, start, writings};
use crate::serve_stop::{CTRL_C, serving, terminal};
use crate::site_repository::{ONE, Site, assert_status};

const MAP: &str = "/sitemap.xml";

#[test]
fn while_another_process_writes_the_sitemap_the_site_is_served_and_the_sitemap_later() {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let index = SiteIndex::new(site.work.join("site").join("index"));
    let other = SiteSitemap::new(&index);
    let writing = other.write().unwrap();
    let server = start(&site);
    let log = server.log_with(&["the sitemap cannot be written"]);
    assert!(
        log.contains("another WhisperCMS process is writing the content index"),
        "{log}"
    );
    for path in ["/", "/robots.txt"] {
        assert_eq!(server.get(path).status, 200, "{path}");
    }
    assert_eq!(server.get(MAP).status, 503);
    drop(writing);
    // Another process replaces the content index before the next try.
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_eq!(crawled(&server, MAP).status, 200);
    let log = server.log_when(|_| writings(&server) > 0);
    assert_eq!(writings(&server), 1, "{log}");
    assert_eq!(log.matches("cannot be written").count(), 1, "{log}");
    assert_eq!(server.get("/").status, 200);
}

#[test]
fn a_server_ends_at_once_while_it_writes() {
    let site = Site::new(ONE);
    let post =
        "---\ntitle: T\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n";
    let paths: Vec<_> = (0..500).map(|n| format!("content/posts/p{n}.md")).collect();
    let files: Vec<_> = paths
        .iter()
        .map(|path| (path.as_str(), post.as_bytes()))
        .collect();
    site.commit("main", &files);
    let mut terminal = terminal(&site, &[]);
    serving(&mut terminal);
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    thread::sleep(Duration::from_millis(10));
    // Whatever was written before, the next server has a whole sitemap.
    let server = start(&site);
    let text = crawled(&server, MAP).text();
    assert_eq!(text.matches("<loc>").count(), 502, "{text}");
}
