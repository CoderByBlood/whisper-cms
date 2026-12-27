//! The configuration fingerprint (data-model.md "Fingerprint encoding"; research R6).

use std::fmt::{self, Write as _};

use sha2::{Digest, Sha256};

use super::{Discovery, FeedSettings, SiteConfiguration, SitemapSettings};
use crate::address::Permalinks;
use crate::content::{ContentId, ContentKind, TaxonomySlug};
use crate::ingress::RateLimit;

/// Identifies a site configuration's values, whatever their formatting: comments, whitespace, key
/// order, and equivalent spellings never change it, and any changed value does. Displayed as
/// `sha256:` and 64 lowercase hexadecimal digits. Stable for a given release.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// The SHA-256 digest.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The fingerprint with this digest, as a store kept it.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The digest of `bytes`, by which equal texts are found without keeping them.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// The digest of `prefix` and a line for each setting and value of `lines`.
    pub(crate) fn of_lines(prefix: &[u8], lines: impl Iterator<Item = (String, String)>) -> Self {
        let digest = lines.fold(
            Sha256::new_with_prefix(prefix),
            |mut hasher, (key, value)| {
                hasher.update(line(&key, Some(&value)));
                hasher
            },
        );
        Self(digest.finalize().into())
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = self
            .0
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        write!(f, "sha256:{hex}")
    }
}

impl SiteConfiguration {
    /// The fingerprint of this configuration.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use domain::configuration::*;
    /// # fn main() -> Result<(), InvalidValue> {
    /// let site = SiteConfiguration::new(
    ///     SiteTitle::new("Example")?,
    ///     None,
    ///     BaseAddress::parse("https://example.com")?,
    ///     TimeZoneName::utc(),
    ///     Environments::new(BTreeMap::from([(
    ///         EnvironmentName::new("production")?,
    ///         BranchName::new("main")?,
    ///     )]))?,
    /// );
    /// assert!(site.fingerprint().to_string().starts_with("sha256:"));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        let schema = self.schema().to_string();
        let fields = [
            ("schema", Some(schema.as_str())),
            ("site.title", Some(self.title().as_str())),
            (
                "site.description",
                self.description().map(super::SiteDescription::as_str),
            ),
            ("site.base_address", Some(self.base_address().as_str())),
            ("site.time_zone", Some(self.time_zone().as_str())),
        ];
        let environments = self
            .environments()
            .iter()
            .map(|(name, branch)| (format!("environments.{name}"), Some(branch.as_str())));
        // Taxonomy lines are written only when present, so a site that declares none keeps the
        // fingerprint it had before taxonomies existed (specs/012-taxonomies data-model.md).
        let taxonomies = self.taxonomies();
        let default_category = taxonomies.default_category().map(|path| {
            (
                "site.default_category".to_owned(),
                Some(path.as_str().to_owned()),
            )
        });
        let declared = taxonomies.declared().flat_map(|taxonomy| {
            let key = |field: &str| format!("taxonomies.{}.{field}", taxonomy.slug());
            let kinds: Vec<&str> = taxonomy
                .kinds()
                .iter()
                .map(crate::content::ContentKind::folder)
                .collect();
            [
                (key("name"), Some(taxonomy.name().as_str().to_owned())),
                (
                    key("hierarchical"),
                    Some(taxonomy.hierarchical().to_string()),
                ),
                (key("kinds"), Some(kinds.join(","))),
            ]
        });
        // Type lines likewise (specs/013-custom-content-types research R1).
        let types = self.content_types().declared().flat_map(|declared| {
            let key = |field: &str| format!("types.{}.{field}", declared.kind().folder());
            [
                (key("name"), Some(declared.name().as_str().to_owned())),
                (
                    key("hierarchical"),
                    Some(declared.hierarchical().to_string()),
                ),
            ]
        });
        // Field lines likewise, one per field in declaration order, which numbers the queryable
        // ones.
        let fields_of = self.content_types().iter().flat_map(|declared| {
            declared.fields().iter().map(|field| {
                (
                    format!("fields.{}.{}", declared.kind().folder(), field.name()),
                    Some(field_line(field)),
                )
            })
        });
        let owned: Vec<(String, Option<String>)> = default_category
            .into_iter()
            .chain(self.search_lines())
            .chain(self.feed_lines())
            .chain(self.discovery_lines())
            .chain(self.extension_lines())
            .chain(declared)
            .chain(types)
            .chain(fields_of)
            .chain(self.address_lines())
            .chain(
                self.redirects()
                    .lines(self.base_address())
                    .into_iter()
                    // Only what a site adds, so one that adds nothing keeps its fingerprint.
                    .chain(self.html().additions())
                    .chain(self.rate_limit_line())
                    .chain(self.cors().lines())
                    .chain(self.menus().lines())
                    .chain(self.regions().lines())
                    .chain(self.library().lines())
                    .map(|(key, value)| (key, Some(value))),
            )
            .collect();
        let lines = fields
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .chain(environments)
            .chain(
                owned
                    .iter()
                    .map(|(key, value)| (key.clone(), value.as_deref())),
            );
        let digest = lines.fold(
            Sha256::new_with_prefix(b"whispercms-site-configuration\n"),
            |mut hasher, (key, value)| {
                hasher.update(line(&key, value));
                hasher
            },
        );
        Fingerprint(digest.finalize().into())
    }

    /// The lines of the theme (specs/025-theme-runtime) and of the order of plugins
    /// (specs/026-plugin-response-proposals), only when they are set.
    fn extension_lines(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let theme = self.theme().map(ToString::to_string);
        let names = self.plugin_order().names().iter();
        let names: Vec<_> = names.map(ToString::to_string).collect();
        let order = (!names.is_empty()).then(|| names.join(","));
        [("site.theme", theme), ("site.plugin_order", order)]
            .into_iter()
            .filter(|(_, value)| value.is_some())
            .map(|(key, value)| (key.to_owned(), value))
    }

    /// The lines of the language and of what a search leaves out, only when they are set
    /// (specs/030-site-search data-model.md).
    fn search_lines(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let language = self.language().map(ToString::to_string);
        let kinds = self.search_leaves_out().iter();
        let kinds: Vec<&str> = kinds.map(crate::content::ContentKind::folder).collect();
        let left_out = (!kinds.is_empty()).then(|| kinds.join(","));
        [("site.language", language), ("search.leave_out", left_out)]
            .into_iter()
            .filter(|(_, value)| value.is_some())
            .map(|(key, value)| (key.to_owned(), value))
    }

    /// The lines of how feeds are made, only when they are not the defaults (specs/031-feeds
    /// data-model.md).
    fn feed_lines(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let FeedSettings { entries, text } = *self.feeds();
        let defaults = FeedSettings::default();
        let entries = (entries != defaults.entries).then(|| entries.get().to_string());
        let text = (text != defaults.text).then(|| text.as_str().to_owned());
        [("feeds.entries", entries), ("feeds.text", text)]
            .into_iter()
            .filter(|(_, value)| value.is_some())
            .map(|(key, value)| (key.to_owned(), value))
    }

    /// The lines of what crawlers are told, only when they are not the defaults
    /// (specs/038-sitemaps-discovery data-model.md).
    fn discovery_lines(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let Discovery {
            search_engines,
            public,
        } = self.discovery();
        let SitemapSettings {
            enabled,
            without_types,
            without_taxonomies,
            authors,
        } = self.sitemap();
        let off = |on: &bool| (!on).then(|| "false".to_owned());
        let list = |names: Vec<&str>| (!names.is_empty()).then(|| names.join(","));
        let types = without_types.iter().map(ContentKind::folder).collect();
        let taxonomies = without_taxonomies.iter().map(TaxonomySlug::as_str);
        [
            ("discovery.search_engines", off(search_engines)),
            (
                "discovery.public_environment",
                public.as_ref().map(ToString::to_string),
            ),
            ("robots", self.crawler_lines()),
            ("sitemap.enabled", off(enabled)),
            ("sitemap.without_types", list(types)),
            ("sitemap.without_taxonomies", list(taxonomies.collect())),
            ("sitemap.authors", off(authors)),
        ]
        .into_iter()
        .filter(|(_, value)| value.is_some())
        .map(|(key, value)| (key.to_owned(), value))
    }

    /// What the owner says that crawlers may read, as robots.txt says it.
    fn crawler_lines(&self) -> Option<String> {
        let rules = self.crawlers();
        (!rules.is_empty()).then(|| crate::discovery::robots(rules, &[], None).text)
    }

    /// The line of the rate limit, only when it is not the default one
    /// (specs/019-ingress-controller contracts/configuration.md).
    fn rate_limit_line(&self) -> Option<(String, String)> {
        let limit = self.rate_limit();
        (limit != Some(RateLimit::default())).then(|| {
            let value = limit.map_or_else(
                || "off".to_owned(),
                |limit| format!("{} {}", limit.requests_per_minute(), limit.burst()),
            );
            ("rate_limit".to_owned(), value)
        })
    }

    /// The lines of the address settings, only those set (specs/014-permalinks-url-resolution
    /// research R1): a site with WordPress's defaults keeps its fingerprint.
    fn address_lines(&self) -> Vec<(String, Option<String>)> {
        let permalinks = self.permalinks();
        let defaults = Permalinks::default();
        // Told apart from the others, so that a site that only has another search keeps their lines.
        let search = (permalinks.search != defaults.search).then(|| {
            let base = permalinks.search.as_ref().map(ToString::to_string);
            ("search.base".to_owned(), base)
        });
        // Likewise for feeds (specs/031-feeds data-model.md).
        let feeds = (permalinks.feeds != defaults.feeds).then(|| {
            let base = permalinks.feeds.as_ref().map(ToString::to_string);
            ("feeds.base".to_owned(), base)
        });
        // And for the front page (specs/032-default-theme data-model.md).
        let front = permalinks.front.iter().flat_map(|front| {
            let line = |name: &str, page: ContentId| (name.to_owned(), Some(page.to_string()));
            let posts = front.posts().map(|page| line("front_page.posts", page));
            [line("front_page.page", front.page())]
                .into_iter()
                .chain(posts)
        });
        let others = Permalinks {
            search: defaults.search.clone(),
            feeds: defaults.feeds.clone(),
            front: None,
            ..permalinks.clone()
        };
        let settings = (others != defaults)
            .then(|| {
                [
                    ("posts", permalinks.posts.to_string()),
                    ("category_base", permalinks.category_base.to_string()),
                    ("tag_base", permalinks.tag_base.to_string()),
                    ("author_base", permalinks.author_base.to_string()),
                    ("page_base", permalinks.page_base.to_string()),
                    (
                        "date_base",
                        permalinks
                            .date_base
                            .as_ref()
                            .map_or_else(String::new, ToString::to_string),
                    ),
                    ("per_page", permalinks.per_page.get().to_string()),
                ]
                .map(|(name, value)| (format!("permalinks.{name}"), Some(value)))
            })
            .into_iter()
            .flatten();
        let type_addresses = self.content_types().declared().flat_map(|declared| {
            let key = |field: &str| format!("types.{}.{field}", declared.kind().folder());
            [
                declared
                    .base()
                    .map(|base| (key("base"), Some(base.to_string()))),
                declared
                    .permalink()
                    .map(|structure| (key("permalink"), Some(structure.to_string()))),
            ]
            .into_iter()
            .flatten()
        });
        let taxonomy_bases = self.taxonomies().declared().filter_map(|taxonomy| {
            taxonomy.base().map(|base| {
                (
                    format!("taxonomies.{}.base", taxonomy.slug()),
                    Some(base.to_string()),
                )
            })
        });
        settings
            .chain(search)
            .chain(feeds)
            .chain(front)
            .chain(type_addresses)
            .chain(taxonomy_bases)
            .collect()
    }
}

/// The settings of `field`, each `name=value` and separated by `;`, absent ones as `-`.
fn field_line(field: &crate::content::FieldDeclaration) -> String {
    let options = field.options();
    let rules = &options.rules;
    let shown = |value: Option<String>| value.unwrap_or_else(|| "-".to_owned());
    let number = |value: Option<usize>| shown(value.map(|n| n.to_string()));
    let kinds: Vec<&str> = rules
        .kinds
        .iter()
        .map(crate::content::ContentKind::folder)
        .collect();
    [
        ("type", field.field_type().as_str().to_owned()),
        ("list", options.list.to_string()),
        ("required", options.required.to_string()),
        ("queryable", options.queryable.to_string()),
        (
            "default",
            shown(options.default.as_ref().map(ToString::to_string)),
        ),
        (
            "label",
            shown(options.label.as_ref().map(|l| l.as_str().to_owned())),
        ),
        ("min_length", number(rules.min_length)),
        ("max_length", number(rules.max_length)),
        ("min", shown(rules.min.as_ref().map(ToString::to_string))),
        ("max", shown(rules.max.as_ref().map(ToString::to_string))),
        ("values", rules.values.join(",")),
        ("kinds", kinds.join(",")),
        ("min_count", number(rules.min_count)),
        ("max_count", number(rules.max_count)),
    ]
    .into_iter()
    // Only when it is, so that a field from before there was a search keeps its line.
    .chain(
        options
            .searchable
            .then(|| ("searchable", "true".to_owned())),
    )
    .map(|(name, value)| format!("{name}={}:{value}", value.len()))
    .collect::<Vec<_>>()
    .join(";")
}

/// One line of the encoding: `key:<len>:<value>\n`, or `key:-\n` when absent.
fn line(key: &str, value: Option<&str>) -> String {
    value.map_or_else(
        || format!("{key}:-\n"),
        |value| format!("{key}:{}:{value}\n", value.len()),
    )
}
