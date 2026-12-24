//! Checking packages that are in memory, with fakes for everything around them.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;

use application::configuration::{Invalid, Problem, ProblemCode};
use application::extensions::{
    CheckError, CheckPorts, CheckedPackage, Operation, check_package, first_problem,
};
use domain::extension::Capability;
use domain::policy::{
    AdminIdentity, DisplayName, ExtensionId, Grants, IdentityName, PolicySet, Publisher, RoleName,
    SigningKey,
};
use testkit::fakes::{
    FakeConfigurationFiles, FakeMetrics, FakeModuleReader, FakePackageFiles, FakeSignatures,
    FakeTemplates,
};
use testkit::git::Signer;
use testkit::packages::{Package, modules};

/// The folder that packages are checked in.
pub const FOLDER: &str = "/p";

/// What a check reads and asks.
pub struct Shop {
    pub files: FakePackageFiles,
    pub documents: FakeConfigurationFiles,
    pub modules: FakeModuleReader,
    pub metrics: FakeMetrics,
    pub templates: FakeTemplates,
}

/// The module of a plugin that answers at its endpoints that there is nothing to say.
pub fn serving() -> Vec<u8> {
    modules::replying(r#"{"status":204}"#, b"")
}

/// The module of a plugin that does nothing with the outcomes of its calls to services.
pub fn concluding() -> Vec<u8> {
    modules::text("(module (func (export \"whispercms_outcome\") (param i32 i32)))")
}

/// The ports of a [`Shop`].
pub type Ports<'a> = CheckPorts<
    'a,
    FakePackageFiles,
    FakeConfigurationFiles,
    FakeSignatures,
    FakeModuleReader,
    FakeMetrics,
    FakeTemplates,
>;

impl Shop {
    /// With `files` to read. The modules know the shape of [`modules::echoing`], and that the
    /// [`module`] of `acme/plain` is that of a theme.
    pub fn new(files: FakePackageFiles) -> Self {
        Self {
            files,
            documents: FakeConfigurationFiles::default().with_flat_documents(),
            modules: FakeModuleReader::default()
                .shaping(&modules::echoing(1), modules::echoing_shape())
                .shaping(&serving(), modules::replying_shape())
                .shaping(&concluding(), modules::outcome_shape())
                .shaping(&module("acme/plain"), modules::answering_shape()),
            metrics: FakeMetrics::default(),
            templates: FakeTemplates::default(),
        }
    }

    /// With `package` in [`FOLDER`].
    pub fn with(package: &Package) -> Self {
        Self::new(package.add_to(FakePackageFiles::default(), Path::new(FOLDER)))
    }

    pub fn ports(&self) -> Ports<'_> {
        CheckPorts {
            files: &self.files,
            documents: &self.documents,
            verifier: &FakeSignatures,
            modules: &self.modules,
            metrics: &self.metrics,
            templates: &self.templates,
            settings: None,
        }
    }

    /// Checks the package in [`FOLDER`].
    pub fn check(
        &self,
        expected: Option<&ExtensionId>,
        publishers: Option<&PolicySet>,
    ) -> Result<CheckedPackage, CheckError> {
        check_package(
            &self.ports(),
            Path::new(FOLDER),
            expected,
            publishers,
            Operation::Validate,
        )
    }
}

/// The key of the publisher number `seed`.
pub fn key(seed: u8) -> SigningKey {
    Signer::new(seed).unwrap().key().clone()
}

/// The package, sealed and signed by the key of publisher number 1.
pub fn signed(package: Package) -> Package {
    package.signed_for_fakes(&key(1))
}

/// A policy that trusts `publishers`, each with the keys of these numbers.
pub fn policy(publishers: &[(&str, &[u8])]) -> PolicySet {
    let administrator = RoleName::new("administrator").unwrap();
    let admin = AdminIdentity::new(
        IdentityName::new("ana").unwrap(),
        DisplayName::new("Ana").unwrap(),
        [administrator].into(),
        false,
    );
    let publishers = publishers.iter().map(|(name, seeds)| {
        let keys = seeds.iter().map(|seed| key(*seed)).collect();
        Publisher::new(IdentityName::new(*name).unwrap(), keys).unwrap()
    });
    PolicySet::new(
        application::policy::default_roles(),
        vec![admin],
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
        Vec::new(),
    )
    .and_then(|set| set.with_publishers(publishers.collect()))
    .unwrap()
}

/// Bytes that the fakes take for a module, different for each `name`.
pub fn module(name: &str) -> Vec<u8> {
    modules::module(&[name.as_bytes().to_vec()])
}

/// The id `id`.
pub fn extension(id: &str) -> ExtensionId {
    ExtensionId::parse(id).unwrap()
}

/// A policy that trusts `acme` and grants each of `extensions` to write to the log.
pub fn granting(extensions: &[&str]) -> PolicySet {
    let grants = extensions.iter().map(|id| {
        let capabilities = vec![Capability::Log];
        Grants::new(extension(id), capabilities).unwrap()
    });
    policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap()
}

/// Every problem in `invalid`, in order.
pub fn all(invalid: &Invalid) -> Vec<&Problem> {
    let files = invalid.files.iter();
    files.flat_map(|(_, problems)| problems.iter()).collect()
}

/// The problems for which `checked` was refused.
pub fn problems<T: std::fmt::Debug>(checked: Result<T, CheckError>) -> Vec<Problem> {
    match checked {
        Err(CheckError::Refused(invalid)) => {
            let first = first_problem(&invalid).map(|problem| problem.code);
            assert_eq!(first, Some(CheckError::Refused(invalid.clone()).code()));
            all(&invalid).into_iter().cloned().collect()
        }
        other => panic!("{other:?}"),
    }
}

/// The file of `problem` within the package, with `/`, and its code.
pub fn place(problem: &Problem) -> (String, ProblemCode) {
    let file = problem.file.strip_prefix(FOLDER).unwrap();
    let parts: Vec<_> = file
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    (parts.join("/"), problem.code)
}

/// The places and codes of the problems for which `checked` was refused.
pub fn places<T: std::fmt::Debug>(checked: Result<T, CheckError>) -> Vec<(String, ProblemCode)> {
    problems(checked).iter().map(place).collect()
}
