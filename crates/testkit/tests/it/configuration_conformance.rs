//! The `ConfigurationFiles` and `RepositoryInitializer` conformance suites against the fakes, and
//! against implementations that break a rule, which the suites must reject
//! (contracts/library-api.md).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::configuration::{
    ConfigurationFiles, InitializeError, Links, Node, NotAdded, Prepared, ReadError,
    RepositoryInitializer, SourceFile, ThemeSettingFile, WriteError, WriteErrorKind,
};
use application::policy::{Identities, default_roles, default_signers};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    RepositorySource, SiteConfiguration, SiteDescription, SiteDirectory, SiteTitle, TimeZoneName,
};
use domain::policy::{DisplayName, ExtensionId, IdentityName, PolicySet, Role, SignerRule};
use testkit::conformance::{configuration_files, repository_initializer, theme_setting_file};
use testkit::fakes::{FakeConfigurationFiles, FakeRepositoryInitializer, FakeThemeSetting, Step};

/// `path`, which starts with `/`, made absolute on the host: Windows needs a drive.
fn absolute(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("C:{path}"))
    } else {
        PathBuf::from(path)
    }
}

fn root() -> PathBuf {
    absolute("/conformance")
}

fn site() -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new("Conformance")?,
        Some(SiteDescription::new("A site\nfor checks")?),
        BaseAddress::parse("https://example.com/notes")?,
        TimeZoneName::parse("Europe/London")?,
        Environments::new(BTreeMap::from([
            (
                EnvironmentName::new("production")?,
                BranchName::new("main")?,
            ),
            (
                EnvironmentName::new("staging")?,
                BranchName::new("staging")?,
            ),
        ]))?,
    ))
}

fn settings(repository: Option<RepositorySource>) -> Result<InstanceSettings, InvalidValue> {
    Ok(InstanceSettings::new(
        SiteDirectory::new(absolute("/elsewhere/site"))?,
        repository,
    ))
}

fn remote() -> Result<RepositorySource, InvalidValue> {
    RepositorySource::parse("https://example.com/site.git", Path::new("/"))
}

fn fake() -> FakeConfigurationFiles {
    FakeConfigurationFiles::default().with_directory(&root())
}

/// The default roles with the starter identities of `admin:ana`.
fn policy() -> Result<PolicySet, String> {
    let mut identities = Identities::starter(
        IdentityName::new("ana").map_err(|e| e.to_string())?,
        DisplayName::new("Ana Lima").map_err(|e| e.to_string())?,
        vec![testkit::git::Signer::new(1)?.key().clone()],
    );
    identities.extensions.insert(
        domain::policy::ExtensionSelector::One(
            domain::policy::ExtensionId::parse("acme/seo").map_err(|e| e.to_string())?,
        ),
        [domain::policy::RoleName::new("extension").map_err(|e| e.to_string())?].into(),
    );
    PolicySet::new(
        default_roles(),
        identities.admins,
        identities.systems,
        identities.extensions,
        default_signers(),
    )
    .map_err(|e| format!("{e:?}"))
}

/// A policy directory with two text files and a link, served by `files`.
fn listed(files: FakeConfigurationFiles) -> (FakeConfigurationFiles, Vec<PathBuf>, PathBuf) {
    let directory = root().join("policy");
    let texts = vec![directory.join("b.cedar"), directory.join("a.toml")];
    let link = directory.join("c.toml");
    let files = texts
        .iter()
        .fold(files, |files, path| files.with_text(path, "text = 1\n"))
        .with_text(&link, "linked = 1\n")
        .with_link(&link);
    (files, texts, link)
}

/// Runs the listing suite on `files`.
fn check_listing(
    files: &impl ConfigurationFiles,
    texts: &[PathBuf],
    link: &Path,
) -> Result<(), String> {
    let entries: Vec<(&Path, &str)> = texts.iter().map(|p| (p.as_path(), "text = 1\n")).collect();
    configuration_files::check_listing(
        files,
        &root().join("policy"),
        &entries,
        Some(link),
        &root().join("missing"),
    )
}

#[test]
fn the_fake_files_list_and_write_policy() {
    let (files, texts, link) = listed(fake());
    assert_eq!(check_listing(&files, &texts, &link), Ok(()));
    assert!(
        configuration_files::check_listing(
            &files,
            &root().join("policy"),
            &[],
            None,
            &root().join("missing")
        )
        .is_err()
    );
    assert_eq!(
        configuration_files::check_policy_writes(&fake(), &root(), &policy().unwrap()),
        Ok(())
    );
}

#[test]
fn the_fake_refuses_to_list_or_read_the_wrong_kind_of_entry() {
    let (files, texts, _) = listed(fake());
    let text = texts.first().unwrap();
    assert!(matches!(
        files.list(text),
        Err(ReadError::Unreadable { .. })
    ));
    assert!(matches!(
        files.read_text(&root().join("policy"), Links::Allowed),
        Err(ReadError::Unreadable { .. })
    ));
    let erroring = fake().with_read_error(&root().join("e.toml"), ReadError::ByteOrderMark);
    assert_eq!(
        erroring.read_text(&root().join("e.toml"), Links::Allowed),
        Err(ReadError::ByteOrderMark)
    );
}

#[test]
fn the_fake_files_pass() {
    for repository in [
        None,
        Some(remote().unwrap()),
        Some(RepositorySource::Local(absolute("/repo"))),
    ] {
        assert_eq!(
            configuration_files::check(
                &fake(),
                &root(),
                &site().unwrap(),
                &settings(repository).unwrap()
            ),
            Ok(())
        );
    }
}

#[test]
fn the_fake_repositories_pass() {
    let repositories = FakeRepositoryInitializer::default();
    assert_eq!(
        repository_initializer::check(&repositories, &root()),
        Ok(())
    );
    assert_eq!(
        repositories.initialized(),
        vec![root().join("conformance-repository")]
    );
}

#[test]
fn a_failing_fake_repository_fails_once() {
    let repositories = FakeRepositoryInitializer::default().failing();
    let path = root().join("r");
    assert!(repositories.initialize(&path).is_err());
    assert_eq!(repositories.initialize(&path), Ok(()));
}

#[test]
fn fail_on_makes_one_step_fail_once() {
    let site_dir = root().join("site");
    let cases = [
        (Step::PrepareDirectory, 0),
        (Step::CreateDirectory, 1),
        (Step::WriteSiteConfiguration, 2),
        (Step::WriteSettings, 3),
        (Step::WriteRoles, 4),
        (Step::WriteIdentities, 5),
        (Step::WriteSigners, 6),
    ];
    let roles: Vec<Role> = policy().unwrap().roles().cloned().collect();
    let identities = Identities::of(&policy().unwrap());
    for (step, failing) in cases {
        let files = fake().fail_on(step);
        let results = [
            files.prepare_directory(&site_dir).map(|_| ()),
            files.create_directory(&site_dir.join("repository")),
            files
                .write_site_configuration(&site_dir.join("repository/site.toml"), &site().unwrap()),
            files.write_settings(&root().join("instance.toml"), &settings(None).unwrap()),
            files.write_roles(&root().join("other/policy/roles.toml"), &roles),
            files.write_identities(&root().join("other/policy/identities.toml"), &identities),
            files.write_signers(
                &root().join("other/policy/signers.toml"),
                &default_signers(),
            ),
        ];
        for (index, result) in results.iter().enumerate() {
            if index == failing {
                assert!(
                    matches!(
                        result,
                        Err(WriteError {
                            kind: WriteErrorKind::Io { .. },
                            ..
                        })
                    ),
                    "{step:?}"
                );
            }
        }
        let again = match step {
            Step::PrepareDirectory => files.prepare_directory(&site_dir).map(|_| ()),
            Step::CreateDirectory => files.create_directory(&site_dir.join("repository")),
            Step::WriteSiteConfiguration => files
                .write_site_configuration(&site_dir.join("repository/site.toml"), &site().unwrap()),
            Step::WriteSettings => {
                files.write_settings(&root().join("instance.toml"), &settings(None).unwrap())
            }
            Step::WriteRoles => files.write_roles(&root().join("other/policy/roles.toml"), &roles),
            Step::WriteIdentities => {
                files.write_identities(&root().join("other/policy/identities.toml"), &identities)
            }
            Step::WriteSigners => files.write_signers(
                &root().join("other/policy/signers.toml"),
                &default_signers(),
            ),
        };
        assert_eq!(again, Ok(()), "{step:?} fails only once");
    }
}

#[test]
fn the_fake_records_calls_and_paths() {
    let files = fake();
    let site_dir = root().join("site");
    assert_eq!(files.prepare_directory(&site_dir), Ok(Prepared::Created));
    assert_eq!(files.remove_directory(&site_dir), Ok(()));
    assert_eq!(
        files.calls(),
        vec![
            format!("prepare_directory {}", site_dir.display()),
            format!("remove_directory {}", site_dir.display()),
        ]
    );
    assert_eq!(files.paths(), vec![root()]);
    assert!(files.remove_file(&site_dir).is_err());
}

#[test]
fn the_fake_serves_given_files_errors_and_links() {
    let path = root().join("a.toml");
    let node = testkit::fakes::site_document(&site().unwrap());
    let files = fake()
        .with_file(&path, node.clone())
        .with_link(&path)
        .with_read_error(&root().join("b.toml"), ReadError::ByteOrderMark);
    assert_eq!(
        files.read(&path, Links::Allowed),
        Ok(SourceFile {
            path: path.clone(),
            root: node
        })
    );
    assert_eq!(files.read(&path, Links::Refused), Err(ReadError::IsLink));
    assert_eq!(
        files.read(&root().join("b.toml"), Links::Allowed),
        Err(ReadError::ByteOrderMark)
    );
    assert!(matches!(
        files.read(&root(), Links::Allowed),
        Err(ReadError::Unreadable { .. })
    ));
    assert_eq!(
        files
            .create_directory(&root().join("x/y"))
            .map_err(|e| e.kind),
        Err(WriteErrorKind::NotADirectory)
    );
    assert_eq!(
        files
            .write_site_configuration(&root().join("x/site.toml"), &site().unwrap())
            .map_err(|e| e.kind),
        Err(WriteErrorKind::NotADirectory)
    );
    assert_eq!(
        files.prepare_directory(&path).map_err(|e| e.kind),
        Err(WriteErrorKind::NotADirectory)
    );
}

/// Breaks one rule of `ConfigurationFiles`, forwarding everything else to the fake.
struct Broken {
    inner: FakeConfigurationFiles,
    rule: FilesRule,
    /// What `FilesRule::ForgetValues` reads instead of what was written.
    other: Node,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FilesRule {
    ReplaceFiles,
    ForgetValues,
    KeepRemovedFiles,
    ListUnsorted,
    FindMissing,
    ChangeTexts,
    FollowLinks,
    NeedParents,
    KeepMarks,
    ParseAnything,
    CreateMissing,
}

impl ConfigurationFiles for Broken {
    fn read(&self, path: &Path, links: Links) -> Result<SourceFile, ReadError> {
        let file = self.inner.read(path, links)?;
        if self.rule == FilesRule::ForgetValues {
            Ok(SourceFile {
                path: file.path,
                root: self.other.clone(),
            })
        } else {
            Ok(file)
        }
    }

    fn read_text(&self, path: &Path, links: Links) -> Result<String, ReadError> {
        match self.rule {
            FilesRule::ChangeTexts => self.inner.read_text(path, links).map(|_| String::new()),
            FilesRule::FollowLinks => self.inner.read_text(path, Links::Allowed),
            _ => self.inner.read_text(path, links),
        }
    }

    fn parse(&self, path: &Path, bytes: &[u8]) -> Result<SourceFile, ReadError> {
        if self.rule == FilesRule::ParseAnything {
            return Ok(SourceFile {
                path: path.to_path_buf(),
                root: self.other.clone(),
            });
        }
        self.inner.parse(path, bytes)
    }

    fn parse_text(&self, bytes: &[u8]) -> Result<String, ReadError> {
        match self.rule {
            FilesRule::ChangeTexts => self.inner.parse_text(bytes).map(|_| String::new()),
            FilesRule::KeepMarks => Ok(String::from_utf8_lossy(bytes).into_owned()),
            _ => self.inner.parse_text(bytes),
        }
    }

    fn list(&self, directory: &Path) -> Result<Vec<PathBuf>, ReadError> {
        match self.rule {
            FilesRule::ListUnsorted => self.inner.list(directory).map(|mut all| {
                all.reverse();
                all
            }),
            FilesRule::FindMissing => Ok(self.inner.list(directory).unwrap_or_default()),
            _ => self.inner.list(directory),
        }
    }

    fn exists(&self, path: &Path) -> bool {
        self.rule == FilesRule::KeepRemovedFiles || self.inner.exists(path)
    }

    fn prepare_directory(&self, path: &Path) -> Result<Prepared, WriteError> {
        self.inner.prepare_directory(path)
    }

    fn create_directory(&self, path: &Path) -> Result<(), WriteError> {
        self.inner.create_directory(path)
    }

    fn write_site_configuration(
        &self,
        path: &Path,
        site: &SiteConfiguration,
    ) -> Result<(), WriteError> {
        if self.rule == FilesRule::ReplaceFiles {
            let _ = self.inner.remove_file(path);
        }
        self.inner.write_site_configuration(path, site)
    }

    fn write_settings(&self, path: &Path, settings: &InstanceSettings) -> Result<(), WriteError> {
        self.inner.write_settings(path, settings)
    }

    fn write_roles(&self, path: &Path, roles: &[Role]) -> Result<(), WriteError> {
        if self.rule == FilesRule::NeedParents
            && !path
                .parent()
                .is_some_and(|parent| self.inner.exists(parent))
        {
            return Err(WriteError {
                path: path.to_path_buf(),
                kind: WriteErrorKind::NotADirectory,
            });
        }
        if self.rule == FilesRule::ReplaceFiles {
            let _ = self.inner.remove_file(path);
        }
        self.inner.write_roles(path, roles)
    }

    fn write_identities(&self, path: &Path, identities: &Identities) -> Result<(), WriteError> {
        if self.rule == FilesRule::ReplaceFiles {
            let _ = self.inner.remove_file(path);
        }
        self.inner.write_identities(path, identities)
    }

    fn write_signers(&self, path: &Path, rules: &[SignerRule]) -> Result<(), WriteError> {
        if self.rule == FilesRule::ReplaceFiles {
            let _ = self.inner.remove_file(path);
        }
        self.inner.write_signers(path, rules)
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        if self.rule == FilesRule::ReplaceFiles {
            let _ = self.inner.remove_file(path);
        }
        self.inner.write_text(path, text)
    }

    fn replace_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        if self.rule == FilesRule::CreateMissing && !self.inner.exists(path) {
            return self.inner.write_text(path, text);
        }
        self.inner.replace_text(path, text)
    }

    fn remove_file(&self, path: &Path) -> Result<(), WriteError> {
        self.inner.remove_file(path)
    }

    fn remove_directory(&self, path: &Path) -> Result<(), WriteError> {
        self.inner.remove_directory(path)
    }
}

#[test]
fn the_files_suite_rejects_each_broken_rule() {
    let cases = [
        (FilesRule::ReplaceFiles, "writing over a site configuration"),
        (FilesRule::ForgetValues, "must read back to the same values"),
        (FilesRule::KeepRemovedFiles, "a missing file must not exist"),
    ];
    for (rule, message) in cases {
        let other = SiteConfiguration::new(
            SiteTitle::new("Other").unwrap(),
            None,
            BaseAddress::parse("https://other.example/").unwrap(),
            TimeZoneName::utc(),
            site().unwrap().environments().clone(),
        );
        let broken = Broken {
            inner: fake(),
            rule,
            other: testkit::fakes::site_document(&other),
        };
        let result = configuration_files::check(
            &broken,
            &root(),
            &site().unwrap(),
            &settings(None).unwrap(),
        );
        let error = result.expect_err("the suite must reject a broken rule");
        assert!(error.contains("ConfigurationFiles"), "{rule:?}: {error}");
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}

#[test]
fn the_listing_and_policy_suites_reject_each_broken_rule() {
    let listing = [
        (FilesRule::ListUnsorted, "exactly its entries, in order"),
        (FilesRule::FindMissing, "must fail with NotFound"),
        (
            FilesRule::ChangeTexts,
            "a text file must read back as its text",
        ),
        (
            FilesRule::FollowLinks,
            "reading a link as text must fail with IsLink",
        ),
    ];
    for (rule, message) in listing {
        let (inner, texts, link) = listed(fake());
        let broken = Broken {
            inner,
            rule,
            other: testkit::fakes::site_document(&site().unwrap()),
        };
        let error = check_listing(&broken, &texts, &link).expect_err("must reject");
        assert!(error.contains(message), "{rule:?}: {error}");
    }
    let writes = [
        (
            FilesRule::NeedParents,
            "must create a missing parent directory",
        ),
        (
            FilesRule::ForgetValues,
            "must read back to the same policy set",
        ),
        (
            FilesRule::ReplaceFiles,
            "writing over a roles file must fail",
        ),
        (
            FilesRule::ReplaceFiles,
            "writing over an identities file must fail",
        ),
        (
            FilesRule::ReplaceFiles,
            "writing over a signers file must fail",
        ),
    ];
    for (rule, message) in writes {
        let broken = Broken {
            inner: fake(),
            rule,
            other: testkit::fakes::site_document(&site().unwrap()),
        };
        let error = configuration_files::check_policy_writes(&broken, &root(), &policy().unwrap())
            .expect_err("must reject");
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}

/// The fake serving the text `text` at the returned path, and parsing it.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn parsed(text: &str) -> (FakeConfigurationFiles, PathBuf) {
    let path = root().join("parsed.toml");
    let node = testkit::fakes::site_document(&site().unwrap());
    let files = fake()
        .with_document(text, node.clone())
        .with_file(&path, node);
    (files, path)
}

#[test]
fn the_fake_files_parse_and_the_suite_rejects_each_broken_rule() {
    let text = "site = 1\n";
    let (files, path) = parsed(text);
    assert_eq!(
        configuration_files::check_parsing(&files, &path, text),
        Ok(())
    );
    let cases = [
        (FilesRule::ForgetValues, "must give what reading it gives"),
        (FilesRule::ChangeTexts, "parsing text must give the text"),
        (FilesRule::ParseAnything, "must be a syntax error"),
        (FilesRule::KeepMarks, "must refuse a byte-order mark"),
        (FilesRule::KeepMarks, "must refuse bytes that are not UTF-8"),
    ];
    let other = SiteConfiguration::new(
        SiteTitle::new("Other").unwrap(),
        None,
        BaseAddress::parse("https://other.example/").unwrap(),
        TimeZoneName::utc(),
        site().unwrap().environments().clone(),
    );
    for (rule, message) in cases {
        let (inner, path) = parsed(text);
        let broken = Broken {
            inner,
            rule,
            other: testkit::fakes::site_document(&other),
        };
        let error =
            configuration_files::check_parsing(&broken, &path, text).expect_err("must reject");
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}

/// Creates a repository at any path, any number of times.
struct Permissive;

impl RepositoryInitializer for Permissive {
    fn initialize(&self, _: &Path) -> Result<(), InitializeError> {
        Ok(())
    }
}

/// Never creates a repository, and names the wrong path.
struct Refusing;

impl RepositoryInitializer for Refusing {
    fn initialize(&self, _: &Path) -> Result<(), InitializeError> {
        Err(InitializeError {
            path: PathBuf::from("/wrong"),
            reason: "refused".to_owned(),
        })
    }
}

#[test]
fn the_repositories_suite_rejects_broken_implementations() {
    let permissive = repository_initializer::check(&Permissive, &root()).unwrap_err();
    assert!(permissive.contains("where one exists"), "{permissive}");
    let refusing = repository_initializer::check(&Refusing, &root()).unwrap_err();
    assert!(
        refusing.contains("at a new path must succeed"),
        "{refusing}"
    );
    assert!(refusing.contains("naming the path"), "{refusing}");
}

#[test]
fn a_settings_document_holds_the_trusted_commit() {
    let commit = domain::repository::CommitId::from_bytes([7; 20]);
    let settings = InstanceSettings::new(SiteDirectory::new(root()).unwrap(), None);
    let without = testkit::fakes::settings_document(&settings);
    let with = testkit::fakes::settings_document(&settings.with_trusted_commit(Some(commit)));
    assert_ne!(without, with);
    assert!(format!("{with:?}").contains(&"07".repeat(20)));
}

#[test]
fn a_settings_document_holds_the_environment_to_serve() {
    let settings = InstanceSettings::new(SiteDirectory::new(root()).unwrap(), None);
    let without = testkit::fakes::settings_document(&settings);
    let server = domain::configuration::ServerSettings {
        environment: Some(EnvironmentName::new("staging").unwrap()),
        ..settings.server().clone()
    };
    let with = testkit::fakes::settings_document(&settings.with_server(server));
    assert_ne!(without, with);
    assert!(format!("{with:?}").contains("staging"));
    assert!(!format!("{without:?}").contains("environment"));
}

#[test]
fn the_fake_files_write_and_replace_texts() {
    assert_eq!(configuration_files::check_texts(&fake(), &root()), Ok(()));
    let path = root().join("a.toml");
    let files = fake().fail_at(&path);
    assert!(files.write_text(&path, "a = 1\n").is_err());
    assert_eq!(files.write_text(&path, "a = 1\n"), Ok(()), "only once");
    assert!(matches!(
        files.read(&path, Links::Refused),
        Err(ReadError::Unreadable { .. })
    ));
    let known = testkit::fakes::site_document(&site().unwrap());
    files.register("a = 1\n", known.clone());
    let read = files.read(&path, Links::Refused);
    assert_eq!(read.map(|file| file.root), Ok(known));
}

#[test]
fn files_that_break_a_rule_of_texts_are_rejected() {
    for rule in [
        FilesRule::ReplaceFiles,
        FilesRule::ChangeTexts,
        FilesRule::CreateMissing,
    ] {
        let broken = Broken {
            inner: fake(),
            rule,
            other: testkit::fakes::site_document(&site().unwrap()),
        };
        let checked = configuration_files::check_texts(&broken, &root());
        assert!(checked.is_err(), "{rule:?}");
    }
}

/// What is added to a text, or why not.
type Adding = fn(&str, &ExtensionId) -> Result<String, NotAdded>;

/// Adds the setting by a function.
struct By(Adding);

impl ThemeSettingFile for By {
    fn with_theme(&self, text: &str, id: &ExtensionId) -> Result<String, NotAdded> {
        (self.0)(text, id)
    }
}

#[test]
fn the_fake_names_a_theme_and_others_that_do_not_are_rejected() {
    assert_eq!(theme_setting_file::check(&FakeThemeSetting), Ok(()));
    let broken: [Adding; 4] = [
        |_, _| Err(NotAdded::NoTable),
        |text, _| Ok(text.to_owned()),
        // At the first line that looks like the table, whatever it is within.
        |text, id| {
            let line = format!("[site]\ntheme = \"{id}\"\n");
            Ok(text.replacen("[site]\n", &line, 1))
        },
        // With the line ends of one platform.
        |text, id| {
            let added = FakeThemeSetting.with_theme(text, id);
            added.map(|text| text.replace("\r\n", "\n"))
        },
    ];
    for (number, adding) in broken.into_iter().enumerate() {
        assert!(
            theme_setting_file::check(&By(adding)).is_err(),
            "number {number}"
        );
    }
}
