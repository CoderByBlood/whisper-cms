//! What visitors see of the assigned menus at a moment (research R2, R3).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use domain::address::{Address, Target};
use domain::configuration::SiteConfiguration;
use domain::content::ContentKind;
use domain::menu::{Menu, MenuTarget, Seen, ShownEntry};
use tracing::Span;

use super::left_out::{WhyLeftOut, is_there};
use super::{KeptMenus, PreparedMenu, PreparedMenus};
use crate::configuration::redirects::site_path;
use crate::index::{ContentIndex, IndexError};
use crate::serving::Validity;
use crate::visibility::Visitors;

/// The menus that `site` assigns to locations, as `visitors` see them, and the moments at which they see
/// the same. A menu that is assigned nowhere is not looked at. What an entry leads to is found only among
/// what visitors see, so a hidden target cannot be told from one that is not there.
///
/// Runs in the span `whisper.menus.prepare`, with the number of menus and of their entries.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn prepare<I: ContentIndex>(
    visitors: &Visitors<'_, I>,
    site: &SiteConfiguration,
) -> Result<KeptMenus, IndexError> {
    let assigned = site.menus().assigned();
    let menus: BTreeMap<_, &Menu> = assigned
        .iter()
        .filter_map(|(location, name)| site.menus().at(location).map(|menu| (name, menu)))
        .collect();
    prepare_span(menus.values().copied()).in_scope(|| {
        let mut finding = Finding::new(visitors, site);
        let prepared = menus
            .into_iter()
            .map(|(name, menu)| {
                finding.shown(menu).map(|shown| {
                    let menu = PreparedMenu::new(&shown, site.base_address());
                    (name, Arc::new(menu))
                })
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        let menus = assigned.iter().filter_map(|(location, name)| {
            let menu = prepared.get(name).cloned();
            menu.map(|menu| (location.clone(), menu))
        });
        Ok(KeptMenus {
            menus: PreparedMenus::new(menus.collect()),
            validity: finding.validity,
        })
    })
}

/// The span of preparing `menus`; not generic, so it is made once whatever the index.
fn prepare_span<'a>(menus: impl Iterator<Item = &'a Menu>) -> Span {
    let entries: Vec<usize> = menus.map(|menu| menu.walk().len()).collect();
    tracing::info_span!(
        "whisper.menus.prepare",
        menus = entries.len(),
        entries = entries.iter().sum::<usize>(),
    )
}

/// Finds out what visitors see of targets, each once.
pub(crate) struct Finding<'a, I> {
    visitors: &'a Visitors<'a, I>,
    site: &'a SiteConfiguration,
    seen: HashMap<&'a MenuTarget, Option<Seen>>,
    /// The moments at which everything found is the same.
    pub(crate) validity: Validity,
}

impl<'a, I: ContentIndex> Finding<'a, I> {
    /// Nothing found yet of what `visitors` of `site` see.
    pub(crate) fn new(visitors: &'a Visitors<'a, I>, site: &'a SiteConfiguration) -> Self {
        Self {
            visitors,
            site,
            seen: HashMap::new(),
            validity: Validity::default(),
        }
    }

    /// What visitors see of `target`, or for the owner why they do not.
    pub(super) fn explained(
        &mut self,
        target: &MenuTarget,
    ) -> Result<Result<Seen, WhyLeftOut>, IndexError> {
        if let Some(seen) = self.find(target)? {
            return Ok(Ok(seen));
        }
        let index = self.visitors.index();
        let why = match target {
            MenuTarget::Item(id) => index.get(id)?.map_or(WhyLeftOut::Missing, |item| {
                WhyLeftOut::of(item.item.details(), item.visible_from)
            }),
            _ if is_there(index, target)? => WhyLeftOut::Unlisted,
            _ => WhyLeftOut::Missing,
        };
        Ok(Err(why))
    }

    /// What visitors see of `menu`.
    pub(crate) fn shown(&mut self, menu: &'a Menu) -> Result<Vec<ShownEntry>, IndexError> {
        let walked = menu.walk();
        for target in walked.iter().filter_map(|(_, entry)| entry.target()) {
            if !self.seen.contains_key(target) {
                let seen = self.find(target)?;
                self.seen.insert(target, seen);
            }
        }
        Ok(menu.shown(|target| self.seen.get(target).cloned().flatten()))
    }

    /// What an entry is called that leads to `target` and has no label, whether visitors see that or not.
    pub(super) fn name(&self, target: &MenuTarget) -> Result<Option<String>, IndexError> {
        let index = self.visitors.index();
        Ok(match target {
            MenuTarget::Address(_) => None,
            MenuTarget::FrontPage => Some(self.site.title().as_str().to_owned()),
            MenuTarget::Item(id) => {
                let item = index.get(id)?;
                item.map(|item| item.item.details().title.as_str().to_owned())
            }
            MenuTarget::Term(id) => {
                let term = index.term(id)?;
                term.map(|term| term.term.name().as_str().to_owned())
            }
            MenuTarget::Listing(kind) => {
                let kind = self.site.content_types().get(*kind);
                kind.map(|kind| kind.name().as_str().to_owned())
            }
        })
    }

    /// What visitors see of `target`. An address as written is not looked for.
    fn find(&mut self, target: &MenuTarget) -> Result<Option<Seen>, IndexError> {
        let index = self.visitors.index();
        let found = match target {
            MenuTarget::Address(_) => None,
            MenuTarget::FrontPage => Some((Address::home(), self.site.title().as_str().to_owned())),
            MenuTarget::Item(id) => {
                let (item, validity) = self.visitors.item_noting(id)?;
                self.validity = self.validity.and(validity);
                item.and_then(|item| {
                    let title = item.item.details().title.as_str().to_owned();
                    item.address.map(|address| (address, title))
                })
            }
            MenuTarget::Term(id) => {
                let term = index.term(id)?;
                let defined = term.as_ref().is_some_and(|term| term.term.is_defined());
                let address = self.open(&Target::Term(id.clone()), defined)?;
                address.zip(term.map(|term| term.term.name().as_str().to_owned()))
            }
            MenuTarget::Listing(kind) => {
                self.follow_front(*kind)?;
                let posts = *kind == ContentKind::Post;
                let address = self.open(&Target::Listing(*kind), posts)?;
                let name = self.site.content_types().get(*kind);
                address.zip(name.map(|kind| kind.name().as_str().to_owned()))
            }
        };
        Ok(found.map(|(address, name)| Seen {
            address: site_path(&address, self.site.base_address()),
            name,
        }))
    }

    /// The address of `target` if visitors can open it. What is not `always` there needs an item that they
    /// see: it is there from the first such item on, and until then may appear with any item.
    fn open(&mut self, target: &Target, always: bool) -> Result<Option<Address>, IndexError> {
        let address = self.visitors.address_of(target)?;
        if !always {
            let there = address.is_some();
            let next = if there {
                None
            } else {
                self.visitors.next_change()?
            };
            self.validity = self.validity.and(Validity {
                from: there.then(|| self.visitors.moment()),
                until: next,
            });
        }
        Ok(address)
    }

    /// Takes into account when the front page and the posts page appear, which decide where the listing of the
    /// posts is, if `kind` is posts.
    fn follow_front(&mut self, kind: ContentKind) -> Result<(), IndexError> {
        let front = self.visitors.index().build().permalinks.front.as_ref();
        let front = front.filter(|_| kind == ContentKind::Post);
        let pages = front.map(|front| [Some(front.page()), front.posts()]);
        for page in pages.into_iter().flatten().flatten() {
            let (_, validity) = self.visitors.item_noting(&page)?;
            self.validity = self.validity.and(validity);
        }
        Ok(())
    }
}
