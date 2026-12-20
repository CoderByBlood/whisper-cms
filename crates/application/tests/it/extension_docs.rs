//! docs/extensions.md documents every setting of a manifest as the schema has it, every limit, and
//! every way in which a package can be refused with what to do (specs/020-extension-packages FR-008,
//! SC-004).

use std::collections::BTreeSet;

use application::configuration::{Field, ProblemCode};
use application::extensions::{MANIFEST_SCHEMA, RESERVED_MANIFEST_SETTINGS};
use domain::extension::{HostInterface, ModuleLimits, PackageLimits, PackagePath};

const DOCS: &str = include_str!("../../../../docs/extensions.md");

/// The cells of each table row under the heading `section`, without the table's head.
fn rows(section: &str) -> Vec<Vec<&'static str>> {
    let after = DOCS.split_once(section).map_or("", |(_, after)| after);
    after
        .lines()
        .take_while(|line| !line.starts_with("## ") && !line.starts_with("### "))
        .filter(|line| line.starts_with("| "))
        .skip(2)
        .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect()
}

#[test]
fn the_manifest_table_matches_the_schema() {
    let expected = |field: &Field| {
        vec![
            format!("`{}`", field.name),
            field.kind.name().to_owned(),
            if field.required { "yes" } else { "no" }.to_owned(),
            field.default.unwrap_or("—").to_owned(),
            field.summary.to_owned(),
        ]
    };
    let fields: Vec<_> = MANIFEST_SCHEMA.iter().map(expected).collect();
    assert_eq!(rows("\n## The manifest\n"), fields);
}

#[test]
fn the_settings_for_later_and_the_host_interface_are_named() {
    for setting in RESERVED_MANIFEST_SETTINGS {
        assert!(DOCS.contains(&format!("`{setting}`")), "{setting}");
    }
    let host = format!("\n`{}` in this version.", HostInterface::CURRENT);
    assert!(DOCS.contains(&host), "{host}");
}

#[test]
fn the_limits_are_those_that_are_applied() {
    let (kib, mib) = (
        |bytes: u64| format!("{} KiB", bytes >> 10),
        |bytes: u64| format!("{} MiB", bytes >> 20),
    );
    let path = format!("{} bytes, {} parts", PackagePath::MAX, PackagePath::LEVELS);
    let limits = [
        kib(PackageLimits::MANIFEST),
        mib(PackageLimits::MODULE),
        mib(PackageLimits::FILE),
        kib(PackageLimits::SIGNATURE),
        mib(PackageLimits::PACKAGE),
        PackageLimits::FILES.to_string(),
        path,
        ModuleLimits::TYPES.to_string(),
        ModuleLimits::ITEMS.to_string(),
    ];
    let documented: Vec<_> = rows("\n### Limits\n")
        .into_iter()
        .filter_map(|row| row.last().copied())
        .collect();
    assert_eq!(documented, limits);
}

#[test]
fn every_reason_to_refuse_a_package_is_documented_with_what_to_do() {
    let codes = [
        ProblemCode::TooManyFiles,
        ProblemCode::IsLink,
        ProblemCode::UnexpectedFile,
        ProblemCode::Unreadable,
        ProblemCode::BadFileName,
        ProblemCode::DuplicatePath,
        ProblemCode::TooLarge,
        ProblemCode::MissingFile,
        ProblemCode::BadFileList,
        ProblemCode::ChangedFile,
        ProblemCode::UnlistedFile,
        ProblemCode::Unsigned,
        ProblemCode::BadSignature,
        ProblemCode::UnknownPublisher,
        ProblemCode::UntrustedKey,
        ProblemCode::Syntax,
        ProblemCode::NotUtf8,
        ProblemCode::ByteOrderMark,
        ProblemCode::UnsupportedSchema,
        ProblemCode::UnknownSetting,
        ProblemCode::NotSupportedYet,
        ProblemCode::MissingSetting,
        ProblemCode::WrongType,
        ProblemCode::InvalidValue,
        ProblemCode::CredentialInAddress,
        ProblemCode::WrongPlace,
        ProblemCode::IncompatibleHost,
        ProblemCode::ModuleIsComponent,
        ProblemCode::BadModule,
        ProblemCode::TooComplex,
        ProblemCode::PluginWithPresentation,
        ProblemCode::UnfinishedInstall,
    ];
    let expected: BTreeSet<_> = codes
        .iter()
        .map(|code| format!("`{}`", code.as_str()))
        .collect();
    let documented = rows("\n## Problems\n");
    let named: BTreeSet<_> = documented
        .iter()
        .filter_map(|row| row.first().map(|code| (*code).to_owned()))
        .collect();
    assert_eq!(named, expected);
    assert_eq!(documented.len(), codes.len(), "each once");
    for row in documented {
        assert!(
            row.len() == 3 && row.iter().all(|cell| !cell.is_empty()),
            "{row:?}"
        );
    }
}
