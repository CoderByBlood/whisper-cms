//! Keeping the sitemap of a running server right (specs/038-sitemaps-discovery research R2).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use application::discovery::{KeptSitemap, SitemapStore as _};
use application::index::IndexStore as _;
use application::telemetry::catalogue::SITEMAP_WRITTEN;
use domain::configuration::{Fingerprint, SiteConfiguration};
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{FakeFilter, FakeFilters, FakeIndex, FakeIndexStore, FakeMetrics};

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

/// What keeps the sitemap of a site.
struct Kept<'a> {
    of: (&'a FakeIndex, &'a SiteConfiguration),
    filters: FakeFilters,
    key: Fingerprint,
    sitemap: KeptSitemap<FakeIndexStore, &'a FakeMetrics>,
}

impl Kept<'_> {
    fn keep(&mut self, now: Timestamp) -> Duration {
        self.keep_for(u32::MAX, now)
    }

    /// The same, which is not wanted any more once it was asked `times` times whether it is.
    fn keep_for(&mut self, times: u32, now: Timestamp) -> Duration {
        self.sitemap.keep(
            self.of,
            &self.filters,
            self.key,
            now,
            &crate::support::wanted(times),
        )
    }
}

/// What keeps the sitemap of `site` in `store`.
fn kept<'a>(
    index: &'a FakeIndex,
    site: &'a SiteConfiguration,
    store: &FakeIndexStore,
    metrics: &'a FakeMetrics,
) -> Kept<'a> {
    Kept {
        of: (index, site),
        filters: FakeFilters::default(),
        key: Fingerprint::of(b"a site"),
        sitemap: KeptSitemap::new(store.clone(), metrics),
    }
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
    // Somebody removed it.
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
    assert!(kept.sitemap.has_failed());
    assert_eq!(kept.keep(now()), Duration::ZERO);
    assert!(!kept.sitemap.has_failed());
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

/// FR-018 of specs/039-live-content-updates.
#[test]
fn another_content_has_another_sitemap_and_what_is_outdated_is_given_up() {
    let (store, site) = site();
    let (index, metrics) = (store.open().unwrap(), FakeMetrics::default());
    let mut kept = kept(&index, &site, &store, &metrics);
    assert_eq!(kept.keep(now()), Duration::ZERO);
    assert_eq!(kept.keep(now()), Duration::from_secs(30));
    let first = store.made().unwrap();
    // The same content under a new key, and a filter that is asked again and again.
    kept.key = Fingerprint::of(b"changed");
    let filter = FakeFilter::default()
        .leaving_out(&["/hello/"])
        .adding(&["/a/"], true)
        .adding(&["/b/"], true)
        .adding(&["/c/"], false);
    kept.filters = FakeFilters::default().with("acme/slow", filter);
    let mut most = 0;
    for times in 0.. {
        let before = counted(&metrics).len();
        assert_eq!(kept.keep_for(times, now()), Duration::ZERO);
        let questions = kept.filters.questions().len();
        if counted(&metrics)[before..] == ["stored"] {
            break;
        }
        // The former one is there until then, and each time somebody was asked a little more.
        assert_eq!(counted(&metrics)[before..], ["given_up"]);
        assert_eq!(store.made().unwrap(), first);
        assert!(questions - most <= 4);
        most = questions;
    }
    assert!(most > 4, "{most}");
    assert_ne!(store.made().unwrap(), first);
    // Nothing is written until the next change.
    let writings = counted(&metrics).len();
    assert_eq!(kept.keep(now()), Duration::from_secs(30));
    assert_eq!(counted(&metrics).len(), writings);
    // Failures of the former content do not count for the next.
    let _ = store.clone().failing_sitemap();
    kept.key = Fingerprint::of(b"again");
    assert_eq!(kept.keep(now()).as_secs(), 10);
    assert_eq!(kept.keep(now()).as_secs(), 20);
    kept.key = Fingerprint::of(b"and again");
    assert_eq!(kept.keep(now()).as_secs(), 10);
}
