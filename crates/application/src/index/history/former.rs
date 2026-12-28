//! The addresses found so far, by what had them.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use domain::address::{Address, AddressKey, Segment, Target};
use domain::configuration::SiteConfiguration;
use domain::content::ContentId;
use domain::redirect::Holder;
use domain::repository::CommitId;

use super::FormerAddresses;
use crate::index::ports::FormerAddress;

/// The place in the line of the commit that something left an address with, and that commit.
type Left = (u64, CommitId);

/// The former addresses of each target, from the top of the host, and the place in the line of the
/// commit that each left its address with.
#[derive(Debug, Default)]
pub(super) struct Former {
    targets: BTreeMap<Target, BTreeMap<Address, Left>>,
    /// Each page base of an earlier commit, and the place of the last commit that followed it.
    page_bases: BTreeMap<String, (u64, Segment)>,
}

impl Former {
    /// What an index stored: the `former` addresses, and the `page_bases` before that of its commit, the last one
    /// first. The places of those are only in the right order: the base of its commit is recorded with the next one.
    pub(super) fn stored(
        former: BTreeMap<Target, Vec<FormerAddress>>,
        page_bases: &[Segment],
    ) -> Self {
        let kept = |left: FormerAddress| (left.address, (left.place, left.since));
        let of = |all: Vec<FormerAddress>| all.into_iter().map(kept).collect();
        let bases = (0..).zip(page_bases.iter().rev());
        Self {
            targets: former
                .into_iter()
                .map(|(target, all)| (target, of(all)))
                .collect(),
            page_bases: bases
                .map(|(place, base)| (base.as_str().to_owned(), (place, base.clone())))
                .collect(),
        }
    }

    /// The addresses, as an index stores them.
    pub(super) fn records(&self) -> BTreeMap<Target, Vec<FormerAddress>> {
        let left = |(address, (place, since)): (&Address, &Left)| FormerAddress {
            address: address.clone(),
            place: *place,
            since: since.clone(),
        };
        { self.targets.iter() }
            .map(|(target, all)| (target.clone(), all.iter().map(left).collect()))
            .collect()
    }

    /// Records the page base of `settings`, which the commit at `place` follows.
    pub(super) fn pages(&mut self, place: u64, settings: Option<&SiteConfiguration>) {
        self.page_bases.extend(settings.map(|settings| {
            let base = &settings.permalinks().page_base;
            (base.as_str().to_owned(), (place, base.clone()))
        }));
    }

    /// Records that `target` had `address` until the commit `since` at `place`.
    pub(super) fn left(
        &mut self,
        target: Target,
        address: Address,
        (place, since): (u64, &CommitId),
    ) {
        self.targets
            .entry(target)
            .or_default()
            .insert(address, (place, since.clone()));
    }

    /// Gives the addresses of the item `from` to `to`, which it was renamed to.
    pub(super) fn renamed(&mut self, from: &ContentId, to: ContentId) {
        if let Some(addresses) = self.targets.remove(&Target::Item(from.clone())) {
            let kept = self.targets.entry(Target::Item(to)).or_default();
            for (address, left) in addresses {
                let last = kept.entry(address).or_insert_with(|| left.clone());
                *last = left.max(last.clone());
            }
        }
    }

    /// What was found, below the base address of the present `settings`, on a line of so many `commits`.
    pub(super) fn below(
        self,
        settings: Option<&SiteConfiguration>,
        commits: u64,
    ) -> FormerAddresses {
        let mut found: BTreeMap<AddressKey, (Address, BTreeMap<Target, Left>)> = BTreeMap::new();
        for (target, addresses) in &self.targets {
            for (address, left) in addresses {
                // The home address is never redirected, and one outside the base address is not
                // the site's.
                let below = settings
                    .and_then(|settings| address.below(settings.base_address()))
                    .filter(|address| !address.segments().is_empty());
                if let Some(address) = below {
                    let (_, holders) = found
                        .entry(address.key())
                        .or_insert_with(|| (address, BTreeMap::new()));
                    let last = { holders.entry(target.clone()) }.or_insert_with(|| left.clone());
                    *last = left.clone().max(last.clone());
                }
            }
        }
        let addresses = found
            .into_values()
            .map(|(address, holders)| {
                let mut holders: Vec<_> = { holders.into_iter() }
                    .map(|(target, (place, since))| (Reverse(place), target, since))
                    .collect();
                holders.sort();
                let holders = { holders.into_iter() }
                    .map(|(_, target, since)| Holder { target, since })
                    .collect();
                (address, holders)
            })
            .collect();
        let present = settings.map(|settings| &settings.permalinks().page_base);
        let mut page_bases: Vec<(u64, Segment)> = self
            .page_bases
            .into_values()
            .filter(|(_, base)| Some(base) != present)
            .collect();
        page_bases.sort_by_key(|(place, _)| Reverse(*place));
        FormerAddresses {
            addresses,
            page_bases: page_bases.into_iter().map(|(_, base)| base).collect(),
            commits,
        }
    }
}
