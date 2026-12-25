//! Listing and reading an environment's files from Git objects, never the working copy
//! (research R9; FR-012 to FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::objects;
use crate::support;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use adapter_git::GixRepository;
use application::repository::{SiteRepositories, SiteRepository, TreeReadError};
use domain::repository::{CommitId, EntryKind, RepositoryPath};
use objects::{id, loose, unpack, writable};
use support::GitFixture;
use testkit::conformance::repository::{Names, RepositoryFixture};
use testkit::fakes::FakeCredentials;

/// Deterministic bytes that do not compress.
fn noise(length: usize) -> Vec<u8> {
    let mut state: u32 = 0x9e37_79b9;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// Runs `git args` in `directory` with `input` on standard input, returning its output.
fn piped(fixture: &GitFixture, directory: &Path, args: &[&str], input: &str) -> String {
    let mut child = fixture
        .git
        .command(directory)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A clone whose `main` holds files of every kind and whose `staging` holds other content, and
/// a commit of the clone's own whose tree holds a subtree that does not decode. Returns the fixture, the
/// clone's path, and the commits of `main`, `staging`, and `broken`.
fn cloned() -> (GitFixture, PathBuf, [CommitId; 3]) {
    let fixture = GitFixture::default();
    let names = Names::new().unwrap();
    let source = fixture.source_path();
    let large = noise(64 * 1024);
    let first = fixture
        .commit(
            &names.main,
            &[
                ("site.toml", b"production\n"),
                ("content/post.md", b"post\n"),
                ("large.bin", &large),
            ],
        )
        .unwrap();
    let staging = fixture
        .commit(&names.staging, &[("site.toml", b"staging\n")])
        .unwrap();
    // An executable file, a link, and a submodule, added to `main`'s index without files.
    let git = |args: &[&str]| fixture.git.run(&source, args).unwrap();
    let target = piped(
        &fixture,
        &source,
        &["hash-object", "-w", "--stdin"],
        "site.toml",
    );
    git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100755,{target},run.sh"),
    ]);
    git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{target},link"),
    ]);
    git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{},module", first.as_str()),
    ]);
    git(&["commit", "--quiet", "-m", "special entries"]);
    let main = fixture.git.head(&source, "main").unwrap();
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
            &[names.staging],
            &FakeCredentials::default(),
        )
        .unwrap();
    // Fetching refuses a tree that does not decode, so the broken commit is made in the clone.
    let garbage = piped(
        &fixture,
        &path,
        &["hash-object", "--literally", "-w", "--stdin", "-t", "tree"],
        "not a tree",
    );
    let tree = piped(
        &fixture,
        &path,
        &["mktree"],
        &format!("040000 tree {garbage}\tbad\n"),
    );
    let broken = fixture
        .git
        .run(&path, &["commit-tree", &tree, "-m", "broken"])
        .unwrap();
    (
        fixture,
        path,
        [main, staging, CommitId::parse(&broken).unwrap()],
    )
}

/// The clone at `path`, opened afresh so no object is cached.
fn open(fixture: &GitFixture, path: &Path) -> GixRepository {
    fixture.repositories.open(path).unwrap().unwrap()
}

fn at(path: &str) -> RepositoryPath {
    if path.is_empty() {
        RepositoryPath::root()
    } else {
        RepositoryPath::new(path).unwrap()
    }
}

#[test]
fn each_branch_reads_its_own_files_whatever_the_working_copy_holds() {
    let (fixture, path, [main, staging, _]) = cloned();
    fs::write(path.join("site.toml"), "edited in the working copy\n").unwrap();
    fs::remove_file(path.join("content/post.md")).unwrap();
    let clone = open(&fixture, &path);
    assert_eq!(
        clone.read(&main, &at("site.toml"), 1024).unwrap(),
        b"production\n"
    );
    assert_eq!(
        clone.read(&staging, &at("site.toml"), 1024).unwrap(),
        b"staging\n"
    );
    assert_eq!(
        clone.read(&main, &at("content/post.md"), 1024).unwrap(),
        b"post\n"
    );
    assert_eq!(
        clone.read(&main, &at("run.sh"), 1024).unwrap(),
        b"site.toml"
    );
}

#[test]
fn a_listing_is_sorted_by_name_and_names_every_kind() {
    let (fixture, path, [main, _, _]) = cloned();
    let clone = open(&fixture, &path);
    let entries: Vec<(String, EntryKind)> = clone
        .list(&main, &at(""))
        .unwrap()
        .into_iter()
        .map(|entry| (entry.name, entry.kind))
        .collect();
    let expected = [
        ("content", EntryKind::Directory),
        ("large.bin", EntryKind::File),
        ("link", EntryKind::Link),
        ("module", EntryKind::Submodule),
        ("run.sh", EntryKind::ExecutableFile),
        ("site.toml", EntryKind::File),
    ];
    assert_eq!(
        entries,
        expected.map(|(name, kind)| (name.to_owned(), kind))
    );
    let inside: Vec<String> = clone
        .list(&main, &at("content"))
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(inside, ["post.md"]);
}

#[test]
fn what_is_not_a_file_or_not_a_directory_or_absent_is_refused() {
    let (fixture, path, [main, _, _]) = cloned();
    let clone = open(&fixture, &path);
    for (name, kind) in [
        ("content", EntryKind::Directory),
        ("link", EntryKind::Link),
        ("module", EntryKind::Submodule),
    ] {
        assert_eq!(
            clone.read(&main, &at(name), 1024),
            Err(TreeReadError::NotAFile(kind)),
            "{name}"
        );
    }
    for (name, kind) in [
        ("site.toml", EntryKind::File),
        ("link", EntryKind::Link),
        ("run.sh", EntryKind::ExecutableFile),
    ] {
        assert_eq!(
            clone.list(&main, &at(name)),
            Err(TreeReadError::NotADirectory(kind)),
            "{name}"
        );
    }
    for name in [
        "none.md",
        "content/none.md",
        "none/post.md",
        "site.toml/inside",
        "site.toml/inside/deeper",
    ] {
        assert_eq!(
            clone.read(&main, &at(name), 1024),
            Err(TreeReadError::NotFound),
            "{name}"
        );
    }
    assert_eq!(clone.list(&main, &at("none")), Err(TreeReadError::NotFound));
}

#[test]
fn a_file_over_the_limit_is_refused_from_its_header_alone() {
    let (fixture, path, [main, _, _]) = cloned();
    unpack(&fixture, &path);
    // Damage the blob after its header: reading it fails, but its size is still known.
    let file = loose(&path, &id(&fixture, &path, "main:large.bin"));
    writable(&file);
    let bytes = fs::read(&file).unwrap();
    fs::write(&file, bytes.get(..64).unwrap()).unwrap();
    let clone = open(&fixture, &path);
    assert_eq!(
        clone.read(&main, &at("large.bin"), 1000),
        Err(TreeReadError::TooLarge { size: 64 * 1024 })
    );
    assert!(matches!(
        clone.read(&main, &at("large.bin"), 1 << 20),
        Err(TreeReadError::Git(_))
    ));
}

#[test]
fn missing_or_undecodable_objects_are_failures_to_read() {
    let (fixture, path, [main, _, broken]) = cloned();
    let unknown = CommitId::parse("1234567890123456789012345678901234567890").unwrap();
    let clone = open(&fixture, &path);
    assert!(matches!(
        clone.list(&unknown, &at("")),
        Err(TreeReadError::Git(_))
    ));
    assert!(matches!(
        clone.list(&broken, &at("bad")),
        Err(TreeReadError::Git(_))
    ));
    for (commit, name) in [
        (&broken, "bad/inside"),
        (&broken, "bad/inside/deeper"),
        (&unknown, "site.toml"),
    ] {
        let found = clone.read(commit, &at(name), 1024);
        assert!(matches!(found, Err(TreeReadError::Git(_))), "{found:?}");
    }
    unpack(&fixture, &path);
    let content = id(&fixture, &path, "main:content");
    let site = id(&fixture, &path, "main:site.toml");
    fs::remove_file(loose(&path, &content)).unwrap();
    fs::remove_file(loose(&path, &site)).unwrap();
    let clone = open(&fixture, &path);
    assert!(matches!(
        clone.list(&main, &at("content")),
        Err(TreeReadError::Git(_))
    ));
    assert!(matches!(
        clone.read(&main, &at("content/post.md"), 1024),
        Err(TreeReadError::Git(_))
    ));
    assert!(matches!(
        clone.read(&main, &at("site.toml"), 1024),
        Err(TreeReadError::Git(_))
    ));
}

/// Without this, a site with 10,000 posts in one directory had its list read 10,000 times.
#[test]
fn a_directory_is_read_once_for_the_files_read_from_it_one_after_the_other() {
    let (fixture, path, [main, staging, _]) = cloned();
    unpack(&fixture, &path);
    let root = loose(&path, &id(&fixture, &path, "main^{tree}"));
    let clone = open(&fixture, &path);
    let site = |commit| clone.read(commit, &at("site.toml"), 1024);
    assert_eq!(site(&main).unwrap(), b"production\n");
    // Gone from the disk, so that only what was kept can answer.
    let bytes = fs::read(&root).unwrap();
    writable(&root);
    fs::remove_file(&root).unwrap();
    assert_eq!(site(&main).unwrap(), b"production\n");
    let run = clone.read(&main, &at("run.sh"), 1024).unwrap();
    assert_eq!(run, b"site.toml");
    for (name, refused) in [
        ("none.md", TreeReadError::NotFound),
        ("content", TreeReadError::NotAFile(EntryKind::Directory)),
    ] {
        assert_eq!(clone.read(&main, &at(name), 1024), Err(refused), "{name}");
    }
    // Another directory, and the same one of another commit, are never mistaken for it.
    assert_eq!(site(&staging).unwrap(), b"staging\n");
    assert!(matches!(site(&main), Err(TreeReadError::Git(_))));
    fs::write(&root, bytes).unwrap();
    assert_eq!(site(&main).unwrap(), b"production\n");
    let post = clone.read(&main, &at("content/post.md"), 1024).unwrap();
    assert_eq!(post, b"post\n");
    assert_eq!(site(&main).unwrap(), b"production\n");
}

#[test]
fn the_root_is_not_a_file() {
    let (fixture, path, [main, _, _]) = cloned();
    assert_eq!(
        open(&fixture, &path).read(&main, &RepositoryPath::root(), 1024),
        Err(TreeReadError::NotAFile(EntryKind::Directory))
    );
}

/// The objects that others are stored as differences from are kept for a while: neither those that
/// had to go nor those too long to keep may change what is read.
#[test]
fn files_that_a_pack_stores_as_differences_are_read_whole_however_many_there_are() {
    let (fixture, path, _) = cloned();
    let text = |index: usize, length: usize| {
        let mut text = noise(length);
        text.extend(format!("the end of {index}").bytes());
        text
    };
    let names = |index: usize| {
        (
            format!("content/{index}.md"),
            format!("content/{index}.bin"),
        )
    };
    for index in 0..90 {
        let (short, long) = names(index);
        fs::write(path.join(short), text(index, 100_000)).unwrap();
        if index < 3 {
            fs::write(path.join(long), text(index, 200_000)).unwrap();
        }
    }
    let git = |arguments: &[&str]| fixture.git.run(&path, arguments).unwrap();
    let _ = git(&["add", "content"]);
    let _ = git(&["commit", "--quiet", "--message", "many"]);
    let _ = git(&["repack", "-a", "-d", "-f", "--quiet"]);
    let commit = CommitId::parse(&id(&fixture, &path, "HEAD")).unwrap();
    let clone = open(&fixture, &path);
    for index in (0..90).chain(0..3) {
        let (short, long) = names(index);
        let read = |name: &str| clone.read(&commit, &at(name), 1_000_000).unwrap();
        assert!(read(&short) == text(index, 100_000), "{short}");
        assert!(index >= 3 || read(&long) == text(index, 200_000), "{long}");
    }
}
