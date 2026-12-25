//! Contract tests of `init` and `starter_title` with both fakes (research R9; FR-020 to FR-024;
//! feature 05 FR-010, FR-011).

use crate::support;

use support::abs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::configuration::{
    AddThemeError, ConfigurationFiles, CreatedSite, InitError, Links, NewSite, NotAdded, Overrides,
    ThemeAdded, init, starter_title, validate_settings, validate_site,
};
use application::policy::{Identities, default_roles, default_signers, validate_policy_files};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, SiteConfiguration,
    SiteDirectory, SiteTitle, TimeZoneName,
};
use domain::policy::{DisplayName, IdentityName, PolicySet};
use testkit::fakes::{FakeConfigurationFiles, FakeRepositoryInitializer, Step};

fn parent() -> &'static str {
    abs("/home/me/sites")
}
fn site_dir() -> &'static str {
    abs("/home/me/sites/blog")
}
fn settings() -> &'static str {
    abs("/home/me/.config/whispercms/instance.toml")
}

/// The key of the fixture signer 1.
fn signing_key() -> Result<domain::policy::SigningKey, InvalidValue> {
    domain::policy::SigningKey::parse(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIIqI4910CfGV/VLbLTy6XXLKZwm/HZQSG/N0iAG0D29c",
    )
}

fn request() -> Result<NewSite, InvalidValue> {
    Ok(NewSite {
        directory: SiteDirectory::new(PathBuf::from(site_dir()))?,
        site: SiteConfiguration::new(
            starter_title("blog"),
            None,
            BaseAddress::parse("http://localhost:8080/")?,
            TimeZoneName::utc(),
            Environments::new(BTreeMap::from([(
                EnvironmentName::new("production")?,
                BranchName::new("main")?,
            )]))?,
        ),
        settings_path: PathBuf::from(settings()),
        repository: None,
        identities: Identities::starter(
            IdentityName::new("ana")?,
            DisplayName::new("Ana Lima")?,
            vec![signing_key()?],
        ),
    })
}

/// Puts no theme in the site.
#[expect(clippy::unnecessary_wraps, reason = "`init` asks for a result")]
fn no_theme(_: &Path) -> Result<Option<ThemeAdded>, AddThemeError> {
    Ok(None)
}

fn files() -> FakeConfigurationFiles {
    FakeConfigurationFiles::default().with_directory(Path::new(parent()))
}

#[test]
fn a_new_site_is_created_in_nine_steps_in_order() {
    let files = files();
    let repositories = FakeRepositoryInitializer::default();
    let created = init(&files, &repositories, &request().unwrap(), no_theme).unwrap();
    let repository = PathBuf::from(site_dir()).join("repository");
    assert_eq!(
        created,
        CreatedSite {
            site_directory: request().unwrap().directory,
            repository: repository.clone(),
            site_configuration: repository.join("site.toml"),
            policy: repository.join("policy"),
            settings: PathBuf::from(settings()),
            theme: None,
            created_directory: true,
        }
    );
    assert_eq!(
        files.calls(),
        vec![
            format!("prepare_directory {}", site_dir()),
            format!("create_directory {}", repository.display()),
            format!(
                "write_site_configuration {}",
                repository.join("site.toml").display()
            ),
            format!(
                "write_roles {}",
                repository.join("policy").join("roles.toml").display()
            ),
            format!(
                "write_identities {}",
                repository.join("policy").join("identities.toml").display()
            ),
            format!(
                "write_signers {}",
                repository.join("policy").join("signers.toml").display()
            ),
            format!("write_settings {}", settings()),
        ]
    );
    assert_eq!(repositories.initialized(), vec![repository.clone()]);

    let site = files
        .read(&repository.join("site.toml"), Links::Refused)
        .unwrap();
    assert_eq!(validate_site(&site), Ok(request().unwrap().site));
    let settings = files.read(Path::new(settings()), Links::Allowed).unwrap();
    let settings = validate_settings(Some(&settings), &Overrides::default()).unwrap();
    assert_eq!(settings.site_directory(), &request().unwrap().directory);

    let policy = repository.join("policy");
    let read: Vec<_> = ["roles.toml", "identities.toml", "signers.toml"]
        .iter()
        .map(|name| files.read(&policy.join(name), Links::Refused).unwrap())
        .collect();
    let identities = request().unwrap().identities;
    let expected = PolicySet::new(
        default_roles(),
        identities.admins,
        identities.systems,
        identities.extensions,
        default_signers(),
    )
    .unwrap();
    let set = validate_policy_files(&policy, &read).unwrap();
    assert_eq!(set, expected);
    let admins: Vec<_> = set.admins().map(|a| a.name().as_str().to_owned()).collect();
    assert_eq!(admins, ["ana"], "the only admin");
}

#[test]
fn an_existing_empty_directory_is_used() {
    let files = files().with_directory(Path::new(site_dir()));
    let created = init(
        &files,
        &FakeRepositoryInitializer::default(),
        &request().unwrap(),
        no_theme,
    )
    .unwrap();
    assert!(!created.created_directory);
}

#[test]
fn a_non_empty_directory_is_refused_before_anything_is_created() {
    let files = files()
        .with_directory(Path::new(site_dir()))
        .with_directory(Path::new(abs("/home/me/sites/blog/notes")));
    let before = files.paths();
    let repositories = FakeRepositoryInitializer::default();
    let error = init(&files, &repositories, &request().unwrap(), no_theme).unwrap_err();
    assert_eq!(
        error,
        InitError::NotEmpty {
            path: PathBuf::from(site_dir())
        }
    );
    assert!(error.to_string().contains("not empty"));
    assert_eq!(files.paths(), before);
    assert_eq!(repositories.initialized(), [] as [std::path::PathBuf; 0]);
}

#[test]
fn an_existing_settings_file_is_refused_before_anything_is_created() {
    let files = files().with_directory(Path::new(settings()));
    let before = files.paths();
    let error = init(
        &files,
        &FakeRepositoryInitializer::default(),
        &request().unwrap(),
        no_theme,
    )
    .unwrap_err();
    assert_eq!(
        error,
        InitError::SettingsExist {
            path: PathBuf::from(settings())
        }
    );
    assert!(error.to_string().contains("--settings"));
    assert_eq!(files.paths(), before);
    assert_eq!(files.calls(), [] as [std::string::String; 0]);
}

#[test]
fn a_missing_parent_directory_is_a_write_error() {
    let files = FakeConfigurationFiles::default();
    let error = init(
        &files,
        &FakeRepositoryInitializer::default(),
        &request().unwrap(),
        no_theme,
    )
    .unwrap_err();
    assert!(matches!(error, InitError::Write(_)), "{error:?}");
    assert_eq!(files.paths(), [] as [std::path::PathBuf; 0]);
}

#[test]
fn a_failure_at_any_step_removes_everything_created_before_it() {
    for empty_existed in [false, true] {
        for step in [
            Step::PrepareDirectory,
            Step::CreateDirectory,
            Step::WriteSiteConfiguration,
            Step::WriteRoles,
            Step::WriteIdentities,
            Step::WriteSigners,
            Step::WriteSettings,
        ] {
            let mut files = files();
            if empty_existed {
                files = files.with_directory(Path::new(site_dir()));
            }
            let before = files.paths();
            let files = files.fail_on(step);
            let error = init(
                &files,
                &FakeRepositoryInitializer::default(),
                &request().unwrap(),
                no_theme,
            );
            assert!(
                matches!(error, Err(InitError::Write(_))),
                "{step:?}: {error:?}"
            );
            assert_eq!(files.paths(), before, "{step:?}, existed: {empty_existed}");
        }
    }
}

#[test]
fn a_repository_failure_removes_the_site_directory() {
    let files = files();
    let error = init(
        &files,
        &FakeRepositoryInitializer::default().failing(),
        &request().unwrap(),
        no_theme,
    )
    .unwrap_err();
    assert!(matches!(error, InitError::Repository(_)));
    assert_eq!(error.to_string(), "the site could not be created");
    assert!(std::error::Error::source(&error).is_some());
    assert_eq!(files.paths(), vec![PathBuf::from(parent())]);
}

#[test]
fn starter_titles_come_from_the_directory_name() {
    assert_eq!(starter_title("blog").as_str(), "blog");
    assert_eq!(starter_title("  my notes \u{7}").as_str(), "my notes");
    assert_eq!(starter_title("a\u{0}b").as_str(), "ab");
    assert_eq!(starter_title("").as_str(), "My site");
    assert_eq!(starter_title(" \t ").as_str(), "My site");
    let long = "x".repeat(250);
    assert_eq!(
        starter_title(&long).as_str().chars().count(),
        SiteTitle::MAX
    );
    let cut_at_space = format!("{} y", "x".repeat(199));
    assert_eq!(starter_title(&cut_at_space).as_str(), "x".repeat(199));
}

#[test]
fn a_theme_that_cannot_be_put_in_the_site_leaves_no_site() {
    let files = files();
    let repositories = FakeRepositoryInitializer::default();
    let error = init(&files, &repositories, &request().unwrap(), |repository| {
        assert_eq!(repository, PathBuf::from(site_dir()).join("repository"));
        assert!(files.exists(&repository.join("policy/signers.toml")));
        let id = domain::policy::ExtensionId::parse("acme/plain").unwrap();
        Err(AddThemeError::Setting(NotAdded::NoTable, Box::new(id)))
    })
    .unwrap_err();
    assert!(matches!(error, InitError::Theme(_)), "{error:?}");
    assert_eq!(files.paths(), vec![PathBuf::from(parent())]);
}
