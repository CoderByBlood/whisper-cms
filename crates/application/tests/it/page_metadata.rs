//! What each kind of page tells search engines (specs/038-sitemaps-discovery FR-018, research R12).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::atomic::Ordering;

use application::extensions::RequestFacts;
use application::proposals::BeforePage;
use application::serving::{AnswerError, Answers as _};
use domain::proposal::{Detour, ErrorStatus};
use domain::template::Value;
use testkit::fakes::FakeSandbox;

use crate::history::{SITE, published};
use crate::served::{Served, ask};
use crate::themed::{
    now, post, rendered, site, site_at, site_with, theme_module, themed, with_context,
};

const LARGE: &str = "max-image-preview:large";

fn files() -> Vec<(String, String)> {
    let posts = (1..=11).map(|day| {
        let path = format!("content/posts/a{day}.md");
        (path, post("A", day, "tags = [\"new\"]", "Hi\n"))
    });
    let others = [
        ("content/pages/about.md", published("", "Us\n")),
        ("content/recipes/soup.md", post("Soup", 3, "", "Hot\n")),
    ];
    let others = others.map(|(path, text)| (path.to_owned(), text));
    posts.chain(others).collect()
}

fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    let files = files.iter();
    files
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect()
}

/// `served` through a theme that shows everything, also at an address of its own.
fn with_theme(served: Served) -> Served {
    let sandbox = FakeSandbox::default().running(&theme_module(), [with_context("{}")]);
    themed(served, &["GET fallback", "GET /own/"], sandbox)
}

/// The canonical address and the rule for search engines that the page at `request` got.
fn told(served: &Served, request: &str) -> (Option<String>, Option<String>) {
    ask(served, request, now()).unwrap();
    parts(served)
}

fn parts(served: &Served) -> (Option<String>, Option<String>) {
    let discovery = rendered(served).1.part("discovery").cloned().unwrap();
    let text = |name: &str| match discovery.part(name) {
        Some(Value::Text(text)) => Some(text.to_string()),
        _ => None,
    };
    let (canonical, robots) = (text("canonical"), text("robots"));
    let Some(Value::Html(head)) = discovery.part("head") else {
        return (None, Some("no head".to_owned()));
    };
    // The one line says the same.
    assert_eq!(
        head.as_str().contains("rel=\"canonical\""),
        canonical.is_some()
    );
    assert_eq!(head.as_str().contains("name=\"robots\""), robots.is_some());
    (canonical, robots)
}

#[test]
fn each_page_tells_its_own_address_and_never_what_was_asked_for() {
    let files = files();
    let files = borrowed(&files);
    for base in ["https://example.com/", "https://example.com/blog/"] {
        let path = base.trim_start_matches("https://example.com");
        for served in [site_at(base, &files), with_theme(site_at(base, &files))] {
            for page in [
                "",
                "page/2/",
                "2026/01/02/a2/",
                "about/",
                "recipes/soup/",
                "recipes/",
                "tag/new/",
                "tag/new/page/2/",
                "author/ana/",
                "2026/",
                "2026/01/02/",
            ] {
                for query in ["", "?utm_source=x&canonical=https://b.example/"] {
                    let (canonical, robots) = told(&served, &format!("{path}{page}{query}"));
                    assert_eq!(canonical, Some(format!("{base}{page}")), "{query}");
                    assert_eq!(robots.as_deref(), Some(LARGE), "{page}");
                }
            }
            let (canonical, robots) = told(&served, &format!("{path}search/?q=a"));
            assert_eq!((canonical, robots.as_deref()), (None, Some("noindex")));
            for nothing in ["nothing/", "page/3/"] {
                assert_eq!(told(&served, &format!("{path}{nothing}")), (None, None));
            }
        }
    }
    let served = with_theme(site(&files));
    assert_eq!(told(&served, "/own/"), (None, Some(LARGE.to_owned())));
}

#[test]
fn a_chosen_front_page_has_the_home_address() {
    let files = files();
    let served = site_with(SITE, "[front_page]\npage = \"about\"\n", &borrowed(&files));
    let home = Some("https://example.com/".to_owned());
    assert_eq!(told(&served, "/").0, home);
}

#[test]
fn where_search_engines_are_kept_out_each_page_says_so() {
    let files = files();
    let off = "[discovery]\nsearch_engines = false\n";
    let served = || site_with(SITE, off, &borrowed(&files));
    for served in [served(), with_theme(served())] {
        for page in ["/", "/about/", "/search/?q=a", "/nothing/"] {
            let robots = told(&served, page).1;
            assert_eq!(robots.as_deref(), Some("noindex, nofollow"), "{page}");
        }
        assert_eq!(told(&served, "/nothing/").0, None);
        assert_eq!(
            told(&served, "/about/").0.as_deref(),
            Some("https://example.com/about/")
        );
    }
}

#[test]
fn a_page_that_a_plugin_made_an_error_tells_no_address() {
    let files = files();
    let served = with_theme(site(&borrowed(&files)));
    let finding = served.find("/about/", None, now()).unwrap();
    let before = BeforePage {
        detour: Some(Detour::Status(ErrorStatus::new(410).unwrap())),
        ..BeforePage::default()
    };
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: "/about/".to_owned(),
        query: None,
        headers: Vec::new(),
    };
    served.answer(finding, &before, asked, now()).unwrap();
    assert_eq!(parts(&served), (None, None));
}

#[test]
fn a_feed_gets_none_and_the_value_of_a_theme_wins() {
    let files = files();
    let files = borrowed(&files);
    let served = site(&files);
    ask(&served, "/feed/", now()).unwrap();
    assert_eq!(rendered(&served).1.part("discovery"), None);

    let own = with_context(r#"{"discovery":"mine"}"#);
    let sandbox = FakeSandbox::default().running(&theme_module(), [own]);
    let served = themed(site(&files), &["GET fallback"], sandbox);
    ask(&served, "/about/", now()).unwrap();
    let mine = Value::text("mine");
    assert_eq!(rendered(&served).1.part("discovery"), Some(&mine));
}

#[test]
fn an_index_that_cannot_be_read_gives_no_page() {
    let files = files();
    let files = borrowed(&files);
    for served in [site(&files), with_theme(site(&files))] {
        for page in ["/", "/tag/new/"] {
            let left = &served.index.left;
            // What is kept is made first.
            left.store(1_000, Ordering::Relaxed);
            ask(&served, page, now()).unwrap();
            left.store(1_000, Ordering::Relaxed);
            ask(&served, page, now()).unwrap();
            let reads = 1_000 - left.load(Ordering::Relaxed);
            for good in 0..reads {
                left.store(good, Ordering::Relaxed);
                let answer = ask(&served, page, now());
                assert!(
                    matches!(answer, Err(AnswerError::Index(_))),
                    "{page}: {good}"
                );
            }
        }
    }
}
