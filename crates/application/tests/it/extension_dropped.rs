//! Which extensions a commit withdraws, and which have a fault (specs/040-blue-green-swaps FR-028).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::{LoadPorts, LoadedExtensions, load_installed};
use application::serving::dropped;
use domain::extension::{Capability, ModuleShape, Need, PluginOrder};
use domain::policy::{Grants, PolicySet};
use testkit::fakes::{FakePackageFiles, FakeSandbox};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, extension, key, module, policy};

const TOP: &str = "/site/extensions";
const EMITS: &str = "[emits.viewed]\nvalues = { price = \"number\" }\n";
const LISTENS: &str = "[listens.\"acme/a:viewed\"]\nvalues = { price = \"number\" }\n";

/// The plugin `id` that needs `rights` and has these tables in its manifest.
fn plugin(id: &str, rights: &[Capability], tables: &str) -> Package {
    let rights = rights.iter();
    rights
        .fold(Package::plugin(id, "1.0.0"), |package, right| {
            package.requesting(*right, Need::Required)
        })
        .stating(tables)
}

/// A policy that trusts the keys of these numbers for `acme`, and grants these rights.
fn allowing(keys: &[u8], grants: &[(&str, &[Capability])]) -> PolicySet {
    let publishers: &[(&str, &[u8])] = if keys.is_empty() {
        &[]
    } else {
        &[("acme", keys)]
    };
    let grants = grants.iter();
    let grants = grants.map(|(id, rights)| Grants::new(extension(id), rights.to_vec()).unwrap());
    let set = policy(publishers).with_grants(grants.collect());
    set.unwrap()
}

/// The extensions of a site with this `policy` and these packages, each signed with the key of a number. The theme that it
/// shows is `acme/shown`.
fn load(policy: &PolicySet, packages: &[(&str, &Package, u8)]) -> LoadedExtensions<Vec<u8>> {
    let files = packages.iter();
    let files = files.fold(
        FakePackageFiles::default(),
        |files, (id, package, signer)| {
            let package = (*package).clone().with("module.wasm", &module(id));
            let package = package.signed_for_fakes(&key(*signer));
            package.add_to(files, &Path::new(TOP).join(id))
        },
    );
    let mut shop = Shop::new(files);
    for (id, package, _) in packages {
        let manifest = package.text("extension.toml");
        let shape = if manifest.contains("\"theme\"") {
            modules::answering_shape()
        } else if manifest.contains("[listens.") {
            modules::echoing_shape()
        } else {
            ModuleShape::default()
        };
        shop.modules = shop.modules.shaping(&module(id), shape);
    }
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let shown = extension("acme/shown");
    let order = PluginOrder::default();
    load_installed(&ports, Path::new(TOP), policy, (Some(&shown), &order)).without_templates()
}

/// The names of what a commit withdraws, and of what has a fault in it.
fn told(
    old: &LoadedExtensions<Vec<u8>>,
    policy: &PolicySet,
    packages: &[(&str, &Package, u8)],
) -> [Vec<String>; 2] {
    let new = load(policy, packages);
    let found = dropped(old, (&new, policy));
    let names = [&found.withdrawn, &found.failed].map(|all| {
        let names = all
            .iter()
            .map(|one| one.place.replace("extensions/acme/", ""));
        names.collect::<Vec<_>>()
    });
    for name in &names[0] {
        assert!(found.withdraws(&extension(&format!("acme/{name}"))));
    }
    for name in &names[1] {
        assert!(!found.withdraws(&extension(&format!("acme/{name}"))));
    }
    names
}

#[test]
fn only_what_the_policy_takes_away_is_withdrawn() {
    const LOG: Capability = Capability::Log;
    const SEE: Capability = Capability::ObserveRequests;
    let one = plugin("acme/a", &[LOG], "");
    let newer = one.clone().manifest_with("\"1.0.0\"", "\"1.0.1\"");
    let more = plugin("acme/a", &[LOG, SEE], "");
    let granted = allowing(&[1], &[("acme/a", &[LOG])]);
    let old = load(&granted, &[("acme/a", &one, 1)]);
    assert!(old.refused.is_empty() && old.loaded.len() == 1, "{old:?}");

    let none = [vec![], vec![]];
    let withdrawn = [vec!["a".to_owned()], vec![]];
    let failed = [vec![], vec!["a".to_owned()]];
    // The policy, the package, who signed it, and what is said of it.
    let cases: [(PolicySet, &Package, u8, &[Vec<String>; 2]); 9] = [
        (granted.clone(), &one, 1, &none),
        (granted.clone(), &newer, 1, &none),
        // The right, and the trust in the key or in the publisher.
        (allowing(&[1], &[]), &one, 1, &withdrawn),
        (allowing(&[1], &[("acme/a", &[SEE])]), &more, 1, &withdrawn),
        (allowing(&[2], &[("acme/a", &[LOG])]), &one, 1, &withdrawn),
        (allowing(&[], &[]), &one, 1, &withdrawn),
        // Whatever else is wrong: the former package may not go on.
        (allowing(&[1], &[]), &one, 2, &withdrawn),
        // A new version wants more, or somebody else signed it.
        (granted.clone(), &more, 1, &failed),
        (granted, &one, 2, &failed),
    ];
    for (number, (policy, package, signer, expected)) in cases.iter().enumerate() {
        let found = told(&old, policy, &[("acme/a", package, *signer)]);
        assert_eq!(&found, *expected, "{number}");
    }
}

/// What needs the events of a plugin goes with it, but not if the plugin itself has a fault.
#[test]
fn what_cannot_be_without_a_withdrawn_plugin_goes_with_it() {
    const LOG: Capability = Capability::Log;
    let emits = [LOG, Capability::EmitEvents];
    let first = plugin("acme/a", &emits, EMITS);
    let second = plugin("acme/b", &[LOG], LISTENS);
    let third = plugin("acme/c", &[LOG], "");
    let grants: [(&str, &[Capability]); 3] =
        [("acme/a", &emits), ("acme/b", &[LOG]), ("acme/c", &[LOG])];
    let packages = [
        ("acme/a", &first, 1),
        ("acme/b", &second, 1),
        ("acme/c", &third, 1),
    ];
    let all = allowing(&[1], &grants);
    let old = load(&all, &packages);
    assert!(old.refused.is_empty() && old.loaded.len() == 3, "{old:?}");

    let without = allowing(&[1], &grants[1..]);
    let names = |all: &[&str]| all.iter().map(|&one| one.to_owned()).collect::<Vec<_>>();
    let expected = [names(&["a", "b"]), vec![]];
    assert_eq!(told(&old, &without, &packages), expected);
    // One of them has a fault of its own, and could still be there.
    let mut stranger = packages;
    stranger[1].2 = 2;
    assert_eq!(
        told(&old, &without, &stranger),
        [names(&["a"]), names(&["b"])]
    );
    let mut forged = packages;
    forged[0].2 = 2;
    assert_eq!(told(&old, &all, &forged), [vec![], names(&["a", "b"])]);
}

/// A theme that is only installed uses no right, but its publisher has to be trusted.
#[test]
fn an_unused_theme_can_only_lose_its_publisher() {
    let theme = Package::theme("acme/spare", "1.0.0").requesting(Capability::Log, Need::Required);
    let trusted = allowing(&[1], &[]);
    let old = load(&trusted, &[("acme/spare", &theme, 1)]);
    assert_eq!((old.installed.len(), old.refused.len()), (1, 0), "{old:?}");
    let spare = || vec!["spare".to_owned()];
    let found = told(&old, &trusted, &[("acme/spare", &theme, 2)]);
    assert_eq!(found, [vec![], spare()]);
    let found = told(&old, &allowing(&[2], &[]), &[("acme/spare", &theme, 1)]);
    assert_eq!(found, [spare(), vec![]]);
}
