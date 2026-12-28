//! Checking every installed package: what is loaded, what is refused, and what is no package
//! (specs/020-extension-packages research R8, R13, R14).

use std::path::{Path, PathBuf};

use application::configuration::{ProblemCode, ReadError};
use application::extensions::{
    CheckPorts, CommitPackages, Entries, InstalledExtensions, PackageFiles, RefusedPackage, Trust,
    check_installed,
};
use application::repository::SiteRepositories;
use domain::configuration::{BranchName, RepositorySource};
use domain::extension::ModuleLimits;
use domain::policy::PolicySet;
use testkit::fakes::{FakeCredentials, FakePackageFiles, FakeRepositories};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, all, policy, signed};

const TOP: &str = "/site/extensions";

/// A folder `extensions` with each of `packages` at its place.
fn installed(packages: &[(&str, Package)]) -> FakePackageFiles {
    packages
        .iter()
        .fold(FakePackageFiles::default(), |files, (place, package)| {
            package.add_to(files, &Path::new(TOP).join(place))
        })
}

fn plugin(id: &str) -> Package {
    signed(Package::plugin(id, "1.0.0"))
}

fn check(shop: &Shop, publishers: Option<&PolicySet>) -> InstalledExtensions {
    check_installed(&shop.ports(), Path::new(TOP), publishers)
}

fn acme() -> PolicySet {
    policy(&[("acme", &[1])])
}

/// The ids of what is loaded.
fn loaded(found: &InstalledExtensions) -> Vec<String> {
    let ids = found.loaded.iter();
    ids.map(|package| package.manifest().id().to_string())
        .collect()
}

/// The places and reasons of what is refused.
fn refused(found: &InstalledExtensions) -> Vec<(&str, ProblemCode)> {
    let refused = found.refused.iter();
    refused
        .map(|package| (package.place.as_str(), package.reason))
        .collect()
}

#[test]
fn a_site_without_extensions_has_none() {
    for files in [
        FakePackageFiles::default(),
        FakePackageFiles::default().with_folder(Path::new(TOP)),
        FakePackageFiles::default()
            .with_file(&Path::new(TOP).join(".gitattributes"), "* -text\n")
            .with_file(&Path::new(TOP).join(".gitignore"), "!*\n"),
    ] {
        let found = check(&Shop::new(files), Some(&acme()));
        assert_eq!(found, InstalledExtensions::default());
    }
}

#[test]
fn good_packages_are_loaded_in_order_and_bad_ones_are_refused() {
    let shop = Shop::new(installed(&[
        ("acme/b", plugin("acme/b")),
        ("acme/a", plugin("acme/a")),
        ("acme/c", plugin("acme/c").with("module.wasm", b"changed")),
        ("acme/d", plugin("acme/e")),
        ("other/a", plugin("other/a")),
        ("acme/con", plugin("acme/a")),
        ("Acme/a", plugin("acme/a")),
    ]));
    let found = check(&shop, Some(&acme()));
    assert_eq!(loaded(&found), ["acme/a", "acme/b"]);
    assert!(
        found
            .loaded
            .iter()
            .all(|package| package.trust() == Trust::Trusted)
    );
    assert_eq!(
        refused(&found),
        [
            ("extensions/Acme/a", ProblemCode::WrongPlace),
            ("extensions/acme/c", ProblemCode::ChangedFile),
            ("extensions/acme/con", ProblemCode::WrongPlace),
            ("extensions/acme/d", ProblemCode::WrongPlace),
            ("extensions/other/a", ProblemCode::UnknownPublisher),
        ]
    );
    let messages: Vec<&str> = found.refused.iter().map(RefusedPackage::message).collect();
    assert!(messages[1].contains("changed after"), "{messages:?}");
    assert!(messages[0].contains("no extension can be"), "{messages:?}");
    assert_eq!(check(&shop, None).refused.len(), 4, "without a policy");
}

#[test]
fn what_is_no_package_is_refused_by_name() {
    let top = Path::new(TOP);
    let files = installed(&[("acme/a", plugin("acme/a"))])
        .with_file(&top.join("README.md"), "")
        .with_file(&top.join("acme/note\u{7}"), "")
        .with_link(&top.join("acme/z"))
        .with_unreadable(&top.join("locked"), "no")
        .with_other(&top.join("pipe"))
        .with_link(&top.join(".gitignore"));
    let found = check(&Shop::new(files), Some(&acme()));
    assert_eq!(loaded(&found), ["acme/a"]);
    assert_eq!(refused(&found), [("extensions", ProblemCode::IsLink)]);
    let mut seen: Vec<(String, ProblemCode)> = all(&found.refused[0].problems)
        .iter()
        .map(|problem| {
            let name = problem.file.strip_prefix(top).unwrap().to_string_lossy();
            (name.replace('\\', "/"), problem.code)
        })
        .collect();
    seen.sort_unstable();
    let name = |name: &str, code| (name.to_owned(), code);
    assert_eq!(
        seen,
        [
            name(".gitignore", ProblemCode::IsLink),
            name("README.md", ProblemCode::UnexpectedFile),
            name("acme/note/u{7}", ProblemCode::UnexpectedFile),
            name("acme/z", ProblemCode::IsLink),
            name("locked", ProblemCode::Unreadable),
            name("pipe", ProblemCode::UnexpectedFile),
        ]
    );
}

/// Files of which one folder cannot be read any more once it was found.
struct Shut<'a>(&'a FakePackageFiles, PathBuf);

impl PackageFiles for Shut<'_> {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        if root == self.1 {
            return Err(ReadError::Unreadable {
                reason: "it is locked".to_owned(),
            });
        }
        self.0.entries(root, most)
    }
    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.0.read(path, limit)
    }
}

#[test]
fn a_package_whose_folder_cannot_be_read_any_more_is_refused() {
    let shop = Shop::new(installed(&[
        ("acme/a", plugin("acme/a")),
        ("acme/b", plugin("acme/b")),
    ]));
    let ports = shop.ports();
    let shut = Shut(&shop.files, Path::new(TOP).join("acme/b"));
    let ports = CheckPorts {
        files: &shut,
        documents: ports.documents,
        verifier: ports.verifier,
        modules: ports.modules,
        metrics: ports.metrics,
        templates: ports.templates,
        settings: None,
    };
    let found = check_installed(&ports, Path::new(TOP), Some(&acme()));
    assert_eq!(loaded(&found), ["acme/a"]);
    assert_eq!(
        refused(&found),
        [("extensions/acme/b", ProblemCode::Unreadable)]
    );
    let message = found.refused[0].message();
    assert!(message.contains("it is locked"), "{message}");
}

#[test]
fn very_many_strangers_are_counted() {
    let files = |count: u32| {
        (0..count).fold(FakePackageFiles::default(), |files, index| {
            files.with_file(&Path::new(TOP).join(format!("f{index:03}")), "")
        })
    };
    let problems = |count| {
        let found = check(&Shop::new(files(count)), None);
        let problems = &found.refused[0].problems;
        (
            problems.total(),
            all(problems).last().unwrap().message.clone(),
        )
    };
    let (few, many) = (problems(50), problems(60));
    assert_eq!(few.0, 50);
    assert_eq!(many.0, 51);
    assert!(many.1.contains("belong"), "{}", many.1);
    let found = check(&Shop::new(files(60)), None);
    let text = format!("{:?}", found.refused[0].problems);
    assert!(text.contains("10 more entries"), "{text}");
}

#[test]
fn a_folder_of_extensions_that_is_none_loads_nothing() {
    let top = Path::new(TOP);
    for (files, words) in [
        (FakePackageFiles::default().with_link(top), "link"),
        (
            FakePackageFiles::default().with_file(top, ""),
            "not a folder",
        ),
    ] {
        let found = check(&Shop::new(files), None);
        assert_eq!(refused(&found), [("extensions", ProblemCode::Unreadable)]);
        assert!(found.refused[0].message().contains(words));
    }
}

#[test]
fn a_folder_with_too_much_in_it_loads_nothing() {
    let plugin = installed(&[("acme/a", plugin("acme/a"))]);
    let many = (0..100_000).fold(plugin, |files, index| {
        files.with_file(&Path::new(TOP).join(format!("x/{index}")), "")
    });
    let shop = Shop::new(many);
    let found = check(&shop, None);
    assert_eq!(refused(&found), [("extensions", ProblemCode::TooManyFiles)]);
    assert_eq!(shop.files.reads(), []);
}

#[test]
fn modules_are_checked_in_portions() {
    let with = |id: &str, size: usize| {
        let package = Package::plugin(id, "1.0.0");
        signed(package.with("module.wasm", &modules::ordinary(size)))
    };
    let (mega, portion) = (1 << 20, ModuleLimits::TOGETHER);
    let shop = Shop::new(installed(&[
        ("acme/a", with("acme/a", mega)),
        ("acme/b", with("acme/b", mega)),
        ("acme/c", with("acme/c", mega)),
        ("acme/d", with("acme/d", mega)),
        ("acme/e", with("acme/e", 2 * portion)),
        ("acme/f", with("acme/f", 0)),
        ("acme/g", plugin("acme/g").without("module.wasm")),
    ]));
    let found = check(&shop, Some(&acme()));
    assert_eq!(found.loaded.len(), 6);
    let calls = shop.modules.calls();
    let counts: Vec<usize> = calls.iter().map(Vec::len).collect();
    assert_eq!(counts, [3, 1, 1, 1]);
    let sizes = calls.iter().map(|call| call.iter().sum::<usize>());
    assert!(
        calls
            .iter()
            .zip(sizes)
            .all(|(call, size)| call.len() == 1 || size <= portion)
    );
}

#[test]
fn the_result_is_the_same_from_a_commit() {
    let packages = [
        ("acme/a", plugin("acme/a")),
        ("acme/b", plugin("acme/b").with("assets/x", b"")),
    ];
    let contents: Vec<(String, Vec<u8>)> = packages
        .iter()
        .flat_map(|(place, package)| {
            let files = package.files().iter();
            files.map(move |(path, bytes)| (format!("extensions/{place}/{path}"), bytes.clone()))
        })
        .collect();
    let contents: Vec<(&str, &[u8])> = contents
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let commit = repositories
        .remote(&source)
        .commit(&BranchName::new("main").unwrap(), &contents);
    let credentials = FakeCredentials::default();
    let clone = repositories
        .clone_from(&source, Path::new("/clone"), &commit, &credentials)
        .unwrap();
    let shop = Shop::new(installed(&packages));
    let ports = shop.ports();
    let ports = application::extensions::CheckPorts {
        files: &CommitPackages::new(&clone, commit),
        documents: ports.documents,
        verifier: ports.verifier,
        modules: ports.modules,
        metrics: ports.metrics,
        templates: ports.templates,
        settings: None,
    };
    let committed = check_installed(&ports, Path::new("extensions"), Some(&acme()));
    let folder = check(&shop, Some(&acme()));
    assert_eq!(committed.loaded, folder.loaded);
    assert_eq!(refused(&committed), refused(&folder));
}
