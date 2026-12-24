//! What docs/guide/extensions.md says of calling services is true: its plugin builds and passes its tests in
//! both languages, and its lists and limits are those of the code (specs/028-outbound-network FR-032).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use adapter_config::TomlFiles;
use application::extensions::parse_manifest;
use domain::service::{
    CallFailure, CallRefusal, Service, ServiceAnswerLimits, ServiceCallLimits, ServiceField,
    Services, WrittenKey, WrittenService,
};

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::{codes, column_of, write};

const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");

/// Builds the documentation's plugin in `language`, whose tests must pass, and gives what its manifest
/// says of its services.
fn built(language: &str) -> String {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    // What the documentation says to replace.
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(DOCS, "services", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("2 tests, 0 failed\n"), "{tested}");
    let text = fs::read(folder.join("package/extension.toml")).unwrap();
    let manifest = parse_manifest(&TomlFiles, Path::new("extension.toml"), &text).unwrap();
    format!("{:?}{:?}", manifest.endpoints, manifest.services)
}

#[test]
fn the_plugin_is_built_and_tested_in_both_languages() {
    let [rust, assemblyscript] = std::thread::scope(|scope| {
        let rust = scope.spawn(|| built("rust"));
        let assemblyscript = built("assemblyscript");
        [rust.join().unwrap(), assemblyscript]
    });
    assert!(rust.contains("api.mail.example"), "{rust}");
    assert_eq!(rust, assemblyscript);
}

/// The names in code in the first column of the table under `heading`.
fn names(heading: &str) -> Vec<&'static str> {
    let cells = column_of(DOCS, heading, 0);
    cells.into_iter().flat_map(codes).collect()
}

#[test]
fn the_settings_refusals_failures_and_limits_are_those_of_the_code() {
    let fields = ServiceField::ALL.map(ServiceField::as_str);
    assert_eq!(names("\n### Declare a service\n"), fields);
    let refusals = CallRefusal::ALL.map(CallRefusal::as_str);
    assert_eq!(names("\n### Refused calls\n"), refusals);
    let failures = CallFailure::ALL.map(CallFailure::as_str);
    assert_eq!(names("\n### Failures\n"), failures);

    let mib = |bytes: usize| format!("{} MiB", bytes >> 20);
    let kib = |bytes: usize| format!("{} KiB", bytes >> 10);
    let expected = [
        Services::MAX.to_string(),
        format!("{} bytes", ServiceCallLimits::PATH),
        ServiceCallLimits::HEADERS.to_string(),
        kib(ServiceCallLimits::HEADER_BYTES),
        mib(ServiceCallLimits::MESSAGE),
        format!("{} bytes", ServiceCallLimits::NOTE),
        format!("{} seconds", ServiceCallLimits::SECONDS),
        ServiceAnswerLimits::HEADERS.to_string(),
        kib(ServiceAnswerLimits::HEADER_BYTES),
        mib(ServiceAnswerLimits::CONTENT),
    ];
    let told = column_of(DOCS, "\n### Limits of calls\n", 1);
    assert_eq!(told[..expected.len()], expected);
}

#[test]
fn no_call_can_have_the_headers_that_are_listed() {
    let (_, after) = DOCS.split_once("\nThese headers are refused").unwrap();
    let (list, _) = after.split_once(" that carries").unwrap();
    let names: Vec<_> = codes(list).collect();
    assert_eq!(names.len(), 17);
    // A key can be in none of them either.
    let refused = |name: &str| {
        let key = WrittenKey {
            header: Some(name),
            secret: Some("mail"),
            ..WrittenKey::default()
        };
        let written = WrittenService {
            key: Some(key),
            ..WrittenService::default()
        };
        Service::read(&written).is_err()
    };
    for name in names {
        let name = format!("{name}{}", if name.ends_with('-') { "for" } else { "" });
        assert!(refused(&name), "{name}");
    }
    assert!(!refused("X-Api-Key"));
}
