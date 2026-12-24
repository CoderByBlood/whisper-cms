//! What a handler waits for while it runs (specs/028-outbound-network research R8). It has no place
//! then, neither of those that answer nor of the sandbox, and its time stands still.

use std::time::{Duration, Instant};

use domain::policy::ExtensionId;
use domain::service::{CallRefusal, Outcome, ServiceCall};

use super::outbound::{HandlerPlace, Outbound, ServiceCaller, Waited};

/// The most time that services get of one request, and that all waiting for it takes. The rest is for
/// getting the places back.
const SERVICES: Duration = Duration::from_millis(2_500);
const ALL: Duration = Duration::from_secs(3);

/// Who makes the calls of a plugin.
#[derive(Debug)]
pub(super) struct Reach<'a, V> {
    pub(super) outbound: &'a Outbound,
    pub(super) caller: &'a V,
    pub(super) plugin: &'a ExtensionId,
}

/// The calls that one handler waits for, one after the other.
#[derive(Debug)]
pub(super) struct Waits<'a, 'p, V, P> {
    /// Without this, no call is made.
    reach: Option<Reach<'a, V>>,
    /// The handler's place among those that answer.
    place: &'p mut P,
    /// The time that it waited.
    used: Duration,
    /// The call that is to be made next.
    taken: Option<Waited<'a>>,
    /// What came of the last one, also as JSON.
    last: Option<(Outcome, String)>,
    /// How each ended, and what it took.
    ended: Vec<(&'static str, Duration)>,
}

impl<'a, 'p, V: ServiceCaller, P: HandlerPlace> Waits<'a, 'p, V, P> {
    /// Those of a handler that has `place`, whose calls are made as `reach` says.
    pub(super) const fn new(reach: Option<Reach<'a, V>>, place: &'p mut P) -> Self {
        Self {
            reach,
            place,
            used: Duration::ZERO,
            taken: None,
            last: None,
            ended: Vec::new(),
        }
    }

    /// Takes the call with this `head` and `message`, or says why not.
    pub(super) fn take(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let left = self.used < SERVICES;
        let reach = self.reach.as_ref().ok_or(CallRefusal::Service);
        let taken = reach.and_then(|reach| {
            let call = ServiceCall::parse(head, message.to_vec());
            let call = call.and_then(|call| left.then_some(call).ok_or(CallRefusal::Time));
            call.and_then(|call| reach.outbound.wait(reach.plugin, call, Instant::now()))
        });
        taken.map(|waited| self.taken = Some(waited))
    }

    /// Makes the call that was taken last, while the handler has neither its place nor that `inside`
    /// the sandbox. Gives whether it has both again in time.
    pub(super) fn wait(&mut self, inside: &mut impl HandlerPlace) -> bool {
        let taken = self.reach.as_ref().zip(self.taken.take());
        taken.is_none_or(|(reach, waited)| {
            let began = Instant::now();
            let time = SERVICES.saturating_sub(self.used);
            let until = began + ALL.saturating_sub(self.used);
            let call = || {
                let outcome = waited.outcome(reach.caller, time);
                (outcome, began.elapsed())
            };
            let outcome = self.place.without(until, || inside.without(until, call));
            self.used += began.elapsed();
            let Some((outcome, took)) = outcome.flatten() else {
                self.ended.push(("dropped", began.elapsed()));
                return false;
            };
            self.ended.push((outcome.as_str(), took));
            let json = outcome.to_json();
            self.last = Some((outcome, json));
            true
        })
    }

    /// The time that the handler waited.
    pub(super) const fn used(&self) -> Duration {
        self.used
    }

    /// What came of the last call, also as JSON.
    pub(super) const fn last(&self) -> Option<&(Outcome, String)> {
        self.last.as_ref()
    }

    /// How each call ended, and what it took.
    pub(super) fn ended(&self) -> &[(&'static str, Duration)] {
        &self.ended
    }
}
