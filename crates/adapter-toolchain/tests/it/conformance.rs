//! The conformance suites of `Toolchain` and `PackageFolder`, on the fixtures and the file system.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use adapter_toolchain::{Compilers, Folders};
use application::extensions::RawSettings;
use domain::content::{FieldRules, FieldValue, Written};
use domain::endpoint::{Endpoint, EndpointName, Endpoints, WrittenEndpoint, WrittenProof};
use domain::extension::project::Language;
use domain::extension::{EventName, ShownText};
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, ValueName, ValueUse,
};
use domain::service::{Service, ServiceHost, Services, WrittenKey, WrittenService, WrittenUser};
use domain::setting::{About, SettingDeclaration, SettingDeclarations, SettingName, SettingType};
use domain::theme::{Route, Routes};
use testkit::conformance::{folder, toolchain};

use crate::support::{fixture, scratch, write};

fn hello(description: &str) -> RawSettings {
    RawSettings {
        id: Some("fixtures/hello".to_owned()),
        version: Some("0.1.0".to_owned()),
        name: Some("Hello".to_owned()),
        description: Some(description.to_owned()),
        license: Some("Apache-2.0".to_owned()),
        homepage: None,
        optional: Vec::new(),
        ..RawSettings::default()
    }
}

/// The routes of the fixture `theme-small`, `first` before the others.
fn small_routes(first: [&str; 3]) -> Result<Routes, String> {
    let all = first
        .into_iter()
        .chain(["GET archive:categories", "GET /hello/{name}/"]);
    let routes: Result<Vec<Route>, _> = all.map(Route::parse).collect();
    let routes = routes.map_err(|error| error.to_string())?;
    Routes::new(routes).map_err(|problems| format!("{problems:?}"))
}

/// The endpoints of the fixture `endpoints`.
fn served() -> Result<Endpoints, String> {
    let read = |path| WrittenEndpoint {
        method: Some("GET"),
        path: Some(path),
        ..WrittenEndpoint::default()
    };
    let gets = |path| WrittenEndpoint {
        method: Some("POST"),
        ..read(path)
    };
    let proven = |path, signature, token, secret| WrittenEndpoint {
        proof: Some(WrittenProof {
            signature,
            token,
            secret: Some(secret),
        }),
        ..gets(path)
    };
    let signed = |path, form| proven(path, Some(form), None, "signing");
    let status = "Answers with a status alone, or leads to another address.";
    let all = [
        (
            "status",
            WrittenEndpoint {
                description: Some(status),
                ..read("status/{code}")
            },
        ),
        ("kinds", read("kinds/{kind}")),
        ("shorts", read("shorts/{which}")),
        ("wrong", read("wrong/{which}")),
        (
            "echo",
            WrittenEndpoint {
                description: Some("Says what it was told."),
                headers: vec!["x-kind", "webhook-id"],
                largest_message: Some(64),
                ..gets("echo/{name}/{other}")
            },
        ),
        (
            "which-are-text",
            WrittenEndpoint {
                description: Some("Says which parts of the message are text."),
                largest_message: Some(1 << 20),
                ..gets("texts")
            },
        ),
        ("github", signed("github", "github")),
        ("stripe", signed("stripe", "stripe")),
        ("shopify", signed("shopify", "shopify")),
        ("slack", signed("slack", "slack")),
        ("standard", signed("standard", "standard-webhooks")),
        (
            "token",
            proven("token", None, Some("x-gitlab-token"), "gitlab"),
        ),
    ];
    let all: Result<_, String> = all
        .iter()
        .map(|(name, written)| {
            let name = EndpointName::new(name).map_err(|error| error.to_string())?;
            let read = Endpoint::read(written).map_err(|problems| format!("{problems:?}"))?;
            Ok((name, read))
        })
        .collect();
    Endpoints::new(all?).map_err(|conflicts| format!("{conflicts:?}"))
}

/// The endpoints and the services of the fixture `services`.
fn called() -> Result<(Endpoints, Services), String> {
    let get = |path| WrittenEndpoint {
        method: Some("GET"),
        path: Some(path),
        ..WrittenEndpoint::default()
    };
    let endpoints = [
        ("every", get("every")),
        ("ask", get("ask/{path}")),
        ("refused", get("refused/{which}")),
    ];
    let endpoints: Result<_, String> = endpoints
        .iter()
        .map(|(name, written)| {
            let name = EndpointName::new(name).map_err(|error| error.to_string())?;
            let read = Endpoint::read(written).map_err(|problems| format!("{problems:?}"))?;
            Ok((name, read))
        })
        .collect();
    let endpoints = Endpoints::new(endpoints?).map_err(|conflicts| format!("{conflicts:?}"))?;
    let key = |user, header, bearer, secret| {
        Some(WrittenKey {
            bearer,
            header,
            user,
            secret,
        })
    };
    let services = [
        (
            "api.mail.example",
            WrittenService {
                description: Some("Sends mail."),
                key: key(None, None, Some("mail"), None),
                waits: false,
            },
        ),
        (
            "pay.example:8443",
            WrittenService {
                description: Some("Takes payments."),
                key: key(None, Some("x-api-key"), None, Some("pay")),
                waits: true,
            },
        ),
        (
            "printer.example",
            WrittenService {
                key: key(Some(WrittenUser("shop")), None, None, Some("printer")),
                ..WrittenService::default()
            },
        ),
    ];
    let services: Result<_, String> = services
        .iter()
        .map(|(host, written)| {
            let host = ServiceHost::parse(host).map_err(|error| error.to_string())?;
            let read = Service::read(written).map_err(|problems| format!("{problems:?}"))?;
            Ok((host, read))
        })
        .collect();
    let services = Services::new(services?).map_err(|error| error.to_string())?;
    Ok((endpoints, services))
}

/// The settings of the fixture `theme-settings`.
fn configured() -> Result<SettingDeclarations, String> {
    let about = About {
        description: ShownText::new("The colour of links.", ShownText::DESCRIPTION).ok(),
        ..About::default()
    };
    let range = FieldRules {
        min: Some(FieldValue::Integer(1)),
        max: Some(FieldValue::Integer(6)),
        ..FieldRules::default()
    };
    let blue = Written::Text("#336699");
    let one = |name, about, of, rules, default: Option<&Written<'_>>| {
        let name = SettingName::new(name)?;
        SettingDeclaration::single(name, about, (of, false), rules, default)
    };
    let accent = one(
        "accent",
        about,
        SettingType::Color,
        FieldRules::default(),
        Some(&blue),
    );
    let columns = one(
        "columns",
        About::default(),
        SettingType::Integer,
        range,
        None,
    );
    accent
        .and_then(|accent| SettingDeclarations::new(vec![accent, columns?]))
        .map_err(|error| error.to_string())
}

/// The shape of the event `everything.sent` of the fixture `emitter`: a value of every type, and one more
/// of each that may be missing.
fn everything() -> Result<EventShape, String> {
    let types = [
        ("text", "text"),
        ("integer", "integer"),
        ("number", "number"),
        ("yes", "boolean"),
        ("texts", "text[]"),
        ("integers", "integer[]"),
        ("numbers", "number[]"),
        ("answers", "boolean[]"),
    ];
    let maybe = types.map(|(name, of)| (format!("maybe_{name}"), format!("{of}?")));
    let all = types.map(|(name, of)| (name.to_owned(), of.to_owned()));
    shaped(
        all.iter()
            .chain(&maybe)
            .map(|(name, of)| (name.as_str(), of.as_str())),
    )
}

/// The shape with these values, each a name and a type.
fn shaped<'a>(values: impl Iterator<Item = (&'a str, &'a str)>) -> Result<EventShape, String> {
    let values: Result<Vec<_>, _> = values
        .map(|(name, of)| {
            let name = ValueName::new(name)?;
            ValueUse::parse(of).map(|of| (name, of))
        })
        .collect();
    values
        .and_then(EventShape::new)
        .map_err(|error| error.to_string())
}

#[test]
fn the_compilers_say_which_events_of_plugins_a_project_in_rust_declares() -> Result<(), String> {
    events_of_plugins(Language::Rust)
}

#[test]
fn the_compilers_say_which_events_of_plugins_one_in_assemblyscript_declares() -> Result<(), String>
{
    events_of_plugins(Language::AssemblyScript)
}

/// Checks the fixtures `emitter` and `subscriber` of `language`.
fn events_of_plugins(language: Language) -> Result<(), String> {
    let root = scratch()?;
    let [both, neither] = ["both", "neither"].map(|name| root.path().join(name));
    write(&both, &[("Cargo.toml", ""), ("package.json", "{}")])?;
    fs::create_dir_all(&neither).map_err(|error| error.to_string())?;
    let numbers = shaped([("numbers", "number[]")].into_iter())?;
    let declared = [
        (
            "everything.sent",
            Some("Has every type of value."),
            everything()?,
        ),
        ("nothing.sent", None, EventShape::default()),
        ("numbers.sent", Some("Has only numbers."), numbers.clone()),
    ];
    let mut emits = BTreeMap::new();
    for (name, about, shape) in declared {
        let name = LocalEventName::new(name).map_err(|error| error.to_string())?;
        let description = about.and_then(|about| ShownText::new(about, 100).ok());
        emits.insert(name, Declaration { shape, description });
    }
    let mut listens = BTreeMap::new();
    for (name, shape) in [
        ("everything.sent", everything()?),
        ("numbers.sent", numbers),
    ] {
        let name = PluginEventName::parse(&format!("fixtures/emitter:{name}"));
        listens.insert(name.map_err(|error| error.to_string())?, shape);
    }
    let named = |name: &str, title: &str, optional: &[&str], about: &str| RawSettings {
        id: Some(format!("fixtures/{name}")),
        name: Some(title.to_owned()),
        optional: optional.iter().map(|one| (*one).to_owned()).collect(),
        ..hello(about)
    };
    let sends = "Emits events with every type of value, and logs what the host says to each.";
    let emitter = named("emitter", "Emitter", &["log"], sends);
    let hears = "Logs the values of each event that the emitter sends.";
    let optional = ["log", "fixtures/emitter:numbers.sent"];
    let subscriber = named("subscriber", "Subscriber", &optional, hears);
    let started = BTreeSet::from([EventName::SystemStarted]);
    for (name, settings, handled, emits, listens) in [
        ("emitter", &emitter, &started, Some(&emits), None),
        (
            "subscriber",
            &subscriber,
            &BTreeSet::new(),
            None,
            Some(&listens),
        ),
    ] {
        toolchain::check(
            &Compilers::new(),
            &toolchain::Projects {
                missing: &root.path().join("missing"),
                both: &both,
                neither: &neither,
                good: &fixture(language.as_str(), name),
                language,
                settings,
                handled,
                emits,
                listens,
                endpoints: None,
                services: None,
                configured: None,
                routes: None,
            },
        )?;
    }
    Ok(())
}

#[test]
fn the_compilers_conform_with_a_plugin_in_rust() -> Result<(), String> {
    conform(Language::Rust, "hello")
}

#[test]
fn the_compilers_conform_with_a_theme_in_rust() -> Result<(), String> {
    conform(Language::Rust, "theme-small")
}

#[test]
fn the_compilers_conform_with_endpoints_in_rust() -> Result<(), String> {
    conform(Language::Rust, "endpoints")
}

#[test]
fn the_compilers_conform_with_services_in_rust() -> Result<(), String> {
    conform(Language::Rust, "services")
}

#[test]
fn the_compilers_conform_with_services_in_assemblyscript() -> Result<(), String> {
    conform(Language::AssemblyScript, "services")
}

#[test]
fn the_compilers_conform_with_a_plugin_in_assemblyscript() -> Result<(), String> {
    conform(Language::AssemblyScript, "hello")
}

#[test]
fn the_compilers_conform_with_a_theme_in_assemblyscript() -> Result<(), String> {
    conform(Language::AssemblyScript, "theme-small")
}

#[test]
fn the_compilers_conform_with_endpoints_in_assemblyscript() -> Result<(), String> {
    conform(Language::AssemblyScript, "endpoints")
}

#[test]
fn the_compilers_conform_with_settings_in_rust() -> Result<(), String> {
    conform(Language::Rust, "theme-settings")
}

#[test]
fn the_compilers_conform_with_settings_in_assemblyscript() -> Result<(), String> {
    conform(Language::AssemblyScript, "theme-settings")
}

/// Checks the fixture `project` of `language`. One at a time, as a test has only so long.
fn conform(language: Language, project: &str) -> Result<(), String> {
    let root = scratch()?;
    let both = root.path().join("both");
    let neither = root.path().join("neither");
    write(&both, &[("Cargo.toml", ""), ("package.json", "{}")])?;
    fs::create_dir_all(&neither).map_err(|error| error.to_string())?;
    let handled = BTreeSet::from([EventName::RequestReceived]);
    let settings = hello("Logs the path of each request.");
    // Those of Rust are in the order of the source, and those of AssemblyScript in that of the
    // documentation, before those of `package.json`.
    let routes = small_routes(match language {
        Language::Rust => ["GET fallback", "GET home", "GET post"],
        Language::AssemblyScript => ["GET home", "GET post", "GET fallback"],
    })?;
    let small = RawSettings {
        id: Some("fixtures/theme-small".to_owned()),
        name: Some("Small theme".to_owned()),
        ..hello("Answers the front page, posts, categories, and an address of its own.")
    };
    let shows = RawSettings {
        id: Some("fixtures/theme-settings".to_owned()),
        name: Some("Theme with settings".to_owned()),
        ..hello("Shows its settings, which the handler and the template read.")
    };
    let answers = RawSettings {
        id: Some("fixtures/endpoints".to_owned()),
        name: Some("Endpoints".to_owned()),
        optional: vec!["log".to_owned()],
        ..hello("Answers with every status, type, and header, and to every form of proof.")
    };
    let calls = RawSettings {
        id: Some("fixtures/services".to_owned()),
        name: Some("Services".to_owned()),
        ..answers.clone()
    };
    let calls = RawSettings {
        description: Some("Calls services in every way, and says what comes of it.".to_owned()),
        ..calls
    };
    let served = served()?;
    let (asked, called) = called()?;
    let endpoints = match project {
        "endpoints" => Some(&served),
        "services" => Some(&asked),
        _ => None,
    };
    let (settings, handled) = match project {
        "theme-small" => (&small, &BTreeSet::new()),
        "theme-settings" => (&shows, &BTreeSet::new()),
        "endpoints" => (&answers, &BTreeSet::new()),
        "services" => (&calls, &BTreeSet::new()),
        _ => (&settings, &handled),
    };
    let configured = configured()?;
    let any = Route::parse("GET fallback").map_err(|error| error.to_string())?;
    let any = Routes::new(vec![any]).map_err(|problems| format!("{problems:?}"))?;
    let routes = match project {
        "theme-small" => Some(&routes),
        "theme-settings" => Some(&any),
        _ => None,
    };
    toolchain::check(
        &Compilers::new(),
        &toolchain::Projects {
            missing: &root.path().join("missing"),
            both: &both,
            neither: &neither,
            good: &fixture(language.as_str(), project),
            language,
            settings,
            handled,
            emits: None,
            listens: None,
            endpoints,
            services: (project == "services").then_some(&called),
            configured: (project == "theme-settings").then_some(&configured),
            routes,
        },
    )
}

#[test]
fn the_folders_conform() -> Result<(), String> {
    let root = scratch()?;
    let package = root.path().join("package");
    folder::check(
        &Folders,
        &package,
        |path, bytes| {
            fs::write(package.join(path), bytes).ok();
        },
        |path| fs::read(package.join(path)).ok(),
    )
}
