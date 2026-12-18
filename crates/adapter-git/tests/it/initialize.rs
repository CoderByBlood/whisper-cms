//! A created repository has a work tree, `HEAD` on `refs/heads/main`, and no commits, read back
//! with `gix` (research R8).

use adapter_git::GixRepositories;
use application::configuration::RepositoryInitializer;

#[test]
fn a_new_repository_is_on_main_with_no_commits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repository");
    GixRepositories::default().initialize(&path).unwrap();
    assert!(path.join(".git").is_dir());

    let repository = gix::open_opts(&path, gix::open::Options::isolated()).unwrap();
    let head = repository.head().unwrap();
    assert_eq!(
        head.referent_name().map(|name| name.as_bstr().to_string()),
        Some("refs/heads/main".to_owned())
    );
    assert!(head.is_unborn(), "no commits");
    assert!(repository.workdir().is_some(), "a work tree");
}

#[test]
fn an_error_names_the_path_and_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "x").unwrap();
    let error = GixRepositories::default()
        .initialize(&file.join("repository"))
        .unwrap_err();
    assert_eq!(error.path, file.join("repository"));
    assert_ne!(error.reason, "");
    assert!(
        error
            .to_string()
            .contains("could not create a Git repository")
    );
}
