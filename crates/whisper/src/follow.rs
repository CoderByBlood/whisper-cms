//! The thread that keeps the content of a running server in step with its repository
//! (specs/039-live-content-updates research R5, R7, R9).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::{CommitFiles, GixRepositories, GixRepository};
use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use adapter_sandbox::Locked;
use adapter_signing::SshSignatures;
use adapter_telemetry::OtelMetrics;
use application::configuration::Invalid;
use application::content::{Formats, SiteRules};
use application::index::{IndexStore as _, RebuildError, Updated};
use application::live::{Live, Looks, Present, Report, Reports, Turn, Turns, Watched, Why};
use application::repository::{Fetched, GitError, SiteRepositories as _, Verification};
use application::serving::{Current as _, NextCommit, ServedState, icon_of};
use application::telemetry::{Label, Metrics as _, catalogue};
use domain::configuration::SiteDirectory;
use domain::content::ContentId;
use domain::discovery::SiteIcon;
use domain::policy::PolicySet;
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::memory::give_back;
use crate::serve::{Site, refusal_text};
use crate::validate::problem_lines;

/// The site that a server answers from, which changes with its content.
pub type LiveSite = Live<Site, Locked<Present<Site>>>;

/// What the thread needs beside the site.
pub struct Source {
    /// Opens the repository.
    pub repositories: GixRepositories,
    /// Where the site is.
    pub directory: SiteDirectory,
    /// The commit that is trusted without a signature.
    pub trusted: CommitId,
    /// Holds the index.
    pub store: SiteIndex,
    /// The policy of the commit that the server started with.
    pub policy: PolicySet,
    /// Counts and times.
    pub metrics: OtelMetrics,
}

/// Keeps `site` in step with the repository of `source` until the process ends, also in the middle of a change, which
/// leaves the index as it was before or after. It looks each `minute`, and at once when something is sent to what it
/// gives. No request waits for it.
pub fn follow(site: LiveSite, source: Source, minute: Duration) -> Sender<Fetched> {
    let started = site.now().state.commit.clone();
    let (bring, brought): (Sender<Fetched>, Receiver<Fetched>) = channel();
    let given = bring.clone();
    thread::spawn(move || {
        // It holds the other end too, so there is always one.
        let _bring = bring;
        let mut follower = Follower {
            site,
            source,
            started,
            fetched: None,
            looks: Looks::default(),
            reports: Reports::default(),
        };
        let mut turns = Turns::new(minute, Instant::now());
        loop {
            let (turn, at) = turns.next();
            let wait = at.saturating_duration_since(Instant::now());
            let turn = brought.recv_timeout(wait).map_or(turn, |fetched| {
                follower.fetched = Some(fetched);
                Turn::Look
            });
            match turn {
                Turn::Look => {
                    let changed = follower.look();
                    if changed {
                        give_back();
                    }
                    turns.looked(Instant::now(), changed);
                }
                Turn::Tidy => {
                    follower.tidy();
                    give_back();
                    turns.tidied();
                }
            }
        }
    });
    given
}

struct Follower {
    site: LiveSite,
    source: Source,
    /// The commit that the server started with, whose configuration it uses.
    started: CommitId,
    /// What the remote had, until a look has used it.
    fetched: Option<Fetched>,
    looks: Looks,
    reports: Reports,
}

impl Follower {
    /// Looks for something new and serves it. Whether another commit is served then.
    fn look(&mut self) -> bool {
        let _span = tracing::info_span!("whisper.live.look").entered();
        let began = Instant::now();
        let looked = { self.repository() }
            .map_err(RebuildError::from)
            .and_then(|repository| {
                let site = self.site.now();
                self.find(&repository, &site).map(|updated| {
                    updated.map(|updated| {
                        let taken = self.take_up(&repository, &site, &updated);
                        taken.map(|()| updated.changed.len())
                    })
                })
            })
            .map_err(text);
        let looked = looked.and_then(Option::transpose);
        let failed = looked.as_ref().err().cloned().map(Report::Failed);
        let found = self.looks.problems().iter().cloned().chain(failed);
        if looked.is_ok() {
            self.fetched = None;
        }
        let due = self.reports.due(found, Timestamp::now());
        for problem in &due {
            tell(problem, &self.site.now().state);
        }
        let taken_up = matches!(looked, Ok(Some(_))).then_some("taken_up");
        let outcomes = due.iter().filter_map(Report::outcome).chain(taken_up);
        self.count(outcomes, began.elapsed());
        match looked {
            Ok(None) => false,
            Ok(Some(items)) => {
                let state = &self.site.now().state;
                tracing::info!(
                    commit = %state.commit,
                    items,
                    milliseconds = began.elapsed().as_millis(),
                    fingerprint = %state.fingerprint,
                    "a commit was taken up"
                );
                true
            }
            Err(_) => {
                self.looks.again();
                false
            }
        }
    }

    /// Counts what a look had for `outcomes`, which took so long, and says what waits now.
    fn count(&self, outcomes: impl Iterator<Item = &'static str>, took: Duration) {
        let metrics = &self.source.metrics;
        for outcome in outcomes {
            let label = [Label::new("outcome", outcome)];
            metrics.add(&catalogue::LIVE_UPDATES, 1, &label);
            metrics.record(&catalogue::LIVE_UPDATE_DURATION, took.as_secs_f64(), &label);
        }
        let waiting = self.looks.waiting();
        let reason = waiting.map(|waiting| waiting.why.kind());
        for kind in Why::KINDS {
            let value = f64::from(u8::from(reason == Some(kind)));
            metrics.set(
                &catalogue::LIVE_WAITING,
                value,
                &[Label::new("reason", kind)],
            );
        }
        let since = waiting.map_or(0.0, |waiting| waiting.since.as_duration().as_secs_f64());
        metrics.set(&catalogue::LIVE_WAITING_SINCE, since, &[]);
    }

    /// Serves the commit of the index that was `updated`, instead of `site`.
    fn take_up(
        &self,
        repository: &GixRepository,
        site: &Arc<Site>,
        updated: &Updated,
    ) -> Result<(), String> {
        let commit = &updated.build.commit;
        let icon = icon_of((repository, commit), &Markdown, (&site.site, &site.library));
        let files = site.files.at(commit).map_err(text);
        files.and_then(|files| self.serve(site, (files, icon), &updated.changed, Timestamp::now()))
    }

    /// Serves what the store has, which is of the commit of these `files`, and different from `site` in the `changed`
    /// items at most, from the moment `since` on.
    fn serve(
        &self,
        site: &Arc<Site>,
        (files, icon): (CommitFiles, Option<SiteIcon>),
        changed: &BTreeSet<ContentId>,
        since: Timestamp,
    ) -> Result<(), String> {
        let index = self.source.store.open().map_err(text);
        index.map(|index| {
            let next = NextCommit {
                index,
                files,
                icon,
                version: env!("CARGO_PKG_VERSION"),
            };
            drop(self.site.exchange(Arc::new(site.at(next, changed, since))));
        })
    }

    /// Removes what changes left behind, in the index and among the files that are delivered, and goes over to that,
    /// in which visitors find the same. What cannot be removed now is after the next change.
    fn tidy(&self) {
        let site = self.site.now();
        let index = self.source.store.tidy().map_err(text);
        let files = { site.files.at(&site.state.commit) }
            .and_then(|files| files.tidy().map(|()| files))
            .map_err(text);
        let icon = site.discovery.icon().cloned();
        let tidied = { index.and(files) }
            .and_then(|files| self.serve(&site, (files, icon), &BTreeSet::new(), site.since));
        warn_of(tidied, "what changes left behind stays for now");
    }

    /// The repository as it is now: one that is open does not find all of what comes later.
    fn repository(&self) -> Result<GixRepository, GitError> {
        let path = self.source.directory.repository();
        let opened = self.source.repositories.open(&path);
        opened.and_then(|repository| repository.ok_or(GitError::NoRepository { path }))
    }

    /// Looks whether `repository` has something newer than `site`, and brings the index to it.
    fn find(
        &mut self,
        repository: &GixRepository,
        site: &Site,
    ) -> Result<Option<Updated>, RebuildError> {
        let source = &self.source;
        let watched = Watched {
            verification: Verification {
                verifier: &SshSignatures,
                files: &TomlFiles,
                engine: &CedarEngine,
                trusted: &source.trusted,
                metrics: &source.metrics,
            },
            formats: Formats {
                front_matter: &DocumentFrontMatter,
                markup: &Markdown,
            },
            store: &source.store,
            environments: site.site.environments(),
            environment: &site.state.environment,
            started: &self.started,
            rules: SiteRules::of(&site.site)
                .with_components(&site.components)
                .with_library(&site.library),
            policy: &source.policy,
        };
        let news = (self.fetched.as_ref(), Timestamp::now());
        self.looks.look(repository, &watched, &site.index, news)
    }
}

/// What `error` says.
pub fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Says `what` in the log, and why, if something did not work without which the server goes on.
pub fn warn_of<E: std::fmt::Display>(done: Result<(), E>, what: &str) {
    if let Err(reason) = done.map_err(text) {
        tracing::warn!(reason, "{what}");
    }
}

/// So many problems of a commit are in the log at most.
const PROBLEMS: usize = 20;

/// Says in the log what is wrong, while the site has this `state`.
fn tell(problem: &Report, state: &ServedState) {
    match problem {
        Report::Waiting(commit, Why::Configuration(changed)) => tracing::warn!(
            %commit,
            changed = changed.join(", "),
            "a commit changes the configuration, and waits for a restart, with all that is new"
        ),
        Report::Waiting(commit, Why::Invalid(invalid)) => tell_invalid(commit, invalid),
        Report::Waiting(commit, Why::Behind) => tracing::warn!(
            %commit,
            served = %state.commit,
            "the branch is behind what is served, which stays as it is"
        ),
        Report::Waiting(commit, Why::Rewritten) => tracing::warn!(
            %commit,
            served = %state.commit,
            "the history of the branch was rewritten; what is served stays as it is, until a restart"
        ),
        Report::Waiting(..) => tracing::warn!(
            environment = %state.environment,
            served = %state.commit,
            "the branch is gone; what is served stays as it is"
        ),
        Report::Held(update) if update.refusal.is_none() => tracing::warn!(
            environment = %update.environment,
            branch = %update.branch,
            reason = refusal_text(update),
            "a branch of the remote cannot be followed, and stays as it is here"
        ),
        Report::Held(update) => tracing::warn!(
            environment = %update.environment,
            branch = %update.branch,
            commit = update.refusal.as_ref().map(|refusal| refusal.commit.as_str()),
            reason = refusal_text(update),
            "a commit was refused"
        ),
        Report::WorkingCopy(reason) => tracing::warn!(
            reason,
            "the files of the repository's working copy stay as they are; the content is taken up all the same"
        ),
        Report::Failed(reason) => {
            tracing::error!(reason, "a change could not be taken up, and is tried again");
        }
    }
}

/// Says in the log what is wrong with the content of `commit`, as `whisper validate` does.
fn tell_invalid(commit: &CommitId, invalid: &Invalid) {
    let problems = invalid.total();
    tracing::warn!(%commit, problems, "the content of a commit is invalid, and is not served");
    let all = invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter());
    let mut told = 0;
    for problem in all.take(PROBLEMS) {
        told += 1;
        let text = problem_lines(problem);
        tracing::warn!(%commit, problem = text.trim_end(), "a problem of the content");
    }
    if problems > told {
        let more = problems - told;
        tracing::warn!(%commit, more, "there are more problems; `whisper validate` shows them");
    }
}
