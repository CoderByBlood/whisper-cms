//! Testing a theme: each address is answered as the server answers it (specs/025-theme-runtime US5,
//! FR-024, research R16).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{
    AuthorPorts, Invocation, TrialLoadPorts, TrialPorts, TrialReport, TrialSite, load_child_trial,
    load_trial, run_theme_trial, run_trial, theme_parts,
};
use application::serving::Answer;
use domain::configuration::BaseAddress;
use domain::content::{ContentKind, Written};
use domain::extension::trial::{
    Answered, Expectation, ExpectedAnswer, Get, GivenSettings, Inputs, Outcome, Sent, Step,
    StepResult, TestFile, Trial,
};
use domain::extension::{Capability, Ending, EventName, Health, Item, Manifest, Need};
use domain::feed::Identity;
use domain::policy::ExtensionId;
use domain::proposal::Decision;
use domain::template::{TemplateName, Value};
use testkit::fakes::{
    FakeConfigurationFiles, FakeExtensionStates, FakeIndex, FakeMarkup, FakeMetrics,
    FakeModuleReader, FakePackageFiles, FakeRenderedItems, FakeSandbox, FakeTemplates, proposing,
    written_proposal,
};
use testkit::packages::{Package, modules};

use crate::child_theme::CHILD;
use crate::history::published;
use crate::nth::Nth;
use crate::served::themes;
use crate::served::{BLOG, SOURCES, Served, ask, id};
use crate::support::packages::module;
use crate::themed::{PLAIN, now, post, says, site, site_at, theme_module, themed};

const FOLDER: &str = "/p";
/// The name of the module of a theme that also decides about the sitemap.
pub const FILTERING: &str = "acme/filtering";

fn files() -> [(&'static str, String); 3] {
    [
        ("content/posts/a.md", post("A", 2, "", "Hi\n")),
        ("content/pages/about.md", published("", "Us\n")),
        ("content/recipes/soup.md", post("Soup", 3, "", "Hot\n")),
    ]
}

fn example() -> Served {
    let files = files();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    site(&files)
}

/// The built theme with `routes`, subscribed to requests, with an asset.
fn package(routes: &[&str]) -> Package {
    Package::theme(PLAIN, "1.0.0")
        .routing(routes, &theme_module())
        .requesting(Capability::Log, Need::Optional)
        .with("templates/other.html", b"other")
        .with("templates/broken.html", b"broken")
}

/// A step that asks for `address`.
pub fn get(address: &str, expect: ExpectedAnswer) -> Step {
    Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Get(Get {
            address: address.to_owned(),
            headers: BTreeMap::from([("cookie".to_owned(), "theme=dark".to_owned())]),
            proposals: Vec::new(),
        }),
        expect: Expectation {
            answer: expect,
            ..Expectation::default()
        },
    }
}

/// `answers`, after a start that does nothing.
fn started(answers: impl IntoIterator<Item = Invocation>) -> Vec<Invocation> {
    let start = Invocation::ended(Ending::Completed);
    std::iter::once(start).chain(answers).collect()
}

fn plain(address: &str) -> Step {
    get(address, ExpectedAnswer::default())
}

/// What the theme in `package`, run by `sandbox`, does in the test with `steps` on `served`.
fn run(package: &Package, sandbox: &FakeSandbox, served: &Served, steps: Vec<Step>) -> TrialReport {
    let trial = |_: &Manifest| Trial {
        name: "t".to_owned(),
        moment: Some(now()),
        steps,
        ..Trial::default()
    };
    run_of((None, package), sandbox, served, trial)
}

/// `served` as the site of a test, with these `media`.
pub fn shown<'a>(
    served: &'a Served,
    media: &'a BTreeSet<String>,
) -> TrialSite<'a, FakeTemplates, Nth<FakeIndex>, FakeRenderedItems, FakeMarkup> {
    TrialSite {
        engine: &served.themes.engine,
        index: &served.index,
        site: &served.site,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        rendered: &served.rendered,
        markup: &served.markup,
        built_in: &SOURCES,
        media,
        icon: None,
        kept_out: false,
    }
}

/// What a theme does in the test that `trial` makes for what it is: `package`, or that `child` of it.
pub fn run_of(
    (child, package): (Option<&Package>, &Package),
    sandbox: &FakeSandbox,
    served: &Served,
    trial: impl FnOnce(&Manifest) -> Trial,
) -> TrialReport {
    let files = package.add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let own = Path::new("/c");
    let files = child
        .into_iter()
        .fold(files, |files, child| child.add_to(files, own));
    let shape = modules::answering_shape();
    let mut filtering = shape.clone();
    let handler = Item::Function("(i32, i32) -> ()".to_owned());
    filtering
        .exports
        .push(("whispercms_event".to_owned(), handler));
    let load = TrialLoadPorts {
        files: &files,
        documents: &FakeConfigurationFiles::default().with_flat_documents(),
        modules: &FakeModuleReader::default()
            .shaping(&theme_module(), shape)
            .shaping(&module(FILTERING), filtering),
        sandbox,
        templates: &served.themes.engine,
    };
    let loaded = if child.is_some() {
        let reading = AuthorPorts {
            files: load.files,
            documents: load.documents,
            modules: load.modules,
            templates: load.templates,
        };
        let parent = theme_parts(&reading, Path::new(FOLDER)).unwrap();
        load_child_trial(&load, own, &parent).unwrap()
    } else {
        load_trial(&load, Path::new(FOLDER)).unwrap()
    };
    let ports = TrialPorts {
        sandbox,
        states: FakeExtensionStates::default,
        metrics: &FakeMetrics::default(),
        proposing: &proposing(TestFile::BASE, Some(loaded.manifest().accepts.clone())).unwrap(),
    };
    let media = ["media/logo.png".to_owned()].into();
    let site = shown(served, &media);
    let tests = vec![trial(loaded.manifest())];
    let file = TestFile {
        site: Some("s".to_owned()),
        tests,
    };
    run_theme_trial(&ports, &loaded, &site, &file).remove(0)
}

fn results(report: &TrialReport) -> Vec<&StepResult> {
    let asked = report.steps.iter().filter(|step| step.sent.is_some());
    asked.map(|step| &step.result).collect()
}

fn outcomes(report: &TrialReport) -> Vec<Outcome> {
    results(report)
        .iter()
        .map(|result| result.outcome)
        .collect()
}

const PAGE: &str = r#"{"template":"post","context":{"title":{"$value":"found.item.title"}},
    "headers":[["Cache-Control","max-age=60"],["Content-Security-Policy","img-src 'self'"]]}"#;

#[test]
fn an_address_has_the_page_that_visitors_get() {
    let routes = ["GET post", "GET fallback"];
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says(PAGE)]));
    let expected = ExpectedAnswer {
        route: Some("post".to_owned()),
        status: Some(200),
        template: Some("post".to_owned()),
        theme: Some(PLAIN.to_owned()),
        tried: Some(vec!["post".to_owned()]),
        context: [("title".to_owned(), Value::text("A"))].into(),
        page: vec!["{{ title }}".to_owned()],
        ..ExpectedAnswer::default()
    };
    let step = get("/2026/01/02/a/?x=1", expected);
    let report = run(&package(&routes), &sandbox, &example(), vec![step]);
    assert!(report.passed(), "{report:?}");
    let answer = results(&report)[0].answer.clone().unwrap();
    let policy = "base-uri 'none'; object-src 'none'; frame-ancestors 'self', img-src 'self'";
    let headers = [
        ("cache-control", "max-age=60"),
        ("content-security-policy", policy),
        ("content-type", "text/html; charset=utf-8"),
    ];
    assert_eq!(
        answer.headers,
        headers
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into()
    );
    let sandbox = FakeSandbox::default().running(&theme_module(), [says(PAGE)]);
    let served = themed(example(), &routes, sandbox);
    let Ok(Answer::Page(page)) = ask(&served, "/2026/01/02/a/", now()) else {
        panic!("the server has a page");
    };
    assert_eq!(answer.page, Some(page.html));
}

#[test]
fn a_redirect_of_the_theme_has_its_target_and_status() {
    let redirects = [
        says(r#"{"redirect":"/about/"}"#),
        says(r#"{"redirect":"/about/","permanent":true}"#),
    ];
    let sandbox = FakeSandbox::default().running(&theme_module(), started(redirects));
    let steps = vec![plain("/nothing/"), plain("/nothing/")];
    let report = run(&package(&["GET fallback"]), &sandbox, &example(), steps);
    let moved = |status| {
        Some(Answered {
            route: "fallback".to_owned(),
            status,
            headers: BTreeMap::new(),
            template: None,
            theme: None,
            tried: Vec::new(),
            page: None,
            redirect: Some("/about/".to_owned()),
            built_in: false,
            entries: None,
        })
    };
    let answers: Vec<_> = results(&report)
        .iter()
        .map(|one| one.answer.clone())
        .collect();
    assert_eq!(answers, [moved(302), moved(301)]);
}

#[test]
fn what_the_host_answers_itself_does_not_call_the_theme() {
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says(PAGE)]));
    let steps = [
        // Another way to write an address, a former one, a file of the site, one of the theme, and no
        // path at all.
        "/about",
        "/ask/one",
        "/media/logo.png",
        "/assets/css/site.css",
        "/%zz/",
    ];
    let steps: Vec<Step> = steps.map(plain).into();
    let report = run(
        &package(&["GET /ask/{what}/", "GET fallback"]),
        &sandbox,
        &example(),
        steps,
    );
    assert_eq!(outcomes(&report), [Outcome::NotCalled; 5]);
    // Only the start ran.
    assert_eq!(sandbox.runs().len(), 1);
    let served = {
        let files = files();
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, text)| (*path, text.as_str()))
            .collect();
        site_at(BLOG, &files)
    };
    let report = run(
        &package(&["GET fallback"]),
        &sandbox,
        &served,
        vec![plain("/about/"), plain("/blog/about/")],
    );
    assert_eq!(outcomes(&report)[0], Outcome::NotCalled);
    assert_ne!(outcomes(&report)[1], Outcome::NotCalled);
}

#[test]
fn an_address_of_the_themes_own_is_answered() {
    let json = r#"{"template":"other"}"#;
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says(json)]));
    let report = run(
        &package(&["GET /ask/{what}/", "GET fallback"]),
        &sandbox,
        &example(),
        vec![plain("/ask/one/")],
    );
    let answer = results(&report)[0].answer.clone().unwrap();
    assert_eq!(answer.route, "/ask/{what}/");
}

#[test]
fn a_failure_is_told_and_never_a_built_in_page() {
    let results_of = |invocations: Vec<Invocation>, steps: usize| {
        let sandbox = FakeSandbox::default().running(&theme_module(), started(invocations));
        let steps = vec![plain("/about/"); steps];
        run(&package(&["GET fallback"]), &sandbox, &example(), steps)
    };
    let report = results_of(vec![says("{}")], 1);
    let bad = results(&report)[0];
    assert_eq!((bad.outcome, &bad.answer), (Outcome::BadAnswer, &None));
    assert!(bad.fault.is_some());
    let boom = Ending::Fault {
        reason: "boom".to_owned(),
    };
    let faults = Health::FAILURES;
    let report = results_of(vec![Invocation::ended(boom); faults], faults + 1);
    let found = outcomes(&report);
    assert_eq!(found[..faults], vec![Outcome::Fault; faults]);
    assert_eq!(found[faults], Outcome::Quarantined);
}

#[test]
fn a_site_that_cannot_be_read_is_told() {
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says(PAGE)]));
    let mut served = example();
    served.index = crate::themed::damaged(&files(), "a");
    let report = run(
        &package(&["GET fallback"]),
        &sandbox,
        &served,
        // Neither what is at an address, nor what a listing shows.
        vec![plain("/2026/01/02/a/"), plain("/")],
    );
    for found in results(&report) {
        assert_eq!(found.outcome, Outcome::Fault);
        let reason = found.fault.clone().unwrap();
        assert!(reason.starts_with("the site cannot be read: "), "{reason}");
    }
}

/// The search page of a test is that of a server: with its results, and without a page that is not there.
#[test]
fn a_search_is_made_as_for_a_visitor() {
    let found = r#"{"template":"post","context":{"title":{"$value":"found.kind"}}}"#;
    let made = |served: &Served, address: &str| {
        let sandbox = FakeSandbox::default().running(&theme_module(), started([says(found)]));
        let package = package(&["GET search", "GET not-found", "GET fallback"]);
        let report = run(&package, &sandbox, served, vec![plain(address)]);
        results(&report)[0].clone()
    };
    let served = example();
    for (address, route) in [
        ("/search/?q=a", "search"),
        ("/search/", "search"),
        ("/search/page/9/?q=a", "not-found"),
    ] {
        let answer = made(&served, address).answer;
        assert_eq!(answer.unwrap().route, route, "{address}");
    }
    // What is at the address is read first, and then the search.
    let mut served = example();
    served.index.left = 1.into();
    let fault = made(&served, "/search/?q=a").fault.unwrap();
    assert!(fault.starts_with("the site cannot be read: "), "{fault}");
}

/// A feed of a test is that of a server: the theme's, with the pages of its entries, or the built-in one where
/// the theme has no route for it. It is never the built-in one because the theme fails (specs/031-feeds
/// contracts/test-file.md).
#[test]
fn a_feed_is_made_as_for_a_reader() {
    let base = BaseAddress::parse(TestFile::BASE).unwrap();
    let of = Identity::of_item(&base, &id(ContentKind::Post, "a"));
    let feed = |identity: &str| {
        format!(
            "<rss version=\"2.0\"><channel><title>T</title><link>https://example.com/</link>\
             <description>D</description><item><title>E</title>\
             <guid isPermaLink=\"false\">{identity}</guid></item></channel></rss>"
        )
    };
    let made = |identity: &str, address: &str| {
        let mut served = example();
        let name = TemplateName::new("feed.xml").unwrap();
        themes(&mut served).engine = FakeTemplates::default().rendering(&name, &feed(identity));
        let answer = says(r#"{"template":"feed.xml"}"#);
        let sandbox = FakeSandbox::default().running(&theme_module(), started([answer]));
        let package = package(&["GET feed:rss", "GET fallback"])
            .manifest_with("\"^0.3\"", "\"^0.3.8\"")
            .with("templates/feed.xml", b"feed");
        let report = run(&package, &sandbox, &served, vec![plain(address)]);
        results(&report)[0].clone()
    };
    let own = made(of.as_str(), "/feed/");
    assert_eq!(own.outcome, Outcome::Completed, "{own:?}");
    let answer = own.answer.unwrap();
    assert_eq!(
        (answer.route.as_str(), answer.built_in),
        ("feed:rss", false)
    );
    assert_eq!(answer.entries, Some(vec!["/2026/01/02/a/".to_owned()]));
    assert_eq!(
        answer.headers["content-type"],
        "application/rss+xml; charset=utf-8"
    );

    let atom = made(of.as_str(), "/feed/atom/");
    assert_eq!((atom.outcome, atom.fault), (Outcome::NotCalled, None));
    let answer = atom.answer.unwrap();
    assert_eq!((answer.route.as_str(), answer.built_in), ("", true));
    assert_eq!((answer.status, answer.template), (200, None));
    assert_eq!(answer.page.as_deref(), Some("built-in atom"));
    assert_eq!(answer.entries, Some(vec!["/2026/01/02/a/".to_owned()]));

    let bad = made("urn:uuid:1", "/feed/");
    assert_eq!((bad.outcome, bad.answer), (Outcome::BadAnswer, None));
    let reason = bad.fault.unwrap();
    assert!(
        reason.contains("the feed breaks a rule at line 1, column "),
        "{reason}"
    );
}

#[test]
fn events_are_sent_to_a_theme_as_to_a_plugin_and_addresses_need_a_site() {
    let sandbox = FakeSandbox::default();
    let send = Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Event(Inputs::defaults(EventName::RequestReceived)),
        expect: Expectation::default(),
    };
    let served = example();
    let theme = package(&["GET fallback"]);
    let report = run(&theme, &sandbox, &served, vec![send.clone()]);
    assert_eq!(outcomes(&report), [Outcome::NotSubscribed]);
    let files = theme.add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let shape = modules::answering_shape();
    let load = TrialLoadPorts {
        files: &files,
        documents: &FakeConfigurationFiles::default().with_flat_documents(),
        modules: &FakeModuleReader::default().shaping(&theme_module(), shape),
        sandbox: &sandbox,
        templates: &FakeTemplates::default(),
    };
    let loaded = load_trial(&load, Path::new(FOLDER)).unwrap();
    let ports = TrialPorts {
        sandbox: &sandbox,
        states: FakeExtensionStates::default,
        metrics: &FakeMetrics::default(),
        proposing: &proposing(TestFile::BASE, None).unwrap(),
    };
    let file = TestFile {
        site: None,
        tests: vec![Trial {
            steps: vec![plain("/")],
            ..Trial::default()
        }],
    };
    let report = run_trial(&ports, &FakeMarkup, &loaded, &file).remove(0);
    assert_eq!(outcomes(&report), [Outcome::NotCalled]);
}

/// The step for `address` with `proposals`, each of a plugin of its own.
fn proposing_at(address: &str, proposals: &[&str]) -> Step {
    let from = |at: usize| ExtensionId::parse(&format!("acme/p{at}")).unwrap();
    let read = |json: &str| written_proposal(json, address).unwrap();
    let proposals = proposals.iter().enumerate();
    Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Get(Get {
            address: address.to_owned(),
            proposals: proposals.map(|(at, json)| (from(at), read(json))).collect(),
            ..Get::default()
        }),
        expect: Expectation::default(),
    }
}

/// What the theme makes of the request for `address` with `proposals`: `says` is what it answers.
fn made(package: &Package, says: Invocation, step: Step) -> (StepResult, usize) {
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says]));
    let report = run(package, &sandbox, &example(), vec![step]);
    // Without the start.
    let first = results(&report).first().copied().cloned().unwrap();
    (first, sandbox.runs().len() - 1)
}

const HR: &str = r#"{"insert":"body-end","html":"<hr>"}"#;
const NOINDEX: &str = r#"{"header":["x-robots-tag","noindex"]}"#;

/// specs/026-plugin-response-proposals/contracts/test-file.md.
#[test]
fn what_plugins_propose_is_judged_and_applied_as_for_a_visitor() {
    let theme = package(&["GET fallback"]).with(
        "templates/page.html",
        b"<html><head></head><body></body></html>",
    );
    let page = r#"{"template":"page"}"#;
    let elsewhere = r#"{"insert":"body-end","html":"<i>x</i>","when":{"kinds":["post"]}}"#;
    let step = proposing_at("/about/", &[HR, NOINDEX, NOINDEX, elsewhere]);
    let (result, called) = made(&theme, says(page), step);
    assert_eq!(called, 1);
    assert_eq!(
        result.decisions,
        [
            Decision::Applied,
            Decision::Applied,
            Decision::Conflict,
            Decision::NotHere
        ]
    );
    let answer = result.answer.unwrap();
    let html = answer.page.unwrap();
    assert!(html.contains("<hr></body>"), "{html}");
    assert_eq!(answer.headers["x-robots-tag"], "noindex");

    let gone = proposing_at("/about/", &[r#"{"status":410}"#, r#"{"redirect":"/new/"}"#]);
    let (result, _) = made(&theme, says(page), gone);
    assert_eq!(result.decisions, [Decision::Applied, Decision::Conflict]);
    assert_eq!(result.answer.unwrap().status, 410);

    // Of a feed, only the status is sent, without asking the theme for a page.
    let gone = proposing_at("/feed/", &[r#"{"status":410}"#]);
    let (result, called) = made(&theme, says(page), gone);
    assert_eq!((result.outcome, called), (Outcome::NotCalled, 0));
    assert_eq!(result.decisions, [Decision::Applied]);
    let answer = result.answer.unwrap();
    assert_eq!((answer.status, answer.redirect), (410, None));
}

#[test]
fn a_redirect_that_a_plugin_proposes_goes_before_the_theme() {
    let theme = package(&["GET fallback"]);
    for (json, status) in [
        (r#"{"redirect":"/new/"}"#, 302),
        (r#"{"redirect":"/new/","permanent":true}"#, 301),
    ] {
        let step = proposing_at("/about/", &[json, HR]);
        let (result, called) = made(&theme, says(r#"{"template":"page"}"#), step);
        assert_eq!((result.outcome, called), (Outcome::NotCalled, 0));
        assert_eq!(result.decisions, [Decision::Applied, Decision::NoTheme]);
        let answer = result.answer.unwrap();
        assert_eq!((answer.status, answer.route.as_str()), (status, ""));
        assert_eq!(answer.redirect.as_deref(), Some("/new/"));
    }
}

#[test]
fn nothing_applies_where_the_theme_makes_no_page() {
    let theme = package(&["GET fallback"]);
    let gone = r#"{"status":410}"#;
    let decided = |says: Invocation, address: &str| {
        let (result, _) = made(&theme, says, proposing_at(address, &[gone, HR]));
        result.decisions
    };
    // A redirect of the theme's own, an answer that cannot be used, and a file of the site.
    let moved = says(r#"{"redirect":"/new/"}"#);
    let none = [Decision::NoTheme; 2];
    assert_eq!(decided(moved, "/about/"), [Decision::Conflict, none[1]]);
    assert_eq!(decided(says("{}"), "/about/"), none);
    assert_eq!(decided(says("{}"), "/media/logo.png"), none);
}

/// A test with `steps` whose settings are `given`, texts, on a site that grants `grants`.
fn with_settings<'a>(
    steps: &'a [Step],
    given: &'a [(&'a str, &'a str)],
    grants: Option<&'a [Capability]>,
) -> impl FnOnce(&Manifest) -> Trial + 'a {
    let given = given
        .iter()
        .map(|(name, value)| (*name, Written::Text(value)));
    let given: Vec<_> = given.collect();
    move |manifest| Trial {
        name: "t".to_owned(),
        moment: Some(now()),
        settings: GivenSettings {
            values: manifest.settings.read(&given).0,
            refused: Vec::new(),
        },
        grants: grants.map(|all| all.iter().copied().collect()),
        steps: steps.to_vec(),
        ..Trial::default()
    }
}

/// specs/033-child-themes FR-031: the tests of a child run with its parent.
#[test]
fn a_child_is_tested_with_its_parent() {
    let child = |more: &str| {
        Package::child(CHILD, "0.1.0", (PLAIN, "^1"))
            .stating(more)
            .with("templates/post.html", b"mine")
    };
    let text = |more: &str| format!("type = \"text\"\n{more}");
    let read = "[capabilities.read-settings]\nneed = \"optional\"\n";
    let accent = format!("[settings.accent]\n{}{read}", text("default = \"red\"\n"));
    let parent = package(&["GET post", "GET page", "GET fallback"]).stating(&accent);
    let motto = format!(
        "[defaults]\naccent = \"blue\"\n[settings.motto]\n{}{read}",
        text("default = \"Ahoy\"\n")
    );
    let other = says(r#"{"template":"other","context":{}}"#);
    let expects = |template: &str, theme: &str| ExpectedAnswer {
        template: Some(template.to_owned()),
        theme: Some(theme.to_owned()),
        ..ExpectedAnswer::default()
    };
    let steps = vec![
        get("/2026/01/02/a/", expects("post", CHILD)),
        get("/about/", expects("other", PLAIN)),
    ];
    let told = |served: &Served| {
        let rendered = served.themes.engine.rendered();
        let (_, context) = rendered.first().unwrap();
        let Value::Fields(fields) = context else {
            panic!("{context:?}")
        };
        fields.get("settings").cloned()
    };
    let settings = |accent: &str, motto: &str| {
        Some(Value::fields([
            ("accent", Value::text(accent)),
            ("motto", Value::text(motto)),
        ]))
    };
    for (given, grants, seen) in [
        (&[][..], None, settings("blue", "Ahoy")),
        (
            &[("accent", "green"), ("motto", "Hi")][..],
            None,
            settings("green", "Hi"),
        ),
        (&[][..], Some(&[][..]), None),
    ] {
        let served = example();
        let answers = started([says(PAGE), other.clone()]);
        let sandbox = FakeSandbox::default().running(&theme_module(), answers);
        let child = child(&motto);
        let trial = with_settings(&steps, given, grants);
        let report = run_of((Some(&child), &parent), &sandbox, &served, trial);
        assert!(report.passed(), "{report:?}");
        assert_eq!(told(&served), seen);
    }
    // One without settings of its own, over a parent that has none.
    let served = example();
    let sandbox = FakeSandbox::default().running(&theme_module(), started([says(PAGE)]));
    let bare = package(&["GET post", "GET fallback"]);
    let trial = with_settings(&steps[..1], &[], None);
    let report = run_of((Some(&child("")), &bare), &sandbox, &served, trial);
    assert!(report.passed(), "{report:?}");
}

/// Nothing is tested of a child that cannot be shown.
#[test]
fn a_child_that_does_not_fit_has_no_tests() {
    let child = Package::child(CHILD, "0.1.0", (PLAIN, "^1"));
    let parent = package(&["GET post", "GET fallback"]);
    let sandbox = FakeSandbox::default();
    let load = |child: &Package, stays: bool| {
        let (own, theirs) = (Path::new("/c"), Path::new(FOLDER));
        let files = parent.add_to(FakePackageFiles::default(), theirs);
        let files = child.add_to(files, own);
        let shape = modules::answering_shape();
        let ports = TrialLoadPorts {
            files: &files,
            documents: &FakeConfigurationFiles::default().with_flat_documents(),
            modules: &FakeModuleReader::default().shaping(&theme_module(), shape),
            sandbox: &sandbox,
            templates: &FakeTemplates::default(),
        };
        let reading = AuthorPorts {
            files: ports.files,
            documents: ports.documents,
            modules: ports.modules,
            templates: ports.templates,
        };
        let parent = theme_parts(&reading, theirs).unwrap();
        // What is there of the parent once it was read.
        let left = child.add_to(FakePackageFiles::default(), own);
        let left = if stays { &files } else { &left };
        let ports = TrialLoadPorts {
            files: left,
            ..ports
        };
        let loaded = load_child_trial(&ports, own, &parent);
        loaded.map(|_| ()).map_err(|error| error.code())
    };
    assert_eq!(load(&child, true), Ok(()));
    let broken = child.clone().with("assets/a.none", b"");
    assert_eq!(load(&broken, true), Err(ProblemCode::AssetType));
    let unfit = child.clone().stating("[defaults]\nnone = 1\n");
    assert_eq!(load(&unfit, true), Err(ProblemCode::UnknownSetting));
    assert_eq!(load(&child, false), Err(ProblemCode::NotFound));
}

/// specs/038-sitemaps-discovery contracts/sdk.md.
#[test]
fn a_test_can_keep_search_engines_out() {
    for (kept_out, rule) in [
        (false, "max-image-preview:large"),
        (true, "noindex, nofollow"),
    ] {
        let sandbox = FakeSandbox::default().running(&theme_module(), started([says(PAGE)]));
        let expected = ExpectedAnswer {
            context: [("discovery.robots".to_owned(), Value::text(rule))].into(),
            ..ExpectedAnswer::default()
        };
        let steps = vec![get("/2026/01/02/a/", expected)];
        let trial = |_: &Manifest| Trial {
            moment: Some(now()),
            kept_out,
            steps,
            ..Trial::default()
        };
        let theme = package(&["GET post", "GET fallback"]);
        let report = run_of((None, &theme), &sandbox, &example(), trial);
        assert!(report.passed(), "{report:?}");
    }
}

/// What only the child has is there in its tests: its templates, and its assets for the code of its parent.
#[test]
fn a_test_has_the_templates_and_the_assets_of_a_child() {
    let child = Package::child(CHILD, "0.1.0", (PLAIN, "^1"))
        .with("templates/own.html", b"own")
        .with("assets/own.css", b"own");
    let parent = package(&["GET fallback"]).with("assets/theirs.css", b"theirs");
    let served = example();
    let answers = started([says(r#"{"template":"own","context":{}}"#)]);
    let sandbox = FakeSandbox::default()
        .running(&theme_module(), answers)
        .placing(&theme_module(), &["own.css", "theirs.css"]);
    let expects = ExpectedAnswer {
        template: Some("own".to_owned()),
        theme: Some(CHILD.to_owned()),
        ..ExpectedAnswer::default()
    };
    let steps = [get("/about/", expects)];
    let trial = with_settings(&steps, &[], None);
    let report = run_of((Some(&child), &parent), &sandbox, &served, trial);
    assert!(report.passed(), "{report:?}");
    let placed = sandbox.placed();
    // At the start there are none.
    let there: Vec<_> = placed.iter().map(Option::is_some).collect();
    assert_eq!(there, [false, false, true, true], "{placed:?}");
}
