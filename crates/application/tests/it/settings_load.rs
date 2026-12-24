//! What an extension's settings are when a server loads it, and what keeps it from being loaded
//! (specs/029-extension-configuration/data-model.md, *The settings of an extension at the start*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;
use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{LoadPorts, LoadedExtensions, load_installed};
use domain::extension::{Capability, PluginOrder};
use domain::policy::{Grants, PolicySet};
use testkit::fakes::{FakePackageFiles, FakeSandbox};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, all, extension, module, policy, signed};
use crate::support::settings::{Site, with};

const TOP: &str = "/site/extensions";
const DAYS: &str = "[settings.days]\ntype = \"integer\"\ndefault = 14\nmax = 90\n";

/// `package` that asks for its settings, as it `needs` them, and declares `settings`.
fn declaring(package: Package, needs: &str, settings: &str) -> Package {
    package.stating(&format!(
        "[capabilities.read-settings]\nneed = \"{needs}\"\n{settings}"
    ))
}

fn shop(needs: &str, settings: &str) -> Package {
    declaring(Package::plugin("acme/shop", "1.0.0"), needs, settings)
}

/// A policy that lets each of `extensions` read its settings.
fn granting(extensions: &[&str]) -> PolicySet {
    let grants = extensions.iter().map(|id| {
        let capabilities = vec![Capability::ReadSettings];
        Grants::new(extension(id), capabilities).unwrap()
    });
    policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap()
}

/// What a server for `production` makes of `packages`, with these settings `files`.
fn load(
    packages: &[(&str, Package)],
    files: &[(&str, &str)],
    policy: &PolicySet,
    sandbox: &FakeSandbox,
) -> LoadedExtensions<Vec<u8>> {
    let packages = packages.iter();
    let packages = packages.fold(FakePackageFiles::default(), |files, (id, package)| {
        let package = signed(package.clone().with("module.wasm", &module(id)));
        package.add_to(files, &Path::new(TOP).join(id))
    });
    let mut shop = Shop::new(with(packages, files));
    shop.modules = shop
        .modules
        .shaping(&module("acme/spare"), modules::answering_shape());
    let site = Site::new(&["production", "staging"]);
    let mut check = shop.ports();
    check.settings = Some(site.settings());
    let (theme, order) = (extension("acme/plain"), PluginOrder::default());
    let ports = LoadPorts { check, sandbox };
    load_installed(&ports, Path::new(TOP), policy, (Some(&theme), &order)).without_templates()
}

fn shared(lines: &str) -> String {
    format!("schema = 1\n[settings]\n{lines}")
}

/// What `found` refuses, with the reason and the files that have a problem.
fn refused(found: &LoadedExtensions<Vec<u8>>) -> Vec<(&str, ProblemCode, Vec<String>)> {
    let refused = found.refused.iter().map(|one| {
        let files = all(&one.problems).into_iter();
        let files = files.map(|one| one.file.to_string_lossy().replace('\\', "/"));
        (&*one.place, one.reason, files.collect())
    });
    refused.collect()
}

#[test]
fn an_extension_has_its_settings_before_it_starts() {
    let packages = [
        (
            "acme/other",
            declaring(Package::plugin("acme/other", "1.0.0"), "required", DAYS),
        ),
        ("acme/shop", shop("required", DAYS)),
    ];
    let files = [("acme/shop/settings.toml", &*shared("days = 30\n"))];
    let sandbox = FakeSandbox::default();
    let policy = granting(&["acme/shop", "acme/other"]);
    let found = load(&packages, &files, &policy, &sandbox);
    assert_eq!(refused(&found), []);
    // Each only its own.
    let runs = sandbox.runs();
    let runs = runs.iter().map(|(run, access)| {
        let id = ["acme/other", "acme/shop"]
            .into_iter()
            .find(|id| module(id) == *run);
        (id.unwrap(), access.settings().unwrap().json())
    });
    let expected = [
        ("acme/other", r#"{"days":14}"#.to_owned()),
        ("acme/shop", r#"{"days":30}"#.to_owned()),
    ];
    assert_eq!(runs.collect::<BTreeSet<_>>(), expected.into());
    let settings = found.loaded[1].settings.as_ref().unwrap();
    assert_eq!(found.loaded[1].access.settings(), Some(settings));
    assert_eq!(found.loaded[1].sources.environments.len(), 2);
}

#[test]
fn without_the_grant_an_extension_gets_nothing() {
    let sandbox = FakeSandbox::default();
    let files = [("acme/shop/settings.toml", &*shared("days = 30\n"))];
    let packages = [("acme/shop", shop("optional", DAYS))];
    let found = load(&packages, &files, &granting(&[]), &sandbox);
    assert_eq!(found.loaded[0].access.settings(), None);
    assert_eq!(sandbox.runs()[0].1.settings(), None);
    assert!(found.loaded[0].settings.is_some());
    // One that needs them does not run.
    let packages = [("acme/shop", shop("required", DAYS))];
    let found = load(&packages, &files, &granting(&[]), &sandbox);
    let manifest = format!("{TOP}/acme/shop/extension.toml");
    let reason = ProblemCode::CapabilityNotGranted;
    assert_eq!(
        refused(&found),
        [("extensions/acme/shop", reason, vec![manifest.clone()])]
    );
    // What is wrong with its settings is told in the same run.
    let files = [("acme/shop/settings.toml", &*shared("days = 91\n"))];
    let found = load(&packages, &files, &granting(&[]), &sandbox);
    let settings = "/site/settings/acme/shop/settings.toml".to_owned();
    let reason = ProblemCode::InvalidValue;
    assert_eq!(
        refused(&found),
        [("extensions/acme/shop", reason, vec![manifest, settings])]
    );
}

#[test]
fn a_mistake_refuses_the_extension_and_nothing_else() {
    let packages = [
        ("acme/other", Package::plugin("acme/other", "1.0.0")),
        ("acme/shop", shop("optional", DAYS)),
    ];
    let wrong = shared("days = 91\n");
    let sandbox = FakeSandbox::default();
    for grants in [&["acme/shop"][..], &[]] {
        let files = [("acme/shop/settings.toml", &*wrong)];
        let found = load(&packages, &files, &granting(grants), &sandbox);
        assert_eq!(found.loaded.len(), 1);
        let file = "/site/settings/acme/shop/settings.toml".to_owned();
        assert_eq!(
            refused(&found),
            [(
                "extensions/acme/shop",
                ProblemCode::InvalidValue,
                vec![file]
            )]
        );
        assert_eq!(found.review.problems, []);
    }
    let runs = sandbox.runs();
    assert!(runs.iter().all(|(run, _)| *run == module("acme/other")));
    // One in another environment is told, and keeps nothing from being loaded.
    let files = [("acme/shop/settings.staging.toml", &*wrong)];
    let found = load(&packages, &files, &granting(&["acme/shop"]), &sandbox);
    assert_eq!(found.loaded.len(), 2);
    let told = found
        .review
        .problems
        .iter()
        .map(|one| (&*one.file, one.code));
    let file = Path::new("/site/settings/acme/shop/settings.staging.toml");
    assert_eq!(
        told.collect::<Vec<_>>(),
        [(file, ProblemCode::InvalidValue)]
    );
}

/// Scenario 3 of US4, and a theme that is meant to show the site.
#[test]
fn a_theme_that_does_not_show_the_site_is_checked_too() {
    let theme = |id: &str| declaring(Package::theme(id, "1.0.0"), "optional", DAYS);
    let packages = [
        ("acme/plain", theme("acme/plain")),
        ("acme/spare", theme("acme/spare")),
    ];
    let wrong = shared("days = 91\n");
    let sandbox = FakeSandbox::default();
    let policy = granting(&["acme/plain", "acme/spare"]);
    let found = load(&packages, &[], &policy, &sandbox);
    assert_eq!(found.refused, []);
    assert_eq!((found.loaded.len(), found.installed.len()), (1, 1));
    let files = [("acme/spare/settings.toml", &*wrong)];
    let found = load(&packages, &files, &policy, &sandbox);
    assert_eq!((found.loaded.len(), found.installed.len()), (1, 0));
    assert_eq!(refused(&found)[0].0, "extensions/acme/spare");
    let files = [("acme/plain/settings.toml", &*wrong)];
    let found = load(&packages, &files, &policy, &sandbox);
    assert_eq!((found.loaded.len(), found.installed.len()), (0, 1));
}

/// FR-011.
#[test]
fn every_change_to_a_value_changes_the_fingerprint() {
    let sandbox = FakeSandbox::default();
    let print = |needs: &str, declared: &str, files: &[(&str, &str)], granted: &[&str]| {
        let packages = [("acme/shop", shop(needs, declared))];
        load(&packages, files, &granting(granted), &sandbox).fingerprint()
    };
    let file = "acme/shop/settings.toml";
    for granted in [&["acme/shop"][..], &[]] {
        let of = |files: &[(&str, &str)]| print("optional", DAYS, files, granted);
        let (thirty, again) = (shared("days = 30\n"), shared("# Net.\ndays = 30\n"));
        let (forty, default) = (shared("days = 40\n"), shared("days = 14\n"));
        assert_eq!(of(&[(file, &thirty)]), of(&[(file, &again)]));
        assert_eq!(of(&[]), of(&[(file, &default)]));
        let prints = [of(&[]), of(&[(file, &thirty)]), of(&[(file, &forty)])];
        assert_eq!(BTreeSet::from(prints.map(|one| one.to_string())).len(), 3);
        // Nothing of another environment does.
        let own = "acme/shop/settings.staging.toml";
        assert_eq!(of(&[(own, &thirty)]), of(&[]));
        let own = "acme/shop/settings.production.toml";
        assert_eq!(of(&[(own, &thirty)]), of(&[(file, &thirty)]));
    }
    // A version with another default is another package anyway.
    let other = DAYS.replace("14", "15");
    let all = &["acme/shop"][..];
    assert_ne!(
        print("optional", DAYS, &[], all),
        print("optional", &other, &[], all)
    );
}

/// The fingerprint of a site whose extensions declare no settings is what it was before they could.
#[test]
fn without_settings_the_fingerprint_is_as_before() {
    let packages = [("acme/shop", Package::plugin("acme/shop", "1.0.0"))];
    let found = load(&packages, &[], &granting(&[]), &FakeSandbox::default());
    assert_eq!(found.loaded[0].settings, None);
    let package = found.loaded[0].package.fingerprint();
    let text = format!("acme/shop {package} \n");
    let before = domain::configuration::Fingerprint::of(text.as_bytes());
    assert_eq!(found.fingerprint(), before);
}
