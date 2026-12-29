//! The thread that keeps the sitemap of an instance right
//! (specs/038-sitemaps-discovery research R2, specs/040-blue-green-swaps research R5).

use std::num::NonZero;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use adapter_index::{SiteIndexes, SiteSitemap};
use adapter_telemetry::OtelMetrics;
use application::discovery::{KeptSitemap, SiteFilters, resting};
use application::serving::{Current as _, ReadApart};
use jiff::Timestamp;

use crate::follow::LiveSite;
use crate::instances::tidy;
use crate::make::{Bus, Site};
use crate::memory::give_back;

/// The sitemap of the site of an instance, made with what its extensions decide. Visitors never wait for it. When the site
/// changes, a writing for what it was is given up. A site without a sitemap, and one that search engines are kept out of,
/// has none.
pub struct Sitemap(Option<Keeper>);

struct Keeper {
    site: LiveSite,
    events: Arc<Bus>,
    kept: KeptSitemap<SiteSitemap, OtelMetrics>,
}

impl Sitemap {
    /// That of `site`, whose extensions are those of `events`, in `store`.
    pub fn new(
        (site, events): (LiveSite, &Arc<Bus>),
        store: SiteSitemap,
        metrics: OtelMetrics,
    ) -> Self {
        let first = site.now();
        let wanted = first.site.sitemap().enabled && first.discovery.kept_out().is_none();
        drop(first);
        Self(wanted.then(|| Keeper {
            site,
            events: Arc::clone(events),
            kept: KeptSitemap::new(store, metrics),
        }))
    }

    /// Writes it now, if it is not as it is to be. Whether that worked. Blocks.
    pub fn write(&mut self) -> bool {
        self.0.as_mut().is_none_or(|keeper| {
            let present = keeper.site.now();
            keeper.look(&present);
            // It was not given up, and nothing is due.
            !keeper.kept.has_failed()
        })
    }

    /// Keeps it right on a thread of its own, until the site ends. Its index is one of `indexes`.
    pub fn keep(self, indexes: SiteIndexes) {
        let Some(mut keeper) = self.0 else {
            return;
        };
        thread::spawn(move || {
            while !keeper.site.has_ended() {
                let present = keeper.site.now();
                let pause = keeper.look(&present);
                give_back();
                keeper.site.wait(&present, Instant::now() + pause);
            }
            // It may have been the last that used the index of a former instance, as extensions may take long to decide.
            drop(keeper);
            tidy(&indexes);
        });
    }
}

impl Keeper {
    /// Writes the sitemap of `present` if that is due, and says when to look again.
    fn look(&mut self, present: &Site) -> Duration {
        let processors = thread::available_parallelism().map_or(1, NonZero::get);
        // Should it fail, which is for a damaged index, that of the visitors' says so as well.
        let own = present.index.apart();
        let index = own.as_ref().unwrap_or(&present.index);
        let content = ReadApart {
            served: present,
            index,
        };
        let filters = SiteFilters {
            calls: self.events.as_ref(),
            site: &content,
            rest: resting(processors, thread::sleep),
        };
        let key = present.discovery.key();
        let site = &self.site;
        // Tidying changes the files of the index and not what is in it.
        let wanted = || !site.has_ended() && site.now().discovery.key() == key;
        let of = (index, &present.site);
        self.kept
            .keep(of, &filters, *key, Timestamp::now(), &wanted)
    }
}
