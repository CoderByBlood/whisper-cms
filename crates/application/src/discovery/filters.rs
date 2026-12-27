//! The extensions of a site that is served, which decide about its sitemap
//! (specs/038-sitemaps-discovery research R4, R5).

use std::time::{Duration, Instant};

use domain::content::ContentId;
use domain::discovery::{Answered, NotAdded};
use domain::endpoint::EndpointTable;
use domain::extension::{Event, EventName};
use domain::policy::ExtensionId;
use jiff::Timestamp;

use super::filter::SitemapFilters;
use crate::extensions::{Filtering, Reading, Unanswered};
use crate::index::IndexError;

/// The content of a site, for the extensions that decide about its sitemap.
pub trait SitemapContent {
    /// What visitors see at `at`, for a call about entries that lead to these `items`.
    fn reading_of<'a>(&'a self, items: &'a [Option<ContentId>], at: Timestamp)
    -> impl Reading + 'a;

    /// The full address of what visitors find at `address` at `at`, on a site with these `endpoints`, if an
    /// extension may add that to the sitemap: a page of a route of the theme, an endpoint that anybody can
    /// get, or an archive of a date.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn addable(
        &self,
        address: &str,
        at: Timestamp,
        endpoints: &EndpointTable,
    ) -> Result<Result<String, NotAdded>, IndexError>;
}

/// The extensions that `calls` runs for the `site`.
#[derive(Clone, Copy, Debug)]
pub struct SiteFilters<'a, B, W, R> {
    /// Runs their handlers.
    pub calls: &'a B,
    /// The site.
    pub site: &'a W,
    /// Rests after a call that took so long, so that other work goes first.
    pub rest: R,
}

/// How to rest after each call of a handler that decides about the sitemap, on a computer with so many
/// `processors`: with a single one, `sleep` for as long as the call took, so that visitors get at least half of it.
pub fn resting(processors: usize, sleep: impl Fn(Duration)) -> impl Fn(Duration) {
    let times = u32::from(processors == 1);
    move |took| sleep(took * times)
}

impl<B: Filtering, W: SitemapContent, R: Fn(Duration)> SitemapFilters for SiteFilters<'_, B, W, R> {
    fn asked(&self, event: EventName) -> Vec<ExtensionId> {
        self.calls.filters(event)
    }

    fn ask(
        &self,
        extension: &ExtensionId,
        event: &Event,
        items: &[Option<ContentId>],
        at: Timestamp,
    ) -> Result<Answered, Unanswered> {
        let started = Instant::now();
        let reading = self.site.reading_of(items, at);
        let answer = self.calls.filter(extension, event, items.len(), &reading);
        (self.rest)(started.elapsed());
        answer
    }

    fn find(&self, address: &str, at: Timestamp) -> Result<Result<String, NotAdded>, IndexError> {
        self.site.addable(address, at, self.calls.endpoint_table())
    }
}
