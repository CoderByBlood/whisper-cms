//! What checking packages records: the operation, the outcome, and the reason, and never who made an
//! extension or what is in it (specs/020-extension-packages/contracts/library-api.md).

#[path = "it/support/mod.rs"]
mod support;

use std::path::Path;

use application::extensions::{Operation, check_installed, check_package, seal_package};
use testkit::fakes::{FakePackageFiles, FakePackageSeal};
use testkit::packages::Package;
use testkit::telemetry::capture;

use support::packages::{FOLDER, Shop, policy, signed};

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
