//! Writing the sitemap (specs/038-sitemaps-discovery research R3).

use std::collections::BTreeMap;

use domain::configuration::{Fingerprint, SiteConfiguration};
use domain::discovery::Section;
use domain::policy::ExtensionId;
use jiff::Timestamp;

use super::entries::Pass;
use super::files::Files;
use super::filter::{Decided, SitemapFilters, decide};
use super::ports::{Made, SitemapStore};
use crate::index::{ContentIndex, IndexError};
use crate::visibility::Visitors;

/// A sitemap that was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// What it was made from.
    pub made: Made,
    /// How many files it has.
    pub files: usize,
    /// How many addresses are not in it, as they are longer than a sitemap allows.
    pub too_long: u64,
    /// What each extension decided that could be asked.
    pub decided: BTreeMap<ExtensionId, Decided>,
}

/// Writes the sitemap of `site` into `store`, of what visitors see in `index` at `now` and what `filters`
/// make of that, and says that it was made for `key`. It is made for the last moment at which something became visible, so that it is
/// the same whenever it is written.
///
/// The extensions decide before anything is written, as that can take a while. One that fails has no part in it. If
/// what is written is not `wanted` any more by then, as the site changed, nothing is, and there is `None`.
///
/// # Errors
///
/// [`IndexError::InUse`] while something else writes, [`IndexError::Damaged`], and
/// [`IndexError::Unwritable`]. The former sitemap is as it was then.
pub fn write<I: ContentIndex, F: SitemapFilters, S: SitemapStore>(
    (index, site): (&I, &SiteConfiguration),
    filters: &F,
    store: &S,
    key: Fingerprint,
    now: Timestamp,
    wanted: &impl Fn() -> bool,
) -> Result<Option<Written>, IndexError> {
    let until = index.next_change(now)?;
    let last = Visitors::new(index, now).last_change()?;
    let at = last.unwrap_or_else(|| Timestamp::UNIX_EPOCH.min(now));
    let Some(decisions) = decide((index, site), filters, at, wanted)? else {
        return Ok(None);
    };
    let mut left_out = decisions.left.of_each();
    let mut files = Files::new(store.write()?, site.base_address());
    let mut pass = Pass::new(Visitors::new(index, at), site);
    pass.run(&mut |section, found| {
        if left_out() {
            Ok(())
        } else {
            files.add(section, found.entry)
        }
    })?;
    let mut added = decisions.added.into_iter();
    added.try_for_each(|entry| files.add(Section::Site, entry))?;
    let made = Made {
        key,
        at,
        until,
        entries: files.entries(),
        without: decisions.without,
    };
    let too_long = pass.too_long;
    files.finish(&made).map(|files| {
        Some(Written {
            made,
            files,
            too_long,
            decided: decisions.by,
        })
    })
}
