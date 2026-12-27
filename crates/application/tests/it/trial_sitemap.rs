//! Testing what a theme or a plugin decides about a sitemap (specs/038-sitemaps-discovery contracts/sdk.md, *Test
//! files*).

use std::sync::atomic::Ordering;

use application::extensions::{Invocation, LineLevel, LogLine, StepReport, TrialReport};
use domain::discovery::NotAdded;
use domain::extension::trial::{
    Expectation, ExpectedAnswer, Outcome, Sent, SitemapChanges, Step, StepResult, Trial,
};
use domain::extension::{Capability, Ending, Health, Need};
use testkit::fakes::FakeSandbox;
use testkit::packages::Package;

use crate::extension_trial::Bench;
use crate::history::published;
use crate::served::Served;
use crate::support::packages::module;
use crate::theme_trial::{FILTERING, run_of};
use crate::themed::{PLAIN, now, post, says, site_at};

/// A site at `base`.
fn site(base: &str) -> Served {
    let files = [
        ("content/posts/a.md", post("A", 2, "", "Hi\n")),
        (
            "content/posts/later.md",
            post("Later", 3, "", "Hot\n").replace("2026-01-03", "2999-01-03"),
        ),
        ("content/pages/about.md", published("", "Us\n")),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    site_at(base, &files)
}

fn example() -> Served {
    site("https://example.com/")
}

const EVENTS: [&str; 2] = ["sitemap.entries", "sitemap.additions"];

fn plugin(events: &[&str]) -> Package {
    Package::plugin("acme/seo", "1.0.0")
        .subscribing(events)
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::GuideCrawlers, Need::Optional)
        .requesting(Capability::ReadContent, Need::Required)
        .requesting(Capability::ServeEndpoints, Need::Required)
        .stating("[endpoints.shop]\nmethod = \"GET\"\npath = \"shop\"\n")
        .with("module.wasm", &module("reader"))
}

fn trial() -> Trial {
    Trial {
        name: "t".to_owned(),
        moment: Some(now()),
        steps: vec![Step {
            shows: None,
            sent: Sent::Sitemap,
            services: Vec::new(),
            expect: Expectation::default(),
        }],
        ..Trial::default()
    }
}

/// `answers` of a module, after a start that does nothing.
fn started(answers: impl IntoIterator<Item = Invocation>) -> Vec<Invocation> {
    let start = Invocation::ended(Ending::Completed);
    std::iter::once(start).chain(answers).collect()
}

/// What `package` decides about the sitemap of `served` when its handlers give `answers`.
fn decided(package: &Package, served: &Served, answers: Vec<Invocation>) -> StepResult {
    let sandbox = FakeSandbox::default().running(&module("reader"), started(answers));
    let mut reports = Bench::new(package, sandbox).run_on(served, vec![trial()]);
    reports.remove(0).steps.remove(0).result
}

fn changes(adds: &[&str], leaves_out: &[&str], not_added: &[(&str, NotAdded)]) -> SitemapChanges {
    let addresses = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect();
    let not_added = not_added.iter();
    SitemapChanges {
        adds: addresses(adds),
        leaves_out: addresses(leaves_out),
        not_added: not_added
            .map(|(one, why)| ((*one).to_owned(), *why))
            .collect(),
    }
}

const SHOP: &str = "/_whisper/plugins/acme/seo/shop";

/// A handler that ends so after it wrote `text`.
fn writing(answer: Invocation, text: &str) -> Invocation {
    let line = LogLine {
        level: LineLevel::Info,
        text: text.to_owned(),
    };
    Invocation {
        lines: vec![line],
        work: 7,
        ..answer
    }
}

#[test]
fn a_plugin_is_asked_as_a_server_asks_it() {
    let add = format!(
        r#"{{"add":[{{"address":"{SHOP}"}},{{"address":"/no/"}},{{"address":"/2026/01/02/a/"}}]}}"#
    );
    // The front page, the page, the post, the author, and what it added.
    let answers = vec![
        writing(says(&add), "adds"),
        writing(says(r#"{"leave_out":[0,1,3]}"#), "leaves out"),
    ];
    let result = decided(&plugin(&EVENTS), &example(), answers);
    assert_eq!(result.outcome, Outcome::Completed, "{result:?}");
    let texts: Vec<_> = result.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!((texts, result.work), (vec!["adds", "leaves out"], 14));
    let changes = result.sitemap.unwrap();
    assert_eq!(changes.adds.into_iter().collect::<Vec<_>>(), [SHOP]);
    // Whatever anyone says, a site has a front page.
    assert_eq!(changes.leaves_out.len(), 2, "{:?}", changes.leaves_out);
    let refused = [
        ("/no/".to_owned(), NotAdded::Nothing),
        ("/2026/01/02/a/".to_owned(), NotAdded::Own),
    ];
    assert_eq!(changes.not_added, refused);
}

/// Endpoints are at the top of the host, and a sitemap has only what is below the address of its site.
#[test]
fn a_site_in_a_folder_has_no_endpoints_in_its_sitemap() {
    let add = says(&format!(r#"{{"add":[{{"address":"{SHOP}"}}]}}"#));
    let served = site("https://example.com/blog/");
    let result = decided(&plugin(&EVENTS[1..]), &served, vec![add]);
    let expected = changes(&[], &[], &[(SHOP, NotAdded::NoAddress)]);
    assert_eq!(result.sitemap, Some(expected));
}

#[test]
fn a_plugin_finds_the_entries_it_is_asked_about() {
    let lookups = [
        r#"{"shown":{"entry":1},"text":true}"#,
        r#"{"item":"/2999/01/03/later/"}"#,
    ];
    let sandbox = FakeSandbox::default().asking(&module("reader"), &lookups);
    let bench = Bench::new(&plugin(&EVENTS[..1]), sandbox);
    let reports = bench.run_on(&example(), vec![trial()]);
    assert_eq!(reports[0].steps[0].result.outcome, Outcome::Completed);
    let replies: Vec<_> = bench.sandbox.replies().into_iter().flatten().collect();
    assert!(replies[0].contains(r#""text":"#), "{replies:?}");
    assert_eq!(replies[1], "null");
}

#[test]
fn a_plugin_that_fails_changes_nothing() {
    let adds = says(&format!(r#"{{"add":[{{"address":"{SHOP}"}}]}}"#));
    let fault = Invocation::ended(Ending::Fault {
        reason: "boom".to_owned(),
    });
    let result = decided(&plugin(&EVENTS), &example(), vec![adds.clone(), fault]);
    assert_eq!(
        (result.outcome, result.fault.as_deref()),
        (Outcome::Fault, Some("boom"))
    );
    assert_eq!(result.sitemap, Some(changes(&[], &[], &[])));
    // As any answer that a server does not take.
    let wrong = decided(&plugin(&EVENTS), &example(), vec![adds.clone(), adds]);
    assert_eq!(wrong.outcome, Outcome::BadAnswer);
    assert!(
        wrong
            .fault
            .unwrap()
            .contains("a field that it may not have")
    );
}

/// As a server, a test asks about fewer when a question was too much.
#[test]
fn a_plugin_for_which_it_is_too_much_is_asked_about_fewer() {
    let too_much = || Invocation::ended(Ending::OutOfWork);
    let answers = |last: Vec<Invocation>| [vec![too_much()], last].concat();
    let done = says(r#"{"leave_out":[]}"#);
    let plugin = plugin(&EVENTS[..1]);
    let result = decided(&plugin, &example(), answers(vec![done; 4]));
    assert_eq!(result.outcome, Outcome::Completed, "{result:?}");
    // The first of its entries is too much by itself.
    let result = decided(&plugin, &example(), answers(vec![too_much()]));
    assert_eq!(result.outcome, Outcome::OutOfWork);
    assert_eq!(result.sitemap, Some(changes(&[], &[], &[])));
}

#[test]
fn who_cannot_decide_is_not_asked() {
    let not_asked = |package: &Package, trial: Trial| {
        let bench = Bench::new(package, FakeSandbox::default());
        let result = bench
            .run_on(&example(), vec![trial])
            .remove(0)
            .steps
            .remove(0)
            .result;
        assert_eq!(result.sitemap, None);
        result.outcome
    };
    let deaf = plugin(&["system.started"]);
    assert_eq!(not_asked(&deaf, trial()), Outcome::NotSubscribed);
    let grants = [Capability::ReadContent, Capability::ServeEndpoints];
    let without = Trial {
        grants: Some(grants.into()),
        ..trial()
    };
    assert_eq!(not_asked(&plugin(&EVENTS), without), Outcome::NotSubscribed);
    // Without a site there is no sitemap.
    let bench = Bench::new(&plugin(&EVENTS), FakeSandbox::default());
    let result = &bench.run(vec![trial()])[0].steps[0].result;
    assert_eq!(result.outcome, Outcome::NotCalled);
}

#[test]
fn a_theme_adds_the_pages_of_its_routes() {
    let theme = Package::theme(PLAIN, "1.0.0")
        .subscribing(&EVENTS)
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::GuideCrawlers, Need::Required)
        .routing(&["GET fallback", "GET /shop/"], &module(FILTERING));
    let add =
        r#"{"add":[{"address":"/blog/shop/"},{"address":"/blog/other/"},{"address":"/shop/"}]}"#;
    let answers = started([says(add), says(r#"{"leave_out":[]}"#)]);
    let sandbox = FakeSandbox::default().running(&module(FILTERING), answers);
    let report = run_of(
        (None, &theme),
        &sandbox,
        &site("https://example.com/blog/"),
        |_| trial(),
    );
    let steps = report.steps.iter().filter(|step| step.sent.is_some());
    let result = steps.map(|step| &step.result).next().unwrap();
    let refused = [
        ("/blog/other/", NotAdded::Nothing),
        ("/shop/", NotAdded::NoAddress),
    ];
    let expected = changes(&["/blog/shop/"], &[], &refused);
    assert_eq!(result.sitemap, Some(expected), "{result:?}");
}

#[test]
fn a_site_that_cannot_be_read_is_told() {
    let served = example();
    let mut failed = 0;
    for reads in 0..1_000 {
        served.index.left.store(reads, Ordering::Relaxed);
        let answers = vec![says(r#"{"add":[]}"#), says(r#"{"leave_out":[]}"#)];
        let result = decided(&plugin(&EVENTS), &served, answers);
        if result.outcome == Outcome::Completed {
            break;
        }
        assert_eq!(result.outcome, Outcome::Fault);
        let reason = result.fault.unwrap();
        assert!(reason.starts_with("the site cannot be read: "), "{reason}");
        failed += 1;
    }
    assert!((1..1_000).contains(&failed), "{failed}");
}

/// The results of the steps `steps`, when each answer of the plugin is a fault.
fn failing(steps: Vec<Step>) -> Vec<StepReport> {
    let fault = Invocation::ended(Ending::Fault {
        reason: "boom".to_owned(),
    });
    let sandbox = FakeSandbox::default().running(&module("reader"), started([fault]));
    let bench = Bench::new(&plugin(&EVENTS[..1]), sandbox);
    let trial = Trial { steps, ..trial() };
    bench.run_on(&example(), vec![trial]).remove(0).steps
}

#[test]
fn a_plugin_in_quarantine_is_not_asked() {
    let step = trial().steps.remove(0);
    let steps = failing(vec![step; Health::FAILURES + 1]);
    let outcomes: Vec<_> = steps.iter().map(|step| step.result.outcome).collect();
    let (last, before) = outcomes.split_last().unwrap();
    assert_eq!(*last, Outcome::Quarantined);
    assert_eq!(before, [Outcome::Fault; Health::FAILURES]);
}

#[test]
fn a_step_of_a_page_that_is_not_there_or_that_only_a_theme_answers_calls_nobody() {
    let mut hidden = trial().steps.remove(0);
    hidden.shows = Some("/no/".to_owned());
    let page = crate::theme_trial::get("/about/", ExpectedAnswer::default());
    let steps = failing(vec![hidden, page]);
    assert_eq!(
        steps[0].differences[0].expected,
        "an item that visitors find"
    );
    assert_eq!(steps[0].result.outcome, Outcome::Fault);
    assert_eq!(steps[1].result.outcome, Outcome::NotCalled);
}

/// Steps for a page, the sitemap, and robots.txt.
fn of_a_site() -> Trial {
    let robots = Step {
        sent: Sent::Robots,
        ..trial().steps.remove(0)
    };
    let mut asked = trial();
    let page = crate::theme_trial::get("/about/", ExpectedAnswer::default());
    asked.steps.extend([robots, page]);
    asked
}

/// What came of the sitemap, robots.txt, and a page.
fn came(report: &TrialReport) -> (Vec<Outcome>, Vec<String>) {
    let results = report.steps.iter().filter(|step| step.sent.is_some());
    let results: Vec<_> = results.map(|step| &step.result).collect();
    let outcomes = results.iter().map(|result| result.outcome).collect();
    let robots = results.iter().find_map(|result| result.robots.clone());
    (outcomes, robots.unwrap_or_default())
}

const CART: &str = "[discovery]\ndisallow = [\"/cart/\"]\n";

#[test]
fn robots_txt_is_told_with_and_without_a_site_and_of_a_theme() {
    let own = vec!["Disallow: /cart/".to_owned()];
    let package = plugin(&EVENTS).stating(CART);
    let nothing = || started([says(r#"{"add":[]}"#), says(r#"{"leave_out":[]}"#)]);
    let bench = || {
        let sandbox = FakeSandbox::default().running(&module("reader"), nothing());
        Bench::new(&package, sandbox)
    };
    let without = bench().run(vec![of_a_site()]).remove(0);
    let outcomes = vec![Outcome::NotCalled, Outcome::Completed, Outcome::NotCalled];
    assert_eq!(came(&without), (outcomes, own.clone()));

    let with = bench().run_on(&example(), vec![of_a_site()]).remove(0);
    let outcomes = vec![Outcome::Completed, Outcome::Completed, Outcome::NotCalled];
    assert_eq!(came(&with), (outcomes, own.clone()));

    let theme = Package::theme(PLAIN, "1.0.0")
        .subscribing(&EVENTS)
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::GuideCrawlers, Need::Required)
        .stating(CART)
        .routing(&["GET fallback"], &module(FILTERING));
    let sandbox = FakeSandbox::default().running(&module(FILTERING), nothing());
    let shown = run_of((None, &theme), &sandbox, &example(), |_| of_a_site());
    assert_eq!(came(&shown).1, own);
}
