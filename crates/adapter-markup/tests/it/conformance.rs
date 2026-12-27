//! `Markdown` honors the `ContentMarkup` contract, `Insertions` the `InsertionMarkup` contract, and
//! `Feeds` the `FeedMarkup` contract.

use adapter_markup::{Feeds, Insertions, Markdown};
use testkit::conformance::{feed_markup, insertion_markup, markup, picture_reader};

#[test]
fn markdown_honors_the_contract() {
    assert_eq!(markup::check(&Markdown), Ok(()));
}

#[test]
fn insertions_honor_the_contract() {
    assert_eq!(insertion_markup::check(&Insertions), Ok(()));
    // What makes pages checks HTML in the same way.
    assert_eq!(insertion_markup::check(&Markdown), Ok(()));
}

#[test]
fn pictures_honor_the_contract() {
    assert_eq!(picture_reader::check(&Markdown), Ok(()));
}

#[test]
fn feeds_honor_the_contract() {
    assert_eq!(feed_markup::check(&Feeds), Ok(()));
    assert_eq!(feed_markup::check(&Markdown), Ok(()));
}
