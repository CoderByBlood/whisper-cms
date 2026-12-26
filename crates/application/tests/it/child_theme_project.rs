//! The project of a child theme: built without a compiler, and tested with its parent
//! (specs/033-child-themes research R11, US3).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;

use application::configuration::{Invalid, ProblemCode};
use application::extensions::{
    AuthorPorts, BuildError, BuildReport, CheckError, FolderError, build_child, project_parts,
    theme_parts,
};
use application::themes::{Parts, named_parent};
use testkit::fakes::{
    FakeConfigurationFiles, FakeModuleReader, FakePackageFiles, FakeTemplates, MemoryFolder,
};
use testkit::packages::{Package, modules};

use crate::child_theme::{CHILD, PLAIN, child, parent};
use crate::support::packages::{all, extension};

const PROJECT: &str = "/work";
const OUT: &str = "/work/package";
const PARENT: &str = "/parent";

/// A project and a parent, in memory.
struct Bench {
    files: FakePackageFiles,
    documents: FakeConfigurationFiles,
    modules: FakeModuleReader,
    templates: FakeTemplates,
    folder: MemoryFolder,
}

impl Bench {
    /// With the files of `project`, beside others that a package cannot have, and the package `parent`, which
    /// is not signed.
    fn new(project: &Package, parent: &Package) -> Self {
        let files = project.add_to(FakePackageFiles::default(), Path::new(PROJECT));
        let files = files.with_file(&Path::new(PROJECT).join("README.md"), "Read me");
        Self {
            files: parent.add_to(files, Path::new(PARENT)),
            documents: FakeConfigurationFiles::default().with_flat_documents(),
            modules: FakeModuleReader::default(),
            templates: FakeTemplates::default(),
            folder: MemoryFolder::default(),
        }
    }

    fn ports(
        &self,
    ) -> AuthorPorts<'_, FakePackageFiles, FakeConfigurationFiles, FakeModuleReader, FakeTemplates>
    {
        AuthorPorts {
            files: &self.files,
            documents: &self.documents,
            modules: &self.modules,
            templates: &self.templates,
        }
    }

    fn parent(&self) -> Parts {
        theme_parts(&self.ports(), Path::new(PARENT)).unwrap()
    }

    fn build_for(&self, parent: Option<&Parts>) -> Result<BuildReport, BuildError> {
        let places = (Path::new(PROJECT), Path::new(OUT));
        build_child(&self.ports(), &self.folder, places, parent)
    }

    fn build(&self) -> Result<BuildReport, BuildError> {
        self.build_for(Some(&self.parent()))
    }

    /// The code and the file of the one problem of a build.
    fn refused(&self, parent: Option<&Parts>) -> (ProblemCode, String) {
        let BuildError::Invalid(invalid) = self.build_for(parent).unwrap_err() else {
            panic!("the problems are not told");
        };
        assert_eq!(self.folder.paths(Path::new(OUT)), [""; 0]);
        only(&invalid)
    }
}

/// The code and the file of the one problem in `invalid`.
fn only(invalid: &Invalid) -> (ProblemCode, String) {
    let [problem] = all(invalid).try_into().unwrap();
    let file = problem.file.display().to_string();
    (problem.code, file.replace('\\', "/"))
}

#[test]
fn a_child_is_built_as_it_is_written() {
    let project = child("# Mine.\n")
        .with("templates/index.html", b"mine")
        .with("templates/new.html", b"{% include \"index\" %}")
        .with("assets/a.css", b"a");
    let theirs = parent("").with("templates/index.html", b"theirs");
    let bench = Bench::new(&project, &theirs);
    let files = (&bench.files, &bench.documents);
    let named = named_parent(files.0, files.1, Path::new(PROJECT));
    assert_eq!(named, Some(extension(PLAIN)));
    let report = bench.build().unwrap();
    let built = [
        "assets/a.css",
        "extension.toml",
        "templates/index.html",
        "templates/new.html",
    ];
    assert_eq!(bench.folder.paths(Path::new(OUT)), built);
    for path in built {
        let written = bench.folder.file(Path::new(OUT), path);
        assert_eq!(written.as_ref(), Some(&project.files()[path]), "{path}");
    }
    assert_eq!((report.language, report.module_bytes), (None, None));
    assert_eq!(report.presentation, 3);
    assert_eq!(report.manifest.id(), &extension(CHILD));
    let theme = report.theme.unwrap();
    let paths = |all: &[_]| all.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(paths(&theme.overrides), ["templates/index.html"]);
    assert_eq!(paths(&theme.adds), ["assets/a.css", "templates/new.html"]);
}

#[test]
fn what_does_not_fit_is_told_of_the_files_of_the_project() {
    let project = child("").with("assets/a.css", b"");
    let bench = Bench::new(&project, &parent("").with("assets/A.css", b""));
    let found = bench.refused(Some(&bench.parent()));
    assert_eq!(
        found,
        (ProblemCode::CaseDiffers, "/work/assets/a.css".to_owned())
    );
}

#[test]
fn a_project_with_problems_of_its_own_is_not_built() {
    let manifest = || "/work/extension.toml".to_owned();
    // Another extension than a child does not write its manifest.
    let bench = Bench::new(&parent(""), &parent(""));
    assert_eq!(bench.refused(None), (ProblemCode::NotAChild, manifest()));
    // A child without its parent.
    let bench = Bench::new(&child(""), &parent(""));
    let found = bench.refused(None);
    assert_eq!(found, (ProblemCode::ParentNotInstalled, manifest()));
    // No manifest, one that cannot be read, and one with a problem.
    let bench = Bench::new(&child("").without("extension.toml"), &parent(""));
    assert_eq!(bench.refused(None).1, manifest());
    let missing = project_parts(&bench.ports(), Path::new(PROJECT));
    assert_eq!(missing, Err(CheckError::NotFound));
    let large = child(&"#".repeat(1 << 20));
    let bench = Bench::new(&large, &parent(""));
    assert_eq!(bench.refused(None), (ProblemCode::TooLarge, manifest()));
    let bench = Bench::new(&child("wrong = 1\n"), &parent(""));
    let found = bench.refused(Some(&bench.parent()));
    assert_eq!(found, (ProblemCode::UnknownSetting, manifest()));
    // A file that no theme can have.
    let bench = Bench::new(&child("").with("templates/a.txt", b""), &parent(""));
    let found = bench.refused(Some(&bench.parent()));
    assert_eq!(found.1, "/work/templates/a.txt");
    // More than a package may have.
    let many = (0..5_000).fold(child(""), |all, at| {
        all.with(&format!("assets/{at}.css"), b"")
    });
    let bench = Bench::new(&many, &parent(""));
    assert_eq!(bench.refused(None).0, ProblemCode::TooManyFiles);
}

#[test]
fn a_folder_that_cannot_be_written_is_told() {
    let mut bench = Bench::new(&child(""), &parent(""));
    bench.folder = MemoryFolder::failing();
    let error = bench.build().unwrap_err();
    assert!(
        matches!(error, BuildError::Folder(FolderError::Io { .. })),
        "{error:?}"
    );
}

#[test]
fn the_project_and_the_package_of_a_child_are_the_same_theme() {
    let project = child("").with("templates/a.html", b"a");
    let bench = Bench::new(&project, &project);
    let read = project_parts(&bench.ports(), Path::new(PROJECT)).unwrap();
    let packaged = bench.parent();
    assert_eq!(
        format!("{read:?}").replace("/work", "/parent"),
        format!("{packaged:?}")
    );
}

#[test]
fn a_parent_with_problems_is_refused_itself() {
    let shape = modules::echoing_shape();
    let mut bench = Bench::new(&child(""), &parent("").with("module.wasm", b"code"));
    bench.modules = bench.modules.shaping(b"code", shape);
    let CheckError::Refused(invalid) = theme_parts(&bench.ports(), Path::new(PARENT)).unwrap_err()
    else {
        panic!("the parent is read");
    };
    assert!(all(&invalid).iter().all(|one| one.file.starts_with(PARENT)));
    let nowhere = theme_parts(&bench.ports(), Path::new("/nowhere"));
    assert_eq!(nowhere, Err(CheckError::NotFound));
}
