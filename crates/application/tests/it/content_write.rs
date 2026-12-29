//! The document that the front matter of an item is (specs/008-content-files research R11,
//! specs/013-custom-content-types research R5).

#![expect(clippy::panic, reason = "test helpers: a failure fails the test")]

use application::configuration::{Node, Position, Value};
use application::content::document;
use domain::content::{ContentItem, Details, FieldName, FieldValue, Fields, Post};
use testkit::content::sample_items;

/// Each setting of `node`, with its line and that of its value.
fn lines(node: &Node) -> Vec<(&str, u32, u32)> {
    let Value::Table(entries) = &node.value else {
        panic!("a table: {node:?}");
    };
    let one = |(key, node): &'_ (application::configuration::Key, Node)| {
        assert_eq!((key.position.column, node.position.column), (1, 1));
        (key.position.line, node.position.line)
    };
    { entries.iter() }
        .map(|entry| {
            let (key, value) = one(entry);
            (entry.0.name.as_str(), key, value)
        })
        .collect()
}

/// Each field has a line, and the custom ones follow the line of their table.
#[test]
fn a_document_has_a_line_for_each_field() {
    let draft = sample_items().remove(1);
    let own = document(&draft);
    assert_eq!(own.position, Position::new(1, 1));
    assert_eq!(lines(&own), [("title", 1, 1), ("author", 2, 2)]);

    let custom = [("servings", 4), ("time", 30)].map(|(name, value)| {
        let name = FieldName::new(name).unwrap();
        (name, FieldValue::Integer(value))
    });
    let details = Details {
        fields: Fields::new(custom.into()),
        ..draft.details().clone()
    };
    let post = Post::new(draft.kind(), draft.path().clone(), details, false).unwrap();
    let whole = document(&ContentItem::Post(post));
    assert_eq!(
        lines(&whole),
        [("title", 1, 1), ("author", 2, 2), ("fields", 3, 3)]
    );
    let Value::Table(entries) = &whole.value else {
        panic!("a table: {whole:?}");
    };
    let fields = &entries.last().unwrap().1;
    assert_eq!(lines(fields), [("servings", 4, 4), ("time", 5, 5)]);
}
