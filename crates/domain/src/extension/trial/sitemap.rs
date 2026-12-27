//! What an extension decides about the sitemap of the site of its tests
//! (specs/038-sitemaps-discovery contracts/sdk.md, *Test files*).

use std::collections::{BTreeMap, BTreeSet};

use super::{Difference, counts, in_brackets};
use crate::discovery::NotAdded;

/// What an extension must decide about the sitemap. Only what is given is compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectedSitemap {
    /// Every address that is in the sitemap because of it.
    pub adds: Option<BTreeSet<String>>,
    /// Every address that is not in the sitemap because of it.
    pub leaves_out: Option<BTreeSet<String>>,
    /// How many addresses are not added for each reason; for those not named, none.
    pub not_added: Option<BTreeMap<NotAdded, u64>>,
}

/// What an extension decided about the sitemap: addresses from the `/` after the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SitemapChanges {
    /// Those that are in the sitemap because of it.
    pub adds: BTreeSet<String>,
    /// Those that are not in the sitemap because of it.
    pub leaves_out: BTreeSet<String>,
    /// Those that it wanted to add, as it wrote them, and why they are not in the sitemap.
    pub not_added: Vec<(String, NotAdded)>,
}

impl ExpectedSitemap {
    /// What of this does not hold for `found`; of a sitemap that nobody was asked about, nothing is changed.
    pub(super) fn compare(&self, found: Option<&SitemapChanges>) -> Vec<Difference> {
        let nothing = SitemapChanges::default();
        let found = found.unwrap_or(&nothing);
        let mut reasons = BTreeMap::new();
        for (_, reason) in &found.not_added {
            *reasons.entry(*reason).or_default() += 1;
        }
        let shown =
            |all: &BTreeSet<String>| in_brackets(all.iter().map(|address| format!("{address:?}")));
        let sets = [
            ("adds", &self.adds, &found.adds),
            ("leaves_out", &self.leaves_out, &found.leaves_out),
        ];
        let sets = sets.into_iter().filter_map(|(field, expected, found)| {
            let expected = expected.as_ref().filter(|expected| *expected != found)?;
            Some(Difference::new(field, &shown(expected), &shown(found)))
        });
        let not_added = self.not_added.as_ref();
        let not_added = not_added
            .map_or_default(|expected| counts("not_added", expected, &reasons, NotAdded::as_str));
        sets.chain(not_added).collect()
    }
}
