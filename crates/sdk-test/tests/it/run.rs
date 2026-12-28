//! Running tests, every builder, and the reports.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use whispercms_test::{
    Answer, Called, Change, Difference, Error, Expect, Level, Line, NotAdded, Outcome, Plugin,
    RefusedSetting, Reply, Report, Service, Sitemap, Step, StepResult, Test, Whisper,
};

use crate::support::{built, whisper};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn run(test: &Test) -> Report {
    match test.run() {
        Ok(report) => report,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn a_test_that_holds_passes() {
    let plugin = built("rust", "hello");
    let expect = Expect::outcome(Outcome::Completed)
        .line(Level::Info, "/hello")
        .lines_left_out(0)
        .denied("log", 0)
        .out_of_phase("events.read", 0);
    let request = Step::request("GET", "/hello")
        .query("a=1")
        .header("user-agent", "test")
        .expect(expect);
    let report = run(&plugin.test("logs the path").send(request));
    assert!(report.passed(), "{}", report.human());
    report.assert_passed();
    assert_eq!(report.human(), "  ok    logs the path\n");
    assert_eq!(report.name(), "logs the path");
    let [step] = report.steps() else {
        panic!("{:?}", report.steps());
    };
    assert_eq!((step.step, step.send.as_str()), (1, "request.received"));
    assert_eq!(
        step.lines,
        [Line {
            level: Level::Info,
            text: "/hello".to_owned()
        }]
    );
    assert!(step.work > 0);
}

#[test]
fn an_event_can_be_about_a_feed() {
    let plugin = built("rust", "feeds");
    let expect = Expect::outcome(Outcome::Completed);
    let refusal = "the proposal is refused: it must lead to another address of the site, or in a feed begin with \
                   `/` or `https://`";
    let request = { expect.clone() }
        .line(Level::Info, "request=atom")
        .line(Level::Info, refusal);
    let test = plugin
        .test("feeds")
        .send(Step::request("GET", "/feed/").feed("atom").expect(request))
        .send(
            { Step::answering(200).feed("rss") }
                .expect(expect.clone().line(Level::Info, "answering=rss")),
        )
        .send(Step::sent(200, 5).expect(expect.line(Level::Info, "sent=null")));
    run(&test).assert_passed();
}

#[test]
fn grants_decide_whether_the_plugin_is_loaded() {
    let plugin = built("rust", "hello");
    let not_loaded = || Step::request("GET", "/").expect(Expect::outcome(Outcome::NotLoaded));
    for test in [
        plugin.test("nothing").grant_nothing().send(not_loaded()),
        plugin
            .test("not the log")
            .grant("observe-requests")
            .send(not_loaded()),
    ] {
        run(&test).assert_passed();
    }
    let both = plugin
        .test("both")
        .grant("log")
        .grant("observe-requests")
        .send(Step::request("GET", "/").expect(Expect::outcome(Outcome::Completed)));
    run(&both).assert_passed();
}

#[test]
fn a_failing_test_panics_with_the_report_for_people() {
    let plugin = built("rust", "panics");
    // The compiler writes the path of the file as the platform that builds the plugin does.
    let file = Path::new("panics").join("src").join("lib.rs");
    let said = format!("panicked at {}:6: no handler for /x", file.display());
    let report = run(&plugin
        .test("fails")
        .send(Step::request("GET", "/x").expect(Expect::outcome(Outcome::Completed).no_lines())));
    assert!(!report.passed());
    let step = &report.steps()[0];
    assert_eq!(step.outcome, Outcome::Fault);
    assert!(
        step.fault
            .as_deref()
            .unwrap_or_default()
            .contains("unreachable")
    );
    assert_eq!(
        step.lines,
        [Line {
            level: Level::Error,
            text: said.clone(),
        }]
    );
    let panicked = catch_unwind(AssertUnwindSafe(|| report.assert_passed())).unwrap_err();
    let message = panicked
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.starts_with("the test failed:\n  FAIL  fails\n"),
        "{message}"
    );
    assert!(
        message.contains(
            "        step 1 (request.received) outcome: expected completed, found fault\n"
        ),
        "{message}"
    );
    let faults = plugin.test("faults").send(
        Step::request("GET", "/x").expect(
            Expect::nothing()
                .and_outcome(Outcome::Fault)
                .fault("unreachable")
                .line(Level::Error, &said),
        ),
    );
    run(&faults).assert_passed();
}

#[test]
fn every_event_can_be_sent() {
    let plugin = built("rust", "hello");
    let not_subscribed = || Expect::outcome(Outcome::NotSubscribed);
    let changes = [
        Change::published("post", "/a/"),
        Change::changed("page", "/b/").from("/c/"),
        Change::removed("post", "/d/"),
    ];
    let test = plugin
        .test("every event")
        .send(Step::content("page", "/about/").expect(not_subscribed()))
        .send(
            Step::answering(404)
                .header("content-type", "text/html")
                .expect(not_subscribed()),
        )
        .send(
            Step::sent(200, 5)
                .complete(false)
                .milliseconds(3)
                .expect(not_subscribed()),
        )
        .send(Step::started(COMMIT).expect(not_subscribed()))
        .send(Step::stopping(COMMIT).expect(not_subscribed()))
        .send(Step::changed(&changes).expect(not_subscribed()));
    let report = run(&test);
    report.assert_passed();
    let sent: Vec<&str> = report
        .steps()
        .iter()
        .map(|step| step.send.as_str())
        .collect();
    assert_eq!(
        sent,
        [
            "content.resolved",
            "response.answering",
            "response.sent",
            "system.started",
            "system.stopping",
            "content.changed",
        ]
    );
}

#[test]
fn the_start_is_reported_first() {
    let plugin = built("rust", "start");
    let report = run(&plugin.test("starts").start(Expect::outcome(Outcome::Fault)));
    assert!(!report.passed());
    assert_eq!(report.steps()[0].send, "start");
    assert_eq!(
        report.steps()[0].differences,
        [Difference {
            field: "outcome".to_owned(),
            expected: "fault".to_owned(),
            found: "completed".to_owned(),
        }]
    );
    assert!(
        report
            .human()
            .contains("        start outcome: expected fault, found completed\n")
    );
    let ready = plugin
        .test("ready")
        .start(Expect::outcome(Outcome::Completed).line(Level::Info, "ready"));
    run(&ready).assert_passed();
}

#[test]
fn a_runaway_handler_is_over_budget() {
    let plugin = built("rust", "forever");
    let test = plugin
        .test("forever")
        .send(Step::request("GET", "/").expect(Expect::outcome(Outcome::OverBudget)));
    run(&test).assert_passed();
}

#[test]
fn what_whisper_refuses_is_a_failure_with_its_output() {
    let plugin = built("rust", "hello");
    let refused = plugin.test("bad commit").send(Step::started("abc")).run();
    let Err(Error::Failed { status, output }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(status, Some(65));
    assert!(
        output.contains("`commit` must be a full commit id"),
        "{output}"
    );
    let unbuilt = Plugin::at_with(whisper(), "/nowhere/package")
        .test("t")
        .run();
    let Err(Error::Failed { status, output }) = unbuilt else {
        panic!("{unbuilt:?}");
    };
    assert_eq!(status, Some(66));
    assert!(output.contains("build it first"), "{output}");
}

#[test]
fn a_report_that_is_not_one_cannot_be_read() {
    // `git` is on every machine that builds WhisperCMS, and has no command `extension`: it ends
    // with the status 1 and writes no report.
    let git = Plugin::at_with(Whisper::at("git"), "/nowhere/package");
    let error = git.test("t").run().unwrap_err();
    assert!(matches!(error, Error::Unreadable { .. }), "{error:?}");
}

#[test]
fn every_value_is_written_as_test_files_write_it() {
    let plugin = Plugin::at_with(whisper(), "/p");
    let outcomes = [
        Outcome::Completed,
        Outcome::Fault,
        Outcome::OutOfWork,
        Outcome::OutOfTime,
        Outcome::Overdue,
        Outcome::OverBudget,
        Outcome::BadAnswer,
        Outcome::Busy,
        Outcome::UsedUp,
        Outcome::NotLoaded,
        Outcome::NotSubscribed,
        Outcome::Quarantined,
        Outcome::NotCalled,
    ];
    let all = outcomes.iter().fold(plugin.test("all"), |test, outcome| {
        test.send(Step::request("GET", "/").expect(Expect::outcome(*outcome)))
    });
    let text = all.to_file();
    for outcome in outcomes {
        assert!(text.contains(&format!("outcome = \"{}\"", outcome.as_str())));
    }
    let lines = [Level::Debug, Level::Info, Level::Warning, Level::Error]
        .into_iter()
        .fold(Expect::nothing(), |expect, level| {
            expect.line(level, level.as_str())
        });
    let text = plugin.test("lines").start(lines).to_file();
    assert!(text.contains(
        "start = { lines = [{ level = \"debug\", text = \"debug\" }, { level = \"info\", text = \
         \"info\" }, { level = \"warning\", text = \"warning\" }, { level = \"error\", text = \
         \"error\" }] }"
    ), "{text}");
}

#[test]
fn a_name_with_any_characters_comes_back_as_it_was() {
    let plugin = built("rust", "hello");
    let name = "say \"hi\" \\ to\nall\r\tof\u{1}them ✓";
    let report = run(&plugin.test(name).send(Step::request("GET", "/")));
    assert_eq!(report.name(), name);
    // A key that cannot be bare is quoted.
    let text = plugin
        .test("t")
        .send(Step::request("GET", "/").header("x y", "1"))
        .to_file();
    assert!(text.contains("headers = { \"x y\" = \"1\" }"), "{text}");
}

#[test]
fn a_test_written_here_gives_what_the_same_test_as_a_file_gives() {
    let plugin = built("rust", "hello");
    let test = plugin
        .test("both ways")
        .grant("log")
        .grant("observe-requests")
        .send(Step::request("GET", "/hello").expect(Expect::outcome(Outcome::Completed)));
    let report = run(&test);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("both.toml");
    std::fs::write(&file, test.to_file()).unwrap();
    let package = plugin.package();
    let output = Command::new(whisper().program())
        .arg("extension")
        .arg("test")
        .arg(package)
        .arg(&file)
        .arg("--package")
        .arg(package)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    let steps: Vec<StepResult> =
        serde_json::from_value(json["files"][0]["tests"][0]["steps"].clone()).unwrap();
    assert_eq!(report.steps(), steps);
}

/// The site of the fixture themes, and the moment that they are asked at.
const SITE: &str = "../whisper/tests/fixtures/sdk/site";
const MOMENT: &str = "2026-12-21T09:00:00Z";

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*.
#[test]
fn a_theme_can_be_shown_a_site_that_keeps_search_engines_out() {
    let expect =
        Expect::outcome(Outcome::Completed).context("discovery.robots", "noindex, nofollow");
    let theme = built("rust", "theme-small");
    let test = theme.test("a preview").site(SITE).moment(MOMENT).kept_out();
    run(&test.send(Step::get("/2026/12/first/").expect(expect))).assert_passed();
}

/// specs/025-theme-runtime FR-028.
#[test]
fn a_theme_is_asked_for_the_addresses_of_a_site() {
    let theme = built("rust", "theme-small");
    let post = Expect::outcome(Outcome::Completed)
        .route("post")
        .status(200)
        .template("page")
        .header("cache-control", "no-cache")
        .context("title", "First & <best>")
        .page("<em>first</em>")
        .page_without("Guides");
    let test = theme
        .test("a post")
        .site(SITE)
        .moment(MOMENT)
        .send(
            Step::get("/2026/12/first/?from=home")
                .header("accept-language", "en")
                .expect(post),
        )
        .send(Step::get("/old/").expect(Expect::outcome(Outcome::NotCalled)));
    let report = run(&test);
    report.assert_passed();
    let [asked, moved] = report.steps() else {
        panic!("{:?}", report.steps());
    };
    assert_eq!(asked.get.as_deref(), Some("/2026/12/first/?from=home"));
    let answer = asked.answer.as_ref().unwrap();
    assert_eq!(answer.headers["cache-control"], "no-cache");
    assert_eq!(
        Answer {
            headers: BTreeMap::new(),
            ..answer.clone()
        },
        Answer {
            route: "post".to_owned(),
            status: 200,
            headers: BTreeMap::new(),
            template: Some("page".to_owned()),
            redirect: None,
            built_in: false,
            entries: None,
        }
    );
    assert_eq!(moved.answer, None);
    let wrong = theme
        .test("wrong")
        .site(SITE)
        .moment(MOMENT)
        .send(Step::get("/").expect(Expect::nothing().redirect("/about/")));
    let report = run(&wrong);
    assert!(
        report
            .human()
            .contains("        step 1 (GET /) redirect: expected /about/, found nothing\n"),
        "{}",
        report.human()
    );
}

#[test]
fn a_plugin_reads_the_content_of_a_site() {
    let plugin = built("rust", "content");
    let meta =
        r#"{ "insert": "head-end", "meta": { "name": "resolved", "content": "Soup: Hot" } }"#;
    let expect = Expect::outcome(Outcome::Completed).proposal(meta).unwrap();
    let test = plugin
        .test("describes a recipe")
        .site(SITE)
        .moment(MOMENT)
        .send(
            Step::content("recipes", "/recipes/soup/")
                .shows("/recipes/soup/")
                .expect(expect),
        );
    run(&test).assert_passed();
}

#[test]
fn each_value_of_a_context_is_written_as_its_type() {
    let theme = Plugin::at_with(whisper(), "/p");
    let expect = Expect::nothing()
        .context("item.title", "say \"hi\"")
        .context("item.fields.servings", 4)
        .context("item.fields.price", 4.0)
        .context("item.sticky", true);
    let text = theme
        .test("values")
        .send(Step::get("/").expect(expect))
        .to_file();
    assert!(
        text.contains(
            "context = { \"item.title\" = \"say \\\"hi\\\"\", \"item.fields.servings\" = 4, \
             \"item.fields.price\" = 4.0, \"item.sticky\" = true }"
        ),
        "{text}"
    );
}

/// specs/026-plugin-response-proposals/contracts/test-file.md.
#[test]
fn what_a_plugin_proposes_is_expected_and_reported() {
    let plugin = built("rust", "proposals");
    let robots = r#"{"header":["x-robots-tag","noindex"]}"#;
    let expect = Expect::outcome(Outcome::Completed)
        .proposal(r#"{"status":410}"#)
        .unwrap();
    let test = plugin
        .test("proposes")
        .scripts("https://stats.example/js/")
        .send(Step::request("GET", "/gone/").expect(expect))
        .send(Step::request("GET", "/refused/").expect(Expect::nothing().refused("source", 1)))
        .send(Step::request("GET", "/").expect(Expect::nothing().no_proposals()));
    let report = run(&test);
    let steps = report.steps();
    // The start proposes something, which it may not.
    assert_eq!(steps[0].out_of_phase["response.propose"], 1);
    assert_eq!(steps[1].differences, []);
    assert_eq!(steps[1].proposals[0]["status"], 410);
    // Everything else that was refused was not expected.
    assert!(steps[2].differences.iter().all(|one| one.expected == "0"));
    assert_eq!(steps[2].refused["source"], 1);
    assert_eq!(steps[2].proposals[0].to_string(), robots);
    assert_eq!(steps[3].differences, []);
    let elsewhere = plugin
        .test("no scripts")
        .scripts("https://other.example/")
        .send(
            Step::answering(200).expect(
                Expect::nothing()
                    .refused("source", 3)
                    .refused("too-late", 3),
            ),
        );
    let report = run(&elsewhere);
    report.assert_passed();
}

/// specs/031-feeds/contracts/test-file.md.
#[test]
fn a_feed_is_the_themes_or_the_built_in_one() {
    let entries = |expect: Expect| {
        ["third", "second", "first"]
            .iter()
            .fold(expect, |expect, name| {
                expect.entry(&format!("/2026/12/{name}/"))
            })
    };
    let own = Expect::outcome(Outcome::Completed)
        .route("feed:rss")
        .template("mine.xml")
        .tried(&["mine.xml"])
        .built_in(false)
        .page("<title>Mine: ");
    let lie = Expect::outcome(Outcome::BadAnswer).fault("breaks a rule at line 10, column 1");
    let test = built("rust", "theme-feeds")
        .test("feeds")
        .site(SITE)
        .moment(MOMENT)
        .send(Step::get("/feed/").expect(entries(own)))
        .send(Step::get("/feed/?do=lie").expect(lie));
    run(&test).assert_passed();
    let built_in = entries(Expect::outcome(Outcome::NotCalled).built_in(true));
    let test = built("rust", "theme-small")
        .test("no feeds")
        .site(SITE)
        .moment(MOMENT)
        .send(Step::get("/feed/").expect(built_in))
        .send(Step::get("/feed/").expect(Expect::nothing().no_entries()));
    let report = run(&test);
    let [feed, wrong] = report.steps() else {
        panic!("{:?}", report.steps());
    };
    assert_eq!(feed.differences, []);
    assert_eq!(
        feed.answer
            .as_ref()
            .unwrap()
            .entries
            .as_ref()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(wrong.differences[0].field, "entries");
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*.
#[test]
fn an_extension_decides_about_the_sitemap() {
    let expect = Expect::outcome(Outcome::Completed)
        .adds("/shop/")
        .adds("/guides/new/")
        .leaves_out("/author/ana/")
        .not_added("nothing", 0);
    let own = "../whisper/tests/fixtures/sdk/site-seo";
    let test = |name: &str, expect: Expect| {
        let test = built("rust", name).test("sitemap");
        let step = Step::sitemap().expect(expect);
        run(&test.site(own).moment(MOMENT).send(step))
    };
    test("theme-seo", expect).assert_passed();
    let wrong = test(
        "theme-seo",
        Expect::nothing().adds_nothing().leaves_nothing_out(),
    );
    let fields = wrong.steps()[0].differences.iter();
    let fields: Vec<_> = fields.map(|one| one.field.as_str()).collect();
    assert_eq!(fields, ["adds", "leaves_out"]);
    assert_eq!(wrong.steps()[0].send, "sitemap");
    assert!(
        wrong.human().contains("step 1 (sitemap) adds: "),
        "{}",
        wrong.human()
    );
    // The site of the other fixtures has nothing at `/no/`.
    let made: Sitemap = serde_json::from_str(
        r#"{"adds":[],"leaves_out":["/a/"],"not_added":[{"address":"/no/","reason":"nothing"}]}"#,
    )
    .unwrap();
    let not_added = NotAdded {
        address: "/no/".to_owned(),
        reason: "nothing".to_owned(),
    };
    assert_eq!(made.not_added, [not_added]);
    let sitemap = wrong.steps()[0].sitemap.as_ref().unwrap();
    assert_eq!(sitemap.leaves_out, ["/author/ana/"]);
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*.
#[test]
fn an_extension_tells_crawlers_what_not_to_read() {
    let lines = ["Disallow: /search/", "User-agent: GPTBot", "Disallow: /"];
    let test = |lines: &[&str]| {
        let step = Step::robots().expect(Expect::outcome(Outcome::Completed).robots(lines));
        run(&built("rust", "seo").test("robots").send(step))
    };
    let good = test(&lines);
    good.assert_passed();
    let made = good.steps()[0].robots.as_deref().unwrap();
    assert_eq!(made, lines);
    let wrong = test(&["Disallow: /"]).human();
    let expected =
        "step 1 (robots) robots: expected [\"Disallow: /\"], found [\"Disallow: /search/\", ";
    assert!(wrong.contains(expected), "{wrong}");
}

#[test]
fn what_plugins_propose_for_a_page_is_decided() {
    let theme = built("rust", "theme-small");
    let step = Step::get("/")
        .proposal(
            "acme/notice",
            r#"{"insert":"body-end","html":"<hr>","when":null}"#,
        )
        .and_then(|step| step.proposal("acme/late", r#"{"header":["x-robots-tag","noindex"]}"#))
        .unwrap()
        .expect(
            Expect::nothing()
                // Its page has no tag `</body>`.
                .decision("no-place")
                .decision("applied")
                .header("x-robots-tag", "noindex")
                .page_without("<hr>"),
        );
    let report = run(&theme.test("decided").site(SITE).moment(MOMENT).send(step));
    report.assert_passed();
    let last = report.steps().last().unwrap();
    assert_eq!(last.decisions, ["no-place", "applied"]);
}

#[test]
fn a_proposal_is_written_as_toml() {
    let plugin = Plugin::at_with(whisper(), "/p");
    let json = r#"{"a":[1,true,null,"b"],"c":{"d e":4.5},"f":null}"#;
    let expect = Expect::nothing().proposal(json).unwrap();
    let step = Step::request("GET", "/").expect(expect);
    let text = plugin.test("t").send(step).to_file();
    let table = r#"{ a = [1, true, "b"], c = { "d e" = 4.5 } }"#;
    assert!(text.contains(&format!("proposals = [{table}]")), "{text}");
    let step = Step::get("/").proposal("acme/a", json).unwrap();
    let text = plugin.test("t").send(step).to_file();
    assert!(
        text.contains(r#"proposals = [{ from = "acme/a", a = [1"#),
        "{text}"
    );
    for none in ["410", "{", "[]"] {
        let error = Expect::nothing().proposal(none).unwrap_err();
        assert!(matches!(error, Error::NoProposal { .. }), "{error:?}");
        assert!(error.to_string().starts_with(&format!("`{none}` is not")));
        assert!(Step::get("/").proposal("acme/a", none).is_err());
    }
}

/// specs/081-plugin-events/contracts/test-file.md.
#[test]
fn a_plugin_is_told_of_the_event_of_another_that_is_not_there() {
    let plugin = built("rust", "subscriber");
    let numbers = |during: &str, expect: Expect| {
        Step::plugin_event("fixtures/emitter:numbers.sent", r#"{"numbers":[1,-0.5]}"#)
            .unwrap()
            .during(during)
            .expect(expect)
    };
    let bits = format!("[{},{}]", 1.0_f64.to_bits(), (-0.5_f64).to_bits());
    let heard = Expect::outcome(Outcome::Completed)
        .line(Level::Warning, &bits)
        .no_events();
    let test = plugin
        .test("hears")
        .send(numbers("response.sent", heard.clone()))
        .send(numbers("system.stopping", heard));
    let report = run(&test);
    report.assert_passed();
    let last = report.steps().last().unwrap();
    assert_eq!(last.send, "fixtures/emitter:numbers.sent");
    let test = plugin.test("not told").grant("log").send(numbers(
        "content.resolved",
        Expect::outcome(Outcome::NotSubscribed).no_lines(),
    ));
    run(&test).assert_passed();
    let wrong = Step::plugin_event("fixtures/emitter:numbers.sent", r#"{"numbers":["1"]}"#);
    let error = plugin.test("wrong").send(wrong.unwrap()).run().unwrap_err();
    let said = error.to_string();
    assert!(said.contains("`numbers` must be `number[]`"), "{said}");
}

#[test]
fn what_a_plugin_emits_is_expected_and_reported() {
    let plugin = built("rust", "emitter");
    let nothing = |expect: Expect| expect.emitted("nothing.sent", "{}").unwrap();
    let expect = Expect::nothing()
        .not_emitted("values", 1)
        .not_emitted("too-large", 2)
        .not_emitted("too-many", 1);
    let send = |expect| {
        plugin
            .test("emits")
            .send(Step::started(COMMIT).expect(expect))
    };
    let report = run(&send(expect));
    report.assert_passed();
    let steps = report.steps();
    assert_eq!(steps[0].out_of_phase["plugin-events.emit"], 1);
    let last = steps.last().unwrap();
    assert_eq!(last.emitted.len(), 16);
    assert_eq!(last.emitted[0]["values"]["maybe_integer"], 7);
    assert_eq!(
        last.emitted[15].to_string(),
        r#"{"event":"nothing.sent","values":{}}"#
    );
    assert_eq!(last.not_emitted["too-large"], 2);
    let report = run(&send(nothing(nothing(Expect::nothing()))));
    assert!(!report.passed());
    let difference = &report.steps().last().unwrap().differences[0];
    assert_eq!(difference.field, "emitted");
}

#[test]
fn the_values_of_an_event_are_written_as_toml() {
    let plugin = Plugin::at_with(whisper(), "/p");
    let json = r#"{"a":"\"","b":[1.5,2.0],"c":true,"d":[]}"#;
    let table = r#"{ a = "\"", b = [1.5, 2.0], c = true, d = [] }"#;
    let step = Step::plugin_event("acme/shop:sold", json).unwrap();
    let expect = Expect::nothing().emitted("sold", json).unwrap();
    let step = step
        .during("system.started")
        .expect(expect.not_emitted("values", 0));
    let text = plugin.test("t").send(step).to_file();
    let expected = format!(
        "send = \"acme/shop:sold\"\nvalues = {table}\nduring = \"system.started\"\n\
         expect = {{ emitted = [{{ event = \"sold\", values = {table} }}], not_emitted = {{ values = 0 }} }}\n"
    );
    assert!(text.ends_with(&expected), "{text}");
    for none in [
        "1",
        "{",
        "[]",
        r#"{"a":null}"#,
        r#"{"a":{}}"#,
        r#"{"a":[[1]]}"#,
    ] {
        let error = Step::plugin_event("acme/shop:sold", none).unwrap_err();
        assert!(matches!(error, Error::NoEvent { .. }), "{error:?}");
        assert!(error.to_string().starts_with(&format!("`{none}` is not")));
        assert!(Expect::nothing().emitted("sold", none).is_err());
    }
}

/// A secret of this test only.
const MADE_UP: &str = "made up for this test";

#[test]
fn an_endpoint_is_called_and_answers() {
    let plugin = built("rust", "endpoints");
    let test = |step: Step| {
        plugin
            .test("calls")
            .moment("2026-12-23T10:00:00Z")
            .secret("signing", MADE_UP)
            .secret("gitlab", "made-up")
            .send(step)
    };
    let kind = Expect::outcome(Outcome::Completed)
        .status(201)
        .content_type("text/calendar")
        .header("content-type", "text/calendar; charset=utf-8")
        .header("vary", "X-Kind")
        .content("ccc");
    run(&test(Step::call("GET", "/kinds/2").expect(kind))).assert_passed();
    let away = Expect::nothing().status(303).redirect("/about/");
    run(&test(Step::call("GET", "/status/303").expect(away))).assert_passed();

    let report = run(&test(Step::call("POST", "/echo/a/b?a=1").message("x")));
    let [step] = report.steps() else {
        panic!("{:?}", report.steps());
    };
    assert_eq!(
        (&*step.send, step.call.as_deref()),
        ("call", Some("/echo/a/b?a=1"))
    );
    let Some(Reply {
        status,
        content,
        bytes,
        content_type,
        redirect,
        headers,
    }) = &step.reply
    else {
        panic!("{step:?}");
    };
    let content = content.as_deref().unwrap_or_default();
    assert!(
        content.starts_with("POST|/_whisper/plugins/fixtures/endpoints/echo/a/b|"),
        "{content}"
    );
    assert_eq!((*status, *bytes), (200, content.len() as u64));
    assert_eq!(
        (content_type.as_deref(), redirect),
        (Some("text/plain"), &None)
    );
    assert_eq!(headers["cache-control"], "no-store");

    let long = "a".repeat(65);
    let large = Step::call("POST", "/echo/a/b").message(&long);
    let refused = Expect::outcome(Outcome::TooLarge).status(413);
    run(&test(large.expect(refused))).assert_passed();

    // What a file has, also when it is no text.
    let file = "tests/it/main.rs";
    let same = || {
        Step::call("POST", "/slack")
            .message_file(file)
            .sign("signing")
    };
    run(&test(same().expect(Expect::nothing().content_file(file)))).assert_passed();
}

#[test]
fn every_proof_is_made_and_a_wrong_one_is_refused() {
    let plugin = built("rust", "endpoints");
    let whsec = "whsec_bWFkZSB1cCBmb3IgdGhpcyB0ZXN0IGFuZCBmb3Igbm8gb3RoZXI=";
    for (name, label, secret) in [
        ("github", "signing", MADE_UP),
        ("shopify", "signing", MADE_UP),
        ("slack", "signing", MADE_UP),
        ("standard", "signing", whsec),
        ("stripe", "signing", MADE_UP),
        ("token", "gitlab", "made-up"),
    ] {
        let address = format!("/{name}");
        let step = || Step::call("POST", &address).message("paid");
        let refused = |outcome, status| Expect::outcome(outcome).status(status);
        let calls = plugin
            .test(name)
            .moment("2026-12-23T10:00:00Z")
            .secret(label, secret)
            .send(
                step()
                    .sign(label)
                    .expect(Expect::nothing().status(200).content("paid")),
            )
            .send(step().expect(refused(Outcome::Unproven, 401)));
        run(&calls).assert_passed();
        let without = plugin.test(name).moment("2026-12-23T10:00:00Z");
        run(&without.send(step().expect(refused(Outcome::NoSecret, 503)))).assert_passed();
    }
    let old = Step::call("POST", "/stripe")
        .sign("signing")
        .signed_at("2026-12-23T09:00:00Z")
        .expect(Expect::nothing().status(200));
    let test = plugin.test("old").moment("2026-12-23T10:00:00Z");
    let report = run(&test.secret("signing", MADE_UP).send(old));
    assert!(!report.passed());
    let shown = format!("{report:?}{}", report.human());
    assert!(shown.contains("signed more than 5 minutes"), "{shown}");
    assert!(!shown.contains(MADE_UP), "{shown}");
}

/// Services answer as the test says, with no network, and the report has every call.
#[test]
fn a_plugin_calls_services_that_answer_as_the_test_says() {
    let plugin = built("rust", "services");
    let test = |name| {
        let test = plugin.test(name).moment("2026-12-24T10:00:00Z");
        let test = test.secret("mail", "made-up-1").secret("pay", "made-up-2");
        test.secret("printer", "made-up-3")
    };
    let pay = "pay.example:8443";
    let answers = Service::answers(pay, 201).called("GET", "/a");
    let answers = answers.content("ok").answer_header("X-Kind", "b");
    let expect = Expect::nothing()
        .content("201|b|-|218|ok\nfailed: timed-out")
        .refused_calls("malformed", 0);
    let ask = Step::call("GET", "/ask/a")
        .service(answers)
        .service(Service::fails(pay, "timed-out"))
        .expect(expect);
    let refused = Expect::nothing()
        .content("malformed")
        .refused_calls("malformed", 1);
    let refused = Step::call("GET", "/refused/key").expect(refused);
    let report = run(&test("asks").send(ask).send(refused));
    report.assert_passed();
    let called = |outcome: &str| Called {
        host: pay.to_owned(),
        method: "GET".to_owned(),
        path: "/a".to_owned(),
        waited: true,
        outcome: outcome.to_owned(),
    };
    // The start calls nobody: it is out of phase.
    let steps: Vec<_> = report.steps().iter().filter(|one| one.step > 0).collect();
    assert_eq!(steps[0].calls, [called("answered"), called("timed-out")]);
    assert_eq!(steps[1].calls, []);
    assert_eq!(
        steps[1].refused_calls,
        BTreeMap::from([("malformed".to_owned(), 1)])
    );

    // What a call must be is compared, and what is left over is told.
    let mail = "api.mail.example";
    let first = Service::answers(mail, 200)
        .header("x-kind", "another")
        .message("no message")
        .note("no note")
        .content_type("application/octet-stream")
        .content_file("Cargo.toml");
    let report = run(&test("differs").send(Step::call("GET", "/every").service(first)));
    assert!(!report.passed());
    let human = report.human();
    for part in [
        "services.1.headers.x-kind",
        "services.1.message",
        "services.1.note",
        "expected an entry for each call",
    ] {
        assert!(human.contains(part), "{part} is not in {human}");
    }
}

/// specs/029-extension-configuration/contracts/test-file.md.
#[test]
fn a_test_gives_settings_and_says_which_are_refused() {
    let plugin = built("rust", "settings");
    let line = |text: &str| (Level::Info, text.to_owned());
    let expected = [
        line("days=3"),
        line("title=a \"b\""),
        line("since=2026-12-25T00:00:00Z"),
        line("rates=AT/4.5/none/none/1,2/none"),
    ];
    let test = |name| plugin.test(name).settings("currency = \"EUR\"");
    let values = r#"
days = 3
title = 'a "b"'
since = 2026-12-25T00:00:00Z
rates = [{ country = "AT", zones = [1, 2] }]
"#;
    let given = test("given")
        .settings(values)
        .send(Step::request("GET", "/"));
    let report = run(&given);
    report.assert_passed();
    assert_eq!(report.refused_settings(), []);
    let lines = &report.steps()[0].lines;
    for (level, text) in expected {
        assert!(lines.contains(&Line { level, text }), "{lines:?}");
    }
    let wrong = |name| test(name).settings("days = 365\nrates = [{ country = \"AUT\" }]\n");
    let refused = wrong("refused").refuses_setting("days");
    run(&refused.refuses_setting("rates[1].country")).assert_passed();

    let report = run(&wrong("not all")
        .refuses_setting("days")
        .refuses_setting("title"));
    assert!(!report.passed());
    assert_eq!(report.steps(), []);
    let RefusedSetting { setting, message } = &report.refused_settings()[1];
    assert_eq!(
        (&**setting, &**message),
        (
            "rates[1].country",
            "`rates[1].country` must be at most 2 characters long"
        )
    );
    assert_eq!(report.differences().len(), 2);
    assert_eq!(
        report.human(),
        "  FAIL  not all\n        settings.rates[1].country: expected a value that is taken, found \
         `rates[1].country` must be at most 2 characters long\n        settings.title: expected a refusal, \
         found none\n"
    );
}
