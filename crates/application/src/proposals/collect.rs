//! Taking the proposals of handlers, and keeping them for the request that they are for
//! (research R2, R11), and the events that they emit (specs/081-plugin-events research R5).

use std::collections::BTreeMap;

use domain::extension::HostCall;
use domain::plugin_event::{Declaration, Emission, EmitLimits, EmitRefusal, LocalEventName};
use domain::policy::ExtensionId;
use domain::proposal::{
    AcceptanceRules, Decision, Detour, Proposal, ProposalLimits, ProposalRefusal, ProposalRules,
    ScriptSources,
};

use super::apply::judge_feed;
use super::{InsertionMarkup, KeptSnippets, Made, Proposing, judge};
use crate::extensions::Surroundings;

/// Checks and keeps what one handler proposes and emits while it runs.
#[derive(Debug)]
pub(crate) struct Collector<'a, X, K> {
    proposing: &'a Proposing<X, K>,
    /// Where the scripts of the plugin may come from.
    sources: &'a ScriptSources,
    /// The path that the visitor asked for.
    path: &'a str,
    /// Whether the page is made.
    made: bool,
    taken: Vec<Proposal>,
    /// The bytes of the insertions among them.
    size: usize,
    /// The events that the plugin declares.
    declared: &'a BTreeMap<LocalEventName, Declaration>,
    emitted: Vec<Emission>,
}

impl<'a, X, K> Collector<'a, X, K> {
    pub(crate) const fn new(
        proposing: &'a Proposing<X, K>,
        sources: &'a ScriptSources,
        path: &'a str,
        made: bool,
        declared: &'a BTreeMap<LocalEventName, Declaration>,
    ) -> Self {
        Self {
            proposing,
            sources,
            path,
            made,
            taken: Vec::new(),
            size: 0,
            declared,
            emitted: Vec::new(),
        }
    }

    /// The proposals and the events that were taken, each in the order in which they were made.
    pub(crate) fn into_taken(self) -> (Vec<Proposal>, Vec<Emission>) {
        (self.taken, self.emitted)
    }
}

impl<X: InsertionMarkup, K: KeptSnippets> Surroundings for Collector<'_, X, K> {
    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        if self.taken.len() == ProposalLimits::PROPOSALS {
            return Err(ProposalRefusal::TooMany);
        }
        let proposing = self.proposing;
        let proposal = if call == HostCall::ScriptPropose {
            Proposal::parse_script(proposal, self.sources)?
        } else {
            let rules = ProposalRules {
                base: &proposing.base,
                path: self.path,
                made: self.made,
            };
            Proposal::parse(proposal, &rules, |html| {
                let clean = || proposing.markup.snippet(html, &proposing.html);
                proposing.snippets.get_or_make(html, clean)
            })?
        };
        if let Proposal::Insertion(one) = &proposal {
            let size = self.size + one.html().len();
            if size > ProposalLimits::INSERTIONS {
                return Err(ProposalRefusal::TooLarge);
            }
            self.size = size;
        }
        self.taken.push(proposal);
        Ok(())
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        if self.emitted.len() == EmitLimits::EVENTS {
            return Err(EmitRefusal::TooMany);
        }
        let emission = Emission::parse(event, self.declared)?;
        self.emitted.push(emission);
        Ok(())
    }
}

/// One proposal that was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    /// The place of its plugin in the site's order.
    rank: (usize, usize),
    plugin: ExtensionId,
    proposal: Proposal,
    /// What became of it, once that is known.
    decision: Option<Decision>,
}

/// The proposals for one request, in the order in which one goes before another: that of the plugins,
/// then that in which they were made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Collected(Vec<Entry>);

impl Collected {
    /// Adds what a handler of `plugin` proposed. Its `rank` is its place in the site's order, and
    /// then that by name.
    pub(crate) fn add(
        &mut self,
        rank: (usize, usize),
        plugin: &ExtensionId,
        proposals: Vec<Proposal>,
    ) {
        if proposals.is_empty() {
            return;
        }
        let after = self.0.partition_point(|one| one.rank <= rank);
        let entries = proposals.into_iter().map(|proposal| Entry {
            rank,
            plugin: plugin.clone(),
            proposal,
            decision: None,
        });
        self.0.splice(after..after, entries);
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each proposal with its plugin and what became of it.
    pub(crate) fn decided(&self) -> impl Iterator<Item = (&ExtensionId, &Proposal, Decision)> {
        self.0.iter().map(|one| {
            (
                &one.plugin,
                &one.proposal,
                one.decision.unwrap_or(Decision::NoTheme),
            )
        })
    }

    /// Decides on every status and redirect by `rules`, those of the active theme, for a `feed` or for a
    /// page: the first that it accepts is what the visitor gets instead of the page. Without an active
    /// theme there is none.
    pub(crate) fn detour(&mut self, rules: Option<&AcceptanceRules>, feed: bool) -> Option<Detour> {
        let rules = rules?;
        let mut first = None;
        for one in &mut self.0 {
            if let Proposal::Detour(detour) = &one.proposal {
                one.decision = Some(if !rules.accepts(&one.proposal, feed) {
                    Decision::Discarded
                } else if first.is_some() {
                    Decision::Conflict
                } else {
                    first = Some(detour.clone());
                    Decision::Applied
                });
            }
        }
        first
    }

    /// Decides on all else once the answer is `made` for a visitor who asked for `path`, and applies
    /// to a page what is accepted, unless the mode only tells of it. Gives how many were accepted.
    pub(crate) fn settle<X: InsertionMarkup, K>(
        &mut self,
        proposing: &Proposing<X, K>,
        path: &str,
        made: &mut Made<'_>,
    ) -> usize {
        match (made, &proposing.rules) {
            (Made::Page(page), Some(rules)) => {
                let others = |one: &&mut Entry| !matches!(one.proposal, Proposal::Detour(_));
                let mut others: Vec<_> = self.0.iter_mut().filter(others).collect();
                let proposals: Vec<_> = others.iter().map(|one| &one.proposal).collect();
                let judgement = if let Some(source) = &page.feed {
                    judge_feed((page, source), &proposals, proposing, rules)
                } else {
                    let places = |html: &str| InsertionMarkup::places(&proposing.markup, html);
                    judge(page, path, places, proposals, rules)
                };
                for (one, decision) in others.iter_mut().zip(&judgement.decisions) {
                    one.decision = Some(*decision);
                }
                if proposing.mode.applies() {
                    judgement.apply(page);
                }
            }
            // The theme answers with a redirect of its own, whatever status was proposed.
            (Made::Detour(Some(_)), Some(_)) if proposing.mode.applies() => {
                for one in &mut self.0 {
                    let applied = one
                        .decision
                        .filter(|decision| *decision == Decision::Applied);
                    one.decision = applied.map_or(one.decision, |_| Some(Decision::Conflict));
                }
            }
            (Made::Detour(_), Some(_)) => {}
            (Made::Endpoint | Made::Other, _) | (_, None) => {
                self.0.iter_mut().for_each(|one| one.decision = None);
            }
        }
        self.decided()
            .filter(|(_, _, decision)| *decision == Decision::Applied)
            .count()
    }
}
