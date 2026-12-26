//! A test in Rust, run by `cargo test`: it builds the theme with `whisper extension build` and asks it
//! for a page with `whisper extension test`. It runs the `whisper` that the environment variable
//! `WHISPER` names, or else the one on the `PATH`.

use whispercms_test::{Expect, Outcome, Plugin, Step};

#[test]
fn a_post_shows_its_title_and_its_body() {
    let theme = Plugin::build(env!("CARGO_MANIFEST_DIR")).unwrap();
    let expect = Expect::outcome(Outcome::Completed)
        .route("fallback")
        .template("single")
        .tried(&["single-post-first", "single-post", "single"])
        .context("item.title", "First")
        .page("The <em>first</em> one.");
    theme
        .test("a post")
        .site("tests/site")
        .moment("2026-12-21T09:00:00Z")
        .send(Step::get("/2026/12/17/first/").expect(expect))
        .run()
        .unwrap()
        .assert_passed();
}
