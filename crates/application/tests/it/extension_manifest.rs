//! The manifest of an extension: every setting, and every problem at its place
//! (specs/020-extension-packages/contracts/manifest.md).

use application::configuration::{Key, Node, Position, Problem, ProblemCode, Value};
use application::extensions::{
    CAPABILITY_SCHEMA, MANIFEST_SCHEMA, NoticeCode, RESERVED_MANIFEST_SETTINGS,
    component_declarations,
};
use std::collections::BTreeSet;
use std::path::Path;

use domain::component::OfferedComponents;
use domain::extension::{
    Capability, EventName, ExtensionKind, HomePage, Need, Requests, Templates,
};
use domain::menu::LocationName;
use domain::proposal::{AcceptanceRule, AcceptanceRules};
use domain::template::{TemplateLanguage, TemplateName};
use domain::theme::{OfferedFor, Routes};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, concluding, place, problems, serving, signed};

/// The problems of a package whose manifest has `from` replaced by `to`.
fn refused(from: &str, to: &str) -> Vec<Problem> {
    let package = Package::plugin("acme/gallery", "1.2.0").manifest_with(from, to);
    problems(Shop::with(&signed(package)).check(None, None))
}

#[test]
fn every_setting_is_read() {
    let more = "kind = \"theme\"\nname = \"Gallery\"\ndescription = \"Shows pictures.\"\n\
                license = \"Apache-2.0\"\nhomepage = \"https://acme.example/gallery\"\n\
                routes = [\"GET /{x}/\", \"GET fallback\"]\n[capabilities.log]\nneed = \"optional\"";
    let package = Package::plugin("acme/gallery", "1.2.0-rc.1").manifest_with(
        "kind = \"plugin\"\nhost_interface = \"^0.3\"\n",
        &format!("host_interface = \"^0.3\"\n{more}"),
    );
    let package = package.with("module.wasm", &modules::theme());
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let manifest = checked.manifest();
    let routes = manifest.routes.as_ref().map(Routes::all).unwrap();
    let routes: Vec<_> = routes.iter().map(ToString::to_string).collect();
    assert_eq!(routes, ["GET /{x}/", "GET fallback"]);
    assert_eq!(manifest.id().to_string(), "acme/gallery");
    assert_eq!(manifest.place().as_str(), "extensions/acme/gallery");
    assert_eq!(manifest.version.to_string(), "1.2.0-rc.1");
    assert_eq!(manifest.kind, ExtensionKind::Theme);
    assert_eq!(manifest.host.to_string(), "^0.3");
    let texts = [&manifest.name, &manifest.description, &manifest.license]
        .map(|text| text.as_ref().map(|text| text.as_str().to_owned()));
    assert_eq!(
        texts.map(Option::unwrap_or_default),
        ["Gallery", "Shows pictures.", "Apache-2.0"]
    );
    assert_eq!(
        manifest.capabilities,
        Requests::from([(Capability::Log, Need::Optional)])
    );
    assert_eq!(
        manifest.homepage.as_ref().map(HomePage::as_str),
        Some("https://acme.example/gallery")
    );
}

#[test]
fn each_value_that_is_not_valid_is_reported_at_its_place() {
    for (setting, line, from, to) in [
        ("id", 2, "acme/gallery", "gallery"),
        ("id", 2, "acme/gallery", "acme/con"),
        ("version", 3, "1.2.0", "1.2"),
        ("kind", 4, "\"plugin\"", "\"widget\""),
        ("host_interface", 5, "^0.3", "new"),
        ("name", 4, "kind", "name = \"a\u{202e}b\"\nkind"),
        ("description", 4, "kind", "description = \"\"\nkind"),
        ("license", 4, "kind", "license = \"a\u{7}\"\nkind"),
        (
            "homepage",
            4,
            "kind",
            "homepage = \"https://a:b@acme.example\"\nkind",
        ),
    ] {
        let found = refused(from, to);
        let [problem] = found.as_slice() else {
            panic!("{setting}: {found:?}");
        };
        let code = match setting {
            "homepage" => ProblemCode::CredentialInAddress,
            _ => ProblemCode::InvalidValue,
        };
        assert_eq!(place(problem), ("extension.toml".to_owned(), code));
        assert_eq!(problem.setting.as_deref(), Some(setting));
        assert_eq!(problem.position.map(|at| at.line), Some(line), "{setting}");
    }
}

#[test]
fn every_required_setting_is_missed_and_every_type_compared() {
    let empty = Package::plugin("a/b", "1.0.0").with("extension.toml", b"name = 1\nschema = 1\n");
    let found = problems(Shop::with(&signed(empty)).check(None, None));
    let of = |code| {
        let found = found.iter().filter(move |problem| problem.code == code);
        let mut settings: Vec<_> = found.filter_map(|p| p.setting.as_deref()).collect();
        settings.sort_unstable();
        settings
    };
    let mut required: Vec<_> = MANIFEST_SCHEMA
        .iter()
        .filter(|field| field.required && field.name != "schema")
        .map(|field| field.name)
        .collect();
    required.sort_unstable();
    assert_eq!(of(ProblemCode::MissingSetting), required);
    assert_eq!(of(ProblemCode::WrongType), ["name"]);
    assert_eq!(found.len(), required.len() + 1);
}

#[test]
fn an_unknown_setting_is_refused_with_a_suggestion() {
    let found = refused("version", "versoin");
    let unknown = found.iter().find(|p| p.code == ProblemCode::UnknownSetting);
    let help = unknown.and_then(|problem| problem.help.clone()).unwrap();
    assert!(help.contains("`version`"), "{help}");
}

#[test]
fn settings_of_later_versions_are_refused_as_such() {
    for setting in RESERVED_MANIFEST_SETTINGS {
        let found = refused("kind", &format!("{setting} = true\nkind"));
        assert_eq!(found.len(), 1, "{setting}");
        assert_eq!(found[0].code, ProblemCode::NotSupportedYet);
        assert_eq!(found[0].setting.as_deref(), Some(*setting));
    }
}

#[test]
fn another_schema_version_is_the_only_problem() {
    let found = refused("schema = 1", "schema = 2\nwhatever = 1");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, ProblemCode::UnsupportedSchema);
}

#[test]
fn what_is_no_document_is_refused() {
    for bytes in [b"nonsense".as_slice(), b"\xff", b"\xEF\xBB\xBFschema = 1"] {
        let package = Package::plugin("a/b", "1.0.0").with("extension.toml", bytes);
        let found = problems(Shop::with(&signed(package)).check(None, None));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(place(&found[0]).0, "extension.toml");
    }
}

/// The problems of a manifest with `more` at its end, from line 6 on.
fn with(more: &str) -> Vec<Problem> {
    let end = "host_interface = \"^0.3\"\n";
    refused(end, &format!("{end}{more}"))
}

/// The setting, line, and code of each problem of a manifest with `more` at its end.
fn found(more: &str) -> Vec<(String, u32, ProblemCode)> {
    with(more)
        .into_iter()
        .map(|p| {
            let line = p.position.map_or(0, |at| at.line);
            (p.setting.unwrap_or_default(), line, p.code)
        })
        .collect()
}

#[test]
fn every_problem_of_a_request_is_reported_where_it_is() {
    for (more, setting, line, code) in [
        (
            "capabilities = 1\n",
            "capabilities",
            6,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities]\nlog = \"required\"\n",
            "capabilities.log",
            7,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities.log]\n",
            "capabilities.log.need",
            6,
            ProblemCode::MissingSetting,
        ),
        (
            "[capabilities.log]\nneed = 1\n",
            "capabilities.log.need",
            7,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities.log]\nneed = \"maybe\"\n",
            "capabilities.log.need",
            7,
            ProblemCode::InvalidValue,
        ),
        (
            "[capabilities.log]\nneed = \"required\"\nneeds = 1\n",
            "capabilities.log.needs",
            8,
            ProblemCode::UnknownSetting,
        ),
        (
            "[capabilities.lgo]\nneed = \"required\"\n",
            "capabilities.lgo",
            6,
            ProblemCode::UnknownCapability,
        ),
    ] {
        assert_eq!(found(more), [(setting.to_owned(), line, code)], "{more}");
    }
    // All of them at once.
    let both = found("[capabilities.log]\nneed = 1\n[capabilities.lgo]\nx = 1\n");
    let codes: Vec<_> = both
        .into_iter()
        .map(|(_, line, code)| (line, code))
        .collect();
    assert_eq!(
        codes,
        [
            (7, ProblemCode::WrongType),
            (8, ProblemCode::UnknownCapability),
            (8, ProblemCode::MissingSetting),
            (9, ProblemCode::UnknownSetting),
        ]
    );
}

#[test]
fn a_request_that_is_wrong_is_shown_with_what_is_right() {
    let help = |more: &str| with(more).remove(0).help.unwrap_or_default();
    assert_eq!(
        help("[capabilities.logs]\nneed = \"required\"\n"),
        "did you mean `log`?"
    );
    assert!(help("[capabilities.all]\nneed = \"required\"\n").contains("update WhisperCMS"));
    assert!(help("[capabilities.log]\n").contains("need = \"required\""));
    let needs = CAPABILITY_SCHEMA.iter().map(|field| field.name);
    assert_eq!(needs.collect::<Vec<_>>(), ["need", "from"]);
}

/// specs/022-event-bus-phases research R2: a plugin that subscribes to every event, and requests what
/// they need.
#[test]
fn the_events_of_a_plugin_are_read() {
    let names: Vec<&str> = EventName::ALL.iter().map(|event| event.as_str()).collect();
    let package = Package::plugin("acme/gallery", "1.2.0")
        .subscribing(&names)
        .manifest_with("\"^0.3\"", "\"^0.3.16\"")
        .requesting(Capability::FollowContent, Need::Optional)
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::GuideCrawlers, Need::Optional);
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let events: Vec<_> = checked.manifest().events.iter().copied().collect();
    assert_eq!(events, EventName::ALL);
    let none = Shop::with(&signed(Package::plugin("a/b", "1.0.0")))
        .check(None, None)
        .unwrap();
    assert_eq!(none.manifest().events, BTreeSet::new());
}

#[test]
fn every_problem_of_the_events_is_reported_where_it_is() {
    for (more, line, code) in [
        ("events = \"system.started\"\n", 6, ProblemCode::WrongType),
        (
            "events = [\"system.started\", 1]\n",
            6,
            ProblemCode::WrongType,
        ),
        (
            "events = [\"system.start\"]\n",
            6,
            ProblemCode::UnknownEvent,
        ),
        (
            "events = [\"system.started\", \"system.started\"]\n",
            6,
            ProblemCode::DuplicateEvent,
        ),
    ] {
        assert_eq!(found(more), [("events".to_owned(), line, code)], "{more}");
    }
    // Each element is reported where it is.
    let columns = |more: &str| -> Vec<u32> {
        let found = with(more).into_iter();
        found
            .filter_map(|p| p.position.map(|at| at.column))
            .collect()
    };
    assert_eq!(columns("events = [\"system.started\", 1]\n"), [29]);
    assert_eq!(columns("events = [\"a\", \"b\"]\n"), [11, 16]);
    assert_eq!(columns("events = 1\n"), [10]);
    let unknown = with("events = [\"request.recieved\", \"init\"]\n");
    let helps: Vec<_> = unknown
        .iter()
        .map(|p| p.help.clone().unwrap_or_default())
        .collect();
    assert_eq!(helps[0], "did you mean `request.received`?");
    assert!(helps[1].contains("update WhisperCMS"), "{}", helps[1]);
    let expected = unknown[0].expected.clone().unwrap_or_default();
    for event in EventName::ALL {
        assert!(expected.contains(&format!("`{event}`")), "{expected}");
    }
}

#[test]
fn a_theme_subscribes_only_to_the_events_of_the_sitemap() {
    let theme = Package::theme("acme/plain", "1.0.0")
        .subscribing(&["system.started"])
        .requesting(Capability::Log, Need::Required);
    let found = problems(Shop::with(&signed(theme)).check(None, None));
    let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
    // Its module handles events, and no routes.
    let handler = ProblemCode::RoutesWithoutHandler;
    assert_eq!(codes, [ProblemCode::ThemeEvents, handler]);
    assert_eq!(found[0].setting.as_deref(), Some("events"));
    let filtering = |requests: bool| {
        let theme = Package::theme("acme/plain", "1.0.0")
            .subscribing(&["sitemap.entries", "sitemap.additions"])
            .manifest_with("\"^0.3\"", "\"^0.3.15\"")
            .requesting(Capability::Log, Need::Required);
        if requests {
            theme.requesting(Capability::GuideCrawlers, Need::Required)
        } else {
            theme
        }
    };
    let codes = |theme: Package| -> Vec<_> {
        let found = problems(Shop::with(&signed(theme)).check(None, None));
        let shown = found.iter().map(|one| (one.code, one.message.clone()));
        shown.collect()
    };
    let without = codes(filtering(false));
    assert!(
        without.iter().any(
            |(code, message)| *code == ProblemCode::CapabilityNotRequested
                && message.contains("events of the sitemap")
        ),
        "{without:?}"
    );
    let handler = |found: &[(ProblemCode, String)]| {
        let codes = found.iter().map(|(code, _)| *code);
        codes.eq([ProblemCode::RoutesWithoutHandler])
    };
    // The module of this theme handles these events, and no routes.
    let with = codes(filtering(true));
    assert!(handler(&with), "{with:?}");
    // An empty list says nothing.
    let empty = Package::theme("acme/plain", "1.0.0").manifest_with(
        "host_interface = \"^0.3\"\n",
        "host_interface = \"^0.3\"\nevents = []\n",
    );
    assert!(Shop::with(&signed(empty)).check(None, None).is_ok());
}

/// The problems of a theme whose manifest names the template language `more`.
fn theme_with(more: &str) -> Vec<Problem> {
    let theme = Package::theme("acme/plain", "1.0.0")
        .manifest_with("template_language = \"jinja\"\n", more);
    problems(Shop::with(&signed(theme)).check(None, None))
}

#[test]
fn a_theme_names_the_language_of_its_templates() {
    let theme = Package::theme("acme/plain", "1.0.0");
    let checked = Shop::with(&signed(theme)).check(None, None).unwrap();
    assert_eq!(
        checked.manifest().template_language,
        Some(TemplateLanguage::Jinja)
    );
    let plugin = Shop::with(&signed(Package::plugin("a/b", "1.0.0")))
        .check(None, None)
        .unwrap();
    assert_eq!(plugin.manifest().template_language, None);
}

#[test]
fn an_unknown_template_language_is_refused_with_the_ones_there_are() {
    let found = theme_with("template_language = \"jinj\"\n");
    let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::TemplateLanguage]);
    assert_eq!(found[0].setting.as_deref(), Some("template_language"));
    assert_eq!(found[0].expected.as_deref(), Some("one of `jinja`"));
    assert_eq!(found[0].help.as_deref(), Some("did you mean `jinja`?"));
    assert_eq!(found[0].position.map(|at| at.line), Some(6));
    let far = theme_with("template_language = \"liquid\"\n");
    assert!(
        far[0]
            .help
            .as_deref()
            .unwrap_or_default()
            .contains("update WhisperCMS"),
        "{far:?}"
    );
    let wrong = theme_with("template_language = 1\n");
    let codes: Vec<_> = wrong.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::WrongType]);
}

#[test]
fn a_plugin_names_no_template_language() {
    for name in ["jinja", "liquid"] {
        let found = refused(
            "host_interface = \"^0.3\"\n",
            &format!("host_interface = \"^0.3\"\ntemplate_language = \"{name}\"\n"),
        );
        let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
        assert_eq!(codes, [ProblemCode::TemplateLanguage], "{name}");
        assert!(found[0].message.contains("plugin"), "{}", found[0].message);
    }
}

/// The setting, line, column, and code of each problem of a theme whose `routes` are `text`.
fn routed(text: &str) -> Vec<(u32, u32, ProblemCode)> {
    let theme =
        Package::theme("acme/plain", "1.0.0").manifest_with("routes = [\"GET fallback\"]\n", text);
    problems(Shop::with(&signed(theme)).check(None, None))
        .into_iter()
        .map(|found| {
            assert_eq!(found.setting.as_deref(), Some("routes"), "{found:?}");
            assert!(found.help.is_some() || found.code == ProblemCode::WrongType);
            let at = found.position.map_or((0, 0), |at| (at.line, at.column));
            (at.0, at.1, found.code)
        })
        .collect()
}

/// specs/025-theme-runtime data-model.md *Problems*, at the place of each.
#[test]
fn every_problem_of_the_routes_is_reported_where_it_is() {
    let list = |routes: &str| routed(&format!("routes = [{routes}, \"GET fallback\"]\n"));
    for (route, code) in [
        ("\"post\"", ProblemCode::RouteSyntax),
        ("\"GET /a\"", ProblemCode::RouteSyntax),
        ("\"POST post\"", ProblemCode::RouteMethod),
        ("\"GET posts\"", ProblemCode::RouteKind),
        ("\"GET /assets/x/\"", ProblemCode::RouteReserved),
        ("1", ProblemCode::WrongType),
    ] {
        assert_eq!(list(route), [(7, 11, code)], "{route}");
    }
    assert_eq!(
        list("\"GET post\", \"GET post\""),
        [(7, 23, ProblemCode::RouteTwice)]
    );
    assert_eq!(
        list("\"GET /a/{x}/\", \"GET /{y}/b/\""),
        [(7, 26, ProblemCode::RouteOverlap)]
    );
    let many: Vec<_> = (0..200).map(|n| format!("\"GET /a{n}/\"")).collect();
    assert_eq!(list(&many.join(", ")), [(7, 10, ProblemCode::RouteTooMany)]);
    // All of them at once; a route that cannot be read may be the fallback.
    assert_eq!(
        routed("routes = [\"GET posts\", \"GET post\", \"GET post\"]\n"),
        [
            (7, 11, ProblemCode::RouteKind),
            (7, 36, ProblemCode::RouteTwice)
        ]
    );
    assert_eq!(routed("routes = 1\n"), [(7, 10, ProblemCode::WrongType)]);
}

#[test]
fn a_theme_must_answer_what_no_route_of_it_does() {
    let fallback = ProblemCode::RouteFallback;
    assert_eq!(routed("routes = [\"GET post\"]\n"), [(7, 10, fallback)]);
    assert_eq!(routed("routes = []\n"), [(7, 10, fallback)]);
    // Without the setting, the place is that of the kind.
    assert_eq!(routed(""), [(4, 8, fallback)]);
}

#[test]
fn a_plugin_has_no_routes_and_no_handler_of_them() {
    let found = with("routes = [\"GET fallback\"]\n");
    let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::PluginRoutes]);
    assert_eq!(found[0].position.map(|at| at.line), Some(6));

    let plugin = Package::plugin("acme/a", "1.0.0").with("module.wasm", &modules::theme());
    let found = problems(Shop::with(&signed(plugin)).check(None, None));
    let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::NotForKind; 2]);
    assert!(found[0].message.contains("`whispercms:theme.answer`"));
    assert!(found[1].message.contains("`whispercms_route`"));
}

#[test]
fn a_theme_exports_a_handler_of_its_routes() {
    let theme = Package::theme("acme/plain", "1.0.0").with("module.wasm", &modules::small());
    let found = problems(Shop::with(&signed(theme)).check(None, None));
    let codes: Vec<_> = found.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::RoutesWithoutHandler]);
    assert!(found[0].help.as_ref().unwrap().contains("(i32, i32) -> ()"));
}

/// specs/026-plugin-response-proposals contracts/configuration.md, *Manifest*.
#[test]
fn a_plugin_names_the_addresses_that_its_scripts_come_from() {
    let of = |package: Package| {
        let checked = Shop::with(&signed(package)).check(None, None).unwrap();
        let scripts = checked.manifest().scripts.iter().map(str::to_owned);
        scripts.collect::<Vec<_>>()
    };
    let plugin = Package::plugin("acme/stats", "1.0.0")
        .requesting(Capability::ProposeResponses, Need::Required)
        .requesting(Capability::AddScripts, Need::Optional);
    assert_eq!(of(plugin.clone()), Vec::<String>::new());
    let need = "need = \"optional\"\n";
    let from = format!("{need}from = [\"https://Stats.example/js/\"]\n");
    let plugin = plugin.manifest_with(need, &from);
    assert_eq!(of(plugin), ["https://stats.example/js/"]);
}

#[test]
fn every_problem_of_the_addresses_of_scripts_is_reported_where_it_is() {
    let proposes = "[capabilities.propose-responses]\nneed = \"required\"\n";
    let adds = "[capabilities.add-scripts]\nneed = \"required\"\n";
    let with_from = |from: &str| format!("{proposes}{adds}from = {from}\n");
    let setting = "capabilities.add-scripts.from";
    for (from, column, code) in [
        ("\"https://a.example/\"", 8, ProblemCode::WrongType),
        ("[\"https://a.example/\", 1]", 31, ProblemCode::WrongType),
        (
            "[\"https://a.example/\", \"a\"]",
            31,
            ProblemCode::InvalidValue,
        ),
        (
            "[\"https://a.example/\", \"https://a.example/\"]",
            31,
            ProblemCode::InvalidValue,
        ),
    ] {
        let more = with_from(from);
        assert_eq!(found(&more), [(setting.to_owned(), 10, code)], "{from}");
        let at = with(&more).remove(0).position.unwrap();
        assert_eq!(at.column, column, "{from}");
    }
    // Only scripts have addresses.
    let other = "[capabilities.log]\nneed = \"required\"\nfrom = []\n";
    let unknown = (
        "capabilities.log.from".to_owned(),
        8,
        ProblemCode::UnknownSetting,
    );
    assert_eq!(found(other), [unknown]);
    // Whoever adds scripts proposes.
    let alone = found(adds);
    assert_eq!(alone.len(), 1);
    assert_eq!(alone[0].0, "capabilities.add-scripts");
    assert_eq!(alone[0].2, ProblemCode::CapabilityNotRequested);
    let help = with(adds).remove(0).help.unwrap();
    assert!(help.contains("[capabilities.propose-responses]"), "{help}");
}

#[test]
fn a_theme_says_what_it_accepts() {
    let of = |more: &str| {
        let language = "template_language = \"jinja\"\n";
        let theme = Package::theme("acme/plain", "1.0.0");
        let end = "routes = [\"GET fallback\"]\n";
        let theme = theme
            .manifest_with("\"^0.3\"", "\"^0.3.12\"")
            .manifest_with(end, &format!("{end}{more}"));
        assert!(theme.text("extension.toml").contains(language));
        let checked = Shop::with(&signed(theme)).check(None, None).unwrap();
        checked.manifest().accepts.clone()
    };
    assert_eq!(of(""), AcceptanceRules::default());
    assert_eq!(of("[accepts]\n"), AcceptanceRules::default());
    for rule in AcceptanceRule::ALL {
        let key = rule.key();
        assert_eq!(
            of(&format!("[accepts]\n{key} = false\n")),
            AcceptanceRules::refusing([*rule])
        );
        let accepted = of(&format!("[accepts]\n{key} = true\n"));
        assert_eq!(accepted, AcceptanceRules::saying([(*rule, true)]));
        assert_eq!(accepted.refused().count(), 0);
    }
    // For feeds, what is not said is as for pages (specs/031-feeds).
    let strict = "[accepts]\nstatus = false\nheaders = false\n";
    let feeds = |said: &str| of(&format!("{strict}{said}"));
    let pages = [AcceptanceRule::Status, AcceptanceRule::Headers];
    let pages = || AcceptanceRules::refusing(pages);
    assert_eq!(feeds("[accepts.feeds]\n"), pages());
    for rule in AcceptanceRule::FEEDS {
        for accepted in [false, true] {
            let said = format!("[accepts.feeds]\n{} = {accepted}\n", rule.key());
            assert_eq!(feeds(&said), pages().with_feeds([(*rule, accepted)]));
        }
    }
}

#[test]
fn every_problem_of_what_is_accepted_is_reported_where_it_is() {
    let found = |more: &str| {
        let found = theme_with(&format!("template_language = \"jinja\"\n{more}"));
        let found = found
            .into_iter()
            .map(|problem| (problem.setting.unwrap_or_default(), problem.code));
        found.collect::<Vec<_>>()
    };
    // The routes follow, and belong to the table then.
    let wrong = |setting: &str, code| (setting.to_owned(), code);
    let first = found("[accepts]\nheads = false\nheaders = \"no\"\n");
    assert!(first.contains(&wrong("accepts.heads", ProblemCode::UnknownSetting)));
    assert!(first.contains(&wrong("accepts.headers", ProblemCode::WrongType)));
    let first = found("[accepts.feeds]\nscripts = false\nentry = \"no\"\n");
    assert!(first.contains(&wrong("accepts.feeds.scripts", ProblemCode::UnknownSetting)));
    assert!(first.contains(&wrong("accepts.feeds.entry", ProblemCode::WrongType)));
    // A plugin accepts nothing, whatever it says.
    for more in ["[accepts]\n", "[accepts]\nheaders = true\n"] {
        let problems = with(more);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].code, ProblemCode::PluginAccepts);
        assert_eq!(problems[0].position.unwrap().line, 6);
    }
}

/// A plugin that emits two events and listens to two (specs/081-plugin-events).
fn telling() -> Package {
    let more = "[emits.\"product.viewed\"]\ndescription = \"Someone looks.\"\n\
                values = { product = \"text\", ids = \"integer[]?\" }\n[emits.closed]\n\
                [listens.\"beta/pay:paid\"]\nvalues = { total = \"number\" }\n\
                [listens.\"beta/pay:failed\"]\nneed = \"optional\"\n";
    Package::plugin("acme/shop", "1.2.0")
        .requesting(Capability::EmitEvents, Need::Required)
        .stating(more)
        .with("module.wasm", &modules::echoing(1))
        .requesting(Capability::Log, Need::Optional)
}

#[test]
fn the_events_that_a_plugin_emits_and_listens_to_are_read() {
    let checked = Shop::with(&signed(telling())).check(None, None).unwrap();
    let manifest = checked.manifest();
    let text = manifest.to_toml();
    for part in [
        "[emits.\"closed\"]\n",
        "[emits.\"product.viewed\"]\ndescription = \"Someone looks.\"\n\
         values = { ids = \"integer[]?\", product = \"text\" }\n",
        "[listens.\"beta/pay:failed\"]\nneed = \"optional\"\n",
        "[listens.\"beta/pay:paid\"]\nneed = \"required\"\nvalues = { total = \"number\" }\n",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert_eq!((manifest.emits.len(), manifest.listens.len()), (2, 2));
}

#[test]
fn every_problem_of_the_events_of_plugins_is_reported_where_it_is() {
    let event = ProblemCode::PluginEvent;
    let fifty = |count: usize| -> String {
        let values = (0..count).map(|at| format!("v{at} = \"text\""));
        values.collect::<Vec<_>>().join(", ")
    };
    let events: String = (0..51).fold("[listens]\n".to_owned(), |all, at| {
        all + &format!("\"beta/pay:e{at}\" = {{}}\n")
    });
    let many = format!("[listens.\"b/c:x\"]\nvalues = {{ {} }}\n", fifty(51));
    let paid = "listens.\"beta/pay:paid\"";
    for (more, setting, line, code) in [
        ("listens = 1\n", "listens", 6, ProblemCode::WrongType),
        (
            "[listens]\n\"beta/pay:paid\" = 1\n",
            paid,
            7,
            ProblemCode::WrongType,
        ),
        ("[listens.paid]\n", "listens.\"paid\"", 6, event),
        (
            "[listens.\"beta/pay:Paid\"]\n",
            "listens.\"beta/pay:Paid\"",
            6,
            event,
        ),
        (
            "[listens.\"acme/gallery:x\"]\n",
            "listens.\"acme/gallery:x\"",
            6,
            event,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nneed = \"maybe\"\n",
            &format!("{paid}.need"),
            7,
            ProblemCode::InvalidValue,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nneeds = 1\n",
            &format!("{paid}.needs"),
            7,
            ProblemCode::UnknownSetting,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nvalues = 1\n",
            &format!("{paid}.values"),
            7,
            ProblemCode::WrongType,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nvalues = { a = \"text\", b = \"money\" }\n",
            &format!("{paid}.values.b"),
            7,
            event,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nvalues = { a = 1 }\n",
            &format!("{paid}.values.a"),
            7,
            event,
        ),
        (
            "[listens.\"beta/pay:paid\"]\nvalues = { A = \"text\" }\n",
            &format!("{paid}.values.A"),
            7,
            event,
        ),
        (&many, "listens.\"b/c:x\".values", 7, event),
        (&events, "listens", 6, event),
        (
            "[emits.x]\ndescription = 1\n[capabilities.emit-events]\nneed = \"optional\"\n",
            "emits.\"x\".description",
            7,
            ProblemCode::WrongType,
        ),
        (
            "[emits.X]\n[capabilities.emit-events]\nneed = \"optional\"\n",
            "emits.\"X\"",
            6,
            event,
        ),
        (
            "[emits.x]\n",
            "emits",
            6,
            ProblemCode::CapabilityNotRequested,
        ),
        (
            "[capabilities.emit-events]\nneed = \"optional\"\n",
            "capabilities.emit-events",
            6,
            event,
        ),
    ] {
        assert_eq!(found(more), [(setting.to_owned(), line, code)], "{more}");
    }
    let own = with("[listens.\"acme/gallery:x\"]\n").remove(0);
    assert!(own.message.contains("of this plugin itself"), "{own:?}");
    let twice = found("[listens.X]\nvalues = { A = \"x\" }\n");
    assert_eq!(twice.len(), 3, "{twice:?}");
}

#[test]
fn a_need_that_is_no_text_is_reported_where_it_is() {
    let setting = "listens.\"beta/pay:paid\".need".to_owned();
    assert_eq!(
        found("[listens.\"beta/pay:paid\"]\nneed = 1\n"),
        [(setting, 7, ProblemCode::WrongType)]
    );
}

#[test]
fn a_theme_neither_emits_nor_listens() {
    let theme = Package::theme("acme/plain", "1.0.0").stating(
        "[listens.\"beta/pay:paid\"]\n[emits.x]\n[capabilities.emit-events]\nneed = \"optional\"\n",
    );
    let found = problems(Shop::with(&signed(theme)).check(None, None));
    let settings: Vec<_> = found
        .iter()
        .map(|one| (one.setting.as_deref().unwrap_or_default(), one.code))
        .collect();
    let code = ProblemCode::PluginEvent;
    assert_eq!(settings, [("listens", code), ("emits", code)]);
}

#[test]
fn a_plugin_that_listens_has_a_handler_and_no_other_has() {
    let listening = |module: &[u8]| {
        let package = Package::plugin("acme/gallery", "1.0.0")
            .requesting(Capability::Log, Need::Optional)
            .stating("[listens.\"beta/pay:paid\"]\n")
            .with("module.wasm", module);
        Shop::with(&signed(package)).check(None, None)
    };
    assert!(listening(&modules::echoing(1)).is_ok());
    let without = problems(listening(&modules::small()));
    assert_eq!(without[0].code, ProblemCode::EventsWithoutHandler);
}

/// The lines that request `serve-endpoints`.
const SERVES: &str = "[capabilities.serve-endpoints]\nneed = \"optional\"\n";

/// specs/027-plugin-endpoints contracts/configuration.md, *Manifest*.
#[test]
fn the_endpoints_that_a_plugin_declares_are_read() {
    let more = "[endpoints.order-paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
                description = \"An order was paid.\"\nheaders = [\"Webhook-Id\"]\n\
                largest_message = 16384\nproof = { signature = \"stripe\", secret = \"signing\" }\n\
                [endpoints.sync]\nmethod = \"POST\"\npath = \"sync\"\n\
                proof = { token = \"X-Gitlab-Token\", secret = \"gitlab\" }\n\
                [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n";
    let package = Package::plugin("acme/shop", "1.2.0")
        .requesting(Capability::ServeEndpoints, Need::Required)
        .stating(more)
        .with("module.wasm", &serving());
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let text = checked.manifest().to_toml();
    for part in [
        "[endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n",
        "[endpoints.order-paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
         description = \"An order was paid.\"\nheaders = [\"webhook-id\"]\n\
         largest_message = 16384\nproof = { signature = \"stripe\", secret = \"signing\" }\n",
        "[endpoints.sync]\nmethod = \"POST\"\npath = \"sync\"\n\
         proof = { token = \"x-gitlab-token\", secret = \"gitlab\" }\n",
    ] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn every_problem_of_an_endpoint_is_reported_where_it_is() {
    let code = ProblemCode::Endpoint;
    // An endpoint `x` with `more` from line 9 on.
    let one =
        |more: &str| format!("[endpoints.x]\nmethod = \"POST\"\npath = \"x\"\n{more}\n{SERVES}");
    let of = |part: &str| format!("endpoints.\"x\"{part}");
    for (more, part, line, code) in [
        ("description = 1", ".description", 9, ProblemCode::WrongType),
        ("description = \" a\"", ".description", 9, code),
        ("headers = 1", ".headers", 9, ProblemCode::WrongType),
        ("headers = [1]", ".headers", 9, ProblemCode::WrongType),
        ("headers = [\"Cookie\"]", ".headers", 9, code),
        (
            "largest_message = \"1\"",
            ".largest_message",
            9,
            ProblemCode::WrongType,
        ),
        ("largest_message = 0", ".largest_message", 9, code),
        ("proof = 1", ".proof", 9, ProblemCode::WrongType),
        ("proof = {}", ".proof", 9, code),
        (
            "proof = { token = 1, secret = \"a\" }",
            ".proof.token",
            9,
            ProblemCode::WrongType,
        ),
        (
            "proof = { signature = \"md5\", secret = \"a\" }",
            ".proof",
            9,
            code,
        ),
        (
            "proof = { key = \"a\" }",
            ".proof.key",
            9,
            ProblemCode::UnknownSetting,
        ),
        ("prove = 1", ".prove", 9, ProblemCode::UnknownSetting),
    ] {
        assert_eq!(found(&one(more)), [(of(part), line, code)], "{more}");
    }
    let missing = ProblemCode::MissingSetting;
    let many: Vec<_> = (0..51)
        .map(|at| format!("e{at} = {{ method = \"GET\", path = \"e{at}\" }}\n"))
        .collect();
    let many = many.concat();
    for (more, expected) in [
        (
            "endpoints = 1\n".to_owned(),
            vec![("endpoints", 6, ProblemCode::WrongType)],
        ),
        (
            format!("[endpoints]\nx = 1\n{SERVES}"),
            vec![("endpoints.\"x\"", 7, ProblemCode::WrongType)],
        ),
        (
            format!("[endpoints.x]\n{SERVES}"),
            vec![
                ("endpoints.\"x\".method", 6, missing),
                ("endpoints.\"x\".path", 6, missing),
            ],
        ),
        (
            format!("[endpoints.X]\nmethod = \"PUT\"\npath = \"a//b\"\n{SERVES}"),
            vec![
                ("endpoints.\"X\"", 6, code),
                ("endpoints.\"X\".method", 7, code),
                ("endpoints.\"X\".path", 8, code),
            ],
        ),
        (
            format!(
                "[endpoints.b]\nmethod = \"GET\"\npath = \"{{one}}\"\n\
                 [endpoints.a]\nmethod = \"GET\"\npath = \"x\"\n{SERVES}"
            ),
            vec![("endpoints.\"b\".path", 6, code)],
        ),
        (
            format!("[endpoints]\n{many}{SERVES}"),
            vec![("endpoints", 6, code)],
        ),
        (
            "[endpoints.x]\nmethod = \"GET\"\npath = \"x\"\n".to_owned(),
            vec![
                ("endpoints", 6, ProblemCode::CapabilityNotRequested),
                ("", 0, ProblemCode::EndpointsWithoutHandler),
            ],
        ),
        (
            SERVES.to_owned(),
            vec![("capabilities.serve-endpoints", 6, code)],
        ),
    ] {
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(setting, line, code)| (setting.to_owned(), line, code))
            .collect();
        assert_eq!(found(&more), expected, "{more}");
    }
}

/// research R10: the name of a secret has that of the plugin, and the store has a limit.
#[test]
fn a_secret_whose_full_name_is_too_long_is_reported() {
    let id = format!("{}/{}", "a".repeat(60), "b".repeat(60));
    let package = Package::plugin(&id, "1.0.0")
        .requesting(Capability::ServeEndpoints, Need::Required)
        .stating(
            "[endpoints.x]\nmethod = \"POST\"\npath = \"x\"\n\
             proof = { token = \"X-Token\", secret = \"signing\" }\n",
        )
        .with("module.wasm", &serving());
    let found = problems(Shop::with(&signed(package)).check(None, None));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, ProblemCode::Endpoint);
    assert_eq!(found[0].setting.as_deref(), Some("endpoints.\"x\".proof"));
    assert!(found[0].message.contains("full name"), "{found:?}");
}

#[test]
fn a_theme_has_no_endpoints() {
    let theme = Package::theme("acme/plain", "1.0.0").stating(&format!(
        "[endpoints.x]\nmethod = \"GET\"\npath = \"x\"\n{SERVES}"
    ));
    let found = problems(Shop::with(&signed(theme)).check(None, None));
    let settings: Vec<_> = found
        .iter()
        .map(|one| (one.setting.as_deref().unwrap_or_default(), one.code))
        .collect();
    assert_eq!(settings, [("endpoints", ProblemCode::Endpoint)]);
    assert!(found[0].message.contains("only plugins"), "{found:?}");
}

/// The lines that request `call-services`, and also `wait-for-services`.
const CALLS: &str = "[capabilities.call-services]\nneed = \"required\"\n";
const WAITS: &str = "[capabilities.wait-for-services]\nneed = \"optional\"\n";

/// specs/028-outbound-network contracts/configuration.md, *Manifest*.
#[test]
fn the_services_that_a_plugin_declares_are_read() {
    let more = "[services.\"api.mail.example\"]\ndescription = \"Sends mails.\"\n\
                key = { bearer = \"mail\" }\n\
                [services.\"pay.example:8443\"]\n\
                key = { header = \"X-Api-Key\", secret = \"payments\" }\nwait = true\n\
                [services.\"mailer:8025\"]\nkey = { user = \"api\", secret = \"mail\" }\n\
                [services.\"open.example\"]\nwait = false\n";
    let package = Package::plugin("acme/shop", "1.2.0")
        .requesting(Capability::CallServices, Need::Required)
        .requesting(Capability::WaitForServices, Need::Optional)
        .stating(more)
        .with("module.wasm", &concluding());
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let text = checked.manifest().to_toml();
    let expected = "[services.\"api.mail.example\"]\ndescription = \"Sends mails.\"\n\
         key = { bearer = \"mail\" }\n\n\
         [services.\"mailer:8025\"]\nkey = { user = \"api\", secret = \"mail\" }\n\n\
         [services.\"open.example\"]\n\n\
         [services.\"pay.example:8443\"]\n\
         key = { header = \"x-api-key\", secret = \"payments\" }\nwait = true\n";
    assert!(text.contains(expected), "{text}");
}

#[test]
fn every_problem_of_a_service_is_reported_where_it_is() {
    let code = ProblemCode::Service;
    let wrong = ProblemCode::WrongType;
    let place = |part: &str| format!("services.\"a.example\"{part}");
    for (more, part, code) in [
        ("description = 1", ".description", wrong),
        ("description = \" a\"", ".description", code),
        ("wait = \"yes\"", ".wait", wrong),
        ("key = \"mail\"", ".key", wrong),
        ("key = {}", ".key", code),
        ("key = { bearer = 1 }", ".key.bearer", wrong),
        ("key = { bearer = \"Mail\" }", ".key", code),
        ("key = { header = \"Host\", secret = \"a\" }", ".key", code),
        ("key = { user = \"a:b\", secret = \"a\" }", ".key", code),
        ("key = { user = \"a\" }", ".key", code),
        (
            "key = { token = \"a\" }",
            ".key.token",
            ProblemCode::UnknownSetting,
        ),
        ("proxy = 1", ".proxy", ProblemCode::UnknownSetting),
    ] {
        let more = format!("[services.\"a.example\"]\n{more}\n{CALLS}");
        assert_eq!(found(&more), [(place(part), 7, code)], "{more}");
    }
    let many: Vec<_> = (0..21)
        .map(|at| format!("\"s{at}.example\" = {{}}\n"))
        .collect();
    let many = many.concat();
    let unrequested = ProblemCode::CapabilityNotRequested;
    for (more, expected) in [
        ("services = 1\n".to_owned(), vec![("services", 6, wrong)]),
        (
            format!("[services]\n\"a.example\" = 1\n{CALLS}"),
            vec![("services.\"a.example\"", 7, wrong)],
        ),
        (
            format!("[services.\"*.example\"]\n{CALLS}"),
            vec![("services.\"*.example\"", 6, code)],
        ),
        (
            format!("[services.\"a.example:443\"]\n[services.\"a.example\"]\n{CALLS}"),
            vec![("services.\"a.example\"", 7, code)],
        ),
        (
            format!("[services]\n{many}{CALLS}"),
            vec![("services", 6, code)],
        ),
        (
            "[services.\"a.example\"]\n".to_owned(),
            vec![
                ("services", 6, unrequested),
                ("", 0, ProblemCode::ServicesWithoutHandler),
            ],
        ),
        (
            format!("[services.\"a.example\"]\nwait = true\n{CALLS}"),
            vec![
                ("services", 6, unrequested),
                ("", 0, ProblemCode::ServicesWithoutHandler),
            ],
        ),
        (
            CALLS.to_owned(),
            vec![("capabilities.call-services", 6, code)],
        ),
        (
            format!("[services.\"a.example\"]\n{CALLS}{WAITS}"),
            vec![
                ("capabilities.wait-for-services", 7, code),
                ("", 0, ProblemCode::ServicesWithoutHandler),
            ],
        ),
    ] {
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(setting, line, code)| (setting.to_owned(), line, code))
            .collect();
        assert_eq!(found(&more), expected, "{more}");
    }
}

#[test]
fn a_key_whose_full_name_is_too_long_is_reported() {
    let id = format!("{}/{}", "a".repeat(60), "b".repeat(60));
    let package = Package::plugin(&id, "1.0.0")
        .requesting(Capability::CallServices, Need::Required)
        .stating("[services.\"a.example\"]\nkey = { bearer = \"signing\" }\n")
        .with("module.wasm", &concluding());
    let found = problems(Shop::with(&signed(package)).check(None, None));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, ProblemCode::Service);
    let setting = found[0].setting.as_deref();
    assert_eq!(setting, Some("services.\"a.example\".key"));
    assert!(found[0].message.contains("full name"), "{found:?}");
}

#[test]
fn a_theme_has_no_services() {
    let theme = Package::theme("acme/plain", "1.0.0")
        .stating(&format!("[services.\"a.example\"]\n{CALLS}"));
    let found = problems(Shop::with(&signed(theme)).check(None, None));
    let settings: Vec<_> = found
        .iter()
        .map(|one| (one.setting.as_deref().unwrap_or_default(), one.code))
        .collect();
    assert_eq!(settings, [("services", ProblemCode::Service)]);
    assert!(found[0].message.contains("only plugins"), "{found:?}");
}

/// The manifest of a theme that ends with `more`, checked.
fn theme_that_says(more: &str) -> Result<Templates, Vec<Problem>> {
    let package = Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.12\"")
        .with("templates/index.html", b"index")
        .with("templates/feed.xml", b"<rss/>")
        .routing(&["GET fallback", "GET feed"], &modules::theme())
        .stating(more);
    let checked = Shop::with(&signed(package)).check(None, None);
    match checked {
        Ok(checked) => Ok(checked.manifest().templates.clone()),
        refused => Err(problems(refused)),
    }
}

/// specs/032-default-theme contracts/configuration.md, *A theme's manifest*.
#[test]
fn what_a_theme_says_about_templates_is_read() {
    let read = theme_that_says("").unwrap();
    assert!(!read.hierarchy && read.offers.all().is_empty() && !read.is_used());
    let read = theme_that_says(
        "[templates]\nhierarchy = true\n[templates.offers.post]\nname = \"Wide\"\nkinds = [\"page\"]\n",
    )
    .unwrap();
    assert!(read.hierarchy && read.is_used());
    let offers: Vec<_> = read.offers.all().iter().collect();
    let [(name, offer)] = offers.as_slice() else {
        panic!("{offers:?}");
    };
    assert_eq!((name.as_str(), offer.name().as_str()), ("post", "Wide"));
    assert_eq!(offer.kinds().collect::<Vec<_>>(), [OfferedFor::Page]);
}

#[test]
fn a_theme_with_places_needs_the_host_interface_that_has_them() {
    for (places, needs, before) in [
        ("locations", "^0.3.11", "^0.3.10"),
        ("regions", "^0.3.12", "^0.3.11"),
    ] {
        let theme = |host: &str| {
            let more = format!("[templates.{places}.primary]\ndescription = \"Above\"\n");
            let package = Package::theme("acme/plain", "1.0.0").stating(&more);
            let package = package.manifest_with("\"^0.3\"", &format!("\"{host}\""));
            Shop::with(&signed(package)).check(None, None)
        };
        let read = theme(needs).unwrap().manifest().templates.clone();
        let [declared, other] = if places == "regions" {
            [read.regions, read.locations]
        } else {
            [read.locations, read.regions]
        };
        assert!(other.all().is_empty());
        let described = declared.all().get(&LocationName::primary()).unwrap();
        assert_eq!(described.as_str(), "Above");
        for host in ["^0.3", before] {
            let found = problems(theme(host));
            let [problem] = found.as_slice() else {
                panic!("{found:?}");
            };
            assert_eq!(problem.code, ProblemCode::IncompatibleHost);
            let help = format!("write `host_interface = \"{needs}\"`");
            assert_eq!(problem.help.as_deref(), Some(&*help));
            assert!(problem.message.contains(places), "{}", problem.message);
        }
    }
}

#[test]
fn every_problem_of_what_is_said_about_templates_is_reported_where_it_is() {
    let found = |more: &str| -> Vec<(String, ProblemCode, Option<u32>)> {
        let found = theme_that_says(more).unwrap_err().into_iter();
        let found = found.map(|problem| {
            let line = problem.position.map(|at| at.line);
            (problem.setting.unwrap_or_default(), problem.code, line)
        });
        found.collect()
    };
    let one = |more: &str| {
        let found = found(more);
        let [(setting, code, _)] = found.as_slice() else {
            panic!("{more}: {found:?}");
        };
        (setting.clone(), *code)
    };
    let wide = "[templates.offers.wide]\n";
    let is = |setting: &str, code| (setting.to_owned(), code);
    let typed = ProblemCode::WrongType;
    let value = ProblemCode::InvalidValue;
    let offer = |part: &str| format!("templates.offers.\"wide\"{part}");
    assert_eq!(
        one("[templates]\nhierarchy = 1\n"),
        is("templates.hierarchy", typed)
    );
    assert_eq!(
        one("[templates]\nfallback = 1\n"),
        is("templates.fallback", ProblemCode::UnknownSetting)
    );
    assert_eq!(
        one("[templates]\noffers = 1\n"),
        is("templates.offers", typed)
    );
    assert_eq!(one("[templates.offers]\nwide = 1\n"), is(&offer(""), typed));
    let missing = ProblemCode::MissingSetting;
    assert_eq!(
        one(&format!("{wide}name = \"W\"\n")),
        is(&offer(".kinds"), missing)
    );
    let kinds = |kinds: &str| one(&format!("{wide}name = \"W\"\nkinds = {kinds}\n"));
    assert_eq!(kinds("1"), is(&offer(".kinds"), typed));
    assert_eq!(kinds("[1]"), is(&offer(".kinds"), typed));
    assert_eq!(kinds("[\"home\"]"), is(&offer(".kinds"), value));
    assert_eq!(kinds("[]"), is(&offer(".kinds"), value));
    let name = |name: &str| one(&format!("{wide}name = {name}\nkinds = [\"page\"]\n"));
    assert_eq!(name("1"), is(&offer(".name"), typed));
    assert_eq!(name("\"\""), is(&offer(".name"), value));
    let odd = one("[templates.offers.\"a b\"]\nname = \"W\"\nkinds = [\"page\"]\n");
    assert_eq!(odd, is("templates.offers.\"a b\"", value));
    let many =
        (0..51).map(|at| format!("[templates.offers.t{at}]\nname = \"W\"\nkinds = [\"page\"]\n"));
    let many = many.collect::<Vec<_>>().concat();
    assert_eq!(one(&many), is("templates.offers", value));
    // Places for menus and widgets likewise (specs/034-navigation-menus, specs/035-theme-regions-widgets).
    for places in ["locations", "regions"] {
        let side = |more: &str| one(&format!("[templates.{places}.side]\n{more}"));
        let place = |part: &str| format!("templates.{places}.\"side\"{part}");
        assert_eq!(side(""), is(&place(".description"), missing));
        assert_eq!(side("description = 1\n"), is(&place(".description"), typed));
        assert_eq!(
            side("description = \"\"\n"),
            is(&place(".description"), value)
        );
        let unknown = side("description = \"x\"\nname = \"x\"\n");
        assert_eq!(unknown, is(&place(".name"), ProblemCode::UnknownSetting));
        let odd = one(&format!(
            "[templates.{places}.side-bar]\ndescription = \"x\"\n"
        ));
        assert_eq!(odd, is(&format!("templates.{places}.\"side-bar\""), value));
        assert_eq!(
            one(&format!("[templates]\n{places} = 1\n")),
            is(&format!("templates.{places}"), typed)
        );
        let many = (0..17).map(|at| format!("[templates.{places}.l{at}]\ndescription = \"x\"\n"));
        let many = many.collect::<Vec<_>>().concat();
        assert_eq!(one(&many), is(&format!("templates.{places}"), value));
    }
    // What is not there, or makes a feed, cannot be offered.
    for template in ["wide", "\"feed.xml\""] {
        let more = format!("[templates.offers.{template}]\nname = \"W\"\nkinds = [\"page\"]\n");
        let place = format!("templates.offers.\"{}\"", template.trim_matches('"'));
        assert_eq!(one(&more), is(&place, ProblemCode::OfferWithoutTemplate));
    }
    // A plugin has no templates, whatever it says.
    for more in ["[templates]\n", "[templates]\nhierarchy = true\n"] {
        let problems = with(more);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].code, ProblemCode::PluginTemplates);
    }
}

/// What is told of the names of the templates of a theme with `templates` and `more` in its manifest, of
/// which others include `part`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn told_of_names(templates: &[&str], part: &str, more: &str) -> Vec<(String, String)> {
    let package = Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.9\"")
        .without("templates/post.html")
        .stating(more);
    let package = templates.iter().fold(package, |package, name| {
        package.with(&format!("templates/{name}.html"), b"x")
    });
    let mut shop = Shop::with(&signed(package));
    shop.templates = shop.templates.including(&TemplateName::new(part).unwrap());
    let package = shop.check(None, None).unwrap();
    let told = package.notices().iter().map(|notice| {
        assert_eq!(notice.code, NoticeCode::TemplateNeverUsed);
        let file = notice.file.strip_prefix("/p/templates").unwrap();
        let meant = notice.help.split('`').nth(1).unwrap();
        (file.to_str().unwrap().to_owned(), meant.to_owned())
    });
    told.collect()
}

/// specs/032-default-theme FR-019.
#[test]
fn a_template_that_is_never_chosen_is_worth_a_notice() {
    let all = [
        "index",
        "page",
        "categry-news",
        "category-Boats",
        "serach",
        "tags",
        "landing",
        "parts/serach",
        "single-genres",
        "taxonomy-genres-jazz",
    ];
    let hierarchy = "[templates]\nhierarchy = true\n";
    let expected = [
        ("category-Boats.html", "category-boats"),
        ("categry-news.html", "category-news"),
        ("serach.html", "search"),
    ]
    .map(|(file, meant)| (file.to_owned(), meant.to_owned()));
    // One that others include is a part, however it is called.
    assert_eq!(told_of_names(&all, "tags", hierarchy), expected);
    // Authors choose this one, and a theme that names its templates itself may name them as it likes.
    let offer = format!("{hierarchy}[templates.offers.serach]\nname = \"S\"\nkinds = [\"page\"]\n");
    assert_eq!(told_of_names(&all, "tags", &offer), expected[..2]);
    assert_eq!(told_of_names(&all, "tags", ""), []);
}

#[test]
fn the_hierarchy_needs_an_index_and_the_host_interface_that_has_it() {
    let found = |host: &str, index: bool, more: &str| {
        let mut package = Package::theme("acme/plain", "1.0.0")
            .manifest_with("\"^0.3\"", &format!("\"{host}\""))
            .stating(more);
        if index {
            package = package.with("templates/index.html", b"index");
        }
        let checked = Shop::with(&signed(package)).check(None, None);
        let found = checked.err().map(|refused| problems(Err::<(), _>(refused)));
        let found = found.unwrap_or_default().into_iter();
        found
            .map(|one| (one.code, one.help.unwrap_or_default()))
            .collect::<Vec<_>>()
    };
    let hierarchy = "[templates]\nhierarchy = true\n";
    let offer = "[templates.offers.post]\nname = \"W\"\nkinds = [\"page\"]\n";
    assert_eq!(found("^0.3.9", true, hierarchy), []);
    assert_eq!(found("^0.3", false, "[templates]\nhierarchy = false\n"), []);
    let lost = found("^0.3.9", false, hierarchy);
    assert_eq!(lost[0].0, ProblemCode::HierarchyWithoutIndex);
    for more in [hierarchy, offer] {
        for host in ["^0.3", "^0.3.8"] {
            let early = found(host, true, more);
            let help = "write `host_interface = \"^0.3.9\"`".to_owned();
            assert_eq!(early, [(ProblemCode::IncompatibleHost, help)]);
        }
    }
}

/// A child theme whose manifest has `more` at its end.
fn child(more: &str) -> Package {
    Package::child("acme/harbour", "0.1.0", ("whispercms/default", "^0.1")).stating(more)
}

/// The code, the setting, and the line of every problem of `package`.
fn told(package: Package) -> Vec<(ProblemCode, String, u32)> {
    let found = problems(Shop::with(&signed(package)).check(None, None)).into_iter();
    let found = found.map(|one| {
        let known = matches!(one.code, ProblemCode::WrongType | ProblemCode::InvalidValue);
        assert!(known || one.help.is_some(), "{:?}", one.setting);
        let line = one.position.map_or(0, |at| at.line);
        (one.code, one.setting.unwrap_or_default(), line)
    });
    found.collect()
}

/// specs/033-child-themes/contracts/configuration.md, *A child's `extension.toml`*.
#[test]
fn a_theme_can_name_its_parent() {
    let more = "[defaults]\naccent = \"#7a1f3d\"\n[accepts]\nscripts = false\nstatus = true\n\
                [templates.offers.wide]\nname = \"Wide\"\nkinds = [\"page\"]\n";
    let checked = Shop::with(&signed(child(more))).check(None, None).unwrap();
    let manifest = checked.manifest();
    let parent = manifest.parent.as_ref().unwrap();
    assert_eq!(parent.id.to_string(), "whispercms/default");
    assert_eq!(parent.versions.to_string(), "^0.1");
    assert_eq!(
        (&manifest.routes, checked.files().iter().count()),
        (&None, 1)
    );
    let said: Vec<_> = manifest.accepts.of_pages().collect();
    assert_eq!(
        said,
        [
            (AcceptanceRule::Status, true),
            (AcceptanceRule::Scripts, false)
        ]
    );
    assert_eq!(manifest.templates.offers.all().len(), 1);
}

#[test]
fn a_parent_is_a_name_and_versions() {
    use ProblemCode::{InvalidValue, MissingSetting, OwnParent, WrongType};
    let with = |from: &str, to: &str| told(child("").manifest_with(from, to));
    let expected = |code, setting: &str, line| [(code, setting.to_owned(), line)];
    let id = "id = \"whispercms/default\"\n";
    let version = "version = \"^0.1\"\n";
    assert_eq!(with(id, ""), expected(MissingSetting, "parent.id", 7));
    assert_eq!(
        with(version, ""),
        expected(MissingSetting, "parent.version", 7)
    );
    assert_eq!(
        with(id, "id = \"default\"\n"),
        expected(InvalidValue, "parent.id", 8)
    );
    assert_eq!(with(id, "id = 1\n"), expected(WrongType, "parent.id", 8));
    assert_eq!(
        with(version, "version = \"new\"\n"),
        expected(InvalidValue, "parent.version", 9)
    );
    assert_eq!(
        with(version, "version = 1\n"),
        expected(WrongType, "parent.version", 9)
    );
    assert_eq!(
        with("whispercms/default", "acme/harbour"),
        expected(OwnParent, "parent.id", 8)
    );
    let defaults = with(
        "host_interface = \"^0.3.10\"\n",
        "host_interface = \"^0.3.10\"\ndefaults = 1\n",
    );
    assert_eq!(defaults, expected(WrongType, "defaults", 6));
}

#[test]
fn only_a_child_has_a_parent_and_defaults() {
    let parent = "[parent]\nid = \"whispercms/default\"\nversion = \"^0.1\"\n";
    let defaults = "[defaults]\naccent = \"#7a1f3d\"\n";
    let plugin = Package::plugin("acme/gallery", "1.2.0").stating(&format!("{parent}{defaults}"));
    assert_eq!(
        told(plugin),
        [
            (ProblemCode::NotAChild, "parent".to_owned(), 7),
            (ProblemCode::NotAChild, "defaults".to_owned(), 10),
        ]
    );
    let theme = Package::theme("acme/plain", "1.0.0").stating(defaults);
    assert_eq!(
        told(theme),
        [(ProblemCode::NotAChild, "defaults".to_owned(), 9)]
    );
}

#[test]
fn a_child_has_nothing_that_needs_code() {
    let code = |name: &str, line| (ProblemCode::ChildWithCode, name.to_owned(), line);
    let host = "host_interface = \"^0.3.10\"\n";
    let routes = child("[templates]\nhierarchy = true\n")
        .manifest_with(host, &format!("{host}routes = [\"GET fallback\"]\n"));
    assert_eq!(
        told(routes),
        [code("routes", 6), code("templates.hierarchy", 13)]
    );
    let read =
        "[settings.motto]\ntype = \"text\"\n[capabilities.read-settings]\nneed = \"optional\"\n";
    let log = format!("{read}[capabilities.log]\nneed = \"optional\"\n");
    assert_eq!(told(child(&log)), [code("capabilities.log", 15)]);
    assert!(Shop::with(&signed(child(read))).check(None, None).is_ok());
    // What only plugins have is told as such too.
    for table in ["emits", "listens", "endpoints", "services"] {
        let found = told(child(&format!("[{table}]\n")));
        assert!(found.contains(&code(table, 11)), "{table}: {found:?}");
    }
    let events = child("").manifest_with(host, &format!("{host}events = [\"response.sent\"]\n"));
    assert!(told(events).contains(&code("events", 6)));
    // A capability that there is not, or a list of them, is told once.
    let unknown = told(child("[capabilities.fly]\nneed = \"optional\"\n"));
    assert_eq!(unknown.len(), 1);
    let list = child("").manifest_with(host, &format!("{host}capabilities = 1\n"));
    assert_eq!(
        told(list),
        [(ProblemCode::WrongType, "capabilities".to_owned(), 6)]
    );
}

#[test]
fn a_child_needs_the_host_interface_that_has_parents() {
    for host in ["^0.3", "^0.3.9"] {
        let package = child("").manifest_with("^0.3.10", host);
        let found = problems(Shop::with(&signed(package)).check(None, None));
        let [problem] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(problem.code, ProblemCode::IncompatibleHost);
        let help = "write `host_interface = \"^0.3.10\"`";
        assert_eq!(problem.help.as_deref(), Some(help));
        assert!(
            problem.message.contains("has a parent"),
            "{}",
            problem.message
        );
    }
}

/// specs/035-theme-regions-widgets contracts/configuration.md, *`extension.toml` of a plugin*, and `widgets` of
/// `[accepts]`.
#[test]
fn a_plugin_offers_widgets_to_owners() {
    let plugin = |host: &str, more: &str| {
        Package::plugin("acme/shop", "1.0.0")
            .manifest_with("\"^0.3\"", host)
            .requesting(Capability::ProposeResponses, Need::Required)
            .stating(more)
    };
    let check = |package: Package| Shop::with(&signed(package)).check(None, None);
    let told = |package: Package| {
        let problems = problems(check(package)).into_iter();
        let problems = problems.map(|one| (one.setting.unwrap_or_default(), one.code));
        problems.collect::<Vec<_>>()
    };
    let one = |setting: &str, code| [(setting.to_owned(), code)];
    let offers = "[widgets.offers]\ndescription = \"The offers of the week\"\n";
    let good = check(plugin("\"^0.3.12\"", offers)).unwrap();
    let widgets = good.manifest().widgets.all().iter();
    let widgets: Vec<_> = widgets
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    assert_eq!(widgets, [("offers", "The offers of the week")]);
    let value = ProblemCode::InvalidValue;
    assert_eq!(
        told(plugin("\"^0.3.11\"", offers)),
        one("host_interface", ProblemCode::IncompatibleHost)
    );
    let without = Package::plugin("acme/shop", "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.12\"");
    assert_eq!(told(without.stating(offers)), one("widgets", value));
    let theme = Package::theme("acme/plain", "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.12\"");
    assert!(told(theme.stating(offers)).contains(&("widgets".to_owned(), value)));
    let with = |more: &str| told(plugin("\"^0.3.12\"", more));
    let inner = |part: &str| format!("widgets.\"offers\"{part}");
    let empty = "[widgets.offers]\n";
    assert_eq!(
        with(empty),
        one(&inner(".description"), ProblemCode::MissingSetting)
    );
    let other = format!("{offers}title = \"x\"\n");
    assert_eq!(
        with(&other),
        one(&inner(".title"), ProblemCode::UnknownSetting)
    );
    let long = offers.replace("The", &"a".repeat(500));
    assert_eq!(with(&long), one(&inner(".description"), value));
    let odd = "[widgets.Offers]\ndescription = \"x\"\n";
    assert_eq!(with(odd), one("widgets.\"Offers\"", value));
    let many = (0..17).map(|at| format!("[widgets.w{at}]\ndescription = \"x\"\n"));
    assert_eq!(with(&many.collect::<String>()), one("widgets", value));
    // A theme says whether it accepts them.
    let theme = |host: &str| {
        Package::theme("acme/plain", "1.0.0")
            .manifest_with("\"^0.3\"", host)
            .stating("[accepts]\nwidgets = false\n")
    };
    let strict = check(theme("\"^0.3.12\"")).unwrap();
    assert!(!strict.manifest().accepts.accepts_widgets());
    assert_eq!(
        told(theme("\"^0.3.11\"")),
        one("host_interface", ProblemCode::IncompatibleHost)
    );
}

/// A manifest of `id` with `more`, for host interface `host`.
fn with_components(id: &str, host: &str, more: &str) -> Vec<Problem> {
    let package = Package::plugin(id, "1.0.0").manifest_with("\"^0.3\"", host);
    let checked = Shop::with(&signed(package.stating(more))).check(None, None);
    checked.map_or_else(|refused| problems(Err::<(), _>(refused)), |_| Vec::new())
}

/// specs/036-content-components contracts/configuration.md, *`extension.toml` of a plugin*.
#[test]
fn a_plugin_declares_components() {
    let facts = "[components.facts]\ndescription = \"Facts\"\n\
                 form = \"<p>{{ time }}{% if kind == 'easy' %}!{% endif %}{{ at|date('%Y') }}</p>\"\n\
                 [components.facts.values.time]\ntype = \"integer\"\ndescription = \"Minutes\"\nrequired = true\nmin = 1\n\
                 [components.facts.values.kind]\ntype = \"choice\"\nvalues = [\"easy\", \"hard\"]\ndefault = \"easy\"\n\
                 [components.facts.values.at]\ntype = \"date\"\nmin = 2020-01-01T00:00:00Z\n\
                 [components.key]\ndescription = \"A key\"\ninside = true\ninline = true\nform = \"<kbd>{{ inside }}</kbd>\"\n";
    let package = Package::plugin("acme/shop", "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.13\"");
    let good = Shop::with(&signed(package.stating(facts)))
        .check(None, None)
        .unwrap();
    assert!(good.manifest().capabilities.is_empty());
    let [first, key] = good.manifest().components.all() else {
        panic!("{:?}", good.manifest().components);
    };
    assert_eq!((key.has_inside(), key.is_inline()), (true, true));
    assert_eq!((first.has_inside(), first.is_inline()), (false, false));
    assert_eq!(first.description().as_str(), "Facts");
    let values = first.values().iter();
    let values: Vec<_> = values
        .map(|one| (one.name().as_str(), one.of().as_str(), one.about().required))
        .collect();
    assert_eq!(
        values,
        [
            ("time", "integer", true),
            ("kind", "choice", false),
            ("at", "date", false)
        ]
    );
    // Older versions of the host interface have none.
    let old = with_components("acme/shop", "\"^0.3.12\"", facts);
    let [old] = old.as_slice() else {
        panic!("{old:?}");
    };
    assert_eq!(old.code, ProblemCode::IncompatibleHost);
    assert_eq!(
        old.message,
        "the plugin has components, which came with host interface 0.3.13, but `host_interface` is ^0.3.12"
    );
    assert_eq!(
        old.help.as_deref(),
        Some("write `host_interface = \"^0.3.13\"`")
    );
    // Only plugins have them.
    let theme = Package::theme("acme/plain", "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.13\"");
    let theme = problems(Shop::with(&signed(theme.stating(facts))).check(None, None));
    let why = "a theme has `[components]`, which only plugins have";
    assert!(theme.iter().any(|one| one.message == why), "{theme:?}");
    // A tag begins with a letter.
    let digit = with_components("4acme/shop", "\"^0.3.13\"", facts);
    let settings: Vec<_> = digit.iter().map(|one| one.setting.as_deref()).collect();
    assert_eq!(
        settings,
        [Some("components.\"facts\""), Some("components.\"key\"")]
    );
}

/// Each mistake in a declaration, with the setting that it is at.
#[test]
fn every_problem_of_a_component_is_told_at_its_place() {
    let told = |more: &str| {
        let found = with_components("acme/shop", "\"^0.3.13\"", more).into_iter();
        let found = found.map(|one| {
            assert!(one.position.is_some(), "{one:?}");
            (one.setting.unwrap_or_default(), one.code)
        });
        found.collect::<Vec<_>>()
    };
    let one = |setting: &str, code| [(setting.to_owned(), code)];
    let of = |part: &str| format!("components.\"facts\"{part}");
    let table = "[components.facts]\n";
    let head = format!("{table}description = \"x\"\n");
    let form = format!("{head}form = \"<p>{{{{ v }}}}</p>\"\n");
    let (value, typed) = (ProblemCode::InvalidValue, ProblemCode::WrongType);
    let (missing, unknown) = (ProblemCode::MissingSetting, ProblemCode::UnknownSetting);
    assert_eq!(told("components = 1\n"), one("components", typed));
    assert_eq!(told("[components]\nfacts = 1\n"), one(&of(""), typed));
    assert_eq!(told(&head), one(&of(".form"), missing));
    let bare = format!("{table}form = \"<p>x</p>\"\n");
    assert_eq!(told(&bare), one(&of(".description"), missing));
    for (more, setting, code) in [
        ("inside = 1\n", ".inside", typed),
        ("inline = \"x\"\n", ".inline", typed),
        ("title = \"x\"\n", ".title", unknown),
        ("values = 1\n", ".values", typed),
    ] {
        let more = format!("{head}form = \"<p>x</p>\"\n{more}");
        assert_eq!(told(&more), one(&of(setting), code), "{more}");
    }
    let odd = head.replace("facts", "Facts") + "form = \"<p>x</p>\"\n";
    assert_eq!(told(&odd), one("components.\"Facts\"", value));
    let listed = format!("{head}form = [\"<p>x</p>\"]\n");
    assert_eq!(told(&listed), one(&of(".form"), typed));
    let number = format!("{table}description = 1\nform = \"<p>x</p>\"\n");
    assert_eq!(told(&number), one(&of(".description"), typed));
    let empty = format!("{table}description = \"\"\nform = \"<p>x</p>\"\n");
    assert_eq!(told(&empty), one(&of(".description"), value));
    // The values.
    let one_value = |more: &str| told(&format!("{form}[components.facts.values.v]\n{more}"));
    let of_value = |part: &str| format!("components.\"facts\".values.v{part}");
    for (more, part, code) in [
        ("", ".type", missing),
        ("type = 1\n", ".type", typed),
        ("type = \"colour\"\n", ".type", value),
        ("type = \"secret\"\n", ".type", value),
        ("type = \"group\"\n", ".type", value),
        ("type = \"text\"\nlist = true\n", ".list", unknown),
        ("type = \"text\"\nlabel = \"x\"\n", ".label", unknown),
        ("type = \"text\"\nmin = 1\n", ".min", unknown),
        ("type = \"choice\"\n", "", missing),
        ("type = \"integer\"\ndefault = \"x\"\n", ".default", typed),
        (
            "type = \"text\"\nrequired = true\ndefault = \"x\"\n",
            ".default",
            value,
        ),
        ("type = \"text\"\ndescription = 1\n", ".description", typed),
    ] {
        assert_eq!(one_value(more), one(&of_value(part), code), "{more}");
    }
    let inside =
        format!("{head}form = \"<p>x</p>\"\n[components.facts.values.inside]\ntype = \"text\"\n");
    assert_eq!(told(&inside), one(&of(".values.inside"), value));
    let odd = format!("{head}form = \"<p>x</p>\"\n[components.facts.values.V]\ntype = \"text\"\n");
    assert_eq!(told(&odd), one(&of(".values.V"), value));
    let many = |count: usize| {
        let values =
            (0..count).map(|at| format!("[components.facts.values.v{at}]\ntype = \"text\"\n"));
        let shown = (0..count).map(|at| format!("{{{{ v{at} }}}}"));
        let shown: String = shown.collect();
        told(&format!(
            "{head}form = \"<p>{shown}</p>\"\n{}",
            values.collect::<String>()
        ))
    };
    assert_eq!(many(32), []);
    assert_eq!(many(33), one(&of(".values"), value));
    let many = |count: usize| {
        let all = (0..count).map(|at| {
            form.replace("facts", &format!("c{at}"))
                .replace("{{ v }}", "x")
        });
        told(&all.collect::<String>())
    };
    assert_eq!(many(32), []);
    assert_eq!(many(33), one("components", value));
}

/// What a project's `package.json` says of one component `facts` with `form` and the value `since`.
fn project_components(form: Value) -> Result<OfferedComponents, Vec<Problem>> {
    let at = |value| Node {
        position: Position::new(1, 1),
        value,
    };
    let table = |entries: Vec<(&str, Value)>| {
        let entries = entries.into_iter().map(|(name, value)| {
            let key = Key {
                name: name.to_owned(),
                position: Position::new(1, 1),
            };
            (key, at(value))
        });
        Value::Table(entries.collect())
    };
    let text = |text: &str| Value::String(text.to_owned());
    let since = table(vec![
        ("type", text("date")),
        ("min", text("2020-01-01T00:00:00Z")),
    ]);
    let facts = table(vec![
        ("description", text("Facts")),
        ("form", form),
        ("values", table(vec![("since", since)])),
    ]);
    let node = at(table(vec![("facts", facts)]));
    component_declarations(Path::new(""), "whispercms.components", &node)
}

/// Every mistake in a form, with its line and column in the form.
#[test]
fn the_problems_of_a_plain_form_have_its_lines_and_columns() {
    let form = Value::String("<p>{{ since }}{{ a }}</p>\n<b>".to_owned());
    let found = project_components(form).unwrap_err();
    let found: Vec<_> = found
        .iter()
        .map(|one| {
            assert_eq!(one.code, ProblemCode::ComponentForm);
            assert_eq!(one.code.as_str(), "component-form");
            let help = one.help.as_ref();
            assert!(help.is_some_and(|help| help.contains("components.md")));
            let setting = "whispercms.components.\"facts\".form";
            assert_eq!(one.setting.as_deref(), Some(setting));
            one.message.as_str()
        })
        .collect();
    assert_eq!(
        found,
        [
            "`whispercms.components.\"facts\".form`, line 1, column 15: `a` is not a value of this component",
            "`whispercms.components.\"facts\".form`, line 2, column 1: `<b>` is not closed",
        ]
    );
}

/// specs/036-content-components contracts/sdk.md: a project says the same in JSON, where a form may be a list
/// of lines and a date is a text.
#[test]
fn a_project_declares_components_as_a_manifest_does() {
    let text = |text: &str| Value::String(text.to_owned());
    let at = |value| Node {
        position: Position::new(1, 1),
        value,
    };
    let lines = vec![at(text("<p>")), at(text("{{ since }}</p>"))];
    let listed = project_components(Value::Array(lines)).unwrap();
    let written = project_components(text("<p>\n{{ since }}</p>"));
    assert_eq!(written, Ok(listed.clone()));
    assert_eq!(listed.all()[0].form().as_str(), "<p>\n{{ since }}</p>");
    for wrong in [Value::Array(vec![at(Value::Integer(1))]), Value::Integer(1)] {
        let problems = project_components(wrong).unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].code, ProblemCode::WrongType);
        let setting = "whispercms.components.\"facts\".form";
        assert_eq!(problems[0].setting.as_deref(), Some(setting));
    }
}
