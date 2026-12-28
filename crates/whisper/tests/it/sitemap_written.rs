//! Process tests of when the sitemap is written (specs/038-sitemaps-discovery SC-010, US9).

use std::fs;

use jiff::{SignedDuration, Timestamp};

use crate::crawling::{addresses, crawled, start, writings};
use crate::indexed::present_folder;
use crate::settings::{SHARED, shop, site as with_plugin, write};
use crate::site_repository::{ONE, Site, assert_status, site_toml};

const MAP: &str = "/sitemap.xml";

fn page(date: &str) -> String {
    format!("---\ntitle: T\nauthor: ana\nstatus: published\ndate: {date}\n---\nHi\n")
}

/// What a new server of `site` answers at once for the sitemap, and what it has once it was written `times`
/// times.
fn served(site: &Site, times: usize) -> (u16, String) {
    let server = start(site);
    let first = server.get(MAP);
    let text = crawled(&server, MAP).text();
    // The log says it a little later than the sitemap is there.
    if times == 0 {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    server.log_when(|_| writings(&server) >= times);
    assert_eq!(writings(&server), times, "{}", server.log());
    // What was there from the start is not sent when something changed since.
    if first.status == 200 {
        assert_eq!(first.text(), text);
    }
    (first.status, text)
}

#[test]
fn it_is_written_only_when_something_changed() {
    let site = Site::new(ONE);
    let post = page("2026-01-02T00:00:00Z");
    site.commit("main", &[("content/posts/one.md", post.as_bytes())]);
    let server = start(&site);
    let first = crawled(&server, MAP).text();
    assert!(first.contains("/2026/01/02/one/"), "{first}");
    for _ in 0..1_000 {
        assert_eq!(server.get(MAP).status, 200);
    }
    server.log_when(|_| writings(&server) > 0);
    assert_eq!(writings(&server), 1, "{}", server.log());
    drop(server);

    // A restart, and a commit that changes neither content nor configuration.
    assert_eq!(served(&site, 0), (200, first.clone()));
    site.commit("main", &[("index.md", b"another\n")]);
    assert_eq!(served(&site, 0), (200, first.clone()));

    // The configuration, and the content.
    let title = site_toml(ONE).replace("Pulled", "Renamed");
    site.commit("main", &[("site.toml", title.as_bytes())]);
    assert_eq!(served(&site, 1).1, first);
    site.commit("main", &[("content/posts/two.md", post.as_bytes())]);
    let (_, second) = served(&site, 1);
    assert_eq!(addresses(&second).len(), addresses(&first).len() + 1);

    // An index that is built again has the same content, so the sitemap stays; one that is gone took it along.
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_eq!(served(&site, 0).1, second);
    fs::remove_dir_all(site.work.join("site").join("index")).unwrap();
    assert_eq!(served(&site, 1).1, second);
}

#[test]
fn it_is_written_anew_for_changed_extensions() {
    let site = with_plugin(
        &[("acme/shop", &shop())],
        &[(SHARED, "currency = \"EUR\"\ndays = 14\n")],
    );
    served(&site, 1);
    served(&site, 0);
    write(&site, &[(SHARED, "currency = \"EUR\"\ndays = 15\n")]);
    served(&site, 1);
    // One grant less.
    let policy = "policy/grants.toml";
    let grants = site
        .git
        .run(&site.origin, &["show", &format!("main:{policy}")]);
    let grants = grants.unwrap();
    let fewer = grants.replace("\"observe-requests\", ", "");
    assert_ne!(fewer, grants);
    site.commit("main", &[(policy, fewer.as_bytes())]);
    served(&site, 1);
}

/// FR-003, and that the former sitemap is given until the new one is there.
#[test]
fn a_scheduled_post_is_in_it_when_its_moment_has_come() {
    let site = Site::new(ONE);
    // On a slow machine, a server may have its sitemap only after the moment: then there is another one.
    let started = [12, 24, 48].into_iter().find_map(|ahead| {
        let moment = Timestamp::now() + SignedDuration::from_secs(ahead);
        let scheduled = page(&format!("{moment:.0}"));
        site.commit("main", &[("content/posts/later.md", scheduled.as_bytes())]);
        let server = start(&site);
        let before = crawled(&server, MAP).text();
        server.log_when(|_| writings(&server) > 0);
        (Timestamp::now() < moment).then_some((moment, server, before))
    });
    let (moment, server, before) = started.unwrap();
    assert!(!before.contains("/later/"), "{before}");
    while Timestamp::now() < moment + SignedDuration::from_secs(1) {
        assert_eq!(server.get(MAP).status, 200);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let after = server.log_with(&["reason=\"moment\""]);
    assert_eq!(after.matches("the sitemap is stored").count(), 2, "{after}");
    let text = server.get(MAP).text();
    assert!(text.contains("/later/"), "{text}");
}

#[test]
fn the_server_does_not_wait_for_it() {
    let site = Site::new(ONE);
    let server = start(&site);
    assert_eq!(server.get("/").status, 200);
    assert_eq!(server.get("/robots.txt").status, 200);
    crawled(&server, MAP);
    let folder = present_folder(&site);
    assert!(fs::exists(folder.join("meta.json")).is_ok_and(|there| there));
}
