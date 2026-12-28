//! Patterns on the pages of a site: a part of a text that many items show (specs/036-content-components US4).

use serde_json::Value;

use crate::components::{add_shop, commit_texts, plain};
use crate::process::text;
use crate::searching::{post, titles};
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};

const LETTERS: &str = "content/patterns/letters.md";

/// Posts that show the pattern `letters` themselves and by another pattern, and one that shows it twice.
const POSTS: [(&str, &str); 4] = [
    ("one", "One.\n\n<use-pattern name=\"letters\" />\n"),
    ("two", "Two.\n\n<use-pattern name=\"ending\" />\n"),
    (
        "three",
        "Three.\n\n<use-pattern name=\"ending\" />\n\n<use-pattern name=\"letters\" />\n",
    ),
    ("none", "None.\n"),
];

fn letters(way: &str) -> String {
    format!(
        "## Letters\n\nWrite by {way} to [us](../pages/about/team.md) or [them](../pages/hidden.md), \
         <acme-shop-key>K</acme-shop-key>.\n"
    )
}

fn site() -> Site {
    let letters = letters("albatross");
    let about = post(1, "About", "", "x\n");
    let team = post(1, "Team", "parent: about\n", "x\n");
    let hidden = post(1, "Hidden", "", "x\n").replace("published", "draft");
    let site = plain(
        &POSTS,
        &[
            (LETTERS, &letters),
            (
                "content/patterns/ending.md",
                "The end.\n\n<use-pattern name=\"letters\" />\n",
            ),
            ("content/patterns/spare.md", "Zeppelin\n"),
            ("content/pages/about.md", &about),
            ("content/pages/about/team.md", &team),
            ("content/pages/hidden.md", &hidden),
        ],
    );
    add_shop(&site);
    site
}

/// What visitors get for the pattern.
fn shown(way: &str) -> String {
    format!("<p>Write by {way} to <a href=\"/about/team/\">us</a> or them, <kbd>K</kbd>.</p>")
}

/// Scenarios 1 and 2, FR-018 to FR-020.
#[test]
fn a_pattern_is_shown_wherever_it_is_used_and_nowhere_else() {
    let site = site();
    let server = Serving::start(&site, &[]);
    let count = |server: &Serving, way: &str| {
        [("one", 28), ("two", 27), ("three", 26), ("none", 25)].map(|(name, day)| {
            let page = server.get(&format!("/2025/12/{day}/{name}/")).text();
            page.matches(&shown(way)).count()
        })
    };
    assert_eq!(count(&server, "albatross"), [1, 1, 2, 0]);
    let three = server.get("/2025/12/26/three/").text();
    for part in ["id=\"letters\"", "id=\"letters-1\"", "The end."] {
        assert_eq!(three.matches(part).count(), 1, "`{part}` in {three}");
    }
    // It has no address, is in no list, and is found by the items that show it.
    for address in [
        "/letters/",
        "/patterns/letters/",
        "/ending/",
        "/content/patterns/letters.md",
    ] {
        assert_eq!(server.get(address).status, 404, "{address}");
    }
    let mut found = titles(&server, "albatross");
    found.sort_unstable();
    assert_eq!(found, ["one", "three", "two"]);
    assert_eq!(titles(&server, "zeppelin"), [""; 0]);
    for list in ["/", "/feed/"] {
        let list = server.get(list).text();
        assert!(
            !list.contains("eppelin") && !list.contains("patterns"),
            "{list}"
        );
    }
    let feed = server.get("/feed/").text();
    assert_eq!(feed.matches("<item>").count(), 4, "{feed}");
    drop(server);

    let changed = letters("telegram");
    commit_texts(&site, &[(LETTERS.to_owned(), changed)]);
    let server = Serving::pulled(&site, &[]);
    assert_eq!(count(&server, "albatross"), [0; 4]);
    assert_eq!(count(&server, "telegram"), [1, 1, 2, 0]);
}

/// SC-009: one commit changes 1,000 items.
#[test]
fn a_change_of_a_pattern_changes_a_thousand_items() {
    let site = plain(&[], &[(LETTERS, "Write by albatross.\n")]);
    let posts = (0..1000).map(|n| {
        let text = post(
            1,
            &format!("P{n}"),
            "",
            "Text\n\n<use-pattern name=\"letters\" />\n",
        );
        (format!("content/posts/p{n}.md"), text)
    });
    commit_texts(&site, &posts.collect::<Vec<_>>());
    for way in ["albatross", "telegram"] {
        let text = format!("Write by {way}.\n");
        commit_texts(
            &site,
            &[(LETTERS.to_owned(), text), ("x".to_owned(), way.to_owned())],
        );
        let server = Serving::pulled(&site, &[]);
        let expected = format!("<p>Write by {way}.</p>");
        for n in 0..1000 {
            let page = server.get(&format!("/2025/12/01/p{n}/")).text();
            assert!(page.contains(&expected), "{page}");
        }
    }
}

/// Scenario 3: at the place of use; visitors get the item without it.
#[test]
fn missing_and_looping_patterns_are_told_and_left_out() {
    let body = "Before\n\n<use-pattern name=\"letter\" />\n\n<use-pattern name=\"a\" />\n\nAfter\n";
    let site = plain(
        &[("one", body)],
        &[
            (LETTERS, "Write.\n"),
            (
                "content/patterns/a.md",
                "In a\n\n<use-pattern name=\"b\" />\n",
            ),
            (
                "content/patterns/b.md",
                "In b\n\n<use-pattern name=\"a\" />\n",
            ),
        ],
    );
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/28/one/").text();
    assert!(
        page.contains("<p>Before</p>") && page.contains("<p>After</p>"),
        "{page}"
    );
    for part in ["In a", "In b", "use-pattern", "letter"] {
        assert!(!page.contains(part), "`{part}` in {page}");
    }
    drop(server);
    let told = site.whisper(&["validate"], &[], None);
    assert_status(&told, 78);
    let told = text(&told.stdout) + &text(&told.stderr);
    let told = told.replace('\\', "/");
    for part in [
        "content/posts/one.md:9:1",
        "did you mean `letters`?",
        "content/posts/one.md:11:1",
        "a → b → a",
        "content/patterns/a.md:3:1",
        "content/patterns/b.md:3:1",
    ] {
        assert!(told.contains(part), "`{part}` in {told}");
    }
}

/// FR-021: how many were checked, and one that nothing shows.
#[test]
fn a_check_counts_patterns_and_names_what_nothing_shows() {
    let site = site();
    assert_status(&site.pull(&[]), 0);
    let told = site.whisper(&["validate"], &[], None);
    assert_status(&told, 0);
    let told = text(&told.stdout) + &text(&told.stderr);
    assert!(told.contains("checked 3 patterns"), "{told}");
    assert!(told.contains("nothing shows the pattern `spare`"), "{told}");
    let json = site.whisper(&["validate", "--format", "json"], &[], None);
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report.pointer("/content/patterns"), Some(&Value::from(3)));
}

/// A rule on paths holds for patterns as for all content.
#[test]
fn a_signer_who_may_not_change_patterns_cannot() {
    let site = site();
    let forbid: &[u8] = b"@id(\"patterns\")\nforbid (principal, action == \
        Whisper::Action::\"repository.change\", resource)\nwhen { context.path like \
        \"content/patterns/*\" };\n";
    site.commit("main", &[("policy/patterns.cedar", forbid)]);
    assert_status(&site.pull(&[]), 0);
    commit_texts(
        &site,
        &[(
            "content/pages/more.md".to_owned(),
            post(1, "More", "", "x\n"),
        )],
    );
    assert_status(&site.pull(&[]), 0);
    commit_texts(&site, &[(LETTERS.to_owned(), letters("telegram"))]);
    let refused = site.pull(&[]);
    let told = text(&refused.stdout);
    assert!(!refused.status.success(), "{told}");
    assert!(
        told.contains("may not change content/patterns/letters.md"),
        "{told}"
    );
}
