//! What verifying signers reads from real commits, and the record of verified commits (research
//! R2, R3, R5, R8; FR-005, FR-010, FR-014).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::collections::BTreeSet;
use std::fs;

use adapter_git::GixRepository;
use application::repository::{
    ChangedPath, GitError, SiteRepositories as _, SiteRepository as _, TreeReadError,
};
use domain::configuration::BranchName;
use domain::repository::{BlobId, CommitId, FileChange, RepositoryPath, VerifiedRecord};
use support::GitFixture;
use testkit::conformance::repository::RepositoryFixture as _;
use testkit::git::Signer;

fn branch(name: &str) -> BranchName {
    BranchName::new(name).unwrap()
}

/// The fixture's source, opened as a site repository.
fn opened(fixture: &GitFixture) -> GixRepository {
    fixture
        .repositories
        .open(&fixture.source_path())
        .unwrap()
        .unwrap()
}

/// A fixture whose `main` has one commit.
fn fixture() -> (GitFixture, CommitId) {
    let fixture = GitFixture::default();
    let first = fixture
        .commit(&branch("main"), &[("a.md", b"a"), ("docs/b.md", b"b")])
        .unwrap();
    (fixture, first)
}

/// A tree entry, as Git stores it.
fn entry(mode: &str, name: &[u8], id: &str) -> Vec<u8> {
    let id: Vec<u8> = (0..id.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(id.get(at..at + 2).unwrap(), 16).unwrap())
        .collect();
    [mode.as_bytes(), b" ", name, b"\0", &id].concat()
}

/// Stores the tree of `entries`.
fn tree(fixture: &GitFixture, entries: &[Vec<u8>]) -> String {
    fixture
        .git
        .store(&fixture.source_path(), "tree", &entries.concat())
        .unwrap()
}

/// Stores a commit of `tree`, after `parent`.
fn commit(fixture: &GitFixture, tree: &str, parent: Option<&CommitId>) -> CommitId {
    let parent = parent.map_or_else(String::new, |parent| format!("parent {parent}\n"));
    let text = format!(
        "tree {tree}\n{parent}author A <a@example.com> 0 +0000\ncommitter A <a@example.com> 0 \
         +0000\n\nm\n"
    );
    let id = fixture
        .git
        .store(&fixture.source_path(), "commit", text.as_bytes())
        .unwrap();
    CommitId::parse(&id).unwrap()
}

/// The changed paths of `commit`: the valid, then the refused, each in order.
fn changed(fixture: &GitFixture, commit: &CommitId) -> (Vec<String>, Vec<String>) {
    let (mut valid, mut refused) = (BTreeSet::new(), BTreeSet::new());
    for path in opened(fixture).changed_paths(commit).unwrap() {
        match path {
            ChangedPath::Valid(path) => valid.insert(path.as_str().to_owned()),
            ChangedPath::Refused(path) => refused.insert(path),
        };
    }
    (valid.into_iter().collect(), refused.into_iter().collect())
}

#[test]
fn a_signed_commit_gives_its_signature_and_what_was_signed() {
    let (fixture, first) = fixture();
    let source = fixture.source_path();
    let ana = Signer::new(1).unwrap();
    let _ = fixture
        .commit(&branch("main"), &[("a.md", b"signed")])
        .unwrap();
    let payload = fixture.git.payload(&source, "main").unwrap();
    let signed = fixture.git.sign(&source, "main", &ana).unwrap();
    let commits = opened(&fixture)
        .commits(std::slice::from_ref(&first), &signed)
        .unwrap();
    let [record] = commits.as_slice() else {
        panic!("{commits:?}");
    };
    assert_eq!(record.id, signed);
    assert_eq!(record.parents, [first]);
    assert_eq!(record.payload, payload);
    let signature = String::from_utf8(record.signature.clone().unwrap()).unwrap();
    assert_eq!(
        signature.trim_end(),
        ana.sign("git", &payload).unwrap().trim_end()
    );
}

#[test]
fn a_commit_is_hidden_by_history_not_by_its_dates() {
    // The hidden commit claims to be much older than its own ancestor.
    let (fixture, first) = fixture();
    let source = fixture.source_path();
    let tree = fixture
        .git
        .run(&source, &["rev-parse", "main^{tree}"])
        .unwrap();
    let hidden = commit(&fixture, &tree, Some(&first));
    let tip = commit(&fixture, &tree, Some(&hidden));
    let found = opened(&fixture)
        .commits(std::slice::from_ref(&hidden), &tip)
        .unwrap();
    let ids: Vec<&CommitId> = found.iter().map(|commit| &commit.id).collect();
    assert_eq!(ids, [&tip]);
}

/// What a case changes, the tree after it, and the changed paths expected.
type Change<'a> = (&'a str, Vec<Vec<u8>>, &'a [&'a str]);

#[test]
fn every_kind_of_change_is_a_changed_path() {
    let (fixture, first) = fixture();
    let source = fixture.source_path();
    assert_eq!(
        changed(&fixture, &first),
        (vec!["a.md".to_owned(), "docs/b.md".to_owned()], vec![])
    );
    let blob = fixture
        .git
        .run(&source, &["rev-parse", "main:a.md"])
        .unwrap();
    let docs = fixture
        .git
        .run(&source, &["rev-parse", "main:docs"])
        .unwrap();
    let file = |name: &str| entry("100644", name.as_bytes(), &blob);
    let cases: [Change; 5] = [
        (
            "nothing",
            vec![file("a.md"), entry("40000", b"docs", &docs)],
            &[],
        ),
        (
            "a mode",
            vec![
                entry("100755", b"a.md", &blob),
                entry("40000", b"docs", &docs),
            ],
            &["a.md"],
        ),
        ("a removed directory", vec![file("a.md")], &["docs/b.md"]),
        (
            "a directory that became a file",
            vec![file("a.md"), file("docs")],
            &["docs", "docs/b.md"],
        ),
        (
            "an added submodule",
            vec![
                file("a.md"),
                entry("40000", b"docs", &docs),
                entry("160000", b"other", first.as_str()),
            ],
            &["other"],
        ),
    ];
    for (case, entries, expected) in cases {
        let tree = tree(&fixture, &entries);
        let commit = commit(&fixture, &tree, Some(&first));
        let (valid, refused) = changed(&fixture, &commit);
        assert_eq!(valid, expected, "{case}");
        assert!(refused.is_empty(), "{case}");
    }
}

#[test]
fn names_that_no_site_may_have_are_refused_wherever_they_are() {
    let (fixture, first) = fixture();
    let blob = fixture
        .git
        .run(&fixture.source_path(), &["rev-parse", "main:a.md"])
        .unwrap();
    let file = |name: &[u8]| entry("100644", name, &blob);
    let inside = |entries: &[Vec<u8>]| {
        let directory = tree(&fixture, entries);
        tree(&fixture, &[entry("40000", b"docs", &directory)])
    };
    // Another Git program may read either of two entries with one name, or `x/y` as a directory.
    let cases: [(String, &str); 5] = [
        (inside(&[file(b".git")]), "docs/.git"),
        (inside(&[file(b"..")]), "docs/.."),
        (inside(&[file(b"x/y")]), "docs/x/y"),
        (inside(&[file(b"z"), file(b"z")]), "docs/z"),
        (inside(&[file(b"\xff")]), "docs/\u{fffd}"),
    ];
    for (tree, expected) in cases {
        let commit = commit(&fixture, &tree, Some(&first));
        let (_, refused) = changed(&fixture, &commit);
        assert_eq!(refused, [expected]);
    }
}

#[test]
fn an_empty_directory_is_a_changed_path() {
    let (fixture, first) = fixture();
    let empty = tree(&fixture, &[]);
    let with = tree(&fixture, &[entry("40000", b"policy", &empty)]);
    let added = commit(&fixture, &with, Some(&first));
    let (valid, _) = changed(&fixture, &added);
    assert_eq!(valid, ["a.md", "docs/b.md", "policy"]);
    // The top directory itself is not a path.
    let nothing = commit(&fixture, &empty, None);
    assert_eq!(changed(&fixture, &nothing), (vec![], vec![]));
}

#[test]
fn only_commits_are_held_and_missing_history_is_damage() {
    let (fixture, first) = fixture();
    let source = fixture.source_path();
    let clone = opened(&fixture);
    let tree = fixture
        .git
        .run(&source, &["rev-parse", "main^{tree}"])
        .unwrap();
    let gone = CommitId::from_bytes([7; 20]);
    assert_eq!(clone.holds(&first), Ok(true));
    assert_eq!(clone.holds(&gone), Ok(false));
    assert_eq!(clone.holds(&CommitId::parse(&tree).unwrap()), Ok(false));
    let damaged = |result: Result<(), GitError>| {
        assert!(
            matches!(result, Err(GitError::Damaged { .. })),
            "{result:?}"
        );
    };
    let orphan = commit(&fixture, &tree, Some(&gone));
    let treeless = commit(&fixture, gone.as_str(), Some(&first));
    let clone = opened(&fixture);
    damaged(clone.commits(&[], &orphan).map(drop));
    damaged(
        clone
            .commits(std::slice::from_ref(&orphan), &first)
            .map(drop),
    );
    damaged(clone.first_parents(&orphan, &first).map(drop));
    damaged(clone.line(&orphan, None).map(drop));
    damaged(clone.changed_paths(&gone).map(drop));
    damaged(clone.changed_paths(&orphan).map(drop));
    damaged(clone.changed_paths(&treeless).map(drop));
    damaged(clone.changed_files(&treeless, Some(&first), &[]).map(drop));
    damaged(clone.changed_files(&first, Some(&treeless), &[]).map(drop));
}

#[test]
fn objects_that_cannot_be_read_are_damage() {
    let (fixture, first) = fixture();
    let source = fixture.source_path();
    let store = |kind: &str, content: &[u8]| fixture.git.store(&source, kind, content).unwrap();
    let damaged = |result: Result<(), GitError>| {
        assert!(
            matches!(result, Err(GitError::Damaged { .. })),
            "{result:?}"
        );
    };
    let broken_tree = store("tree", b"not a tree");
    let bad = commit(&fixture, &broken_tree, Some(&first));
    let next = commit(&fixture, &tree(&fixture, &[]), Some(&bad));
    let broken = CommitId::parse(&store("commit", b"not a commit")).unwrap();
    // A commit whose object file is not an object at all.
    let unreadable = commit(&fixture, &broken_tree, None);
    let (directory, file) = unreadable.as_str().split_at(2);
    let object = source.join(".git/objects").join(directory).join(file);
    fs::remove_file(&object).unwrap();
    fs::write(&object, "garbage").unwrap();
    let clone = opened(&fixture);
    damaged(clone.changed_paths(&bad).map(drop));
    damaged(clone.changed_paths(&next).map(drop));
    damaged(clone.changed_paths(&broken).map(drop));
    damaged(clone.changed_files(&bad, Some(&first), &[]).map(drop));
    damaged(clone.changed_files(&first, Some(&bad), &[]).map(drop));
    damaged(clone.line(&broken, None).map(drop));
    damaged(clone.commits(&[], &broken).map(drop));
    damaged(clone.holds(&unreadable).map(drop));
}

#[test]
fn the_record_round_trips_and_is_replaced_whole() {
    let (fixture, first) = fixture();
    let clone = opened(&fixture);
    let file = fixture.source_path().join(".git/whisper/verified");
    assert_eq!(clone.verified(), Ok(VerifiedRecord::default()));
    let record = VerifiedRecord::default()
        .with(branch("main"), first.clone())
        .with(branch("release/1"), CommitId::from_bytes([7; 20]));
    clone.record_verified(&record).unwrap();
    assert_eq!(clone.verified(), Ok(record.clone()));
    assert_eq!(opened(&fixture).verified(), Ok(record.clone()));
    // A write that did not finish leaves the old record.
    fs::write(file.with_extension("new"), "main 12").unwrap();
    assert_eq!(clone.verified(), Ok(record));
    let smaller = VerifiedRecord::default().with(branch("main"), first);
    clone.record_verified(&smaller).unwrap();
    assert_eq!(clone.verified(), Ok(smaller));
    assert!(!file.with_extension("new").exists());
    for damage in [
        "main",
        "main 12",
        "-x 0707070707070707070707070707070707070707",
    ] {
        fs::write(&file, damage).unwrap();
        assert!(
            matches!(clone.verified(), Err(GitError::Damaged { .. })),
            "{damage}"
        );
    }
}

#[test]
fn a_record_that_cannot_be_read_or_written_is_reported() {
    let (fixture, _) = fixture();
    let clone = opened(&fixture);
    let directory = fixture.source_path().join(".git/whisper");
    fs::create_dir_all(directory.join("verified/inside")).unwrap();
    assert!(matches!(clone.verified(), Err(GitError::Io { .. })));
    let record = VerifiedRecord::default();
    assert!(matches!(
        clone.record_verified(&record),
        Err(GitError::Io { .. })
    ));
    fs::remove_dir_all(&directory).unwrap();
    fs::write(&directory, "a file").unwrap();
    assert!(matches!(
        clone.record_verified(&record),
        Err(GitError::Io { .. })
    ));
}

/// The changes from `before` to `after` anywhere, as `<path>:<was there><is there>`.
fn files(fixture: &GitFixture, before: &CommitId, after: &CommitId) -> Vec<String> {
    opened(fixture)
        .changed_files(after, Some(before), &[RepositoryPath::root()])
        .unwrap()
        .into_iter()
        .map(|FileChange { path, was, is }| {
            format!(
                "{path}:{}{}",
                u8::from(was.is_some()),
                u8::from(is.is_some())
            )
        })
        .collect()
}

#[test]
fn changed_files_are_those_a_site_may_have() {
    let (fixture, first) = fixture();
    let blob = fixture
        .git
        .run(&fixture.source_path(), &["rev-parse", "main:a.md"])
        .unwrap();
    let file = |name: &[u8]| entry("100644", name, &blob);
    let docs = tree(&fixture, &[file(b"c.md"), file(b"\xff"), file(b".git")]);
    let entries = [
        // A file in place of a folder, and a folder in place of a file.
        entry("40000", b"a.md", &docs),
        file(b"docs"),
        entry("160000", b"other", first.as_str()),
    ];
    let next = commit(&fixture, &tree(&fixture, &entries), Some(&first));
    assert_eq!(
        files(&fixture, &first, &next),
        ["a.md:10", "a.md/c.md:01", "docs:01", "docs/b.md:10"]
    );
    assert_eq!(
        files(&fixture, &next, &first),
        ["a.md:01", "a.md/c.md:10", "docs:10", "docs/b.md:01"]
    );
}

#[test]
fn a_file_s_bytes_are_read_by_id() {
    let (fixture, first) = fixture();
    let clone = opened(&fixture);
    let changes = clone
        .changed_files(&first, None, &[RepositoryPath::new("a.md").unwrap()])
        .unwrap();
    let [change] = changes.as_slice() else {
        panic!("{changes:?}");
    };
    let blob = change.is.as_ref().unwrap();
    assert_eq!(clone.read_blob(blob, 1), Ok(b"a".to_vec()));
    assert_eq!(
        clone.read_blob(blob, 0),
        Err(TreeReadError::TooLarge { size: 1 })
    );
    assert!(matches!(
        clone.read_blob(&BlobId::from_bytes([7; 20]), 1),
        Err(TreeReadError::Git(GitError::Damaged { .. }))
    ));
}

#[test]
fn a_shallow_clone_has_no_line() {
    let (fixture, _) = fixture();
    let _ = fixture
        .commit(&branch("main"), &[("a.md", b"again")])
        .unwrap();
    let scratch = fixture.scratch.path();
    let address = format!("file://{}", fixture.source_path().display()).replace('\\', "/");
    fixture
        .git
        .run(
            scratch,
            &["clone", "--quiet", "--depth", "1", &address, "shallow"],
        )
        .unwrap();
    let clone = fixture
        .repositories
        .open(&scratch.join("shallow"))
        .unwrap()
        .unwrap();
    let tip = clone.head(&branch("main")).unwrap().unwrap();
    assert!(matches!(
        clone.line(&tip, None),
        Err(GitError::Damaged { .. })
    ));
}
