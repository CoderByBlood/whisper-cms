//! The addresses found so far, by what had them.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use domain::address::{Address, AddressKey, Segment, Target};
use domain::configuration::SiteConfiguration;
use domain::content::ContentId;
use domain::redirect::Holder;
use domain::repository::LineCommit;

use super::FormerAddresses;

/// The former addresses of each target, from the top of the host, and the place in the line of the
/// commit that each left its address with.
#[derive(Debug, Default)]
pub(super) struct Former {
    targets: BTreeMap<Target, BTreeMap<Address, usize>>,
    /// Each page base of an earlier commit, and the place of the last commit that followed it.
    page_bases: BTreeMap<String, (usize, Segment)>,
}

impl Former {
    /// Records the page base of `settings`, which the commit at `place` follows.
    pub(super) fn pages(&mut self, place: usize, settings: Option<&SiteConfiguration>) {
        self.page_bases.extend(settings.map(|settings| {
            let base = &settings.permalinks().page_base;
            (base.as_str().to_owned(), (place, base.clone()))
        }));
    }

    /// Records that `target` had `address` until the commit at `place`.
    pub(super) fn left(&mut self, target: Target, address: Address, place: usize) {
        self.targets
            .entry(target)
            .or_default()
            .insert(address, place);
    }

    /// Gives the addresses of the item `from` to `to`, which it was renamed to.
    pub(super) fn renamed(&mut self, from: &ContentId, to: ContentId) {
        if let Some(addresses) = self.targets.remove(&Target::Item(from.clone())) {
            let kept = self.targets.entry(Target::Item(to)).or_default();
            for (address, place) in addresses {
                let last = kept.entry(address).or_insert(place);
                *last = place.max(*last);
            }
        }
    }

    /// What was found, below the base address of the present `settings`, for the commits of
    /// `line`.
    pub(super) fn below(
        self,
        settings: Option<&SiteConfiguration>,
        line: &[LineCommit],
    ) -> FormerAddresses {
        let mut found: BTreeMap<AddressKey, (Address, BTreeMap<Target, usize>)> = BTreeMap::new();
        for (target, addresses) in &self.targets {
            for (address, place) in addresses {
                // The home address is never redirected, and one outside the base address is not
                // the site's.
                let below = settings
                    .and_then(|settings| address.below(settings.base_address()))
                    .filter(|address| !address.segments().is_empty());
                if let Some(address) = below {
                    let (_, holders) = found
                        .entry(address.key())
                        .or_insert_with(|| (address, BTreeMap::new()));
                    let last = holders.entry(target.clone()).or_insert(*place);
                    *last = (*place).max(*last);
                }
            }
        }
        let addresses = found
            .into_values()
            .map(|(address, holders)| {
                let mut holders: Vec<(Reverse<usize>, Target)> = holders
                    .into_iter()
                    .map(|(target, place)| (Reverse(place), target))
                    .collect();
                holders.sort();
                let holders = holders
                    .into_iter()
                    .filter_map(|(Reverse(place), target)| {
                        line.get(place).map(|commit| Holder {
                            target,
                            since: commit.id.clone(),
                        })
                    })
                    .collect();
                (address, holders)
            })
            .collect();
        let present = settings.map(|settings| &settings.permalinks().page_base);
        let mut page_bases: Vec<(usize, Segment)> = self
            .page_bases
            .into_values()
            .filter(|(_, base)| Some(base) != present)
            .collect();
        page_bases.sort_by_key(|(place, _)| Reverse(*place));
        FormerAddresses {
            addresses,
            page_bases: page_bases.into_iter().map(|(_, base)| base).collect(),
            commits: line.len(),
        }
    }
}
