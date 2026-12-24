//! The fake of the `Surroundings` port.

use std::collections::BTreeMap;

use application::extensions::{LookupRefusal, Surroundings};
use domain::extension::HostCall;
use domain::plugin_event::{EmitLimits, EmitRefusal};
use domain::proposal::{ProposalLimits, ProposalRefusal};
use domain::theme::{Lookup, LookupLimits};

/// Answers the lookups that it was told of, and every other one with `null`. It takes no proposals
/// and no events unless it was told to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeSurroundings {
    found: BTreeMap<String, String>,
    assets: BTreeMap<String, String>,
    asked: Vec<String>,
    takes: bool,
    refused: BTreeMap<String, ProposalRefusal>,
    proposed: Vec<(HostCall, String)>,
    not_emitted: BTreeMap<String, EmitRefusal>,
    emitted: Vec<String>,
    message: Vec<u8>,
}

impl FakeSurroundings {
    /// A fake that takes every proposal and every event that is not refused.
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
}
