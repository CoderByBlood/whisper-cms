//! The conformance suites of `Toolchain` and `PackageFolder`, on the fixtures and the file system.

use std::collections::BTreeSet;
use std::fs;

use adapter_toolchain::{Compilers, Folders};
use application::extensions::RawSettings;
use domain::extension::EventName;
use domain::extension::project::Language;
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
    }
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
    for (language, folder) in [
        (Language::Rust, "rust"),
        (Language::AssemblyScript, "assemblyscript"),
    ] {
        let good = fixture(folder, "hello");
        toolchain::check(
            &Compilers::new(),
            &toolchain::Projects {
                missing: &root.path().join("missing"),
                both: &both,
                neither: &neither,
                good: &good,
                language,
                settings: &settings,
                handled: &handled,
            },
        )?;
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
