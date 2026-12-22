//! The fake of the `Sandbox` port.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

use application::extensions::{
    Call, Invocation, LookupRefusal, Sandbox, SandboxError, Surroundings,
};
use domain::extension::{Access, Capability, Ending};

/// Runs nothing. It says of each module what it was told to, and records what it was asked. A
/// module of which it was told nothing comes to its end at once.
#[derive(Debug, Default)]
pub struct FakeSandbox {
    refused: BTreeMap<Vec<u8>, String>,
    lookups: BTreeMap<Vec<u8>, Vec<String>>,
    // Interior mutability: the port works through `&self`, and tests inspect the calls afterwards.
    // A `Mutex` keeps the fake `Sync`.
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    results: BTreeMap<Vec<u8>, VecDeque<Invocation>>,
    prepared: Vec<Vec<u8>>,
    runs: Vec<(Vec<u8>, Access)>,
    calls: Vec<Call>,
    replies: Vec<Result<String, LookupRefusal>>,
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
        let mut state = self.lock();
        state.runs.push((module.clone(), access.clone()));
        state.calls.push(call.clone());
        state.replies.extend(replies);
        drop(state);
        bad.map_or_else(
            || self.result(module, access),
            |reason| Invocation::ended(Ending::Fault { reason }),
        )
    }
}
