//! Contract tests for building a plugin project into its package folder
//! (specs/024-extension-sdk/contracts/library-api.md, research R10, R11).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use application::configuration::Invalid;
use application::extensions::{
    BuildError, BuildPorts, BuildReport, FolderError, ModuleError, RawSettings, ToolchainError,
    build,
};
use domain::extension::project::{Built, Language};
use domain::extension::{
    Capability, EventName, HostRequirement, Import, Item, ModuleShape, Need, PackagePath,
};
use testkit::fakes::{
    FakeConfigurationFiles, FakeModuleReader, FakeProject, FakeToolchain, MemoryFolder,
};
use testkit::packages::modules;

const PROJECT: &str = "/work/hello";
const OUT: &str = "/work/hello/package";

fn raw() -> RawSettings {
    RawSettings {
        id: Some("acme/hello".to_owned()),
        version: Some("0.1.0".to_owned()),
        name: Some("Hello".to_owned()),
        description: Some("Says hello.".to_owned()),
        license: Some("Apache-2.0".to_owned()),
        homepage: None,
        optional: Vec::new(),
    }
}

/// A project of `language` with `settings`, built into the module that echoes every event.
fn project(language: Language, settings: RawSettings, host: &str) -> FakeProject {
    FakeProject {
        language: Ok(language),
        settings: Ok(settings),
        compiled: HostRequirement::parse(host)
            .map(|host_interface| Built {
                module: modules::echoing(1),
                handled: BTreeSet::from([EventName::RequestReceived]),
                host_interface,
            })
            .map_err(|error| ToolchainError::Refused {
                reason: error.to_string(),
            }),
    }
}

/// What the build uses, around one project.
struct Bench {
    toolchain: FakeToolchain,
    documents: FakeConfigurationFiles,
    modules: FakeModuleReader,
    folder: MemoryFolder,
}

impl Bench {
    fn new(project: FakeProject) -> Self {
        Self {
            toolchain: FakeToolchain::default().with(Path::new(PROJECT), project),
            documents: FakeConfigurationFiles::default().with_flat_documents(),
            modules: FakeModuleReader::default()
                .shaping(&modules::echoing(1), modules::echoing_shape()),
            folder: MemoryFolder::default(),
        }
    }

    fn build(&self) -> Result<BuildReport, BuildError> {
        let ports = BuildPorts {
            toolchain: &self.toolchain,
            documents: &self.documents,
            modules: &self.modules,
            folder: &self.folder,
        };
        build(&ports, Path::new(PROJECT), Path::new(OUT))
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.folder.file(Path::new(OUT), path)
    }
}

/// The code, file, and setting of each problem of `error`.
fn problems(error: &BuildError) -> Vec<(String, PathBuf, Option<String>)> {
    let BuildError::Invalid(Invalid { files }) = error else {
        return vec![(
            "not invalid".to_owned(),
            PathBuf::new(),
            Some(error.to_string()),
        )];
    };
    files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .map(|problem| {
            let code = problem.code.as_str().to_owned();
            (code, problem.file.clone(), problem.setting.clone())
        })
        .collect()
}

#[test]
fn a_build_writes_the_manifest_from_the_module_and_never_seals() -> Result<(), BuildError> {
    let bench = Bench::new(project(Language::Rust, raw(), "^0.3"));
    let out = Path::new(OUT);
    bench.folder.put(out, PackagePath::LIST, b"stale");
    bench.folder.put(out, PackagePath::SIGNATURE, b"stale");
    let report = bench.build()?;
    assert_eq!(report.package, out);
    assert_eq!(report.language, Language::Rust);
    assert_eq!(report.module_bytes, modules::echoing(1).len());
    assert_eq!(
        report.manifest.events,
        BTreeSet::from([EventName::RequestReceived])
    );
    assert_eq!(
        report.manifest.capabilities.into_iter().collect::<Vec<_>>(),
        [
            (Capability::Log, Need::Required),
            (Capability::ObserveRequests, Need::Required)
        ]
    );
    assert_eq!(
        bench.folder.paths(out),
        [PackagePath::MANIFEST, PackagePath::MODULE],
        "the list of files and its signature no longer fit, and are removed"
    );
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.starts_with("schema = 1\nid = \"acme/hello\"\n"),
        "{text}"
    );
    assert!(text.contains("events = [\"request.received\"]\n"), "{text}");
    assert_eq!(bench.file(PackagePath::MODULE), Some(modules::echoing(1)));
    assert_eq!(bench.toolchain.compiled(), [PathBuf::from(PROJECT)]);
    Ok(())
}

#[test]
fn two_builds_write_the_same_bytes() -> Result<(), BuildError> {
    for language in Language::ALL {
        let bench = Bench::new(project(language, raw(), "^0.3"));
        bench.build()?;
        let first = [PackagePath::MANIFEST, PackagePath::MODULE].map(|path| bench.file(path));
        let report = bench.build()?;
        assert_eq!(report.language, language);
        let second = [PackagePath::MANIFEST, PackagePath::MODULE].map(|path| bench.file(path));
        assert_eq!(first, second);
    }
    Ok(())
}

#[test]
fn settings_problems_have_the_manifests_codes_and_name_their_setting() {
    let mut settings = raw();
    settings.id = Some("hello".to_owned());
    settings.version = None;
    settings.homepage = Some("https://me:secret@example.com/".to_owned());
    settings.optional = vec!["logs".to_owned()];
    for (language, file, sources) in [
        (
            Language::Rust,
            "Cargo.toml",
            [
                "package.metadata.whispercms.id",
                "package.version",
                "package.homepage",
                "package.metadata.whispercms.optional",
            ],
        ),
        (
            Language::AssemblyScript,
            "package.json",
            [
                "whispercms.id",
                "version",
                "homepage",
                "whispercms.optional",
            ],
        ),
    ] {
        let bench = Bench::new(project(language, settings.clone(), "^0.3"));
        let error = bench
            .build()
            .err()
            .unwrap_or(BuildError::Folder(FolderError::Io {
                path: PathBuf::new(),
                reason: "built".to_owned(),
            }));
        let file = Path::new(PROJECT).join(file);
        let codes = [
            "invalid-value",
            "missing-setting",
            "credential-in-address",
            "unknown-capability",
        ];
        let expected: Vec<_> = codes
            .iter()
            .zip(sources)
            .map(|(code, source)| ((*code).to_owned(), file.clone(), Some(source.to_owned())))
            .collect();
        assert_eq!(problems(&error), expected);
        assert_eq!(error.reason(), "invalid-value");
        assert_eq!(
            bench.toolchain.compiled(),
            Vec::<PathBuf>::new(),
            "nothing is compiled"
        );
        assert_eq!(bench.folder.paths(Path::new(OUT)), Vec::<String>::new());
    }
}

#[test]
fn an_optional_capability_that_the_module_does_not_use_is_refused() {
    let mut settings = raw();
    settings.optional = vec!["log".to_owned()];
    let mut quiet = project(Language::Rust, settings, "^0.3");
    let module = modules::small();
    quiet.compiled = quiet.compiled.map(|built| Built {
        module: module.clone(),
        handled: BTreeSet::new(),
        ..built
    });
    let mut bench = Bench::new(quiet);
    bench.modules = FakeModuleReader::default().shaping(&module, ModuleShape::default());
    let error = bench.build().err();
    let Some(BuildError::Invalid(Invalid { files })) = &error else {
        panic!("{error:?}");
    };
    let messages: Vec<&str> = files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .map(|problem| problem.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "`package.metadata.whispercms.optional` names `log`, which the module does not use; delete it"
        ]
    );
}

#[test]
fn a_module_the_host_would_refuse_is_refused_for_the_same_reason() {
    let refusals = [
        (ModuleError::StartSection, "start-section"),
        (
            ModuleError::MemoryTooLarge { pages: 1_000 },
            "memory-too-large",
        ),
        (
            ModuleError::Invalid {
                offset: 9,
                reason: "SIMD support is not enabled".to_owned(),
            },
            "bad-module",
        ),
    ];
    for (refusal, code) in refusals {
        let mut bench = Bench::new(project(Language::Rust, raw(), "^0.3"));
        bench.modules = FakeModuleReader::default().refusing(&modules::echoing(1), refusal);
        let error = bench
            .build()
            .err()
            .unwrap_or(BuildError::Invalid(Invalid::new(Vec::new())));
        let module = Path::new(OUT).join(PackagePath::MODULE);
        assert_eq!(problems(&error), [(code.to_owned(), module, None)]);
        assert_eq!(error.reason(), code);
        assert_eq!(bench.folder.paths(Path::new(OUT)), Vec::<String>::new());
    }
    let mut unknown = modules::echoing_shape();
    unknown.imports.push(Import {
        module: "env".to_owned(),
        name: "abort".to_owned(),
        item: Item::Function("(i32) -> ()".to_owned()),
    });
    let mut bench = Bench::new(project(Language::AssemblyScript, raw(), "^0.3"));
    bench.modules = FakeModuleReader::default().shaping(&modules::echoing(1), unknown);
    let error = bench
        .build()
        .err()
        .unwrap_or(BuildError::Invalid(Invalid::new(Vec::new())));
    assert_eq!(error.reason(), "unknown-import");
    let mut bench = Bench::new(project(Language::Rust, raw(), "^0.3"));
    bench.modules = FakeModuleReader::default();
    let error = bench
        .build()
        .err()
        .unwrap_or(BuildError::Invalid(Invalid::new(Vec::new())));
    assert_eq!(
        error.reason(),
        "events-without-handler",
        "a module without `whispercms_event` cannot have the events it handles"
    );
}

#[test]
fn an_sdk_for_another_host_interface_is_refused() {
    for host in ["^9", "^0.1"] {
        let bench = Bench::new(project(Language::Rust, raw(), host));
        let error = bench
            .build()
            .err()
            .unwrap_or(BuildError::Invalid(Invalid::new(Vec::new())));
        let module = Path::new(OUT).join(PackagePath::MODULE);
        let expected = (
            "incompatible-host".to_owned(),
            module,
            Some("host_interface".to_owned()),
        );
        assert_eq!(problems(&error), [expected], "{host}");
    }
}

#[test]
fn what_the_toolchain_or_the_folder_refuses_is_passed_on() {
    let refused = Bench::new(FakeProject::refused("both `Cargo.toml` and `package.json`"));
    let error = refused.build().err();
    assert_eq!(error.as_ref().map(BuildError::reason), Some("refused"));
    let mut nowhere = Bench::new(project(Language::Rust, raw(), "^0.3"));
    nowhere.toolchain = FakeToolchain::default();
    let error = nowhere.build().err();
    assert_eq!(
        error,
        Some(BuildError::Toolchain(ToolchainError::NoProject {
            project: PathBuf::from(PROJECT)
        }))
    );
    assert_eq!(error.as_ref().map(BuildError::reason), Some("no-project"));
    for (failure, reason) in [
        (
            ToolchainError::Missing {
                tool: "cargo".to_owned(),
                install: "install Rust".to_owned(),
            },
            "missing-tool",
        ),
        (
            ToolchainError::Failed {
                output: "error[E0308]: mismatched types".to_owned(),
            },
            "compile-failed",
        ),
    ] {
        let mut broken = project(Language::Rust, raw(), "^0.3");
        broken.compiled = Err(failure.clone());
        let error = Bench::new(broken).build().err();
        assert_eq!(error, Some(BuildError::Toolchain(failure)));
        assert_eq!(error.as_ref().map(BuildError::reason), Some(reason));
    }
    let mut unread = project(Language::Rust, raw(), "^0.3");
    unread.settings = Err(ToolchainError::Missing {
        tool: "cargo".to_owned(),
        install: "install Rust".to_owned(),
    });
    let unread = Bench::new(unread);
    let error = unread.build().err();
    assert_eq!(error.as_ref().map(BuildError::reason), Some("missing-tool"));
    assert_eq!(unread.toolchain.compiled(), Vec::<PathBuf>::new());
    let occupied = Bench::new(project(Language::Rust, raw(), "^0.3"));
    occupied.folder.put(Path::new(OUT), "notes.txt", b"mine");
    let error = occupied.build().err();
    assert_eq!(error.as_ref().map(BuildError::reason), Some("occupied"));
    assert_eq!(occupied.file("notes.txt"), Some(b"mine".to_vec()));
    let mut failing = Bench::new(project(Language::Rust, raw(), "^0.3"));
    failing.folder = MemoryFolder::failing();
    let error = failing.build().err();
    assert_eq!(error.as_ref().map(BuildError::reason), Some("io"));
}

#[test]
fn a_manifest_that_does_not_read_back_is_not_written() {
    let mut bench = Bench::new(project(Language::Rust, raw(), "^0.3"));
    bench.documents = FakeConfigurationFiles::default();
    let error = bench.build().err();
    assert!(matches!(error, Some(BuildError::Invalid(_))), "{error:?}");
    assert_eq!(bench.folder.paths(Path::new(OUT)), Vec::<String>::new());
}
