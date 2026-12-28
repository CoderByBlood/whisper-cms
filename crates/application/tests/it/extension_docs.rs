//! docs/guide/extensions.md documents every setting of a manifest as the schema has it, every limit, and
//! every way in which a package can be refused with what to do (specs/020-extension-packages FR-008,
//! SC-004); and the SDK with examples that are the files the tests build and run
//! (specs/024-extension-sdk FR-024, research R22).

use std::collections::BTreeSet;

use application::configuration::{DISCOVERY_SCHEMA, Field, ProblemCode};
use application::extensions::{
    COMPONENT_SCHEMA, MANIFEST_SCHEMA, MEDIA_SCHEMA, NoticeCode, RESERVED_MANIFEST_SETTINGS,
    SETTING_SCHEMA, SETTINGS_FILE_SCHEMA, VALUE_SCHEMA, WIDGET_SCHEMA,
};
use domain::extension::project::{Language, Setting};
use domain::extension::{
    Capability, EntryPoint, EventLimits, EventName, Health, HostCall, HostInterface,
    InvocationLimits, ModuleLimits, PackageLimits, PackagePath, Phase, REQUEST_HEADERS,
    RESPONSE_HEADERS, RequestBudget, Voice,
};
use domain::setting::{SettingType, Settings};
use domain::template::{FILTERS, Filter, RenderReason, TESTS, TemplateLanguage, TemplateLimits};

const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");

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

/// The rows that document `schema`.
fn documented(schema: &[Field]) -> Vec<Vec<String>> {
    let row = |field: &Field| {
        vec![
            format!("`{}`", field.name),
            field.kind.name().to_owned(),
            if field.required { "yes" } else { "no" }.to_owned(),
            field.default.unwrap_or("—").to_owned(),
            field.summary.to_owned(),
        ]
    };
    schema.iter().map(row).collect()
}

#[test]
fn the_manifest_table_matches_the_schema() {
    assert_eq!(rows("\n## The manifest\n"), documented(MANIFEST_SCHEMA));
}

/// specs/035-theme-regions-widgets.
#[test]
fn the_table_of_a_widget_is_what_is_read() {
    assert_eq!(rows("\n### Widgets\n"), documented(WIDGET_SCHEMA));
}

/// specs/036-content-components.
#[test]
fn the_tables_of_a_component_are_what_is_read() {
    let mut declared = rows("\n### Components\n");
    let values = declared.split_off(COMPONENT_SCHEMA.len());
    assert_eq!(declared, documented(COMPONENT_SCHEMA));
    // Without the head of the second table.
    assert_eq!(values[2..], documented(VALUE_SCHEMA));
}

/// specs/037-media-references.
#[test]
fn the_table_of_a_provider_is_what_is_read() {
    let declared = rows("\n### Media with a service\n");
    assert_eq!(declared, documented(MEDIA_SCHEMA));
}

/// specs/038-sitemaps-discovery FR-036.
#[test]
fn the_table_of_rules_for_crawlers_is_what_is_read() {
    let declared = rows("\n### Tell crawlers what not to read\n");
    assert_eq!(declared, documented(DISCOVERY_SCHEMA));
}

/// specs/029-extension-configuration FR-024.
#[test]
fn the_tables_of_settings_are_those_that_are_read() {
    let of_files = rows("\n### Set up an extension\n");
    assert_eq!(of_files, documented(SETTINGS_FILE_SCHEMA));
    let mut declared = rows("\n### Declare a setting\n");
    let types = declared.split_off(SETTING_SCHEMA.len());
    assert_eq!(declared, documented(SETTING_SCHEMA));
    // Without the head of the second table.
    let types: Vec<_> = types.iter().skip(2).map(|row| row[0]).collect();
    let all = SettingType::ALL.iter();
    let all: Vec<_> = all.map(|one| format!("`{}`", one.as_str())).collect();
    assert_eq!(types, all);
    let limits = rows("\n### Limits of settings\n");
    let limits: Vec<_> = limits.iter().map(|row| row[1]).collect();
    assert_eq!(limits, ["100", "1,000", "10,000", "1 MiB", "64 KiB"]);
    assert_eq!(Settings::MAX, 64 << 10);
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

/// Why a package, a project, or what a site says of extensions is refused.
const REASONS: [ProblemCode; 93] = [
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
    ProblemCode::AssetType,
    ProblemCode::StartSection,
    ProblemCode::MemoryTooLarge,
    ProblemCode::UnknownCapability,
    ProblemCode::UnknownEvent,
    ProblemCode::DuplicateEvent,
    ProblemCode::ThemeEvents,
    ProblemCode::PluginEvent,
    ProblemCode::TemplateLanguage,
    ProblemCode::PluginRoutes,
    ProblemCode::HierarchyWithoutIndex,
    ProblemCode::OfferWithoutTemplate,
    ProblemCode::PluginTemplates,
    ProblemCode::PluginAccepts,
    ProblemCode::NotAChild,
    ProblemCode::ChildWithCode,
    ProblemCode::OwnParent,
    ProblemCode::ParentNotInstalled,
    ProblemCode::ParentRefused,
    ProblemCode::ParentNotATheme,
    ProblemCode::ParentHasParent,
    ProblemCode::ParentVersion,
    ProblemCode::CaseDiffers,
    ProblemCode::SettingTaken,
    ProblemCode::RouteSyntax,
    ProblemCode::RouteMethod,
    ProblemCode::RouteKind,
    ProblemCode::RouteTwice,
    ProblemCode::RouteOverlap,
    ProblemCode::RouteReserved,
    ProblemCode::RouteTooMany,
    ProblemCode::RouteFallback,
    ProblemCode::RoutesWithoutHandler,
    ProblemCode::ThemeNotInstalled,
    ProblemCode::ThemeNotATheme,
    ProblemCode::ThemeRefused,
    ProblemCode::PluginNotInstalled,
    ProblemCode::NotAPlugin,
    ProblemCode::RouteTaken,
    ProblemCode::AssetsTaken,
    ProblemCode::NotForKind,
    ProblemCode::Endpoint,
    ProblemCode::EndpointsWithoutHandler,
    ProblemCode::HandlerWithoutEndpoints,
    ProblemCode::MediaAddress,
    ProblemCode::Service,
    ProblemCode::ServicesWithoutHandler,
    ProblemCode::HandlerWithoutServices,
    ProblemCode::EventsWithoutHandler,
    ProblemCode::HandlerWithoutEvents,
    ProblemCode::UnknownImport,
    ProblemCode::WrongImportType,
    ProblemCode::CapabilityNotRequested,
    ProblemCode::UnknownEntryPoint,
    ProblemCode::NoMemory,
    ProblemCode::EventsNotMatched,
    ProblemCode::CapabilityNotGranted,
    ProblemCode::FailedStart,
    ProblemCode::UnfinishedInstall,
    ProblemCode::TooManySettings,
    ProblemCode::SettingsTooLarge,
    ProblemCode::UnknownEnvironment,
];

#[test]
fn every_reason_to_refuse_a_package_is_documented_with_what_to_do() {
    let expected: BTreeSet<_> = REASONS
        .iter()
        .map(|code| format!("`{}`", code.as_str()))
        .collect();
    let documented = rows("\n## Problems\n");
    let named: BTreeSet<_> = documented
        .iter()
        .filter_map(|row| row.first().map(|code| (*code).to_owned()))
        .collect();
    assert_eq!(named, expected);
    assert_eq!(documented.len(), REASONS.len(), "each once");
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
            let capability = one
                .capability
                .map_or("—".to_owned(), |one| code(one.as_str()));
            let parts = [one.module, one.name, one.signature].map(code);
            [parts.to_vec(), vec![capability]].concat()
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
        format!("{} second", limits.clock.as_secs()),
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
        format!("{}, or as many as there are processors", limits.at_once),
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

/// specs/022-event-bus-phases FR-001, FR-004, FR-009: the events, the headers they pass, the
/// phases and what each allows, and the budgets are those that there are.
#[test]
fn the_events_phases_and_budgets_are_documented_as_they_are() {
    let code = |text: &str| format!("`{text}`");
    let events: Vec<_> = EventName::ALL
        .iter()
        .map(|one| {
            let needs = one.needs().map_or("—".to_owned(), |one| code(one.as_str()));
            (one.number().to_string(), code(one.as_str()), needs)
        })
        .collect();
    let documented: Vec<_> = rows("\n### Events\n")
        .into_iter()
        .map(|row| {
            let cell = |at: usize| (*row.get(at).unwrap()).to_owned();
            (cell(0), cell(1), cell(3))
        })
        .collect();
    assert_eq!(documented, events);

    let headers = |names: &[&str]| names.iter().map(|one| code(one)).collect::<Vec<_>>();
    let documented: Vec<_> = rows("\n### The data of an event\n")
        .into_iter()
        .filter(|row| row.first().is_some_and(|of| of.starts_with('A')))
        .map(|row| {
            row.get(1)
                .unwrap()
                .split(", ")
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        documented,
        [headers(&REQUEST_HEADERS), headers(&RESPONSE_HEADERS)]
    );
    let sizes = format!(
        "at most {} KiB, and each value at most {} KiB",
        EventLimits::EVENT >> 10,
        EventLimits::VALUE >> 10
    );
    assert!(DOCS.contains(&sizes), "{sizes}");

    let phases: Vec<_> = Phase::ALL
        .iter()
        .map(|phase| {
            let calls = HostCall::ALL.iter().filter(|call| phase.allows(**call));
            let calls: Vec<_> = calls.map(|call| code(call.as_str())).collect();
            let calls = if calls.is_empty() {
                "—".to_owned()
            } else {
                calls.join(", ")
            };
            (phase.as_str().to_owned(), calls)
        })
        .collect();
    let documented: Vec<_> = rows("\n### Phases\n")
        .into_iter()
        .map(|row| {
            let (first, last) = (row.first().unwrap(), row.last().unwrap());
            ((*first).to_owned(), (*last).to_owned())
        })
        .collect();
    assert_eq!(documented, phases);

    let budget = RequestBudget::STANDARD;
    let (work, time) = budget.share(4, &InvocationLimits::STANDARD);
    let sentence = format!(
        "share a budget of\n{} units of work and {} milliseconds of processor time for each request. Each handler \
         gets an equal share,\nand at most what an invocation may take: with 4 handlers, each gets {} \
         units and {} milliseconds.",
        number(budget.work),
        budget.time.as_millis(),
        number(work),
        time.as_secs_f64() * 1_000.0
    );
    assert!(DOCS.contains(&sentence), "{sentence}");
}

const TEMPLATES: &str = include_str!("../../../../docs/guide/templates.md");

/// The cells of each table row under the heading `section` of docs/guide/templates.md, without the
/// table's head.
fn template_rows(section: &str) -> Vec<Vec<&'static str>> {
    let after = TEMPLATES.split_once(section).map_or("", |(_, after)| after);
    let table = after
        .lines()
        .skip_while(|line| !line.starts_with("| "))
        .take_while(|line| line.starts_with("| "));
    table
        .skip(2)
        .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect()
}

#[test]
fn the_filters_and_tests_of_templates_are_those_that_templates_have() {
    let expected = |filter: &Filter| {
        vec![
            format!("`{}{}`", filter.name, filter.arguments),
            filter.gives.to_owned(),
        ]
    };
    let rows = |section| {
        template_rows(section)
            .into_iter()
            .map(|row| row.into_iter().map(str::to_owned).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows("\n## Filters\n"),
        FILTERS.iter().map(expected).collect::<Vec<_>>()
    );
    assert_eq!(
        rows("\n## Tests\n"),
        TESTS.iter().map(expected).collect::<Vec<_>>()
    );
}

#[test]
fn every_problem_of_templates_and_reason_a_rendering_stops_is_documented() {
    let codes = [
        ProblemCode::TemplateSyntax,
        ProblemCode::TemplateUnknownTag,
        ProblemCode::TemplateUnsafePlace,
        ProblemCode::TemplateUnsafeOutput,
        ProblemCode::TemplateBranches,
        ProblemCode::TemplateMissing,
        ProblemCode::TemplateCircle,
        ProblemCode::TemplateBlockTwice,
        ProblemCode::TemplateTooDeep,
        ProblemCode::TemplateTooLarge,
        ProblemCode::TemplateTooMany,
        ProblemCode::TemplateEncoding,
        ProblemCode::TemplateNotHtml,
        ProblemCode::FeedTemplate,
        ProblemCode::TemplateAssetMissing,
        ProblemCode::TemplateLanguage,
    ];
    let problems = template_rows("\n## Problems\n");
    let named: Vec<_> = problems.iter().map(|row| row[0].to_owned()).collect();
    let expected: Vec<_> = codes
        .iter()
        .map(|code| format!("`{}`", code.as_str()))
        .collect();
    assert_eq!(named, expected);
    assert!(problems.iter().all(|row| row.len() == 3), "{problems:?}");
    let reasons = [
        RenderReason::TooLarge,
        RenderReason::TooMuchWork,
        RenderReason::WrongKind,
        RenderReason::NoTemplate,
    ];
    let stops: Vec<_> = reasons
        .iter()
        .map(|reason| vec![format!("`{}`", reason.as_str()), reason.says().to_owned()])
        .collect();
    let rows = TEMPLATES
        .split_once("A rendering that stops says why")
        .map_or("", |(_, after)| after);
    let documented: Vec<Vec<String>> = rows
        .lines()
        .skip_while(|line| !line.starts_with("| "))
        .take_while(|line| line.starts_with("| "))
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect();
    assert_eq!(documented, stops);
}

#[test]
fn the_limits_of_templates_are_those_that_are_applied() {
    let limits = [
        format!("{} MiB", TemplateLimits::TEMPLATE >> 20),
        format!(
            "{},{:03}",
            TemplateLimits::TEMPLATES / 1000,
            TemplateLimits::TEMPLATES % 1000
        ),
        TemplateLimits::NESTING.to_string(),
        TemplateLimits::DEPTH.to_string(),
        format!("{} MiB", TemplateLimits::OUTPUT >> 20),
        format!(
            "{},{:03},{:03} steps",
            TemplateLimits::WORK / 1_000_000,
            TemplateLimits::WORK / 1000 % 1000,
            TemplateLimits::WORK % 1000
        ),
        format!(
            "{},{:03}",
            TemplateLimits::RANGE / 1000,
            TemplateLimits::RANGE % 1000
        ),
    ];
    let documented: Vec<_> = template_rows("\n## Limits\n")
        .into_iter()
        .map(|row| row[1].to_owned())
        .collect();
    assert_eq!(documented, limits);
    let language = TemplateLanguage::ALL
        .iter()
        .map(|language| language.as_str());
    for name in language {
        assert!(
            TEMPLATES.contains(&format!("`template_language = \"{name}\"`")),
            "{name}"
        );
    }
}

/// The root of the workspace, where the paths of the documentation's files begin.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The code blocks of the documentation: the file that each is taken from, if a line
/// `<!-- file: PATH -->` comes before it, its language, and its text.
fn code_blocks() -> Vec<(Option<&'static str>, &'static str, String)> {
    let mut blocks = Vec::new();
    let mut lines = DOCS.lines().peekable();
    let mut file = None;
    while let Some(line) = lines.next() {
        if let Some(path) = line
            .strip_prefix("<!-- file: ")
            .and_then(|rest| rest.strip_suffix(" -->"))
        {
            file = Some(path);
            continue;
        }
        if let Some(language) = line.strip_prefix("```") {
            let mut text = String::new();
            for inner in lines.by_ref().take_while(|inner| *inner != "```") {
                text.push_str(inner);
                text.push('\n');
            }
            blocks.push((file.take(), language, text));
            continue;
        }
        file = None;
    }
    blocks
}

#[test]
fn every_example_taken_from_a_file_is_that_file_byte_for_byte() {
    let blocks = code_blocks();
    let files: Vec<&str> = blocks.iter().filter_map(|(file, _, _)| *file).collect();
    assert_eq!(
        files,
        [
            "crates/whisper/tests/fixtures/sdk/rust/hello/src/lib.rs",
            "crates/whisper/tests/fixtures/sdk/assemblyscript/hello/assembly/index.ts",
            "crates/whisper/starters/rust/tests/hello.toml",
            "crates/whisper/starters/rust/tests/hello.rs",
        ]
    );
    for (file, _, text) in blocks.iter().filter(|(file, _, _)| file.is_some()) {
        let path = format!("{ROOT}/{}", file.unwrap());
        let wanted = std::fs::read_to_string(&path).unwrap();
        assert_eq!(*text, wanted, "{path}");
    }
    // Nothing builds an example of AssemblyScript but the tests that build its file, and `proposals_docs`,
    // `plugin_events_docs`, `endpoints_docs`, `services_docs`, `settings_docs`, `feeds_docs`, `menus_docs`,
    // `follows_docs`, and `widgets_docs` of the crate `whisper`, which build those that are named for them.
    let of = [
        "proposals",
        "feeds",
        "menus",
        "widgets",
        "emits",
        "listens",
        "endpoints",
        "services",
        "settings",
        "follows",
    ];
    let built: usize = of
        .iter()
        .map(|name| format!("<!-- {name}: assemblyscript assembly/"))
        .map(|start| DOCS.matches(&start).count())
        .sum();
    let elsewhere =
        |(file, language, _): &&(Option<&str>, &str, String)| *language == "ts" && file.is_none();
    assert_eq!(blocks.iter().filter(elsewhere).count(), built);
}

#[test]
fn the_settings_of_a_project_are_where_the_build_reads_them() {
    let expected: Vec<Vec<String>> = Setting::ALL
        .iter()
        .map(|setting| {
            let mut row = vec![format!("`{}`", setting.manifest_field())];
            row.extend(
                Language::ALL
                    .iter()
                    .map(|language| format!("`{}`", setting.source(*language))),
            );
            row
        })
        .collect();
    assert_eq!(rows("\n### The settings of a project\n"), expected);
}

#[test]
fn each_event_has_its_data_and_handler_in_both_languages() {
    let camel = |name: &str| {
        let mut words = name.split('.');
        let first = words.next().unwrap_or_default().to_owned();
        words.fold(first, |mut camel, word| {
            let mut letters = word.chars();
            camel.extend(letters.next().map(|first| first.to_ascii_uppercase()));
            camel.extend(letters);
            camel
        })
    };
    let pascal = |name: &str| {
        let camel = camel(name);
        let mut letters = camel.chars();
        letters
            .next()
            .map(|first| first.to_ascii_uppercase())
            .into_iter()
            .chain(letters)
            .collect::<String>()
    };
    let start = ["—", "—", "`start`", "—", "`start`"]
        .map(str::to_owned)
        .to_vec();
    let expected: Vec<Vec<String>> = std::iter::once(start)
        .chain(EventName::SENT.iter().map(|event| {
            let name = event.as_str();
            vec![
                format!("`{name}`"),
                format!("`{}`", pascal(name)),
                format!("`{}`", name.replace('.', "_")),
                format!("`{}`", pascal(name)),
                format!("`{}`", camel(name)),
            ]
        }))
        .collect();
    // The table of commands follows in the same section.
    let documented: Vec<Vec<&str>> = rows("\n### Handle events\n")
        .into_iter()
        .take(expected.len())
        .collect();
    assert_eq!(documented, expected);
}
