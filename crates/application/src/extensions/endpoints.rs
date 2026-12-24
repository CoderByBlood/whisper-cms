//! The endpoints of plugins: which are registered, the secrets that they need, and the request that a
//! handler is asked (specs/027-plugin-endpoints data-model.md). It decides, and does no I/O of its own.

use std::collections::BTreeMap;
use std::time::Duration;

use domain::configuration::{BaseAddress, InvalidValue};
use domain::endpoint::{EndpointAnswer, EndpointName, EndpointRequest, EndpointTable, Found};
use domain::extension::{Capability, HostCall};
use domain::plugin_event::EmitRefusal;
use domain::policy::ExtensionId;
use domain::proof::{ProofKey, Proven};
use domain::proposal::ProposalRefusal;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;

use super::{EndpointCall, Invocation, LoadedExtensions, RequestFacts, Surroundings};
use crate::secrets::SecretsError;

/// The endpoints of those `extensions` that may answer at addresses of their own.
#[must_use]
pub fn endpoint_table<L, C>(extensions: &LoadedExtensions<L, C>) -> EndpointTable {
    let granted = extensions.loaded.iter().filter(|one| {
        let granted = one.access.granted();
        granted.contains(&Capability::ServeEndpoints)
    });
    EndpointTable::new(granted.map(|one| {
        let endpoints = one.package.manifest().endpoints.clone();
        (one.id().clone(), endpoints)
    }))
}

/// What proofs are checked with, for each endpoint that needs one and whose secret is there. No text
/// form shows a secret.
#[derive(Debug, Default)]
pub struct Keys(BTreeMap<(ExtensionId, EndpointName), ProofKey>);

/// Why an endpoint that needs a proof cannot be asked.
#[derive(Debug)]
pub enum SecretProblem {
    /// Its secret is not there, or cannot be read.
    Unread(SecretsError),
    /// Its secret is not one of the kind that it needs.
    Unfit(InvalidValue),
}

/// An endpoint that answers nobody until the server is started again with its secret.
#[derive(Debug)]
pub struct SecretWarning {
    /// The plugin.
    pub plugin: ExtensionId,
    /// The endpoint.
    pub endpoint: EndpointName,
    /// The full name of the secret.
    pub secret: SecretName,
    /// What is wrong with it.
    pub problem: SecretProblem,
}

/// The keys of the endpoints of `table`, whose secrets `read` gives: it is asked once for each, and
/// not at all if none is needed. Gives also the endpoints that have none.
pub fn take_secrets(
    table: &EndpointTable,
    mut read: impl FnMut(&SecretName) -> Result<SecretValue, SecretsError>,
) -> (Keys, Vec<SecretWarning>) {
    let mut keys = Keys::default();
    let mut warnings = Vec::new();
    // Each value is wiped from memory when this ends.
    let mut values = BTreeMap::new();
    for (plugin, endpoints) in table.plugins() {
        // Names that are too long were refused with the package.
        let secrets = endpoints.secrets(plugin).unwrap_or_default();
        let needs = endpoints.all().iter().filter_map(|(name, endpoint)| {
            let need = endpoint.proof()?;
            let secret = secrets.get(&need.secret);
            secret.map(|secret| (name, &need.by, secret))
        });
        for (name, by, secret) in needs {
            let value = values.entry(secret.clone()).or_insert_with(|| read(secret));
            let key = match value {
                Ok(value) => ProofKey::new(by, value).map_err(SecretProblem::Unfit),
                Err(error) => Err(SecretProblem::Unread(error.clone())),
            };
            match key {
                Ok(key) => {
                    keys.0.insert((plugin.clone(), name.clone()), key);
                }
                Err(problem) => warnings.push(SecretWarning {
                    plugin: plugin.clone(),
                    endpoint: name.clone(),
                    secret: secret.clone(),
                    problem,
                }),
            }
        }
    }
    (keys, warnings)
}

/// What an endpoint needs before it can be asked.
#[derive(Debug)]
pub enum Need<'a> {
    /// Nothing: anybody may ask it.
    Nothing,
    /// A proof that this key accepts.
    Proof(&'a ProofKey),
    /// Its secret, which is not there: it cannot be asked.
    Secret,
}

/// The endpoints that a server has registered, and what their proofs are checked with. It does not
/// change while the server runs.
#[derive(Debug, Default)]
pub struct Registered {
    table: EndpointTable,
    keys: Keys,
}

impl Registered {
    /// The endpoints of `table`, with the `keys` of those that need one.
    #[must_use]
    pub const fn new(table: EndpointTable, keys: Keys) -> Self {
        Self { table, keys }
    }

    /// The endpoints.
    #[must_use]
    pub const fn table(&self) -> &EndpointTable {
        &self.table
    }

    /// What the endpoint that was `found` needs.
    #[must_use]
    pub fn need(&self, found: &Found<'_>) -> Need<'_> {
        if found.endpoint.proof().is_none() {
            return Need::Nothing;
        }
        let key = self.key(found.plugin, found.name);
        key.map_or(Need::Secret, Need::Proof)
    }

    /// Whether the server has the secret of the endpoint `name` of `plugin`, which needs one.
    #[must_use]
    pub fn has_secret(&self, plugin: &ExtensionId, name: &EndpointName) -> bool {
        self.key(plugin, name).is_some()
    }

    fn key(&self, plugin: &ExtensionId, name: &EndpointName) -> Option<&ProofKey> {
        self.keys.0.get(&(plugin.clone(), name.clone()))
    }
}

/// A request that the handler of an endpoint is asked. Its sender is proven, if the endpoint needs
/// that: nothing else makes a [`Proven`] message.
///
/// ```compile_fail,E0308
/// use application::extensions::{EndpointAsked, RequestFacts};
/// use domain::endpoint::Found;
/// use jiff::Timestamp;
///
/// fn unproven(found: &Found<'_>, request: &RequestFacts, message: Vec<u8>) -> EndpointAsked {
///     EndpointAsked::new(found, request, Timestamp::UNIX_EPOCH, message)
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointAsked {
    pub(super) plugin: ExtensionId,
    pub(super) name: EndpointName,
    pub(super) call: EndpointCall,
    pub(super) message: Vec<u8>,
}

impl EndpointAsked {
    /// The `request` with its `message` for the endpoint that was `found`, answered at `moment`. Of its
    /// headers, only those are passed that the endpoint declares.
    #[must_use]
    pub fn new(
        found: &Found<'_>,
        request: &RequestFacts,
        moment: Timestamp,
        message: Proven<Vec<u8>>,
    ) -> Self {
        let message = message.into_message();
        let headers: Vec<_> = request
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_slice()))
            .collect();
        let request = EndpointRequest {
            name: found.name,
            endpoint: found.endpoint,
            path: &request.path,
            segments: &found.segments,
            query: request.query.as_deref(),
            headers: &headers,
            moment,
            message: message.len(),
        };
        Self {
            plugin: found.plugin.clone(),
            name: found.name.clone(),
            call: EndpointCall {
                number: found.number,
                request: request.to_json(),
            },
            message,
        }
    }

    /// The plugin.
    #[must_use]
    pub const fn plugin(&self) -> &ExtensionId {
        &self.plugin
    }

    /// What its handler is called with, but for the message.
    #[must_use]
    pub const fn call(&self) -> &EndpointCall {
        &self.call
    }

    /// The message.
    #[must_use]
    pub fn message(&self) -> &[u8] {
        &self.message
    }
}

/// What became of a request to an endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointOutcome {
    /// The handler gave this answer.
    Answered(EndpointAnswer),
    /// The handler failed, or what it gave is no answer that may be sent.
    Failed {
        /// Why, for the log. It has nothing of the request or the answer.
        reason: String,
    },
    /// The plugin is in quarantine. Its handler did not run.
    Quarantined {
        /// The time until it is tried again.
        retry: Duration,
    },
    /// There was no free place for the handler. It did not run.
    Busy,
}

/// What is around a handler: the message that came to an endpoint, and what keeps the proposals and
/// events that it makes.
#[derive(Debug)]
pub(super) struct WithMessage<'a, W> {
    pub(super) message: &'a [u8],
    pub(super) kept: &'a mut W,
}

impl<W: Surroundings> Surroundings for WithMessage<'_, W> {
    fn message(&self) -> &[u8] {
        self.message
    }

    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        self.kept.propose(call, proposal)
    }

    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        self.kept.emit(event)
    }
}

/// The answer that `result` has, on the site with this `base` address, or why it is none.
pub(super) fn answer(result: &Invocation, base: &BaseAddress) -> Result<EndpointAnswer, String> {
    let reply = result.reply.as_ref();
    let reply = reply.ok_or("the handler of an endpoint ended without an answer")?;
    let answer = EndpointAnswer::parse(&reply.head, reply.content.clone(), base);
    answer.map_err(|problem| problem.to_string())
}
