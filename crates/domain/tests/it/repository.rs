//! Contract tests for `domain::repository` (specs/007-git-repository-access/contracts/library-api.md;
//! data-model.md "Domain").

use domain::configuration::{BranchName, EnvironmentName, InvalidValue};
use domain::repository::{
    BlobId, BranchUpdate, CheckedOut, CommitId, EntryKind, EnvironmentHead, IntegrityProblem,
    IntegrityReport, LineCommit, ObjectId, ObjectKind, PullOutcome, Refusal, RefusalReason,
    RepositoryPath, TreeEntry, UncommittedChange, UpdateStatus, WorkingCopyUpdate,
};

type TestResult = Result<(), InvalidValue>;

const A: &str = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b";
const B: &str = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432";

fn commit(hex: &str) -> Result<CommitId, InvalidValue> {
    CommitId::parse(hex)
}

fn environment(name: &str) -> Result<EnvironmentName, InvalidValue> {
    EnvironmentName::new(name)
}

fn branch(name: &str) -> Result<BranchName, InvalidValue> {
    BranchName::new(name)
}

#[test]
fn object_and_commit_ids_are_forty_lowercase_hexadecimal_characters() -> TestResult {
    let id = commit(A)?;
    assert_eq!(id.as_str(), A);
    assert_eq!(id.to_string(), A);
    assert_eq!(id.short(), &A[..12]);
    assert_eq!(id.object().as_str(), A);
    assert_eq!(ObjectId::parse(B)?.short(), &B[..12]);
    assert_eq!(ObjectId::parse(B)?.to_string(), B);
    let bytes = *id.as_bytes();
    assert_eq!(bytes[..3], [0x1a, 0x2b, 0x3c]);
    assert_eq!(CommitId::from_bytes(bytes), id);
    assert_eq!(ObjectId::from_bytes(bytes), *id.object());
    assert_eq!(ObjectId::from_bytes([0x0f; 20]).as_str(), "0f".repeat(20));
    for bad in [
        "",
        &A[..39],
        &format!("{A}0"),
        &A.to_uppercase(),
        "g123456789012345678901234567890123456789",
        " 1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0",
    ] {
        assert_eq!(CommitId::parse(bad), Err(InvalidValue::ObjectId), "{bad:?}");
        assert_eq!(ObjectId::parse(bad), Err(InvalidValue::ObjectId), "{bad:?}");
    }
    assert!(
        InvalidValue::ObjectId
            .to_string()
            .contains("40 lowercase hexadecimal")
    );
    Ok(())
}

#[test]
fn object_kinds_have_names() {
    let names: Vec<&str> = [
        ObjectKind::Commit,
        ObjectKind::Tree,
        ObjectKind::Blob,
        ObjectKind::Tag,
    ]
    .iter()
    .map(|kind| kind.as_str())
    .collect();
    assert_eq!(names, ["commit", "tree", "blob", "tag"]);
    assert_eq!(ObjectKind::Tree.to_string(), "tree");
}

#[test]
fn repository_paths_accept_plain_relative_paths() -> TestResult {
    for good in [
        "site.toml",
        "content/posts/hello world.md",
        "a/b/c/d",
        ".gitignore",
        ".github/workflows/ci.yml",
        "gité/ünïcode.md",
        "..hidden",
        "a..b",
        &"a".repeat(4096),
    ] {
        let path = RepositoryPath::new(good)?;
        assert_eq!(path.as_str(), good);
        assert_eq!(path.to_string(), good);
        assert!(!path.is_root());
    }
    let path = RepositoryPath::new("content/posts/hello.md")?;
    assert_eq!(
        path.components().collect::<Vec<_>>(),
        ["content", "posts", "hello.md"]
    );
    assert_eq!(path.name(), Some("hello.md"));
    Ok(())
}

#[test]
fn repository_paths_refuse_everything_else_naming_the_rule() {
    let cases: [(&str, &str); 22] = [
        ("", "must not be empty"),
        ("/etc/passwd", "relative"),
        ("a//b", "empty component"),
        ("a/", "empty component"),
        ("/", "relative"),
        (".", "`.` or `..`"),
        ("..", "`.` or `..`"),
        ("a/../b", "`.` or `..`"),
        ("a/./b", "`.` or `..`"),
        ("a\\b", "`\\`"),
        ("a\0b", "NUL"),
        ("c:/windows", "`:`"),
        ("a:b", "`:`"),
        (".git", "`.git`"),
        ("a/.GIT/config", "`.git`"),
        ("a/.Git", "`.git`"),
        ("git~1/config", "`.git`"),
        ("a/.git./x", "ends with"),
        ("name ", "ends with"),
        ("dir./x", "ends with"),
        ("a\nb", "control"),
        ("a\u{7f}b", "control"),
    ];
    for (bad, rule) in cases {
        let error = RepositoryPath::new(bad).map(|path| path.as_str().to_owned());
        match error {
            Err(InvalidValue::RepositoryPath { reason }) => {
                assert!(reason.contains(rule), "{bad:?}: {reason}");
            }
            Err(InvalidValue::Empty) => assert_eq!(bad, "", "{bad:?}"),
            other => panic!("{bad:?} gave {other:?}"),
        }
    }
    let long = "a".repeat(4097);
    assert_eq!(
        RepositoryPath::new(long).map(|path| path.as_str().len()),
        Err(InvalidValue::TooLong {
            max: 4096,
            found: 4097
        })
    );
}

#[test]
fn the_root_path_joins_to_its_entries() -> TestResult {
    let root = RepositoryPath::root();
    assert!(root.is_root());
    assert_eq!(root.as_str(), "");
    assert_eq!(root.components().count(), 0);
    assert_eq!(root.name(), None);
    let content = root.join("content")?;
    assert_eq!(content.as_str(), "content");
    let post = content.join("post.md")?;
    assert_eq!(post.as_str(), "content/post.md");
    assert!(matches!(
        content.join(".."),
        Err(InvalidValue::RepositoryPath { .. })
    ));
    assert!(matches!(
        content.join("a/b"),
        Err(InvalidValue::RepositoryPath { .. })
    ));
    assert_eq!(root.join(""), Err(InvalidValue::Empty));
    let reason = RepositoryPath::new("..").map(|_| ());
    assert!(
        reason
            .err()
            .is_some_and(|error| error.to_string().contains("`..`"))
    );
    Ok(())
}

#[test]
fn entry_kinds_and_tree_entries() {
    let kinds = [
        EntryKind::File,
        EntryKind::ExecutableFile,
        EntryKind::Directory,
        EntryKind::Link,
        EntryKind::Submodule,
    ];
    let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(
        names,
        ["file", "executable file", "directory", "link", "submodule"]
    );
    assert_eq!(EntryKind::Link.to_string(), "link");
    let entry = TreeEntry {
        name: "post.md".to_owned(),
        kind: EntryKind::File,
    };
    assert_eq!(entry.clone(), entry);
}

#[test]
fn update_statuses_name_their_commits() -> TestResult {
    let (a, b) = (commit(A)?, commit(B)?);
    let cases = [
        (
            UpdateStatus::Current(a.clone()),
            "current",
            Some(&a),
            Some(&a),
            false,
        ),
        (
            UpdateStatus::Created(b.clone()),
            "created",
            None,
            Some(&b),
            true,
        ),
        (
            UpdateStatus::FastForward {
                from: a.clone(),
                to: b.clone(),
            },
            "fast_forward",
            Some(&a),
            Some(&b),
            true,
        ),
        (
            UpdateStatus::Restored {
                from: b.clone(),
                to: a.clone(),
            },
            "restored",
            Some(&b),
            Some(&a),
            true,
        ),
        (
            UpdateStatus::Refused {
                local: a.clone(),
                remote: b.clone(),
            },
            "refused",
            Some(&a),
            Some(&a),
            false,
        ),
        (
            UpdateStatus::Missing {
                local: Some(a.clone()),
            },
            "missing",
            Some(&a),
            Some(&a),
            false,
        ),
        (
            UpdateStatus::Missing { local: None },
            "missing",
            None,
            None,
            false,
        ),
    ];
    for (status, name, before, after, moves) in cases {
        assert_eq!(status.as_str(), name);
        assert_eq!(status.before(), before, "{name}");
        assert_eq!(status.after(), after, "{name}");
        assert_eq!(status.moves(), moves, "{name}");
    }
    Ok(())
}

#[test]
fn a_pull_outcome_is_clean_without_refused_or_missing_branches() -> TestResult {
    let update = |name: &str, status: UpdateStatus| -> Result<BranchUpdate, InvalidValue> {
        Ok(BranchUpdate {
            environment: environment(name)?,
            branch: branch(name)?,
            status,
            remote: None,
            verified: 0,
            refusal: None,
        })
    };
    let (a, b) = (commit(A)?, commit(B)?);
    let clean = PullOutcome {
        updates: vec![
            update("production", UpdateStatus::Current(a.clone()))?,
            update("staging", UpdateStatus::Created(b.clone()))?,
        ],
        working_copy: WorkingCopyUpdate::Unchanged,
    };
    assert!(clean.is_clean());
    assert_eq!(clean.refused().count(), 0);
    let refused = PullOutcome {
        updates: vec![
            update(
                "production",
                UpdateStatus::Refused {
                    local: a.clone(),
                    remote: b.clone(),
                },
            )?,
            update("staging", UpdateStatus::Missing { local: None })?,
        ],
        working_copy: WorkingCopyUpdate::Updated {
            from: None,
            to: b.clone(),
        },
    };
    assert!(!refused.is_clean());
    assert_eq!(
        refused
            .refused()
            .map(|u| u.environment.as_str())
            .collect::<Vec<_>>(),
        ["production"]
    );
    let missing_only = PullOutcome {
        updates: vec![update("staging", UpdateStatus::Missing { local: None })?],
        working_copy: WorkingCopyUpdate::Finished { to: a },
    };
    assert!(!missing_only.is_clean());
    let mut stopped = clean;
    assert!(stopped.unverified().next().is_none());
    let refusal = Refusal {
        commit: b,
        signer: None,
        key: None,
        reason: RefusalReason::Unsigned,
    };
    if let Some(update) = stopped.updates.first_mut() {
        update.refusal = Some(refusal.clone());
    }
    assert!(!stopped.is_clean());
    assert_eq!(stopped.unverified().collect::<Vec<_>>(), [&refusal]);
    assert_eq!(stopped.refused().count(), 0);
    Ok(())
}

#[test]
fn working_copy_updates_have_names() -> TestResult {
    let a = commit(A)?;
    let names: Vec<&str> = [
        WorkingCopyUpdate::Unchanged,
        WorkingCopyUpdate::Updated {
            from: None,
            to: a.clone(),
        },
        WorkingCopyUpdate::Finished { to: a },
    ]
    .iter()
    .map(WorkingCopyUpdate::as_str)
    .collect();
    assert_eq!(names, ["unchanged", "updated", "finished"]);
    Ok(())
}

#[test]
fn integrity_problems_name_their_kind_and_subject() -> TestResult {
    let problems = [
        (
            IntegrityProblem::MissingBranch {
                environment: environment("staging")?,
                branch: branch("staging")?,
            },
            "missing_branch",
            "missing branch: staging (environment staging)",
        ),
        (
            IntegrityProblem::MissingObject {
                environment: environment("production")?,
                object: ObjectId::parse(A)?,
                kind: ObjectKind::Blob,
            },
            "missing_object",
            "missing blob 1a2b3c4d5e6f in the history of environment production",
        ),
        (
            IntegrityProblem::DamagedObject {
                object: ObjectId::parse(B)?,
                reason: "its content does not match its id".to_owned(),
            },
            "damaged_object",
            "damaged object 9f8e7d6c5b4a: its content does not match its id",
        ),
        (
            IntegrityProblem::ChangedFile {
                path: "site.toml".to_owned(),
            },
            "changed_file",
            "changed file: site.toml",
        ),
        (
            IntegrityProblem::MissingFile {
                path: "content/a.md".to_owned(),
            },
            "missing_file",
            "missing file: content/a.md",
        ),
        (
            IntegrityProblem::UnfinishedUpdate { target: commit(A)? },
            "unfinished_update",
            "unfinished working-copy update to 1a2b3c4d5e6f; the next pull finishes it",
        ),
        (
            IntegrityProblem::UnverifiedBranch {
                environment: environment("staging")?,
                branch: branch("staging")?,
                commit: commit(A)?,
            },
            "unverified_branch",
            "unverified branch: staging at 1a2b3c4d5e6f (environment staging)",
        ),
    ];
    for (problem, kind, text) in problems {
        assert_eq!(problem.kind(), kind);
        assert_eq!(problem.to_string(), text);
    }
    Ok(())
}

#[test]
fn a_report_is_sound_without_problems() -> TestResult {
    let head = EnvironmentHead {
        environment: environment("production")?,
        branch: branch("main")?,
        commit: Some(commit(A)?),
    };
    let sound = IntegrityReport {
        heads: vec![head.clone()],
        checked_out: Some(CheckedOut {
            branch: branch("main")?,
            commit: commit(A)?,
        }),
        problems: Vec::new(),
    };
    assert!(sound.is_sound());
    let unsound = IntegrityReport {
        problems: vec![IntegrityProblem::ChangedFile {
            path: "site.toml".to_owned(),
        }],
        ..sound
    };
    assert!(!unsound.is_sound());
    assert_eq!(unsound.heads, [head]);
    Ok(())
}

#[test]
fn uncommitted_changes_sort_by_path_and_name_their_kind() {
    let mut changes = [
        UncommittedChange::Added {
            path: "content/posts/b.md".to_owned(),
        },
        UncommittedChange::Missing {
            path: "content/posts/a.md".to_owned(),
        },
        UncommittedChange::Changed {
            path: "content/posts/a.md".to_owned(),
        },
        UncommittedChange::Changed {
            path: "site.toml".to_owned(),
        },
    ];
    changes.sort();
    let shown: Vec<String> = changes.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "changed: content/posts/a.md",
            "missing: content/posts/a.md",
            "added: content/posts/b.md",
            "changed: site.toml",
        ]
    );
    assert_eq!(changes[0].path(), "content/posts/a.md");
    assert_eq!(
        changes
            .iter()
            .map(UncommittedChange::kind)
            .collect::<Vec<_>>(),
        ["changed", "missing", "added", "changed"]
    );
}

#[test]
fn blob_ids_are_object_ids_and_line_commits_have_a_date() -> TestResult {
    let bytes = *ObjectId::parse(A)?.as_bytes();
    assert_eq!(BlobId::from_bytes(bytes).as_bytes(), &bytes);
    assert_eq!(BlobId::from_bytes(bytes).to_string(), A);
    assert_ne!(BlobId::from_bytes(bytes), BlobId::from_bytes([0; 20]));
    for (seconds, expected) in [
        (0, "1970-01-01T00:00:00Z"),
        (-1, "1969-12-31T23:59:59Z"),
        (i64::MIN, "-009999-01-02T01:59:59Z"),
        (i64::MAX, "9999-12-30T22:00:00.999999999Z"),
    ] {
        let found = LineCommit::new(commit(A)?, seconds);
        assert_eq!(found.id, commit(A)?);
        assert_eq!(found.time.to_string(), expected);
    }
    Ok(())
}
