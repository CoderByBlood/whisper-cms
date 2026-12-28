//! A large repository verifies, and files read, quickly (SC-004). The bounds are SC-004's in
//! builds without debug assertions and ten times them otherwise.

use crate::support;

use std::fmt::Write as _;
use std::io::Write as _;
use std::process::Stdio;
use std::time::{Duration, Instant};

use application::repository::{SiteRepositories, SiteRepository, WorkingFiles};
use domain::repository::RepositoryPath;
use support::GitFixture;
use testkit::conformance::repository::{Names, RepositoryFixture};
use testkit::fakes::FakeCredentials;

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// Commits in the fixture's history.
const COMMITS: usize = 5_000;

/// Files in the fixture's tree.
const FILES: usize = 10_000;

/// The size of the file read.
const MIB: usize = 1 << 20;

/// A `git fast-import` stream: one commit adding [`FILES`] files and a 1 MiB file, then commits
/// changing one file each, up to [`COMMITS`].
fn stream() -> Vec<u8> {
    let mut text = String::new();
    let commit = |text: &mut String, n: usize| {
        let _ = write!(
            text,
            "commit refs/heads/main\ncommitter F <f@example.com> {} +0000\ndata 1\nc\n",
            1_700_000_000 + n
        );
    };
    let file = |text: &mut String, path: &str, content: &str| {
        let _ = write!(
            text,
            "M 100644 inline {path}\ndata {}\n{content}\n",
            content.len()
        );
    };
    commit(&mut text, 0);
    for n in 0..FILES {
        file(
            &mut text,
            &format!("content/{}/{n}.md", n / 100),
            &format!("file {n}"),
        );
    }
    let mut bytes = text.into_bytes();
    let large: Vec<u8> = b"abcdefgh".iter().copied().cycle().take(MIB).collect();
    let _ = write!(bytes, "M 100644 inline large.bin\ndata {MIB}\n");
    bytes.extend(&large);
    bytes.push(b'\n');
    let mut text = String::new();
    for n in 1..COMMITS {
        commit(&mut text, n);
        let changed = n % FILES;
        file(
            &mut text,
            &format!("content/{}/{changed}.md", changed / 100),
            &format!("change {n}"),
        );
    }
    bytes.extend(text.into_bytes());
    bytes
}

#[test]
fn a_large_repository_verifies_and_reads_within_sc_004() {
    let fixture = GitFixture::default();
    let mut child = fixture
        .git
        .command(&fixture.source_path())
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&stream()).unwrap();
    assert!(child.wait().unwrap().success());
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    let names = Names::new().unwrap();

    let started = Instant::now();
    let report = clone
        .verify(
            &names.environments,
            Some(&fixture.start()),
            WorkingFiles::Read,
        )
        .unwrap();
    let verifying = started.elapsed();
    // Only `staging`, which the fixture lacks, is a problem.
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    assert!(
        verifying < Duration::from_secs(30) * SLACK,
        "verifying took {verifying:?}"
    );

    let head = clone.head(&names.main).unwrap().unwrap();
    let large = RepositoryPath::new("large.bin").unwrap();
    let mut reads: Vec<Duration> = (0..20)
        .map(|_| {
            let started = Instant::now();
            let bytes = clone.read(&head, &large, 16 * MIB as u64).unwrap();
            assert_eq!(bytes.len(), MIB);
            started.elapsed()
        })
        .collect();
    reads.sort();
    let p95 = reads.get(18).copied().unwrap_or_default();
    assert!(
        p95 < Duration::from_millis(50) * SLACK,
        "reading 1 MiB took {p95:?} at p95"
    );
}
