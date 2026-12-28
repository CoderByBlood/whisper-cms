//! The final HTML of a site's items (specs/030-site-search research R17), and where a link in an item
//! leads, which a rebuild and a request decide alike.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::markup::Rendered;
use domain::address::Address;
use domain::content::{ContentId, LinkTarget, PatternName, VisibleFrom};
use domain::html::AddressUse;
use domain::media::{PictureSize, Shown};
use domain::repository::RepositoryPath;
use jiff::Timestamp;

use super::media::Referenced;
use super::ports::StoredContent;
use super::states;
use crate::configuration::redirects::site_path;
use crate::content::{ContentFiles, SiteFile, SiteRules, site_file};
use crate::markup::{ContentMarkup, LinkAnswer, Source};
use crate::media::PictureReader;

/// What the links and patterns of an item lead to, for whoever its HTML is made.
pub(crate) trait Known {
    /// The address of the linked item `id`, if the link may lead to it.
    fn address_of(&mut self, id: &ContentId) -> Option<Address>;

    /// The body of the pattern `name`, if there is one.
    fn body_of(&mut self, name: &PatternName) -> Option<String>;

    /// Notes that something leads to the file `path` in `media/`, whose address says nothing about it.
    fn leads_to(&mut self, path: &RepositoryPath);

    /// The width and height of the picture in the file `path`, in `media/`, if they are known.
    fn pixels_of(&mut self, path: &RepositoryPath) -> Option<PictureSize>;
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
    /// How many pictures were asked for of which something is known.
    pictures: &'a mut u64,
}

impl<'a, K: Known> Asked<'a, K> {
    /// What the body of `item` asks, on a site with `rules` of which `known` tells. Every address is counted in
    /// `links`, and every picture of the site or of a source in `pictures`.
    pub(crate) fn new(
        item: &'a ContentId,
        rules: SiteRules<'a>,
        known: &'a mut K,
        (links, pictures): (&'a mut u64, &'a mut u64),
    ) -> Self {
        Self {
            item,
            file: item.to_string(),
            rules,
            known,
            links,
            pictures,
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
        let file = file.as_ref().unwrap_or(&self.file);
        let (item, suffix) = match target(file, written, used, rules, self.known) {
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

    fn picture(&mut self, document: Option<&PatternName>, written: &str) -> Option<Shown> {
        let file = document.map(PatternName::file);
        let file = file.as_ref().unwrap_or(&self.file);
        let target = LinkTarget::in_file(file, written, AddressUse::Load);
        let SiteRules { base, library, .. } = self.rules;
        let (shown, suffix) = match target {
            Ok(LinkTarget::Media { path, suffix }) => {
                let address = LinkTarget::media_address(&path, "", base);
                let pixels = self.known.pixels_of(&path);
                (Some(library.local(address, pixels, base)), suffix)
            }
            Ok(LinkTarget::Library {
                source,
                name,
                suffix,
            }) => (library.medium(&source, &name, None), suffix),
            _ => return None,
        };
        shown.map(|shown| {
            *self.pictures += 1;
            Shown {
                address: shown.address + &suffix,
                ..shown
            }
        })
    }
}

/// The item that `written` in `file` leads to, `None` if there is none of that name, with the rest of the address; or
/// the answer for an address that is no content file.
fn target(
    file: &str,
    written: &str,
    used: AddressUse,
    rules: SiteRules<'_>,
    known: &mut impl Known,
) -> Result<(Option<ContentId>, String), LinkAnswer> {
    match LinkTarget::in_file(file, written, used) {
        Err(error) => Err(LinkAnswer::Refused(error.to_string())),
        Ok(LinkTarget::ContentFile { path, suffix }) => Ok((item_at(&path, rules), suffix)),
        Ok(target) => {
            if let LinkTarget::Media { path, .. } = &target {
                known.leads_to(path);
            }
            Err(outside(target, rules).map_or(LinkAnswer::Nowhere, LinkAnswer::Leads))
        }
    }
}

/// The address of `target`, which is no content file, on a site with `rules`; `None` for a medium with a service
/// that has no address.
pub(crate) fn outside(target: LinkTarget, rules: SiteRules<'_>) -> Option<String> {
    Some(match target {
        LinkTarget::Anchor(address)
        | LinkTarget::Site(address)
        | LinkTarget::Elsewhere(address) => address,
        LinkTarget::Media { path, suffix } | LinkTarget::ContentFile { path, suffix } => {
            LinkTarget::media_address(&path, &suffix, rules.base)
        }
        LinkTarget::Library {
            source,
            name,
            suffix,
        } => rules.library.medium(&source, &name, None)?.address + &suffix,
    })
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
struct Ever<'a, 'f, 'm, F, P> {
    linked: &'a Linked<'a>,
    patterns: &'a BTreeMap<PatternName, String>,
    media: &'a mut Referenced<'f, 'm, F, P>,
    from: Option<Timestamp>,
    /// What was asked for, found or not.
    asked: BTreeSet<states::Asked>,
}

impl<F: ContentFiles, P: PictureReader> Known for Ever<'_, '_, '_, F, P> {
    fn address_of(&mut self, id: &ContentId) -> Option<Address> {
        self.asked.insert(states::Asked::Item(id.clone()));
        let linked = self.linked.get(id);
        let seen = linked.filter(|(visible_from, _)| *visible_from != VisibleFrom::Never);
        seen.and_then(|(visible_from, address)| {
            self.from = self.from.max(address.and(visible_from.instant()));
            address.cloned()
        })
    }

    fn body_of(&mut self, name: &PatternName) -> Option<String> {
        self.asked.insert(states::Asked::Pattern(name.clone()));
        self.patterns.get(name).cloned()
    }

    fn leads_to(&mut self, path: &RepositoryPath) {
        self.asked.insert(states::Asked::Medium(path.clone()));
    }

    fn pixels_of(&mut self, path: &RepositoryPath) -> Option<PictureSize> {
        self.leads_to(path);
        self.media.facts(path)?.pixels
    }
}

/// What the body of an item becomes.
pub(super) struct FinalContent {
    pub(super) content: StoredContent,
    /// How many mistakes it has in its components and patterns.
    pub(super) mistakes: usize,
    /// All that it asked of its site.
    pub(super) asked: BTreeSet<states::Asked>,
}

/// The HTML of the item `id` with the body `body`, with links to all of `linked` that visitors see at
/// some moment, and the moment from which that is what they see; what it asked for; and how many mistakes it has in its components and
/// `patterns`. The files that it shows are added to `media`. `None` for a body over a limit, which the content check
/// refuses.
pub(super) fn final_content(
    markup: &impl ContentMarkup,
    rules: SiteRules<'_>,
    (linked, patterns): (&Linked<'_>, &BTreeMap<PatternName, String>),
    media: &mut Referenced<'_, '_, impl ContentFiles, impl PictureReader>,
    id: &ContentId,
    body: &str,
) -> Option<FinalContent> {
    let mut ever = Ever {
        linked,
        patterns,
        media,
        from: None,
        asked: BTreeSet::new(),
    };
    let (mut links, mut pictures) = (0, 0);
    let asked = Asked::new(id, rules, &mut ever, (&mut links, &mut pictures));
    let rendered = markup.render(body, rules.markup(), asked);
    let from = ever.from;
    let asked = ever.asked;
    { rendered.ok() }.map(|Rendered { content, problems }| FinalContent {
        content: StoredContent { content, from },
        mistakes: problems.len(),
        asked,
    })
}
