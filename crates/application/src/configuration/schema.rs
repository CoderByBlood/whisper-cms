//! The schemas of the two configuration layers, as data (research R2, R12). The reference tables
//! in docs/guide/configuration.md list the same fields, which a test checks. The policy file schemas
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
    /// An array of whole numbers.
    IntegerArray,
    /// A table.
    Table,
    /// An array of tables.
    TableArray,
    /// An array whose values are texts or tables.
    StringOrTableArray,
    /// Text or a table.
    StringOrTable,
    /// A value of a custom field's own type, or a list of them.
    FieldValue,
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
            Self::IntegerArray => "array of integers",
            Self::Table => "table",
            Self::TableArray => "array of tables",
            Self::StringOrTableArray => "array of strings or tables",
            Self::StringOrTable => "string or table",
            Self::FieldValue => "the field's type",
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
            Self::IntegerArray => "an array of integers",
            Self::Table => "a table",
            Self::TableArray => "an array of tables",
            Self::StringOrTableArray => "an array of strings or tables",
            Self::StringOrTable => "a string or a table",
            Self::FieldValue => "a value of the field's type",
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
        name: "site.language",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The language of the site, by whose rules a search finds other forms of a word.",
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
        name: "site.theme",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The theme that shows the site, `publisher/name`; the built-in pages do when none.",
    },
    Field {
        name: "site.icon",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The picture that stands for the site: a square PNG in `media/`, at least 512 pixels wide.",
    },
    Field {
        name: "site.plugin_order",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The plugins that run first, in this order; the others follow by their full names.",
    },
    Field {
        name: "taxonomies",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The site's own taxonomies, each a `[taxonomies.<slug>]` table.",
    },
    Field {
        name: "types",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The site's own content types, each a `[types.<slug>]` table.",
    },
    Field {
        name: "fields",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The custom fields of each kind, each a `[fields.<kind>.<name>]` table.",
    },
    Field {
        name: "permalinks.posts",
        kind: FieldKind::String,
        required: false,
        default: Some("\"/{year}/{month}/{day}/{slug}/\""),
        summary: "The structure of posts' addresses.",
    },
    Field {
        name: "permalinks.category_base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"category\""),
        summary: "The first segment of category archives.",
    },
    Field {
        name: "permalinks.tag_base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"tag\""),
        summary: "The first segment of tag archives.",
    },
    Field {
        name: "permalinks.author_base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"author\""),
        summary: "The first segment of author archives.",
    },
    Field {
        name: "permalinks.page_base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"page\""),
        summary: "The segment before the number of a numbered page.",
    },
    Field {
        name: "permalinks.date_base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"\""),
        summary: "The first segment of date archives; empty for none.",
    },
    Field {
        name: "permalinks.per_page",
        kind: FieldKind::Integer,
        required: false,
        default: Some("10"),
        summary: "The number of items each page of an archive or listing shows, 1–100.",
    },
    Field {
        name: "permalinks.automatic_redirects",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether an address that changed redirects to the present one.",
    },
    Field {
        name: "search.enabled",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether visitors can search the site.",
    },
    Field {
        name: "search.base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"search\""),
        summary: "The segment that is the address of the search page.",
    },
    Field {
        name: "search.leave_out",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The kinds whose items the search page does not show.",
    },
    Field {
        name: "feeds.enabled",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the site has feeds.",
    },
    Field {
        name: "feeds.base",
        kind: FieldKind::String,
        required: false,
        default: Some("\"feed\""),
        summary: "The segment after a page's address that names its feed.",
    },
    Field {
        name: "feeds.entries",
        kind: FieldKind::Integer,
        required: false,
        default: Some("10"),
        summary: "The number of entries that a feed has at most, 1–100.",
    },
    Field {
        name: "feeds.text",
        kind: FieldKind::String,
        required: false,
        default: Some("\"full\""),
        summary: "What a feed has of each item: `full` text, or a `summary`.",
    },
    Field {
        name: "discovery.search_engines",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether search engines may list the site.",
    },
    Field {
        name: "discovery.public_environment",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The environment that search engines may list; `production`, or the only one, when none.",
    },
    Field {
        name: "sitemap.enabled",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the site has a sitemap.",
    },
    Field {
        name: "sitemap.without_types",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The kinds whose items and listing the sitemap does not have.",
    },
    Field {
        name: "sitemap.without_taxonomies",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The taxonomies whose archives the sitemap does not have.",
    },
    Field {
        name: "sitemap.authors",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the sitemap has the archives of authors.",
    },
    Field {
        name: "robots.disallow",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "What no crawler may read, each a path such as `/drafts/`.",
    },
    Field {
        name: "robots.allow",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "What crawlers may read although a shorter path is disallowed.",
    },
    Field {
        name: "robots.crawlers",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "Rules for single crawlers beside those for all, each a `[robots.crawlers.<name>]` table.",
    },
    Field {
        name: "front_page.page",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The page at the home address, by its path below content/pages, instead of the latest posts.",
    },
    Field {
        name: "front_page.posts",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The page at whose address the latest posts are then, by its path below content/pages.",
    },
    Field {
        name: "menus",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The site's menus, each a list of entries, `[[menus.<name>]]`.",
    },
    Field {
        name: "menu_locations",
        kind: FieldKind::StringTable,
        required: false,
        default: None,
        summary: "The menu that each location of the theme shows, by its name.",
    },
    Field {
        name: "regions",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The widgets in each region of the theme, each a list of them, `[[regions.<region>]]`.",
    },
    Field {
        name: "library",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The places outside the site where media are kept, each a `[library.<name>]` table; at most 32.",
    },
    Field {
        name: "media.variants",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The name of the library that makes the variants of the pictures in `media/`.",
    },
    Field {
        name: "redirects",
        kind: FieldKind::TableArray,
        required: false,
        default: None,
        summary: "The site's own redirects, each a `[[redirects]]` table.",
    },
    Field {
        name: "html.attributes",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "More HTML attributes that content may give any element it may hold.",
    },
    Field {
        name: "html.elements",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "More HTML that content may hold: elements, each with a list of its attributes.",
    },
    Field {
        name: "rate_limit.enabled",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether `whisper serve` limits how often one visitor may ask.",
    },
    Field {
        name: "rate_limit.requests_per_minute",
        kind: FieldKind::Integer,
        required: false,
        default: Some("1200"),
        summary: "The requests one visitor may send a minute, 1–1,000,000.",
    },
    Field {
        name: "rate_limit.burst",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The requests one visitor may send at once, 1–1,000,000; half of those a minute when none.",
    },
    Field {
        name: "cors",
        kind: FieldKind::TableArray,
        required: false,
        default: None,
        summary: "Other websites whose scripts may read this one, each rule a `[[cors]]` table.",
    },
];

/// The settings of each rule for other websites, a `[[cors]]` table of `site.toml`
/// (specs/019-ingress-controller contracts/configuration.md).
pub const CORS_SCHEMA: &[Field] = &[
    Field {
        name: "path",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The address that may be read, with everything below it: a path on the site.",
    },
    Field {
        name: "origins",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The other websites, such as `https://app.example.com`, or `*` alone for every one.",
    },
];

/// The settings of a place where media are kept, a `[library.<name>]` table of `site.toml`
/// (specs/037-media-references contracts/configuration.md).
pub const LIBRARY_SCHEMA: &[Field] = &[
    Field {
        name: "plugin",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The plugin that makes the addresses, such as `acme/photocloud`.",
    },
    Field {
        name: "values",
        kind: FieldKind::StringTable,
        required: false,
        default: None,
        summary: "What the plugin asks for, such as the name of an account.",
    },
];

/// The settings of a crawler, a `[robots.crawlers.<name>]` table of `site.toml`
/// (specs/038-sitemaps-discovery contracts/configuration.md).
pub const CRAWLER_SCHEMA: &[Field] = &[
    Field {
        name: "disallow",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "What it may not read; `/` for everything.",
    },
    Field {
        name: "allow",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "What it may read although a shorter path is disallowed.",
    },
];

/// The settings of an entry of a menu, a `[[menus.<name>]]` table of `site.toml`, and of those below it
/// (specs/034-navigation-menus research R1).
pub const MENU_ENTRY_SCHEMA: &[Field] = &[
    Field {
        name: "label",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What visitors read; the name of the target when none.",
    },
    Field {
        name: "front_page",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "`true` for the home address.",
    },
    Field {
        name: "item",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "An item, by its path below `content/` without `.md`, such as `pages/about`.",
    },
    Field {
        name: "term",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The archive of a term, by its taxonomy and path, such as `categories:boats/sail`.",
    },
    Field {
        name: "listing",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The listing of the `posts`, or of a declared type.",
    },
    Field {
        name: "address",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "A path on the site, or an `https:`, `http:`, `mailto:`, or `tel:` address; needs a `label`.",
    },
    Field {
        name: "below",
        kind: FieldKind::TableArray,
        required: false,
        default: None,
        summary: "The entries below this one, to five levels in all.",
    },
];

/// The settings of a widget, a `[[regions.<region>]]` table of `site.toml`
/// (specs/035-theme-regions-widgets contracts/configuration.md). Which of them it has depends on `widget`.
pub const WIDGET_SCHEMA: &[Field] = &[
    Field {
        name: "widget",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it is: `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu`, or `publisher/name:widget` for one of a plugin. Every widget needs it.",
    },
    Field {
        name: "title",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What is above it, at most 200 characters; the usual title of its kind when not there, and none for `\"\"`.",
    },
    Field {
        name: "type",
        kind: FieldKind::String,
        required: false,
        default: Some("posts"),
        summary: "For `recent-posts`: `posts`, or a declared type whose items have dates.",
    },
    Field {
        name: "term",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "For `recent-posts`: only items with this term or one below it, such as `categories:boats/sail`.",
    },
    Field {
        name: "count",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "How many it shows. For `recent-posts` 1 to 20, usually 5; for `tag-cloud` 1 to 100, usually 45; for `archives` 1 to 120, usually 12.",
    },
    Field {
        name: "dates",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "For `recent-posts`: whether each has its date.",
    },
    Field {
        name: "taxonomy",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "For `categories` one with levels, usually `categories`; for `tag-cloud` any, usually `tags`.",
    },
    Field {
        name: "counts",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "For `categories` and `archives`: whether each has the number of its items.",
    },
    Field {
        name: "nested",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "For `categories`: whether terms are below their parents; `false` shows one list.",
    },
    Field {
        name: "by",
        kind: FieldKind::String,
        required: false,
        default: Some("month"),
        summary: "For `archives`: `month` or `year`.",
    },
    Field {
        name: "html",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "For `html`, which needs it: what it shows, at most 16 KiB, of what content of the site may have, and without `id`.",
    },
    Field {
        name: "menu",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "For `menu`, which needs it: the name of a menu of the site.",
    },
];

/// The settings of each redirect a site declares, a `[[redirects]]` table of `site.toml`
/// (specs/015-redirects research R1).
pub const REDIRECT_SCHEMA: &[Field] = &[
    Field {
        name: "from",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The address to redirect, a path on the site.",
    },
    Field {
        name: "to",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "Where it leads: a path on the site, or an `https://` address.",
    },
    Field {
        name: "permanent",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether it is for good.",
    },
    Field {
        name: "below",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether it also redirects everything below its address.",
    },
];

/// The settings of each custom field a site declares, a `[fields.<kind>.<name>]` table of
/// `site.toml` (specs/013-custom-content-types data-model.md `FieldDeclaration`, `FieldRules`).
pub const FIELD_SCHEMA: &[Field] = &[
    Field {
        name: "type",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The type of its values.",
    },
    Field {
        name: "list",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether its value is a list of values of its type.",
    },
    Field {
        name: "required",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether every item must give it.",
    },
    Field {
        name: "default",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The value of an item that does not give it.",
    },
    Field {
        name: "queryable",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether items may be found and sorted by it.",
    },
    Field {
        name: "searchable",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether a search finds items by the words in it.",
    },
    Field {
        name: "label",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The label editors show; its name when none.",
    },
    Field {
        name: "min_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The fewest characters of a text.",
    },
    Field {
        name: "max_length",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The most characters of a text.",
    },
    Field {
        name: "min",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The least integer, number, or date.",
    },
    Field {
        name: "max",
        kind: FieldKind::FieldValue,
        required: false,
        default: None,
        summary: "The greatest integer, number, or date.",
    },
    Field {
        name: "values",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The values of a choice.",
    },
    Field {
        name: "kinds",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The kinds of items a reference may name.",
    },
    Field {
        name: "min_count",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The fewest values of a list.",
    },
    Field {
        name: "max_count",
        kind: FieldKind::Integer,
        required: false,
        default: None,
        summary: "The most values of a list.",
    },
];

/// The settings of each content type a site declares, a `[types.<slug>]` table of `site.toml`
/// (specs/013-custom-content-types research R1).
pub const TYPE_SCHEMA: &[Field] = &[
    Field {
        name: "name",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The type's name.",
    },
    Field {
        name: "hierarchical",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether its items have parents, as pages do, rather than dates, as posts do.",
    },
    Field {
        name: "base",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The first segment of its addresses; its slug when none.",
    },
    Field {
        name: "permalink",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The structure of a dated type's addresses; `/<base>/{slug}/` when none.",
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
    Field {
        name: "base",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The first segment of its term archives; its slug when none.",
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
        default: Some("\"file\""),
        summary: "Where the secrets store's protection key is: in a `file`, or in the variable of the `environment`.",
    },
    Field {
        name: "secrets.key_file",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Your own key file, relative to this file and outside the site directory. Without it, WhisperCMS makes one in your data folder.",
    },
    Field {
        name: "server.listen",
        kind: FieldKind::String,
        required: false,
        default: Some("\"127.0.0.1:8080\""),
        summary: "The IP address and port `whisper serve` listens on; with port `0` the system chooses a free one.",
    },
    Field {
        name: "server.environment",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The environment `whisper serve` serves; needed when the site has more than one.",
    },
    Field {
        name: "server.trusted_proxies",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[\"127.0.0.0/8\", \"::1\"]"),
        summary: "The IP addresses and networks of the proxies that `whisper serve` believes about who sent a request.",
    },
    Field {
        name: "server.behind_proxy",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether a proxy in front of `whisper serve` encrypts for visitors; only trusted proxies can then ask for the site.",
    },
    Field {
        name: "server.http_listen",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Where `whisper serve` sends visitors from plain HTTP to HTTPS: an IP address and port, or `off`. Port 80 beside port 443 when not given.",
    },
    Field {
        name: "server.additional_hosts",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[]"),
        summary: "Other host names that lead to the site; their visitors are sent to its base address.",
    },
    Field {
        name: "server.notices.from",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Whose notices of new commits `whisper serve` takes: `github`, `gitlab`, or `forgejo`. The secret is `repository.notice`.",
    },
    Field {
        name: "server.certificate.chain",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "A PEM file with your own certificate, followed by its authorities'; relative to this file.",
    },
    Field {
        name: "server.certificate.key",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The PEM file with that certificate's key, which only its owner may read; relative to this file.",
    },
    Field {
        name: "server.automatic_certificate.accept_terms",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "`true` accepts the certificate authority's terms, and has `whisper serve` obtain and renew a certificate by itself.",
    },
    Field {
        name: "server.automatic_certificate.contact",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "An e-mail address at which the certificate authority may reach you.",
    },
    Field {
        name: "server.automatic_certificate.authority",
        kind: FieldKind::String,
        required: false,
        default: Some("\"https://acme-v02.api.letsencrypt.org/directory\""),
        summary: "The address of the certificate authority (ACME).",
    },
    Field {
        name: "server.automatic_certificate.authority_root",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "A PEM file with the only root trusted for a private certificate authority; relative to this file.",
    },
    Field {
        name: "outbound.proxy",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The proxy through which `whisper serve` calls services and its certificate authority: an address with a port, or `none`. That of `HTTPS_PROXY` or `ALL_PROXY` when not given.",
    },
    Field {
        name: "outbound.proxy_user",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The user that the proxy asks for; the password is the secret `outbound.proxy.password`.",
    },
    Field {
        name: "outbound.direct",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The hosts, with those below them, and the networks that are reached without the proxy.",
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
    "types",
    "fields",
    "permalinks",
    "front_page",
    "menus",
    "menu_locations",
    "regions",
    "library",
    "media",
    "redirects",
    "rate_limit",
    "cors",
];
