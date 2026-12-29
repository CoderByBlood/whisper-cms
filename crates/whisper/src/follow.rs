//! The thread that keeps the content of a running server in step with its repository
//! (specs/039-live-content-updates research R5, R7, R9, specs/040-blue-green-swaps research R5, R8, R9).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_git::{CommitFiles, GixRepository};
use adapter_http::ServingCertificates;
use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use adapter_sandbox::Locked;
use adapter_signing::SshSignatures;
use application::configuration::Invalid;
use application::content::SiteRules;
use application::index::{IndexStore as _, RebuildError, Updated};
use application::live::{
    Failure, Live, Looks, News, Present, Report, Reports, Step, Swaps, Turn, Turns, Watched, Why,
};
use application::repository::{Fetched, Verification};
use application::serving::{
    Current as _, NextCommit, Served, ServedState, ServedStore as _, icon_of,
};
use application::telemetry::{Label, Metrics as _, catalogue};
use domain::content::ContentId;
use domain::discovery::SiteIcon;
use domain::policy::PolicySet;
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::announce::{index_word, refusal_text};
use crate::choose::{Held, note};
use crate::instances::{Instances, tidy};
use crate::make::{FORMATS, Site, Workshop};
use crate::memory::give_back;
use crate::swap::{Maker, New, Order};
use crate::validate::problem_lines;

/// The site that a server answers from, which changes with its content.
pub type LiveSite = Live<Site, Locked<Present<Site>>>;

/// What the thread needs beside the instances.
pub struct Source {
    /// Makes instances.
    pub workshop: Arc<Workshop>,
    /// The commit that is trusted without a signature.
    pub trusted: CommitId,
    /// The certificate in use, if any is.
    pub certificates: ServingCertificates,
    /// Holds the index of the present instance.
    pub store: Arc<SiteIndex>,
    /// The policy of the commit that the present instance began with.
    pub policy: PolicySet,
    /// So long the making of an instance may take.
    pub making: Duration,
    /// The newest commit, if the server began with an earlier one, and why.
    pub held: Option<Held>,
}

/// Keeps the present one of `instances` in step with the repository of `source` until the process ends, also in the middle
/// of a change, which leaves the index as it was before or after. It looks each `minute`, and at once when something is
/// sent to what it gives. No request waits for it.
pub fn follow(instances: Arc<Instances>, source: Source, minute: Duration) -> Sender<Fetched> {
    let site = instances.live().present().answers().clone();
    let started = site.now().state.commit.clone();
    let (bring, brought): (Sender<Fetched>, Receiver<Fetched>) = channel();
    let given = bring.clone();
    let mut swaps = Swaps::new(minute);
    if let Some(Held { commit, failure }) = source.held.clone() {
        // It is not tried again before it is due, as after a failed swap.
        swaps.failed(commit, failure, Instant::now());
    }
    let mut follower = Follower {
        instances,
        site,
        source,
        started,
        fetched: None,
        looks: Looks::default(),
        reports: Reports::default(),
        swaps,
        maker: Maker::default(),
    };
    thread::spawn(move || {
        // It holds the other end too, so there is always one.
        let _bring = bring;
        let mut turns = Turns::new(minute, Instant::now());
        loop {
            let (turn, at) = turns.next();
            let again = follower.swaps.next();
            let at = again.map_or(at, |again| again.min(at));
            let wait = at.saturating_duration_since(Instant::now());
            let turn = brought.recv_timeout(wait).map_or(turn, |fetched| {
                follower.fetched = Some(fetched);
                Turn::Look
            });
            let again = again.is_some_and(|again| again <= Instant::now());
            match turn {
                Turn::Tidy if !again => {
                    let began = Instant::now();
                    follower.tidy();
                    give_back();
                    turns.tidied(began.elapsed());
                }
                _ => {
                    if again {
                        follower.looks.again();
                    }
                    let mut changed = false;
                    // What came while an instance was made was not looked at.
                    while let Some(taken) = follower.look() {
                        changed |= taken.changed;
                        if !taken.swap {
                            break;
                        }
                    }
                    if changed {
                        give_back();
                    }
                    turns.looked(Instant::now(), changed);
                }
            }
        }
    });
    given
}

/// Notes that `site` is served, so that a start can come back to it.
pub fn note_served(workshop: &Workshop, site: &Site) {
    let served = Served {
        environment: site.state.environment.clone(),
        commit: site.state.commit.clone(),
    };
    let written = note(workshop).write(&served);
    warn_of(written, "a start cannot come back to what is served now");
}

struct Follower {
    instances: Arc<Instances>,
    /// That of the present instance.
    site: LiveSite,
    source: Source,
    /// The commit that the present instance began with, whose configuration it has.
    started: CommitId,
    /// What the remote had, until a look has used it.
    fetched: Option<Fetched>,
    looks: Looks,
    reports: Reports,
    swaps: Swaps,
    maker: Maker,
}

/// What a look did.
struct Taken {
    /// Whether another commit is served.
    changed: bool,
    /// Whether an instance was made, or tried to be.
    swap: bool,
}

impl Follower {
    /// Looks for something new and serves it. Gives what was done, if anything was.
    fn look(&mut self) -> Option<Taken> {
        let _span = tracing::info_span!("whisper.live.look").entered();
        let began = Instant::now();
        let looked = { self.source.workshop.repository() }
            .map_err(RebuildError::from)
            .and_then(|repository| {
                let site = self.site.now();
                let found = self.find(&repository, &site);
                found.map(|news| {
                    news.map(|news| match news {
                        News::Content(updated) => {
                            let taken = self.take_up(&repository, &site, &updated);
                            taken.map(|()| {
                                self.note();
                                Ok(updated.changed.len())
                            })
                        }
                        News::Configuration(commit, changed) => Ok(Err((commit, changed))),
                    })
                })
            })
            .map_err(text)
            .and_then(Option::transpose);
        if looked.is_ok() {
            self.fetched = None;
        }
        let (looked, taken) = match looked {
            Ok(Some(Err((commit, changed)))) => {
                let taken = self.swap(commit, &changed);
                (Ok(None), taken)
            }
            Ok(Some(Ok(items))) => {
                let taken = Taken {
                    changed: true,
                    swap: false,
                };
                (Ok(Some(items)), Some(taken))
            }
            Ok(None) => (Ok(None), None),
            Err(error) => (Err(error), None),
        };
        let failed = looked.as_ref().err().cloned().map(Report::Failed);
        let found = self.looks.problems().iter().cloned().chain(failed);
        let due = self.reports.due(found, Timestamp::now());
        for problem in &due {
            let held = self.source.held.as_ref().map(|held| &held.commit);
            tell(problem, &self.site.now().state, held, self.swaps.next());
        }
        let taken_up = matches!(looked, Ok(Some(_))).then_some("taken_up");
        let outcomes = due.iter().filter_map(Report::outcome).chain(taken_up);
        self.count(outcomes, began.elapsed());
        match looked {
            Ok(None) => {}
            Ok(Some(items)) => {
                let state = &self.site.now().state;
                tracing::info!(
                    commit = %state.commit,
                    items,
                    milliseconds = began.elapsed().as_millis(),
                    fingerprint = %state.fingerprint,
                    "a commit was taken up"
                );
            }
            Err(_) => self.looks.again(),
        }
        taken
    }

    /// Serves `commit`, in which these parts of the configuration `changed`, from a new instance, if one may be made of it
    /// now. Otherwise, and if it fails, the commit waits. Gives what was done, if anything was.
    fn swap(&mut self, commit: CommitId, changed: &[&'static str]) -> Option<Taken> {
        let began = Instant::now();
        if let Some(failure) = self.swaps.held(&commit, began).cloned() {
            self.looks.failed(commit, failure, Timestamp::now());
            return None;
        }
        let made = self.make(&commit, &changed.join(", "));
        let outcome = made.as_ref().err();
        let outcome = outcome.map_or("swapped", |failure| failure.step.as_str());
        let label = [Label::new("outcome", outcome)];
        let metrics = &self.source.workshop.metrics;
        metrics.add(&catalogue::INSTANCE_SWAPS, 1, &label);
        let took = began.elapsed().as_secs_f64();
        metrics.record(&catalogue::INSTANCE_SWAP_DURATION, took, &label);
        let changed = made.is_ok();
        match made {
            Ok(()) => {
                self.swaps.succeeded();
                self.looks.swapped();
                // It may have other environments.
                self.looks.again();
            }
            Err(failure) => {
                let now = Instant::now();
                self.swaps.failed(commit.clone(), failure.clone(), now);
                self.looks.failed(commit, failure, Timestamp::now());
            }
        }
        Some(Taken {
            changed,
            swap: true,
        })
    }

    /// Makes an instance of `commit`, and has it take the place of the present one.
    fn make(&mut self, commit: &CommitId, changed: &str) -> Result<(), Failure> {
        let _span = tracing::info_span!("whisper.instance.swap", %commit).entered();
        let began = Instant::now();
        if self.maker.is_busy() {
            let reason = "an instance that took too long is still being made".to_owned();
            return Err(Failure::new(Step::Repository, reason, true));
        }
        let site = self.site.now();
        let former = site.state.commit.clone();
        tracing::info!(
            %commit,
            served = %former,
            changed,
            "a commit changes the configuration; a new instance is made for it"
        );
        let order = Order {
            workshop: Arc::clone(&self.source.workshop),
            commit: commit.clone(),
            trusted: self.source.trusted.clone(),
            present: Arc::clone(self.instances.live().present().phases()),
            site,
            content: Arc::clone(&self.source.store),
            certificates: self.source.certificates.clone(),
        };
        let New {
            manned,
            content,
            used,
            policy,
        } = self.maker.make(order, self.source.making)?;
        let indexes = self.source.workshop.indexes();
        if let Err(error) = indexes.take(&content) {
            manned.give_up();
            drop(content);
            tidy(&indexes);
            return Err(Failure::new(Step::Exchange, error.to_string(), true));
        }
        let site = manned.live();
        let state = site.now().state.clone();
        let is_present = self.instances.exchange(manned);
        self.site = site;
        self.source.store = content;
        self.source.policy = policy;
        self.started = state.commit.clone();
        self.note();
        // Whoever reads this can rely on the note.
        if is_present {
            tracing::info!(
                commit = %state.commit,
                %former,
                changed,
                milliseconds = began.elapsed().as_millis(),
                fingerprint = %state.fingerprint,
                index = index_word(used),
                "the new instance serves the site"
            );
        } else {
            tracing::info!(commit = %state.commit, "the server stops, so its new instance serves nobody");
        }
        // The former instance may have ended while this still held its index.
        tidy(&indexes);
        Ok(())
    }

    /// Notes what is served, so that a start can come back to it.
    fn note(&self) {
        note_served(&self.source.workshop, &self.site.now());
    }

    /// Counts what a look had for `outcomes`, which took so long, and says what waits now.
    fn count(&self, outcomes: impl Iterator<Item = &'static str>, took: Duration) {
        let metrics = &self.source.workshop.metrics;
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

    /// Looks whether `repository` has something newer than `site`, and brings the index to it.
    fn find(
        &mut self,
        repository: &GixRepository,
        site: &Site,
    ) -> Result<Option<News>, RebuildError> {
        let source = &self.source;
        let watched = Watched {
            verification: Verification {
                verifier: &SshSignatures,
                files: &TomlFiles,
                engine: &CedarEngine,
                trusted: &source.trusted,
                metrics: &source.workshop.metrics,
            },
            formats: FORMATS,
            store: source.store.as_ref(),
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

/// Says in the log what is wrong, while the site has this `state`, and `next` an instance is made again. The commit that
/// the server was started without, if there is one, is `held`.
fn tell(problem: &Report, state: &ServedState, held: Option<&CommitId>, next: Option<Instant>) {
    match problem {
        Report::Waiting(commit, Why::Swap(failure)) => {
            tell_failure((commit, held), &state.commit, failure, next);
        }
        Report::Waiting(commit, Why::Invalid(invalid)) => {
            let problems = invalid.total();
            tracing::warn!(%commit, problems, "the content of a commit is invalid, and is not served");
            tell_problems(commit, invalid);
        }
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

/// Says in the log that no instance could be made of `commit`, because of `failure`, while another is `served`, and when
/// it is tried again `next`, if at all. It is an error if the server was started without that commit, as it was `held`.
fn tell_failure(
    (commit, held): (&CommitId, Option<&CommitId>),
    served: &CommitId,
    failure: &Failure,
    next: Option<Instant>,
) {
    let next = next.map(|next| {
        let wait = next.saturating_duration_since(Instant::now());
        tracing::field::display(
            Timestamp::now()
                .saturating_add(wait)
                .unwrap_or(Timestamp::MAX),
        )
    });
    let (step, reason) = (failure.step.as_str(), &failure.reason);
    if held == Some(commit) {
        tracing::error!(
            %commit,
            %served,
            step,
            reason,
            next,
            "the newest commit is not served, and the site is that of an earlier one, also after a start"
        );
    } else {
        tracing::warn!(
            %commit,
            %served,
            step,
            reason,
            next,
            "a change of the configuration is not in force, and the site is served as before"
        );
    }
    if let Some(problems) = &failure.problems {
        tell_problems(commit, problems);
    }
}

/// Says in the log what is wrong with files of `commit`, as `whisper validate` does.
fn tell_problems(commit: &CommitId, invalid: &Invalid) {
    let problems = invalid.total();
    let all = invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter());
    let mut told = 0;
    for problem in all.take(PROBLEMS) {
        told += 1;
        let text = problem_lines(problem);
        tracing::warn!(%commit, problem = text.trim_end(), "a problem of a file");
    }
    if problems > told {
        let more = problems - told;
        tracing::warn!(%commit, more, "there are more problems; `whisper validate` shows them");
    }
}
