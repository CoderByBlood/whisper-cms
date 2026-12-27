//! Keeping the sitemap of a running server right (specs/038-sitemaps-discovery research R2).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use application::discovery::{KeptSitemap, SitemapStore as _};
use application::index::IndexStore as _;
use application::telemetry::catalogue::SITEMAP_WRITTEN;
use domain::configuration::{Fingerprint, SiteConfiguration};
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{FakeFilters, FakeIndex, FakeIndexStore, FakeMetrics};

use crate::history::{History, SITE, settings};
use crate::themed::{now, post};

const DAY: SignedDuration = SignedDuration::from_hours(24);

/// A site with a post of now and one of 20 seconds after `now() + DAY`.
fn site() -> (FakeIndexStore, SiteConfiguration) {
    let later = (now() + DAY + SignedDuration::from_secs(20)).to_string();
    let later = format!(
        "+++\ntitle = \"Later\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = {later}\n+++\nx\n"
    );
    let hello = post("Hello", 2, "", "Hi\n");
    let files = [
        ("site.toml", SITE),
        ("content/posts/hello.md", hello.as_str()),
        ("content/posts/later.md", later.as_str()),
    ];
    let (store, _) = History::of(&[&files]).index(SITE);
    (store, settings(SITE))
}

/// What keeps the sitemap of `site` in `store`.
fn kept<'a>(
    index: &'a FakeIndex,
    site: &'a SiteConfiguration,
    store: &FakeIndexStore,
    metrics: &'a FakeMetrics,
) -> KeptSitemap<'a, FakeIndex, FakeFilters, FakeIndexStore, &'a FakeMetrics> {
    let kept = (store.clone(), Fingerprint::of(b"a site"));
    KeptSitemap::new((index, site), FakeFilters::default(), kept, metrics)
}

/// How often a sitemap was written, and with what outcome.
fn counted(metrics: &FakeMetrics) -> Vec<&'static str> {
    let all = metrics.recorded().into_iter();
    let all = all.filter(|one| one.name == SITEMAP_WRITTEN.metric().name());
    all.flat_map(|one| one.labels)
        .map(|(_, value)| value)
        .collect()
}

fn entries(store: &FakeIndexStore) -> Option<u64> {
    store.made().unwrap().map(|made| made.entries)
}

#[test]
fn it_is_written_once_and_again_when_a_moment_has_come() {
    let (store, site) = site();
    let (index, metrics) = (store.open().unwrap(), FakeMetrics::default());
    let mut kept = kept(&index, &site, &store, &metrics);
    assert_eq!(kept.keep(now()), Duration::ZERO);
    let first = entries(&store).unwrap();
    // The next moment is far, so only the clock is looked at.
    for hour in 0..20 {
        let at = now() + SignedDuration::from_hours(hour);
        assert_eq!(kept.keep(at), Duration::from_secs(30));
    }
    assert_eq!(kept.keep(now() + DAY), Duration::from_secs(20));
    assert_eq!(counted(&metrics), ["stored"]);
    let then = now() + DAY + SignedDuration::from_secs(20);
    assert_eq!(kept.keep(then), Duration::ZERO);
    assert_eq!(entries(&store), Some(first + 1));
    // Nothing else is scheduled.
    assert_eq!(kept.keep(then), Duration::from_secs(30));
    assert_eq!(counted(&metrics), ["stored", "stored"]);
    // The index was rebuilt, which removes the sitemap.
    store.remove_sitemap();
    assert_eq!(kept.keep(then), Duration::ZERO);
    assert_eq!(entries(&store), Some(first + 1));
    // The clock was set back.
    assert_eq!(kept.keep(now()), Duration::ZERO);
    assert_eq!(entries(&store), Some(first));
    assert_eq!(counted(&metrics).len(), 4);
}

#[test]
fn what_cannot_be_written_is_tried_again_after_longer_and_longer() {
    let (store, site) = site();
    let store = store.failing_sitemap();
    let (index, metrics) = (store.open().unwrap(), FakeMetrics::default());
    let mut kept = kept(&index, &site, &store, &metrics);
    let waited: Vec<_> = (0..9).map(|_| kept.keep(now()).as_secs()).collect();
    assert_eq!(waited, [10, 20, 40, 80, 160, 320, 600, 600, 600]);
    assert_eq!(entries(&store), None);
    let _ = store.clone().failing_sitemap_after(100);
    assert_eq!(kept.keep(now()), Duration::ZERO);
    assert!(entries(&store).is_some());
    assert_eq!(
        counted(&metrics)
            .iter()
            .filter(|one| **one == "failed")
            .count(),
        9
    );
    // The next failure begins with the shortest pause.
    let _ = store.clone().failing_sitemap();
    let later: Timestamp = now() + DAY + DAY;
    assert_eq!(kept.keep(later).as_secs(), 10);
}
