//! What a served site has for the extensions that decide about its sitemap
//! (specs/038-sitemaps-discovery research R4, R5).

use domain::content::ContentId;
use domain::discovery::NotAdded;
use domain::endpoint::EndpointTable;
use jiff::Timestamp;

use super::answer::ServedSite;
use super::passing::InPassing;
use super::ports::RenderedItems;
use super::view::SiteView;
use crate::content::{Asked, ShownItems, look_up_for_plugin};
use crate::discovery::{SitemapContent, SitemapStore, addable};
use crate::extensions::{LookupRefusal, Reading, Sandbox};
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::places::Places;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::ActiveTheme;

/// The site `served` for its filters, which read its content from `index`. That is of the same commit, and best
/// a reader of their own: visitors would otherwise wait for a filter that reads every item, and it for them.
#[derive(Clone, Copy, Debug)]
pub struct ReadApart<'a, T, I> {
    /// The site.
    pub served: &'a T,
    /// Where filters read its content.
    pub index: &'a I,
}

/// What a site has for a call about entries of its sitemap.
struct EntriesReading<'a, T, I> {
    served: &'a T,
    index: &'a I,
    /// The items that the entries lead to.
    items: &'a [Option<ContentId>],
    moment: Timestamp,
}

impl<I, F, K, P, M, S, T, E, D, Q> Reading
    for EntriesReading<'_, ServedSite<I, F, K, P, M, S, T, E, D, Q>, I>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
    S: Sandbox,
    E: TemplateEngine,
    D: SitemapStore,
{
    fn look_up(&self, lookup: &[u8], _: bool, asked: &mut Asked) -> Result<String, LookupRefusal> {
        let site = self.served.view(self.moment);
        let rendered = InPassing(site.rendered);
        let view = SiteView {
            rendered: &rendered,
            index: self.index,
            site: site.site,
            components: site.components,
            library: site.library,
            about: site.about,
            markup: site.markup,
            metrics: site.metrics,
            turn: site.turn,
            moment: site.moment,
            reader: site.reader,
            kept_out: site.kept_out,
            icon: site.icon,
        };
        look_up_for_plugin(&view, ShownItems::Entries(self.items), lookup, asked)
    }
}

impl<I, F, K, P, M, S, T, E, D, Q> SitemapContent
    for ReadApart<'_, ServedSite<I, F, K, P, M, S, T, E, D, Q>, I>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
    S: Sandbox,
    E: TemplateEngine,
    D: SitemapStore,
{
    fn reading_of<'a>(
        &'a self,
        items: &'a [Option<ContentId>],
        at: Timestamp,
    ) -> impl Reading + 'a {
        EntriesReading {
            served: self.served,
            index: self.index,
            items,
            moment: at,
        }
    }

    fn addable(
        &self,
        address: &str,
        at: Timestamp,
        endpoints: &EndpointTable,
    ) -> Result<Result<String, NotAdded>, IndexError> {
        let site = self.served;
        let routes = site.themes.active.as_ref().map(ActiveTheme::routes);
        addable(address, (self.index, &site.site), at, (endpoints, routes))
    }
}
