//! The conformance suites of `Toolchain` and `PackageFolder`, on the fixtures and the file system.

use std::collections::BTreeSet;
use std::fs;

use adapter_toolchain::{Compilers, Folders};
use application::extensions::RawSettings;
use domain::extension::EventName;
use domain::extension::project::Language;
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
