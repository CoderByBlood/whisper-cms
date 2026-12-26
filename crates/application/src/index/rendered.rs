//! The final HTML of a site's items (specs/030-site-search research R17), and where a link in an item
//! leads, which a rebuild and a request decide alike.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::markup::Rendered;
use domain::address::Address;
use domain::content::{ContentId, LinkTarget, PatternName, VisibleFrom};
use domain::html::AddressUse;
use domain::repository::RepositoryPath;
use jiff::Timestamp;

use super::ports::StoredContent;
use crate::configuration::redirects::site_path;
use crate::content::{SiteFile, SiteRules, site_file};
use crate::markup::{ContentMarkup, LinkAnswer, Source};

/// What the links and patterns of an item lead to, for whoever its HTML is made.
pub(crate) trait Known {
    /// The address of the linked item `id`, if the link may lead to it.
    fn address_of(&mut self, id: &ContentId) -> Option<Address>;

    /// The body of the pattern `name`, if there is one.
    fn body_of(&mut self, name: &PatternName) -> Option<String>;
}

/// What the body of an item asks of its site.
pub(crate) struct Asked<'a, K> {
    item: &'a ContentId,
    /// The file of the item, from the top of the repository.
    file: String,
    rules: SiteRules<'a>,
    known: &'a mut K,
    /// How many links and other addresses were asked for.
    links: &'a mut u64,
}

impl<'a, K: Known> Asked<'a, K> {
    /// What the body of `item` asks, on a site with `rules` of which `known` tells. Every address is counted in
    /// `links`.
    pub(crate) fn new(
        item: &'a ContentId,
        rules: SiteRules<'a>,
        known: &'a mut K,
        links: &'a mut u64,
    ) -> Self {
        Self {
            item,
            file: item.to_string(),
            rules,
            known,
            links,
        }
    }
}

impl<K: Known> Source for Asked<'_, K> {
    fn address(
        &mut self,
        document: Option<&PatternName>,
        written: &str,
        used: AddressUse,
    ) -> LinkAnswer {
        *self.links += 1;
        let file = document.map(PatternName::file);
        let rules = self.rules;
        let (item, suffix) = match target(file.as_ref().unwrap_or(&self.file), written, used, rules)
        {
            Ok(target) => target,
            Err(answer) => return answer,
        };
        // Its own anchor needs no address, which a draft may not have.
        if document.is_none() && item.as_ref() == Some(self.item) && suffix.starts_with('#') {
            return LinkAnswer::Leads(suffix);
        }
        { item.and_then(|id| self.known.address_of(&id)) }
            .map(|address| site_path(&address, rules.base) + &suffix)
            .map_or(LinkAnswer::Nowhere, LinkAnswer::Leads)
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        self.known.body_of(name)
    }
}

/// The item that `written` in `file` leads to, `None` if there is none of that name, with the rest of the address; or
/// the answer for an address that is no content file.
fn target(
    file: &str,
    written: &str,
    used: AddressUse,
    rules: SiteRules<'_>,
) -> Result<(Option<ContentId>, String), LinkAnswer> {
    match LinkTarget::in_file(file, written, used) {
        Err(error) => Err(LinkAnswer::Refused(error.to_string())),
        Ok(LinkTarget::ContentFile { path, suffix }) => Ok((item_at(&path, rules), suffix)),
        Ok(target) => Err(LinkAnswer::Leads(outside(target, rules))),
    }
}

/// The address of `target`, which is no content file, on a site with `rules`.
pub(crate) fn outside(target: LinkTarget, rules: SiteRules<'_>) -> String {
    match target {
        LinkTarget::Anchor(address)
        | LinkTarget::Site(address)
        | LinkTarget::Elsewhere(address) => address,
        LinkTarget::Media { path, suffix } | LinkTarget::ContentFile { path, suffix } => {
            LinkTarget::media_address(&path, &suffix, rules.base)
        }
    }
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

/// What a rebuild knows of a site: all of `linked` that visitors see at some moment, and the moment from which that
/// is what they see.
struct Ever<'a> {
    linked: &'a Linked<'a>,
    patterns: &'a BTreeMap<PatternName, String>,
    from: Option<Timestamp>,
}

impl Known for Ever<'_> {
    fn address_of(&mut self, id: &ContentId) -> Option<Address> {
        let linked = self.linked.get(id);
        let seen = linked.filter(|(visible_from, _)| *visible_from != VisibleFrom::Never);
        seen.and_then(|(visible_from, address)| {
            self.from = self.from.max(address.and(visible_from.instant()));
            address.cloned()
        })
    }

    fn body_of(&mut self, name: &PatternName) -> Option<String> {
        self.patterns.get(name).cloned()
    }
}

/// The HTML of the item `id` with the body `body`, with links to all of `linked` that visitors see at
/// some moment, and the moment from which that is what they see; and how many mistakes it has in its components and
/// `patterns`. `None` for a body over a limit, which the content check refuses.
pub(super) fn final_content(
    markup: &impl ContentMarkup,
    rules: SiteRules<'_>,
    (linked, patterns): (&Linked<'_>, &BTreeMap<PatternName, String>),
    id: &ContentId,
    body: &str,
) -> Option<(StoredContent, usize)> {
    let mut ever = Ever {
        linked,
        patterns,
        from: None,
    };
    let mut links = 0;
    let asked = Asked::new(id, rules, &mut ever, &mut links);
    let rendered = markup.render(body, rules.markup(), asked);
    let from = ever.from;
    { rendered.ok() }
        .map(|Rendered { content, problems }| (StoredContent { content, from }, problems.len()))
}
