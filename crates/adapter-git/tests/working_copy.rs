//! The working-copy writer of `GixRepositories` (research R6; FR-006, FR-007, FR-016).

#[path = "support/objects.rs"]
#[expect(dead_code, reason = "these tests do not make object files writable")]
mod objects;
mod support;

use std::fs;
use std::path::Path;

use adapter_git::GixRepositories;
use application::repository::{BranchMove, GitError, SiteRepositories, SiteRepository};
use domain::configuration::BranchName;
use domain::repository::{CommitId, IntegrityProblem, WorkingCopyUpdate};
use objects::{id, loose, unpack};
use support::GitFixture;
use testkit::conformance::repository::{Names, RepositoryFixture};
use testkit::fakes::FakeCredentials;

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn main() -> BranchName {
    BranchName::new("main").unwrap()
}

/// Clones the fixture's source, then moves the clone's `main` to the source's next commit,
/// made of `files`, and returns the clone and both commits.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn advanced(
    fixture: &GitFixture,
    files: &[(&str, &[u8])],
) -> (adapter_git::GixRepository, CommitId, CommitId) {
    let clone = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &fixture.destination("clone"),
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    let before = clone.head(&main()).unwrap().unwrap();
    let after = fixture.commit(&main(), files).unwrap();
    let _ = clone
        .fetch(&fixture.source(), &[main()], &FakeCredentials::default())
        .unwrap();
    clone
        .move_branches(&[BranchMove {
            branch: main(),
            from: Some(before.clone()),
            to: after.clone(),
        }])
        .unwrap();
    (clone, before, after)
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn status(fixture: &GitFixture, path: &Path) -> String {
    fixture.git.run(path, &["status", "--porcelain"]).unwrap()
}

#[test]
fn an_update_writes_new_and_changed_files_and_deletes_removed_ones() {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(
            &main(),
            &[
                ("keep.md", b"keep\n"),
                ("change.md", b"old\n"),
                ("gone/deep/x.md", b"x\n"),
            ],
        )
        .unwrap();
    fixture
        .git
        .run(&fixture.source_path(), &["rm", "--quiet", "-r", "gone"])
        .unwrap();
    let (clone, before, after) = advanced(
        &fixture,
        &[("change.md", b"new\n"), ("added/new.md", b"added\n")],
    );
    let path = fixture.destination("clone");
    assert_eq!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Updated {
            from: Some(before),
            to: after
        })
    );
    assert_eq!(fs::read(path.join("change.md")).unwrap(), b"new\n");
    assert_eq!(fs::read(path.join("added/new.md")).unwrap(), b"added\n");
    assert!(!path.join("gone").exists());
    assert_eq!(status(&fixture, &path), "");
    assert_eq!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Unchanged)
    );
}

#[test]
fn files_are_written_exactly_as_committed() {
    let fixture = GitFixture::default();
    let source = fixture.source_path();
    fs::write(
        source.join(".gitattributes"),
        "*.txt text eol=crlf\n*.bin filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:abc\nsize 3\n";
    let _ = fixture
        .commit(
            &main(),
            &[("lines.txt", b"one\ntwo\n"), ("large.bin", pointer)],
        )
        .unwrap();
    fs::write(source.join("run.sh"), "#!/bin/sh\n").unwrap();
    fixture.git.run(&source, &["add", "run.sh"]).unwrap();
    fixture
        .git
        .run(&source, &["update-index", "--chmod=+x", "run.sh"])
        .unwrap();
    fixture
        .git
        .run(&source, &["commit", "--quiet", "-m", "script"])
        .unwrap();
    let path = fixture.destination("clone");
    let _ = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    assert_eq!(fs::read(path.join("lines.txt")).unwrap(), b"one\ntwo\n");
    assert_eq!(fs::read(path.join("large.bin")).unwrap(), pointer);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |name: &str| fs::metadata(path.join(name)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("run.sh"), 0o755);
        assert_eq!(mode("lines.txt"), 0o644);
    }
}

#[test]
fn a_link_is_written_as_a_file_holding_its_target() {
    let fixture = GitFixture::default();
    let source = fixture.source_path();
    let _ = fixture.commit(&main(), &[("target.md", b"t\n")]).unwrap();
    let blob = fixture
        .git
        .command(&source)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"target.md")?;
            child.wait_with_output()
        })
        .unwrap();
    let blob = String::from_utf8(blob.stdout).unwrap();
    fixture
        .git
        .run(
            &source,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("120000,{},link.md", blob.trim()),
            ],
        )
        .unwrap();
    fixture
        .git
        .run(&source, &["commit", "--quiet", "-m", "link"])
        .unwrap();
    let path = fixture.destination("clone");
    let _ = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    let written = path.join("link.md");
    assert!(
        !fs::symlink_metadata(&written)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&written).unwrap(), b"target.md");
}

#[test]
fn changed_files_refuse_the_update_and_name_their_paths() {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(&main(), &[("a.md", b"a\n"), ("b.md", b"b\n")])
        .unwrap();
    let (clone, _, after) = advanced(&fixture, &[("a.md", b"a2\n")]);
    let path = fixture.destination("clone");
    fs::write(path.join("b.md"), "mine").unwrap();
    fs::remove_file(path.join("a.md")).unwrap();
    assert_eq!(
        clone.update_working_copy(),
        Err(GitError::WorkingCopyChanged {
            paths: vec!["a.md".to_owned(), "b.md".to_owned()]
        })
    );
    assert_eq!(fs::read(path.join("b.md")).unwrap(), b"mine");
    fs::write(path.join("b.md"), "b\n").unwrap();
    fs::write(path.join("a.md"), "a\n").unwrap();
    assert!(matches!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Updated { to, .. }) if to == after
    ));
}

#[test]
fn an_interrupted_update_is_reported_and_finished_by_the_next() {
    let fixture = GitFixture::with(GixRepositories::default().interrupted(1));
    let _ = fixture
        .commit(&main(), &[("a.md", b"a\n"), ("b.md", b"b\n")])
        .unwrap();
    let path = fixture.destination("clone");
    let first = fixture.repositories.clone_from(
        &fixture.source(),
        &path,
        &fixture.start(),
        &FakeCredentials::default(),
    );
    assert!(matches!(first, Err(GitError::Io { .. })));
    assert!(!path.exists());
    let fixture = GitFixture {
        repositories: GixRepositories::default(),
        ..fixture
    };
    let (clone, _, after) = advanced(&fixture, &[("a.md", b"a2\n"), ("b.md", b"b2\n")]);
    let interrupted = GixRepositories::default()
        .interrupted(1)
        .open(&path)
        .unwrap()
        .unwrap();
    assert!(matches!(
        interrupted.update_working_copy(),
        Err(GitError::Io { reason, .. }) if reason.contains("interrupted")
    ));
    let names = Names::new().unwrap();
    let problems = clone.verify(&names.environments, None).unwrap().problems;
    assert!(problems.contains(&IntegrityProblem::UnfinishedUpdate {
        target: after.clone()
    }));
    assert_eq!(clone.unfinished_update(), Ok(Some(after.clone())));
    assert_eq!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Finished { to: after })
    );
    assert_eq!(clone.unfinished_update(), Ok(None));
    assert_eq!(fs::read(path.join("b.md")).unwrap(), b"b2\n");
    assert_eq!(status(&fixture, &path), "");
}

#[test]
fn a_file_replaced_by_a_directory_and_back_is_written() {
    let fixture = GitFixture::default();
    let source = fixture.source_path();
    let _ = fixture.commit(&main(), &[("page", b"file\n")]).unwrap();
    fixture
        .git
        .run(&source, &["rm", "--quiet", "page"])
        .unwrap();
    let (clone, _, _) = advanced(&fixture, &[("page/index.md", b"dir\n")]);
    let path = fixture.destination("clone");
    clone.update_working_copy().unwrap();
    assert_eq!(fs::read(path.join("page/index.md")).unwrap(), b"dir\n");
    assert_eq!(status(&fixture, &path), "");
}

#[test]
fn a_directory_that_keeps_files_stays() {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(&main(), &[("docs/a.md", b"a\n"), ("docs/b.md", b"b\n")])
        .unwrap();
    fixture
        .git
        .run(&fixture.source_path(), &["rm", "--quiet", "docs/a.md"])
        .unwrap();
    let (clone, _, _) = advanced(&fixture, &[("c.md", b"c\n")]);
    let path = fixture.destination("clone");
    clone.update_working_copy().unwrap();
    assert!(!path.join("docs/a.md").exists());
    assert_eq!(fs::read(path.join("docs/b.md")).unwrap(), b"b\n");
}

#[test]
fn a_file_that_cannot_be_deleted_stops_the_update() {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(&main(), &[("gone.md", b"g\n"), ("keep.md", b"k\n")])
        .unwrap();
    fixture
        .git
        .run(&fixture.source_path(), &["rm", "--quiet", "gone.md"])
        .unwrap();
    let (clone, _, _) = advanced(&fixture, &[("keep.md", b"k2\n")]);
    let path = fixture.destination("clone");
    let interrupted = GixRepositories::default()
        .interrupted(0)
        .open(&path)
        .unwrap()
        .unwrap();
    assert!(matches!(
        interrupted.update_working_copy(),
        Err(GitError::Io { .. })
    ));
    assert!(
        !path.join("gone.md").exists(),
        "deletions come before writes"
    );
    fs::create_dir(path.join("gone.md")).unwrap();
    fs::write(path.join("gone.md/inside"), "x").unwrap();
    assert!(matches!(
        clone.update_working_copy(),
        Err(GitError::Io { path: failed, .. }) if failed.ends_with("gone.md")
    ));
}

#[test]
fn a_directory_in_the_way_of_a_file_goes_only_when_empty() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("keep.md", b"k\n")]).unwrap();
    let (clone, _, _) = advanced(&fixture, &[("new.md", b"new\n"), ("other.md", b"o\n")]);
    let path = fixture.destination("clone");
    fs::create_dir(path.join("new.md")).unwrap();
    fs::write(path.join("new.md/untracked.txt"), "mine").unwrap();
    assert!(matches!(
        clone.update_working_copy(),
        Err(GitError::Io { path: failed, .. }) if failed.ends_with("new.md")
    ));
    assert_eq!(
        fs::read(path.join("new.md/untracked.txt")).unwrap(),
        b"mine"
    );
    fs::remove_file(path.join("new.md/untracked.txt")).unwrap();
    assert!(matches!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Finished { .. })
    ));
    assert_eq!(fs::read(path.join("new.md")).unwrap(), b"new\n");
}

#[test]
fn a_damaged_index_or_missing_objects_stop_the_update() {
    for missing in ["", "^{commit}", "^{tree}", ":new.md"] {
        let fixture = GitFixture::default();
        let _ = fixture.commit(&main(), &[("keep.md", b"k\n")]).unwrap();
        let _ = advanced(&fixture, &[("new.md", b"new\n")]);
        let path = fixture.destination("clone");
        if missing.is_empty() {
            fs::write(path.join(".git/index"), "not an index").unwrap();
        } else {
            unpack(&fixture, &path);
            let object = id(&fixture, &path, &format!("main{missing}"));
            fs::remove_file(loose(&path, &object)).unwrap();
        }
        let clone = GixRepositories::default().open(&path).unwrap().unwrap();
        assert!(
            matches!(clone.update_working_copy(), Err(GitError::Damaged { .. })),
            "{missing}"
        );
    }
}
