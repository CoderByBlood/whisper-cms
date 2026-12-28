//! The pages that a new instance has to show (specs/040-blue-green-swaps FR-007, FR-026, research R6).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::atomic::Ordering;
use std::time::Duration;

use application::extensions::Invocation;
use application::index::IndexError;
use application::serving::{Answer, Sample, SampleKind, Unshown, samples, try_pages};
use application::themes::SitePage;
use application::visibility::Visitors;
use domain::content::{ContentKind, TaxonomySlug};
use domain::extension::Ending;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeSandbox, page, site_page};

use crate::history::SITE;
use crate::served::{BLOG, Served, ask};
use crate::themed::{now, post, says, site_at, site_with, theme_module, themed};

const TOP: &str = "https://example.com/";

/// The site at `base` with `files`, which names a theme.
fn site(base: &str, files: &[(&str, &str)]) -> Served {
    let first = SITE.replace(TOP, base);
    let named = first.replace("time_zone", "theme = \"acme/plain\"\ntime_zone");
    site_with(&named, "", files)
}

/// The samples of `served` at `moment`.
fn all(served: &Served, moment: Timestamp) -> Result<Vec<Sample>, IndexError> {
    samples(&Visitors::new(&served.index, moment), &served.site)
}

/// Those, each as its kind and path.
fn of(served: &Served, moment: Timestamp) -> Vec<(String, String)> {
    let all = all(served, moment).unwrap().into_iter();
    all.map(|sample| (sample.kind.to_string(), sample.path))
        .collect()
}

const TOPICS: &str =
    "[[terms]]\npath = \"aa\"\nname = \"A\"\n[[terms]]\npath = \"zz\"\nname = \"Z\"\n";
const CATEGORIES: &str = "[[terms]]\npath = \"news\"\nname = \"News\"\n";

#[test]
fn a_site_has_one_of_each_kind_that_visitors_see() {
    // Only a draft has the first topic.
    let hidden = post("Hidden", 9, "topics = [\"aa\"]", "x").replace("published", "draft");
    let later = post("Later", 9, "", "x").replace("2026-01-09", "2027-01-09");
    let first = post(
        "First",
        1,
        "topics = [\"zz\"]\ncategories = [\"news\"]",
        "x",
    );
    let last = post("Last", 2, "", "x");
    let recipe = post("Soup", 3, "", "x");
    let served = site(
        BLOG,
        &[
            ("content/taxonomies/topics.toml", TOPICS),
            ("content/taxonomies/categories.toml", CATEGORIES),
            ("content/posts/hidden.md", &hidden),
            ("content/posts/later.md", &later),
            ("content/posts/first.md", &first),
            ("content/posts/last.md", &last),
            ("content/recipes/soup.md", &recipe),
        ],
    );
    let expected = [
        ("the front page", "/blog/"),
        ("a listing", "/blog/docs/"),
        ("an item of `posts`", "/blog/2026/01/02/last/"),
        ("an item of `recipes`", "/blog/recipes/soup/"),
        ("an archive of `categories`", "/blog/category/news/"),
        ("an archive of `topics`", "/blog/topics/zz/"),
        ("the search page", "/blog/search/"),
        (
            "the page for an address where nothing is",
            "/blog/whisper-sample-of-an-address-where-nothing-is/",
        ),
    ];
    let found = of(&served, now());
    let found = found.iter();
    let found: Vec<_> = found
        .map(|(kind, path)| (kind.as_str(), path.as_str()))
        .collect();
    assert_eq!(found, expected);
    // Later the last is another one.
    let year = "2028-01-01T00:00:00Z".parse().unwrap();
    let item = &of(&served, year)[2];
    assert!(item.1.ends_with("/later/"), "{item:?}");
}

#[test]
fn an_empty_site_has_few() {
    let found = of(&site(TOP, &[]), now()).into_iter();
    let kinds: Vec<_> = found.map(|(kind, _)| kind).collect();
    assert_eq!(
        kinds,
        [
            "the front page",
            "a listing",
            "the search page",
            "the page for an address where nothing is"
        ]
    );
}

/// Such a site wants the built-in pages, which nothing can be wrong with.
#[test]
fn a_site_without_a_theme_has_none() {
    let text = post("A", 1, "", "x");
    let served = site_at(TOP, &[("content/posts/a.md", &text)]);
    assert_eq!(all(&served, now()), Ok(vec![]));
}

/// Wherever reading the index fails, that is an error.
#[test]
fn an_index_that_cannot_be_read_is_an_error() {
    let text = post("A", 1, "tags = [\"a\"]", "x");
    let served = site(TOP, &[("content/posts/a.md", &text)]);
    let expected = all(&served, now()).unwrap();
    let mut left = 0;
    loop {
        served.index.left.store(left, Ordering::Relaxed);
        match all(&served, now()) {
            Ok(found) => break assert_eq!(found, expected),
            Err(error) => assert!(matches!(error, IndexError::Damaged { .. }), "{error:?}"),
        }
        left += 1;
    }
    assert!(left > 4, "{left}");
}

fn sample(kind: SampleKind, path: &str) -> Sample {
    Sample {
        kind,
        path: path.to_owned(),
    }
}

/// Every answer of the new site against every one of the old.
#[test]
fn only_what_the_old_site_shows_must_be_shown() {
    let built_in = SitePage {
        route: None,
        ..site_page("built-in")
    };
    let failed = Answer::ThemeFailed {
        reason: "no such template".to_owned(),
    };
    let leads = Answer::Detour {
        location: "/x/".to_owned(),
        permanent: false,
        route: None,
    };
    let answers = [
        (page("shown"), true),
        (leads, true),
        (Answer::BuiltIn(built_in), false),
        (failed, false),
        (Answer::NotFound, false),
        (Answer::Malformed, false),
    ];
    // They need not be at the same address, only of the same kind.
    let kind = || SampleKind::Item(ContentKind::Post);
    let (ours, theirs) = ([sample(kind(), "/new/")], [sample(kind(), "/old/")]);
    for (new, new_shows) in &answers {
        let new = FakeAnswers::default().with("/new/", new.clone());
        for (old, old_shows) in &answers {
            let old = FakeAnswers::default().with("/old/", old.clone());
            let tried = try_pages((&new, &ours), (&old, &theirs), now());
            match (new_shows, old_shows) {
                (true, _) => assert_eq!(tried, Ok(vec![])),
                (false, false) => assert_eq!(tried.unwrap()[0].sample, ours[0]),
                (false, true) => {
                    let unshown = tried.unwrap_err();
                    assert!(!unshown.passing && unshown.sample == ours[0]);
                    let text = unshown.to_string();
                    let begin = "an item of `posts`, `/new/`, is not shown: ";
                    assert!(
                        text.starts_with(begin) && text.len() > begin.len(),
                        "{text}"
                    );
                }
            }
            // The old one is asked only if that matters.
            assert_eq!(old.asked().is_empty(), *new_shows);
        }
        // The old site has none of the kind.
        let tried = try_pages((&new, &ours), (&FakeAnswers::default(), &[]), now());
        assert_eq!(tried.unwrap().len(), usize::from(!new_shows));
    }
}

/// A site that cannot be read, or whose theme has no time, says nothing about the commit, whatever the old one does.
#[test]
fn what_can_pass_may_be_tried_again() {
    let busy = Answer::ThemeUnavailable {
        retry: Duration::from_secs(1),
    };
    let ours = [sample(SampleKind::Front, "/")];
    let none = FakeAnswers::default;
    for new in [none().failing("/"), none().with("/", busy)] {
        let tried = try_pages((&new, &ours), (&none(), &[]), now());
        assert!(
            matches!(tried, Err(Unshown { passing: true, .. })),
            "{tried:?}"
        );
    }
}

/// For each kind, a theme that fails at it. The other pages are fine.
#[test]
fn a_theme_that_fails_at_one_kind_is_found() {
    let text = post("A", 1, "tags = [\"a\"]", "x");
    let recipe = post("R", 1, "", "x");
    let files = [
        ("content/posts/a.md", text.as_str()),
        ("content/recipes/r.md", &recipe),
    ];
    let routes = ["GET fallback"];
    let good = || says("{\"template\":\"post\"}");
    let with = |answers: Vec<Invocation>| {
        let sandbox = FakeSandbox::default().running(&theme_module(), answers);
        themed(site(TOP, &files), &routes, sandbox)
    };
    let old = with(vec![good()]);
    let ours = all(&old, now()).unwrap();
    for number in 0..ours.len() {
        let mut answers = vec![good(); ours.len()];
        answers[number] = Invocation::ended(Ending::OutOfWork);
        let new = with(answers);
        let tried = try_pages((&new, &ours), (&old, &ours), now());
        assert_eq!(tried.unwrap_err().sample, ours[number]);
    }
    let kinds: Vec<_> = ours.into_iter().map(|sample| sample.kind).collect();
    assert!(kinds.contains(&SampleKind::Archive(TaxonomySlug::new("tags").unwrap())));
}

/// A theme that fails at every page fails for each sample, however many there are, and none counts against it: visitors, of
/// the new site and of the old one, get from it what they would get without the samples.
#[test]
fn a_failure_at_a_sample_does_not_count_against_the_theme() {
    let text = post("A", 1, "tags = [\"a\"]", "x");
    let recipe = post("R", 1, "", "x");
    let files = [
        ("content/posts/a.md", text.as_str()),
        ("content/recipes/r.md", &recipe),
    ];
    let failing = |failures: usize| {
        let mut answers = vec![Invocation::ended(Ending::OutOfWork); failures];
        answers.push(says("{\"template\":\"post\"}"));
        let sandbox = FakeSandbox::default().running(&theme_module(), answers);
        themed(site(TOP, &files), &["GET fallback"], sandbox)
    };
    let count = all(&failing(0), now()).unwrap().len();
    // So many failures of visitors would put it into quarantine.
    assert!(count > 5, "{count}");
    let (new, old) = (failing(count), failing(count));
    let ours = all(&new, now()).unwrap();
    let tried = try_pages((&new, &ours), (&old, &ours), now()).unwrap();
    assert_eq!(tried.len(), count);
    for one in [new, old] {
        let answer = ask(&one, "/", now()).unwrap();
        assert!(matches!(answer, Answer::Page(_)), "{answer:?}");
    }
}
