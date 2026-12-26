//! What a bus judges proposals with, made of fakes.

use std::collections::BTreeSet;

use application::proposals::{Mode, Proposing};
use domain::configuration::{BaseAddress, InvalidValue};
use domain::html::PermittedHtml;
use domain::proposal::{AcceptanceRules, Proposal, ProposalRules};
use domain::theme::Locations;

use super::{FakeInsertionMarkup, FakeKeptSnippets};

/// [`Proposing`] with fakes.
pub type FakeProposing = Proposing<FakeInsertionMarkup, FakeKeptSnippets>;

/// What a server for visitors at `base` judges with, whose active theme has `rules` and no places for menus and widgets, and which
/// permits the HTML that every site does.
///
/// # Errors
///
/// [`InvalidValue`] when `base` is no base address.
pub fn proposing(
    base: &str,
    rules: Option<AcceptanceRules>,
) -> Result<FakeProposing, InvalidValue> {
    BaseAddress::parse(base).map(|base| Proposing {
        rules,
        locations: Locations::default(),
        placed: BTreeSet::new(),
        base,
        html: PermittedHtml::built_in(),
        mode: Mode::Serving,
        markup: FakeInsertionMarkup,
        snippets: FakeKeptSnippets::new(1 << 20),
    })
}

/// The proposal that a test file of an extension writes as `json`, for a request at `path`, whatever its
/// HTML is; `None` when it is none.
#[must_use]
pub fn written_proposal(json: &str, path: &str) -> Option<Proposal> {
    let base = BaseAddress::parse("https://example.com/").ok();
    let json = serde_json::from_str(json).ok();
    base.zip(json).and_then(|(base, json)| {
        let rules = ProposalRules {
            base: &base,
            path,
            made: false,
        };
        Proposal::of_a_test(&json, &rules, |html| Some(html.to_owned())).ok()
    })
}
