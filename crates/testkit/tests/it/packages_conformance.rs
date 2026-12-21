//! The conformance suites of the ports of extension packages against the fakes, and against
//! implementations that break a rule, which the suites must reject
//! (specs/020-extension-packages/contracts/library-api.md).

use std::path::{Path, PathBuf};

use application::configuration::{ReadError, WriteError};
use application::content::{ContentEntry, EntryKind};
use application::extensions::{
    CheckError, Entries, ModuleError, ModuleReader, PackageFiles, PackagePlace, PackageSeal,
    PlaceError,
};
use domain::extension::{Digest, FileList, ModuleShape, PackagePath};
use domain::repository::RepositoryPath;
use testkit::conformance::content_files::Tree;
use testkit::conformance::{module_reader, package_files, package_place, package_seal};
use testkit::fakes::{FakeModuleReader, FakePackageFiles, FakePackagePlace, FakePackageSeal};
use testkit::packages::{Package, modules};

fn files() -> FakePackageFiles {
    let root = Path::new("/p");
    FakePackageFiles::default()
        .with_file(&root.join("a/b"), "b")
        .with_file(&root.join("c"), "c")
        .with_folder(&root.join("empty/inner"))
        .with_link(&root.join("link"))
        .with_unreadable(&root.join("locked"), "no")
        .with_other(&root.join("pipe"))
        .with_link(Path::new("/linked"))
        .with_file(Path::new("/file"), "x")
}

fn tree() -> Tree<'static> {
    let entry = |path: &str, kind| ContentEntry {
        path: PathBuf::from(path),
        kind,
    };
    Tree {
        root: Path::new("/p"),
        entries: vec![
            entry("a/b", EntryKind::File),
            entry("c", EntryKind::File),
            entry("link", EntryKind::Link),
            entry("locked", EntryKind::Unreadable("no".to_owned())),
            entry("pipe", EntryKind::Other),
        ],
        files: vec![
            (PathBuf::from("a/b"), b"b".to_vec()),
            (PathBuf::from("c"), b"c".to_vec()),
        ],
        missing: Path::new("/missing"),
        linked_root: Some(Path::new("/linked")),
        file_root: Path::new("/file"),
    }
}

/// Says that every listing is complete.
struct Endless(FakePackageFiles);

impl PackageFiles for Endless {
    fn entries(&self, root: &Path, _: usize) -> Result<Entries, ReadError> {
        self.0.entries(root, usize::MAX)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.0.read(path, limit)
    }
}

/// Finds nothing.
struct Nothing;

impl PackageFiles for Nothing {
    fn entries(&self, _: &Path, _: usize) -> Result<Entries, ReadError> {
        Err(ReadError::NotFound)
    }

    fn read(&self, _: &Path, _: u64) -> Result<Vec<u8>, ReadError> {
        Err(ReadError::NotFound)
    }
}

#[test]
fn the_fake_package_files_conform_and_others_do_not() {
    let fake = files();
    assert_eq!(package_files::check(&fake, &tree(), 3), Ok(()));
    assert!(fake.reads().contains(&(PathBuf::from("/p/c"), 0)));
    let error = package_files::check(&Endless(files()), &tree(), 3).unwrap_err();
    assert!(error.contains("must stop"), "{error}");
    let error = package_files::check(&Nothing, &tree(), 3).unwrap_err();
    assert!(error.contains("the PackageFiles contract"), "{error}");
}

#[test]
fn a_file_can_change_after_it_was_read() {
    let path = Path::new("/p/c");
    let fake = files().changing(path, "new");
    assert_eq!(fake.read(path, 9), Ok(b"c".to_vec()));
    assert_eq!(fake.read(path, 9), Ok(b"new".to_vec()));
}

/// Gives as many verdicts as there are modules, all the same, but one when there are none.
struct Same(Result<ModuleShape, ModuleError>);

impl ModuleReader for Same {
    fn check(&self, modules: &[&[u8]]) -> Vec<Result<ModuleShape, ModuleError>> {
        vec![self.0.clone(); modules.len().max(1)]
    }
}

#[test]
fn the_fake_module_reader_conforms_and_others_do_not() {
    let (valid, component) = (modules::writing(1, "hello"), modules::component());
    let complex = modules::types(20);
    let starting = modules::text("(module (func) (start 0))");
    let large = modules::text("(module (memory 257))");
    let handler = modules::echoing(1);
    let samples = module_reader::Samples {
        valid: &valid,
        shape: modules::writing_shape(),
        handler: &handler,
        handler_shape: modules::echoing_shape(),
        component: &component,
        invalid: b"nothing",
        complex: &complex,
        starting: &starting,
        large: &large,
    };
    let too_complex = ModuleError::TooComplex {
        reason: "types".to_owned(),
    };
    let fake = FakeModuleReader::default()
        .shaping(&valid, modules::writing_shape())
        .shaping(&handler, modules::echoing_shape())
        .refusing(&complex, too_complex)
        .refusing(&starting, ModuleError::StartSection)
        .refusing(&large, ModuleError::MemoryTooLarge { pages: 257 });
    assert_eq!(module_reader::check(&fake, &samples), Ok(()));
    assert!(fake.calls().contains(&vec![component.len()]));
    let error = module_reader::check(&Same(Ok(ModuleShape::default())), &samples).unwrap_err();
    for rule in [
        "refused as one",
        "as invalid",
        "too complex",
        "for that",
        "no modules",
    ] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
    let error = module_reader::check(&Same(Err(ModuleError::Component)), &samples).unwrap_err();
    assert!(error.contains("a valid module must pass"), "{error}");
    assert!(error.contains("handles events"), "{error}");
}

/// Says that it sealed, and does nothing.
struct Idle;

impl PackageSeal for Idle {
    fn seal(&self, _: &Path, _: &FileList) -> Result<(), WriteError> {
        Ok(())
    }
}

#[test]
fn the_fake_seal_conforms_and_others_do_not() {
    let folder = Path::new("/p");
    let list = FileList::new(vec![(
        PackagePath::new("module.wasm").unwrap(),
        Digest::of(b"x"),
    )])
    .unwrap();
    let fake = FakePackageSeal::default().with_file(&folder.join("files.sha256.sig"), b"old");
    let read = |path: &str| fake.file(&folder.join(path));
    assert_eq!(package_seal::check(&fake, folder, &list, read), Ok(()));
    let error = package_seal::check(&Idle, folder, &list, |_| None).unwrap_err();
    assert!(error.contains("must write") && error.contains("must remove"));
    assert!(FakePackageSeal::failing().seal(folder, &list).is_err());
}

/// Says that it placed a package, and does nothing.
struct Lazy;

impl PackagePlace for Lazy {
    fn place(
        &self,
        _: &RepositoryPath,
        _: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>,
        _: bool,
    ) -> Result<(), PlaceError> {
        Ok(())
    }

    fn recover(&self) -> Result<bool, PlaceError> {
        Ok(true)
    }

    fn unfinished(&self) -> Result<Option<RepositoryPath>, PlaceError> {
        Ok(None)
    }
}

#[test]
fn the_fake_place_conforms_and_others_do_not() {
    let at = RepositoryPath::new("extensions/acme/a").unwrap();
    let first = Package::plugin("acme/a", "1.0.0").files().clone();
    let second = Package::theme("acme/a", "2.0.0").files().clone();
    let fake = FakePackagePlace::default();
    let read = |at: &RepositoryPath| fake.package(at);
    assert_eq!(
        package_place::check(&fake, &at, (&first, &second), read),
        Ok(())
    );
    let error = package_place::check(&Lazy, &at, (&first, &second), |_| None).unwrap_err();
    for rule in ["must be given", "exactly the files", "must stay", "recover"] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
    let interrupted = FakePackagePlace::default().interrupted(&at, first.clone());
    assert_eq!(interrupted.unfinished(), Ok(Some(at.clone())));
    assert_eq!(interrupted.recover(), Ok(true));
    assert_eq!(interrupted.package(&at), Some(first));
    assert_eq!(FakePackagePlace::busy().recover(), Err(PlaceError::Busy));
}
