//! What docs/guide/extensions.md says of events of plugins is true: its two plugins build and pass their
//! tests in both languages and fit each other, and its tables are those of the code
//! (specs/081-plugin-events FR-027).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use adapter_config::TomlFiles;
use application::extensions::parse_manifest;
use domain::extension::{Capability, Manifest, RequestBudget};
use domain::plugin_event::{EmitLimits, EmitRefusal, EventShape, ValueKind};

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::{codes, column_of, write};

const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");
const POLICY: &str = include_str!("../../../../docs/guide/policy.md");

/// The manifest that the build writes for the documentation's plugin of `kind` in `language`, which then
/// passes its test.
fn built(kind: &str, language: &str) -> Manifest {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    // What the documentation says to replace.
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(DOCS, kind, language, &folder);
    build(&shop, &folder);
    let (tested, _) = shop.run(&["test", &arg(&folder)], 0);
    assert!(tested.ends_with("1 test, 0 failed\n"), "{tested}");
    if kind == "listens" {
        // A step that fails is named by the full name of its event.
        let wrong = "format = 1\n[[test]]\nname = \"wrong\"\n[[test.step]]\n\
                     send = \"acme/shop:product.viewed\"\nvalues = { product = \"x\", on_sale = false }\n\
                     expect = { lines = [] }\n";
        let file = shop.work().join("wrong.toml");
        fs::write(&file, wrong).unwrap();
        let (tested, _) = shop.run(&["test", &arg(&folder), &arg(&file)], 1);
        let step = "step 1 (acme/shop:product.viewed) lines: ";
        assert!(tested.contains(step), "{tested}");
    }
    let text = fs::read(folder.join("package/extension.toml")).unwrap();
    parse_manifest(&TomlFiles, Path::new("extension.toml"), &text).unwrap()
}

/// The two plugins in `language`, of which the second listens to what the first emits.
fn are_built_and_fit(language: &str) {
    let (shop, notices) = std::thread::scope(|scope| {
        let shop = scope.spawn(|| built("emits", language));
        let notices = built("listens", language);
        (shop.join().unwrap(), notices)
    });
    assert_eq!((shop.emits.len(), notices.listens.len()), (1, 1));
    for (name, declared) in &shop.emits {
        assert_eq!(name.as_str(), "product.viewed");
        let about = declared
            .description
            .as_ref()
            .map(domain::extension::ShownText::as_str);
        assert_eq!(about, Some("A visitor looks at a product."));
    }
    for (name, used) in &notices.listens {
        assert_eq!(name.to_string(), "acme/shop:product.viewed");
        let declared = shop.emits.get(name.event()).unwrap();
        assert_eq!(used.shape.fits(&declared.shape), Ok(()));
    }
}

#[test]
fn the_plugins_in_rust_are_built_tested_and_fit() {
    are_built_and_fit("rust");
}

#[test]
fn the_plugins_in_assemblyscript_are_built_tested_and_fit() {
    are_built_and_fit("assemblyscript");
}

#[test]
fn the_types_limits_and_reasons_are_those_of_the_code() {
    let heading = "\n### Names, values, and types\n";
    let types = column_of(DOCS, heading, 0).into_iter().flat_map(codes);
    let kinds: Vec<_> = ValueKind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(types.collect::<Vec<_>>(), kinds);
    let kib = |bytes: usize| format!("{} KiB", bytes >> 10);
    let (work, time) = RequestBudget::LEAST_PART;
    assert_eq!(work, 100_000);
    let limits = [
        EmitLimits::EVENTS.to_string(),
        kib(EmitLimits::DATA),
        kib(EmitLimits::VALUE),
        EmitLimits::DECLARED.to_string(),
        EventShape::VALUES.to_string(),
        "100,000 units".to_owned(),
        format!("{} milliseconds", time.as_secs_f64() * 1_000.0),
    ];
    let heading = "\n### Leave work for those who listen\n";
    assert_eq!(column_of(DOCS, heading, 1), limits);
    let heading = "\n### Refused events\n";
    let numbers = column_of(DOCS, heading, 0);
    let names = column_of(DOCS, heading, 1).into_iter().flat_map(codes);
    let documented: Vec<_> = numbers.into_iter().zip(names).collect();
    let reasons = EmitRefusal::ALL.iter();
    let reasons: Vec<_> = reasons
        .map(|one| (one.number().to_string(), one.as_str()))
        .collect();
    let reasons: Vec<_> = reasons
        .iter()
        .map(|(number, name)| (number.as_str(), *name))
        .collect();
    assert_eq!(documented, reasons);
}

/// FR-021: who grants `observe-requests` is told that it includes what other plugins tell.
#[test]
fn what_the_two_rights_include_is_said_wherever_they_are_explained() {
    for (right, included) in [
        (
            Capability::ObserveRequests,
            "what other plugins tell about requests",
        ),
        (
            Capability::EmitEvents,
            "send events to other plugins, which can tell them about visitors' requests",
        ),
    ] {
        assert!(right.allows().contains(included));
        let start = format!("| `{right}` |");
        let row = DOCS.lines().find(|line| line.starts_with(&start));
        assert!(row.unwrap().contains(included));
        assert!(POLICY.contains(&format!("`{right}`")));
        assert!(POLICY.contains(included), "{included}");
    }
}
