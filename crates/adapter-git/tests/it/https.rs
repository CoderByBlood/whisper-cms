//! Cloning and fetching over HTTPS from `testkit`'s loopback server, with and without a token
//! (research R3, R4; FR-016a, FR-017, SC-006).

use crate::support;

use std::fs;
use std::net::TcpListener;

use adapter_git::GixRepositories;
use application::repository::{GitError, SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, RemoteAddress, RepositorySource};
use support::GitFixture;
use testkit::conformance::repository::RepositoryFixture;
use testkit::fakes::FakeCredentials;
use testkit::git::HttpsServer;

const TOKEN: &str = "ghp-hunter2-secret-token";

/// The branch of the fixture's source.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn main() -> BranchName {
    BranchName::new("main").unwrap()
}

/// The fixture's source, with one commit, served over HTTPS.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn served(token: Option<&str>) -> (GitFixture, HttpsServer, RepositorySource) {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(&main(), &[("site.toml", b"title = 1\n")])
        .unwrap();
    let server = HttpsServer::start(&fixture.git, fixture.scratch.path(), token).unwrap();
    let address = RemoteAddress::parse(&server.url("source")).unwrap();
    (fixture, server, RepositorySource::Remote(address))
}

/// Repositories that trust the certificate of `server`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn trusting(server: &HttpsServer) -> GixRepositories {
    GixRepositories::default()
        .with_trusted_certificate(server.authority())
        .unwrap()
}

#[test]
fn the_right_token_clones_and_fetches() {
    let (fixture, server, source) = served(Some(TOKEN));
    let repositories = trusting(&server);
    let credentials = FakeCredentials::with_token(TOKEN);
    let path = fixture.destination("clone");
    let clone = repositories
        .clone_from(&source, &path, &fixture.start(), &credentials)
        .unwrap();
    assert_eq!(fs::read(path.join("site.toml")).unwrap(), b"title = 1\n");
    let next = fixture.commit(&main(), &[("a.md", b"a")]).unwrap();
    assert_eq!(
        clone.fetch(&source, &[main()], &credentials).unwrap(),
        [(main(), Some(next))]
    );
    assert!(credentials.asked() >= 2);
    assert!(server.requests().authenticated >= 2);
    let mut everything = String::new();
    for entry in walk(&path) {
        everything.push_str(&String::from_utf8_lossy(&fs::read(entry).unwrap()));
    }
    assert!(
        !everything.contains("hunter2"),
        "the token was written into the clone"
    );
    assert!(!format!("{clone:?} {repositories:?}").contains("hunter2"));
}

/// Every file under `path`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn walk(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(path)
        .unwrap()
        .flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                walk(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn a_wrong_or_missing_token_is_refused() {
    let (fixture, server, source) = served(Some(TOKEN));
    let repositories = trusting(&server);
    let address = server.url("source");
    for (credentials, stored) in [
        (FakeCredentials::with_token("wrong-hunter2"), true),
        (FakeCredentials::default(), false),
    ] {
        let path = fixture.destination(if stored { "wrong" } else { "none" });
        let error = repositories
            .clone_from(&source, &path, &fixture.start(), &credentials)
            .unwrap_err();
        assert_eq!(
            error,
            GitError::CredentialsRefused {
                address: address.clone(),
                token_stored: stored
            }
        );
        assert!(!format!("{error} {error:?}").contains("hunter2"));
        assert!(!path.exists());
    }
    let failing = FakeCredentials::failing(GitError::NoSource);
    assert_eq!(
        repositories
            .clone_from(
                &source,
                &fixture.destination("failing"),
                &fixture.start(),
                &failing
            )
            .unwrap_err(),
        GitError::NoSource
    );
}

#[test]
fn an_open_server_is_never_given_credentials() {
    let (fixture, server, source) = served(None);
    let credentials = FakeCredentials::with_token(TOKEN);
    let _ = trusting(&server)
        .clone_from(
            &source,
            &fixture.destination("clone"),
            &fixture.start(),
            &credentials,
        )
        .unwrap();
    assert_eq!(credentials.asked(), 0);
    assert_eq!(server.requests().authenticated, 0);
}

#[test]
fn an_untrusted_certificate_or_a_closed_port_is_unreachable() {
    let (fixture, _server, source) = served(None);
    let untrusted = GixRepositories::default().clone_from(
        &source,
        &fixture.destination("untrusted"),
        &fixture.start(),
        &FakeCredentials::default(),
    );
    assert!(matches!(untrusted, Err(GitError::Unreachable { .. })));
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let closed = RepositorySource::Remote(
        RemoteAddress::parse(&format!("https://127.0.0.1:{port}/source")).unwrap(),
    );
    let result = GixRepositories::default().clone_from(
        &closed,
        &fixture.destination("closed"),
        &fixture.start(),
        &FakeCredentials::default(),
    );
    assert!(matches!(result, Err(GitError::Unreachable { .. })));
}

#[test]
fn only_a_pem_certificate_is_trusted() {
    for text in [
        "not a certificate",
        "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n",
    ] {
        assert!(matches!(
            GixRepositories::default().with_trusted_certificate(text),
            Err(GitError::InvalidCertificate { .. })
        ));
    }
}
