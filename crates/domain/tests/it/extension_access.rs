//! Contract tests of capabilities, the host interface, and limits
//! (specs/021-extension-sandbox-host/data-model.md).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use domain::configuration::BaseAddress;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, ExtensionKind, ExtensionVersion, HostInterface,
    HostRequirement, Import, InvocationLimits, Item, Manifest, Misuse, ModuleShape, Need, Requests,
    Voice,
};
use domain::policy::{ExtensionId, Grants};
use domain::proposal::ScriptSources;
use domain::service::{
    Service, ServiceGrant, ServiceGrants, ServiceHost, Services, WrittenService,
};
use domain::setting::{FileValues, SettingDeclarations, Settings};

/// The type of `whispercms:log.write`.
const WRITE: &str = "(i32, i32, i32) -> (i32)";

fn requests(need: Need) -> Requests {
    BTreeMap::from([(Capability::Log, need)])
}

fn function(signature: &str) -> Item {
    Item::Function(signature.to_owned())
}

fn import(module: &str, name: &str, item: Item) -> Import {
    Import {
        module: module.to_owned(),
        name: name.to_owned(),
        item,
    }
}

/// A module that writes to the log.
fn writing() -> ModuleShape {
    ModuleShape {
        imports: vec![import("whispercms:log", "write", function(WRITE))],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_start".to_owned(), function("() -> ()")),
        ],
    }
}

#[test]
fn every_capability_has_its_own_name_and_import_module() {
    let names: BTreeSet<_> = Capability::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(names.len(), Capability::ALL.len());
    for one in Capability::ALL {
        assert_eq!(Capability::named(one.as_str()), Some(*one));
        assert_eq!(one.to_string(), one.as_str());
        assert!(one.allows().starts_with(char::is_lowercase));
    }
    assert_eq!(Capability::Log.import_module(), Some("whispercms:log"));
    // It decides which events an extension receives, and is imported from nowhere.
    assert_eq!(Capability::ObserveRequests.import_module(), None);
    let content = Capability::ReadContent.import_module();
    assert_eq!(content, Some("whispercms:content"));
    for function in HostInterface::FUNCTIONS {
        if let Some(capability) = function.capability {
            assert_eq!(capability.import_module(), Some(function.module));
        }
    }
    for none in ["", "Log", "log ", "*", "whispercms:log"] {
        assert_eq!(Capability::named(none), None, "{none}");
    }
}

#[test]
fn a_need_is_required_or_optional() {
    for need in [Need::Required, Need::Optional] {
        assert_eq!(Need::named(need.as_str()), Some(need));
    }
    assert_eq!(Need::named("maybe"), None);
}

#[test]
fn an_extension_gets_what_is_requested_and_granted() {
    let log = BTreeSet::from([Capability::Log]);
    let none = BTreeSet::new();
    for need in [Need::Required, Need::Optional] {
        let access = Access::decide(&requests(need), &log);
        assert_eq!(
            access.as_ref().map(Access::granted),
            Ok(&log),
            "{need:?} and granted"
        );
        assert_eq!(access.as_ref().map(Access::denied), Ok(&none));
    }
    let without = Access::decide(&requests(Need::Optional), &none);
    assert_eq!(without.as_ref().map(Access::granted), Ok(&none));
    assert_eq!(without.as_ref().map(Access::denied), Ok(&log));
}

#[test]
fn an_extension_does_not_run_without_what_it_requires() {
    assert_eq!(
        Access::decide(&requests(Need::Required), &BTreeSet::new()),
        Err(BTreeSet::from([Capability::Log]))
    );
}

#[test]
fn a_grant_that_is_not_requested_gives_nothing() {
    let access = Access::decide(&Requests::new(), &BTreeSet::from([Capability::Log]));
    assert_eq!(access, Ok(Access::default()));
}

#[test]
fn a_module_that_uses_what_it_requests_fits() {
    for need in [Need::Required, Need::Optional] {
        assert_eq!(
            HostInterface::misuses(&writing(), Some(ExtensionKind::Plugin), &requests(need)),
            BTreeSet::new()
        );
    }
    // Nothing is fine too, with or without a request.
    let empty = ModuleShape::default();
    assert_eq!(
        HostInterface::misuses(&empty, Some(ExtensionKind::Plugin), &Requests::new()),
        BTreeSet::new()
    );
    assert_eq!(
        HostInterface::misuses(
            &empty,
            Some(ExtensionKind::Plugin),
            &requests(Need::Required)
        ),
        BTreeSet::new()
    );
}

#[test]
fn what_is_used_has_to_be_requested() {
    assert_eq!(
        HostInterface::misuses(&writing(), Some(ExtensionKind::Plugin), &Requests::new()),
        BTreeSet::from([Misuse::NotRequested {
            capability: Capability::Log
        }])
    );
}

#[test]
fn every_misuse_of_a_module_is_found() {
    let shape = ModuleShape {
        imports: vec![
            import("whispercms:log", "wrote", function(WRITE)),
            import("wasi_snapshot_preview1", "fd_write", function(WRITE)),
            import("whispercms:log", "write", function("(i32) -> ()")),
            import("whispercms:log", "write", Item::Memory),
            import("whispercms:log", "write", Item::Other),
        ],
        exports: vec![
            ("whispercms_stop".to_owned(), function("() -> ()")),
            ("whispercms_start".to_owned(), function("(i32) -> ()")),
            // Something else may be called so, but it is no memory.
            ("memory".to_owned(), Item::Other),
        ],
    };
    let unknown = |module: &str, name: &str| Misuse::UnknownImport {
        module: module.to_owned(),
        name: name.to_owned(),
    };
    let wrong = |name: &str, expected: &str, found: &str| Misuse::WrongType {
        name: name.to_owned(),
        expected: format!("a function {expected}"),
        found: found.to_owned(),
    };
    let write = "whispercms:log.write";
    assert_eq!(
        HostInterface::misuses(
            &shape,
            Some(ExtensionKind::Plugin),
            &requests(Need::Optional)
        ),
        BTreeSet::from([
            unknown("whispercms:log", "wrote"),
            unknown("wasi_snapshot_preview1", "fd_write"),
            wrong(write, WRITE, "a function (i32) -> ()"),
            wrong(write, WRITE, "a memory"),
            wrong(write, WRITE, "a table or a global value"),
            Misuse::UnknownEntryPoint {
                name: "whispercms_stop".to_owned()
            },
            wrong("whispercms_start", "() -> ()", "a function (i32) -> ()"),
            Misuse::NoMemory,
        ])
    );
}

#[test]
fn reading_events_and_handling_them_need_no_capability() {
    let shape = ModuleShape {
        imports: vec![import(
            "whispercms:events",
            "read",
            function("(i32, i32) -> (i32)"),
        )],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_event".to_owned(), function("(i32, i32) -> ()")),
        ],
    };
    assert_eq!(
        HostInterface::misuses(&shape, Some(ExtensionKind::Plugin), &Requests::new()),
        BTreeSet::new()
    );
    let wrong = ModuleShape {
        imports: vec![import("whispercms:events", "read", function("() -> ()"))],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_event".to_owned(), function("() -> ()")),
        ],
    };
    let names: Vec<_> =
        HostInterface::misuses(&wrong, Some(ExtensionKind::Plugin), &Requests::new())
            .into_iter()
            .map(|misuse| match misuse {
                Misuse::WrongType { name, .. } => name,
                other => format!("{other:?}"),
            })
            .collect();
    assert_eq!(names, ["whispercms:events.read", "whispercms_event"]);
}

/// A module that imports every function of `whispercms:theme`, and `find` and `read` of
/// `whispercms:content`.
fn answering() -> ModuleShape {
    let functions = HostInterface::FUNCTIONS.iter();
    ModuleShape {
        imports: functions
            .filter(|one| matches!(one.module, "whispercms:theme" | "whispercms:content"))
            .map(|one| import(one.module, one.name, function(one.signature)))
            .collect(),
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_route".to_owned(), function("(i32, i32) -> ()")),
        ],
    }
}

#[test]
fn a_theme_answers_routes_and_reads_content_that_it_requests() {
    let theme = Some(ExtensionKind::Theme);
    let requested = BTreeMap::from([(Capability::ReadContent, Need::Required)]);
    let shape = answering();
    assert_eq!(shape.imports.len(), 6);
    assert_eq!(
        HostInterface::misuses(&shape, theme, &requested),
        BTreeSet::new()
    );
    assert_eq!(
        HostInterface::misuses(&shape, theme, &Requests::new()),
        BTreeSet::from([Misuse::NotRequested {
            capability: Capability::ReadContent
        }])
    );
    // A theme's module without the function answers nothing.
    let empty = ModuleShape::default();
    assert_eq!(
        HostInterface::misuses(&empty, theme, &Requests::new()),
        BTreeSet::from([Misuse::NoRoute])
    );
}

#[test]
fn a_plugin_answers_no_routes() {
    let requested = BTreeMap::from([(Capability::ReadContent, Need::Required)]);
    let shape = answering();
    let expected: BTreeSet<_> = [
        "whispercms:theme.request",
        "whispercms:theme.found",
        "whispercms:theme.asset",
        "whispercms:theme.answer",
        "whispercms_route",
    ]
    .map(|name| Misuse::NotForKind {
        name: name.to_owned(),
        only: ExtensionKind::Theme,
    })
    .into();
    let plugin = Some(ExtensionKind::Plugin);
    assert_eq!(HostInterface::misuses(&shape, plugin, &requested), expected);
    // Of a kind that is not known, nothing is said.
    assert_eq!(
        HostInterface::misuses(&shape, None, &requested),
        BTreeSet::new()
    );
    let empty = ModuleShape::default();
    let none = HostInterface::misuses(&empty, None, &Requests::new());
    assert_eq!(none, BTreeSet::new());
}

/// Published content may be read by plugins too, if they request it (specs/038-sitemaps-discovery FR-034).
#[test]
fn a_plugin_reads_content_that_it_requests() {
    let functions = HostInterface::FUNCTIONS.iter();
    let shape = ModuleShape {
        imports: functions
            .filter(|one| one.module == "whispercms:content")
            .map(|one| import(one.module, one.name, function(one.signature)))
            .collect(),
        exports: vec![("memory".to_owned(), Item::Memory)],
    };
    assert_eq!(shape.imports.len(), 2);
    let plugin = Some(ExtensionKind::Plugin);
    let requested = BTreeMap::from([(Capability::ReadContent, Need::Optional)]);
    let none = HostInterface::misuses(&shape, plugin, &requested);
    assert_eq!(none, BTreeSet::new());
    let capability = Capability::ReadContent;
    assert_eq!(
        HostInterface::misuses(&shape, plugin, &Requests::new()),
        BTreeSet::from([Misuse::NotRequested { capability }])
    );
}

#[test]
fn entry_points_are_exports_with_the_prefix_of_the_host() {
    for entry in EntryPoint::ALL {
        assert!(entry.export().starts_with(HostInterface::ENTRY_PREFIX));
        assert_eq!(
            entry.export(),
            format!("{}{}", HostInterface::ENTRY_PREFIX, entry.as_str())
        );
    }
}

#[test]
fn only_what_the_extension_did_is_a_failure() {
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let answer = Ending::BadAnswer {
        reason: "there is none".to_owned(),
    };
    let failures = [fault, answer, Ending::OutOfWork, Ending::OutOfTime];
    let others = [
        Ending::Completed,
        Ending::Busy,
        Ending::UsedUp,
        Ending::Overdue,
    ];
    assert!(failures.iter().all(Ending::is_failure));
    assert!(!others.iter().any(Ending::is_failure));
    let all = failures.iter().chain(&others);
    let names: BTreeSet<_> = all.clone().map(Ending::as_str).collect();
    assert_eq!(names.len(), 8);
    let texts: BTreeSet<_> = all.map(ToString::to_string).collect();
    assert_eq!(texts.len(), 8);
    assert!(texts.contains("failed: unreachable"));
}

#[test]
fn the_limits_fit_together() {
    let limits = InvocationLimits::STANDARD;
    // FR-006: all instances at a time have at most 256 MB.
    assert!(limits.memory * limits.at_once <= 256 << 20);
    assert!(limits.portion < limits.work);
    assert!(limits.lines <= Voice::LINES);
    assert!(limits.lines * limits.line <= limits.memory);
}

#[test]
fn a_plugin_proposes_with_what_it_requests_and_a_theme_does_not() {
    let propose = "(i32, i32) -> (i32)";
    let shape = ModuleShape {
        imports: vec![
            import("whispercms:response", "propose", function(propose)),
            import("whispercms:script", "propose", function(propose)),
        ],
        exports: vec![("memory".to_owned(), Item::Memory)],
    };
    let wanted = [Capability::ProposeResponses, Capability::AddScripts];
    let requests = wanted.map(|one| (one, Need::Optional)).into();
    let plugin = Some(ExtensionKind::Plugin);
    assert_eq!(
        HostInterface::misuses(&shape, plugin, &requests),
        BTreeSet::new()
    );
    assert_eq!(
        HostInterface::misuses(&shape, plugin, &Requests::new()),
        wanted
            .map(|capability| Misuse::NotRequested { capability })
            .into()
    );
    let theme = HostInterface::misuses(&shape, Some(ExtensionKind::Theme), &requests);
    for name in ["whispercms:response.propose", "whispercms:script.propose"] {
        assert!(theme.contains(&Misuse::NotForKind {
            name: name.to_owned(),
            only: ExtensionKind::Plugin,
        }));
    }
    // Whoever grants it is told what it means (FR-032).
    let told = Capability::AddScripts.allows();
    assert!(told.contains("can change what visitors see and read what they enter"));
}

#[test]
fn script_addresses_come_only_with_the_right_to_add_scripts() {
    let sources = ScriptSources::new(&["https://a.example/js/"]).unwrap();
    let requests = [(Capability::AddScripts, Need::Optional)].into();
    let granted = Access::decide(&requests, &BTreeSet::from([Capability::AddScripts]))
        .unwrap()
        .with_scripts(&sources);
    assert_eq!(granted.scripts(), &sources);
    let denied = Access::decide(&requests, &BTreeSet::new())
        .unwrap()
        .with_scripts(&sources);
    assert!(denied.scripts().is_empty());
}

/// specs/081-plugin-events contracts/host-interface.md.
#[test]
fn a_plugin_emits_with_what_it_requests_and_a_theme_does_not() {
    let shape = ModuleShape {
        imports: vec![import(
            "whispercms:plugin-events",
            "emit",
            function("(i32, i32) -> (i32)"),
        )],
        exports: vec![("memory".to_owned(), Item::Memory)],
    };
    let capability = Capability::EmitEvents;
    let requests = [(capability, Need::Optional)].into();
    let plugin = Some(ExtensionKind::Plugin);
    let fits = HostInterface::misuses(&shape, plugin, &requests);
    assert_eq!(fits, BTreeSet::new());
    let without = HostInterface::misuses(&shape, plugin, &Requests::new());
    assert_eq!(without, [Misuse::NotRequested { capability }].into());
    let theme = HostInterface::misuses(&shape, Some(ExtensionKind::Theme), &requests);
    assert!(theme.contains(&Misuse::NotForKind {
        name: "whispercms:plugin-events.emit".to_owned(),
        only: ExtensionKind::Plugin,
    }));
    // Whoever grants either is told that visitors' requests can be told of (FR-021).
    assert!(capability.allows().contains("about visitors' requests"));
    let observes = Capability::ObserveRequests.allows();
    assert!(observes.contains("what other plugins tell about requests"));
}

/// specs/027-plugin-endpoints contracts/host-interface.md.
#[test]
fn a_plugin_answers_at_endpoints_with_what_it_requests_and_a_theme_does_not() {
    let copy = "(i32, i32) -> (i32)";
    let shape = ModuleShape {
        imports: vec![
            import("whispercms:endpoint", "request", function(copy)),
            import("whispercms:endpoint", "message", function(copy)),
            import(
                "whispercms:endpoint",
                "answer",
                function("(i32, i32, i32, i32) -> (i32)"),
            ),
        ],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            (
                "whispercms_endpoint".to_owned(),
                function("(i32, i32) -> ()"),
            ),
        ],
    };
    let capability = Capability::ServeEndpoints;
    let requests = [(capability, Need::Required)].into();
    let plugin = Some(ExtensionKind::Plugin);
    let fits = HostInterface::misuses(&shape, plugin, &requests);
    assert_eq!(fits, BTreeSet::new());
    let without = HostInterface::misuses(&shape, plugin, &Requests::new());
    assert_eq!(without, [Misuse::NotRequested { capability }].into());
    let theme = HostInterface::misuses(&shape, Some(ExtensionKind::Theme), &requests);
    for name in [
        "whispercms:endpoint.request",
        "whispercms:endpoint.message",
        "whispercms:endpoint.answer",
        "whispercms_endpoint",
    ] {
        assert!(theme.contains(&Misuse::NotForKind {
            name: name.to_owned(),
            only: ExtensionKind::Plugin,
        }));
    }
    // Whoever grants it is told that anybody can send messages (FR-006).
    assert_eq!(
        capability.allows(),
        "answer at addresses of its own, to which anybody on the internet can send messages"
    );
}

/// A plugin that declares `services`, the second of each with whether it is waited for, and requests
/// `requests`.
fn calling(services: &[(&str, bool)], requests: &[(Capability, Need)]) -> Option<Manifest> {
    let services = services.iter().map(|(host, waits)| {
        let written = WrittenService {
            waits: *waits,
            ..WrittenService::default()
        };
        Some((
            ServiceHost::parse(host).ok()?,
            Service::read(&written).ok()?,
        ))
    });
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/shop").ok()?,
        ExtensionVersion::parse("0.1.0").ok()?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.5").ok()?,
    )
    .ok()?;
    manifest.services = Services::new(services.collect::<Option<_>>()?).ok()?;
    manifest.capabilities = requests.iter().copied().collect();
    Some(manifest)
}

/// Grants of `services`, the second of each with whether it may be waited for.
fn granting(services: &[(&str, bool)]) -> Option<Grants> {
    let grants = services.iter().map(|(host, wait)| {
        let host = ServiceHost::parse(host).ok()?;
        ServiceGrant::new(host, false, true, *wait).ok()
    });
    let grants = ServiceGrants::new(grants.collect::<Option<_>>()?).ok()?;
    let mut capabilities = vec![Capability::CallServices];
    capabilities.extend(grants.waits().then_some(Capability::WaitForServices));
    let id = ExtensionId::parse("acme/shop").ok()?;
    Grants::with_services(id, capabilities, ScriptSources::default(), grants).ok()
}

/// specs/028-outbound-network contracts/configuration.md, *Policy*.
#[test]
fn a_plugin_may_call_what_it_declares_and_the_site_grants() {
    use Capability::{CallServices, WaitForServices};
    let both = [
        (CallServices, Need::Required),
        (WaitForServices, Need::Optional),
    ];
    let manifest = calling(
        &[
            ("a.example", true),
            ("b.example", false),
            ("c.example", true),
        ],
        &both,
    )
    .unwrap();
    let services = |access: &Access| -> Vec<(String, bool)> {
        let all = access.services().iter();
        all.map(|one| (one.host().to_string(), one.wait()))
            .collect()
    };
    let may = |grants: &[(&str, bool)]| Access::of(&manifest, granting(grants).as_ref());

    let access = may(&[
        ("a.example", true),
        ("b.example", true),
        ("d.example", true),
    ])
    .unwrap();
    // One is not waited for by the plugin, one it does not declare, and one the site does not grant.
    assert_eq!(
        services(&access),
        [
            ("a.example".to_owned(), true),
            ("b.example".to_owned(), false)
        ]
    );
    assert_eq!(access.granted(), &[CallServices, WaitForServices].into());

    let access = may(&[("a.example", false), ("b.example", true)]).unwrap();
    assert_eq!(access.granted(), &[CallServices].into());
    assert_eq!(access.denied(), &[WaitForServices].into());
    assert!(access.services().iter().all(|one| !one.wait()));

    // A grant for other hosts is none for this plugin.
    let missing = Err([CallServices].into());
    assert_eq!(may(&[("d.example", true)]), missing);
    assert_eq!(Access::of(&manifest, None), missing);
}

#[test]
fn services_come_only_with_the_right_to_call_them() {
    let optional = [(Capability::CallServices, Need::Optional)];
    let manifest = calling(&[("a.example", false)], &optional).unwrap();
    let grants = granting(&[("a.example", false)]).unwrap();
    let access = Access::of(&manifest, Some(&grants)).unwrap();
    assert_eq!(access.services(), grants.services());
    let access = Access::of(&manifest, None).unwrap();
    assert!(access.services().is_empty());
    assert_eq!(access.denied(), &[Capability::CallServices].into());
    let access = Access::decide(&manifest.capabilities, &BTreeSet::new());
    let access = access.unwrap().with_services(grants.services().clone());
    assert!(access.services().is_empty());
}

/// specs/028-outbound-network contracts/host-interface.md.
#[test]
fn a_plugin_calls_services_with_what_it_requests_and_a_theme_does_not() {
    let copy = "(i32, i32) -> (i32)";
    let call = "(i32, i32, i32, i32) -> (i32)";
    let shape = ModuleShape {
        imports: vec![
            import("whispercms:services", "call", function(call)),
            import("whispercms:services", "outcome", function(copy)),
            import("whispercms:services", "content", function(copy)),
            import("whispercms:services-wait", "wait", function(call)),
        ],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            (
                "whispercms_outcome".to_owned(),
                function("(i32, i32) -> ()"),
            ),
        ],
    };
    let wanted = [Capability::CallServices, Capability::WaitForServices];
    let requests = wanted.map(|one| (one, Need::Optional)).into();
    let plugin = Some(ExtensionKind::Plugin);
    let misuses = |kind, requests: &Requests| HostInterface::misuses(&shape, kind, requests);
    assert_eq!(misuses(plugin, &requests), BTreeSet::new());
    assert_eq!(
        misuses(plugin, &Requests::new()),
        wanted
            .map(|capability| Misuse::NotRequested { capability })
            .into()
    );
    // Each of the five, and that it has no handler for routes.
    assert_eq!(misuses(Some(ExtensionKind::Theme), &requests).len(), 6);
}

/// specs/029-extension-configuration FR-016.
#[test]
fn an_extension_has_its_settings_only_with_the_capability() {
    let base = BaseAddress::parse("https://example.org/").unwrap();
    let (declared, values) = (SettingDeclarations::default(), FileValues::default());
    let settings =
        Arc::new(Settings::new(&declared, &values, &base, domain::media::Library::NONE).unwrap());
    let requests = Requests::from([(Capability::ReadSettings, Need::Optional)]);
    let decided = |grants: &[Capability]| {
        let grants = grants.iter().copied().collect();
        Access::decide(&requests, &grants).unwrap()
    };
    let access = decided(&[Capability::ReadSettings]);
    assert_eq!(access.settings(), None);
    let access = access.with_settings(Arc::clone(&settings));
    assert_eq!(access.settings(), Some(&settings));
    let without = decided(&[]).with_settings(settings);
    assert_eq!(without.settings(), None);
    assert_eq!(without.denied(), &[Capability::ReadSettings].into());

    // Plugins and themes alike import it, with the one type it has.
    let call = "(i32, i32, i32, i32) -> (i32)";
    let shape = ModuleShape {
        imports: vec![import("whispercms:settings", "read", function(call))],
        exports: vec![("memory".to_owned(), Item::Memory)],
    };
    let misuses = |kind, requests: &Requests| HostInterface::misuses(&shape, Some(kind), requests);
    assert_eq!(misuses(ExtensionKind::Plugin, &requests), BTreeSet::new());
    assert_eq!(
        misuses(ExtensionKind::Theme, &requests),
        [Misuse::NoRoute].into()
    );
    let capability = Capability::ReadSettings;
    assert_eq!(
        misuses(ExtensionKind::Plugin, &Requests::new()),
        [Misuse::NotRequested { capability }].into()
    );
}
