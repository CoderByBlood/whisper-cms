//! The conformance suites of `Toolchain` and `PackageFolder`, on the fixtures and the file system.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use adapter_toolchain::{Compilers, Folders};
use application::extensions::RawSettings;
use domain::extension::project::Language;
use domain::extension::{EventName, ShownText};
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, ValueName, ValueUse,
};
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
fn the_compilers_say_which_events_of_plugins_a_project_declares() -> Result<(), String> {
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
    for language in Language::ALL {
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
                    routes: None,
                },
            )?;
        }
    }
    Ok(())
}

#[test]
fn the_compilers_conform_in_both_languages() -> Result<(), String> {
    let root = scratch()?;
    let both = root.path().join("both");
    let neither = root.path().join("neither");
    write(&both, &[("Cargo.toml", ""), ("package.json", "{}")])?;
    fs::create_dir_all(&neither).map_err(|error| error.to_string())?;
    let handled = BTreeSet::from([EventName::RequestReceived]);
    let settings = hello("Logs the path of each request.");
    // Those of Rust are in the order of the source, and those of AssemblyScript in that of the
    // documentation, before those of `package.json`.
    let in_rust = small_routes(["GET fallback", "GET home", "GET post"])?;
    let in_assemblyscript = small_routes(["GET home", "GET post", "GET fallback"])?;
    let small = RawSettings {
        id: Some("fixtures/theme-small".to_owned()),
        name: Some("Small theme".to_owned()),
        ..hello("Answers the front page, posts, categories, and an address of its own.")
    };
    for (language, folder, routes) in [
        (Language::Rust, "rust", &in_rust),
        (
            Language::AssemblyScript,
            "assemblyscript",
            &in_assemblyscript,
        ),
    ] {
        for (name, settings, handled, routes) in [
            ("hello", &settings, &handled, None),
            ("theme-small", &small, &BTreeSet::new(), Some(routes)),
        ] {
            toolchain::check(
                &Compilers::new(),
                &toolchain::Projects {
                    missing: &root.path().join("missing"),
                    both: &both,
                    neither: &neither,
                    good: &fixture(folder, name),
                    language,
                    settings,
                    handled,
                    emits: None,
                    listens: None,
                    routes,
                },
            )?;
        }
    }
    Ok(())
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
