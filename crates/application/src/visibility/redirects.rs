//! `list_redirects`: every redirect of the index and where it leads at a moment, for
//! administration (specs/015-redirects US4, research R9).

use domain::address::{Address, RequestPath, Resolution};
use domain::redirect::{Declared, Destination, RedirectReason, StoredRedirect};
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use super::Visitors;
use super::list::{ListError, same_site};
use crate::content::SiteRules;
use crate::index::{ContentIndex, IndexError, IndexStore};

/// How many addresses are read from the index at a time.
const PAGE: u64 = 1_000;

/// One redirect as `list_redirects` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRedirect {
    /// The address it leads from.
    pub from: Address,
    /// Why there is one: [`RedirectReason::Declared`] or [`RedirectReason::Automatic`].
    pub reason: RedirectReason,
    /// Whether it is for good.
    pub permanent: bool,
    /// Whether it covers everything below its address too.
    pub below: bool,
    /// Where it leads at the moment, every other redirect followed; `None` when visitors see
    /// nothing of what an automatic one led to.
    pub to: Option<Destination>,
    /// Whether it leads anywhere: to something visitors see, or to another site.
    pub leads: bool,
    /// For an automatic one, the commit since which the address does not name what it leads to,
    /// or, when that is nothing, what left it last.
    pub since: Option<CommitId>,
}

/// Every redirect of an index, and where each leads at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedirectReport {
    /// The commit the index was built from.
    pub commit: CommitId,
    /// The moment.
    pub moment: Timestamp,
    /// The redirects in the order of their addresses' keys; of one address, the declared first.
    pub redirects: Vec<ListedRedirect>,
}

/// Every redirect of the index of `store`, and where it leads at `moment`, after checking that the
/// index was built from `checked_out` with the settings of `rules`. Runs in the span
/// `whisper.redirect.list`, with the outcome and the number of redirects, never an address.
///
/// # Errors
///
/// As [`super::list_content`].
pub fn list_redirects<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
    moment: Timestamp,
) -> Result<RedirectReport, ListError> {
    let span = list_span();
    let listed = span.in_scope(|| {
        let index = store.open()?;
        same_site(index.build(), checked_out, rules)?;
        let redirects = Visitors::new(&index, moment).redirects()?;
        Ok(RedirectReport {
            commit: checked_out.clone(),
            moment,
            redirects,
        })
    });
    record(&span, listed.as_ref());
    listed
}

/// The span of a listing; not generic, so it is made once whatever the store.
fn list_span() -> Span {
    tracing::info_span!(
        "whisper.redirect.list",
        outcome = tracing::field::Empty,
        redirects = tracing::field::Empty,
    )
}

/// Records the outcome of `listed` in `span`, and how many redirects it lists.
fn record(span: &Span, listed: Result<&RedirectReport, &ListError>) {
    span.record("outcome", listed.map_or_else(ListError::kind, |_| "listed"));
    if let Ok(report) = listed {
        span.record("redirects", report.redirects.len());
    }
}

impl<I: ContentIndex> Visitors<'_, I> {
    /// Every redirect of the index, and where it leads at the moment.
    fn redirects(&self) -> Result<Vec<ListedRedirect>, IndexError> {
        let mut listed = Vec::new();
        let mut after = None;
        loop {
            let page = self.index.redirects(after.as_ref(), PAGE)?;
            let Some(last) = page.last() else {
                return Ok(listed);
            };
            after = Some(last.address().key());
            for redirect in &page {
                if let Some(declared) = redirect.declared() {
                    listed.push(self.listed_declared(declared)?);
                }
                if let Some(automatic) = self.listed_automatic(redirect)? {
                    listed.push(automatic);
                }
            }
        }
    }

    /// The declared redirect `redirect`, followed to the last address.
    fn listed_declared(&self, redirect: &Declared) -> Result<ListedRedirect, IndexError> {
        let (to, leads) = match redirect.to() {
            Destination::Elsewhere(_) => (redirect.to().clone(), true),
            Destination::Site { address, slash } => {
                let first = (redirect.to().clone(), redirect.permanent());
                match self.follow(RequestPath::of(address, *slash), Some(first))? {
                    Resolution::Redirect { to, target, .. } => {
                        let elsewhere = matches!(to, Destination::Elsewhere(_));
                        (to, elsewhere || target.is_some())
                    }
                    // More redirects than are followed.
                    _ => (redirect.to().clone(), false),
                }
            }
        };
        Ok(ListedRedirect {
            from: redirect.from().clone(),
            reason: RedirectReason::Declared,
            permanent: redirect.permanent(),
            below: redirect.below(),
            to: Some(to),
            leads,
            since: None,
        })
    }

    /// The automatic redirect of `redirect`, if its address had a holder: to the first that
    /// visitors see. There is none while that one is there again, as the posts are on their page.
    fn listed_automatic(
        &self,
        redirect: &StoredRedirect,
    ) -> Result<Option<ListedRedirect>, IndexError> {
        let mut found = None;
        for holder in redirect.holders() {
            if let Some(address) = self.address_of(&holder.target)? {
                found = Some((Destination::site(address), holder));
                break;
            }
        }
        let leads = found.is_some();
        let (to, holder) = found.unzip();
        let from = Destination::site(redirect.address().clone());
        Ok(holder
            .or_else(|| redirect.holders().first())
            .filter(|_| to.as_ref() != Some(&from))
            .map(|holder| ListedRedirect {
                from: redirect.address().clone(),
                reason: RedirectReason::Automatic,
                permanent: true,
                below: false,
                to,
                leads,
                since: Some(holder.since.clone()),
            }))
    }
}
