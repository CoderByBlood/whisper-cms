//! `Markdown` honors the `ContentMarkup` contract.

use adapter_markup::Markdown;
use testkit::conformance::markup;

#[test]
fn markdown_honors_the_contract() {
    assert_eq!(markup::check(&Markdown), Ok(()));
}
