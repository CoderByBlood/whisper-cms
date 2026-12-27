//! Contract tests of `Visitors::resolve` for redirects (specs/015-redirects research R5), on
//! indexes rebuilt from a history.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::atomic::Ordering;

use application::index::IndexStore;
use application::visibility::Visitors;
use domain::address::{RequestPath, Resolution};
use domain::redirect::RedirectReason;
use jiff::Timestamp;
use testkit::content::sample_base;
use testkit::fakes::FakeIndexStore;

use crate::history::{History, SITE, post, published, target};
use crate::nth::Nth;

const HELLO: &str = "content/posts/hello.md";
const ABOUT: &str = "content/pages/about.md";
const CATEGORIES: &str = "content/taxonomies/categories.toml";

/// What `request` is answered with at `moment`, in words.
fn at(store: &FakeIndexStore, request: &str, moment: &str) -> String {
    let index = Nth {
        gates: None,
        index: store.open().unwrap(),
        left: usize::MAX.into(),
    };
    let moment: Timestamp = moment.parse().unwrap();
    let request = RequestPath::parse(request, sample_base()).unwrap();
    match Visitors::new(&index, moment).resolve(&request).unwrap() {
        Resolution::Found { target: found, .. } => {
            format!("found {} {}", target(&found.target), found.page.get())
        }
        Resolution::Redirect {
            to,
            target: found,
            permanent,
            reason,
        } => {
            let kind = if permanent { "permanent" } else { "temporary" };
            let to = to.written(sample_base());
            let to = to.strip_prefix("https://example.com").unwrap_or(&to);
            let found = found.map_or_else(
                || "nothing known".to_owned(),
                |found| format!("{} {}", target(&found.target), found.page.get()),
            );
            format!("{} {kind} {to} {found}", reason.as_str())
        }
        Resolution::File(file) => file.path(),
        Resolution::NotFound => "not found".to_owned(),
    }
}

/// What `request` is answered with in the middle of 2026, in words.
fn now(store: &FakeIndexStore, request: &str) -> String {
    at(store, request, "2026-07-01T00:00:00Z")
}

/// The index of the site with `commits`, the last `site.toml` of which is `site`.
fn index(site: &str, commits: &[&[(&str, &str)]]) -> FakeIndexStore {
    History::of(commits).index(site).0
}

/// [`SITE`] with `redirects`, each `from to` and options, such as `/a/ /b/ below temporary`.
fn declaring(redirects: &[&str]) -> String {
    redirects.iter().fold(SITE.to_owned(), |site, redirect| {
        let mut words = redirect.split(' ');
        let (from, to) = (words.next().unwrap(), words.next().unwrap());
        let options: String = words
            .map(|word| match word {
                "below" => "below = true\n",
                _ => "permanent = false\n",
            })
            .collect();
        format!("{site}[[redirects]]\nfrom = \"{from}\"\nto = \"{to}\"\n{options}")
    })
}

#[test]
fn an_old_address_leads_to_the_present_one_in_one_step() {
    let store = index(
        SITE,
        &[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &post("two", "Hi\n"))],
            &[(HELLO, &post("three", "Hi\n"))],
        ],
    );
    let there = "automatic permanent /2025/01/02/three/ post hello 1";
    assert_eq!(now(&store, "/2025/01/02/one/"), there);
    assert_eq!(now(&store, "/2025/01/02/two/"), there);
    // However it is written, as every address.
    assert_eq!(now(&store, "/2025/01/02/ONE?utm=1"), there);
    assert_eq!(now(&store, "/2025/01/02/three/"), "found post hello 1");
    // An item has no numbered pages, before and after.
    assert_eq!(now(&store, "/2025/01/02/one/page/2/"), "not found");
}

#[test]
fn what_visitors_see_at_an_address_wins_over_a_redirect_from_it() {
    let soon = published("slug = \"one\"\ndate = 2025-01-02T00:00:00Z", "New\n")
        .replace("2025-01-02T00:00:00Z", "2025-01-02T12:00:00Z");
    let store = index(
        SITE,
        &[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[
                (HELLO, &post("two", "Hi\n")),
                ("content/posts/new.md", &soon),
            ],
        ],
    );
    assert_eq!(now(&store, "/2025/01/02/one/"), "found post new 1");
    // While that item is hidden, the redirect answers, as if the item did not exist.
    assert_eq!(
        at(&store, "/2025/01/02/one/", "2025-01-02T11:00:00Z"),
        "automatic permanent /2025/01/02/two/ post hello 1"
    );
    assert_eq!(
        at(&store, "/2025/01/02/one/", "2024-01-01T00:00:00Z"),
        "not found"
    );
}

#[test]
fn a_target_visitors_do_not_see_is_not_found_and_the_first_they_see_is_taken() {
    let hidden = post("three", "Hi\n").replace("published", "draft");
    let store = index(
        SITE,
        &[
            &[
                ("site.toml", SITE),
                (HELLO, &post("one", "Hi\n")),
                ("content/posts/b.md", &post("b", "B\n")),
            ],
            &[(HELLO, &post("two", "Hi\n"))],
            &[("content/posts/b.md", &post("one", "B\n"))],
            &[
                ("content/posts/b.md", &post("b", "B\n")),
                ("content/posts/c.md", &post("gone", "C\n")),
            ],
            &[("content/posts/c.md", "")],
        ],
    );
    assert_eq!(
        now(&store, "/2025/01/02/one/"),
        "automatic permanent /2025/01/02/b/ post b 1"
    );
    // A deleted item's address, as any that names nothing.
    assert_eq!(now(&store, "/2025/01/02/gone/"), "not found");
    assert_eq!(now(&store, "/2025/01/02/never/"), "not found");
    // The last to leave it is hidden: the one before it answers.
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
        &[(HELLO, &post("two", "Hi\n"))],
        &[("content/posts/b.md", &post("one", "B\n"))],
        &[("content/posts/b.md", &hidden)],
    ]);
    let (store, _) = history.index(SITE);
    assert_eq!(
        now(&store, "/2025/01/02/one/"),
        "automatic permanent /2025/01/02/two/ post hello 1"
    );
    history.day(9, &[(HELLO, &hidden.replace("three", "four"))]);
    let (store, _) = history.index(SITE);
    assert_eq!(now(&store, "/2025/01/02/one/"), "not found");
}

/// Three posts in the category `rust`, two a page.
fn rust_posts() -> Vec<(String, String)> {
    (1..=3)
        .map(|day| {
            let fields = format!("date = 2025-01-0{day}T00:00:00Z\ncategories = [\"rust\"]");
            (
                format!("content/posts/{day}.md"),
                published(&fields, "Hi\n"),
            )
        })
        .collect()
}

const RUST: &str = "[[terms]]\npath = \"rust\"\nname = \"Rust\"\n";

/// The index of a site of [`rust_posts`] whose settings change from `before` to `after`.
fn rust_site(before: &str, after: &str) -> FakeIndexStore {
    let posts = rust_posts();
    let mut files: Vec<(&str, &str)> = posts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    files.extend([("site.toml", before), (CATEGORIES, RUST)]);
    index(after, &[&files, &[("site.toml", after)]])
}

#[test]
fn numbered_pages_of_an_old_archive_lead_to_the_same_pages() {
    let before = format!("{SITE}[permalinks]\nper_page = 2\npage_base = \"seite\"\n");
    let after = format!("{SITE}[permalinks]\nper_page = 2\ncategory_base = \"topics\"\n");
    let store = rust_site(&before, &after);
    for (request, expected) in [
        (
            "/category/rust/",
            "automatic permanent /topics/rust/ term categories rust 1",
        ),
        // With the present page base, and the one it had.
        (
            "/category/rust/page/2/",
            "automatic permanent /topics/rust/page/2/ term categories rust 2",
        ),
        (
            "/category/rust/seite/2/",
            "automatic permanent /topics/rust/page/2/ term categories rust 2",
        ),
        // Beyond the last page, as at the present address.
        ("/category/rust/page/3/", "not found"),
        ("/category/rust/seite/3/", "not found"),
        ("/topics/rust/page/3/", "not found"),
        // An address that stayed, with the former page base: of archives and listings, not items.
        ("/seite/2/", "automatic permanent /page/2/ listing posts 2"),
        (
            "/2025/seite/2/",
            "automatic permanent /2025/page/2/ Date { kind: Post, date: ArchiveDate { year: 2025, month: None, day: None } } 2",
        ),
        ("/2025/01/02/2/seite/1/", "not found"),
        ("/seite/3/", "not found"),
        ("/nothing/seite/2/", "not found"),
        ("/nothing/else/", "not found"),
        ("/topics/rust/page/2/", "found term categories rust 2"),
    ] {
        assert_eq!(now(&store, request), expected, "{request}");
    }
}

#[test]
fn a_declared_redirect_answers_from_its_address_or_everything_below() {
    let site = declaring(&[
        "/Old-Shop /about/",
        "/sale/ https://shop.example.net/winter/ temporary",
        "/docs/v1/ /docs/ below",
        "/docs/v1/install/ /about/",
        "/docs/v1/caf%C3%A9/ /about/ temporary",
        "/files/ https://files.example.net/ below",
        "/to-file/ /media/report.pdf",
    ]);
    let store = index(
        &site,
        &[&[
            ("site.toml", &site),
            (ABOUT, &published("", "About\n")),
            ("content/pages/docs.md", &published("", "Docs\n")),
            (
                "content/pages/docs/setup.md",
                &published("parent = \"docs\"", "Setup\n"),
            ),
        ]],
    );
    for (request, expected) in [
        ("/old-shop/", "declared permanent /about/ page about 1"),
        ("/OLD-SHOP", "declared permanent /about/ page about 1"),
        ("/old-shop/more/", "not found"),
        (
            "/sale/",
            "declared temporary https://shop.example.net/winter/ nothing known",
        ),
        ("/docs/v1/", "declared permanent /docs/ page docs 1"),
        (
            "/docs/v1/setup/",
            "declared permanent /docs/setup/ page docs/setup 1",
        ),
        // One from exactly the address comes before the one above it.
        (
            "/docs/v1/install/",
            "declared permanent /about/ page about 1",
        ),
        (
            "/docs/v1/cafe%CC%81/",
            "declared temporary /about/ page about 1",
        ),
        // The nearest above, and the rest of the path as the request has it.
        (
            "/docs/v1/install/more/",
            "declared permanent /docs/install/more/ nothing known",
        ),
        (
            "/files/a/b.png",
            "declared permanent https://files.example.net/a/b.png nothing known",
        ),
        // Nothing the site knows is there: answered as it was declared.
        (
            "/to-file/",
            "declared permanent /media/report.pdf nothing known",
        ),
        ("/media/report.pdf", "not found"),
    ] {
        assert_eq!(now(&store, request), expected, "{request}");
    }
}

#[test]
fn a_declared_redirect_is_followed_to_the_last_address() {
    let site = declaring(&[
        "/a/ /b/",
        "/b/ /c/ temporary",
        "/c/ /2025/01/02/one/",
        "/d/ /c/",
        "/e/ /ABOUT",
        "/x/ /y/",
        "/y/ /z/",
        "/out/ /away/ temporary",
        "/away/ https://example.net/",
    ]);
    let store = index(
        &site,
        &[
            &[
                ("site.toml", &site),
                (HELLO, &post("one", "Hi\n")),
                (ABOUT, &published("", "About\n")),
            ],
            &[(HELLO, &post("two", "Hi\n"))],
        ],
    );
    for (request, expected) in [
        // Through an automatic one; for now when one of them is.
        ("/a/", "declared temporary /2025/01/02/two/ post hello 1"),
        ("/d/", "declared permanent /2025/01/02/two/ post hello 1"),
        ("/e/", "declared permanent /about/ page about 1"),
        ("/x/", "declared permanent /z/ nothing known"),
        (
            "/out/",
            "declared temporary https://example.net/ nothing known",
        ),
    ] {
        assert_eq!(now(&store, request), expected, "{request}");
    }
}

#[test]
fn content_comes_before_a_declared_redirect_and_that_before_an_automatic_one() {
    let site = declaring(&["/section/ /about/ below", "/2025/01/02/one/ /about/"]);
    let store = index(
        &site,
        &[
            &[
                ("site.toml", SITE),
                (HELLO, &post("one", "Hi\n")),
                (ABOUT, &published("", "About\n")),
                ("content/pages/section.md", &published("", "Section\n")),
                (
                    "content/pages/section/kept.md",
                    &published("parent = \"section\"", "Kept\n"),
                ),
            ],
            &[
                ("site.toml", &site),
                (HELLO, &post("two", "Hi\n")),
                (
                    "content/pages/section.md",
                    &published("slug = \"moved\"", "Section\n"),
                ),
                (
                    "content/pages/kept.md",
                    &published("slug = \"elsewhere\"", "Other\n"),
                ),
            ],
        ],
    );
    assert_eq!(
        now(&store, "/2025/01/02/one/"),
        "declared permanent /about/ page about 1"
    );
    assert_eq!(
        now(&store, "/section/kept/"),
        "declared permanent /about/kept/ nothing known"
    );
    assert_eq!(now(&store, "/moved/kept/"), "found page section/kept 1");
}

#[test]
fn the_numbered_pages_of_an_old_archive_stay_automatic_beside_a_declared_redirect() {
    let before = format!("{SITE}[permalinks]\nper_page = 2\n");
    let after = format!(
        "{SITE}[permalinks]\nper_page = 2\ncategory_base = \"topics\"\n\
         [[redirects]]\nfrom = \"/category/rust/\"\nto = \"/2025/\"\n"
    );
    let store = rust_site(&before, &after);
    assert_eq!(
        now(&store, "/category/rust/page/2/"),
        "automatic permanent /topics/rust/page/2/ term categories rust 2"
    );
    assert!(now(&store, "/category/rust/").starts_with("declared permanent /2025/ "));
}

#[test]
fn a_request_that_repeats_a_redirected_path_too_often_is_not_found() {
    let site = declaring(&["/blog/ / below"]);
    let store = index(
        &site,
        &[&[("site.toml", &site), (HELLO, &post("one", "Hi\n"))]],
    );
    let repeated = |times: usize| format!("/{}2025/01/02/one/", "blog/".repeat(times));
    let there = "declared permanent /2025/01/02/one/ post hello 1";
    assert_eq!(now(&store, &repeated(1)), there);
    assert_eq!(now(&store, &repeated(10)), there);
    assert_eq!(now(&store, &repeated(11)), "not found");
}

#[test]
fn the_reason_of_an_address_written_otherwise_stays_canonical() {
    let store = index(
        SITE,
        &[&[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))]],
    );
    let expected = format!(
        "{} permanent /2025/01/02/one/ post hello 1",
        RedirectReason::Canonical.as_str()
    );
    assert_eq!(now(&store, "/2025/01/02/ONE"), expected);
}

#[test]
fn a_read_that_fails_fails_the_answer_whichever_it_is() {
    let before = format!("{SITE}[permalinks]\nper_page = 2\npage_base = \"seite\"\n");
    let after = format!(
        "{SITE}[permalinks]\nper_page = 2\ncategory_base = \"topics\"\n\
         [[redirects]]\nfrom = \"/a/\"\nto = \"/category/rust/\"\n"
    );
    let store = rust_site(&before, &after);
    let moment: Timestamp = "2026-07-01T00:00:00Z".parse().unwrap();
    for request in [
        "/a/",
        "/category/rust/",
        "/category/rust/page/2/",
        "/category/rust/seite/2/",
        "/2025/seite/2/",
        "/nothing/seite/2/",
        "/2025/01/",
    ] {
        let request = RequestPath::parse(request, sample_base()).unwrap();
        let mut index = Nth {
            gates: None,
            index: store.open().unwrap(),
            left: usize::MAX.into(),
        };
        let expected = Visitors::new(&index, moment).resolve(&request).unwrap();
        let reads = usize::MAX - index.left.load(Ordering::Relaxed);
        assert!(reads > 1);
        for left in 0..reads {
            index.left.store(left, Ordering::Relaxed);
            assert_eq!(
                Visitors::new(&index, moment).resolve(&request),
                Err(Nth::<()>::failure())
            );
        }
        index = Nth {
            left: reads.into(),
            ..index
        };
        assert_eq!(
            Visitors::new(&index, moment).resolve(&request),
            Ok(expected)
        );
    }
}
