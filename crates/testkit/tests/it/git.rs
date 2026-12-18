//! The Git fixture runner and the loopback HTTPS server, driven by the `git` program.

use std::fs;
use std::path::Path;
use std::process::Stdio;

use testkit::git::{Git, HttpsServer, TOKEN_USER};

/// A source repository at `scratch/source` with one commit on `main`, served bare from
/// `scratch/served/site.git`.
fn served(git: &Git, scratch: &Path) -> Result<(), String> {
    let source = scratch.join("source");
    git.init(&source, "main")?;
    git.commit(&source, "main", &[("site.toml", b"title = 1\n")], "first")?;
    fs::create_dir_all(scratch.join("served")).map_err(|error| error.to_string())?;
    git.run(
        scratch,
        &["clone", "--quiet", "--bare", "source", "served/site.git"],
    )
    .map(drop)
}

/// Clones `url` into `scratch/name` with `git`, trusting the server's authority.
/// Git for Windows checks certificates with schannel, which ignores `GIT_SSL_CAINFO`; its OpenSSL
/// backend honours it, as Git does elsewhere.
const TLS_BACKEND: &[&str] = if cfg!(windows) {
    &["-c", "http.sslBackend=openssl"]
} else {
    &[]
};

fn clone(git: &Git, scratch: &Path, server: &HttpsServer, url: &str, name: &str) -> bool {
    let authority = scratch.join("authority.pem");
    fs::write(&authority, server.authority()).is_ok()
        && git
            .command(scratch)
            .env("GIT_SSL_CAINFO", &authority)
            .args(TLS_BACKEND)
            .args(["clone", "--quiet", url, name])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

#[test]
fn fixtures_commit_on_branches_and_rewrite_history() {
    let scratch = tempfile::tempdir().unwrap();
    let git = Git::new(scratch.path()).unwrap();
    let repository = scratch.path().join("repository");
    git.init(&repository, "main").unwrap();
    let first = git
        .commit(&repository, "main", &[("a/b.md", b"b\n")], "first")
        .unwrap();
    let staged = git
        .commit(&repository, "staging", &[("s.md", b"s\n")], "staging")
        .unwrap();
    let again = git
        .commit(&repository, "staging", &[("s.md", b"s2\n")], "again")
        .unwrap();
    assert_eq!(git.head(&repository, "main").unwrap(), first);
    assert_eq!(git.head(&repository, "staging").unwrap(), again);
    assert_eq!(
        git.run(&repository, &["rev-parse", "staging~1"]).unwrap(),
        staged.as_str()
    );
    assert_eq!(
        git.run(&repository, &["symbolic-ref", "--short", "HEAD"])
            .unwrap(),
        "main"
    );
    let rewritten = git.rewrite(&repository, "main").unwrap();
    assert_ne!(rewritten, first);
    assert_eq!(
        git.run(&repository, &["log", "-1", "--format=%s", "main"])
            .unwrap(),
        "rewritten history"
    );
    assert_eq!(
        git.run(&repository, &["config", "--get", "user.name"])
            .unwrap_err(),
        "`git config --get user.name` failed: "
    );
}

#[test]
fn fixture_failures_are_reported() {
    let scratch = tempfile::tempdir().unwrap();
    let missing = scratch.path().join("missing");
    assert!(Git::new(&missing).unwrap_err().contains("cannot write"));
    let git = Git::new(scratch.path()).unwrap();
    assert!(
        git.run(&missing, &["status"])
            .unwrap_err()
            .contains("`git status` failed")
    );
    let file = scratch.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(git.init(&file.join("repository"), "main").is_err());
    let repository = scratch.path().join("repository");
    git.init(&repository, "main").unwrap();
    git.commit(&repository, "main", &[("blocker", b"")], "first")
        .unwrap();
    assert!(
        git.commit(&repository, "main", &[("blocker/inside", b"")], "second")
            .unwrap_err()
            .contains("cannot write")
    );
    assert!(
        git.head(&repository, "--git-dir")
            .unwrap_err()
            .contains("40 lowercase hexadecimal")
    );
}

#[test]
fn the_server_requires_the_token() {
    let scratch = tempfile::tempdir().unwrap();
    let git = Git::new(scratch.path()).unwrap();
    served(&git, scratch.path()).unwrap();
    let server = HttpsServer::start(&git, &scratch.path().join("served"), Some("secret1")).unwrap();
    let url = server.url("site.git");
    let with = |token: &str| url.replacen("https://", &format!("https://{TOKEN_USER}:{token}@"), 1);
    assert!(url.starts_with("https://127.0.0.1:"));
    assert!(!clone(&git, scratch.path(), &server, &url, "anonymous"));
    assert!(!clone(
        &git,
        scratch.path(),
        &server,
        &with("wrong"),
        "wrong"
    ));
    let refused = server.requests();
    assert!(refused.anonymous >= 1 && refused.refused >= 1 && refused.authenticated == 0);
    assert!(clone(
        &git,
        scratch.path(),
        &server,
        &with("secret1"),
        "cloned"
    ));
    assert!(server.requests().authenticated >= 1);
    assert_eq!(
        fs::read(scratch.path().join("cloned/site.toml")).unwrap(),
        b"title = 1\n"
    );
}

#[test]
fn an_open_server_serves_anyone_and_reports_missing_repositories() {
    let scratch = tempfile::tempdir().unwrap();
    let git = Git::new(scratch.path()).unwrap();
    served(&git, scratch.path()).unwrap();
    let server = HttpsServer::start(&git, &scratch.path().join("served"), None).unwrap();
    assert!(clone(
        &git,
        scratch.path(),
        &server,
        &server.url("site.git"),
        "cloned"
    ));
    assert!(!clone(
        &git,
        scratch.path(),
        &server,
        &server.url("missing.git"),
        "missing"
    ));
    let requests = server.requests();
    assert!(requests.anonymous >= 2 && requests.refused == 0);
}
