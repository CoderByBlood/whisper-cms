//! The redirects an index keeps: those the site declares, and those from the addresses its history
//! had (specs/015-redirects research R4).

use std::collections::BTreeMap;

use domain::address::{Address, AddressKey, Segment, Target};
use domain::redirect::{Declared, Holder, Redirects, StoredRedirect};
use domain::repository::CommitId;

use super::history::{Before, Reader, walk};
use super::ports::FormerAddress;
use crate::configuration::ConfigurationFiles;
use crate::content::{FrontMatter, SiteRules};
use crate::repository::{GitError, SiteRepository};

/// What an index keeps of a site's redirects.
#[derive(Debug, Default)]
pub(super) struct Kept {
    /// The redirects from each address, in the order of the addresses' keys.
    pub(super) redirects: Vec<StoredRedirect>,
    /// The page bases earlier commits had, the last one first.
    pub(super) page_bases: Vec<Segment>,
    /// The former addresses that the redirects are made from.
    pub(super) former: BTreeMap<Target, Vec<FormerAddress>>,
    /// How many commits the line has; 0 if it was not read.
    pub(super) line: u64,
}

impl Kept {
    /// How many of the addresses redirect by themselves.
    pub(super) fn automatic(&self) -> usize {
        self.redirects
            .iter()
            .filter(|redirect| !redirect.holders().is_empty())
            .count()
    }
}

/// The address of each item, term, and listing, if it has one.
pub(super) type Present = BTreeMap<Target, Option<AddressKey>>;

/// The redirects that a site with `rules` declares, where `present` has the addresses.
pub(super) fn declared_redirects(rules: SiteRules<'_>, present: &Present) -> Kept {
    Kept {
        redirects: merged(rules.redirects, Vec::new(), present),
        ..Kept::default()
    }
}

/// The redirects of the site with `rules` at `commit`, where each item, term, and listing of
/// `present` has the address given, if any. The history of `repository` is read only when changed
/// addresses redirect. Runs in the span `whisper.redirects.derive`, with the numbers of commits
/// and of addresses that redirect by themselves. What an index knows of the line `before` is not read again.
pub(super) fn kept_redirects(
    repository: &impl SiteRepository,
    files: &impl ConfigurationFiles,
    front_matter: &impl FrontMatter,
    commit: &CommitId,
    rules: SiteRules<'_>,
    present: &Present,
    before: Option<Before<'_>>,
) -> Result<Kept, GitError> {
    if !rules.redirects.automatic() {
        return Ok(declared_redirects(rules, present));
    }
    let span = tracing::info_span!(
        "whisper.redirects.derive",
        commits = tracing::field::Empty,
        automatic = tracing::field::Empty,
        outcome = tracing::field::Empty,
    );
    let reader = Reader {
        repository,
        files,
        front_matter,
    };
    let found = span.in_scope(|| walk(&reader, commit, before));
    span.record("outcome", if found.is_ok() { "derived" } else { "failed" });
    found.map(|walked| {
        let records = walked.records();
        let former = walked.found();
        let kept = Kept {
            redirects: merged(rules.redirects, former.addresses, present),
            page_bases: former.page_bases,
            former: records,
            line: former.commits,
        };
        span.record("commits", former.commits);
        span.record("automatic", kept.automatic());
        kept
    })
}

/// The redirects from each address: the one `declared` there, and to those of its `former` holders
/// that are `present` at another address. An item's is left out where a declared one always
/// answers first, as is every one that a declared redirect covers with everything below it.
fn merged(
    declared: &Redirects,
    former: Vec<(Address, Vec<Holder>)>,
    present: &Present,
) -> Vec<StoredRedirect> {
    let mut found: BTreeMap<AddressKey, (Address, Option<Declared>, Vec<Holder>)> = declared
        .declared()
        .iter()
        .map(|redirect| {
            let from = redirect.from();
            (
                from.key(),
                (from.clone(), Some(redirect.clone()), Vec::new()),
            )
        })
        .collect();
    for (address, holders) in former {
        let key = address.key();
        if !declared.covers_below(&key) {
            let (_, exact, kept) = found
                .entry(key.clone())
                .or_insert_with(|| (address, None, Vec::new()));
            kept.extend(holders.into_iter().filter(|holder| {
                let item = matches!(holder.target, Target::Item(_));
                let moved = present
                    .get(&holder.target)
                    .is_some_and(|now| now.as_ref() != Some(&key));
                moved && !(item && exact.is_some())
            }));
        }
    }
    found
        .into_values()
        .filter_map(|(address, declared, holders)| {
            // Only an address with neither is refused: each rule of `new` is kept above.
            StoredRedirect::new(address, declared, holders).ok()
        })
        .collect()
}
