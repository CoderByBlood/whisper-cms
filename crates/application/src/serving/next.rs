//! What a running server serves next, when a commit brings another configuration
//! (specs/040-blue-green-swaps research R5, R6).

use std::collections::BTreeSet;

use domain::configuration::{BranchName, EnvironmentName, Environments};
use domain::extension::{Access, EXTENSIONS_DIRECTORY};
use domain::policy::{ExtensionId, PolicySet};
use domain::repository::CommitId;

use super::start::{StartError, StartPorts, StartWarning, ToServe};
use crate::configuration::{ConfigurationFiles, ProblemCode, load_site_at};
use crate::extensions::{CheckedPackage, LoadedExtensions, RefusedPackage, settle};
use crate::policy::PolicyEngine;
use crate::repository::{
    GitError, SignatureVerifier, SiteRepository, Verification, verify_branches,
};
use crate::telemetry::Metrics;

/// What is served next, by which environments that was found, and what the operator is told of it.
pub type Next = (ToServe, Environments, Option<StartWarning>);

/// What a server of `environment` serves after `commit`, which was verified in its present `branch`: that commit, or, if
/// its configuration gives the environment another branch, the last verified commit of that one.
///
/// # Errors
///
/// [`StartError`]: without that environment or its branch, if the branch has a configuration that gives the environment yet
/// another one, and for a configuration that is not valid.
pub fn next_to_serve<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    (environment, branch): (&EnvironmentName, Option<&BranchName>),
    commit: &CommitId,
    trusted: &CommitId,
) -> Result<Next, StartError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let of = |commit: &CommitId| named_by(ports, repository, commit, environment);
    let (environments, named) = of(commit)?;
    let to_serve = |commit| ToServe {
        environment: environment.clone(),
        branch: named.clone(),
        commit,
    };
    if Some(&named) == branch {
        return Ok((to_serve(commit.clone()), environments, None));
    }
    let verification = Verification {
        verifier: ports.verifier,
        files: ports.files,
        engine: ports.engine,
        trusted,
        metrics: ports.metrics,
    };
    let verified = verify_branches(repository, &environments, &verification)?;
    let update = { verified.updates.into_iter() }.find(|update| update.environment == *environment);
    let head = update
        .as_ref()
        .and_then(|update| update.status.after())
        .cloned();
    let head = head.ok_or_else(|| GitError::MissingBranch {
        environment: environment.clone(),
        branch: named.clone(),
    })?;
    // After a restart the server would go by the configuration of that branch.
    let (_, other) = of(&head)?;
    if other != named {
        return Err(StartError::BranchesDisagree {
            environment: environment.clone(),
            branch: named,
            other,
        });
    }
    let refused = update.filter(|update| update.refusal.is_some());
    let warning = refused.map(|update| StartWarning::Refused(Box::new(update)));
    Ok((to_serve(head), environments, warning))
}

/// The environments that the configuration of `commit` has, and the branch of `environment` among them.
fn named_by<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    commit: &CommitId,
    environment: &EnvironmentName,
) -> Result<(Environments, BranchName), StartError>
where
    F: ConfigurationFiles,
    M: Metrics,
{
    let (site, _) = load_site_at(repository, ports.files, ports.metrics, commit)?
        .map_err(StartError::Configuration)?;
    let environments = site.environments().clone();
    let branch = environments.branch(environment.as_str()).cloned();
    let branch = branch.ok_or_else(|| GitError::UnknownEnvironment {
        environment: environment.to_string(),
        defined: environments.iter().map(|(name, _)| name.clone()).collect(),
    })?;
    Ok((environments, branch))
}

/// The extensions that a commit takes out of force, as they are refused now and were not before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dropped<'a> {
    /// Those that the policy of the commit no longer lets be in force, and those that cannot be without them. That is what
    /// the commit is for.
    pub withdrawn: Vec<&'a RefusedPackage>,
    /// The others, which have a fault.
    pub failed: Vec<&'a RefusedPackage>,
}

impl Dropped<'_> {
    /// Whether `extension` was withdrawn.
    #[must_use]
    pub fn withdraws(&self, extension: &ExtensionId) -> bool {
        let place = place_of(extension);
        self.withdrawn.iter().any(|one| one.place == place)
    }
}

/// The extensions that are refused among the `new` ones, which are those of a commit with this `policy`, and were not among
/// the `old`. A file that belongs to none is no extension.
///
/// One is withdrawn if the policy would refuse the package that was in force too, whatever is wrong with the new one: it
/// takes away a right that the package needs, or no longer trusts its key. So is one that is refused as it needs events of
/// such a plugin, or has such a parent (specs/040-blue-green-swaps FR-028).
#[must_use]
pub fn dropped<'a, L, T>(
    old: &LoadedExtensions<L, T>,
    (new, policy): (&'a LoadedExtensions<L, T>, &PolicySet),
) -> Dropped<'a> {
    let known: Vec<&str> = old.refused.iter().map(|one| one.place.as_str()).collect();
    let stray = |one: &RefusedPackage| {
        let mut problems = one.problems.files.iter().flat_map(|(_, of)| of.iter());
        one.place == EXTENSIONS_DIRECTORY
            && problems.all(|problem| problem.code == ProblemCode::UnexpectedFile)
    };
    let barred = barred(old, policy);
    let left = { old.loaded.iter() }.map(|one| one.package.manifest());
    let without = settle(left.filter(|one| !barred.contains(one.id()))).without;
    let orphan = old.child.as_ref().map(|child| &child.theme);
    let orphan = orphan.filter(|theme| barred.contains(&theme.code.0));
    let is_withdrawn = |one: &RefusedPackage| {
        let among = |ids: &BTreeSet<ExtensionId>| ids.iter().any(|id| place_of(id) == one.place);
        among(&barred)
            || match one.reason {
                ProblemCode::EventsNotMatched => among(&without),
                ProblemCode::ParentRefused => {
                    orphan.is_some_and(|theme| place_of(&theme.child.0) == one.place)
                }
                _ => false,
            }
    };
    let anew =
        { new.refused.iter() }.filter(|one| !known.contains(&one.place.as_str()) && !stray(one));
    let (withdrawn, failed) = anew.partition(|one| is_withdrawn(one));
    Dropped { withdrawn, failed }
}

/// The folder of `extension` in the repository of a site.
fn place_of(extension: &ExtensionId) -> String {
    format!("{EXTENSIONS_DIRECTORY}/{extension}")
}

/// Those of the `old` extensions whose very package `policy` would refuse.
fn barred<L, T>(old: &LoadedExtensions<L, T>, policy: &PolicySet) -> BTreeSet<ExtensionId> {
    let trusted = |package: &CheckedPackage| {
        let publisher = policy.publisher(package.manifest().id().publisher());
        publisher.is_some_and(|publisher| publisher.signs_with(package.signer()))
    };
    let allowed = |package: &CheckedPackage| {
        let manifest = package.manifest();
        trusted(package) && Access::of(manifest, policy.grants_for(manifest.id())).is_ok()
    };
    let used = { old.loaded.iter() }.map(|one| &one.package);
    let used = used.chain(old.child.iter().map(|child| &child.package));
    // One that is only installed uses no right.
    let unused = old.installed.iter().filter(|package| !trusted(package));
    let barred = used.filter(|package| !allowed(package)).chain(unused);
    barred
        .map(|package| package.manifest().id().clone())
        .collect()
}
