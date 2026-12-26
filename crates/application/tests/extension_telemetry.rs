//! What checking packages records: the operation, the outcome, and the reason, and never who made an
//! extension or what is in it (specs/020-extension-packages/contracts/library-api.md).

#[path = "it/support/mod.rs"]
mod support;

use std::path::Path;

use application::extensions::{
    LoadPorts, Operation, check_installed, check_package, load_installed, seal_package,
};
use domain::extension::PluginOrder;
use testkit::fakes::{FakePackageFiles, FakePackageSeal, FakeSandbox};
use testkit::packages::Package;
use testkit::telemetry::capture;

use support::packages::{FOLDER, Shop, policy, signed};
use support::settings::{Site, with};

/// The fields `operation`, `outcome`, and `reason` of every check that `run` recorded, and the same
/// from the counter.
fn recorded(shop: &Shop, run: impl FnOnce()) -> Vec<[String; 3]> {
    let ((), captured) = capture(|_| run());
    let text = format!("{:?}{:?}", captured.spans, captured.events);
    for secret in ["SECRET", "ssh-ed25519"] {
        assert!(!text.contains(secret), "{text}");
    }
    let spans: Vec<[String; 3]> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.check")
        .map(|span| {
            ["operation", "outcome", "reason"]
                .map(|name| span.fields.get(name).cloned().unwrap_or_default())
        })
        .collect();
    let metrics = shop.metrics.recorded();
    let counted: Vec<[String; 3]> = metrics
        .iter()
        .filter(|metric| metric.name == "whisper.extension.checks")
        .map(|metric| {
            assert_eq!(metric.labels.len(), 3);
            ["operation", "outcome", "reason"].map(|name| {
                let label = metric.labels.iter().find(|(label, _)| *label == name);
                label.map_or_default(|(_, value)| (*value).to_owned())
            })
        })
        .collect();
    let timed = metrics
        .iter()
        .filter(|metric| metric.name == "whisper.extension.check.duration")
        .inspect(|metric| assert_eq!(metric.labels.len(), 1))
        .count();
    assert_eq!(counted, spans);
    assert_eq!(timed, spans.len());
    spans
}

/// specs/029-extension-configuration contracts/configuration.md, *Telemetry*.
#[test]
fn loading_records_how_many_settings_there_are_and_none_of_them() {
    let package = Package::plugin("acme/a", "1.0.0").stating(
        "[capabilities.read-settings]\nneed = \"required\"\n[settings.name]\ntype = \"text\"\n\
         [settings.days]\ntype = \"integer\"\ndefault = 14\n",
    );
    let top = Path::new("/site/extensions");
    let recorded = |lines: &str| {
        let files = signed(package.clone());
        let files = files.add_to(FakePackageFiles::default(), &top.join("acme/a"));
        let text = format!("schema = 1\n[settings]\n{lines}");
        let shop = Shop::new(with(files, &[("acme/a/settings.toml", &text)]));
        let site = Site::new(&["production"]);
        let ((), captured) = capture(|_| {
            let mut check = shop.ports();
            check.settings = Some(site.settings());
            let sandbox = &FakeSandbox::default();
            let ports = LoadPorts { check, sandbox };
            let policy = policy(&[("acme", &[1])]);
            let _ = load_installed(&ports, top, &policy, (None, &PluginOrder::default()));
        });
        let told = format!(
            "{:?}{:?}{:?}",
            captured.spans, captured.events, shop.metrics
        );
        assert!(!told.contains("SECRET"), "{told}");
        let mut spans = captured.spans.into_iter();
        let span = spans.find(|span| span.name == "whisper.extension.check");
        span.unwrap().fields.get("settings").cloned()
    };
    assert_eq!(recorded("name = \"SECRET\"\n").as_deref(), Some("2"));
    assert_eq!(recorded("days = \"SECRET\"\n").as_deref(), Some("2"));
}

/// specs/033-child-themes FR-028.
#[test]
fn a_child_that_shows_the_site_is_told_with_its_parent() {
    let top = Path::new("/site/extensions");
    let own = Package::child("acme/harbour", "0.1.0", ("acme/plain", "^1"))
        .with("templates/post.html", b"mine")
        .with("assets/new.css", b"");
    let files = signed(own).add_to(FakePackageFiles::default(), &top.join("acme/harbour"));
    let theirs = signed(Package::theme("acme/plain", "1.2.3"));
    let mut shop = Shop::new(theirs.add_to(files, &top.join("acme/plain")));
    let shape = testkit::packages::modules::answering_shape();
    let module = Package::theme("acme/plain", "1.2.3").files()["module.wasm"].clone();
    shop.modules = shop.modules.shaping(&module, shape);
    let theme = support::packages::extension("acme/harbour");
    let (found, captured) = capture(|_| {
        let sandbox = &FakeSandbox::default();
        let ports = LoadPorts {
            check: shop.ports(),
            sandbox,
        };
        let order = PluginOrder::default();
        let trusted = policy(&[("acme", &[1])]);
        load_installed(&ports, top, &trusted, (Some(&theme), &order)).refused
    });
    assert_eq!(found, []);
    let mut events = captured.events.iter();
    let told = events.find(|one| one.message == "a theme is shown with its parent");
    let fields = &told.unwrap().fields;
    for (name, value) in [
        ("theme", "acme/harbour"),
        ("version", "0.1.0"),
        ("parent", "acme/plain"),
        ("parent_version", "1.2.3"),
        ("overrides", "1"),
        ("adds", "1"),
    ] {
        assert_eq!(fields.get(name).map(String::as_str), Some(value), "{name}");
    }
}

fn row(operation: &str, outcome: &str, reason: &str) -> [String; 3] {
    [operation, outcome, reason].map(str::to_owned)
}

#[test]
fn every_check_records_what_it_was_for_and_its_outcome() {
    let plain = Package::plugin("acme/a", "1.0.0").manifest_with("kind", "name = \"SECRET\"\nkind");
    let good = signed(plain.clone());
    let shop = Shop::with(&good);
    for (operation, name) in [
        (Operation::Validate, "validate"),
        (Operation::Install, "install"),
    ] {
        let shop = Shop::with(&good);
        let rows = recorded(&shop, || {
            check_package(&shop.ports(), Path::new(FOLDER), None, None, operation).unwrap();
        });
        assert_eq!(rows, [row(name, "accepted", "none")]);
    }
    let rows = recorded(&shop, || {
        let nobody = policy(&[]);
        let folder = Path::new(FOLDER);
        let checked = check_package(
            &shop.ports(),
            folder,
            None,
            Some(&nobody),
            Operation::Validate,
        );
        assert!(checked.is_err());
    });
    assert_eq!(rows, [row("validate", "refused", "unknown-publisher")]);
    let shop = Shop::with(&plain);
    let rows = recorded(&shop, || {
        seal_package(
            &shop.ports(),
            &FakePackageSeal::default(),
            Path::new(FOLDER),
        )
        .unwrap();
    });
    assert_eq!(rows, [row("seal", "accepted", "none")]);
}

#[test]
fn each_installed_package_is_a_check_of_its_own() {
    let place = |files, name: &str, package: &Package| {
        package.add_to(files, &Path::new("/x/extensions/acme").join(name))
    };
    let good = signed(Package::plugin("acme/a", "1.0.0"));
    let files = place(FakePackageFiles::default(), "a", &good);
    let shop = Shop::new(place(files, "b", &good));
    let rows = recorded(&shop, || {
        let _ = check_installed(&shop.ports(), Path::new("/x/extensions"), None);
    });
    assert_eq!(
        rows,
        [
            row("load", "accepted", "none"),
            row("load", "refused", "wrong-place")
        ]
    );
}
