//! Keeping a certificate of the operator's own (research R17 and R21).

use std::path::PathBuf;

use domain::certificate::{CertificateFacts, CertificatePair};
use domain::serving_way::SiteHosts;
use jiff::Timestamp;

use super::tell::Told;
use super::{CertificateError, CertificateFiles, CertificateUse, Event, Step};
use crate::telemetry::Metrics;

/// Looks after the files of a certificate that someone else renews.
#[derive(Debug)]
pub struct KeepOwn<F, U, M> {
    files: F,
    shown: U,
    metrics: M,
    chain: PathBuf,
    key: PathBuf,
    hosts: SiteHosts,
    told: Told,
    /// The files as they were when they were put in use.
    pair: Option<CertificatePair>,
    /// Why the files could not be used at the last look, and whether that was told.
    trouble: Option<(&'static str, bool)>,
}

impl<F: CertificateFiles, U: CertificateUse, M: Metrics> KeepOwn<F, U, M> {
    /// Keeps the certificate at `chain` with the key at `key`, which `files` reads, for `hosts` in use
    /// by `shown`. Does nothing before the first [`step`](Self::step).
    pub fn new(
        (files, shown, metrics): (F, U, M),
        (chain, key): (PathBuf, PathBuf),
        hosts: SiteHosts,
    ) -> Self {
        Self {
            files,
            shown,
            metrics,
            chain,
            key,
            hosts,
            told: Told::default(),
            pair: None,
            trouble: None,
        }
    }

    /// Every certificate that is put in use from now on must be for these `hosts`. The one in use stays.
    pub fn serve(&mut self, hosts: SiteHosts) {
        self.hosts = hosts;
    }

    /// Reads the files at `now`, and puts the certificate in use when it is another one than before.
    ///
    /// Files that cannot be used change nothing. They are told of once, at the second look that finds the
    /// same, as they may be half-replaced at the first; but at once when no certificate is in use yet.
    pub fn step(&mut self, now: Timestamp) -> Step {
        let read = self.files.read(&self.chain, &self.key);
        let event = match read.and_then(|pair| self.take(pair, now)) {
            Ok(taken) => {
                self.trouble = None;
                taken.map(|facts| self.told.put_in_use(facts, &self.metrics))
            }
            Err(error) => {
                let first = self.told.in_use().is_none();
                unless_told(&mut self.trouble, first, error)
            }
        };
        self.told
            .step(event.into_iter().collect(), now, &self.metrics)
    }

    /// Puts `pair` in use, unless it is in use.
    fn take(
        &mut self,
        pair: CertificatePair,
        now: Timestamp,
    ) -> Result<Option<CertificateFacts>, CertificateError> {
        if self.pair.as_ref().is_some_and(|used| used.is(&pair)) {
            return Ok(None);
        }
        self.shown
            .check(&pair, &self.hosts, now)
            .and_then(|facts| self.shown.put_in_use(&pair).map(|()| facts))
            .map(|facts| {
                self.pair = Some(pair);
                Some(facts)
            })
    }
}

/// What to tell of `error`, after `trouble` at the last look: nothing when it was told, and nothing when
/// this is the `first` time it is seen.
fn unless_told(
    trouble: &mut Option<(&'static str, bool)>,
    at_once: bool,
    error: CertificateError,
) -> Option<Event> {
    let (again, told) = trouble.map_or((false, false), |(kind, told)| (kind == error.kind(), told));
    let tell = at_once || again;
    *trouble = Some((error.kind(), tell));
    (tell && !(again && told)).then_some(Event::FilesRefused(error))
}
