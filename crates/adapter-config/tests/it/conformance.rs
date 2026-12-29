//! The `ConfigurationFiles` conformance suite against `TomlFiles` on a temporary directory, and
//! write failures the suite does not cover.

use std::collections::BTreeMap;
use std::fs;

use adapter_config::TomlFiles;
use application::configuration::{
    ConfigurationFiles, NotAdded, Prepared, ThemeSettingFile, WriteErrorKind,
};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    RepositorySource, SiteConfiguration, SiteDirectory, SiteTitle, TimeZoneName,
};
use testkit::conformance::{configuration_files, theme_setting_file};

fn site() -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new("Conformance")?,
        None,
        BaseAddress::parse("https://example.com/")?,
        TimeZoneName::utc(),
        Environments::new(BTreeMap::from([(
            EnvironmentName::new("production")?,
            BranchName::new("main")?,
        )]))?,
    ))
}

#[test]
fn toml_files_pass_the_conformance_suite() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let settings = InstanceSettings::new(
        SiteDirectory::new(elsewhere.path().join("site")).unwrap(),
        Some(RepositorySource::Local(elsewhere.path().join("repo"))),
    );
    assert_eq!(
        configuration_files::check(&TomlFiles, dir.path(), &site().unwrap(), &settings),
        Ok(())
    );
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(
        leftovers
            .iter()
            .all(|name| !name.to_string_lossy().ends_with(".new")),
        "{leftovers:?}"
    );
}

#[test]
fn preparing_a_file_path_fails() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    assert!(TomlFiles.prepare_directory(&file).is_err());
    assert!(
        TomlFiles
            .write_settings(&file.join("instance.toml"), &settings(dir.path()).unwrap())
            .is_err()
    );
}

fn settings(base: &std::path::Path) -> Result<InstanceSettings, InvalidValue> {
    Ok(InstanceSettings::new(
        SiteDirectory::new(base.join("site"))?,
        None,
    ))
}

#[test]
fn removing_what_is_not_there_fails() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    assert!(TomlFiles.remove_file(&missing).is_err());
    assert!(TomlFiles.remove_directory(&missing).is_err());
    assert_eq!(
        TomlFiles.prepare_directory(&dir.path().join("new")),
        Ok(Prepared::Created)
    );
}

#[test]
fn writing_into_a_read_only_directory_fails_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    let original = fs::metadata(&locked).unwrap().permissions();
    let mut permissions = original.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions).unwrap();
    // Some systems (Windows directories, or running as root) ignore the read-only flag.
    let probe = fs::write(locked.join("probe"), "x");
    if probe.is_ok() {
        fs::remove_file(locked.join("probe")).unwrap();
    } else {
        let error = TomlFiles
            .write_site_configuration(&locked.join("site.toml"), &site().unwrap())
            .unwrap_err();
        assert!(matches!(error.kind, WriteErrorKind::Io { .. }), "{error:?}");
        assert_eq!(fs::read_dir(&locked).unwrap().count(), 0);
    }
    fs::set_permissions(&locked, original).unwrap();
}

#[test]
fn any_other_failure_is_an_input_or_output_error_with_its_reason() {
    // Every platform refuses a NUL byte in a file name, so this reaches the general case
    // wherever the read-only test above is skipped.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nul\0name");
    let error = TomlFiles.create_directory(&path).unwrap_err();
    assert_eq!(error.path, path);
    assert!(
        matches!(&error.kind, WriteErrorKind::Io { reason } if !reason.is_empty()),
        "{error:?}"
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// Makes a link at `link` to `target`, or returns `false` where links cannot be made, as on
/// Windows without the privilege.
fn link(target: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

#[test]
fn toml_files_pass_the_listing_suite() {
    let dir = tempfile::tempdir().unwrap();
    let policy = dir.path().join("policy");
    fs::create_dir(&policy).unwrap();
    let texts = [policy.join("roles.toml"), policy.join("extra.cedar")];
    for path in &texts {
        fs::write(path, "text = \"é\"\n").unwrap();
    }
    let linked = policy.join("linked.toml");
    let linked = link(&texts[0], &linked).then_some(linked);
    let entries: Vec<(&std::path::Path, &str)> = texts
        .iter()
        .map(|path| (path.as_path(), "text = \"é\"\n"))
        .collect();
    assert_eq!(
        configuration_files::check_listing(
            &TomlFiles,
            &policy,
            &entries,
            linked.as_deref(),
            &dir.path().join("missing"),
        ),
        Ok(())
    );
}

#[test]
fn toml_files_pass_the_policy_writes_suite() {
    use application::policy::{Identities, default_roles, default_signers};
    use domain::policy::{DisplayName, IdentityName, PolicySet};
    let dir = tempfile::tempdir().unwrap();
    let identities = Identities::starter(
        IdentityName::new("ana").unwrap(),
        DisplayName::new("Ana Lima").unwrap(),
        Vec::new(),
    );
    let set = PolicySet::new(
        default_roles(),
        identities.admins,
        identities.systems,
        identities.extensions,
        default_signers(),
    )
    .unwrap();
    assert_eq!(
        configuration_files::check_policy_writes(&TomlFiles, dir.path(), &set),
        Ok(())
    );
}

#[test]
fn toml_files_pass_the_parsing_suite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roles.toml");
    let text = "schema = 1 # é\n[roles.a]\ngrants = []\n";
    fs::write(&path, text).unwrap();
    assert_eq!(
        configuration_files::check_parsing(&TomlFiles, &path, text),
        Ok(())
    );
}

#[test]
fn parsing_refuses_what_is_too_large_for_a_file() {
    let large = vec![b'#'; 1024 * 1024 + 1];
    let too_large = application::configuration::ReadError::TooLarge { limit: 1024 * 1024 };
    let path = std::path::Path::new("policy/roles.toml");
    assert_eq!(TomlFiles.parse(path, &large), Err(too_large.clone()));
    assert_eq!(TomlFiles.parse_text(&large), Err(too_large));
}

#[test]
fn reading_text_checks_the_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.cedar");
    fs::write(&path, b"\xEF\xBB\xBFpermit").unwrap();
    assert_eq!(
        TomlFiles.read_text(&path, application::configuration::Links::Refused),
        Err(application::configuration::ReadError::ByteOrderMark)
    );
    assert!(TomlFiles.list(&path).is_err());
}

#[test]
fn texts_are_written_and_replaced() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        configuration_files::check_texts(&TomlFiles, dir.path()),
        Ok(())
    );
    let left = fs::read_dir(dir.path().join("texts")).unwrap().count();
    assert_eq!(left, 1, "no temporary file is left");
    // A folder is not a file that can be replaced.
    assert!(TomlFiles.replace_text(dir.path(), "a").is_err());
}

#[test]
fn a_theme_is_named_in_a_site_configuration() {
    assert_eq!(theme_setting_file::check(&TomlFiles), Ok(()));
    let id = domain::policy::ExtensionId::parse("acme/plain").unwrap();
    for text in [
        "not TOML",
        "site = 3\n",
        // Its line would be in the table before it.
        "[[site]]\ntitle = \"A\"\n",
        "[ \"site\" ]\ntitle = \"A\"\n",
    ] {
        let named = TomlFiles.with_theme(text, &id);
        assert_eq!(named, Err(NotAdded::NoTable), "{text}");
    }
}

/// A folder that cannot be made says why, not that it is not there.
#[test]
fn a_folder_that_cannot_be_made_is_told_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    let original = fs::metadata(&locked).unwrap().permissions();
    let mut permissions = original.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions).unwrap();
    let new = locked.join("new");
    // Some systems ignore the read-only flag, as above.
    if let Err(denied) = fs::create_dir(&new) {
        let error = TomlFiles.prepare_directory(&new).unwrap_err();
        let told = error.to_string();
        assert!(told.contains(&denied.to_string()), "{told}");
    }
    fs::set_permissions(&locked, original).unwrap();
}
