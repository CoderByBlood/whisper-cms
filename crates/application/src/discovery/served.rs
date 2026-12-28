//! What a running server answers crawlers (specs/038-sitemaps-discovery data-model.md).

use std::sync::Arc;

use domain::configuration::{
    CrawlerRules, EnvironmentName, Fingerprint, KeptOut, SiteConfiguration,
};
use domain::discovery::{SiteIcon, SitemapFile, robots};
use domain::policy::ExtensionId;
use jiff::Timestamp;

use super::ports::{SitemapStore, Stored};
use crate::index::IndexError;

/// `robots.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RobotsFile {
    /// The fingerprint of its text, by which a crawler can tell whether it changed.
    pub tag: Fingerprint,
    /// Its text.
    pub text: String,
}

/// What a server answers crawlers: it is made once for each state of the content, but for the sitemap, which is
/// in `D`.
#[derive(Debug)]
pub struct ServedDiscovery<D> {
    store: Arc<D>,
    key: Fingerprint,
    robots: RobotsFile,
    kept_out: Option<KeptOut>,
    icon: Option<SiteIcon>,
}

impl<D: SitemapStore> ServedDiscovery<D> {
    /// What a server of `environment` answers for `site`, whose extensions `declared` what crawlers may not read,
    /// and whose sitemap is in `store` when it was made for `key`.
    #[must_use]
    pub fn new(
        store: D,
        key: Fingerprint,
        (site, declared): (&SiteConfiguration, &[(&ExtensionId, &CrawlerRules)]),
        environment: &EnvironmentName,
    ) -> Self {
        let kept_out = site.kept_out(environment);
        let listed = kept_out.is_none() && site.sitemap().enabled;
        let sitemap = listed.then(|| SitemapFile::Whole.written(site.base_address()));
        let text = robots(site.crawlers(), declared, sitemap.as_deref()).text;
        Self {
            store: Arc::new(store),
            key,
            robots: RobotsFile {
                tag: Fingerprint::of(text.as_bytes()),
                text,
            },
            kept_out,
            icon: None,
        }
    }

    /// The same, for a site whose icon is `icon`.
    #[must_use]
    pub fn with_icon(self, icon: Option<SiteIcon>) -> Self {
        Self { icon, ..self }
    }

    /// The same server for other content, whose sitemap is made for `key` and whose icon is `icon`.
    #[must_use]
    pub fn at(&self, key: Fingerprint, icon: Option<SiteIcon>) -> Self {
        Self {
            store: Arc::clone(&self.store),
            key,
            robots: self.robots.clone(),
            kept_out: self.kept_out,
            icon,
        }
    }

    /// What the sitemap is made for.
    #[must_use]
    pub const fn key(&self) -> &Fingerprint {
        &self.key
    }

    /// The icon of the site, if it has one that visitors get.
    #[must_use]
    pub const fn icon(&self) -> Option<&SiteIcon> {
        self.icon.as_ref()
    }

    /// The text of `robots.txt`. It needs neither the index nor an extension.
    #[must_use]
    pub const fn robots(&self) -> &RobotsFile {
        &self.robots
    }

    /// Why search engines are asked not to list the site; `None` when they may.
    #[must_use]
    pub const fn kept_out(&self) -> Option<KeptOut> {
        self.kept_out
    }

    /// The `file` of the sitemap at `now`. A site that is kept out has none, whatever is stored.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn sitemap(&self, now: Timestamp, file: &SitemapFile) -> Result<Stored, IndexError> {
        if self.kept_out.is_some() {
            return Ok(Stored::NoFile);
        }
        self.store.file(&self.key, now, file)
    }

    /// The text of `file`, which [`Self::sitemap`] gave with this `tag`; `None` when there is another sitemap
    /// by now.
    ///
    /// # Errors
    ///
    /// [`IndexError`].
    pub fn text(
        &self,
        file: &SitemapFile,
        tag: &Fingerprint,
    ) -> Result<Option<D::Text>, IndexError> {
        self.store.text(file, tag)
    }
}
