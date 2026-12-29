//! The check of a package: every reason to refuse one, alone and with others, every limit, and who
//! is trusted (specs/020-extension-packages/data-model.md "Reasons", "Order of the checks").

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;

use application::configuration::{Invalid, Problem, ProblemCode, ReadError};
use application::extensions::{
    CheckError, CheckPorts, Entries, ModuleError, Operation, PackageFiles, Trust, check_package,
    first_problem, try_templates,
};
use application::templates::TemplateEngine;
use domain::extension::{
    Capability, Digest, FileList, Import, Item, Manifest, ModuleShape, PackageLimits, PackagePath,
};
use domain::policy::{ExtensionId, SigningKey};
use domain::template::TemplateName;
use domain::theme::Assets;
use testkit::fakes::{FakeCompiled, FakePackageFiles, FakeSignatures, FakeTemplates};
use testkit::packages::{Package, modules};

use ProblemCode::{
    BadFileList, BadFileName, BadSignature, ChangedFile, DuplicatePath, IsLink, MissingFile,
    UnexpectedFile, UnlistedFile, Unreadable, Unsigned,
};

use crate::support::packages::{
    FOLDER, Shop, concluding, key, place, places, policy, problems, serving, signed,
};

fn plugin() -> Package {
    Package::plugin("acme/gallery", "1.2.0")
}

fn theme() -> Package {
    Package::theme("acme/plain", "1.0.0")
}

/// The places and codes for which `package` is refused.
fn refused(package: &Package) -> Vec<(String, ProblemCode)> {
    places(Shop::with(package).check(None, None))
}

/// `path` with `code`.
fn one(path: &str, code: ProblemCode) -> Vec<(String, ProblemCode)> {
    vec![(path.to_owned(), code)]
}

#[test]
fn a_good_package_is_accepted_and_described() {
    let package = signed(theme());
    let checked = Shop::with(&package).check(None, None).unwrap();
    let list = FileList::parse(package.text("files.sha256").as_bytes()).unwrap();
    assert_eq!(checked.files(), &list);
    assert_eq!(checked.fingerprint(), list.fingerprint());
    assert_eq!(checked.signer(), key(1).fingerprint());
    assert_eq!(checked.trust(), Trust::NotChecked);
    let size: usize = [
        "extension.toml",
        "module.wasm",
        "templates/post.html",
        "assets/css/site.css",
    ]
    .iter()
    .map(|path| package.files()[*path].len())
    .sum();
    assert_eq!(checked.size(), size as u64);
    let again = Shop::with(&package).check(None, None).unwrap();
    assert!(checked.is_same_as(&again));
    let other = Package::theme("acme/plain", "1.0.0").signed_for_fakes(&key(2));
    let other = Shop::with(&other).check(None, None).unwrap();
    assert!(
        !checked.is_same_as(&other),
        "the same files, signed by another key"
    );
}

#[test]
fn a_folder_that_is_none_is_no_package() {
    let folder = Path::new(FOLDER);
    let check = |files| Shop::new(files).check(None, None).unwrap_err();
    let missing = check(FakePackageFiles::default());
    assert_eq!(missing, CheckError::NotFound);
    assert_eq!(missing.code(), ProblemCode::NotFound);
    for (files, words) in [
        (FakePackageFiles::default().with_link(folder), "link"),
        (
            FakePackageFiles::default().with_file(folder, "x"),
            "read: it is not a folder",
        ),
    ] {
        let error = check(files);
        assert!(matches!(error, CheckError::Unreadable { .. }));
        assert_eq!(error.code(), ProblemCode::Unreadable);
        assert!(error.to_string().contains(words), "{error}");
    }
}

#[test]
fn each_damage_after_signing_has_its_own_reason() {
    for (package, path, code) in [
        (
            signed(theme()).with("assets/css/site.css", b"body{}"),
            "assets/css/site.css",
            ChangedFile,
        ),
        (
            signed(theme()).without("templates/post.html"),
            "templates/post.html",
            MissingFile,
        ),
        (
            signed(theme()).with("assets/new.js", b""),
            "assets/new.js",
            UnlistedFile,
        ),
        (
            signed(plugin()).without("files.sha256.sig"),
            "files.sha256.sig",
            Unsigned,
        ),
        (plugin(), "files.sha256.sig", Unsigned),
        (
            signed(plugin()).without("files.sha256"),
            "files.sha256",
            MissingFile,
        ),
        (
            signed(plugin()).with("files.sha256.sig", b"nothing"),
            "files.sha256.sig",
            BadSignature,
        ),
        (
            {
                let sealed = plugin().sealed();
                let list = sealed.text("files.sha256");
                let commit = FakeSignatures::sign(&key(1), list.as_bytes());
                sealed.with("files.sha256.sig", &commit)
            },
            "files.sha256.sig",
            BadSignature,
        ),
        (
            {
                let sealed = plugin().sealed();
                let list = sealed.text("files.sha256").replace("  ", " ");
                let signature = FakeSignatures::sign_package(&key(1), list.as_bytes());
                sealed
                    .with("files.sha256", list.as_bytes())
                    .with("files.sha256.sig", &signature)
            },
            "files.sha256",
            BadFileList,
        ),
    ] {
        assert_eq!(refused(&package), one(path, code), "{path}");
    }
}

#[test]
fn a_changed_manifest_or_module_is_only_changed_if_it_is_still_valid() {
    let newer = signed(plugin()).manifest_with("1.2.0", "1.2.1");
    assert_eq!(
        refused(&newer),
        one("extension.toml", ProblemCode::ChangedFile)
    );
    let other = signed(plugin()).with("module.wasm", &modules::ordinary(5_000));
    assert_eq!(
        refused(&other),
        one("module.wasm", ProblemCode::ChangedFile)
    );
}

#[test]
fn a_list_of_too_many_files_is_no_list() {
    let digest = Digest::of(b"");
    let lines: Vec<String> = (0..=PackageLimits::FILES)
        .map(|index| format!("{digest}  assets/{index:04}\n"))
        .collect();
    let text = lines.concat();
    let package = signed(plugin()).with("files.sha256", text.as_bytes());
    let signature = FakeSignatures::sign_package(&key(1), text.as_bytes());
    let package = package.with("files.sha256.sig", &signature);
    assert_eq!(
        refused(&package),
        one("files.sha256", ProblemCode::BadFileList)
    );
}

#[test]
fn entries_that_a_package_cannot_have_are_refused() {
    let folder = Path::new(FOLDER);
    let check = |change: fn(FakePackageFiles, &Path) -> FakePackageFiles| {
        let files = signed(theme()).add_to(FakePackageFiles::default(), folder);
        places(Shop::new(change(files, folder)).check(None, None))
    };
    assert_eq!(
        check(|files, folder| files.with_file(&folder.join(".DS_Store"), "")),
        one(".DS_Store", BadFileName)
    );
    assert_eq!(
        check(|files, folder| files.with_link(&folder.join("assets/é"))),
        one("assets/é", IsLink)
    );
    assert_eq!(
        check(|files, folder| files.with_other(&folder.join("assets/a b"))),
        one("assets/a b", UnexpectedFile)
    );
    assert_eq!(
        check(|files, folder| files.with_unreadable(&folder.join("assets/.x"), "no")),
        one("assets/.x", Unreadable)
    );
    assert_eq!(
        check(|files, folder| files.with_link(&folder.join("assets/x"))),
        one("assets/x", IsLink)
    );
    assert_eq!(
        check(|files, folder| files.with_file(&folder.join("README"), "")),
        one("README", UnexpectedFile)
    );
    assert_eq!(
        check(|files, folder| files.with_file(&folder.join("assets/css/SITE.css"), "")),
        [
            one("assets/css/site.css", DuplicatePath),
            one("assets/css/SITE.css", UnlistedFile),
        ]
        .concat()
    );
}

#[test]
fn a_name_cannot_control_the_terminal() {
    let files = signed(plugin()).add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let files = files.with_file(&Path::new(FOLDER).join("a\u{1b}[2Jb\u{202e}"), "");
    let found = problems(Shop::new(files).check(None, None));
    let name = found[0].file.to_string_lossy().into_owned();
    assert!(name.ends_with("a\\u{1b}[2Jb\\u{202e}"), "{name}");
}

#[test]
fn a_package_without_its_required_files_is_refused() {
    let missing = |path| one(path, ProblemCode::MissingFile);
    for path in ["extension.toml", "module.wasm"] {
        assert_eq!(refused(&signed(plugin().without(path))), missing(path));
    }
    let empty = FakePackageFiles::default().with_folder(Path::new(FOLDER));
    assert_eq!(
        places(Shop::new(empty).check(None, None)),
        [
            missing("extension.toml"),
            missing("module.wasm"),
            one("files.sha256.sig", ProblemCode::Unsigned),
        ]
        .concat()
    );
}

#[test]
fn a_plugin_must_not_have_templates_and_a_theme_need_not() {
    let plugin = plugin()
        .with("assets/b.css", b"")
        .with("templates/a.html", b"");
    assert_eq!(
        refused(&signed(plugin)),
        one("assets/b.css", ProblemCode::PluginWithPresentation)
    );
    let bare = plugin_of_kind_theme();
    assert!(Shop::with(&signed(bare)).check(None, None).is_ok());
}

fn plugin_of_kind_theme() -> Package {
    as_theme(plugin())
}

/// The plugin `package` as a theme, which then has a route and answers it.
fn as_theme(package: Package) -> Package {
    package
        .manifest_with(
            "kind = \"plugin\"\n",
            "kind = \"theme\"\nroutes = [\"GET fallback\"]\n",
        )
        .with("module.wasm", &modules::theme())
}

#[test]
fn a_module_that_is_not_accepted_is_refused_for_that() {
    let package = signed(plugin());
    for (error, code, words) in [
        (
            ModuleError::Component,
            ProblemCode::ModuleIsComponent,
            "component",
        ),
        (
            ModuleError::Invalid {
                offset: 9,
                reason: format!("duplicate `\u{1b}{}`", "x".repeat(100_000)),
            },
            ProblemCode::BadModule,
            "byte 9: duplicate `\\u{1b}xxx",
        ),
        (
            ModuleError::TooComplex {
                reason: "it has 10001 types".to_owned(),
            },
            ProblemCode::TooComplex,
            "10001 types",
        ),
        (
            ModuleError::StartSection,
            ProblemCode::StartSection,
            "by being loaded",
        ),
        (
            ModuleError::MemoryTooLarge { pages: 300 },
            ProblemCode::MemoryTooLarge,
            "300 pages of 64 KiB, and at most 256",
        ),
    ] {
        let mut shop = Shop::with(&package);
        shop.modules = shop.modules.refusing(&modules::small(), error);
        let found = problems(shop.check(None, None));
        assert_eq!(found.len(), 1);
        assert_eq!(place(&found[0]), ("module.wasm".to_owned(), code));
        let message = &found[0].message;
        assert!(message.contains(words) && message.len() < 500, "{message}");
    }
}

#[test]
fn what_another_host_interface_needs_is_refused_with_who_must_be_updated() {
    for (range, help) in [
        ("^0.4", "update WhisperCMS"),
        ("<0.1.0", "newer version of the extension"),
    ] {
        let package = signed(plugin().manifest_with("^0.3", range));
        let found = problems(Shop::with(&package).check(None, None));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, ProblemCode::IncompatibleHost);
        assert_eq!(found[0].position.map(|at| at.line), Some(5));
        let message = &found[0].message;
        assert!(
            message.contains(range) && message.contains("0.3.16"),
            "{message}"
        );
        assert!(
            found[0]
                .help
                .as_ref()
                .is_some_and(|text| text.contains(help))
        );
    }
}

#[test]
fn a_package_in_the_folder_of_another_is_refused() {
    let shop = Shop::with(&signed(plugin()));
    let id = |text| ExtensionId::parse(text).unwrap();
    assert!(shop.check(Some(&id("acme/gallery")), None).is_ok());
    let found = problems(shop.check(Some(&id("acme/other")), None));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, ProblemCode::WrongPlace);
    assert!(found[0].message.contains("acme/other"));
}

#[test]
fn every_problem_is_reported_at_once_and_the_first_check_gives_the_reason() {
    let package = signed(plugin().manifest_with("^0.3", "^7"))
        .with("assets/a.css", b"")
        .with("module.wasm", b"other")
        .with("files.sha256.sig", b"none");
    let found = Shop::with(&package).check(None, None).unwrap_err();
    assert_eq!(found.code(), ProblemCode::ChangedFile);
    let mut codes: Vec<_> = problems::<()>(Err(found)).iter().map(|p| p.code).collect();
    codes.sort_unstable();
    let mut expected = vec![
        ProblemCode::ChangedFile,
        ProblemCode::UnlistedFile,
        ProblemCode::BadSignature,
        ProblemCode::IncompatibleHost,
        ProblemCode::BadModule,
        ProblemCode::PluginWithPresentation,
    ];
    expected.sort_unstable();
    assert_eq!(codes, expected);
    // A problem of the manifest comes after those of the signature, and before its meaning.
    let package = signed(
        plugin()
            .manifest_with("1.2.0", "one")
            .manifest_with("^0.3", "^7"),
    );
    let error = Shop::with(&package).check(None, None).unwrap_err();
    assert_eq!(error.code(), ProblemCode::InvalidValue);
}

/// `files`, of which the one at `path` has `size` bytes, with a list and a signature that fit.
fn of_size(path: &str, size: u64) -> Package {
    let bytes = vec![b'#'; usize::try_from(size).unwrap_or(0)];
    match path {
        "extension.toml" => {
            let text = [plugin().text(path).as_bytes(), &bytes].concat();
            plugin().with(path, text.split_at(bytes.len()).0)
        }
        "module.wasm" => {
            let module = [modules::small(), bytes.clone()].concat();
            plugin().with(path, module.split_at(bytes.len()).0)
        }
        _ => theme().with(path, &bytes),
    }
}

#[test]
fn each_file_may_be_as_large_as_its_limit_and_no_larger() {
    for (path, limit) in [
        ("extension.toml", PackageLimits::MANIFEST),
        ("module.wasm", PackageLimits::MODULE),
        ("assets/a.css", PackageLimits::FILE),
    ] {
        let shop = Shop::with(&signed(of_size(path, limit)));
        assert!(shop.check(None, None).is_ok(), "{path}");
        let shop = Shop::with(&signed(of_size(path, limit + 1)));
        assert_eq!(
            places(shop.check(None, None)),
            one(path, ProblemCode::TooLarge)
        );
        let file = Path::new(FOLDER).join(path);
        assert!(shop.files.reads().contains(&(file, limit)), "{path}");
    }
    let signature = |size| {
        let bytes = vec![b'x'; usize::try_from(size).unwrap()];
        refused(&signed(plugin()).with("files.sha256.sig", &bytes))
    };
    let path = "files.sha256.sig";
    assert_eq!(
        signature(PackageLimits::SIGNATURE),
        one(path, ProblemCode::BadSignature)
    );
    assert_eq!(
        signature(PackageLimits::SIGNATURE + 1),
        one(path, ProblemCode::TooLarge)
    );
    let list = vec![b'x'; FileList::MAX + 1];
    assert_eq!(
        refused(&signed(plugin()).with("files.sha256", &list)),
        one("files.sha256", ProblemCode::TooLarge)
    );
}

#[test]
fn the_files_together_may_be_as_large_as_the_limit_and_no_larger() {
    let base = theme();
    let small: usize = base.files().values().map(Vec::len).sum();
    let file = usize::try_from(PackageLimits::FILE).unwrap();
    let left = usize::try_from(PackageLimits::PACKAGE).unwrap() - small;
    let package = |left: usize| {
        (0..=left / file).fold(theme(), |package, index| {
            let size = left.saturating_sub(index * file).min(file);
            package.with(&format!("assets/z{index}.css"), &vec![0; size])
        })
    };
    let accepted = Shop::with(&signed(package(left))).check(None, None);
    assert_eq!(
        accepted.map(|package| package.size()),
        Ok(PackageLimits::PACKAGE)
    );
    assert_eq!(
        refused(&signed(package(left + 1))),
        one("", ProblemCode::TooLarge)
    );
    // Files that are too large count as far as they were read, so the check ends with them too.
    let large = vec![0; file + 1];
    let many = (0..9).fold(theme(), |package, index| {
        package.with(&format!("assets/{index}.css"), &large)
    });
    let shop = Shop::with(&many);
    assert_eq!(
        places(shop.check(None, None)),
        one("", ProblemCode::TooLarge)
    );
    let read: u64 = shop.files.reads().iter().map(|(_, limit)| limit).sum();
    assert!(read <= PackageLimits::PACKAGE + 8 * PackageLimits::FILE);
}

#[test]
fn there_may_be_as_many_files_as_the_limit_and_no_more() {
    let with = |count: usize| {
        (0..count).fold(Package::plugin("a/b", "1.0.0"), |package, index| {
            package.with(&format!("assets/{index:04}.css"), b"")
        })
    };
    let theme = |count| as_theme(with(count));
    let most = PackageLimits::FILES - 2;
    assert!(Shop::with(&signed(theme(most))).check(None, None).is_ok());
    let shop = Shop::with(&signed(theme(most + 1)));
    assert_eq!(
        places(shop.check(None, None)),
        one("", ProblemCode::TooManyFiles)
    );
    assert_eq!(shop.files.reads(), [], "nothing is read of too many files");
    let shop = Shop::with(&signed(theme(most + 100)));
    assert_eq!(
        places(shop.check(None, None)),
        one("", ProblemCode::TooManyFiles)
    );
}

/// A listing that names a file which is gone when it is read.
struct Gone(FakePackageFiles);

impl PackageFiles for Gone {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        self.0.entries(root, most)
    }
    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        if path.ends_with("files.sha256") {
            Err(ReadError::NotFound)
        } else {
            self.0.read(path, limit)
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_is_reported() {
    let shop = Shop::with(&signed(plugin()));
    let ports = shop.ports();
    let gone = Gone(signed(plugin()).add_to(FakePackageFiles::default(), Path::new(FOLDER)));
    let ports = CheckPorts {
        files: &gone,
        documents: ports.documents,
        verifier: ports.verifier,
        modules: ports.modules,
        metrics: ports.metrics,
        templates: ports.templates,
        settings: None,
    };
    let checked = check_package(&ports, Path::new(FOLDER), None, None, Operation::Validate);
    let found = places(checked);
    assert_eq!(found, one("files.sha256", ProblemCode::NotFound));
}

#[test]
fn a_checked_file_is_read_only_as_it_was_checked() {
    let folder = Path::new(FOLDER);
    let package = signed(theme());
    let shop = Shop::with(&package);
    let checked = shop.check(None, None).unwrap();
    let path = |text| PackagePath::new(text).unwrap();
    for name in package.files().keys() {
        let read = checked.read(&shop.files, folder, &path(name));
        assert_eq!(read.as_ref(), Ok(&package.files()[name]));
    }
    let read = checked.read(&shop.files, folder, &path("assets/other"));
    assert_eq!(places(read), one("assets/other", ProblemCode::UnlistedFile));
    let css = "assets/css/site.css";
    let changing = package
        .add_to(FakePackageFiles::default(), folder)
        .changing(&folder.join(css), "body { }");
    let shop = Shop::new(changing);
    let checked = shop.check(None, None).unwrap();
    let read = checked.read(&shop.files, folder, &path(css));
    assert_eq!(places(read), one(css, ProblemCode::ChangedFile));
}

#[test]
fn only_the_keys_of_the_publisher_are_trusted() {
    let shop = Shop::with(&signed(plugin()));
    let trusted = shop
        .check(None, Some(&policy(&[("acme", &[2, 1])])))
        .unwrap();
    assert_eq!(trusted.trust(), Trust::Trusted);
    for (publishers, path, code) in [
        (policy(&[]), "extension.toml", ProblemCode::UnknownPublisher),
        (
            policy(&[("other", &[1])]),
            "extension.toml",
            ProblemCode::UnknownPublisher,
        ),
        (
            policy(&[("acme", &[2]), ("other", &[1])]),
            "files.sha256.sig",
            ProblemCode::UntrustedKey,
        ),
    ] {
        let checked = shop.check(None, Some(&publishers));
        assert_eq!(places(checked), one(path, code));
    }
}

/// The lines of the help of the only problem, after the empty line.
fn proposal(problems: &[Problem]) -> String {
    let [problem] = problems else {
        panic!("{problems:?}");
    };
    let help = problem.help.clone().unwrap();
    let shown = key(1).fingerprint().to_string();
    assert!(help.contains(&shown), "the fingerprint has to be compared");
    help.split_once("\n\n").unwrap().1.to_owned()
}

#[test]
fn the_lines_that_are_proposed_make_the_publisher_trusted() {
    let shop = Shop::with(&signed(plugin()));
    let new = proposal(&problems(shop.check(None, Some(&policy(&[])))));
    assert!(new.starts_with("schema = 1\nkind = \"publishers\"\n\n[publishers.acme]\nkeys = ["));
    let more = proposal(&problems(
        shop.check(None, Some(&policy(&[("other", &[2])]))),
    ));
    assert_eq!(new.split_once("\n\n").unwrap().1, more);
    let another = proposal(&problems(
        shop.check(None, Some(&policy(&[("acme", &[2])]))),
    ));
    let text = another.trim_matches('"');
    assert_eq!(SigningKey::parse(text), Ok(key(1)));
    assert!(more.contains(&another));
    // The whole text is parsed and used in crates/whisper/tests/it/extension_install.rs.
}

const REQUEST: &str = "[capabilities.log]\nneed = \"optional\"\n";

/// A plugin whose manifest ends with `more`.
fn requesting(more: &str) -> Package {
    let end = "host_interface = \"^0.3\"\n";
    plugin().manifest_with(end, &format!("{end}{more}"))
}

/// The problems of `package` when its module has `shape`.
fn shaped(package: Package, shape: ModuleShape) -> Vec<Problem> {
    let mut shop = Shop::with(&signed(package));
    shop.modules = shop.modules.shaping(&modules::small(), shape);
    problems(shop.check(None, None))
}

/// [`modules::writing_shape`] with another import.
fn importing(module: &str, name: &str, item: Item) -> ModuleShape {
    ModuleShape {
        imports: vec![Import {
            module: module.to_owned(),
            name: name.to_owned(),
            item,
        }],
        ..modules::writing_shape()
    }
}

#[test]
fn a_module_that_uses_what_its_manifest_requests_is_accepted() {
    let mut shop = Shop::with(&signed(requesting(REQUEST)));
    shop.modules = shop
        .modules
        .shaping(&modules::small(), modules::writing_shape());
    let checked = shop.check(None, None).unwrap();
    let requested: Vec<_> = checked.manifest().capabilities.keys().collect();
    assert_eq!(requested, [&Capability::Log]);
}

#[test]
fn each_misuse_of_the_host_interface_has_its_own_reason() {
    let write = || Item::Function("(i32, i32, i32) -> (i32)".to_owned());
    let exporting = |name: &str, item| ModuleShape {
        imports: Vec::new(),
        exports: vec![(name.to_owned(), item)],
    };
    let without_memory = ModuleShape {
        exports: Vec::new(),
        ..modules::writing_shape()
    };
    for (shape, code, message, help) in [
        (
            importing("whispercms:log", "wirte", write()),
            ProblemCode::UnknownImport,
            "`whispercms:log.wirte`",
            "did you mean `whispercms:log.write`?",
        ),
        (
            importing("env", "\u{1b}[2J", write()),
            ProblemCode::UnknownImport,
            "`env.\\u{1b}[2J`",
            "wasm32-unknown-unknown",
        ),
        (
            importing("whispercms:log", "write", Item::Memory),
            ProblemCode::WrongImportType,
            "must be a function (i32, i32, i32) -> (i32), but is a memory",
            "as the host interface has it",
        ),
        (
            exporting("whispercms_strat", write()),
            ProblemCode::UnknownEntryPoint,
            "`whispercms_strat`",
            "did you mean `whispercms_start`?",
        ),
        (
            exporting("whispercms_\u{202e}", write()),
            ProblemCode::UnknownEntryPoint,
            "`whispercms_\\u{202e}`",
            "another name",
        ),
        (
            without_memory,
            ProblemCode::NoMemory,
            "none as `memory`",
            "export the module's memory",
        ),
    ] {
        let found = shaped(requesting(REQUEST), shape);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(place(&found[0]), ("module.wasm".to_owned(), code));
        assert!(found[0].message.contains(message), "{}", found[0].message);
        let shown = found[0].help.clone().unwrap();
        assert!(shown.contains(help), "{shown}");
    }
}

#[test]
fn a_capability_that_is_not_requested_is_shown_with_the_lines_that_request_it() {
    let found = shaped(plugin(), modules::writing_shape());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, ProblemCode::CapabilityNotRequested);
    let help = found[0].help.clone().unwrap();
    let lines = help.split_once("\n\n").unwrap().1;
    let mut shop = Shop::with(&signed(requesting(lines)));
    shop.modules = shop
        .modules
        .shaping(&modules::small(), modules::writing_shape());
    assert!(shop.check(None, None).is_ok());
}

#[test]
fn what_is_missing_is_not_told_when_the_requests_cannot_be_read() {
    let wrong = requesting("[capabilities.lag]\nneed = \"required\"\n");
    let codes = |shape| -> Vec<_> {
        let found = shaped(wrong.clone(), shape);
        found.iter().map(|problem| problem.code).collect()
    };
    assert_eq!(
        codes(modules::writing_shape()),
        [ProblemCode::UnknownCapability]
    );
    // What is wrong whatever it requests is told.
    let other = importing("whispercms:lag", "write", Item::Other);
    assert_eq!(
        codes(other),
        [ProblemCode::UnknownCapability, ProblemCode::UnknownImport]
    );
}

/// specs/022-event-bus-phases research R2: a plugin that handles `events`, and requests `log`.
fn handling(events: &[&str]) -> Package {
    plugin()
        .subscribing(events)
        .requesting(Capability::Log, domain::extension::Need::Required)
}

#[test]
fn a_handler_is_exported_when_and_only_when_events_are_listed() {
    assert!(
        Shop::with(&signed(handling(&["system.started"])))
            .check(None, None)
            .is_ok()
    );
    let listed = requesting("events = [\"system.started\"]\n");
    assert_eq!(
        refused(&signed(listed)),
        one("module.wasm", ProblemCode::EventsWithoutHandler)
    );
    let exported = plugin()
        .with(PackagePath::MODULE, &modules::echoing(1))
        .requesting(Capability::Log, domain::extension::Need::Required);
    let found = problems(Shop::with(&signed(exported)).check(None, None));
    assert_eq!(
        found.iter().map(place).collect::<Vec<_>>(),
        one("module.wasm", ProblemCode::HandlerWithoutEvents)
    );
    assert!(
        found[0]
            .help
            .as_deref()
            .unwrap_or_default()
            .contains("`events`")
    );
}

/// specs/027-plugin-endpoints contracts/configuration.md.
#[test]
fn a_handler_of_endpoints_is_exported_when_and_only_when_there_are_any() {
    let declared = requesting(
        "[endpoints.x]\nmethod = \"GET\"\npath = \"x\"\n\
         [capabilities.serve-endpoints]\nneed = \"optional\"\n",
    );
    assert_eq!(
        refused(&signed(declared.clone())),
        one("module.wasm", ProblemCode::EndpointsWithoutHandler)
    );
    let whole = declared.with(PackagePath::MODULE, &serving());
    assert!(Shop::with(&signed(whole)).check(None, None).is_ok());
    let exported = plugin().with(PackagePath::MODULE, &serving()).requesting(
        Capability::ServeEndpoints,
        domain::extension::Need::Required,
    );
    let found = problems(Shop::with(&signed(exported)).check(None, None));
    assert_eq!(
        found.iter().map(place).collect::<Vec<_>>(),
        [
            ("extension.toml".to_owned(), ProblemCode::Endpoint),
            (
                "module.wasm".to_owned(),
                ProblemCode::HandlerWithoutEndpoints
            ),
        ]
    );
    let help = found[1].help.clone().unwrap_or_default();
    assert!(help.contains("`[endpoints]`"), "{help}");
}

/// specs/028-outbound-network contracts/configuration.md.
#[test]
fn a_handler_of_outcomes_is_exported_when_and_only_when_there_are_services() {
    let declared =
        requesting("[services.\"a.example\"]\n[capabilities.call-services]\nneed = \"optional\"\n");
    assert_eq!(
        refused(&signed(declared.clone())),
        one("module.wasm", ProblemCode::ServicesWithoutHandler)
    );
    let whole = declared.with(PackagePath::MODULE, &concluding());
    assert!(Shop::with(&signed(whole)).check(None, None).is_ok());
    let exported = plugin().with(PackagePath::MODULE, &concluding());
    let found = problems(Shop::with(&signed(exported)).check(None, None));
    assert_eq!(
        found.iter().map(place).collect::<Vec<_>>(),
        one("module.wasm", ProblemCode::HandlerWithoutServices)
    );
    let help = found[0].help.clone().unwrap_or_default();
    assert!(help.contains("`[services]`"), "{help}");
}

#[test]
fn events_of_requests_need_observe_requests_and_those_of_the_system_do_not() {
    let package = handling(&["system.stopping", "response.sent", "request.received"]);
    let found = problems(Shop::with(&signed(package)).check(None, None));
    assert_eq!(
        found.iter().map(place).collect::<Vec<_>>(),
        one("extension.toml", ProblemCode::CapabilityNotRequested)
    );
    assert_eq!(found[0].setting.as_deref(), Some("events"));
    let help = found[0].help.clone().unwrap_or_default();
    assert!(
        help.ends_with("[capabilities.observe-requests]\nneed = \"required\""),
        "{help}"
    );
    let asked = handling(&["request.received"]).requesting(
        Capability::ObserveRequests,
        domain::extension::Need::Optional,
    );
    assert!(Shop::with(&signed(asked)).check(None, None).is_ok());
}

#[test]
fn every_problem_of_events_is_reported_at_once() {
    // A theme, an unknown event, and a module without a handler: the events cannot be read, so the
    // module is not compared with them. The problems of the whole list come before those of its
    // elements.
    let package = theme().manifest_with(
        "host_interface = \"^0.3\"\n",
        "host_interface = \"^0.3\"\nevents = [\"request.received\", \"nothing\", \"request.received\"]\n",
    );
    let found = refused(&signed(package));
    let codes: Vec<_> = found.iter().map(|(_, code)| *code).collect();
    assert_eq!(
        codes,
        [
            ProblemCode::ThemeEvents,
            ProblemCode::CapabilityNotRequested,
            ProblemCode::UnknownEvent,
            ProblemCode::DuplicateEvent,
        ]
    );
    assert!(found.iter().all(|(file, _)| file == "extension.toml"));
}

/// The line that names the language of the templates of [`theme`].
const LANGUAGE: &str = "template_language = \"jinja\"\n";

#[test]
fn a_theme_with_broken_templates_is_refused_with_all_their_problems_beside_the_others() {
    let package = signed(theme().with("templates/notes.txt", b"x")).with("assets/new.js", b"");
    let mut shop = Shop::with(&package);
    let post = TemplateName::new("post").unwrap();
    shop.templates = FakeTemplates::default().finding(&post, ProblemCode::TemplateSyntax, 2, 5);
    let found = problems(shop.check(None, None));
    let spots: Vec<_> = found
        .iter()
        .map(|problem| {
            (
                place(problem),
                problem.position.map(|at| (at.line, at.column)),
            )
        })
        .collect();
    assert_eq!(
        spots,
        [
            (("assets/new.js".to_owned(), UnlistedFile), None),
            (
                (
                    "templates/notes.txt".to_owned(),
                    ProblemCode::TemplateNotHtml
                ),
                None
            ),
            (
                (
                    "templates/post.html".to_owned(),
                    ProblemCode::TemplateSyntax
                ),
                Some((2, 5))
            ),
        ]
    );
    assert!(found.iter().all(|problem| problem.help.is_some()));
}

#[test]
fn a_theme_whose_templates_compile_is_still_refused_for_a_file_that_is_no_template() {
    let package = signed(theme().with("templates/notes.txt", b"x"));
    let found = problems(Shop::with(&package).check(None, None));
    let spots: Vec<_> = found.iter().map(place).collect();
    assert_eq!(
        spots,
        [(
            "templates/notes.txt".to_owned(),
            ProblemCode::TemplateNotHtml
        )]
    );
}

/// specs/031-feeds research R9.
#[test]
fn a_route_for_feeds_needs_a_template_of_xml_and_the_host_interface_that_has_them() {
    use ProblemCode::{FeedTemplate, IncompatibleHost};
    let manifest = || "extension.toml".to_owned();
    let template = || "templates/feed.xml".to_owned();
    for (routes, host, with_template, expected) in [
        (&["GET fallback", "GET feed"][..], "^0.3.8", true, vec![]),
        (
            &["GET fallback", "GET feed:rss /podcast/"],
            ">=0.3.8, <0.4",
            true,
            vec![],
        ),
        (
            &["GET fallback", "GET feed:atom"],
            "^0.3.8",
            false,
            vec![(manifest(), FeedTemplate)],
        ),
        (
            &["GET fallback"],
            "^0.3.8",
            true,
            vec![(template(), FeedTemplate)],
        ),
        (&["GET fallback"], "^0.3.8", false, vec![]),
        (
            &["GET fallback", "GET feed"],
            "^0.3",
            true,
            vec![(manifest(), IncompatibleHost)],
        ),
        (
            &["GET fallback", "GET feed"],
            "^0.3.7",
            true,
            vec![(manifest(), IncompatibleHost)],
        ),
    ] {
        let mut package = theme()
            .routing(routes, &modules::theme())
            .manifest_with("\"^0.3\"", &format!("\"{host}\""));
        if with_template {
            package = package.with("templates/feed.xml", b"<rss/>");
        }
        let shop = Shop::with(&signed(package));
        let found = match shop.check(None, None) {
            Ok(_) => Vec::new(),
            refused => problems(refused),
        };
        let spots: Vec<_> = found.iter().map(place).collect();
        assert_eq!(spots, expected, "{routes:?} {host}");
        for problem in found.iter().filter(|one| one.code == IncompatibleHost) {
            assert!(problem.message.contains(host), "{}", problem.message);
            let help = problem.help.as_deref().unwrap();
            assert!(help.contains("host_interface = \"^0.3.8\""), "{help}");
        }
    }
}

#[test]
fn a_theme_compiles_its_templates_and_a_plugin_compiles_none() {
    for (package, compiled) in [(theme(), vec![vec!["post"]]), (plugin(), Vec::new())] {
        let shop = Shop::with(&signed(package));
        assert!(shop.check(None, None).is_ok());
        let names: Vec<Vec<String>> = shop
            .templates
            .compiled()
            .iter()
            .map(|names| names.iter().map(ToString::to_string).collect())
            .collect();
        assert_eq!(names, compiled);
    }
}

#[test]
fn a_theme_with_templates_names_their_language_and_only_a_theme_may() {
    let unnamed = theme().manifest_with(LANGUAGE, "");
    let found = problems(Shop::with(&signed(unnamed)).check(None, None));
    assert_eq!(
        found.iter().map(place).collect::<Vec<_>>(),
        one("extension.toml", ProblemCode::TemplateLanguage)
    );
    assert_eq!(found[0].setting.as_deref(), Some("template_language"));
    let help = found[0].help.as_deref().unwrap();
    assert!(help.contains("`jinja`"), "{help}");
    let unknown = theme().manifest_with("\"jinja\"", "\"liquid\"");
    assert_eq!(
        refused(&signed(unknown)),
        one("extension.toml", ProblemCode::TemplateLanguage)
    );
    let plugin = plugin().manifest_with(
        "kind = \"plugin\"\n",
        &format!("kind = \"plugin\"\n{LANGUAGE}"),
    );
    assert_eq!(
        refused(&signed(plugin)),
        one("extension.toml", ProblemCode::TemplateLanguage)
    );
}

#[test]
fn a_theme_without_templates_needs_no_language() {
    let bare = theme()
        .without("templates/post.html")
        .manifest_with(LANGUAGE, "");
    assert!(Shop::with(&signed(bare)).check(None, None).is_ok());
}

/// `try_templates` of `package`, unsigned, with `templates` for the engine.
fn tried(
    package: &Package,
    templates: FakeTemplates,
) -> Result<(Manifest, Option<FakeCompiled>, Assets), CheckError> {
    let mut shop = Shop::new(package.add_to(FakePackageFiles::default(), Path::new(FOLDER)));
    shop.templates = templates;
    try_templates(&shop.ports(), Path::new(FOLDER))
}

/// specs/023-template-engine US4: an unsigned folder is checked as before sealing, and its
/// templates are compiled.
#[test]
fn templates_are_tried_in_a_folder_that_is_not_signed() {
    let engine = FakeTemplates::default();
    let (manifest, templates, assets) = tried(&theme(), engine.clone()).unwrap();
    assert_eq!(assets.len(), 1);
    assert_eq!(manifest.id().to_string(), "acme/plain");
    let names: Vec<_> = templates
        .iter()
        .flat_map(|templates| engine.names(templates))
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, ["post"]);
    let (manifest, templates, assets) = tried(&plugin(), FakeTemplates::default()).unwrap();
    assert!(assets.is_empty());
    assert_eq!(manifest.id().to_string(), "acme/gallery");
    assert!(templates.is_none());
    assert!(matches!(
        tried(&signed(theme()), FakeTemplates::default()),
        Ok((_, Some(_), _))
    ));
}

#[test]
fn templates_that_do_not_compile_are_refused_with_every_other_problem() {
    let post = TemplateName::new("post").unwrap();
    let engine = FakeTemplates::default().finding(&post, ProblemCode::TemplateSyntax, 1, 4);
    let package = theme()
        .with("templates/notes.txt", b"")
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^9.0\"");
    let found = places(tried(&package, engine));
    assert_eq!(
        found,
        [
            ("extension.toml".to_owned(), ProblemCode::IncompatibleHost),
            (
                "templates/notes.txt".to_owned(),
                ProblemCode::TemplateNotHtml
            ),
            (
                "templates/post.html".to_owned(),
                ProblemCode::TemplateSyntax
            ),
        ]
    );
    let gone = tried(&theme().without("extension.toml"), FakeTemplates::default());
    assert_eq!(places(gone), one("extension.toml", MissingFile));
    let error = try_templates(
        &Shop::new(FakePackageFiles::default()).ports(),
        Path::new(FOLDER),
    );
    assert!(matches!(error, Err(CheckError::NotFound)), "{error:?}");
}

/// specs/025-theme-runtime FR-024, FR-025.
#[test]
fn the_assets_of_a_theme_have_known_types_and_templates_name_only_those() {
    let package = theme()
        .with("assets/js/site.js", b"")
        .with("assets/page.html", b"")
        .with("assets/NOTICE", b"")
        .with(
            "templates/post.html",
            b"{{ asset(\"js/site.js\") }}\n{{ asset(\"site.js\") }}{{ asset(\"page.html\") }}",
        );
    let kind = ProblemCode::AssetType;
    let found = problems(Shop::with(&signed(package)).check(None, None));
    let spots: Vec<_> = found
        .iter()
        .map(|problem| {
            let at = problem.position.map(|at| (at.line, at.column));
            (place(problem), at)
        })
        .collect();
    let file = |path: &str| path.to_owned();
    let missing = ProblemCode::TemplateAssetMissing;
    assert_eq!(
        spots,
        [
            ((file("assets/NOTICE"), kind), None),
            ((file("assets/page.html"), kind), None),
            ((file("templates/post.html"), missing), Some((2, 10))),
            ((file("templates/post.html"), missing), Some((2, 32))),
        ]
    );
    assert!(found.iter().all(|problem| problem.help.is_some()));
    // Also without any template.
    let bare = theme()
        .without("templates/post.html")
        .with("assets/NOTICE", b"");
    assert_eq!(refused(&signed(bare)), one("assets/NOTICE", kind));
}

/// specs/033-child-themes research R2, FR-004, FR-016.
#[test]
fn a_child_has_no_module_and_every_other_theme_has_one() {
    let child = Package::child("acme/harbour", "0.1.0", ("acme/plain", "^1"));
    let whole = child
        .clone()
        .with("templates/footer.html", b"{% nothing reads this alone %}")
        .with("assets/a.css", b"a{}");
    let shop = Shop::with(&signed(whole.clone()));
    let checked = shop.check(None, Some(&policy(&[("acme", &[1])]))).unwrap();
    assert_eq!(checked.files().iter().count(), 3);
    assert_eq!(checked.trust(), Trust::Trusted);
    assert_eq!(shop.templates.compiled().len(), 0);
    assert_eq!(
        refused(&signed(
            child.clone().with("module.wasm", &modules::theme())
        )),
        one("module.wasm", ProblemCode::ChildWithCode)
    );
    assert_eq!(
        refused(&signed(
            Package::theme("acme/plain", "1.0.0").without("module.wasm")
        )),
        one("module.wasm", ProblemCode::MissingFile)
    );
    // Its own files are checked as those of any theme.
    let files = child.with("templates/a.txt", b"").with("assets/a.exe", b"");
    assert_eq!(
        refused(&signed(files)),
        [
            ("assets/a.exe".to_owned(), ProblemCode::AssetType),
            ("templates/a.txt".to_owned(), ProblemCode::TemplateNotHtml),
        ]
    );
    // Its signature counts, whoever its parent is of.
    let publishers = policy(&[("acme", &[2])]);
    let distrusted = Shop::with(&signed(whole.clone())).check(None, Some(&publishers));
    assert_eq!(distrusted.unwrap_err().code(), ProblemCode::UntrustedKey);
    let changed = signed(whole).with("assets/a.css", b"b{}");
    let changed = Shop::with(&changed).check(None, None);
    assert_eq!(changed.unwrap_err().code(), ProblemCode::ChangedFile);
}

/// A name that no file can have counts as an entry, so that a folder of a great many is not read to its end; the name
/// is told with what is wrong with it.
#[test]
fn files_with_names_that_none_can_have_are_told_until_there_are_too_many() {
    let named = |count: usize| {
        let files = signed(plugin()).add_to(FakePackageFiles::default(), Path::new(FOLDER));
        let files = (0..count).fold(files, |files, n| {
            files.with_file(&Path::new(FOLDER).join(format!(".x{n}")), "")
        });
        Shop::new(files).check(None, None)
    };
    let found = problems(named(1));
    assert_eq!(found.len(), 1, "{found:?}");
    let told = "the name of a file in a package ";
    assert!(found[0].message.starts_with(told), "{}", found[0].message);
    assert!(
        found[0].message.len() > told.len() + 5,
        "{}",
        found[0].message
    );
    // The manifest, the module, the list, and the signature are there too.
    let rest = PackageLimits::FILES + 2 - 4;
    assert_eq!(problems(named(rest)).len(), rest);
    assert_eq!(places(named(rest + 1)), one("", ProblemCode::TooManyFiles));
}

/// One file more than there may be is too many also in a package that is not signed.
#[test]
fn an_unsigned_package_has_no_more_files() {
    let with = |count: usize| {
        let whole = as_theme(Package::plugin("a/b", "1.0.0"));
        let whole = (0..count).fold(whole, |package, index| {
            package.with(&format!("assets/{index:04}.css"), b"")
        });
        let folder = Path::new(FOLDER);
        let files = whole.add_to(FakePackageFiles::default(), folder);
        assert_eq!(
            files.entries(folder, usize::MAX).unwrap().found.len(),
            count + 2
        );
        places(Shop::new(files).check(None, None))
    };
    let too_many = one("", ProblemCode::TooManyFiles);
    assert_ne!(with(PackageLimits::FILES - 2), too_many);
    assert_eq!(with(PackageLimits::FILES - 1), too_many);
}

/// The problems of the manifest itself come before those of what it means.
#[test]
fn a_problem_of_the_manifest_is_the_first_of_two() {
    let problem = |code, file: &str| Problem::new(code, Path::new(file), "x");
    let both = Invalid::new(vec![
        problem(ProblemCode::WrongPlace, "a"),
        problem(ProblemCode::InvalidValue, "b"),
    ]);
    let first = first_problem(&both).map(|problem| problem.code);
    assert_eq!(first, Some(ProblemCode::InvalidValue));
}
