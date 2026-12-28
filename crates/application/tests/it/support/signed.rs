//! A site whose commits are signed, with the fakes, for the tests of commit verification.
//!
//! Its trusted commit holds a policy in which `ana` is an administrator, who may change every
//! path, `bo` an author, who may change `content/*`, and `old` a disabled administrator.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use application::policy::{Identities, default_roles};
use application::repository::{
    Chain, GitError, SiteRepositories as _, Verification, pull, verify_commits, verify_environments,
};
use domain::configuration::RepositorySource;
use domain::policy::{
    AdminIdentity, DisplayName, IdentityName, PathPattern, RoleName, SignerRule, SigningKey,
};
use domain::repository::{CommitId, PullOutcome};
use testkit::conformance::repository::Names;
use testkit::fakes::{
    FakeCommit, FakeConfigurationFiles, FakeCredentials, FakeMetrics, FakePolicyEngine, FakeRemote,
    FakeRepositories, FakeRepository, FakeSignatures, identities_document, roles_document,
    signers_document,
};
use testkit::git::Signer;

use super::support::abs;

/// The file that says who the admins are.
pub const IDENTITIES: &str = "policy/identities.toml";

/// The key of the person `name`.
pub fn key(name: &str) -> SigningKey {
    let seed = name
        .bytes()
        .fold(0, |sum: u8, byte| sum.wrapping_mul(31) ^ byte);
    Signer::new(seed).unwrap().key().clone()
}

/// An admin holding `role`, with the key [`key`] gives.
fn admin(name: &str, role: &str, disabled: bool) -> AdminIdentity {
    AdminIdentity::new(
        IdentityName::new(name).unwrap(),
        DisplayName::new(format!("The person {name}")).unwrap(),
        [RoleName::new(role).unwrap()].into(),
        disabled,
    )
    .with_keys(vec![key(name)])
}

/// The identities whose admins are `admins`, as an identities file.
fn identities(admins: Vec<AdminIdentity>) -> application::configuration::Node {
    let starter = Identities::starter(
        IdentityName::new("ana").unwrap(),
        DisplayName::new("Ana").unwrap(),
        Vec::new(),
    );
    identities_document(&Identities { admins, ..starter })
}

/// Parses the files the tests commit, by their text: `roles`, `signers`, and, for the admins,
/// `people`, `with cy` (an editor), `without bo`, `bo disabled`, `bo rests` (the same people as in `people`), and `cy alone` (cy is the only
/// administrator). Anything else is a syntax error.
pub fn files() -> FakeConfigurationFiles {
    let rule = |index, path: &str, role: &str| {
        SignerRule::new(
            "policy/signers.toml",
            index,
            vec![PathPattern::parse(path).unwrap()],
            [RoleName::new(role).unwrap()].into(),
            std::collections::BTreeSet::new(),
        )
        .unwrap()
    };
    let ana = || admin("ana", "administrator", false);
    let bo = |disabled| admin("bo", "author", disabled);
    let old = || admin("old", "administrator", true);
    let cy = |role| admin("cy", role, false);
    FakeConfigurationFiles::default()
        .with_document("roles", roles_document(&default_roles()))
        .with_document(
            "signers",
            signers_document(&[
                rule(0, "*", "administrator"),
                rule(1, "content/*", "author"),
            ]),
        )
        .with_document("people", identities(vec![ana(), bo(false), old()]))
        .with_document("with cy", identities(vec![ana(), bo(false), cy("editor")]))
        .with_document("without bo", identities(vec![ana(), old()]))
        .with_document("bo disabled", identities(vec![ana(), bo(true)]))
        .with_document("bo rests", identities(vec![ana(), bo(true), old()]))
        .with_document("cy alone", identities(vec![cy("administrator")]))
}

/// Where the site is pulled from.
pub fn source() -> RepositorySource {
    RepositorySource::Local(PathBuf::from(abs("/source")))
}

/// Where the site is cloned to.
pub fn clone_path() -> PathBuf {
    PathBuf::from(abs("/site")).join("repository")
}

/// A commit of `path` signed by `name`.
pub fn by(name: &str, path: &str, content: &str) -> FakeCommit {
    FakeCommit::default()
        .file(path, content)
        .signed_by(&key(name))
}

/// The signed site: its remote has the trusted commit on `main`.
pub struct Site {
    pub fakes: FakeRepositories,
    pub names: Names,
    pub files: FakeConfigurationFiles,
    pub engine: FakePolicyEngine,
    pub metrics: FakeMetrics,
    pub trusted: CommitId,
}

impl Site {
    /// The site, with `people` as the trusted commit's identities file.
    pub fn with_people(people: &str) -> Self {
        let fakes = FakeRepositories::default();
        let names = Names::new().unwrap();
        // The trusted commit needs no signature.
        let trusted = fakes.remote(&source()).push(
            &names.main,
            FakeCommit::default()
                .file("site.toml", "title = 1\n")
                .file("policy/roles.toml", "roles")
                .file("policy/signers.toml", "signers")
                .file(IDENTITIES, people),
        );
        Self {
            fakes,
            names,
            files: files(),
            engine: FakePolicyEngine::default(),
            metrics: FakeMetrics::default(),
            trusted,
        }
    }

    /// The site.
    pub fn new() -> Self {
        Self::with_people("people")
    }

    pub fn remote(&self) -> FakeRemote {
        self.fakes.remote(&source())
    }

    /// Makes `commit` on the remote's `main`.
    pub fn main(&self, commit: FakeCommit) -> CommitId {
        self.remote().push(&self.names.main, commit)
    }

    /// Makes `commit` on the remote's `staging`.
    pub fn staging(&self, commit: FakeCommit) -> CommitId {
        self.remote().push(&self.names.staging, commit)
    }

    /// A clone of the site at its trusted commit.
    pub fn cloned(&self) -> FakeRepository {
        self.fakes
            .clone_from(
                &source(),
                &clone_path(),
                &self.trusted,
                &FakeCredentials::default(),
            )
            .unwrap()
    }

    /// What verifies the site's commits, trusting `trusted` and counting in `metrics`.
    pub fn verification<'a>(
        &'a self,
        trusted: &'a CommitId,
        metrics: &'a FakeMetrics,
    ) -> Verification<'a, FakeSignatures, FakeConfigurationFiles, FakePolicyEngine, FakeMetrics>
    {
        Verification {
            verifier: &FakeSignatures,
            files: &self.files,
            engine: &self.engine,
            trusted,
            metrics,
        }
    }

    /// Pulls the site into `repository`.
    pub fn pull(&self, repository: &FakeRepository) -> Result<PullOutcome, GitError> {
        pull(
            repository,
            Some(&source()),
            &self.names.environments,
            &FakeCredentials::default(),
            &self.verification(&self.trusted, &self.metrics),
        )
    }

    /// Verifies the branches of `repository` as they are.
    pub fn startup(&self, repository: &FakeRepository) -> Result<PullOutcome, GitError> {
        verify_environments(
            repository,
            &self.names.environments,
            &self.verification(&self.trusted, &self.metrics),
        )
    }

    /// Verifies the histories of `tips` after the trusted commit.
    pub fn verify(&self, repository: &FakeRepository, tips: &[CommitId]) -> Chain {
        let verification = self.verification(&self.trusted, &self.metrics);
        let hidden = std::slice::from_ref(&self.trusted);
        verify_commits(repository, &verification, hidden, tips).unwrap()
    }
}
