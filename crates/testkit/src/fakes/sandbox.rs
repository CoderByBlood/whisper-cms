//! The fake of the `Sandbox` port.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::extensions::outbound::NoPlace;
use application::extensions::{
    Call, Invocation, LookupRefusal, Sandbox, SandboxError, Surroundings,
};
use domain::extension::{Access, Capability, Ending, HostCall};
use domain::proposal::ProposalRefusal;
use domain::service::CallRefusal;
use domain::setting::Reading;

/// Runs nothing. It says of each module what it was told to, and records what it was asked. A
/// module of which it was told nothing comes to its end at once.
#[derive(Debug, Default)]
pub struct FakeSandbox {
    refused: BTreeMap<Vec<u8>, String>,
    lookups: BTreeMap<Vec<u8>, Vec<String>>,
    proposals: BTreeMap<Vec<u8>, Vec<(HostCall, String)>>,
    emissions: BTreeMap<Vec<u8>, Vec<String>>,
    services: BTreeMap<Vec<u8>, Vec<HandedOver>>,
    waits: BTreeMap<Vec<u8>, Vec<HandedOver>>,
    settings: BTreeMap<Vec<u8>, Vec<String>>,
    assets: BTreeMap<Vec<u8>, Vec<String>>,
    // Interior mutability: the port works through `&self`, and tests inspect the calls afterwards.
    // A `Mutex` keeps the fake `Sync`.
    state: Mutex<State>,
}

/// The head and the message of a call to a service.
type HandedOver = (Vec<u8>, Vec<u8>);

#[derive(Debug, Default)]
struct State {
    results: BTreeMap<Vec<u8>, VecDeque<Invocation>>,
    prepared: Vec<Vec<u8>>,
    runs: Vec<(Vec<u8>, Access)>,
    calls: Vec<Call>,
    clocks: Vec<Duration>,
    replies: Vec<Result<String, LookupRefusal>>,
    answers: Vec<Result<(), ProposalRefusal>>,
    messages: Vec<Vec<u8>>,
    waited: Vec<Result<(String, Vec<u8>), CallRefusal>>,
    read: Vec<(String, Option<String>)>,
    placed: Vec<Option<String>>,
}

impl FakeSandbox {
    /// A fake that does not accept `module`, for `reason`.
    #[must_use]
    pub fn refusing(mut self, module: &[u8], reason: &str) -> Self {
        self.refused.insert(module.to_vec(), reason.to_owned());
        self
    }

    /// A fake in which the runs of `module` give `results`, one after the other, and the last one
    /// again and again. Lines are denied to a module that may not write them.
    #[must_use]
    pub fn running(self, module: &[u8], results: impl IntoIterator<Item = Invocation>) -> Self {
        let results = results.into_iter().collect();
        self.lock().results.insert(module.to_vec(), results);
        self
    }

    /// A fake in which every run of `module` asks for `lookups`, one after the other. One that is no
    /// lookup ends the run as a fault.
    #[must_use]
    pub fn asking(mut self, module: &[u8], lookups: &[&str]) -> Self {
        let lookups = lookups.iter().map(|one| (*one).to_owned()).collect();
        self.lookups.insert(module.to_vec(), lookups);
        self
    }

    /// A fake in which every run of `module` that handles an event makes `proposals`, one after the
    /// other, whatever its access is.
    #[must_use]
    pub fn proposing(mut self, module: &[u8], proposals: &[(HostCall, &str)]) -> Self {
        let proposals = proposals
            .iter()
            .map(|(call, proposal)| (*call, (*proposal).to_owned()))
            .collect();
        self.proposals.insert(module.to_vec(), proposals);
        self
    }

    /// A fake in which every run of `module` that handles an event or an outcome, or answers at an
    /// endpoint, emits `events`, one after the other, if it is granted that and the call allows it.
    #[must_use]
    pub fn emitting(mut self, module: &[u8], events: &[&str]) -> Self {
        let events = events.iter().map(|one| (*one).to_owned()).collect();
        self.emissions.insert(module.to_vec(), events);
        self
    }

    /// A fake in which every run of `module` hands over `calls` to services, each a head and a message,
    /// one after the other, if it is granted that and the call allows it.
    #[must_use]
    pub fn calling(mut self, module: &[u8], calls: &[(&[u8], &[u8])]) -> Self {
        let calls = calls.iter();
        let calls = calls.map(|(head, message)| (head.to_vec(), message.to_vec()));
        self.services.insert(module.to_vec(), calls.collect());
        self
    }

    /// A fake in which every run of `module` waits for `calls` to services, each a head and a message, one
    /// after the other, if it is granted that and the call allows it.
    #[must_use]
    pub fn waiting(mut self, module: &[u8], calls: &[(&[u8], &[u8])]) -> Self {
        let calls = calls.iter();
        let calls = calls.map(|(head, message)| (head.to_vec(), message.to_vec()));
        self.waits.insert(module.to_vec(), calls.collect());
        self
    }

    /// A fake in which every run of `module` reads the settings `names`, one after the other, if it is
    /// granted that.
    #[must_use]
    pub fn reading(mut self, module: &[u8], names: &[&str]) -> Self {
        let names = names.iter().map(|one| (*one).to_owned()).collect();
        self.settings.insert(module.to_vec(), names);
        self
    }

    /// The settings that every run read, in order, each with its value as JSON if it has one.
    #[must_use]
    pub fn read(&self) -> Vec<(String, Option<String>)> {
        self.lock().read.clone()
    }

    /// A fake in which every run of `module` asks where the assets `names` are, one after the other.
    #[must_use]
    pub fn placing(mut self, module: &[u8], names: &[&str]) -> Self {
        let names = names.iter().map(|one| (*one).to_owned()).collect();
        self.assets.insert(module.to_vec(), names);
        self
    }

    /// Where the assets are that every run asked for, in order, each if it is there.
    #[must_use]
    pub fn placed(&self) -> Vec<Option<String>> {
        self.lock().placed.clone()
    }

    /// Reads the settings of `module` as `access` allows, and counts in `result` what is denied.
    fn configure(&self, module: &[u8], access: &Access, result: &mut Invocation) {
        let capability = Capability::ReadSettings;
        for name in self.settings.get(module).into_iter().flatten() {
            if access.granted().contains(&capability) {
                let found = access.settings().map(|settings| settings.read(name));
                let value = match found {
                    Some(Reading::Value(value)) => Some(value.to_owned()),
                    _ => None,
                };
                self.lock().read.push((name.clone(), value));
            } else {
                *result.denied.entry(capability).or_default() += 1;
            }
        }
    }

    /// The outcomes, with the content of the answers, that every run found after it waited, or why it
    /// was refused, in order.
    #[must_use]
    pub fn waited(&self) -> Vec<Result<(String, Vec<u8>), CallRefusal>> {
        self.lock().waited.clone()
    }

    /// Waits for the calls to services of `module` in `call` with `access` to `surroundings`, and
    /// counts in `result` what became of those that are not taken.
    fn wait(
        &self,
        module: &[u8],
        (call, access): (&Call, &Access),
        surroundings: &mut impl Surroundings,
        result: &mut Invocation,
    ) {
        let (wait, capability) = (HostCall::ServiceWait, Capability::WaitForServices);
        for (head, message) in self.waits.get(module).into_iter().flatten() {
            if !call.allows(wait) {
                *result.out_of_phase.entry(wait).or_default() += 1;
                continue;
            }
            if !access.granted().contains(&capability) {
                *result.denied.entry(capability).or_default() += 1;
                continue;
            }
            let taken = surroundings.wait_for_service(head, message);
            if let Err(refusal) = taken {
                *result.not_called.entry(refusal).or_default() += 1;
            } else if !surroundings.waited(&mut NoPlace) {
                result.ending = Ending::Busy;
                return;
            }
            let found = (
                surroundings.outcome().to_owned(),
                surroundings.content().to_vec(),
            );
            self.lock().waited.push(taken.map(|()| found));
        }
    }

    /// The messages that the handlers of endpoints were given, in order.
    #[must_use]
    pub fn messages(&self) -> Vec<Vec<u8>> {
        self.lock().messages.clone()
    }

    /// What the proposals of every run were answered, in order.
    #[must_use]
    pub fn answers(&self) -> Vec<Result<(), ProposalRefusal>> {
        self.lock().answers.clone()
    }

    /// What the lookups of every run were answered, in order.
    #[must_use]
    pub fn replies(&self) -> Vec<Result<String, LookupRefusal>> {
        self.lock().replies.clone()
    }

    /// The modules that were prepared, in order.
    #[must_use]
    pub fn prepared(&self) -> Vec<Vec<u8>> {
        self.lock().prepared.clone()
    }

    /// The modules that were run, in order, with the access they had.
    #[must_use]
    pub fn runs(&self) -> Vec<(Vec<u8>, Access)> {
        self.lock().runs.clone()
    }

    /// What was run of the modules, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    /// How long each run might take by the clock, in the order of [`Self::calls`].
    #[must_use]
    pub fn clocks(&self) -> Vec<Duration> {
        self.lock().clocks.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the next run of `module` with `access` gives, when it asked for nothing wrong.
    fn result(&self, module: &[u8], access: &Access) -> Invocation {
        let mut state = self.lock();
        let next = state.results.get_mut(module).and_then(|results| {
            let next = results.pop_front();
            if results.is_empty() {
                results.extend(next.clone());
            }
            next
        });
        let mut result = next.unwrap_or_else(|| Invocation::ended(Ending::Completed));
        if !access.granted().contains(&Capability::Log) && !result.lines.is_empty() {
            let denied = result.lines.drain(..).map(|_| 1).sum();
            result.denied.insert(Capability::Log, denied);
        }
        result
    }
}

/// Emits `events` in `call` with `access` to `surroundings`, and counts in `result` what became of
/// those that are not taken.
fn emit(
    events: &[String],
    call: &Call,
    access: &Access,
    surroundings: &mut impl Surroundings,
    result: &mut Invocation,
) {
    let (emit, capability) = (HostCall::EventsEmit, Capability::EmitEvents);
    for event in events
        .iter()
        .filter(|_| call.event.is_some() || call.endpoint.is_some() || call.outcome.is_some())
    {
        if !call.allows(emit) {
            *result.out_of_phase.entry(emit).or_default() += 1;
        } else if !access.granted().contains(&capability) {
            *result.denied.entry(capability).or_default() += 1;
        } else if let Err(refusal) = surroundings.emit(event.as_bytes()) {
            *result.not_emitted.entry(refusal).or_default() += 1;
        }
    }
}

/// Hands over `calls` to services in `call` with `access` to `surroundings`, and counts in `result`
/// what became of those that are not taken.
fn hand_over(
    calls: &[HandedOver],
    call: &Call,
    access: &Access,
    surroundings: &mut impl Surroundings,
    result: &mut Invocation,
) {
    let (service, capability) = (HostCall::ServiceCall, Capability::CallServices);
    for (head, message) in calls {
        if !call.allows(service) {
            *result.out_of_phase.entry(service).or_default() += 1;
        } else if !access.granted().contains(&capability) {
            *result.denied.entry(capability).or_default() += 1;
        } else if let Err(refusal) = surroundings.call_service(head, message) {
            *result.not_called.entry(refusal).or_default() += 1;
        }
    }
}

/// Why one of `replies` ends the call, if one does.
fn bad(replies: &[Result<String, LookupRefusal>]) -> Option<String> {
    replies.iter().find_map(|reply| match reply {
        Err(LookupRefusal::Bad(problem)) => Some(problem.to_string()),
        _ => None,
    })
}

impl Sandbox for FakeSandbox {
    type Module = Vec<u8>;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        if let Some(reason) = self.refused.get(module) {
            return Err(SandboxError {
                reason: reason.clone(),
            });
        }
        self.lock().prepared.push(module.to_vec());
        Ok(module.to_vec())
    }

    fn run(
        &self,
        module: &Self::Module,
        call: &Call,
        access: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation {
        let lookups = self.lookups.get(module).into_iter().flatten();
        let replies: Vec<Result<String, LookupRefusal>> = lookups
            .map(|lookup| surroundings.find(lookup.as_bytes()).map(str::to_owned))
            .collect();
        let bad = bad(&replies);
        let proposals = self.proposals.get(module).into_iter().flatten();
        let answers: Vec<_> = proposals
            .filter(|_| call.event.is_some())
            .map(|(call, proposal)| surroundings.propose(*call, proposal.as_bytes()))
            .collect();
        let assets = self.assets.get(module).into_iter().flatten();
        let placed: Vec<_> = assets
            .map(|name| surroundings.asset(name).map(str::to_owned))
            .collect();
        let mut state = self.lock();
        state.placed.extend(placed);
        state.runs.push((module.clone(), access.clone()));
        state.calls.push(call.clone());
        state.clocks.push(surroundings.clock());
        let message = call.endpoint.is_some().then(|| surroundings.message());
        state.messages.extend(message.map(<[u8]>::to_vec));
        state.replies.extend(replies);
        state.answers.extend(&answers);
        drop(state);
        let mut result = bad.map_or_else(
            || self.result(module, access),
            |reason| Invocation::ended(Ending::Fault { reason }),
        );
        for refusal in answers.into_iter().filter_map(Result::err) {
            *result.refused.entry(refusal).or_default() += 1;
        }
        let events = self.emissions.get(module).map_or(&[][..], Vec::as_slice);
        emit(events, call, access, surroundings, &mut result);
        let calls = self.services.get(module).map_or(&[][..], Vec::as_slice);
        hand_over(calls, call, access, surroundings, &mut result);
        self.wait(module, (call, access), surroundings, &mut result);
        self.configure(module, access, &mut result);
        result
    }
}
