//! A site whose index fails at any one read is told as such, whatever was asked, and never taken for
//! the theme's failure, or for something that is not there (specs/025-theme-runtime FR-010, FR-012).

use std::sync::atomic::Ordering;

use application::serving::{Answer, AnswerError};
use testkit::fakes::FakeRenderedItems;

use crate::history::published;
use crate::served::{Served, ask};
use crate::themed::{asking, now, post, site};

/// A site with something of every kind that a page or a lookup shows.
fn full() -> Served {
    let topics = "[[terms]]\npath = \"food\"\nname = \"Food\"\n\
                  [[terms]]\npath = \"food/hot\"\nname = \"Hot\"\n";
    let soup = "topics = [\"food/hot\"]\n[fields]\nservings = 2\nbest = \"recipes/b\"\nrelated = [\"recipes/b\"]";
    site(&[
        ("content/taxonomies/topics.toml", topics),
        ("content/recipes/a.md", &post("A", 2, soup, "Hi\n")),
        ("content/recipes/b.md", &post("B", 3, "", "Hi\n")),
        (
            "content/posts/p.md",
            &post("P", 4, "topics = [\"food\"]", "Hi\n"),
        ),
        ("content/docs/top.md", &published("", "Top\n")),
        (
            "content/docs/inner.md",
            &published("parent = \"top\"", "Inner\n"),
        ),
    ])
}

/// How many reads `served` needs to answer `request`: with any fewer, it is an error, and none of them
/// is a failure of the theme, which answers at last. Nothing read before is remembered, which would
/// save a later try the reads that are to fail.
fn at_each_read(served: &mut Served, request: &str) -> usize {
    for left in 0.. {
        served.rendered = FakeRenderedItems::new(1 << 20);
        served.index.left.store(left, Ordering::Relaxed);
        match ask(served, request, now()) {
            Ok(answer) => {
                let expected = if request == "/nothing/" { 404 } else { 200 };
                let good = matches!(&answer, Answer::Page(page) if page.status == expected);
                assert!(good, "{request}: {answer:?}");
                return left;
            }
            Err(error) => assert!(
                matches!(error, AnswerError::Index(_)),
                "{request} after {left}: {error:?}"
            ),
        }
    }
    0
}

#[test]
fn a_page_whose_site_cannot_be_read_is_an_error_at_every_read() {
    for request in [
        "/",
        "/recipes/",
        "/recipes/a/",
        "/2026/01/04/p/",
        "/docs/top/inner/",
        "/topics/food/hot/",
        "/2026/01/",
        "/author/ana/",
        "/nothing/",
    ] {
        let mut served = asking(full(), &[]);
        assert!(at_each_read(&mut served, request) > 0, "{request}");
    }
}

#[test]
fn a_lookup_in_a_site_that_cannot_be_read_is_an_error_at_every_read() {
    for lookup in [
        r#"{"item":"/recipes/a/","body":true}"#,
        r#"{"item":"/docs/top/inner/"}"#,
        r#"{"items":"recipes","bodies":true}"#,
        r#"{"items":"recipes","term":"topics:food/hot"}"#,
        r#"{"items":"recipes","author":"ana"}"#,
        r#"{"items":"recipes","date":"2026-01"}"#,
        r#"{"items":"recipes","fields":[["servings","=",2]]}"#,
    ] {
        let mut served = asking(full(), &[lookup]);
        let reads = at_each_read(&mut served, "/nothing/");
        assert!(reads > 1, "{lookup}");
    }
}
