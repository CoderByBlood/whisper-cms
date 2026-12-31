//! Reading the sitemap of a running server as a crawler does, for the process tests
//! (specs/038-sitemaps-discovery).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Reply;

use crate::serving::Serving;
use crate::site_repository::Site;

/// What the log says of a sitemap that was written.
const STORED: &str = "the sitemap is stored";

/// Starts a server of the newest commit, which logs what it writes.
pub fn start(site: &Site) -> Serving {
    Serving::pulled(site, &["--log", "info"])
}

/// What `server` answers at `file`, once its sitemap is written.
pub fn crawled(server: &Serving, file: &str) -> Reply {
    let began = Instant::now();
    loop {
        let reply = server.get(file);
        if reply.status != 503 {
            return reply;
        }
        assert_eq!(reply.header("retry-after"), Some("10"));
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        let late = began.elapsed() > Duration::from_mins(1);
        assert!(!late, "there is no sitemap: {}", server.log());
        thread::sleep(Duration::from_millis(10));
    }
}

/// The complete addresses that the file `text` lists.
pub fn addresses(text: &str) -> Vec<String> {
    let after = text.split("<loc>").skip(1);
    let address = |rest: &str| rest.split_once("</loc>").unwrap().0.to_owned();
    after.map(address).collect()
}

/// How often `server` has written its sitemap, as its log says.
pub fn writings(server: &Serving) -> usize {
    server.log().matches(STORED).count()
}

/// The path of every file of the sitemap of a server whose sitemap lists `count` addresses, and of what leads to them.
pub fn all_files(server: &Serving, count: usize) -> Vec<String> {
    let whole = crawled(server, "/sitemap.xml").text();
    let files: Vec<_> = addresses(&whole)
        .iter()
        .map(|address| address.replace("http://localhost:8080", ""))
        .collect();
    let listed: usize = files
        .iter()
        .map(|file| addresses(&server.get(file).text()).len())
        .sum();
    assert_eq!(listed, count);
    [
        files,
        vec!["/sitemap.xml".to_owned(), "/robots.txt".to_owned()],
    ]
    .concat()
}
