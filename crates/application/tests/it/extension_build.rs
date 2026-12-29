//! Contract tests for building a plugin project into its package folder
//! (specs/024-extension-sdk/contracts/library-api.md, research R10, R11).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use application::configuration::Invalid;
use application::extensions::{
    BuildError, BuildPorts, BuildReport, FolderError, ModuleError, RawSettings, ToolchainError,
    build,
};
use domain::content::{FieldRules, Written};
use domain::endpoint::{Endpoint, EndpointName, Endpoints, WrittenEndpoint};
use domain::extension::project::{Built, Language};
use domain::extension::{
    Capability, EventName, ExtensionKind, HostRequirement, Import, Item, ModuleShape, Need,
    PackageLimits, PackagePath,
};
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, ValueName, ValueUse,
};
use domain::service::{Service, ServiceHost, Services};
use domain::setting::{About, SettingDeclaration, SettingDeclarations, SettingName, SettingType};
use domain::template::TemplateLanguage;
use domain::theme::{Route, Routes};
use testkit::fakes::{
    FakeConfigurationFiles, FakeModuleReader, FakePackageFiles, FakeProject, FakeTemplates,
    FakeToolchain, MemoryFolder,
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
        ..RawSettings::default()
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
                emits: BTreeMap::new(),
                listens: BTreeMap::new(),
                endpoints: Endpoints::default(),
                services: Services::default(),
                settings: SettingDeclarations::default(),
                routes: None,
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
    files: FakePackageFiles,
    templates: FakeTemplates,
}

impl Bench {
    fn new(project: FakeProject) -> Self {
        Self {
            toolchain: FakeToolchain::default().with(Path::new(PROJECT), project),
            documents: FakeConfigurationFiles::default().with_flat_documents(),
            modules: FakeModuleReader::default()
                .shaping(&modules::echoing(1), modules::echoing_shape()),
            folder: MemoryFolder::default(),
            files: FakePackageFiles::default(),
            templates: FakeTemplates::default(),
        }
    }

    fn build(&self) -> Result<BuildReport, BuildError> {
        let ports = BuildPorts {
            toolchain: &self.toolchain,
            documents: &self.documents,
            modules: &self.modules,
            folder: &self.folder,
            files: &self.files,
            templates: &self.templates,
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
    assert_eq!(report.language, Some(Language::Rust));
    assert_eq!(report.module_bytes, Some(modules::echoing(1).len()));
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
        assert_eq!(report.language, Some(language));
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

/// The project of a theme that answers everything on one route.
fn theme() -> Bench {
    let module = modules::answering(&[], &["{}"]);
    let routes = Route::parse("GET fallback").map(|route| Routes::new(vec![route]));
    let mut project = project(Language::Rust, raw(), "^0.3.1");
    project.compiled = project.compiled.map(|built| Built {
        module: module.clone(),
        handled: BTreeSet::new(),
        routes: routes.ok().and_then(Result::ok),
        ..built
    });
    let mut bench = Bench::new(project);
    bench.modules = FakeModuleReader::default().shaping(&module, modules::answering_shape());
    bench
}

/// `files` in the project, each with its name as its text.
fn holding(files: &[&str]) -> FakePackageFiles {
    files.iter().fold(FakePackageFiles::default(), |all, file| {
        all.with_file(&Path::new(PROJECT).join(file), file.as_bytes())
    })
}

#[test]
fn a_theme_is_built_with_its_routes_templates_and_assets() -> Result<(), BuildError> {
    let mut bench = theme();
    bench.files = holding(&[
        "templates/page.html",
        "templates/parts/head.html",
        "assets/site.css",
        "src/lib.rs",
    ]);
    let report = bench.build()?;
    assert_eq!(report.presentation, 3);
    let manifest = &report.manifest;
    assert_eq!(manifest.kind, ExtensionKind::Theme);
    assert_eq!(manifest.template_language, Some(TemplateLanguage::Jinja));
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.contains("kind = \"theme\"\nhost_interface = \"^0.3.1\"\n"),
        "{text}"
    );
    assert!(text.contains("routes = [\"GET fallback\"]\n"), "{text}");
    assert!(text.contains("template_language = \"jinja\"\n"), "{text}");
    assert_eq!(
        bench.folder.paths(Path::new(OUT)),
        [
            "assets/site.css",
            "extension.toml",
            "module.wasm",
            "templates/page.html",
            "templates/parts/head.html"
        ]
    );
    assert_eq!(
        bench.file("assets/site.css"),
        Some(b"assets/site.css".to_vec())
    );
    assert_eq!(bench.templates.compiled().len(), 1);
    // One without either has only its module, and no language.
    let bare = theme();
    let report = bare.build()?;
    assert_eq!(
        (report.presentation, report.manifest.template_language),
        (0, None)
    );
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/host-interface.md.
#[test]
fn a_theme_that_shows_the_metadata_needs_a_host_that_has_it() -> Result<(), BuildError> {
    let mut bench = theme();
    let page = Path::new(PROJECT).join("templates/page.html");
    bench.files = FakePackageFiles::default().with_file(&page, b"{{ discovery.head }}");
    let report = bench.build()?;
    assert_eq!(report.manifest.host.to_string(), "^0.3.15");
    assert_eq!(report.notices, []);
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(text.contains("host_interface = \"^0.3.15\"\n"), "{text}");
    Ok(())
}

#[test]
fn the_folders_of_a_plugin_s_project_are_its_own() -> Result<(), BuildError> {
    let mut bench = Bench::new(project(Language::Rust, raw(), "^0.3"));
    bench.files = holding(&["templates/mail.txt", "assets/notes.xyz"]);
    assert_eq!(bench.build()?.presentation, 0);
    assert_eq!(
        bench.folder.paths(Path::new(OUT)),
        ["extension.toml", "module.wasm"]
    );
    Ok(())
}

#[test]
fn templates_and_assets_that_the_host_would_refuse_are_named_in_the_project() {
    let at = |path: &str| Path::new(PROJECT).join(path);
    let large = vec![b'x'; usize::try_from(PackageLimits::FILE).unwrap_or_default() + 1];
    let cases = [
        (
            holding(&["templates/a.txt"]),
            "template-not-html",
            "templates/a.txt",
        ),
        (holding(&["assets/a.xyz"]), "asset-type", "assets/a.xyz"),
        (
            holding(&["assets/con.css"]),
            "bad-file-name",
            "assets/con.css",
        ),
        (
            FakePackageFiles::default().with_link(&at("assets/a.css")),
            "is-link",
            "assets/a.css",
        ),
        (
            FakePackageFiles::default().with_link(&at("templates")),
            "unreadable",
            "templates",
        ),
        (
            FakePackageFiles::default().with_file(&at("assets/a.css"), large.clone()),
            "too-large",
            "assets/a.css",
        ),
    ];
    for (files, code, file) in cases {
        let mut bench = theme();
        bench.files = files;
        let error = bench
            .build()
            .err()
            .unwrap_or(BuildError::Invalid(Invalid::new(Vec::new())));
        assert_eq!(problems(&error), [(code.to_owned(), at(file), None)]);
        assert_eq!(bench.folder.paths(Path::new(OUT)), Vec::<String>::new());
    }
}

#[test]
fn a_theme_has_no_more_files_and_bytes_than_a_package_may() {
    let count = PackageLimits::FILES - 1;
    let both = |assets: usize, templates: usize| {
        let assets = (0..assets).map(|number| format!("assets/{number}.css"));
        let templates = (0..templates).map(|number| format!("templates/{number}.html"));
        let files: Vec<String> = assets.chain(templates).collect();
        holding(&files.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let refused = |files: FakePackageFiles| {
        let mut bench = theme();
        bench.files = files;
        bench.build().err().map(|error| error.reason().to_owned())
    };
    assert_eq!(refused(both(count - 2, 1)), None);
    assert_eq!(
        refused(both(count - 1, 1)).as_deref(),
        Some("too-many-files")
    );
    assert_eq!(
        refused(both(count + 2, 0)).as_deref(),
        Some("too-many-files")
    );
    let file = usize::try_from(PackageLimits::FILE).unwrap_or_default();
    let needed = usize::try_from(PackageLimits::PACKAGE / PackageLimits::FILE).unwrap_or_default();
    let large = (0..=needed).fold(FakePackageFiles::default(), |all, number| {
        let path = Path::new(PROJECT).join(format!("assets/{number}.css"));
        all.with_file(&path, vec![b'x'; file])
    });
    assert_eq!(refused(large).as_deref(), Some("too-large"));
    // The module and the manifest are in the package too: together with them, the files that would just fit do not.
    let full = (0..needed).fold(FakePackageFiles::default(), |all, number| {
        let path = Path::new(PROJECT).join(format!("assets/{number}.css"));
        all.with_file(&path, vec![b'x'; file])
    });
    assert_eq!(refused(full).as_deref(), Some("too-large"));
    // Files with names that a package cannot have are listed too, until there are too many.
    let unusable = |count: usize| {
        let files: Vec<_> = (0..count).map(|n| format!("assets/.x{n}")).collect();
        holding(&files.iter().map(String::as_str).collect::<Vec<_>>())
    };
    assert_eq!(
        refused(unusable(PackageLimits::FILES)).as_deref(),
        Some("bad-file-name")
    );
    assert_eq!(
        refused(unusable(PackageLimits::FILES + 1)).as_deref(),
        Some("too-many-files")
    );
}

/// specs/026-plugin-response-proposals/contracts/sdk.md, *Build*.
#[test]
fn what_a_project_says_of_scripts_and_themes_is_checked() {
    let settings = RawSettings {
        scripts: vec!["https://stats.example/js/".to_owned()],
        accepts: vec![("scripts".to_owned(), Some(false))],
        ..raw()
    };
    let refused = Bench::new(project(Language::Rust, settings, "^0.3")).build();
    let file = Path::new(PROJECT).join("Cargo.toml");
    let problem = |code: &str, setting: &str| {
        let setting = format!("package.metadata.whispercms.{setting}");
        (code.to_owned(), file.clone(), Some(setting))
    };
    assert_eq!(
        refused.as_ref().err().map(problems),
        Some(vec![
            problem("invalid-value", "scripts"),
            problem("plugin-accepts", "accepts"),
        ])
    );
    // specs/032-default-theme.
    let settings = RawSettings {
        templates: r#"{"hierarchy": true}"#.parse().ok(),
        ..raw()
    };
    let refused = Bench::new(project(Language::Rust, settings, "^0.3")).build();
    assert_eq!(
        refused.as_ref().err().map(problems),
        Some(vec![problem("plugin-templates", "templates")])
    );
    let settings = RawSettings {
        accepts: vec![("footer".to_owned(), Some(false))],
        ..raw()
    };
    let refused = Bench::new(project(Language::Rust, settings, "^0.3")).build();
    assert_eq!(
        refused.as_ref().err().map(problems),
        Some(vec![problem("unknown-setting", "accepts")])
    );
}

/// `count` events that a plugin emits, called `a0`, `a1`, and so on.
fn emitting(count: usize) -> BTreeMap<LocalEventName, Declaration> {
    (0..count)
        .filter_map(|one| LocalEventName::new(&format!("a{one}")).ok())
        .map(|name| (name, Declaration::default()))
        .collect()
}

/// specs/081-plugin-events/contracts/sdk.md, *Build*: the manifest says what the module does.
#[test]
fn the_manifest_has_the_events_of_plugins_that_the_module_says() {
    let used = ValueName::new("product")
        .ok()
        .zip(ValueUse::parse("text[]?").ok());
    let shape = EventShape::new(used).unwrap();
    let paid = PluginEventName::parse("acme/till:paid").unwrap();
    let mut settings = raw();
    settings.optional = vec!["acme/till:paid".to_owned(), "log".to_owned()];
    let telling = |emits: usize| {
        let mut project = project(Language::Rust, settings.clone(), "^0.3");
        project.compiled = project.compiled.map(|built| Built {
            handled: BTreeSet::new(),
            emits: emitting(emits),
            listens: BTreeMap::from([(paid.clone(), shape.clone())]),
            ..built
        });
        Bench::new(project).build()
    };
    let manifest = telling(50).unwrap().manifest;
    assert_eq!(manifest.emits, emitting(50));
    let listens = manifest.listens.get(&paid).unwrap();
    assert_eq!((listens.need, &listens.shape), (Need::Optional, &shape));
    assert_eq!(manifest.host.to_string(), "^0.3.3");
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    let expected = [
        (Capability::EmitEvents, Need::Required),
        (Capability::Log, Need::Optional),
        (Capability::ObserveRequests, Need::Optional),
    ];
    assert_eq!(requests, expected);
    let error = telling(51).unwrap_err();
    assert_eq!(problems(&error).len(), 1, "{error}");
}

/// specs/027-plugin-endpoints FR-023.
#[test]
fn a_build_declares_the_endpoints_and_requests_what_they_need() -> Result<(), BuildError> {
    let written = WrittenEndpoint {
        method: Some("GET"),
        path: Some("events.ics"),
        ..WrittenEndpoint::default()
    };
    let name = EndpointName::new("calendar").ok();
    let all = BTreeMap::from_iter(name.zip(Endpoint::read(&written).ok()));
    let endpoints = Endpoints::new(all).unwrap_or_default();
    let mut project = project(Language::Rust, raw(), "^0.3.4");
    if let Ok(built) = &mut project.compiled {
        built.module = modules::replying("{}", b"");
        built.handled = BTreeSet::new();
        built.endpoints = endpoints.clone();
    }
    let mut bench = Bench::new(project);
    bench.modules = FakeModuleReader::default()
        .shaping(&modules::replying("{}", b""), modules::replying_shape());
    let report = bench.build()?;
    assert_eq!(report.manifest.endpoints, endpoints);
    let capability = report
        .manifest
        .capabilities
        .get(&Capability::ServeEndpoints);
    assert_eq!(capability, Some(&Need::Required));
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.contains("[endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n"),
        "{text}"
    );
    Ok(())
}

/// specs/028-outbound-network FR-028.
#[test]
fn a_build_declares_the_services_and_requests_what_they_need() -> Result<(), BuildError> {
    let host = ServiceHost::parse("api.mail.example").ok();
    let all = BTreeMap::from_iter(host.zip(Some(Service::default())));
    let services = Services::new(all).unwrap_or_default();
    let mut project = project(Language::Rust, raw(), "^0.3.5");
    let module = modules::text("(module (func (export \"whispercms_outcome\") (param i32 i32)))");
    if let Ok(built) = &mut project.compiled {
        built.module.clone_from(&module);
        built.services = services.clone();
    }
    let mut bench = Bench::new(project);
    let mut shape = modules::outcome_shape();
    let event = shape
        .exports
        .first()
        .map(|(_, item)| ("whispercms_event".to_owned(), item.clone()));
    shape.exports.extend(event);
    bench.modules = FakeModuleReader::default().shaping(&module, shape);
    let report = bench.build()?;
    assert_eq!(report.manifest.services, services);
    let capability = report.manifest.capabilities.get(&Capability::CallServices);
    assert_eq!(capability, Some(&Need::Required));
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.contains("\n[services.\"api.mail.example\"]\n"),
        "{text}"
    );
    Ok(())
}

/// specs/029-extension-configuration FR-017.
#[test]
fn a_build_declares_the_settings_and_requests_to_read_them() -> Result<(), BuildError> {
    let days = SettingName::new("days").and_then(|name| {
        let of = (SettingType::Integer, false);
        let rules = FieldRules::default();
        SettingDeclaration::single(
            name,
            About::default(),
            of,
            rules,
            Some(&Written::Integer(14)),
        )
    });
    let settings = SettingDeclarations::new(days.into_iter().collect()).unwrap_or_default();
    let mut project = project(Language::Rust, raw(), "^0.3");
    if let Ok(built) = &mut project.compiled {
        built.settings = settings.clone();
    }
    let bench = Bench::new(project);
    let report = bench.build()?;
    assert_eq!(report.manifest.settings, settings);
    let capability = report.manifest.capabilities.get(&Capability::ReadSettings);
    assert_eq!(capability, Some(&Need::Required));
    assert_eq!(report.manifest.host.to_string(), "^0.3.6");
    let text = bench.file(PackagePath::MANIFEST).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.contains("\n[settings.days]\ntype = \"integer\"\ndefault = 14\n"),
        "{text}"
    );
    Ok(())
}
