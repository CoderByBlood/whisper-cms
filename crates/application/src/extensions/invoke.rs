//! Invoking an extension: not while it is in quarantine, and with everything that happened in the
//! log and the metrics (specs/021-extension-sandbox-host research R9, R10, R13).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use domain::extension::{
    Access, Ending, EntryPoint, InvocationLimits, Manifest, QuarantineChange, Warning,
};
use domain::policy::ExtensionId;
use domain::service::CallRefusal;

use super::{
    Call, ExtensionState, ExtensionStates, Invocation, LineLevel, LoadedExtension, LogLine,
    NoSurroundings, Occurrence, Sandbox, Surroundings,
};
use crate::configuration::walk::shown_up_to;
use crate::telemetry::catalogue::{
    EVENTS_REFUSED, EXTENSION_DENIALS, EXTENSION_INVOCATION_DURATION, EXTENSION_INVOCATIONS,
    EXTENSION_LINES, EXTENSION_OUT_OF_PHASE, EXTENSION_QUARANTINES, PROPOSALS_REFUSED,
};
use crate::telemetry::{Label, Metrics};

/// What invoking an extension needs.
#[derive(Debug)]
pub struct InvokePorts<'a, S, T, M> {
    /// Runs it.
    pub sandbox: &'a S,
    /// Remembers how it did.
    pub states: &'a T,
    /// Where invocations are counted.
    pub metrics: &'a M,
}

/// What came of wanting to invoke an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invoked {
    /// It came to its end.
    Completed,
    /// It failed, and what it did is to be ignored.
    Failed(Ending),
    /// There was no free place for it. It did not run.
    Busy,
    /// It is in quarantine. It did not run.
    Quarantined {
        /// When it is tried again, on the clock of `now`.
        until: Duration,
    },
}

/// Runs `call` of `extension` once, unless it is in quarantine. `now` is the time since the server
/// began.
///
/// Runs in the span `whisper.extension.invoke`. Writes the extension's lines to the log with its
/// name, and what it was denied, how it failed, and every change of its quarantine.
pub fn invoke<S, T, M, C>(
    ports: &InvokePorts<'_, S, T, M>,
    extension: &LoadedExtension<S::Module, C>,
    call: &Call,
    now: Duration,
) -> Invoked
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    invoke_observed(ports, extension, call, now).0
}

/// As [`invoke`], and also what the sandbox gave, when it was asked to run the extension: the
/// harness compares it with what a test expects (specs/024-extension-sdk research R12).
pub fn invoke_observed<S, T, M, C>(
    ports: &InvokePorts<'_, S, T, M>,
    extension: &LoadedExtension<S::Module, C>,
    call: &Call,
    now: Duration,
) -> (Invoked, Option<Invocation>)
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    invoke_unsealed(ports, &extension.as_invocable(), call, now)
}

/// What came of wanting an answer of an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judged<R> {
    /// It came to its end, and this was made of its answer.
    Done(R),
    /// It failed, or its answer cannot be used.
    Failed(Ending),
    /// There was no free place for it. It did not run.
    Busy,
    /// It is in quarantine. It did not run.
    Quarantined {
        /// When it is tried again, on the clock of `now`.
        until: Duration,
    },
}

/// An extension as invoking it needs it, sealed or not: the harness tests packages that are built
/// but not sealed.
#[derive(Debug)]
pub struct Invocable<'a, L> {
    /// What it is.
    pub manifest: &'a Manifest,
    /// Its module, ready to run.
    pub module: &'a L,
    /// What it may use.
    pub access: &'a Access,
}

impl<L, C> LoadedExtension<L, C> {
    /// This, as invoking it needs it.
    #[must_use]
    pub const fn as_invocable(&self) -> Invocable<'_, L> {
        Invocable {
            manifest: self.package.manifest(),
            module: &self.module,
            access: &self.access,
        }
    }
}

/// As [`invoke_observed`], for `extension` sealed or not.
pub(super) fn invoke_unsealed<S, T, M>(
    ports: &InvokePorts<'_, S, T, M>,
    extension: &Invocable<'_, S::Module>,
    call: &Call,
    now: Duration,
) -> (Invoked, Option<Invocation>)
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    let none = &mut NoSurroundings;
    let (judged, result) = invoke_judged(ports, extension, call, none, now, |_, _| Ok(()));
    let invoked = match judged {
        Judged::Done(()) => Invoked::Completed,
        Judged::Failed(ending) => Invoked::Failed(ending),
        Judged::Busy => Invoked::Busy,
        Judged::Quarantined { until } => Invoked::Quarantined { until },
    };
    (invoked, result)
}

/// As [`invoke`], for a call that has an answer (specs/025-theme-runtime research R9). When the
/// extension came to its end, `judge` makes the result of what the sandbox gave and of
/// `surroundings`, which answered what the extension asked; or it says why it cannot, without any
/// value of the answer. Then the ending is [`Ending::BadAnswer`], one failure as any other: it
/// counts towards quarantine, and is logged once. Gives also what the sandbox gave, when it was asked
/// to run the extension.
pub fn invoke_judged<S, T, M, W, R>(
    ports: &InvokePorts<'_, S, T, M>,
    extension: &Invocable<'_, S::Module>,
    call: &Call,
    surroundings: &mut W,
    now: Duration,
    judge: impl FnOnce(&Invocation, &W) -> Result<R, String>,
) -> (Judged<R>, Option<Invocation>)
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    W: Surroundings,
{
    let id = extension.manifest.id();
    let entry = call.entry;
    let span = tracing::info_span!(
        "whisper.extension.invoke",
        extension = %id,
        entry = entry.as_str(),
        outcome = tracing::field::Empty,
        work = tracing::field::Empty,
    );
    span.in_scope(|| {
        let admission = ports.states.update(id, |state| {
            let (health, admission) = state.health.admit(now);
            (ExtensionState { health, ..state }, admission)
        });
        let admission = match admission {
            Ok(admission) => admission,
            Err(until) => {
                span.record("outcome", QUARANTINED);
                count(ports.metrics, entry, QUARANTINED, None);
                return (Judged::Quarantined { until }, None);
            }
        };
        let started = Instant::now();
        let sandbox = ports.sandbox;
        let mut result = sandbox.run(extension.module, call, extension.access, surroundings);
        let time = started.elapsed();
        result.ending = held_responsible(call, result.ending);
        let judged = match &result.ending {
            Ending::Completed => match judge(&result, surroundings) {
                Ok(done) => Judged::Done(done),
                Err(reason) => {
                    let ending = Ending::BadAnswer { reason };
                    result.ending = ending.clone();
                    Judged::Failed(ending)
                }
            },
            Ending::Busy => Judged::Busy,
            failure => Judged::Failed(failure.clone()),
        };
        let end = now + time;
        span.record("outcome", result.ending.as_str());
        span.record("work", result.work);
        let (change, told) = ports.states.update(id, |state| {
            let (health, change) = state.health.after(admission, &result.ending, end);
            let state = ExtensionState { health, ..state };
            let (state, told) = Told::decide(state, end, &result);
            (state, (change, told))
        });
        told.write(ports.metrics, id, entry, &result);
        count(ports.metrics, entry, result.ending.as_str(), Some(time));
        if let Some(change) = change {
            tell_change(ports.metrics, extension.manifest, change, &result.ending);
        }
        (judged, Some(result))
    })
}

/// The outcome of an invocation that did not take place.
const QUARANTINED: &str = "quarantined";

/// The most characters of the reason of a failure that are shown.
const REASON: usize = 300;

/// Counts an invocation that ended as `outcome`, after `time` if it ran.
pub(super) fn count(
    metrics: &impl Metrics,
    entry: EntryPoint,
    outcome: &'static str,
    time: Option<Duration>,
) {
    let entry = Label::new("entry", entry.as_str());
    let labels = [entry, Label::new("outcome", outcome)];
    metrics.add(&EXTENSION_INVOCATIONS, 1, &labels);
    if let Some(time) = time {
        metrics.record(&EXTENSION_INVOCATION_DURATION, time.as_secs_f64(), &[entry]);
    }
}

/// How `call` ended, which is no failure if it used up what another plugin left it: that was too
/// little, which is nobody's fault.
fn held_responsible(call: &Call, ending: Ending) -> Ending {
    let caused = matches!(call.event, Some(Occurrence::Plugin { .. }));
    if caused && matches!(ending, Ending::OutOfWork | Ending::OutOfTime) {
        Ending::UsedUp
    } else {
        ending
    }
}

/// Says once in a minute that `emitter` left too little of its share for the `calls` that its events
/// would cause (specs/081-plugin-events FR-019).
pub(super) fn tell_too_little(
    states: &impl ExtensionStates,
    emitter: &ExtensionId,
    calls: usize,
    now: Duration,
) {
    let say = states.update(emitter, |state| {
        let (voice, say) = state.voice.warn(Warning::TooLittle, now);
        (ExtensionState { voice, ..state }, say)
    });
    if say {
        tracing::warn!(
            extension = %emitter,
            calls,
            help = "its handler has to end sooner, or to emit fewer events; the documentation has the \
                    least that each call needs",
            "an extension left too little time or work for its events, and nobody was told of them; \
             for a minute this is not said again"
        );
    }
}

/// Says once in a minute for each reason that calls of `extension` to services were `refused`, with the
/// service of the first one, as the plugin wrote it.
pub(super) fn tell_not_called(
    states: &impl ExtensionStates,
    extension: &ExtensionId,
    refused: &BTreeMap<CallRefusal, String>,
    now: Duration,
) {
    for (reason, host) in refused {
        let say = states.update(extension, |state| {
            let (voice, say) = state.voice.warn(Warning::NotCalled(*reason), now);
            (ExtensionState { voice, ..state }, say)
        });
        if say {
            tracing::warn!(
                %extension,
                host,
                reason = reason.as_str(),
                help = %reason,
                "a call of a plugin to a service was refused; for a minute this is not said again"
            );
        }
    }
}

/// What of an invocation goes to the log.
#[derive(Clone, Debug)]
pub(super) struct Told {
    /// How many denials and lines, in this order.
    lines: usize,
    say_left_out: bool,
    /// The warnings that are said now, and not left out because one like it was.
    say: Vec<Warning>,
}

impl Told {
    /// What of `result`, which ended at `end`, goes to the log, with the `state`
    /// that remembers it.
    pub(super) fn decide(
        state: ExtensionState,
        end: Duration,
        result: &Invocation,
    ) -> (ExtensionState, Self) {
        let wanted = result.denied.len() + result.lines.len();
        let (voice, allowance) = state.voice.allow(end, wanted, result.lines_left_out > 0);
        let limits = InvocationLimits::STANDARD;
        let much = result.work > limits.work / 2 || result.spent.processor > limits.time / 2;
        let completed = result.ending == Ending::Completed;
        let late = completed && result.spent.clock > limits.time;
        let warnings = [
            (Warning::Slow, much && completed),
            (Warning::Delayed, late || result.ending == Ending::Overdue),
            (Warning::OutOfPhase, !result.out_of_phase.is_empty()),
            (Warning::Refused, !result.refused.is_empty()),
            (Warning::NotEmitted, !result.not_emitted.is_empty()),
            (Warning::UsedUp, result.ending == Ending::UsedUp),
        ];
        let mut voice = voice;
        let mut say = Vec::new();
        for (warning, _) in warnings.into_iter().filter(|(_, wanted)| *wanted) {
            let (next, now) = voice.warn(warning, end);
            voice = next;
            say.extend(now.then_some(warning));
        }
        let told = Self {
            lines: allowance.lines,
            say_left_out: allowance.say_left_out,
            say,
        };
        (ExtensionState { voice, ..state }, told)
    }

    fn says(&self, warning: Warning) -> bool {
        self.say.contains(&warning)
    }

    /// Writes that the computer was too busy for the extension, if that is to be said.
    fn write_delayed(&self, id: &ExtensionId, entry: &str, result: &Invocation) {
        if self.says(Warning::Delayed) {
            tracing::warn!(
                extension = %id,
                entry,
                outcome = result.ending.as_str(),
                milliseconds = milliseconds(result.spent.clock),
                processor_milliseconds = milliseconds(result.spent.processor),
                help = "the computer was busy with other things; a visitor may have waited for this",
                "an extension took long by the clock, which is not its fault; for a minute this is \
                 not said again"
            );
        }
    }

    /// Writes that the extension used up its part, if that is to be said.
    fn write_used_up(&self, id: &ExtensionId, entry: &str, work: u64) {
        if self.says(Warning::UsedUp) {
            tracing::warn!(
                extension = %id,
                entry,
                work,
                "an extension used up its part of what another plugin left for its event, and was \
                 stopped; for a minute this is not said again"
            );
        }
    }

    /// Writes and counts the proposals and the events that were refused.
    fn write_refusals(
        &self,
        metrics: &impl Metrics,
        id: &ExtensionId,
        entry: &str,
        result: &Invocation,
    ) {
        result.refused.iter().for_each(|(reason, times)| {
            let name = reason.as_str();
            metrics.add(&PROPOSALS_REFUSED, *times, &[Label::new("reason", name)]);
            if self.says(Warning::Refused) {
                tracing::warn!(
                    extension = %id,
                    entry,
                    reason = name,
                    times,
                    help = %reason,
                    "a proposal of an extension was refused; for a minute this is not said again"
                );
            }
        });
        result.not_emitted.iter().for_each(|(reason, times)| {
            let name = reason.as_str();
            metrics.add(&EVENTS_REFUSED, *times, &[Label::new("reason", name)]);
            if self.says(Warning::NotEmitted) {
                tracing::warn!(
                    extension = %id,
                    entry,
                    reason = name,
                    times,
                    help = %reason,
                    "an event of a plugin was refused; for a minute this is not said again"
                );
            }
        });
    }

    /// Writes that to the log, and counts everything. What an extension wrote is data of an event,
    /// and never its message.
    pub(super) fn write(
        self,
        metrics: &impl Metrics,
        id: &ExtensionId,
        entry: EntryPoint,
        result: &Invocation,
    ) {
        let entry = entry.as_str();
        for (capability, times) in &result.denied {
            let capability = Label::new("capability", capability.as_str());
            metrics.add(&EXTENSION_DENIALS, *times, &[capability]);
        }
        for (capability, times) in result.denied.iter().take(self.lines) {
            tracing::warn!(
                extension = %id,
                entry,
                capability = capability.as_str(),
                times,
                "an extension was denied a capability that the policy does not grant it"
            );
        }
        // A closure, so that the calls that are counted need not come with every kind of metrics.
        result.out_of_phase.iter().for_each(|(call, times)| {
            let call = call.as_str();
            metrics.add(&EXTENSION_OUT_OF_PHASE, *times, &[Label::new("call", call)]);
            if self.says(Warning::OutOfPhase) {
                tracing::warn!(
                    extension = %id,
                    entry,
                    call,
                    times,
                    "an extension made a call that its phase does not allow; for a minute this is \
                     not said again"
                );
            }
        });
        self.write_refusals(metrics, id, entry, result);
        let lines = self.lines.saturating_sub(result.denied.len());
        result
            .lines
            .iter()
            .take(lines)
            .for_each(|line| say(id, line));
        let written = result.lines.len().min(lines);
        let left_out = result.lines_left_out + (result.lines.len() - written) as u64;
        for (outcome, lines) in [("written", written as u64), ("left-out", left_out)] {
            if lines > 0 {
                metrics.add(&EXTENSION_LINES, lines, &[Label::new("outcome", outcome)]);
            }
        }
        if self.say_left_out {
            tracing::warn!(
                extension = %id,
                entry,
                left_out,
                "an extension writes more to the log than it may; for a minute this is not said again"
            );
        }
        if self.says(Warning::Slow) {
            tracing::warn!(
                extension = %id,
                entry,
                work = result.work,
                milliseconds = milliseconds(result.spent.processor),
                "an extension is slow: it used more than half of what it may"
            );
        }
        self.write_delayed(id, entry, result);
        self.write_used_up(id, entry, result.work);
        if result.ending.is_failure() {
            tracing::warn!(
                extension = %id,
                entry,
                outcome = result.ending.as_str(),
                work = result.work,
                milliseconds = milliseconds(result.spent.clock),
                processor_milliseconds = milliseconds(result.spent.processor),
                reason = shown_up_to(&result.ending.to_string(), REASON),
                "an invocation of an extension failed"
            );
        }
    }
}

/// `time` in milliseconds.
pub(super) fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1_000.0
}

/// Writes one `line` of the extension `id` to the log.
fn say(id: &ExtensionId, line: &LogLine) {
    let text = shown_up_to(&line.text, usize::MAX);
    match line.level {
        LineLevel::Debug => tracing::debug!(extension = %id, text, "an extension says"),
        LineLevel::Info => tracing::info!(extension = %id, text, "an extension says"),
        LineLevel::Warning => tracing::warn!(extension = %id, text, "an extension says"),
        LineLevel::Error => tracing::error!(extension = %id, text, "an extension says"),
    }
}

/// Writes `change` of the quarantine of the extension with `manifest` to the log, and counts it. `ending` brought it about.
fn tell_change(
    metrics: &impl Metrics,
    manifest: &Manifest,
    change: QuarantineChange,
    ending: &Ending,
) {
    let (name, wait) = match change {
        QuarantineChange::Began { wait } => ("began", Some(wait)),
        QuarantineChange::Extended { wait } => ("extended", Some(wait)),
        QuarantineChange::Ended => ("ended", None),
    };
    let (id, version) = (manifest.id(), &manifest.version);
    metrics.add(&EXTENSION_QUARANTINES, 1, &[Label::new("change", name)]);
    if let Some(wait) = wait {
        tracing::error!(
            extension = %id,
            %version,
            change = name,
            reason = shown_up_to(&ending.to_string(), REASON),
            seconds = wait.as_secs(),
            help = "tell its publisher, or install another version; it is tried again after this \
                    time, and when the server is started again",
            "an extension is in quarantine, as it failed repeatedly"
        );
    } else {
        tracing::info!(extension = %id, %version, "an extension is out of quarantine");
    }
}
