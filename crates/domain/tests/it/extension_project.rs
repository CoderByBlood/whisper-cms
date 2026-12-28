//! Contract tests for the settings of a plugin project and the manifest made from them
//! (specs/024-extension-sdk/data-model.md, research R10).

use std::collections::{BTreeMap, BTreeSet};

use domain::component::{Component, ComponentName, OfferedComponents};
use domain::configuration::{CrawlerName, CrawlerPath, CrawlerRules, InvalidValue, Rules};
use domain::content::{ContentKind, FieldRules, TypeSlug};
use domain::endpoint::{Endpoint, EndpointName, Endpoints, WrittenEndpoint};
use domain::extension::project::{
    Built, Language, ProjectSettings, RawSettings, Setting, SettingsError, SettingsProblem, compose,
};
use domain::extension::{
    Capability, EventName, ExtensionKind, HomePage, HostRequirement, Import, Item, ModuleShape,
    Need, ShownText, Templates,
};
use domain::feed::FeedPlace;
use domain::media::{MediaProvider, ProviderValues};
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, ValueName, ValueUse,
};
use domain::proposal::{AcceptanceRule, AcceptanceRules, Place};
use domain::service::{Service, ServiceHost, Services, WrittenService};
use domain::setting::{About, SettingDeclaration, SettingDeclarations, SettingName, SettingType};
use domain::template::TemplateName;
use domain::theme::{Offer, OfferedFor, Offers, Route, Routes};
use domain::widget::WidgetName;

use serde_json::json;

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
        ..RawSettings::default()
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
        emits: BTreeMap::new(),
        listens: BTreeMap::new(),
        endpoints: Endpoints::default(),
        services: Services::default(),
        settings: SettingDeclarations::default(),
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
        (
            Setting::Scripts,
            "capabilities",
            "package.metadata.whispercms.scripts",
            "whispercms.scripts",
        ),
        (
            Setting::Templates,
            "templates",
            "package.metadata.whispercms.templates",
            "whispercms.templates",
        ),
        (
            Setting::Widgets,
            "widgets",
            "package.metadata.whispercms.widgets",
            "whispercms.widgets",
        ),
        (
            Setting::Components,
            "components",
            "package.metadata.whispercms.components",
            "whispercms.components",
        ),
        (
            Setting::Media,
            "media",
            "package.metadata.whispercms.media",
            "whispercms.media",
        ),
        (
            Setting::Discovery,
            "discovery",
            "package.metadata.whispercms.discovery",
            "whispercms.discovery",
        ),
        (
            Setting::Accepts,
            "accepts",
            "package.metadata.whispercms.accepts",
            "whispercms.accepts",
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
        ..RawSettings::default()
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
             this version of WhisperCMS; it has `add-scripts`, `call-services`, `emit-events`, `follow-content`, `guide-crawlers`, `log`, \
             `observe-requests`, `propose-responses`, `read-content`, `read-settings`, \
             `serve-endpoints`, `serve-media`, `wait-for-services`"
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

/// An import of `propose` from `module`.
fn proposing(module: &str) -> Import {
    Import {
        module: format!("whispercms:{module}"),
        name: "propose".to_owned(),
        item: Item::Function("(i32, i32) -> (i32)".to_owned()),
    }
}

/// Each problem of `problems` with its code and what it says.
fn told(problems: &[SettingsProblem]) -> Vec<(Setting, &'static str, String)> {
    let problems = problems.iter();
    problems
        .map(|one| (one.setting, one.code(), one.to_string()))
        .collect()
}

/// specs/026-plugin-response-proposals/contracts/sdk.md, *Build*.
#[test]
fn a_module_that_proposes_requests_it_and_needs_the_host_that_has_it() -> TestResult {
    let mut raw = raw();
    raw.scripts = vec!["https://Stats.example/js/".to_owned()];
    let both = vec![proposing("script"), proposing("response")];
    let settings = settings(&raw)?;
    assert!(!settings.scripts().is_empty());
    for imports in [both, vec![proposing("script")]] {
        let manifest = compose(&settings, &built(&[])?, &shape(imports))
            .map_err(|problems| format!("{problems:?}"))?;
        let requests: Vec<_> = manifest.capabilities.keys().copied().collect();
        assert_eq!(
            requests,
            [Capability::AddScripts, Capability::ProposeResponses]
        );
        assert_eq!(manifest.host.to_string(), "^0.3.2");
        let from: Vec<_> = manifest.scripts.iter().collect();
        assert_eq!(from, ["https://stats.example/js/"]);
    }
    let later = Built {
        host_interface: HostRequirement::parse(">=0.3.2").map_err(|error| error.to_string())?,
        ..built(&[])?
    };
    let manifest = compose(&settings, &later, &shape(vec![proposing("script")]))
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), ">=0.3.2");
    Ok(())
}

#[test]
fn addresses_of_scripts_are_for_a_module_that_adds_scripts() -> TestResult {
    let mut raw = raw();
    raw.scripts = vec!["https://stats.example/js/".to_owned()];
    let Err(problems) = compose(
        &settings(&raw)?,
        &built(&[])?,
        &shape(vec![proposing("response")]),
    ) else {
        return Err("addresses of no script are accepted".to_owned());
    };
    let message = "`package.metadata.whispercms.scripts` names addresses of scripts, and the module \
                   adds no script; delete it";
    assert_eq!(
        told(&problems),
        [(Setting::Scripts, "invalid-value", message.to_owned())]
    );
    raw.scripts = vec!["http://stats.example/js/".to_owned()];
    let problems = ProjectSettings::new(Language::Rust, &raw).err();
    let codes: Vec<_> = problems
        .iter()
        .flatten()
        .map(SettingsProblem::code)
        .collect();
    assert_eq!(codes, ["invalid-value"]);
    Ok(())
}

#[test]
fn a_theme_says_what_it_accepts() -> TestResult {
    let routes = [Route::parse("GET fallback").map_err(|error| error.to_string())?];
    let routes = Routes::new(routes.to_vec()).map_err(|problems| format!("{problems:?}"))?;
    let theme = Built {
        routes: Some(routes),
        ..built(&[])?
    };
    let compose = |accepts: &[(&str, bool)], built: &Built| -> Result<_, String> {
        let accepts = accepts.iter();
        let raw = RawSettings {
            accepts: accepts
                .map(|(key, accepted)| ((*key).to_owned(), Some(*accepted)))
                .collect(),
            ..raw()
        };
        Ok(compose(&settings(&raw)?, built, &shape(Vec::new())))
    };
    let some = compose(&[("scripts", false), ("status", true)], &theme)?
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(
        some.accepts,
        AcceptanceRules::refusing([AcceptanceRule::Scripts])
    );
    assert_eq!(some.host.to_string(), "^0.3.2");
    let feeds = compose(&[("feeds.status", false), ("feeds.entry", true)], &theme)?
        .map_err(|problems| format!("{problems:?}"))?;
    let said = [
        (AcceptanceRule::Status, false),
        (AcceptanceRule::Place(Place::Feed(FeedPlace::Entry)), true),
    ];
    assert_eq!(feeds.accepts, AcceptanceRules::default().with_feeds(said));
    assert_eq!(feeds.host.to_string(), "^0.3.8");
    let menus =
        compose(&[("menus", false)], &theme)?.map_err(|problems| format!("{problems:?}"))?;
    assert!(!menus.accepts.accepts_entries());
    assert_eq!(menus.host.to_string(), "^0.3.11");
    let widgets = compose(&[("widgets", true), ("menus", true)], &theme)?
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(widgets.host.to_string(), "^0.3");
    let widgets = compose(&[("widgets", false), ("menus", false)], &theme)?
        .map_err(|problems| format!("{problems:?}"))?;
    assert!(!widgets.accepts.accepts_widgets());
    assert_eq!(widgets.host.to_string(), "^0.3.12");
    let all = compose(&[("scripts", true)], &theme)?.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(all.accepts, AcceptanceRules::default());
    assert_eq!(all.host.to_string(), "^0.3");
    let Err(problems) = compose(&[("scripts", true)], &built(&[])?)? else {
        return Err("a plugin accepts something".to_owned());
    };
    let message = "`package.metadata.whispercms.accepts` says what is accepted, which only themes \
                   do; delete it";
    assert_eq!(
        told(&problems),
        [(Setting::Accepts, "plugin-accepts", message.to_owned())]
    );
    Ok(())
}

#[test]
fn what_a_theme_accepts_has_known_keys_and_booleans() {
    let raw = RawSettings {
        accepts: vec![
            ("footer".to_owned(), Some(true)),
            ("status".to_owned(), None),
        ],
        ..raw()
    };
    let problems = ProjectSettings::new(Language::AssemblyScript, &raw).err();
    let problems = told(&problems.unwrap_or_default());
    let [(_, unknown, keys), (_, odd, boolean)] = problems.as_slice() else {
        panic!("{problems:?}");
    };
    assert_eq!((*unknown, *odd), ("unknown-setting", "invalid-value"));
    assert!(keys.starts_with("`whispercms.accepts` has `footer`, which is nothing"));
    assert!(keys.contains("`body_end`"), "{keys}");
    assert_eq!(
        boolean,
        "`status` of `whispercms.accepts` must be `true` or `false`"
    );
}

/// An event with one value, `product`, which is text.
fn product() -> Result<EventShape, String> {
    let error = |error: InvalidValue| error.to_string();
    let name = ValueName::new("product").map_err(error)?;
    let used = ValueUse::parse("text").map_err(error)?;
    EventShape::new([(name, used)]).map_err(error)
}

/// A plugin that emits `product.viewed` if `emits`, and listens to each of `listens`.
fn telling(handled: &[EventName], emits: bool, listens: &[&str]) -> Result<Built, String> {
    let shape = product()?;
    let own = LocalEventName::new("product.viewed").map_err(|error| error.to_string())?;
    let declaration = Declaration {
        shape: shape.clone(),
        description: ShownText::new("A product is seen.", ShownText::DESCRIPTION).ok(),
    };
    let listens: Result<_, String> = listens
        .iter()
        .map(|name| {
            let name = PluginEventName::parse(name).map_err(|error| error.to_string())?;
            Ok((name, shape.clone()))
        })
        .collect();
    Ok(Built {
        emits: emits.then_some((own, declaration)).into_iter().collect(),
        listens: listens?,
        endpoints: Endpoints::default(),
        services: Services::default(),
        ..built(handled)?
    })
}

#[test]
fn a_plugin_that_emits_requests_that_and_the_host_interface_with_events() -> TestResult {
    let told = telling(&[], true, &[])?;
    let manifest = compose(&settings(&raw())?, &told, &shape(Vec::new()))
        .map_err(|problems| format!("{problems:?}"))?;
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    assert_eq!(requests, [(Capability::EmitEvents, Need::Required)]);
    assert_eq!(manifest.host.to_string(), "^0.3.3");
    assert_eq!(manifest.emits, told.emits);
    assert!(manifest.listens.is_empty());

    let mut raw = raw();
    raw.optional = vec!["emit-events".to_owned()];
    let manifest = compose(&settings(&raw)?, &told, &shape(Vec::new()))
        .map_err(|problems| format!("{problems:?}"))?;
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    assert_eq!(requests, [(Capability::EmitEvents, Need::Optional)]);
    Ok(())
}

#[test]
fn a_plugin_that_listens_can_do_without_requests_unless_it_handles_them() -> TestResult {
    let optional = "acme/till:paid";
    let mut raw = raw();
    raw.optional = vec![optional.to_owned()];
    let settings = settings(&raw)?;
    let named: Vec<_> = settings
        .optional_events()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(named, [optional]);
    assert!(settings.optional().is_empty());
    let cases = [
        (EventName::SystemStarted, Need::Optional),
        (EventName::ContentResolved, Need::Required),
    ];
    for (handled, need) in cases {
        let told = telling(&[handled], false, &["acme/shop:viewed", optional])?;
        let manifest = compose(&settings, &told, &shape(Vec::new()))
            .map_err(|problems| format!("{problems:?}"))?;
        let requests: Vec<_> = manifest.capabilities.into_iter().collect();
        assert_eq!(
            requests,
            [(Capability::ObserveRequests, need)],
            "{handled:?}"
        );
        assert_eq!(manifest.host.to_string(), "^0.3.3");
        let listens: Vec<_> = manifest
            .listens
            .iter()
            .map(|(event, one)| (event.to_string(), one.need, one.shape.clone()))
            .collect();
        let shop = ("acme/shop:viewed".to_owned(), Need::Required, product()?);
        assert_eq!(
            listens,
            [shop, (optional.to_owned(), Need::Optional, product()?)]
        );
    }
    let later = Built {
        host_interface: HostRequirement::parse(">=0.3.3").map_err(|error| error.to_string())?,
        ..telling(&[], false, &[optional])?
    };
    let manifest = compose(&settings, &later, &shape(Vec::new()))
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), ">=0.3.3");
    Ok(())
}

#[test]
fn an_optional_event_is_one_that_the_plugin_listens_to() -> TestResult {
    let mut raw = raw();
    raw.optional = vec!["acme/till:paid".to_owned(), "acme/till:opened".to_owned()];
    let built = telling(&[], false, &["acme/till:paid"])?;
    let Err(problems) = compose(&settings(&raw)?, &built, &shape(Vec::new())) else {
        return Err("an event that is not listened to is optional".to_owned());
    };
    let message = "`package.metadata.whispercms.optional` names `acme/till:opened`, which the plugin \
                   does not listen to; delete it";
    assert_eq!(
        told(&problems),
        [(Setting::Optional, "invalid-value", message.to_owned())]
    );
    raw.optional = vec!["acme:paid".to_owned()];
    let problems = ProjectSettings::new(Language::Rust, &raw).err();
    let codes: Vec<_> = problems
        .iter()
        .flatten()
        .map(SettingsProblem::code)
        .collect();
    assert_eq!(codes, ["invalid-value"]);
    Ok(())
}

/// specs/027-plugin-endpoints research R13.
#[test]
fn a_module_that_answers_at_endpoints_needs_the_host_that_has_them() -> TestResult {
    let answer = Import {
        module: "whispercms:endpoint".to_owned(),
        name: "answer".to_owned(),
        item: Item::Function("(i32, i32, i32, i32) -> (i32)".to_owned()),
    };
    let manifest = compose(&settings(&raw())?, &built(&[])?, &shape(vec![answer]))
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), "^0.3.4");
    let requests: Vec<_> = manifest.capabilities.into_iter().collect();
    assert_eq!(requests, [(Capability::ServeEndpoints, Need::Required)]);
    Ok(())
}

/// specs/027-plugin-endpoints contracts/sdk.md, *Build*.
#[test]
fn a_plugin_with_endpoints_requests_them_and_says_what_they_are() -> TestResult {
    let written = WrittenEndpoint {
        method: Some("GET"),
        path: Some("events.ics"),
        ..WrittenEndpoint::default()
    };
    let name = EndpointName::new("calendar").map_err(|error| error.to_string())?;
    let endpoint = Endpoint::read(&written).map_err(|problems| format!("{problems:?}"))?;
    let all = BTreeMap::from([(name, endpoint)]);
    let endpoints = Endpoints::new(all).map_err(|conflicts| format!("{conflicts:?}"))?;
    let built = Built {
        endpoints: endpoints.clone(),
        ..telling(&[], true, &[])?
    };
    for (optional, need) in [
        (Vec::new(), Need::Required),
        (vec!["serve-endpoints".to_owned()], Need::Optional),
    ] {
        let raw = RawSettings { optional, ..raw() };
        let manifest = compose(&settings(&raw)?, &built, &shape(Vec::new()))
            .map_err(|problems| format!("{problems:?}"))?;
        assert_eq!(manifest.endpoints, endpoints);
        assert_eq!(manifest.host.to_string(), "^0.3.4");
        let requests: Vec<_> = manifest.capabilities.into_iter().collect();
        assert_eq!(
            requests,
            [
                (Capability::EmitEvents, Need::Required),
                (Capability::ServeEndpoints, need)
            ]
        );
    }
    Ok(())
}

/// specs/030-site-search contracts/host-interface.md: an older host would refuse the route.
#[test]
fn a_theme_with_a_route_for_searches_needs_the_host_that_has_them() -> TestResult {
    for (routes, host) in [
        (&["GET search", "GET fallback"][..], "^0.3.7"),
        (&["GET search", "GET fallback", "GET feed"][..], "^0.3.8"),
        (&["GET fallback", "GET feed:rss /podcast/"][..], "^0.3.8"),
        (&["GET fallback"], "^0.3.1"),
    ] {
        let routes: Result<Vec<Route>, _> = routes.iter().map(|one| Route::parse(one)).collect();
        let routes = routes.map_err(|error| error.to_string())?;
        let built = Built {
            routes: Some(Routes::new(routes).map_err(|problems| format!("{problems:?}"))?),
            host_interface: HostRequirement::parse("^0.3.1").map_err(|error| error.to_string())?,
            ..telling(&[], false, &[])?
        };
        let manifest = compose(&settings(&raw())?, &built, &shape(Vec::new()))
            .map_err(|problems| format!("{problems:?}"))?;
        assert_eq!(manifest.host.to_string(), host);
    }
    Ok(())
}

/// specs/028-outbound-network contracts/sdk.md, *Build*.
#[test]
fn a_plugin_with_services_requests_them_and_waiting_and_says_what_they_are() -> TestResult {
    let calling = |waits: &[bool]| -> Result<Built, String> {
        let all: Result<BTreeMap<_, _>, String> = waits
            .iter()
            .enumerate()
            .map(|(number, waits)| {
                let host = ServiceHost::parse(&format!("s{number}.example"));
                let written = WrittenService {
                    waits: *waits,
                    ..WrittenService::default()
                };
                let service =
                    Service::read(&written).map_err(|problems| format!("{problems:?}"))?;
                Ok((host.map_err(|error| error.to_string())?, service))
            })
            .collect();
        let services = Services::new(all?).map_err(|error| error.to_string())?;
        Ok(Built {
            services,
            ..telling(&[], true, &[])?
        })
    };
    let call = (Capability::CallServices, Need::Required);
    let emit = (Capability::EmitEvents, Need::Required);
    let wait = |need| (Capability::WaitForServices, need);
    for (waits, optional, requested) in [
        (&[false, false][..], &[][..], vec![call, emit]),
        (&[false, true], &[], vec![call, emit, wait(Need::Required)]),
        (
            &[true],
            &["wait-for-services"],
            vec![call, emit, wait(Need::Optional)],
        ),
        (
            &[false],
            &["call-services"],
            vec![(Capability::CallServices, Need::Optional), emit],
        ),
    ] {
        let optional = optional
            .iter()
            .map(|one: &&str| (*one).to_owned())
            .collect();
        let raw = RawSettings { optional, ..raw() };
        let built = calling(waits)?;
        let manifest = compose(&settings(&raw)?, &built, &shape(Vec::new()))
            .map_err(|problems| format!("{problems:?}"))?;
        assert_eq!(manifest.services, built.services);
        assert_eq!(manifest.host.to_string(), "^0.3.5");
        let requests: Vec<_> = manifest.capabilities.into_iter().collect();
        assert_eq!(requests, requested, "{waits:?}");
    }
    // Nobody can do without what is not used.
    let raw = RawSettings {
        optional: vec!["wait-for-services".to_owned()],
        ..raw()
    };
    let refused = compose(&settings(&raw)?, &calling(&[false])?, &shape(Vec::new()));
    assert_eq!(refused.map_err(|problems| problems.len()), Err(1));
    Ok(())
}

/// specs/029-extension-configuration contracts/sdk.md, *Build*.
#[test]
fn an_extension_with_settings_requests_them_and_says_what_they_are() -> TestResult {
    let days = SettingName::new("days").and_then(|name| {
        let of = (SettingType::Integer, false);
        SettingDeclaration::single(name, About::default(), of, FieldRules::default(), None)
    });
    let days = days.map_err(|error| error.to_string())?;
    let declared = SettingDeclarations::new(vec![days]).map_err(|error| error.to_string())?;
    // It says that of a plugin with services too, which came before settings.
    let calling = |settings| -> Result<Built, String> {
        Ok(Built {
            settings,
            ..telling(&[], true, &[])?
        })
    };
    for (optional, need) in [
        (Vec::new(), Need::Required),
        (vec!["read-settings".to_owned()], Need::Optional),
    ] {
        let raw = RawSettings { optional, ..raw() };
        let built = calling(declared.clone())?;
        let manifest = compose(&settings(&raw)?, &built, &shape(Vec::new()))
            .map_err(|problems| format!("{problems:?}"))?;
        assert_eq!(manifest.settings, declared);
        assert_eq!(manifest.host.to_string(), "^0.3.6");
        let requests: Vec<_> = manifest.capabilities.into_iter().collect();
        assert_eq!(
            requests,
            [
                (Capability::EmitEvents, Need::Required),
                (Capability::ReadSettings, need)
            ]
        );
    }
    // Code that reads requests the capability by its import, whatever is declared.
    let read = shape(vec![Import {
        module: "whispercms:settings".to_owned(),
        name: "read".to_owned(),
        item: Item::Function("(i32, i32, i32, i32) -> (i32)".to_owned()),
    }]);
    let manifest = compose(
        &settings(&raw())?,
        &calling(SettingDeclarations::default())?,
        &read,
    )
    .map_err(|problems| format!("{problems:?}"))?;
    assert!(
        manifest
            .capabilities
            .contains_key(&Capability::ReadSettings)
    );
    assert_eq!(manifest.host.to_string(), "^0.3.6");
    Ok(())
}

/// A theme that is built with only the fallback.
fn plain_theme() -> Result<Built, String> {
    let routes = [Route::parse("GET fallback").map_err(|error| error.to_string())?];
    let routes = Routes::new(routes.to_vec()).map_err(|problems| format!("{problems:?}"))?;
    Ok(Built {
        routes: Some(routes),
        ..built(&[])?
    })
}

/// specs/032-default-theme contracts/configuration.md, *A theme's manifest*.
#[test]
fn a_theme_says_what_it_does_with_templates() -> TestResult {
    let said = |templates: serde_json::Value, built: &Built| -> Result<_, String> {
        let raw = RawSettings {
            templates: Some(templates),
            ..raw()
        };
        Ok(compose(&settings(&raw)?, built, &shape(Vec::new())))
    };
    let theme = plain_theme()?;
    let whole = json!({
        "hierarchy": true,
        "offers": {
            "wide": {"name": "Wide", "kinds": ["post", "item:recipes"]},
            "parts/bare": {"name": "A \"bare\" one", "kinds": ["item"]},
        },
    });
    let manifest = said(whole, &theme)?.map_err(|problems| format!("{problems:?}"))?;
    assert!(manifest.templates.hierarchy);
    assert_eq!(manifest.host.to_string(), "^0.3.9");
    let tables = "\n[templates]\nhierarchy = true\n\
                  \n[templates.offers.\"parts/bare\"]\nname = \"A \\\"bare\\\" one\"\nkinds = [\"item\"]\n\
                  \n[templates.offers.\"wide\"]\nname = \"Wide\"\nkinds = [\"post\", \"item:recipes\"]\n";
    assert!(
        manifest.to_toml().ends_with(tables),
        "{}",
        manifest.to_toml()
    );
    let places = json!({"locations": {
        "side": {"description": "A \"side\" bar"},
        "primary": {"description": "Above"},
    }});
    let manifest = said(places, &theme)?.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), "^0.3.11");
    assert!(!manifest.templates.is_used());
    let tables = "\n[templates.locations.primary]\ndescription = \"Above\"\n\
                  \n[templates.locations.side]\ndescription = \"A \\\"side\\\" bar\"\n";
    assert!(
        manifest.to_toml().ends_with(tables),
        "{}",
        manifest.to_toml()
    );
    let places = json!({"regions": {"side": {"description": "Beside"}}, "locations": {
        "primary": {"description": "Above"},
    }});
    let manifest = said(places, &theme)?.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), "^0.3.12");
    let tables = "\n[templates.locations.primary]\ndescription = \"Above\"\n\
                  \n[templates.regions.side]\ndescription = \"Beside\"\n";
    let written = manifest.to_toml();
    assert!(written.ends_with(tables), "{written}");
    // Nothing said needs nothing new.
    for nothing in [
        json!({}),
        json!({"hierarchy": false, "offers": {}, "locations": {}, "regions": {}}),
    ] {
        let manifest = said(nothing, &theme)?.map_err(|problems| format!("{problems:?}"))?;
        assert_eq!(manifest.templates, Templates::default());
        assert_eq!(manifest.host.to_string(), "^0.3");
    }
    let Err(problems) = said(json!({}), &built(&[])?)? else {
        return Err("a plugin has templates".to_owned());
    };
    let message = "`package.metadata.whispercms.templates` is about templates, which only themes have; \
                   delete it";
    assert_eq!(
        told(&problems),
        [(Setting::Templates, "plugin-templates", message.to_owned())]
    );
    Ok(())
}

/// The problems of an AssemblyScript project that says `templates` about them.
fn problems_of(templates: serde_json::Value) -> Vec<String> {
    let raw = RawSettings {
        templates: Some(templates),
        ..raw()
    };
    let problems = ProjectSettings::new(Language::AssemblyScript, &raw).err();
    let problems = told(&problems.unwrap_or_default());
    let messages = problems.into_iter().map(|(setting, code, message)| {
        assert_eq!((setting, code), (Setting::Templates, "invalid-value"));
        message
    });
    // As the order of the settings depends on what reads them.
    let mut messages: Vec<_> = messages.collect();
    messages.sort();
    messages
}

/// Where [`problems_of`] finds them.
const OF: &str = "of `whispercms.templates`";

#[test]
fn every_problem_of_the_places_of_a_project_is_told() {
    for places in ["locations", "regions"] {
        check_places(places);
    }
}

/// Every problem of the table `places` of a project is told.
fn check_places(places: &str) {
    let (problems, of) = (problems_of, OF);
    let location = |json: serde_json::Value| problems(json!({places: {"side": json}}));
    assert_eq!(
        location(json!("x")),
        [format!("`{places}.side` {of} must be a table")]
    );
    assert_eq!(
        location(json!({})),
        [format!("`{places}.side.description` {of} is required")]
    );
    assert_eq!(
        location(json!({"description": 1, "name": "x"})),
        [
            format!("`{places}.side.description` {of} must be text"),
            format!("`{places}.side.name` {of} is no setting of templates"),
        ]
    );
    let named = problems(json!({places: {"side-bar": {"description": "x"}}}));
    assert_eq!(named.len(), 1, "{named:?}");
    let many = |count: usize| {
        let all = (0..count).map(|at| (format!("l{at}"), json!({"description": "x"})));
        problems(json!({places: all.collect::<serde_json::Map<_, _>>()}))
    };
    assert_eq!(many(16), Vec::<String>::new());
    assert_eq!(
        many(17),
        [format!("`{places}` {of} must have at most 16 entries")]
    );
}

#[test]
fn every_problem_of_what_is_said_about_templates_is_told() {
    let problems = problems_of;
    let of = OF;
    assert_eq!(
        problems(json!(true)),
        ["`whispercms.templates` must be a table"]
    );
    assert_eq!(
        problems(json!({"hierarchy": "yes", "offer": {}, "offers": []})),
        [
            format!("`hierarchy` {of} must be `true` or `false`"),
            format!("`offer` {of} is no setting of templates"),
            format!("`offers` {of} must be a table"),
        ]
    );
    let offer = |offer: serde_json::Value| problems(json!({"offers": {"wide": offer}}));
    let kinds = "must be `post`, `page`, `item`, or `item:` and a type, such as `item:recipes`";
    assert_eq!(
        offer(json!(1)),
        [format!("`offers.wide` {of} must be a table")]
    );
    assert_eq!(
        offer(json!({})),
        [
            format!("`offers.wide.kinds` {of} is required"),
            format!("`offers.wide.name` {of} is required"),
        ]
    );
    assert_eq!(
        offer(json!({"name": 1, "kinds": "page", "kind": "page"})),
        [
            format!("`offers.wide.kind` {of} is no setting of templates"),
            format!("`offers.wide.kinds` {of} must be a list of texts"),
            format!("`offers.wide.name` {of} must be text"),
        ]
    );
    for wrong in ["home", "item:", "item:posts", "Page"] {
        let expected = format!("`offers.wide.kinds` {of} {kinds}");
        assert_eq!(offer(json!({"name": "W", "kinds": [wrong]})), [expected]);
    }
    let empty = offer(json!({"name": "W", "kinds": []}));
    assert_eq!(
        empty,
        [format!(
            "`offers.wide.kinds` {of} must have at least 1 entry"
        )]
    );
    let long = offer(json!({"name": "W".repeat(201), "kinds": ["page"]}));
    assert!(long[0].starts_with(&format!("`offers.wide.name` {of} must be at most 200")));
    let named = problems(json!({"offers": {"../x": {"name": "W", "kinds": ["page"]}}}));
    assert_eq!(named.len(), 1, "{named:?}");
    let many = |count: usize| {
        let offers =
            (0..count).map(|at| (format!("t{at}"), json!({"name": "W", "kinds": ["page"]})));
        let offers: serde_json::Map<_, _> = offers.collect();
        problems(json!({"offers": offers}))
    };
    assert_eq!(many(50), Vec::<String>::new());
    assert_eq!(
        many(51),
        [format!("`offers` {of} must have at most 50 entries")]
    );
}

#[test]
fn an_offer_is_for_the_kinds_that_it_names() -> TestResult {
    let kind = |slug: &str| TypeSlug::new(slug).map(ContentKind::Custom);
    let error = |error: InvalidValue| error.to_string();
    let (recipes, docs) = (
        kind("recipes").map_err(error)?,
        kind("docs").map_err(error)?,
    );
    let all = [ContentKind::Post, ContentKind::Page, recipes, docs];
    for (written, expected) in [
        ("post", [true, false, false, false]),
        ("page", [false, true, false, false]),
        ("item", [false, false, true, true]),
        ("item:recipes", [false, false, true, false]),
    ] {
        let read = OfferedFor::parse(written).map_err(error)?;
        assert_eq!(read.to_string(), written);
        let name = ShownText::new("Wide", ShownText::NAME).map_err(error)?;
        let offer = Offer::new(name, [read]).map_err(error)?;
        assert_eq!(offer.name().as_str(), "Wide");
        assert_eq!(all.map(|kind| offer.is_for(kind)), expected);
        let wide = TemplateName::new("wide").map_err(error)?;
        let offers = Offers::new([(wide.clone(), offer)].into()).map_err(error)?;
        assert_eq!(all.map(|kind| offers.has(&wide, kind)), expected);
        assert_eq!(all.map(|kind| offers.for_kind(kind).count() == 1), expected);
        let other = TemplateName::new("other").map_err(error)?;
        assert!(!offers.has(&other, ContentKind::Page));
    }
    Ok(())
}

/// A Rust project that offers `widgets`.
fn offering(widgets: serde_json::Value) -> RawSettings {
    RawSettings {
        widgets: Some(widgets),
        ..raw()
    }
}

/// specs/035-theme-regions-widgets contracts/configuration.md, *`extension.toml` of a plugin*.
#[test]
fn a_plugin_offers_widgets() -> TestResult {
    let two =
        json!({"offers": {"description": "The \"offers\""}, "note": {"description": "A note"}});
    let proposes = shape(vec![proposing("response")]);
    let composed = |raw: &RawSettings, built: &Built, shape: &ModuleShape| -> Result<_, String> {
        Ok(compose(&settings(raw)?, built, shape))
    };
    let manifest = composed(&offering(two.clone()), &built(&[])?, &proposes)?
        .map_err(|problems| format!("{problems:?}"))?;
    let names: Vec<_> = manifest
        .widgets
        .all()
        .keys()
        .map(WidgetName::as_str)
        .collect();
    assert_eq!(names, ["note", "offers"]);
    assert_eq!(manifest.host.to_string(), "^0.3.12");
    let tables = "\n[widgets.note]\ndescription = \"A note\"\n\
                  \n[widgets.offers]\ndescription = \"The \\\"offers\\\"\"\n";
    let written = manifest.to_toml();
    assert!(written.ends_with(tables), "{written}");
    let none = composed(&offering(json!({})), &built(&[])?, &shape(Vec::new()))?;
    let none = none.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(none.host.to_string(), "^0.3");
    let source = "`package.metadata.whispercms.widgets` offers widgets, ";
    for (built, shape, why) in [
        (plain_theme()?, proposes, "which only plugins do; delete it"),
        (
            built(&[])?,
            shape(Vec::new()),
            "and the module proposes nothing; delete it",
        ),
    ] {
        let Err(problems) = composed(&offering(two.clone()), &built, &shape)? else {
            return Err(why.to_owned());
        };
        let message = format!("{source}{why}");
        assert_eq!(
            told(&problems),
            [(Setting::Widgets, "invalid-value", message)]
        );
    }
    Ok(())
}

/// specs/036-content-components contracts/sdk.md: components need the host interface that has them, and no
/// capability.
#[test]
fn a_plugin_has_components() -> TestResult {
    let error = |error| format!("{error}");
    let name = ComponentName::new("key").map_err(error)?;
    let about = ShownText::new("A \"key\"", ShownText::DESCRIPTION).map_err(error)?;
    let key = Component::new(
        name,
        about,
        Vec::new(),
        (true, true),
        "<kbd>{{ inside }}</kbd>",
    );
    let key = key.map_err(|unfit| format!("{unfit:?}"))?;
    let components = OfferedComponents::new(vec![key]).map_err(error)?;
    let having = |id: &str| RawSettings {
        id: Some(id.to_owned()),
        components: components.clone(),
        ..raw()
    };
    let composed = |raw: &RawSettings, built: &Built| -> Result<_, String> {
        Ok(compose(&settings(raw)?, built, &shape(Vec::new())))
    };
    let manifest = composed(&having("acme/hello"), &built(&[])?)?
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.components, components);
    assert_eq!(manifest.host.to_string(), "^0.3.13");
    assert!(manifest.capabilities.is_empty());
    let table = "\n[components.key]\ndescription = \"A \\\"key\\\"\"\ninside = true\ninline = true\n\
                 form = \"<kbd>{{ inside }}</kbd>\"\n";
    let written = manifest.to_toml();
    assert!(written.ends_with(table), "{written}");
    let Err(problems) = composed(&having("acme/hello"), &plain_theme()?)? else {
        return Err("a theme had components".to_owned());
    };
    let message = "`package.metadata.whispercms.components` has components, which only plugins have; delete it";
    let one = |message: String| [(Setting::Components, "invalid-value", message)];
    assert_eq!(told(&problems), one(message.to_owned()));
    // No tag begins with a digit.
    let read = ProjectSettings::new(Language::AssemblyScript, &having("4acme/hello")).err();
    let why = "`key` of `whispercms.components` cannot be a component: its tag, `publisher-plugin-component`, has \
               to begin with a letter and must not be a name that HTML has for itself";
    assert_eq!(told(&read.unwrap_or_default()), one(why.to_owned()));
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/sdk.md: a plugin that reads content needs the host interface that lets it.
/// A theme has read content since routes came, and still says so.
#[test]
fn a_plugin_that_reads_content_needs_the_host_interface_that_lets_it() -> TestResult {
    let reading = || {
        let functions = ["find", "read"].map(|name| Import {
            module: "whispercms:content".to_owned(),
            name: name.to_owned(),
            ..log_import()
        });
        shape(functions.into())
    };
    let manifest = compose(&settings(&raw())?, &built(&[])?, &reading());
    let manifest = manifest.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), "^0.3.15");
    let asked: Vec<_> = manifest.capabilities.keys().collect();
    assert_eq!(asked, [&Capability::ReadContent]);
    let theme = compose(&settings(&raw())?, &plain_theme()?, &reading());
    let theme = theme.map_err(|problems| format!("{problems:?}"))?;
    assert!(theme.capabilities.contains_key(&Capability::ReadContent));
    assert_ne!(theme.host.to_string(), "^0.3.15");
    Ok(())
}

/// specs/039-live-content-updates contracts/host-interface.md: a plugin that hears of changed content needs the host
/// interface that tells it, and requests what an owner has to grant.
#[test]
fn a_plugin_that_follows_content_needs_the_host_interface_that_tells_it() -> TestResult {
    let built = built(&[EventName::ContentChanged])?;
    let manifest = compose(&settings(&raw())?, &built, &shape(Vec::new()));
    let manifest = manifest.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.host.to_string(), "^0.3.16");
    let asked: Vec<_> = manifest.capabilities.iter().collect();
    assert_eq!(asked, [(&Capability::FollowContent, &Need::Required)]);
    Ok(())
}

/// specs/037-media-references contracts/sdk.md: media need the host interface that has them, and request what an owner
/// has to grant.
#[test]
fn a_plugin_provides_media() -> TestResult {
    let error = |error| format!("{error}");
    let about = ShownText::new("Photos", ShownText::DESCRIPTION).map_err(error)?;
    let values = ProviderValues::default();
    let media = MediaProvider::new(about, values, "https://a.example/{name}", None);
    let media = media.map_err(|wrong| format!("{wrong:?}"))?;
    let having = RawSettings {
        media: Some(media.clone()),
        ..raw()
    };
    let composed = |built: &Built| -> Result<_, String> {
        Ok(compose(&settings(&having)?, built, &shape(Vec::new())))
    };
    let manifest = composed(&built(&[])?)?.map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(manifest.media, Some(media));
    assert_eq!(manifest.host.to_string(), "^0.3.14");
    let asked: Vec<_> = manifest.capabilities.iter().collect();
    assert_eq!(asked, [(&Capability::ServeMedia, &Need::Required)]);
    let written = manifest.to_toml();
    let table = "\n[media]\ndescription = \"Photos\"\naddress = \"https://a.example/{name}\"\n";
    assert!(written.ends_with(table), "{written}");
    let Err(problems) = composed(&plain_theme()?)? else {
        return Err("a theme provided media".to_owned());
    };
    let message =
        "`package.metadata.whispercms.media` provides media, which only plugins do; delete it";
    assert_eq!(
        told(&problems),
        [(Setting::Media, "invalid-value", message.to_owned())]
    );
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/sdk.md: a plugin and a theme that say what crawlers may not read request
/// what an owner has to grant.
#[test]
fn a_project_says_what_crawlers_may_not_read() -> TestResult {
    let rules = |path: &str| {
        let path = CrawlerPath::new(path).ok_or("no path")?;
        Rules::new(BTreeSet::new(), [path].into()).ok_or("too many")
    };
    let bot = CrawlerName::new("GPTBot").ok_or("no name")?;
    let crawlers = CrawlerRules::new(rules("/a\"\\/")?, [(bot, rules("/")?)].into());
    let crawlers = crawlers.map_err(|wrong| format!("{wrong:?}"))?;
    let having = RawSettings {
        crawlers: crawlers.clone(),
        ..raw()
    };
    for (built, kind) in [(built(&[])?, "plugin"), (plain_theme()?, "theme")] {
        let manifest = compose(&settings(&having)?, &built, &shape(Vec::new()));
        let manifest = manifest.map_err(|problems| format!("{kind}: {problems:?}"))?;
        assert_eq!(manifest.crawlers, crawlers, "{kind}");
        assert_eq!(manifest.host.to_string(), "^0.3.15", "{kind}");
        let asked = manifest.capabilities.get(&Capability::GuideCrawlers);
        assert_eq!(asked, Some(&Need::Required), "{kind}");
        let written = manifest.to_toml();
        let table = "\n[discovery]\ndisallow = [\"/a\\\"\\\\/\"]\n\n[discovery.crawlers.GPTBot]\ndisallow = [\"/\"]\n";
        assert!(written.contains(table), "{kind}: {written}");
    }
    Ok(())
}

#[test]
fn every_problem_of_the_widgets_of_a_project_is_told() {
    let problems = |widgets| {
        let read = ProjectSettings::new(Language::AssemblyScript, &offering(widgets)).err();
        let problems = told(&read.unwrap_or_default()).into_iter();
        let messages = problems.map(|(setting, code, message)| {
            assert_eq!((setting, code), (Setting::Widgets, "invalid-value"));
            message
        });
        messages.collect::<Vec<_>>()
    };
    let of = "of `whispercms.widgets`";
    for (widgets, message) in [
        (json!(1), "`whispercms.widgets` must be a table".to_owned()),
        (
            json!({"offers": 1}),
            format!("`offers` {of} must be a table"),
        ),
        (
            json!({"offers": {}}),
            format!("`offers.description` {of} is required"),
        ),
        (
            json!({"offers": {"description": 1}}),
            format!("`offers.description` {of} must be text"),
        ),
        (
            json!({"offers": {"description": "x", "title": "x"}}),
            format!("`offers.title` {of} is no setting of widgets"),
        ),
    ] {
        assert_eq!(problems(widgets), [message]);
    }
    let named = problems(json!({"Offers": {"description": "x"}}));
    assert!(
        named.len() == 1 && named.concat().starts_with("`Offers` of "),
        "{named:?}"
    );
    let many = |count: usize| {
        let all = (0..count).map(|at| (format!("w{at}"), json!({"description": "x"})));
        problems(all.collect::<serde_json::Map<_, _>>().into()).len()
    };
    assert_eq!((many(16), many(17)), (0, 1));
}
