//! Who is told of the events that a handler emitted, in what order, and with how much work and time
//! (specs/081-plugin-events research R5 to R7). It decides, and calls nobody.

use std::time::Duration;

use domain::extension::{EventName, InvocationLimits, RequestBudget, Subscriber, Subscriptions};
use domain::plugin_event::{Emission, PluginEvent, PluginEventName};
use domain::policy::ExtensionId;

/// What a handler that came to its end emitted.
#[derive(Debug)]
pub(super) struct Emitted<'a> {
    /// The plugin of the handler.
    pub(super) emitter: &'a ExtensionId,
    /// Its events, in the order in which they were emitted. There is at least one.
    pub(super) events: Vec<Emission>,
    /// The work and time of its share that it did not use.
    pub(super) left: (u64, Duration),
}

/// One event, and who is told of it, in their order. It may be nobody.
#[derive(Debug)]
pub(super) struct Sending<'a> {
    pub(super) name: PluginEventName,
    emission: &'a Emission,
    pub(super) receivers: Vec<&'a Subscriber>,
}

impl Sending<'_> {
    /// The event as `receiver` gets it: with the values that it names.
    pub(super) fn event(&self, receiver: &Subscriber) -> PluginEvent {
        self.emission
            .for_subscriber(self.name.emitter(), &receiver.shape)
    }
}

/// What becomes of all that one handler emitted.
#[derive(Debug)]
pub(super) struct Plan<'a> {
    pub(super) sendings: Vec<Sending<'a>>,
    /// How many calls these cause.
    pub(super) calls: usize,
    /// The work and time of each call. `None` if that would be too little for any, or if there is none.
    pub(super) part: Option<(u64, Duration)>,
}

impl<'a> Plan<'a> {
    /// The plan for what was `emitted` `during` an event of WhisperCMS. During one of a request, only
    /// subscribers that may observe requests are told, as an event may say something about it.
    pub(super) fn of(
        emitted: &'a Emitted<'_>,
        during: EventName,
        subscriptions: &'a Subscriptions,
    ) -> Self {
        let hears = |one: &&Subscriber| one.observes || !during.of_a_request();
        let sendings: Vec<_> = emitted
            .events
            .iter()
            .map(|emission| {
                let name = PluginEventName::new(emitted.emitter.clone(), emission.event().clone());
                let receivers = subscriptions.subscribers(&name).iter().filter(hears);
                Sending {
                    receivers: receivers.collect(),
                    name,
                    emission,
                }
            })
            .collect();
        let calls = sendings.iter().map(|one| one.receivers.len()).sum();
        Self {
            sendings,
            calls,
            part: RequestBudget::parts(emitted.left, calls, &InvocationLimits::STANDARD),
        }
    }
}
