//! The `RepositoryInitializer`, `SiteRepositories`, and `SiteRepository` conformance suites
//! against `GixRepositories`, with fixture repositories built by the `git` program.

#[expect(dead_code, reason = "the suites make their own clones")]
mod support;

use adapter_git::GixRepositories;
use support::GitFixture;
use testkit::conformance::repository::{
    Names, check_history, check_repositories, check_repository,
};
use testkit::conformance::repository_initializer;

#[test]
fn gix_repositories_pass_the_conformance_suite() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        repository_initializer::check(&GixRepositories::default(), dir.path()),
        Ok(())
    );
}

#[test]
fn gix_repositories_open_and_clone_as_the_port_says() {
    assert_eq!(
        check_repositories(&GitFixture::default(), &Names::new().unwrap()),
        Ok(())
    );
}

#[test]
fn a_gix_repository_behaves_as_the_port_says() {
    assert_eq!(
        check_repository(&GitFixture::default(), &Names::new().unwrap()),
        Ok(())
    );
}

#[test]
fn a_gix_repository_s_history_is_as_the_port_says() {
    assert_eq!(
        check_history(&GitFixture::default(), &Names::new().unwrap()),
        Ok(())
    );
}
