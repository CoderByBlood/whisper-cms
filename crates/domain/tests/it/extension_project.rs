//! Contract tests for the settings of a plugin project and the manifest made from them
//! (specs/024-extension-sdk/data-model.md, research R10).

use std::collections::BTreeSet;

use domain::configuration::InvalidValue;
use domain::extension::project::{
    Built, Language, ProjectSettings, RawSettings, Setting, SettingsError, SettingsProblem, compose,
};
use domain::extension::{
    Capability, EventName, ExtensionKind, HomePage, HostRequirement, Import, Item, ModuleShape,
    Need, ShownText,
};
use domain::theme::{Route, Routes};

type TestResult = Result<(), String>;

fn raw() -> RawSettings {
    RawSettings {
        id: Some("acme/hello".to_owned()),
        version: Some("0.1.0".to_owned()),
        name: Some("Hello".to_owned()),
        description: Some("Says hello.".to_owned()),
        license: Some("Apache-2.0".to_owned()),
        homepage: Some("https://example.com/hello".to_owned()),
        optional: Vec::new(),
    }
}

fn settings(raw: &RawSettings) -> Result<ProjectSettings, String> {
    ProjectSettings::new(Language::Rust, raw).map_err(|problems| format!("{problems:?}"))
}

fn log_import() -> Import {
    Import {
        module: "whispercms:log".to_owned(),
        name: "write".to_owned(),
        item: Item::Function("(i32, i32, i32) -> (i32)".to_owned()),
    }
}

fn shape(imports: Vec<Import>) -> ModuleShape {
    ModuleShape {
        imports,
        exports: Vec::new(),
    }
}

fn built(handled: &[EventName]) -> Result<Built, String> {
    Ok(Built {
        module: b"\0asm".to_vec(),
        handled: handled.iter().copied().collect(),
        routes: None,
        host_interface: HostRequirement::parse("^0.3").map_err(|error| error.to_string())?,
    })
}

#[test]
fn a_language_is_named_and_listed() {
    assert_eq!(Language::ALL, [Language::Rust, Language::AssemblyScript]);
    for language in Language::ALL {
        assert_eq!(Language::named(language.as_str()), Some(language));
        assert_eq!(language.to_string(), language.as_str());
    }
    assert_eq!(Language::Rust.as_str(), "rust");
    assert_eq!(Language::Rust.settings_file(), "Cargo.toml");
    assert_eq!(Language::AssemblyScript.settings_file(), "package.json");
    assert_eq!(Language::AssemblyScript.as_str(), "assemblyscript");
    assert_eq!(Language::named("go"), None);
}

#[test]
fn each_setting_comes_from_its_place_in_the_project() {
    let places = [
        (
            Setting::Id,
            "id",
            "package.metadata.whispercms.id",
            "whispercms.id",
        ),
        (Setting::Version, "version", "package.version", "version"),
        (
            Setting::Name,
            "name",
            "package.metadata.whispercms.name",
            "whispercms.name",
        ),
        (
            Setting::Description,
            "description",
            "package.description",
            "description",
        ),
        (Setting::License, "license", "package.license", "license"),
        (
            Setting::Homepage,
            "homepage",
            "package.homepage",
            "homepage",
        ),
        (
            Setting::Optional,
            "capabilities",
            "package.metadata.whispercms.optional",
            "whispercms.optional",
        ),
    ];
    assert_eq!(Setting::ALL.len(), places.len());
    for (setting, field, rust, assemblyscript) in places {
        assert!(Setting::ALL.contains(&setting));
        assert_eq!(setting.manifest_field(), field);
        assert_eq!(setting.source(Language::Rust), rust);
        assert_eq!(setting.source(Language::AssemblyScript), assemblyscript);
    }
}

#[test]
fn valid_settings_are_kept() -> TestResult {
    let mut raw = raw();
    raw.optional = vec!["log".to_owned(), "log".to_owned()];
    let read = ProjectSettings::new(Language::AssemblyScript, &raw)
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(read.language(), Language::AssemblyScript);
    assert_eq!(read.id().to_string(), "acme/hello");
    assert_eq!(read.version().to_string(), "0.1.0");
    assert_eq!(read.name().map(ShownText::as_str), Some("Hello"));
    assert_eq!(
        read.description().map(ShownText::as_str),
        Some("Says hello.")
    );
    assert_eq!(read.license().map(ShownText::as_str), Some("Apache-2.0"));
    assert_eq!(
        read.homepage().map(HomePage::as_str),
        Some("https://example.com/hello")
    );
    assert_eq!(read.optional(), &BTreeSet::from([Capability::Log]));

    let bare = RawSettings {
        id: raw.id.clone(),
        version: raw.version.clone(),
        ..RawSettings::default()
    };
    let bare = settings(&bare)?;
    assert_eq!(
        (
            bare.name(),
            bare.description(),
            bare.license(),
            bare.homepage()
        ),
        (None, None, None, None)
    );
    assert!(bare.optional().is_empty());
    Ok(())
}

#[test]
fn every_invalid_setting_is_reported_together() {
    let raw = RawSettings {
        id: None,
        version: Some("1.0".to_owned()),
        name: Some(" Hello".to_owned()),
        description: Some("a".repeat(501)),
        license: Some(String::new()),
        homepage: Some("https://user:secret@example.com".to_owned()),
        optional: vec!["logs".to_owned(), "observe-requests".to_owned()],
    };
    let Err(problems) = ProjectSettings::new(Language::Rust, &raw) else {
        panic!("the settings are accepted");
    };
    let found: Vec<_> = problems
        .iter()
        .map(|problem| (problem.setting, problem.code()))
        .collect();
    assert_eq!(
        found,
        [
            (Setting::Id, "missing-setting"),
            (Setting::Version, "invalid-value"),
            (Setting::Name, "invalid-value"),
            (Setting::Description, "invalid-value"),
            (Setting::License, "invalid-value"),
            (Setting::Homepage, "credential-in-address"),
            (Setting::Optional, "unknown-capability"),
        ]
    );
    let first = problems.first();
    assert_eq!(first.map(SettingsProblem::field), Some("id"));
    assert_eq!(
        first.map(SettingsProblem::source),
        Some("package.metadata.whispercms.id")
    );
    assert_eq!(
        first.map(ToString::to_string).as_deref(),
        Some("`package.metadata.whispercms.id` is required: it gives the manifest's `id`")
    );
    let unknown = problems.last().map(ToString::to_string);
    assert_eq!(
        unknown.as_deref(),
        Some(
            "`package.metadata.whispercms.optional` names `logs`, which is not a capability of \
             this version of WhisperCMS; it has `log`, `observe-requests`, `read-content`"
        )
    );
    assert_eq!(
        problems.get(1).map(ToString::to_string).as_deref(),
        Some("`package.version` must be a semantic version, such as `1.2.0`")
    );
    assert!(matches!(
        problems.get(1).map(|problem| &problem.error),
        Some(SettingsError::Invalid(InvalidValue::Malformed { .. }))
    ));
}

#[test]
fn an_identity_must_name_a_folder_on_every_platform() {
    for id in ["acme", "acme/con", "Acme/hello"] {
        let raw = RawSettings {
            id: Some(id.to_owned()),
            ..raw()
        };
        let problems = ProjectSettings::new(Language::AssemblyScript, &raw).err();
        let codes: Option<Vec<_>> = problems.map(|all| {
            all.iter()
                .map(|problem| (problem.setting, problem.code(), problem.source()))
                .collect()
        });
        assert_eq!(
            codes,
            Some(vec![(Setting::Id, "invalid-value", "whispercms.id")]),
            "{id}"
        );
    }
    let raw = RawSettings {
        version: None,
        homepage: Some("ftp://example.com".to_owned()),
        ..raw()
    };
    let problems = ProjectSettings::new(Language::Rust, &raw).err();
    let codes: Option<Vec<_>> = problems.map(|all| all.iter().map(SettingsProblem::code).collect());
    assert_eq!(codes, Some(vec!["missing-setting", "invalid-value"]));
}

#[test]
fn the_manifest_is_a_plugin_with_what_the_module_uses() -> TestResult {
    let settings = settings(&raw())?;
    let built = built(&[EventName::SystemStopping, EventName::RequestReceived])?;
    let manifest = compose(&settings, &built, &shape(vec![log_import()]))
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.kind, ExtensionKind::Plugin);
    assert_eq!(manifest.id().to_string(), "acme/hello");
    assert_eq!(manifest.version.to_string(), "0.1.0");
    assert_eq!(manifest.host.to_string(), "^0.3");
    assert_eq!(manifest.name.as_ref().map(ShownText::as_str), Some("Hello"));
    assert_eq!(
        manifest.description.as_ref().map(ShownText::as_str),
        Some("Says hello.")
    );
    assert_eq!(
        manifest.license.as_ref().map(ShownText::as_str),
        Some("Apache-2.0")
    );
    assert_eq!(
        manifest.homepage.as_ref().map(HomePage::as_str),
        Some("https://example.com/hello")
    );
    let events: Vec<_> = manifest.events.iter().copied().collect();
    assert_eq!(
        events,
        [EventName::RequestReceived, EventName::SystemStopping]
    );
    let requests: Vec<_> = manifest.capabilities.clone().into_iter().collect();
    assert_eq!(
        requests,
        [
            (Capability::Log, Need::Required),
            (Capability::ObserveRequests, Need::Required),
        ]
    );
    assert_eq!(manifest.template_language, None);
    Ok(())
}

/// specs/025-theme-runtime FR-026.
#[test]
fn the_manifest_of_a_module_with_routes_is_that_of_a_theme() -> TestResult {
    let routes = ["GET fallback", "GET post"].map(Route::parse);
    let routes: Result<Vec<_>, _> = routes.into_iter().collect();
    let routes = Routes::new(routes.map_err(|error| error.to_string())?)
        .map_err(|problems| format!("{problems:?}"))?;
    let theme = Built {
        routes: Some(routes.clone()),
        ..built(&[])?
    };
    assert_eq!(theme.kind(), ExtensionKind::Theme);
    assert_eq!(built(&[])?.kind(), ExtensionKind::Plugin);
    let mut raw = raw();
    raw.optional = vec!["read-content".to_owned()];
    let find = Import {
        module: "whispercms:content".to_owned(),
        name: "find".to_owned(),
        item: Item::Function("(i32, i32) -> (i32)".to_owned()),
    };
    let manifest = compose(&settings(&raw)?, &theme, &shape(vec![log_import(), find]))
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.kind, ExtensionKind::Theme);
    assert_eq!(manifest.routes, Some(routes));
    assert!(manifest.events.is_empty());
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    assert_eq!(
        requests,
        [
            (Capability::Log, Need::Required),
            (Capability::ReadContent, Need::Optional),
        ]
    );
    Ok(())
}

#[test]
fn need_comes_from_the_settings() -> TestResult {
    let mut raw = raw();
    raw.optional = vec!["observe-requests".to_owned()];
    let settings = settings(&raw)?;
    let built = built(&[EventName::ContentResolved])?;
    let imports = vec![log_import(), log_import()];
    let manifest =
        compose(&settings, &built, &shape(imports)).map_err(|problems| format!("{problems:?}"))?;
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    assert_eq!(
        requests,
        [
            (Capability::Log, Need::Required),
            (Capability::ObserveRequests, Need::Optional),
        ]
    );
    Ok(())
}

#[test]
fn an_optional_capability_that_the_module_does_not_use_is_refused() -> TestResult {
    let mut raw = raw();
    raw.optional = vec!["observe-requests".to_owned(), "log".to_owned()];
    let settings = settings(&raw)?;
    let built = built(&[EventName::SystemStarted])?;
    let problems = compose(&settings, &built, &shape(vec![log_import()])).err();
    let found: Option<Vec<_>> = problems.map(|all| {
        all.iter()
            .map(|problem| (problem.setting, problem.code(), problem.to_string()))
            .collect()
    });
    assert_eq!(
        found,
        Some(vec![(
            Setting::Optional,
            "invalid-value",
            "`package.metadata.whispercms.optional` names `observe-requests`, which the module \
             does not use; delete it"
                .to_owned()
        )])
    );
    assert_eq!(
        SettingsError::NotUsed {
            capability: Capability::Log
        },
        SettingsError::NotUsed {
            capability: Capability::Log
        }
    );
    Ok(())
}

#[test]
fn a_module_without_handlers_or_imports_requests_nothing() -> TestResult {
    let settings = settings(&raw())?;
    let unknown = Import {
        module: "env".to_owned(),
        name: "abort".to_owned(),
        item: Item::Function("() -> ()".to_owned()),
    };
    let events_read = Import {
        module: "whispercms:events".to_owned(),
        name: "read".to_owned(),
        item: Item::Function("(i32, i32) -> (i32)".to_owned()),
    };
    let manifest = compose(&settings, &built(&[])?, &shape(vec![unknown, events_read]))
        .map_err(|problems| format!("{problems:?}"))?;
    assert!(manifest.events.is_empty());
    assert!(manifest.capabilities.is_empty());
    Ok(())
}
