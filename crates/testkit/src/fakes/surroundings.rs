//! The fake of the `Surroundings` port.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use application::extensions::outbound::HandlerPlace;
use application::extensions::{LookupRefusal, Surroundings};
use domain::extension::HostCall;
use domain::plugin_event::{EmitLimits, EmitRefusal};
use domain::proposal::{ProposalLimits, ProposalRefusal};
use domain::service::CallRefusal;
use domain::theme::{Lookup, LookupLimits};

/// Answers the lookups that it was told of, and every other one with `null`. It takes no proposals,
/// no events, and no calls to services unless it was told to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeSurroundings {
    found: BTreeMap<String, String>,
    assets: BTreeMap<String, String>,
    unsearched: BTreeMap<String, LookupRefusal>,
    asked: Vec<String>,
    takes: bool,
    refused: BTreeMap<String, ProposalRefusal>,
    proposed: Vec<(HostCall, String)>,
    not_emitted: BTreeMap<String, EmitRefusal>,
    emitted: Vec<String>,
    message: Vec<u8>,
    not_called: BTreeMap<Vec<u8>, CallRefusal>,
    called: Vec<(Vec<u8>, Vec<u8>)>,
    outcome: String,
    content: Vec<u8>,
    later: Option<(String, Vec<u8>)>,
    waited_for: Vec<(Vec<u8>, Vec<u8>)>,
}

impl FakeSurroundings {
    /// A fake that takes every proposal, every event, and every call to a service that is not refused.
    #[must_use]
    pub const fn taking(mut self) -> Self {
        self.takes = true;
        self
    }

    /// A fake that refuses `proposal` for `refusal`.
    #[must_use]
    pub fn refusing(mut self, proposal: &str, refusal: ProposalRefusal) -> Self {
        self.refused.insert(proposal.to_owned(), refusal);
        self
    }

    /// A fake that refuses `event`, when it is emitted, for `refusal`.
    #[must_use]
    pub fn refusing_event(mut self, event: &str, refusal: EmitRefusal) -> Self {
        self.not_emitted.insert(event.to_owned(), refusal);
        self
    }

    /// A fake that refuses a call to a service with `head` for `refusal`.
    #[must_use]
    pub fn refusing_call(mut self, head: &str, refusal: CallRefusal) -> Self {
        self.not_called.insert(head.as_bytes().to_vec(), refusal);
        self
    }

    /// A fake that has the `outcome` of a call to a service, whose answer has `content`.
    #[must_use]
    pub fn with_outcome(mut self, outcome: &str, content: &[u8]) -> Self {
        outcome.clone_into(&mut self.outcome);
        self.content = content.to_vec();
        self
    }

    /// A fake in which a handler that waited for a service then finds this `outcome`, whose answer has
    /// `content`.
    #[must_use]
    pub fn with_outcome_later(mut self, outcome: &str, content: &[u8]) -> Self {
        self.later = Some((outcome.to_owned(), content.to_vec()));
        self
    }

    /// The heads and messages of the calls that handlers waited for, also those that it refused, in
    /// order.
    #[must_use]
    pub fn waited_for(&self) -> &[(Vec<u8>, Vec<u8>)] {
        &self.waited_for
    }

    /// The heads and messages of the calls to services that it got, also those that it refused, in
    /// order.
    #[must_use]
    pub fn called(&self) -> &[(Vec<u8>, Vec<u8>)] {
        &self.called
    }

    /// A fake whose request has `message`.
    #[must_use]
    pub fn with_message(mut self, message: &[u8]) -> Self {
        self.message = message.to_vec();
        self
    }

    /// What was emitted to it, also what it refused, in order.
    #[must_use]
    pub fn emitted(&self) -> &[String] {
        &self.emitted
    }

    /// What was proposed to it, also what it refused, in order.
    #[must_use]
    pub fn proposed(&self) -> &[(HostCall, String)] {
        &self.proposed
    }

    /// A fake that answers `lookup` with `json`.
    #[must_use]
    pub fn finding(mut self, lookup: &str, json: &str) -> Self {
        self.found.insert(lookup.to_owned(), json.to_owned());
        self
    }

    /// A fake that refuses `lookup` for `refusal`, which does not count.
    #[must_use]
    pub fn refusing_lookup(mut self, lookup: &str, refusal: LookupRefusal) -> Self {
        self.unsearched.insert(lookup.to_owned(), refusal);
        self
    }

    /// A fake whose asset `name` is at `address`.
    #[must_use]
    pub fn asset_at(mut self, name: &str, address: &str) -> Self {
        self.assets.insert(name.to_owned(), address.to_owned());
        self
    }

    /// The lookups that it answered, in order.
    #[must_use]
    pub fn asked(&self) -> &[String] {
        &self.asked
    }
}

impl Surroundings for FakeSurroundings {
    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        if self.asked.len() >= LookupLimits::LOOKUPS {
            return Err(LookupRefusal::Enough);
        }
        Lookup::parse(lookup)?;
        let lookup = String::from_utf8_lossy(lookup).into_owned();
        if let Some(refusal) = self.unsearched.get(&lookup) {
            return Err(*refusal);
        }
        let found = self.found.get(&lookup).map_or("null", String::as_str);
        self.asked.push(lookup);
        Ok(found)
    }

    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.get(name).map(String::as_str)
    }

    fn message(&self) -> &[u8] {
        &self.message
    }

    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        if !self.takes {
            return Err(ProposalRefusal::TooLate);
        }
        let proposal = String::from_utf8_lossy(proposal).into_owned();
        let refusal = self.refused.get(&proposal).copied();
        let before = self.proposed.iter().map(|(_, proposal)| proposal);
        let taken = before
            .filter(|proposal| !self.refused.contains_key(*proposal))
            .count();
        self.proposed.push((call, proposal));
        match refusal {
            Some(refusal) => Err(refusal),
            None if taken >= ProposalLimits::PROPOSALS => Err(ProposalRefusal::TooMany),
            None => Ok(()),
        }
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        if !self.takes {
            return Err(EmitRefusal::NotDeclared);
        }
        let event = String::from_utf8_lossy(event).into_owned();
        let refusal = self.not_emitted.get(&event).copied();
        let before = self.emitted.iter();
        let taken = before
            .filter(|event| !self.not_emitted.contains_key(*event))
            .count();
        self.emitted.push(event);
        match refusal {
            Some(refusal) => Err(refusal),
            None if taken >= EmitLimits::EVENTS => Err(EmitRefusal::TooMany),
            None => Ok(()),
        }
    }

    fn call_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        if !self.takes {
            return Err(CallRefusal::Service);
        }
        self.called.push((head.to_vec(), message.to_vec()));
        self.not_called
            .get(head)
            .map_or(Ok(()), |refusal| Err(*refusal))
    }

    fn wait_for_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        if !self.takes {
            return Err(CallRefusal::Service);
        }
        self.waited_for.push((head.to_vec(), message.to_vec()));
        self.not_called
            .get(head)
            .map_or(Ok(()), |refusal| Err(*refusal))
    }

    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        let later = place.without(until, || self.later.clone());
        let goes_on = later.is_some();
        if let Some((outcome, content)) = later.flatten() {
            (self.outcome, self.content) = (outcome, content);
        }
        goes_on
    }

    fn outcome(&self) -> &str {
        &self.outcome
    }

    fn content(&self) -> &[u8] {
        &self.content
    }
}
