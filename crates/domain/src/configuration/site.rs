//! The site configuration and its values (data-model.md "Site configuration").

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{
    CrawlerRules, Discovery, FeedSettings, InvalidValue, KeptOut, NoPublic, SETTINGS_SCHEMA,
    SITE_SCHEMA, SitemapSettings,
};
use crate::address::{Address, Addresses, Permalinks};
use crate::content::{ContentKind, ContentTypes, Taxonomies};
use crate::discovery::DiscoveryFiles;
use crate::extension::{MANIFEST_SCHEMA, PluginOrder};
use crate::html::PermittedHtml;
use crate::ingress::{CorsRules, RateLimit};
use crate::media::{LibrarySources, MediaReference};
use crate::menu::Menus;
use crate::policy::ExtensionId;
use crate::redirect::Redirects;
use crate::search::Language;
use crate::setting::SETTINGS_FILE_SCHEMA;
use crate::widget::Regions;

/// A schema version this release reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SchemaVersion(u32);

impl SchemaVersion {
    /// Checks a site configuration's `schema` value.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Unsupported`] for any value other than [`SITE_SCHEMA`].
    pub fn site(found: i64) -> Result<Self, InvalidValue> {
        Self::check(found, SITE_SCHEMA)
    }

    /// Checks a local settings file's `schema` value.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Unsupported`] for any value other than [`SETTINGS_SCHEMA`].
    pub fn settings(found: i64) -> Result<Self, InvalidValue> {
        Self::check(found, SETTINGS_SCHEMA)
    }

    /// Checks the `schema` value of an extension's manifest.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Unsupported`] for any value other than [`MANIFEST_SCHEMA`].
    pub fn manifest(found: i64) -> Result<Self, InvalidValue> {
        Self::check(found, MANIFEST_SCHEMA)
    }

    /// Checks the `schema` value of a file with an extension's settings.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Unsupported`] for any value other than [`SETTINGS_FILE_SCHEMA`].
    pub fn extension_settings(found: i64) -> Result<Self, InvalidValue> {
        Self::check(found, SETTINGS_FILE_SCHEMA)
    }

    fn check(found: i64, newest: u32) -> Result<Self, InvalidValue> {
        if found == i64::from(newest) {
            Ok(Self(newest))
        } else {
            Err(InvalidValue::Unsupported { found, newest })
        }
    }

    /// The version number.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Checks the rules shared by free text: not empty, at most `max` characters, no control
/// characters (other than line feeds when `line_feeds` is set), and no surrounding whitespace.
pub(crate) fn text(value: String, max: usize, line_feeds: bool) -> Result<String, InvalidValue> {
    let length = value.chars().count();
    let first_last = [value.chars().next(), value.chars().next_back()];
    if length == 0 {
        Err(InvalidValue::Empty)
    } else if length > max {
        Err(InvalidValue::TooLong { max, found: length })
    } else if value
        .chars()
        .any(|c| c.is_control() && !(line_feeds && c == '\n'))
    {
        Err(InvalidValue::ControlCharacter)
    } else if first_last.into_iter().flatten().any(char::is_whitespace) {
        Err(InvalidValue::SurroundingWhitespace)
    } else {
        Ok(value)
    }
}

/// The site's title: 1–200 characters, no control characters, no surrounding whitespace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteTitle(String);

impl Default for SiteTitle {
    /// `My site`, the title of a new site whose directory name gives none.
    fn default() -> Self {
        Self("My site".to_owned())
    }
}

impl SiteTitle {
    /// The most characters a title may have.
    pub const MAX: usize = 200;

    /// Checks a title.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], [`InvalidValue::ControlCharacter`], or
    /// [`InvalidValue::SurroundingWhitespace`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        text(value.into(), Self::MAX, false).map(Self)
    }

    /// The title.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The site's description: 1–1,000 characters, line feeds allowed, no other control characters,
/// no surrounding whitespace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteDescription(String);

impl SiteDescription {
    /// The most characters a description may have.
    pub const MAX: usize = 1000;

    /// Checks a description.
    ///
    /// # Errors
    ///
    /// As [`SiteTitle::new`], with line feeds allowed.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        text(value.into(), Self::MAX, true).map(Self)
    }

    /// The description.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The site's public base address: an absolute `http` or `https` address with a host and no user
/// name, password, query, or fragment, stored with a trailing `/` on its path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BaseAddress(url::Url);

impl BaseAddress {
    /// Checks and normalizes a base address: `https://Example.com` becomes
    /// `https://example.com/`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] when it is not an absolute address, has a query or fragment, or
    /// has a path that starts with `/_whisper/`, where the server's own addresses are,
    /// [`InvalidValue::Scheme`] for a scheme other than `http` and `https`, and
    /// [`InvalidValue::Credentials`] when it has a user name or password.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let mut address = url::Url::parse(value).map_err(|_| InvalidValue::Malformed {
            reason: "must be an absolute address such as `https://example.com/`",
        })?;
        if !matches!(address.scheme(), "http" | "https") {
            Err(InvalidValue::Scheme {
                allowed: &["http", "https"],
            })
        } else if !address.username().is_empty() || address.password().is_some() {
            Err(InvalidValue::Credentials)
        } else if address.query().is_some() || address.fragment().is_some() {
            Err(InvalidValue::Malformed {
                reason: "must not have a query (`?`) or fragment (`#`)",
            })
        } else {
            if !address.path().ends_with('/') {
                let path = format!("{}/", address.path());
                address.set_path(&path);
            }
            let base = Self(address);
            if Address::home().on_host(&base).is_servers() {
                Err(InvalidValue::Malformed {
                    reason: "must not have a path that starts with `/_whisper/`, where the \
                             server's own addresses are",
                })
            } else {
                Ok(base)
            }
        }
    }

    /// The address, as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Its path, percent-encoded, starting and ending with `/`, such as `/` or `/blog/`.
    #[must_use]
    pub fn path(&self) -> &str {
        self.0.path()
    }

    /// Whether it starts with `https://`.
    #[must_use]
    pub fn is_encrypted(&self) -> bool {
        self.0.scheme() == "https"
    }

    /// Its host: a name in lower case, or an IP address, which has brackets when it is one of IPv6.
    #[must_use]
    pub fn host(&self) -> &str {
        // An `http` or `https` address always has one.
        self.0.host_str().unwrap_or_default()
    }

    /// Its scheme, host, and port, without a `/` at the end, such as `https://example.com`.
    #[must_use]
    pub fn origin(&self) -> String {
        self.0.origin().ascii_serialization()
    }
}

/// An IANA time-zone name known to the bundled database, stored as the database's own spelling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeZoneName(String);

impl TimeZoneName {
    /// Checks a time-zone name against the bundled database, which gives the same answer on every
    /// machine (research R4).
    ///
    /// # Errors
    ///
    /// [`InvalidValue::UnknownTimeZone`] when the database does not know it.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        jiff::tz::db()
            .get(value)
            .ok()
            .and_then(|zone| zone.iana_name().map(str::to_owned))
            .map(Self)
            .ok_or(InvalidValue::UnknownTimeZone)
    }

    /// Coordinated Universal Time, the default.
    #[must_use]
    pub fn utc() -> Self {
        Self("UTC".to_owned())
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The zone, from the bundled database; a name is only ever made from one the database
    /// knows.
    #[must_use]
    pub fn zone(&self) -> jiff::tz::TimeZone {
        jiff::tz::db()
            .get(&self.0)
            .unwrap_or(jiff::tz::TimeZone::UTC)
    }
}

/// Every time-zone name in the bundled database, for suggestions.
#[must_use]
pub fn time_zone_names() -> Vec<String> {
    jiff::tz::db()
        .available()
        .map(|name| name.as_str().to_owned())
        .collect()
}

/// The name of an environment, such as `production`: 1–32 characters, a lowercase ASCII letter
/// first, then lowercase letters, digits, or `-`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnvironmentName(String);

impl EnvironmentName {
    /// The most characters a name may have.
    pub const MAX: usize = 32;

    /// Checks an environment name.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::Malformed`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Self::checked(value.into())
    }

    /// The checks of [`EnvironmentName::new`], kept out of the generic function.
    fn checked(value: String) -> Result<Self, InvalidValue> {
        let length = value.chars().count();
        let well_formed = value.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && value
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if length == 0 {
            Err(InvalidValue::Empty)
        } else if length > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: length,
            })
        } else if well_formed {
            Ok(Self(value))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must start with a lowercase letter and contain only lowercase letters, \
                         digits, and `-`",
            })
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EnvironmentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A Git branch name: a subset of what `git check-ref-format --branch` accepts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BranchName(String);

impl BranchName {
    /// The most characters a branch name may have.
    pub const MAX: usize = 100;

    /// Checks a branch name (data-model.md `BranchName`).
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::Malformed`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Self::checked(value.into())
    }

    /// The checks of [`BranchName::new`], kept out of the generic function.
    fn checked(value: String) -> Result<Self, InvalidValue> {
        let length = value.chars().count();
        if length == 0 {
            Err(InvalidValue::Empty)
        } else if length > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: length,
            })
        } else if branch_is_well_formed(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must be a branch name of ASCII letters, digits, `-`, `_`, `.`, and `/`, \
                         not starting with `-`, `.`, or `/`, not ending with `/`, `.`, or \
                         `.lock`, without `..`, `//`, or `/.`, and not `HEAD`",
            })
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The branch-name rules other than length.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "Git refuses only the lowercase `.lock` suffix; this is not a file extension check"
)]
fn branch_is_well_formed(value: &str) -> bool {
    value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        && !value.starts_with(['-', '.', '/'])
        && !value.ends_with(['/', '.'])
        && !value.ends_with(".lock")
        && !["..", "//", "/."].iter().any(|part| value.contains(part))
        && value != "HEAD"
}

/// The environments of a site and the branch that holds each: 1–16 entries, no branch named
/// twice.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Environments(BTreeMap<EnvironmentName, BranchName>);

impl Environments {
    /// The most environments a site may have.
    pub const MAX: usize = 16;

    /// Checks a set of environments.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`], [`InvalidValue::TooMany`], or [`InvalidValue::DuplicateBranch`]
    /// naming the later environment, in name order, that repeats a branch.
    pub fn new(entries: BTreeMap<EnvironmentName, BranchName>) -> Result<Self, InvalidValue> {
        if entries.is_empty() {
            return Err(InvalidValue::TooFew { min: 1 });
        }
        if entries.len() > Self::MAX {
            return Err(InvalidValue::TooMany { max: Self::MAX });
        }
        let mut seen: BTreeMap<&BranchName, &EnvironmentName> = BTreeMap::new();
        let duplicate = entries.iter().find_map(|(name, branch)| {
            seen.insert(branch, name)
                .map(|first| (name.clone(), first.clone()))
        });
        match duplicate {
            Some((environment, first)) => Err(InvalidValue::DuplicateBranch { environment, first }),
            None => Ok(Self(entries)),
        }
    }

    /// The environments and their branches, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&EnvironmentName, &BranchName)> {
        self.0.iter()
    }

    /// The branch of `environment`, if the site has it.
    #[must_use]
    pub fn branch(&self, environment: &str) -> Option<&BranchName> {
        self.0
            .iter()
            .find(|(name, _)| name.as_str() == environment)
            .map(|(_, branch)| branch)
    }

    /// The one environment that search engines may list: the one that the site has `named`, or else
    /// `production`, or else the only one there is (specs/038-sitemaps-discovery FR-015).
    ///
    /// # Errors
    ///
    /// [`NoPublic::Unknown`] when the site does not have the one named, and [`NoPublic::Unclear`] when
    /// there are several and none is known to be it.
    pub fn public(&self, named: Option<&EnvironmentName>) -> Result<&EnvironmentName, NoPublic> {
        let of = |wanted: &str| self.0.keys().find(|name| name.as_str() == wanted);
        let only = || self.0.keys().next().filter(|_| self.0.len() == 1);
        match named {
            Some(named) => of(named.as_str()).ok_or(NoPublic::Unknown),
            None => of("production").or_else(only).ok_or(NoPublic::Unclear),
        }
    }
}

/// A site's shared, versioned configuration (data-model.md "Site configuration").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SiteConfiguration {
    title: SiteTitle,
    description: Option<SiteDescription>,
    base_address: BaseAddress,
    time_zone: TimeZoneName,
    environments: Environments,
    taxonomies: Taxonomies,
    content_types: ContentTypes,
    permalinks: Permalinks,
    redirects: Redirects,
    html: PermittedHtml,
    rate_limit: Option<RateLimit>,
    cors: CorsRules,
    theme: Option<ExtensionId>,
    plugin_order: PluginOrder,
    language: Option<Language>,
    search_leaves_out: BTreeSet<ContentKind>,
    feeds: FeedSettings,
    discovery: Discovery,
    sitemap: SitemapSettings,
    crawlers: CrawlerRules,
    menus: Menus,
    regions: Regions,
    library: LibrarySources,
    icon: Option<MediaReference>,
}

impl SiteConfiguration {
    /// A site configuration of the current schema, [`SITE_SCHEMA`], with the built-in taxonomies
    /// only.
    #[must_use]
    pub fn new(
        title: SiteTitle,
        description: Option<SiteDescription>,
        base_address: BaseAddress,
        time_zone: TimeZoneName,
        environments: Environments,
    ) -> Self {
        Self {
            title,
            description,
            base_address,
            time_zone,
            environments,
            taxonomies: Taxonomies::default(),
            content_types: ContentTypes::default(),
            permalinks: Permalinks::default(),
            redirects: Redirects::default(),
            html: PermittedHtml::built_in(),
            rate_limit: Some(RateLimit::default()),
            cors: CorsRules::default(),
            theme: None,
            plugin_order: PluginOrder::default(),
            language: None,
            search_leaves_out: BTreeSet::new(),
            feeds: FeedSettings::default(),
            discovery: Discovery::default(),
            sitemap: SitemapSettings::default(),
            crawlers: CrawlerRules::default(),
            menus: Menus::default(),
            regions: Regions::default(),
            library: LibrarySources::default(),
            icon: None,
        }
    }

    /// The same configuration with `permalinks` (specs/014-permalinks-url-resolution research
    /// R1), checked against its types and taxonomies, which are given first.
    ///
    /// # Errors
    ///
    /// The errors of [`Permalinks::check`].
    pub fn with_permalinks(self, permalinks: Permalinks) -> Result<Self, InvalidValue> {
        permalinks
            .check(&self.content_types, &self.taxonomies)
            .map(|()| Self { permalinks, ..self })
    }

    /// The same configuration with `redirects` (specs/015-redirects research R1), whose addresses
    /// were parsed with its base address.
    #[must_use]
    pub fn with_redirects(self, redirects: Redirects) -> Self {
        Self { redirects, ..self }
    }

    /// The site's redirects: those it declares, and whether changed addresses redirect.
    #[must_use]
    pub const fn redirects(&self) -> &Redirects {
        &self.redirects
    }

    /// The same configuration with `html`, what content may hold (specs/016-content-rendering
    /// research R8).
    #[must_use]
    pub fn with_html(self, html: PermittedHtml) -> Self {
        Self { html, ..self }
    }

    /// The HTML that content may hold: the built-in list and what the site adds to it.
    #[must_use]
    pub const fn html(&self) -> &PermittedHtml {
        &self.html
    }

    /// The same configuration with `rate_limit`, how often one visitor may ask, or `None` for no
    /// limit (specs/019-ingress-controller research R9).
    #[must_use]
    pub fn with_rate_limit(self, rate_limit: Option<RateLimit>) -> Self {
        Self { rate_limit, ..self }
    }

    /// How often one visitor may ask; `None` when there is no limit.
    #[must_use]
    pub const fn rate_limit(&self) -> Option<RateLimit> {
        self.rate_limit
    }

    /// The same configuration with `cors`, which other websites may read what
    /// (specs/019-ingress-controller research R9).
    #[must_use]
    pub fn with_cors(self, cors: CorsRules) -> Self {
        Self { cors, ..self }
    }

    /// Which other websites may read the site's answers: none without a rule.
    #[must_use]
    pub const fn cors(&self) -> &CorsRules {
        &self.cors
    }

    /// The same configuration shown through `theme` (specs/025-theme-runtime research R14), or on the
    /// built-in pages when `None`.
    #[must_use]
    pub fn with_theme(self, theme: Option<ExtensionId>) -> Self {
        Self { theme, ..self }
    }

    /// The theme that the site names, if any. Whether it is installed is not known here.
    #[must_use]
    pub const fn theme(&self) -> Option<&ExtensionId> {
        self.theme.as_ref()
    }

    /// The same configuration whose plugins run in `plugin_order` (specs/026-plugin-response-proposals
    /// research R11).
    #[must_use]
    pub fn with_plugin_order(self, plugin_order: PluginOrder) -> Self {
        Self {
            plugin_order,
            ..self
        }
    }

    /// The order in which the site's plugins run. Whether they are installed is not known here.
    #[must_use]
    pub const fn plugin_order(&self) -> &PluginOrder {
        &self.plugin_order
    }

    /// The same configuration in `language`, whose rules a search goes by (specs/030-site-search
    /// data-model.md), or in none that it names.
    #[must_use]
    pub fn with_language(self, language: Option<Language>) -> Self {
        Self { language, ..self }
    }

    /// The language that the site names, if any.
    #[must_use]
    pub const fn language(&self) -> Option<&Language> {
        self.language.as_ref()
    }

    /// The same configuration whose search page leaves out the items of `kinds`.
    #[must_use]
    pub fn with_search_leaving_out(self, kinds: BTreeSet<ContentKind>) -> Self {
        Self {
            search_leaves_out: kinds,
            ..self
        }
    }

    /// The kinds whose items the search page leaves out. Where the page is, and whether there is
    /// one, is in [`Self::permalinks`].
    #[must_use]
    pub const fn search_leaves_out(&self) -> &BTreeSet<ContentKind> {
        &self.search_leaves_out
    }

    /// The same configuration whose feeds are made by `feeds` (specs/031-feeds data-model.md).
    #[must_use]
    pub fn with_feeds(self, feeds: FeedSettings) -> Self {
        Self { feeds, ..self }
    }

    /// How the site's feeds are made. Where they are, and whether there are any, is in
    /// [`Self::permalinks`].
    #[must_use]
    pub const fn feeds(&self) -> &FeedSettings {
        &self.feeds
    }

    /// The same configuration, which search engines may list as `discovery` says
    /// (specs/038-sitemaps-discovery data-model.md).
    #[must_use]
    pub fn with_discovery(self, discovery: Discovery) -> Self {
        Self { discovery, ..self }
    }

    /// Whether search engines may list the site, and the environment it names for them.
    #[must_use]
    pub const fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    /// The one environment that search engines may list, whether they may list anything or not.
    ///
    /// # Errors
    ///
    /// As [`Environments::public`].
    pub fn public_environment(&self) -> Result<&EnvironmentName, NoPublic> {
        self.environments.public(self.discovery.public.as_ref())
    }

    /// Why search engines are asked not to list what a server of `environment` answers; `None` when they
    /// may (specs/038-sitemaps-discovery FR-014, FR-015).
    #[must_use]
    pub fn kept_out(&self, environment: &EnvironmentName) -> Option<KeptOut> {
        if !self.discovery.search_engines {
            Some(KeptOut::Setting)
        } else if self.public_environment() == Ok(environment) {
            None
        } else {
            Some(KeptOut::Environment)
        }
    }

    /// Which files for crawlers and browsers the site has, in whatever environment.
    #[must_use]
    pub fn discovery_files(&self) -> DiscoveryFiles {
        DiscoveryFiles {
            sitemap: self.sitemap.enabled,
            top_of_host: self.base_address.path() == "/",
            icon: self.icon.is_some(),
        }
    }

    /// The same configuration, whose icon is `icon` (specs/038-sitemaps-discovery FR-024).
    #[must_use]
    pub fn with_icon(self, icon: Option<MediaReference>) -> Self {
        Self { icon, ..self }
    }

    /// The picture that stands for the site.
    #[must_use]
    pub const fn icon(&self) -> Option<&MediaReference> {
        self.icon.as_ref()
    }

    /// The same configuration, whose robots.txt has these rules (specs/038-sitemaps-discovery FR-011).
    #[must_use]
    pub fn with_crawlers(self, crawlers: CrawlerRules) -> Self {
        Self { crawlers, ..self }
    }

    /// What the owner says that crawlers may read.
    #[must_use]
    pub const fn crawlers(&self) -> &CrawlerRules {
        &self.crawlers
    }

    /// The same configuration, whose sitemap has what `sitemap` says.
    #[must_use]
    pub fn with_sitemap(self, sitemap: SitemapSettings) -> Self {
        Self { sitemap, ..self }
    }

    /// What the sitemap has.
    #[must_use]
    pub const fn sitemap(&self) -> &SitemapSettings {
        &self.sitemap
    }

    /// The same configuration with `menus` (specs/034-navigation-menus data-model.md).
    #[must_use]
    pub fn with_menus(self, menus: Menus) -> Self {
        Self { menus, ..self }
    }

    /// The site's menus, and where they are assigned to. Whether what they lead to is there is not known
    /// here.
    #[must_use]
    pub const fn menus(&self) -> &Menus {
        &self.menus
    }

    /// The same configuration with the sources of media `library` (specs/037-media-references data-model.md).
    #[must_use]
    pub fn with_library(self, library: LibrarySources) -> Self {
        Self { library, ..self }
    }

    /// The sources of media that the site names. Whether their plugins are there is not known here.
    #[must_use]
    pub const fn library(&self) -> &LibrarySources {
        &self.library
    }

    /// The same configuration with the widgets in `regions` (specs/035-theme-regions-widgets
    /// data-model.md).
    #[must_use]
    pub fn with_regions(self, regions: Regions) -> Self {
        Self { regions, ..self }
    }

    /// The widgets that the site has placed. Whether the theme has the regions, and what the widgets name is
    /// there, is not known here.
    #[must_use]
    pub const fn regions(&self) -> &Regions {
        &self.regions
    }

    /// The site's permalink settings.
    #[must_use]
    pub const fn permalinks(&self) -> &Permalinks {
        &self.permalinks
    }

    /// The addresses of the site's items, archives, and listings.
    #[must_use]
    pub const fn addresses(&self) -> Addresses<'_> {
        Addresses::new(
            &self.permalinks,
            &self.content_types,
            &self.taxonomies,
            &self.time_zone,
        )
    }

    /// The same configuration with `taxonomies` (specs/012-taxonomies research R1).
    #[must_use]
    pub fn with_taxonomies(self, taxonomies: Taxonomies) -> Self {
        Self { taxonomies, ..self }
    }

    /// The same configuration with `content_types` (specs/013-custom-content-types research R1),
    /// checked against its taxonomies, which are given first.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ReservedType`] for a declared type named after a taxonomy, and
    /// [`InvalidValue::UnknownKind`] when a taxonomy classifies a kind the types do not have, and
    /// the errors of [`Permalinks::check`] against the configuration's permalinks.
    pub fn with_content_types(self, content_types: ContentTypes) -> Result<Self, InvalidValue> {
        let kinds: BTreeSet<ContentKind> = content_types.kinds().collect();
        if let Some(named) = content_types.declared().find(|t| {
            self.taxonomies
                .iter()
                .any(|taxonomy| taxonomy.slug().as_str() == t.kind().folder())
        }) {
            Err(InvalidValue::ReservedType {
                slug: named.kind().folder().to_owned(),
            })
        } else if self
            .taxonomies
            .iter()
            .any(|taxonomy| !taxonomy.kinds().is_subset(&kinds))
        {
            Err(InvalidValue::UnknownKind)
        } else {
            self.permalinks
                .check(&content_types, &self.taxonomies)
                .map(|()| Self {
                    content_types,
                    ..self
                })
        }
    }

    /// The schema version, always [`SITE_SCHEMA`].
    #[must_use]
    pub const fn schema(&self) -> u32 {
        SITE_SCHEMA
    }

    /// The site's title.
    #[must_use]
    pub const fn title(&self) -> &SiteTitle {
        &self.title
    }

    /// The site's description, if any.
    #[must_use]
    pub const fn description(&self) -> Option<&SiteDescription> {
        self.description.as_ref()
    }

    /// The site's public base address.
    #[must_use]
    pub const fn base_address(&self) -> &BaseAddress {
        &self.base_address
    }

    /// The site's time zone.
    #[must_use]
    pub const fn time_zone(&self) -> &TimeZoneName {
        &self.time_zone
    }

    /// The site's environments.
    #[must_use]
    pub const fn environments(&self) -> &Environments {
        &self.environments
    }

    /// The site's taxonomies: the built-ins and those it declares, and its default category.
    #[must_use]
    pub const fn taxonomies(&self) -> &Taxonomies {
        &self.taxonomies
    }

    /// The site's content types: posts, pages, and those it declares.
    #[must_use]
    pub const fn content_types(&self) -> &ContentTypes {
        &self.content_types
    }
}
