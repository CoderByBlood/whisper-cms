//! Calls that a handler waits for (specs/028-outbound-network research R8). They pass by the queue, and
//! are tried once.

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use domain::policy::ExtensionId;
use domain::service::{CallFailure, CallRefusal, Outcome, ServiceAnswer, ServiceCall};

use super::{Calls, Outbound, Ready, ServiceCaller, Target, Turned, span_of};
use crate::shared::Shared;

/// Room for one call that its handler waits for. It is given back when this is dropped.
#[derive(Debug)]
pub struct Waited<'a, L: Shared<Calls>> {
    outbound: &'a Outbound<L>,
    /// The place of the plugin among the callers.
    at: usize,
    plugin: &'a ExtensionId,
    target: &'a Target,
    call: Arc<ServiceCall>,
}

impl<L: Shared<Calls>> Outbound<L> {
    /// Takes room for `call`, for which a handler of `plugin` waits, at `now`.
    ///
    /// # Errors
    ///
    /// Why the call is refused.
    pub fn wait<'a>(
        &'a self,
        plugin: &'a ExtensionId,
        call: ServiceCall,
        now: Instant,
    ) -> Result<Waited<'a, L>, CallRefusal> {
        let (at, target) = self.target(plugin, &call)?;
        if !target.grant.wait() {
            return Err(CallRefusal::Service);
        }
        self.state.change(|state| {
            let (waits, stopped) = (state.waits, state.stopped);
            let queue = state.queues.get_mut(at).filter(|_| !stopped);
            let queue = queue.ok_or(CallRefusal::Room)?;
            queue.room.wait(&self.shares, waits, call.held(), now)?;
            state.waits += 1;
            Ok(())
        })?;
        Ok(Waited {
            outbound: self,
            at,
            plugin,
            target,
            call: Arc::new(call),
        })
    }
}

impl<L: Shared<Calls>> Waited<'_, L> {
    /// Lets `caller` make the call in `time` at most, and waits for what comes of it.
    pub fn outcome<V: ServiceCaller>(&self, caller: &V, time: Duration) -> Outcome {
        let span = span_of(self.plugin, &self.call);
        span.follows_from(tracing::Span::current());
        let time = time.min(self.call.time());
        let outcome = self.attempt(caller, time);
        let outcome = outcome.unwrap_or_else(|failure| Outcome::of(&self.call, Err(failure)));
        let answer = outcome.result().ok();
        span.record("outcome", outcome.as_str());
        span.record("status", answer.map(ServiceAnswer::status));
        span.record("attempts", 1);
        outcome
    }

    /// Makes the only attempt, unless the key is missing or the service is paused.
    fn attempt<V: ServiceCaller>(
        &self,
        caller: &V,
        time: Duration,
    ) -> Result<Outcome, CallFailure> {
        let target = self.target;
        let service = self.call.service();
        let ((key, leave), id) = self.outbound.state.change(|state| {
            let leave = state.leave(self.at, service, &target.key, Instant::now())?;
            Ok((leave, state.next_id()))
        })?;
        let (tell, told) = mpsc::channel();
        let ready = Ready {
            id,
            plugin: self.plugin.clone(),
            call: Arc::clone(&self.call),
            grant: target.grant.clone(),
            key,
            time,
            repeats: false,
        };
        caller.call(ready, move |result| {
            // Nobody listens any more when it is too late.
            let _ = tell.send(result);
        });
        let late = Err(CallFailure::TimedOut { sent: true });
        let result = told.recv_timeout(time + LATE).unwrap_or(late);
        let outcome = Outcome::of(&self.call, result);
        let well = !outcome.failed();
        self.outbound.tell(|state| {
            let turn = state.tried(self.at, service, leave, well, Instant::now());
            state.turned.extend(turn.map(|turn| Turned {
                plugin: self.plugin.clone(),
                service: service.clone(),
                turn,
            }));
        });
        Ok(outcome)
    }
}

/// How much later than it has to a [`ServiceCaller`] may say that the time is over.
const LATE: Duration = Duration::from_millis(100);

impl<L: Shared<Calls>> Drop for Waited<'_, L> {
    fn drop(&mut self) {
        self.outbound.state.change(|state| {
            state.waits -= 1;
            let queue = state.queues.get_mut(self.at);
            let _ = queue.map(|queue| queue.room.waited(self.call.held()));
        });
    }
}
