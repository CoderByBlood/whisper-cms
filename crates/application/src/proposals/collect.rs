//! Taking the proposals of handlers, and keeping them for the request that they are for
//! (research R2, R11), and the events that they emit (specs/081-plugin-events research R5).

use domain::extension::{HostCall, Manifest};
use domain::plugin_event::{Emission, EmitLimits, EmitRefusal};
use domain::policy::ExtensionId;
use domain::proposal::{
    AcceptanceRules, Decision, Detour, Proposal, ProposalLimits, ProposalRefusal, ProposalRules,
    ScriptSources,
};

use super::apply::judge_feed;
use super::{BeforePage, InsertionMarkup, KeptSnippets, Made, Proposing, judge};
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
    /// The bytes of the insertions and widgets among them.
    size: usize,
    /// How many entries the plugin adds to menus, those of its handlers before included.
    entries: usize,
    /// What the plugin declares: its events, and its widgets.
    declared: &'a Manifest,
    emitted: Vec<Emission>,
}

impl<'a, X, K> Collector<'a, X, K> {
    /// For a handler of a plugin whose handlers before added as many `entries` to menus.
    pub(crate) const fn new(
        proposing: &'a Proposing<X, K>,
        sources: &'a ScriptSources,
        path: &'a str,
        (made, entries): (bool, usize),
        declared: &'a Manifest,
    ) -> Self {
        Self {
            proposing,
            sources,
            path,
            made,
            taken: Vec::new(),
            size: 0,
            entries,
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
        if let Proposal::Widget(one) = &proposal
            && !self.declared.widgets.all().contains_key(one.name())
        {
            return Err(ProposalRefusal::Value);
        }
        let html = match &proposal {
            Proposal::Insertion(one) => one.html(),
            Proposal::Widget(one) => one.html().as_str(),
            _ => "",
        };
        let size = self.size + html.len();
        if size > ProposalLimits::INSERTIONS {
            return Err(ProposalRefusal::TooLarge);
        }
        self.size = size;
        if let Proposal::Menu(one) = &proposal {
            let entries = self.entries + one.count();
            if entries > ProposalLimits::ENTRIES {
                return Err(ProposalRefusal::TooMany);
            }
            self.entries = entries;
        }
        self.taken.push(proposal);
        Ok(())
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        if self.emitted.len() == EmitLimits::EVENTS {
            return Err(EmitRefusal::TooMany);
        }
        let emission = Emission::parse(event, &self.declared.emits)?;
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

    /// How many entries `plugin` adds to menus.
    pub(crate) fn entries_of(&self, plugin: &ExtensionId) -> usize {
        let of_it = self.0.iter().filter(|one| one.plugin == *plugin);
        of_it
            .map(|one| match &one.proposal {
                Proposal::Menu(one) => one.count(),
                _ => 0,
            })
            .sum()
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

    /// What there is before the page, for a `feed` or for a page of a theme with `rules`: what the visitor gets
    /// instead, on which this decides, the entries of menus, and the widgets.
    pub(crate) fn before(&mut self, rules: Option<&AcceptanceRules>, feed: bool) -> BeforePage {
        let mut before = BeforePage {
            detour: self.detour(rules, feed),
            ..BeforePage::default()
        };
        for one in self.0.iter().filter(|_| !feed && rules.is_some()) {
            match &one.proposal {
                Proposal::Menu(entry) => before.entries.push(entry.clone()),
                Proposal::Widget(widget) => {
                    before.widgets.push((one.plugin.clone(), widget.clone()));
                }
                _ => {}
            }
        }
        before
    }

    /// Decides on every status and redirect by `rules`, those of the active theme, for a `feed` or for a
    /// page: the first that it accepts is what the visitor gets instead of the page. Without an active
    /// theme there is none.
    fn detour(&mut self, rules: Option<&AcceptanceRules>, feed: bool) -> Option<Detour> {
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
                let proposals: Vec<_> = others
                    .iter()
                    .map(|one| (&one.plugin, &one.proposal))
                    .collect();
                let judgement = if let Some(source) = &page.feed {
                    let proposals: Vec<_> = proposals.iter().map(|(_, one)| *one).collect();
                    judge_feed((page, source), &proposals, proposing, rules)
                } else {
                    let places = |html: &str| InsertionMarkup::places(&proposing.markup, html);
                    let theme = (rules, &proposing.locations, &proposing.placed);
                    judge(page, path, places, &proposals, theme)
                };
                for (one, decision) in others.iter_mut().zip(&judgement.decisions) {
                    one.decision = Some(*decision);
                }
                if proposing.mode.applies() {
                    judgement.apply(page);
                }
            }
            (Made::Detour(route), Some(rules)) => {
                // The theme answers with a redirect of its own, whatever status was proposed.
                let of_theme = route.is_some() && proposing.mode.applies();
                for one in &mut self.0 {
                    if matches!(one.proposal, Proposal::Menu(_) | Proposal::Widget(_)) {
                        // There is no page that could have a menu or a region.
                        one.decision = Some(if rules.accepts(&one.proposal, false) {
                            Decision::Conflict
                        } else {
                            Decision::Discarded
                        });
                    } else if of_theme && one.decision == Some(Decision::Applied) {
                        one.decision = Some(Decision::Conflict);
                    }
                }
            }
            (Made::Endpoint | Made::Other, _) | (_, None) => {
                self.0.iter_mut().for_each(|one| one.decision = None);
            }
        }
        self.decided()
            .filter(|(_, _, decision)| *decision == Decision::Applied)
            .count()
    }
}
