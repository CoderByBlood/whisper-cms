//! Showing a site through a child theme and the code of its parent (specs/033-child-themes FR-005 to
//! FR-014, contracts/http.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::Invocation;
use application::serving::Answer;
use application::themes::ActiveTheme;
use domain::address::RequestPath;
use domain::extension::Ending;
use domain::proposal::AcceptanceRule;
use domain::template::{RenderReason, TemplateName};
use testkit::fakes::{FakeCompiled, FakeSandbox, FakeTemplates};
use testkit::packages::Package;

use crate::child_theme::{CHILD, PLAIN, child, parent};
use crate::served::themes;
use crate::served::{Served, ask};
use crate::support::packages::extension;
use crate::themed::{now, post, rendered, says, shown, site, theme_module};

fn name(name: &str) -> TemplateName {
    TemplateName::new(name).unwrap()
}

/// The parent, which leaves the choice of a template to the host.
fn choosing() -> Package {
    parent("[templates]\nhierarchy = true\n")
        .routing(&["GET fallback", "GET /own/"], &theme_module())
        .without("templates/post.html")
        .with("templates/index.html", b"index")
        .with("templates/single.html", b"single")
}

/// A site with a post, shown through `child` and `parent`, whose runs give `results`.
fn site_of(child: Package, parent: Package, results: &[Invocation]) -> Served {
    site_by(FakeTemplates::default(), child, parent, results)
}

/// That site, with an engine that fails as it is told.
fn site_by(
    engine: FakeTemplates,
    child: Package,
    parent: Package,
    results: &[Invocation],
) -> Served {
    let mut served = site(&[("content/posts/a.md", &post("A", 2, "", "Hi\n"))]);
    themes(&mut served).engine = engine;
    let base = served.site.base_address();
    let packages = [(CHILD, child), (PLAIN, parent)];
    themes(&mut served).active = Some(shown(packages, &served.themes.engine, base));
    let results = results.iter().cloned();
    themes(&mut served).sandbox = FakeSandbox::default().running(&theme_module(), results);
    served
}

fn active(served: &Served) -> &ActiveTheme<Vec<u8>, FakeCompiled> {
    served.themes.active.as_ref().unwrap()
}

#[test]
fn the_host_chooses_among_the_templates_of_both() {
    let own = child("")
        .with("templates/single-post-a.html", b"mine")
        .with("templates/404.html", b"mine");
    let served = site_of(own, choosing(), &[says(r#"{"hierarchy":true}"#)]);
    for (request, template, theme) in [
        ("/2026/01/02/a/", "single-post-a", CHILD),
        ("/", "index", PLAIN),
        ("/nothing/", "404", CHILD),
    ] {
        let Ok(Answer::Page(page)) = ask(&served, request, now()) else {
            panic!("{request}: no page");
        };
        let chosen = page.chosen.unwrap();
        assert_eq!(chosen.template, name(template), "{request}");
        assert_eq!(chosen.theme, extension(theme), "{request}");
        assert_eq!(rendered(&served).0, name(template));
    }
    // The parent alone shows the same post with a template of its own.
    let served = site_of(child(""), choosing(), &[says(r#"{"hierarchy":true}"#)]);
    let Ok(Answer::Page(page)) = ask(&served, "/2026/01/02/a/", now()) else {
        panic!("no page");
    };
    assert_eq!(page.chosen.unwrap().theme, extension(PLAIN));
}

#[test]
fn an_asset_is_served_from_the_package_that_has_it() {
    let own = child("")
        .with("assets/css/site.css", b"mine")
        .with("assets/new.css", b"new");
    let theirs = choosing().with("assets/old.css", b"old");
    let served = site_of(own, theirs, &[]);
    let theme = active(&served);
    for (request, owner) in [
        ("/assets/css/site.css", CHILD),
        ("/assets/new.css", CHILD),
        ("/assets/old.css", PLAIN),
    ] {
        let path = theme
            .asset(&RequestPath::parse(request, served.site.base_address()).unwrap())
            .unwrap()
            .0;
        assert_eq!(
            path.to_string(),
            format!("extensions/{owner}{request}"),
            "{request}"
        );
    }
}

#[test]
fn the_code_works_under_the_name_of_the_parent() {
    let failed = Invocation::ended(Ending::OutOfWork);
    let served = site_of(child(""), choosing(), &[failed]);
    assert_eq!(active(&served).id(), &extension(PLAIN));
    for _ in 0..5 {
        let own = ask(&served, "/own/", now()).unwrap();
        assert!(matches!(own, Answer::ThemeFailed { .. }), "{own:?}");
    }
    let own = ask(&served, "/own/", now()).unwrap();
    assert!(matches!(own, Answer::ThemeUnavailable { .. }), "{own:?}");
}

#[test]
fn a_template_that_fails_is_told_with_its_theme() {
    let answer = |template: &str| says(&format!(r#"{{"template":"{template}"}}"#));
    let results = [answer("mine"), answer("index")];
    let engine = FakeTemplates::default();
    let engine = engine.failing(&name("mine"), RenderReason::TooLarge);
    let engine = engine.failing(&name("index"), RenderReason::TooLarge);
    let own = child("").with("templates/mine.html", b"mine");
    let served = site_by(engine, own, choosing(), &results);
    for (template, theme) in [("mine", CHILD), ("index", PLAIN)] {
        let own = ask(&served, "/own/", now()).unwrap();
        let Answer::ThemeFailed { reason } = own else {
            panic!("{own:?}");
        };
        assert!(reason.contains(template), "{reason}");
        assert!(
            reason.ends_with(&format!("in a template of `{theme}`")),
            "{reason}"
        );
    }
}

#[test]
fn what_the_child_says_of_templates_and_plugins_counts() {
    let own = child(
        "[accepts]\nscripts = false\n[templates.offers.wide]\nname = \"Wide\"\nkinds = [\"page\"]\n",
    )
    .with("templates/wide.html", b"wide");
    let theirs = choosing().stating("[accepts]\nstatus = false\n");
    let served = site_of(own, theirs, &[]);
    let theme = active(&served);
    let refused: Vec<_> = theme.accepts().refused().map(AcceptanceRule::key).collect();
    assert_eq!(refused, ["status", "scripts"]);
    let offers = theme.templates_said().offers.all();
    assert_eq!(offers.keys().collect::<Vec<_>>(), [&name("wide")]);
    assert!(theme.templates_said().hierarchy);
}

/// The code is told where the assets of both themes are, each at the address of its bytes.
#[test]
fn a_handler_gets_the_addresses_of_assets() {
    let own = child("").with("assets/new.css", b"new");
    let theirs = choosing().with("assets/old.css", b"old");
    let mut served = site_of(own, theirs, &[]);
    let names = ["new.css", "old.css", "none.css"];
    themes(&mut served).sandbox = FakeSandbox::default()
        .running(&theme_module(), [says("{\"template\":\"index\"}")])
        .placing(&theme_module(), &names);
    let answer = ask(&served, "/own/", now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{answer:?}");
    let placed = served.themes.sandbox.placed();
    let [Some(new), Some(old), None] = placed.as_slice() else {
        panic!("{placed:?}");
    };
    assert!(new.starts_with("/assets/new.css"), "{new}");
    assert!(old.starts_with("/assets/old.css"), "{old}");
}
