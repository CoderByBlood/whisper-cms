//! The working-copy writer of `GixRepositories` (research R6; FR-006, FR-007, FR-016).

use crate::objects;
use crate::support;

use std::fs;
use std::path::Path;

use adapter_git::GixRepositories;
use application::repository::{
    BranchMove, GitError, SiteRepositories, SiteRepository, WorkingFiles,
};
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
    let read = WorkingFiles::Read;
    let problems = clone.verify(&names.environments, None, read).unwrap();
    let problems = problems.problems;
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

/// A server and `whisper pull` can do this at the same time (specs/039-live-content-updates).
#[test]
fn two_programs_do_not_update_it_at_the_same_time() {
    let fixture = GitFixture::default();
    let texts: Vec<(String, Vec<u8>)> = (0..200)
        .map(|number| (format!("folder/{number}.md"), vec![b'a'; number]))
        .collect();
    let files: Vec<(&str, &[u8])> = { texts.iter() }
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    let _ = fixture.commit(&main(), &[("old.md", b"old\n")]).unwrap();
    let (_, _, after) = advanced(&fixture, &files);
    let path = fixture.destination("clone");
    let updates = std::thread::scope(|scope| {
        let update = || {
            let clone = fixture.repositories.open(&path).unwrap().unwrap();
            clone.update_working_copy().unwrap()
        };
        let all: Vec<_> = (0..4).map(|_| scope.spawn(update)).collect();
        let all = all.into_iter().map(|one| one.join().unwrap());
        all.collect::<Vec<_>>()
    });
    let did = |update: &WorkingCopyUpdate| matches!(update, WorkingCopyUpdate::Updated { to, .. } if *to == after);
    assert_eq!(
        updates.iter().filter(|update| did(update)).count(),
        1,
        "{updates:?}"
    );
    let rest = { updates.iter() }.filter(|update| **update == WorkingCopyUpdate::Unchanged);
    assert_eq!(rest.count(), 3, "{updates:?}");
    assert_eq!(status(&fixture, &path), "");
}

#[test]
fn what_keeps_others_away_can_fail() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("old.md", b"old\n")]).unwrap();
    let (clone, _, _) = advanced(&fixture, &[("new.md", b"new\n")]);
    let lock = fixture
        .destination("clone")
        .join(".git/whisper/checkout.lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    let error = clone.update_working_copy().unwrap_err();
    assert!(
        matches!(&error, GitError::Io { path, .. } if *path == lock),
        "{error:?}"
    );
}

/// Git writes the files and its index before it moves the branch, so a server that looks in between finds a branch that
/// is behind them (specs/039-live-content-updates FR-001).
#[test]
fn a_pull_by_git_that_is_not_finished_is_left_alone() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("a.md", b"one\n")]).unwrap();
    let (clone, _, _) = advanced(&fixture, &[("a.md", b"two\n")]);
    let _ = clone.update_working_copy().unwrap();
    let next = fixture.commit(&main(), &[("a.md", b"three\n")]).unwrap();
    let _ = clone
        .fetch(&fixture.source(), &[main()], &FakeCredentials::default())
        .unwrap();
    let path = fixture.destination("clone");
    let git = |arguments: &[&str]| fixture.git.run(&path, arguments).unwrap();
    git(&["update-index", "-q", "--refresh"]);
    git(&["read-tree", "-m", "-u", "HEAD", next.as_str()]);
    assert_eq!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Unchanged)
    );
    assert_eq!(fs::read(path.join("a.md")).unwrap(), b"three\n");
    git(&["update-ref", "refs/heads/main", next.as_str()]);
    assert_eq!(status(&fixture, &path), "");
    let clone = fixture.repositories.open(&path).unwrap().unwrap();
    assert!(clone.update_working_copy().is_ok());
    assert_eq!(status(&fixture, &path), "");
}

/// A branch that goes back to what the working copy had before somebody else changed it takes the working copy along.
#[test]
fn a_branch_that_is_moved_back_takes_the_working_copy_along() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("a.md", b"one\n")]).unwrap();
    let (clone, _, good) = advanced(&fixture, &[("a.md", b"two\n")]);
    let _ = clone.update_working_copy().unwrap();
    let bad = fixture.commit(&main(), &[("a.md", b"bad\n")]).unwrap();
    let _ = clone
        .fetch(&fixture.source(), &[main()], &FakeCredentials::default())
        .unwrap();
    let path = fixture.destination("clone");
    let _ = fixture
        .git
        .run(&path, &["reset", "--quiet", "--hard", bad.as_str()])
        .unwrap();
    clone
        .move_branches(&[BranchMove {
            branch: main(),
            from: Some(bad),
            to: good,
        }])
        .unwrap();
    assert!(clone.update_working_copy().is_ok());
    assert_eq!(fs::read(path.join("a.md")).unwrap(), b"two\n");
    assert_eq!(status(&fixture, &path), "");
}

/// What the index says about the size and the times of the file at `path`, as `git ls-files --debug` does.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn recorded(clone: &Path, path: &str) -> gix::index::entry::Stat {
    let index = gix::open(clone).unwrap().open_index().unwrap();
    index.entry_by_path(path.into()).unwrap().stat
}

/// Moves `clone` and its source to a commit that changes `files`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn advance(fixture: &GitFixture, clone: &adapter_git::GixRepository, files: &[(&str, &[u8])]) {
    let before = clone.head(&main()).unwrap();
    let to = fixture.commit(&main(), files).unwrap();
    let _ = clone
        .fetch(&fixture.source(), &[main()], &FakeCredentials::default())
        .unwrap();
    let branch = main();
    let from = before;
    clone
        .move_branches(&[BranchMove { branch, from, to }])
        .unwrap();
}

/// Writes the size and the times that the file at `path` has now into the index, which was written so many `seconds`
/// after the file changed.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn record_now(clone: &Path, path: &str, seconds: u64) {
    let mut index = gix::open(clone).unwrap().open_index().unwrap();
    let file = clone.join(path);
    let metadata = gix::index::fs::Metadata::from_path_no_follow(&file).unwrap();
    let stat = gix::index::entry::Stat::from_fs(&metadata).unwrap();
    let at = index.entry_index_by_path(path.into()).unwrap();
    index.entries_mut().get_mut(at).unwrap().stat = stat;
    let mut bytes = Vec::new();
    index
        .write_to(&mut bytes, gix::index::write::Options::default())
        .unwrap();
    fs::write(index.path(), bytes).unwrap();
    let changed = fs::metadata(&file).unwrap().modified().unwrap();
    let written = fs::File::options().write(true).open(index.path()).unwrap();
    written
        .set_modified(changed + std::time::Duration::from_secs(seconds))
        .unwrap();
}

/// specs/039-live-content-updates research R19: what an update found to be right is in the index, but not what it
/// wrote itself.
#[test]
fn an_update_records_the_files_that_it_found_unchanged() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("start.md", b"0")]).unwrap();
    let (clone, ..) = advanced(&fixture, &[("one.md", b"1"), ("two.md", b"2")]);
    let folder = fixture.destination("clone");
    clone.update_working_copy().expect("no update");
    let nothing = gix::index::entry::Stat::default();
    assert_eq!(recorded(&folder, "one.md"), nothing);
    advance(&fixture, &clone, &[("two.md", b"3")]);
    clone.update_working_copy().expect("no update");
    let one = recorded(&folder, "one.md");
    assert_eq!((one.size, recorded(&folder, "two.md")), (1, nothing));
    // A change by hand is found all the same, also one of the same size.
    fs::write(folder.join("one.md"), "x").expect("not written");
    advance(&fixture, &clone, &[("two.md", b"4")]);
    let paths = vec!["one.md".to_owned()];
    let refused = Err(GitError::WorkingCopyChanged { paths });
    assert_eq!(clone.update_working_copy(), refused);
}

/// A file that is as the index says is not read, unless it changed in the second in which the index was written. A
/// check for problems reads each.
#[test]
fn an_update_reads_the_files_that_may_have_changed() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("one.md", b"1")]).unwrap();
    let (clone, ..) = advanced(&fixture, &[("one.md", b"1"), ("two.md", b"2")]);
    let folder = fixture.destination("clone");
    clone.update_working_copy().expect("no update");
    fs::write(folder.join("one.md"), "x").expect("not written");
    advance(&fixture, &clone, &[("two.md", b"3")]);
    let path = "one.md".to_owned();
    record_now(&folder, &path, 0);
    let paths = vec![path.clone()];
    let refused = Err(GitError::WorkingCopyChanged { paths });
    assert_eq!(clone.update_working_copy(), refused);
    record_now(&folder, &path, 2);
    assert!(clone.update_working_copy().is_ok());
    let has_changed = |files| {
        let environments = Names::new().unwrap().environments;
        let report = clone.verify(&environments, None, files);
        let problems = report.expect("no answer").problems;
        problems.contains(&IntegrityProblem::ChangedFile { path: path.clone() })
    };
    assert!(has_changed(WorkingFiles::Read));
    // This one believes the record as an update does, but no longer than the file looks the same.
    record_now(&folder, &path, 2);
    assert!(!has_changed(WorkingFiles::AsRecorded));
    fs::write(folder.join("one.md"), "xy").expect("not written");
    assert!(has_changed(WorkingFiles::AsRecorded));
}

/// A file changed in the second in which it was recorded is found, as its times are compared to the nanosecond.
#[test]
fn a_change_in_the_same_second_is_found() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&main(), &[("one.md", b"1")]).unwrap();
    let (clone, ..) = advanced(&fixture, &[("one.md", b"1"), ("two.md", b"2")]);
    let folder = fixture.destination("clone");
    clone.update_working_copy().expect("no update");
    let path = folder.join("one.md");
    let set = |nanoseconds| {
        let file = fs::File::options().write(true).open(&path);
        let moment = std::time::Duration::new(1_800_000_000, nanoseconds);
        let set = file.and_then(|file| file.set_modified(std::time::UNIX_EPOCH + moment));
        set.expect("no time");
    };
    set(0);
    record_now(&folder, "one.md", 2);
    fs::write(&path, "x").expect("not written");
    set(500_000_000);
    advance(&fixture, &clone, &[("two.md", b"3")]);
    let paths = vec!["one.md".to_owned()];
    let refused = Err(GitError::WorkingCopyChanged { paths });
    assert_eq!(clone.update_working_copy(), refused);
}

/// A file that an update was to remove may be gone already, when it did not come to its end.
#[test]
fn a_file_that_is_gone_already_is_no_failure() {
    let fixture = GitFixture::default();
    let files: [(&str, &[u8]); 2] = [("gone.md", b"g"), ("keep.md", b"k")];
    let _ = fixture.commit(&main(), &files).unwrap();
    let git = &fixture.git;
    git.run(&fixture.source_path(), &["rm", "--quiet", "gone.md"])
        .unwrap();
    let (clone, ..) = advanced(&fixture, &[("keep.md", b"k2")]);
    let path = fixture.destination("clone");
    let stopped = GixRepositories::default().interrupted(0).open(&path);
    let stopped = stopped.unwrap().unwrap().update_working_copy();
    assert!(matches!(stopped, Err(GitError::Io { .. })), "{stopped:?}");
    assert!(!path.join("gone.md").exists());
    clone.update_working_copy().expect("no update");
    assert_eq!(fs::read(path.join("keep.md")).unwrap(), b"k2");
}
