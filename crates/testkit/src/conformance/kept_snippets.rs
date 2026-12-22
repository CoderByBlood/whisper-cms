//! The conformance suite of the `KeptSnippets` port.

use application::proposals::KeptSnippets;

use super::verdict;

/// The limit of memory the implementation under test must be made with.
pub const LIMIT: usize = 1 << 20;

/// Checks through the port only that `kept`, which keeps nothing yet and at most [`LIMIT`] bytes,
/// follows the rules of specs/026-plugin-response-proposals contracts/library-api.md.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(kept: &impl KeptSnippets) -> Result<(), String> {
    let give = |html: &str, made: &str| kept.get_or_make(html, || Some(made.to_owned()));
    let keeps = |html: &str| kept.get_or_make(html, || None);
    let made = give("a", "A") == Some("A".to_owned());
    let reused = give("a", "other") == Some("A".to_owned());
    let apart = give("b", "B") == Some("B".to_owned()) && keeps("a") == Some("A".to_owned());
    let failed = keeps("c").is_none() && give("c", "C") == Some("C".to_owned());
    let size = LIMIT / 32;
    let name = |number: usize| format!("{number:0size$}");
    let many = 0..100;
    let given = many
        .clone()
        .all(|number| give(&name(number), "x") == Some("x".to_owned()));
    let held = many
        .filter(|number| keeps(&name(*number)).is_some())
        .count();
    verdict(
        "KeptSnippets",
        [
            (made, "a snippet that is not kept must be made"),
            (reused, "a snippet that is kept must be reused"),
            (apart, "each snippet must have a result of its own"),
            (failed, "a refusal must be given and not kept"),
            (given, "every snippet must be given, whatever is kept"),
            (held * size <= LIMIT, "no more than the limit may be kept"),
            (held > 0, "snippets within the limit must be kept"),
        ],
    )
}
