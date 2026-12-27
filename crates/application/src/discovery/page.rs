//! What a page of the site tells search engines (specs/038-sitemaps-discovery research R12).

use domain::address::{PageNumber, Target};
use domain::discovery::{PageMetadata, RobotsRule};
use domain::template::Value;

use crate::configuration::redirects::site_path;
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::places::Places;
use crate::serving::{RenderedItems, SiteView};
use crate::telemetry::Metrics;
use crate::themes::Wanted;

impl<I, K, P, M, Q> SiteView<'_, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// What the page for `wanted` tells, where `found` is what templates get of it. What was asked for is
    /// never in it.
    pub(crate) fn metadata(
        &self,
        wanted: &Wanted<'_>,
        found: &Value,
    ) -> Result<PageMetadata<'_>, IndexError> {
        let robots = match wanted {
            _ if self.kept_out => Some(RobotsRule::KeptOut),
            Wanted::Page(None) => None,
            Wanted::Search(_) => Some(RobotsRule::NotListed),
            Wanted::Page(Some(_)) | Wanted::Own { .. } => Some(RobotsRule::LargePreviews),
        };
        let path = match wanted {
            Wanted::Page(Some(shown)) => self.canonical(&shown.target, shown.page, found)?,
            _ => None,
        };
        let canonical = path.map(|path| self.site.base_address().origin() + &path);
        Ok(PageMetadata {
            canonical,
            robots,
            icon: self.icon,
        })
    }

    /// The path of `page` of `target`: that of an item is in what was `found`.
    fn canonical(
        &self,
        target: &Target,
        page: PageNumber,
        found: &Value,
    ) -> Result<Option<String>, IndexError> {
        if matches!(target, Target::Item(_)) {
            let address = found.part("item").and_then(|item| item.part("address"));
            return Ok(address.and_then(Value::written).map(str::to_owned));
        }
        let addresses = self.index.build().addresses();
        let address = self.visitors().address_now(target)?;
        Ok(address.map(|address| {
            let address = addresses.paged(address, page);
            site_path(&address, self.site.base_address())
        }))
    }
}
