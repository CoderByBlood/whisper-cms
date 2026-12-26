//! What a status or a redirect that plugins propose does to an answer
//! (specs/026-plugin-response-proposals US4, FR-013 to FR-016, research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::{Invocation, RequestFacts};
use application::proposals::{BeforePage, Mode};
use application::serving::{Answer, Answers as _};
use domain::extension::Ending;
use domain::proposal::{AcceptanceRule, AcceptanceRules, Detour, ErrorStatus};
use domain::repository::EntryKind;
use domain::theme::SitePath;
use testkit::fakes::{FakeSandbox, FakeSiteFiles};

use crate::proposal_events::{bus_with, making, visit};
use crate::served::Served;
use crate::themed::{called, choosing, now, post, says, site, theme_module, themed};

const ROUTES: [&str; 3] = ["GET fallback", "GET post", "GET /own/{name}/"];
const POST: &str = "/2026/01/02/a/";
const REQUEST: &str = "request.received";

fn status(number: u16) -> Detour {
    Detour::Status(ErrorStatus::new(number).unwrap())
}

fn redirect(to: &str, permanent: bool) -> Detour {
    let to = SitePath::new(to).unwrap();
    Detour::Redirect { to, permanent }
}

/// The site with a post, a media file, and an asset, without a theme.
fn plain() -> Served {
    let mut served = site(&[("content/posts/a.md", &post("SECRET", 2, "", "Hi\n"))]);
    served.files = FakeSiteFiles::default()
        .with("media/a.png", EntryKind::File, b"png")
        .with(
            "extensions/acme/plain/assets/css/site.css",
            EntryKind::File,
            b"body { margin: 0 }\n",
        );
    served
}

/// The same, whose theme's runs give `results`.
fn shown(results: impl IntoIterator<Item = Invocation>) -> Served {
    let sandbox = FakeSandbox::default().running(&theme_module(), results);
    themed(plain(), &ROUTES, sandbox)
}

/// What `served` answers at `path` when plugins propose `detour`.
fn ask(served: &Served, path: &str, detour: Option<&Detour>) -> Answer {
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: None,
        headers: Vec::new(),
    };
    let finding = served.find(path, None, now()).unwrap();
    let before = BeforePage {
        detour: detour.cloned(),
        ..BeforePage::default()
    };
    served.answer(finding, &before, asked, now()).unwrap()
}

#[test]
fn a_status_is_that_of_the_theme_s_page_of_what_is_not_there() {
    let detour = status(410);
    for path in [POST, "/nothing/", "/own/ana/"] {
        // The page has the status, whatever the theme says.
        let served = shown([says(r#"{"template":"post","status":200}"#)]);
        let Answer::Page(page) = ask(&served, path, Some(&detour)) else {
            panic!("{path}");
        };
        assert_eq!(page.status, 410, "{path}");
        assert_eq!(page.route.as_deref(), Some("fallback"));
        let (route, request, found) = called(&served);
        assert_eq!(route, 0, "{path}");
        assert!(request.contains(r#""status":410"#), "{request}");
        assert!(request.contains(r#""found":"not-found""#), "{request}");
        assert!(request.contains(r#""segments":{}"#), "{request}");
        // Nothing of what is there.
        assert_eq!(found, r#"{"kind":"not-found"}"#);
        assert!(!request.contains("SECRET"), "{request}");
    }
    let served = shown([says(r#"{"template":"post"}"#)]);
    ask(&served, POST, None);
    assert!(!called(&served).1.contains("\"status\""));
}

#[test]
fn a_theme_that_fails_at_a_status_shows_what_is_there() {
    let detour = status(410);
    let failed = || Invocation::ended(Ending::OutOfTime);
    let there = ask(&shown([failed()]), POST, Some(&detour));
    assert_eq!(there, ask(&shown([failed()]), POST, None));
    assert!(matches!(there, Answer::BuiltIn(page) if page.status == 200));
    let own = ask(&shown([failed()]), "/own/ana/", Some(&detour));
    assert!(matches!(own, Answer::ThemeFailed { .. }), "{own:?}");
}

#[test]
fn a_redirect_needs_no_run_of_the_theme() {
    for permanent in [false, true] {
        // Neither a theme that cannot run nor one in quarantine is in its way.
        let served = shown([Invocation::ended(Ending::OutOfTime)]);
        for _ in 0..5 {
            ask(&served, "/own/ana/", None);
        }
        let own = ask(&served, "/own/ana/", None);
        assert!(matches!(own, Answer::ThemeUnavailable { .. }), "{own:?}");
        for path in [POST, "/nothing/", "/own/ana/"] {
            let answer = ask(&served, path, Some(&redirect("/new/?a=1", permanent)));
            let expected = Answer::Detour {
                location: "/new/?a=1".to_owned(),
                permanent,
                route: None,
            };
            assert_eq!(answer, expected, "{path}");
        }
        assert_eq!(served.themes.sandbox.calls().len(), 5);
    }
}

#[test]
fn what_is_no_page_is_answered_as_without_proposals() {
    let served = shown([says(r#"{"template":"post"}"#)]);
    let asset = "/assets/css/site.css";
    for path in ["/media/a.png", asset, "/2026/01/02/A", "/own/ana", "/a//b"] {
        let without = ask(&served, path, None);
        assert!(
            matches!(
                without,
                Answer::Media { .. } | Answer::Redirect { .. } | Answer::Malformed
            ),
            "{path}: {without:?}"
        );
        for detour in [status(404), redirect("/new/", false)] {
            assert_eq!(ask(&served, path, Some(&detour)), without, "{path}");
        }
    }
    assert_eq!(served.themes.sandbox.calls(), []);
}

/// What the plugins `acme/a` and `acme/b` give, which propose `a` and `b`, to a theme with `rules`.
fn proposed(a: &[&str], b: &[&str], rules: Option<AcceptanceRules>) -> Option<Detour> {
    let sandbox = making(FakeSandbox::default(), "acme/a", a);
    let sandbox = making(sandbox, "acme/b", b);
    let plugins: [(&str, &[&str]); 2] = [("acme/a", &[REQUEST]), ("acme/b", &[REQUEST])];
    visit(&bus_with(&plugins, sandbox, rules, Mode::Serving), "/a/").1
}

#[test]
fn the_first_that_the_theme_accepts_is_the_answer() {
    let (gone, new) = (r#"{"status":410}"#, r#"{"redirect":"/new/"}"#);
    let all = || Some(AcceptanceRules::default());
    let refusing = |rule| Some(AcceptanceRules::refusing([rule]));
    let first = proposed(&[gone, new], &[r#"{"status":404}"#], all());
    assert_eq!(first, Some(status(410)));
    assert_eq!(
        proposed(&[], &[new, gone], all()),
        Some(redirect("/new/", false))
    );
    let without = proposed(&[gone], &[new], refusing(AcceptanceRule::Status));
    assert_eq!(without, Some(redirect("/new/", false)));
    let without = proposed(&[new], &[gone], refusing(AcceptanceRule::Redirect));
    assert_eq!(without, Some(status(410)));
    assert_eq!(proposed(&[gone], &[new], None), None);
}

/// specs/032-default-theme: the page of a proposed status has the names of what is not there.
#[test]
fn a_status_is_shown_by_the_template_of_what_is_not_there() {
    let served = choosing(
        plain(),
        &["GET fallback"],
        &["404", "index", "single", "single-post-a"],
        "[templates]\nhierarchy = true\n",
    );
    for (detour, html, status) in [
        (None, "single-post-a", 200),
        (Some(status(410)), "404", 410),
    ] {
        let Answer::Page(page) = ask(&served, POST, detour.as_ref()) else {
            panic!("{html}");
        };
        assert_eq!((page.html.as_str(), page.status), (html, status));
    }
}
