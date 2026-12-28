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
/// sleep, and somebody can remove what is stored.
const LOOK: Duration = Duration::from_secs(30);

/// The sitemap of a site that is served, which changes with its content and with the time.
#[derive(Debug)]
pub struct KeptSitemap<D, M> {
    /// Where the sitemap is stored.
    store: D,
    /// Where writings are counted.
    metrics: M,
    /// What it was made for the last time.
    key: Option<Fingerprint>,
    /// How many times in a row it could not be written.
    failed: usize,
    /// Whether the log says which extensions it is made without.
    told: bool,
}

impl<D: SitemapStore, M: Metrics> KeptSitemap<D, M> {
    /// The sitemap that is kept in `store`. Its writings are counted in `metrics`.
    pub const fn new(store: D, metrics: M) -> Self {
        Self {
            store,
            metrics,
            key: None,
            failed: 0,
            told: false,
        }
    }

    /// Writes the sitemap of the `site` with this index and this configuration, made for `key`, if that is due at
    /// `now`, with what `filters` decide, and says how long to wait before the next call. When it cannot be written,
    /// what is stored stays as it is, and the log says why, once until it can. The same is so when it is not
    /// `wanted` any more, as the content changed meanwhile.
    pub fn keep<I: ContentIndex, F: SitemapFilters>(
        &mut self,
        site: (&I, &SiteConfiguration),
        filters: &F,
        key: Fingerprint,
        now: Timestamp,
        wanted: &impl Fn() -> bool,
    ) -> Duration {
        // What cannot be read is written again.
        let made = self.store.made().ok().flatten();
        let due = due(made.as_ref(), &key, now);
        if self.key != Some(key) {
            // Another content, about which nothing was tried or said.
            self.failed = 0;
            self.told = false;
        }
        self.key = Some(key);
        let reason = match due {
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
        match self.write(reason, site, filters, (key, now), wanted) {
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

    /// Whether it could not be written the last time that it was due.
    #[must_use]
    pub const fn has_failed(&self) -> bool {
        self.failed > 0
    }

    /// Writes it for `reason`.
    fn write<I: ContentIndex, F: SitemapFilters>(
        &self,
        reason: &'static str,
        site: (&I, &SiteConfiguration),
        filters: &F,
        (key, now): (Fingerprint, Timestamp),
        wanted: &impl Fn() -> bool,
    ) -> Result<(), IndexError> {
        let span = write_span(reason);
        let written = span.in_scope(|| write(site, filters, &self.store, key, now, wanted));
        let outcome = match &written {
            Ok(Some(_)) => "stored",
            Ok(None) => "given_up",
            Err(_) => "failed",
        };
        span.record("outcome", outcome);
        self.metrics
            .add(&SITEMAP_WRITTEN, 1, &[Label::new("outcome", outcome)]);
        written.map(|written| written.iter().for_each(|written| tell(&span, written)))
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
