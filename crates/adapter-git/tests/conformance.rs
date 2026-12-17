//! The `RepositoryInitializer` conformance suite against `GixRepositories`.

use adapter_git::GixRepositories;
use testkit::conformance::repository_initializer;

#[test]
fn gix_repositories_pass_the_conformance_suite() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        repository_initializer::check(&GixRepositories, dir.path()),
        Ok(())
    );
}
