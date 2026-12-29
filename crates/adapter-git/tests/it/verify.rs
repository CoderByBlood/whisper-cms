//! Checking a clone's integrity (research R7; FR-008, FR-009, SC-003, SC-005): every problem kind
//! is found by its own fixture, several at once are all reported, and nothing is written.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::objects;
use crate::support;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use adapter_git::GixRepository;
use application::repository::{BranchMove, SiteRepositories, SiteRepository, WorkingFiles};
use domain::repository::{CommitId, IntegrityProblem, IntegrityReport, ObjectKind, VerifiedRecord};
use objects::{id, loose, packs, unpack, writable};
use support::GitFixture;
use testkit::conformance::repository::{Names, RepositoryFixture};
use testkit::fakes::FakeCredentials;

/// Deterministic bytes that do not compress, so the middle of a pack falls inside them.
fn noise(length: usize) -> Vec<u8> {
    let mut state: u32 = 0x2545_f491;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// A clone of a source with `main` (three files, one in a directory, one large) and `staging`,
/// both present in the clone. Returns the fixture, the clone's path, and both branches' commits.
fn cloned() -> (GitFixture, PathBuf, CommitId, CommitId) {
    let large = noise(256 * 1024);
    cloned_with(&[
        ("site.toml", b"title = 1\n"),
        ("docs/a.md", b"a\n"),
        ("large.bin", &large),
    ])
}

/// The same with these `files` in `main`.
fn cloned_with(files: &[(&str, &[u8])]) -> (GitFixture, PathBuf, CommitId, CommitId) {
    let fixture = GitFixture::default();
    let names = Names::new().unwrap();
    let main = fixture.commit(&names.main, files).unwrap();
    let staging = fixture
        .commit(&names.staging, &[("staging.md", b"s\n")])
        .unwrap();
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
    let _ = clone
        .fetch(
            &fixture.source(),
            &[names.main.clone(), names.staging.clone()],
            &FakeCredentials::default(),
        )
        .unwrap();
    clone
        .move_branches(&[BranchMove {
            branch: names.staging.clone(),
            from: None,
            to: staging.clone(),
        }])
        .unwrap();
    let verified = VerifiedRecord::default()
        .with(names.main, main.clone())
        .with(names.staging, staging.clone());
    clone.record_verified(&verified).unwrap();
    (fixture, path, main, staging)
}

/// The report for the clone at `path`, opened afresh, with every file under it unchanged.
fn verify(fixture: &GitFixture, path: &Path) -> IntegrityReport {
    let before = snapshot(path);
    let clone: GixRepository = fixture.repositories.open(path).unwrap().unwrap();
    let report = clone
        .verify(
            &Names::new().unwrap().environments,
            None,
            WorkingFiles::Read,
        )
        .unwrap();
    assert_eq!(snapshot(path), before, "verifying changed a file");
    report
}

/// Every file under `root` and its bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap_or_default());
            }
        }
    }
    files
}

#[test]
fn a_sound_clone_has_no_problems() {
    let (fixture, path, main, staging) = cloned();
    let report = verify(&fixture, &path);
    assert_eq!(report.problems, []);
    let heads: Vec<_> = report.heads.iter().map(|h| h.commit.clone()).collect();
    assert_eq!(heads, [Some(main.clone()), Some(staging)]);
    assert_eq!(report.checked_out.unwrap().commit, main);
    unpack(&fixture, &path);
    assert_eq!(verify(&fixture, &path).problems, []);
}

#[test]
fn a_missing_branch_is_reported_with_its_environment() {
    let (fixture, path, _, _) = cloned();
    fixture
        .git
        .run(&path, &["update-ref", "-d", "refs/heads/staging"])
        .unwrap();
    let report = verify(&fixture, &path);
    let names = Names::new().unwrap();
    assert_eq!(
        report.problems,
        [IntegrityProblem::MissingBranch {
            environment: report.heads[1].environment.clone(),
            branch: names.staging,
        }]
    );
    assert_eq!(report.heads[1].commit, None);
}

#[test]
fn missing_and_altered_loose_objects_are_reported() {
    let (fixture, path, _, _) = cloned();
    unpack(&fixture, &path);
    let gone = id(&fixture, &path, "main:docs/a.md");
    let altered = id(&fixture, &path, "main:site.toml");
    let other = id(&fixture, &path, "staging:staging.md");
    fs::remove_file(loose(&path, &gone)).unwrap();
    let replacement = fs::read(loose(&path, &other)).unwrap();
    let target = loose(&path, &altered);
    writable(&target);
    fs::write(&target, replacement).unwrap();
    let report = verify(&fixture, &path);
    let names: Vec<String> = report
        .problems
        .iter()
        .map(|problem| match problem {
            IntegrityProblem::MissingObject { object, kind, .. } => {
                format!("missing {kind:?} {}", object.as_str())
            }
            IntegrityProblem::DamagedObject { object, .. } => {
                format!("damaged {}", object.as_str())
            }
            other => format!("{other:?}"),
        })
        .collect();
    let mut expected = vec![
        format!("missing {:?} {gone}", ObjectKind::Blob),
        format!("damaged {altered}"),
    ];
    expected.sort();
    let mut names = names;
    names.sort();
    assert_eq!(names, expected);
}

#[test]
fn a_corrupt_pack_is_reported() {
    let (fixture, path, _, _) = cloned();
    for pack in packs(&path) {
        let mut bytes = fs::read(&pack).unwrap();
        let middle = bytes.len() / 2;
        for byte in bytes.get_mut(middle..middle + 64).unwrap() {
            *byte ^= 0xff;
        }
        writable(&pack);
        fs::write(&pack, bytes).unwrap();
    }
    let large = id(&fixture, &path, "main:large.bin");
    let report = verify(&fixture, &path);
    assert!(
        report.problems.iter().any(|problem| matches!(
            problem,
            IntegrityProblem::DamagedObject { object, .. } if object.as_str() == large
        )),
        "{:?}",
        report.problems
    );
}

#[test]
fn objects_that_hash_correctly_but_do_not_decode_are_damaged() {
    let (fixture, path, _, _) = cloned();
    let write = |kind: &str, content: &str| {
        let mut child = fixture
            .git
            .command(&path)
            .args(["hash-object", "--literally", "-w", "--stdin", "-t", kind])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), content.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_owned()
    };
    let tree = write("tree", "not a tree");
    let commit = write(
        "commit",
        &format!(
            "tree {tree}\nauthor A <a@example.com> 0 +0000\ncommitter A <a@example.com> 0 +0000\n\nm\n"
        ),
    );
    let broken = write("commit", "not a commit");
    fixture
        .git
        .run(&path, &["update-ref", "refs/heads/staging", &commit])
        .unwrap();
    let report = verify(&fixture, &path);
    let damaged: Vec<&str> = report
        .problems
        .iter()
        .filter_map(|problem| match problem {
            IntegrityProblem::DamagedObject { object, reason } => {
                assert_eq!(reason, "object parsing failed");
                Some(object.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(damaged, [tree.as_str()]);
    // `git update-ref` refuses a commit that does not decode, so the ref is written directly.
    fs::write(path.join(".git/refs/heads/staging"), format!("{broken}\n")).unwrap();
    let report = verify(&fixture, &path);
    assert!(matches!(
        report.problems.as_slice(),
        [
            IntegrityProblem::DamagedObject { object, .. },
            IntegrityProblem::UnverifiedBranch { commit, .. },
        ] if object.as_str() == broken && commit.as_str() == broken
    ));
}

#[test]
fn working_copy_problems_are_reported_together_with_history_problems() {
    let (fixture, path, main, _) = cloned();
    fs::write(path.join("site.toml"), "edited\n").unwrap();
    fs::remove_file(path.join("docs/a.md")).unwrap();
    let record = path.join(".git/whisper/checkout");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, main.as_str()).unwrap();
    fixture
        .git
        .run(&path, &["update-ref", "-d", "refs/heads/staging"])
        .unwrap();
    let report = verify(&fixture, &path);
    let mut kinds: Vec<String> = report
        .problems
        .iter()
        .map(|problem| match problem {
            IntegrityProblem::ChangedFile { path } => format!("changed {path}"),
            IntegrityProblem::MissingFile { path } => format!("missing {path}"),
            IntegrityProblem::UnfinishedUpdate { target } => {
                format!("unfinished {}", target.as_str())
            }
            IntegrityProblem::MissingBranch { branch, .. } => format!("branch {branch}"),
            other => format!("{other:?}"),
        })
        .collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [
            "branch staging".to_owned(),
            "changed site.toml".to_owned(),
            "missing docs/a.md".to_owned(),
            format!("unfinished {}", main.as_str()),
        ]
    );
}

/// Of so many files, several are looked at at a time, and none is left out.
#[test]
fn each_of_many_objects_is_checked() {
    let names: Vec<_> = (0..1_500).map(|at| format!("many/{at}.md")).collect();
    let files: Vec<_> = { names.iter() }
        .map(|name| (name.as_str(), name.as_bytes()))
        .collect();
    let (fixture, path, ..) = cloned_with(&files);
    unpack(&fixture, &path);
    let of = |report: IntegrityReport| {
        let problems = report.problems.into_iter();
        let missing = problems.filter_map(|problem| match problem {
            IntegrityProblem::MissingObject { object, .. } => Some(object.to_string()),
            _ => None,
        });
        missing.collect::<BTreeSet<_>>()
    };
    assert_eq!(of(verify(&fixture, &path)), BTreeSet::new());
    let gone = { names.iter().step_by(100) }.map(|name| {
        let id = id(&fixture, &path, &format!("main:{name}"));
        fs::remove_file(loose(&path, &id)).unwrap();
        id
    });
    let gone: BTreeSet<_> = gone.collect();
    assert_eq!(gone.len(), 15);
    assert_eq!(of(verify(&fixture, &path)), gone);
}

#[test]
fn a_ref_or_an_index_that_cannot_be_read_fails_the_check() {
    let (fixture, path, _, _) = cloned();
    let names = Names::new().unwrap();
    let staging = path.join(".git/refs/heads/staging");
    fs::write(&staging, "not a ref\n").unwrap();
    let clone: GixRepository = fixture.repositories.open(&path).unwrap().unwrap();
    assert!(
        clone
            .verify(&names.environments, None, WorkingFiles::Read)
            .is_err()
    );
    fs::remove_file(&staging).unwrap();
    fs::write(path.join(".git/index"), "not an index").unwrap();
    let clone: GixRepository = fixture.repositories.open(&path).unwrap().unwrap();
    assert!(
        clone
            .verify(&names.environments, None, WorkingFiles::Read)
            .is_err()
    );
}

#[test]
fn a_branch_at_an_unverified_commit_is_reported() {
    let (fixture, path, main, staging) = cloned();
    let names = Names::new().unwrap();
    let clone: GixRepository = fixture.repositories.open(&path).unwrap().unwrap();
    let unverified = |trusted: Option<&CommitId>| {
        let before = snapshot(&path);
        let report = clone
            .verify(&names.environments, trusted, WorkingFiles::Read)
            .unwrap();
        assert_eq!(snapshot(&path), before, "verifying changed a file");
        report
            .problems
            .into_iter()
            .map(|problem| match problem {
                IntegrityProblem::UnverifiedBranch { branch, commit, .. } => (branch, commit),
                other => panic!("{other:?}"),
            })
            .collect::<Vec<_>>()
    };
    let record = |record: VerifiedRecord| clone.record_verified(&record).unwrap();
    // Verified as recorded, as trusted, and in the history of a trusted commit.
    assert_eq!(unverified(None), []);
    record(VerifiedRecord::default().with(names.staging.clone(), staging.clone()));
    assert_eq!(unverified(None), [(names.main.clone(), main.clone())]);
    assert_eq!(unverified(Some(&main)), []);
    assert_eq!(unverified(Some(&staging)), []);
    // Another branch's record, a commit the clone lacks, and a damaged record verify nothing.
    let gone = CommitId::from_bytes([7; 20]);
    record(VerifiedRecord::default().with(names.main.clone(), gone.clone()));
    let both = [(names.main.clone(), main), (names.staging, staging)];
    assert_eq!(unverified(Some(&gone)), both);
    fs::write(path.join(".git/whisper/verified"), "nonsense\n").unwrap();
    assert_eq!(unverified(None), both);
}
