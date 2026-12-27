//! The thread that keeps the sitemap of a running server right
//! (specs/038-sitemaps-discovery research R2).

use std::num::NonZero;
use std::sync::Arc;
use std::thread;

use adapter_index::SiteSitemap;
use adapter_telemetry::OtelMetrics;
use application::discovery::{KeptSitemap, SiteFilters, resting};
use application::serving::ReadApart;
use domain::configuration::Fingerprint;
use jiff::Timestamp;

use crate::serve::{Bus, Site};

/// Keeps the sitemap of `site` in the store of `kept`, made for its key and with what the extensions of `events`
/// decide, until the process ends: also in the middle of a writing, after which the former sitemap is there.
/// Visitors never wait for it. A site without a sitemap, and one that search engines are kept out of, needs no
/// thread.
pub fn keep(
    (site, events): (&Arc<Site>, &Arc<Bus>),
    kept: (SiteSitemap, Fingerprint),
    metrics: OtelMetrics,
) {
    if !site.site.sitemap().enabled || site.discovery.kept_out().is_some() {
        return;
    }
    let (site, events) = (Arc::clone(site), Arc::clone(events));
    thread::spawn(move || {
        // Should it fail, which is for a damaged index, that of the visitors' says so as well.
        let own = site.index.apart();
        let index = own.as_ref().unwrap_or(&site.index);
        let content = ReadApart {
            served: site.as_ref(),
            index,
        };
        let processors = thread::available_parallelism().map_or(1, NonZero::get);
        let filters = SiteFilters {
            calls: events.as_ref(),
            site: &content,
            rest: resting(processors, thread::sleep),
        };
        let mut kept = KeptSitemap::new((index, &site.site), filters, kept, metrics);
        loop {
            thread::sleep(kept.keep(Timestamp::now()));
        }
    });
}
