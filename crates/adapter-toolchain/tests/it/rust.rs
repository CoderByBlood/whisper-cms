//! Building Rust projects with `cargo` (specs/024-extension-sdk research R2, R11, R20).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use adapter_toolchain::Compilers;
use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::endpoint::SeenHeader;
use domain::extension::project::{Built, Language};
use domain::extension::{EventName, ShownText};
use domain::plugin_event::{LocalEventName, PluginEventName};
use domain::setting::SettingDeclaration;

use crate::support::{decides_about_the_sitemap, fixture, host_functions, scratch, shape, write};

fn compile(project: &Path) -> Result<Built, ToolchainError> {
    Compilers::new().compile(project, Language::Rust)
}

fn output(result: Result<Built, ToolchainError>) -> String {
    match result {
        Err(ToolchainError::Failed { output }) => output,
        other => format!("not a failure: {:?}", other.map(|built| built.handled)),
    }
}

/// A package of its own workspace in `root`, with `manifest` after its `[package]` table, and
/// `source` as its `src/lib.rs`.
fn package(root: &Path, manifest: &str, source: &str) -> Result<(), String> {
    let cargo = format!(
        "[package]\nname = \"scratch\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{manifest}\n\
         [workspace]\n"
    );
    let lock = "version = 4\n\n[[package]]\nname = \"scratch\"\nversion = \"0.1.0\"\n";
    write(
        root,
        &[
            ("Cargo.toml", &cargo),
            ("Cargo.lock", lock),
            ("src/lib.rs", source),
        ],
    )
}

#[test]
fn settings_come_from_the_cargo_manifest() -> Result<(), ToolchainError> {
    let compilers = Compilers::default();
    let optional = compilers.settings(&fixture("rust", "optional"), Language::Rust)?;
    assert_eq!(optional.optional, ["log"]);
    assert_eq!(optional.id.as_deref(), Some("fixtures/optional"));
    let root = scratch().map_err(|reason| ToolchainError::Refused { reason })?;
    let odd = "description = \"Odd.\"\n[package.metadata.whispercms]\nid = 5\noptional = 7\n";
    package(root.path(), odd, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(
        settings,
        RawSettings {
            id: Some("5".to_owned()),
            version: Some("0.1.0".to_owned()),
            description: Some("Odd.".to_owned()),
            optional: vec!["7".to_owned()],
            ..RawSettings::default()
        },
        "a value of another type is shown as it is, for the check of settings to refuse"
    );
    let listed = "[package.metadata.whispercms]\noptional = [1, \"log\"]\n";
    package(root.path(), listed, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.optional, ["1", "log"]);
    assert_eq!(settings.id, None);
    let ruled = "[package.metadata.whispercms]\nscripts = [\"https://a.example/\"]\n\
                 accepts = { scripts = false, status = 1 }\n";
    package(root.path(), ruled, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.scripts, ["https://a.example/"]);
    let accepts = [
        ("scripts".to_owned(), Some(false)),
        ("status".to_owned(), None),
    ];
    assert_eq!(settings.accepts, accepts);
    let of_feeds = "[package.metadata.whispercms.accepts]\nfeeds = { entry = false, status = 1 }\n";
    package(root.path(), of_feeds, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    let accepts = [
        ("feeds.entry".to_owned(), Some(false)),
        ("feeds.status".to_owned(), None),
    ];
    assert_eq!(settings.accepts, accepts);
    let unruled = "[package.metadata.whispercms]\naccepts = true\n";
    package(root.path(), unruled, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.accepts, [("true".to_owned(), None)]);
    Ok(())
}

/// specs/036-content-components contracts/sdk.md: components come from the project, read as those of a manifest.
#[test]
fn components_come_from_the_cargo_manifest() -> Result<(), String> {
    let compilers = Compilers::default();
    let root = scratch()?;
    let read = |components: &str| -> Result<_, String> {
        package(
            root.path(),
            &format!("[package.metadata.whispercms]\n{components}"),
            "",
        )?;
        Ok(compilers.settings(root.path(), Language::Rust))
    };
    let key = "components.key = { description = \"A key\", inside = true, form = \"<div>{{ inside }}</div>\" }\n";
    let settings = read(key)?.map_err(|error| format!("{error:?}"))?;
    let names: Vec<_> = settings
        .components
        .all()
        .iter()
        .map(|one| one.name().as_str())
        .collect();
    assert_eq!(names, ["key"]);
    let reason = "`package.metadata.whispercms.components` must be a table, but is an integer; expected a table";
    let refused = ToolchainError::Refused {
        reason: reason.to_owned(),
    };
    assert_eq!(read("components = 1\n")?, Err(refused));
    Ok(())
}

/// specs/037-media-references contracts/sdk.md: so do media.
#[test]
fn media_come_from_the_cargo_manifest() -> Result<(), String> {
    let compilers = Compilers::default();
    let root = scratch()?;
    let read = |media: &str| -> Result<_, String> {
        let text = format!("[package.metadata.whispercms]\n{media}");
        package(root.path(), &text, "")?;
        Ok(compilers.settings(root.path(), Language::Rust))
    };
    let good = "media = { description = \"Photos\", address = \"https://a.example/{name}\" }\n";
    let settings = read(good)?.map_err(|error| format!("{error:?}"))?;
    let hosts = settings
        .media
        .as_ref()
        .map(domain::media::MediaProvider::hosts);
    assert_eq!(hosts, Some(["a.example"].into()));
    let reason =
        "`package.metadata.whispercms.media` must be a table, but is an integer; expected a table";
    let refused = ToolchainError::Refused {
        reason: reason.to_owned(),
    };
    assert_eq!(read("media = 1\n")?, Err(refused));
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/configuration.md: so do rules for crawlers.
#[test]
fn rules_for_crawlers_come_from_the_cargo_manifest() -> Result<(), String> {
    let compilers = Compilers::default();
    let root = scratch()?;
    let read = |rules: &str| -> Result<_, String> {
        let text = format!("[package.metadata.whispercms.discovery]\n{rules}");
        package(root.path(), &text, "")?;
        Ok(compilers.settings(root.path(), Language::Rust))
    };
    let good = "disallow = [\"/cart/\"]\ncrawlers.GPTBot = { disallow = [\"/\"] }\n";
    let settings = read(good)?.map_err(|error| format!("{error:?}"))?;
    assert_eq!(settings.crawlers.all().disallow().len(), 1);
    assert_eq!(settings.crawlers.named().len(), 1);
    let Err(ToolchainError::Refused { reason }) = read("allow = [\"/a/\"]\n")? else {
        return Err("an unknown setting was read".to_owned());
    };
    let setting = "`package.metadata.whispercms.discovery.allow`";
    assert!(reason.contains(setting), "{reason}");
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/sdk.md: only a module with these handlers can answer about the sitemap.
#[test]
fn plugins_and_themes_decide_about_the_sitemap() -> Result<(), ToolchainError> {
    decides_about_the_sitemap("rust", compile)
}

#[test]
fn a_plugin_compiles_to_a_module_that_the_host_accepts() -> Result<(), ToolchainError> {
    let built = compile(&fixture("rust", "two"))?;
    assert_eq!(
        built.handled,
        BTreeSet::from([EventName::RequestReceived, EventName::SystemStarted])
    );
    assert_eq!(built.host_interface.to_string(), "^0.3");
    let (imports, exports, start) = shape(&built.module);
    assert_eq!(imports, host_functions());
    assert_eq!(exports, ["memory", "whispercms_event"]);
    assert!(!start);
    let again = compile(&fixture("rust", "two"))?;
    assert_eq!(
        again.module, built.module,
        "the same project gives the same module"
    );
    Ok(())
}

#[test]
fn a_module_exports_only_the_entries_that_the_plugin_has() -> Result<(), ToolchainError> {
    let none = compile(&fixture("rust", "none"))?;
    assert_eq!(none.handled, BTreeSet::new());
    assert_eq!(shape(&none.module).1, ["memory"]);
    let start = compile(&fixture("rust", "start"))?;
    assert_eq!(shape(&start.module).1, ["memory", "whispercms_start"]);
    Ok(())
}

/// Checks that the compiler's error for the fixture `project` has all of `words`.
fn mistaken(project: &str, words: [&str; 2]) {
    let said = output(compile(&fixture("rust", project)));
    for word in words {
        assert!(said.contains(word), "{project}: {said}");
    }
}

#[test]
fn an_unknown_event_in_the_table_of_handlers_is_the_compilers_error_naming_it() {
    mistaken("broken-unknown-event", ["E0560", "request_recieved"]);
}

#[test]
fn a_handler_of_other_data_is_the_compilers_error_naming_it() {
    mistaken("broken-wrong-data", ["E0308", "on_request"]);
}

#[test]
fn two_handlers_of_an_event_are_the_compilers_error_naming_it() {
    mistaken("broken-twice", ["E0062", "request_received"]);
}

#[test]
fn what_cannot_be_built_is_said() -> Result<(), String> {
    let missing = Compilers::with_programs("/no/such/cargo", "node")
        .settings(&fixture("rust", "hello"), Language::Rust);
    assert_eq!(
        missing,
        Err(ToolchainError::Missing {
            tool: "/no/such/cargo".to_owned(),
            install: "install Rust from https://rustup.rs".to_owned()
        })
    );
    let workspace = compile(&fixture("rust", ""));
    let refused = |result: &Result<Built, ToolchainError>, words: &str| match result {
        Err(ToolchainError::Refused { reason }) => reason.contains(words),
        _ => false,
    };
    assert!(
        refused(&workspace, "is a workspace"),
        "{:?}",
        workspace.err()
    );
    let root = scratch()?;
    package(root.path(), "", "")?;
    let rlib = compile(root.path());
    assert!(refused(&rlib, "must make a `cdylib`"), "{:?}", rlib.err());
    package(root.path(), "[lib]\ncrate-type = [\"cdylib\"]\n", "")?;
    let plain = compile(root.path());
    assert!(
        refused(&plain, "not built with the WhisperCMS SDK"),
        "{:?}",
        plain.err()
    );
    write(
        root.path(),
        &[(
            ".cargo/config.toml",
            "[target.wasm32-unknown-unknown]\nrustflags = [\"--sysroot=/no/such/sysroot\"]\n",
        )],
    )?;
    let untargeted = compile(root.path());
    assert_eq!(
        untargeted.err(),
        Some(ToolchainError::Missing {
            tool: "the Rust target `wasm32-unknown-unknown`".to_owned(),
            install: "install it with `rustup target add wasm32-unknown-unknown`".to_owned()
        })
    );
    // Without a lock file, the build writes one, which later builds keep to.
    let unlocked = scratch()?;
    package(unlocked.path(), "[lib]\ncrate-type = [\"cdylib\"]\n", "")?;
    std::fs::remove_file(unlocked.path().join("Cargo.lock")).map_err(|error| error.to_string())?;
    let first = compile(unlocked.path());
    assert!(
        refused(&first, "not built with the WhisperCMS SDK"),
        "{:?}",
        first.err()
    );
    assert!(unlocked.path().join("Cargo.lock").is_file());
    write(root.path(), &[("Cargo.toml", "[package\n")])?;
    let unreadable = output(compile(root.path()));
    assert!(unreadable.contains("Cargo.toml"), "{unreadable}");
    Ok(())
}

/// What is built of a crate without the SDK whose module has the section `whispercms-sdk` with `lines`
/// after the first.
fn with_section(root: &Path, lines: &str) -> Result<Built, ToolchainError> {
    let section = format!("host-interface=^0.3\n{lines}");
    let source = format!(
        "#[used]\n#[unsafe(link_section = \"whispercms-sdk\")]\n\
         static SECTION: [u8; {}] = *b{section:?};\n",
        section.len()
    );
    package(root, "[lib]\ncrate-type = [\"cdylib\"]\n", &source)
        .map_err(|reason| ToolchainError::Refused { reason })?;
    compile(root)
}

/// Panic messages name source files. None may tell where the project is on its author's machine, also
/// not those of a crate that `cargo vendor` copied into it.
#[test]
fn a_module_does_not_name_the_folder_of_its_project() -> Result<(), String> {
    let root = scratch()?;
    let source = "#[used]\n#[unsafe(link_section = \"whispercms-sdk\")]\n\
                  static SECTION: [u8; 20] = *b\"host-interface=^0.3\\n\";\n\
                  #[unsafe(no_mangle)]\npub extern \"C\" fn whispercms_start(at: usize) -> u8 {\n\
                  helper::pick(b\"abc\", at) + b\"def\"[at]\n}\n";
    write(
        root.path(),
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"scratch\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                 [lib]\ncrate-type = [\"cdylib\"]\n[dependencies]\nhelper = \"0.1\"\n\
                 [workspace]\n",
            ),
            ("src/lib.rs", source),
            (
                ".cargo/config.toml",
                "[source.crates-io]\nreplace-with = \"copied\"\n[source.copied]\ndirectory = \"vendor\"\n",
            ),
            ("vendor/helper/.cargo-checksum.json", "{\"files\": {}}"),
            (
                "vendor/helper/Cargo.toml",
                "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "vendor/helper/src/lib.rs",
                "#[inline(never)]\npub fn pick(from: &[u8], at: usize) -> u8 {\n    from[at]\n}\n",
            ),
        ],
    )?;
    let built = compile(root.path()).map_err(|error| error.to_string())?;
    let module = String::from_utf8_lossy(&built.module);
    let folder = root.path().file_name().unwrap_or_default();
    let folder = folder.to_string_lossy();
    assert!(!folder.is_empty() && !module.contains(&*folder), "{folder}");
    for file in ["src/lib.rs", "vendor/helper/src/lib.rs"] {
        let named = file.replace('/', std::path::MAIN_SEPARATOR_STR);
        assert!(module.contains(&named), "{named}");
    }
    Ok(())
}

/// What plugins of one workspace share is compiled once.
#[test]
fn a_second_plugin_reuses_what_the_first_one_needed() -> Result<(), String> {
    let root = scratch()?;
    let plugin = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [lib]\ncrate-type = [\"cdylib\"]\n[dependencies]\nshared = {{ path = \"../shared\" }}\n"
        )
    };
    let shared = "[package]\nname = \"shared\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    write(
        root.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"one\", \"two\"]\nresolver = \"3\"\n",
            ),
            ("one/Cargo.toml", &plugin("one")),
            ("one/src/lib.rs", ""),
            ("two/Cargo.toml", &plugin("two")),
            ("two/src/lib.rs", ""),
            ("shared/Cargo.toml", shared),
            ("shared/src/lib.rs", ""),
        ],
    )?;
    let mut times = Vec::new();
    for name in ["one", "two"] {
        let built = compile(&root.path().join(name)).err();
        let said = built.map_or_else(String::new, |error| error.to_string());
        assert!(said.contains("not built with the WhisperCMS SDK"), "{said}");
        times.push(written(&root.path().join("target"), "libshared"));
    }
    assert_eq!(times[0].len(), 1);
    assert_eq!(times[0], times[1]);
    Ok(())
}

/// When each library below `top` whose name starts with `name` was written.
fn written(top: &Path, name: &str) -> Vec<(PathBuf, Option<SystemTime>)> {
    let mut folders = vec![top.to_path_buf()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, file) = (entry.path(), entry.file_name());
            let file = file.to_string_lossy();
            if path.is_dir() {
                folders.push(path);
            } else if file.starts_with(name) && file.ends_with(".rlib") {
                let time = entry.metadata().and_then(|about| about.modified());
                found.push((path, time.ok()));
            }
        }
    }
    found.sort();
    found
}

/// specs/081-plugin-events/contracts/sdk.md: what the section says of events of plugins.
#[test]
fn the_section_says_what_a_plugin_emits_and_listens_to() -> Result<(), String> {
    let root = scratch()?;
    let lines = "system.started\nemits a.b\nabout \nabout  What   it\nabout  means. \nabout \nabout More.\n\
                 value note text[]?\nemits a\nlistens acme/till:paid\nabout Unused.\nvalue amount number\n";
    let built = with_section(root.path(), lines).map_err(|error| error.to_string())?;
    assert_eq!(built.handled, BTreeSet::from([EventName::SystemStarted]));
    let values = |shape: &domain::plugin_event::EventShape| -> Vec<String> {
        let values = shape.values().iter();
        values.map(|(name, of)| format!("{name} {of}")).collect()
    };
    let emits: Vec<_> = built
        .emits
        .iter()
        .map(|(name, event)| {
            let about = event.description.as_ref().map(ShownText::as_str);
            (LocalEventName::as_str(name), about, values(&event.shape))
        })
        .collect();
    let note = vec!["note text[]?".to_owned()];
    assert_eq!(
        emits,
        [("a", None, vec![]), ("a.b", Some("What it means."), note)]
    );
    let listens: Vec<_> = built
        .listens
        .iter()
        .map(|(name, shape)| (PluginEventName::to_string(name), values(shape)))
        .collect();
    let amount = vec!["amount number".to_owned()];
    assert_eq!(listens, [("acme/till:paid".to_owned(), amount)]);
    Ok(())
}

#[test]
fn events_that_no_manifest_can_have_are_refused_naming_them() -> Result<(), String> {
    let root = scratch()?;
    let long = format!("emits a\nabout {}\n", "x".repeat(2000));
    let many: Vec<_> = (0..51).map(|one| format!("value a{one} text\n")).collect();
    let many = format!("listens acme/till:paid\n{}", many.concat());
    let cases = [
        (
            "emits A\n",
            "the event `A` is refused: its name must be a name such as `product.viewed`",
        ),
        (
            "emits a\nvalue B text\n",
            "the event `a` is refused: its value `B` must be a name such as",
        ),
        (
            "emits a\nvalue b date\n",
            "the event `a` is refused: its value `b` must be `text`,",
        ),
        (
            "emits a\nemits a\n",
            "the event `a` is refused: it is declared twice",
        ),
        (
            "listens a\n",
            "the event `a` is refused: its name must be a plugin and its event",
        ),
        (
            "listens acme/till:paid\nvalue b date\n",
            "the event `acme/till:paid` is refused: its value `b` must be",
        ),
        (
            "listens acme/till:paid\nlistens acme/till:paid\n",
            "the event `acme/till:paid` is refused: it is listened to twice",
        ),
        (&long, "the event `a` is refused: its description "),
        (&many, "the event `acme/till:paid` is refused: its values "),
        (
            "value b text\n",
            "the module of `scratch` was not built with the WhisperCMS SDK",
        ),
        (
            "emits a\nvalue b\n",
            "the module of `scratch` was not built with the WhisperCMS SDK",
        ),
        (
            "emits a\nkind b\n",
            "the module of `scratch` was not built with the WhisperCMS SDK",
        ),
        (
            "unknown\n",
            "the module of `scratch` was not built with the WhisperCMS SDK",
        ),
    ];
    for (lines, expected) in cases {
        let said = with_section(root.path(), lines).err();
        let said = said.map_or_else(String::new, |error| error.to_string());
        assert!(said.starts_with(expected), "{lines}: {said}");
    }
    Ok(())
}

/// specs/027-plugin-endpoints/contracts/sdk.md: what the section says of endpoints.
#[test]
fn the_section_says_at_which_addresses_a_plugin_answers() -> Result<(), String> {
    let root = scratch()?;
    let lines = "endpoint b\nabout \nabout  What   it\nabout  is for. \nabout \nabout More.\n\
                 method POST\npath b/{c}\nheader X-B\nheader x-a\nlargest-message 7\nsignature slack\n\
                 secret signing\nemits a\nabout An event.\nendpoint a\nmethod GET\npath a\ntoken X-T\n\
                 secret other\n";
    let built = with_section(root.path(), lines).map_err(|error| error.to_string())?;
    assert_eq!(built.emits.len(), 1);
    let endpoints: Vec<_> = built
        .endpoints
        .all()
        .iter()
        .map(|(name, one)| {
            let about = one.description().map_or("-", ShownText::as_str);
            let headers: Vec<_> = one.headers().iter().map(SeenHeader::as_str).collect();
            let secret = one.proof().map(|need| need.secret.to_string());
            format!(
                "{name} {} {} {about} {headers:?} {} {secret:?}",
                one.method(),
                one.path(),
                one.limit().bytes()
            )
        })
        .collect();
    assert_eq!(
        endpoints,
        [
            "a GET a - [] 0 Some(\"other\")",
            "b POST b/{c} What it is for. [\"x-a\", \"x-b\"] 7 Some(\"signing\")"
        ]
    );
    Ok(())
}

#[test]
fn endpoints_that_no_manifest_can_have_are_refused_naming_them() -> Result<(), String> {
    let root = scratch()?;
    let foreign = "the module of `scratch` was not built with the WhisperCMS SDK";
    let cases = [
        (
            "endpoint A\nmethod GET\npath a\n",
            "the endpoint `A` is refused: its name ",
        ),
        (
            "endpoint a\nmethod PUT\npath /a\n",
            "the endpoint `a` is refused: `method` must be `GET` or `POST`; `path` ",
        ),
        (
            "endpoint a\nmethod GET\npath a\nendpoint a\nmethod GET\npath b\n",
            "the endpoint `a` is refused: it is declared twice",
        ),
        (
            "endpoint a\nmethod GET\npath {b}\nendpoint b\nmethod GET\npath a\n",
            "the endpoint `b` has some of the addresses of `a`, with the same method",
        ),
        ("endpoint a\nlargest-message much\n", foreign),
        ("endpoint a\nvalue b text\n", foreign),
        ("method GET\n", foreign),
    ];
    for (lines, expected) in cases {
        let said = with_section(root.path(), lines).err();
        let said = said.map_or_else(String::new, |error| error.to_string());
        assert!(said.starts_with(expected), "{lines}: {said}");
    }
    Ok(())
}

/// specs/028-outbound-network/contracts/sdk.md: what the section says of services.
#[test]
fn the_section_says_which_services_a_plugin_calls() -> Result<(), String> {
    let root = scratch()?;
    let lines = "endpoint a\nmethod GET\npath a\nservice b.example:8443\nabout  What   it\nabout  is for. \n\
                 about \nabout More.\nheader X-Key\nsecret pay\nwait true\nservice c.example\n\
                 service a.example\nbearer mail\nservice d.example\nuser shop\nsecret printer\n";
    let built = with_section(root.path(), lines).map_err(|error| error.to_string())?;
    assert_eq!(built.endpoints.all().len(), 1);
    let services: Vec<_> = built
        .services
        .all()
        .iter()
        .map(|(host, one)| {
            let about = one.description().map_or("-", ShownText::as_str);
            let key = one
                .key()
                .map_or_else(|| "-".to_owned(), ToString::to_string);
            format!("{host} {about} {key} {}", one.waits())
        })
        .collect();
    assert_eq!(
        services,
        [
            "a.example - { bearer = \"mail\" } false",
            "b.example:8443 What it is for. { header = \"x-key\", secret = \"pay\" } true",
            "c.example - - false",
            "d.example - { user = \"shop\", secret = \"printer\" } false",
        ]
    );
    Ok(())
}

#[test]
fn services_that_no_manifest_can_have_are_refused_naming_them() -> Result<(), String> {
    let root = scratch()?;
    let foreign = "the module of `scratch` was not built with the WhisperCMS SDK";
    let many: Vec<_> = (0..21)
        .map(|one| format!("service s{one}.example\n"))
        .collect();
    let many = many.concat();
    let cases = [
        ("service A\n", "the service `A` is refused: its host "),
        (
            "service a.example\nbearer mail\nheader X-Key\n",
            "the service `a.example` is refused: `key` must be ",
        ),
        (
            "service a.example\nservice a.example\n",
            "the service `a.example` is refused: it is declared twice",
        ),
        (&many, "the services of the plugin "),
        ("service a.example\nwait false\n", foreign),
        ("service a.example\nmethod GET\n", foreign),
        ("bearer mail\n", foreign),
    ];
    for (lines, expected) in cases {
        let said = with_section(root.path(), lines).err();
        let said = said.map_or_else(String::new, |error| error.to_string());
        assert!(said.starts_with(expected), "{lines}: {said}");
    }
    Ok(())
}

/// specs/029-extension-configuration/contracts/sdk.md: what the section says of settings.
#[test]
fn the_section_says_which_settings_an_extension_has() -> Result<(), String> {
    let root = scratch()?;
    let lines = "service a.example\nsetting days\nabout  How   many\nabout  days. \nabout \nabout More.\n\
                 is {\"type\":\"integer\",\"min\":1,\"default\":14}\n\
                 setting told\nabout  Not this.\n\
                 is {\"type\":\"text\",\"description\":\"This.\"}\n\
                 setting rates\nabout  All.\nis {\"type\":\"group\",\"max_count\":2}\n\
                 field price\nabout  In euros.\nis {\"type\":\"decimal\",\"min\":0}\n\
                 field from\nis {\"type\":\"date\",\"default\":\"2026-12-24T08:00:00Z\"}\n";
    let built = with_section(root.path(), lines).map_err(|error| error.to_string())?;
    assert_eq!(built.services.all().len(), 1);
    let all = built.settings.all().iter();
    let written: String = all.map(SettingDeclaration::to_toml).collect();
    assert_eq!(
        written,
        "\n[settings.days]\ntype = \"integer\"\ndescription = \"How many days.\"\nmin = 1\ndefault = 14\n\
         \n[settings.told]\ntype = \"text\"\ndescription = \"This.\"\n\
         \n[settings.rates]\ntype = \"group\"\ndescription = \"All.\"\nmax_count = 2\n\
         \n[settings.rates.fields.price]\ntype = \"decimal\"\ndescription = \"In euros.\"\nmin = 0.0\n\
         \n[settings.rates.fields.from]\ntype = \"date\"\ndefault = 2026-12-24T08:00:00Z\n"
    );
    let theme = "kind=theme\nGET fallback\nsetting a\nis {\"type\":\"text\"}\n";
    let built = with_section(root.path(), theme).map_err(|error| error.to_string())?;
    assert_eq!(built.settings.names(), ["a"]);
    assert_eq!(built.routes.map(|routes| routes.all().len()), Some(1));
    Ok(())
}

#[test]
fn settings_that_no_manifest_can_have_are_refused_naming_them() -> Result<(), String> {
    let root = scratch()?;
    let foreign = "the module of `scratch` was not built with the WhisperCMS SDK";
    let json = "is refused: its options must be written as JSON has them, such as `1000` and not `1_000`: ";
    let [days, price] = ["days", "rates.price"].map(|name| format!("the setting `{name}` {json}"));
    let many: Vec<_> = (0..101)
        .map(|one| format!("setting s{one}\nis {{\"type\":\"text\"}}\n"))
        .collect();
    let many = many.concat();
    let cases = [
        (
            "setting Days\nis {\"type\":\"text\"}\n",
            "the setting name `Days` must be ",
        ),
        (
            "setting days\nis {\"type\":\"integer\",\"max\":1_000}\n",
            &days,
        ),
        (
            "setting days\nis {\"type\":\"integer\",\"max\":9223372036854775808}\n",
            &days,
        ),
        (
            "setting days\nis {\"type\":\"text\",\"type\":\"text\"}\n",
            &days,
        ),
        (
            "setting days\nis {\"type\":\"text\",\"default\":\"a\tb\"}\n",
            &days,
        ),
        (
            "setting rates\nis {\"type\":\"group\"}\nfield price\nis {\"min\":0x1}\n",
            &price,
        ),
        (
            "setting days\nis {\"type\":\"integer\",\"max\":3,\"default\":\"a\"}\n",
            "`settings.days.default` must be an integer, but is a string",
        ),
        (
            "setting days\nis {\"type\":\"integer\",\"most\":3}\n",
            "unknown setting `settings.days.most`",
        ),
        (
            "setting days\nis {\"type\":\"text\",\"label\":null}\n",
            "`settings.days.label` ",
        ),
        (
            "setting days\nis []\n",
            "the required setting `settings.days.type` is missing",
        ),
        (&many, "`settings`, with the fields of groups, "),
        (
            "setting a\nis {\"type\":\"text\"}\nsetting a\nis {\"type\":\"text\"}\n",
            "`settings`, with the fields of groups, ",
        ),
        ("setting a\nmethod GET\n", foreign),
        ("setting a\nstart\n", foreign),
        ("field a\n", foreign),
    ];
    for (lines, expected) in cases {
        let said = with_section(root.path(), lines).err();
        let said = said.map_or_else(String::new, |error| error.to_string());
        assert!(said.starts_with(expected), "{lines}: {said}");
    }
    Ok(())
}
