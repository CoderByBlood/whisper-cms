//! The thread that keeps the sitemap of a running server right
//! (specs/038-sitemaps-discovery research R2).

use std::num::NonZero;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use adapter_index::SiteSitemap;
use adapter_telemetry::OtelMetrics;
use application::discovery::{KeptSitemap, SiteFilters, resting};
use application::serving::{Current as _, ReadApart};
use jiff::Timestamp;

use crate::follow::LiveSite;
use crate::memory::give_back;
use crate::serve::Bus;

/// Keeps the sitemap of the present `site` in `store`, with what the extensions of `events` decide, until the process
/// ends: also in the middle of a writing, after which the former sitemap is there. Visitors never wait for it. When the
/// site changes, a writing for what it was is given up. A site without a sitemap, and one that search engines are kept
/// out of, needs no thread.
pub fn keep((site, events): (LiveSite, &Arc<Bus>), store: SiteSitemap, metrics: OtelMetrics) {
    let first = site.now();
    if !first.site.sitemap().enabled || first.discovery.kept_out().is_some() {
        return;
    }
    drop(first);
    let events = Arc::clone(events);
    thread::spawn(move || {
        let processors = thread::available_parallelism().map_or(1, NonZero::get);
        let mut kept = KeptSitemap::new(store, metrics);
        loop {
            let present = site.now();
            // Should it fail, which is for a damaged index, that of the visitors' says so as well.
            let own = present.index.apart();
            let index = own.as_ref().unwrap_or(&present.index);
            let content = ReadApart {
                served: present.as_ref(),
                index,
            };
            let filters = SiteFilters {
                calls: events.as_ref(),
                site: &content,
                rest: resting(processors, thread::sleep),
            };
            let key = present.discovery.key();
            // Tidying changes the files of the index and not what is in it.
            let wanted = || site.now().discovery.key() == key;
            while site.is_present(&present) {
                let of = (index, &present.site);
                let pause = kept.keep(of, &filters, *key, Timestamp::now(), &wanted);
                give_back();
                site.wait(&present, Instant::now() + pause);
            }
        }
    });
}
