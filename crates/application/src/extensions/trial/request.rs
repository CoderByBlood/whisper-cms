//! Requests to the endpoints of a plugin in its tests, judged as a server judges them: address, method,
//! secret, size, proof, and then the handler (specs/027-plugin-endpoints/contracts/test-file.md). There
//! are no places, no waiting, and no limit of time for messages, which are a server's.

use std::collections::BTreeMap;
use std::time::Duration;

use domain::endpoint::{Endpoint, EndpointAnswer, EndpointTable, Found, Lookup};
use domain::extension::trial::{EndpointSent, MadeUpSecret, Outcome, Replied, StepResult};
use domain::extension::{Capability, InvocationLimits};
use domain::proof::{ProofKey, Proven, SecretLabel, Unproven};
use jiff::Timestamp;

use super::super::endpoints::{self, EndpointAsked};
use super::super::outbound::Origin;
use super::super::{
    Call, ExtensionStates, Invocable, Invocation, InvokePorts, Judged, Reading, RequestFacts,
    Sandbox,
};
use super::services::{Handled, Played, Script};
use super::{joined, result};
use crate::proposals::{Collector, InsertionMarkup, KeptSnippets, Proposing};
use crate::telemetry::Metrics;

/// The id of a message that a test signs without giving one, which only some forms have.
const MESSAGE_ID: &str = "msg_test";

/// A test's request, and with what and when it is judged.
pub(super) struct Asking<'a> {
    pub(super) sent: &'a EndpointSent,
    pub(super) secrets: &'a BTreeMap<SecretLabel, MadeUpSecret>,
    pub(super) moment: Timestamp,
    /// The time since the server began.
    pub(super) now: Duration,
}

/// Why a server asks no handler.
pub(super) struct Refused {
    outcome: Outcome,
    status: u16,
    /// What is said to who wrote the test, and to no caller.
    reason: Option<String>,
}

impl Refused {
    /// As nothing of the plugin answers there.
    pub(super) const fn nothing(outcome: Outcome, status: u16) -> Self {
        Self {
            outcome,
            status,
            reason: None,
        }
    }

    const fn as_of(outcome: Outcome, status: u16, reason: String) -> Self {
        Self {
            outcome,
            status,
            reason: Some(reason),
        }
    }

    /// What the test gets.
    pub(super) fn into_result(self) -> StepResult {
        StepResult {
            fault: self.reason,
            reply: Some(Replied {
                status: self.status,
                ..Replied::default()
            }),
            ..StepResult::not_run(self.outcome)
        }
    }
}

/// The endpoints that a server with this one `extension` has.
pub(super) fn endpoints<L>(extension: &Invocable<'_, L>) -> EndpointTable {
    let granted = extension.access.granted();
    let manifest = extension.manifest;
    let own = granted
        .contains(&Capability::ServeEndpoints)
        .then(|| (manifest.id().clone(), manifest.endpoints.clone()));
    EndpointTable::new(own)
}

/// Answers what is `asking` as a server with this one `extension` does, when it reads `reading`, with the services that
/// are `played`.
pub(super) fn ask<S, T, M, X, N>(
    invoke: &InvokePorts<'_, S, T, M>,
    proposing: &Proposing<X, N>,
    extension: &Invocable<'_, S::Module>,
    asking: &Asking<'_>,
    given: (&impl Reading, Played<T::Shared<Script>>),
) -> StepResult
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let (manifest, sent) = (extension.manifest, asking.sent);
    let table = endpoints(extension);
    let (path, query) = sent.parts();
    let path = format!("{}{}{path}", EndpointTable::PLACE, manifest.id());
    let found = match table.find(&path, &sent.method) {
        Lookup::Found(found) => found,
        Lookup::OtherMethods(_) => {
            return Refused::nothing(Outcome::NotCalled, 405).into_result();
        }
        Lookup::Nothing => return Refused::nothing(Outcome::NotCalled, 404).into_result(),
    };
    let headers = headers(asking, found.endpoint);
    let message = match judged(asking, found.endpoint, &headers) {
        Ok(message) => message,
        Err(refused) => return refused.into_result(),
    };
    let request = RequestFacts {
        method: sent.method.clone(),
        path,
        query: query.map(str::to_owned),
        headers: headers
            .into_iter()
            .map(|(name, value)| (name, value.into_bytes()))
            .collect(),
    };
    let asked = EndpointAsked::new(&found, &request, asking.moment, message);
    let asked = (&found, asked, &*sent.method, asking.now);
    answered(invoke, proposing, extension, asked, given)
}

/// The headers of the request to `endpoint`: those of the proof, if it is signed, and those of the test,
/// which take their place.
fn headers(asking: &Asking<'_>, endpoint: &Endpoint) -> BTreeMap<String, String> {
    let sent = asking.sent;
    let signed = sent.signed.as_ref().and_then(|signed| {
        let secret = asking.secrets.get(&signed.secret);
        let secret = secret.and_then(|secret| secret.value().ok());
        let key = secret
            .zip(endpoint.proof())
            .and_then(|(secret, proof)| ProofKey::new(&proof.by, &secret).ok());
        let id = sent.headers.get("webhook-id");
        let id = id.map_or(MESSAGE_ID, String::as_str);
        key.map(|key| key.sign(&sent.message, id, signed.at.unwrap_or(asking.moment)))
    });
    let written = sent.headers.clone();
    signed.into_iter().flatten().chain(written).collect()
}

/// The message of the request with these `headers`, when a server would pass it on to `endpoint`, or else
/// what it answers.
fn judged(
    asking: &Asking<'_>,
    endpoint: &Endpoint,
    headers: &BTreeMap<String, String>,
) -> Result<Proven<Vec<u8>>, Refused> {
    let key = match endpoint.proof() {
        None => None,
        Some(need) => {
            let no_secret = |reason| Refused::as_of(Outcome::NoSecret, 503, reason);
            let label = &need.secret;
            let secret = asking.secrets.get(label).ok_or_else(|| {
                no_secret(format!("the test gives no secret `{label}` in `secrets`"))
            })?;
            let key = secret
                .value()
                .and_then(|secret| ProofKey::new(&need.by, &secret));
            Some(key.map_err(|error| no_secret(format!("the secret `{label}` {error}")))?)
        }
    };
    let message = asking.sent.message.clone();
    let most = endpoint.limit().bytes();
    if message.len() > most {
        let reason = format!(
            "the message has {} bytes, and the endpoint takes {most}",
            message.len()
        );
        return Err(Refused::as_of(Outcome::TooLarge, 413, reason));
    }
    let proven = match key {
        None => Proven::needless(endpoint, message).ok_or(Unproven::Missing),
        Some(key) => {
            let pairs: Vec<_> = headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_bytes()))
                .collect();
            key.begin(&pairs, asking.moment)
                .and_then(|pending| pending.finish(message))
        }
    };
    proven.map_err(|reason| Refused::as_of(Outcome::Unproven, 401, reason.to_string()))
}

/// What the handler of the endpoint that was found answers to what it is `asked`.
fn answered<S, T, M, X, N>(
    invoke: &InvokePorts<'_, S, T, M>,
    proposing: &Proposing<X, N>,
    extension: &Invocable<'_, S::Module>,
    (found, asked, method, now): (&Found<'_>, EndpointAsked, &str, Duration),
    (reading, mut played): (&impl Reading, Played<T::Shared<Script>>),
) -> StepResult
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let EndpointAsked { call, message, .. } = asked;
    let call = Call::endpoint(call, &InvocationLimits::STANDARD);
    let sources = extension.access.scripts();
    let mut collector = Collector::new(proposing, sources, "", (true, 0), extension.manifest);
    let origin = Origin::first(true);
    let handled = Handled {
        call: &call,
        message: &message,
        outcome: None,
        origin,
        reading: (reading, false),
        now,
    };
    let judge = |ran: &Invocation| endpoints::answer(ran, &proposing.base);
    let (judged, ran, calls) = played.handle(invoke, extension, &handled, &mut collector, judge);
    let (_, taken) = collector.into_taken();
    let status = |status| Replied {
        status,
        ..Replied::default()
    };
    // What failed is told to nobody.
    let (reply, emitted) = match judged {
        Judged::Done(answer) => (replied(answer, found.endpoint), taken),
        Judged::Failed(_) => (status(500), Vec::new()),
        Judged::Quarantined { .. } | Judged::Busy => (status(503), Vec::new()),
    };
    // Who asks with `HEAD` gets no content.
    let content = if method == "HEAD" {
        Vec::new()
    } else {
        reply.content
    };
    let found = StepResult {
        emitted,
        reply: Some(Replied { content, ..reply }),
        ..result(ran.as_ref())
    };
    let calls = (calls, origin, now);
    played.conclude(invoke, proposing, extension, calls, found)
}

/// The `answer` of `endpoint` as it is sent.
fn replied(answer: EndpointAnswer, endpoint: &Endpoint) -> Replied {
    let sent = answer.sent(endpoint.proof().is_some());
    let headers = sent.headers.iter();
    Replied {
        status: sent.status,
        headers: joined(headers.map(|(name, value)| (*name, value.as_str()))),
        content: sent.content,
    }
}
