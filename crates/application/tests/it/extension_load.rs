//! Loading installed packages: checked, granted, prepared, and tried once
//! (specs/021-extension-sandbox-host research R11).

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use application::configuration::{Problem, ProblemCode};
use application::extensions::{
    Call, Invocation, LoadPorts, LoadedExtensions, Sandbox, SandboxError, Surroundings,
    load_installed, subscriptions, subscriptions_left_out,
};
use application::templates::TemplateEngine;
use domain::configuration::CrawlerPath;
use domain::extension::{Access, Capability, Ending, EventName, Need, PluginOrder};
use domain::policy::{Grants, PolicySet};
use domain::template::TemplateName;
use testkit::fakes::{FakeCompiled, FakePackageFiles, FakeSandbox, FakeTemplates};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, all, extension, granting, module, policy, signed};

const TOP: &str = "/site/extensions";

/// A folder `extensions` with `packages`, each at the place that its id names, with a module of its
/// own: the bytes of its id.
fn installed(packages: &[(&str, Package)]) -> Shop {
    let files = packages.iter();
    Shop::new(
        files.fold(FakePackageFiles::default(), |files, (id, package)| {
            let package = signed(package.clone().with("module.wasm", &module(id)));
            package.add_to(files, &Path::new(TOP).join(id))
        }),
    )
}

fn plugin(id: &str) -> Package {
    Package::plugin(id, "1.0.0")
}

fn load<S: Sandbox>(shop: &Shop, sandbox: &S, policy: &PolicySet) -> LoadedExtensions<S::Module> {
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox,
    };
    let plain = extension("acme/plain");
    load_installed(
        &ports,
        Path::new(TOP),
        policy,
        (Some(&plain), &PluginOrder::default()),
    )
    .without_templates()
}

fn loaded<L>(found: &LoadedExtensions<L>) -> Vec<String> {
    found
        .loaded
        .iter()
        .map(|one| one.id().to_string())
        .collect()
}

fn refused<L>(found: &LoadedExtensions<L>) -> Vec<(&str, ProblemCode)> {
    let refused = found.refused.iter();
    refused
        .map(|one| (one.place.as_str(), one.reason))
        .collect()
}

/// The problems of every package that is refused.
fn problems<L>(found: &LoadedExtensions<L>) -> Vec<&Problem> {
    let refused = found.refused.iter();
    refused.flat_map(|one| all(&one.problems)).collect()
}

#[test]
fn without_extensions_the_sandbox_is_never_asked() {
    let sandbox = FakeSandbox::default();
    let found = load(&installed(&[]), &sandbox, &granting(&["acme/a"]));
    assert_eq!(found, LoadedExtensions::default());
    assert_eq!(sandbox.prepared().len() + sandbox.runs().len(), 0);
}

#[test]
fn a_package_is_loaded_with_the_bytes_that_were_checked_and_tried_once() {
    let shop = installed(&[("acme/a", plugin("acme/a"))]);
    let sandbox = FakeSandbox::default();
    let found = load(&shop, &sandbox, &granting(&[]));
    assert_eq!(loaded(&found), ["acme/a"]);
    let module = module("acme/a");
    assert_eq!(found.loaded[0].module, module);
    assert_eq!(sandbox.prepared(), std::slice::from_ref(&module));
    assert_eq!(sandbox.runs(), [(module, Access::default())]);
    assert_eq!(
        found.loaded[0].package.manifest().version.to_string(),
        "1.0.0"
    );
    assert_eq!(found.clone(), found);
}

#[test]
fn what_fails_a_step_never_gets_to_the_next() {
    let requiring = plugin("acme/b").requesting(Capability::Log, Need::Required);
    let shop = installed(&[
        ("acme/a", plugin("acme/wrong")),
        ("acme/b", requiring),
        ("acme/c", plugin("acme/c")),
        ("acme/d", plugin("acme/d")),
        ("acme/e", plugin("acme/e")),
    ]);
    let sandbox = FakeSandbox::default()
        .refusing(&module("acme/c"), "the engine does not know this")
        .running(&module("acme/d"), [Invocation::ended(Ending::OutOfWork)]);
    let found = load(&shop, &sandbox, &granting(&[]));
    assert_eq!(loaded(&found), ["acme/e"]);
    assert_eq!(
        refused(&found),
        [
            ("extensions/acme/a", ProblemCode::WrongPlace),
            ("extensions/acme/b", ProblemCode::CapabilityNotGranted),
            ("extensions/acme/c", ProblemCode::FailedStart),
            ("extensions/acme/d", ProblemCode::FailedStart),
        ]
    );
    let only =
        |names: &[&str]| -> HashSet<Vec<u8>> { names.iter().map(|name| module(name)).collect() };
    let prepared: HashSet<_> = sandbox.prepared().into_iter().collect();
    assert_eq!(prepared, only(&["acme/d", "acme/e"]));
    let runs = sandbox.runs();
    let run: HashSet<_> = runs.into_iter().map(|(module, _)| module).collect();
    assert_eq!(run, only(&["acme/d", "acme/e"]));
}

#[test]
fn a_required_capability_that_is_not_granted_is_refused_with_the_lines_that_grant_it() {
    let package = plugin("acme/a").requesting(Capability::Log, Need::Required);
    let shop = installed(&[("acme/a", package)]);
    let sandbox = FakeSandbox::default();
    for (policy, head) in [
        (granting(&[]), "schema = 1\nkind = \"grants\"\n\n"),
        (granting(&["acme/other"]), ""),
    ] {
        let found = load(&shop, &sandbox, &policy);
        let problems = problems(&found);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].code, ProblemCode::CapabilityNotGranted);
        assert_eq!(problems[0].setting.as_deref(), Some("capabilities.log"));
        assert_eq!(
            problems[0].file,
            Path::new(TOP).join("acme").join("a").join("extension.toml")
        );
        assert!(
            problems[0]
                .message
                .contains("write lines to the site's log")
        );
        let lines = format!(
            "add this to policy/grants.toml and commit it:\n\n{head}[grants.\"acme/a\"]\n\
             capabilities = [\"log\"]"
        );
        let help = problems[0].help.as_deref().unwrap();
        assert!(help.ends_with(&lines), "{help}");
    }
    assert_eq!(sandbox.prepared(), Vec::<Vec<u8>>::new());
    let found = load(&shop, &sandbox, &granting(&["acme/a"]));
    assert!(found.loaded[0].access.granted().contains(&Capability::Log));
}

#[test]
fn an_optional_capability_that_is_not_granted_is_denied_and_a_needless_grant_gives_nothing() {
    let package = plugin("acme/a").requesting(Capability::Log, Need::Optional);
    let shop = installed(&[("acme/a", package), ("acme/b", plugin("acme/b"))]);
    let sandbox = FakeSandbox::default();
    let found = load(&shop, &sandbox, &granting(&["acme/b"]));
    assert_eq!(loaded(&found), ["acme/a", "acme/b"]);
    let access = &found.loaded[0].access;
    assert!(access.granted().is_empty() && access.denied().contains(&Capability::Log));
    assert_eq!(found.loaded[1].access, Access::default());
    let accesses: HashSet<bool> = sandbox
        .runs()
        .iter()
        .map(|(_, access)| access.denied().is_empty())
        .collect();
    assert_eq!(accesses.len(), 2);
}

#[test]
fn every_ending_of_the_trial_but_one_keeps_an_extension_from_being_loaded() {
    let shop = installed(&[("acme/a", plugin("acme/a"))]);
    let fault = "unreachable \u{1b}[2J";
    for (ending, text) in [
        (
            Ending::Fault {
                reason: fault.to_owned(),
            },
            "unreachable",
        ),
        (Ending::OutOfWork, "more work"),
        (Ending::OutOfTime, "longer"),
        (Ending::Busy, "no free place"),
    ] {
        let sandbox =
            FakeSandbox::default().running(&module("acme/a"), [Invocation::ended(ending)]);
        let found = load(&shop, &sandbox, &granting(&[]));
        let problems = problems(&found);
        assert_eq!(problems[0].code, ProblemCode::FailedStart);
        let message = &problems[0].message;
        assert!(
            message.contains(text) && !message.contains('\u{1b}'),
            "{message}"
        );
        assert!(problems[0].file.ends_with("module.wasm"));
        assert_eq!(found.refused[0].message(), message);
    }
    let sandbox = FakeSandbox::default().refusing(&module("acme/a"), "too new");
    let found = load(&shop, &sandbox, &granting(&[]));
    assert!(found.refused[0].message().contains("too new"));
}

/// Gives nothing but how many ran at the same moment.
#[derive(Default)]
struct Counting {
    present: AtomicUsize,
    most: AtomicUsize,
}

impl Sandbox for Counting {
    type Module = Vec<u8>;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        Ok(module.to_vec())
    }

    fn run(&self, _: &Self::Module, _: &Call, _: &Access, _: &mut impl Surroundings) -> Invocation {
        let present = self.present.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(present, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(5));
        self.present.fetch_sub(1, Ordering::SeqCst);
        Invocation::ended(Ending::Completed)
    }
}

#[test]
fn at_most_four_are_tried_at_once_and_their_order_stays() {
    let ids: Vec<String> = (10..21).map(|number| format!("acme/x{number}")).collect();
    let packages: Vec<_> = ids.iter().map(|id| (id.as_str(), plugin(id))).collect();
    let sandbox = Counting::default();
    let found = load(&installed(&packages), &sandbox, &granting(&[]));
    assert_eq!(loaded(&found), ids);
    let modules: Vec<_> = found.loaded.iter().map(|one| one.module.clone()).collect();
    let expected: Vec<_> = ids.iter().map(|id| module(id)).collect();
    assert_eq!(modules, expected);
    assert!((1..=4).contains(&sandbox.most.load(Ordering::SeqCst)));
}

#[test]
fn the_fingerprint_says_what_is_loaded_with_which_grants_and_why_others_are_not() {
    let sandbox = FakeSandbox::default;
    let one = || installed(&[("acme/a", plugin("acme/a"))]);
    let newer = || installed(&[("acme/a", Package::plugin("acme/a", "1.0.1"))]);
    let asking = plugin("acme/a").requesting(Capability::Log, Need::Optional);
    let asking = || installed(&[("acme/a", asking.clone())]);
    let failing = || {
        FakeSandbox::default().running(&module("acme/a"), [Invocation::ended(Ending::OutOfTime)])
    };
    let none = granting(&[]);
    let made = |shop: &Shop, sandbox: &FakeSandbox, grants: &PolicySet| {
        load(shop, sandbox, grants).fingerprint().to_string()
    };
    let found = [
        made(&installed(&[]), &sandbox(), &none),
        made(&one(), &sandbox(), &none),
        made(&one(), &sandbox(), &policy(&[])),
        made(&one(), &sandbox(), &policy(&[("acme", &[2])])),
        made(&one(), &failing(), &none),
        made(&newer(), &sandbox(), &none),
        made(&asking(), &sandbox(), &none),
        made(&asking(), &sandbox(), &granting(&["acme/a"])),
    ];
    let different: HashSet<_> = found.iter().collect();
    assert_eq!(different.len(), found.len());
    // A grant that gives nothing changes nothing.
    let needless = made(&one(), &sandbox(), &granting(&["acme/a"]));
    assert_eq!(needless, found[1]);
}

/// A plugin `id` that subscribes to `request.received` and `system.started`, and requests
/// `observe-requests` as `need` says.
fn observing(id: &str, need: Need) -> Package {
    plugin(id)
        .subscribing(&["request.received", "system.started"])
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, need)
}

/// [`installed`], whose modules handle events.
fn handling(packages: &[(&str, Package)]) -> Shop {
    let mut shop = installed(packages);
    for (id, _) in packages {
        shop.modules = shop
            .modules
            .shaping(&module(id), testkit::packages::modules::echoing_shape());
    }
    shop
}

/// specs/022-event-bus-phases US4.
#[test]
fn a_required_observe_requests_that_is_not_granted_is_refused_with_the_lines_that_grant_it() {
    let shop = handling(&[("acme/a", observing("acme/a", Need::Required))]);
    let found = load(&shop, &FakeSandbox::default(), &granting(&["acme/a"]));
    let problems = problems(&found);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code, ProblemCode::CapabilityNotGranted);
    assert_eq!(
        problems[0].setting.as_deref(),
        Some("capabilities.observe-requests")
    );
    assert!(problems[0].message.contains("method, path, query"));
    let help = problems[0].help.as_deref().unwrap();
    let lines = "[grants.\"acme/a\"]\ncapabilities = [\"log\", \"observe-requests\"]";
    assert!(help.ends_with(lines), "{help}");
    assert_eq!(subscriptions_left_out(&found), []);
}

#[test]
fn an_optional_observe_requests_that_is_not_granted_leaves_out_the_events_of_requests() {
    let shop = handling(&[
        ("acme/a", observing("acme/a", Need::Optional)),
        ("acme/b", observing("acme/b", Need::Optional)),
    ]);
    let grants = [
        ("acme/a", vec![Capability::Log]),
        ("acme/b", vec![Capability::Log, Capability::ObserveRequests]),
    ];
    let grants = grants.map(|(id, capabilities)| Grants::new(extension(id), capabilities).unwrap());
    let policy = policy(&[("acme", &[1])])
        .with_grants(grants.to_vec())
        .unwrap();
    let found = load(&shop, &FakeSandbox::default(), &policy);
    assert_eq!(loaded(&found), ["acme/a", "acme/b"]);
    let subscriptions = subscriptions(&found);
    let of = |event| {
        subscriptions
            .handlers(event)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(EventName::RequestReceived), ["acme/b"]);
    assert_eq!(of(EventName::SystemStarted), ["acme/a", "acme/b"]);
    let left_out: Vec<_> = subscriptions_left_out(&found)
        .into_iter()
        .map(|left| (left.extension.to_string(), left.events))
        .collect();
    assert_eq!(
        left_out,
        [("acme/a".to_owned(), vec![EventName::RequestReceived])]
    );
}

fn theme(id: &str) -> Package {
    Package::theme(id, "1.0.0")
}

/// The names of the templates that each loaded extension keeps, by its id.
fn kept(
    shop: &Shop,
    found: &LoadedExtensions<Vec<u8>, FakeCompiled>,
) -> Vec<(String, Vec<String>)> {
    let loaded = found.loaded.iter();
    loaded
        .map(|one| {
            let names = one
                .templates
                .iter()
                .flat_map(|templates| shop.templates.names(templates));
            (
                one.id().to_string(),
                names.map(ToString::to_string).collect(),
            )
        })
        .collect()
}

/// specs/023-template-engine US2: compiled with the package check, and kept by the theme.
#[test]
fn a_loaded_theme_keeps_its_compiled_templates_and_a_plugin_has_none() {
    let shop = installed(&[
        ("acme/a", plugin("acme/a")),
        ("acme/plain", theme("acme/plain")),
    ]);
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let found = load_installed(
        &ports,
        Path::new(TOP),
        &granting(&[]),
        (Some(&extension("acme/plain")), &PluginOrder::default()),
    );
    assert_eq!(
        kept(&shop, &found),
        [
            ("acme/a".to_owned(), Vec::new()),
            ("acme/plain".to_owned(), vec!["post".to_owned()]),
        ]
    );
    assert!(found.loaded[0].templates.is_none());
    assert_eq!(
        found.clone().without_templates().fingerprint(),
        found.fingerprint()
    );
}

/// FR-014: a theme whose templates do not compile is refused like any other package.
#[test]
fn a_theme_whose_templates_do_not_compile_is_refused_and_the_others_load() {
    let mut shop = installed(&[
        ("acme/a", plugin("acme/a")),
        ("acme/plain", theme("acme/plain")),
    ]);
    let post = TemplateName::new("post").unwrap();
    shop.templates = FakeTemplates::default().finding(&post, ProblemCode::TemplateSyntax, 1, 9);
    let found = load(&shop, &FakeSandbox::default(), &granting(&[]));
    assert_eq!(loaded(&found), ["acme/a"]);
    assert_eq!(
        refused(&found),
        [("extensions/acme/plain", ProblemCode::TemplateSyntax)]
    );
    let problem = problems(&found)[0];
    assert_eq!(
        problem.position.map(|at| (at.line, at.column)),
        Some((1, 9))
    );
}

/// SC-007: a site without a theme compiles no template.
#[test]
fn a_site_without_a_theme_compiles_nothing() {
    let shop = installed(&[("acme/a", plugin("acme/a"))]);
    let found = load(&shop, &FakeSandbox::default(), &granting(&[]));
    assert_eq!(loaded(&found), ["acme/a"]);
    assert_eq!(shop.templates.compiled(), Vec::<Vec<TemplateName>>::new());
}

/// FR-015: the fingerprint of the files stands for the templates, so changed templates change it,
/// and the same files give it again.
#[test]
fn the_fingerprint_stands_for_the_templates() {
    let changed = theme("acme/plain").with("templates/post.html", b"<h2>{{ title }}</h2>");
    let fingerprint = |package: &Package| {
        let shop = installed(&[("acme/plain", package.clone())]);
        load(&shop, &FakeSandbox::default(), &granting(&[])).fingerprint()
    };
    assert_eq!(
        fingerprint(&theme("acme/plain")),
        fingerprint(&theme("acme/plain"))
    );
    assert_ne!(fingerprint(&theme("acme/plain")), fingerprint(&changed));
}

/// specs/025-theme-runtime FR-001, SC-010: a theme that does not show the site costs no more than its
/// check.
#[test]
fn only_the_theme_that_shows_the_site_is_prepared_tried_and_kept() {
    let mut shop = installed(&[
        ("acme/a", plugin("acme/a")),
        ("acme/other", theme("acme/other")),
        ("acme/plain", theme("acme/plain")),
    ]);
    shop.modules = shop
        .modules
        .shaping(&module("acme/other"), modules::answering_shape());
    let names = |packages: &[application::extensions::CheckedPackage]| -> Vec<String> {
        let packages = packages.iter();
        packages
            .map(|one| one.manifest().id().to_string())
            .collect()
    };
    let plain = extension("acme/plain");
    for (theme, there, kept) in [
        (None, &["acme/other", "acme/plain"][..], &["acme/a"][..]),
        (Some(&plain), &["acme/other"], &["acme/a", "acme/plain"]),
        // A plugin is none, and shows nothing.
        (
            Some(&extension("acme/a")),
            &["acme/other", "acme/plain"],
            &["acme/a"],
        ),
    ] {
        let sandbox = FakeSandbox::default();
        let ports = LoadPorts {
            check: shop.ports(),
            sandbox: &sandbox,
        };
        let found = load_installed(
            &ports,
            Path::new(TOP),
            &granting(&[]),
            (theme, &PluginOrder::default()),
        );
        assert_eq!(names(&found.installed), there);
        assert_eq!(loaded(&found.clone().without_templates()), kept);
        assert_eq!(names(&found.without_templates().installed), there);
        assert_eq!(sandbox.prepared().len(), kept.len());
        assert_eq!(sandbox.runs().len(), kept.len());
    }
}

/// specs/038-sitemaps-discovery FR-036.
#[test]
fn only_what_is_granted_says_what_crawlers_may_not_read() {
    let guide = Capability::GuideCrawlers;
    let stating = |id: &str, more: &str| {
        let package = plugin(id).manifest_with("\"^0.3\"", "\"^0.3.15\"");
        (package.requesting(guide, Need::Optional)).stating(more)
    };
    let rules = "[discovery]\ndisallow = [\"/cart/\"]\n";
    let shop = installed(&[
        ("acme/a", stating("acme/a", rules)),
        ("acme/b", stating("acme/b", rules)),
        ("acme/c", stating("acme/c", "")),
    ]);
    let granted = ["acme/a", "acme/c"].map(|id| Grants::new(extension(id), vec![guide]).unwrap());
    let policy = policy(&[("acme", &[1])]).with_grants(granted.to_vec());
    let found = load(&shop, &FakeSandbox::default(), &policy.unwrap());
    assert_eq!(loaded(&found), ["acme/a", "acme/b", "acme/c"]);
    let told = found.crawler_rules();
    let [(id, rules)] = told.as_slice() else {
        panic!("{told:?}");
    };
    assert_eq!(id.to_string(), "acme/a");
    let paths = rules.all().disallow().iter();
    assert_eq!(
        paths.map(CrawlerPath::as_str).collect::<Vec<_>>(),
        ["/cart/"]
    );
}
