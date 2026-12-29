//! What a theme's handler may ask the host for (specs/025-theme-runtime FR-012, FR-013,
//! contracts/host-interface.md *A lookup*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Barrier;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use application::extensions::LookupRefusal;
use application::index::Among;
use application::places::Places as _;
use application::search::{SearchError, SearchQuestion, search};
use application::serving::{Answer, AnswerError};
use application::visibility::Visitors;
use domain::address::{ArchiveDate, PageNumber, Target};
use domain::content::ContentKind;
use domain::policy::IdentityName;
use domain::search::{SearchTerms, Typed};
use domain::theme::LookupProblem;
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::FakePlaces;
use testkit::fakes::{FakeMetrics, FakeRenderedItems};

use crate::history::{SITE, published};
use crate::served::{Sample, Served, ask, id};
use crate::themed::{asking, now, post, site, site_at, site_with};

/// What each of `lookups` gives on `served`.
fn replies(served: Served, lookups: &[&str]) -> Vec<Result<String, LookupRefusal>> {
    let served = asking(served, lookups);
    let answer = ask(&served, "/nothing/", now()).unwrap();
    assert!(
        matches!(answer, Answer::Page(_) | Answer::BuiltIn(_)),
        "{answer:?}"
    );
    served.themes.sandbox.replies()
}

/// What `lookup` finds on `served`.
fn reply(served: Served, lookup: &str) -> String {
    replies(served, &[lookup]).remove(0).unwrap()
}

/// The titles of the items in `json`, in order.
fn titles(json: &str) -> Vec<String> {
    named(json, "title")
}

/// The slugs of the items in `json`, in order.
fn slugs(json: &str) -> Vec<String> {
    named(json, "slug")
}

/// The texts called `name` in `json`, in order.
fn named(json: &str, name: &str) -> Vec<String> {
    json.split(&format!("\"{name}\":\""))
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

fn recipes() -> Served {
    let recipe = |title: &str, day, fields: &str| {
        post(
            title,
            day,
            &format!("topics = [\"hot\"]\n[fields]\n{fields}"),
            "Hi\n",
        )
    };
    let topics = "[[terms]]\npath = \"hot\"\nname = \"Hot\"\n\
                  [[terms]]\npath = \"dark\"\nname = \"Dark\"\n";
    site(&[
        ("content/taxonomies/topics.toml", topics),
        (
            "content/recipes/a.md",
            &recipe(
                "A",
                2,
                "servings = 2\nrating = 3\nvegan = true\nseason = 2026-03-01T00:00:00Z\nsubtitle = \"One\"\ningredients = [\"lime\"]",
            ),
        ),
        (
            "content/recipes/b.md",
            &recipe(
                "B",
                3,
                "servings = 4\nrating = 5\nvegan = false\nseason = 2026-04-01T00:00:00Z\ncuisine = \"french\"\ningredients = [\"lime\", \"rice\"]",
            ),
        ),
        ("content/recipes/c.md", &recipe("C", 4, "servings = 6")),
        (
            "content/recipes/hidden.md",
            &recipe("Hidden", 5, "servings = 8")
                .replace("[\"hot\"]", "[\"dark\"]")
                .replace("published", "draft"),
        ),
        (
            "content/pages/old.md",
            &published("slug = \"new\"", "Page\n"),
        ),
        ("content/posts/p.md", &post("P", 6, "", "Post\n")),
        (
            "content/posts/q.md",
            &post("Q", 7, "tags = [\"secret\"]", "Post\n").replace("published", "draft"),
        ),
    ])
}

#[test]
fn an_item_is_found_as_visitors_find_it() {
    let found = reply(recipes(), r#"{"item":"/recipes/a/"}"#);
    assert_eq!(titles(&found), ["A"]);
    assert!(!found.contains("body"), "{found}");
    let body = reply(recipes(), r#"{"item":"/recipes/a/?x=1","body":true}"#);
    assert!(
        body.contains(r#""body":{"$value":"lookup.1.body"}"#),
        "{body}"
    );
    // Also where they are redirected to it.
    assert_eq!(titles(&reply(recipes(), r#"{"item":"/Recipes/A"}"#)), ["A"]);
    for nothing in ["/recipes/", "/recipes/hidden/", "/no/", "/a//b", "/?x"] {
        let lookup = format!(r#"{{"item":"{nothing}"}}"#);
        assert_eq!(reply(recipes(), &lookup), "null", "{nothing}");
    }
}

#[test]
fn a_listing_is_found_in_pages() {
    let found = reply(recipes(), r#"{"items":"recipes","per_page":2,"page":2}"#);
    assert_eq!(titles(&found), ["A"]);
    let about = r#""page":2,"pages":2,"total":3,"type":"recipes"}"#;
    assert!(found.ends_with(about), "{found}");
    let found = reply(
        recipes(),
        r#"{"items":"recipes","bodies":true,"per_page":1}"#,
    );
    assert!(
        found.contains(r#""body":{"$value":"lookup.1.items.0.body"}"#),
        "{found}"
    );
    assert_eq!(reply(recipes(), r#"{"items":"unknown"}"#), "null");
    assert_eq!(titles(&reply(recipes(), r#"{"items":"page"}"#)), ["T"]);
}

#[test]
fn a_listing_can_be_of_a_term_an_author_or_a_date() {
    for (selection, expected) in [
        (r#""term":"topics:hot""#, vec!["C", "B", "A"]),
        (r#""author":"ana""#, vec!["C", "B", "A"]),
        (r#""author":"ben""#, vec![]),
        (r#""date":"2026""#, vec!["C", "B", "A"]),
        (r#""date":"2026-01-03""#, vec!["B"]),
        (r#""date":"2025""#, vec![]),
    ] {
        let found = reply(recipes(), &format!(r#"{{"items":"recipes",{selection}}}"#));
        assert_eq!(titles(&found), expected, "{selection}");
        let total = format!("\"total\":{}", expected.len());
        assert!(found.contains(&total), "{selection}: {found}");
    }
    // One that is defined has an archive, though visitors see nothing in it.
    let empty = reply(recipes(), r#"{"items":"recipes","term":"topics:dark"}"#);
    assert!(empty.contains(r#""total":0"#), "{empty}");
    // A term that only hidden items hold is like one that there is not.
    let secret = reply(recipes(), r#"{"items":"post","term":"tags:secret"}"#);
    assert_eq!(secret, "null");
    for term in ["topics:none", "topics:A b", "none:hot"] {
        let lookup = format!(r#"{{"items":"recipes","term":"{term}"}}"#);
        assert_eq!(reply(recipes(), &lookup), "null", "{term}");
    }
}

#[test]
fn a_listing_can_be_chosen_and_sorted_by_fields() {
    for (selection, expected) in [
        (r#""fields":[["servings","=",4]]"#, vec!["B"]),
        (r#""fields":[["servings",">=",4]]"#, vec!["C", "B"]),
        (r#""fields":[["servings","<=",4]]"#, vec!["B", "A"]),
        (r#""fields":[["rating",">=",4.5]]"#, vec!["B"]),
        (r#""fields":[["rating","=",3]]"#, vec!["A"]),
        (r#""fields":[["vegan","=",true]]"#, vec!["A"]),
        (r#""fields":[["season",">=","2026-03-15"]]"#, vec!["B"]),
        (r#""fields":[["subtitle","=","One"]]"#, vec!["A"]),
        (r#""fields":[["cuisine","=","thai"]]"#, vec!["C", "A"]),
        (
            r#""fields":[["ingredients","contains","lime"]]"#,
            vec!["B", "A"],
        ),
        (r#""order":["servings","ascending"]"#, vec!["A", "B", "C"]),
        (r#""order":["servings","descending"]"#, vec!["C", "B", "A"]),
    ] {
        let lookup = format!(r#"{{"items":"recipes",{selection}}}"#);
        let found = reply(recipes(), &lookup);
        assert_eq!(titles(&found), expected, "{selection}");
    }
    let paged = r#"{"items":"recipes","order":["servings","ascending"],"per_page":2,"page":2}"#;
    let found = reply(recipes(), paged);
    assert_eq!(titles(&found), ["C"]);
    assert!(found.contains(r#""pages":2,"total":3"#), "{found}");
}

#[test]
fn a_condition_that_a_field_cannot_have_ends_the_call() {
    for selection in [
        r#""fields":[["nothing","=",4]]"#,
        r#""fields":[["servings","=","four"]]"#,
        r#""fields":[["servings","=",4.5]]"#,
        r#""fields":[["season","=","spring"]]"#,
        r#""fields":[["subtitle","=",""]]"#,
        r#""fields":[["notes","=","x"]]"#,
        r#""fields":[["cuisine","=","greek"]]"#,
        r#""fields":[["ingredients","=","lime"]]"#,
        r#""fields":[["servings","contains",4]]"#,
        r#""order":["notes","ascending"]"#,
    ] {
        let lookup = format!(r#"{{"items":"recipes",{selection}}}"#);
        let found = replies(recipes(), &[&lookup]).remove(0);
        assert!(
            matches!(
                found,
                Err(LookupRefusal::Bad(LookupProblem::Field {
                    field: "fields",
                    ..
                }))
            ),
            "{selection}: {found:?}"
        );
    }
    let found = replies(recipes(), &["{}"]).remove(0);
    assert_eq!(found, Err(LookupRefusal::Bad(LookupProblem::NoWords)));
}

/// Posts of which the third is hidden and the fourth sticky, with pages below others.
fn neighbours(hidden: bool) -> Served {
    let draft = |text: &str| text.replace("published", "draft");
    let third = draft(&post("Third", 3, "", "Text\n"));
    let about = published("", "Us\n").replace("\"T\"", "\"About\"");
    let below = |title: &str, parent: &str| {
        published(&format!("parent = \"{parent}\""), "Text\n")
            .replace("\"T\"", &format!("\"{title}\""))
    };
    let secret = draft(&below("Secret", "about"));
    let mut files = vec![
        ("content/posts/first.md", post("First", 1, "", "Text\n")),
        ("content/posts/second.md", post("Second", 2, "", "Text\n")),
        (
            "content/posts/fourth.md",
            post("Fourth", 4, "sticky = true", "Text\n"),
        ),
        ("content/pages/about.md", about),
        ("content/pages/team.md", below("Team", "about")),
        ("content/pages/jobs.md", below("Jobs", "about")),
        ("content/pages/ana.md", below("Ana", "team")),
    ];
    if hidden {
        files.push(("content/posts/third.md", third));
        files.push(("content/pages/secret.md", secret));
        files.push((
            "content/recipes/soup.md",
            draft(&post("Soup", 2, "", "Hi\n")),
        ));
    }
    let files: Vec<(&str, &str)> = { files.iter() }
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    site(&files)
}

#[test]
fn the_items_around_one_are_those_that_visitors_see() {
    let around = |address: &str, hidden| {
        let lookup = format!(r#"{{"around":"{address}"}}"#);
        reply(neighbours(hidden), &lookup)
    };
    let second = around("/2026/01/02/second/", true);
    assert_eq!(titles(&second), ["Fourth", "First"]);
    assert!(second.starts_with(r#"{"newer":{"#), "{second}");
    assert!(second.contains(r#""older":{"#), "{second}");
    assert!(!second.contains("body"), "{second}");
    // A sticky item is where its date puts it.
    let fourth = around("/2026/01/04/fourth/", true);
    assert_eq!(titles(&fourth), ["Second"]);
    assert!(fourth.starts_with(r#"{"older":{"#), "{fourth}");
    let first = around("/2026/01/01/first/", true);
    assert_eq!(titles(&first), ["Second"]);
    assert!(first.starts_with(r#"{"newer":{"#), "{first}");
    // Nothing tells that a hidden item exists: not beside it, and not at its address.
    for address in [
        "/2026/01/02/second/",
        "/2026/01/04/fourth/",
        "/2026/01/03/third/",
        "/about/",
        "/",
        "/no/",
    ] {
        assert_eq!(around(address, true), around(address, false), "{address}");
    }
    for nothing in ["/2026/01/03/third/", "/about/", "/", "/no/", "/a//b"] {
        assert_eq!(around(nothing, true), "null", "{nothing}");
    }
}

#[test]
fn a_listing_can_be_of_what_is_below_a_page() {
    let below = |more: &str| {
        let lookup = format!(r#"{{"items":"page","below":{more}}}"#);
        reply(neighbours(true), &lookup)
    };
    let about = below(r#""/about/""#);
    assert_eq!(slugs(&about), ["jobs", "team"]);
    let end = r#""page":1,"pages":1,"total":2,"type":"page"}"#;
    assert!(about.ends_with(end), "{about}");
    let second = below(r#""/about/","per_page":1,"page":2"#);
    assert_eq!(slugs(&second), ["team"]);
    let end = r#""page":2,"pages":2,"total":2,"type":"page"}"#;
    assert!(second.ends_with(end), "{second}");
    assert_eq!(slugs(&below(r#""/about/team/ana/""#)), [""; 0]);
    let top = below(r#""/""#);
    assert!(slugs(&top).contains(&"about".to_owned()), "{top}");
    assert!(!slugs(&top).contains(&"team".to_owned()), "{top}");
    for nothing in ["/about/secret/", "/2026/01/02/second/", "/no/", "/a//b"] {
        assert_eq!(below(&format!("\"{nothing}\"")), "null", "{nothing}");
    }
    // Recipes have dates, and are not below others.
    let lookup = r#"{"items":"recipes","below":"/"}"#;
    assert_eq!(
        replies(neighbours(true), &[lookup]),
        [Err(LookupRefusal::Bad(LookupProblem::BELOW))]
    );
}

#[test]
fn the_listings_are_those_that_visitors_see() {
    let listings = |served| reply(served, r#"{"listings":true}"#);
    let posts = r#"{"address":"/","name":"Posts","type":"post"}"#;
    assert_eq!(listings(neighbours(true)), format!("[{posts}]"));
    let shown = listings(recipes());
    assert!(shown.starts_with(&format!("[{posts},{{")), "{shown}");
    assert!(shown.contains(r#"{"address":"/recipes/","#), "{shown}");
    // The posts have the name of the page where they are, and nothing else has it.
    let soup = post("Soup", 2, "", "Hi\n");
    let page = |title: &str| published("", "Hi\n").replace("\"T\"", &format!("\"{title}\""));
    let files = [
        ("content/recipes/soup.md", soup),
        ("content/pages/welcome.md", page("Welcome")),
        ("content/pages/news.md", page("The news")),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let front = "[front_page]\npage = \"welcome\"\nposts = \"news\"\n";
    let shown = listings(site_with(SITE, front, &files));
    assert_eq!(named(&shown, "address"), ["/news/", "/recipes/"]);
    assert_eq!(named(&shown, "name"), ["The news", "Recipes"]);
}

/// The top is the home address, and `/` also where the site is below its host.
#[test]
fn the_top_is_there_wherever_the_site_is() {
    let about = published("", "Us\n");
    for top in ["/", "/blog/"] {
        let served = site_at(
            "https://example.com/blog/",
            &[("content/pages/about.md", &about)],
        );
        let lookup = format!(r#"{{"items":"page","below":"{top}"}}"#);
        let served = asking(served, &[&lookup]);
        assert!(ask(&served, "/blog/nothing/", now()).is_ok());
        let found = served.themes.sandbox.replies().remove(0).unwrap();
        assert_eq!(slugs(&found), ["about"], "{top}");
    }
}

#[test]
fn a_call_has_at_most_20_lookups() {
    let found = replies(recipes(), &[r#"{"item":"/no/"}"#; 22]);
    let good = found.iter().take_while(|reply| reply.is_ok()).count();
    assert_eq!(good, 20);
    assert_eq!(
        found[20..],
        [Err(LookupRefusal::Enough), Err(LookupRefusal::Enough)]
    );
}

#[test]
fn a_call_has_at_most_8_mib_of_bodies() {
    let long = post("Long", 2, "", &"word ".repeat(200_000));
    let mut served = site(&[("content/posts/long.md", &long)]);
    served.rendered = FakeRenderedItems::new(1 << 30);
    let with_body = r#"{"item":"/2026/01/02/long/","body":true}"#;
    let mut lookups = vec![with_body; 10];
    lookups.push(r#"{"item":"/no/"}"#);
    let found = replies(served, &lookups);
    let good = found.iter().take_while(|reply| reply.is_ok()).count();
    assert_eq!(good, 8);
    // Then nothing is given any more.
    assert!(
        found[8..]
            .iter()
            .all(|reply| *reply == Err(LookupRefusal::Enough))
    );
}

#[test]
fn every_lookup_is_for_the_moment_of_the_request() {
    let later = post("Later", 2, "", "Hi\n").replace("2026-01-02", "2026-06-02");
    let served = asking(
        site(&[("content/posts/later.md", &later)]),
        &[r#"{"items":"post"}"#, r#"{"item":"/2026/06/02/later/"}"#],
    );
    let from: Timestamp = "2026-06-02T00:00:00Z".parse().unwrap();
    let before = from.checked_sub(SignedDuration::from_nanos(1)).unwrap();
    for (moment, seen) in [(before, false), (from, true), (before, false)] {
        ask(&served, "/nothing/", moment).unwrap();
        let replies = served.themes.sandbox.replies();
        let last: Vec<bool> = replies[replies.len() - 2..]
            .iter()
            .map(|reply| reply.as_ref().unwrap().contains("Later"))
            .collect();
        assert_eq!(last, [seen, seen], "{moment}");
    }
}

#[test]
fn a_site_that_cannot_be_read_is_not_the_theme_s_fault() {
    let sample = Sample::new("https://example.com/", &[]);
    let about = id(ContentKind::Page, "about");
    let store = sample.store().failing_get(about);
    let served = asking(sample.served_from(&store), &[r#"{"item":"/about/"}"#]);
    for _ in 0..10 {
        let error = ask(&served, "/nothing/", Timestamp::MAX).unwrap_err();
        assert!(matches!(error, AnswerError::Index(_)), "{error:?}");
    }
    assert_eq!(served.themes.sandbox.calls().len(), 10);
}

#[test]
fn every_read_of_a_lookup_that_fails_fails_the_answer() {
    for (lookup, reads) in [
        (r#"{"around":"/2026/01/02/second/"}"#, 3),
        (r#"{"listings":true}"#, 1),
        (r#"{"items":"page","below":"/about/"}"#, 3),
        (r#"{"items":"page","below":"/"}"#, 1),
    ] {
        let failed = (0..1_000).find(|nth| {
            let served = asking(neighbours(false), &[lookup]);
            served.index.left.store(*nth, Ordering::Relaxed);
            let answer = ask(&served, "/nothing/", now());
            let error = answer.as_ref().err();
            assert!(error.is_none_or(|error| matches!(error, AnswerError::Index(_))));
            answer.is_ok()
        });
        assert!(failed.unwrap() >= reads, "{lookup}: {failed:?}");
    }
}

#[test]
fn a_count_is_that_of_the_items_that_are_held() {
    let sample = Sample::new("https://example.com/", &[]);
    let served = sample.served();
    let mut targets: Vec<Target> = sample
        .terms
        .iter()
        .map(|term| Target::Term(term.term.id().clone()))
        .collect();
    for kind in sample.build.types.kinds() {
        targets.push(Target::Listing(kind));
        // Only what is dated has archives of authors and dates.
        if sample.build.types.get(kind).unwrap().hierarchical() {
            continue;
        }
        targets.push(Target::Author {
            kind,
            name: IdentityName::new("ana").unwrap(),
        });
        for (month, day) in [(None, None), (Some(3), None), (Some(3), Some(1))] {
            targets.push(Target::Date {
                kind,
                date: ArchiveDate::new(2026, month, day).unwrap(),
            });
        }
    }
    let mut counted = 0;
    for moment in testkit::resolution::moments(&sample.items, 4) {
        let visitors = Visitors::new(&served.index, moment);
        for target in &targets {
            for kind in visitors.kinds(target) {
                // The model: every item that is visible now and belongs there.
                let expected = sample.items.iter().filter(|item| {
                    let details = item.item.details();
                    item.item.kind() == kind
                        && item.visible_from.at(moment)
                        && match target {
                            Target::Term(term) => item.terms.iter().any(|held| {
                                held.taxonomy() == term.taxonomy()
                                    && held.path().is_within(term.path())
                            }),
                            Target::Date { date, .. } => {
                                let (from, until) = date.range(&sample.build.zone);
                                details
                                    .dates
                                    .date()
                                    .is_some_and(|date| (from..until).contains(&date.instant()))
                            }
                            _ => true,
                        }
                });
                let expected = u64::try_from(expected.count()).unwrap();
                assert_eq!(
                    visitors.count(target, kind).unwrap(),
                    expected,
                    "{target:?}"
                );
                // What is kept is right at every other moment too.
                assert_eq!(served.view(moment).count(target, kind).unwrap(), expected);
                counted += expected;
            }
        }
        let item = Target::Item(id(ContentKind::Page, "about"));
        assert_eq!(visitors.kinds(&item), []);
        assert_eq!(visitors.count(&item, ContentKind::Page).unwrap(), 0);
    }
    assert!(counted > 0);
}

/// What `lookup`, a lookup by words without its braces, finds among [`recipes`] with other pages.
fn worded(lookup: &str) -> Result<Vec<String>, LookupRefusal> {
    let found = replies(recipes(), &[&format!("{{{lookup}}}")]).remove(0);
    found.map(|json| titles(&json))
}

/// Every field with words (specs/030-site-search US5).
#[test]
fn a_lookup_by_words_finds_what_has_them_and_meets_the_rest() {
    for (lookup, expected) in [
        // The texts are equal, so the newest is first.
        (r#""words":"hi","items":"recipes""#, vec!["C", "B", "A"]),
        (r#""words":"HI -c","items":"recipes""#, vec!["B", "A"]),
        // The title counts more than anything.
        (r#""words":"b","items":"recipes""#, vec!["B"]),
        (r#""words":"hot""#, vec!["C", "B", "A"]),
        (r#""words":"post page""#, vec![]),
        (r#""words":"post","items":"post""#, vec!["P"]),
        (r#""words":"post","items":"recipes""#, vec![]),
        (r#""words":"hi","term":"topics:hot""#, vec!["C", "B", "A"]),
        (r#""words":"hi","term":"topics:dark""#, vec![]),
        (r#""words":"hi","author":"ana""#, vec!["C", "B", "A"]),
        (r#""words":"hi","author":"ben""#, vec![]),
        (r#""words":"hi","date":"2026-01-03""#, vec!["B"]),
        (
            r#""words":"hi","items":"recipes","fields":[["servings",">=",4]]"#,
            vec!["C", "B"],
        ),
        (
            r#""words":"hi","items":"recipes","per_page":1,"page":2"#,
            vec!["B"],
        ),
        (r#""words":"-hi""#, vec![]),
        (r#""words":"""#, vec![]),
    ] {
        assert_eq!(worded(lookup).unwrap(), expected, "{lookup}");
    }
    // What visitors do not know is as if there were none.
    for nothing in [
        r#"{"words":"hi","items":"unknown"}"#,
        r#"{"words":"hi","items":"unknown","fields":[["servings","=",4]]}"#,
        r#"{"words":"hi","term":"tags:secret"}"#,
        r#"{"words":"hi","term":"topics:none"}"#,
        r#"{"words":"hi","term":"topics:A B"}"#,
    ] {
        assert_eq!(reply(recipes(), nothing), "null", "{nothing}");
    }
    for bad in [
        r#""words":"hi","items":"recipes","fields":[["servings","=","four"]]"#,
        r#""words":"hi","items":"recipes","fields":[["ingredients","=","lime"]]"#,
    ] {
        let refused = worded(bad);
        assert!(
            matches!(refused, Err(LookupRefusal::Bad(_))),
            "{bad}: {refused:?}"
        );
    }
}

#[test]
fn a_lookup_by_words_is_a_page_of_the_best_or_the_newest() {
    let files = || {
        site(&[
            ("content/posts/a.md", &post("Boats", 1, "", "Old\n")),
            ("content/posts/b.md", &post("B", 2, "", "Of boats\n")),
        ])
    };
    let best = reply(files(), r#"{"words":"boats","per_page":1}"#);
    assert_eq!(titles(&best), ["Boats"]);
    // Items of every kind have no type together.
    let about = r#""page":1,"pages":2,"total":2}"#;
    assert!(best.ends_with(about), "{best}");
    let newest = reply(
        files(),
        r#"{"words":"boats","items":"post","order":"date","bodies":true}"#,
    );
    assert_eq!(titles(&newest), ["B", "Boats"]);
    assert!(newest.ends_with(r#""total":2,"type":"post"}"#), "{newest}");
    assert!(
        newest.contains(r#""body":{"$value":"lookup.1.items.0.body"}"#),
        "{newest}"
    );
}

/// Such a lookup counts as one, and one that is refused does not count.
#[test]
fn a_call_has_at_most_20_lookups_by_words() {
    let all = replies(recipes(), &[r#"{"words":"hi"}"#; 21]);
    assert!(all.iter().take(20).all(Result::is_ok));
    assert_eq!(all.last(), Some(&Err(LookupRefusal::Enough)));
}

#[test]
fn a_kind_that_is_left_out_is_found_only_by_name() {
    let files = [("content/pages/a.md", published("", "Boats\n"))];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let left_out = || site_with(SITE, "[search]\nleave_out = [\"pages\"]\n", &files);
    assert_eq!(titles(&reply(left_out(), r#"{"words":"boats"}"#)), [""; 0]);
    let named = reply(left_out(), r#"{"words":"boats","items":"page"}"#);
    assert_eq!(titles(&named), ["T"]);
}

#[test]
fn a_site_without_a_search_and_a_busy_one_say_so() {
    let words = r#"{"words":"hi","items":"unknown"}"#;
    let off = site_with(SITE, "[search]\nenabled = false\n", &[]);
    let told = replies(off, &[words, r#"{"items":"page"}"#]);
    assert_eq!(told[0], Err(LookupRefusal::NoSearch));
    assert!(told[1].is_ok());

    let mut busy = recipes();
    busy.index.gates = Some([Barrier::new(2), Barrier::new(2)]);
    let busy = asking(busy, &[r#"{"words":"hi"}"#]);
    let question = SearchQuestion {
        terms: &SearchTerms::read(&Typed::new("hi"), None),
        kinds: &[ContentKind::Post],
        among: Among::All,
        by_date: false,
        page: PageNumber::FIRST,
        size: 1,
        hurried: false,
    };
    thread::scope(|scope| {
        scope.spawn(|| {
            let visitors = Visitors::new(&busy.index, now());
            search(
                &visitors,
                &question,
                busy.places.turn(),
                &FakeMetrics::default(),
            )
        });
        let [begun, end] = busy.index.gates.as_ref().unwrap();
        begun.wait();
        let answer = ask(&busy, "/nothing/", now()).unwrap();
        end.wait();
        assert!(matches!(answer, Answer::Page(_)), "{answer:?}");
    });
    assert_eq!(busy.themes.sandbox.replies(), [Err(LookupRefusal::Busy)]);
}

/// However long others may wait, a handler has no time for it.
#[test]
fn a_hurried_search_waits_only_a_moment() {
    let mut busy = recipes();
    busy.index.gates = Some([Barrier::new(2), Barrier::new(2)]);
    let places = FakePlaces::new(1, 1, Duration::from_mins(5));
    let terms = SearchTerms::read(&Typed::new("hi"), None);
    let run = |hurried| {
        let question = SearchQuestion {
            terms: &terms,
            kinds: &[ContentKind::Post],
            among: Among::All,
            by_date: false,
            page: PageNumber::FIRST,
            size: 1,
            hurried,
        };
        let visitors = Visitors::new(&busy.index, now());
        search(&visitors, &question, places.turn(), &FakeMetrics::default())
    };
    thread::scope(|scope| {
        scope.spawn(|| run(false));
        let [begun, end] = busy.index.gates.as_ref().unwrap();
        begun.wait();
        // Only the end of the first search ends this test if it waits for its place.
        assert_eq!(run(true), Err(SearchError::Busy));
        end.wait();
    });
}

#[test]
fn an_index_that_cannot_be_searched_is_not_the_theme_s_fault() {
    let mut served = asking(recipes(), &[r#"{"words":"hi"}"#]);
    served.index.left = 0.into();
    let error = ask(&served, "/search/x/y/", now());
    assert!(matches!(error, Err(AnswerError::Index(_))), "{error:?}");
    // The same for every later read: of the term, of the search, and of what it finds.
    let lookup = r#"{"words":"hi","items":"recipes","term":"topics:hot"}"#;
    let failed = (0..20)
        .take_while(|left| {
            let mut served = asking(recipes(), &[lookup]);
            served.index.left = (*left).into();
            matches!(ask(&served, "/nothing/", now()), Err(AnswerError::Index(_)))
        })
        .count();
    assert!((3..20).contains(&failed), "{failed}");
}

/// A theme may ask for the item of the page, as a plugin may, and there is none where the page lists some.
#[test]
fn a_theme_asks_for_the_item_that_the_page_shows() {
    let served = asking(recipes(), &[r#"{"shown":{}}"#]);
    for request in ["/recipes/a/", "/recipes/"] {
        let answer = ask(&served, request, now()).unwrap();
        assert!(matches!(answer, Answer::Page(_)), "{request}: {answer:?}");
    }
    let replies = served.themes.sandbox.replies();
    let [Ok(item), Ok(none)] = replies.as_slice() else {
        panic!("{replies:?}");
    };
    assert_eq!(titles(item), ["A"]);
    assert_eq!(none, "null");
}
