//! What becomes of a theme's answer (specs/025-theme-runtime US1, FR-014 to FR-018).

use application::proposals::Made;
use application::serving::Answer;
use application::themes::{ActiveTheme, SitePage};
use domain::feed::FeedFormat;
use domain::proposal::AddedHeader;
use domain::template::TemplateName;
use domain::template::Value;
use domain::theme::PageKind;
use testkit::fakes::{FakeSandbox, site_page};

use crate::history::{SITE, published};
use crate::served::themes;
use crate::served::{BLOG, Served, ask};
use crate::themed::{
    called, choosing, now, post, rendered, says, site, site_at, site_with, theme_module, themed,
    with_context,
};

fn files() -> [(&'static str, String); 4] {
    let news = "[[terms]]\npath = \"news\"\nname = \"News\"\n";
    [
        ("content/taxonomies/categories.toml", news.to_owned()),
        (
            "content/posts/a.md",
            post("A", 2, "categories = [\"news\"]", "Hi\n"),
        ),
        ("content/pages/about.md", published("", "Us\n")),
        ("content/recipes/soup.md", post("Soup", 3, "", "Hot\n")),
    ]
}

/// The site of these tests with `routes`, whose theme answers `json`.
fn answering(routes: &[&str], json: &str) -> Served {
    let files = files();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let sandbox = FakeSandbox::default().running(&theme_module(), [says(json)]);
    themed(site(&files), routes, sandbox)
}

const POST: &str = r#"{"template":"post"}"#;

fn page(answer: Answer) -> SitePage {
    match answer {
        Answer::Page(page) => page,
        other => {
            assert_eq!(format!("{other:?}"), "a page of the theme");
            site_page("")
        }
    }
}

#[test]
fn each_kind_of_page_has_its_route_and_the_rest_the_fallback() {
    let routes = [
        "GET home",
        "GET post",
        "GET page",
        "GET item:recipes",
        "GET listing:recipes",
        "GET archive:categories",
        "GET author-archive",
        "GET date-archive",
        "GET search",
        "GET not-found",
        "GET fallback",
    ];
    let requests = [
        "/",
        "/2026/01/02/a/",
        "/about/",
        "/recipes/soup/",
        "/recipes/",
        "/category/news/",
        "/author/ana/",
        "/2026/",
        "/search/?q=soup",
        "/nothing/",
    ];
    let served = answering(&routes, POST);
    for (number, request) in requests.iter().enumerate() {
        let shown = page(ask(&served, request, now()).unwrap());
        assert_eq!(called(&served).0, number, "{request}");
        let status = if *request == "/nothing/" { 404 } else { 200 };
        assert_eq!(shown.status, status, "{request}");
    }
    let served = answering(&["GET post", "GET fallback"], POST);
    for request in requests {
        ask(&served, request, now()).unwrap();
        let number = usize::from(request != "/2026/01/02/a/");
        assert_eq!(called(&served).0, number, "{request}");
    }
}

#[test]
fn an_answer_sets_the_status_the_headers_and_the_template() {
    let json = r#"{"template":"other","status":410,"headers":[["Cache-Control","max-age=60"]]}"#;
    let served = answering(&["GET fallback"], json);
    let shown = page(ask(&served, "/", now()).unwrap());
    let headers: Vec<_> = shown
        .headers
        .iter()
        .map(|header| (header.name(), header.value()))
        .collect();
    assert_eq!((shown.status, shown.html.as_str()), (410, "other"));
    assert_eq!(headers, [("cache-control", "max-age=60")]);
    assert_eq!(caching(&shown), ["max-age=60"]);
}

/// Every `Cache-Control` that is sent with `page`.
fn caching(page: &SitePage) -> Vec<&str> {
    let sent = page.sent_headers();
    let sent = sent.filter(|(name, _)| *name == "cache-control");
    sent.map(|(_, value)| value).collect()
}

/// That of the theme, or else of a plugin, takes the place of the page's own; another header does not.
#[test]
fn a_page_is_sent_with_one_cache_control() {
    let own = site_page("");
    let [caching_of_page] = caching(&own)[..] else {
        panic!("{own:?}");
    };
    let with = |name: &str, value: &str| SitePage {
        added: vec![AddedHeader::new(name, value).unwrap()],
        ..own.clone()
    };
    let other = with("Content-Security-Policy", "img-src 'self'");
    assert_eq!(caching(&other), [caching_of_page]);
    assert_eq!(caching(&with("Cache-Control", "max-age=5")), ["max-age=5"]);
}

#[test]
fn proposals_for_a_page_do_not_apply_to_a_feed_that_takes_none() {
    let mut page = site_page("");
    assert!(matches!(page.made(), Made::Page(_)));
    page.kind = Some(PageKind::Feed(FeedFormat::Rss));
    page.feed = None;
    assert!(matches!(page.made(), Made::Other));
}

#[test]
fn a_context_has_the_values_of_the_host_in_their_places() {
    let context = r#"{"template":"post","context":{"title":"Mine",
        "body":{"$value":"found.item.body"},
        "deep":[{"in":[{"$value":"lookup.1.items.0.title"},{"$value":"found.item.image"}]}],
        "lost":{"$value":"lookup.2"},"empty":null}}"#;
    let files = files();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let lookups = [r#"{"items":"recipes"}"#, r#"{"item":"/no/"}"#];
    let sandbox = FakeSandbox::default()
        .asking(&theme_module(), &lookups)
        .running(&theme_module(), [says(context)]);
    let served = themed(site(&files), &["GET fallback"], sandbox);
    page(ask(&served, "/2026/01/02/a/", now()).unwrap());
    let (name, Value::Fields(context)) = rendered(&served) else {
        panic!("a context has names");
    };
    assert_eq!(name.as_str(), "post");
    let names: Vec<&str> = context.keys().map(AsRef::as_ref).collect();
    assert_eq!(names, ["body", "deep", "discovery", "site", "title"]);
    assert!(matches!(context.get("body"), Some(Value::Html(_))));
    let soup = Value::list([Value::text("Soup")]);
    let deep = Value::list([Value::fields([("in", soup)])]);
    assert_eq!(context.get("deep"), Some(&deep));
}

#[test]
fn a_handler_can_give_a_site_of_its_own() {
    let served = answering(
        &["GET fallback"],
        r#"{"template":"post","context":{"site":"Mine","discovery":1}}"#,
    );
    page(ask(&served, "/", now()).unwrap());
    let expected = Value::fields([
        ("site", Value::text("Mine")),
        ("discovery", Value::Integer(1)),
    ]);
    assert_eq!(rendered(&served).1, expected);
}

#[test]
fn a_theme_redirects_only_within_the_site() {
    let blog = |to: &str, permanent: bool| {
        let json = format!(r#"{{"redirect":"{to}","permanent":{permanent}}}"#);
        let sandbox = FakeSandbox::default().running(&theme_module(), [says(&json)]);
        let served = themed(site_at(BLOG, &[]), &["GET fallback"], sandbox);
        ask(&served, "/blog/x/?kept=no", now()).unwrap()
    };
    for (to, permanent) in [("/blog/", true), ("/blog/a/?q=1", false)] {
        assert_eq!(
            blog(to, permanent),
            Answer::Detour {
                location: to.to_owned(),
                permanent,
                route: Some("fallback".to_owned()),
            }
        );
    }
    for elsewhere in ["/", "/other/", "/blog/../other/", "//example.org/"] {
        let answer = blog(elsewhere, true);
        assert!(
            matches!(&answer, Answer::BuiltIn(page) if page.status == 404),
            "{answer:?}"
        );
    }
}

#[test]
fn an_address_of_the_theme_s_own_has_its_segments() {
    let routes = ["GET fallback", "GET /projects/{name}/"];
    let served = answering(&routes, POST);
    let shown = page(ask(&served, "/projects/boat/?x", now()).unwrap());
    assert_eq!(shown.status, 200);
    let (number, request, found) = called(&served);
    assert_eq!((number, found.as_str()), (1, r#"{"kind":"address"}"#));
    for part in [
        r#""found":"address""#,
        r#""route":"/projects/{name}/""#,
        r#""segments":{"name":"boat"}"#,
    ] {
        assert!(request.contains(part), "{part}: {request}");
    }
    // Written otherwise, it is redirected there, and no handler runs.
    for written in ["/Projects/boat", "/projects/boat", "/projects/bo%61t/"] {
        assert_eq!(
            ask(&served, &format!("{written}?x"), now()).unwrap(),
            Answer::Redirect {
                location: "/projects/boat/?x".to_owned(),
                permanent: true
            },
            "{written}"
        );
    }
    assert_eq!(served.themes.sandbox.calls().len(), 1);
    page(ask(&served, "/projects/a/b/", now()).unwrap());
    assert_eq!(called(&served).0, 0);
}

#[test]
fn redirects_and_malformed_addresses_run_no_handler() {
    let served = answering(&["GET fallback"], POST);
    for request in ["/ABOUT", "/a//b"] {
        let answer = ask(&served, request, now()).unwrap();
        assert!(matches!(
            answer,
            Answer::Redirect { .. } | Answer::Malformed
        ));
    }
    assert_eq!(served.themes.sandbox.calls(), []);
}

#[test]
fn only_an_installed_theme_is_active() {
    let mut loaded = application::extensions::LoadedExtensions::<Vec<u8>, ()>::default();
    let id = domain::policy::ExtensionId::parse("acme/plain").unwrap();
    let served = themed(site(&[]), &["GET fallback"], FakeSandbox::default());
    let base = served.site.base_address();
    assert!(ActiveTheme::of(&mut loaded, &id, base).is_none());
    let theme = served.themes.active.as_ref().unwrap();
    assert_eq!(theme.id(), &id);
    assert_eq!(theme.routes().all().len(), 1);
    assert!(theme.assets().get("css/site.css").is_some());
}

#[test]
fn a_context_without_names_is_no_answer() {
    let sandbox = FakeSandbox::default().running(&theme_module(), [with_context("[]")]);
    let served = themed(site(&[]), &["GET fallback"], sandbox);
    assert!(matches!(ask(&served, "/", now()), Ok(Answer::BuiltIn(_))));
}

/// specs/032-default-theme US3, contracts/host-interface.md, *Names*.
const HIERARCHY: &str = "[templates]\nhierarchy = true\n";

/// The site of these tests, through a theme with `templates` that leaves the choice to the host.
fn hierarchy(templates: &[&str]) -> Served {
    let files = files();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    choosing(site(&files), &["GET fallback"], templates, HIERARCHY)
}

#[test]
fn the_most_specific_template_that_the_theme_has_shows_the_page() {
    let pages = [
        ("/", &["home"][..]),
        (
            "/2026/01/02/a/",
            &["single-post-a", "single-post", "single", "singular"],
        ),
        ("/about/", &["page-about", "page", "singular"]),
        (
            "/recipes/soup/",
            &[
                "single-recipes-soup",
                "single-recipes",
                "single",
                "singular",
            ],
        ),
        ("/recipes/", &["archive-recipes", "archive"]),
        ("/category/news/", &["category-news", "category", "archive"]),
        ("/author/ana/", &["author-ana", "author", "archive"]),
        ("/2026/", &["date", "archive"]),
        ("/search/?q=soup", &["search"]),
        ("/nothing/", &["404"]),
    ];
    for (address, names) in pages {
        // Each time without the one that was used before.
        for from in 0..=names.len() {
            let expected = names.get(from).copied().unwrap_or("index");
            let templates: Vec<&str> = names.iter().skip(from).copied().chain(["index"]).collect();
            let shown = page(ask(&hierarchy(&templates), address, now()).unwrap());
            assert_eq!(shown.html, expected, "{address}");
            let status = if address == "/nothing/" { 404 } else { 200 };
            assert_eq!(shown.status, status);
        }
    }
}

/// The page `about` of a site whose settings end with `more` asks for `template`, as does the item `soup`,
/// and so does the post.
fn asking_for(template: &str, more: &str, templates: &[&str], offers: &str) -> Served {
    let ask = format!("template = \"{template}\"");
    let files = [
        ("content/posts/a.md", post("A", 2, &ask, "Hi\n")),
        ("content/pages/about.md", published(&ask, "Us\n")),
        ("content/recipes/soup.md", post("Soup", 3, &ask, "Hot\n")),
    ];
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let manifest = format!("{HIERARCHY}{offers}");
    choosing(
        site_with(SITE, more, &files),
        &["GET fallback"],
        templates,
        &manifest,
    )
}

/// specs/032-default-theme FR-037: authors choose from what the theme offers, and only for such items.
#[test]
fn an_item_is_shown_with_the_template_that_it_asks_for_if_it_is_offered() {
    let offered = |kinds: &str| {
        format!("[templates.offers.landing]\nname = \"Landing\"\nkinds = [{kinds}]\n")
    };
    let named = [
        "index",
        "landing",
        "page-about",
        "single-post-a",
        "single-recipes-soup",
    ];
    let shown = |template: &str, offers: &str| {
        let served = asking_for(template, "", &named, offers);
        ["/about/", "/2026/01/02/a/", "/recipes/soup/"]
            .map(|address| page(ask(&served, address, now()).unwrap()).html)
    };
    let own = ["page-about", "single-post-a", "single-recipes-soup"];
    assert_eq!(
        shown("landing", &offered("\"page\"")),
        ["landing", own[1], own[2]]
    );
    assert_eq!(
        shown("landing", &offered("\"post\"")),
        [own[0], "landing", own[2]]
    );
    assert_eq!(
        shown("landing", &offered("\"item\"")),
        [own[0], own[1], "landing"]
    );
    let recipes = offered("\"page\", \"item:recipes\"");
    assert_eq!(shown("landing", &recipes), ["landing", own[1], "landing"]);
    assert_eq!(shown("landing", &offered("\"item:docs\"")), own);
    // The theme has the template and does not offer it, or was changed for one without it.
    assert_eq!(shown("index", &offered("\"page\"")), own);
    assert_eq!(shown("landing", ""), own);
    assert_eq!(shown("gone", &offered("\"page\"")), own);
    // At the home address, the template of the front page is before it.
    let front = "[front_page]\npage = \"about\"\n";
    let page_only = offered("\"page\"");
    for (templates, expected) in [
        (&["index", "landing", "front-page"][..], "front-page"),
        (&["index", "landing", "page-about"], "landing"),
    ] {
        let served = asking_for("landing", front, templates, &page_only);
        assert_eq!(page(ask(&served, "/", now()).unwrap()).html, expected);
    }
}

#[test]
fn a_theme_leaves_the_choice_only_where_there_is_one() {
    // The manifest does not say that it does, though there is a template that would fit.
    let served = choosing(site(&[]), &["GET fallback"], &["index"], "");
    assert!(matches!(ask(&served, "/", now()), Ok(Answer::BuiltIn(_))));
    // It has a template for other pages only. What it lost, a check would have told.
    let served = choosing(
        site(&[]),
        &["GET fallback", "GET /own/"],
        &["index"],
        HIERARCHY,
    );
    assert_eq!(page(ask(&served, "/no/", now()).unwrap()).html, "index");
    // An address of the theme's own has no step.
    let own = ask(&served, "/own/", now()).unwrap();
    assert!(!matches!(own, Answer::Page(_)), "{own:?}");
}

/// FR-021: what the check of a package would have refused is a failure of the theme, as any other.
#[test]
fn a_page_that_no_template_fits_is_shown_as_the_built_in_one() {
    let mut served = hierarchy(&["index"]);
    let index = TemplateName::new("index").unwrap();
    themes(&mut served).engine = served.themes.engine.clone().forgetting(&index);
    for _ in 0..5 {
        assert!(matches!(ask(&served, "/", now()), Ok(Answer::BuiltIn(_))));
    }
    assert_eq!(served.themes.sandbox.calls().len(), 5);
    // The failures count.
    assert!(matches!(ask(&served, "/", now()), Ok(Answer::BuiltIn(_))));
    assert_eq!(served.themes.sandbox.calls().len(), 5);
}
