//! What crawlers are told of a site: the `[discovery]` and `[sitemap]` tables
//! (specs/038-sitemaps-discovery data-model.md).

use std::collections::BTreeSet;

use super::EnvironmentName;
use crate::content::{ContentKind, TaxonomySlug};

/// Whether search engines may list the site, and which of its environments.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Discovery {
    /// Whether they may list anything at all.
    pub search_engines: bool,
    /// The environment that they may list, if the site names it.
    pub public: Option<EnvironmentName>,
}

impl Default for Discovery {
    fn default() -> Self {
        Self {
            search_engines: true,
            public: None,
        }
    }
}

/// What the sitemap of a site has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SitemapSettings {
    /// Whether there is one.
    pub enabled: bool,
    /// The kinds whose items and listing are left out.
    pub without_types: BTreeSet<ContentKind>,
    /// The taxonomies whose archives are left out.
    pub without_taxonomies: BTreeSet<TaxonomySlug>,
    /// Whether it has the archives of authors.
    pub authors: bool,
}

impl Default for SitemapSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            without_types: BTreeSet::new(),
            without_taxonomies: BTreeSet::new(),
            authors: true,
        }
    }
}

/// Why search engines are asked not to list what a server answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeptOut {
    /// The site turns them away.
    Setting,
    /// The server's environment is not the public one.
    Environment,
}

impl KeptOut {
    /// How reports name it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Setting => "setting",
            Self::Environment => "environment",
        }
    }
}

/// Why it is not known which environment is the public one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum NoPublic {
    /// There are several, none is `production`, and the site names none.
    #[error("several environments, and none of them is known to be the public one")]
    Unclear,
    /// The site names one that it does not have.
    #[error("the public environment is none of the site's")]
    Unknown,
}
