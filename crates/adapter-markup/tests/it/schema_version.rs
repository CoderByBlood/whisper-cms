//! An index holds the HTML of its site, so HTML that we now write otherwise needs a new index
//! (specs/030-site-search research R17).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_markup::Markdown;
use application::index::INDEX_SCHEMA_VERSION;
use application::markup::{ContentMarkup, Excess, MarkupRules};
use domain::configuration::Fingerprint;
use domain::html::{PermittedHtml, RenderedContent};

use crate::examples::{EXAMPLES, Example, below_the_site};

/// The HTML and outline of every published example, each with its number.
fn rendered() -> String {
    let examples = EXAMPLES.iter().flat_map(|file| {
        let examples: Vec<Example> = serde_json::from_str(file).unwrap();
        examples
    });
    let rendered = examples.map(|example| {
        let rendered: Result<_, Excess> = Markdown.render(
            &example.markdown,
            MarkupRules::html(&PermittedHtml::built_in()),
            below_the_site,
        );
        let content = rendered.map(|rendered| rendered.content);
        let content = content.map(|RenderedContent { html, outline, .. }| {
            format!("RenderedContent {{ html: {html:?}, outline: {outline:?} }}")
        });
        let content = content.map_or_else(
            |excess| format!("Err({excess:?})"),
            |one| format!("Ok({one})"),
        );
        format!("{} {content}\n", example.number)
    });
    rendered.collect::<Vec<_>>().concat()
}

#[test]
fn html_that_changed_has_a_new_schema_version() {
    let now = (
        INDEX_SCHEMA_VERSION,
        Fingerprint::of(rendered().as_bytes()).to_string(),
    );
    let known = (
        14,
        "sha256:ec33c57b498f80fd53f1d6564eca63493d2d6661b337f1a44c3012831bcd2f60".to_owned(),
    );
    assert_eq!(
        now, known,
        "the HTML of content has changed, and an index holds HTML: raise `INDEX_SCHEMA_VERSION` in \
         `crates/application/src/index/ports.rs`, unless this version is not released yet, and \
         write the new version and checksum here"
    );
}
