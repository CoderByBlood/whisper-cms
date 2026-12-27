//! The services of a plugin in its tests: each call is checked as on a server, and answered as the test
//! says (specs/028-outbound-network/contracts/test-file.md). Nothing uses the network, and there are no
//! repeats and no queue, which are a server's.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use domain::extension::trial::{MadeCall, MadeUpAnswer, MadeUpSecret, StepResult, Trial};
use domain::extension::{Access, HostCall, InvocationLimits, Manifest};
use domain::plugin_event::EmitRefusal;
use domain::proof::SecretLabel;
use domain::proposal::ProposalRefusal;
use domain::service::{
    CallFailure, CallRefusal, Outcome, ServiceAnswer, ServiceCall, ServiceGrant, ServiceGrants,
    ServiceHost, ServiceKey,
};

use super::super::handing::{Around, Handing};
use super::super::invoke::invoke_judged;
use super::super::outbound::{
    Calls, HandlerPlace, NoPlace, Origin, Outbound, Ready, ServiceCaller, ServiceKeys,
    ServiceTable, take_keys,
};
use super::super::reading::{NoReading, Reading, Reads};
use super::super::waits::{Reach, Waits};
use super::super::{
    Call, ExtensionStates, Invocable, Invocation, InvokePorts, Judged, LookupRefusal, OutcomeCall,
    Sandbox, Surroundings,
};
use super::result;
use crate::content::Asked;
use crate::proposals::{Collector, InsertionMarkup, KeptSnippets, Proposing};
use crate::secrets::SecretsError;
use crate::shared::Shared;
use crate::telemetry::Metrics;

/// All services that `manifest` declares, each granted as far as it needs.
pub(super) fn grants(manifest: &Manifest) -> ServiceGrants {
    let services = manifest.services.all().iter();
    let wanted = services.map(|(host, service)| ServiceGrant::wanted(host, service, None));
    ServiceGrants::new(wanted.collect()).unwrap_or_default()
}

/// What each service does with the next calls.
pub(super) type Script = BTreeMap<ServiceHost, VecDeque<Result<ServiceAnswer, CallFailure>>>;

/// Answers as a test says.
#[derive(Debug)]
struct Scripted<L>(L);

impl<L: Shared<Script>> Scripted<L> {
    fn new(answers: &[MadeUpAnswer]) -> Self {
        let mut script = Script::new();
        for answer in answers {
            let all = script.entry(answer.host.clone()).or_default();
            all.push_back(answer.gives.clone());
        }
        Self(script.into())
    }

    /// What comes of the next call of `service`, which got `key`. Without an answer in the test, nobody is
    /// there.
    fn next(
        &self,
        service: &ServiceHost,
        key: Option<&ServiceKey>,
    ) -> Result<ServiceAnswer, CallFailure> {
        let next = |script: &mut Script| script.get(service).and_then(VecDeque::front).cloned();
        let next = self.0.change(next);
        let answer = next.unwrap_or(Err(CallFailure::NoConnection))?;
        if key.is_some_and(|key| key.is_in(&answer)) {
            Err(CallFailure::GaveKey)
        } else {
            Ok(answer)
        }
    }

    /// Goes on to the next answer of `service`, as a call of it ended.
    fn done(&self, service: &ServiceHost) {
        self.0.change(|script| {
            let _ = script.get_mut(service).and_then(VecDeque::pop_front);
        });
    }
}

impl<L: Shared<Script>> ServiceCaller for Scripted<L> {
    fn call(
        &self,
        ready: Ready,
        done: impl FnOnce(Result<ServiceAnswer, CallFailure>) + Send + 'static,
    ) {
        done(self.next(ready.call().service(), ready.key()));
    }
}

/// What a handler gets, and in what it runs.
pub(super) struct Handled<'a, R> {
    pub(super) call: &'a Call,
    /// The message that came to an endpoint.
    pub(super) message: &'a [u8],
    /// The outcome of a call, also as JSON.
    pub(super) outcome: Option<(&'a Outcome, &'a str)>,
    pub(super) origin: Origin,
    /// Where it reads published content, and whether it may know what the page shows.
    pub(super) reading: (&'a R, bool),
    /// The time since the server began.
    pub(super) now: Duration,
}

/// The services during one step of a test, and the calls that the plugin made.
pub(super) struct Played<L> {
    table: ServiceTable,
    keys: ServiceKeys,
    script: Scripted<L>,
    made: Vec<MadeCall>,
}

impl<L: Shared<Script>> Played<L> {
    /// The services that a plugin with `manifest` may call with `access`, which answer as `answers` say.
    /// `trial` has the secrets.
    pub(super) fn new(
        manifest: &Manifest,
        access: &Access,
        trial: &Trial,
        answers: &[MadeUpAnswer],
    ) -> Self {
        let (id, services) = (manifest.id(), &manifest.services);
        let plugin = (id.clone(), services.clone(), access.services().clone());
        let table = ServiceTable::new([plugin]);
        let names = services.secrets(id).unwrap_or_default();
        let secret = |label: &SecretLabel| trial.secrets.get(label).map(MadeUpSecret::value);
        let (keys, _) = take_keys(&table, |name| {
            let label = names.iter().find(|(_, one)| *one == name);
            let value = label.and_then(|(label, _)| secret(label)?.ok());
            value.ok_or_else(|| SecretsError::KeyUnavailable {
                reason: "the test gives no such secret".to_owned(),
            })
        });
        Self {
            table,
            keys,
            script: Scripted::new(answers),
            made: Vec::new(),
        }
    }

    /// Runs what `handled` says of `extension` once, as [`invoke_judged`]. Gives also the calls that it
    /// handed over, unless it failed.
    pub(super) fn handle<S, T, M, X, N, R>(
        &mut self,
        invoke: &InvokePorts<'_, S, T, M>,
        extension: &Invocable<'_, S::Module>,
        handled: &Handled<'_, impl Reading>,
        collector: &mut Collector<'_, X, N>,
        judge: impl FnOnce(&Invocation) -> Result<R, String>,
    ) -> (Judged<R>, Option<Invocation>, Vec<ServiceCall>)
    where
        S: Sandbox,
        T: ExtensionStates,
        M: Metrics,
        X: InsertionMarkup,
        N: KeptSnippets,
    {
        // A new one each time, as what a plugin did before is not held against it in a test.
        let outbound = Outbound::<T::Shared<Calls>>::new(&self.table, &self.keys);
        let id = extension.manifest.id();
        let mut calls = Handing::new(Some(&outbound), id, handled.origin);
        let reach = Reach {
            outbound: &outbound,
            caller: &self.script,
            plugin: id,
        };
        let mut place = NoPlace;
        let mut watched = Watched {
            around: Around {
                clock: Duration::MAX,
                message: handled.message,
                outcome: handled.outcome,
                kept: collector,
                calls: &mut calls,
                waits: &mut Waits::new(Some(reach), &mut place),
                reads: Reads::new(
                    handled.reading.0,
                    handled.reading.1,
                    Asked::during(handled.call.phase()),
                ),
            },
            script: &self.script,
            taken: None,
            made: &mut self.made,
        };
        let judge = |ran: &Invocation, watched: &Watched<'_, '_, '_, '_, _, _, _, _>| {
            let unread = watched.around.reads.asked().failed();
            unread.map_or_else(|| judge(ran), |error| Err(super::unread(error)))
        };
        let (judged, ran) = invoke_judged(
            invoke,
            extension,
            handled.call,
            &mut watched,
            handled.now,
            judge,
        );
        let calls = match judged {
            Judged::Done(_) => calls.into_calls(),
            _ => Vec::new(),
        };
        (judged, ran, calls)
    }

    /// Makes `call`, for which nobody waits.
    fn make(&mut self, manifest: &Manifest, call: ServiceCall) -> Outcome {
        let service = call.service();
        let needs = manifest.services.all().get(service);
        let needs = needs.is_some_and(|service| service.key().is_some());
        let key = self.keys.get(manifest.id(), service);
        let result = if needs && key.is_none() {
            Err(CallFailure::NoKey)
        } else {
            self.script.next(service, key.as_deref())
        };
        self.script.done(service);
        let outcome = Outcome::of(&call, result);
        self.made.push(MadeCall {
            call,
            waited: false,
            outcome: outcome.as_str(),
        });
        outcome
    }

    /// Makes the `calls` that followed from `origin`, and tells the plugin of each, and so on. What that gave
    /// is added to the `found` of the step.
    pub(super) fn conclude<S, T, M, X, N>(
        mut self,
        invoke: &InvokePorts<'_, S, T, M>,
        proposing: &Proposing<X, N>,
        extension: &Invocable<'_, S::Module>,
        (calls, origin, now): (Vec<ServiceCall>, Origin, Duration),
        found: StepResult,
    ) -> StepResult
    where
        S: Sandbox,
        T: ExtensionStates,
        M: Metrics,
        X: InsertionMarkup,
        N: KeptSnippets,
    {
        let manifest = extension.manifest;
        let mut found = found;
        let mut due: VecDeque<_> = calls.into_iter().map(|call| (call, origin)).collect();
        while let Some((call, origin)) = due.pop_front() {
            let number = manifest.services.position(call.service());
            let outcome = self.make(manifest, call);
            let json = outcome.to_json();
            let told = OutcomeCall {
                number: number.unwrap_or_default(),
                length: json.len(),
            };
            let handled = Handled {
                call: &Call::outcome(told, &InvocationLimits::STANDARD),
                message: &[],
                outcome: Some((&outcome, &json)),
                origin: origin.next(),
                reading: (&NoReading, false),
                now,
            };
            let sources = extension.access.scripts();
            let mut collector = Collector::new(proposing, sources, "", (true, 0), manifest);
            let (judged, ran, calls) =
                self.handle(invoke, extension, &handled, &mut collector, |_| Ok(()));
            let (_, emitted) = collector.into_taken();
            let emitted = match judged {
                Judged::Done(()) => emitted,
                _ => Vec::new(),
            };
            add(
                &mut found,
                StepResult {
                    emitted,
                    ..result(ran.as_ref())
                },
            );
            due.extend(calls.into_iter().map(|call| (call, origin.next())));
        }
        StepResult {
            calls: self.made,
            ..found
        }
    }
}

/// Adds what a handler gave `later` to what was `found` before. The first that did not come to its end says
/// how all of it came out.
pub(super) fn add(found: &mut StepResult, later: StepResult) {
    fn sum<K: Ord>(all: &mut BTreeMap<K, u64>, more: BTreeMap<K, u64>) {
        for (key, count) in more {
            *all.entry(key).or_default() += count;
        }
    }
    if found.outcome == domain::extension::trial::Outcome::Completed {
        found.outcome = later.outcome;
        found.fault = later.fault;
    }
    found.lines.extend(later.lines);
    found.lines_left_out += later.lines_left_out;
    sum(&mut found.denied, later.denied);
    sum(&mut found.out_of_phase, later.out_of_phase);
    sum(&mut found.refused, later.refused);
    found.emitted.extend(later.emitted);
    sum(&mut found.not_emitted, later.not_emitted);
    sum(&mut found.refused_calls, later.refused_calls);
    found.work += later.work;
}

/// What is around a handler, which takes note of each call that it waited for.
struct Watched<'w, 'a, 'b, 'p, W, R, L, Z: Shared<Calls>> {
    around: Around<'a, 'b, 'p, W, Scripted<L>, NoPlace, R, Z>,
    script: &'w Scripted<L>,
    /// The call that it waits for.
    taken: Option<ServiceCall>,
    made: &'w mut Vec<MadeCall>,
}

impl<W, R, L, Z> Surroundings for Watched<'_, '_, '_, '_, W, R, L, Z>
where
    W: Surroundings,
    R: Reading,
    L: Shared<Script>,
    Z: Shared<Calls>,
{
    fn clock(&self) -> Duration {
        self.around.clock()
    }

    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        self.around.find(lookup)
    }

    fn message(&self) -> &[u8] {
        self.around.message()
    }

    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        self.around.propose(call, proposal)
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        self.around.emit(event)
    }

    fn call_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        self.around.call_service(head, message)
    }

    fn wait_for_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let taken = self.around.wait_for_service(head, message);
        let call = taken.map(|()| ServiceCall::parse(head, message.to_vec()).ok());
        self.taken = call.ok().flatten();
        taken
    }

    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        let goes_on = self.around.waited(place);
        let outcome = self.around.last().map(|(outcome, _)| outcome.as_str());
        let ended = self.taken.take().zip(outcome);
        self.made.extend(ended.map(|(call, outcome)| {
            self.script.done(call.service());
            MadeCall {
                call,
                waited: true,
                outcome,
            }
        }));
        goes_on
    }

    fn outcome(&self) -> &str {
        self.around.outcome()
    }

    fn content(&self) -> &[u8] {
        self.around.content()
    }
}
