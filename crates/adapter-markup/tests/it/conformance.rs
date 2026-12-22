//! `Markdown` honors the `ContentMarkup` contract, and `Insertions` the `InsertionMarkup` contract.

use adapter_markup::{Insertions, Markdown};
use testkit::conformance::{insertion_markup, markup};

#[test]
fn markdown_honors_the_contract() {
    assert_eq!(markup::check(&Markdown), Ok(()));
}

#[test]
fn insertions_honor_the_contract() {
    assert_eq!(insertion_markup::check(&Insertions), Ok(()));
}
