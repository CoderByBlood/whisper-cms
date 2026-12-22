//! Which proposals a page gets, and the page with them (data-model.md, *From proposal to
//! decision*; contracts/http.md).

use std::cell::LazyCell;

use domain::proposal::{
    AcceptanceRules, AddedHeader, Decision, Insertion, Joining, Proposal, ProposalLimits,
};

use super::PagePlaces;
use crate::themes::SitePage;

/// What becomes of the proposals for a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judgement {
    /// The decision on each, in their order.
    pub decisions: Vec<Decision>,
    /// The headers to add, in order.
    headers: Vec<AddedHeader>,
    /// The HTML to insert, and where, as byte offsets in ascending order.
    insertions: Vec<(usize, String)>,
}

/// What becomes of `proposals` for `page`, which was asked for at `path`, when its theme has `rules`.
/// They come in the order in which one goes before another. `places` finds the places of the page, and
/// is asked only if something is to be inserted.
///
/// Pure: the same page, places, proposals, and rules give the same result. Another answer than the
/// page is in conflict with it.
#[must_use]
pub fn judge<'a>(
    page: &SitePage,
    path: &str,
    places: impl FnOnce(&str) -> PagePlaces,
    proposals: impl IntoIterator<Item = &'a Proposal>,
    rules: &AcceptanceRules,
) -> Judgement {
    let places = LazyCell::new(|| places(&page.html));
    let mut judgement = Judgement::default();
    let mut inserted: Vec<(usize, &Insertion)> = Vec::new();
    let mut size = 0;
    for proposal in proposals {
        let decision = match proposal {
            _ if !rules.accepts(proposal) => Decision::Discarded,
            Proposal::Detour(_) => Decision::Conflict,
            Proposal::Header(header) => {
                if judgement.takes(page, header) {
                    judgement.headers.push(header.clone());
                    Decision::Applied
                } else {
                    Decision::Conflict
                }
            }
            Proposal::Insertion(one) if !one.applies(page.kind.as_ref(), path) => Decision::NotHere,
            Proposal::Insertion(one) => match places.at(one.place()) {
                None => Decision::NoPlace,
                Some(_) if size + one.html().len() > ProposalLimits::INSERTIONS => {
                    Decision::TooLarge
                }
                Some(at) => {
                    size += one.html().len();
                    inserted.push((at, one));
                    Decision::Applied
                }
            },
        };
        judgement.decisions.push(decision);
    }
    // Stable: those at one place stay in their order.
    inserted.sort_by_key(|(at, one)| (*at, one.place()));
    judgement.insertions = inserted
        .into_iter()
        .map(|(at, one)| (at, one.html().to_owned()))
        .collect();
    judgement
}

impl Judgement {
    /// How many are applied.
    #[must_use]
    pub fn applied(&self) -> usize {
        self.headers.len() + self.insertions.len()
    }

    /// Whether `page` can have `header` too.
    fn takes(&self, page: &SitePage, header: &AddedHeader) -> bool {
        let name = header.name();
        let there = page.headers.iter().any(|one| one.name() == name)
            || self.headers.iter().any(|one| one.name() == name);
        header.joining() == Joining::Beside || !there
    }

    /// Adds to `page`, which they were judged for, what is applied. All else of it stays as it is.
    pub fn apply(self, page: &mut SitePage) {
        page.added.extend(self.headers);
        if self.insertions.is_empty() {
            return;
        }
        let more = self.insertions.iter().map(|(_, html)| html.len());
        let mut whole = String::with_capacity(page.html.len() + more.sum::<usize>());
        let mut rest = page.html.as_str();
        let mut done = 0;
        for (at, html) in &self.insertions {
            let (before, after) = rest.split_at(at - done);
            whole.push_str(before);
            whole.push_str(html);
            (rest, done) = (after, *at);
        }
        whole.push_str(rest);
        page.html = whole;
    }
}
