//! What a theme's handler may ask the host for (specs/025-theme-runtime FR-012, FR-013,
//! contracts/host-interface.md *A lookup*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::LookupRefusal;
use application::serving::{Answer, AnswerError};
use application::visibility::Visitors;
use domain::address::{ArchiveDate, Target};
use domain::content::ContentKind;
use domain::policy::IdentityName;
use domain::theme::LookupProblem;
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::FakeRenderedItems;

use crate::history::published;
use crate::served::{Sample, Served, ask, id};
use crate::themed::{asking, now, post, site};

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
    json.split("\"title\":\"")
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
    assert_eq!(found, Err(LookupRefusal::Bad(LookupProblem::UnknownField)));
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
