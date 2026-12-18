//! Writing an item back as a content file (FR-017, research R11).

use domain::content::{ContentItem, ContentStatus, Slug, WrittenDate};

use super::{ContentFile, FrontMatter};
use crate::configuration::{Key, Node, Position, Value};

/// The value of one front matter field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    /// Text.
    Text(String),
    /// `true` or `false`.
    Boolean(bool),
    /// A date, as written.
    Date(WrittenDate),
}

/// The fields of `item` that differ from their defaults, in schema order, as front matter
/// gives them. Reading them back gives an equal item.
#[must_use]
pub fn fields(item: &ContentItem) -> Vec<(&'static str, FieldValue)> {
    let details = item.details();
    let text = |value: &str| FieldValue::Text(value.to_owned());
    let mut fields = vec![("title", text(details.title.as_str()))];
    if Slug::from_file_name(item.path().name()).as_ref() != Ok(&details.slug) {
        fields.push(("slug", text(details.slug.as_str())));
    }
    if details.status != ContentStatus::Draft {
        fields.push(("status", text(details.status.as_str())));
    }
    fields.push(("author", text(details.author.as_str())));
    let dates = [
        ("date", details.dates.date()),
        ("updated", details.dates.updated()),
    ];
    for (name, date) in dates {
        if let Some(date) = date {
            fields.push((name, FieldValue::Date(date.written())));
        }
    }
    if let Some(excerpt) = &details.excerpt {
        fields.push(("excerpt", text(excerpt.as_str())));
    }
    if let Some(image) = &details.featured_image {
        fields.push(("featured_image", text(image.as_str())));
    }
    match item {
        ContentItem::Post(post) if post.sticky() => {
            fields.push(("sticky", FieldValue::Boolean(true)));
        }
        ContentItem::Page(page) => {
            if let Some(parent) = page.parent() {
                fields.push(("parent", text(parent.as_str())));
            }
        }
        ContentItem::Post(_) => {}
    }
    fields
}

/// The document tree that reading the front matter of `item` gives, one field a line.
#[must_use]
pub fn document(item: &ContentItem) -> Node {
    let at = |line: usize| Position::new(u32::try_from(line + 1).unwrap_or(u32::MAX), 1);
    let entries = fields(item)
        .into_iter()
        .enumerate()
        .map(|(line, (name, value))| {
            let value = match value {
                FieldValue::Text(text) => Value::String(text),
                FieldValue::Boolean(value) => Value::Boolean(value),
                FieldValue::Date(date) => Value::DateTime(date.to_string()),
            };
            let key = Key {
                name: name.to_owned(),
                position: at(line),
            };
            (
                key,
                Node {
                    position: at(line),
                    value,
                },
            )
        })
        .collect();
    Node {
        position: Position::new(1, 1),
        value: Value::Table(entries),
    }
}

/// The text of `file`: its front matter in its format between the format's delimiter lines, then
/// its body. Reading it back gives an equal [`ContentFile`].
#[must_use]
pub fn write_content_file(front_matter: &impl FrontMatter, file: &ContentFile) -> String {
    let delimiter = file.format.delimiter();
    let fields = front_matter.render(file.format, &file.item);
    format!("{delimiter}\n{fields}{delimiter}\n{}", file.body)
}
