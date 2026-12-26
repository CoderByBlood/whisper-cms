//! Mistakes with components are told to the people of a site, and visitors see everything else
//! (specs/036-content-components US2).

use serde_json::Value;

use crate::components::{add_shop, plain};
use crate::extension_load;
use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};

/// Posts with one mistake each, but the last, and what visitors still read in it.
const POSTS: [(&str, &str, &str); 7] = [
    (
        "value",
        "<acme-shop-notice kind=\"odd\">\n\nIn *value*\n\n</acme-shop-notice>\n",
        "<p>In <em>value</em></p>",
    ),
    (
        "unknown",
        "<acme-shop-notise>\n\nIn *unknown*\n\n</acme-shop-notise>\n",
        "<p>In <em>unknown</em></p>",
    ),
    (
        "missing",
        "<other-gallery-row wide>\n\nIn *missing*\n\n</other-gallery-row>\n",
        "<p>In <em>missing</em></p>",
    ),
    (
        "open",
        "<acme-shop-notice>\n\nIn *open*\n",
        "<p>In <em>open</em></p>",
    ),
    (
        "sentence",
        "In <acme-shop-facts time=\"5\" /> *sentence*\n",
        "<p>In  <em>sentence</em></p>",
    ),
    (
        "pattern",
        "In *pattern*\n\n<use-pattern name=\"odd\" />\n",
        "<p>In <em>pattern</em></p>",
    ),
    (
        "fine",
        "<acme-shop-notice kind=\"warning\">\n\nIn *fine*\n\n</acme-shop-notice>\n",
        "<strong>Warning</strong>",
    ),
];

fn site() -> Site {
    let bodies = POSTS.map(|(name, body, _)| (name, body));
    let site = plain(&bodies, &[]);
    add_shop(&site);
    site
}

/// Scenario 1: each at its place, with what is allowed, and the status of a site that is not valid.
#[test]
fn every_mistake_is_told_with_its_place() {
    let site = site();
    assert_status(&site.pull(&[]), 0);
    let validate = ["validate"];
    let told = site.whisper(&validate, &[], None);
    assert_status(&told, 78);
    let told = text(&told.stdout) + &text(&told.stderr);
    let told = told.replace('\\', "/");
    for part in [
        "content/posts/value.md:7:1",
        "must be one of `note` or `warning`",
        "content/posts/unknown.md:7:1",
        "did you mean `<acme-shop-notice>`?",
        "content/posts/open.md:7:1",
        "is not closed",
        "content/posts/sentence.md:7:4",
        "content/posts/pattern.md:9:1",
        "there is no pattern `odd`",
        "content/posts/missing.md:7:1",
    ] {
        assert!(told.contains(part), "`{part}` in {told}");
    }

    let mut json = validate.to_vec();
    json.extend(["--format", "json"]);
    let output = site.whisper(&json, &[], None);
    assert_status(&output, 78);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut codes: Vec<String> = report
        .pointer("/files")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .flat_map(|file| {
            let path = file.pointer("/path").and_then(Value::as_str).unwrap();
            let path = path.replace('\\', "/");
            let path = path.split("repository/").last().unwrap().to_owned();
            let problems = file.pointer("/problems").and_then(Value::as_array);
            problems.unwrap().iter().map(move |problem| {
                let code = problem.pointer("/code").and_then(Value::as_str).unwrap();
                let line = problem.pointer("/line").and_then(Value::as_u64).unwrap();
                format!("{path}:{line} {code}")
            })
        })
        .collect();
    codes.sort_unstable();
    assert_eq!(
        codes,
        [
            "content/posts/open.md:7 misplaced-component",
            "content/posts/pattern.md:9 unknown-pattern",
            "content/posts/sentence.md:7 misplaced-component",
            "content/posts/unknown.md:7 unknown-component",
            "content/posts/value.md:7 invalid-component-value",
        ]
    );
}

/// Scenario 2, FR-011, FR-012: with a new index and with one that is there, the site is served, and its operator is
/// told once, and the same.
#[test]
fn visitors_get_everything_but_the_component_and_the_operator_is_told_once() {
    const TOLD: &str = "components cannot be shown: 5 have a mistake, and 1 is of a plugin that the site does not \
                        have; `whisper validate` finds them";
    let site = site();
    for _ in 0..2 {
        let server = Serving::start(&site, &[]);
        for ((name, _, expected), day) in POSTS.iter().zip((0..=28).rev()) {
            let page = server.get(&format!("/2025/12/{day}/{name}/"));
            assert_eq!(page.status, 200, "{name}");
            let page = page.text();
            assert!(page.contains(expected), "{page}");
            for part in [
                "acme",
                "shop",
                "gallery",
                "use-pattern",
                "odd",
                "kind",
                "wide",
                "cannot",
            ] {
                assert!(!page.contains(part), "`{part}` in {page}");
            }
        }
        let log = server.log_with(&[TOLD]);
        assert_eq!(
            log.matches("components cannot be shown").count(),
            1,
            "{log}"
        );
    }
    // A server that cannot listen has told it too.
    let (_, errors) = extension_load::told(&site);
    assert_eq!(errors.matches(TOLD).count(), 1, "{errors}");
    let rebuilt = site.whisper(&["rebuild-index"], &[], None);
    assert_status(&rebuilt, 0);
    let told = text(&rebuilt.stdout) + &text(&rebuilt.stderr);
    assert!(told.contains(TOLD), "{told}");
}

/// One of each sort, and several.
#[test]
fn how_many_cannot_be_shown_is_said_in_words() {
    let gone = "<other-gallery-row />\n\n".repeat(2);
    for (body, told) in [
        ("<acme-shop-facts />\n", "1 has a mistake;"),
        (
            gone.as_str(),
            "2 are of plugins that the site does not have;",
        ),
    ] {
        let site = plain(&[("a", body)], &[]);
        add_shop(&site);
        assert_status(&site.pull(&[]), 0);
        let rebuilt = site.whisper(&["rebuild-index"], &[], None);
        assert_status(&rebuilt, 0);
        let said = text(&rebuilt.stdout) + &text(&rebuilt.stderr);
        assert!(said.contains(told), "{told} in {said}");
    }
}
