//! The schemas of the two configuration layers, as data (research R2, R12). The reference tables
//! in docs/configuration.md list the same fields, which a test checks. The policy file schemas
//! (`crate::policy`) use the same types.

/// The kind of value a setting takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A whole number.
    Integer,
    /// Text.
    String,
    /// A table whose values are all text.
    StringTable,
    /// `true` or `false`.
    Boolean,
    /// A date, or a date and time, written without quotes.
    DateTime,
    /// An array of text values.
    StringArray,
    /// A table.
    Table,
    /// An array of tables.
    TableArray,
}

impl FieldKind {
    /// The kind's name, as the reference documentation writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::String => "string",
            Self::StringTable => "table of strings",
            Self::Boolean => "boolean",
            Self::DateTime => "date-time",
            Self::StringArray => "array of strings",
            Self::Table => "table",
            Self::TableArray => "array of tables",
        }
    }

    /// The kind's name with an article, for messages.
    #[must_use]
    pub const fn article(self) -> &'static str {
        match self {
            Self::Integer => "an integer",
            Self::String => "a string",
            Self::StringTable => "a table of strings",
            Self::Boolean => "a boolean",
            Self::DateTime => "a date-time",
            Self::StringArray => "an array of strings",
            Self::Table => "a table",
            Self::TableArray => "an array of tables",
        }
    }
}

/// One setting of a schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// The setting's full dotted name, such as `site.title`.
    pub name: &'static str,
    /// The kind of value it takes.
    pub kind: FieldKind,
    /// Whether a file must give it.
    pub required: bool,
    /// Its default, as the reference documentation writes it, if it has one.
    pub default: Option<&'static str>,
    /// What it is, in one sentence.
    pub summary: &'static str,
}

/// The site configuration, `site.toml` (data-model.md "Site configuration").
pub const SITE_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The schema version of this file.",
    },
    Field {
        name: "site.title",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The site's title.",
    },
    Field {
        name: "site.description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "A short description of the site.",
    },
    Field {
        name: "site.base_address",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The public address the site is served from.",
    },
    Field {
        name: "site.time_zone",
        kind: FieldKind::String,
        required: false,
        default: Some("\"UTC\""),
        summary: "The IANA time zone dates are shown in.",
    },
    Field {
        name: "environments",
        kind: FieldKind::StringTable,
        required: true,
        default: None,
        summary: "Each environment's name and the branch that holds it.",
    },
    Field {
        name: "site.default_category",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The path of the category a post without any is filed under.",
    },
    Field {
        name: "taxonomies",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The site's own taxonomies, each a `[taxonomies.<slug>]` table.",
    },
];

/// The settings of each taxonomy a site declares, a `[taxonomies.<slug>]` table of `site.toml`
/// (specs/012-taxonomies research R1).
pub const TAXONOMY_SCHEMA: &[Field] = &[
    Field {
        name: "name",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The taxonomy's name.",
    },
    Field {
        name: "hierarchical",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether its terms may have parents.",
    },
    Field {
        name: "kinds",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The kinds of content it classifies.",
    },
];

/// The local instance settings (data-model.md "Local instance settings").
pub const SETTINGS_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The schema version of this file.",
    },
    Field {
        name: "site_directory",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The directory that holds the site's repository; relative to this file.",
    },
    Field {
        name: "repository",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Where the site repository comes from: a path or a remote address.",
    },
    Field {
        name: "repository_certificate",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "A PEM file of the certificate authority a self-hosted HTTPS Git server uses, trusted besides the platform's; relative to this file.",
    },
    Field {
        name: "trusted_commit",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The full id of the commit this instance trusts as-is; every later commit must be signed by an authorized signer. `whisper pull` needs it.",
    },
    Field {
        name: "secrets.key",
        kind: FieldKind::String,
        required: false,
        default: Some("\"platform\""),
        summary: "Where the secrets store's protection key comes from: `platform`, `file`, or `environment`.",
    },
    Field {
        name: "secrets.key_file",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The key file when `secrets.key` is `file`; relative to this file, outside the site directory.",
    },
];

/// Names that belong to the site configuration and must not appear in local settings.
pub(crate) const SITE_SETTING_NAMES: &[&str] = &[
    "site",
    "title",
    "description",
    "base_address",
    "time_zone",
    "environments",
    "taxonomies",
];
