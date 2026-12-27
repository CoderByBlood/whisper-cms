//! The schemas of posts and pages, as data. docs/guide/content.md lists the same fields, which a test
//! checks (FR-011).

use crate::configuration::{Field, FieldKind};

/// The version of the content schema. Files do not state it: a change of the content model is
/// made by a migration (Principle X.4). Version 2 holds dates in UTC only; version 1, which was
/// never released, also held days, local times, and other offsets.
pub const CONTENT_SCHEMA_VERSION: u32 = 2;

const TITLE: Field = Field {
    name: "title",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "The title: 1–200 characters on one line.",
};

const SLUG: Field = Field {
    name: "slug",
    kind: FieldKind::String,
    required: false,
    default: Some("the file name"),
    summary: "The name in its address: 1–100 lowercase letters and digits of any script, with single hyphens between them.",
};

const STATUS: Field = Field {
    name: "status",
    kind: FieldKind::String,
    required: false,
    default: Some("\"draft\""),
    summary: "Whether visitors see it: `draft`, `published`, `scheduled`, or `private`.",
};

const AUTHOR: Field = Field {
    name: "author",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "The admin it belongs to: the name of an admin in the policy, enabled or disabled.",
};

const UPDATED: Field = Field {
    name: "updated",
    kind: FieldKind::DateTime,
    required: false,
    default: None,
    summary: "When it was last changed: a date and time in UTC, not before `date`, which it needs.",
};

const EXCERPT: Field = Field {
    name: "excerpt",
    kind: FieldKind::String,
    required: false,
    default: None,
    summary: "A short summary: 1–1,000 characters of plain text; line breaks are allowed.",
};

const FEATURED_IMAGE: Field = Field {
    name: "featured_image",
    kind: FieldKind::StringOrTable,
    required: false,
    default: None,
    summary: "Its picture: a medium, as a table with `file`, and `alt` or `decorative`.",
};

const GALLERY: Field = Field {
    name: "gallery",
    kind: FieldKind::StringOrTableArray,
    required: false,
    default: None,
    summary: "Its pictures, in order: at most 200 media, each as `featured_image`.",
};

const ATTACHMENTS: Field = Field {
    name: "attachments",
    kind: FieldKind::StringOrTableArray,
    required: false,
    default: None,
    summary: "What it offers for download, in order: at most 50 media, each a path in `media/`, `library:…`, or an `https://` address, or a table with `file` and `name`.",
};

const TEMPLATE: Field = Field {
    name: "template",
    kind: FieldKind::String,
    required: false,
    default: None,
    summary: "The template to show it with: one that the site's theme offers for its kind, such as `landing`.",
};

const FIELDS: Field = Field {
    name: "fields",
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "The values of the custom fields its kind declares in `site.toml`, keyed by name.",
};

/// The fields of a post (data-model.md `application::content`).
pub const POST_SCHEMA: &[Field] = &[
    TITLE,
    SLUG,
    STATUS,
    AUTHOR,
    Field {
        name: "date",
        kind: FieldKind::DateTime,
        required: false,
        default: None,
        summary: "When it is published: a date and time in UTC; required unless `status` is `draft`.",
    },
    UPDATED,
    EXCERPT,
    FEATURED_IMAGE,
    GALLERY,
    ATTACHMENTS,
    TEMPLATE,
    Field {
        name: "sticky",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether it is kept at the top of lists: `true` or `false`.",
    },
    Field {
        name: "categories",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("`site.default_category`, if set"),
        summary: "The categories it is filed under: each a defined category's path, such as `guides/rust`, or its last slug when no other category ends with it; at most 100.",
    },
    Field {
        name: "tags",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "Its tags: each a slug, such as `release`, defined in `content/taxonomies/tags.toml` or not; at most 100.",
    },
    FIELDS,
];

/// The fields of a page (data-model.md `application::content`).
pub const PAGE_SCHEMA: &[Field] = &[
    TITLE,
    SLUG,
    STATUS,
    AUTHOR,
    Field {
        name: "date",
        kind: FieldKind::DateTime,
        required: false,
        default: None,
        summary: "When it is published: a date and time in UTC; required when `status` is `scheduled`.",
    },
    UPDATED,
    EXCERPT,
    FEATURED_IMAGE,
    GALLERY,
    ATTACHMENTS,
    TEMPLATE,
    Field {
        name: "parent",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The page it is below: that page's path under `content/pages/`, without `.md`.",
    },
    FIELDS,
];
