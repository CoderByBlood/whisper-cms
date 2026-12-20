//! docs/extensions.md documents every setting of a manifest as the schema has it, every limit, and
//! every way in which a package can be refused with what to do (specs/020-extension-packages FR-008,
//! SC-004).

use std::collections::BTreeSet;

use application::configuration::{Field, ProblemCode};
use application::extensions::{MANIFEST_SCHEMA, NoticeCode, RESERVED_MANIFEST_SETTINGS};
use domain::extension::{
    Capability, EntryPoint, Health, HostInterface, InvocationLimits, ModuleLimits, PackageLimits,
    PackagePath, Voice,
};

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
        ProblemCode::StartSection,
        ProblemCode::MemoryTooLarge,
        ProblemCode::UnknownCapability,
        ProblemCode::UnknownImport,
        ProblemCode::WrongImportType,
        ProblemCode::CapabilityNotRequested,
        ProblemCode::UnknownEntryPoint,
        ProblemCode::NoMemory,
        ProblemCode::CapabilityNotGranted,
        ProblemCode::FailedStart,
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

/// specs/021-extension-sandbox-host FR-028: the capabilities, the functions, and the entry points are
/// those that there are.
#[test]
fn the_host_interface_is_documented_completely() {
    let code = |text: &str| format!("`{text}`");
    let capabilities = Capability::ALL.iter();
    let capabilities: Vec<_> = capabilities
        .map(|one| vec![code(one.as_str()), one.allows().to_owned()])
        .collect();
    let documented: Vec<_> = rows("\n## Capabilities\n")
        .into_iter()
        .filter(|row| row.len() == 2)
        .collect();
    assert_eq!(documented, capabilities);

    let functions = HostInterface::FUNCTIONS.iter();
    let functions: Vec<_> = functions
        .map(|one| {
            let module = one.capability.import_module();
            let parts = [module, one.name, one.signature, one.capability.as_str()];
            parts.map(code).to_vec()
        })
        .collect();
    assert_eq!(rows("\n### What a module can call\n"), functions);

    let entries: Vec<_> = EntryPoint::ALL
        .iter()
        .map(|one| code(one.export()))
        .collect();
    let documented: Vec<_> = rows("\n### What WhisperCMS calls\n")
        .iter()
        .filter_map(|row| row.first().map(|name| (*name).to_owned()))
        .collect();
    assert_eq!(documented, entries);
    assert!(DOCS.contains(&format!(
        "This is all of version {}.",
        HostInterface::CURRENT
    )));
}

/// A number with commas between the thousands.
fn number(n: u64) -> String {
    let digits = n.to_string();
    let groups: Vec<_> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(String::from_utf8_lossy)
        .collect();
    groups.join(",")
}

#[test]
fn the_limits_of_an_invocation_are_those_that_are_applied() {
    let limits = InvocationLimits::STANDARD;
    let count = |n: usize| number(n as u64);
    let expected = [
        format!("{} units", number(limits.work)),
        format!("{} milliseconds", limits.time.as_millis()),
        format!(
            "{} MiB ({} pages), in one memory",
            limits.memory >> 20,
            limits.memory >> 16
        ),
        format!(
            "{}, in {} tables",
            count(limits.table_entries),
            limits.tables
        ),
        count(limits.depth),
        format!("{} MiB", limits.stack >> 20),
        count(limits.at_once),
        format!("{} bytes; a longer one is cut", count(limits.line)),
        count(limits.lines),
        count(Voice::LINES),
    ];
    let documented: Vec<_> = rows("\n### What an invocation may take\n")
        .into_iter()
        .filter_map(|row| row.last().copied())
        .collect();
    assert_eq!(documented, expected);
    let quarantine = [
        format!("fails {} times within a minute", Health::FAILURES),
        format!(
            "not called for {} minute",
            Health::FIRST_WAIT.as_secs() / 60
        ),
        format!("up to {} hour", Health::LONGEST_WAIT.as_secs() / 3_600),
    ];
    for rule in quarantine {
        assert!(DOCS.contains(&rule), "{rule}");
    }
}

#[test]
fn every_notice_is_documented() {
    let documented = rows("\n## Capabilities\n");
    let documented: BTreeSet<_> = documented
        .iter()
        .filter(|row| row.len() == 3 && row.iter().any(|cell| cell.starts_with('`')))
        .filter_map(|row| row.first().map(|code| (*code).to_owned()))
        .collect();
    let notices = NoticeCode::ALL.iter();
    let notices: BTreeSet<_> = notices.map(|code| format!("`{code}`")).collect();
    assert_eq!(documented, notices);
}
