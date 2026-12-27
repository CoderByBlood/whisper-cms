//! Writing an item back as a content file (FR-017, research R11).

use domain::content::{ContentDate, ContentItem, ContentStatus, ContentTitle, Slug};
use domain::media::{Alt, MediaText, Medium};

use super::{ContentFile, FrontMatter};
use crate::configuration::{Key, Node, Position, Value};

/// The value of one front matter field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    /// Text.
    Text(String),
    /// `true` or `false`.
    Boolean(bool),
    /// A date, written in UTC.
    Date(ContentDate),
    /// A whole or decimal number, as written: a decimal always with a point or an exponent.
    Number(String),
    /// A list of values.
    List(Vec<FieldValue>),
    /// Named values, in order.
    Table(Vec<(&'static str, FieldValue)>),
}

impl FieldValue {
    /// The value front matter gives for the custom field value `value`.
    fn of(value: &domain::content::FieldValue) -> Self {
        use domain::content::FieldValue as Custom;
        match value {
            Custom::Integer(number) => Self::Number(number.to_string()),
            Custom::Decimal(number) => Self::Number(format!("{:?}", number.get())),
            Custom::Boolean(value) => Self::Boolean(*value),
            Custom::Date(date) => Self::Date(*date),
            Custom::Media(medium) => Self::medium(medium),
            Custom::List(values) => Self::List(values.iter().map(Self::of).collect()),
            other => Self::Text(other.to_string()),
        }
    }

    /// The value front matter gives for `medium`: its reference alone, if that is all there is.
    pub(crate) fn medium(medium: &Medium) -> Self {
        let text = |text: &str| Self::Text(text.to_owned());
        let file = Self::Text(medium.reference().to_string());
        let alt = match medium.alt() {
            Alt::Text(alt) => Some(("alt", text(alt.as_str()))),
            Alt::Decorative => Some(("decorative", Self::Boolean(true))),
            Alt::Missing => None,
        };
        let caption = medium.caption().map(MediaText::as_str);
        let name = medium.name().map(ContentTitle::as_str);
        let number = |number: Option<u16>| number.map(|number| Self::Number(number.to_string()));
        let known = [
            alt,
            caption.map(|caption| ("caption", text(caption))),
            name.map(|name| ("name", text(name))),
            number(medium.width()).map(|width| ("width", width)),
            number(medium.height()).map(|height| ("height", height)),
        ];
        let known: Vec<_> = known.into_iter().flatten().collect();
        if known.is_empty() {
            file
        } else {
            Self::Table([("file", file)].into_iter().chain(known).collect())
        }
    }
}

/// The fields of `item` that differ from their defaults, in schema order, then its terms of each
/// taxonomy in taxonomy order, as front matter gives them. Reading them back gives an equal item.
#[must_use]
pub fn fields(item: &ContentItem) -> Vec<(String, FieldValue)> {
    let details = item.details();
    let text = |value: &str| FieldValue::Text(value.to_owned());
    let mut fields: Vec<(&str, FieldValue)> = vec![("title", text(details.title.as_str()))];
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
            fields.push((name, FieldValue::Date(*date)));
        }
    }
    if let Some(excerpt) = &details.excerpt {
        fields.push(("excerpt", text(excerpt.as_str())));
    }
    if let Some(image) = &details.featured_image {
        fields.push(("featured_image", FieldValue::medium(image)));
    }
    let media = [
        ("gallery", details.gallery.media()),
        ("attachments", details.attachments.media()),
    ];
    for (name, media) in media {
        if !media.is_empty() {
            let media = media.iter().map(FieldValue::medium).collect();
            fields.push((name, FieldValue::List(media)));
        }
    }
    if let Some(template) = &details.template {
        fields.push(("template", text(template.as_str())));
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
    let terms = details.terms.iter().map(|(taxonomy, references)| {
        let references = references
            .iter()
            .map(|term| text(&term.to_string()))
            .collect();
        (taxonomy.as_str(), FieldValue::List(references))
    });
    fields.extend(terms);
    fields
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// The custom fields of `item`, by name, as its `fields` table gives them: only the values it
/// gives, never a default (specs/013-custom-content-types research R5).
#[must_use]
pub fn custom_fields(item: &ContentItem) -> Vec<(String, FieldValue)> {
    item.details()
        .fields
        .iter()
        .map(|(name, value)| (name.as_str().to_owned(), FieldValue::of(value)))
        .collect()
}

/// The document tree that reading the front matter of `item` gives, one field a line, then its
/// custom fields in a `fields` table.
#[must_use]
pub fn document(item: &ContentItem) -> Node {
    let at = |line: usize| Position::new(u32::try_from(line + 1).unwrap_or(u32::MAX), 1);
    let entries = |fields: Vec<(String, FieldValue)>, first: usize| -> Vec<(Key, Node)> {
        fields
            .into_iter()
            .zip(first..)
            .map(|((name, value), line)| {
                let key = Key {
                    name,
                    position: at(line),
                };
                let node = Node {
                    position: at(line),
                    value: node_value(value, at(line)),
                };
                (key, node)
            })
            .collect()
    };
    let fields = fields(item);
    let line = fields.len();
    let mut top = entries(fields, 0);
    let custom = custom_fields(item);
    if !custom.is_empty() {
        let key = Key {
            name: "fields".to_owned(),
            position: at(line),
        };
        let node = Node {
            position: at(line),
            value: Value::Table(entries(custom, line + 1)),
        };
        top.push((key, node));
    }
    Node {
        position: Position::new(1, 1),
        value: Value::Table(top),
    }
}

/// The value reading `value`, written at `at`, gives.
fn node_value(value: FieldValue, at: Position) -> Value {
    match value {
        FieldValue::Text(text) => Value::String(text),
        FieldValue::Boolean(value) => Value::Boolean(value),
        FieldValue::Date(date) => Value::DateTime(date.to_string()),
        FieldValue::Number(text) => text.parse().map_or_else(
            |_| Value::Float(text.parse().unwrap_or_default()),
            Value::Integer,
        ),
        FieldValue::Table(entries) => Value::Table(
            { entries.into_iter() }
                .map(|(name, value)| {
                    let key = Key {
                        name: name.to_owned(),
                        position: at,
                    };
                    let node = Node {
                        position: at,
                        value: node_value(value, at),
                    };
                    (key, node)
                })
                .collect(),
        ),
        FieldValue::List(values) => Value::Array(
            values
                .into_iter()
                .map(|value| Node {
                    position: at,
                    value: node_value(value, at),
                })
                .collect(),
        ),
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
