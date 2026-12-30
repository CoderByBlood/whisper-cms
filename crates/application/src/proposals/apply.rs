//! Which proposals a page gets, and the page with them (data-model.md, *From proposal to
//! decision*; contracts/http.md).

use std::cell::LazyCell;
use std::collections::BTreeSet;
use std::ops::Range;

use domain::policy::ExtensionId;
use domain::proposal::{
    AcceptanceRules, AddedHeader, Decision, Insertion, Joining, Place, Proposal, ProposalLimits,
};
use domain::theme::Locations;
use domain::widget::PluginWidget;

use super::{PagePlaces, Proposing, decide_entries, decide_widgets};
use crate::feeds::{Adding, FeedFault, FeedMarkup, FeedRules, FeedSource, Inserted, spliced};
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
    /// What an insertion takes the place of, in ascending order.
    replaced: Vec<Range<usize>>,
    /// The feed with what is inserted.
    feed: Option<String>,
}

/// What becomes of `proposals`, each with the plugin that made it, for `page`, which was asked for at `path`, when
/// its theme has `rules` and `locations` and the owner has placed the widgets of plugins that are `wanted` in it.
/// They come in the order in which one goes before another. `places` finds the places of the page, and is asked
/// only if something is to be inserted.
///
/// Pure: the same page, places, proposals, and rules give the same result. Another answer than the
/// page is in conflict with it.
#[must_use]
pub fn judge<'a>(
    page: &SitePage,
    path: &str,
    places: impl FnOnce(&str) -> PagePlaces,
    proposals: &[(&'a ExtensionId, &'a Proposal)],
    (rules, locations, wanted): (&AcceptanceRules, &Locations, &BTreeSet<PluginWidget>),
) -> Judgement {
    let mut judgement = Judgement::default();
    if proposals.is_empty() {
        return judgement;
    }
    let places = LazyCell::new(|| places(&page.html));
    let mut inserted: Vec<(usize, &Insertion)> = Vec::new();
    let mut canonical = false;
    let widgets = proposals.iter().filter_map(|(plugin, one)| match one {
        Proposal::Widget(one) => Some((*plugin, one)),
        _ => None,
    });
    let decided = decide_widgets(widgets.clone(), (rules, wanted), page.kind.as_ref(), path);
    // The page was made with them, and so they come before what is inserted into it.
    let there = widgets.zip(&decided);
    let there = there.filter(|(_, decision)| **decision == Decision::Applied);
    let mut size: usize = there.map(|((_, one), _)| one.html().as_str().len()).sum();
    let mut decided = decided.into_iter();
    for (_, proposal) in proposals {
        let decision = match proposal {
            Proposal::Widget(_) => {
                judgement.decisions.extend(decided.next());
                continue;
            }
            // The page was made with those that it has.
            Proposal::Menu(one) => {
                let entry = decide_entries([one], (rules, locations), page.kind.as_ref(), path);
                judgement.decisions.extend(entry);
                continue;
            }
            Proposal::Insertion(one) if matches!(one.place(), Place::Feed(_)) => Decision::NotHere,
            _ if !rules.accepts(proposal, false) => Decision::Discarded,
            Proposal::Detour(_) => Decision::Conflict,
            // A page has one address: the first that is proposed takes the place of its own.
            Proposal::Header(header) if canonical && header.is_canonical() => Decision::Conflict,
            Proposal::Header(header) => {
                canonical |= header.is_canonical();
                judgement.header(page, header)
            }
            Proposal::Insertion(one) if !one.applies(page.kind.as_ref(), path) => Decision::NotHere,
            Proposal::Insertion(one) => match places.at(one.place()) {
                None => Decision::NoPlace,
                Some(_) if size + one.html().len() > ProposalLimits::INSERTIONS => {
                    Decision::TooLarge
                }
                Some(_) if canonical && one.is_canonical() => Decision::Conflict,
                Some(at) => {
                    canonical |= one.is_canonical();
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
    if canonical {
        judgement.replaced.clone_from(&places.canonical);
    }
    judgement.insertions = inserted
        .into_iter()
        .map(|(at, one)| (at, one.html().to_owned()))
        .collect();
    judgement
}

/// Says in the log that a feed is sent without what plugins add, because of `fault`.
fn withheld(fault: &FeedFault) {
    tracing::error!(%fault, "a feed gets nothing from plugins, as it would be wrong with it");
}

/// What becomes of `proposals` for the feed `page`, which was made from `source` and whose theme has `rules`.
/// They come in the order in which one goes before another. A feed that would not keep to its rules with what
/// is inserted, which the log then says, gets no insertion.
///
/// Pure but for the log, as [`judge`].
pub(super) fn judge_feed<X: FeedMarkup, K>(
    (page, source): (&SitePage, &FeedSource),
    proposals: &[&Proposal],
    proposing: &Proposing<X, K>,
    rules: &AcceptanceRules,
) -> Judgement {
    let mut judgement = Judgement::default();
    let mut wanted = Vec::new();
    for (number, proposal) in proposals.iter().enumerate() {
        let accepted = rules.accepts(proposal, true);
        let decision = match proposal {
            Proposal::Insertion(one) if !matches!(one.place(), Place::Feed(_)) => Decision::NotHere,
            Proposal::Menu(_) | Proposal::Widget(_) => Decision::NotHere,
            Proposal::Insertion(one) if accepted => {
                wanted.push((number, one));
                Decision::NoPlace
            }
            Proposal::Header(header) if accepted => judgement.header(page, header),
            // A detour is decided before there is a feed.
            _ => Decision::Discarded,
        };
        judgement.decisions.push(decision);
    }
    if wanted.is_empty() {
        return judgement;
    }
    let (origin, own, entries) = (proposing.base.origin(), source.page(), source.pages());
    let adding = Adding {
        format: source.format(),
        origin: &origin,
        page: &own,
        entries: &entries,
        places: source.places(),
    };
    let insertions: Vec<_> = wanted.iter().map(|(_, one)| *one).collect();
    let Inserted {
        text,
        decisions,
        rest,
        texts,
    } = proposing.markup.insert(&page.html, &adding, &insertions);
    let check = || {
        let mut given = source.given();
        for text in texts {
            given.give_text(&text.into());
        }
        let rules = FeedRules {
            format: adding.format,
            given: &given,
            permitted: &proposing.html,
        };
        // The size of the whole was looked at when each was added.
        proposing.markup.check_rest(&rest, &rules).map(|()| text)
    };
    let added = decisions.contains(&Decision::Applied).then(check);
    match added.transpose() {
        Ok(checked) => judgement.feed = checked,
        Err(fault) => {
            withheld(&fault);
            return judgement;
        }
    }
    for ((number, _), decision) in wanted.into_iter().zip(decisions) {
        let decided = judgement.decisions.get_mut(number).into_iter();
        decided.for_each(|one| *one = decision);
    }
    judgement
}

impl Judgement {
    /// How many are applied.
    #[must_use]
    pub fn applied(&self) -> usize {
        let decisions = self.decisions.iter();
        decisions.filter(|one| **one == Decision::Applied).count()
    }

    /// Decides on `header` for `page`, and keeps it if it is added.
    fn header(&mut self, page: &SitePage, header: &AddedHeader) -> Decision {
        if self.takes(page, header) {
            self.headers.push(header.clone());
            Decision::Applied
        } else {
            Decision::Conflict
        }
    }

    /// Whether `page` can have `header` too.
    fn takes(&self, page: &SitePage, header: &AddedHeader) -> bool {
        let name = header.name();
        let there = page.headers.iter().any(|one| one.name() == name)
            || self.headers.iter().any(|one| one.name() == name);
        header.joining() == Joining::Beside || !there
    }

    /// Adds to `page`, which they were judged for, what is applied. All else of it stays as it is.
    pub fn apply(mut self, page: &mut SitePage) {
        page.added.extend(self.headers);
        if let Some(feed) = self.feed {
            page.html = feed;
        }
        // From the last one on, so that the places before it stay where they are.
        for place in self.replaced.into_iter().rev() {
            let gone = place.len();
            let after = self.insertions.iter_mut();
            let after = after.filter(|(at, _)| *at >= place.end);
            after.for_each(|(at, _)| *at -= gone);
            page.html.replace_range(place, "");
        }
        if !self.insertions.is_empty() {
            page.html = spliced(&page.html, &self.insertions);
        }
    }
}
