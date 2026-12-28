//! Looking whether the repository has something newer than what is served, and taking it up
//! (specs/039-live-content-updates research R8, R9; for a changed configuration specs/040-blue-green-swaps research R8).

use domain::configuration::{EnvironmentName, Environments, SITE_CONFIGURATION_FILE};
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::policy::PolicySet;
use domain::repository::{BranchUpdate, CommitId, RepositoryPath, UpdateStatus};
use domain::setting::SETTINGS_DIRECTORY;
use jiff::Timestamp;

use super::report::Report;
use super::swaps::Failure;
use crate::configuration::{ConfigurationFiles, Invalid};
use crate::content::{Formats, FrontMatter, SiteRules};
use crate::index::{CommitContent, ContentIndex, IndexStore, RebuildError, Updated, update};
use crate::markup::ContentMarkup;
use crate::media::PictureReader;
use crate::policy::{POLICY_DIRECTORY, PolicyEngine};
use crate::repository::{
    Fetched, GitError, SignatureVerifier, SiteRepository, Verification, adopt, verify_branches,
};
use crate::telemetry::Metrics;

/// The parts of a commit that an instance has for as long as it exists.
const CONFIGURATION: [&str; 4] = [
    SITE_CONFIGURATION_FILE,
    POLICY_DIRECTORY,
    EXTENSIONS_DIRECTORY,
    SETTINGS_DIRECTORY,
];

/// What looks go by, which stays the same for as long as an instance is present.
#[derive(Debug)]
pub struct Watched<'a, S, F, E, P, K, I, M> {
    /// Verifies new commits.
    pub verification: Verification<'a, S, F, E, M>,
    /// Reads content.
    pub formats: Formats<'a, P, K>,
    /// Holds the index.
    pub store: &'a I,
    /// The environments of the site.
    pub environments: &'a Environments,
    /// The one that is served.
    pub environment: &'a EnvironmentName,
    /// The commit that the present instance began with, whose configuration it has.
    pub started: &'a CommitId,
    /// The rules of that configuration.
    pub rules: SiteRules<'a>,
    /// Its policy.
    pub policy: &'a PolicySet,
}

/// Why something new is not served.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// It has another configuration, and no instance could be made of it.
    Swap(Failure),
    /// The content is not valid.
    Invalid(Invalid),
    /// A commit was refused, or the branch of the remote has another history.
    Refused(Box<BranchUpdate>),
    /// The last verified commit is before the one that is served.
    Behind,
    /// The last verified commit has another history, which the one that is served is not part of.
    Rewritten,
    /// The branch is gone.
    Missing,
}

impl Why {
    /// All that [`Self::kind`] gives.
    pub const KINDS: [&str; 6] = [
        "swap",
        "invalid",
        "refused",
        "behind",
        "rewritten",
        "missing",
    ];

    /// A short, stable name for the reason.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Swap(_) => "swap",
            Self::Invalid(_) => "invalid",
            Self::Refused(_) => "refused",
            Self::Behind => "behind",
            Self::Rewritten => "rewritten",
            Self::Missing => "missing",
        }
    }
}

/// Something new that is not served.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    /// The commit; the served one if there is no other.
    pub commit: CommitId,
    /// When it was first found to wait.
    pub since: Timestamp,
    /// Why it does.
    pub why: Why,
}

/// Something newer than what is served, that a look found.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Only the content differs, and the index in the store is brought to it.
    Content(Box<Updated>),
    /// These parts of the configuration differ too, so that a new instance is to be made of this verified commit, with all
    /// that is new. The store is as it was.
    Configuration(CommitId, Vec<&'static str>),
}

/// What earlier looks found.
#[derive(Debug, Default)]
pub struct Looks {
    /// The commit of each environment's branch when the last look was done; `None` before the first, and when it is
    /// to be tried again.
    heads: Option<Vec<Option<CommitId>>>,
    /// What was fetched last.
    fetched: Option<Fetched>,
    waiting: Option<Waiting>,
    problems: Vec<Report>,
}

impl Looks {
    /// What waits since the last look, if anything.
    #[must_use]
    pub const fn waiting(&self) -> Option<&Waiting> {
        self.waiting.as_ref()
    }

    /// All that is wrong since the last look that found something new, also with other environments.
    #[must_use]
    pub fn problems(&self) -> &[Report] {
        &self.problems
    }

    /// Lets the next look see everything as new, as what the last one gave could not be used.
    pub fn again(&mut self) {
        self.heads = None;
    }

    /// Looks at `now` whether the branches of `repository` have moved since the last look, or `fetched` brought
    /// something. If so, their new commits are verified as at a start, and the branches moved. If then that of the
    /// served environment is at a commit newer than that of the `served` index, with the same configuration and with
    /// valid content, the index in the store is brought to it, to be served from now on. One with another configuration is
    /// given as it is. Otherwise [`Self::waiting`] says why not. Never contacts anybody.
    ///
    /// # Errors
    ///
    /// Those of verifying, reading, and writing. The next look then tries everything again.
    pub fn look<S, F, E, M>(
        &mut self,
        repository: &impl SiteRepository,
        watched: &Watched<
            '_,
            S,
            F,
            E,
            impl FrontMatter,
            impl ContentMarkup + PictureReader,
            impl IndexStore,
            M,
        >,
        served: &impl ContentIndex,
        (fetched, now): (Option<&Fetched>, Timestamp),
    ) -> Result<Option<News>, RebuildError>
    where
        S: SignatureVerifier,
        F: ConfigurationFiles,
        E: PolicyEngine,
        M: Metrics,
    {
        let before = heads(repository, watched.environments)?;
        let known = fetched.is_none() || fetched == self.fetched.as_ref();
        if known && self.heads.as_ref() == Some(&before) {
            return Ok(None);
        }
        self.heads = None;
        let mut moves = Vec::new();
        let mut working_copy = None;
        let (environments, verification) = (watched.environments, &watched.verification);
        if let Some(fetched) = fetched {
            let adopted = adopt(repository, fetched, environments, verification)?;
            moves.extend(adopted.updates);
            working_copy = adopted.working_copy.err();
        }
        // What somebody brought by hand is verified too, also when the remote had something.
        let verified = verify_branches(repository, environments, verification)?;
        // Where the branches were verified to be. They are not read again: somebody may have moved one since, to a commit
        // that nobody has verified. The next look sees that it moved.
        let after: Vec<_> = { verified.updates.iter() }
            .map(|update| (update.environment.clone(), update.status.after().cloned()))
            .collect();
        moves.extend(verified.updates);
        let working_copy = verified.working_copy.err().or(working_copy);
        let held: Vec<BranchUpdate> = moves.into_iter().filter(is_held_up).collect();
        let present = &served.build().commit;
        let refused = { held.iter() }
            .find(|update| update.environment == *watched.environment)
            .map(|update| held_up(update.clone(), present));
        let newest = { after.iter() }
            .find(|(environment, _)| environment == watched.environment)
            .and_then(|(_, head)| head.clone());
        let (news, waits) = newer(repository, watched, served, newest)?;
        // What could not be read may be there the next time, without another commit.
        self.heads = (!waits.as_ref().is_some_and(is_unread))
            .then(|| after.into_iter().map(|(_, head)| head).collect());
        self.fetched = fetched.cloned().or(self.fetched.take());
        let waiting =
            { waits.iter() }.map(|(commit, why)| Report::Waiting(commit.clone(), why.clone()));
        let working_copy = working_copy.map(|error| Report::WorkingCopy(error.to_string()));
        let held = { held.into_iter() }.map(|update| Report::Held(Box::new(update)));
        self.problems = waiting.chain(held).chain(working_copy).collect();
        if !matches!(news, Some(News::Configuration(..))) || refused.is_some() {
            self.wait(waits.or(refused), now);
        }
        Ok(news)
    }

    /// The `commit` of the last look's [`News::Configuration`] is not served, because of `failure`. It waits since `now`,
    /// unless it did so before.
    pub fn failed(&mut self, commit: CommitId, failure: Failure, now: Timestamp) {
        let why = Why::Swap(failure);
        self.problems
            .insert(0, Report::Waiting(commit.clone(), why.clone()));
        self.wait(Some((commit, why)), now);
    }

    /// The commit of the last look's [`News::Configuration`] is served now.
    pub fn swapped(&mut self) {
        let is_swap = |why: &Why| matches!(why, Why::Swap(_));
        self.waiting.take_if(|waiting| is_swap(&waiting.why));
        self.problems
            .retain(|problem| !matches!(problem, Report::Waiting(_, why) if is_swap(why)));
    }

    /// Remembers what `waits`, and since when if it did so before.
    fn wait(&mut self, waits: Option<(CommitId, Why)>, now: Timestamp) {
        let former = self.waiting.take();
        self.waiting = waits.map(|(commit, why)| {
            let same = former.filter(|former| former.commit == commit && former.why == why);
            let since = same.map_or(now, |former| former.since);
            Waiting { commit, since, why }
        });
    }
}

/// The commit of the branch of each of the `environments`.
fn heads(
    repository: &impl SiteRepository,
    environments: &Environments,
) -> Result<Vec<Option<CommitId>>, GitError> {
    let branches = environments.iter().map(|(_, branch)| branch);
    branches.map(|branch| repository.head(branch)).collect()
}

/// Whether the branch of `update` did not get to its newest commit.
fn is_held_up(update: &BranchUpdate) -> bool {
    let status = matches!(
        update.status,
        // One that is nowhere was not there at the start either.
        UpdateStatus::Refused { .. } | UpdateStatus::Missing { local: Some(_) }
    );
    status || update.refusal.is_some()
}

/// Whether the content waits because some of it cannot be read, rather than for what it says.
fn is_unread((_, why): &(CommitId, Why)) -> bool {
    matches!(why, Why::Invalid(invalid) if invalid.is_unread())
}

/// The commit that holds the branch of `update` up, and why, while `served` is served.
fn held_up(update: BranchUpdate, served: &CommitId) -> (CommitId, Why) {
    let refused = update.refusal.as_ref().map(|refusal| &refusal.commit);
    let remote = match &update.status {
        UpdateStatus::Refused { remote, .. } => Some(remote),
        _ => None,
    };
    match refused.or(remote).cloned() {
        Some(commit) => (commit, Why::Refused(Box::new(update))),
        None => (served.clone(), Why::Missing),
    }
}

/// What a look did about the commit of the served branch, and what about it waits.
type Newer = (Option<News>, Option<(CommitId, Why)>);

/// Brings the index to `head`, the verified commit of the served branch, if it is newer than that of the `served` index
/// and can be served.
fn newer<S, F, E, M>(
    repository: &impl SiteRepository,
    watched: &Watched<
        '_,
        S,
        F,
        E,
        impl FrontMatter,
        impl ContentMarkup + PictureReader,
        impl IndexStore,
        M,
    >,
    served: &impl ContentIndex,
    head: Option<CommitId>,
) -> Result<Newer, RebuildError>
where
    F: ConfigurationFiles,
    M: Metrics,
{
    let present = &served.build().commit;
    let Some(commit) = head else {
        return Ok((None, Some((present.clone(), Why::Missing))));
    };
    if commit == *present {
        return Ok((None, None));
    }
    if repository.contains(present, &commit)? {
        return Ok((None, Some((commit, Why::Behind))));
    }
    if !repository.contains(&commit, present)? {
        return Ok((None, Some((commit, Why::Rewritten))));
    }
    let changed = changed_configuration(repository, watched.started, &commit)?;
    if !changed.is_empty() {
        return Ok((Some(News::Configuration(commit, changed)), None));
    }
    let span = update_span(&commit);
    let updating = span.enter();
    let updated = update(
        &CommitContent::new(repository, commit.clone()),
        watched.verification.files,
        watched.formats,
        (watched.store, served),
        watched.verification.metrics,
        watched.rules,
        Some(watched.policy),
    );
    drop(updating);
    match updated {
        Ok(updated) => {
            span.record("items", updated.changed.len());
            Ok((Some(News::Content(Box::new(updated))), None))
        }
        Err(RebuildError::Invalid(invalid)) => Ok((None, Some((commit, Why::Invalid(invalid))))),
        Err(error) => Err(error),
    }
}

/// The span of one update.
fn update_span(commit: &CommitId) -> tracing::Span {
    tracing::info_span!("whisper.live.update", %commit, items = tracing::field::Empty)
}

/// The parts of the configuration that are not the same in `commit` as in `started`.
fn changed_configuration(
    repository: &impl SiteRepository,
    started: &CommitId,
    commit: &CommitId,
) -> Result<Vec<&'static str>, GitError> {
    let paths = CONFIGURATION.map(RepositoryPath::new);
    let paths: Vec<RepositoryPath> = paths.into_iter().filter_map(Result::ok).collect();
    let then = repository.objects(started, &paths)?;
    let now = repository.objects(commit, &paths)?;
    let both = CONFIGURATION.into_iter().zip(then.into_iter().zip(now));
    let changed = both.filter(|(_, (then, now))| then != now);
    Ok(changed.map(|(name, _)| name).collect())
}
