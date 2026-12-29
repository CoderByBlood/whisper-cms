//! Placing extension packages in a working copy (specs/020-extension-packages research R11, R12).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::thread;

use adapter_git::{GixRepositories, GixRepository};
use application::configuration::RepositoryInitializer;
use application::extensions::{PackagePlace, PlaceError};
use application::repository::SiteRepositories;
use domain::extension::PackagePath;
use domain::repository::RepositoryPath;
use testkit::conformance::package_place::{Files, check};
use testkit::git::Git;
use testkit::packages::Package;

/// What an install keeps at the end of `extensions/.gitattributes`.
const ATTRIBUTES: &str = "* -text -ident -filter !eol !working-tree-encoding\n";
/// What it keeps at the end of `extensions/.gitignore`.
const IGNORE: &str = "!*\n.*\n!.gitattributes\n!.gitignore\n";

/// An empty site repository.
struct Site {
    scratch: tempfile::TempDir,
}

impl Site {
    fn new() -> Self {
        let site = Self {
            scratch: tempfile::tempdir().unwrap(),
        };
        GixRepositories::default().initialize(&site.top()).unwrap();
        site
    }

    fn top(&self) -> PathBuf {
        self.scratch.path().join("site")
    }

    fn extensions(&self) -> PathBuf {
        self.top().join("extensions")
    }

    /// The repository, opened with `repositories`.
    fn open(&self, repositories: &GixRepositories) -> GixRepository {
        let opened = repositories.open(&self.top()).unwrap();
        opened.unwrap()
    }

    fn repository(&self) -> GixRepository {
        self.open(&GixRepositories::default())
    }

    /// Everything in the working copy but `.git`, folders with a `/` at the end.
    fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        below(&self.top(), "")
    }
}

/// Everything below `folder` but `.git`, each with `prefix`.
fn below(folder: &Path, prefix: &str) -> BTreeMap<String, Vec<u8>> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter(|entry| entry.file_name() != ".git")
        .flat_map(|entry| {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                let mut inner = below(&entry.path(), &format!("{name}/"));
                inner.insert(format!("{name}/"), Vec::new());
                inner
            } else {
                let bytes = fs::read(entry.path()).unwrap_or_default();
                [(name, bytes)].into()
            }
        })
        .collect()
}

fn gallery() -> RepositoryPath {
    RepositoryPath::new("extensions/acme/gallery").unwrap()
}

/// The files at `at` in the working copy `top`, if there is a folder.
fn read(top: &Path, at: &RepositoryPath) -> Option<Files> {
    let folder = top.join(at.as_str());
    let files = below(&folder, "");
    let files = files.into_iter().filter(|(name, _)| !name.ends_with('/'));
    folder.is_dir().then(|| files.collect())
}

/// Places `package` as the gallery of `acme`.
fn place(repository: &GixRepository, package: &Package, replace: bool) -> Result<(), PlaceError> {
    let files = package
        .files()
        .iter()
        .map(|(path, bytes)| Ok((PackagePath::new(path).unwrap(), bytes.clone())));
    repository.place(&gallery(), files, replace)
}

fn old() -> Package {
    Package::plugin("acme/gallery", "1.0.0")
}

fn new() -> Package {
    Package::theme("acme/gallery", "2.0.0")
}

#[test]
fn the_working_copy_conforms() {
    let site = Site::new();
    let repository = site.repository();
    let top = site.top();
    assert_eq!(repository.recover(), Ok(false));
    assert!(!top.join(".git/whisper").exists(), "nothing was made");
    check(
        &repository,
        &gallery(),
        (old().files(), new().files()),
        |at| read(&top, at),
    )
    .unwrap();
    // Nothing else is in the working copy but the two files with rules.
    let other: Vec<String> = site
        .contents()
        .into_keys()
        .filter(|name| !name.starts_with("extensions/acme/gallery/"))
        .collect();
    assert_eq!(
        other,
        [
            "extensions/",
            "extensions/.gitattributes",
            "extensions/.gitignore",
            "extensions/acme/"
        ]
    );
}

#[test]
fn anything_that_is_there_is_in_the_way_and_gives_way_when_told() {
    let site = Site::new();
    let repository = site.repository();
    fs::create_dir_all(site.extensions().join("acme")).unwrap();
    let path = site.extensions().join("acme/gallery");
    fs::write(&path, "a file").unwrap();
    let refused = place(&repository, &new(), false);
    assert!(refused.is_err_and(|error| error.to_string().contains("already")));
    assert_eq!(fs::read(&path).unwrap(), b"a file");
    place(&repository, &new(), true).unwrap();
    assert_eq!(read(&site.top(), &gallery()).as_ref(), Some(new().files()));
    assert_eq!(repository.recover(), Ok(false));
}

#[test]
fn two_installs_at_once_are_kept_apart() {
    let site = Site::new();
    let (one, two) = (site.repository(), site.repository());
    let mut met = Vec::new();
    let path = PackagePath::new("module.wasm").unwrap();
    let files = std::iter::once_with(|| {
        let nothing = std::iter::empty();
        met.push(two.place(
            &RepositoryPath::new("extensions/a/b").ok().unwrap(),
            nothing,
            false,
        ));
        met.push(two.recover().map(drop));
        Some(Ok((path, b"x".to_vec())))
    });
    one.place(&gallery(), files.flatten(), false).unwrap();
    assert_eq!(met, [Err(PlaceError::Busy), Err(PlaceError::Busy)]);
    assert_eq!(two.recover(), Ok(false), "the first has ended");
}

#[test]
fn an_install_that_is_stopped_at_any_step_is_put_right() {
    for replace in [false, true] {
        for step in 1..=5 {
            let site = Site::new();
            if replace {
                place(&site.repository(), &old(), false).unwrap();
            }
            let interrupted = site.open(&GixRepositories::default().interrupted(step));
            let stopped = place(&interrupted, &new(), replace);
            // A first install has no package to take away, so it has no steps 3 and 4.
            assert_eq!(stopped.is_err(), replace || ![3, 4].contains(&step));
            let repository = site.repository();
            let now = read(&site.top(), &gallery());
            let waiting = replace && step == 4;
            let unfinished = repository.unfinished().unwrap();
            assert_eq!(unfinished, waiting.then(gallery));
            assert_eq!(now.is_none(), waiting || (!replace && step < 3));
            assert_eq!(repository.recover(), Ok(waiting), "step {step}");
            assert_eq!(repository.unfinished(), Ok(None));
            let kept = read(&site.top(), &gallery());
            let expected = match (step, replace) {
                (5, _) | (3..=4, false) => Some(new()),
                (_, true) => Some(old()),
                (_, false) => None,
            };
            assert_eq!(kept.as_ref(), expected.as_ref().map(Package::files));
            place(&repository, &new(), true).unwrap();
            assert_eq!(read(&site.top(), &gallery()).as_ref(), Some(new().files()));
        }
    }
}

#[test]
fn the_next_install_recovers_by_itself() {
    let site = Site::new();
    place(&site.repository(), &old(), false).unwrap();
    let interrupted = site.open(&GixRepositories::default().interrupted(4));
    assert!(place(&interrupted, &new(), true).is_err());
    // The publisher's folder may be gone as well, as Git removes empty folders.
    fs::remove_dir(site.extensions().join("acme")).unwrap();
    let other = RepositoryPath::new("extensions/zoo/other").unwrap();
    site.repository()
        .place(&other, std::iter::empty(), false)
        .unwrap();
    assert_eq!(read(&site.top(), &gallery()).as_ref(), Some(old().files()));
}

#[test]
fn a_record_that_names_no_place_loses_nothing() {
    let site = Site::new();
    place(&site.repository(), &old(), false).unwrap();
    let interrupted = site.open(&GixRepositories::default().interrupted(4));
    assert!(place(&interrupted, &new(), true).is_err());
    let folder = site.top().join(".git/whisper/install");
    fs::write(folder.join("record"), "").unwrap();
    let repository = site.repository();
    for error in [
        repository.recover().map(drop),
        repository.unfinished().map(drop),
    ] {
        let error = error.unwrap_err().to_string();
        assert!(error.contains("move"), "{error}");
    }
    assert!(folder.join("old/module.wasm").exists());
}

#[test]
fn a_failed_install_leaves_the_working_copy_as_it_was() {
    // A file where the publisher's folder belongs, which is found after the rules were written.
    let site = Site::new();
    fs::create_dir(site.extensions()).unwrap();
    fs::write(site.extensions().join("acme"), "in the way").unwrap();
    fs::write(site.extensions().join(".gitignore"), "mine").unwrap();
    let before = site.contents();
    let refused = place(&site.repository(), &new(), false);
    let error = refused.unwrap_err();
    assert!(matches!(error, PlaceError::Io { .. }), "{error}");
    assert_eq!(site.contents(), before);
}

#[test]
fn folders_that_a_failed_install_made_are_removed() {
    let site = Site::new();
    // A folder cannot be written as a file.
    let extensions = site.extensions();
    fs::create_dir_all(extensions.join(".gitignore")).unwrap();
    let before = site.contents();
    assert!(place(&site.repository(), &new(), false).is_err());
    assert_eq!(site.contents(), before);
    fs::remove_dir_all(&extensions).unwrap();
    fs::write(&extensions, "a file").unwrap();
    let before = site.contents();
    assert!(place(&site.repository(), &new(), false).is_err());
    assert_eq!(site.contents(), before);
}

#[test]
fn a_folder_that_an_install_made_goes_with_it() {
    let site = Site::new();
    // The folders above the place are not there, but for the first.
    let deep = RepositoryPath::new("extensions/acme/gallery/deep").unwrap();
    let placed = site.repository().place(&deep, std::iter::empty(), false);
    assert!(matches!(placed, Err(PlaceError::Io { .. })), "{placed:?}");
    assert_eq!(site.contents(), BTreeMap::new());
}

#[test]
fn what_is_in_the_way_of_the_preparation_is_named() {
    let site = Site::new();
    let whisper = site.top().join(".git/whisper");
    let _ = fs::remove_dir_all(&whisper);
    fs::write(&whisper, "in the way").unwrap();
    let placed = place(&site.repository(), &new(), false);
    assert!(matches!(placed, Err(PlaceError::Io { .. })), "{placed:?}");
    fs::remove_file(&whisper).unwrap();

    // A package waits whose record cannot be read, or whose place cannot be made.
    place(&site.repository(), &old(), false).unwrap();
    let interrupted = site.open(&GixRepositories::default().interrupted(4));
    assert!(place(&interrupted, &new(), true).is_err());
    let publisher = site.extensions().join("acme");
    fs::remove_dir(&publisher).unwrap();
    fs::write(&publisher, "in the way").unwrap();
    let repository = site.repository();
    let refused = [
        repository.recover().map(drop),
        place(&repository, &new(), true),
    ];
    assert!(refused.iter().all(Result::is_err), "{refused:?}");
    let record = whisper.join("install/record");
    let names = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    fs::create_dir(&record).unwrap();
    assert!(repository.unfinished().is_err());
    assert!(repository.recover().is_err());
    fs::remove_dir(&record).unwrap();
    fs::write(&record, names).unwrap();
    fs::remove_file(&publisher).unwrap();
    assert_eq!(repository.recover(), Ok(true));
    assert_eq!(read(&site.top(), &gallery()).as_ref(), Some(old().files()));
}

#[test]
fn nothing_is_written_through_a_link() {
    let outside = tempfile::tempdir().unwrap();
    for name in ["extensions", "extensions/acme", "extensions/.gitignore"] {
        let site = Site::new();
        let link = site.top().join(name);
        fs::create_dir_all(link.parent().ok_or("no parent").unwrap()).unwrap();
        if !symlink(outside.path(), &link) {
            return;
        }
        let before = site.contents();
        let refused = place(&site.repository(), &new(), false);
        let error = refused.unwrap_err().to_string();
        assert!(error.contains("link"), "{error}");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        assert_eq!(site.contents(), before, "{name}");
    }
}

/// Makes `link` a symbolic link to the folder `target`, if the platform lets the tests make one.
fn symlink(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.is_ok()
}

#[test]
fn the_rules_for_git_stay_at_the_end_of_their_files() {
    for (before, after) in [
        (None, ATTRIBUTES.to_owned()),
        (Some(String::new()), ATTRIBUTES.to_owned()),
        (Some(ATTRIBUTES.to_owned()), ATTRIBUTES.to_owned()),
        (
            Some(ATTRIBUTES.replace('\n', "\r\n\r\n")),
            ATTRIBUTES.replace('\n', "\r\n\r\n"),
        ),
        (
            Some("*.x text".to_owned()),
            format!("*.x text\n{ATTRIBUTES}"),
        ),
        (
            Some(format!("{ATTRIBUTES}* text\n")),
            format!("{ATTRIBUTES}* text\n{ATTRIBUTES}"),
        ),
    ] {
        let site = Site::new();
        fs::create_dir(site.extensions()).unwrap();
        let path = site.extensions().join(".gitattributes");
        if let Some(before) = &before {
            fs::write(&path, before).unwrap();
        }
        place(&site.repository(), &new(), false).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), after);
        let ignore = fs::read_to_string(site.extensions().join(".gitignore")).unwrap();
        assert_eq!(ignore, IGNORE);
    }
}

#[test]
fn git_adds_every_file_unchanged_whatever_its_settings() {
    let site = Site::new();
    let top = site.top();
    let git = Git::new(site.scratch.path()).unwrap();
    let ignore = site.scratch.path().join("ignore");
    fs::write(&ignore, "assets/\n*.sig\n*.wasm\n").unwrap();
    let ignore = ignore.to_string_lossy().replace('\\', "/");
    for (name, value) in [
        ("core.autocrlf", "true"),
        ("core.safecrlf", "false"),
        ("core.excludesFile", ignore.as_str()),
        ("filter.damage.clean", "tr a-z A-Z"),
    ] {
        git.run(&top, &["config", name, value]).unwrap();
    }
    fs::write(
        top.join(".gitattributes"),
        "* text eol=crlf ident filter=damage working-tree-encoding=UTF-16\n",
    )
    .unwrap();
    let package = new()
        .with("assets/id.txt", b"$Id$\r\nmixed\n")
        .with("files.sha256.sig", b"signature\n");
    place(&site.repository(), &package, false).unwrap();
    fs::write(site.extensions().join("acme/gallery/.DS_Store"), "").unwrap();
    git.run(&top, &["add", "extensions"]).unwrap();
    let listed = git
        .run(&top, &["ls-files", "--stage", "extensions"])
        .unwrap();
    let mut added = BTreeMap::new();
    for line in listed.lines() {
        let (head, path) = line.split_once('\t').ok_or("no path").unwrap();
        let blob = head.split(' ').nth(1).ok_or("no blob").unwrap();
        added.insert(path.to_owned(), blob.to_owned());
    }
    assert_eq!(added.len(), package.files().len() + 2);
    for (path, bytes) in package.files() {
        let source = site.scratch.path().join("plain");
        fs::write(&source, bytes).unwrap();
        let plain = git
            .run(
                site.scratch.path(),
                &["hash-object", "--no-filters", "plain"],
            )
            .unwrap();
        let blob = added.get(&format!("extensions/acme/gallery/{path}"));
        assert_eq!(blob.map(String::as_str), Some(plain.trim()), "{path}");
    }
}

/// A program that another thread starts has the lock too until it begins, which must not look like another install.
#[cfg(unix)]
#[test]
fn programs_that_start_meanwhile_do_not_look_like_an_install() {
    use std::os::unix::fs::MetadataExt as _;
    use std::os::unix::process::CommandExt as _;

    let site = Site::new();
    let user = fs::metadata(site.top()).unwrap().uid();
    let is_done = AtomicBool::new(false);
    let failed: Vec<_> = thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !is_done.load(Ordering::SeqCst) {
                    // To set the user, even to the same, the system has to make a copy of this process first.
                    let status = Command::new("true").uid(user).status();
                    assert!(status.unwrap().success());
                }
            });
        }
        let repository = site.repository();
        let placed = place(&repository, &new(), true);
        // Each has the lock, for a short time.
        let after = (0..5_000).map(|_| repository.recover().map(drop));
        let failed = { after.chain([placed]) }.filter_map(Result::err).collect();
        is_done.store(true, Ordering::SeqCst);
        failed
    });
    assert_eq!(failed, []);
}
