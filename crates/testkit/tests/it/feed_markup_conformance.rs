//! `FakeFeedMarkup` honors the `FeedMarkup` contract, with a reader of XML of its own.

use testkit::conformance::feed_markup;
use testkit::fakes::{FakeFeedMarkup, FakeMarkup};
use testkit::xml::read;

#[test]
fn the_fake_honors_the_contract() {
    assert_eq!(feed_markup::check(&FakeFeedMarkup), Ok(()));
    assert_eq!(feed_markup::check(&FakeMarkup), Ok(()));
}

#[test]
fn names_have_the_nearest_namespace() -> Result<(), (u32, u32)> {
    let document = read(
        "<a xmlns='1' xmlns:p='2'><p:b xmlns:p='3' p:c='x' c='y'/><p:b/><b xmlns='' xml:lang='en'/></a>",
    )?;
    let names: Vec<_> = document
        .elements
        .iter()
        .map(|one| (one.name.0.as_str(), one.name.1.as_str()))
        .collect();
    assert_eq!(names, [("1", "a"), ("3", "b"), ("2", "b"), ("", "b")]);
    let inside = document.inside(0, "3", "b").next();
    assert_eq!(inside.and_then(|(_, one)| one.attribute("c")), Some("y"));
    Ok(())
}

#[test]
fn text_is_read_with_its_references_and_line_breaks() -> Result<(), (u32, u32)> {
    let document =
        read("<a b='1\n2&#10;'>&#x41;&apos;\r\n<![CDATA[&lt;]]><!-- b -->&quot;&gt;</a>\n")?;
    let root = document.elements.first();
    let text = root.and_then(|root| document.text(root));
    assert_eq!(text.as_deref(), Some("A'\n&lt;\">"));
    let value = root.and_then(|root| root.attribute("b"));
    assert_eq!(value, Some("1 2\n"));
    Ok(())
}
