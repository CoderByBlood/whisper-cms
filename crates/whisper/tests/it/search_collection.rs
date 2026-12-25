//! The collection of searches with known best answers (specs/030-site-search SC-006), in
//! `tests/fixtures/search/`.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use crate::searching::{speaking, titles};
use crate::serving::Serving;

/// The posts of `text`, each a name, a title, and its text.
fn posts(text: &str) -> Vec<(&str, &str, &str)> {
    let parts = text.trim_start_matches("# ").split("\n# ");
    let posts = parts.map(|part| {
        let (head, body) = part.split_once('\n').unwrap();
        let (name, title) = head.split_once(" | ").unwrap();
        (name, title, body)
    });
    posts.collect()
}

#[test]
fn the_best_answer_is_first_or_among_the_first_three() {
    let languages = [
        (
            "en",
            include_str!("../fixtures/search/en.md"),
            include_str!("../fixtures/search/en.txt"),
        ),
        (
            "de",
            include_str!("../fixtures/search/de.md"),
            include_str!("../fixtures/search/de.txt"),
        ),
        (
            "fr",
            include_str!("../fixtures/search/fr.md"),
            include_str!("../fixtures/search/fr.txt"),
        ),
    ];
    let mut all = 0_usize;
    let mut not_first = Vec::new();
    let mut not_near = Vec::new();
    for (language, texts, searches) in languages {
        let posts = posts(texts);
        let server = Serving::start(&speaking(language, &posts), &[]);
        for line in searches.lines() {
            let (search, best) = line.split_once(" | ").unwrap();
            let apart = best.strip_suffix(" | apart");
            let best = apart.unwrap_or(best);
            let best = posts.iter().find(|(name, ..)| *name == best).unwrap().1;
            let found = titles(&server, search);
            let found: Vec<_> = found
                .iter()
                .map(|title| title.replace("&#39;", "'"))
                .collect();
            let place = found.iter().position(|title| title == best);
            all += 1;
            let told = format!("{language}: {search}: {best} is not first of {found:?}");
            if place != Some(0) {
                not_first.push(told.clone());
            }
            // Those that the rules keep apart are not found, and none of the others is missed.
            if place.is_none_or(|place| place > 2) != apart.is_some() {
                not_near.push(told);
            }
        }
    }
    assert!(all >= 30, "{all} searches");
    assert_eq!(
        not_near, [""; 0],
        "missed, or found although said to be apart"
    );
    assert!((all - not_first.len()) * 100 >= all * 80, "{not_first:#?}");
}
