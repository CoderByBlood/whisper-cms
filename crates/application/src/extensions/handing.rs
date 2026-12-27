//! What a handler hands over to services while it runs, and what is around it then
//! (specs/028-outbound-network research R3).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use domain::extension::HostCall;
use domain::plugin_event::EmitRefusal;
use domain::policy::ExtensionId;
use domain::proposal::ProposalRefusal;
use domain::service::{CallRefusal, Outcome, ServiceCall};

use super::outbound::{Calls, HandlerPlace, Origin, Outbound, Reserved, ServiceCaller};
use super::reading::{Reading, Reads};
use super::waits::Waits;
use super::{LookupRefusal, Surroundings};
use crate::configuration::walk::shown_up_to;
use crate::shared::Shared;

/// The most characters of a service that a plugin named, as many as a host may have.
const HOST: usize = 253;

/// The calls that one handler hands over. They are made only once it came to its end; otherwise
/// nothing is left of them.
#[derive(Debug)]
pub(super) struct Handing<'a, L: Shared<Calls>> {
    /// Who takes them, whose they are, and what causes them. Without this, nobody does.
    to: Option<(&'a Outbound<L>, &'a ExtensionId, Origin)>,
    taken: Vec<Reserved<'a, L>>,
    /// The service of the first call that was refused for each reason, as the plugin wrote it.
    refused: BTreeMap<CallRefusal, String>,
}

impl<'a, L: Shared<Calls>> Handing<'a, L> {
    /// What `plugin` hands over to `outbound`, if there is any, in a handler that `origin` caused.
    pub(super) fn new(
        outbound: Option<&'a Outbound<L>>,
        plugin: &'a ExtensionId,
        origin: Origin,
    ) -> Self {
        Self {
            to: outbound.map(|outbound| (outbound, plugin, origin)),
            taken: Vec::new(),
            refused: BTreeMap::new(),
        }
    }

    /// Takes the call with this `head` and `message`, or says why not.
    fn take(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let (outbound, plugin, origin) = self.to.ok_or(CallRefusal::Service)?;
        let call = ServiceCall::parse(head, message.to_vec());
        let handed = self.taken.len();
        let taken =
            call.and_then(|call| outbound.reserve(plugin, origin, handed, call, Instant::now()));
        match taken {
            Ok(reserved) => {
                self.taken.push(reserved);
                Ok(())
            }
            Err(refusal) => {
                self.refuse(refusal, head);
                Err(refusal)
            }
        }
    }

    /// Takes note that the call with this `head` was refused for `refusal`.
    fn refuse(&mut self, refusal: CallRefusal, head: &[u8]) {
        let first = self.refused.entry(refusal);
        first.or_insert_with(|| service_of(head));
    }

    /// The service of the first call that was refused for each reason.
    pub(super) const fn refused(&self) -> &BTreeMap<CallRefusal, String> {
        &self.refused
    }

    /// Hands all over, as the handler came to its end.
    pub(super) fn commit(self) {
        self.taken.into_iter().for_each(Reserved::commit);
    }

    /// The calls that were taken, which nobody makes.
    pub(super) fn into_calls(self) -> Vec<ServiceCall> {
        self.taken
            .into_iter()
            .filter_map(Reserved::into_call)
            .collect()
    }
}

/// The service that `head` names, if it does, as it may be shown.
fn service_of(head: &[u8]) -> String {
    shown_up_to(&ServiceCall::named_in(head).unwrap_or_default(), HOST)
}

/// What is around a handler: the message that came to an endpoint, or the outcome of a call, and what
/// keeps the proposals, events, and calls that it makes.
#[derive(Debug)]
pub(super) struct Around<'a, 'b, 'p, W, V, P, R, L: Shared<Calls>> {
    /// How long the handler may take by the clock.
    pub(super) clock: Duration,
    pub(super) message: &'a [u8],
    /// The outcome that is handled, also as JSON.
    pub(super) outcome: Option<(&'a Outcome, &'a str)>,
    pub(super) kept: &'a mut W,
    pub(super) calls: &'a mut Handing<'b, L>,
    pub(super) waits: &'a mut Waits<'b, 'p, V, P, L>,
    pub(super) reads: Reads<'a, R>,
}

impl<W, V: ServiceCaller, P: HandlerPlace, R, L: Shared<Calls>> Around<'_, '_, '_, W, V, P, R, L> {
    /// The outcome that is handled, or else that of the last call that was waited for.
    pub(super) fn last(&self) -> Option<(&Outcome, &str)> {
        let last = || {
            self.waits
                .last()
                .map(|(outcome, json)| (outcome, json.as_str()))
        };
        self.outcome.or_else(last)
    }
}

impl<W, V, P, R, L> Surroundings for Around<'_, '_, '_, W, V, P, R, L>
where
    L: Shared<Calls>,
    W: Surroundings,
    V: ServiceCaller,
    P: HandlerPlace,
    R: Reading,
{
    fn clock(&self) -> Duration {
        self.clock
    }

    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        self.reads.find(lookup)
    }

    fn message(&self) -> &[u8] {
        self.message
    }

    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        self.kept.propose(call, proposal)
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        self.kept.emit(event)
    }

    fn call_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        self.calls.take(head, message)
    }

    fn wait_for_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let taken = self.waits.take(head, message);
        taken.inspect_err(|refusal| self.calls.refuse(*refusal, head))
    }

    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        self.waits.wait(place)
    }

    fn outcome(&self) -> &str {
        self.last().map_or("", |(_, json)| json)
    }

    fn content(&self) -> &[u8] {
        self.last().map_or(&[], |(outcome, _)| outcome.content())
    }
}
