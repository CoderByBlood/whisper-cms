//! Verifying commits is quick (specs/008-commit-signer-verification SC-002), with the adapters
//! `whisper` uses. The bounds are SC-002's in builds without debug assertions and ten times them
//! otherwise.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/process.rs"]
#[expect(dead_code, reason = "this test does not run whisper")]
mod process;
#[path = "support/site_repository.rs"]
#[expect(dead_code, reason = "this test uses only part of the fixture")]
mod site_repository;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::Stdio;
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_git::GixRepositories;
use adapter_policy::CedarEngine;
use adapter_signing::SshSignatures;
use application::repository::{SiteRepositories as _, SiteRepository as _, Verification, pull};
use domain::configuration::{BranchName, EnvironmentName, Environments, RepositorySource};
use domain::repository::CommitId;
use site_repository::{ONE, Site, signer};
use testkit::fakes::{FakeCredentials, FakeMetrics};

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// Signed commits after the trusted one.
const COMMITS: usize = 1_000;

/// Files each commit changes.
const FILES: usize = 10;

/// Adds [`COMMITS`] commits signed by `ana` to the origin's `main`, each changing [`FILES`]
/// files, and returns the last. `git fast-import` makes the trees; each commit is then made
/// again, signed, on the one before it.
fn grow(site: &Site) -> CommitId {
    let mut text = format!("reset refs/heads/plain\nfrom {}\n\n", site.trusted);
    for commit in 0..COMMITS {
        text.push_str("commit refs/heads/plain\ncommitter F <f@example.com> 0 +0000\ndata 1\nc\n");
        for file in 0..FILES {
            let content = format!("{commit}");
            let path = format!("content/{}/{}.md", commit % 50, file);
            let _ = write!(
                text,
                "M 100644 inline {path}\ndata {}\n{content}\n",
                content.len()
            );
        }
    }
    let mut child = site
        .git
        .command(&site.origin)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(child.wait().unwrap().success());
    let range = format!("{}..plain", site.trusted);
    let list = ["log", "--reverse", "--format=%T", &range];
    let trees = site.git.run(&site.origin, &list).unwrap();
    let ana = signer("ana");
    let who = "F <f@example.com> 0 +0000";
    let mut tip = site.trusted.clone();
    for tree in trees.lines() {
        let headers = format!("tree {tree}\nparent {tip}\nauthor {who}\ncommitter {who}");
        let signature = ana.sign("git", format!("{headers}\n\nc").as_bytes());
        let folded = signature.unwrap().trim_end().replace('\n', "\n ");
        let commit = format!("{headers}\ngpgsig {folded}\n\nc");
        tip = site
            .git
            .store(&site.origin, "commit", commit.as_bytes())
            .unwrap();
    }
    let update = ["update-ref", "refs/heads/main", &tip];
    let _ = site.git.run(&site.origin, &update).unwrap();
    CommitId::parse(&tip).unwrap()
}

#[test]
fn a_thousand_commits_verify_within_sc_002_and_none_costs_almost_nothing() {
    let site = Site::new(ONE);
    let tip = grow(&site);
    let trusted = CommitId::parse(&site.trusted).unwrap();
    let source = RepositorySource::Local(site.origin.clone());
    let credentials = FakeCredentials::default();
    let clone = GixRepositories::default()
        .clone_from(&source, &site.work.join("clone"), &trusted, &credentials)
        .unwrap();
    let main = BranchName::new("main").unwrap();
    let production = EnvironmentName::new("production").unwrap();
    let environments = Environments::new(BTreeMap::from([(production, main.clone())])).unwrap();
    let metrics = FakeMetrics::default();
    let verification = Verification {
        verifier: &SshSignatures,
        files: &TomlFiles,
        engine: &CedarEngine,
        trusted: &trusted,
        metrics: &metrics,
    };
    let timed = || {
        let started = Instant::now();
        let outcome = pull(
            &clone,
            Some(&source),
            &environments,
            &credentials,
            &verification,
        );
        (started.elapsed(), outcome.unwrap())
    };
    let (verifying, outcome) = timed();
    let update = outcome.updates.first().unwrap();
    assert_eq!(update.verified, COMMITS, "{:?}", update.refusal);
    assert_eq!(update.status.after(), Some(&tip));
    assert!(
        verifying < Duration::from_secs(10) * SLACK,
        "verifying took {verifying:?}"
    );
    let (again, outcome) = timed();
    assert_eq!(outcome.updates.first().unwrap().verified, 0);
    let started = Instant::now();
    let branches = std::slice::from_ref(&main);
    let _ = clone.fetch(&source, branches, &credentials).unwrap();
    let fetching = started.elapsed();
    assert!(
        again < fetching + Duration::from_millis(100) * SLACK,
        "a pull with nothing new took {again:?}, of which fetching {fetching:?}"
    );
}
