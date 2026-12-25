//! The final HTML of a site's items (specs/030-site-search research R17), and where a link in an item
//! leads, which a rebuild and a request decide alike.

use std::collections::BTreeMap;
use std::path::PathBuf;

use domain::address::Address;
use domain::content::{ContentId, LinkTarget, VisibleFrom};
use domain::html::AddressUse;
use domain::repository::RepositoryPath;

use super::ports::StoredContent;
use crate::configuration::redirects::site_path;
use crate::content::{SiteFile, SiteRules, site_file};
use crate::markup::{ContentMarkup, LinkAnswer};

/// Where `written`, in the item `from` of a site with `rules`, leads. `address_of` gives the address
/// of a linked item, if the link may lead to it (specs/016-content-rendering research R6).
pub(crate) fn lead(
    from: &ContentId,
    written: &str,
    used: AddressUse,
    rules: SiteRules<'_>,
    address_of: impl FnOnce(&ContentId) -> Option<Address>,
) -> LinkAnswer {
    let address = match LinkTarget::of(from, written, used) {
        Err(_) => None,
        Ok(
            LinkTarget::Anchor(address)
            | LinkTarget::Site(address)
            | LinkTarget::Elsewhere(address),
        ) => Some(address),
        Ok(LinkTarget::Media { path, suffix }) => {
            Some(LinkTarget::media_address(&path, &suffix, rules.base))
        }
        Ok(LinkTarget::ContentFile { path, suffix }) => match item_at(&path, rules) {
            // Its own anchor needs no address, which a draft may not have.
            Some(id) if id == *from && suffix.starts_with('#') => Some(suffix),
            Some(id) => address_of(&id).map(|address| site_path(&address, rules.base) + &suffix),
            None => None,
        },
    };
    address.map_or(LinkAnswer::Nowhere, LinkAnswer::Leads)
}

/// The item whose file is at `path` on a site with `rules`.
fn item_at(path: &RepositoryPath, rules: SiteRules<'_>) -> Option<ContentId> {
    let below = path.components().skip(1).collect::<PathBuf>();
    match site_file(&below, rules) {
        Some(SiteFile::Item(id)) => Some(id),
        Some(SiteFile::Terms(_)) | None => None,
    }
}

/// What a link to each item of a site needs: from when visitors see the item, and its address.
pub(super) type Linked<'a> = BTreeMap<ContentId, (VisibleFrom, Option<&'a Address>)>;

/// The HTML of the item `id` with the body `body`, with links to all of `linked` that visitors see at
/// some moment, and the moment from which that is what they see. `None` for a body over a limit, which
/// the content check refuses.
pub(super) fn final_content(
    markup: &impl ContentMarkup,
    rules: SiteRules<'_>,
    linked: &Linked<'_>,
    id: &ContentId,
    body: &str,
) -> Option<StoredContent> {
    let mut from = None;
    let content = markup.render(body, rules.html, |written, used| {
        lead(id, written, used, rules, |to| {
            linked
                .get(to)
                .filter(|(visible_from, _)| *visible_from != VisibleFrom::Never)
                .and_then(|(visible_from, address)| {
                    from = from.max(address.and(visible_from.instant()));
                    address.cloned()
                })
        })
    });
    content.ok().map(|content| StoredContent { content, from })
}
