//! Keeping the sitemap of a running server right (specs/038-sitemaps-discovery research R2).

use std::collections::BTreeMap;
use std::time::Duration;

use domain::configuration::{Fingerprint, SiteConfiguration};
use jiff::Timestamp;
use tracing::field::Empty;

use super::due::{Due, due, pauses};
use super::filter::SitemapFilters;
use super::ports::{Made, SitemapStore};
use super::write::{Written, write};
use crate::index::{ContentIndex, IndexError};
use crate::telemetry::catalogue::SITEMAP_WRITTEN;
use crate::telemetry::{Label, Metrics};

/// The longest time without a look at the clock and at what is stored: a clock can be set, a computer can
/// sleep, and the index can be rebuilt, which removes the sitemap.
const LOOK: Duration = Duration::from_secs(30);

/// The sitemap of a site that is served. What it is made from does not change while the server runs, but
/// for the time.
#[derive(Debug)]
pub struct KeptSitemap<'a, I, F, D, M> {
    /// The index of the content, and the configuration.
    site: (&'a I, &'a SiteConfiguration),
    /// The extensions that decide about it.
    filters: F,
    /// Where the sitemap is stored.
    store: D,
    /// What it is made for.
    key: Fingerprint,
    /// Where writings are counted.
    metrics: M,
    /// How many times in a row it could not be written.
    failed: usize,
    /// Whether the log says which extensions it is made without.
    told: bool,
}

impl<'a, I, F, D, M> KeptSitemap<'a, I, F, D, M>
where
    I: ContentIndex,
    F: SitemapFilters,
    D: SitemapStore,
    M: Metrics,
{
    /// The sitemap of the `site` with this index and this configuration, about which `filters` decide. It is
    /// kept in `store`, made for `key`, and its writings are counted in `metrics`.
    pub fn new(
        site: (&'a I, &'a SiteConfiguration),
        filters: F,
        (store, key): (D, Fingerprint),
        metrics: M,
    ) -> Self {
        Self {
            site,
            filters,
            store,
            key,
            metrics,
            failed: 0,
            told: false,
        }
    }

    /// Writes the sitemap if that is due at `now`, and says how long to wait before the next call. When it
    /// cannot be written, what is stored stays as it is, and the log says why, once until it can.
    pub fn keep(&mut self, now: Timestamp) -> Duration {
        // What cannot be read is written again.
        let made = self.store.made().ok().flatten();
        let reason = match due(made.as_ref(), &self.key, now) {
            Due::Nothing(until) => {
                self.failed = 0;
                // A server that starts says it again, as nobody is asked again.
                if !self.told {
                    self.told = true;
                    made.iter().for_each(tell_without);
                }
                let until = until.map(|until| until.duration_since(now).unsigned_abs());
                return until.map_or(LOOK, |until| until.min(LOOK));
            }
            _ if self.failed > 0 => "retry",
            Due::Refresh => "moment",
            Due::Make => "none",
        };
        match self.write(reason, now) {
            Ok(()) => {
                self.failed = 0;
                self.told = true;
                Duration::ZERO
            }
            Err(error) => {
                if self.failed == 0 {
                    warn(&error);
                }
                let pause = pauses().nth(self.failed);
                self.failed += 1;
                pause.unwrap_or(LOOK)
            }
        }
    }

    /// Writes it for `reason`.
    fn write(&self, reason: &'static str, now: Timestamp) -> Result<(), IndexError> {
        let span = write_span(reason);
        let written = span.in_scope(|| write(self.site, &self.filters, &self.store, self.key, now));
        let outcome = if written.is_ok() { "stored" } else { "failed" };
        span.record("outcome", outcome);
        self.metrics
            .add(&SITEMAP_WRITTEN, 1, &[Label::new("outcome", outcome)]);
        written.map(|written| tell(&span, &written))
    }
}

/// The span of one writing. No address is in it.
fn write_span(reason: &'static str) -> tracing::Span {
    tracing::info_span!(
        "whisper.sitemap.write",
        reason,
        outcome = Empty,
        entries = Empty,
        files = Empty,
    )
}

/// Says in the log which extensions the sitemap was `made` without.
fn tell_without(made: &Made) {
    for (extension, reason) in &made.without {
        tracing::warn!(
            %extension,
            reason,
            "the sitemap is made without what this extension decides, as it failed; it is asked again \
             when something changes"
        );
    }
}

/// Says in the log what each extension decided, and why addresses of theirs are not in the sitemap. None of
/// them is in it.
fn tell_decided(written: &Written) {
    for (extension, decided) in &written.decided {
        let (left_out, added) = (decided.left_out, decided.added);
        tracing::info!(%extension, left_out, added, "an extension decided about the sitemap");
        let mut reasons = BTreeMap::<_, usize>::new();
        for (_, reason) in &decided.not_added {
            *reasons.entry(*reason).or_default() += 1;
        }
        for (reason, addresses) in reasons {
            tracing::warn!(
                %extension,
                addresses,
                %reason,
                "addresses that an extension adds are not in the sitemap"
            );
        }
    }
}

/// Records what was `written` in `span` and says it in the log.
fn tell(span: &tracing::Span, written: &Written) {
    let (entries, files) = (written.made.entries, written.files);
    span.record("entries", entries);
    span.record("files", files);
    span.in_scope(|| tracing::info!(entries, files, "the sitemap is stored"));
    span.in_scope(|| {
        tell_decided(written);
        tell_without(&written.made);
    });
    if written.too_long > 0 {
        tracing::warn!(
            addresses = written.too_long,
            "addresses are not in the sitemap, as they are longer than one may have"
        );
    }
}

/// Says in the log that the sitemap cannot be written because of `error`.
fn warn(error: &IndexError) {
    tracing::warn!(%error, "the sitemap cannot be written, and is tried again");
}
