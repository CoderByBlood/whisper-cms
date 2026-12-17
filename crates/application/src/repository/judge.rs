//! The verdict on one commit (specs/008-commit-signer-verification, FR-010).

use domain::policy::{Action, IdentityId, Question, Resource, SigningKey};
use domain::repository::{CommitId, CommitVerdict, Refusal, RefusalReason};

use super::{ChangedPath, SignatureError};
use crate::policy::{LoadedPolicy, PolicyEngine, authorize};
use crate::telemetry::Metrics;

/// What is known about a commit when it is judged.
#[derive(Clone, Debug)]
pub struct Evidence<'a, C> {
    /// The key that signed it, or why its signature names none; `None` when it is not signed.
    pub signature: Option<Result<SigningKey, SignatureError>>,
    /// The policy of its first parent; `None` when that policy is invalid.
    pub policy: Option<&'a LoadedPolicy<C>>,
    /// The paths it changes compared with its first parent.
    pub paths: &'a [ChangedPath],
}

/// Judges `commit` by the policy of its first parent: it must be signed by an enabled admin of
/// that policy, who may change every path it changes. The first rule broken, in the order of
/// [`RefusalReason`], is the reason; among denied paths, the first in byte order.
///
/// Each path is decided by [`authorize`], which counts and traces the decision.
pub fn judge<E: PolicyEngine>(
    engine: &E,
    metrics: &impl Metrics,
    commit: &CommitId,
    evidence: &Evidence<'_, E::Compiled>,
) -> CommitVerdict {
    let refused = |signer, key, reason| {
        CommitVerdict::Refused(Refusal {
            commit: commit.clone(),
            signer,
            key,
            reason,
        })
    };
    let key = match &evidence.signature {
        None => return refused(None, None, RefusalReason::Unsigned),
        Some(Err(SignatureError::Unsupported)) => {
            return refused(None, None, RefusalReason::UnsupportedSignature);
        }
        Some(Err(SignatureError::Bad)) => return refused(None, None, RefusalReason::BadSignature),
        Some(Ok(key)) => key.fingerprint().clone(),
    };
    let Some(policy) = evidence.policy else {
        return refused(None, Some(key), RefusalReason::InvalidParentPolicy);
    };
    let Some(admin) = policy.set.signer(&key) else {
        return refused(None, Some(key), RefusalReason::UnknownSigner);
    };
    let signer = admin.name().clone();
    if admin.disabled() {
        return refused(Some(signer), Some(key), RefusalReason::DisabledSigner);
    }
    let identity = IdentityId::Admin(signer.clone());
    let reason = refused_change(engine, metrics, policy, &identity, evidence.paths);
    match reason {
        None => CommitVerdict::Accepted { signer, key },
        Some(reason) => refused(Some(signer), Some(key), reason),
    }
}

/// Why `identity` may not make a change to `paths` under `policy`: the first path, in byte order,
/// that cannot be part of a site, or else the first they may not change.
fn refused_change<E: PolicyEngine>(
    engine: &E,
    metrics: &impl Metrics,
    policy: &LoadedPolicy<E::Compiled>,
    identity: &IdentityId,
    paths: &[ChangedPath],
) -> Option<RefusalReason> {
    let mut valid = Vec::new();
    let mut refused = Vec::new();
    for path in paths {
        match path {
            ChangedPath::Valid(path) => valid.push(path.as_str()),
            ChangedPath::Refused(path) => refused.push(path),
        }
    }
    if let Some(path) = refused.into_iter().min() {
        return Some(RefusalReason::RefusedPath { path: path.clone() });
    }
    valid.sort_unstable();
    valid.into_iter().find_map(|path| {
        let question = Question {
            identity: identity.clone(),
            action: Action::RepositoryChange,
            resource: Resource::Path(path.to_owned()),
        };
        let decision = authorize(engine, metrics, policy, question);
        (!decision.allowed()).then(|| RefusalReason::NotAuthorized {
            path: path.to_owned(),
            rule: decision.reason().rule().cloned(),
        })
    })
}
