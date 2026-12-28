//! What a start serves when the newest commit cannot be: the one that was served last
//! (specs/040-blue-green-swaps research R13).

use domain::configuration::{EnvironmentName, Environments};
use domain::repository::CommitId;

use super::start::{StartError, StartPorts, ToServe};
use crate::configuration::{ConfigurationFiles, load_site_at};
use crate::note::NoteError;
use crate::policy::PolicyEngine;
use crate::repository::{
    SignatureVerifier, SiteRepository, Verification, environment_head, verify_environments,
};
use crate::telemetry::Metrics;

/// The commit that a server served last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Served {
    /// The environment that it was served for.
    pub environment: EnvironmentName,
    /// The commit, which visitors could get.
    pub commit: CommitId,
}

/// Port: remembers what was served last, for one server, which is the only one that writes it.
pub trait ServedStore {
    /// What was written last; `None` if nothing was.
    ///
    /// # Errors
    ///
    /// [`NoteError`].
    fn read(&self) -> Result<Option<Served>, NoteError>;

    /// Writes `served` instead of what there is, also if that could not be read. However this ends, also with the
    /// computer, the one before or `served` is there, whole; if it gives `Ok`, it is `served`.
    ///
    /// # Errors
    ///
    /// [`NoteError::Unusable`]; the one before is there then.
    fn write(&self, served: &Served) -> Result<(), NoteError>;
}

/// What may be served instead of the newest commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earlier {
    /// The commit that was served last.
    pub served: ToServe,
    /// The environments that its configuration has.
    pub environments: Environments,
    /// The newest verified commit of its branch.
    pub newest: CommitId,
}

/// Whether what was `noted` may be served again instead of the newest commit, which has another configuration. It must be
/// of the environment `named` in the settings, if they name one, and lie in the verified history of the branch that its own
/// configuration gives this environment, after the `trusted` commit or at it. `None` if not, or if it is the newest.
///
/// # Errors
///
/// [`StartError`], if the repository cannot be read, or the noted commit has no valid configuration.
pub fn may_return<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    noted: &Served,
    named: Option<&EnvironmentName>,
    trusted: &CommitId,
) -> Result<Option<Earlier>, StartError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let Served {
        environment,
        commit,
    } = noted;
    if named.is_some_and(|named| named != environment) || !repository.holds(commit)? {
        return Ok(None);
    }
    let (site, _) = load_site_at(repository, ports.files, ports.metrics, commit)?
        .map_err(StartError::Configuration)?;
    let environments = site.environments().clone();
    let verification = Verification {
        verifier: ports.verifier,
        files: ports.files,
        engine: ports.engine,
        trusted,
        metrics: ports.metrics,
    };
    verify_environments(repository, &environments, &verification)?;
    let head = environment_head(repository, &environments, environment.as_str())?;
    let Some(newest) = head.commit.filter(|newest| newest != commit) else {
        return Ok(None);
    };
    // What was merged was not a state of the branch, and nobody verified it as one.
    let line = repository.first_parents(&newest, trusted)?;
    let is_there = line.last() == Some(trusted) && line.contains(commit);
    Ok(is_there.then(|| Earlier {
        served: ToServe {
            environment: environment.clone(),
            branch: head.branch,
            commit: commit.clone(),
        },
        environments,
        newest,
    }))
}
